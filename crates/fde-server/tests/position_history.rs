//! Compact anchor history beyond the 64-tick local position ring.
//!
//! A committed tick in the ring is still served from the ring. An older tick is
//! derived from two compact history samples (T and T−1): the tiles are the final
//! spread tiles already stored, and the path is the same presentation A* rule
//! `LocalPositionTick::from_world` uses. The history is presentation-only,
//! bounded, and cleared wherever the rings are cleared.
//!
//! Unknown is not zero: a tick older than the history, the oldest history tick
//! (no T−1) and a future tick each answer `people: null` with a distinct
//! `reason`, never an empty list.
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_environment::laboratory::LabWorld;
use fde_runtime::{LaboratoryKind, LaboratoryOptions};
use fde_server::{
    Control, LabBackend, LocalPositionsExport, MAX_LOCAL_POSITION_TICKS, RuntimeBackend,
    ServerConfig, build_app,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use tower::ServiceExt;

const SEED: u64 = 1517;
const POPULATION: usize = 30;
const INSTANCE: &str = "position-history-test";

/// The plan fixes the compact history at 4096 samples. It is restated here
/// because the constant lives inside the server crate and is not part of the
/// re-exported transport surface.
const MAX_LOCAL_ANCHOR_TICKS: usize = 4096;

fn daily_life_backend() -> RuntimeBackend {
    let map = LabWorld::generate_fde15(SEED, POPULATION).expect("connected laboratory geometry");
    let scenario = RuntimeBackend::scenario_for_kind(
        SEED,
        LaboratoryOptions {
            population: POPULATION,
            household_size: 0,
        },
        LaboratoryKind::DailyLife,
        &map,
    )
    .expect("daily-life scenario");
    RuntimeBackend::new(scenario)
        .expect("daily-life runtime")
        .with_lab_world(map)
        .expect("laboratory map attaches")
}

fn advance(backend: &mut RuntimeBackend, ticks: u64) {
    backend
        .apply_control(Control::Start)
        .expect("runtime starts");
    for _ in 0..ticks {
        assert!(backend.pump().expect("one committed tick"));
    }
}

/// Every region a canonical confirmed position names in the current snapshot.
fn known_regions(backend: &RuntimeBackend) -> BTreeSet<u64> {
    let snapshot = backend.snapshot().expect("snapshot");
    let positions = snapshot.world["movement"]["positions"]
        .as_object()
        .expect("the snapshot records canonical positions");
    positions
        .values()
        .filter_map(|position| position.get("known_at").and_then(Value::as_u64))
        .collect()
}

fn busy_region(backend: &RuntimeBackend) -> u64 {
    let snapshot = backend.snapshot().expect("snapshot");
    let positions = snapshot.world["movement"]["positions"]
        .as_object()
        .expect("the snapshot records canonical positions");
    let mut counts: BTreeMap<u64, u64> = BTreeMap::new();
    for position in positions.values() {
        if let Some(region) = position.get("known_at").and_then(Value::as_u64) {
            *counts.entry(region).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|(region, count)| (*count, std::cmp::Reverse(*region)))
        .map(|(region, _)| region)
        .expect("at least one person has a confirmed region")
}

fn history_page(backend: &RuntimeBackend, region: u64, tick: u64) -> LocalPositionsExport {
    backend
        .local_positions_from_history(region, tick)
        .expect("history read")
        .expect("a backend with local geometry")
}

fn ring_page(backend: &RuntimeBackend, region: u64, tick: Option<u64>) -> LocalPositionsExport {
    backend
        .local_positions(region, tick)
        .expect("ring read")
        .expect("a backend with local geometry")
}

/// One history answer for a tick that has rolled out of the ring: it is the
/// history source and it carries walkable presentation paths.
#[test]
fn every_ring_tick_is_byte_identical_when_served_from_history() {
    let mut backend = daily_life_backend();
    advance(&mut backend, 80);
    let last = backend.snapshot().expect("snapshot").tick;
    let regions = known_regions(&backend);
    assert!(!regions.is_empty(), "the daily-life run places people");

    let ring_from = last - (MAX_LOCAL_POSITION_TICKS as u64 - 1);
    let mut compared = 0_usize;
    let mut with_paths = 0_usize;
    for region in regions {
        for tick in ring_from..=last {
            let ring = ring_page(&backend, region, Some(tick));
            assert_eq!(ring.source, Some("ring"), "tick {tick} region {region}");
            let history = history_page(&backend, region, tick);
            assert_eq!(
                history.source,
                Some("history"),
                "tick {tick} region {region}"
            );
            assert_eq!(history.tick, ring.tick);
            assert_eq!(history.retained, ring.retained);
            assert_eq!(
                history.positions, ring.positions,
                "history page for tick {tick} region {region} must equal the ring page"
            );
            compared += 1;
            if ring
                .positions
                .as_ref()
                .is_some_and(|view| view.people.iter().any(|person| person.path.len() >= 2))
            {
                with_paths += 1;
            }
        }
    }
    assert!(compared >= MAX_LOCAL_POSITION_TICKS, "compared {compared}");
    assert!(with_paths > 0, "the oracle saw at least one real path");
    println!("oracle compared {compared} region-tick pages, {with_paths} with paths");
}

/// A page from history is the same shape the ring answers: anchors, final tiles
/// and walkable paths that end on the marker's tile.
#[test]
fn a_tick_older_than_the_ring_is_answered_from_history_with_walkable_paths() {
    let mut backend = daily_life_backend();
    advance(&mut backend, 80);
    let region = busy_region(&backend);
    let last = backend.snapshot().expect("snapshot").tick;

    // The ring retains the newest 64 ticks only; tick 10 is long gone from it.
    let tick = 10;
    assert!(tick < last - (MAX_LOCAL_POSITION_TICKS as u64 - 1));
    let history = ring_page(&backend, region, Some(tick));
    assert_eq!(
        history.source,
        Some("history"),
        "tick {tick} is outside the ring"
    );
    assert_eq!(history.reason, None);
    let view = history.positions.expect("history answers the tick");
    assert!(!view.people.is_empty(), "the busy region has people");
    let mut long_paths = 0_usize;
    for person in &view.people {
        assert!(!person.anchor.is_empty());
        if let Some(last) = person.path.last() {
            assert_eq!(*last, (person.x, person.y), "a path ends on its marker");
            for pair in person.path.windows(2) {
                let (from, to) = (pair[0], pair[1]);
                assert_eq!(
                    from.0.abs_diff(to.0) + from.1.abs_diff(to.1),
                    1,
                    "a path walks between adjacent tiles"
                );
            }
            if person.path.len() >= 2 {
                long_paths += 1;
            }
        }
    }
    assert!(long_paths > 0, "history pages carry walkable paths");
    let counted: u64 = view
        .occupancy
        .iter()
        .map(|tile| u64::from(tile.count))
        .sum();
    assert_eq!(counted, u64::try_from(view.people.len()).unwrap());
}

/// Each refusal names its exact reason instead of pretending nobody is there.
#[tokio::test]
async fn refusals_name_not_retained_or_future_tick() {
    let mut backend = daily_life_backend();
    advance(&mut backend, 80);
    let last = backend.snapshot().expect("snapshot").tick;
    let region = busy_region(&backend);

    let oldest = history_page(&backend, region, 1);
    assert_eq!(oldest.tick, 1);
    assert_eq!(oldest.source, None);
    assert_eq!(oldest.reason, Some("not_retained"));
    assert!(oldest.positions.is_none());
    // Only the oldest history sample lacks T−1; the next tick is answerable.
    let retained = oldest.retained.expect("history is retained");
    assert_eq!(retained.0, 2);
    assert_eq!(retained.1, last);

    let older = history_page(&backend, region, 0);
    assert_eq!(older.reason, Some("not_retained"));
    assert!(older.positions.is_none());

    let future = history_page(&backend, region, last + 1);
    assert_eq!(future.tick, last + 1);
    assert_eq!(future.source, None);
    assert_eq!(future.reason, Some("future_tick"));
    assert!(future.positions.is_none());

    // A short run keeps the old range: the only sample is served from the ring.
    let mut short = daily_life_backend();
    advance(&mut short, 3);
    let short_region = busy_region(&short);
    let short_page = ring_page(&short, short_region, None);
    assert_eq!(short_page.retained, Some((1, 3)));
    assert_eq!(short_page.source, Some("ring"));

    // The same answers over the wire: a refusal is null source + reason, and a
    // history or ring page names its source.
    let (app, _handle) = build_app(
        backend,
        ServerConfig::new(8080, INSTANCE, None).expect("server config"),
    )
    .expect("router");
    let route = format!("/api/v1/lab/regions/{region}/positions");
    let (status, page) = get(&app, &format!("{route}?tick=1")).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page["source"].is_null());
    assert_eq!(page["reason"], "not_retained");
    assert!(page["people"].is_null());
    assert_eq!(page["retained"]["from"], 2);
    assert_eq!(page["retained"]["to"], last);

    let (status, page) = get(&app, &format!("{route}?tick={}", last + 1)).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page["source"].is_null());
    assert_eq!(page["reason"], "future_tick");
    assert!(page["people"].is_null());

    let (status, page) = get(&app, &format!("{route}?tick={last}")).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["source"], "ring");
    assert!(page["reason"].is_null());
    assert!(page["people"].is_array());
}

/// A reset starts a new epoch: the compact history is dropped with the rings.
#[test]
fn a_reset_clears_the_anchor_history() {
    let mut backend = daily_life_backend();
    advance(&mut backend, 80);
    let region = busy_region(&backend);
    assert!(history_page(&backend, region, 10).positions.is_some());

    backend
        .apply_control(Control::Reset {
            seed: SEED as u32,
            population: None,
            kind: None,
        })
        .expect("reset");
    let page = ring_page(&backend, region, Some(10));
    assert_eq!(page.retained, None);
    assert_eq!(page.source, None);
    assert_eq!(page.reason, Some("not_retained"));
    assert!(page.positions.is_none());
    // The current tick is 0 again and it too has no sample.
    let current = ring_page(&backend, region, None);
    assert_eq!(current.tick, 0);
    assert_eq!(current.reason, Some("not_retained"));
    assert!(current.positions.is_none());
}

/// Attaching authored geometry can move every tile, so the history is dropped.
#[test]
fn an_authored_map_import_clears_the_anchor_history() {
    let mut backend = daily_life_backend();
    advance(&mut backend, 80);
    let region = busy_region(&backend);
    assert!(history_page(&backend, region, 10).positions.is_some());

    let map = LabWorld::generate_fde15(SEED, POPULATION).expect("map");
    let backend = backend.with_lab_world(map).expect("map attaches");
    let page = ring_page(&backend, region, Some(10));
    assert_eq!(page.retained, None);
    assert_eq!(page.reason, Some("not_retained"));
    assert!(page.positions.is_none());
    let current = ring_page(&backend, region, None);
    assert_eq!(current.reason, Some("not_retained"));
    assert!(current.positions.is_none());
}

// ---- HTTP reads interleaved with a control run must stay inert ----

async fn get(app: &axum::Router, uri: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .uri(uri)
        .header("host", "localhost:8080")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn control_with(id: &str, version: u64, extra: Value) -> Value {
    let mut body = json!({"schema_version":1,"request_id":id,
        "expected_instance_id":INSTANCE,"expected_state_version":version});
    if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            body.insert(key.clone(), value.clone());
        }
    }
    body
}

async fn post(app: &axum::Router, route: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(route)
        .header("host", "localhost:8080")
        .header("content-type", "application/json")
        .header("x-fde-lab", "1")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn observable_app() -> (axum::Router, fde_server::LabHandle) {
    let map = LabWorld::generate_fde15(42011, 30).unwrap();
    let scenario = RuntimeBackend::scenario_for_kind(
        42011,
        LaboratoryOptions {
            population: 30,
            household_size: 0,
        },
        LaboratoryKind::Fde15,
        &map,
    )
    .unwrap();
    let backend = RuntimeBackend::new(scenario)
        .unwrap()
        .with_lab_world(map)
        .unwrap();
    build_app(backend, ServerConfig::new(8080, INSTANCE, None).unwrap()).unwrap()
}

async fn start(app: &axum::Router) -> u64 {
    let (_, snapshot) = get(app, "/api/v1/simulation/state").await;
    let version = snapshot["state_version"].as_u64().unwrap();
    let (status, started) = post(
        app,
        "/api/v1/simulation/start",
        control_with("start", version, json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    version + 1
}

#[tokio::test]
async fn history_reads_interleaved_with_a_run_change_no_canonical_state() {
    // The existing inertness test reads only the current tick. Two runtimes
    // advance in lockstep; one also reads a tick that only the history answers
    // and a tick in the ring after every commit.
    let (observed, observed_handle) = observable_app().await;
    let (control, control_handle) = observable_app().await;
    let mut observed_version = start(&observed).await;
    let mut control_version = start(&control).await;

    let region = {
        let (_, snapshot) = get(&observed, "/api/v1/simulation/state").await;
        let positions = snapshot["world"]["movement"]["positions"]
            .as_object()
            .expect("positions");
        let mut counts: BTreeMap<u64, u64> = BTreeMap::new();
        for position in positions.values() {
            if let Some(region) = position.get("known_at").and_then(Value::as_u64) {
                *counts.entry(region).or_default() += 1;
            }
        }
        counts
            .into_iter()
            .max_by_key(|(region, count)| (*count, std::cmp::Reverse(*region)))
            .map(|(region, _)| region)
            .expect("a confirmed region")
    };
    let route = format!("/api/v1/lab/regions/{region}/positions");

    for newest in 1..=66_u64 {
        assert!(observed_handle.pump_once().await.unwrap());
        // Older than the ring once 64 ticks exist; tick 1 is the oldest history
        // sample at the end, so this window starts at 6 or later.
        let history_tick = newest.saturating_sub(60);
        if history_tick > 0 {
            let (status, page) = get(&observed, &format!("{route}?tick={history_tick}")).await;
            assert_eq!(
                status,
                StatusCode::OK,
                "history tick {history_tick}: {page}"
            );
            assert!(
                page["people"].is_array(),
                "history tick {history_tick}: {page}"
            );
        }
        let (status, page) = get(&observed, &format!("{route}?tick={newest}")).await;
        assert_eq!(status, StatusCode::OK, "ring tick {newest}: {page}");
        assert!(page["people"].is_array());

        assert!(control_handle.pump_once().await.unwrap());
        observed_version += 1;
        control_version += 1;
    }
    assert!(observed_handle.pump_once().await.unwrap());
    assert!(control_handle.pump_once().await.unwrap());
    observed_version += 1;
    control_version += 1;

    let (status, paused) = post(
        &observed,
        "/api/v1/simulation/pause",
        control_with("observed-pause", observed_version, json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paused}");
    let (status, paused) = post(
        &control,
        "/api/v1/simulation/pause",
        control_with("control-pause", control_version, json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paused}");
    observed_version += 1;
    control_version += 1;

    for steps in 0..4 {
        let (status, body) = post(
            &observed,
            "/api/v1/simulation/step",
            control_with(
                &format!("observed-step-{steps}"),
                observed_version,
                json!({"ticks":1}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        observed_version += 1;
        // Tick 2 has left the ring by now but still has its T−1 sample.
        let (status, page) = get(&observed, &format!("{route}?tick=2")).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert_eq!(page["source"], "history");

        let (status, body) = post(
            &control,
            "/api/v1/simulation/step",
            control_with(
                &format!("control-step-{steps}"),
                control_version,
                json!({"ticks":1}),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        control_version += 1;
    }

    let (_, observed_state) = get(&observed, "/api/v1/simulation/state").await;
    let (_, control_state) = get(&control, "/api/v1/simulation/state").await;
    assert_eq!(observed_state["tick"], control_state["tick"]);
    assert_eq!(
        observed_state["state_version"], control_state["state_version"],
        "a history read never advances the transport revision"
    );
    assert_eq!(
        observed_state["state_hash"], control_state["state_hash"],
        "a history read never changes canonical state"
    );
    assert_eq!(
        observed_state["events"], control_state["events"],
        "a history read never changes the event log"
    );
    assert_eq!(observed_state["world"], control_state["world"]);
}

/// The compact history is bounded by construction. Method: measure the retained
/// bytes after `MEASURED_TICKS` committed daily-life ticks (every person is
/// placed throughout), divide by the sample count for a per-tick size, and
/// extrapolate to `MAX_LOCAL_ANCHOR_TICKS`. The measured buffers include each
/// sample's people vector, so this is a real per-tick measurement, not a
/// `size_of` guess about the World.
#[test]
fn the_compact_history_stays_under_sixteen_mebibytes() {
    const MEASURED_TICKS: usize = 160;
    let mut backend = daily_life_backend();
    advance(&mut backend, MEASURED_TICKS as u64);
    let last = backend.snapshot().expect("snapshot").tick;
    assert_eq!(last, MEASURED_TICKS as u64);
    let bytes = backend
        .local_position_history_bytes()
        .expect("a backend with local geometry");
    // The window holds every measured sample (well below 4096, so capacity
    // tracks the sample count).
    let per_tick = bytes / MEASURED_TICKS;
    let full = per_tick.saturating_mul(MAX_LOCAL_ANCHOR_TICKS);
    println!(
        "daily-life anchor history: {bytes} bytes for {MEASURED_TICKS} ticks \
         ({per_tick} bytes per tick, extrapolated {full} bytes for \
         {MAX_LOCAL_ANCHOR_TICKS} ticks, {} people)",
        backend.snapshot().expect("snapshot").world["people"]
            .as_object()
            .map_or(0, |people| people.len())
    );
    assert!(
        full < 16 * 1024 * 1024,
        "the full history must stay under 16 MiB, got {full}"
    );
}
