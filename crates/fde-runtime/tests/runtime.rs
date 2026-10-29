use fde_runtime::{Command, CommandPayload, CommandStatus, Runtime, Scenario};
use fde_types::{Quantity, ResourceId};

fn runtime() -> Runtime {
    Runtime::new(Scenario::laboratory(42).unwrap()).unwrap()
}

fn work_scenario(duration: u32) -> Scenario {
    use fde_core::{
        institutions::{Eligibility, Institutions, Office},
        people::{ActionTemplateConfig, DecisionConfig},
        world::{ActionBinding, ActorBinding, World},
    };
    use fde_types::{OfficeId, OrganizationId, PersonId, Tick};
    use std::collections::BTreeMap;
    let mut scenario = Scenario::laboratory(42).unwrap();
    let mut people = scenario.world.people().clone();
    let mut organization = scenario.world.institutions().organizations[&OrganizationId(1)].clone();
    for id in [PersonId(1), PersonId(2)] {
        organization.add_member(id, Tick::ZERO).unwrap();
        people.get_mut(&id).unwrap().relations.membership = Some(organization.id);
    }
    organization
        .define_office(Office::new(OfficeId(1), "Coordinator", 1, vec![]))
        .unwrap();
    organization
        .assign(
            OfficeId(1),
            &Eligibility {
                person: PersonId(1),
                alive: true,
                in_custody: false,
                skills: vec![],
                support: 50,
                member_of: vec![organization.id],
            },
            Tick::ZERO,
            false,
        )
        .unwrap();
    let mut work = scenario
        .world
        .action_config()
        .templates
        .iter()
        .find(|t| t.action_id == 3)
        .unwrap()
        .clone();
    work.duration = duration;
    let mut world = World::new(
        Tick::ZERO,
        people,
        scenario.world.economy().clone(),
        Institutions::new([organization]).unwrap(),
        scenario.world.justice().clone(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![work],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    for id in [PersonId(1), PersonId(2)] {
        world
            .bind_actor(ActorBinding {
                person: id,
                account: scenario.accounts[id.0 as usize],
                capabilities: vec![],
                skills: BTreeMap::new(),
                location: None,
            })
            .unwrap();
        world
            .bind_action(ActionBinding {
                actor: id,
                action_id: 3,
                cost_destinations: vec![],
                provisions: vec![],
                payout_accounts: vec![scenario.accounts[0]],
            })
            .unwrap();
    }
    scenario.world = world;
    scenario.config.actors = vec![PersonId(1), PersonId(2)];
    scenario.laboratory = false;
    scenario
}

#[test]
fn real_ticks_are_deterministic_and_profiling_is_not_canonical() {
    let mut a = runtime();
    let mut b = runtime();
    b.set_profiler_enabled(true);
    for tick in 1..=24 {
        let result = a.step().unwrap();
        assert_eq!(result, b.step().unwrap());
        if tick <= 12 {
            let profile = b.profile_snapshot();
            let sample = profile
                .samples
                .iter()
                .rev()
                .find(|s| s.phase == "prior_activities")
                .unwrap();
            let progressed = result
                .events
                .iter()
                .filter(|e| e.reason_code == fde_runtime::ReasonCode::Progressed)
                .count();
            assert_eq!(sample.work_items, progressed as u64);
        }
        assert_eq!(a.world().tick().get(), tick);
        a.world().validate().unwrap();
        if tick == 12 {
            b.set_profiler_enabled(false);
        }
    }
    assert!(!a.world().receipts().is_empty());
    assert_eq!(a.save_json().unwrap(), b.save_json().unwrap());
    assert!(
        a.events()
            .iter()
            .any(|e| e.rule_id == "people.bound_decision.v1")
    );
    assert!(
        a.events()
            .iter()
            .any(|e| e.rule_id == "world.action.v1" && !e.caused_by.is_empty())
    );
}

#[test]
fn pause_speed_reset_and_explicit_step() {
    let mut r = runtime();
    let hash = r.state_hash().unwrap();
    assert!(r.pump_tick().unwrap().is_none());
    r.set_speed(100).unwrap();
    assert_eq!(hash, r.state_hash().unwrap());
    r.step().unwrap();
    r.resume();
    assert!(r.pump_tick().unwrap().is_some());
    r.pause();
    assert!(r.pump_tick().unwrap().is_none());
    r.reset(42).unwrap();
    assert_eq!(hash, r.state_hash().unwrap());
    assert!(!r.is_running());
}

#[test]
fn injection_is_deduplicated_before_clock_checks_and_audited() {
    let mut r = runtime();
    let account = r.scenario().accounts[0];
    let c = Command::new(
        "import-1",
        &r,
        CommandPayload::Inject {
            account,
            resource: ResourceId(1),
            amount: Quantity::from_scaled(123).unwrap(),
            cause: "approved external grant".into(),
        },
    );
    let accepted = r.enqueue(c.clone()).unwrap();
    assert_eq!(accepted.status, CommandStatus::Queued);
    r.step().unwrap();
    let resolved = r.enqueue(c.clone()).unwrap();
    assert_eq!(resolved.status, CommandStatus::Applied);
    assert!(
        r.world()
            .economy()
            .ledger
            .iter()
            .any(|entry| entry.cause == "approved external grant")
    );
    let before = r.save_json().unwrap();
    assert_eq!(r.enqueue(c.clone()).unwrap(), resolved);
    assert_eq!(before, r.save_json().unwrap());
    let mut conflict = c;
    conflict.origin = "another origin".into();
    assert!(r.enqueue(conflict).is_err());
    let event = r
        .events()
        .iter()
        .find(|e| e.rule_id == "runtime.command.apply.v1")
        .unwrap();
    assert!(!event.caused_by.is_empty());
    assert!(!r.causes(event.id).unwrap().is_empty());
}

#[test]
fn invalid_command_does_not_change_domain_relative_to_control() {
    let mut a = runtime();
    let mut b = runtime();
    let c = Command::new(
        "bad-transfer",
        &a,
        CommandPayload::Transfer {
            from: a.scenario().accounts[0],
            to: a.scenario().accounts[1],
            resource: ResourceId(1),
            amount: Quantity::from_scaled(i64::MAX).unwrap(),
        },
    );
    a.enqueue(c.clone()).unwrap();
    a.step().unwrap();
    b.step().unwrap();
    assert_eq!(a.world(), b.world());
    let outcome = a.enqueue(c).unwrap();
    assert_eq!(outcome.status, CommandStatus::Rejected);
    assert_eq!(
        serde_json::to_value(outcome.reason).unwrap(),
        "insufficient_resources"
    );
}

#[test]
fn queued_snapshot_continuation_replay_and_tamper_rejection() {
    let mut a = runtime();
    a.step_n(3).unwrap();
    let c = Command::new(
        "queued",
        &a,
        CommandPayload::Inject {
            account: a.scenario().accounts[0],
            resource: ResourceId(1),
            amount: Quantity::from_scaled(7).unwrap(),
            cause: "test".into(),
        },
    );
    a.enqueue(c).unwrap();
    let saved = a.save_json().unwrap();
    let mut b = Runtime::load_json(&saved).unwrap();
    assert!(!b.is_running());
    assert_eq!(a.step_n(5).unwrap(), b.step_n(5).unwrap());
    let replay = Runtime::load_json(&a.save_json().unwrap()).unwrap();
    assert_eq!(a.state_hash().unwrap(), replay.state_hash().unwrap());
    let mut value: serde_json::Value = serde_json::from_str(&saved).unwrap();
    value["canonical"]["state_version"] = 99.into();
    assert!(Runtime::load_json(&value.to_string()).is_err());
}

#[test]
fn limits_fail_atomically_without_losing_history() {
    let mut s = Scenario::laboratory(42).unwrap();
    s.config.max_events = 1;
    // A retention that cannot hold one tick is refused before execution.
    let required = match Runtime::new(s.clone()) {
        Err(fde_runtime::RuntimeError::BudgetTooSmall {
            required,
            available: 1,
        }) => required,
        other => panic!("expected BudgetTooSmall, got {:?}", other.err()),
    };
    // The smallest accepted retention still exhausts atomically, keeping history.
    s.config.max_events = required;
    let mut r = Runtime::new(s).unwrap();
    loop {
        let before = r.save_json().unwrap();
        if r.step().is_err() {
            assert_eq!(before, r.save_json().unwrap());
            break;
        }
        assert!(r.events().len() <= required);
    }
    let before = r.save_json().unwrap();
    assert!(r.step_n(10_001).is_err());
    assert_eq!(before, r.save_json().unwrap());
}

#[test]
fn two_hundred_forty_ticks_preserve_world_and_finite_credit_stock() {
    let mut r = runtime();
    let opening: i64 = r
        .scenario()
        .accounts
        .iter()
        .map(|a| {
            r.world()
                .economy()
                .try_balance(*a, ResourceId(1))
                .unwrap()
                .available
                .scaled()
        })
        .sum();
    for _ in 0..240 {
        r.step().unwrap();
        r.world().validate().unwrap();
    }
    let closing: i64 = r
        .scenario()
        .accounts
        .iter()
        .map(|a| {
            let b = r.world().economy().try_balance(*a, ResourceId(1)).unwrap();
            b.available.scaled() + b.reserved.scaled()
        })
        .sum();
    assert_eq!(opening, closing);
    assert_eq!(r.world().people().len(), 30);
    use fde_core::people::ActionKind;
    for kind in [
        ActionKind::Eat,
        ActionKind::PurchaseFood,
        ActionKind::Work,
        ActionKind::Rest,
        ActionKind::Socialize,
    ] {
        assert!(
            r.world()
                .receipts()
                .iter()
                .any(|receipt| receipt.intent.kind == kind),
            "missing real action: {kind:?}"
        );
    }
    let opening_food: i64 = r
        .scenario()
        .accounts
        .iter()
        .map(|a| {
            r.scenario()
                .world
                .economy()
                .try_balance(*a, ResourceId(2))
                .unwrap()
                .available
                .scaled()
        })
        .sum();
    let closing_food: i64 = r
        .scenario()
        .accounts
        .iter()
        .map(|a| {
            let b = r.world().economy().try_balance(*a, ResourceId(2)).unwrap();
            b.available.scaled() + b.reserved.scaled()
        })
        .sum();
    let consumed: i64 = r
        .world()
        .economy()
        .ledger
        .iter()
        .filter(|e| e.resource == ResourceId(2) && e.from.is_some() && e.to.is_none())
        .map(|e| e.quantity.scaled())
        .sum();
    assert!(consumed > 0);
    assert_eq!(opening_food, closing_food + consumed);
}

#[test]
fn detention_precedes_decisions_and_need_config_edit_is_replayable() {
    use fde_core::{
        people::NeedConfig,
        world::{LifeChange, StatusObservation},
    };
    use fde_types::{PersonId, Tick};
    let mut r = runtime();
    r.enqueue(Command::new(
        "detention",
        &r,
        CommandPayload::Status {
            observation: StatusObservation {
                input_id: "detention-observation".into(),
                subject: PersonId(1),
                observed_at: Tick::new(1),
                change: LifeChange::Detained,
                source: "resolved-host".into(),
                proof: "confirmed".into(),
            },
        },
    ))
    .unwrap();
    let mut config = NeedConfig::default();
    for decay in config.base_decay.values_mut() {
        *decay = 2;
    }
    r.enqueue(Command::new(
        "needs",
        &r,
        CommandPayload::SetNeeds {
            revision: 1,
            config,
        },
    ))
    .unwrap();
    let result = r.step().unwrap();
    assert!(
        result
            .changes
            .iter()
            .any(|change| change.path.starts_with("/runtime/config/needs/"))
    );
    assert!(
        !r.events()
            .iter()
            .any(|e| e.actor == Some(PersonId(1)) && e.kind == "decision")
    );
    assert!(
        r.events()
            .iter()
            .any(|e| e.actor == Some(PersonId(1)) && e.kind == "decision_skipped")
    );
    let restored = Runtime::load_json(&r.save_json().unwrap()).unwrap();
    assert_eq!(r.state_hash().unwrap(), restored.state_hash().unwrap());
}

#[test]
fn snapshot_rejects_wrong_hash_and_duplicate_command_identity() {
    let mut r = runtime();
    r.enqueue(Command::new(
        "one",
        &r,
        CommandPayload::Inject {
            account: r.scenario().accounts[0],
            resource: ResourceId(1),
            amount: Quantity::from_scaled(1).unwrap(),
            cause: "external".into(),
        },
    ))
    .unwrap();
    let json = r.save_json().unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["state_hash"] = "forged".into();
    assert!(Runtime::load_json(&value.to_string()).is_err());
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let duplicate = value["canonical"]["inputs"][0].clone();
    value["canonical"]["inputs"]
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    assert!(Runtime::load_json(&value.to_string()).is_err());
}

#[test]
fn optimistic_checks_and_queue_bounds_do_not_mutate_save() {
    let mut scenario = Scenario::laboratory(42).unwrap();
    scenario.config.max_pending = 1;
    let mut r = Runtime::new(scenario).unwrap();
    let payload = CommandPayload::Inject {
        account: r.scenario().accounts[0],
        resource: ResourceId(1),
        amount: Quantity::from_scaled(1).unwrap(),
        cause: "external".into(),
    };
    let mut stale = Command::new("stale", &r, payload.clone());
    stale.expected_state_version = 1;
    let before = r.save_json().unwrap();
    assert!(r.enqueue(stale).is_err());
    assert_eq!(before, r.save_json().unwrap());
    r.enqueue(Command::new("one", &r, payload.clone())).unwrap();
    let before = r.save_json().unwrap();
    assert!(r.enqueue(Command::new("two", &r, payload)).is_err());
    assert_eq!(before, r.save_json().unwrap());
}

#[test]
fn duration_one_and_prior_pending_settle_only_once_per_tick() {
    let mut instant = Runtime::new(work_scenario(1)).unwrap();
    instant.step().unwrap();
    assert_eq!(instant.world().receipts().len(), 2);
    let mut delayed = Runtime::new(work_scenario(2)).unwrap();
    delayed.step().unwrap();
    assert!(delayed.world().receipts().is_empty());
    let second = delayed.step().unwrap();
    assert_eq!(delayed.world().receipts().len(), 2);
    assert!(!second.events.iter().any(|e| e.kind == "decision"));
    assert_eq!(
        second
            .events
            .iter()
            .filter(|e| e.kind == "action_settled")
            .count(),
        2
    );
    for receipt in delayed.world().receipts() {
        assert_eq!(receipt.intent.intent_id.tick.get(), 1);
        assert_eq!(receipt.settled_at.get(), 2);
    }
}

#[test]
fn unconfigured_decision_actors_still_advance_core_managed_needs() {
    use fde_types::Tick;
    let mut scenario = Scenario::laboratory(42).unwrap();
    scenario.config.actors.clear();
    let mut r = Runtime::new(scenario).unwrap();
    let result = r.step().unwrap();
    assert!(
        r.world()
            .people()
            .values()
            .all(|p| p.last_need_update == Some(Tick::new(1)))
    );
    assert!(!result.events.iter().any(|event| event.kind == "decision"));
}

#[test]
fn leader_detention_covers_office_and_release_does_not_auto_resume() {
    use fde_core::{
        people::LegalStatus,
        world::{LifeChange, StatusObservation},
    };
    use fde_types::{OfficeId, OrganizationId, PersonId, Tick};
    let mut r = Runtime::new(work_scenario(3)).unwrap();
    r.step().unwrap();
    let status = |id: &str, tick, change| CommandPayload::Status {
        observation: StatusObservation {
            input_id: id.into(),
            subject: PersonId(1),
            observed_at: Tick::new(tick),
            change,
            source: "host".into(),
            proof: "confirmed".into(),
        },
    };
    r.enqueue(Command::new(
        "detain",
        &r,
        status("detain", 2, LifeChange::Detained),
    ))
    .unwrap();
    let detained = r.step().unwrap();
    let office = &r.world().institutions().organizations[&OrganizationId(1)].offices[0];
    assert!(office.titular[0].suspended);
    assert_eq!(office.titular[0].person, PersonId(1));
    assert_eq!(office.acting[0].person, PersonId(2));
    assert!(office.acting[0].temporary);
    assert!(
        !detained
            .events
            .iter()
            .any(|e| e.actor == Some(PersonId(1)) && e.kind == "decision")
    );
    r.enqueue(Command::new(
        "release",
        &r,
        status("release", 3, LifeChange::Released),
    ))
    .unwrap();
    r.step().unwrap();
    assert!(!matches!(
        r.world().people()[&PersonId(1)].legal_status,
        LegalStatus::Detained { .. }
    ));
    assert!(
        r.world().people()[&PersonId(1)]
            .suspended_activity
            .is_some()
    );
    assert!(
        r.world()
            .receipts()
            .iter()
            .all(|receipt| receipt.intent.actor != PersonId(1))
    );
    r.enqueue(Command::new(
        "resume",
        &r,
        CommandPayload::ResumeAction { actor: PersonId(1) },
    ))
    .unwrap();
    r.step().unwrap();
    r.step().unwrap();
    // Core resumption reacquires reservations without consuming a duration
    // unit; the two remaining units progress at ticks five and six.
    assert!(
        r.world()
            .receipts()
            .iter()
            .all(|receipt| receipt.intent.actor != PersonId(1))
    );
    r.step().unwrap();
    assert!(
        r.world()
            .receipts()
            .iter()
            .any(|receipt| receipt.intent.actor == PersonId(1))
    );
    assert_eq!(
        r.world().institutions().organizations[&OrganizationId(1)].active_holder(OfficeId(1)),
        Some(PersonId(2))
    );
    r.world().validate().unwrap();
}

fn causal_status(r: &mut Runtime, command_id: &str, change: fde_core::world::LifeChange) {
    use fde_core::world::StatusObservation;
    use fde_types::PersonId;
    let observed_at = r.world().tick().checked_add(1).unwrap();
    r.enqueue(Command::new(
        command_id,
        r,
        CommandPayload::Status {
            observation: StatusObservation {
                input_id: command_id.into(),
                subject: PersonId(1),
                observed_at,
                change,
                source: "resolved-host".into(),
                proof: "confirmed".into(),
            },
        },
    ))
    .unwrap();
}

fn causal_command_event(r: &Runtime, command_id: &str) -> u64 {
    let record = r
        .input_log()
        .iter()
        .find(|record| record.command.command_id == command_id)
        .unwrap();
    r.events()
        .iter()
        .find(|event| {
            event.rule_id == "runtime.command.apply.v1"
                && event.inputs["sequence"] == record.outcome.sequence
        })
        .unwrap()
        .id
}

fn causal_active(r: &Runtime) -> u64 {
    let save: serde_json::Value = serde_json::from_str(&r.save_json().unwrap()).unwrap();
    save["canonical"]["action_causes"]["1"].as_u64().unwrap()
}

fn causal_admission(r: &Runtime) -> u64 {
    r.events()
        .iter()
        .find(|event| event.actor == Some(fde_types::PersonId(1)) && event.kind == "action_started")
        .unwrap()
        .id
}

#[test]
fn causality_same_tick_interruption_release_resume_retains_original_admission() {
    use fde_core::world::LifeChange;
    use fde_types::PersonId;
    let mut r = Runtime::new(work_scenario(3)).unwrap();
    r.step().unwrap();
    let admission = causal_admission(&r);
    causal_status(&mut r, "causal-detain", LifeChange::Detained);
    causal_status(&mut r, "causal-release", LifeChange::Released);
    r.enqueue(Command::new(
        "causal-resume",
        &r,
        CommandPayload::ResumeAction { actor: PersonId(1) },
    ))
    .unwrap();
    let prefix = r.events().to_vec();
    r.step().unwrap();
    assert_eq!(&r.events()[..prefix.len()], prefix);
    let mut previous = admission;
    for command_id in ["causal-detain", "causal-release", "causal-resume"] {
        let event_id = causal_command_event(&r, command_id);
        let record = r
            .input_log()
            .iter()
            .find(|record| record.command.command_id == command_id)
            .unwrap();
        let mut expected = vec![previous, record.root_event];
        expected.sort_unstable();
        assert_eq!(
            r.events()[event_id as usize].caused_by,
            expected,
            "lost activity ancestry at {command_id}"
        );
        previous = event_id;
    }
    assert_eq!(causal_active(&r), previous);
    let mut restored = Runtime::load_json(&r.save_json().unwrap()).unwrap();
    assert_eq!(r.step_n(2).unwrap(), restored.step_n(2).unwrap());
    assert_eq!(r.state_hash().unwrap(), restored.state_hash().unwrap());
    let completed = r
        .events()
        .iter()
        .find(|event| event.actor == Some(PersonId(1)) && event.kind == "action_settled")
        .unwrap();
    let ancestors = r.causes(completed.id).unwrap();
    assert!(ancestors.iter().any(|event| event.id == admission));
    for record in r.input_log() {
        assert!(ancestors.iter().any(|event| event.id == record.root_event));
        assert!(
            ancestors
                .iter()
                .any(|event| event.id == causal_command_event(&r, &record.command.command_id))
        );
    }
    let unrelated = r
        .events()
        .iter()
        .find(|event| event.actor == Some(PersonId(2)) && event.kind == "action_started")
        .unwrap();
    assert!(!ancestors.iter().any(|event| event.id == unrelated.id));
    for event in r.events() {
        assert!(event.caused_by.windows(2).all(|ids| ids[0] < ids[1]));
        assert!(event.caused_by.iter().all(|id| *id < event.id));
    }
}

#[test]
fn causality_multitick_lifecycle_does_not_contaminate_independent_next_action() {
    use fde_core::world::LifeChange;
    use fde_types::PersonId;
    let mut r = Runtime::new(work_scenario(3)).unwrap();
    r.step().unwrap();
    let original = causal_admission(&r);
    causal_status(&mut r, "multi-detain", LifeChange::Detained);
    r.step().unwrap();
    assert!(
        r.causes(causal_active(&r))
            .unwrap()
            .iter()
            .any(|event| event.id == original)
    );
    causal_status(&mut r, "multi-release", LifeChange::Released);
    r.step().unwrap();
    r.enqueue(Command::new(
        "multi-resume",
        &r,
        CommandPayload::ResumeAction { actor: PersonId(1) },
    ))
    .unwrap();
    r.step().unwrap();
    r.step_n(2).unwrap();
    let settled = r
        .events()
        .iter()
        .find(|event| event.actor == Some(PersonId(1)) && event.kind == "action_settled")
        .unwrap();
    let ancestors = r.causes(settled.id).unwrap();
    assert!(ancestors.iter().any(|event| event.id == original));
    for id in ["multi-detain", "multi-release", "multi-resume"] {
        assert!(
            ancestors
                .iter()
                .any(|event| event.id == causal_command_event(&r, id))
        );
    }
    r.step().unwrap();
    let new_admission = causal_active(&r);
    let new_ancestors = r.causes(new_admission).unwrap();
    assert!(!new_ancestors.iter().any(|event| event.id == original));
    assert!(
        new_ancestors
            .iter()
            .all(|event| event.rule_id != "runtime.command.apply.v1")
    );
}

#[test]
fn causality_rejected_resume_and_noop_status_do_not_advance_activity_cause() {
    use fde_core::world::LifeChange;
    use fde_types::PersonId;
    let mut r = Runtime::new(work_scenario(3)).unwrap();
    let mut control = Runtime::new(work_scenario(3)).unwrap();
    r.step().unwrap();
    control.step().unwrap();
    let admission = causal_admission(&r);
    r.enqueue(Command::new(
        "rejected-resume",
        &r,
        CommandPayload::ResumeAction { actor: PersonId(1) },
    ))
    .unwrap();
    r.step().unwrap();
    control.step().unwrap();
    assert_eq!(r.world(), control.world());
    assert_eq!(causal_active(&r), admission);
    let record = &r.input_log()[0];
    assert_eq!(record.outcome.status, CommandStatus::Rejected);
    assert_eq!(
        r.events()[causal_command_event(&r, "rejected-resume") as usize].caused_by,
        vec![record.root_event]
    );
    causal_status(&mut r, "first-detain", LifeChange::Detained);
    r.step().unwrap();
    let suspended_cause = causal_active(&r);
    assert_eq!(suspended_cause, causal_command_event(&r, "first-detain"));
    causal_status(&mut r, "noop-detain", LifeChange::Detained);
    r.step().unwrap();
    assert_eq!(causal_active(&r), suspended_cause);
    let noop = r
        .input_log()
        .iter()
        .find(|record| record.command.command_id == "noop-detain")
        .unwrap();
    assert_eq!(
        r.events()[causal_command_event(&r, "noop-detain") as usize].caused_by,
        vec![noop.root_event]
    );
}

#[test]
fn causality_terminal_cancellation_parents_the_admitted_activity() {
    use fde_core::world::LifeChange;
    let mut r = Runtime::new(work_scenario(3)).unwrap();
    r.step().unwrap();
    let admission = causal_admission(&r);
    causal_status(&mut r, "terminal-death", LifeChange::Dead);
    r.step().unwrap();
    let death = causal_command_event(&r, "terminal-death");
    assert!(
        r.causes(death)
            .unwrap()
            .iter()
            .any(|event| event.id == admission)
    );
    assert!(
        r.events()[death as usize]
            .effects
            .iter()
            .any(|effect| effect.path.starts_with("/people/1/activity"))
    );
    let save: serde_json::Value = serde_json::from_str(&r.save_json().unwrap()).unwrap();
    assert!(save["canonical"]["action_causes"].get("1").is_none());
    assert!(
        r.world()
            .receipts()
            .iter()
            .all(|receipt| receipt.intent.actor != fde_types::PersonId(1))
    );
}

#[test]
fn causality_replay_rejects_missing_edge_even_with_coherently_resealed_hash() {
    use fde_core::world::LifeChange;
    use fde_types::PersonId;
    use sha2::{Digest, Sha256};
    let mut r = Runtime::new(work_scenario(3)).unwrap();
    r.step().unwrap();
    causal_status(&mut r, "tamper-detain", LifeChange::Detained);
    causal_status(&mut r, "tamper-release", LifeChange::Released);
    r.enqueue(Command::new(
        "tamper-resume",
        &r,
        CommandPayload::ResumeAction { actor: PersonId(1) },
    ))
    .unwrap();
    r.step().unwrap();
    let resume = causal_command_event(&r, "tamper-resume");
    let mut save: serde_json::Value = serde_json::from_str(&r.save_json().unwrap()).unwrap();
    let mut view = save["canonical"].clone();
    view.as_object_mut().unwrap().remove("epoch");
    view["scenario"] = save["scenario"].clone();
    assert_eq!(
        format!("{:x}", Sha256::digest(serde_json::to_vec(&view).unwrap())),
        save["state_hash"].as_str().unwrap()
    );
    let root = r
        .input_log()
        .iter()
        .find(|record| record.command.command_id == "tamper-resume")
        .unwrap()
        .root_event;
    // Remove just the prior activity edge, leaving a valid backward-root DAG.
    assert!(
        save["canonical"]["events"][resume as usize]["caused_by"]
            .as_array()
            .unwrap()
            .len()
            > 1
    );
    save["canonical"]["events"][resume as usize]["caused_by"] = serde_json::json!([root]);
    let mut view = save["canonical"].clone();
    view.as_object_mut().unwrap().remove("epoch");
    view["scenario"] = save["scenario"].clone();
    save["state_hash"] = format!("{:x}", Sha256::digest(serde_json::to_vec(&view).unwrap())).into();
    assert!(Runtime::load_json(&save.to_string()).is_err());
}
