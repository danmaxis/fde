//! Read-only event-history routes (doc 08 §6, doc 09 §6–§7).
//!
//! The runtime retains every `CausalEvent` in memory (bounded by
//! `RuntimeConfig::max_events`); the snapshot only carries the last
//! [`crate::MAX_RECENT_EVENTS`] as a presentation window. These routes read the
//! retained log itself, so an older tick is answered with real records instead
//! of "outside the window".
//!
//! Nothing here mutates the backend: no control is applied, no revision is
//! advanced and no event is appended. Unknown is not zero: an empty page is a
//! known empty list, a missing backend log is `501`, and an unknown event id is
//! `404` — never an invented record.

use crate::{BackendError, EventLog, LabHandle, backend_error, error};
use axum::{
    Json,
    extract::{Path, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use fde_runtime::CausalEvent;
use serde_json::{Value, json};
use std::collections::BTreeSet;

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

/// One page of retained events, ascending by event id.
fn page_value(
    instance_id: String,
    state_version: u64,
    log: EventLog<'_>,
    query: &EventQuery,
) -> Result<Value, BackendError> {
    let matching: Vec<&CausalEvent> = log
        .events
        .iter()
        .filter(|event| query.matches(event))
        .filter(|event| query.inside_cursors(event))
        .collect();
    let total_matching = matching.len();
    let start = if query.before.is_some() && query.after.is_none() && total_matching > query.limit {
        // A backward page ends at the requested boundary: dropping the oldest
        // leftovers keeps "load older" adjacent to what is already loaded.
        total_matching - query.limit
    } else {
        0
    };
    let page = &matching[start..(start + query.limit).min(total_matching)];
    let last = page.last().map(|event| event.id);
    // `next_after` answers "is there anything newer than this page yet?": it is
    // a forward cursor, so a `before` bound must not hide later retained events.
    let newer = last.is_some_and(|last| {
        log.events
            .iter()
            .any(|event| event.id > last && query.matches(event))
    });
    let events = page
        .iter()
        .map(|event| event_json(event))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({
        "schema_version": 1,
        "instance_id": instance_id,
        "state_version": state_version,
        "tick": log.tick,
        "events": events,
        "next_after": last.filter(|_| newer),
        "total_matching": total_matching,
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

/// A recorded event id is `index` when the retained log is dense from zero,
/// which `Runtime::emit` guarantees; an id past the log is a missing record.
fn recorded(events: &[CausalEvent], id: u64) -> Option<&CausalEvent> {
    usize::try_from(id)
        .ok()
        .and_then(|index| events.get(index))
        .filter(|event| event.id == id)
}

/// Depth-bounded traversal of recorded `caused_by` links. A node at the bound
/// whose recorded links were not followed marks the result truncated; nothing
/// is inferred from correlation.
fn ancestors(events: &[CausalEvent], focus: &CausalEvent, depth: u32) -> (BTreeSet<u64>, bool) {
    let mut found = BTreeSet::new();
    let mut truncated = false;
    let mut queue: Vec<(u64, u32)> = focus.caused_by.iter().map(|id| (*id, 1)).collect();
    while let Some((id, level)) = queue.pop() {
        let Some(event) = recorded(events, id) else {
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
    (found, truncated)
}

/// The same walk forwards: events whose recorded `caused_by` cites the focus.
/// `caused_by` always points strictly backwards, so the graph is acyclic.
fn descendants(events: &[CausalEvent], focus: &CausalEvent, depth: u32) -> (BTreeSet<u64>, bool) {
    let mut found = BTreeSet::new();
    let mut truncated = false;
    let mut queue: Vec<(u64, u32)> = events
        .iter()
        .filter(|event| event.caused_by.contains(&focus.id))
        .map(|event| (event.id, 1))
        .collect();
    while let Some((id, level)) = queue.pop() {
        if !found.insert(id) {
            continue;
        }
        let children: Vec<u64> = events
            .iter()
            .filter(|event| event.caused_by.contains(&id))
            .map(|event| event.id)
            .collect();
        if children.is_empty() {
            continue;
        }
        if level < depth {
            queue.extend(children.into_iter().map(|child| (child, level + 1)));
        } else {
            truncated = true;
        }
    }
    (found, truncated)
}

fn causes_value(
    instance_id: String,
    state_version: u64,
    log: EventLog<'_>,
    id: u64,
    depth: u32,
) -> Result<Option<Value>, BackendError> {
    let Some(focus) = recorded(log.events, id) else {
        return Ok(None);
    };
    let (causes, up_truncated) = ancestors(log.events, focus, depth);
    let (consequences, down_truncated) = descendants(log.events, focus, depth);
    let mut union: BTreeSet<u64> = causes.iter().chain(consequences.iter()).copied().collect();
    union.insert(id);
    let events = union
        .iter()
        .filter_map(|event_id| recorded(log.events, *event_id))
        .map(event_json)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(json!({
        "schema_version": 1,
        "instance_id": instance_id,
        "state_version": state_version,
        "tick": log.tick,
        "focus": event_json(focus)?,
        "causes": causes,
        "consequences": consequences,
        "events": events,
        "depth": depth,
        "truncated": up_truncated || down_truncated,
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
        Ok(Some(chain)) => (StatusCode::OK, Json(chain)).into_response(),
        Ok(None) => error(
            StatusCode::NOT_FOUND,
            "EVENT_NOT_FOUND",
            "No retained event records this id",
        ),
        Err(e) => backend_response(e),
    }
}
