//! Stage 2 Wave 2 slice 5a: the travel policy is validated, versioned,
//! audited runtime configuration, and declaring one selects pipeline v2. A
//! scenario without one keeps pipeline v1 and its exact saves and hashes.
use fde_runtime::{
    Command, CommandPayload, CommandStatus, PIPELINE_VERSION, ReasonCode, Runtime, RuntimeError,
    Scenario, TRAVEL_PIPELINE_VERSION, TravelPolicy,
};

fn plain() -> Scenario {
    Scenario::laboratory(42).unwrap()
}

fn with_travel() -> Scenario {
    let mut scenario = plain();
    scenario.config.travel = Some(TravelPolicy::default());
    scenario
}

fn saved(runtime: &Runtime) -> serde_json::Value {
    serde_json::from_str(&runtime.save_json().unwrap()).unwrap()
}

fn set_policy(runtime: &mut Runtime, id: &str, revision: u64, policy: TravelPolicy) {
    let command = Command::new(
        id,
        runtime,
        CommandPayload::SetTravelPolicy { revision, policy },
    );
    runtime.enqueue(command).unwrap();
    runtime.step().unwrap();
}

fn outcome(runtime: &Runtime, id: &str) -> (CommandStatus, ReasonCode) {
    let record = runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == id)
        .unwrap();
    (record.outcome.status, record.outcome.reason)
}

#[test]
fn approved_defaults() {
    assert_eq!(
        TravelPolicy::default(),
        TravelPolicy {
            version: 1,
            urgency_threshold: 30,
            recovery_target: 60,
            destination_cooldown_ticks: 4,
            emergency_threshold: 10,
            emergency_override: true,
        }
    );
    assert_eq!((PIPELINE_VERSION, TRAVEL_PIPELINE_VERSION), (1, 2));
}

#[test]
fn a_travel_policy_selects_pipeline_v2_and_its_absence_keeps_v1() {
    let v1 = Runtime::new(plain()).unwrap();
    assert_eq!(v1.pipeline_version(), 1);
    let save = saved(&v1);
    assert_eq!(save["canonical"]["pipeline_version"], 1);
    assert!(save["canonical"]["config"].get("travel").is_none());
    assert!(save["canonical"].get("travel_revision").is_none());

    let mut v2 = Runtime::new(with_travel()).unwrap();
    assert_eq!(v2.pipeline_version(), 2);
    v2.step_n(3).unwrap();
    let save = saved(&v2);
    assert_eq!(save["canonical"]["pipeline_version"], 2);
    assert_eq!(
        save["canonical"]["config"]["travel"]["urgency_threshold"],
        30
    );
    let restored = Runtime::load_json(&v2.save_json().unwrap()).unwrap();
    assert_eq!(restored.pipeline_version(), 2);
    assert_eq!(restored.state_hash().unwrap(), v2.state_hash().unwrap());
}

#[test]
fn a_save_cannot_switch_pipeline() {
    let v2 = Runtime::new(with_travel()).unwrap();
    let mut save = saved(&v2);
    save["canonical"]["pipeline_version"] = 1.into();
    assert_eq!(
        Runtime::load_json(&save.to_string()).err(),
        Some(RuntimeError::InvalidSnapshot)
    );
    let v1 = Runtime::new(plain()).unwrap();
    let mut save = saved(&v1);
    save["canonical"]["pipeline_version"] = 2.into();
    assert_eq!(
        Runtime::load_json(&save.to_string()).err(),
        Some(RuntimeError::InvalidSnapshot)
    );
    save["canonical"]["pipeline_version"] = 3.into();
    assert_eq!(
        Runtime::load_json(&save.to_string()).err(),
        Some(RuntimeError::InvalidSnapshot)
    );
}

fn invalid_policies() -> Vec<(&'static str, TravelPolicy)> {
    let d = TravelPolicy::default();
    vec![
        ("unknown version", TravelPolicy { version: 2, ..d }),
        (
            "zero emergency",
            TravelPolicy {
                emergency_threshold: 0,
                ..d
            },
        ),
        (
            "emergency not below urgency",
            TravelPolicy {
                emergency_threshold: 30,
                ..d
            },
        ),
        (
            "urgency not below recovery",
            TravelPolicy {
                urgency_threshold: 60,
                ..d
            },
        ),
        (
            "recovery above 100",
            TravelPolicy {
                recovery_target: 101,
                ..d
            },
        ),
        (
            "zero cooldown",
            TravelPolicy {
                destination_cooldown_ticks: 0,
                ..d
            },
        ),
        (
            "cooldown above 64",
            TravelPolicy {
                destination_cooldown_ticks: 65,
                ..d
            },
        ),
    ]
}

#[test]
fn invalid_policies_are_refused_at_construction() {
    for (why, policy) in invalid_policies() {
        let mut scenario = plain();
        scenario.config.travel = Some(policy);
        assert_eq!(
            Runtime::new(scenario).err(),
            Some(RuntimeError::InvalidConfig),
            "{why}"
        );
    }
    let edge = TravelPolicy {
        emergency_threshold: 1,
        urgency_threshold: 2,
        recovery_target: 100,
        destination_cooldown_ticks: 64,
        ..TravelPolicy::default()
    };
    let mut scenario = plain();
    scenario.config.travel = Some(edge);
    assert!(Runtime::new(scenario).is_ok(), "inclusive bounds accepted");
}

#[test]
fn a_revision_is_audited_and_replays_from_the_recorded_profile() {
    let mut runtime = Runtime::new(with_travel()).unwrap();
    let revised = TravelPolicy {
        destination_cooldown_ticks: 6,
        ..TravelPolicy::default()
    };
    set_policy(&mut runtime, "cooldown-6", 1, revised);
    assert_eq!(
        outcome(&runtime, "cooldown-6"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert_eq!(runtime.config().travel, Some(revised));
    assert_eq!(runtime.travel_revision(), 1);
    let applied = runtime
        .events()
        .iter()
        .find(|event| event.kind == "command_applied" && event.inputs["result"]["revision"] == 1)
        .expect("the revision is an audited event");
    let result = &applied.inputs["result"];
    assert_eq!(result["before"]["destination_cooldown_ticks"], 4);
    assert_eq!(result["after"]["destination_cooldown_ticks"], 6);
    assert!(
        applied
            .effects
            .iter()
            .any(|change| change.path == "/runtime/config/travel/destination_cooldown_ticks")
    );
    runtime.step_n(2).unwrap();

    let restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
    assert_eq!(restored.config().travel, Some(revised));

    // An identical second run reaches the identical hash.
    let mut again = Runtime::new(with_travel()).unwrap();
    set_policy(&mut again, "cooldown-6", 1, revised);
    again.step_n(2).unwrap();
    assert_eq!(again.state_hash().unwrap(), runtime.state_hash().unwrap());
}

#[test]
fn invalid_revisions_are_rejected_without_change() {
    let mut runtime = Runtime::new(with_travel()).unwrap();
    let mut cases: Vec<(String, u64, TravelPolicy)> = invalid_policies()
        .into_iter()
        .map(|(why, policy)| (why.to_owned(), 1, policy))
        .collect();
    cases.push(("skipped revision".into(), 2, TravelPolicy::default()));
    cases.push(("stale revision".into(), 0, TravelPolicy::default()));
    for (index, (why, revision, policy)) in cases.into_iter().enumerate() {
        let id = format!("bad-{index}");
        set_policy(&mut runtime, &id, revision, policy);
        assert_eq!(
            outcome(&runtime, &id),
            (CommandStatus::Rejected, ReasonCode::InvalidInput),
            "{why}"
        );
        assert_eq!(
            runtime.config().travel,
            Some(TravelPolicy::default()),
            "{why}"
        );
        assert_eq!(runtime.travel_revision(), 0, "{why}");
    }
}

#[test]
fn a_v1_run_cannot_adopt_a_travel_policy() {
    let mut runtime = Runtime::new(plain()).unwrap();
    set_policy(&mut runtime, "adopt", 1, TravelPolicy::default());
    assert_eq!(
        outcome(&runtime, "adopt"),
        (CommandStatus::Rejected, ReasonCode::InvalidInput)
    );
    assert_eq!(runtime.config().travel, None);
    assert_eq!(runtime.pipeline_version(), 1);
    let save = saved(&runtime);
    assert!(save["canonical"].get("travel_revision").is_none());
}

#[test]
fn the_travel_phase_is_budgeted_only_in_pipeline_v2() {
    let phases = |scenario: &Scenario| {
        fde_runtime::estimate_tick_budget(&scenario.world, &scenario.config)
            .unwrap()
            .phases
            .iter()
            .map(|phase| (phase.phase, phase.events))
            .collect::<Vec<_>>()
    };
    let v1 = phases(&plain());
    assert!(v1.iter().all(|(name, _)| *name != "travel_policy"));
    let scenario = with_travel();
    let v2 = phases(&scenario);
    let actors = scenario.config.actors.len() as u64;
    assert_eq!(v2[3].0, "decisions_and_admissions");
    // One destination record and one arrival rebind per actor and tick.
    assert_eq!(v2[4], ("travel_policy", 2 * actors));
    assert_eq!(v2[5].0, "prior_activities");
    let mut without = v2.clone();
    without.remove(4);
    assert_eq!(without, v1, "v2 adds exactly one phase");
}
