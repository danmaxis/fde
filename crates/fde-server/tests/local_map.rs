//! D5a: the read-only local tile map route.
//!
//! `GET /api/v1/lab/regions/{id}/local` derives a presentation-only grid from
//! the validated world map. It is a read: the tick, `state_version`, state hash,
//! world and recorded events must be identical before and after, including for
//! rejected requests. Unknown is not zero: an unknown region is `404`, a backend
//! with no local geometry is `501`, and a malformed id is `400`.
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_environment::laboratory::{LabWorld, Terrain};
use fde_environment::local_map::{LocalMap, LocationId};
use fde_runtime::{Runtime, Scenario};
use fde_server::{
    BackendError, BackendSnapshot, Control, LabBackend, RuntimeBackend, ServerConfig, build_app,
};
use serde_json::{Value, json};
use tower::ServiceExt;

const INSTANCE: &str = "local-map-test";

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

fn control(id: &str, version: u64) -> Value {
    json!({"schema_version":1,"request_id":id,"expected_instance_id":INSTANCE,"expected_state_version":version})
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
    build_app(
        RuntimeBackend::new(Scenario::laboratory(seed).unwrap()).unwrap(),
        ServerConfig::new(8080, INSTANCE, None).unwrap(),
    )
    .unwrap()
}

async fn app_after_ticks(ticks: u64) -> (axum::Router, fde_server::LabHandle) {
    let (app, handle) = app(42011).await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let (status, started) = post(
        &app,
        "/api/v1/simulation/start",
        control("start", snapshot["state_version"].as_u64().unwrap()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    for _ in 0..ticks {
        assert!(handle.pump_once().await.unwrap());
    }
    let (status, paused) = post(
        &app,
        "/api/v1/simulation/pause",
        control("pause", snapshot["state_version"].as_u64().unwrap() + ticks),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paused}");
    (app, handle)
}

#[tokio::test]
async fn the_local_route_answers_a_region_with_its_instance_and_epoch() {
    let (app, _handle) = app(42011).await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;

    let (status, page) = get(&app, "/api/v1/lab/regions/1/local").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["schema_version"], 1);
    assert_eq!(page["instance_id"], snapshot["instance_id"]);
    assert_eq!(page["epoch"], snapshot["scenario"]["epoch"]);
    assert_eq!(page["region"], 1);

    let local = &page["local_map"];
    let quadrant = snapshot["scenario"]["map"]["quadrant_size"]
        .as_u64()
        .unwrap();
    assert_eq!(local["schema_version"], 1);
    assert_eq!(local["region"], 1);
    assert_eq!(local["source"], "generated-local.v1");
    assert_eq!(local["cost_table_version"], 1);
    assert_eq!(local["width"], quadrant);
    assert_eq!(local["height"], quadrant);
    let count = (quadrant * quadrant) as usize;
    assert_eq!(local["tiles"].as_array().unwrap().len(), count);
    assert_eq!(local["walkable"].as_array().unwrap().len(), count);
    assert_eq!(local["traversal_cost"].as_array().unwrap().len(), count);
    let legend: Vec<&str> = local["legend"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry.as_str().unwrap())
        .collect();
    for terrain in ["plain", "forest", "mountain", "river", "rural", "urban"] {
        assert!(legend.contains(&terrain), "{terrain} in legend");
    }
    // Every tile index is inside the legend and the cost table is consistent.
    for (index, tile) in local["tiles"].as_array().unwrap().iter().enumerate() {
        let tile = tile.as_u64().unwrap();
        assert!((tile as usize) < legend.len());
        let walkable = local["walkable"][index].as_bool().unwrap();
        let cost = local["traversal_cost"][index].as_u64().unwrap();
        if walkable {
            assert!((1..=4).contains(&cost), "walkable cost {cost}");
        } else {
            assert_eq!(cost, 0, "impassable cost");
        }
    }
    // The market fixture is a place and it is walkable.
    let places = local["places"].as_array().unwrap();
    assert!(!places.is_empty());
    for place in places {
        let x = place["x"].as_u64().unwrap() as usize;
        let y = place["y"].as_u64().unwrap() as usize;
        assert!(
            local["walkable"][y * count / quadrant as usize + x]
                .as_bool()
                .unwrap()
        );
    }
}

#[tokio::test]
async fn reading_a_local_map_changes_no_canonical_state_or_event() {
    let (app, _handle) = app_after_ticks(4).await;
    let (_, before) = get(&app, "/api/v1/simulation/state").await;
    assert!(!before["events"].as_array().unwrap().is_empty());

    let (status, first) = get(&app, "/api/v1/lab/regions/1/local").await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, _) = get(&app, "/api/v1/lab/regions/7/local").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = get(&app, "/api/v1/lab/regions/not-a-region/local").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (_, after) = get(&app, "/api/v1/simulation/state").await;
    assert_eq!(
        after, before,
        "a local read must not mutate canonical state"
    );
    let (status, again) = get(&app, "/api/v1/lab/regions/1/local").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again, first, "the same region answers the same map");
}

#[tokio::test]
async fn an_unknown_region_is_404_and_a_malformed_id_is_400() {
    let (app, _handle) = app(42011).await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let regions = snapshot["scenario"]["map"]["width"].as_u64().unwrap()
        * snapshot["scenario"]["map"]["height"].as_u64().unwrap();

    for id in [(regions + 1).to_string(), "999999".to_string()] {
        let (status, body) = get(&app, &format!("/api/v1/lab/regions/{id}/local")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{id} -> {body}");
        assert_eq!(body["error"]["code"], "REGION_NOT_FOUND", "{id}");
    }
    for id in ["abc", "0", "-1", "1.5", "18446744073709551616"] {
        let (status, body) = get(&app, &format!("/api/v1/lab/regions/{id}/local")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{id} -> {body}");
        assert_eq!(body["error"]["code"], "INVALID_REGION_ID", "{id}");
    }
}

#[tokio::test]
async fn the_local_route_is_get_only() {
    let (app, _handle) = app(42011).await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let (status, body) = post(
        &app,
        "/api/v1/lab/regions/1/local",
        control("local-post", snapshot["state_version"].as_u64().unwrap()),
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{body}");
}

#[tokio::test]
async fn a_river_region_route_carries_a_crossing() {
    let (app, _handle) = app(42011).await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let cells = snapshot["scenario"]["map"]["cells"].as_array().unwrap();
    let river = cells
        .iter()
        .position(|cell| cell == "river")
        .expect("the fixture records a river region") as u64
        + 1;
    let (status, page) = get(&app, &format!("/api/v1/lab/regions/{river}/local")).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let local = &page["local_map"];
    let legend: Vec<&str> = local["legend"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry.as_str().unwrap())
        .collect();
    let river_index = legend.iter().position(|entry| *entry == "river").unwrap() as u64;
    let crossings = local["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .filter(|(index, tile)| {
            tile.as_u64() == Some(river_index) && local["walkable"][*index].as_bool() == Some(true)
        })
        .count();
    assert!(crossings > 0, "river region {river} has a ford or bridge");
}

#[tokio::test]
async fn the_same_seed_rebuilds_the_same_local_map_and_a_reset_advances_the_epoch() {
    let first = app(42011).await;
    let second = app(42011).await;
    let (_, first_page) = get(&first.0, "/api/v1/lab/regions/1/local").await;
    let (_, second_page) = get(&second.0, "/api/v1/lab/regions/1/local").await;
    assert_eq!(first_page["local_map"], second_page["local_map"]);

    let (_, snapshot) = get(&first.0, "/api/v1/simulation/state").await;
    let epoch = snapshot["scenario"]["epoch"].as_u64().unwrap();
    let (status, reset) = post(
        &first.0,
        "/api/v1/simulation/reset",
        json!({"schema_version":1,"request_id":"reset-local",
               "expected_instance_id":snapshot["instance_id"],
               "expected_state_version":snapshot["state_version"],"seed":42011}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reset}");
    let (status, page) = get(&first.0, "/api/v1/lab/regions/1/local").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["epoch"], epoch + 1);
    assert_eq!(page["instance_id"], reset["instance_id"]);
    assert_eq!(page["local_map"], first_page["local_map"]);
}

#[tokio::test]
async fn the_local_route_records_the_region_gathering_spot() {
    let (app, _handle) = app(42011).await;
    let (status, page) = get(&app, "/api/v1/lab/regions/1/local").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let local = &page["local_map"];
    let gathering = &local["gathering"];
    assert!(
        gathering.is_object(),
        "the wire form is an object, got {gathering}"
    );
    let x = gathering["x"].as_u64().unwrap();
    let y = gathering["y"].as_u64().unwrap();
    let quadrant = local["width"].as_u64().unwrap();
    assert!(x < quadrant && y < quadrant, "gathering inside the grid");
    let index = (y * quadrant + x) as usize;
    assert_eq!(local["walkable"][index], true, "gathering is walkable");
}

#[tokio::test]
async fn a_cached_local_map_equals_a_freshly_generated_one() {
    let (app, _handle) = app(42011).await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let population = usize::try_from(snapshot["scenario"]["population"].as_u64().unwrap()).unwrap();
    let world = LabWorld::generate(42011, population).unwrap();
    let fresh = serde_json::to_value(LocalMap::generate(&world, LocationId(1)).unwrap()).unwrap();

    let (status, first) = get(&app, "/api/v1/lab/regions/1/local").await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["local_map"], fresh, "the first read is a fresh grid");
    let (_, second) = get(&app, "/api/v1/lab/regions/1/local").await;
    assert_eq!(
        second["local_map"], fresh,
        "a cached hit is identical to a regeneration"
    );
}

#[tokio::test]
async fn a_reset_that_replaces_the_geometry_clears_the_cached_local_map() {
    let (app, _handle) = app(42011).await;
    let (_, before) = get(&app, "/api/v1/lab/regions/1/local").await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let (status, reset) = post(
        &app,
        "/api/v1/simulation/reset",
        json!({"schema_version":1,"request_id":"reset-cache",
               "expected_instance_id":snapshot["instance_id"],
               "expected_state_version":snapshot["state_version"],"seed":42012}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reset}");

    let (status, after) = get(&app, "/api/v1/lab/regions/1/local").await;
    assert_eq!(status, StatusCode::OK, "{after}");
    let population = usize::try_from(snapshot["scenario"]["population"].as_u64().unwrap()).unwrap();
    let world = LabWorld::generate(42012, population).unwrap();
    let fresh = serde_json::to_value(LocalMap::generate(&world, LocationId(1)).unwrap()).unwrap();
    assert_eq!(
        after["local_map"], fresh,
        "the cleared cache regenerates the reset geometry"
    );
    assert_ne!(
        after["local_map"], before["local_map"],
        "the previous epoch's grid is never served after a reset"
    );
}

#[tokio::test]
async fn an_imported_map_clears_the_cached_local_map() {
    let backend = RuntimeBackend::new(Scenario::laboratory(42011).unwrap()).unwrap();
    let before = backend
        .local_map(1)
        .unwrap()
        .expect("the generated fixture has geometry")
        .local_map;
    let imported = LabWorld {
        schema_version: 1,
        source: "tiled-json.v1".into(),
        seed: None,
        width: 1,
        height: 1,
        quadrant_size: 8,
        cells: vec![Terrain::Plain],
        facilities: vec![],
        spawns: vec![],
        local_terrain: Default::default(),
    };
    let backend = backend.with_lab_world(imported.clone()).unwrap();
    let after = backend
        .local_map(1)
        .unwrap()
        .expect("the imported fixture has geometry")
        .local_map;
    after.validate(&imported).unwrap();
    assert_eq!(
        after,
        LocalMap::generate(&imported, LocationId(1)).unwrap(),
        "the import cache holds the new geometry"
    );
    assert_ne!(
        after, before,
        "the generated grid is never served after an import"
    );
}

struct NoLocalMap {
    runtime: Runtime,
}

impl LabBackend for NoLocalMap {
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
        NoLocalMap {
            runtime: Runtime::new(Scenario::laboratory(42011).unwrap()).unwrap(),
        },
        ServerConfig::new(8080, INSTANCE, None).unwrap(),
    )
    .unwrap();
    let (status, body) = get(&app, "/api/v1/lab/regions/1/local").await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{body}");
    assert_eq!(body["error"]["code"], "LOCAL_MAP_UNAVAILABLE");
}

#[tokio::test]
async fn an_authored_local_layer_is_served_for_its_region_and_generated_elsewhere() {
    // `tiled-local-demo.tmj` copies `tiled-demo.tmj` and authors one `local:1`
    // layer: forest at (0, 0), urban at (20, 20) and water at (31, 31).
    let map = LabWorld::from_tiled_json(include_str!(
        "../../../scenarios/laboratory/tiled-local-demo.tmj"
    ))
    .unwrap();
    assert_eq!(
        map.local_terrain.get(&LocationId(1)).map(Vec::len),
        Some(32 * 32)
    );
    let backend = RuntimeBackend::new(Scenario::laboratory(42011).unwrap())
        .unwrap()
        .with_lab_world(map.clone())
        .unwrap();
    let (app, _handle) =
        build_app(backend, ServerConfig::new(8080, INSTANCE, None).unwrap()).unwrap();

    let (status, page) = get(&app, "/api/v1/lab/regions/1/local").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let local = &page["local_map"];
    assert_eq!(local["terrain_source"], "authored");
    assert_eq!(local["source"], "generated-local.v1");
    let legend: Vec<&str> = local["legend"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry.as_str().unwrap())
        .collect();
    let tile = |x: usize, y: usize| legend[local["tiles"][y * 32 + x].as_u64().unwrap() as usize];
    assert_eq!(tile(0, 0), "forest", "authored terrain is served verbatim");
    assert_eq!(tile(20, 20), "urban");
    assert_eq!(tile(31, 31), "river");
    assert_eq!(local["walkable"][31 * 32 + 31], false);
    assert_eq!(local["places"], json!([]));
    assert_eq!(local["gathering"], json!({"x": 16, "y": 16}));

    let (status, page) = get(&app, "/api/v1/lab/regions/4/local").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["local_map"]["terrain_source"], "generated");
    assert_eq!(
        page["local_map"],
        serde_json::to_value(LocalMap::generate(&map, LocationId(4)).unwrap()).unwrap()
    );
    assert_eq!(page["local_map"]["places"][0]["id"], "market");
}

#[tokio::test]
async fn an_oversized_imported_quadrant_is_501_not_an_allocation() {
    // A Tiled import may declare any `fde.quadrant_size`; the GET refuses a
    // grid beyond the 65536-tile budget as unsupported instead of building it.
    let map = fde_environment::laboratory::LabWorld {
        schema_version: 1,
        source: "tiled-json.v1".into(),
        seed: None,
        width: 1,
        height: 1,
        quadrant_size: 100_000,
        cells: vec![fde_environment::laboratory::Terrain::Plain],
        facilities: vec![],
        spawns: vec![],
        local_terrain: Default::default(),
    };
    let backend = RuntimeBackend::new(Scenario::laboratory(42011).unwrap())
        .unwrap()
        .with_lab_world(map)
        .unwrap();
    let (app, _handle) =
        build_app(backend, ServerConfig::new(8080, INSTANCE, None).unwrap()).unwrap();
    let (status, body) = get(&app, "/api/v1/lab/regions/1/local").await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{body}");
    assert_eq!(body["error"]["code"], "LOCAL_MAP_UNAVAILABLE", "{body}");
}

#[tokio::test]
async fn the_snapshot_names_authored_regions_without_inlining_their_tiles() {
    // Local grids are read per region from `…/local`; the snapshot polled every
    // frame must not carry up to a million authored tiles.
    let map = LabWorld::from_tiled_json(include_str!(
        "../../../scenarios/laboratory/tiled-local-demo.tmj"
    ))
    .unwrap();
    let backend = RuntimeBackend::new(Scenario::laboratory(42011).unwrap())
        .unwrap()
        .with_lab_world(map)
        .unwrap();
    let (app, _handle) =
        build_app(backend, ServerConfig::new(8080, INSTANCE, None).unwrap()).unwrap();

    let (status, state) = get(&app, "/api/v1/simulation/state").await;
    assert_eq!(status, StatusCode::OK, "{state}");
    let snapshot_map = &state["scenario"]["map"];
    assert!(snapshot_map.is_object(), "{snapshot_map}");
    assert!(
        snapshot_map.get("local_terrain").is_none(),
        "authored tiles are not inlined in the snapshot"
    );
    assert_eq!(snapshot_map["authored_local_regions"], json!([1]));
    assert_eq!(snapshot_map["quadrant_size"], 32);
}
