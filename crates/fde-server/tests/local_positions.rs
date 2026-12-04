//! D5b: the read-only local positions route and its per-tick anchor ring.
//!
//! The route projects derived anchors and presentation A* paths for one region.
//! It is a read: the tick, `state_version`, state hash, world and recorded events
//! must be identical before and after, including for rejected requests. Unknown
//! is not zero: a tick outside the retained ring answers `people: null` with the
//! retained range, never an empty list pretending none.
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_environment::laboratory::{LabWorld, Terrain};
use fde_environment::local_map::LocationId;
use fde_environment::local_positions::PersonId;
use fde_runtime::{LaboratoryKind, LaboratoryOptions, LaboratorySpace, Scenario};
use fde_server::{
    BackendError, BackendSnapshot, Control, LabBackend, RuntimeBackend, ServerConfig, build_app,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tower::ServiceExt;

const INSTANCE: &str = "local-positions-test";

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

async fn app(seed: u64) -> (axum::Router, fde_server::LabHandle) {
    // The standard laboratory fixture has no spatial space (every position is
    // `Unknown`). D5b needs confirmed regions, so use the connected FDE-15
    // fixture with its own generated map and space.
    let map = LabWorld::generate_fde15(seed, 30).unwrap();
    let space = RuntimeBackend::space_for_map(&map);
    let scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::Fde15,
        seed,
        LaboratoryOptions::default(),
        Some(space),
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

async fn pause(app: &axum::Router, version: u64) {
    let (status, paused) = post(
        app,
        "/api/v1/simulation/pause",
        control_with("pause", version, json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paused}");
}

/// The region with the most confirmed positions in the snapshot.
fn busy_region(snapshot: &Value) -> u64 {
    let positions = snapshot["world"]["movement"]["positions"]
        .as_object()
        .expect("the snapshot records canonical positions");
    let mut counts: std::collections::BTreeMap<u64, u64> = std::collections::BTreeMap::new();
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

async fn app_after_ticks(ticks: u64) -> (axum::Router, fde_server::LabHandle, u64) {
    let (app, handle) = app(42011).await;
    let mut version = start(&app).await;
    for _ in 0..ticks {
        assert!(handle.pump_once().await.unwrap());
        version += 1;
    }
    pause(&app, version).await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    (app, handle, busy_region(&snapshot))
}

#[tokio::test]
async fn the_positions_route_answers_the_current_tick_with_anchors_and_paths() {
    let (app, _handle, region) = app_after_ticks(4).await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;

    let (status, page) = get(&app, &format!("/api/v1/lab/regions/{region}/positions")).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["schema_version"], 1);
    assert_eq!(page["instance_id"], snapshot["instance_id"]);
    assert_eq!(page["epoch"], snapshot["scenario"]["epoch"]);
    assert_eq!(page["region"], region);
    assert_eq!(page["tick"], snapshot["tick"]);
    assert_eq!(page["retained"]["from"], 1);
    assert_eq!(page["retained"]["to"], snapshot["tick"]);

    let people = page["people"]
        .as_array()
        .expect("a retained tick has people");
    assert!(!people.is_empty(), "the busiest region has people");
    let quadrant = snapshot["scenario"]["map"]["quadrant_size"]
        .as_u64()
        .unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for person in people {
        let id = person["person"].as_u64().unwrap();
        assert!(seen.insert(id), "a person is listed once");
        let x = person["x"].as_u64().unwrap();
        let y = person["y"].as_u64().unwrap();
        assert!(x < quadrant && y < quadrant);
        assert!(
            person["anchor"]
                .as_str()
                .is_some_and(|label| !label.is_empty())
        );
        let path = person["path"].as_array().expect("path is a list");
        for step in path {
            let step = step.as_array().expect("a path step is [x,y]");
            assert_eq!(step.len(), 2);
            assert!(step[0].as_u64().unwrap() < quadrant);
            assert!(step[1].as_u64().unwrap() < quadrant);
        }
        if !path.is_empty() {
            // A path ends on the marker's own tile.
            let last = path.last().unwrap();
            assert_eq!(last[0].as_u64().unwrap(), x);
            assert_eq!(last[1].as_u64().unwrap(), y);
        }
    }
    let occupancy = page["occupancy"].as_array().expect("occupancy is a list");
    let counted: u64 = occupancy
        .iter()
        .map(|tile| tile["count"].as_u64().unwrap())
        .sum();
    assert_eq!(
        counted,
        u64::try_from(people.len()).unwrap(),
        "occupancy counts every listed person"
    );
    assert!(page["unknown"].is_array());
    assert!(page["in_transit_unknown"].is_array());
}

#[tokio::test]
async fn a_tick_outside_the_ring_answers_null_people_and_the_retained_range() {
    let (app, _handle, region) = app_after_ticks(3).await;
    let route = format!("/api/v1/lab/regions/{region}/positions");

    let (status, older) = get(&app, &format!("{route}?tick=0")).await;
    assert_eq!(status, StatusCode::OK, "{older}");
    assert_eq!(older["retained"]["from"], 1);
    assert_eq!(older["retained"]["to"], 3);
    assert!(older["people"].is_null(), "unknown is not an empty list");
    assert!(older["occupancy"].is_null());
    assert!(older["unknown"].is_null());
    assert!(older["in_transit_unknown"].is_null());

    let (status, future) = get(&app, &format!("{route}?tick=999")).await;
    assert_eq!(status, StatusCode::OK, "{future}");
    assert!(future["people"].is_null());

    let (status, retained) = get(&app, &format!("{route}?tick=1")).await;
    assert_eq!(status, StatusCode::OK, "{retained}");
    assert!(retained["people"].is_array());
    assert_eq!(retained["tick"], 1);
}

#[tokio::test]
async fn a_reset_clears_the_retained_ring() {
    let (app, _handle, region) = app_after_ticks(4).await;
    let route = format!("/api/v1/lab/regions/{region}/positions");
    let (_, before) = get(&app, &route).await;
    assert!(before["people"].is_array());

    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let (status, reset) = post(
        &app,
        "/api/v1/simulation/reset",
        control_with(
            "reset-positions",
            snapshot["state_version"].as_u64().unwrap(),
            json!({"seed":42011}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reset}");

    let (status, after) = get(&app, &route).await;
    assert_eq!(status, StatusCode::OK, "{after}");
    assert!(after["people"].is_null(), "a new epoch retains no sample");
    assert!(after["retained"]["from"].is_null());
    assert!(after["retained"]["to"].is_null());
    assert_eq!(after["tick"], 0);
}

#[tokio::test]
async fn malformed_identities_ticks_and_unknown_regions_are_typed_refusals() {
    let (app, _handle, region) = app_after_ticks(2).await;
    for id in ["abc", "0", "-1", "1.5", "18446744073709551616"] {
        let (status, body) = get(&app, &format!("/api/v1/lab/regions/{id}/positions")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{id} -> {body}");
        assert_eq!(body["error"]["code"], "INVALID_REGION_ID", "{id}");
    }
    for id in ["999999"] {
        let (status, body) = get(&app, &format!("/api/v1/lab/regions/{id}/positions")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{id} -> {body}");
        assert_eq!(body["error"]["code"], "REGION_NOT_FOUND", "{id}");
    }
    let route = format!("/api/v1/lab/regions/{region}/positions");
    for query in [
        "?tick=-1",
        "?tick=abc",
        "?tick=1.5",
        "?tick=",
        "?tick=1&tick=2",
        "?tick=1&other=2",
        "?tick=9007199254740992",
        "?other=1",
    ] {
        let (status, body) = get(&app, &format!("{route}{query}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query} -> {body}");
        assert_eq!(body["error"]["code"], "INVALID_POSITION_QUERY", "{query}");
    }
}

#[tokio::test]
async fn the_positions_route_is_get_only() {
    let (app, _handle, region) = app_after_ticks(2).await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let (status, body) = post(
        &app,
        &format!("/api/v1/lab/regions/{region}/positions"),
        control_with(
            "positions-post",
            snapshot["state_version"].as_u64().unwrap(),
            json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{body}");
}

#[tokio::test]
async fn reading_positions_after_every_tick_changes_no_canonical_state() {
    // Doc 02 §5 / §2.2: observation is inert. Two runtimes advance in lockstep;
    // one reads positions after every pumped and every stepped tick.
    let (observed, observed_handle) = app(42011).await;
    let (control, control_handle) = app(42011).await;
    let mut observed_version = start(&observed).await;
    let mut control_version = start(&control).await;

    let region = {
        let (_, snapshot) = get(&observed, "/api/v1/simulation/state").await;
        busy_region(&snapshot)
    };
    let route = format!("/api/v1/lab/regions/{region}/positions");

    for _ in 0..12 {
        assert!(observed_handle.pump_once().await.unwrap());
        let (status, page) = get(&observed, &route).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert!(
            !page["people"].is_null(),
            "the observed runtime answers its committed tick"
        );
        assert!(control_handle.pump_once().await.unwrap());
        observed_version += 1;
        control_version += 1;
    }
    pause(&observed, observed_version).await;
    pause(&control, control_version).await;
    observed_version += 1;
    control_version += 1;

    for steps in 0..6 {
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
        let (status, page) = get(&observed, &route).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert!(!page["people"].is_null());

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
        "a positions read never advances the transport revision"
    );
    assert_eq!(
        observed_state["state_hash"], control_state["state_hash"],
        "a positions read never changes canonical state"
    );
    assert_eq!(
        observed_state["events"], control_state["events"],
        "a positions read never changes the event log"
    );
    assert_eq!(observed_state["world"], control_state["world"]);
}

struct NoLocalPositions {
    runtime: fde_runtime::Runtime,
}

impl LabBackend for NoLocalPositions {
    fn snapshot(&self) -> Result<BackendSnapshot, BackendError> {
        Ok(BackendSnapshot {
            tick: self.runtime.world().tick().get(),
            state_hash: self.runtime.state_hash().unwrap(),
            seed: 1,
            running: false,
            speed_ticks_per_second: 1,
            scenario: json!({"id":"test","title":"Test"}),
            world: json!({}),
            events: vec![],
            profiler: fde_profiler::Profiler::new(Default::default())
                .unwrap()
                .snapshot(),
            tuning: fde_runtime::tuning::TuningMetadata::default(),
        })
    }
    fn apply_control(&mut self, _control: Control) -> Result<(), BackendError> {
        Ok(())
    }
    fn pump(&mut self) -> Result<bool, BackendError> {
        Ok(false)
    }
}

#[tokio::test]
async fn a_backend_without_local_geometry_reports_unavailable() {
    let (app, _) = build_app(
        NoLocalPositions {
            runtime: fde_runtime::Runtime::new(Scenario::laboratory(42011).unwrap()).unwrap(),
        },
        ServerConfig::new(8080, INSTANCE, None).unwrap(),
    )
    .unwrap();
    let (status, body) = get(&app, "/api/v1/lab/regions/1/positions").await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{body}");
    assert_eq!(body["error"]["code"], "LOCAL_MAP_UNAVAILABLE");
}

/// A standard laboratory with a host space but an imported map that records no
/// spawns: the only way the residence record can decide between home and rest.
async fn residence_app() -> (axum::Router, fde_server::LabHandle) {
    let space = LaboratorySpace {
        source: "host".into(),
        market: None,
        locations: BTreeMap::from([(PersonId(1), LocationId(1)), (PersonId(2), LocationId(2))]),
    };
    let scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::Standard,
        42011,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
        Some(space),
    )
    .unwrap();
    let backend = RuntimeBackend::new(scenario)
        .unwrap()
        .with_lab_world(LabWorld {
            schema_version: 1,
            source: "tiled-json.v1".into(),
            seed: None,
            width: 2,
            height: 1,
            quadrant_size: 8,
            cells: vec![Terrain::Plain, Terrain::Plain],
            facilities: vec![],
            spawns: vec![],
            local_terrain: Default::default(),
        })
        .unwrap();
    build_app(backend, ServerConfig::new(8080, INSTANCE, None).unwrap()).unwrap()
}

#[tokio::test]
async fn a_recorded_residence_anchors_home_without_a_map_spawn() {
    let (app, handle) = residence_app().await;
    let mut version = start(&app).await;
    for _ in 0..2 {
        assert!(handle.pump_once().await.unwrap());
        version += 1;
    }
    pause(&app, version).await;

    let mut homes = 0;
    for region in [1_u64, 2] {
        let (status, page) = get(&app, &format!("/api/v1/lab/regions/{region}/positions")).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let people = page["people"].as_array().expect("the tick is retained");
        assert_eq!(people.len(), 1, "region {region} holds its resident");
        let anchor = people[0]["anchor"].as_str().unwrap();
        // The imported map declares no spawn. The residence record makes the
        // person home in their own region; without it the old rule answers
        // `rest` because no spawn tile is declared here.
        assert!(
            anchor == "home" || anchor == "gathering",
            "region {region} anchors {anchor}"
        );
        homes += usize::from(anchor == "home");
    }
    assert!(
        homes > 0,
        "the residence record makes at least one owner home, not a visitor's rest"
    );
}
