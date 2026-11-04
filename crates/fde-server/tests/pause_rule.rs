//! Pause is the only control that tolerates autonomous tick advances.
//!
//! While the simulation runs, every cadence tick advances the transport
//! revision. A pause built from the last snapshot therefore often carries a
//! version that is stale by ticks alone. These tests pin the narrowed rule:
//! pause accepts a version between the last applied control (or reset) and the
//! current revision, while every other control still requires the exact
//! current version. The pre-existing `step_retry_and_conflict_are_atomic` test
//! keeps covering the stale-after-a-control conflict unchanged.

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_server::{BackendError, BackendSnapshot, Control, LabBackend, ServerConfig, build_app};
use serde_json::{Value, json};
use tower::ServiceExt;

struct Fake {
    tick: u64,
    running: bool,
    seed: u64,
    speed: u32,
}

impl LabBackend for Fake {
    fn snapshot(&self) -> Result<BackendSnapshot, BackendError> {
        Ok(BackendSnapshot {
            tick: self.tick,
            state_hash: format!("hash-{}", self.tick),
            seed: self.seed,
            running: self.running,
            speed_ticks_per_second: self.speed,
            scenario: json!({"id":"test","title":"Test"}),
            world: json!({"counter":self.tick}),
            events: vec![],
            profiler: fde_profiler::Profiler::new(Default::default())
                .unwrap()
                .snapshot(),
            tuning: fde_runtime::tuning::TuningMetadata::default(),
        })
    }

    fn apply_control(&mut self, control: Control) -> Result<(), BackendError> {
        match control {
            Control::Start => self.running = true,
            Control::Pause => self.running = false,
            Control::Step { ticks } => self.tick += u64::from(ticks),
            Control::Reset { seed, .. } => {
                self.tick = 0;
                self.seed = u64::from(seed);
                self.running = false;
            }
            Control::Speed { ticks_per_second } => self.speed = ticks_per_second,
            Control::Profiler { .. }
            | Control::ProfilerReset
            | Control::Command { .. }
            | Control::Tuning { .. } => {}
        }
        Ok(())
    }

    fn pump(&mut self) -> Result<bool, BackendError> {
        if self.running {
            self.tick += 1;
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

fn app() -> (axum::Router, fde_server::LabHandle) {
    build_app(
        Fake {
            tick: 0,
            running: false,
            seed: 7,
            speed: 1,
        },
        ServerConfig::new(8080, "test-instance", None).unwrap(),
    )
    .unwrap()
}

fn control(id: &str, version: u64) -> Value {
    json!({"schema_version":1,"request_id":id,"expected_instance_id":"test-instance","expected_state_version":version})
}

async fn send(app: &axum::Router, route: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder()
        .uri(route)
        .header("Host", "localhost:8080");
    let body = if let Some(body) = body {
        req = req
            .method("POST")
            .header("content-type", "application/json")
            .header("x-fde-lab", "1");
        Body::from(body.to_string())
    } else {
        Body::empty()
    };
    let response = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    (
        response.status(),
        serde_json::from_slice(
            &to_bytes(response.into_body(), 8 * 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap(),
    )
}

fn version(snapshot: &Value) -> u64 {
    snapshot["state_version"].as_u64().expect("state_version")
}

#[tokio::test]
async fn pause_accepts_a_version_stale_only_by_pump_ticks() {
    let (app, handle) = app();
    let (status, started) = send(&app, "/api/v1/simulation/start", Some(control("start", 0))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(version(&started), 1);
    assert_eq!(started["running"], true);

    // Autonomous ticks advance the revision without applying a control, so the
    // version the client last saw is intentionally behind the server.
    assert!(handle.pump_once().await.unwrap());
    assert!(handle.pump_once().await.unwrap());
    let current = handle.snapshot().await.unwrap();
    assert_eq!(current.backend.tick, 2);
    assert!(current.backend.running);
    assert_eq!(version(&serde_json::to_value(&current).unwrap()), 3);

    let (status, paused) = send(
        &app,
        "/api/v1/simulation/pause",
        Some(control("pause-after-ticks", version(&started))),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(paused["running"], false);
    assert_eq!(paused["tick"], 2);
    assert_eq!(version(&paused), 4);
}

#[tokio::test]
async fn pause_older_than_the_last_control_is_still_a_conflict_without_mutation() {
    let (app, handle) = app();
    let (status, started) = send(&app, "/api/v1/simulation/start", Some(control("start", 0))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(version(&started), 1);

    // A second control moves the "last applied control" marker past version 1.
    let (status, sped) = send(
        &app,
        "/api/v1/simulation/speed",
        Some({
            let mut body = control("speed", 1);
            body["ticks_per_second"] = json!(3);
            body
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(version(&sped), 2);

    assert!(handle.pump_once().await.unwrap());
    let before = handle.snapshot().await.unwrap();
    assert_eq!(before.backend.tick, 1);
    assert!(before.backend.running);
    let before_version = version(&serde_json::to_value(&before).unwrap());

    // Version 1 is within the current revision but older than the last applied
    // control, so it is not merely tick-stale: another control happened since.
    let (status, error) = send(
        &app,
        "/api/v1/simulation/pause",
        Some(control("pause-stale-control", 1)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "STATE_VERSION_CONFLICT");

    let after = handle.snapshot().await.unwrap();
    assert!(after.backend.running);
    assert_eq!(after.backend.tick, 1);
    assert_eq!(
        version(&serde_json::to_value(&after).unwrap()),
        before_version
    );
}

#[tokio::test]
async fn pause_ahead_of_the_server_is_a_conflict() {
    let (app, handle) = app();
    let (status, started) = send(&app, "/api/v1/simulation/start", Some(control("start", 0))).await;
    assert_eq!(status, StatusCode::OK);
    let ahead = version(&started) + 1;
    let (status, error) = send(
        &app,
        "/api/v1/simulation/pause",
        Some(control("pause-ahead", ahead)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "STATE_VERSION_CONFLICT");
    let after = handle.snapshot().await.unwrap();
    assert!(after.backend.running);
    assert_eq!(after.backend.tick, 0);
}

#[tokio::test]
async fn other_controls_still_require_the_exact_version_after_ticks() {
    let (app, handle) = app();
    let (status, started) = send(&app, "/api/v1/simulation/start", Some(control("start", 0))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(version(&started), 1);
    assert!(handle.pump_once().await.unwrap());

    for (route, mut body) in [
        ("/api/v1/simulation/start", control("start-stale", 1)),
        ("/api/v1/simulation/speed", control("speed-stale", 1)),
        ("/api/v1/simulation/step", control("step-stale", 1)),
    ] {
        if route.ends_with("/speed") {
            body["ticks_per_second"] = json!(2);
        }
        if route.ends_with("/step") {
            body["ticks"] = json!(1);
        }
        let (status, error) = send(&app, route, Some(body)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{route} must conflict");
        assert_eq!(error["error"]["code"], "STATE_VERSION_CONFLICT");
    }

    let after = handle.snapshot().await.unwrap();
    assert!(after.backend.running);
    assert_eq!(after.backend.tick, 1);
    assert_eq!(after.backend.speed_ticks_per_second, 1);
}
