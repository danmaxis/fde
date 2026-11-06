//! D2 calendar wire contract: a validated, versioned laboratory calendar is a
//! read-only projection of the canonical integer tick. It must never move the
//! state version, the state hash, the event window or canonical state.

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_runtime::{Runtime, Scenario};
use fde_server::{MAX_RECENT_EVENTS, RuntimeBackend, ServerConfig, build_app};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn send(app: &Router, route: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .uri(route)
        .header("host", "localhost:8080");
    let body = match body {
        Some(body) => {
            request = request
                .method("POST")
                .header("content-type", "application/json")
                .header("x-fde-lab", "1");
            Body::from(body.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    (
        response.status(),
        serde_json::from_slice(
            &to_bytes(response.into_body(), 4 * 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap(),
    )
}

async fn snapshot(app: &Router) -> Value {
    let (status, body) = send(app, "/api/v1/simulation/state", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

fn step_request(version: u64, ticks: u32) -> Value {
    json!({
        "schema_version": 1,
        "request_id": format!("step-{ticks}"),
        "expected_instance_id": "calendar-test",
        "expected_state_version": version,
        "ticks": ticks
    })
}

fn app() -> Router {
    build_app(
        RuntimeBackend::new(Scenario::laboratory(42).unwrap()).unwrap(),
        ServerConfig::new(8080, "calendar-test", None).unwrap(),
    )
    .unwrap()
    .0
}

/// Doc 07 §1's MVP proposal: one tick is one simulated hour.
#[tokio::test]
async fn the_snapshot_carries_the_validated_mvp_calendar_and_a_derived_clock() {
    let app = app();
    let before = snapshot(&app).await;

    assert_eq!(
        before["scenario"]["calendar"],
        json!({
            "schema_version": 1,
            "ticks_per_hour": 1,
            "hours_per_day": 24,
            "epoch_day": 1,
            "epoch_hour": 0
        })
    );
    assert_eq!(
        before["scenario"]["clock"],
        json!({"day": 1, "hour": 0, "tick_in_hour": 0})
    );

    // One simulated day later the same calendar reports day 2 at hour 0.
    let (status, after) = send(
        &app,
        "/api/v1/simulation/step",
        Some(step_request(before["state_version"].as_u64().unwrap(), 24)),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{after}");
    assert_eq!(
        after["scenario"]["clock"],
        json!({"day": 2, "hour": 0, "tick_in_hour": 0})
    );
    assert_eq!(
        after["scenario"]["calendar"],
        before["scenario"]["calendar"]
    );
}

/// The calendar is presentation metadata: reading it twice, and stepping the
/// same scenario alongside a bare canonical runtime, must leave the version,
/// hash and recorded events exactly where canonical state puts them.
#[tokio::test]
async fn calendar_fields_are_a_read_only_projection_of_the_canonical_tick() {
    let scenario = Scenario::laboratory(42).unwrap();
    let app = build_app(
        RuntimeBackend::new(scenario.clone()).unwrap(),
        ServerConfig::new(8080, "calendar-test", None).unwrap(),
    )
    .unwrap()
    .0;

    let before = snapshot(&app).await;
    let again = snapshot(&app).await;
    for key in ["state_version", "state_hash", "tick", "events", "world"] {
        assert_eq!(before[key], again[key], "two reads must not change {key}");
    }

    // The same immutable scenario driven without a calendar must produce the
    // same tick, hash and serialized event window the HTTP snapshot reports.
    let mut canonical = Runtime::new(scenario).unwrap();
    canonical.step_n_atomic(24).unwrap();
    let (status, stepped) = send(
        &app,
        "/api/v1/simulation/step",
        Some(step_request(before["state_version"].as_u64().unwrap(), 24)),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{stepped}");
    assert_eq!(stepped["tick"], canonical.world().tick().get());
    assert_eq!(
        stepped["state_hash"],
        canonical.state_hash().unwrap(),
        "the calendar must not perturb the canonical hash"
    );
    let events = canonical.events();
    let expected: Vec<Value> = events[events.len().saturating_sub(MAX_RECENT_EVENTS)..]
        .iter()
        .map(|event| serde_json::to_value(event).unwrap())
        .collect();
    assert_eq!(stepped["events"], json!(expected));
    assert_eq!(
        stepped["scenario"]["clock"],
        json!({"day": 2, "hour": 0, "tick_in_hour": 0})
    );
    assert_eq!(
        stepped["scenario"]["calendar"],
        before["scenario"]["calendar"]
    );
}

/// A reset rebuilds the scenario at tick zero; the calendar survives unchanged
/// and the clock restarts at its epoch, still without touching a canonical hash
/// that the runtime itself owns.
#[tokio::test]
async fn reset_keeps_the_calendar_configuration_and_returns_the_clock_to_its_epoch() {
    let app = app();
    let before = snapshot(&app).await;
    let reset = json!({
        "schema_version": 1,
        "request_id": "calendar-reset",
        "expected_instance_id": before["instance_id"],
        "expected_state_version": before["state_version"],
        "seed": 77
    });
    let (status, after) = send(&app, "/api/v1/simulation/reset", Some(reset)).await;
    assert_eq!(status, StatusCode::OK, "{after}");
    assert_eq!(
        after["scenario"]["calendar"],
        before["scenario"]["calendar"]
    );
    assert_eq!(
        after["scenario"]["clock"],
        json!({"day": 1, "hour": 0, "tick_in_hour": 0})
    );
    assert_eq!(after["world"]["tick"], 0);
    assert_eq!(after["tick"], 0);
}
