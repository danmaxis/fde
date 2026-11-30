//! Real child-process acceptance tests. Unique fixtures remain in /tmp/opencode
//! for inspection; no repository files or preexisting user files are removed.
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

#[test]
fn population_is_configurable_and_preserved_in_snapshot_and_replay() {
    let snapshot = path("population-snapshot");
    let log = path("population-log");
    success(&[
        "run",
        "--population",
        "101",
        "--ticks",
        "0",
        "--save",
        snapshot.to_str().unwrap(),
        "--export-input-log",
        log.to_str().unwrap(),
    ]);
    let save: Value = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    assert_eq!(
        save["scenario"]["world"]["people"]
            .as_object()
            .unwrap()
            .len(),
        101
    );
    assert_eq!(save["scenario"]["laboratory_options"]["population"], 101);
    let resumed = success(&[
        "resume",
        "--snapshot",
        snapshot.to_str().unwrap(),
        "--ticks",
        "0",
    ]);
    same(
        &resumed,
        &success(&["replay", "--input-log", log.to_str().unwrap()]),
    );
    failure(&["run", "--population", "0", "--ticks", "0"], "population");
    failure(
        &[
            "resume",
            "--snapshot",
            snapshot.to_str().unwrap(),
            "--population",
            "30",
        ],
        "population",
    );
    failure(
        &[
            "run",
            "--population",
            "101",
            "--max-people",
            "100",
            "--ticks",
            "0",
        ],
        "LimitExceeded",
    );
}

#[test]
fn spatial_laboratory_is_explicit_and_replays_without_any_map_dependency() {
    let snapshot = path("spatial-snapshot");
    success(&[
        "run",
        "--spatial",
        "--population",
        "2",
        "--ticks",
        "1",
        "--save",
        snapshot.to_str().unwrap(),
    ]);
    let save: Value = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    assert_eq!(
        save["scenario"]["world"]["movement"]["positions"]["2"]["known_at"],
        1
    );
    let resumed = success(&[
        "resume",
        "--snapshot",
        snapshot.to_str().unwrap(),
        "--ticks",
        "1",
    ]);
    same(
        &resumed,
        &success(&["run", "--spatial", "--population", "2", "--ticks", "2"]),
    );
}

#[test]
fn laboratory_kind_selects_the_scarcity_fixture_and_replays() {
    let snapshot = path("kind-snapshot");
    let log = path("kind-log");
    success(&[
        "run",
        "--laboratory-kind",
        "fde15",
        "--population",
        "8",
        "--ticks",
        "3",
        "--save",
        snapshot.to_str().unwrap(),
        "--export-input-log",
        log.to_str().unwrap(),
    ]);
    let save: Value = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    assert_eq!(save["scenario"]["laboratory_kind"], "fde15");
    assert_eq!(
        save["scenario"]["world"]["institutions"]["organizations"]
            .as_object()
            .unwrap()
            .len(),
        3
    );
    same(
        &success(&[
            "resume",
            "--snapshot",
            snapshot.to_str().unwrap(),
            "--ticks",
            "0",
        ]),
        &success(&["replay", "--input-log", log.to_str().unwrap()]),
    );
    let fuel = success(&["run", "--laboratory-kind", "fuel_shortage", "--ticks", "1"]);
    assert_eq!(fuel["tick"], 1);
    // `standard` is the default and stays byte-identical.
    same(
        &success(&["run", "--laboratory-kind", "standard", "--ticks", "2"]),
        &success(&["run", "--ticks", "2"]),
    );
    failure(
        &["run", "--laboratory-kind", "bogus", "--ticks", "0"],
        "laboratory-kind",
    );
    failure(
        &[
            "run",
            "--laboratory-kind",
            "fde15",
            "--population",
            "4",
            "--ticks",
            "0",
        ],
        "runtime",
    );
    // The connected form accepts the host spatial flag; the runtime still
    // refuses a population below its declared cast.
    let spatial = success(&[
        "run",
        "--laboratory-kind",
        "fde15",
        "--spatial",
        "--population",
        "8",
        "--ticks",
        "1",
    ]);
    assert_eq!(spatial["tick"], 1);
    failure(
        &[
            "run",
            "--laboratory-kind",
            "fde15",
            "--spatial",
            "--population",
            "4",
            "--ticks",
            "0",
        ],
        "runtime",
    );
    failure(
        &[
            "resume",
            "--snapshot",
            snapshot.to_str().unwrap(),
            "--laboratory-kind",
            "fde15",
        ],
        "laboratory-kind",
    );
}

#[test]
fn spatial_fde15_kind_persists_matching_logical_places_and_account_locations() {
    let snapshot = path("fde15-spatial-snapshot");
    success(&[
        "run",
        "--laboratory-kind",
        "fde15",
        "--spatial",
        "--population",
        "8",
        "--ticks",
        "0",
        "--save",
        snapshot.to_str().unwrap(),
    ]);
    let save: Value = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    assert_eq!(save["scenario"]["laboratory_kind"], "fde15");
    assert_eq!(
        save["scenario"]["world"]["movement"]["positions"]["1"]["known_at"],
        1
    );
    assert_eq!(
        save["scenario"]["world"]["movement"]["positions"]["3"]["known_at"],
        2
    );
    assert_eq!(
        save["scenario"]["world"]["movement"]["positions"]["4"]["known_at"],
        3
    );
    assert_eq!(
        save["scenario"]["world"]["economy"]["accounts"]["2"]["location"],
        2
    );
    assert_eq!(
        save["scenario"]["world"]["economy"]["accounts"]["1"]["location"],
        1
    );
    assert_eq!(
        save["scenario"]["world"]["economy"]["accounts"]["3"]["location"],
        3
    );
    assert_eq!(
        save["scenario"]["world"]["institutions"]["organizations"]
            .as_object()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        save["scenario"]["world"]["movement"]["routes"]["fde15:corridor:generator-market"]["to"],
        2
    );
    let contracts = save["scenario"]["world"]["economy"]["contracts"]
        .as_object()
        .unwrap();
    assert_eq!(contracts.len(), 1);
    assert_eq!(
        contracts.values().next().unwrap()["route"]["locations"],
        serde_json::json!([1, 2])
    );
    // Separate processes continue and replay the same spatial fixture.
    let continued = path("fde15-spatial-continued");
    let log = path("fde15-spatial-log");
    success(&[
        "run",
        "--laboratory-kind",
        "fde15",
        "--spatial",
        "--population",
        "8",
        "--ticks",
        "3",
        "--save",
        continued.to_str().unwrap(),
        "--export-input-log",
        log.to_str().unwrap(),
    ]);
    same(
        &success(&[
            "resume",
            "--snapshot",
            continued.to_str().unwrap(),
            "--ticks",
            "0",
        ]),
        &success(&["replay", "--input-log", log.to_str().unwrap()]),
    );
}

#[test]
fn daily_life_kind_can_run_with_a_connected_space() {
    let output = success(&[
        "run",
        "--laboratory-kind",
        "daily_life",
        "--spatial",
        "--population",
        "8",
        "--ticks",
        "1",
    ]);
    assert_eq!(output["tick"], 1);
}
fn path(label: &str) -> PathBuf {
    PathBuf::from(format!(
        "/tmp/opencode/fde-cli-{}-{}-{label}.json",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}
fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fde-cli"))
        .args(args)
        .output()
        .expect("launch CLI")
}
fn success(args: &[&str]) -> Value {
    let out = cli(args);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("JSON stdout")
}
fn failure(args: &[&str], code: &str) {
    let out = cli(args);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(code),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn same(a: &Value, b: &Value) {
    for key in ["tick", "state_version", "state_hash", "events", "input_log"] {
        assert_eq!(a[key], b[key], "{key}");
    }
    assert_eq!(a["state_hash"].as_str().unwrap().len(), 64);
}

#[test]
fn two_independent_processes_reproduce_complete_events_and_sha256() {
    let a = success(&["run", "--seed", "42011", "--ticks", "2"]);
    let b = success(&["run", "--seed", "42011", "--ticks", "2"]);
    same(&a, &b);
    assert!(!a["events"].as_array().unwrap().is_empty());
    assert_eq!(a["profiler"], Value::Null);
}

#[test]
fn profiling_and_process_metrics_do_not_change_canonical_output_or_exports() {
    let a_save = path("plain-save");
    let b_save = path("profile-save");
    let a_log = path("plain-log");
    let b_log = path("profile-log");
    let a = success(&[
        "run",
        "--ticks",
        "1",
        "--save",
        a_save.to_str().unwrap(),
        "--export-input-log",
        a_log.to_str().unwrap(),
    ]);
    let b = success(&[
        "run",
        "--ticks",
        "1",
        "--profile",
        "--process-metrics",
        "--save",
        b_save.to_str().unwrap(),
        "--export-input-log",
        b_log.to_str().unwrap(),
    ]);
    same(&a, &b);
    assert_eq!(fs::read(a_save).unwrap(), fs::read(b_save).unwrap());
    assert_eq!(fs::read(a_log).unwrap(), fs::read(b_log).unwrap());
    assert_eq!(b["profiler"]["enabled"], true);
    assert_eq!(b["profiler"]["process_metrics"], true);
    assert!(
        b["profiler"]["phases"]["whole_tick"]["calls"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(!b["profiler"]["process"].is_null());
    let zero = success(&["run", "--ticks", "0", "--profile"]);
    assert_eq!(zero["profiler"]["retained"], 0);
    assert_eq!(zero["profiler"]["process"], Value::Null);
}

#[test]
fn snapshot_continuation_matches_uninterrupted_run_and_log_replays() {
    let snapshot = path("snapshot");
    let log = path("log");
    success(&["run", "--ticks", "1", "--save", snapshot.to_str().unwrap()]);
    let resumed = success(&[
        "resume",
        "--snapshot",
        snapshot.to_str().unwrap(),
        "--ticks",
        "1",
        "--export-input-log",
        log.to_str().unwrap(),
    ]);
    same(&resumed, &success(&["run", "--ticks", "2"]));
    same(
        &resumed,
        &success(&["replay", "--input-log", log.to_str().unwrap()]),
    );
    let profiled = success(&[
        "replay",
        "--input-log",
        log.to_str().unwrap(),
        "--profile",
        "--process-metrics",
    ]);
    same(&resumed, &profiled);
    assert_eq!(profiled["profiler"]["retained"], 0);
    assert!(profiled["profiler"]["process"].is_null());
}

#[test]
fn real_input_records_roundtrip_and_tampered_outcomes_are_rejected() {
    let mut runtime =
        fde_runtime::Runtime::new(fde_runtime::Scenario::laboratory(42011).unwrap()).unwrap();
    let command = fde_runtime::Command::new(
        "cli-fixture",
        &runtime,
        fde_runtime::CommandPayload::SetNeeds {
            revision: 1,
            config: runtime.config().needs.clone(),
        },
    );
    runtime.enqueue(command).unwrap();
    runtime.step().unwrap();
    let snapshot = path("input-snapshot");
    let log = path("input-log");
    fs::write(&snapshot, runtime.save_json().unwrap()).unwrap();
    let resumed = success(&[
        "resume",
        "--snapshot",
        snapshot.to_str().unwrap(),
        "--ticks",
        "0",
        "--export-input-log",
        log.to_str().unwrap(),
    ]);
    assert_eq!(resumed["input_log"].as_array().unwrap().len(), 1);
    same(
        &resumed,
        &success(&["replay", "--input-log", log.to_str().unwrap()]),
    );
    let mut value: Value = serde_json::from_slice(&fs::read(&log).unwrap()).unwrap();
    value["inputs"][0]["outcome"]["reason"] = json!("invalid_input");
    let tampered = path("tampered-outcome");
    let save = path("must-not-save");
    fs::write(&tampered, serde_json::to_vec(&value).unwrap()).unwrap();
    failure(
        &[
            "replay",
            "--input-log",
            tampered.to_str().unwrap(),
            "--save",
            save.to_str().unwrap(),
        ],
        "validation",
    );
    assert!(!save.exists());
}

#[test]
fn malformed_tampered_and_oversized_inputs_never_write_outputs() {
    let input = path("bad-input");
    let save = path("bad-output");
    fs::write(&input, b"not JSON").unwrap();
    failure(
        &[
            "resume",
            "--snapshot",
            input.to_str().unwrap(),
            "--save",
            save.to_str().unwrap(),
        ],
        "validation",
    );
    assert!(!save.exists());
    let log = path("hash-log");
    success(&[
        "run",
        "--ticks",
        "0",
        "--export-input-log",
        log.to_str().unwrap(),
    ]);
    let mut value: Value = serde_json::from_slice(&fs::read(&log).unwrap()).unwrap();
    value["state_hash"] = json!("0".repeat(64));
    fs::write(&log, serde_json::to_vec(&value).unwrap()).unwrap();
    failure(
        &[
            "replay",
            "--input-log",
            log.to_str().unwrap(),
            "--save",
            save.to_str().unwrap(),
        ],
        "validation",
    );
    assert!(!save.exists());
    // A huge target must be rejected by the runtime's configuration boundary,
    // never drive a caller-controlled unbounded replay loop.
    value["tick"] = json!(u64::MAX);
    fs::write(&log, serde_json::to_vec(&value).unwrap()).unwrap();
    failure(
        &[
            "replay",
            "--input-log",
            log.to_str().unwrap(),
            "--save",
            save.to_str().unwrap(),
        ],
        "validation",
    );
    assert!(!save.exists());
    let snapshot = path("tampered-snapshot");
    success(&["run", "--ticks", "0", "--save", snapshot.to_str().unwrap()]);
    let mut snapshot_value: Value = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    snapshot_value["state_hash"] = json!("0".repeat(64));
    fs::write(&snapshot, serde_json::to_vec(&snapshot_value).unwrap()).unwrap();
    failure(
        &[
            "resume",
            "--snapshot",
            snapshot.to_str().unwrap(),
            "--save",
            save.to_str().unwrap(),
        ],
        "validation",
    );
    assert!(!save.exists());
    let huge = path("oversized");
    fs::File::create(&huge)
        .unwrap()
        .set_len(128 * 1024 * 1024 + 1)
        .unwrap();
    failure(
        &[
            "resume",
            "--snapshot",
            huge.to_str().unwrap(),
            "--save",
            save.to_str().unwrap(),
        ],
        "input_too_large",
    );
    assert!(!save.exists());
}

#[test]
fn help_and_invalid_arguments_are_handled_before_runtime_or_files() {
    let help = cli(&["--help"]);
    assert!(help.status.success());
    let help = String::from_utf8(help.stdout).unwrap();
    for text in [
        "run",
        "resume",
        "replay",
        "42011",
        "240",
        "--process-metrics",
        "never overwritten",
    ] {
        assert!(help.contains(text), "{text}");
    }
    for args in [
        vec![],
        vec!["wat"],
        vec!["run", "--unknown"],
        vec!["run", "--seed"],
        vec!["run", "--ticks", "241"],
        vec!["run", "--ticks", "-1"],
        vec!["run", "--seed", "4294967296"],
        vec!["run", "--seed", "1", "--seed", "2"],
        vec!["run", "--profile", "--profile"],
        vec!["run", "--process-metrics"],
        vec!["resume"],
        vec!["replay"],
        vec!["resume", "--snapshot", "/missing", "--ticks", "241"],
        vec!["replay", "--input-log", "/missing", "--ticks", "1"],
    ] {
        failure(&args, "usage");
    }
}

#[test]
fn existing_output_is_preserved_and_failed_batch_writes_nothing() {
    let existing = path("existing");
    fs::write(&existing, b"user data").unwrap();
    failure(
        &["run", "--ticks", "0", "--save", existing.to_str().unwrap()],
        "output",
    );
    assert_eq!(fs::read(existing).unwrap(), b"user data");
    let mut scenario = fde_runtime::Scenario::laboratory(42011).unwrap();
    scenario.config.max_ticks = 1;
    let runtime = fde_runtime::Runtime::new(scenario).unwrap();
    let snapshot = path("limited");
    let save = path("failed-batch");
    fs::write(&snapshot, runtime.save_json().unwrap()).unwrap();
    failure(
        &[
            "resume",
            "--snapshot",
            snapshot.to_str().unwrap(),
            "--ticks",
            "2",
            "--save",
            save.to_str().unwrap(),
        ],
        "runtime",
    );
    assert!(!save.exists());
}

#[test]
fn daily_life_planner_kind_runs_pipeline_v2_and_replays() {
    let help = String::from_utf8(cli(&["--help"]).stdout).unwrap();
    assert!(help.contains("daily_life_planner"), "{help}");
    let snapshot = path("daily-planner-snapshot");
    let log = path("daily-planner-log");
    // The connected space is implied, as for daily_life.
    let run = success(&[
        "run",
        "--laboratory-kind",
        "daily_life_planner",
        "--population",
        "8",
        "--ticks",
        "4",
        "--save",
        snapshot.to_str().unwrap(),
        "--export-input-log",
        log.to_str().unwrap(),
    ]);
    let save: Value = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    assert_eq!(save["scenario"]["laboratory_kind"], "daily_life_planner");
    assert_eq!(save["canonical"]["pipeline_version"], 2);
    assert_eq!(
        save["scenario"]["config"]["planner"]["lanes"][0]["id"],
        "food-generator-market"
    );
    same(
        &run,
        &success(&["replay", "--input-log", log.to_str().unwrap()]),
    );
}

#[test]
fn the_regime_kinds_declare_their_table_and_replay() {
    let help = String::from_utf8(cli(&["--help"]).stdout).unwrap();
    for (kind, measures, issuer) in [
        ("daily_life_regional_flexible", vec!["defer_wages"], false),
        (
            "daily_life_regional_resolute",
            vec!["rescue", "defer_wages"],
            true,
        ),
        (
            "daily_life_circulation_flexible",
            vec!["defer_wages"],
            false,
        ),
        (
            "daily_life_circulation_resolute",
            vec!["rescue", "defer_wages"],
            true,
        ),
    ] {
        assert!(help.contains(kind), "{help}");
        let snapshot = path(&format!("{kind}-snapshot"));
        let log = path(&format!("{kind}-log"));
        let run = success(&[
            "run",
            "--laboratory-kind",
            kind,
            "--population",
            "8",
            "--ticks",
            "4",
            "--save",
            snapshot.to_str().unwrap(),
            "--export-input-log",
            log.to_str().unwrap(),
        ]);
        let save: Value = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
        assert_eq!(save["scenario"]["laboratory_kind"], kind);
        let employers = save["scenario"]["config"]["regime"]["employers"]
            .as_array()
            .unwrap();
        let market = employers.iter().find(|e| e["id"] == "market").unwrap();
        let kinds: Vec<_> = market["measures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["kind"].as_str().unwrap())
            .collect();
        // Slice 20: the circulation kinds bound the work an employer buys,
        // and the flexible one defers through that bound, not a measure.
        let over_limit = &market["work_bound"]["over_limit"]["kind"];
        match kind {
            "daily_life_circulation_flexible" => {
                assert!(kinds.is_empty(), "{kinds:?}");
                assert_eq!(over_limit, "defer");
            }
            "daily_life_circulation_resolute" => {
                assert_eq!(kinds, measures);
                assert_eq!(over_limit, "refuse");
            }
            _ => {
                assert_eq!(kinds, measures);
                assert!(market.get("work_bound").is_none());
            }
        }
        assert_eq!(
            save["scenario"]["world"].get("issuer_journal").is_some(),
            issuer
        );
        same(
            &run,
            &success(&["replay", "--input-log", log.to_str().unwrap()]),
        );
    }
}

#[test]
fn daily_life_regional_kind_declares_prices_and_replays() {
    let help = String::from_utf8(cli(&["--help"]).stdout).unwrap();
    assert!(help.contains("daily_life_regional"), "{help}");
    let snapshot = path("daily-regional-snapshot");
    let log = path("daily-regional-log");
    // The connected space is implied, as for daily_life.
    let run = success(&[
        "run",
        "--laboratory-kind",
        "daily_life_regional",
        "--population",
        "8",
        "--ticks",
        "4",
        "--save",
        snapshot.to_str().unwrap(),
        "--export-input-log",
        log.to_str().unwrap(),
    ]);
    let save: Value = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    assert_eq!(save["scenario"]["laboratory_kind"], "daily_life_regional");
    assert_eq!(save["canonical"]["pipeline_version"], 2);
    let markets = save["scenario"]["config"]["prices"]["markets"]
        .as_array()
        .unwrap();
    let ids: Vec<_> = markets.iter().map(|m| m["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["court", "generator", "market"]);
    same(
        &run,
        &success(&["replay", "--input-log", log.to_str().unwrap()]),
    );
}
