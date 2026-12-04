//! Host-resolved justice commands: a typed `CommandPayload::Justice` carries a
//! `JusticeInput` through the audited command phase. The host resolves who is
//! accused, the evidence, the verdict and the authority; the runtime only
//! orders, audits and applies. Core rules for custody, suspension, cover, guilt
//! and innocence are exercised end to end, never reimplemented.
use fde_core::{
    economy::Economy,
    institutions::{
        AssignmentEndReason, Eligibility, GovernancePolicy, Institutions, Office, Organization,
    },
    justice::{
        AuthorityGrant, CaseStage, Competency, Evidence, EvidencePolarity, Finding, Justice,
        LegalCase, LegalProfile, OrderAction,
    },
    people::LegalStatus,
    resources::{Catalogue, ResourceDefinition},
    world::{LifeChange, StatusObservation, WorldConfirmation},
};
use fde_runtime::{
    Command, CommandPayload, CommandStatus, JusticeCommand, JusticeInput, LaboratoryOptions,
    ReasonCode, Runtime, Scenario, StepResult,
};
use fde_types::{OfficeId, OrganizationId, PersonId, ResourceId, Tick};

const COURT: OrganizationId = OrganizationId(7);
const SUBJECT: PersonId = PersonId(1);
const TEMP: PersonId = PersonId(2);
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

/// Custody at tick 1, then the whole host-resolved case up to a hearing, all
/// as audited commands. The runtime tick is 1 afterwards.
fn detained_case_in_hearing(runtime: &mut Runtime, case_id: &str) -> StepResult {
    let commands = vec![
        status(runtime, "custody", SUBJECT, LifeChange::Detained),
        host(
            runtime,
            "enqueue",
            JusticeCommand::EnqueueCase {
                case: case(case_id, 1),
            },
        ),
        host(
            runtime,
            "associate",
            JusticeCommand::AssociateOffices {
                case_id: case_id.into(),
                organization: COURT,
                offices: vec![OfficeId(1)],
            },
        ),
        host(
            runtime,
            "reported",
            transition(case_id, CaseStage::Reported),
        ),
        host(
            runtime,
            "investigating",
            transition(case_id, CaseStage::Investigating),
        ),
        host(
            runtime,
            "evidence",
            JusticeCommand::AddEvidence {
                case_id: case_id.into(),
                evidence: proof("proof-1", case_id, 1),
            },
        ),
        host(runtime, "accused", transition(case_id, CaseStage::Accused)),
        host(runtime, "hearing", transition(case_id, CaseStage::Hearing)),
    ];
    for command in commands {
        runtime.enqueue(command).unwrap();
    }
    runtime.step().unwrap()
}

fn titular(runtime: &Runtime, person: PersonId) -> Vec<fde_core::institutions::Assignment> {
    runtime.world().institutions().organizations[&COURT].offices[0]
        .titular
        .iter()
        .filter(|a| a.person == person)
        .cloned()
        .collect()
}

fn acting(runtime: &Runtime) -> Vec<fde_core::institutions::Assignment> {
    runtime.world().institutions().organizations[&COURT].offices[0]
        .acting
        .clone()
}

#[test]
fn custody_suspends_but_never_removes_and_implies_no_guilt() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    runtime
        .enqueue(status(&runtime, "custody", SUBJECT, LifeChange::Detained))
        .unwrap();
    runtime.step().unwrap();
    assert!(matches!(
        runtime.world().people()[&SUBJECT].legal_status,
        LegalStatus::Detained { .. }
    ));
    let held = titular(&runtime, SUBJECT);
    assert_eq!(held.len(), 1, "the titular assignment is preserved");
    assert!(held[0].suspended && held[0].end.is_none() && held[0].end_reason.is_none());
    assert!(
        runtime.world().justice().cases.is_empty(),
        "no case, no guilt"
    );
    assert!(runtime.world().justice().effects.is_empty());
    let cover = acting(&runtime);
    assert_eq!(cover.len(), 1, "an eligible temporary holder covers");
    assert!(cover[0].temporary && cover[0].end.is_none() && cover[0].person == TEMP);
}

#[test]
fn an_active_co_holder_covers_so_no_temporary_holder_is_appointed() {
    let mut runtime = Runtime::new(fixture(true)).unwrap();
    runtime
        .enqueue(status(&runtime, "custody", SUBJECT, LifeChange::Detained))
        .unwrap();
    runtime.step().unwrap();
    let held = titular(&runtime, SUBJECT);
    assert!(held[0].suspended && held[0].end.is_none());
    let peer = titular(&runtime, PEER);
    assert!(!peer[0].suspended && peer[0].end.is_none());
    assert!(acting(&runtime).is_empty(), "the co-holder already covers");
}

#[test]
fn a_guilty_finding_removes_the_holder_and_preserves_history() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    let result = detained_case_in_hearing(&mut runtime, "guilty");
    for id in [
        "custody",
        "enqueue",
        "associate",
        "reported",
        "investigating",
        "evidence",
        "accused",
        "hearing",
    ] {
        assert_eq!(
            outcome(&runtime, id),
            (CommandStatus::Applied, ReasonCode::Applied),
            "{id}"
        );
    }
    assert!(result.events.iter().any(|e| e.kind == "command_applied"));
    assert_eq!(
        runtime.world().justice().cases["guilty"].stage,
        CaseStage::Hearing
    );
    // Still only suspended: nothing has been decided.
    assert!(titular(&runtime, SUBJECT)[0].end.is_none());

    runtime
        .enqueue(host(
            &runtime,
            "finding",
            JusticeCommand::RecordFinding {
                case_id: "guilty".into(),
                authority: COURT,
                finding: Finding::Guilty,
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "finding"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    let held = titular(&runtime, SUBJECT);
    assert_eq!(held.len(), 1, "the ended assignment stays in the record");
    assert_eq!(held[0].end_reason, Some(AssignmentEndReason::GuiltyFinding));
    assert!(held[0].end.is_some());
    // Guilt does not free or re-detain anyone: host custody is unchanged.
    assert!(matches!(
        runtime.world().people()[&SUBJECT].legal_status,
        LegalStatus::Detained { .. }
    ));
    assert_eq!(runtime.world().justice().cases["guilty"].filings.len(), 5);
    assert_eq!(
        runtime.world().justice().cases["guilty"].outcome,
        Some(Finding::Guilty)
    );
}

#[test]
fn proven_innocence_restores_the_holder_and_ends_temporary_service() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    detained_case_in_hearing(&mut runtime, "innocent");
    runtime
        .enqueue(host(
            &runtime,
            "finding",
            JusticeCommand::RecordFinding {
                case_id: "innocent".into(),
                authority: COURT,
                finding: Finding::Innocent,
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "finding"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    // Innocence alone does not release host custody: still suspended, covered.
    assert!(titular(&runtime, SUBJECT)[0].suspended);
    assert!(acting(&runtime).iter().all(|a| a.end.is_none()));

    runtime
        .enqueue(status(&runtime, "release", SUBJECT, LifeChange::Released))
        .unwrap();
    runtime.step().unwrap();
    let held = titular(&runtime, SUBJECT);
    assert_eq!(held.len(), 1);
    assert!(!held[0].suspended && held[0].end.is_none(), "restored");
    let cover = acting(&runtime);
    assert_eq!(cover.len(), 1, "the temporary service stays in the record");
    assert_eq!(
        cover[0].end_reason,
        Some(AssignmentEndReason::TemporaryServiceEnded)
    );
}

#[test]
fn a_confirmed_custody_order_is_a_host_input_and_only_suspends() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    runtime
        .enqueue(host(
            &runtime,
            "issue",
            JusticeCommand::IssueOrder {
                issuer: COURT,
                target: SUBJECT,
                action: OrderAction::Custody,
                jurisdiction: "district".into(),
                expiry: None,
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "issue"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    let order = runtime.world().justice().orders[0].id;
    assert!(!matches!(
        runtime.world().people()[&SUBJECT].legal_status,
        LegalStatus::Detained { .. }
    ));
    let execute = |runtime: &Runtime, id: &str, confirmation| {
        host(
            runtime,
            id,
            JusticeCommand::ExecuteOrder {
                order_id: order,
                target: SUBJECT,
                action: OrderAction::Custody,
                executor: COURT,
                confirmation,
            },
        )
    };
    runtime
        .enqueue(execute(&runtime, "pending", WorldConfirmation::Pending))
        .unwrap();
    runtime.step().unwrap();
    assert!(!matches!(
        runtime.world().people()[&SUBJECT].legal_status,
        LegalStatus::Detained { .. }
    ));
    runtime
        .enqueue(execute(&runtime, "confirmed", WorldConfirmation::Confirmed))
        .unwrap();
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "confirmed"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert!(matches!(
        runtime.world().people()[&SUBJECT].legal_status,
        LegalStatus::Detained { .. }
    ));
    let held = titular(&runtime, SUBJECT);
    assert!(held[0].suspended && held[0].end.is_none());
    assert!(runtime.world().justice().cases.is_empty());
}

#[test]
fn a_justice_input_stamped_for_another_tick_is_rejected_without_mutation() {
    for (index, stamped) in [0_u64, 2].into_iter().enumerate() {
        let mut runtime = Runtime::new(fixture(false)).unwrap();
        let before = runtime.world().justice().clone();
        let id = format!("wrong-{index}");
        runtime
            .enqueue(Command::new(
                &id,
                &runtime,
                CommandPayload::Justice {
                    input: input(
                        &id,
                        stamped,
                        JusticeCommand::EnqueueCase {
                            case: case("late", 1),
                        },
                    ),
                },
            ))
            .unwrap();
        let result = runtime.step().unwrap();
        assert_eq!(
            outcome(&runtime, &id),
            (CommandStatus::Rejected, ReasonCode::InvalidInput)
        );
        assert_eq!(runtime.world().justice(), &before);
        let rejected = result
            .events
            .iter()
            .find(|e| e.kind == "command_rejected")
            .expect("audited");
        assert!(rejected.effects.is_empty());
    }
}

#[test]
fn an_exact_retry_is_idempotent_and_a_conflicting_input_is_rejected() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    let create = |runtime: &Runtime, command_id: &str, case_id: &str| {
        Command::new(
            command_id,
            runtime,
            CommandPayload::Justice {
                input: input(
                    "enqueue-1",
                    runtime.world().tick().get() + 1,
                    JusticeCommand::EnqueueCase {
                        case: case(case_id, runtime.world().tick().get() + 1),
                    },
                ),
            },
        )
    };
    runtime.enqueue(create(&runtime, "first", "a")).unwrap();
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "first"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    let applied = runtime.world().justice().clone();
    assert_eq!(applied.cases.len(), 1);

    // The same input under a new command id, at the same tick it was stamped
    // for (a duplicate in one batch of the same tick), is a harmless no-op.
    let mut twin = Runtime::new(fixture(false)).unwrap();
    twin.enqueue(create(&twin, "first", "a")).unwrap();
    twin.enqueue(create(&twin, "second", "a")).unwrap();
    twin.enqueue(create(&twin, "third", "b")).unwrap();
    twin.step().unwrap();
    assert_eq!(
        outcome(&twin, "second"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert_eq!(twin.world().justice(), &applied);
    assert_eq!(
        outcome(&twin, "third"),
        (CommandStatus::Rejected, ReasonCode::ConflictingInput)
    );
    assert_eq!(twin.world().justice().cases.len(), 1, "no second case");
}

#[test]
fn scheduler_reserved_input_ids_cannot_be_claimed_by_a_host_command() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    let before = runtime.world().justice().clone();
    for (index, id) in ["justice:execute_order:s1:2", "justice:x"]
        .into_iter()
        .enumerate()
    {
        runtime
            .enqueue(Command::new(
                &format!("reserved-{index}"),
                &runtime,
                CommandPayload::Justice {
                    input: input(id, 1, JusticeCommand::EnqueueCase { case: case("c", 1) }),
                },
            ))
            .unwrap();
    }
    runtime.step().unwrap();
    for index in 0..2 {
        assert_eq!(
            outcome(&runtime, &format!("reserved-{index}")),
            (CommandStatus::Rejected, ReasonCode::InvalidInput)
        );
    }
    assert_eq!(runtime.world().justice(), &before);
}

#[test]
fn a_domain_refusal_is_audited_without_effects_and_the_tick_continues() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    runtime
        .enqueue(host(
            &runtime,
            "ghost",
            transition("no-such-case", CaseStage::Reported),
        ))
        .unwrap();
    let before = runtime.world().justice().clone();
    let result = runtime.step().unwrap();
    assert_eq!(runtime.world().tick(), Tick::new(1));
    assert_eq!(
        outcome(&runtime, "ghost"),
        (CommandStatus::Rejected, ReasonCode::DomainRejected)
    );
    assert_eq!(runtime.world().justice(), &before);
    let rejected = result
        .events
        .iter()
        .find(|e| e.kind == "command_rejected")
        .unwrap();
    assert!(rejected.effects.is_empty());
}

#[test]
fn committed_justice_state_survives_save_load_and_continues_equally() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    detained_case_in_hearing(&mut runtime, "saved");
    runtime
        .enqueue(host(
            &runtime,
            "finding",
            JusticeCommand::RecordFinding {
                case_id: "saved".into(),
                authority: COURT,
                finding: Finding::Innocent,
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    let json = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&json).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    for runtime in [&mut runtime, &mut loaded] {
        let release = status(runtime, "release", SUBJECT, LifeChange::Released);
        runtime.enqueue(release).unwrap();
    }
    let a = runtime.step().unwrap();
    let b = loaded.step().unwrap();
    assert_eq!(a, b);
    assert!(!titular(&loaded, SUBJECT)[0].suspended);
}

#[test]
fn scenarios_without_justice_work_keep_their_exact_wire_form() {
    let mut runtime = Runtime::new(fixture(false)).unwrap();
    runtime.step().unwrap();
    let json = runtime.save_json().unwrap();
    assert!(!json.contains("justice_pending"));
}
