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

#[test]
fn export_budgets_are_explicit_and_checked_before_serving() {
    assert!(
        ServerConfig::new(8080, "test", None)
            .unwrap()
            .with_export_limits(0, 1024)
            .is_err()
    );
    assert!(
        ServerConfig::new(8080, "test", None)
            .unwrap()
            .with_export_limits(1024, 100)
            .is_err()
    );
    let config = ServerConfig::new(8080, "test", None)
        .unwrap()
        .with_export_limits(1, 1024)
        .unwrap();
    let result = build_app(
        Fake {
            tick: 0,
            running: false,
            seed: 7,
            speed: 1,
        },
        config,
    );
    assert!(matches!(result, Err(error) if error.code == "SNAPSHOT_TOO_LARGE"));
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

#[tokio::test]
async fn step_retry_and_conflict_are_atomic() {
    let (app, _) = app();
    let (_, initial) = send(&app, "/api/v1/simulation/state", None).await;
    assert_eq!(initial["tick"], 0);
    let mut body = control("step", 0);
    body["ticks"] = json!(3);
    let (status, first) = send(&app, "/api/v1/simulation/step", Some(body.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["tick"], 3);
    assert_eq!(first["state_version"], 1);
    let (_, _) = send(&app, "/api/v1/simulation/pause", Some(control("pause", 1))).await;
    assert_eq!(
        send(&app, "/api/v1/simulation/step", Some(body.clone()))
            .await
            .1,
        first
    );
    body["ticks"] = json!(4);
    assert_eq!(
        send(&app, "/api/v1/simulation/step", Some(body)).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        send(&app, "/api/v1/simulation/pause", Some(control("stale", 0)))
            .await
            .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        send(&app, "/api/v1/simulation/state", None).await.1["tick"],
        3
    );
}

#[tokio::test]
async fn host_origin_and_json_fail_closed() {
    let (app, _) = app();
    for (host, origin) in [
        ("evil:8080", None),
        ("localhost:8080", Some("null")),
        ("localhost:8080", Some("http://evil:8080")),
    ] {
        let mut req = Request::builder()
            .uri("/api/v1/simulation/state")
            .header("host", host);
        if let Some(origin) = origin {
            req = req.header("origin", origin);
        }
        let response = app
            .clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
    for extra in [
        json!({"ticks":null}),
        json!({"unknown":true}),
        json!({"ticks":0}),
        json!({"ticks":101}),
    ] {
        let mut body = control("invalid", 0);
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let (status, error) = send(&app, "/api/v1/simulation/step", Some(body)).await;
        assert!(status.is_client_error());
        assert!(error["error"]["code"].is_string());
    }
    assert!(ServerConfig::new(8080, "id", Some("0.0.0.0".parse().unwrap())).is_err());
}

async fn raw(
    app: &axum::Router,
    route: &str,
    body: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method("POST")
        .uri(route)
        .header("host", "localhost:8080");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&body).expect("Every API error must be JSON"),
    )
}

#[tokio::test]
async fn request_headers_body_limits_and_schema_are_strict() {
    let (app, _) = app();
    let valid = control("id", 0).to_string();
    let json_headers = [("content-type", "application/json"), ("x-fde-lab", "1")];
    for headers in [
        vec![],
        vec![("content-type", "application/json")],
        vec![("content-type", "text/plain"), ("x-fde-lab", "1")],
        vec![
            ("content-type", "application/json"),
            ("x-fde-lab", "1"),
            ("x-fde-lab", "1"),
        ],
        vec![
            ("content-type", "application/json"),
            ("x-fde-lab", "1"),
            ("sec-fetch-site", "cross-site"),
        ],
    ] {
        assert!(
            raw(&app, "/api/v1/simulation/start", &valid, &headers)
                .await
                .0
                .is_client_error()
        );
    }
    for body in [
        "{".to_owned(),
        valid.replace("\"schema_version\":1", "\"schema_version\":2"),
        valid.replace(
            "\"schema_version\":1",
            "\"schema_version\":1,\"schema_version\":1",
        ),
    ] {
        assert_eq!(
            raw(&app, "/api/v1/simulation/start", &body, &json_headers)
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        raw(
            &app,
            "/api/v1/simulation/start",
            &"x".repeat(65 * 1024),
            &json_headers
        )
        .await
        .0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert_eq!(
        raw(&app, "/api/v1/simulation/state", &valid, &json_headers)
            .await
            .0,
        StatusCode::METHOD_NOT_ALLOWED
    );
    assert_eq!(
        send(&app, "/api/v1/not-a-file.json", None).await.0,
        StatusCode::NOT_FOUND
    );
    for (name, value) in [
        ("host", "localhost:8080"),
        ("origin", "http://localhost:8080"),
    ] {
        let mut req = Request::builder()
            .uri("/api/v1/simulation/state")
            .header("host", "localhost:8080");
        if name == "origin" {
            req = req.header(name, value);
        }
        req = req.header(name, value);
        assert_eq!(
            app.clone()
                .oneshot(req.body(Body::empty()).unwrap())
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        send(&app, "/api/v1/simulation/state", None).await.1["state_version"],
        0
    );
}

#[tokio::test]
async fn reset_rotates_epoch_for_get_and_sse_without_reapplying_old_requests() {
    use futures_util::StreamExt;
    let (app, handle) = app();
    let mut step = control("epoch-step", 0);
    step["ticks"] = json!(5);
    let (status, stepped) = send(&app, "/api/v1/simulation/step", Some(step.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stepped["tick"], 5);
    assert_eq!(
        send(
            &app,
            "/api/v1/simulation/start",
            Some(control("epoch-start", 1))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(handle.pump_once().await.unwrap());
    let (_, before) = send(&app, "/api/v1/simulation/state", None).await;
    assert_eq!(before["tick"], 6);
    assert_eq!(before["state_version"], 3);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/stream")
                .header("host", "localhost:8080")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let mut stream = response.into_body().into_data_stream();
    assert!(
        String::from_utf8_lossy(&stream.next().await.unwrap().unwrap())
            .contains("\"state_version\":3")
    );

    let mut reset = control("epoch-reset", 3);
    reset["seed"] = json!(19);
    let (status, reset_snapshot) =
        send(&app, "/api/v1/simulation/reset", Some(reset.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(reset_snapshot["instance_id"], before["instance_id"]);
    assert_eq!(reset_snapshot["tick"], 0);
    assert_eq!(reset_snapshot["seed"], 19);
    assert_eq!(reset_snapshot["state_version"], 4);
    assert_eq!(
        send(&app, "/api/v1/simulation/state", None).await.1,
        reset_snapshot
    );
    let chunk = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let text = String::from_utf8_lossy(&chunk);
    let data = text
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .unwrap();
    let notification: Value = serde_json::from_str(data).unwrap();
    assert_eq!(notification["instance_id"], reset_snapshot["instance_id"]);
    assert_eq!(notification["state_version"], 4);

    assert_eq!(
        send(&app, "/api/v1/simulation/step", Some(step)).await.1,
        stepped
    );
    let (status, error) = send(
        &app,
        "/api/v1/simulation/pause",
        Some(control("old-epoch-fresh-id", 4)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "INSTANCE_CONFLICT");
    let mut next = control("new-epoch-step", 4);
    next["expected_instance_id"] = reset_snapshot["instance_id"].clone();
    next["ticks"] = json!(2);
    assert_eq!(
        send(&app, "/api/v1/simulation/step", Some(next)).await.1["tick"],
        2
    );
    let mut second = control("second-epoch-reset", 5);
    second["expected_instance_id"] = reset_snapshot["instance_id"].clone();
    second["seed"] = json!(20);
    let (status, second_snapshot) = send(&app, "/api/v1/simulation/reset", Some(second)).await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(
        second_snapshot["instance_id"],
        reset_snapshot["instance_id"]
    );
    assert_ne!(second_snapshot["instance_id"], before["instance_id"]);
    assert_eq!(second_snapshot["state_version"], 6);
    assert_eq!(second_snapshot["tick"], 0);
    assert_eq!(
        send(&app, "/api/v1/simulation/reset", Some(reset)).await.1,
        reset_snapshot
    );
    assert_eq!(
        send(&app, "/api/v1/simulation/state", None).await.1,
        second_snapshot
    );
}

#[tokio::test]
async fn reset_epoch_is_bounded_and_never_collides_with_initial_identity() {
    for initial in [format!("{}-reset-1", "a".repeat(96)), "b".repeat(128)] {
        let (app, _) = build_app(
            Fake {
                tick: 0,
                running: false,
                seed: 7,
                speed: 1,
            },
            ServerConfig::new(8080, initial.clone(), None).unwrap(),
        )
        .unwrap();
        let mut reset = control("reset-long-id", 0);
        reset["expected_instance_id"] = json!(initial);
        reset["seed"] = json!(11);
        let (status, first) = send(&app, "/api/v1/simulation/reset", Some(reset)).await;
        assert_eq!(status, StatusCode::OK);
        let identity = first["instance_id"].as_str().unwrap();
        assert_ne!(identity, initial);
        assert!(!identity.is_empty() && identity.len() <= 128 && identity.is_ascii());
        let mut reset = control("second-long-id", 1);
        reset["expected_instance_id"] = first["instance_id"].clone();
        reset["seed"] = json!(12);
        let (status, second) = send(&app, "/api/v1/simulation/reset", Some(reset)).await;
        assert_eq!(status, StatusCode::OK);
        assert_ne!(second["instance_id"], first["instance_id"]);
        assert_ne!(second["instance_id"], initial);
        assert_eq!(second["state_version"], 2);
    }
}

#[tokio::test]
async fn running_defense_bounds_reset_and_retry_after_pump() {
    let (app, handle) = app();
    assert!(!handle.pump_once().await.unwrap());
    let (_, started) = send(&app, "/api/v1/simulation/start", Some(control("start", 0))).await;
    assert_eq!(started["state_version"], 1);
    let mut step = control("step", 1);
    step["ticks"] = json!(1);
    assert_eq!(
        send(&app, "/api/v1/simulation/step", Some(step)).await.0,
        StatusCode::CONFLICT
    );
    assert!(handle.pump_once().await.unwrap());
    assert_eq!(
        send(&app, "/api/v1/simulation/start", Some(control("start", 0)))
            .await
            .1,
        started
    );
    let mut reset = control("first-reset", 2);
    reset["seed"] = json!(u32::MAX);
    let (status, reset_snapshot) =
        send(&app, "/api/v1/simulation/reset", Some(reset.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reset_snapshot["seed"], u32::MAX);
    assert_eq!(reset_snapshot["state_version"], 3);
    let mut next = control("another-step", 3);
    next["expected_instance_id"] = reset_snapshot["instance_id"].clone();
    next["ticks"] = json!(100);
    assert_eq!(
        send(&app, "/api/v1/simulation/step", Some(next)).await.1["tick"],
        100
    );
    assert_eq!(
        send(&app, "/api/v1/simulation/reset", Some(reset)).await.1,
        reset_snapshot
    );
    for extra in [
        json!({"seed":4294967296_u64}),
        json!({"seed":-1}),
        json!({"seed":1.5}),
    ] {
        let mut body = control("bad-seed", 4);
        body["expected_instance_id"] = reset_snapshot["instance_id"].clone();
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        assert_eq!(
            send(&app, "/api/v1/simulation/reset", Some(body)).await.0,
            StatusCode::BAD_REQUEST
        );
    }
    for speed in [0, 21] {
        let mut body = control("bad-speed", 4);
        body["expected_instance_id"] = reset_snapshot["instance_id"].clone();
        body["ticks_per_second"] = json!(speed);
        assert_eq!(
            send(&app, "/api/v1/simulation/speed", Some(body)).await.0,
            StatusCode::BAD_REQUEST
        );
    }
    let mut speed = control("speed", 4);
    speed["expected_instance_id"] = reset_snapshot["instance_id"].clone();
    speed["ticks_per_second"] = json!(20);
    assert_eq!(
        send(&app, "/api/v1/simulation/speed", Some(speed)).await.1["speed_ticks_per_second"],
        20
    );
    assert_eq!(
        send(&app, "/api/v1/simulation/state", None).await.1["tick"],
        100
    );
}

#[tokio::test]
async fn history_is_bounded_without_evicting_reset_identity() {
    let (app, _) = app();
    let mut reset = control("first", 0);
    reset["seed"] = json!(42);
    let (_, original) = send(&app, "/api/v1/simulation/reset", Some(reset.clone())).await;
    for version in 1..fde_server::MAX_CONTROL_HISTORY as u64 {
        let mut body = control(&format!("p{version}"), version);
        body["expected_instance_id"] = original["instance_id"].clone();
        let (status, _) = send(&app, "/api/v1/simulation/pause", Some(body)).await;
        assert_eq!(status, StatusCode::OK);
    }
    let mut overflow = control("overflow", 4096);
    overflow["expected_instance_id"] = original["instance_id"].clone();
    let (status, body) = send(&app, "/api/v1/simulation/start", Some(overflow)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "CONTROL_HISTORY_FULL");
    assert_eq!(
        send(&app, "/api/v1/simulation/reset", Some(reset)).await.1,
        original
    );
    assert_eq!(
        send(&app, "/api/v1/simulation/state", None).await.1["state_version"],
        4096
    );
}

#[tokio::test]
async fn sse_lag_resynchronizes_and_get_remains_authoritative() {
    use futures_util::StreamExt;
    let (app, handle) = app();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/stream")
                .header("host", "localhost:8080")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "text/event-stream");
    let mut stream = response.into_body().into_data_stream();
    let initial = stream.next().await.unwrap().unwrap();
    assert!(String::from_utf8_lossy(&initial).contains("\"state_version\":0"));
    send(&app, "/api/v1/simulation/start", Some(control("start", 0))).await;
    for _ in 0..70 {
        handle.pump_once().await.unwrap();
    }
    let notification = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let text = String::from_utf8_lossy(&notification);
    assert!(text.contains("\"resync\":true"), "{text}");
    assert!(text.contains("\"state_version\":71"), "{text}");
    assert!(!text.contains("world"));
    let snapshot = send(&app, "/api/v1/simulation/state", None).await.1;
    assert_eq!(snapshot["tick"], 70);
    assert_eq!(snapshot["world"]["counter"], 70);
}

#[tokio::test]
async fn static_root_is_opt_in_confined_and_read_only() {
    let root = std::path::PathBuf::from(format!(
        "/tmp/opencode/fde-server-static-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::create_dir_all(root.join("api")).unwrap();
    std::fs::write(root.join("api/index.html"), "must not be served").unwrap();
    std::fs::write(root.join("index.html"), "test index").unwrap();
    std::fs::write(root.join("assets/app.js"), "test asset").unwrap();
    std::fs::write(root.join("replay.json"), "{}").unwrap();
    std::os::unix::fs::symlink("/etc/passwd", root.join("escape.json")).unwrap();
    std::os::unix::fs::symlink("/etc", root.join("assets/escape")).unwrap();
    let config = ServerConfig::new(8080, "test-instance", None)
        .unwrap()
        .with_static_root(root.clone())
        .unwrap();
    let (app, _) = build_app(
        Fake {
            tick: 0,
            running: false,
            seed: 7,
            speed: 1,
        },
        config,
    )
    .unwrap();
    for path in ["/", "/assets/app.js", "/replay.json"] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(path)
                    .header("host", "localhost:8080")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
    for path in [
        "/%2e%2e/etc/passwd",
        "//etc/passwd",
        "/assets/%2e%2e/index.html",
        "/.hidden.json",
        "/escape.json",
        "/assets/escape/passwd",
        "/assets/",
        "/%ff.json",
        "/%252e%252e/index.html",
        "/api/index.html",
        "/%61pi/index.html",
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(path)
                    .header("host", "localhost:8080")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(response.status().is_client_error(), "{path}");
    }
    assert_eq!(
        raw(
            &app,
            "/index.html",
            "{}",
            &[("content-type", "application/json"), ("x-fde-lab", "1")]
        )
        .await
        .0,
        StatusCode::METHOD_NOT_ALLOWED
    );
    // Remove only the exact test-created files; no recursive deletion.
    for path in [
        "index.html",
        "assets/app.js",
        "replay.json",
        "escape.json",
        "assets/escape",
        "api/index.html",
    ] {
        std::fs::remove_file(root.join(path)).unwrap();
    }
    std::fs::remove_dir(root.join("assets")).unwrap();
    std::fs::remove_dir(root.join("api")).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[tokio::test]
async fn failed_export_faults_closed_and_cannot_reapply_a_control() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    struct Faulty {
        inner: Fake,
        controls: Arc<AtomicUsize>,
    }
    impl LabBackend for Faulty {
        fn snapshot(&self) -> Result<BackendSnapshot, BackendError> {
            if self.controls.load(Ordering::SeqCst) > 1 {
                Err(BackendError::new("EXPORT_FAILED", "Public diagnostic"))
            } else {
                self.inner.snapshot()
            }
        }
        fn apply_control(&mut self, _: Control) -> Result<(), BackendError> {
            self.controls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        fn pump(&mut self) -> Result<bool, BackendError> {
            self.inner.pump()
        }
    }
    let count = Arc::new(AtomicUsize::new(0));
    let (app, handle) = build_app(
        Faulty {
            inner: Fake {
                tick: 0,
                running: false,
                seed: 7,
                speed: 1,
            },
            controls: count.clone(),
        },
        ServerConfig::new(8080, "test-instance", None).unwrap(),
    )
    .unwrap();
    let cached_body = control("cached", 0);
    let (cached_status, cached) =
        send(&app, "/api/v1/simulation/pause", Some(cached_body.clone())).await;
    assert_eq!(cached_status, StatusCode::OK);
    let body = control("failure", 1);
    let (status, error) = send(&app, "/api/v1/simulation/start", Some(body.clone())).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["code"], "EXPORT_FAILED");
    assert_eq!(
        send(&app, "/api/v1/simulation/start", Some(body)).await.1["error"]["code"],
        "BACKEND_UNAVAILABLE"
    );
    assert_eq!(
        send(&app, "/api/v1/simulation/pause", Some(cached_body))
            .await
            .1,
        cached
    );
    assert_eq!(count.load(Ordering::SeqCst), 2);
    assert!(handle.snapshot().await.is_err());
    assert!(handle.pump_once().await.is_err());
}

#[tokio::test]
async fn profiler_controls_map_to_backend_and_do_not_advance_tick() {
    use std::sync::{Arc, Mutex};
    struct Recorded {
        inner: Fake,
        controls: Arc<Mutex<Vec<Control>>>,
    }
    impl LabBackend for Recorded {
        fn snapshot(&self) -> Result<BackendSnapshot, BackendError> {
            self.inner.snapshot()
        }
        fn apply_control(&mut self, control: Control) -> Result<(), BackendError> {
            self.controls.lock().unwrap().push(control);
            Ok(())
        }
        fn pump(&mut self) -> Result<bool, BackendError> {
            self.inner.pump()
        }
    }
    let controls = Arc::new(Mutex::new(Vec::new()));
    let (app, _) = build_app(
        Recorded {
            inner: Fake {
                tick: 0,
                running: false,
                seed: 7,
                speed: 1,
            },
            controls: controls.clone(),
        },
        ServerConfig::new(8080, "test-instance", None).unwrap(),
    )
    .unwrap();
    let mut body = control("enable", 0);
    body["enabled"] = json!(true);
    assert_eq!(
        send(&app, "/api/v1/simulation/profiler", Some(body))
            .await
            .0,
        StatusCode::OK
    );
    let (_, snapshot) = send(
        &app,
        "/api/v1/simulation/profiler/reset",
        Some(control("clear", 1)),
    )
    .await;
    assert_eq!(snapshot["tick"], 0);
    assert_eq!(snapshot["state_version"], 2);
    assert_eq!(
        *controls.lock().unwrap(),
        vec![Control::Profiler { enabled: true }, Control::ProfilerReset]
    );
}

async fn encoded(
    app: &axum::Router,
    route: &str,
    body: Option<Value>,
) -> (StatusCode, Vec<u8>, Value) {
    let mut req = Request::builder()
        .uri(route)
        .header("host", "localhost:8080");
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
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .unwrap()
        .to_vec();
    let json = serde_json::from_slice(&bytes).unwrap();
    (status, bytes, json)
}

#[tokio::test]
async fn transport_profile_measures_previous_encoding_bytes_and_skips_disabled_and_cached_work() {
    let (app, handle) = app();
    let (_, initial) = send(&app, "/api/v1/simulation/state", None).await;
    assert_eq!(initial["transport_profiler"]["enabled"], false);
    assert_eq!(initial["transport_profiler"]["capacity"], 256);
    assert_eq!(initial["transport_profiler"]["retained"], 0);
    assert_eq!(initial["transport_profiler"]["process_metrics"], false);
    assert_eq!(initial["transport_profiler"]["process"], Value::Null);
    let mut enable = control("transport-on", 0);
    enable["enabled"] = json!(true);
    let (status, original_bytes, original) =
        encoded(&app, "/api/v1/simulation/profiler", Some(enable.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(original["transport_profiler"]["enabled"], true);
    assert_eq!(original["transport_profiler"]["retained"], 0);
    let (_, first_get_bytes, first_get) = encoded(&app, "/api/v1/simulation/state", None).await;
    let profile = &first_get["transport_profiler"];
    assert_eq!(profile["retained"], 1);
    assert_eq!(profile["samples"][0]["phase"], "transport.snapshot_encode");
    assert_eq!(profile["samples"][0]["tick"], 0);
    assert_eq!(profile["samples"][0]["work_items"], original_bytes.len());
    assert!(profile["phases"]["transport.snapshot_encode"]["total_elapsed_ns"].is_u64());
    assert_eq!(
        profile["phases"]["transport.snapshot_encode"]["work_items"],
        original_bytes.len()
    );
    let (_, second_get) = send(&app, "/api/v1/simulation/state", None).await;
    assert_eq!(second_get["transport_profiler"]["retained"], 2);
    assert_eq!(
        second_get["transport_profiler"]["samples"][1]["work_items"],
        first_get_bytes.len()
    );
    let before_cache = serde_json::to_value(handle.snapshot().await.unwrap()).unwrap();
    let (status, retry_bytes, retry) =
        encoded(&app, "/api/v1/simulation/profiler", Some(enable.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(retry_bytes, original_bytes);
    assert_eq!(retry, original);
    let after_cache = serde_json::to_value(handle.snapshot().await.unwrap()).unwrap();
    assert_eq!(
        after_cache["transport_profiler"],
        before_cache["transport_profiler"]
    );
    let retained_samples = before_cache["transport_profiler"]["samples"].clone();
    let mut disable = control("transport-off", 1);
    disable["enabled"] = json!(false);
    let (_, disabled) = send(&app, "/api/v1/simulation/profiler", Some(disable)).await;
    assert_eq!(disabled["transport_profiler"]["enabled"], false);
    assert_eq!(disabled["transport_profiler"]["samples"], retained_samples);
    for snapshot in [&original, &first_get, &second_get, &disabled] {
        assert_eq!(snapshot["world"], initial["world"]);
        assert_eq!(snapshot["events"], initial["events"]);
        assert_eq!(snapshot["state_hash"], initial["state_hash"]);
    }
    assert_eq!(
        send(
            &app,
            "/api/v1/simulation/start",
            Some(control("disabled-start", 2))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(handle.pump_once().await.unwrap());
    assert_eq!(
        send(
            &app,
            "/api/v1/simulation/pause",
            Some(control("disabled-pause", 4))
        )
        .await
        .0,
        StatusCode::OK
    );
    let (_, disabled_get) = send(&app, "/api/v1/simulation/state", None).await;
    assert_eq!(
        disabled_get["transport_profiler"]["samples"],
        retained_samples
    );
    let mut reenable = control("transport-back-on", 5);
    reenable["enabled"] = json!(true);
    assert_eq!(
        send(&app, "/api/v1/simulation/profiler", Some(reenable))
            .await
            .0,
        StatusCode::OK
    );
    let (status, reset_bytes, reset) = encoded(
        &app,
        "/api/v1/simulation/profiler/reset",
        Some(control("transport-clear", 6)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reset["transport_profiler"]["retained"], 0);
    assert_eq!(reset["transport_profiler"]["enabled"], true);
    let (_, after_reset) = send(&app, "/api/v1/simulation/state", None).await;
    assert_eq!(after_reset["transport_profiler"]["retained"], 1);
    assert_eq!(
        after_reset["transport_profiler"]["samples"][0]["work_items"],
        reset_bytes.len()
    );
    for _ in 0..260 {
        assert_eq!(
            send(&app, "/api/v1/simulation/state", None).await.0,
            StatusCode::OK
        );
    }
    let before_world_reset = serde_json::to_value(handle.snapshot().await.unwrap()).unwrap();
    assert_eq!(before_world_reset["transport_profiler"]["retained"], 256);
    assert!(
        before_world_reset["transport_profiler"]["dropped"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert_eq!(
        before_world_reset["transport_profiler"]["process_metrics"],
        false
    );
    assert_eq!(
        before_world_reset["transport_profiler"]["process"],
        Value::Null
    );
    let mut world_reset = control("profiled-world-reset", 7);
    world_reset["seed"] = json!(25);
    let (status, reset_world) = send(&app, "/api/v1/simulation/reset", Some(world_reset)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        reset_world["transport_profiler"],
        before_world_reset["transport_profiler"]
    );
    assert_eq!(
        encoded(&app, "/api/v1/simulation/profiler", Some(enable))
            .await
            .1,
        original_bytes
    );
}
