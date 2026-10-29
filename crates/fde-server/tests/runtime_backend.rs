use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_runtime::{Runtime, Scenario};
use fde_server::{Control, LabBackend, MAX_RECENT_EVENTS, RuntimeBackend, ServerConfig, build_app};
use serde_json::{Value, json};
use tower::ServiceExt;

fn request(id: &str, version: u64) -> Value {
    json!({"schema_version":1,"request_id":id,"expected_instance_id":"real-test","expected_state_version":version})
}
async fn send(app: &axum::Router, route: &str, body: Option<Value>) -> (StatusCode, Value) {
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
fn expected_events(runtime: &Runtime) -> Vec<Value> {
    let events = runtime.events();
    events[events.len().saturating_sub(MAX_RECENT_EVENTS)..]
        .iter()
        .map(|event| serde_json::to_value(event).unwrap())
        .collect()
}

#[tokio::test]
async fn population_reset_is_atomic_and_rotates_instance_identity() {
    let (app, _) = build_app(
        RuntimeBackend::new(Scenario::laboratory(42).unwrap()).unwrap(),
        ServerConfig::new(8080, "real-test", None).unwrap(),
    )
    .unwrap();
    let (_, before) = send(&app, "/api/v1/simulation/state", None).await;
    let mut reset = request("resize", 0);
    reset["seed"] = json!(77);
    reset["population"] = json!(101);
    let (status, after) = send(&app, "/api/v1/simulation/reset", Some(reset.clone())).await;
    assert_eq!(status, StatusCode::OK, "{after}");
    assert_ne!(before["instance_id"], after["instance_id"]);
    assert_eq!(after["world"]["people"].as_object().unwrap().len(), 101);
    assert_eq!(after["scenario"]["population"], 101);
    assert_eq!(
        send(&app, "/api/v1/simulation/reset", Some(reset)).await.1,
        after
    );
    let mut invalid = request(
        "invalid-population",
        after["state_version"].as_u64().unwrap(),
    );
    invalid["expected_instance_id"] = after["instance_id"].clone();
    invalid["seed"] = json!(88);
    invalid["population"] = json!(0);
    assert_eq!(
        send(&app, "/api/v1/simulation/reset", Some(invalid))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(send(&app, "/api/v1/simulation/state", None).await.1, after);
}

#[test]
fn backend_host_limits_block_resizing_without_changing_the_snapshot() {
    use fde_runtime::{ExecutionLimits, LaboratoryOptions};
    let scenario =
        Scenario::laboratory_with_options(42, LaboratoryOptions { population: 1 }).unwrap();
    let mut backend = RuntimeBackend::new_with_limits(
        scenario,
        ExecutionLimits {
            max_people: Some(1),
            max_automated_actors: None,
        },
    )
    .unwrap();
    let before = serde_json::to_value(backend.snapshot().unwrap()).unwrap();
    assert!(
        backend
            .apply_control(Control::Reset {
                seed: 77,
                population: Some(2),
                kind: None
            })
            .is_err()
    );
    assert_eq!(
        serde_json::to_value(backend.snapshot().unwrap()).unwrap(),
        before
    );
}

#[test]
fn backend_seed_reset_respects_an_explicit_automated_actor_subset() {
    use fde_runtime::{ExecutionLimits, LaboratoryOptions};
    let mut scenario =
        Scenario::laboratory_with_options(42, LaboratoryOptions { population: 3 }).unwrap();
    scenario.config.actors.truncate(1);
    let mut backend = RuntimeBackend::new_with_limits(
        scenario,
        ExecutionLimits {
            max_people: None,
            max_automated_actors: Some(1),
        },
    )
    .unwrap();
    backend
        .apply_control(Control::Reset {
            seed: 77,
            population: None,
            kind: None,
        })
        .unwrap();
    backend
        .apply_control(Control::Reset {
            seed: 78,
            population: Some(4),
            kind: None,
        })
        .unwrap();
}

#[test]
fn server_help_exposes_population_and_optional_resource_ceilings() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_fde-server"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    for option in ["--population", "--max-people", "--max-snapshot-bytes"] {
        assert!(help.contains(option), "missing {option}");
    }
}

#[test]
fn server_help_usage_lists_every_accepted_option_and_current_scheduling() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_fde-server"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    // The synopsis starts at "Usage:" and ends before the first option description.
    let usage: String = help
        .lines()
        .skip_while(|line| !line.starts_with("Usage:"))
        .take_while(|line| !line.trim_start().starts_with("--"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(usage.starts_with("Usage:"), "usage synopsis missing");
    for option in [
        "--port",
        "--seed",
        "--population",
        "--max-people",
        "--max-snapshot-bytes",
        "--max-history-bytes",
        "--tailnet",
        "--static-root",
        "--tiled-map",
        "--laboratory-kind",
    ] {
        assert!(usage.contains(option), "usage misses {option}");
        assert!(
            help.lines()
                .any(|line| line.trim_start().starts_with(option)),
            "no description line for {option}"
        );
    }
    // Already-started travel progresses every tick; production/contracts do not.
    assert!(!help.contains("contracts/travel"), "stale travel claim");
    assert!(help.contains("travel"), "travel scheduling undocumented");
    // The audited host-command route is documented with its small subset.
    assert!(
        help.contains("simulation/command"),
        "command route undocumented"
    );
    assert!(
        help.contains("standard|fuel_shortage|fde15"),
        "laboratory kinds undocumented"
    );
}

#[test]
fn laboratory_geometry_is_an_optional_addon_and_tracks_resets() {
    use fde_runtime::LaboratoryOptions;
    let scenario =
        Scenario::laboratory_with_options(42, LaboratoryOptions { population: 1 }).unwrap();
    let expected = Runtime::new(scenario.clone()).unwrap();
    let mut backend = RuntimeBackend::new(scenario).unwrap();
    let snapshot = backend.snapshot().unwrap();
    assert_eq!(snapshot.state_hash, expected.state_hash().unwrap());
    assert_eq!(
        snapshot.scenario["map"]["cells"].as_array().unwrap().len(),
        24 * 24
    );
    assert_eq!(snapshot.scenario["map"]["quadrant_size"], 32);
    assert_eq!(snapshot.scenario["map_authority"], "geometry-only");
    backend
        .apply_control(Control::Reset {
            seed: 77,
            population: Some(2),
            kind: None,
        })
        .unwrap();
    let reset = backend.snapshot().unwrap();
    assert_eq!(reset.scenario["map"]["seed"], 77);
    assert_eq!(reset.scenario["map"]["spawns"].as_array().unwrap().len(), 2);
}

#[test]
fn imported_geometry_preserves_authored_data_across_seed_reset() {
    use fde_environment::laboratory::LabWorld;
    use fde_runtime::LaboratoryOptions;
    let scenario =
        Scenario::laboratory_with_options(42, LaboratoryOptions { population: 1 }).unwrap();
    let map =
        LabWorld::from_tiled_json(include_str!("../../../scenarios/laboratory/tiled-demo.tmj"))
            .unwrap();
    let mut backend = RuntimeBackend::new(scenario.clone())
        .unwrap()
        .with_lab_world(map.clone())
        .unwrap();
    backend
        .apply_control(Control::Reset {
            seed: 77,
            population: Some(2),
            kind: None,
        })
        .unwrap();
    assert_eq!(
        backend.snapshot().unwrap().scenario["map"],
        serde_json::to_value(map).unwrap()
    );
    assert!(
        RuntimeBackend::new(scenario)
            .unwrap()
            .with_lab_world(LabWorld::generate(42, 3).unwrap())
            .is_err()
    );
}

#[tokio::test]
async fn real_world_step_pump_stream_and_reset_match_runtime() {
    use futures_util::StreamExt;
    let scenario = Scenario::laboratory(42011).unwrap();
    let mut expected = Runtime::new(scenario.clone()).unwrap();
    let (app, handle) = build_app(
        RuntimeBackend::new(scenario).unwrap(),
        ServerConfig::new(8080, "real-test", None).unwrap(),
    )
    .unwrap();
    let (_, initial) = send(&app, "/api/v1/simulation/state", None).await;
    assert_eq!(
        initial["world"],
        serde_json::to_value(expected.world()).unwrap()
    );
    assert_eq!(initial["world"]["schema_version"], 12);
    assert_eq!(initial["world"]["people"].as_object().unwrap().len(), 30);
    assert_eq!(initial["state_hash"], expected.state_hash().unwrap());
    assert_eq!(initial["profiler"]["enabled"], false);
    assert_eq!(initial["profiler"]["process_metrics"], true);
    let mut step = request("step", 0);
    step["ticks"] = json!(1);
    let (status, stepped) = send(&app, "/api/v1/simulation/step", Some(step)).await;
    assert_eq!(status, StatusCode::OK);
    expected.step().unwrap();
    assert_eq!(stepped["tick"], 1);
    assert_eq!(
        stepped["world"],
        serde_json::to_value(expected.world()).unwrap()
    );
    assert_ne!(stepped["world"]["people"], initial["world"]["people"]);
    assert_eq!(stepped["state_hash"], expected.state_hash().unwrap());
    assert_eq!(stepped["events"], json!(expected_events(&expected)));
    assert!(!expected.events().is_empty());
    assert!(
        expected
            .events()
            .iter()
            .any(|event| event.rule_id == "people.needs.v1")
    );
    assert!(
        expected
            .events()
            .iter()
            .any(|event| event.rule_id == "world.action.v1")
    );
    assert!(
        expected
            .events()
            .iter()
            .any(|event| !event.caused_by.is_empty())
    );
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
    stream.next().await.unwrap().unwrap();
    assert_eq!(
        send(&app, "/api/v1/simulation/start", Some(request("start", 1)))
            .await
            .0,
        StatusCode::OK
    );
    assert!(handle.pump_once().await.unwrap());
    for version in [2, 3] {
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
        assert_eq!(notification["state_version"], version);
        assert_eq!(notification["instance_id"], "real-test");
    }
    expected.step().unwrap();
    expected.world().validate().unwrap();
    let (_, pumped) = send(&app, "/api/v1/simulation/state", None).await;
    assert_eq!(pumped["tick"], 2);
    assert_eq!(
        pumped["world"],
        serde_json::to_value(expected.world()).unwrap()
    );
    assert_eq!(pumped["state_hash"], expected.state_hash().unwrap());
    assert_eq!(pumped["events"], json!(expected_events(&expected)));
    assert!(pumped["events"].as_array().unwrap().len() <= MAX_RECENT_EVENTS);
    assert_eq!(
        pumped["scenario"]["event_window"]["total"],
        expected.events().len()
    );
    assert_eq!(
        pumped["scenario"]["event_window"]["omitted"],
        expected.events().len().saturating_sub(MAX_RECENT_EVENTS)
    );
    let mut reset = request("reset", 3);
    reset["seed"] = json!(99);
    let (status, reset) = send(&app, "/api/v1/simulation/reset", Some(reset)).await;
    expected.reset(99).unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_ne!(reset["instance_id"], initial["instance_id"]);
    assert_eq!(reset["tick"], 0);
    assert_eq!(reset["seed"], 99);
    assert_eq!(reset["state_version"], 4);
    assert_eq!(
        reset["world"],
        serde_json::to_value(expected.world()).unwrap()
    );
    assert_ne!(reset["world"]["people"], initial["world"]["people"]);
    assert_eq!(reset["state_hash"], expected.state_hash().unwrap());
}

#[tokio::test]
async fn later_tick_batch_failure_preserves_real_world_hash_and_transport_revision() {
    let mut scenario = Scenario::laboratory(42011).unwrap();
    scenario.config.max_ticks = 1;
    let expected = Runtime::new(scenario.clone()).unwrap();
    let (app, _) = build_app(
        RuntimeBackend::new(scenario).unwrap(),
        ServerConfig::new(8080, "real-test", None).unwrap(),
    )
    .unwrap();
    let (_, before) = send(&app, "/api/v1/simulation/state", None).await;
    let mut step = request("too-many", 0);
    step["ticks"] = json!(2);
    let (status, error) = send(&app, "/api/v1/simulation/step", Some(step)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["code"], "RUNTIME_LIMIT_EXCEEDED");
    let (_, after) = send(&app, "/api/v1/simulation/state", None).await;
    assert_eq!(after, before);
    assert_eq!(after["state_hash"], expected.state_hash().unwrap());
    assert_eq!(after["tick"], 0);
    assert_eq!(after["state_version"], 0);
    let mut step = request("within-limit", 0);
    step["ticks"] = json!(1);
    assert_eq!(
        send(&app, "/api/v1/simulation/step", Some(step)).await.1["tick"],
        1
    );
}

#[test]
fn profiling_uses_real_process_metrics_without_changing_canonical_results() {
    let scenario = Scenario::laboratory(42011).unwrap();
    let mut off = RuntimeBackend::new(scenario.clone()).unwrap();
    let mut on = RuntimeBackend::new(scenario).unwrap();
    let initial = on.snapshot().unwrap();
    on.apply_control(Control::Profiler { enabled: true })
        .unwrap();
    assert_eq!(on.snapshot().unwrap().state_hash, initial.state_hash);
    for backend in [&mut off, &mut on] {
        backend.apply_control(Control::Step { ticks: 1 }).unwrap();
    }
    let disabled = off.snapshot().unwrap();
    let enabled = on.snapshot().unwrap();
    assert_eq!(enabled.state_hash, disabled.state_hash);
    assert_eq!(enabled.world, disabled.world);
    assert_eq!(enabled.events, disabled.events);
    assert_eq!(disabled.profiler.retained, 0);
    assert!(
        enabled.profiler.enabled
            && enabled.profiler.process_metrics
            && enabled.profiler.retained > 0
    );
    let process = enabled.profiler.process.as_ref().expect(
        "Opted-in process metric reading must be explicit, including unavailable/unsupported",
    );
    if let fde_profiler::Metric::Available(rss) = process.rss_bytes {
        assert!(rss > 0);
    }
    on.apply_control(Control::Profiler { enabled: false })
        .unwrap();
    on.apply_control(Control::ProfilerReset).unwrap();
    let reset = on.snapshot().unwrap();
    assert!(!reset.profiler.enabled);
    assert_eq!(reset.profiler.retained, 0);
    assert_eq!(reset.state_hash, enabled.state_hash);
    on.apply_control(Control::Start).unwrap();
    assert_eq!(
        on.apply_control(Control::Step { ticks: 1 })
            .unwrap_err()
            .code,
        "SIMULATION_RUNNING"
    );
    assert_eq!(
        on.apply_control(Control::Speed {
            ticks_per_second: 21
        })
        .unwrap_err()
        .code,
        "INVALID_SPEED"
    );
    assert_eq!(on.snapshot().unwrap().state_hash, enabled.state_hash);
}

#[test]
fn binary_help_is_honest_and_invalid_args_fail_before_binding() {
    let binary = env!("CARGO_BIN_EXE_fde-server");
    let output = std::process::Command::new(binary)
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("API-only"));
    assert!(help.contains("--static-root"));
    assert!(help.contains("--tailnet"));
    for args in [
        vec!["--port", "0"],
        vec!["--port", "1023"],
        vec!["--tailnet", "0.0.0.0"],
        vec!["--seed", "4294967296"],
        vec!["--unknown"],
        vec!["--port", "4173", "--port", "4174"],
        vec!["--laboratory-kind", "bogus"],
        vec!["--laboratory-kind", "fde15", "--population", "4"],
    ] {
        let output = std::process::Command::new(binary)
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("fde-server:")
        );
    }
}

#[test]
fn a_spatial_scarcity_startup_reaches_binding_and_fde15_reports_the_runtime_refusal() {
    let binary = env!("CARGO_BIN_EXE_fde-server");
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let tiled = manifest.join("../../scenarios/laboratory/tiled-demo.tmj");
    // Hold a port so construction succeeds and only the bind fails: reaching
    // BIND_ERROR proves the host no longer pre-checks a scarcity kind carrying
    // authored geometry.
    let port = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port_number = port.local_addr().unwrap().port().to_string();
    let output = std::process::Command::new(binary)
        .args([
            "--laboratory-kind",
            "fuel_shortage",
            "--tiled-map",
            tiled.to_str().unwrap(),
            "--port",
            &port_number,
        ])
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!output.status.success());
    assert!(stderr.contains("BIND_ERROR"), "{stderr}");
    assert!(!stderr.contains("INVALID_ARGUMENT"), "{stderr}");
    assert!(!stderr.contains("RUNTIME_INVALID_SCENARIO"), "{stderr}");
    // FDE-15 declares no host space: that is the runtime's typed refusal, not a
    // host argument error.
    let output = std::process::Command::new(binary)
        .args([
            "--laboratory-kind",
            "fde15",
            "--tiled-map",
            tiled.to_str().unwrap(),
            "--port",
            &port_number,
        ])
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!output.status.success());
    assert!(stderr.contains("RUNTIME_INVALID_SCENARIO"), "{stderr}");
    assert!(!stderr.contains("INVALID_ARGUMENT"), "{stderr}");
}

#[tokio::test]
async fn http_profiler_controls_both_collectors_without_canonical_mutation() {
    let (app, _) = build_app(
        RuntimeBackend::new(Scenario::laboratory(42011).unwrap()).unwrap(),
        ServerConfig::new(8080, "real-test", None).unwrap(),
    )
    .unwrap();
    let (_, initial) = send(&app, "/api/v1/simulation/state", None).await;
    assert_eq!(initial["transport_profiler"]["enabled"], false);
    let mut toggle = request("collect", 0);
    toggle["enabled"] = json!(true);
    let (status, toggled) = send(&app, "/api/v1/simulation/profiler", Some(toggle)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(toggled["profiler"]["enabled"], true);
    assert_eq!(toggled["transport_profiler"]["enabled"], true);
    assert_eq!(toggled["transport_profiler"]["retained"], 0);
    let (_, measured) = send(&app, "/api/v1/simulation/state", None).await;
    assert_eq!(measured["transport_profiler"]["retained"], 1);
    assert!(
        measured["transport_profiler"]["phases"]["transport.snapshot_encode"]["work_items"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert_eq!(measured["profiler"]["process_metrics"], true);
    assert_eq!(measured["transport_profiler"]["process_metrics"], false);
    assert_eq!(measured["transport_profiler"]["process"], Value::Null);
    let (status, reset) = send(
        &app,
        "/api/v1/simulation/profiler/reset",
        Some(request("clear-collectors", 1)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reset["profiler"]["retained"], 0);
    assert_eq!(reset["transport_profiler"]["retained"], 0);
    let mut toggle = request("stop-collecting", 2);
    toggle["enabled"] = json!(false);
    let (_, disabled) = send(&app, "/api/v1/simulation/profiler", Some(toggle)).await;
    assert_eq!(disabled["profiler"]["enabled"], false);
    assert_eq!(disabled["transport_profiler"]["enabled"], false);
    let (_, final_state) = send(&app, "/api/v1/simulation/state", None).await;
    assert_eq!(
        disabled["transport_profiler"],
        final_state["transport_profiler"]
    );
    for snapshot in [&toggled, &measured, &reset, &disabled, &final_state] {
        assert_eq!(snapshot["world"], initial["world"]);
        assert_eq!(snapshot["state_hash"], initial["state_hash"]);
        assert_eq!(snapshot["events"], initial["events"]);
        assert_eq!(snapshot["tick"], 0);
        assert_eq!(snapshot["instance_id"], initial["instance_id"]);
    }
}
