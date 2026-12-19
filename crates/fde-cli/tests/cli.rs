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

#[test]
fn retention_flags_validation_and_archive_requirements() {
    let help = String::from_utf8(cli(&["--help"]).stdout).unwrap();
    assert!(help.contains("--seal-every"), "{help}");
    assert!(help.contains("--keep-ticks"), "{help}");
    assert!(help.contains("--archive"), "{help}");
    assert!(help.contains("verify-archive"), "{help}");

    // Both or neither
    failure(&["run", "--seal-every", "8"], "keep-ticks");
    failure(&["run", "--keep-ticks", "4"], "seal-every");

    // Range 1..=10000
    failure(
        &["run", "--seal-every", "0", "--keep-ticks", "4"],
        "seal-every",
    );
    failure(
        &["run", "--seal-every", "10001", "--keep-ticks", "4"],
        "seal-every",
    );
    failure(
        &["run", "--seal-every", "8", "--keep-ticks", "0"],
        "keep-ticks",
    );
    failure(
        &["run", "--seal-every", "8", "--keep-ticks", "10001"],
        "keep-ticks",
    );
    failure(
        &["run", "--seal-every", "abc", "--keep-ticks", "4"],
        "seal-every",
    );

    // --archive without retention is a usage error
    let archive = path("archive-usage-test");
    failure(
        &["run", "--archive", archive.to_str().unwrap()],
        "--archive",
    );

    // Inapplicable commands
    let snapshot = path("retention-inapplicable-snap");
    let log = path("retention-inapplicable-log");
    failure(
        &[
            "resume",
            "--snapshot",
            snapshot.to_str().unwrap(),
            "--seal-every",
            "8",
        ],
        "inapplicable",
    );
    failure(
        &[
            "replay",
            "--input-log",
            log.to_str().unwrap(),
            "--archive",
            archive.to_str().unwrap(),
        ],
        "inapplicable",
    );
}

#[test]
fn sealed_run_archives_segments_and_replays_identically() {
    let snapshot = path("sealed-run-snapshot");
    let log = path("sealed-run-log");
    let archive = path("sealed-run-archive");

    let run = success(&[
        "run",
        "--laboratory-kind",
        "daily_life_regional",
        "--population",
        "8",
        "--seal-every",
        "8",
        "--keep-ticks",
        "4",
        "--ticks",
        "40",
        "--save",
        snapshot.to_str().unwrap(),
        "--export-input-log",
        log.to_str().unwrap(),
        "--archive",
        archive.to_str().unwrap(),
    ]);

    // Snapshot has canonical.sealed
    let save: Value = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    let sealed = &save["canonical"]["sealed"];
    assert!(
        sealed.is_object(),
        "canonical.sealed must be present: {save:?}"
    );
    let sealed_events = sealed["events"].as_u64().unwrap();
    let sealed_digest = sealed["digest"].as_str().unwrap();
    assert_eq!(sealed["through_tick"], 36);

    // Archive has lines of JSON
    let archive_content = fs::read_to_string(&archive).unwrap();
    let lines: Vec<&str> = archive_content
        .lines()
        .filter(|l| !l.trim().is_empty())
        .collect();
    assert_eq!(lines.len(), 5); // 8, 16, 24, 32, 40
    let mut total_events = 0u64;
    for line in &lines {
        let seg: Value = serde_json::from_str(line).unwrap();
        assert_eq!(seg["first_event"], total_events);
        let count = seg["events"].as_array().unwrap().len() as u64;
        total_events += count;
    }
    assert_eq!(total_events, sealed_events);

    // Replay produces the identical output
    let replayed = success(&["replay", "--input-log", log.to_str().unwrap()]);
    same(&run, &replayed);

    // verify-archive succeeds alone
    let verified_archive = success(&["verify-archive", "--archive", archive.to_str().unwrap()]);
    assert_eq!(verified_archive["verified"], true);
    assert_eq!(verified_archive["events"], total_events);
    assert_eq!(verified_archive["digest"], sealed_digest);

    // verify-archive succeeds with matching snapshot
    let verified_snap = success(&[
        "verify-archive",
        "--archive",
        archive.to_str().unwrap(),
        "--snapshot",
        snapshot.to_str().unwrap(),
    ]);
    assert_eq!(verified_snap["verified"], true);
    assert_eq!(verified_snap["events"], total_events);
    assert_eq!(verified_snap["digest"], sealed_digest);
}

#[test]
fn verify_archive_detects_corrupted_digest_and_tampered_snapshots() {
    let snapshot = path("verify-err-snapshot");
    let log = path("verify-err-log");
    let archive = path("verify-err-archive");

    success(&[
        "run",
        "--seal-every",
        "8",
        "--keep-ticks",
        "4",
        "--ticks",
        "16",
        "--save",
        snapshot.to_str().unwrap(),
        "--export-input-log",
        log.to_str().unwrap(),
        "--archive",
        archive.to_str().unwrap(),
    ]);

    // Corrupted archive line (altered digest)
    let archive_content = fs::read_to_string(&archive).unwrap();
    let mut lines: Vec<String> = archive_content.lines().map(String::from).collect();
    let mut seg: Value = serde_json::from_str(&lines[0]).unwrap();
    seg["digest"] = json!("0000000000000000000000000000000000000000000000000000000000000000");
    lines[0] = serde_json::to_string(&seg).unwrap();
    let bad_archive = path("bad-archive");
    fs::write(&bad_archive, lines.join("\n") + "\n").unwrap();

    failure(
        &["verify-archive", "--archive", bad_archive.to_str().unwrap()],
        "validation",
    );

    // Snapshot mismatch (tampered canonical.sealed in snapshot)
    let save_content = fs::read_to_string(&snapshot).unwrap();
    let mut save: Value = serde_json::from_str(&save_content).unwrap();
    save["canonical"]["sealed"]["events"] = json!(99999);
    let bad_snapshot = path("bad-snapshot");
    fs::write(&bad_snapshot, serde_json::to_string(&save).unwrap()).unwrap();

    failure(
        &[
            "verify-archive",
            "--archive",
            archive.to_str().unwrap(),
            "--snapshot",
            bad_snapshot.to_str().unwrap(),
        ],
        "validation",
    );

    // Missing --archive flag
    failure(&["verify-archive"], "archive");
}

/// Coordinator review: an archive is a fresh chain from event 0, so an
/// existing file is preserved like every other output, never appended to.
#[test]
fn an_existing_archive_is_never_appended_to() {
    let archive = path("existing-archive");
    fs::write(&archive, b"user data").unwrap();
    failure(
        &[
            "run",
            "--seal-every",
            "2",
            "--keep-ticks",
            "1",
            "--ticks",
            "4",
            "--archive",
            archive.to_str().unwrap(),
        ],
        "output",
    );
    assert_eq!(fs::read(&archive).unwrap(), b"user data");
}

/// The server writes its archive as part files: the CLI's segment lines behind
/// one header line that states the first event and the digest the part chains
/// from. A first part verifies from event 0; a later part verifies from its
/// stated anchor, and the answer says so.
#[test]
fn verify_archive_reads_server_part_files() {
    let snapshot = path("parts-snapshot");
    let archive = path("parts-archive");
    success(&[
        "run",
        "--seal-every",
        "8",
        "--keep-ticks",
        "4",
        "--ticks",
        "40",
        "--save",
        snapshot.to_str().unwrap(),
        "--archive",
        archive.to_str().unwrap(),
    ]);
    let content = fs::read_to_string(&archive).unwrap();
    let lines: Vec<&str> = content.lines().collect();
    assert_eq!(lines.len(), 5);
    let segments: Vec<Value> = lines
        .iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let header = |part: u64, first_event: &Value, previous: &Value| {
        json!({"archive_part": {
            "schema_version": 1, "epoch": 1, "part": part,
            "first_event": first_event, "previous_digest": previous,
        }})
        .to_string()
    };
    let total: u64 = segments
        .iter()
        .map(|segment| segment["events"].as_array().unwrap().len() as u64)
        .sum();
    let last_digest = segments[4]["digest"].clone();

    // First part: a header at event 0 with no previous digest.
    let first = path("parts-first");
    fs::write(
        &first,
        format!(
            "{}\n{}\n{}\n",
            header(1, &json!(0), &Value::Null),
            lines[0],
            lines[1]
        ),
    )
    .unwrap();
    let verified = success(&["verify-archive", "--archive", first.to_str().unwrap()]);
    assert_eq!(verified["verified"], true);
    assert_eq!(verified["segments"], 2);
    assert_eq!(verified["first_event"], 0);
    assert_eq!(verified["anchor"], Value::Null);
    assert_eq!(verified["events"], segments[2]["first_event"]);

    // A later part: verified from its stated anchor, up to the snapshot.
    let second = path("parts-second");
    let second_header = header(2, &segments[2]["first_event"], &segments[1]["digest"]);
    fs::write(
        &second,
        format!(
            "{second_header}\n{}\n{}\n{}\n",
            lines[2], lines[3], lines[4]
        ),
    )
    .unwrap();
    let verified = success(&[
        "verify-archive",
        "--archive",
        second.to_str().unwrap(),
        "--snapshot",
        snapshot.to_str().unwrap(),
    ]);
    assert_eq!(verified["segments"], 3);
    assert_eq!(verified["first_event"], segments[2]["first_event"]);
    assert_eq!(verified["anchor"], segments[1]["digest"]);
    assert_eq!(verified["events"], total);
    assert_eq!(verified["digest"], last_digest);

    // Parts joined in order are the whole chain; inner headers must agree.
    let joined = path("parts-joined");
    fs::write(
        &joined,
        fs::read_to_string(&first).unwrap() + &fs::read_to_string(&second).unwrap(),
    )
    .unwrap();
    let verified = success(&["verify-archive", "--archive", joined.to_str().unwrap()]);
    assert_eq!(verified["segments"], 5);
    assert_eq!(verified["first_event"], 0);
    assert_eq!(verified["anchor"], Value::Null);
    assert_eq!(verified["digest"], last_digest);

    // The plain CLI archive still answers the same, now with its start stated.
    let verified = success(&["verify-archive", "--archive", archive.to_str().unwrap()]);
    assert_eq!(verified["first_event"], 0);
    assert_eq!(verified["anchor"], Value::Null);

    let refused = |name: &str, text: String| {
        let file = path(name);
        fs::write(&file, text).unwrap();
        failure(
            &["verify-archive", "--archive", file.to_str().unwrap()],
            "validation",
        );
    };
    // A wrong anchor does not reproduce the recorded digests.
    refused(
        "parts-wrong-anchor",
        format!(
            "{}\n{}\n",
            header(2, &segments[2]["first_event"], &segments[0]["digest"]),
            lines[2]
        ),
    );
    // A header that disagrees with the segment after it.
    refused(
        "parts-wrong-start",
        format!(
            "{}\n{}\n",
            header(2, &segments[3]["first_event"], &segments[1]["digest"]),
            lines[2]
        ),
    );
    // A later part without its header has no anchor to verify from.
    refused("parts-no-header", format!("{}\n", lines[2]));
    // An inner header that disagrees with the chain so far (a part skipped).
    refused(
        "parts-gap",
        format!(
            "{}\n{}\n{}\n{}\n",
            header(1, &json!(0), &Value::Null),
            lines[0],
            header(3, &segments[3]["first_event"], &segments[2]["digest"]),
            lines[3]
        ),
    );
    // An inner header that states the right event but the wrong digest.
    refused(
        "parts-inner-digest",
        format!(
            "{}\n{}\n{}\n{}\n",
            header(1, &json!(0), &Value::Null),
            lines[0],
            header(2, &segments[1]["first_event"], &segments[1]["digest"]),
            lines[1]
        ),
    );
    // A start past event 0 with no digest to chain from.
    refused(
        "parts-no-anchor",
        format!(
            "{}\n{}\n",
            header(2, &segments[2]["first_event"], &Value::Null),
            lines[2]
        ),
    );
    // An unsupported header version.
    refused(
        "parts-version",
        format!(
            "{}\n{}\n",
            json!({"archive_part": {
                "schema_version": 2, "epoch": 1, "part": 1,
                "first_event": 0, "previous_digest": null,
            }}),
            lines[0]
        ),
    );
}

/// Slice 17c: `--world-archive` declares World folding and exports the folded
/// rows; the run's outcome is the one of a run that keeps every row.
#[test]
fn a_folding_run_archives_the_folded_rows_and_changes_no_outcome() {
    let help = String::from_utf8(cli(&["--help"]).stdout).unwrap();
    assert!(help.contains("--world-archive"), "{help}");
    let world_archive = path("fold-world-archive");
    // Folding needs the retention window it folds behind.
    failure(
        &["run", "--world-archive", world_archive.to_str().unwrap()],
        "--world-archive",
    );
    assert!(!world_archive.exists());

    let base = [
        "run",
        "--laboratory-kind",
        "daily_life_regional",
        "--population",
        "8",
        "--seal-every",
        "8",
        "--keep-ticks",
        "4",
        "--ticks",
        "40",
    ];
    let plain = success(&base);
    let (snapshot, log) = (path("fold-snapshot"), path("fold-log"));
    let mut args = base.to_vec();
    args.extend([
        "--world-archive",
        world_archive.to_str().unwrap(),
        "--save",
        snapshot.to_str().unwrap(),
        "--export-input-log",
        log.to_str().unwrap(),
    ]);
    let folding = success(&args);
    for key in ["tick", "state_version", "events", "input_log"] {
        assert_eq!(folding[key], plain[key], "{key}");
    }
    assert_ne!(folding["state_hash"], plain["state_hash"]);

    let save: Value = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    let folded = &save["canonical"]["folded"];
    assert_eq!(folded["segments"], 5);
    assert_eq!(folded["through_tick"], 36);
    assert_eq!(save["canonical"]["world"]["schema_version"], 13);
    let text = fs::read_to_string(&world_archive).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 5);
    for (index, line) in lines.iter().enumerate() {
        assert_eq!(line["segment"]["sequence"], index as u64 + 1);
        assert!(!line["segment"]["ledger"].as_array().unwrap().is_empty());
    }
    assert_eq!(lines[4]["digest"], folded["digest"]);

    // The input log replays to the same folded state.
    same(
        &folding,
        &success(&["replay", "--input-log", log.to_str().unwrap()]),
    );

    // The archive verifies alone and against the snapshot.
    for with_snapshot in [false, true] {
        let mut args = vec![
            "verify-archive",
            "--world-archive",
            world_archive.to_str().unwrap(),
        ];
        if with_snapshot {
            args.extend(["--snapshot", snapshot.to_str().unwrap()]);
        }
        let verified = success(&args);
        assert_eq!(verified["verified"], true);
        assert_eq!(verified["world"]["segments"], 5);
        assert_eq!(verified["world"]["through_tick"], 36);
        assert_eq!(verified["world"]["digest"], folded["digest"]);
    }

    // A changed row, a missing segment or another run's snapshot is refused.
    let write = |label: &str, lines: &[Value]| {
        let file = path(label);
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        fs::write(&file, text).unwrap();
        file
    };
    let mut changed = lines.clone();
    changed[1]["segment"]["ledger"][0]["quantity"] = json!(1);
    let changed = write("fold-changed", &changed);
    failure(
        &[
            "verify-archive",
            "--world-archive",
            changed.to_str().unwrap(),
        ],
        "validation",
    );
    let gap = write("fold-gap", &[lines[0].clone(), lines[2].clone()]);
    failure(
        &["verify-archive", "--world-archive", gap.to_str().unwrap()],
        "validation",
    );
    let short = write("fold-short", &lines[..4]);
    success(&["verify-archive", "--world-archive", short.to_str().unwrap()]);
    failure(
        &[
            "verify-archive",
            "--world-archive",
            short.to_str().unwrap(),
            "--snapshot",
            snapshot.to_str().unwrap(),
        ],
        "validation",
    );
    failure(&["verify-archive"], "archive");

    // A resume has nowhere to put the rows it would fold.
    failure(
        &[
            "resume",
            "--snapshot",
            snapshot.to_str().unwrap(),
            "--ticks",
            "8",
        ],
        "validation",
    );
    assert_eq!(
        success(&[
            "resume",
            "--snapshot",
            snapshot.to_str().unwrap(),
            "--ticks",
            "0"
        ])["tick"],
        40
    );
}

/// simul-tick S2: a `shuffled` run saved in one process continues in another
/// exactly as it would have run on, and two such processes agree.
#[test]
fn a_shuffled_run_resumes_in_a_separate_process() {
    let mut scenario = fde_runtime::Scenario::laboratory_with_options(
        42011,
        fde_runtime::LaboratoryOptions {
            population: 30,
            household_size: 0,
        },
    )
    .unwrap();
    scenario.config.pipeline = fde_runtime::Pipeline::Shuffled;
    let mut straight = fde_runtime::Runtime::new(scenario).unwrap();
    straight.step_n(6).unwrap();
    let (snapshot, after) = (path("shuffled-snapshot"), path("shuffled-after"));
    fs::write(&snapshot, straight.save_json().unwrap()).unwrap();
    straight.step_n(6).unwrap();

    let resume = |save: Option<&PathBuf>| {
        let mut args = vec![
            "resume",
            "--snapshot",
            snapshot.to_str().unwrap(),
            "--ticks",
            "6",
        ];
        if let Some(save) = save {
            args.extend(["--save", save.to_str().unwrap()]);
        }
        success(&args)
    };
    let (first, second) = (resume(Some(&after)), resume(None));
    same(&first, &second);
    assert_eq!(first["tick"], json!(12));
    assert_eq!(first["state_hash"], json!(straight.state_hash().unwrap()));
    // The file the other process wrote, byte for byte.
    let written = fs::read(&after).unwrap();
    assert_eq!(written, straight.save_json().unwrap().as_bytes());
    let saved: Value = serde_json::from_slice(&written).unwrap();
    assert_eq!(saved["canonical"]["config"]["pipeline"], json!("shuffled"));
}
