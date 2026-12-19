//! Host-resolved contract commands: a typed `CommandPayload::Contract` carries a
//! core `ContractInput` through the audited command phase. The host resolves
//! authority and route evidence; the runtime only orders, audits and applies.
//! Scheduler-owned verbs (`SettleLocalPeriod`, `Arrive`) have one authority.
use fde_core::{
    economy::{
        AccountId, AccountOwner, ContractEventKind, Economy, OpeningAccount, OpeningStock,
        RouteSummary, ShipmentStatus, StockLocation,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{
        ContractCommand, ContractInput, LifeChange, RouteAvailability, RouteEvidence,
        StatusObservation, World,
    },
};
use fde_runtime::{
    Command, CommandPayload, CommandStatus, LaboratoryOptions, ReasonCode, Runtime, RuntimeError,
    Scenario,
};
use fde_types::{PersonId, Quantity, ResourceId, Tick};

const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

struct Fixture {
    scenario: Scenario,
    provider: AccountId,
    customer: AccountId,
    escrow: AccountId,
}

/// Custom (non-laboratory) world: person 2 provides food from location 1 to
/// person 1 at location 2; person 1 also holds the escrow account at the
/// origin. People, institutions and rules come from the two-person laboratory.
fn fixture() -> Fixture {
    let lab = Scenario::laboratory_with_options(
        5,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
    )
    .unwrap();
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FOOD, "food")] {
        let mut definition = ResourceDefinition::stock(id, name, name, name);
        definition.transferable = true;
        catalogue.insert(definition).unwrap();
    }
    let open = |person: u64, location: u64, credits: i64, food: i64| OpeningAccount {
        owner: AccountOwner::Person(PersonId(person)),
        location: Some(StockLocation(location)),
        stock: vec![
            OpeningStock {
                resource: CREDITS,
                quantity: q(credits),
                cause: "fixture credits".into(),
            },
            OpeningStock {
                resource: FOOD,
                quantity: q(food),
                cause: "fixture food".into(),
            },
        ],
    };
    let (economy, accounts) = Economy::new(catalogue)
        .with_opening_accounts(vec![
            open(2, 1, 1_000, 10_000),
            open(1, 2, 10_000, 1_000),
            open(1, 1, 10_000, 1_000),
        ])
        .unwrap();
    let world = World::new(
        Tick::ZERO,
        lab.world.people().clone(),
        economy,
        lab.world.institutions().clone(),
        lab.world.justice().clone(),
        lab.world.action_config().clone(),
        lab.world.decision_config().clone(),
    )
    .unwrap();
    let mut config = lab.config.clone();
    config.actors.clear();
    Fixture {
        scenario: Scenario {
            schema_version: lab.schema_version,
            seed: 5,
            world,
            config,
            accounts: accounts.clone(),
            assumptions: vec![],
            laboratory: false,
            laboratory_options: None,
            laboratory_space: None,
            actor_selection_explicit: false,
            laboratory_kind: Default::default(),
        },
        provider: accounts[0],
        customer: accounts[1],
        escrow: accounts[2],
    }
}

fn evidence() -> RouteEvidence {
    RouteEvidence {
        route: RouteSummary {
            locations: vec![StockLocation(1), StockLocation(2)],
            duration: 3,
            capacity: q(5_000),
            risk: 0,
            maximum_accepted_risk: 10,
        },
        claims: vec![],
        availability: RouteAvailability::Open,
        expires_at: Tick::new(1_000),
    }
}

fn create_local(f: &Fixture, period_ticks: u64) -> ContractCommand {
    ContractCommand::CreateLocal {
        customer_by: AccountOwner::Person(PersonId(1)),
        provider_by: AccountOwner::Person(PersonId(2)),
        // Local service is co-located: the customer's origin-side account.
        customer: f.escrow,
        provider: f.provider,
        resource: FOOD,
        payment_resource: CREDITS,
        quantity_per_period: q(1_000),
        wage_per_period: q(500),
        period_ticks,
        late: None,
    }
}

fn create_remote(f: &Fixture) -> ContractCommand {
    ContractCommand::CreateRemote {
        customer_by: AccountOwner::Person(PersonId(1)),
        provider_by: AccountOwner::Person(PersonId(2)),
        customer: f.customer,
        provider: f.provider,
        escrow: f.escrow,
        resource: FOOD,
        payment_resource: CREDITS,
        quantity_per_period: q(1_000),
        wage_per_period: q(500),
        period_ticks: 4,
        evidence: evidence(),
        late: None,
    }
}

fn input(id: &str, at: u64, command: ContractCommand) -> ContractInput {
    ContractInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

/// A contract command that applies at the next tick, the only valid timestamp.
fn host(runtime: &Runtime, id: &str, command: ContractCommand) -> Command {
    let at = runtime.world().tick().get() + 1;
    Command::new(
        id,
        runtime,
        CommandPayload::Contract {
            input: input(id, at, command),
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

fn kinds(events: &[fde_runtime::CausalEvent]) -> Vec<&str> {
    events.iter().map(|event| event.kind.as_str()).collect()
}

#[test]
fn a_host_command_creates_a_local_contract_that_the_scheduler_then_settles() {
    let f = fixture();
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    runtime
        .enqueue(host(&runtime, "create", create_local(&f, 2)))
        .unwrap();
    let result = runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "create"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    let applied = result
        .events
        .iter()
        .find(|event| event.kind == "command_applied")
        .expect("applied command is audited");
    assert!(!applied.effects.is_empty(), "creation holds real reserves");
    assert_eq!(runtime.world().economy().contracts.len(), 1);
    assert_eq!(runtime.world().contract_receipts().len(), 1);

    // The scheduler, not the host, settles the period that falls due.
    let result = runtime.step().unwrap();
    assert!(kinds(&result.events).contains(&"contract_period_settled"));
    assert_eq!(
        runtime
            .world()
            .economy()
            .contract_events
            .iter()
            .filter(|event| event.kind == ContractEventKind::Settled)
            .count(),
        1
    );
}

#[test]
fn a_contract_stamped_for_another_tick_is_rejected_without_mutation() {
    let f = fixture();
    for (index, stamped) in [0_u64, 2].into_iter().enumerate() {
        let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
        let accounts = runtime.world().economy().accounts.clone();
        let id = format!("wrong-{index}");
        runtime
            .enqueue(Command::new(
                &id,
                &runtime,
                CommandPayload::Contract {
                    input: input(&id, stamped, create_local(&f, 2)),
                },
            ))
            .unwrap();
        let result = runtime.step().unwrap();
        assert_eq!(
            outcome(&runtime, &id),
            (CommandStatus::Rejected, ReasonCode::InvalidInput)
        );
        assert!(kinds(&result.events).contains(&"command_rejected"));
        assert!(runtime.world().economy().contracts.is_empty());
        assert!(runtime.world().contract_receipts().is_empty());
        assert_eq!(runtime.world().economy().accounts, accounts);
    }
}

#[test]
fn exact_retries_are_idempotent_and_conflicting_retries_are_rejected() {
    let f = fixture();
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    let command = host(&runtime, "create", create_local(&f, 2));
    let first = runtime.enqueue(command.clone()).unwrap();
    assert_eq!(runtime.enqueue(command.clone()).unwrap(), first);
    assert_eq!(runtime.input_log().len(), 1);

    // Same command ID, different contract: refused before it is queued.
    let mut conflicting = command.clone();
    conflicting.payload = CommandPayload::Contract {
        input: input("create", 1, create_local(&f, 3)),
    };
    assert_eq!(
        runtime.enqueue(conflicting),
        Err(RuntimeError::CommandIdConflict)
    );

    // A different command carrying the identical contract input is the core's
    // exact replay: applied again, with no second contract and no new effects.
    let mut replay = host(&runtime, "create-again", create_local(&f, 2));
    replay.payload = CommandPayload::Contract {
        input: input("create", 1, create_local(&f, 2)),
    };
    runtime.enqueue(replay).unwrap();
    // The same input ID with different content conflicts in the core.
    let mut clash = host(&runtime, "create-clash", create_local(&f, 2));
    clash.payload = CommandPayload::Contract {
        input: ContractInput {
            proof: "other proof".into(),
            ..input("create", 1, create_local(&f, 2))
        },
    };
    runtime.enqueue(clash).unwrap();
    let result = runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "create"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert_eq!(
        outcome(&runtime, "create-again"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert_eq!(
        outcome(&runtime, "create-clash"),
        (CommandStatus::Rejected, ReasonCode::ConflictingInput)
    );
    let applied: Vec<_> = result
        .events
        .iter()
        .filter(|event| event.kind == "command_applied")
        .collect();
    assert_eq!(applied.len(), 2);
    assert!(!applied[0].effects.is_empty());
    assert!(applied[1].effects.is_empty(), "replay changes nothing");
    assert_eq!(runtime.world().economy().contracts.len(), 1);
    assert_eq!(runtime.world().contract_receipts().len(), 1);
}

#[test]
fn scheduler_owned_verbs_are_invalid_host_commands() {
    let f = fixture();
    let mut scenario = f.scenario.clone();
    let contract = scenario
        .world
        .apply_contract(input("seed:local", 0, create_local(&f, 1)))
        .unwrap()
        .contract
        .unwrap();
    let mut runtime = Runtime::new(scenario).unwrap();
    // The period is due at tick 1, so a host settlement would otherwise work.
    runtime
        .enqueue(host(
            &runtime,
            "host-settle",
            ContractCommand::SettleLocalPeriod { contract },
        ))
        .unwrap();
    runtime
        .enqueue(host(
            &runtime,
            "host-arrive",
            ContractCommand::Arrive {
                shipment: fde_core::economy::ShipmentId(1),
            },
        ))
        .unwrap();
    let result = runtime.step().unwrap();
    for id in ["host-settle", "host-arrive"] {
        assert_eq!(
            outcome(&runtime, id),
            (CommandStatus::Rejected, ReasonCode::InvalidInput)
        );
    }
    let rejected = result
        .events
        .iter()
        .filter(|event| event.kind == "command_rejected")
        .count();
    assert_eq!(rejected, 2);
    // The single authority settled the period exactly once.
    let settlements: Vec<_> = runtime
        .world()
        .contract_receipts()
        .iter()
        .filter(|receipt| {
            matches!(
                receipt.input.command,
                ContractCommand::SettleLocalPeriod { .. }
            )
        })
        .map(|receipt| receipt.input.input_id.clone())
        .collect();
    assert_eq!(
        settlements,
        vec![format!("contract:settle:{}:1", contract.0)]
    );
}

fn status(runtime: &Runtime, id: &str, change: LifeChange) -> Command {
    Command::new(
        id,
        runtime,
        CommandPayload::Status {
            observation: StatusObservation {
                input_id: id.into(),
                subject: PersonId(1),
                observed_at: Tick::new(runtime.world().tick().get() + 1),
                change,
                source: "host".into(),
                proof: "confirmed".into(),
            },
        },
    )
}

#[test]
fn status_resolves_before_a_contract_accepted_earlier_in_the_same_tick() {
    let f = fixture();
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    runtime
        .enqueue(host(&runtime, "create", create_local(&f, 2)))
        .unwrap();
    runtime
        .enqueue(status(&runtime, "death", LifeChange::Dead))
        .unwrap();
    runtime.step().unwrap();
    assert_eq!(outcome(&runtime, "death").0, CommandStatus::Applied);
    // Had the contract run first it would have been created.
    assert_eq!(outcome(&runtime, "create").0, CommandStatus::Rejected);
    assert!(runtime.world().economy().contracts.is_empty());
    assert!(runtime.world().contract_receipts().is_empty());
}

/// Steps one tick and returns the events produced by it.
fn tick(runtime: &mut Runtime) -> Vec<fde_runtime::CausalEvent> {
    runtime.step().unwrap().events
}

#[test]
fn every_host_contract_verb_is_audited_and_replays_from_a_save() {
    let f = fixture();
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    // tick 1: remote creation; 2: suspend; 3: resume; 4: dispatch (period 1 due)
    runtime
        .enqueue(host(&runtime, "create", create_remote(&f)))
        .unwrap();
    tick(&mut runtime);
    assert_eq!(
        outcome(&runtime, "create"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    let contract = *runtime.world().economy().contracts.keys().next().unwrap();
    // Whole-contract controls assert control of the provider account.
    let owner = AccountOwner::Person(PersonId(2));
    for (id, command) in [
        (
            "suspend",
            ContractCommand::Suspend {
                by: owner,
                contract,
                cause: "route survey".into(),
            },
        ),
        (
            "resume",
            ContractCommand::Resume {
                by: owner,
                contract,
            },
        ),
    ] {
        runtime.enqueue(host(&runtime, id, command)).unwrap();
        let events = tick(&mut runtime);
        assert_eq!(
            outcome(&runtime, id),
            (CommandStatus::Applied, ReasonCode::Applied),
            "{id}: {events:?}"
        );
    }
    runtime
        .enqueue(host(
            &runtime,
            "dispatch",
            ContractCommand::DispatchPeriod {
                contract,
                evidence: evidence(),
            },
        ))
        .unwrap();
    tick(&mut runtime);
    assert_eq!(
        outcome(&runtime, "dispatch"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    let shipment = *runtime.world().economy().shipments.keys().next().unwrap();
    for (id, command) in [
        (
            "block",
            ContractCommand::Block {
                shipment,
                cause: "landslide".into(),
            },
        ),
        (
            "delay",
            ContractCommand::Delay {
                shipment,
                new_arrival: Tick::new(9),
                cause: "reopened".into(),
            },
        ),
        (
            "cancel-shipment",
            ContractCommand::CancelShipment {
                by: AccountOwner::Person(PersonId(2)),
                shipment,
                cause: "bridge lost".into(),
            },
        ),
    ] {
        runtime.enqueue(host(&runtime, id, command)).unwrap();
        let events = tick(&mut runtime);
        assert_eq!(
            outcome(&runtime, id),
            (CommandStatus::Applied, ReasonCode::Applied),
            "{id}: {events:?}"
        );
    }
    assert_eq!(
        runtime.world().economy().shipments[&shipment].status,
        ShipmentStatus::Cancelled
    );

    // A save taken after the last verb continues with identical results.
    let mut loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    for _ in 0..4 {
        assert_eq!(loaded.step().unwrap(), runtime.step().unwrap());
    }
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// Applies `command` at the next tick and returns its status and reason.
fn apply(runtime: &mut Runtime, id: &str, command: ContractCommand) -> (CommandStatus, ReasonCode) {
    runtime.enqueue(host(runtime, id, command)).unwrap();
    tick(runtime);
    outcome(runtime, id)
}

#[test]
fn loss_deferral_failure_and_cancellation_are_audited_host_verbs() {
    let applied = (CommandStatus::Applied, ReasonCode::Applied);
    let f = fixture();
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    assert_eq!(apply(&mut runtime, "create", create_remote(&f)), applied);
    let contract = *runtime.world().economy().contracts.keys().next().unwrap();
    let provider = AccountOwner::Person(PersonId(2));
    while runtime.world().tick().get() < 3 {
        tick(&mut runtime);
    }
    let dispatch = ContractCommand::DispatchPeriod {
        contract,
        evidence: evidence(),
    };
    assert_eq!(apply(&mut runtime, "dispatch", dispatch), applied);
    let shipment = *runtime.world().economy().shipments.keys().next().unwrap();
    let lose = ContractCommand::Lose {
        shipment,
        cause: "river crossing failed".into(),
    };
    assert_eq!(apply(&mut runtime, "lose", lose), applied);
    assert_eq!(
        runtime.world().economy().shipments[&shipment].status,
        ShipmentStatus::Lost
    );
    // Deferral converts periods that elapsed uncovered: period 2 ends at tick 8.
    while runtime.world().tick().get() < 7 {
        tick(&mut runtime);
    }
    let defer = ContractCommand::DeferPeriod {
        by: provider,
        contract,
        cause: "wait for rebuilt bridge".into(),
    };
    assert_eq!(apply(&mut runtime, "defer", defer), applied);
    let cancel = ContractCommand::Cancel {
        by: provider,
        contract,
    };
    assert_eq!(apply(&mut runtime, "cancel", cancel), applied);
    assert!(!runtime.world().economy().contracts[&contract].active);

    // Failure ends a second remote contract; an ended one cannot fail again.
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    assert_eq!(apply(&mut runtime, "create", create_remote(&f)), applied);
    let fail = |cause: &str| ContractCommand::Fail {
        by: provider,
        contract,
        cause: cause.into(),
    };
    assert_eq!(
        apply(&mut runtime, "fail", fail("provider closed")),
        applied
    );
    assert_eq!(
        apply(&mut runtime, "fail-again", fail("provider closed twice")).0,
        CommandStatus::Rejected
    );

    // A local contract ends by CancelLocal from a live party.
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    assert_eq!(apply(&mut runtime, "create", create_local(&f, 5)), applied);
    let local = *runtime.world().economy().contracts.keys().next().unwrap();
    let cancel_local = ContractCommand::CancelLocal {
        by: AccountOwner::Person(PersonId(1)),
        contract: local,
    };
    assert_eq!(apply(&mut runtime, "cancel-local", cancel_local), applied);
    assert!(!runtime.world().economy().contracts[&local].active);
}

/// The scheduler derives its core input IDs (`contract:settle:<c>:<t>`,
/// `contract:arrive:<s>:<t>`). A host input claiming one could pre-empt that
/// scheduled work in the shared core journal, so the prefixes are reserved.
#[test]
fn host_inputs_cannot_claim_scheduler_reserved_input_ids() {
    let f = fixture();
    for reserved in ["contract:settle:1:1", "contract:arrive:1:1"] {
        let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
        let mut command = host(&runtime, "create", create_local(&f, 2));
        if let CommandPayload::Contract { input } = &mut command.payload {
            input.input_id = reserved.into();
        }
        runtime.enqueue(command).unwrap();
        runtime.step().unwrap();
        assert_eq!(
            outcome(&runtime, "create"),
            (CommandStatus::Rejected, ReasonCode::InvalidInput),
            "{reserved}"
        );
        assert!(runtime.world().economy().contracts.is_empty());
        assert!(runtime.world().contract_receipts().is_empty());
    }
}
