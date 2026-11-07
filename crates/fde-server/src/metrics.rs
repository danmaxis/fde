//! Read-only per-tick metric series (doc 08 §6, doc 09 §3).
//!
//! The snapshot carries one tick of the World. `GET /api/v1/metrics` answers a
//! window of ticks from a bounded server-side ring of integer aggregates sampled
//! after every committed tick. The ring is presentation-only: it is never part of
//! canonical state, the state hash, the event log or a replay document, and
//! reading it never applies a control.
//!
//! Unknown is not zero. A tick the ring no longer holds is answered with the
//! explicit retained range and no sample; an aggregate the World does not record
//! is omitted; an aggregate that cannot be represented in a safe integer is
//! `null`, never a truncated or invented number.

use crate::{BackendError, LabHandle, MetricLog, backend_error, error};
use axum::{
    Json,
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use fde_runtime::World;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Constant retention of per-tick aggregate samples, as the plan's example.
/// The ring drops its oldest sample when full; it never trims a tick in place.
pub const MAX_METRIC_SAMPLES: usize = 4096;

/// Protocol-wide safe-integer ceiling; a request above it is refused rather
/// than silently truncated.
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// Stages of a recorded legal case that no longer describe an active crisis.
/// The names are the World's recorded wire names; anything else is active.
const FINISHED_CASE_STAGES: [&str; 2] = ["archived", "finalized"];

/// Available and total stock for one resource, summed over every account, in
/// canonical scaled units. `None` means the sum could not be represented as a
/// safe integer, which is unknown, never zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MetricStock {
    pub available: Option<i64>,
    pub total: Option<i64>,
}

/// One need's recorded values: the integer sum and how many people recorded it.
/// The UI divides; no float enters the wire or the sample.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MetricNeed {
    pub sum: Option<u64>,
    pub count: u64,
}

/// One committed tick's integer aggregates, computed only from the canonical
/// `World`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetricSample {
    pub tick: u64,
    pub population: u64,
    pub independents: u64,
    pub active_crises: u64,
    pub leaderless_institutions: u64,
    pub stocks: BTreeMap<u64, MetricStock>,
    pub needs: BTreeMap<String, MetricNeed>,
}

/// The wire name of a recorded enum value, without this module taking a
/// dependency on the core crate's type names. The names are the protocol's own.
fn wire_name<T: Serialize>(value: &T) -> Option<String> {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
}

/// `sum + value`, or `None` once the running sum is unknown or overflows.
fn add_checked(sum: &mut Option<i64>, value: i64) {
    *sum = sum.and_then(|sum| sum.checked_add(value));
}

fn add_need(needs: &mut BTreeMap<String, (u128, u64)>, name: String, value: u16) {
    let entry = needs.entry(name).or_insert((0, 0));
    entry.0 = entry.0.saturating_add(u128::from(value));
    entry.1 = entry.1.saturating_add(1);
}

impl MetricSample {
    /// One tick's aggregates from the committed World. Every member is a
    /// recorded count or a checked sum: nothing is inferred from correlation.
    pub fn from_world(world: &World) -> Self {
        let people = world.people();
        let independents = people
            .values()
            .filter(|person| person.relations.membership.is_none())
            .count();
        let mut need_totals: BTreeMap<String, (u128, u64)> = BTreeMap::new();
        for person in people.values() {
            for (need, value) in &person.needs {
                if let Some(name) = wire_name(need) {
                    add_need(&mut need_totals, name, value.get());
                }
            }
        }
        let needs = need_totals
            .into_iter()
            .map(|(name, (sum, count))| {
                (
                    name,
                    MetricNeed {
                        sum: u64::try_from(sum).ok(),
                        count,
                    },
                )
            })
            .collect();

        // Per-resource available and total stock, summed over every recorded
        // account. Reserved, in-transit and inaccessible stock is part of the
        // total but never of available.
        let mut stocks: BTreeMap<u64, MetricStock> = BTreeMap::new();
        for account in world.economy().accounts.values() {
            for (resource, balance) in &account.balances {
                let entry = stocks.entry(resource.0).or_insert(MetricStock {
                    available: Some(0),
                    total: Some(0),
                });
                add_checked(&mut entry.available, balance.available.scaled());
                let total = [
                    balance.available,
                    balance.reserved,
                    balance.in_transit,
                    balance.inaccessible,
                ]
                .iter()
                .try_fold(0i64, |sum, quantity| sum.checked_add(quantity.scaled()));
                match total {
                    Some(total) => add_checked(&mut entry.total, total),
                    None => entry.total = None,
                }
            }
        }

        let active_crises = world
            .justice()
            .cases
            .values()
            .filter(|case| {
                wire_name(&case.stage)
                    .is_none_or(|stage| !FINISHED_CASE_STAGES.contains(&stage.as_str()))
            })
            .count();
        // A live organization with offices and no assignment still in force is
        // leaderless. A suspended titular assignment still holds the office.
        let leaderless_institutions = world
            .institutions()
            .organizations
            .values()
            .filter(|organization| !organization.dissolved)
            .filter(|organization| !organization.offices.is_empty())
            .filter(|organization| {
                !organization.offices.iter().any(|office| {
                    office
                        .titular
                        .iter()
                        .chain(office.acting.iter())
                        .any(|assignment| assignment.end.is_none())
                })
            })
            .count();

        Self {
            tick: world.tick().get(),
            population: u64::try_from(people.len()).unwrap_or(u64::MAX),
            independents: u64::try_from(independents).unwrap_or(u64::MAX),
            active_crises: u64::try_from(active_crises).unwrap_or(u64::MAX),
            leaderless_institutions: u64::try_from(leaderless_institutions).unwrap_or(u64::MAX),
            stocks,
            needs,
        }
    }
}

/// Bounded, oldest-first ring of committed per-tick samples. Reset clears it.
#[derive(Clone, Debug, Default)]
pub struct MetricRing {
    samples: VecDeque<MetricSample>,
}

impl MetricRing {
    /// Append one committed tick, dropping the oldest sample when full so that
    /// retention stays constant and contiguous.
    pub fn push(&mut self, sample: MetricSample) {
        if self.samples.len() == MAX_METRIC_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    /// A reset clears the series: the next epoch's ticks start a new window.
    pub fn clear(&mut self) {
        self.samples.clear();
    }

    pub fn samples(&self) -> &VecDeque<MetricSample> {
        &self.samples
    }

    /// Oldest and newest retained tick, or `None` when nothing is retained.
    pub fn retained(&self) -> Option<(u64, u64)> {
        Some((self.samples.front()?.tick, self.samples.back()?.tick))
    }
}

/// One aggregate member a caller can request with `series=`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Series {
    Population,
    Independents,
    ActiveCrises,
    LeaderlessInstitutions,
    /// Every recorded resource.
    Stocks,
    /// Every recorded need.
    Needs,
    /// One resource, by recorded id.
    Stock(u64),
}

impl Series {
    fn parse(token: &str) -> Option<Self> {
        match token {
            "population" => Some(Self::Population),
            "independents" => Some(Self::Independents),
            "active_crises" => Some(Self::ActiveCrises),
            "leaderless_institutions" => Some(Self::LeaderlessInstitutions),
            "stocks" => Some(Self::Stocks),
            "needs" => Some(Self::Needs),
            _ => token.strip_prefix("stock.").and_then(|id| {
                if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
                    return None;
                }
                id.parse::<u64>()
                    .ok()
                    .filter(|id| *id <= MAX_SAFE_INTEGER)
                    .map(Self::Stock)
            }),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct MetricQuery {
    from_tick: Option<u64>,
    to_tick: Option<u64>,
    /// `None` means every aggregate; otherwise exactly the requested members.
    series: Option<BTreeSet<Series>>,
}

impl MetricQuery {
    fn parse(raw: Option<&str>) -> Result<Self, QueryError> {
        let mut query = Self::default();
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
                "series" => {
                    let mut requested = BTreeSet::new();
                    for token in value.split(',') {
                        let series =
                            Series::parse(token).ok_or(QueryError("unknown metric series"))?;
                        if !requested.insert(series) {
                            return Err(QueryError("duplicate metric series"));
                        }
                    }
                    query.series = Some(requested);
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

    fn admits(&self, series: Series) -> bool {
        self.series.as_ref().is_none_or(|requested| {
            requested.contains(&Series::Stocks) && matches!(series, Series::Stock(_))
                || requested.contains(&series)
        })
    }

    fn window(&self) -> (Option<u64>, Option<u64>) {
        (self.from_tick, self.to_tick)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct QueryError(&'static str);

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Percent-decodes one raw query value. `+` is a space, matching the event
/// history routes, so a literal `+` would have to be sent as `%2B`.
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

fn stock_value(stock: &MetricStock) -> Value {
    json!({"available":stock.available,"total":stock.total})
}

fn need_value(need: &MetricNeed) -> Value {
    json!({"sum":need.sum,"count":need.count})
}

/// One sample in the requested shape. A member not requested is omitted
/// entirely, so an absent member is never read as a recorded zero.
fn sample_value(sample: &MetricSample, query: &MetricQuery) -> Value {
    let mut object = Map::new();
    object.insert("tick".into(), json!(sample.tick));
    if query.admits(Series::Population) {
        object.insert("population".into(), json!(sample.population));
    }
    if query.admits(Series::Independents) {
        object.insert("independents".into(), json!(sample.independents));
    }
    if query.admits(Series::ActiveCrises) {
        object.insert("active_crises".into(), json!(sample.active_crises));
    }
    if query.admits(Series::LeaderlessInstitutions) {
        object.insert(
            "leaderless_institutions".into(),
            json!(sample.leaderless_institutions),
        );
    }
    if sample
        .stocks
        .keys()
        .any(|resource| query.admits(Series::Stock(*resource)))
    {
        let stocks = sample
            .stocks
            .iter()
            .filter(|(resource, _)| query.admits(Series::Stock(**resource)))
            .map(|(resource, stock)| (resource.to_string(), stock_value(stock)))
            .collect();
        object.insert("stocks".into(), Value::Object(stocks));
    }
    if query.admits(Series::Needs) && !sample.needs.is_empty() {
        let needs = sample
            .needs
            .iter()
            .map(|(need, aggregate)| (need.clone(), need_value(aggregate)))
            .collect();
        object.insert("needs".into(), Value::Object(needs));
    }
    Value::Object(object)
}

fn page_value(
    instance_id: String,
    state_version: u64,
    log: MetricLog<'_>,
    query: &MetricQuery,
) -> Value {
    let (from, to) = log
        .samples
        .front()
        .zip(log.samples.back())
        .map(|(first, last)| (first.tick, last.tick))
        .map_or((None, None), |(first, last)| (Some(first), Some(last)));
    let (requested_from, requested_to) = query.window();
    let samples = log
        .samples
        .iter()
        .filter(|sample| requested_from.is_none_or(|from| sample.tick >= from))
        .filter(|sample| requested_to.is_none_or(|to| sample.tick <= to))
        .map(|sample| sample_value(sample, query))
        .collect::<Vec<_>>();
    json!({
        "schema_version": 1,
        "instance_id": instance_id,
        "state_version": state_version,
        "tick": log.tick,
        "retained": {"from_tick": from, "to_tick": to},
        "samples": samples,
    })
}

fn query_error(message: &'static str) -> Response {
    error(StatusCode::BAD_REQUEST, "INVALID_METRIC_QUERY", message)
}

fn metrics_unavailable() -> BackendError {
    BackendError::new(
        "METRICS_UNAVAILABLE",
        "This backend retains no per-tick metric series",
    )
}

/// `METRICS_UNAVAILABLE` is a capability answer (501), not a rejected request;
/// every other backend error keeps its usual transport class.
fn backend_response(error: BackendError) -> Response {
    if error.code == "METRICS_UNAVAILABLE" {
        return crate::error(StatusCode::NOT_IMPLEMENTED, &error.code, &error.message);
    }
    backend_error(error)
}

/// `GET /api/v1/metrics` — retained per-tick aggregates for a tick window.
pub(crate) async fn metrics(State(handle): State<LabHandle>, request: Request) -> Response {
    let query = match MetricQuery::parse(request.uri().query()) {
        Ok(query) => query,
        Err(QueryError(message)) => return query_error(message),
    };
    match handle
        .blocking(move |owner| {
            owner.check()?;
            let log = owner.backend.metric_log().ok_or_else(metrics_unavailable)?;
            Ok(page_value(
                owner.instance_id.clone(),
                owner.revision,
                log,
                &query,
            ))
        })
        .await
    {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(e) => backend_response(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(tick: u64) -> MetricSample {
        MetricSample {
            tick,
            population: 1,
            independents: 0,
            active_crises: 0,
            leaderless_institutions: 0,
            stocks: BTreeMap::from([(
                1,
                MetricStock {
                    available: Some(10),
                    total: Some(20),
                },
            )]),
            needs: BTreeMap::from([(
                "satiety".to_string(),
                MetricNeed {
                    sum: Some(100),
                    count: 1,
                },
            )]),
        }
    }

    #[test]
    fn the_ring_is_bounded_and_drops_only_the_oldest_sample() {
        let mut ring = MetricRing::default();
        assert_eq!(ring.retained(), None);
        for tick in 1..=u64::try_from(MAX_METRIC_SAMPLES + 1).unwrap() {
            ring.push(sample(tick));
        }
        assert_eq!(ring.samples().len(), MAX_METRIC_SAMPLES);
        assert_eq!(
            ring.retained(),
            Some((2, u64::try_from(MAX_METRIC_SAMPLES).unwrap() + 1))
        );
        assert_eq!(ring.samples().front().unwrap().tick, 2);
        assert_eq!(ring.samples().back().unwrap().tick, 4097);
        ring.clear();
        assert_eq!(ring.retained(), None);
    }

    #[test]
    fn a_series_filter_emits_only_the_requested_members() {
        let page = sample(5);
        let query = MetricQuery {
            series: Some(BTreeSet::from([Series::Population, Series::Stock(1)])),
            ..MetricQuery::default()
        };
        let value = sample_value(&page, &query);
        assert_eq!(
            value,
            json!({"tick":5,"population":1,"stocks":{"1":{"available":10,"total":20}}})
        );

        // An unrequested resource is omitted, not reported as zero.
        let other = MetricQuery {
            series: Some(BTreeSet::from([Series::Stock(2)])),
            ..MetricQuery::default()
        };
        assert_eq!(sample_value(&page, &other), json!({"tick":5}));
    }

    #[test]
    fn every_member_is_emitted_without_a_series_filter() {
        let value = sample_value(&sample(5), &MetricQuery::default());
        assert_eq!(
            value,
            json!({"tick":5,"population":1,"independents":0,"active_crises":0,
                   "leaderless_institutions":0,
                   "stocks":{"1":{"available":10,"total":20}},
                   "needs":{"satiety":{"sum":100,"count":1}}})
        );
    }
}
