//! Scheduled remote shipment arrivals: every due contract shipment arrives
//! through the real core `Arrive` input, in shipment ID order, before scheduled
//! production. The cause is the event that dispatched it plus same-tick applied
//! commands; a refusal is an audited rejection and the tick continues.
use fde_core::{
    economy::{
        AccountId, AccountOwner, ContractId, Economy, OpeningAccount, OpeningStock, RecipeId,
        RouteSummary, ShipmentId, ShipmentStatus, StockLocation,
    },
    resources::{Catalogue, ProductionAuthority, ResourceDefinition},
    world::{
        ContractCommand, ContractInput, LifeChange, ProductionAvailability, ProductionCommand,
        ProductionInput, ProductionOutcome, RouteAvailability, RouteEvidence, StatusObservation,
        World,
    },
};
use fde_runtime::{
    CausalEvent, Command, CommandPayload, CommandStatus, LaboratoryOptions, ProductionSchedule,
    ReasonCode, Runtime, Scenario,
};
use fde_types::{PersonId, Quantity, ResourceId, Tick};

const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const PROVIDER_OWNER: AccountOwner = AccountOwner::Person(PersonId(2));
const CUSTOMER_OWNER: AccountOwner = AccountOwner::Person(PersonId(1));

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

struct Fixture {
    scenario: Scenario,
    provider: AccountId,
    recipe: RecipeId,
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

fn input(id: &str, at: u64, command: ContractCommand) -> ContractInput {
    ContractInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

/// Person 2 supplies food from location 1 to person 1 at location 2, in
/// `contracts` identical remote contracts created at tick 0 (period 4, route
/// duration 3: dispatch is due at tick 4 and arrival at tick 7). A kitchen
/// recipe lets a production schedule share the arrival tick.
fn fixture(contracts: usize) -> Fixture {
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
            open(2, 1, 100_000, 100_000),
            open(1, 2, 100_000, 1_000),
            open(1, 1, 100_000, 1_000),
        ])
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        lab.world.people().clone(),
        economy,
        lab.world.institutions().clone(),
        lab.world.justice().clone(),
        lab.world.action_config().clone(),
        lab.world.decision_config().clone(),
    )
    .unwrap();
    let [provider, customer, escrow] = [accounts[0], accounts[1], accounts[2]];
    let ProductionOutcome::Registered(recipe) = world
        .apply_production(ProductionInput {
            input_id: "register:kitchen".into(),
            observed_at: Tick::ZERO,
            source: "scenario.v1".into(),
            proof: "kitchen".into(),
            command: ProductionCommand::RegisterRecipe {
                source: "fixture_kitchen".into(),
                output: FOOD,
                output_capacity: q(5_000),
                labor_capacity: q(5_000),
                inputs: vec![(CREDITS, q(5))],
                authority: ProductionAuthority::Fde,
            },
        })
        .unwrap()
        .outcome
    else {
        panic!("recipe registered");
    };
    for index in 0..contracts {
        world
            .apply_contract(input(
                &format!("seed:create:{index}"),
                0,
                ContractCommand::CreateRemote {
                    customer_by: CUSTOMER_OWNER,
                    provider_by: PROVIDER_OWNER,
                    customer,
                    provider,
                    escrow,
                    resource: FOOD,
                    payment_resource: CREDITS,
                    quantity_per_period: q(1_000),
                    wage_per_period: q(500),
                    period_ticks: 4,
                    evidence: evidence(),
                    late: None,
                },
            ))
            .unwrap();
    }
    let mut config = lab.config.clone();
    config.actors.clear();
    Fixture {
        scenario: Scenario {
            schema_version: lab.schema_version,
            seed: 5,
            world,
            config,
            accounts,
            assumptions: vec![],
            laboratory: false,
            laboratory_options: None,
            laboratory_space: None,
            actor_selection_explicit: false,
            laboratory_kind: Default::default(),
        },
        provider,
        recipe,
    }
}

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

fn dispatch(runtime: &Runtime, id: &str, contract: ContractId) -> Command {
    host(
        runtime,
        id,
        ContractCommand::DispatchPeriod {
            contract,
            evidence: evidence(),
        },
    )
}

/// Steps to the tick before `tick`, ready to enqueue commands applying at it.
fn advance_to(runtime: &mut Runtime, tick: u64) {
    while runtime.world().tick().get() < tick {
        runtime.step().unwrap();
    }
}

fn tick(runtime: &mut Runtime) -> Vec<CausalEvent> {
    runtime.step().unwrap().events
}

fn named<'a>(events: &'a [CausalEvent], kind: &str) -> Vec<&'a CausalEvent> {
    events.iter().filter(|event| event.kind == kind).collect()
}

fn only_applied_command(runtime: &Runtime, id: &str) -> u64 {
    runtime
        .events()
        .iter()
        .find(|event| {
            event.kind == "command_applied" && event.inputs["result"]["input"]["input_id"] == id
        })
        .unwrap_or_else(|| panic!("{id} was applied"))
        .id
}

#[test]
fn a_due_shipment_arrives_once_before_production_caused_by_its_dispatch() {
    let f = fixture(1);
    let mut scenario = f.scenario.clone();
    scenario.config.production = vec![ProductionSchedule {
        id: "kitchen".into(),
        by: PROVIDER_OWNER,
        account: f.provider,
        recipe: f.recipe,
        quantity: q(1_000),
        labor: q(1_000),
        first_tick: 1,
        every: 1,
        access: ProductionAvailability::Granted,
        maintenance: ProductionAvailability::Granted,
    }];
    let mut runtime = Runtime::new(scenario).unwrap();
    advance_to(&mut runtime, 3);
    runtime
        .enqueue(dispatch(&runtime, "dispatch", ContractId(1)))
        .unwrap();
    tick(&mut runtime);
    let dispatched = only_applied_command(&runtime, "dispatch");
    let shipment = *runtime.world().economy().shipments.keys().next().unwrap();
    let customer_food =
        |r: &Runtime| r.world().economy().accounts[&AccountId(2)].balances[&FOOD].available;
    let before = customer_food(&runtime);
    assert!(named(&tick(&mut runtime), "contract_shipment_arrived").is_empty());
    assert!(named(&tick(&mut runtime), "contract_shipment_arrived").is_empty());

    // A command accepted for the arrival tick is a same-tick cause as well.
    runtime
        .enqueue(Command::new(
            "gift",
            &runtime,
            CommandPayload::Inject {
                account: AccountId(1),
                resource: FOOD,
                amount: q(1),
                cause: "gift".into(),
            },
        ))
        .unwrap();
    let events = tick(&mut runtime);
    assert_eq!(runtime.world().tick(), Tick::new(7));
    let arrived = named(&events, "contract_shipment_arrived");
    assert_eq!(arrived.len(), 1, "{events:#?}");
    let arrival = arrived[0];
    assert_eq!(arrival.rule_id, "world.contracts.v1");
    assert_eq!(
        arrival.inputs["input_id"],
        format!("contract:arrive:{}:7", shipment.0)
    );
    assert_eq!(arrival.inputs["shipment"], shipment.0);
    assert!(!arrival.effects.is_empty());
    let gift = named(&events, "command_applied")[0].id;
    assert_eq!(arrival.caused_by, vec![dispatched, gift]);
    assert_eq!(
        customer_food(&runtime),
        before.checked_add(q(1_000)).unwrap()
    );
    assert_eq!(
        runtime.world().economy().shipments[&shipment].status,
        ShipmentStatus::Delivered
    );

    // Deliveries precede production within the tick.
    let production = events
        .iter()
        .find(|event| event.kind.starts_with("production_"))
        .expect("production ran at the arrival tick");
    assert!(arrival.id < production.id);

    // Arrival happens exactly once.
    for _ in 0..3 {
        let events = tick(&mut runtime);
        assert!(named(&events, "contract_shipment_arrived").is_empty());
        assert!(named(&events, "contract_arrival_rejected").is_empty());
    }
    let arrivals = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "contract_shipment_arrived")
        .count();
    assert_eq!(arrivals, 1);
}

#[test]
fn several_due_shipments_arrive_in_shipment_id_order() {
    let f = fixture(2);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    advance_to(&mut runtime, 3);
    // Accepted in reverse order, yet shipment IDs follow application order.
    runtime
        .enqueue(dispatch(&runtime, "dispatch-2", ContractId(2)))
        .unwrap();
    runtime
        .enqueue(dispatch(&runtime, "dispatch-1", ContractId(1)))
        .unwrap();
    tick(&mut runtime);
    let shipments: Vec<ShipmentId> = runtime
        .world()
        .economy()
        .shipments
        .keys()
        .copied()
        .collect();
    assert_eq!(shipments.len(), 2);
    advance_to(&mut runtime, 6);
    let events = tick(&mut runtime);
    let arrived = named(&events, "contract_shipment_arrived");
    let order: Vec<_> = arrived
        .iter()
        .map(|event| event.inputs["shipment"].as_u64().unwrap())
        .collect();
    assert_eq!(order, shipments.iter().map(|s| s.0).collect::<Vec<_>>());
    assert!(arrived[0].id < arrived[1].id);
    // Each arrival is caused by its own dispatch.
    let dispatches = [
        only_applied_command(&runtime, "dispatch-2"),
        only_applied_command(&runtime, "dispatch-1"),
    ];
    assert_eq!(arrived[0].caused_by, vec![dispatches[0]]);
    assert_eq!(arrived[1].caused_by, vec![dispatches[1]]);
}

#[test]
fn blocked_and_delayed_shipments_arrive_only_when_due_and_exactly_once() {
    let f = fixture(1);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    advance_to(&mut runtime, 3);
    runtime
        .enqueue(dispatch(&runtime, "dispatch", ContractId(1)))
        .unwrap();
    tick(&mut runtime);
    let dispatched = only_applied_command(&runtime, "dispatch");
    let shipment = *runtime.world().economy().shipments.keys().next().unwrap();
    runtime
        .enqueue(host(
            &runtime,
            "block",
            ContractCommand::Block {
                shipment,
                cause: "landslide".into(),
            },
        ))
        .unwrap();
    tick(&mut runtime); // tick 5
    // Past its original due tick 7 a blocked shipment produces nothing.
    for _ in 6..=9 {
        let events = tick(&mut runtime);
        assert!(named(&events, "contract_shipment_arrived").is_empty());
        assert!(named(&events, "contract_arrival_rejected").is_empty());
    }
    runtime
        .enqueue(host(
            &runtime,
            "delay",
            ContractCommand::Delay {
                shipment,
                new_arrival: Tick::new(12),
                cause: "reopened".into(),
            },
        ))
        .unwrap();
    for _ in 10..=11 {
        let events = tick(&mut runtime);
        assert!(named(&events, "contract_shipment_arrived").is_empty());
    }
    let events = tick(&mut runtime);
    assert_eq!(runtime.world().tick(), Tick::new(12));
    let arrived = named(&events, "contract_shipment_arrived");
    assert_eq!(arrived.len(), 1);
    // The dispatch is still the cause after the block and delay.
    assert!(arrived[0].caused_by.contains(&dispatched));
    for _ in 0..3 {
        assert!(named(&tick(&mut runtime), "contract_shipment_arrived").is_empty());
    }
}

#[test]
fn a_death_in_transit_does_not_block_the_physical_arrival() {
    // Core finding: `Arrive` asserts no owner control. Delivery is a physical
    // fact and property obligations survive death, so the shipment still lands.
    let f = fixture(1);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    advance_to(&mut runtime, 3);
    runtime
        .enqueue(dispatch(&runtime, "dispatch", ContractId(1)))
        .unwrap();
    tick(&mut runtime);
    runtime
        .enqueue(Command::new(
            "death",
            &runtime,
            CommandPayload::Status {
                observation: StatusObservation {
                    input_id: "death".into(),
                    subject: PersonId(1),
                    observed_at: Tick::new(5),
                    change: LifeChange::Dead,
                    source: "host".into(),
                    proof: "confirmed".into(),
                },
            },
        ))
        .unwrap();
    advance_to(&mut runtime, 6);
    let events = tick(&mut runtime);
    assert_eq!(named(&events, "contract_shipment_arrived").len(), 1);
    assert!(named(&events, "contract_arrival_rejected").is_empty());
}

#[test]
fn a_host_cannot_hijack_a_scheduled_arrival_through_its_reserved_input_id() {
    let f = fixture(2);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    advance_to(&mut runtime, 3);
    runtime
        .enqueue(dispatch(&runtime, "dispatch", ContractId(1)))
        .unwrap();
    tick(&mut runtime);
    let dispatched = only_applied_command(&runtime, "dispatch");
    let shipment = *runtime.world().economy().shipments.keys().next().unwrap();
    advance_to(&mut runtime, 6);
    // A host input claiming the scheduler's input ID for this very tick would
    // pre-empt the arrival in the shared core journal. The prefix is reserved,
    // so the claim is rejected and the arrival still happens on schedule.
    // (With valid state, core `Arrive` has no other reachable refusal; the
    // runtime's audited-rejection branch remains a defensive path.)
    let squatted = format!("contract:arrive:{}:7", shipment.0);
    runtime
        .enqueue(Command::new(
            "squat",
            &runtime,
            CommandPayload::Contract {
                input: input(
                    &squatted,
                    7,
                    ContractCommand::DispatchPeriod {
                        contract: ContractId(2),
                        evidence: evidence(),
                    },
                ),
            },
        ))
        .unwrap();
    let events = tick(&mut runtime);
    assert_eq!(runtime.world().tick(), Tick::new(7));
    let squat = named(&events, "command_rejected");
    assert_eq!(squat.len(), 1);
    assert_eq!(squat[0].reason_code, ReasonCode::InvalidInput);
    assert!(squat[0].effects.is_empty());
    assert!(named(&events, "contract_arrival_rejected").is_empty());
    let arrived = named(&events, "contract_shipment_arrived");
    assert_eq!(arrived.len(), 1);
    assert_eq!(arrived[0].inputs["input_id"], squatted);
    // Only the dispatch explains the arrival; a rejected command changes nothing.
    assert_eq!(arrived[0].caused_by, vec![dispatched]);
    assert_eq!(
        runtime.world().economy().shipments[&shipment].status,
        ShipmentStatus::Delivered
    );
    assert!(named(&tick(&mut runtime), "contract_shipment_arrived").is_empty());
}

#[test]
fn the_dispatch_cause_cursor_is_canonical_and_replays_from_a_save() {
    let f = fixture(1);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    assert!(!runtime.save_json().unwrap().contains("shipment_causes"));
    advance_to(&mut runtime, 3);
    runtime
        .enqueue(dispatch(&runtime, "dispatch", ContractId(1)))
        .unwrap();
    tick(&mut runtime);
    let dispatched = only_applied_command(&runtime, "dispatch");
    let save = runtime.save_json().unwrap();
    assert!(save.contains("shipment_causes"));
    let mut loaded = Runtime::load_json(&save).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    for _ in 0..4 {
        assert_eq!(loaded.step().unwrap(), runtime.step().unwrap());
    }
    let arrival = runtime
        .events()
        .iter()
        .find(|event| event.kind == "contract_shipment_arrived")
        .unwrap();
    assert_eq!(arrival.caused_by, vec![dispatched]);
    // A delivered shipment leaves the cursor; the wire form is empty again.
    assert!(!runtime.save_json().unwrap().contains("shipment_causes"));

    // Tampering with the cursor fails the replay check on load.
    let tampered = save.replace("\"shipment_causes\":{\"1\":", "\"shipment_causes\":{\"2\":");
    assert_ne!(tampered, save);
    assert!(Runtime::load_json(&tampered).is_err());
}

#[test]
fn a_cancelled_shipment_never_arrives_and_leaves_the_cursor() {
    let f = fixture(1);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    advance_to(&mut runtime, 3);
    runtime
        .enqueue(dispatch(&runtime, "dispatch", ContractId(1)))
        .unwrap();
    tick(&mut runtime);
    let shipment = *runtime.world().economy().shipments.keys().next().unwrap();
    assert!(runtime.save_json().unwrap().contains("shipment_causes"));
    runtime
        .enqueue(host(
            &runtime,
            "cancel",
            ContractCommand::CancelShipment {
                by: PROVIDER_OWNER,
                shipment,
                cause: "bridge lost".into(),
            },
        ))
        .unwrap();
    tick(&mut runtime);
    assert_eq!(
        runtime.input_log().last().unwrap().outcome.status,
        CommandStatus::Applied
    );
    assert!(!runtime.save_json().unwrap().contains("shipment_causes"));
    for _ in 0..5 {
        let events = tick(&mut runtime);
        assert!(named(&events, "contract_shipment_arrived").is_empty());
        assert!(named(&events, "contract_arrival_rejected").is_empty());
    }
}

#[test]
fn arrivals_count_inside_the_existing_scheduled_work_phase() {
    let f = fixture(1);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    runtime.set_profiler_enabled(true);
    advance_to(&mut runtime, 3);
    runtime
        .enqueue(dispatch(&runtime, "dispatch", ContractId(1)))
        .unwrap();
    advance_to(&mut runtime, 7);
    let snapshot = runtime.profile_snapshot();
    assert_eq!(snapshot.phases["scheduled_work"].work_items, 1);
    assert!(
        snapshot.phases.len() <= 8,
        "no phase was added: {:?}",
        snapshot.phases.keys().collect::<Vec<_>>()
    );
}

#[test]
fn an_arithmetic_failure_on_arrival_discards_the_tick_instead_of_auditing_a_rejection() {
    // A destination balance with 500 scaled units of headroom cannot receive
    // the 1_000 food arriving at tick 7. Overflow is not a domain refusal: the
    // whole candidate tick is discarded and nothing is audited.
    let mut f = fixture(1);
    let customer = f.scenario.accounts[1];
    let held = f.scenario.world.economy().accounts[&customer].balances[&FOOD].available;
    f.scenario
        .world
        .inject_resource(
            customer,
            FOOD,
            q(i64::MAX - held.scaled() - 500),
            "near_capacity",
        )
        .unwrap();
    let mut runtime = Runtime::new(f.scenario).unwrap();
    advance_to(&mut runtime, 3);
    runtime
        .enqueue(dispatch(&runtime, "dispatch", ContractId(1)))
        .unwrap();
    advance_to(&mut runtime, 6);
    let before = runtime.save_json().unwrap();
    assert!(runtime.step().is_err(), "an overflow must not be audited");
    assert_eq!(runtime.save_json().unwrap(), before);
}
