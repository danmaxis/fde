//! D3: the read-only per-tick metric series route.
//!
//! `GET /api/v1/metrics` answers from a bounded server-side ring of integer
//! aggregates sampled after every committed tick. It is a read: the state
//! version, the state hash, the world and the recorded events must be identical
//! before and after, including for rejected queries. Unknown is not zero: a tick
//! the ring no longer holds is answered with the explicit retained range, never
//! with an invented flat zero.
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_runtime::{Runtime, Scenario};
use fde_server::{
    BackendError, BackendSnapshot, Control, LabBackend, RuntimeBackend, ServerConfig, build_app,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tower::ServiceExt;

const INSTANCE: &str = "metrics-test";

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

/// A real runtime, paused, after `ticks` explicit autonomous ticks.
async fn app_after_ticks(ticks: u64) -> (axum::Router, fde_server::LabHandle) {
    let (app, handle) = build_app(
        RuntimeBackend::new(Scenario::laboratory(42011).unwrap()).unwrap(),
        ServerConfig::new(8080, INSTANCE, None).unwrap(),
    )
    .unwrap();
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

fn samples(page: &Value) -> &Vec<Value> {
    page["samples"].as_array().unwrap()
}

fn sample_ticks(page: &Value) -> Vec<u64> {
    samples(page)
        .iter()
        .map(|sample| sample["tick"].as_u64().unwrap())
        .collect()
}

fn person_count(world: &Value) -> u64 {
    world["people"]
        .as_object()
        .unwrap()
        .keys()
        .filter(|id| id.bytes().all(|byte| byte.is_ascii_digit()))
        .count() as u64
}

fn expected_independents(world: &Value) -> u64 {
    world["people"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(id, _)| id.bytes().all(|byte| byte.is_ascii_digit()))
        .filter(|(_, person)| {
            person["relations"]["membership"].is_null()
                || person["relations"].get("membership").is_none()
        })
        .count() as u64
}

fn expected_stocks(world: &Value) -> BTreeMap<u64, (i64, i64)> {
    let mut totals: BTreeMap<u64, (i64, i64)> = BTreeMap::new();
    let accounts = world["economy"]["accounts"].as_object().unwrap();
    for account in accounts.values() {
        for (resource, balance) in account["balances"].as_object().unwrap() {
            let Ok(resource) = resource.parse::<u64>() else {
                continue;
            };
            let bucket = |name: &str| balance[name].as_i64().unwrap_or(0);
            let entry = totals.entry(resource).or_insert((0, 0));
            entry.0 += bucket("available");
            entry.1 += bucket("available")
                + bucket("reserved")
                + bucket("in_transit")
                + bucket("inaccessible");
        }
    }
    totals
}

fn expected_needs(world: &Value) -> BTreeMap<String, (u64, u64)> {
    let mut totals: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for person in world["people"].as_object().unwrap().values() {
        for (need, value) in person["needs"].as_object().unwrap() {
            if let Some(value) = value.as_u64() {
                let entry = totals.entry(need.clone()).or_insert((0, 0));
                entry.0 += value;
                entry.1 += 1;
            }
        }
    }
    totals
}

/// The documented aggregate rule: a recorded case is active until it reaches a
/// finished stage. The wire names are the recorded stage names.
fn expected_active_crises(world: &Value) -> u64 {
    let cases = world["justice"]["cases"].as_object().unwrap();
    cases
        .values()
        .filter(|case| {
            let stage = case["stage"].as_str().unwrap_or("");
            !matches!(stage, "archived" | "finalized")
        })
        .count() as u64
}

/// The documented aggregate rule: a live organization with offices and no
/// assignment still in force is leaderless. A suspended holder still holds.
fn expected_leaderless(world: &Value) -> u64 {
    let organizations = world["institutions"]["organizations"].as_object().unwrap();
    organizations
        .values()
        .filter(|org| org["dissolved"].as_bool() != Some(true))
        .filter(|org| {
            let offices = org["offices"].as_array().cloned().unwrap_or_default();
            !offices.is_empty()
                && !offices.iter().any(|office| {
                    ["titular", "acting"].iter().any(|field| {
                        office[field].as_array().is_some_and(|assignments| {
                            assignments
                                .iter()
                                .any(|assignment| assignment["end"].is_null())
                        })
                    })
                })
        })
        .count() as u64
}

#[tokio::test]
async fn the_metrics_route_samples_every_committed_tick_without_touching_canonical_state() {
    let (app, _handle) = app_after_ticks(4).await;
    let (_, before) = get(&app, "/api/v1/simulation/state").await;

    let (status, page) = get(&app, "/api/v1/metrics").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["schema_version"], 1);
    assert_eq!(page["instance_id"], before["instance_id"]);
    assert_eq!(page["state_version"], before["state_version"]);
    assert_eq!(page["tick"], before["tick"]);
    // The ring starts at the first committed tick. Reset clears it, so tick 0
    // is not retained and is never invented.
    assert_eq!(page["retained"], json!({"from_tick":1,"to_tick":4}));
    assert_eq!(sample_ticks(&page), vec![1, 2, 3, 4]);

    let world = &before["world"];
    let last = samples(&page).last().unwrap();
    assert_eq!(last["population"], json!(person_count(world)));
    assert_eq!(last["independents"], json!(expected_independents(world)));
    assert_eq!(last["active_crises"], json!(expected_active_crises(world)));
    assert_eq!(
        last["leaderless_institutions"],
        json!(expected_leaderless(world))
    );

    // Stocks are the canonical per-resource sums, not a re-rendering: every
    // recorded resource appears once, with available and total in scaled units.
    let stocks = last["stocks"].as_object().unwrap();
    let expected = expected_stocks(world);
    assert_eq!(stocks.len(), expected.len(), "{stocks:?}");
    for (resource, (available, total)) in expected {
        let recorded = &stocks[&resource.to_string()];
        assert_eq!(
            recorded["available"],
            json!(available),
            "resource {resource}"
        );
        assert_eq!(recorded["total"], json!(total), "resource {resource}");
    }

    // Needs carry an integer sum and the number of recorded holders, so the UI
    // divides; no float is recorded.
    let needs = last["needs"].as_object().unwrap();
    let expected = expected_needs(world);
    assert_eq!(needs.len(), expected.len(), "{needs:?}");
    for (need, (sum, count)) in expected {
        let recorded = &needs[&need];
        assert_eq!(recorded["sum"], json!(sum), "need {need}");
        assert_eq!(recorded["count"], json!(count), "need {need}");
    }

    // Every earlier sample is a real per-tick aggregate too.
    let population = person_count(world);
    assert!(samples(&page).iter().all(|sample| {
        sample["population"].as_u64().unwrap() > 0
            && sample["population"].as_u64().unwrap() <= population
    }));

    // Read-only: the whole snapshot is byte-identical after the read, and a
    // second read answers the same page.
    let (_, after) = get(&app, "/api/v1/simulation/state").await;
    assert_eq!(after, before);
    let (_, again) = get(&app, "/api/v1/metrics").await;
    assert_eq!(again, page);
}

#[tokio::test]
async fn a_window_outside_retention_is_the_retained_range_and_no_samples() {
    let (app, _handle) = app_after_ticks(4).await;

    let (status, page) = get(&app, "/api/v1/metrics?from_tick=100&to_tick=200").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["retained"], json!({"from_tick":1,"to_tick":4}));
    assert_eq!(
        samples(&page),
        &Vec::<Value>::new(),
        "an unretained tick is an explicit absence, never a zero"
    );

    // An overlapping window keeps only the retained part, in ascending order.
    let (status, page) = get(&app, "/api/v1/metrics?from_tick=2&to_tick=8").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["retained"], json!({"from_tick":1,"to_tick":4}));
    assert_eq!(sample_ticks(&page), vec![2, 3, 4]);

    // A request entirely before retention is empty too, not a back-filled zero.
    let (status, page) = get(&app, "/api/v1/metrics?to_tick=0").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(samples(&page), &Vec::<Value>::new());
}

#[tokio::test]
async fn the_metrics_route_refuses_a_malformed_query_with_a_stable_code() {
    let (app, _handle) = app_after_ticks(2).await;

    for uri in [
        "/api/v1/metrics?limit=10",
        "/api/v1/metrics?from_tick=3&to_tick=1",
        "/api/v1/metrics?from_tick=",
        "/api/v1/metrics?from_tick=-1",
        "/api/v1/metrics?from_tick=1&from_tick=2",
        "/api/v1/metrics?series=invented",
        "/api/v1/metrics?series=",
        "/api/v1/metrics?series=population,population",
        "/api/v1/metrics?series=stock.many",
        "/api/v1/metrics?tick=1",
    ] {
        let (status, body) = get(&app, uri).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} -> {body}");
        assert_eq!(body["error"]["code"], "INVALID_METRIC_QUERY", "{uri}");
    }
}

#[tokio::test]
async fn a_reset_clears_the_retained_series_and_the_new_epoch_starts_at_its_first_tick() {
    let (app, _handle) = app_after_ticks(3).await;
    let (_, before) = get(&app, "/api/v1/simulation/state").await;
    let (status, reset) = post(
        &app,
        "/api/v1/simulation/reset",
        json!({"schema_version":1,"request_id":"reset-series",
               "expected_instance_id":before["instance_id"],
               "expected_state_version":before["state_version"],"seed":42011}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reset}");

    // The previous epoch's series is cleared, and an empty ring is an explicit
    // absence, not a flat zero.
    let (status, page) = get(&app, "/api/v1/metrics").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["retained"], json!({"from_tick":null,"to_tick":null}));
    assert_eq!(samples(&page), &Vec::<Value>::new());
    assert_eq!(page["instance_id"], reset["instance_id"]);

    // An explicit step in the new epoch samples exactly its committed ticks.
    let (status, stepped) = post(
        &app,
        "/api/v1/simulation/step",
        json!({"schema_version":1,"request_id":"reset-step",
               "expected_instance_id":reset["instance_id"],
               "expected_state_version":reset["state_version"],"ticks":2}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{stepped}");
    let (status, page) = get(&app, "/api/v1/metrics").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["retained"], json!({"from_tick":1,"to_tick":2}));
    assert_eq!(sample_ticks(&page), vec![1, 2]);
    assert_eq!(page["tick"], 2);
}

struct NoMetrics {
    runtime: Runtime,
}

impl LabBackend for NoMetrics {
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
async fn a_backend_without_a_metric_ring_reports_metrics_unavailable() {
    let (app, _) = build_app(
        NoMetrics {
            runtime: Runtime::new(Scenario::laboratory(42011).unwrap()).unwrap(),
        },
        ServerConfig::new(8080, INSTANCE, None).unwrap(),
    )
    .unwrap();
    let (status, body) = get(&app, "/api/v1/metrics").await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{body}");
    assert_eq!(body["error"]["code"], "METRICS_UNAVAILABLE");
}
