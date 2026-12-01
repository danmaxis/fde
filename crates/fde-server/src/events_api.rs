//! Read-only event-history routes (doc 08 §6, doc 09 §6–§7).
//!
//! The runtime retains its `CausalEvent`s in memory (every one, or with
//! retention a recent window whose older events are sealed into the host
//! archive); the snapshot only carries the last [`crate::MAX_RECENT_EVENTS`] as
//! a presentation window. These routes read the held log itself, archive
//! included, so an older tick is answered with real records instead of
//! "outside the window". An event the archive sealed and later dropped under
//! its byte budget is answered `410 EVENT_NO_LONGER_HELD`.
//!
//! Nothing here mutates the backend: no control is applied, no revision is
//! advanced and no event is appended. Unknown is not zero: an empty page is a
//! known empty list, a missing backend log is `501`, and an unknown event id is
//! `404` — never an invented record.

use crate::{
    ArchiveReader, BackendError, EventArchive, EventLog, LabHandle, SegmentInfo, backend_error,
    error,
};
use axum::{
    Json,
    extract::{Path, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use fde_runtime::{CausalEvent, SealedSegment};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

const DEFAULT_LIMIT: usize = 100;
const MAX_LIMIT: usize = 256;
const DEFAULT_DEPTH: u32 = 12;
const MAX_DEPTH: u32 = 32;
/// Protocol-wide safe-integer ceiling; counters above it are not representable
/// in the browser and are refused rather than silently truncated.
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
const MAX_RULE_BYTES: usize = 200;

/// A validated `GET /api/v1/events` query. Every field is optional: an absent
/// filter means "no constraint", never zero.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct EventQuery {
    from_tick: Option<u64>,
    to_tick: Option<u64>,
    actor: Option<u64>,
    rule: Option<String>,
    /// Exclusive lower event-ID bound (strictly newer than this id).
    after: Option<u64>,
    /// Exclusive upper event-ID bound (strictly older than this id). Additive:
    /// it is what makes "load older events" adjacent to a known boundary.
    before: Option<u64>,
    limit: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct QueryError(&'static str);

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Percent-decodes one raw query value. `+` is a space, as in form encoding, so
/// a literal `+` in a rule id must be sent as `%2B`.
fn percent_decode(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                let high = hex(*bytes.get(index + 1)?)?;
                let low = hex(*bytes.get(index + 2)?)?;
                decoded.push(high << 4 | low);
                index += 3;
            }
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(decoded).ok()
}

fn count(raw: &str) -> Result<u64, QueryError> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(QueryError("integer query parameter required"));
    }
    raw.parse::<u64>()
        .ok()
        .filter(|value| *value <= MAX_SAFE_INTEGER)
        .ok_or(QueryError("query value is not a safe integer"))
}

impl EventQuery {
    fn parse(raw: Option<&str>) -> Result<Self, QueryError> {
        let mut query = Self {
            limit: DEFAULT_LIMIT,
            ..Self::default()
        };
        let mut seen = BTreeSet::new();
        for pair in raw.unwrap_or_default().split('&') {
            if pair.is_empty() {
                continue;
            }
            let (name, value) = match pair.split_once('=') {
                Some((name, value)) => (name, value),
                None => (pair, ""),
            };
            if !seen.insert(name) {
                return Err(QueryError("duplicate query parameter"));
            }
            let value = percent_decode(value).ok_or(QueryError("malformed percent encoding"))?;
            match name {
                "from_tick" => query.from_tick = Some(count(&value)?),
                "to_tick" => query.to_tick = Some(count(&value)?),
                "actor" => query.actor = Some(count(&value)?),
                "rule" => {
                    if value.is_empty()
                        || value.len() > MAX_RULE_BYTES
                        || value.chars().any(char::is_control)
                    {
                        return Err(QueryError("rule must be 1–200 printable characters"));
                    }
                    query.rule = Some(value);
                }
                "after" => query.after = Some(count(&value)?),
                "before" => query.before = Some(count(&value)?),
                "limit" => {
                    let limit = count(&value)?;
                    query.limit = usize::try_from(limit)
                        .ok()
                        .filter(|limit| (1..=MAX_LIMIT).contains(limit))
                        .ok_or(QueryError("limit must be an integer in 1–256"))?;
                }
                _ => return Err(QueryError("unknown query parameter")),
            }
        }
        if let (Some(from), Some(to)) = (query.from_tick, query.to_tick)
            && from > to
        {
            return Err(QueryError("from_tick must not exceed to_tick"));
        }
        Ok(query)
    }

    /// The recorded filters only. Cursors page through the filtered set.
    fn matches(&self, event: &CausalEvent) -> bool {
        self.from_tick.is_none_or(|from| event.tick.get() >= from)
            && self.to_tick.is_none_or(|to| event.tick.get() <= to)
            && self
                .actor
                .is_none_or(|actor| event.actor.map(|recorded| recorded.0) == Some(actor))
            && self
                .rule
                .as_deref()
                .is_none_or(|rule| event.rule_id == rule)
    }

    fn inside_cursors(&self, event: &CausalEvent) -> bool {
        self.after.is_none_or(|after| event.id > after)
            && self.before.is_none_or(|before| event.id < before)
    }
}

fn query_error(message: &'static str) -> Response {
    error(StatusCode::BAD_REQUEST, "INVALID_EVENT_QUERY", message)
}

fn history_unavailable() -> BackendError {
    BackendError::new(
        "EVENT_HISTORY_UNAVAILABLE",
        "This backend retains no queryable causal event log",
    )
}

/// `EVENT_HISTORY_UNAVAILABLE` is a capability answer (501), not a rejected
/// request; every other backend error keeps its usual transport class.
fn backend_response(error: BackendError) -> Response {
    if error.code == "EVENT_HISTORY_UNAVAILABLE" {
        return crate::error(StatusCode::NOT_IMPLEMENTED, &error.code, &error.message);
    }
    backend_error(error)
}

fn event_json(event: &CausalEvent) -> Result<Value, BackendError> {
    serde_json::to_value(event).map_err(|_| {
        BackendError::new(
            "RUNTIME_SERIALIZATION",
            "Recorded event could not be serialized",
        )
    })
}

/// How much of one archived segment a query can match.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cover {
    /// Nothing in the segment can match; it is not read.
    Nothing,
    /// Every event matches; it is counted from the index and read only when
    /// the page shows some of it.
    Whole,
    /// Some events may match; it is read.
    Some,
}

fn cover(info: &SegmentInfo, query: &EventQuery, cursors: bool) -> Cover {
    if info.count == 0 {
        return Cover::Nothing;
    }
    let (first, last) = (info.first_event, info.first_event + info.count - 1);
    let after = query.after.filter(|_| cursors);
    let before = query.before.filter(|_| cursors);
    if after.is_some_and(|after| last <= after)
        || before.is_some_and(|before| first >= before)
        || query.from_tick.is_some_and(|from| info.last_tick < from)
        || query.to_tick.is_some_and(|to| info.first_tick > to)
    {
        return Cover::Nothing;
    }
    if query.actor.is_none()
        && query.rule.is_none()
        && after.is_none_or(|after| first > after)
        && before.is_none_or(|before| last < before)
        && query.from_tick.is_none_or(|from| info.first_tick >= from)
        && query.to_tick.is_none_or(|to| info.last_tick <= to)
    {
        return Cover::Whole;
    }
    Cover::Some
}

/// The log as one request reads it: archived segments through a reader that
/// keeps the last few loaded, then the runtime's window.
struct Scan<'a> {
    log: EventLog<'a>,
    reader: Option<ArchiveReader<'a>>,
}

impl<'a> Scan<'a> {
    fn new(log: EventLog<'a>) -> Self {
        Self {
            log,
            reader: log.archive.map(EventArchive::reader),
        }
    }

    fn segments(&self) -> impl Iterator<Item = &'a SegmentInfo> + use<'a> {
        self.log
            .archive
            .into_iter()
            .flat_map(EventArchive::segments)
    }

    fn load(&mut self, info: &SegmentInfo) -> Result<Arc<SealedSegment>, BackendError> {
        self.reader
            .as_mut()
            .ok_or_else(history_unavailable)?
            .load(info)
    }

    /// Id of the first event of the runtime's window, or of the next event
    /// when the window is empty.
    fn window_start(&self) -> u64 {
        self.log.window.first().map_or_else(
            || self.log.archive.map_or(0, EventArchive::sealed_events),
            |first| first.id,
        )
    }

    fn get(&mut self, id: u64) -> Result<Option<CausalEvent>, BackendError> {
        if let Some(offset) = id.checked_sub(self.window_start()) {
            return Ok(usize::try_from(offset)
                .ok()
                .and_then(|offset| self.log.window.get(offset))
                .filter(|event| event.id == id)
                .cloned());
        }
        match self.reader.as_mut() {
            Some(reader) => reader.get(id),
            None => Ok(None),
        }
    }

    /// Visits every held event with an id above `after`, oldest first, until
    /// `visit` answers `false`.
    fn each_after(
        &mut self,
        after: Option<u64>,
        mut visit: impl FnMut(&CausalEvent) -> bool,
    ) -> Result<(), BackendError> {
        let newer = |event: &&CausalEvent| after.is_none_or(|after| event.id > after);
        for info in self.segments() {
            if info.count == 0
                || after.is_some_and(|after| info.first_event + info.count - 1 <= after)
            {
                continue;
            }
            let segment = self.load(info)?;
            for event in segment.events.iter().filter(newer) {
                if !visit(event) {
                    return Ok(());
                }
            }
        }
        for event in self.log.window.iter().filter(newer) {
            if !visit(event) {
                return Ok(());
            }
        }
        Ok(())
    }
}

/// What the host archive holds and what it has dropped, for a response.
fn archive_value(log: EventLog<'_>) -> Value {
    match log.archive {
        None => Value::Null,
        Some(archive) => json!({
            "storage": archive.storage(),
            "max_bytes": archive.max_bytes(),
            "held_bytes": archive.held_bytes(),
            "held_from": archive.held_from(),
            "no_longer_held": archive.dropped(),
            "degraded": archive.degraded(),
        }),
    }
}

/// One page of held events, ascending by event id.
fn page_value(
    instance_id: String,
    state_version: u64,
    log: EventLog<'_>,
    query: &EventQuery,
) -> Result<Value, BackendError> {
    let mut scan = Scan::new(log);
    let inside = |event: &&CausalEvent| query.matches(event) && query.inside_cursors(event);
    // First pass: how many events match, segment by segment. A segment the
    // filters cover whole is counted from the index without being read.
    let mut counts = Vec::new();
    let mut total_matching = 0usize;
    for info in scan.segments() {
        let count = match cover(info, query, true) {
            Cover::Nothing => 0,
            Cover::Whole => usize::try_from(info.count).unwrap_or(usize::MAX),
            Cover::Some => scan.load(info)?.events.iter().filter(inside).count(),
        };
        counts.push(count);
        total_matching = total_matching.saturating_add(count);
    }
    total_matching = total_matching.saturating_add(log.window.iter().filter(inside).count());
    let mut skip =
        if query.before.is_some() && query.after.is_none() && total_matching > query.limit {
            // A backward page ends at the requested boundary: dropping the oldest
            // leftovers keeps "load older" adjacent to what is already loaded.
            total_matching - query.limit
        } else {
            0
        };
    // Second pass: the page itself, reading only the segments it shows.
    let mut page: Vec<CausalEvent> = Vec::new();
    for (info, count) in scan.segments().zip(counts) {
        if page.len() == query.limit {
            break;
        }
        if count <= skip {
            skip -= count;
            continue;
        }
        let segment = scan.load(info)?;
        let taken = query.limit - page.len();
        page.extend(
            segment
                .events
                .iter()
                .filter(inside)
                .skip(skip)
                .take(taken)
                .cloned(),
        );
        skip = 0;
    }
    let taken = query.limit - page.len();
    page.extend(
        log.window
            .iter()
            .filter(inside)
            .skip(skip)
            .take(taken)
            .cloned(),
    );
    let last = page.last().map(|event| event.id);
    // `next_after` answers "is there anything newer than this page yet?": it is
    // a forward cursor, so a `before` bound must not hide later held events.
    let mut newer = false;
    if let Some(last) = last {
        for info in scan.segments() {
            newer = match cover(
                info,
                &EventQuery {
                    after: Some(last),
                    before: None,
                    ..query.clone()
                },
                true,
            ) {
                Cover::Nothing => false,
                Cover::Whole => true,
                Cover::Some => scan
                    .load(info)?
                    .events
                    .iter()
                    .any(|event| event.id > last && query.matches(event)),
            };
            if newer {
                break;
            }
        }
        newer = newer
            || log
                .window
                .iter()
                .any(|event| event.id > last && query.matches(event));
    }
    let events = page.iter().map(event_json).collect::<Result<Vec<_>, _>>()?;
    Ok(json!({
        "schema_version": 1,
        "instance_id": instance_id,
        "state_version": state_version,
        "tick": log.tick,
        "events": events,
        "next_after": last.filter(|_| newer),
        "total_matching": total_matching,
        "archive": archive_value(log),
    }))
}

/// `GET /api/v1/events` — one page of the runtime's retained causal log.
pub(crate) async fn events(State(handle): State<LabHandle>, request: Request) -> Response {
    let query = match EventQuery::parse(request.uri().query()) {
        Ok(query) => query,
        Err(QueryError(message)) => return query_error(message),
    };
    match handle
        .blocking(move |owner| {
            owner.check()?;
            let log = owner.backend.event_log().ok_or_else(history_unavailable)?;
            page_value(owner.instance_id.clone(), owner.revision, log, &query)
        })
        .await
    {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(e) => backend_response(e),
    }
}

/// Depth-bounded traversal of recorded `caused_by` links. A node at the bound
/// whose recorded links were not followed marks the result truncated, and so
/// does a cited event that is not held (the archive may have dropped it);
/// nothing is inferred from correlation.
fn ancestors(
    scan: &mut Scan<'_>,
    focus: &CausalEvent,
    depth: u32,
) -> Result<(BTreeSet<u64>, bool), BackendError> {
    let mut found = BTreeSet::new();
    let mut truncated = false;
    let mut queue: Vec<(u64, u32)> = focus.caused_by.iter().map(|id| (*id, 1)).collect();
    while let Some((id, level)) = queue.pop() {
        let Some(event) = scan.get(id)? else {
            truncated = true;
            continue;
        };
        if !found.insert(id) {
            continue;
        }
        if level < depth {
            queue.extend(event.caused_by.iter().map(|cause| (*cause, level + 1)));
        } else if !event.caused_by.is_empty() {
            truncated = true;
        }
    }
    Ok((found, truncated))
}

/// The same walk forwards: events whose recorded `caused_by` cites the focus.
/// `caused_by` always points strictly backwards, so one pass over the later
/// events in id order finds every consequence at its shortest distance.
fn descendants(
    scan: &mut Scan<'_>,
    focus: &CausalEvent,
    depth: u32,
) -> Result<(BTreeSet<u64>, bool), BackendError> {
    let mut levels: BTreeMap<u64, u32> = BTreeMap::from([(focus.id, 0)]);
    let mut truncated = false;
    scan.each_after(Some(focus.id), |event| {
        let nearest = event
            .caused_by
            .iter()
            .filter_map(|cause| levels.get(cause))
            .min()
            .copied();
        match nearest {
            Some(level) if level < depth => {
                levels.insert(event.id, level + 1);
            }
            // A consequence at the bound has a consequence of its own.
            Some(_) => truncated = true,
            None => {}
        }
        true
    })?;
    levels.remove(&focus.id);
    Ok((levels.into_keys().collect(), truncated))
}

/// Why an event id has no record to walk from.
enum Missing {
    /// No event with this id was ever recorded.
    Unknown,
    /// The event was sealed and the archive has since dropped it.
    NoLongerHeld,
}

fn causes_value(
    instance_id: String,
    state_version: u64,
    log: EventLog<'_>,
    id: u64,
    depth: u32,
) -> Result<Result<Value, Missing>, BackendError> {
    let mut scan = Scan::new(log);
    let Some(focus) = scan.get(id)? else {
        let dropped = log
            .archive
            .and_then(EventArchive::dropped)
            .is_some_and(|dropped| id < dropped.events);
        return Ok(Err(if dropped {
            Missing::NoLongerHeld
        } else {
            Missing::Unknown
        }));
    };
    let (causes, up_truncated) = ancestors(&mut scan, &focus, depth)?;
    let (consequences, down_truncated) = descendants(&mut scan, &focus, depth)?;
    let mut union: BTreeSet<u64> = causes.iter().chain(consequences.iter()).copied().collect();
    union.insert(id);
    let mut events = Vec::with_capacity(union.len());
    for event_id in &union {
        if let Some(event) = scan.get(*event_id)? {
            events.push(event_json(&event)?);
        }
    }
    Ok(Ok(json!({
        "schema_version": 1,
        "instance_id": instance_id,
        "state_version": state_version,
        "tick": log.tick,
        "focus": event_json(&focus)?,
        "causes": causes,
        "consequences": consequences,
        "events": events,
        "depth": depth,
        "truncated": up_truncated || down_truncated,
        "archive": archive_value(log),
    })))
}

fn depth_parameter(raw: Option<&str>) -> Result<u32, QueryError> {
    let Some(raw) = raw.filter(|raw| !raw.is_empty()) else {
        return Ok(DEFAULT_DEPTH);
    };
    let mut value: Option<String> = None;
    for pair in raw.split('&') {
        let (name, raw_value) = pair
            .split_once('=')
            .ok_or(QueryError("unknown query parameter"))?;
        if name != "depth" || value.is_some() {
            return Err(QueryError("unknown query parameter"));
        }
        value = Some(percent_decode(raw_value).ok_or(QueryError("malformed percent encoding"))?);
    }
    let depth = count(&value.ok_or(QueryError("unknown query parameter"))?)?;
    u32::try_from(depth)
        .ok()
        .filter(|depth| (1..=MAX_DEPTH).contains(depth))
        .ok_or(QueryError("depth must be an integer in 1–32"))
}

/// `GET /api/v1/events/{id}/causes` — the recorded neighbourhood of one event.
pub(crate) async fn causes(
    State(handle): State<LabHandle>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let Ok(id) = count(&id) else {
        return query_error("event id must be a nonnegative safe integer");
    };
    let depth = match depth_parameter(request.uri().query()) {
        Ok(depth) => depth,
        Err(QueryError(message)) => return query_error(message),
    };
    match handle
        .blocking(move |owner| {
            owner.check()?;
            let log = owner.backend.event_log().ok_or_else(history_unavailable)?;
            causes_value(owner.instance_id.clone(), owner.revision, log, id, depth)
        })
        .await
    {
        Ok(Ok(chain)) => (StatusCode::OK, Json(chain)).into_response(),
        Ok(Err(Missing::Unknown)) => error(
            StatusCode::NOT_FOUND,
            "EVENT_NOT_FOUND",
            "No retained event records this id",
        ),
        // Known to have existed: the answer is "gone", never "not found".
        Ok(Err(Missing::NoLongerHeld)) => error(
            StatusCode::GONE,
            "EVENT_NO_LONGER_HELD",
            "This event was sealed and the archive no longer holds it",
        ),
        Err(e) => backend_response(e),
    }
}
