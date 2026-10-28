//! Justice entry points that change a person's custody must maintain the same
//! activity cause cursor as a host `Status` input: custody interrupting an
//! admitted activity cites that admission and becomes the activity's cause, so
//! release, resumption and completion keep the whole ancestry.
use std::collections::BTreeMap;

use fde_core::{
    institutions::{Eligibility, Institutions, Office},
    justice::{AuthorityGrant, Competency, OrderAction},
    people::{ActionTemplateConfig, DecisionConfig},
    world::{ActionBinding, ActorBinding, LifeChange, StatusObservation, World, WorldConfirmation},
};
use fde_runtime::{Command, CommandPayload, JusticeCommand, JusticeInput, Runtime, Scenario};
use fde_types::{OfficeId, OrganizationId, PersonId, Tick};

const ORG: OrganizationId = OrganizationId(1);
const WORKER: PersonId = PersonId(1);

/// Two working actors (persons 1 and 2) in organization 1, which may issue and
/// execute custody orders. A custody order against person 1 is issued at tick 0.
fn scenario() -> (Scenario, u64) {
    let mut scenario = Scenario::laboratory(42).unwrap();
    let mut people = scenario.world.people().clone();
    let mut organization = scenario.world.institutions().organizations[&ORG].clone();
    organization.capacities = vec![("legal_staff".into(), 1)];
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
                person: WORKER,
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
    // Long enough that the activity is still running when custody arrives.
    work.duration = 6;
    let mut justice = scenario.world.justice().clone();
    justice
        .register_authority(AuthorityGrant {
            organization: ORG,
            competencies: vec![Competency::IssueOrder, Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        people,
        scenario.world.economy().clone(),
        Institutions::new([organization]).unwrap(),
        justice,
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
    let order = world
        .issue_legal_order(ORG, WORKER, OrderAction::Custody, "district", None)
        .unwrap();
    scenario.world = world;
    scenario.config.actors = vec![PersonId(1), PersonId(2)];
    scenario.laboratory = false;
    (scenario, order)
}

fn custody(id: &str, order: u64, at: u64, due: Option<u64>) -> JusticeInput {
    JusticeInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        due: due.map(Tick::new),
        command: JusticeCommand::ExecuteOrder {
            order_id: order,
            target: WORKER,
            action: OrderAction::Custody,
            executor: ORG,
            confirmation: WorldConfirmation::Confirmed,
        },
    }
}

fn next_tick(runtime: &Runtime) -> u64 {
    runtime.world().tick().get() + 1
}

fn release_and_resume(runtime: &mut Runtime) {
    let at = Tick::new(next_tick(runtime));
    runtime
        .enqueue(Command::new(
            "release",
            runtime,
            CommandPayload::Status {
                observation: StatusObservation {
                    input_id: "release".into(),
                    subject: WORKER,
                    observed_at: at,
                    change: LifeChange::Released,
                    source: "host".into(),
                    proof: "confirmed".into(),
                },
            },
        ))
        .unwrap();
    runtime
        .enqueue(Command::new(
            "resume",
            runtime,
            CommandPayload::ResumeAction { actor: WORKER },
        ))
        .unwrap();
}

fn admission(runtime: &Runtime) -> u64 {
    runtime
        .events()
        .iter()
        .find(|event| event.actor == Some(WORKER) && event.kind == "action_started")
        .unwrap()
        .id
}

fn command_event(runtime: &Runtime, command_id: &str) -> u64 {
    let record = runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == command_id)
        .unwrap();
    runtime
        .events()
        .iter()
        .find(|event| {
            event.rule_id == "runtime.command.apply.v1"
                && event.inputs["sequence"] == record.outcome.sequence
        })
        .unwrap()
        .id
}

fn active_cause(runtime: &Runtime) -> Option<u64> {
    let save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    save["canonical"]["action_causes"]["1"].as_u64()
}

fn detained(runtime: &Runtime) -> bool {
    matches!(
        runtime.world().people()[&WORKER].legal_status,
        fde_core::people::LegalStatus::Detained { .. }
    )
}

/// After `custody_event` became the activity cause, release and resumption
/// chain from it, and the settled activity descends from admission and custody
/// but not from the unrelated actor's admission. Save/load continues equally.
fn assert_ancestry_continues(runtime: &mut Runtime, admission: u64, custody_event: u64) {
    release_and_resume(runtime);
    runtime.step().unwrap();
    let release = command_event(runtime, "release");
    assert!(
        runtime.events()[release as usize]
            .caused_by
            .contains(&custody_event)
    );
    let resume = command_event(runtime, "resume");
    assert!(
        runtime.events()[resume as usize]
            .caused_by
            .contains(&release)
    );
    let mut restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    for _ in 0..8 {
        assert_eq!(runtime.step().unwrap(), restored.step().unwrap());
    }
    let settled = runtime
        .events()
        .iter()
        .find(|event| event.actor == Some(WORKER) && event.kind == "action_settled")
        .expect("the resumed activity settles");
    let ancestors = runtime.causes(settled.id).unwrap();
    assert!(ancestors.iter().any(|event| event.id == admission));
    assert!(ancestors.iter().any(|event| event.id == custody_event));
    let unrelated = runtime
        .events()
        .iter()
        .find(|event| event.actor == Some(PersonId(2)) && event.kind == "action_started")
        .unwrap();
    assert!(!ancestors.iter().any(|event| event.id == unrelated.id));
}

#[test]
fn an_immediate_custody_order_advances_the_interrupted_activity_cause() {
    let (scenario, order) = scenario();
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step().unwrap();
    let admission = admission(&runtime);
    assert_eq!(active_cause(&runtime), Some(admission));
    let at = next_tick(&runtime);
    runtime
        .enqueue(Command::new(
            "custody",
            &runtime,
            CommandPayload::Justice {
                input: custody("custody", order, at, None),
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    assert!(detained(&runtime));
    assert!(
        runtime.world().people()[&WORKER]
            .suspended_activity
            .is_some()
    );
    let custody_event = command_event(&runtime, "custody");
    let root = runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == "custody")
        .unwrap()
        .root_event;
    let mut expected = vec![admission, root];
    expected.sort_unstable();
    assert_eq!(runtime.events()[custody_event as usize].caused_by, expected);
    assert_eq!(active_cause(&runtime), Some(custody_event));
    assert_ancestry_continues(&mut runtime, admission, custody_event);
}

#[test]
fn a_scheduled_custody_order_advances_the_interrupted_activity_cause() {
    let (scenario, order) = scenario();
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step().unwrap();
    let admission = admission(&runtime);
    let at = next_tick(&runtime);
    runtime
        .enqueue(Command::new(
            "custody",
            &runtime,
            CommandPayload::Justice {
                input: custody("custody", order, at, Some(at + 1)),
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    let scheduled = command_event(&runtime, "custody");
    // Scheduling alone touches no activity.
    assert!(!detained(&runtime));
    assert_eq!(active_cause(&runtime), Some(admission));
    let fired = runtime.step().unwrap();
    let event = fired
        .events
        .iter()
        .find(|event| event.kind == "justice_execute_order_applied")
        .expect("custody fires on its due tick");
    assert!(detained(&runtime));
    assert!(
        runtime.world().people()[&WORKER]
            .suspended_activity
            .is_some()
    );
    assert!(event.caused_by.contains(&scheduled));
    assert!(event.caused_by.contains(&admission));
    assert_eq!(active_cause(&runtime), Some(event.id));
    let custody_event = event.id;
    assert_ancestry_continues(&mut runtime, admission, custody_event);
}

#[test]
fn a_custody_order_against_an_idle_person_creates_no_activity_cause() {
    let (mut scenario, order) = scenario();
    // Nobody acts, so person 1 has no admitted activity to interrupt.
    scenario.config.actors.clear();
    let mut runtime = Runtime::new(scenario).unwrap();
    let at = next_tick(&runtime);
    runtime
        .enqueue(Command::new(
            "custody",
            &runtime,
            CommandPayload::Justice {
                input: custody("custody", order, at, None),
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    assert!(detained(&runtime));
    assert_eq!(active_cause(&runtime), None);
}
