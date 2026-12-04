//! FDE-15 integrated laboratory, driven only through existing host commands
//! (`Inject`, `Justice` inputs and `Status`).
//!
//! The story, in order: absolute fuel and spare-parts scarcity reduces the
//! directorate's operation (production blocked by stock, then denied by blocked
//! maintenance) and has real economic consequences (a funded local power
//! contract is settled while stock lasts and fails once production stops); the
//! district court issues and executes a custody order against the commander, who
//! is suspended without losing the titular assignment while an eligible deputy
//! covers; proven innocence plus release restores him and ends temporary
//! service, while a guilty finding removes him and keeps the history; and a host
//! resupply restores maintenance and production. Saves continue equally.
//!
//! The scenario's three factions and its cast are found by their stable names and
//! IDs in the canonical state, so the assertions also prove that the fixture
//! declares them instead of trusting a constant the test cannot import.
use fde_core::{
    economy::{AccountId, AccountOwner, ContractEventKind},
    institutions::{Assignment, AssignmentEndReason, Office, Organization},
    justice::{
        CaseStage, Competency, Evidence, EvidencePolarity, Finding, JusticeEffect, LegalCase,
        OrderAction,
    },
    people::LegalStatus,
    world::{
        LifeChange, ProductionAvailability, ProductionBottleneck, ProductionOutcome,
        StatusObservation, World, WorldConfirmation,
    },
};
use fde_runtime::{
    CausalEvent, Command, CommandPayload, CommandStatus, JusticeCommand, JusticeInput,
    LaboratoryKind, LaboratoryOptions, ReasonCode, Runtime, RuntimeError, Scenario, StepResult,
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const POPULATION: usize = 8;
const SEED: u64 = 1517;
const JURISDICTION: &str = "district";
const GENERATOR: &str = "Generator Directorate";
const MARKET: &str = "Market Cooperative";
const COURT: &str = "District Court";
const COMMANDER_OFFICE: &str = "Commander";
const JUDGE_OFFICE: &str = "Judge";

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).expect("scaled quantity")
}

fn runtime() -> Runtime {
    Runtime::new(
        Scenario::fde15_laboratory(
            SEED,
            LaboratoryOptions {
                population: POPULATION,
                household_size: 0,
            },
        )
        .expect("the integrated scenario is valid"),
    )
    .expect("the integrated runtime is valid")
}

/// Stable identities the scenario declares, resolved from canonical state
/// instead of a test-local duplicate of the fixture's constants.
struct Cast {
    generator: OrganizationId,
    market: OrganizationId,
    court: OrganizationId,
    commander: PersonId,
    deputy: PersonId,
    steward: PersonId,
    judge: PersonId,
    commander_office: OfficeId,
    generator_account: AccountId,
    market_account: AccountId,
    credits: ResourceId,
    food: ResourceId,
    fuel: ResourceId,
    parts: ResourceId,
    power: ResourceId,
}

fn organization_named<'a>(world: &'a World, name: &str) -> &'a Organization {
    world
        .institutions()
        .organizations
        .values()
        .find(|organization| organization.name == name)
        .unwrap_or_else(|| {
            panic!(
                "missing organization {name}: {:?}",
                world
                    .institutions()
                    .organizations
                    .values()
                    .map(|organization| &organization.name)
                    .collect::<Vec<_>>()
            )
        })
}

fn office_named<'a>(organization: &'a Organization, name: &str) -> &'a Office {
    organization
        .offices
        .iter()
        .find(|office| office.name == name)
        .unwrap_or_else(|| panic!("missing office {name} in {}", organization.name))
}

fn account_of(world: &World, owner: OrganizationId) -> AccountId {
    let mut accounts = world
        .economy()
        .accounts
        .iter()
        .filter(|(_, account)| account.owner == AccountOwner::Organization(owner));
    let (id, _) = accounts.next().expect("each faction owns an account");
    assert!(accounts.next().is_none(), "one account per faction");
    *id
}

fn resource_named(world: &World, name: &str) -> ResourceId {
    world
        .economy()
        .catalogue
        .resources
        .iter()
        .find(|resource| resource.name == name)
        .unwrap_or_else(|| panic!("missing resource {name}"))
        .id
}

fn fde15_cast(runtime: &Runtime) -> Cast {
    let world = runtime.world();
    let generator = organization_named(world, GENERATOR);
    let market = organization_named(world, MARKET);
    let court = organization_named(world, COURT);
    let commander_office = office_named(generator, COMMANDER_OFFICE);
    let commander = commander_office
        .titular
        .iter()
        .find(|assignment| assignment.end.is_none())
        .expect("the commander holds the office")
        .person;
    let mut members = generator
        .members
        .iter()
        .filter(|member| member.left.is_none() && member.person != commander)
        .map(|member| member.person);
    let deputy = members.next().expect("the directorate has a second member");
    assert!(members.next().is_none(), "exactly one eligible deputy");
    Cast {
        generator: generator.id,
        market: market.id,
        court: court.id,
        commander,
        deputy,
        steward: market
            .members
            .iter()
            .find(|member| member.left.is_none())
            .expect("the market has a steward")
            .person,
        judge: office_named(court, JUDGE_OFFICE)
            .titular
            .iter()
            .find(|assignment| assignment.end.is_none())
            .expect("the judge holds the office")
            .person,
        commander_office: commander_office.id,
        generator_account: account_of(world, generator.id),
        market_account: account_of(world, market.id),
        credits: resource_named(world, "credits"),
        food: resource_named(world, "food"),
        fuel: resource_named(world, "fuel"),
        parts: resource_named(world, "spare parts"),
        power: resource_named(world, "power"),
    }
}

fn office(world: &World, organization: OrganizationId, id: OfficeId) -> &Office {
    world.institutions().organizations[&organization]
        .offices
        .iter()
        .find(|office| office.id == id)
        .expect("known office")
}

fn titular(
    world: &World,
    organization: OrganizationId,
    id: OfficeId,
    person: PersonId,
) -> Vec<Assignment> {
    office(world, organization, id)
        .titular
        .iter()
        .filter(|assignment| assignment.person == person)
        .cloned()
        .collect()
}

fn acting(world: &World, organization: OrganizationId, id: OfficeId) -> Vec<Assignment> {
    office(world, organization, id).acting.clone()
}

fn balance(runtime: &Runtime, account: AccountId, resource: ResourceId) -> Quantity {
    runtime.world().economy().accounts[&account]
        .balances
        .get(&resource)
        .map_or(Quantity::ZERO, |balance| balance.available)
}

fn detained(runtime: &Runtime, person: PersonId) -> bool {
    matches!(
        runtime.world().people()[&person].legal_status,
        LegalStatus::Detained { .. }
    )
}

fn last_outcome(runtime: &Runtime) -> ProductionOutcome {
    runtime
        .world()
        .production_receipts()
        .last()
        .expect("a scheduled production receipt")
        .outcome
        .clone()
}

fn event<'a>(step: &'a StepResult, kind: &str) -> &'a CausalEvent {
    step.events
        .iter()
        .find(|event| event.kind == kind)
        .unwrap_or_else(|| {
            panic!(
                "missing {kind} at tick {}: {:?}",
                step.tick.get(),
                step.events
                    .iter()
                    .map(|event| (event.kind.as_str(), event.reason_code))
                    .collect::<Vec<_>>()
            )
        })
}

fn has_event(step: &StepResult, kind: &str) -> bool {
    step.events.iter().any(|event| event.kind == kind)
}

fn outcome(runtime: &Runtime, command_id: &str) -> (CommandStatus, ReasonCode) {
    let record = runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == command_id)
        .unwrap_or_else(|| panic!("missing command {command_id}"));
    (record.outcome.status, record.outcome.reason)
}

fn applied(runtime: &Runtime, command_id: &str) {
    assert_eq!(
        outcome(runtime, command_id),
        (CommandStatus::Applied, ReasonCode::Applied),
        "{command_id}"
    );
}

/// The `command_applied` event of one accepted input, so a later event can be
/// required to cite it.
fn command_event(runtime: &Runtime, command_id: &str) -> u64 {
    let record = runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == command_id)
        .expect("known command");
    runtime
        .events()
        .iter()
        .find(|event| {
            event.rule_id == "runtime.command.apply.v1"
                && event.inputs["sequence"] == record.outcome.sequence
        })
        .expect("the input was applied and audited")
        .id
}

fn next_tick(runtime: &Runtime) -> Tick {
    Tick::new(runtime.world().tick().get() + 1)
}

fn justice_input(id: &str, at: Tick, due: Option<Tick>, command: JusticeCommand) -> JusticeInput {
    JusticeInput {
        input_id: id.into(),
        observed_at: at,
        source: "host".into(),
        proof: format!("confirmed:{id}"),
        due,
        command,
    }
}

fn justice_command(
    runtime: &Runtime,
    id: &str,
    due: Option<Tick>,
    command: JusticeCommand,
) -> Command {
    let at = next_tick(runtime);
    Command::new(
        id,
        runtime,
        CommandPayload::Justice {
            input: justice_input(id, at, due, command),
        },
    )
}

fn status_command(runtime: &Runtime, id: &str, subject: PersonId, change: LifeChange) -> Command {
    let at = next_tick(runtime);
    Command::new(
        id,
        runtime,
        CommandPayload::Status {
            observation: StatusObservation {
                input_id: id.into(),
                subject,
                observed_at: at,
                change,
                source: "host".into(),
                proof: format!("confirmed:{id}"),
            },
        },
    )
}

fn inject_command(
    runtime: &Runtime,
    id: &str,
    account: AccountId,
    resource: ResourceId,
    amount: Quantity,
    cause: &str,
) -> Command {
    Command::new(
        id,
        runtime,
        CommandPayload::Inject {
            account,
            resource,
            amount,
            cause: cause.into(),
        },
    )
}

fn custody_order(cast: &Cast) -> JusticeCommand {
    JusticeCommand::IssueOrder {
        issuer: cast.court,
        target: cast.commander,
        action: OrderAction::Custody,
        jurisdiction: JURISDICTION.into(),
        expiry: None,
    }
}

fn custody_execution(cast: &Cast, order: u64) -> JusticeCommand {
    JusticeCommand::ExecuteOrder {
        order_id: order,
        target: cast.commander,
        action: OrderAction::Custody,
        executor: cast.court,
        confirmation: WorldConfirmation::Confirmed,
    }
}

/// Host arrest: the court issues a custody order and executes it on schedule one
/// tick later, so the firing event cites the scheduling input. The runtime is at
/// the tick the order fired.
fn arrest_commander(runtime: &mut Runtime, cast: &Cast) -> StepResult {
    runtime
        .enqueue(justice_command(
            runtime,
            "custody-order",
            None,
            custody_order(cast),
        ))
        .unwrap();
    runtime.step().unwrap();
    applied(runtime, "custody-order");
    let order = runtime
        .world()
        .justice()
        .orders
        .last()
        .expect("the issued custody order")
        .id;

    let due = Tick::new(runtime.world().tick().get() + 2);
    runtime
        .enqueue(justice_command(
            runtime,
            "custody-execution",
            Some(due),
            custody_execution(cast, order),
        ))
        .unwrap();
    let scheduled = runtime.step().unwrap();
    assert!(
        !detained(runtime, cast.commander),
        "a scheduled order does not detain before it fires"
    );
    applied(runtime, "custody-execution");
    assert!(
        !has_event(&scheduled, "justice_execute_order_applied"),
        "scheduling is not execution"
    );

    let fired = runtime.step().unwrap();
    assert_eq!(fired.tick, due);
    applied(runtime, "custody-execution");
    let executed = event(&fired, "justice_execute_order_applied");
    assert_eq!(executed.inputs["result"]["executed"], true);
    let scheduling = command_event(runtime, "custody-execution");
    assert!(
        executed.caused_by.contains(&scheduling),
        "the scheduled execution cites the input that scheduled it"
    );
    assert!(
        detained(runtime, cast.commander),
        "the executed order applies physical custody"
    );
    fired
}

fn evidence(id: &str, allegation: &str, at: Tick) -> Evidence {
    Evidence {
        id: id.into(),
        allegation: allegation.into(),
        polarity: EvidencePolarity::Inculpatory,
        origin: "host-record".into(),
        source: None,
        reliability: 90,
        accessible: true,
        admissible: true,
        tick: at,
    }
}

/// Enqueue the whole host-resolved case for the detained commander in one tick:
/// the case, its office association, the stages up to a hearing and one piece of
/// admissible evidence. The runtime is at the tick the case reached a hearing.
fn open_case_at_hearing(runtime: &mut Runtime, cast: &Cast, case_id: &str) -> StepResult {
    let at = next_tick(runtime);
    let court = cast.court;
    let transition = |to: CaseStage| JusticeCommand::Transition {
        case_id: case_id.into(),
        to,
        authority: court,
    };
    let commands = vec![
        justice_command(
            runtime,
            "case-enqueue",
            None,
            JusticeCommand::EnqueueCase {
                case: LegalCase::new(
                    case_id,
                    cast.commander,
                    JURISDICTION,
                    CaseStage::Observed,
                    at,
                ),
            },
        ),
        justice_command(
            runtime,
            "case-offices",
            None,
            JusticeCommand::AssociateOffices {
                case_id: case_id.into(),
                organization: cast.generator,
                offices: vec![cast.commander_office],
            },
        ),
        justice_command(
            runtime,
            "case-reported",
            None,
            transition(CaseStage::Reported),
        ),
        justice_command(
            runtime,
            "case-investigating",
            None,
            transition(CaseStage::Investigating),
        ),
        justice_command(
            runtime,
            "case-evidence",
            None,
            JusticeCommand::AddEvidence {
                case_id: case_id.into(),
                evidence: evidence("host-record-1", case_id, at),
            },
        ),
        justice_command(
            runtime,
            "case-accused",
            None,
            transition(CaseStage::Accused),
        ),
        justice_command(
            runtime,
            "case-hearing",
            None,
            transition(CaseStage::Hearing),
        ),
    ];
    // Every command is built from the same world tick, so they are accepted
    // together and apply in this one tick.
    for command in commands {
        runtime.enqueue(command).unwrap();
    }
    let step = runtime.step().unwrap();
    for id in [
        "case-enqueue",
        "case-offices",
        "case-reported",
        "case-investigating",
        "case-evidence",
        "case-accused",
        "case-hearing",
    ] {
        applied(runtime, id);
    }
    let case = &runtime.world().justice().cases[case_id];
    assert_eq!(case.stage, CaseStage::Hearing);
    assert_eq!(case.subject, cast.commander);
    assert!(
        !case.evidence.is_empty(),
        "the hearing has admissible evidence"
    );
    step
}

/// One hearing finding, resolved by the court, on the tick after the hearing.
fn record_finding(
    runtime: &mut Runtime,
    cast: &Cast,
    case_id: &str,
    finding: Finding,
) -> StepResult {
    runtime
        .enqueue(justice_command(
            runtime,
            "case-finding",
            None,
            JusticeCommand::RecordFinding {
                case_id: case_id.into(),
                authority: cast.court,
                finding,
            },
        ))
        .unwrap();
    let step = runtime.step().unwrap();
    applied(runtime, "case-finding");
    step
}

#[test]
fn the_scenario_declares_three_factions_and_assigns_the_cast_by_stable_id() {
    let runtime = runtime();
    let world = runtime.world();
    assert_eq!(
        world.institutions().organizations.len(),
        3,
        "three factions, never more"
    );
    // Stable, seed-independent identities: the commander and its eligible
    // deputy run the generator, a steward runs the market, a judge runs the
    // court, and everyone else is an independent.
    let cast = fde15_cast(&runtime);
    assert_eq!(
        (cast.generator, cast.market, cast.court),
        (OrganizationId(1), OrganizationId(2), OrganizationId(3))
    );
    assert_eq!(cast.commander, PersonId(1));
    assert_eq!(cast.deputy, PersonId(2));
    assert_eq!(cast.steward, PersonId(3));
    assert_eq!(cast.judge, PersonId(4));
    assert_eq!(cast.commander_office, OfficeId(1));
    assert_ne!(cast.commander, cast.deputy, "cover needs another member");
    for person in world.people().values() {
        let expected = match person.id.0 {
            1 | 2 => Some(OrganizationId(1)),
            3 => Some(OrganizationId(2)),
            4 => Some(OrganizationId(3)),
            _ => None,
        };
        assert_eq!(person.relations.membership, expected, "{}", person.id.0);
    }
    assert!(
        world
            .people()
            .values()
            .any(|person| person.relations.membership.is_none()),
        "the scenario also has independents"
    );
    // The court is a real legal authority for orders in this jurisdiction.
    let court_authority = world
        .justice()
        .authorities
        .iter()
        .find(|authority| authority.organization == cast.court)
        .expect("the court is a registered legal authority");
    for competency in [
        Competency::IssueOrder,
        Competency::ExecuteOrder,
        Competency::Judge,
        Competency::Prosecute,
        Competency::Investigate,
    ] {
        assert!(
            court_authority.competencies.contains(&competency),
            "the court holds {competency:?}"
        );
    }
    assert!(
        court_authority
            .jurisdictions
            .iter()
            .any(|jurisdiction| jurisdiction == JURISDICTION)
    );
    // The court keeps the legal staff capacity a bench needs.
    let court = organization_named(world, COURT);
    assert!(
        court
            .capacities
            .iter()
            .any(|(name, seats)| name == "legal_staff" && *seats == 1)
    );
    // One recurring local supply contract links the factions' real accounts.
    let contracts: Vec<_> = world.economy().contracts.values().collect();
    assert_eq!(
        contracts.len(),
        1,
        "the integrated economy has one contract"
    );
    let contract = contracts[0];
    assert_eq!(contract.provider, cast.generator_account);
    assert_eq!(contract.customer, cast.market_account);
    assert_eq!(contract.resource, cast.power);
    assert_eq!(contract.payment_resource, cast.credits);
    assert!(contract.active && !contract.failed);
}

#[test]
fn scarcity_supplies_are_absolute_and_do_not_scale_with_population() {
    for population in [5usize, POPULATION, 12] {
        let runtime = Runtime::new(
            Scenario::fde15_laboratory(
                SEED,
                LaboratoryOptions {
                    population,
                    household_size: 0,
                },
            )
            .unwrap(),
        )
        .unwrap();
        let cast = fde15_cast(&runtime);
        assert_eq!(
            balance(&runtime, cast.generator_account, cast.fuel),
            q(3_000),
            "fuel is an absolute stock"
        );
        assert_eq!(
            balance(&runtime, cast.generator_account, cast.parts),
            q(3_000),
            "spare parts are an absolute stock"
        );
        // The first contracted power period is held at construction, so the
        // absolute opening power is reserved, not available.
        let power =
            &runtime.world().economy().accounts[&cast.generator_account].balances[&cast.power];
        assert_eq!(power.reserved, q(3_000), "opening power funds period one");
        assert_eq!(power.available, Quantity::ZERO);
        // Wages and food remain the finite, population-scaled market stock.
        assert_eq!(
            balance(&runtime, cast.market_account, cast.food),
            q(i64::try_from(population).unwrap() * 100_000)
        );
    }
}

#[test]
fn an_integrated_scenario_that_cannot_hold_the_cast_is_rejected() {
    for population in [1usize, 4] {
        let scenario = Scenario::fde15_laboratory(
            SEED,
            LaboratoryOptions {
                population,
                household_size: 0,
            },
        );
        assert_eq!(
            scenario.err(),
            Some(RuntimeError::InvalidScenario),
            "population {population} cannot hold the three factions' cast"
        );
    }
}

#[test]
fn an_integrated_scenario_reset_rebuilds_the_same_kind_and_continues_equally() {
    let mut runtime = runtime();
    let before = fde15_cast(&runtime);
    let epoch = runtime.epoch();
    runtime.step_n(3).unwrap();
    runtime.reset(SEED + 1).unwrap();

    // Same kind, same factions and cast, same absolute scarcity stocks, and a
    // fresh epoch and world under the new seed.
    let after = fde15_cast(&runtime);
    assert_eq!(runtime.scenario().laboratory_kind, LaboratoryKind::Fde15);
    assert_eq!(runtime.scenario().seed, SEED + 1);
    assert_eq!(runtime.epoch(), epoch + 1);
    assert_eq!(runtime.world().tick(), Tick::ZERO);
    assert_eq!(
        (after.commander, after.deputy, after.steward, after.judge),
        (
            before.commander,
            before.deputy,
            before.steward,
            before.judge
        )
    );
    assert_eq!(after.generator_account, before.generator_account);
    assert_eq!(after.market_account, before.market_account);
    assert_eq!(
        balance(&runtime, after.generator_account, after.fuel),
        q(3_000)
    );
    assert_eq!(
        balance(&runtime, after.generator_account, after.parts),
        q(3_000)
    );
    // The opening power is held by the first contracted period, exactly as in
    // a scenario built directly with the new seed.
    let fresh = Runtime::new(
        Scenario::fde15_laboratory(
            SEED + 1,
            LaboratoryOptions {
                population: POPULATION,
                household_size: 0,
            },
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(runtime.state_hash().unwrap(), fresh.state_hash().unwrap());

    // Save/load and continuation after the reset are equal.
    let saved = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&saved).unwrap();
    assert_eq!(runtime.step_n(5).unwrap(), loaded.step_n(5).unwrap());
    assert_eq!(runtime.state_hash().unwrap(), loaded.state_hash().unwrap());
}

#[test]
fn scarcity_reduces_operation_and_has_real_economic_consequences() {
    let mut runtime = runtime();
    let cast = fde15_cast(&runtime);
    let contract = runtime.world().economy().contracts.keys().copied().next();
    let contract = contract.expect("the integrated economy has one contract");
    let fuel_opening = balance(&runtime, cast.generator_account, cast.fuel);
    assert_eq!(fuel_opening, q(3_000));

    // Ticks 1..=3: the generator runs while its absolute fuel lasts.
    for tick in 1..=3 {
        let step = runtime.step().unwrap();
        assert_eq!(step.tick, Tick::new(tick));
        let completed = event(&step, "production_completed");
        assert_eq!(completed.inputs["schedule_id"], "generator");
        assert!(!has_event(&step, "maintenance_blocked"));
    }

    // Tick 4: fuel is exhausted. The overhaul still completes, so the only
    // bottleneck is the real, known-zero stock, not an unknown or a denial.
    let fourth = runtime.step().unwrap();
    assert_eq!(fourth.tick, Tick::new(4));
    let job = event(&fourth, "maintenance_completed");
    assert_eq!(job.inputs["input_id"], "maintenance:overhaul:4");
    assert_eq!(job.inputs["result"]["outcome"], "completed");
    assert!(!job.effects.is_empty(), "the job consumed real spare parts");
    let starved = event(&fourth, "production_blocked");
    assert_eq!(starved.reason_code, ReasonCode::InsufficientResources);
    match last_outcome(&runtime) {
        ProductionOutcome::Blocked(bottlenecks) => match bottlenecks.as_slice() {
            [
                ProductionBottleneck::InputShortage {
                    resource,
                    needed,
                    available,
                },
            ] => {
                assert_eq!(*resource, cast.fuel);
                assert_eq!(*needed, q(1_000));
                assert_eq!(*available, Quantity::ZERO, "a known zero, not unknown");
            }
            other => panic!("expected a single fuel shortage, got {other:?}"),
        },
        other => panic!("expected blocked production, got {other:?}"),
    }
    // The economic consequence is a real settlement: the period was funded
    // while the directorate still produced.
    let settled_fourth = event(&fourth, "contract_period_settled");
    assert_eq!(settled_fourth.inputs["contract"], contract.0);
    assert_eq!(settled_fourth.reason_code, ReasonCode::Applied);
    assert!(!settled_fourth.effects.is_empty(), "goods and wages moved");
    assert_eq!(
        runtime
            .world()
            .economy()
            .contract_events
            .iter()
            .filter(|event| event.contract == contract && event.kind == ContractEventKind::Settled)
            .count(),
        1
    );

    // Ticks 5..=7 stay blocked by the same stock, while maintenance is granted.
    for _ in 0..3 {
        let step = runtime.step().unwrap();
        assert_eq!(
            event(&step, "production_blocked").reason_code,
            ReasonCode::InsufficientResources
        );
    }

    // Tick 8: spare parts run out, so the overhaul blocks, the covered schedule
    // is denied by maintenance, and the contract can no longer fund its next
    // period: the core fails it inside the settlement that could not renew it.
    let eighth = runtime.step().unwrap();
    assert_eq!(eighth.tick, Tick::new(8));
    let blocked_job = event(&eighth, "maintenance_blocked");
    assert_eq!(blocked_job.inputs["schedule_id"], "overhaul");
    assert_eq!(blocked_job.reason_code, ReasonCode::InsufficientResources);
    assert_eq!(
        blocked_job.inputs["result"]["reason"]["kind"],
        "insufficient_stock"
    );
    assert_eq!(
        blocked_job.inputs["result"]["reason"]["resource"],
        cast.parts.0
    );
    assert!(blocked_job.effects.is_empty());
    let denied = event(&eighth, "production_blocked");
    assert!(
        denied.caused_by.contains(&blocked_job.id),
        "the denial is caused by the blocked overhaul: {:?} vs {}",
        denied.caused_by,
        blocked_job.id
    );
    // Core reports every real bottleneck: the maintenance denial it derived and
    // the fuel stock that is still empty at this tick.
    assert_eq!(
        last_outcome(&runtime),
        ProductionOutcome::Blocked(vec![
            ProductionBottleneck::Maintenance(ProductionAvailability::Denied),
            ProductionBottleneck::InputShortage {
                resource: cast.fuel,
                needed: q(1_000),
                available: Quantity::ZERO,
            },
        ])
    );
    let settled_eighth = event(&eighth, "contract_period_settled");
    let failed = event(&eighth, "contract_failed");
    assert_eq!(failed.inputs["contract"], contract.0);
    assert_eq!(failed.inputs["cause"], "next_period_unfunded");
    assert_eq!(failed.reason_code, ReasonCode::InsufficientResources);
    assert!(
        failed.caused_by.contains(&settled_eighth.id),
        "the failure is the consequence of that settlement"
    );
    assert!(
        !runtime.world().economy().contracts[&contract].active,
        "the failed contract stops serving"
    );
    assert_eq!(
        runtime
            .world()
            .economy()
            .contract_events
            .iter()
            .filter(|event| event.contract == contract && event.kind == ContractEventKind::Failed)
            .count(),
        1
    );
    // The reduction is sustained, not a one-tick blip, and no further period is
    // settled once the contract has failed.
    for _ in 0..3 {
        let step = runtime.step().unwrap();
        assert_eq!(
            event(&step, "production_blocked").reason_code,
            ReasonCode::InsufficientResources
        );
        assert!(!has_event(&step, "contract_period_settled"));
        assert!(!has_event(&step, "production_completed"));
    }
}

#[test]
fn a_court_custody_order_suspends_the_commander_and_a_deputy_covers() {
    let mut runtime = runtime();
    let cast = fde15_cast(&runtime);
    for _ in 0..8 {
        runtime.step().unwrap();
    }
    let fired = arrest_commander(&mut runtime, &cast);
    assert_eq!(fired.tick, Tick::new(11));

    let order = runtime
        .world()
        .justice()
        .orders
        .last()
        .expect("one custody order");
    assert_eq!(order.target, cast.commander);
    assert_eq!(order.action, OrderAction::Custody);
    assert_eq!(order.issuer, cast.court);
    assert!(order.executed && order.executor == Some(cast.court));

    // Custody restricts action; it is not guilt and it is not removal.
    assert!(detained(&runtime, cast.commander));
    assert!(
        runtime.world().justice().cases.is_empty(),
        "no case, no finding, no guilt"
    );
    assert!(
        runtime
            .world()
            .justice()
            .effects
            .iter()
            .all(|effect| matches!(effect, JusticeEffect::PhysicalCustodyIntent { .. })),
        "custody intent only"
    );
    let held = titular(
        runtime.world(),
        cast.generator,
        cast.commander_office,
        cast.commander,
    );
    assert_eq!(held.len(), 1, "the titular assignment is preserved");
    assert!(held[0].suspended);
    assert!(held[0].end.is_none() && held[0].end_reason.is_none());

    // Institutional cover: an existing eligible member, never the titular.
    let cover = acting(runtime.world(), cast.generator, cast.commander_office)
        .into_iter()
        .filter(|assignment| assignment.end.is_none())
        .collect::<Vec<_>>();
    assert_eq!(cover.len(), 1, "exactly one holder covers the office");
    assert_eq!(cover[0].person, cast.deputy);
    assert_ne!(cover[0].person, cast.commander);
    assert_ne!(cover[0].person, cast.judge);
    assert!(cover[0].temporary, "temporary service, not a new titular");
    assert!(cover[0].end.is_none() && cover[0].end_reason.is_none());
    // The office still has its cardinality and its suspended holder: no vacancy
    // was created by custody.
    let office = office(runtime.world(), cast.generator, cast.commander_office);
    assert_eq!(office.cardinality, 1);
    assert!(
        office
            .titular
            .iter()
            .any(|assignment| assignment.person == cast.commander && assignment.suspended)
    );
}

#[test]
fn proven_innocence_plus_release_restores_the_commander_and_ends_temporary_service() {
    let mut runtime = runtime();
    let cast = fde15_cast(&runtime);
    for _ in 0..8 {
        runtime.step().unwrap();
    }
    arrest_commander(&mut runtime, &cast);
    open_case_at_hearing(&mut runtime, &cast, "fde15-innocence");

    // Proven innocence: the court's finding is real and audited, but custody is
    // a host fact, so the commander stays suspended and covered until release.
    let finding = record_finding(&mut runtime, &cast, "fde15-innocence", Finding::Innocent);
    assert!(has_event(&finding, "command_applied"));
    assert_eq!(
        runtime.world().justice().cases["fde15-innocence"].outcome,
        Some(Finding::Innocent)
    );
    assert_eq!(
        runtime.world().justice().cases["fde15-innocence"].stage,
        CaseStage::Acquitted
    );
    assert!(
        titular(
            runtime.world(),
            cast.generator,
            cast.commander_office,
            cast.commander
        )[0]
        .suspended
    );
    assert!(
        acting(runtime.world(), cast.generator, cast.commander_office)
            .iter()
            .all(|assignment| assignment.end.is_none()),
        "temporary service continues until the host releases the commander"
    );

    // Release: proven innocence restores the titular assignment and ends the
    // temporary service, keeping it in the record.
    runtime
        .enqueue(status_command(
            &runtime,
            "release",
            cast.commander,
            LifeChange::Released,
        ))
        .unwrap();
    let released = runtime.step().unwrap();
    applied(&runtime, "release");
    let release_event = command_event(&runtime, "release");
    let applied_event = released
        .events
        .iter()
        .find(|event| event.id == release_event)
        .expect("the release was applied in this tick");
    assert_eq!(applied_event.kind, "command_applied");
    assert_eq!(
        applied_event.inputs["result"], true,
        "core reports a real custody change"
    );
    assert!(!detained(&runtime, cast.commander));
    let held = titular(
        runtime.world(),
        cast.generator,
        cast.commander_office,
        cast.commander,
    );
    assert_eq!(held.len(), 1);
    assert!(!held[0].suspended, "the titular assignment is restored");
    assert!(held[0].end.is_none() && held[0].end_reason.is_none());
    let cover = acting(runtime.world(), cast.generator, cast.commander_office);
    assert_eq!(
        cover.len(),
        1,
        "the ended temporary service stays in the record"
    );
    assert_eq!(
        cover[0].end_reason,
        Some(AssignmentEndReason::TemporaryServiceEnded)
    );
    assert!(cover[0].end.is_some() && cover[0].temporary);
    assert_eq!(cover[0].person, cast.deputy);
}

#[test]
fn a_guilty_finding_removes_the_commander_and_preserves_history() {
    let mut runtime = runtime();
    let cast = fde15_cast(&runtime);
    for _ in 0..8 {
        runtime.step().unwrap();
    }
    arrest_commander(&mut runtime, &cast);
    open_case_at_hearing(&mut runtime, &cast, "fde15-guilt");
    let finding_tick = Tick::new(runtime.world().tick().get() + 1);
    let finding = record_finding(&mut runtime, &cast, "fde15-guilt", Finding::Guilty);
    assert!(has_event(&finding, "command_applied"));

    // Guilt removes the holder, permanently and with history.
    let held = titular(
        runtime.world(),
        cast.generator,
        cast.commander_office,
        cast.commander,
    );
    assert_eq!(held.len(), 1, "the ended assignment stays in the record");
    assert_eq!(held[0].end, Some(finding_tick));
    assert_eq!(held[0].end_reason, Some(AssignmentEndReason::GuiltyFinding));
    let office = office(runtime.world(), cast.generator, cast.commander_office);
    assert!(
        office
            .history
            .iter()
            .any(|assignment| assignment.person == cast.commander
                && assignment.end == Some(finding_tick)
                && assignment.end_reason == Some(AssignmentEndReason::GuiltyFinding)),
        "the removed assignment is archived in office history"
    );
    let organization = organization_named(runtime.world(), GENERATOR);
    assert!(
        organization
            .history
            .iter()
            .any(|entry| entry.starts_with("suspended:")),
        "the suspension itself stays in institutional history"
    );
    assert!(
        organization
            .history
            .iter()
            .any(|entry| entry.starts_with("finding:")),
        "the finding stays in institutional history"
    );
    // Guilt is not a release: custody remains a host fact.
    assert!(detained(&runtime, cast.commander));
    assert_eq!(
        runtime.world().justice().cases["fde15-guilt"].outcome,
        Some(Finding::Guilty)
    );
    assert_eq!(
        runtime.world().justice().cases["fde15-guilt"].stage,
        CaseStage::Convicted
    );
    assert!(
        !runtime.world().justice().cases["fde15-guilt"]
            .filings
            .is_empty()
    );
    // Core rule observed: the finding ends the titular assignment and leaves the
    // temporary service in place, so the office keeps its cover and no new
    // titular is appointed by the finding alone.
    let cover = acting(runtime.world(), cast.generator, cast.commander_office);
    assert_eq!(cover.len(), 1);
    assert_eq!(cover[0].person, cast.deputy);
    assert!(cover[0].end.is_none() && cover[0].temporary);
    assert_eq!(
        organization_named(runtime.world(), GENERATOR).active_holder(cast.commander_office),
        Some(cast.deputy),
        "the deputy is the acting holder of the office"
    );
    assert_eq!(
        titular(
            runtime.world(),
            cast.generator,
            cast.commander_office,
            cast.deputy
        )
        .len(),
        0,
        "temporary cover is not promoted to the titular seat"
    );
}

#[test]
fn a_host_resupply_restores_maintenance_and_production() {
    let mut runtime = runtime();
    let cast = fde15_cast(&runtime);
    let mut blocked_job = 0;
    for tick in 1..=8 {
        let step = runtime.step().unwrap();
        assert_eq!(step.tick, Tick::new(tick));
        if tick == 8 {
            blocked_job = event(&step, "maintenance_blocked").id;
        }
    }
    assert_eq!(
        balance(&runtime, cast.generator_account, cast.fuel),
        Quantity::ZERO,
        "the fuel stock is a known zero"
    );
    assert_eq!(
        balance(&runtime, cast.generator_account, cast.parts),
        q(1_000),
        "one overhaul of spare parts is left"
    );

    // Host resupply through the existing command path. Fuel and parts are
    // absolute quantities, injected into the faction's real account.
    runtime
        .enqueue(inject_command(
            &runtime,
            "fuel-resupply",
            cast.generator_account,
            cast.fuel,
            q(5_000),
            "host fuel resupply",
        ))
        .unwrap();
    runtime
        .enqueue(inject_command(
            &runtime,
            "parts-resupply",
            cast.generator_account,
            cast.parts,
            q(10_000),
            "host spare parts resupply",
        ))
        .unwrap();
    // Ticks 9..=11 belong to the maintenance period whose overhaul was blocked,
    // so production stays denied by maintenance instead of by stock, citing the
    // blocked job.
    for tick in 9..=11 {
        let step = runtime.step().unwrap();
        assert_eq!(step.tick, Tick::new(tick));
        let denied = event(&step, "production_blocked");
        assert_eq!(denied.reason_code, ReasonCode::Ineligible);
        assert_eq!(
            last_outcome(&runtime),
            ProductionOutcome::Blocked(vec![ProductionBottleneck::Maintenance(
                ProductionAvailability::Denied
            )]),
            "stock is back; the derived denial is the only bottleneck left"
        );
        assert!(!has_event(&step, "maintenance_completed"));
        assert!(!has_event(&step, "production_completed"));
        assert!(
            denied.caused_by.contains(&blocked_job),
            "the denial still cites the blocked overhaul"
        );
    }

    // The next due overhaul completes and the schedule it covers runs again.
    let twelfth = runtime.step().unwrap();
    assert_eq!(twelfth.tick, Tick::new(12));
    applied(&runtime, "fuel-resupply");
    applied(&runtime, "parts-resupply");
    let job = event(&twelfth, "maintenance_completed");
    assert_eq!(job.inputs["input_id"], "maintenance:overhaul:12");
    assert_eq!(job.inputs["result"]["outcome"], "completed");
    assert!(!job.effects.is_empty(), "the job consumed real spare parts");
    let completed = event(&twelfth, "production_completed");
    assert_eq!(completed.inputs["schedule_id"], "generator");
    assert!(
        completed.caused_by.contains(&job.id),
        "production cites the overhaul that granted maintenance"
    );
    assert_eq!(
        balance(&runtime, cast.generator_account, cast.fuel),
        q(4_000),
        "the injected fuel funds exactly one run"
    );
    assert_eq!(
        balance(&runtime, cast.generator_account, cast.parts),
        q(9_000),
        "the injected parts fund exactly one overhaul"
    );
    // Recovery is sustained.
    for _ in 0..2 {
        let step = runtime.step().unwrap();
        assert!(has_event(&step, "production_completed"));
    }
}

/// The whole story, then save, load and continue: continuation is equal.
#[test]
fn the_whole_story_saves_loads_and_continues_equally() {
    let mut runtime = runtime();
    let cast = fde15_cast(&runtime);
    let contract = runtime.world().economy().contracts.keys().copied().next();

    // 1. Scarcity reduces operation and has real economic consequences.
    let mut settled = 0;
    let mut failed = 0;
    for _ in 0..8 {
        let step = runtime.step().unwrap();
        settled += step
            .events
            .iter()
            .filter(|event| event.kind == "contract_period_settled")
            .count();
        failed += step
            .events
            .iter()
            .filter(|event| event.kind == "contract_failed")
            .count();
    }
    assert_eq!((settled, failed), (2, 1));
    assert!(!runtime.world().economy().contracts[&contract.unwrap()].active);

    // 2. The host resupplies fuel and the court starts the arrest.
    runtime
        .enqueue(inject_command(
            &runtime,
            "fuel-resupply",
            cast.generator_account,
            cast.fuel,
            q(5_000),
            "host fuel resupply",
        ))
        .unwrap();
    let fired = arrest_commander(&mut runtime, &cast);
    assert!(has_event(&fired, "justice_execute_order_applied"));
    assert!(detained(&runtime, cast.commander));
    assert!(
        titular(
            runtime.world(),
            cast.generator,
            cast.commander_office,
            cast.commander
        )[0]
        .suspended
    );

    // 3. Proven innocence, then release ends the temporary service.
    open_case_at_hearing(&mut runtime, &cast, "fde15-story");
    record_finding(&mut runtime, &cast, "fde15-story", Finding::Innocent);
    runtime
        .enqueue(status_command(
            &runtime,
            "release",
            cast.commander,
            LifeChange::Released,
        ))
        .unwrap();
    // 4. The host also resupplies spare parts, so the next overhaul can run.
    runtime
        .enqueue(inject_command(
            &runtime,
            "parts-resupply",
            cast.generator_account,
            cast.parts,
            q(10_000),
            "host spare parts resupply",
        ))
        .unwrap();
    runtime.step().unwrap();
    assert!(!detained(&runtime, cast.commander));
    let held = titular(
        runtime.world(),
        cast.generator,
        cast.commander_office,
        cast.commander,
    );
    assert!(!held[0].suspended && held[0].end.is_none());

    // Save at the end of the story and continue from the same state.
    let json = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&json).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    assert_eq!(loaded.world().tick(), runtime.world().tick());
    assert_eq!(
        titular(
            loaded.world(),
            cast.generator,
            cast.commander_office,
            cast.commander
        ),
        titular(
            runtime.world(),
            cast.generator,
            cast.commander_office,
            cast.commander
        )
    );

    let mut resumed = Vec::new();
    for _ in 0..3 {
        let a = runtime.step().unwrap();
        let b = loaded.step().unwrap();
        assert_eq!(a, b, "continuation is equal at tick {}", a.tick.get());
        resumed.push(a);
    }
    // 5. Recovery: the overhaul completes again and production runs again.
    assert_eq!(resumed[0].tick, Tick::new(15));
    assert!(!has_event(&resumed[0], "production_completed"));
    assert_eq!(resumed[1].tick, Tick::new(16));
    assert!(has_event(&resumed[1], "maintenance_completed"));
    let completed = event(&resumed[1], "production_completed");
    assert_eq!(completed.inputs["schedule_id"], "generator");
    for step in &resumed[2..] {
        assert!(has_event(step, "production_completed"));
    }
}
