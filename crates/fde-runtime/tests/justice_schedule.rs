//! Scheduled justice work (plan step 8). The host resolves a justice input now
//! and declares the tick it falls due (`JusticeInput::due`); the runtime fires
//! each due item exactly once, in stable ID order, as a real core call with
//! `justice:<kind>:<id>:<tick>` IDs, rule `world.justice.v1` and causes from the
//! scheduling event plus same-tick commands. Refusals are audited, never fatal.
//! and innocence are exercised end to end, never reimplemented.
use fde_core::{
    economy::Economy,
    institutions::{
        AssignmentEndReason, Eligibility, GovernancePolicy, Institutions, Office, Organization,
    },
    justice::{
        AuthorityGrant, CaseStage, Competency, Evidence, EvidencePolarity, Finding, Justice,
        LegalCase, LegalProfile,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{LifeChange, StatusObservation},
};
use fde_runtime::{
    CausalEvent, Command, CommandPayload, CommandStatus, JusticeCommand, JusticeInput,
    LaboratoryOptions, ReasonCode, Runtime, Scenario,
};
use fde_types::{OfficeId, OrganizationId, PersonId, ResourceId, Tick};

const COURT: OrganizationId = OrganizationId(7);
const SUBJECT: PersonId = PersonId(1);
const PEER: PersonId = PersonId(3);

fn eligibility(person: PersonId) -> Eligibility {
    Eligibility {
        person,
        alive: true,
        in_custody: false,
        skills: vec![],
        support: 50,
        member_of: vec![COURT],
    }
}

/// One court with a single "Judge" office held by person 1. With `co_holder`
/// the office has two seats, held by persons 1 and 3. Person 2 is an eligible
/// member without a seat, so a temporary holder can be appointed.
fn fixture(co_holder: bool) -> Scenario {
    let lab = Scenario::laboratory_with_options(
        5,
        LaboratoryOptions {
            population: 3,
            household_size: 0,
        },
    )
    .unwrap();
    let mut people = lab.world.people().clone();
    let mut court = Organization::new(
        COURT,
        "Court",
        GovernancePolicy::Hierarchical {
            office: OfficeId(1),
        },
    )
    .unwrap();
    court.capacities = vec![("legal_staff".into(), 1)];
    for person in people.values_mut() {
        court.add_member(person.id, Tick::ZERO).unwrap();
        person.relations.membership = Some(COURT);
    }
    let seats = if co_holder { 2 } else { 1 };
    court
        .define_office(Office::new(OfficeId(1), "Judge", seats, vec![]))
        .unwrap();
    court
        .assign(OfficeId(1), &eligibility(SUBJECT), Tick::ZERO, false)
        .unwrap();
    if co_holder {
        court
            .assign(OfficeId(1), &eligibility(PEER), Tick::ZERO, false)
            .unwrap();
    }
    let mut catalogue = Catalogue::new(1);
    catalogue
        .insert(ResourceDefinition::stock(
            ResourceId(1),
            "credits",
            "currency",
            "credit",
        ))
        .unwrap();
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: COURT,
            competencies: vec![
                Competency::Investigate,
                Competency::Prosecute,
                Competency::Judge,
                Competency::Appeal,
                Competency::IssueOrder,
                Competency::ExecuteOrder,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let world = fde_core::world::World::new(
        Tick::ZERO,
        people,
        Economy::new(catalogue),
        Institutions::new([court]).unwrap(),
        justice,
        lab.world.action_config().clone(),
        lab.world.decision_config().clone(),
    )
    .unwrap();
    let mut config = lab.config.clone();
    config.actors.clear();
    Scenario {
        schema_version: lab.schema_version,
        seed: 5,
        world,
        config,
        accounts: vec![],
        assumptions: vec![],
        laboratory: false,
        laboratory_options: None,
        laboratory_space: None,
        actor_selection_explicit: false,
        laboratory_kind: Default::default(),
    }
}

fn input(id: &str, at: u64, command: JusticeCommand) -> JusticeInput {
    JusticeInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        due: None,
        command,
    }
}

/// A justice command that applies at the next tick, the only valid timestamp.
fn host(runtime: &Runtime, id: &str, command: JusticeCommand) -> Command {
    let at = runtime.world().tick().get() + 1;
    Command::new(
        id,
        runtime,
        CommandPayload::Justice {
            input: input(id, at, command),
        },
    )
}

fn status(runtime: &Runtime, id: &str, subject: PersonId, change: LifeChange) -> Command {
    Command::new(
        id,
        runtime,
        CommandPayload::Status {
            observation: StatusObservation {
                input_id: id.into(),
                subject,
                observed_at: Tick::new(runtime.world().tick().get() + 1),
                change,
                source: "host".into(),
                proof: format!("confirmed:{id}"),
            },
        },
    )
}

fn outcome(runtime: &Runtime, id: &str) -> (CommandStatus, ReasonCode) {
    let record = runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == id)
        .expect("command is logged");
    (record.outcome.status, record.outcome.reason)
}

fn case(id: &str, opened: u64) -> LegalCase {
    LegalCase::new(
        id,
        SUBJECT,
        "district",
        CaseStage::Observed,
        Tick::new(opened),
    )
}

/// Evidence only counts toward an accusation when it names the case's allegation
/// (a case defaults to its own ID).
fn proof(id: &str, allegation: &str, tick: u64) -> Evidence {
    Evidence {
        id: id.into(),
        allegation: allegation.into(),
        polarity: EvidencePolarity::Inculpatory,
        origin: "host-record".into(),
        source: None,
        reliability: 90,
        accessible: true,
        admissible: true,
        tick: Tick::new(tick),
    }
}

fn transition(case_id: &str, to: CaseStage) -> JusticeCommand {
    JusticeCommand::Transition {
        case_id: case_id.into(),
        to,
        authority: COURT,
    }
}

fn titular(runtime: &Runtime, person: PersonId) -> Vec<fde_core::institutions::Assignment> {
    runtime.world().institutions().organizations[&COURT].offices[0]
        .titular
        .iter()
        .filter(|a| a.person == person)
        .cloned()
        .collect()
}

fn named<'a>(events: &'a [CausalEvent], kind: &str) -> Vec<&'a CausalEvent> {
    events.iter().filter(|e| e.kind == kind).collect()
}

/// Same shape as the command tests, but the verdict is *scheduled*: custody and
/// a full case up to a hearing now, a guilty or innocent finding at `due`.
fn schedule_finding(runtime: &mut Runtime, id: &str, due: u64, finding: Finding) {
    let mut scheduled = input(
        id,
        runtime.world().tick().get() + 1,
        JusticeCommand::RecordFinding {
            case_id: "c1".into(),
            authority: COURT,
            finding,
        },
    );
    scheduled.due = Some(Tick::new(due));
    let command = Command::new(id, runtime, CommandPayload::Justice { input: scheduled });
    runtime.enqueue(command).unwrap();
}

fn hearing_ready(runtime: &mut Runtime) {
    let mut commands = vec![status(runtime, "custody", SUBJECT, LifeChange::Detained)];
    for (id, command) in [
        (
            "enqueue",
            JusticeCommand::EnqueueCase {
                case: case("c1", 1),
            },
        ),
        (
            "associate",
            JusticeCommand::AssociateOffices {
                case_id: "c1".into(),
                organization: COURT,
                offices: vec![OfficeId(1)],
            },
        ),
        ("reported", transition("c1", CaseStage::Reported)),
        ("investigating", transition("c1", CaseStage::Investigating)),
        (
            "evidence",
            JusticeCommand::AddEvidence {
                case_id: "c1".into(),
                evidence: proof("p1", "c1", 1),
            },
        ),
        ("accused", transition("c1", CaseStage::Accused)),
        ("hearing", transition("c1", CaseStage::Hearing)),
    ] {
        commands.push(host(runtime, id, command));
    }
    for command in commands {
        runtime.enqueue(command).unwrap();
    }
    runtime.step().unwrap();
}

#[test]
fn a_scheduled_guilty_finding_fires_once_at_its_tick_with_causes_and_audit() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    hearing_ready(&mut runtime);
    schedule_finding(&mut runtime, "verdict", 4, Finding::Guilty);
    let scheduling = runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "verdict"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    let scheduled_by = named(&scheduling.events, "command_applied")[0].id;
    // Nothing is decided before the due tick, and holder is only suspended.
    assert!(runtime.world().justice().cases["c1"].outcome.is_none());
    runtime.step().unwrap();
    assert!(titular(&runtime, SUBJECT)[0].end.is_none());

    let due = runtime.step().unwrap();
    assert_eq!(due.tick, Tick::new(4));
    let fired = named(&due.events, "justice_record_finding_applied");
    assert_eq!(fired.len(), 1);
    let event = fired[0];
    assert_eq!(event.rule_id, "world.justice.v1");
    assert_eq!(event.reason_code, ReasonCode::Applied);
    assert_eq!(event.inputs["input_id"], "justice:record_finding:verdict:4");
    assert!(event.caused_by.contains(&scheduled_by));
    assert!(!event.effects.is_empty());
    assert_eq!(
        runtime.world().justice().cases["c1"].outcome,
        Some(Finding::Guilty)
    );
    let held = titular(&runtime, SUBJECT);
    assert_eq!(held.len(), 1, "history preserved");
    assert_eq!(held[0].end_reason, Some(AssignmentEndReason::GuiltyFinding));

    // Exactly once: later ticks produce neither a second finding nor an audit.
    for _ in 0..3 {
        let result = runtime.step().unwrap();
        assert!(named(&result.events, "justice_record_finding_applied").is_empty());
        assert!(named(&result.events, "justice_record_finding_rejected").is_empty());
    }
}

#[test]
fn scheduled_innocence_then_release_restores_and_ends_temporary_service() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    hearing_ready(&mut runtime);
    schedule_finding(&mut runtime, "verdict", 3, Finding::Innocent);
    runtime.step().unwrap();
    runtime.step().unwrap();
    assert_eq!(
        runtime.world().justice().cases["c1"].outcome,
        Some(Finding::Innocent)
    );
    assert!(titular(&runtime, SUBJECT)[0].suspended, "custody continues");
    runtime
        .enqueue(status(&runtime, "release", SUBJECT, LifeChange::Released))
        .unwrap();
    runtime.step().unwrap();
    let held = titular(&runtime, SUBJECT);
    assert!(!held[0].suspended && held[0].end.is_none());
    let cover = &runtime.world().institutions().organizations[&COURT].offices[0].acting;
    assert_eq!(cover.len(), 1);
    assert_eq!(
        cover[0].end_reason,
        Some(AssignmentEndReason::TemporaryServiceEnded)
    );
}

#[test]
fn a_refused_scheduled_item_is_an_audited_rejection_without_effects() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    // No hearing exists, so the finding cannot be recorded when it falls due.
    let mut scheduled = input(
        "early-verdict",
        1,
        JusticeCommand::RecordFinding {
            case_id: "missing".into(),
            authority: COURT,
            finding: Finding::Guilty,
        },
    );
    scheduled.due = Some(Tick::new(2));
    let command = Command::new(
        "early-verdict",
        &runtime,
        CommandPayload::Justice { input: scheduled },
    );
    runtime.enqueue(command).unwrap();
    runtime.step().unwrap();
    let before = runtime.world().justice().clone();
    let result = runtime.step().unwrap();
    assert_eq!(result.tick, Tick::new(2), "the tick continued");
    let rejected = named(&result.events, "justice_record_finding_rejected");
    assert_eq!(rejected.len(), 1);
    assert!(rejected[0].effects.is_empty());
    assert_eq!(rejected[0].reason_code, ReasonCode::DomainRejected);
    assert_eq!(rejected[0].rule_id, "world.justice.v1");
    assert_eq!(runtime.world().justice(), &before);
    // It is consumed: no retry on a later tick.
    let later = runtime.step().unwrap();
    assert!(named(&later.events, "justice_record_finding_rejected").is_empty());
}

#[test]
fn due_items_fire_in_stable_id_order_with_same_tick_commands_as_causes() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    for (id, case_id) in [("zeta", "z"), ("alpha", "a")] {
        let mut scheduled = input(
            id,
            1,
            JusticeCommand::EnqueueCase {
                case: case(case_id, 2),
            },
        );
        scheduled.due = Some(Tick::new(2));
        let command = Command::new(id, &runtime, CommandPayload::Justice { input: scheduled });
        runtime.enqueue(command).unwrap();
    }
    runtime.step().unwrap();
    runtime
        .enqueue(status(&runtime, "custody", PEER, LifeChange::Detained))
        .unwrap();
    let result = runtime.step().unwrap();
    let ids: Vec<_> = result
        .events
        .iter()
        .filter(|e| e.kind == "justice_enqueue_case_applied")
        .map(|e| e.inputs["input_id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        ids,
        [
            "justice:enqueue_case:alpha:2",
            "justice:enqueue_case:zeta:2"
        ]
    );
    let command = named(&result.events, "command_applied")[0].id;
    for event in named(&result.events, "justice_enqueue_case_applied") {
        assert!(event.caused_by.contains(&command), "same-tick command");
        assert!(event.caused_by.len() >= 2, "plus the scheduling event");
    }
    assert_eq!(runtime.world().justice().cases.len(), 2);
}

#[test]
fn pending_justice_survives_save_load_and_continues_with_equal_results() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    hearing_ready(&mut runtime);
    schedule_finding(&mut runtime, "verdict", 5, Finding::Guilty);
    runtime.step().unwrap();
    let json = runtime.save_json().unwrap();
    assert!(json.contains("justice_pending"));
    let mut loaded = Runtime::load_json(&json).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    for _ in 0..3 {
        assert_eq!(runtime.step().unwrap(), loaded.step().unwrap());
    }
    assert_eq!(
        loaded.world().justice().cases["c1"].outcome,
        Some(Finding::Guilty)
    );
    // Fired items leave the cursor, so the wire form returns to its absence.
    assert!(!loaded.save_json().unwrap().contains("justice_pending"));
    // A restore from a save made after the firing continues equally too.
    let mut again = Runtime::load_json(&loaded.save_json().unwrap()).unwrap();
    assert_eq!(loaded.step().unwrap(), again.step().unwrap());
}

#[test]
fn a_forged_justice_cursor_is_rejected_by_replay() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    hearing_ready(&mut runtime);
    schedule_finding(&mut runtime, "verdict", 6, Finding::Guilty);
    runtime.step().unwrap();
    let mut save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    save["canonical"]["justice_pending"]["verdict"]["cause"] = serde_json::json!(0);
    assert!(Runtime::load_json(&save.to_string()).is_err());
    let mut save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    save["canonical"]["justice_pending"] = serde_json::json!({});
    assert!(Runtime::load_json(&save.to_string()).is_err());
}

#[test]
fn a_due_tick_that_is_not_in_the_future_is_rejected_without_mutation() {
    for (index, due) in [1_u64, 0].into_iter().enumerate() {
        let mut runtime = Runtime::new(fixture(false)).unwrap();
        let id = format!("past-{index}");
        let mut scheduled = input(&id, 1, JusticeCommand::EnqueueCase { case: case("c", 1) });
        scheduled.due = Some(Tick::new(due));
        let command = Command::new(&id, &runtime, CommandPayload::Justice { input: scheduled });
        runtime.enqueue(command).unwrap();
        runtime.step().unwrap();
        assert_eq!(
            outcome(&runtime, &id),
            (CommandStatus::Rejected, ReasonCode::InvalidInput)
        );
        assert!(runtime.world().justice().cases.is_empty());
        assert!(!runtime.save_json().unwrap().contains("justice_pending"));
    }
}

#[test]
fn scheduled_justice_counts_inside_the_existing_scheduled_work_phase() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    runtime.set_profiler_enabled(true);
    let mut scheduled = input(
        "later",
        1,
        JusticeCommand::EnqueueCase { case: case("c", 2) },
    );
    scheduled.due = Some(Tick::new(3));
    let command = Command::new(
        "later",
        &runtime,
        CommandPayload::Justice { input: scheduled },
    );
    runtime.enqueue(command).unwrap();
    for _ in 0..4 {
        runtime.step().unwrap();
    }
    let snapshot = runtime.profile_snapshot();
    assert_eq!(snapshot.phases["scheduled_work"].work_items, 1);
    assert!(
        snapshot.phases.len() <= 8,
        "no phase was added: {:?}",
        snapshot.phases.keys().collect::<Vec<_>>()
    );
}
