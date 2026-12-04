//! F2 acceptance: the FDE-15 fixture with real logical places, host-declared
//! routes, one real journey and one routed remote supply period whose economic
//! effects are canonical and inspectable. Geometry stays in `fde-environment`;
//! nothing here constructs a map or a tile.
use std::collections::{BTreeMap, BTreeSet};

use fde_core::economy::{AccountOwner, StockLocation};
use fde_core::world::{
    ContractCommand, ContractInput, CurrentPosition, JourneyStatus, RouteAvailability,
    RouteEvidence, WorldError,
};
use fde_runtime::{
    Command, CommandPayload, CommandStatus, LaboratoryKind, LaboratoryOptions, LaboratorySpace,
    Runtime, RuntimeError, Scenario, estimate_tick_budget,
};
use fde_types::{LocationId, OrganizationId, PersonId, ResourceId, Tick};

const SEED: u64 = 1517;
const POPULATION: usize = 8;
const GENERATOR_SITE: u64 = 1;
const MARKET_SITE: u64 = 2;
const COURT_SITE: u64 = 3;
const CREDITS: ResourceId = ResourceId(1);
const POWER: ResourceId = ResourceId(5);

/// The map-independent canonical space a host would resolve from geometry:
/// the commander and deputy at the directorate, the judge at the court, the
/// steward and the independents in the market quadrant.
fn spatial_space(population: usize) -> LaboratorySpace {
    LaboratorySpace {
        source: "generated.v1".into(),
        market: Some(LocationId(MARKET_SITE)),
        locations: (1..=u64::try_from(population).unwrap())
            .map(|id| {
                let site = match id {
                    1 | 2 => GENERATOR_SITE,
                    4 => COURT_SITE,
                    _ => MARKET_SITE,
                };
                (PersonId(id), LocationId(site))
            })
            .collect(),
    }
}

fn spatial(population: usize) -> Scenario {
    Scenario::fde15_laboratory_with_space(
        SEED,
        LaboratoryOptions {
            population,
            household_size: 0,
        },
        spatial_space(population),
    )
    .unwrap()
}

fn spatial_runtime() -> Runtime {
    let mut scenario = spatial(POPULATION);
    // Scheduled work (production, maintenance, remote arrivals) must be the
    // only economic actor so balances are exact.
    scenario.config.actors.clear();
    Runtime::new(scenario).unwrap()
}

fn balance(runtime: &Runtime, account: fde_core::economy::AccountId, resource: ResourceId) -> i64 {
    runtime.world().economy().accounts[&account]
        .balances
        .get(&resource)
        .map_or(0, |balance| balance.available.scaled())
}

fn reserved(runtime: &Runtime, account: fde_core::economy::AccountId, resource: ResourceId) -> i64 {
    runtime.world().economy().accounts[&account]
        .balances
        .get(&resource)
        .map_or(0, |balance| balance.reserved.scaled())
}

fn in_transit(
    runtime: &Runtime,
    account: fde_core::economy::AccountId,
    resource: ResourceId,
) -> i64 {
    runtime.world().economy().accounts[&account]
        .balances
        .get(&resource)
        .map_or(0, |balance| balance.in_transit.scaled())
}

fn total(runtime: &Runtime, resource: ResourceId) -> i64 {
    runtime
        .world()
        .economy()
        .accounts
        .values()
        .map(|account| {
            account.balances.get(&resource).map_or(0, |balance| {
                balance.available.scaled()
                    + balance.reserved.scaled()
                    + balance.in_transit.scaled()
                    + balance.inaccessible.scaled()
            })
        })
        .sum()
}

fn person_wallet(
    runtime: &Runtime,
    person: PersonId,
    site: LocationId,
) -> Option<fde_core::economy::AccountId> {
    runtime
        .world()
        .economy()
        .accounts
        .values()
        .find(|account| {
            account.owner == AccountOwner::Person(person)
                && account.location == Some(StockLocation(site.0))
        })
        .map(|account| account.id)
}

fn person_wallet_from_scenario(
    scenario: &Scenario,
    person: PersonId,
    site: LocationId,
) -> Option<fde_core::economy::AccountId> {
    scenario
        .world
        .economy()
        .accounts
        .values()
        .find(|account| {
            account.owner == AccountOwner::Person(person)
                && account.location == Some(StockLocation(site.0))
        })
        .map(|account| account.id)
}

fn contract_evidence(runtime: &Runtime) -> (fde_core::economy::ContractId, RouteEvidence) {
    let contract = runtime
        .world()
        .economy()
        .contracts
        .values()
        .next()
        .expect("the spatial fixture declares its remote supply contract");
    (
        contract.id,
        RouteEvidence {
            route: contract.route.clone().expect("remote route summary"),
            claims: contract.capacity_claims.clone(),
            availability: RouteAvailability::Open,
            expires_at: Tick::new(100_000),
        },
    )
}

#[test]
fn connected_fde15_all_30_actors_settle_paid_work_within_24_ticks() {
    let mut runtime = Runtime::new(spatial(30)).unwrap();
    runtime.step_n(24).unwrap();
    let work_receipts = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "action_settled")
        .filter_map(|event| {
            Some((
                event.actor?,
                event.inputs["outcome"]["intent_id"]["action_id"].as_u64()?,
            ))
        })
        .filter(|(_, action_id)| *action_id == 3)
        .map(|(actor, _)| actor)
        .collect::<BTreeSet<_>>();
    for id in 1..=30 {
        assert!(
            work_receipts.contains(&PersonId(id)),
            "connected FDE15 actor {id} has no paid Work settlement within 24 ticks"
        );
    }
}

#[test]
fn the_spatial_fixture_places_three_factions_accounts_and_facilities_at_logical_locations() {
    let scenario = spatial(POPULATION);
    assert_eq!(scenario.laboratory_kind, LaboratoryKind::Fde15);
    let space = scenario.laboratory_space.clone().expect("declared space");
    assert_eq!(space.market, Some(LocationId(MARKET_SITE)));
    assert_eq!(
        scenario.world.current_position(PersonId(1)),
        Some(CurrentPosition::KnownAt(LocationId(GENERATOR_SITE)))
    );
    assert_eq!(
        scenario.world.current_position(PersonId(3)),
        Some(CurrentPosition::KnownAt(LocationId(MARKET_SITE)))
    );
    assert_eq!(
        scenario.world.current_position(PersonId(4)),
        Some(CurrentPosition::KnownAt(LocationId(COURT_SITE)))
    );
    // The three organization accounts are at their stable logical sites and so
    // are the person accounts.
    for (index, site) in [GENERATOR_SITE, MARKET_SITE, COURT_SITE]
        .into_iter()
        .enumerate()
    {
        let account = &scenario.world.economy().accounts[&scenario.accounts[index]];
        assert_eq!(
            account.location,
            Some(StockLocation(site)),
            "organization account {index}"
        );
    }
    for (offset, actor) in scenario.world.people().keys().enumerate() {
        let account = &scenario.world.economy().accounts[&scenario.accounts[3 + offset]];
        assert_eq!(
            account.location,
            space.locations.get(actor).map(|site| StockLocation(site.0))
        );
    }
    assert_eq!(scenario.world.institutions().organizations.len(), 3);
    // The connected and headless forms keep the full automated cast.
    assert_eq!(scenario.config.actors.len(), POPULATION);
    assert_eq!(
        Scenario::fde15_laboratory(
            SEED,
            LaboratoryOptions {
                population: POPULATION,
                household_size: 0
            }
        )
        .unwrap()
        .config
        .actors
        .len(),
        POPULATION
    );
    // Each person has one zero-stock travel wallet at every other logical site;
    // the bound home wallet remains the action wallet and never travels.
    for (offset, actor) in scenario.world.people().keys().enumerate() {
        let home = space.locations[actor];
        assert_eq!(
            scenario.world.economy().accounts[&scenario.accounts[3 + offset]].location,
            Some(StockLocation(home.0))
        );
        for site in [LocationId(1), LocationId(2), LocationId(3)] {
            assert!(
                person_wallet_from_scenario(&scenario, *actor, site).is_some(),
                "person {} needs a wallet at site {}",
                actor.0,
                site.0
            );
        }
    }
    // Routes are host/fixture-declared canonical observations, not geometry.
    let world = serde_json::to_value(&scenario.world).unwrap();
    let routes = &world["movement"]["routes"];
    assert_eq!(
        routes["fde15:corridor:generator-market"]["from"],
        GENERATOR_SITE
    );
    assert_eq!(routes["fde15:corridor:generator-market"]["to"], MARKET_SITE);
    assert_eq!(routes["fde15:corridor:market-court"]["from"], MARKET_SITE);
    assert_eq!(routes["fde15:corridor:market-court"]["to"], COURT_SITE);
    assert_eq!(routes["fde15:corridor:generator-market"]["status"], "open");
    assert_eq!(routes["fde15:corridor:generator-market"]["duration"], 1);
    // One remote contract, funded one period ahead, with the mouth at the
    // generator and the customer at the market.
    let contract = scenario
        .world
        .economy()
        .contracts
        .values()
        .next()
        .expect("remote contract");
    assert!(contract.active && !contract.suspended);
    assert!(contract.pending_shipment.is_none());
    assert_eq!(contract.customer, scenario.accounts[1]);
    assert_eq!(contract.provider, scenario.accounts[0]);
    let route = contract.route.as_ref().unwrap();
    assert_eq!(
        route.locations,
        vec![StockLocation(GENERATOR_SITE), StockLocation(MARKET_SITE)]
    );
    let escrow = &scenario.world.economy().accounts[&contract.payment_account.unwrap()];
    assert_eq!(escrow.location, Some(StockLocation(GENERATOR_SITE)));
    assert_eq!(
        escrow.owner,
        AccountOwner::Organization(OrganizationId(2)),
        "the customer funds a remote period at the provider site"
    );
    assert!(contract.goods_reservation.is_some());
    assert!(contract.payment_reservation.is_some());
}

#[test]
fn a_fixture_declared_route_completes_exactly_one_real_journey_and_replays() {
    let mut runtime = spatial_runtime();
    assert_eq!(
        runtime.world().current_position(PersonId(3)),
        Some(CurrentPosition::KnownAt(LocationId(MARKET_SITE)))
    );
    let command = Command::new(
        "travel:steward-to-generator",
        &runtime,
        CommandPayload::StartTravel {
            actor: PersonId(3),
            route_id: "fde15:corridor:market-generator".into(),
        },
    );
    assert_eq!(
        runtime.enqueue(command.clone()).unwrap().status,
        CommandStatus::Queued
    );
    runtime.step().unwrap();
    assert_eq!(
        runtime.world().current_position(PersonId(3)),
        Some(CurrentPosition::InTransit { journey_id: 1 })
    );
    let arrival = runtime.step().unwrap();
    assert_eq!(
        runtime.world().current_position(PersonId(3)),
        Some(CurrentPosition::KnownAt(LocationId(GENERATOR_SITE)))
    );
    let journeys = runtime.world().journeys();
    assert_eq!(journeys.len(), 1);
    assert_eq!(journeys[&1].status, JourneyStatus::Arrived);
    let arrived = arrival
        .events
        .iter()
        .find(|event| event.kind == "journey_arrived")
        .expect("a real arrival event");
    assert_eq!(arrived.actor, Some(PersonId(3)));
    let ancestors = runtime.causes(arrived.id).unwrap();
    assert!(
        ancestors
            .iter()
            .any(|event| event.kind == "command_applied"),
        "the admission is an ancestor of the arrival"
    );
    assert!(
        !ancestors.is_empty(),
        "the arrival keeps its causal ancestry"
    );
    // A later tick cannot deliver the same journey again.
    runtime.step().unwrap();
    assert_eq!(
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "journey_arrived")
            .count(),
        1
    );
    let saved = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&saved).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    assert_eq!(loaded.step().unwrap(), runtime.step().unwrap());
    let replayed = Runtime::replay(
        runtime.scenario().clone(),
        runtime.epoch(),
        runtime.input_log(),
        runtime.world().tick(),
    )
    .unwrap();
    assert_eq!(
        replayed.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
}

#[test]
fn a_routed_supply_period_delivers_power_and_settles_payment_with_conserved_stocks() {
    let mut runtime = spatial_runtime();
    let generator = runtime.scenario().accounts[0];
    let market = runtime.scenario().accounts[1];
    let (contract_id, evidence) = contract_evidence(&runtime);
    let escrow = runtime.world().economy().contracts[&contract_id]
        .payment_account
        .unwrap();
    runtime.step_n(3).unwrap();
    let credits_before = total(&runtime, CREDITS);
    let power_before = total(&runtime, POWER);
    let generator_power = balance(&runtime, generator, POWER);
    let market_power = balance(&runtime, market, POWER);
    let generator_credits = balance(&runtime, generator, CREDITS);

    let dispatch = CommandInputBuilder::new(
        "host:fde15:power-period:1",
        Tick::new(4),
        ContractCommand::DispatchPeriod {
            contract: contract_id,
            evidence,
        },
    );
    let command = Command::new(
        "dispatch:power-period-1",
        &runtime,
        CommandPayload::Contract {
            input: dispatch.input.clone(),
        },
    );
    runtime.enqueue(command).unwrap();
    let dispatched = runtime.step().unwrap();
    let applied = dispatched
        .events
        .iter()
        .find(|event| event.kind == "command_applied")
        .expect("the routed period dispatch is audited");
    assert_eq!(
        runtime.world().economy().contracts[&contract_id].pending_shipment,
        Some(fde_core::economy::ShipmentId(1))
    );
    assert_eq!(
        reserved(&runtime, generator, POWER),
        0,
        "the standing period hold becomes the shipment"
    );
    assert_eq!(
        in_transit(&runtime, generator, POWER),
        3000,
        "the same goods are in transit, not destroyed"
    );
    assert_eq!(
        balance(&runtime, generator, POWER),
        generator_power,
        "goods were already reserved; dispatch does not also debit available stock"
    );
    assert_eq!(balance(&runtime, market, POWER), market_power);
    assert_eq!(total(&runtime, POWER), power_before, "no power is minted");

    let arrived_step = runtime.step().unwrap();
    let arrived = arrived_step
        .events
        .iter()
        .find(|event| event.kind == "contract_shipment_arrived")
        .expect("the routed shipment arrives");
    assert_eq!(arrived.inputs["shipment"], 1);
    assert_eq!(arrived.inputs["contract"], contract_id.0);
    assert_eq!(
        runtime.world().economy().shipments[&fde_core::economy::ShipmentId(1)].status,
        fde_core::economy::ShipmentStatus::Delivered
    );
    assert_eq!(
        runtime.world().economy().contracts[&contract_id].last_paid_period,
        Some(1)
    );
    assert!(
        runtime.world().economy().contracts[&contract_id]
            .pending_shipment
            .is_none()
    );
    assert_eq!(balance(&runtime, market, POWER), market_power + 3000);
    assert_eq!(in_transit(&runtime, generator, POWER), 0);
    assert_eq!(
        balance(&runtime, generator, POWER),
        generator_power,
        "delivery moves stock, it does not re-produce it"
    );
    assert_eq!(reserved(&runtime, escrow, CREDITS), 0);
    assert_eq!(
        balance(&runtime, generator, CREDITS),
        generator_credits + 8000
    );
    assert_eq!(
        total(&runtime, CREDITS),
        credits_before,
        "no money is minted"
    );
    // The causal chain reaches the dispatch admission, and the effects expose
    // the real accounts and stocks to an inspector.
    let ancestors = runtime.causes(arrived.id).unwrap();
    assert!(ancestors.iter().any(|event| event.id == applied.id));
    assert!(
        arrived
            .effects
            .iter()
            .any(|effect| effect.path.contains("/economy/accounts/")),
        "arrival effects expose account stock changes: {:?}",
        arrived.effects
    );
    assert!(
        runtime
            .world()
            .economy()
            .ledger
            .iter()
            .any(|entry| entry.cause.starts_with("shipment_arrival")),
        "the delivery is a real ledger movement"
    );
    assert_eq!(total(&runtime, POWER), power_before);
}

struct CommandInputBuilder {
    input: ContractInput,
}

impl CommandInputBuilder {
    fn new(id: &str, at: Tick, command: ContractCommand) -> Self {
        Self {
            input: ContractInput {
                input_id: id.into(),
                observed_at: at,
                source: "laboratory.fde15.v1".into(),
                proof: format!("limit-tests:{id}"),
                command,
            },
        }
    }
}

/// The connected default keeps the autonomous cast. The traveler's wallet is a
/// physical store at the market site, so the traveler is unavailable while at
/// the generator (but never fatal); every other actor keeps deciding and
/// settling, and returning to the wallet site makes the traveler eligible
/// again. The bound wallet itself never moves.
#[test]
fn default_autonomous_actors_keep_deciding_around_journey_return_and_routed_supply() {
    let mut runtime = Runtime::new(spatial(POPULATION)).unwrap();
    assert_eq!(runtime.config().actors.len(), POPULATION);
    let bound = runtime.scenario().accounts[3 + 2];
    assert_eq!(
        runtime.world().economy().accounts[&bound].location,
        Some(StockLocation(MARKET_SITE))
    );
    let mut events = Vec::new();
    runtime
        .enqueue(Command::new(
            "outbound",
            &runtime,
            CommandPayload::StartTravel {
                actor: PersonId(3),
                route_id: "fde15:corridor:market-generator".into(),
            },
        ))
        .unwrap();
    events.extend(runtime.step().unwrap().events);
    events.extend(runtime.step().unwrap().events);
    assert_eq!(
        runtime.world().current_position(PersonId(3)),
        Some(CurrentPosition::KnownAt(LocationId(GENERATOR_SITE)))
    );
    // Core still refuses a direct action from the wallet's site: the runtime
    // boundary marks the traveler unavailable, it does not relax the guard.
    let mut probe = runtime.world().clone();
    assert_eq!(
        probe.start_action(PersonId(3), 4),
        Err(WorldError::InvalidMovement)
    );
    // First post-arrival tick: this used to abort every actor's decision.
    events.extend(runtime.step().unwrap().events);

    let market = runtime.scenario().accounts[1];
    let generator = runtime.scenario().accounts[0];
    let (contract_id, evidence) = contract_evidence(&runtime);
    let escrow = runtime.world().economy().contracts[&contract_id]
        .payment_account
        .unwrap();
    let power_before = total(&runtime, POWER);
    let credits_before = total(&runtime, CREDITS);
    let market_power = balance(&runtime, market, POWER);
    let generator_credits = balance(&runtime, generator, CREDITS);
    assert_eq!(reserved(&runtime, escrow, CREDITS), 8000);
    runtime
        .enqueue(Command::new(
            "dispatch-default-autonomy",
            &runtime,
            CommandPayload::Contract {
                input: CommandInputBuilder::new(
                    "host:fde15:power-period:default-autonomy",
                    Tick::new(4),
                    ContractCommand::DispatchPeriod {
                        contract: contract_id,
                        evidence,
                    },
                )
                .input
                .clone(),
            },
        ))
        .unwrap();
    events.extend(runtime.step().unwrap().events); // tick 4: dispatch applied
    events.extend(runtime.step().unwrap().events); // tick 5: delayed arrival
    // The return trip starts from the generator wallet and restores the
    // traveler's eligibility once back at the bound wallet's site.
    assert!(
        person_wallet(&runtime, PersonId(3), LocationId(GENERATOR_SITE)).is_some(),
        "a travel wallet at the generator lets the steward start the return trip"
    );
    runtime
        .enqueue(Command::new(
            "return",
            &runtime,
            CommandPayload::StartTravel {
                actor: PersonId(3),
                route_id: "fde15:corridor:generator-market".into(),
            },
        ))
        .unwrap();
    events.extend(runtime.step().unwrap().events);
    events.extend(runtime.step().unwrap().events);
    events.extend(runtime.step().unwrap().events);
    events.extend(runtime.step().unwrap().events);
    assert_eq!(
        runtime.world().current_position(PersonId(3)),
        Some(CurrentPosition::KnownAt(LocationId(MARKET_SITE)))
    );
    assert_eq!(
        runtime.world().economy().accounts[&bound].location,
        Some(StockLocation(MARKET_SITE)),
        "the bound wallet never moves"
    );
    assert_eq!(
        person_wallet(&runtime, PersonId(3), LocationId(GENERATOR_SITE))
            .and_then(|account| runtime.world().economy().accounts[&account].location),
        Some(StockLocation(GENERATOR_SITE))
    );
    // Autonomous urgency/economic decisions by the other cast members continue
    // while the traveler is away, with real settlements.
    assert!(
        events.iter().any(|event| {
            event.kind == "decision"
                && event.actor != Some(PersonId(3))
                && event.inputs["selected"].is_object()
        }),
        "nontravelers keep selecting actions"
    );
    assert!(
        events.iter().any(|event| event.kind == "action_settled"),
        "autonomous actions really settle"
    );
    // The away traveler is audited as no-candidate/unavailable, not fatal.
    assert!(events.iter().any(|event| {
        event.kind == "decision"
            && event.actor == Some(PersonId(3))
            && event.tick.get() >= 3
            && event.tick.get() <= 5
            && event.inputs["selected"].is_null()
            && event.inputs["rejected"]
                .as_array()
                .is_some_and(|rejected| !rejected.is_empty())
    }));
    // Back home the steward decides again.
    assert!(
        events.iter().any(|event| {
            event.kind == "decision"
                && event.actor == Some(PersonId(3))
                && event.tick.get() >= 7
                && event.inputs["selected"].is_object()
        }),
        "the returned traveler is eligible again"
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == "journey_arrived")
            .count(),
        2,
        "outbound and return each arrive exactly once"
    );
    // Routed supply stays a delayed, conserved physical flow with autonomous
    // decisions running alongside it.
    let arrived = events
        .iter()
        .find(|event| event.kind == "contract_shipment_arrived")
        .expect("the delayed routed supply arrives");
    assert_eq!(arrived.inputs["shipment"], 1);
    assert_eq!(balance(&runtime, market, POWER), market_power + 3000);
    assert_eq!(
        balance(&runtime, generator, CREDITS),
        generator_credits + 8000
    );
    assert_eq!(reserved(&runtime, escrow, CREDITS), 0);
    assert_eq!(total(&runtime, POWER), power_before);
    assert_eq!(total(&runtime, CREDITS), credits_before);
    // Continuation and replay preserve the whole autonomous/spatial state.
    let saved = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&saved).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    assert_eq!(loaded.step().unwrap(), runtime.step().unwrap());
    let replayed = Runtime::replay(
        runtime.scenario().clone(),
        runtime.epoch(),
        runtime.input_log(),
        runtime.world().tick(),
    )
    .unwrap();
    assert_eq!(
        replayed.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
}

#[test]
fn the_spatial_scenario_declares_a_budget_that_covers_its_scheduled_work() {
    let scenario = spatial(POPULATION);
    let bound = estimate_tick_budget(&scenario.world, &scenario.config).unwrap();
    assert!(
        u64::try_from(scenario.config.max_events).unwrap() >= bound.events,
        "declared retention must hold the estimated one-tick bound"
    );
    let mut runtime = Runtime::new(scenario).unwrap();
    let result = runtime.step().unwrap();
    assert!(
        u64::try_from(result.events.len()).unwrap() <= bound.events,
        "emitted events stay inside the declared estimate"
    );
}

#[test]
fn snapshot_continuation_reseed_and_resize_preserve_the_spatial_fixture() {
    let mut runtime = spatial_runtime();
    runtime.step_n(2).unwrap();
    let saved = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&saved).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    assert_eq!(loaded.step().unwrap(), runtime.step().unwrap());

    // Reseed rebuilds the same kind, places and host-declared routes.
    runtime.reset(SEED + 1).unwrap();
    assert_eq!(runtime.scenario().laboratory_kind, LaboratoryKind::Fde15);
    assert_eq!(
        runtime.scenario().laboratory_space,
        Some(spatial_space(POPULATION))
    );
    assert_eq!(
        runtime.world().current_position(PersonId(2)),
        Some(CurrentPosition::KnownAt(LocationId(GENERATOR_SITE)))
    );
    assert_eq!(
        runtime.world().economy().accounts[&runtime.scenario().accounts[1]].location,
        Some(StockLocation(MARKET_SITE))
    );
    assert!(
        runtime
            .world()
            .economy()
            .contracts
            .values()
            .next()
            .unwrap()
            .route
            .is_some()
    );
    let reseeded = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&reseeded).unwrap();
    assert_eq!(loaded.step_n(3).unwrap(), runtime.step_n(3).unwrap());

    // A resize with a host space keeps every logical place explicit.
    runtime
        .reset_laboratory_with_space(SEED + 2, POPULATION + 2, spatial_space(POPULATION + 2))
        .unwrap();
    for actor in 1..=(POPULATION as u64 + 2) {
        assert!(
            matches!(
                runtime.world().current_position(PersonId(actor)),
                Some(CurrentPosition::KnownAt(_))
            ),
            "person {actor} keeps a declared place"
        );
    }
    // A resize without a new space keeps the previous places and leaves the
    // new people explicitly unknown rather than inventing a location.
    runtime.reset_laboratory(SEED + 3, POPULATION + 3).unwrap();
    assert_eq!(
        runtime.world().current_position(PersonId(3)),
        Some(CurrentPosition::KnownAt(LocationId(MARKET_SITE)))
    );
    assert_eq!(
        runtime
            .world()
            .current_position(PersonId(POPULATION as u64 + 3)),
        Some(CurrentPosition::Unknown)
    );
    let resized = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&resized).unwrap();
    assert_eq!(loaded.step_n(2).unwrap(), runtime.step_n(2).unwrap());
}

#[test]
fn invalid_authored_spaces_are_rejected_without_mutation() {
    let cases = [
        LaboratorySpace {
            source: "generated.v1".into(),
            market: None,
            locations: spatial_space(POPULATION).locations,
        },
        LaboratorySpace {
            source: "generated.v1".into(),
            market: Some(LocationId(COURT_SITE)),
            locations: spatial_space(POPULATION).locations,
        },
        LaboratorySpace {
            source: "generated.v1".into(),
            market: Some(LocationId(MARKET_SITE)),
            locations: BTreeMap::from([
                (PersonId(1), LocationId(GENERATOR_SITE)),
                (PersonId(2), LocationId(4)),
            ]),
        },
        LaboratorySpace {
            source: "generated.v1".into(),
            market: Some(LocationId(MARKET_SITE)),
            locations: BTreeMap::from([(PersonId(9), LocationId(MARKET_SITE))]),
        },
        LaboratorySpace {
            source: "generated.v1".into(),
            market: Some(LocationId(MARKET_SITE)),
            locations: BTreeMap::from([(PersonId(1), LocationId(0))]),
        },
        LaboratorySpace {
            source: " ".into(),
            market: Some(LocationId(MARKET_SITE)),
            locations: spatial_space(POPULATION).locations,
        },
    ];
    for case in cases {
        assert!(
            matches!(
                Scenario::fde15_laboratory_with_space(
                    SEED,
                    LaboratoryOptions {
                        population: POPULATION,
                        household_size: 0
                    },
                    case.clone()
                ),
                Err(RuntimeError::InvalidScenario)
            ),
            "invalid authored space must be refused: {case:?}"
        );
    }
    // A rejected reset leaves the live runtime byte-identical.
    let mut runtime = spatial_runtime();
    runtime.step_n(2).unwrap();
    let before = runtime.save_json().unwrap();
    let rejected = Scenario::fde15_laboratory_with_space(
        SEED,
        LaboratoryOptions {
            population: POPULATION,
            household_size: 0,
        },
        LaboratorySpace {
            source: "generated.v1".into(),
            market: Some(LocationId(COURT_SITE)),
            locations: spatial_space(POPULATION).locations,
        },
    );
    assert!(rejected.is_err());
    assert_eq!(
        runtime.reset_laboratory_with_space(
            SEED + 1,
            POPULATION,
            LaboratorySpace {
                source: "generated.v1".into(),
                market: Some(LocationId(COURT_SITE)),
                locations: spatial_space(POPULATION).locations,
            }
        ),
        Err(RuntimeError::InvalidScenario)
    );
    assert_eq!(runtime.save_json().unwrap(), before);
    // Population below the declared cast remains a typed refusal.
    assert!(matches!(
        Scenario::fde15_laboratory_with_space(
            4,
            LaboratoryOptions {
                population: 4,
                household_size: 0
            },
            spatial_space(4)
        ),
        Err(RuntimeError::InvalidScenario)
    ));
}
