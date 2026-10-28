use fde_profiler::ProfilerConfig;
use fde_runtime::{Command, CommandPayload, CommandStatus, Runtime, RuntimeError, Scenario};
use fde_types::{Quantity, ResourceId};

fn runtime(max_ticks: u64) -> Runtime {
    let mut scenario = Scenario::laboratory(42).unwrap();
    scenario.config.max_ticks = max_ticks;
    Runtime::new(scenario).unwrap()
}

#[test]
fn atomic_batch_restores_save_hash_and_controls_while_partial_batch_commits() {
    let mut atomic = runtime(1);
    atomic.resume();
    atomic.set_speed(17).unwrap();
    let before = atomic.save_json().unwrap();
    let hash = atomic.state_hash().unwrap();
    assert_eq!(atomic.step_n_atomic(2), Err(RuntimeError::LimitExceeded));
    assert_eq!(atomic.save_json().unwrap(), before);
    assert_eq!(atomic.state_hash().unwrap(), hash);
    assert!(atomic.is_running());
    assert_eq!(atomic.speed(), 17);

    let mut partial = runtime(1);
    assert_eq!(partial.step_n(2), Err(RuntimeError::LimitExceeded));
    assert_eq!(partial.world().tick().get(), 1);
    assert_eq!(partial.state_version(), 1);
    assert_ne!(partial.save_json().unwrap(), before);
}

#[test]
fn atomic_batch_restores_pending_input_outcome_ledger_events_and_causes() {
    let mut r = runtime(1);
    let command = Command::new(
        "pending-source",
        &r,
        CommandPayload::Inject {
            account: r.scenario().accounts[0],
            resource: ResourceId(1),
            amount: Quantity::from_scaled(123).unwrap(),
            cause: "external batch source".into(),
        },
    );
    r.enqueue(command.clone()).unwrap();
    let mut needs = fde_core::people::NeedConfig::default();
    for decay in needs.base_decay.values_mut() {
        *decay = 2;
    }
    r.enqueue(Command::new(
        "pending-rule-edit",
        &r,
        CommandPayload::SetNeeds {
            revision: 1,
            config: needs,
        },
    ))
    .unwrap();
    let before = r.save_json().unwrap();
    let hash = r.state_hash().unwrap();
    let ledger = r.world().economy().ledger.clone();
    let events = r.events().to_vec();
    r.set_profiler_enabled(true);
    assert_eq!(r.step_n_atomic(2), Err(RuntimeError::LimitExceeded));
    assert_eq!(r.save_json().unwrap(), before);
    assert_eq!(r.state_hash().unwrap(), hash);
    assert_eq!(r.world().economy().ledger, ledger);
    assert_eq!(r.events(), events);
    assert_eq!(r.needs_revision(), 0);
    assert!(
        r.input_log()
            .iter()
            .all(|record| record.outcome.status == CommandStatus::Queued)
    );
    assert_eq!(
        r.enqueue(command.clone()).unwrap().status,
        CommandStatus::Queued
    );
    assert!(
        r.events()
            .iter()
            .all(|event| event.kind == "command_accepted")
    );
    // Diagnostics honestly retain the successfully attempted first tick.
    assert!(r.profile_snapshot().phases.contains_key("whole_tick"));
    r.step().unwrap();
    assert_eq!(r.needs_revision(), 1);
    assert_eq!(r.enqueue(command).unwrap().status, CommandStatus::Applied);
    assert!(
        r.world()
            .economy()
            .ledger
            .iter()
            .any(|entry| entry.cause == "external batch source")
    );
    let applied = r
        .events()
        .iter()
        .find(|event| event.kind == "command_applied")
        .unwrap();
    assert!(!r.causes(applied.id).unwrap().is_empty());
}

#[test]
fn successful_atomic_batch_matches_individual_steps() {
    let mut atomic = runtime(2);
    let mut individual = runtime(2);
    assert_eq!(
        atomic.step_n_atomic(2).unwrap(),
        vec![individual.step().unwrap(), individual.step().unwrap()]
    );
    assert_eq!(atomic.save_json().unwrap(), individual.save_json().unwrap());
    assert_eq!(
        atomic.state_hash().unwrap(),
        individual.state_hash().unwrap()
    );
}

#[test]
fn profiler_configuration_is_noncanonical_and_process_sampling_is_opt_in() {
    let mut profiled = runtime(2);
    let mut control = runtime(2);
    let default = profiled.profile_snapshot();
    assert!(!default.enabled);
    assert!(!default.process_metrics);
    assert!(default.process.is_none());
    let before = profiled.save_json().unwrap();
    profiled
        .configure_profiler(ProfilerConfig {
            enabled: false,
            capacity: 17,
            process_metrics: true,
        })
        .unwrap();
    assert_eq!(profiled.save_json().unwrap(), before);
    let configured = profiled.profile_snapshot();
    assert!(!configured.enabled);
    assert!(configured.process_metrics);
    assert_eq!(configured.retained, 0);
    assert!(configured.process.is_none());
    // Disabled collection never requests an OS process reading, even on step.
    assert_eq!(profiled.step().unwrap(), control.step().unwrap());
    assert!(profiled.profile_snapshot().process.is_none());
    profiled.set_profiler_enabled(true);
    assert_eq!(profiled.step().unwrap(), control.step().unwrap());
    // The reading may contain Available, Unsupported or Unavailable metrics.
    assert!(profiled.profile_snapshot().process.is_some());
    assert_eq!(profiled.events(), control.events());
    assert_eq!(
        profiled.state_hash().unwrap(),
        control.state_hash().unwrap()
    );
    assert_eq!(profiled.save_json().unwrap(), control.save_json().unwrap());
    profiled
        .enqueue(Command::new(
            "still-queued-during-profiler-reconfiguration",
            &profiled,
            CommandPayload::Inject {
                account: profiled.scenario().accounts[0],
                resource: ResourceId(1),
                amount: Quantity::from_scaled(1).unwrap(),
                cause: "external".into(),
            },
        ))
        .unwrap();
    let populated_save = profiled.save_json().unwrap();
    profiled
        .configure_profiler(ProfilerConfig {
            enabled: true,
            capacity: 17,
            process_metrics: true,
        })
        .unwrap();
    assert_eq!(profiled.save_json().unwrap(), populated_save);
    assert_eq!(profiled.profile_snapshot().retained, 0);
    assert!(profiled.profile_snapshot().process.is_none());
    profiled.reset(42).unwrap();
    let reset = profiled.profile_snapshot();
    assert!(reset.enabled);
    assert!(reset.process_metrics);
    assert_eq!(reset.capacity, 17);
    profiled
        .configure_profiler(ProfilerConfig {
            enabled: true,
            capacity: 19,
            process_metrics: false,
        })
        .unwrap();
    let replaced = profiled.profile_snapshot();
    assert!(replaced.enabled);
    assert!(!replaced.process_metrics);
    assert_eq!(replaced.capacity, 19);
    assert_eq!(replaced.retained, 0);
    assert!(replaced.process.is_none());
}

#[test]
fn invalid_profiler_configuration_preserves_diagnostics_and_canonical_state() {
    let mut r = runtime(2);
    r.configure_profiler(ProfilerConfig {
        enabled: true,
        capacity: 17,
        process_metrics: true,
    })
    .unwrap();
    r.step().unwrap();
    let profile = r.profile_snapshot();
    assert!(profile.retained > 0);
    let before = r.save_json().unwrap();
    let hash = r.state_hash().unwrap();
    assert_eq!(
        r.configure_profiler(ProfilerConfig {
            enabled: false,
            capacity: 0,
            process_metrics: false
        }),
        Err(RuntimeError::InvalidConfig)
    );
    assert_eq!(r.profile_snapshot(), profile);
    assert_eq!(r.save_json().unwrap(), before);
    assert_eq!(r.state_hash().unwrap(), hash);
}
