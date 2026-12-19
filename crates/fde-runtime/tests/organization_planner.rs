//! Stage 2 Wave 2 slice 6a: the runtime-owned organization planner. Every
//! `period_ticks` after scheduled work, it compares each declared supply
//! lane's cover (available plus in-transit, never reserved) with the
//! two-period-plus-lead reorder rule and drives a real remote supply contract
//! through core: create, dispatch the due period with host-observed lane
//! evidence, suspend at the target cover and resume on the next shortfall.
use serde_json::{Value, json};

use fde_core::{
    economy::{
        AccountId, AccountOwner, CapacityClaim, CapacityPoolId, Economy, OpeningAccount,
        OpeningStock, RouteSummary, StockLocation,
    },
    institutions::{GovernancePolicy, Institutions, Organization},
    resources::{Catalogue, ResourceDefinition},
    world::{ContractCommand, ContractInput, RouteAvailability, RouteEvidence, World},
};
use fde_runtime::{
    CausalEvent, Command, CommandPayload, CommandStatus, LaboratoryOptions, LaneFunding,
    LaneRemittance, LaneTier, MAX_PLANNER_COOLDOWN, MAX_PLANNER_ORDERS, OpeningLane, PlannerConfig,
    ReasonCode, Runtime, RuntimeError, Scenario, SupplyLane, TravelPolicy,
};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};

const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const MARKET: OrganizationId = OrganizationId(3);
const FARM: OrganizationId = OrganizationId(4);
const LANE: &str = "food-1-2";

fn q(units: i64) -> Quantity {
    Quantity::from_scaled(units * 1_000).unwrap()
}

fn qv(units: i64) -> Value {
    serde_json::to_value(q(units)).unwrap()
}

struct Setup {
    provider_food: i64,
    customer_food: i64,
    escrow_credits: i64,
    provider_owner: OrganizationId,
    provider_credits: i64,
    /// A market-owned purse at the provider's site.
    funder_credits: i64,
    /// Credits in the market's pantry account at its own site.
    pantry_credits: i64,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            provider_food: 1_000,
            customer_food: 0,
            escrow_credits: 100,
            provider_owner: FARM,
            provider_credits: 0,
            funder_credits: 0,
            pantry_credits: 0,
        }
    }
}

struct Fixture {
    scenario: Scenario,
    provider: AccountId,
    customer: AccountId,
    escrow: AccountId,
    pantry: AccountId,
    /// A second farm account at the provider's site.
    till: AccountId,
    /// A market-owned purse at the provider's site.
    funder: AccountId,
    /// An account of the provider's owner at the market's site.
    landing: AccountId,
}

/// Farm (org 4) holds food at site 1; the market (org 3) sells at site 2 and
/// keeps a credits escrow at the farm's site plus a pantry at its own site.
fn fixture(setup: Setup) -> Fixture {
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
    let open = |org: OrganizationId, site: u64, credits: i64, food: i64| OpeningAccount {
        owner: AccountOwner::Organization(org),
        location: Some(StockLocation(site)),
        stock: [(CREDITS, credits), (FOOD, food)]
            .into_iter()
            .filter(|(_, amount)| *amount > 0)
            .map(|(resource, amount)| OpeningStock {
                resource,
                quantity: q(amount),
                cause: "fixture".into(),
            })
            .collect(),
    };
    let (economy, accounts) = Economy::new(catalogue)
        .with_opening_accounts(vec![
            open(
                setup.provider_owner,
                1,
                setup.provider_credits,
                setup.provider_food,
            ),
            open(MARKET, 2, 0, setup.customer_food),
            open(MARKET, 1, setup.escrow_credits, 0),
            open(MARKET, 2, setup.pantry_credits, 0),
            open(FARM, 1, 0, 0),
            open(MARKET, 1, setup.funder_credits, 0),
            open(setup.provider_owner, 2, 0, 0),
        ])
        .unwrap();
    let institutions = Institutions::new([
        Organization::new(
            MARKET,
            "Market",
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap(),
        Organization::new(
            FARM,
            "Farm",
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap(),
    ])
    .unwrap();
    let world = World::new(
        Tick::ZERO,
        lab.world.people().clone(),
        economy,
        institutions,
        lab.world.justice().clone(),
        lab.world.action_config().clone(),
        lab.world.decision_config().clone(),
    )
    .unwrap();
    let mut config = lab.config.clone();
    config.actors.clear();
    config.planner = Some(PlannerConfig {
        lanes: vec![SupplyLane {
            id: LANE.into(),
            customer: accounts[1],
            provider: accounts[0],
            escrow: accounts[2],
            resource: FOOD,
            payment_resource: CREDITS,
            quantity_per_period: q(50),
            price_per_period: q(10),
            burn_per_period: q(40),
            tier: LaneTier::Replenishment,
            price_per_unit: None,
            funding: None,
            remittance: None,
            late: None,
            landing: None,
        }],
        ..PlannerConfig::default()
    });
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
        pantry: accounts[3],
        till: accounts[4],
        funder: accounts[5],
        landing: accounts[6],
    }
}

fn evidence(duration: u64) -> RouteEvidence {
    RouteEvidence {
        route: RouteSummary {
            locations: vec![StockLocation(1), StockLocation(2)],
            duration,
            capacity: q(500),
            risk: 0,
            maximum_accepted_risk: 10,
        },
        claims: vec![],
        availability: RouteAvailability::Open,
        expires_at: Tick::new(1_000),
    }
}

fn submit(runtime: &mut Runtime, id: &str, payload: CommandPayload) {
    let command = Command::new(id, runtime, payload);
    runtime.enqueue(command).unwrap();
}

fn observe(runtime: &mut Runtime, id: &str, lane: &str, evidence: RouteEvidence) {
    submit(
        runtime,
        id,
        CommandPayload::ObserveLane {
            lane_id: lane.into(),
            evidence,
        },
    );
}

/// A runtime whose lane was observed on tick 1 with the given duration.
fn started(setup: Setup, duration: u64) -> (Runtime, Fixture) {
    let f = fixture(setup);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(duration));
    runtime.step().unwrap();
    assert_eq!(outcome(&runtime, "lane-1").0, CommandStatus::Applied);
    (runtime, f)
}

fn outcome(runtime: &Runtime, id: &str) -> (CommandStatus, ReasonCode) {
    let record = runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == id)
        .unwrap();
    (record.outcome.status, record.outcome.reason)
}

fn of_kind<'a>(runtime: &'a Runtime, kind: &str) -> Vec<&'a CausalEvent> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == kind)
        .collect()
}

fn verbs(runtime: &Runtime) -> Vec<(u64, String)> {
    of_kind(runtime, "planner_order")
        .into_iter()
        .map(|e| (e.tick.get(), e.inputs["verb"].as_str().unwrap().to_owned()))
        .collect()
}

fn blocked(runtime: &Runtime) -> Vec<(u64, String)> {
    of_kind(runtime, "planner_blocked")
        .into_iter()
        .map(|e| {
            (
                e.tick.get(),
                e.inputs["blocked"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// The lane's decision recorded by the run at `tick`.
fn decision(runtime: &Runtime, tick: u64) -> Value {
    let run = of_kind(runtime, "planner_run")
        .into_iter()
        .find(|e| e.tick.get() == tick)
        .unwrap_or_else(|| panic!("no planner run at {tick}"));
    run.inputs["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["lane"] == LANE)
        .cloned()
        .unwrap()
}

fn bucket(runtime: &Runtime, account: AccountId, resource: ResourceId) -> (Quantity, Quantity) {
    let balance = runtime.world().economy().accounts[&account]
        .balances
        .get(&resource)
        .cloned()
        .unwrap_or_default();
    (balance.available, balance.reserved)
}

fn total(world: &World, resource: ResourceId) -> Quantity {
    world
        .economy()
        .accounts
        .values()
        .filter_map(|account| account.balances.get(&resource))
        .flat_map(|b| [b.available, b.reserved, b.in_transit, b.inaccessible])
        .try_fold(Quantity::ZERO, Quantity::checked_add)
        .unwrap()
}

#[test]
fn planning_runs_every_period_after_scheduled_work_and_before_needs() {
    let (mut runtime, _) = started(Setup::default(), 1);
    runtime.step_n(11).unwrap();
    let runs: Vec<_> = of_kind(&runtime, "planner_run")
        .iter()
        .map(|e| e.tick.get())
        .collect();
    assert_eq!(runs, vec![4, 8, 12]);
    for run in of_kind(&runtime, "planner_run") {
        let same_tick = |kind: &str| {
            runtime
                .events()
                .iter()
                .filter(move |e| e.tick == run.tick && e.kind == kind)
                .map(|e| e.id)
                .collect::<Vec<_>>()
        };
        assert!(same_tick("needs_advanced").iter().all(|id| *id > run.id));
        assert!(
            same_tick("contract_shipment_arrived")
                .iter()
                .all(|id| *id < run.id)
        );
        assert_eq!(run.rule_id, "runtime.planner.v1");
        // The run is caused by exactly its acting decisions.
        let acting: Vec<_> = runtime
            .events()
            .iter()
            .filter(|e| {
                e.tick == run.tick && matches!(e.kind.as_str(), "planner_order" | "planner_blocked")
            })
            .map(|e| e.id)
            .collect();
        assert_eq!(run.caused_by, acting);
    }
    let (mut again, _) = started(Setup::default(), 1);
    again.step_n(11).unwrap();
    assert_eq!(again.state_hash().unwrap(), runtime.state_hash().unwrap());
}

#[test]
fn low_cover_creates_then_dispatches_a_real_supply_contract() {
    let (mut runtime, f) = started(Setup::default(), 1);
    runtime.step_n(3).unwrap();
    assert_eq!(verbs(&runtime), vec![(4, "create".to_owned())]);
    let contracts = &runtime.world().economy().contracts;
    assert_eq!(contracts.len(), 1);
    let contract = contracts.values().next().unwrap();
    assert_eq!(
        (
            contract.customer,
            contract.provider,
            contract.payment_account
        ),
        (f.customer, f.provider, Some(f.escrow))
    );
    assert_eq!(
        (
            contract.quantity_per_period,
            contract.wage_per_period,
            contract.period_ticks
        ),
        (q(50), q(10), 4)
    );
    assert_eq!(bucket(&runtime, f.provider, FOOD), (q(950), q(50)));
    assert_eq!(bucket(&runtime, f.escrow, CREDITS), (q(90), q(10)));
    let created = decision(&runtime, 4);
    assert_eq!(created["outcome"], "ordered");
    assert_eq!(created["usable"], qv(0));
    assert_eq!(created["burn"], qv(40));
    assert_eq!(created["config_version"], 1);

    runtime.step_n(5).unwrap();
    assert_eq!(
        verbs(&runtime),
        vec![(4, "create".to_owned()), (8, "dispatch".to_owned())]
    );
    assert_eq!(bucket(&runtime, f.customer, FOOD), (q(50), q(0)));
    let dispatch = of_kind(&runtime, "planner_order")[1].id;
    let arrived = of_kind(&runtime, "contract_shipment_arrived");
    assert_eq!(arrived.len(), 1);
    assert_eq!(arrived[0].tick, Tick::new(9));
    assert!(
        arrived[0].caused_by.contains(&dispatch),
        "the planner caused it"
    );
    assert_eq!(
        bucket(&runtime, f.provider, CREDITS),
        (q(10), q(0)),
        "paid once"
    );
}

#[test]
fn the_reorder_threshold_is_strict() {
    // P = 4, reorder 2, L = 1, B = 40: reorder iff usable * 4 < 40 * 9 = 360.
    let mut low = started(
        Setup {
            customer_food: 89,
            ..Setup::default()
        },
        1,
    )
    .0;
    low.step_n(3).unwrap();
    assert_eq!(verbs(&low), vec![(4, "create".to_owned())]);
    let mut equal = started(
        Setup {
            customer_food: 90,
            ..Setup::default()
        },
        1,
    )
    .0;
    equal.step_n(3).unwrap();
    assert!(verbs(&equal).is_empty(), "equality does not reorder");
    let held = decision(&equal, 4);
    assert_eq!(held["outcome"], "skipped");
    assert_eq!(held["skipped"], "above_reorder");
    assert_eq!(held["usable"], qv(90));
    assert_eq!(held["reorder_below"], qv(90));
}

#[test]
fn reserved_stock_is_not_cover() {
    let f = fixture(Setup {
        customer_food: 100,
        ..Setup::default()
    });
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    // The market commits all 100 food to its pantry under a local contract.
    let hold = ContractInput {
        input_id: "pantry-hold".into(),
        observed_at: Tick::new(1),
        source: "host".into(),
        proof: "host:pantry".into(),
        command: ContractCommand::CreateLocal {
            customer_by: AccountOwner::Organization(MARKET),
            provider_by: AccountOwner::Organization(MARKET),
            customer: f.pantry,
            provider: f.customer,
            resource: FOOD,
            payment_resource: CREDITS,
            quantity_per_period: q(100),
            wage_per_period: Quantity::ZERO,
            period_ticks: 100,
            late: None,
        },
    };
    submit(
        &mut runtime,
        "hold",
        CommandPayload::Contract { input: hold },
    );
    runtime.step_n(4).unwrap();
    assert_eq!(outcome(&runtime, "hold").0, CommandStatus::Applied);
    assert_eq!(bucket(&runtime, f.customer, FOOD), (q(0), q(100)));
    let sized = decision(&runtime, 4);
    assert_eq!(
        sized["usable"],
        qv(0),
        "another commitment's hold is not cover"
    );
    assert_eq!(verbs(&runtime), vec![(4, "create".to_owned())]);
}

#[test]
fn inbound_counts_once_and_never_after_arrival() {
    // L = 5: dispatched at 8, the shipment is in transit at 12 and lands at 13.
    let (mut runtime, f) = started(Setup::default(), 5);
    runtime.step_n(11).unwrap();
    let in_flight = decision(&runtime, 12);
    assert_eq!(in_flight["inbound"], qv(50));
    assert_eq!(in_flight["usable"], qv(50));
    assert_eq!(in_flight["skipped"], "in_transit");
    runtime.step_n(4).unwrap();
    assert_eq!(bucket(&runtime, f.customer, FOOD).0, q(50));
    let landed = decision(&runtime, 16);
    assert_eq!(landed["inbound"], qv(0));
    assert_eq!(
        landed["usable"],
        qv(50),
        "arrived stock is not also inbound"
    );
}

#[test]
fn cover_suspends_the_contract_and_a_shortfall_resumes_it() {
    let (mut runtime, f) = started(Setup::default(), 1);
    let food = total(runtime.world(), FOOD);
    let credits = total(runtime.world(), CREDITS);
    // Covered iff usable * 4 >= 40 * 17 = 680, i.e. 170 food.
    runtime.step_n(23).unwrap();
    assert_eq!(bucket(&runtime, f.customer, FOOD).0, q(200));
    // The market sells everything; the next run sees a shortfall.
    submit(
        &mut runtime,
        "sold",
        CommandPayload::Transfer {
            from: f.customer,
            to: f.pantry,
            resource: FOOD,
            amount: q(200),
        },
    );
    runtime.step_n(8).unwrap();
    assert_eq!(outcome(&runtime, "sold").0, CommandStatus::Applied);
    let expected: Vec<(u64, String)> = [
        (4, "create"),
        (8, "dispatch"),
        (12, "dispatch"),
        (16, "dispatch"),
        (20, "dispatch"),
        (24, "suspend"),
        (28, "resume"),
        (32, "dispatch"),
    ]
    .into_iter()
    .map(|(tick, verb)| (tick, verb.to_owned()))
    .collect();
    assert_eq!(verbs(&runtime), expected);
    let contract = runtime.world().economy().contracts.values().next().unwrap();
    assert!(contract.active && !contract.suspended);
    assert_eq!(
        runtime.world().economy().contracts.len(),
        1,
        "one commitment"
    );
    // Suspending at a due tick kept that earned period as arrears (core's
    // rule), so the first dispatch after resuming carries two periods.
    let shipped: Vec<_> = runtime
        .world()
        .economy()
        .shipments
        .values()
        .map(|s| (s.dispatched_at.get(), s.quantity))
        .collect();
    assert_eq!(
        shipped,
        vec![
            (8, q(50)),
            (12, q(50)),
            (16, q(50)),
            (20, q(50)),
            (32, q(100))
        ]
    );
    let last = runtime.world().economy().shipments.values().last().unwrap();
    assert_eq!(
        last.contract_period_count,
        Some(2),
        "the arrear plus period 8"
    );
    assert_eq!(total(runtime.world(), FOOD), food);
    assert_eq!(total(runtime.world(), CREDITS), credits);
    let restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
}

#[test]
fn lane_reasons_stay_distinct() {
    let case = |observed: Option<RouteEvidence>| {
        let f = fixture(Setup::default());
        let mut runtime = Runtime::new(f.scenario).unwrap();
        if let Some(evidence) = observed {
            observe(&mut runtime, "lane-1", LANE, evidence);
        }
        runtime.step_n(4).unwrap();
        assert!(runtime.world().economy().contracts.is_empty());
        let reasons = blocked(&runtime);
        assert_eq!(reasons.len(), 1);
        reasons[0].1.clone()
    };
    let with = |edit: &dyn Fn(&mut RouteEvidence)| {
        let mut evidence = evidence(1);
        edit(&mut evidence);
        Some(evidence)
    };
    assert_eq!(case(None), "lane_unknown");
    assert_eq!(
        case(with(&|e| e.availability = RouteAvailability::Unknown)),
        "lane_unknown"
    );
    assert_eq!(
        case(with(&|e| e.availability = RouteAvailability::Unsupported)),
        "lane_unsupported"
    );
    assert_eq!(
        case(with(
            &|e| e.availability = RouteAvailability::TemporarilyUnavailable
        )),
        "lane_temporarily_unavailable"
    );
    assert_eq!(
        case(with(&|e| e.availability = RouteAvailability::Blocked)),
        "lane_temporarily_unavailable"
    );
    assert_eq!(
        case(with(&|e| e.availability = RouteAvailability::Stale)),
        "lane_stale"
    );
    assert_eq!(case(with(&|e| e.expires_at = Tick::new(3))), "lane_stale");
    assert_eq!(
        case(with(&|e| e.route.capacity = q(10))),
        "lane_capacity_exhausted"
    );
}

#[test]
fn unfunded_or_unstocked_orders_block_before_any_core_call() {
    for (setup, reason) in [
        (
            Setup {
                escrow_credits: 5,
                ..Setup::default()
            },
            "escrow_unfunded",
        ),
        (
            Setup {
                provider_food: 20,
                ..Setup::default()
            },
            "provider_stock_unavailable",
        ),
    ] {
        let (mut runtime, f) = started(setup, 1);
        let ledger = runtime.world().economy().ledger.len();
        runtime.step_n(39).unwrap();
        assert_eq!(
            blocked(&runtime),
            (1..=10)
                .map(|n| (4 * n, reason.to_owned()))
                .collect::<Vec<_>>()
        );
        assert!(runtime.world().economy().contracts.is_empty());
        assert_eq!(runtime.world().economy().ledger.len(), ledger, "{reason}");
        assert_eq!(bucket(&runtime, f.customer, FOOD).0, q(0));
        let event = of_kind(&runtime, "planner_blocked")[0];
        assert_eq!(event.reason_code, ReasonCode::InsufficientResources);
    }
}

#[test]
fn host_inputs_cannot_impersonate_the_planner_or_invent_lanes() {
    let (mut runtime, f) = started(Setup::default(), 1);
    let forged = ContractInput {
        input_id: "planner:food-1-2:2:create".into(),
        observed_at: Tick::new(2),
        source: "host".into(),
        proof: "host:forged".into(),
        command: ContractCommand::CreateRemote {
            customer_by: AccountOwner::Organization(MARKET),
            provider_by: AccountOwner::Organization(FARM),
            customer: f.customer,
            provider: f.provider,
            escrow: f.escrow,
            resource: FOOD,
            payment_resource: CREDITS,
            quantity_per_period: q(50),
            wage_per_period: q(10),
            period_ticks: 4,
            evidence: evidence(1),
            late: None,
        },
    };
    submit(
        &mut runtime,
        "forged",
        CommandPayload::Contract { input: forged },
    );
    observe(&mut runtime, "undeclared", "food-9-9", evidence(1));
    let mut reversed = evidence(1);
    reversed.route.locations.reverse();
    observe(&mut runtime, "reversed", LANE, reversed);
    runtime.step().unwrap();
    for id in ["forged", "undeclared", "reversed"] {
        assert_eq!(
            outcome(&runtime, id),
            (CommandStatus::Rejected, ReasonCode::InvalidInput),
            "{id}"
        );
    }
    assert!(runtime.world().economy().contracts.is_empty());

    let mut v1 = Runtime::new(Scenario::laboratory(42).unwrap()).unwrap();
    observe(&mut v1, "lane-v1", LANE, evidence(1));
    v1.step().unwrap();
    assert_eq!(
        outcome(&v1, "lane-v1"),
        (CommandStatus::Rejected, ReasonCode::InvalidInput)
    );
}

#[test]
fn invalid_planner_configs_are_refused() {
    let f = fixture(Setup::default());
    let refused = |why: &str, edit: &dyn Fn(&mut PlannerConfig)| {
        let mut scenario = f.scenario.clone();
        edit(scenario.config.planner.as_mut().unwrap());
        assert_eq!(
            Runtime::new(scenario).err(),
            Some(RuntimeError::InvalidConfig),
            "{why}"
        );
    };
    refused("version", &|c| c.version = 2);
    refused("zero period", &|c| c.period_ticks = 0);
    refused("long period", &|c| c.period_ticks = 65);
    refused("zero reorder", &|c| c.reorder_periods = 0);
    refused("zero target", &|c| c.target_periods = 0);
    refused("duplicate lane", &|c| {
        let lane = c.lanes[0].clone();
        c.lanes.push(lane);
    });
    refused("unsorted lanes", &|c| {
        let mut lane = c.lanes[0].clone();
        lane.id = "a-first".into();
        c.lanes.push(lane);
    });
    refused("bad id", &|c| c.lanes[0].id = "Food:1".into());
    refused("escrow is provider", &|c| c.lanes[0].escrow = f.provider);
    refused("escrow at the customer site", &|c| {
        c.lanes[0].escrow = f.pantry
    });
    refused("same site", &|c| c.lanes[0].provider = f.pantry);
    refused("zero burn", &|c| {
        c.lanes[0].burn_per_period = Quantity::ZERO
    });
    refused("zero price", &|c| {
        c.lanes[0].price_per_period = Quantity::ZERO
    });
    refused("unknown resource", &|c| c.lanes[0].resource = ResourceId(9));
    refused("unknown account", &|c| c.lanes[0].customer = AccountId(99));
    refused("escrow the customer does not own", &|c| {
        c.lanes[0].escrow = f.till;
    });
    refused("zero cooldown", &|c| c.blocked_cooldown_ticks = 0);
    refused("zero run cap", &|c| c.max_orders_per_run = 0);
    let opening = |lane_id: &str, route: Vec<u64>| OpeningLane {
        lane_id: lane_id.into(),
        input_id: "scenario.lane".into(),
        evidence: RouteEvidence {
            route: RouteSummary {
                locations: route.into_iter().map(StockLocation).collect(),
                ..evidence(1).route
            },
            ..evidence(1)
        },
    };
    refused("opening lane for an undeclared lane", &|c| {
        c.opening_lanes = vec![opening("other", vec![1, 2])];
    });
    refused("opening lane on the wrong route", &|c| {
        c.opening_lanes = vec![opening(LANE, vec![2, 1])];
    });
    refused("duplicate opening lanes", &|c| {
        c.opening_lanes = vec![opening(LANE, vec![1, 2]), opening(LANE, vec![1, 2])];
    });
    refused("an opening lane without an input id", &|c| {
        let mut lane = opening(LANE, vec![1, 2]);
        lane.input_id = String::new();
        c.opening_lanes = vec![lane];
    });
    refused("an opening lane in the planner namespace", &|c| {
        let mut lane = opening(LANE, vec![1, 2]);
        lane.input_id = "planner:x".into();
        c.opening_lanes = vec![lane];
    });
    refused("zero unit price", &|c| {
        c.lanes[0].price_per_unit = Some(Quantity::ZERO);
    });
    refused("period price not the offer at the unit price", &|c| {
        // 50 food at 0.2 is 10 credits, not 11.
        c.lanes[0].price_per_unit = Some(Quantity::from_scaled(200).unwrap());
        c.lanes[0].price_per_period = q(11);
    });
    refused("zero org cap", &|c| c.max_orders_per_org = 0);
    refused("org cap above run cap", &|c| {
        c.max_orders_per_run = 2;
        c.max_orders_per_org = 3;
    });
    refused("run cap above the bound", &|c| {
        c.max_orders_per_run = MAX_PLANNER_ORDERS + 1;
        c.max_orders_per_org = 1;
    });
    refused("long cooldown", &|c| {
        c.blocked_cooldown_ticks = MAX_PLANNER_COOLDOWN + 1
    });
    let funded = |account: AccountId| {
        move |c: &mut PlannerConfig| {
            c.lanes[0].funding = Some(LaneFunding {
                account,
                reserve: Quantity::ZERO,
            })
        }
    };
    refused("funding from the escrow itself", &funded(f.escrow));
    refused("funding at the customer site", &funded(f.pantry));
    refused("funding the customer does not own", &funded(f.till));
    refused("funding from an unknown account", &funded(AccountId(99)));
    // A market purse at the provider's site is a valid funder.
    let mut scenario = f.scenario.clone();
    funded(f.funder)(scenario.config.planner.as_mut().unwrap());
    assert!(Runtime::new(scenario).is_ok());
}

#[test]
fn a_planner_alone_selects_pipeline_v2_without_travel() {
    let f = fixture(Setup::default());
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    assert_eq!(runtime.pipeline_version(), 2);
    submit(
        &mut runtime,
        "adopt-travel",
        CommandPayload::SetTravelPolicy {
            revision: 1,
            policy: TravelPolicy::default(),
        },
    );
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "adopt-travel"),
        (CommandStatus::Rejected, ReasonCode::InvalidInput),
        "a run cannot adopt a phase it did not declare"
    );
    assert_eq!(runtime.config().travel, None);
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(save["canonical"]["config"]["planner"]["period_ticks"], 4);
    assert!(save["canonical"].get("travel_revision").is_none());

    let budget = fde_runtime::estimate_tick_budget(&f.scenario.world, &f.scenario.config).unwrap();
    let names: Vec<_> = budget.phases.iter().map(|p| p.phase).collect();
    assert_eq!(
        &names[..4],
        ["commands", "scheduled_work", "planner", "needs"]
    );
    assert_eq!(
        budget.phases[2].events, 2,
        "one run plus one decision per lane"
    );
    assert!(!names.contains(&"travel_policy"));
}

#[test]
fn the_planner_journal_saves_and_replays() {
    let (mut runtime, _) = started(Setup::default(), 5);
    runtime.step_n(9).unwrap();
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    let planner = &save["canonical"]["planner"];
    let contract = runtime.world().economy().contracts.keys().next().unwrap().0;
    assert_eq!(planner["commitments"][LANE], json!(contract));
    assert_eq!(planner["lanes"][LANE]["input_id"], "lane-1");
    let mut restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
    restored.step_n(10).unwrap();
    runtime.step_n(10).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
    // Tampering with the journal is refused at load.
    let mut tampered = save.clone();
    tampered["canonical"]["planner"]["commitments"][LANE] = json!(7);
    assert_eq!(
        Runtime::load_json(&tampered.to_string()).err(),
        Some(RuntimeError::InvalidSnapshot)
    );
}

/// All four buckets of one balance.
fn buckets(runtime: &Runtime, account: AccountId, resource: ResourceId) -> [Quantity; 3] {
    let balance = runtime.world().economy().accounts[&account]
        .balances
        .get(&resource)
        .cloned()
        .unwrap_or_default();
    assert_eq!(balance.inaccessible, Quantity::ZERO);
    [balance.available, balance.reserved, balance.in_transit]
}

fn fund_from(runtime_config: &mut Scenario, account: AccountId, reserve: i64) {
    runtime_config.config.planner.as_mut().unwrap().lanes[0].funding = Some(LaneFunding {
        account,
        reserve: q(reserve),
    });
}

/// Recovery packet §7 and test 6: one organization owns the market, the
/// stranded-food store and a new escrow at the store. The store's surplus
/// credits fund the escrow; nothing is minted and the payment comes home.
#[test]
fn stranded_food_reaches_the_market_with_same_site_funding() {
    let mut f = fixture(Setup {
        provider_owner: MARKET,
        provider_food: 921,
        provider_credits: 322,
        escrow_credits: 0,
        ..Setup::default()
    });
    {
        let lane = &mut f.scenario.config.planner.as_mut().unwrap().lanes[0];
        lane.quantity_per_period = q(200);
        lane.price_per_period = q(100);
    }
    fund_from(&mut f.scenario, f.provider, 0);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    let stage = |runtime: &Runtime| {
        assert_eq!(total(runtime.world(), FOOD), q(921));
        assert_eq!(total(runtime.world(), CREDITS), q(322));
        assert_eq!(buckets(runtime, f.customer, CREDITS), [q(0); 3]);
        (
            buckets(runtime, f.customer, FOOD),
            buckets(runtime, f.provider, FOOD),
            buckets(runtime, f.provider, CREDITS),
            buckets(runtime, f.escrow, CREDITS),
        )
    };
    runtime.step_n(4).unwrap();
    assert_eq!(
        stage(&runtime),
        (
            [q(0), q(0), q(0)],
            [q(721), q(200), q(0)],
            [q(222), q(0), q(0)],
            [q(0), q(100), q(0)],
        ),
        "fund and create at tick 4"
    );
    let created = decision(&runtime, 4);
    assert_eq!(created["verb"], "create");
    assert_eq!(created["funded"], qv(100));
    assert_eq!(created["funding_input_id"], "planner:food-1-2:4:fund");
    runtime.step_n(4).unwrap();
    assert_eq!(
        stage(&runtime),
        (
            [q(0), q(0), q(0)],
            [q(721), q(0), q(200)],
            [q(222), q(0), q(0)],
            [q(0), q(100), q(0)],
        ),
        "dispatch at tick 8 reuses the created escrow"
    );
    assert!(decision(&runtime, 8).get("funded").is_none());
    runtime.step().unwrap();
    assert_eq!(
        stage(&runtime),
        (
            [q(200), q(0), q(0)],
            [q(721), q(0), q(0)],
            [q(322), q(0), q(0)],
            [q(0), q(0), q(0)],
        ),
        "arrival at tick 9 pays the store back"
    );
}

/// Later periods are funded at dispatch, only by the shortfall.
#[test]
fn each_due_period_is_funded_by_its_shortfall() {
    let mut f = fixture(Setup {
        escrow_credits: 4,
        funder_credits: 1_000,
        ..Setup::default()
    });
    fund_from(&mut f.scenario, f.funder, 0);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    runtime.step_n(12).unwrap();
    assert_eq!(
        verbs(&runtime),
        vec![
            (4, "create".to_owned()),
            (8, "dispatch".to_owned()),
            (12, "dispatch".to_owned()),
        ]
    );
    assert_eq!(decision(&runtime, 4)["funded"], qv(6), "only the shortfall");
    assert!(decision(&runtime, 8).get("funded").is_none());
    assert_eq!(decision(&runtime, 12)["funded"], qv(10));
    assert_eq!(buckets(&runtime, f.funder, CREDITS), [q(984), q(0), q(0)]);
    assert_eq!(buckets(&runtime, f.escrow, CREDITS), [q(0), q(10), q(0)]);
    assert_eq!(total(runtime.world(), CREDITS), q(1_004));
}

/// Recovery packet test 12 and the funding reasons: each is distinct, and
/// none moves a credit.
#[test]
fn funding_keeps_the_declared_reserve() {
    let case = |funder_credits: i64, reserve: i64| {
        let mut f = fixture(Setup {
            escrow_credits: 0,
            funder_credits,
            ..Setup::default()
        });
        fund_from(&mut f.scenario, f.funder, reserve);
        let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
        observe(&mut runtime, "lane-1", LANE, evidence(1));
        let ledger = runtime.world().economy().ledger.len();
        runtime.step_n(4).unwrap();
        let reasons = blocked(&runtime);
        if !reasons.is_empty() {
            assert_eq!(runtime.world().economy().ledger.len(), ledger);
            assert_eq!(
                buckets(&runtime, f.funder, CREDITS),
                [q(funder_credits), q(0), q(0)]
            );
            assert!(runtime.world().economy().contracts.is_empty());
        }
        reasons.into_iter().map(|(_, why)| why).collect::<Vec<_>>()
    };
    assert_eq!(case(105, 100), vec!["wage_reserve_protected"]);
    assert_eq!(case(5, 0), vec!["customer_funds_unavailable"]);
    assert_eq!(case(110, 100), Vec::<String>::new(), "exactly the reserve");
    let mut f = fixture(Setup {
        escrow_credits: 0,
        funder_credits: 105,
        ..Setup::default()
    });
    fund_from(&mut f.scenario, f.funder, 100);
    let mut runtime = Runtime::new(f.scenario).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    runtime.step_n(4).unwrap();
    assert_eq!(
        of_kind(&runtime, "planner_blocked")[0].reason_code,
        ReasonCode::InsufficientResources
    );
}

/// A core refusal after funding rolls the funding back with it.
#[test]
fn a_refused_order_keeps_its_funding_in_place() {
    let mut f = fixture(Setup {
        escrow_credits: 0,
        funder_credits: 100,
        ..Setup::default()
    });
    fund_from(&mut f.scenario, f.funder, 0);
    f.scenario
        .config
        .planner
        .as_mut()
        .unwrap()
        .blocked_cooldown_ticks = 8;
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    let mut claimed = evidence(1);
    claimed.claims.push(CapacityClaim {
        pool: CapacityPoolId(77),
        normalized_quantity: q(1),
        unit_profile: "cart".into(),
    });
    observe(&mut runtime, "lane-1", LANE, claimed);
    let ledger = runtime.world().economy().ledger.len();
    runtime.step_n(4).unwrap();
    assert_eq!(blocked(&runtime).len(), 1);
    assert!(runtime.world().economy().contracts.is_empty());
    assert_eq!(runtime.world().economy().ledger.len(), ledger);
    assert_eq!(buckets(&runtime, f.funder, CREDITS), [q(100), q(0), q(0)]);
    assert_eq!(buckets(&runtime, f.escrow, CREDITS), [q(0); 3]);
    let refused = decision(&runtime, 4);
    assert_eq!(refused["verb"], "create");
    assert_eq!(refused["outcome"], "blocked");
    assert!(refused.get("funded").is_none(), "no funding is reported");
    runtime.step_n(4).unwrap();
    assert_eq!(
        decision(&runtime, 8)["skipped"],
        "cooldown",
        "a refusal blocks"
    );
}

/// Resuming reserves one period; the first dispatch after it also owes the
/// arrear, so the funder tops up the difference.
#[test]
fn funding_covers_the_arrears_after_a_resume() {
    let mut f = fixture(Setup {
        escrow_credits: 0,
        funder_credits: 1_000,
        ..Setup::default()
    });
    fund_from(&mut f.scenario, f.funder, 0);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    runtime.step_n(24).unwrap();
    submit(
        &mut runtime,
        "sold",
        CommandPayload::Transfer {
            from: f.customer,
            to: f.pantry,
            resource: FOOD,
            amount: q(200),
        },
    );
    runtime.step_n(8).unwrap();
    let funded: Vec<_> = of_kind(&runtime, "planner_order")
        .into_iter()
        .filter_map(|e| Some((e.tick.get(), e.inputs.get("funded")?.clone())))
        .collect();
    assert_eq!(
        funded,
        [4, 12, 16, 20, 28, 32]
            .into_iter()
            .map(|tick| (tick, qv(10)))
            .collect::<Vec<_>>()
    );
    let last = runtime.world().economy().shipments.values().last().unwrap();
    assert_eq!((last.dispatched_at, last.quantity), (Tick::new(32), q(100)));
    assert_eq!(total(runtime.world(), CREDITS), q(1_000));
    assert!(blocked(&runtime).is_empty());
}

/// A live commitment whose due dispatch cannot be paid is suspended with the
/// funding reason, so its one-period holds return to the provider and the
/// escrow instead of staying reserved while the debt grows.
#[test]
fn an_unfunded_due_dispatch_suspends_and_releases_its_holds() {
    let mut f = fixture(Setup {
        escrow_credits: 0,
        funder_credits: 15,
        ..Setup::default()
    });
    fund_from(&mut f.scenario, f.funder, 0);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    runtime.step_n(4).unwrap();
    assert_eq!(buckets(&runtime, f.provider, FOOD), [q(950), q(50), q(0)]);
    assert_eq!(buckets(&runtime, f.escrow, CREDITS), [q(0), q(10), q(0)]);
    // The lane closes over the first due period and reopens before the next.
    let mut closed = evidence(1);
    closed.availability = RouteAvailability::TemporarilyUnavailable;
    observe(&mut runtime, "lane-2", LANE, closed);
    runtime.step_n(4).unwrap();
    observe(&mut runtime, "lane-3", LANE, evidence(1));
    runtime.step_n(4).unwrap();
    // Two periods are due at tick 12: 20 credits against the held 10 and a
    // funder with 5.
    assert_eq!(
        verbs(&runtime),
        vec![(4, "create".to_owned()), (12, "suspend".to_owned())]
    );
    assert_eq!(
        decision(&runtime, 12)["cause"],
        "planner:customer_funds_unavailable"
    );
    assert_eq!(buckets(&runtime, f.provider, FOOD), [q(1_000), q(0), q(0)]);
    assert_eq!(buckets(&runtime, f.escrow, CREDITS), [q(10), q(0), q(0)]);
    assert_eq!(buckets(&runtime, f.funder, CREDITS), [q(5), q(0), q(0)]);
    let contract = runtime.world().economy().contracts.values().next().unwrap();
    assert!(contract.suspended && !contract.active && !contract.failed);
    assert_eq!(contract.arrears, 2, "both due periods stay owed");
    // The resume owes three periods and is refused before any core call.
    runtime.step_n(4).unwrap();
    assert_eq!(
        blocked(&runtime),
        vec![
            (8, "lane_temporarily_unavailable".to_owned()),
            (16, "customer_funds_unavailable".to_owned()),
        ]
    );
    assert_eq!(buckets(&runtime, f.provider, FOOD), [q(1_000), q(0), q(0)]);
    assert_eq!(buckets(&runtime, f.escrow, CREDITS), [q(10), q(0), q(0)]);
    assert_eq!(total(runtime.world(), FOOD), q(1_000));
    assert_eq!(total(runtime.world(), CREDITS), q(15));
    let restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
}

/// A suspended commitment resumes only when the periods its first dispatch
/// will carry (one plus the arrears) can be paid; otherwise it would reserve
/// a period it cannot ship.
#[test]
fn a_resume_waits_until_its_arrears_can_be_paid() {
    let mut f = fixture(Setup {
        escrow_credits: 0,
        funder_credits: 50,
        ..Setup::default()
    });
    fund_from(&mut f.scenario, f.funder, 0);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    runtime.step_n(24).unwrap();
    submit(
        &mut runtime,
        "sold",
        CommandPayload::Transfer {
            from: f.customer,
            to: f.pantry,
            resource: FOOD,
            amount: q(200),
        },
    );
    runtime.step_n(8).unwrap();
    assert_eq!(verbs(&runtime).last().unwrap(), &(24, "suspend".to_owned()));
    // Tick 28 owes the arrear and the next period: 20 against a funder with 10.
    assert_eq!(
        blocked(&runtime),
        vec![
            (28, "customer_funds_unavailable".to_owned()),
            (32, "customer_funds_unavailable".to_owned()),
        ]
    );
    assert_eq!(buckets(&runtime, f.provider, FOOD), [q(800), q(0), q(0)]);
    assert_eq!(buckets(&runtime, f.escrow, CREDITS), [q(0); 3]);
    assert_eq!(buckets(&runtime, f.funder, CREDITS), [q(10), q(0), q(0)]);
}

/// A due dispatch the provider can no longer stock is suspended with the
/// stock reason before any core call, releasing both holds.
#[test]
fn an_unstocked_due_dispatch_suspends_and_releases_its_holds() {
    let (mut runtime, f) = started(Setup::default(), 1);
    runtime.step_n(23).unwrap();
    submit(
        &mut runtime,
        "sold",
        CommandPayload::Transfer {
            from: f.customer,
            to: f.pantry,
            resource: FOOD,
            amount: q(200),
        },
    );
    runtime.step_n(4).unwrap();
    assert_eq!(verbs(&runtime).last().unwrap(), &(28, "resume".to_owned()));
    assert_eq!(buckets(&runtime, f.provider, FOOD), [q(750), q(50), q(0)]);
    // The farm moves its stock away: 80 left against the 100 owed at tick 32.
    submit(
        &mut runtime,
        "moved",
        CommandPayload::Transfer {
            from: f.provider,
            to: f.till,
            resource: FOOD,
            amount: q(720),
        },
    );
    runtime.step_n(4).unwrap();
    assert_eq!(outcome(&runtime, "moved").0, CommandStatus::Applied);
    assert_eq!(verbs(&runtime).last().unwrap(), &(32, "suspend".to_owned()));
    assert_eq!(
        decision(&runtime, 32)["cause"],
        "planner:provider_stock_unavailable"
    );
    assert!(blocked(&runtime).is_empty());
    assert_eq!(buckets(&runtime, f.provider, FOOD), [q(80), q(0), q(0)]);
    assert_eq!(buckets(&runtime, f.escrow, CREDITS)[1], q(0));
    let contract = runtime.world().economy().contracts.values().next().unwrap();
    assert!(contract.suspended && !contract.failed);
}

/// Recovery packet test 11: a blocked lane is skipped until its cooldown
/// ends, then retried exactly once.
#[test]
fn a_blocked_lane_waits_out_its_cooldown() {
    let mut f = fixture(Setup::default());
    f.scenario
        .config
        .planner
        .as_mut()
        .unwrap()
        .blocked_cooldown_ticks = 8;
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    runtime.step_n(5).unwrap();
    assert_eq!(blocked(&runtime), vec![(4, "lane_unknown".to_owned())]);
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    runtime.step_n(3).unwrap();
    let waiting = decision(&runtime, 8);
    assert_eq!(waiting["outcome"], "skipped");
    assert_eq!(waiting["skipped"], "cooldown");
    assert_eq!(waiting["retry_at"], 12);
    assert!(runtime.world().economy().contracts.is_empty());
    runtime.step_n(8).unwrap();
    assert_eq!(
        verbs(&runtime),
        vec![(12, "create".to_owned()), (16, "dispatch".to_owned())]
    );
    assert_eq!(runtime.world().economy().contracts.len(), 1);
    assert_eq!(blocked(&runtime).len(), 1);
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert!(
        save["canonical"]["planner"].get("cooldowns").is_none(),
        "an accepted order clears the cooldown"
    );
}

/// A blocked lane's cooldown is canonical and survives save and load.
#[test]
fn the_cooldown_saves_and_replays() {
    let mut f = fixture(Setup::default());
    f.scenario
        .config
        .planner
        .as_mut()
        .unwrap()
        .blocked_cooldown_ticks = 12;
    let mut runtime = Runtime::new(f.scenario).unwrap();
    runtime.step_n(6).unwrap();
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(save["canonical"]["planner"]["cooldowns"][LANE], json!(4));
    let mut restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    restored.step_n(14).unwrap();
    runtime.step_n(14).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
    assert_eq!(
        blocked(&runtime),
        vec![
            (4, "lane_unknown".to_owned()),
            (16, "lane_unknown".to_owned())
        ]
    );
}

/// Several customer organizations; each lane has its own customer account at
/// site 2 and funded escrow at the farm's site 1, owned by the lane's
/// organization. Lanes are `(id, customer organization, tier)`.
fn market_fixture(
    customers: &[OrganizationId],
    lanes: &[(&str, OrganizationId, LaneTier)],
) -> Scenario {
    let mut f = fixture(Setup::default());
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FOOD, "food")] {
        let mut definition = ResourceDefinition::stock(id, name, name, name);
        definition.transferable = true;
        catalogue.insert(definition).unwrap();
    }
    let stock = |resource: ResourceId, amount: i64| OpeningStock {
        resource,
        quantity: q(amount),
        cause: "fixture".into(),
    };
    let mut opening = vec![OpeningAccount {
        owner: AccountOwner::Organization(FARM),
        location: Some(StockLocation(1)),
        stock: vec![stock(FOOD, 10_000)],
    }];
    for (_, org, _) in lanes {
        opening.push(OpeningAccount {
            owner: AccountOwner::Organization(*org),
            location: Some(StockLocation(2)),
            stock: vec![],
        });
        opening.push(OpeningAccount {
            owner: AccountOwner::Organization(*org),
            location: Some(StockLocation(1)),
            stock: vec![stock(CREDITS, 1_000)],
        });
    }
    // A farm-owned sink at site 2, last: where the markets sell.
    opening.push(OpeningAccount {
        owner: AccountOwner::Organization(FARM),
        location: Some(StockLocation(2)),
        stock: vec![],
    });
    let (economy, accounts) = Economy::new(catalogue)
        .with_opening_accounts(opening)
        .unwrap();
    let policy = || GovernancePolicy::Decentralized { local_limit: 10 };
    let mut organizations = vec![Organization::new(FARM, "Farm", policy()).unwrap()];
    for org in customers {
        organizations.push(Organization::new(*org, "Market", policy()).unwrap());
    }
    let old = &f.scenario.world;
    f.scenario.world = World::new(
        Tick::ZERO,
        old.people().clone(),
        economy,
        Institutions::new(organizations).unwrap(),
        old.justice().clone(),
        old.action_config().clone(),
        old.decision_config().clone(),
    )
    .unwrap();
    let planner = f.scenario.config.planner.as_mut().unwrap();
    let template = planner.lanes[0].clone();
    planner.lanes = lanes
        .iter()
        .enumerate()
        .map(|(n, (id, _, tier))| SupplyLane {
            id: (*id).into(),
            customer: accounts[1 + 2 * n],
            provider: accounts[0],
            escrow: accounts[2 + 2 * n],
            tier: *tier,
            ..template.clone()
        })
        .collect();
    f.scenario.accounts = accounts;
    f.scenario
}

fn observed_market(scenario: Scenario) -> Runtime {
    let lanes: Vec<String> = scenario
        .config
        .planner
        .as_ref()
        .unwrap()
        .lanes
        .iter()
        .map(|l| l.id.clone())
        .collect();
    let mut runtime = Runtime::new(scenario).unwrap();
    for (n, lane) in lanes.iter().enumerate() {
        observe(&mut runtime, &format!("lane-{n}"), lane, evidence(1));
    }
    runtime.step().unwrap();
    runtime
}

/// Accepted new commitments as `(tick, lane)`.
fn commitments_made(runtime: &Runtime) -> Vec<(u64, String)> {
    of_kind(runtime, "planner_order")
        .into_iter()
        .filter(|e| matches!(e.inputs["verb"].as_str(), Some("create" | "resume")))
        .map(|e| (e.tick.get(), e.inputs["lane"].as_str().unwrap().to_owned()))
        .collect()
}

fn lane_decision(runtime: &Runtime, tick: u64, lane: &str) -> Value {
    let run = of_kind(runtime, "planner_run")
        .into_iter()
        .find(|e| e.tick.get() == tick)
        .unwrap();
    run.inputs["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["lane"] == lane)
        .cloned()
        .unwrap()
}

const ORG_FIVE: OrganizationId = OrganizationId(5);
const ORG_SIX: OrganizationId = OrganizationId(6);

fn four_lanes(tier: LaneTier) -> Vec<(&'static str, OrganizationId, LaneTier)> {
    vec![
        ("a-six", ORG_SIX, tier),
        ("b-five", ORG_FIVE, tier),
        ("c-three", MARKET, tier),
        ("d-three", MARKET, tier),
    ]
}

/// Recovery packet test 5: with one new order per run, customer
/// organizations take turns in stable-ID order from a persisted cursor, and
/// the cursor wraps. Due deliveries are obligations and are never capped.
#[test]
fn a_run_cap_rotates_orders_across_customer_organizations() {
    let mut scenario = market_fixture(
        &[ORG_SIX, MARKET, ORG_FIVE],
        &four_lanes(LaneTier::Replenishment),
    );
    single_order_runs(&mut scenario);
    let mut runtime = observed_market(scenario);
    runtime.step_n(5).unwrap();
    let save = runtime.save_json().unwrap();
    runtime.step_n(10).unwrap();
    assert_eq!(
        commitments_made(&runtime),
        vec![
            (4, "c-three".to_owned()),
            (8, "b-five".to_owned()),
            (12, "a-six".to_owned()),
            (16, "d-three".to_owned()),
        ]
    );
    assert_eq!(lane_decision(&runtime, 4, "b-five")["skipped"], "run_cap");
    assert_eq!(
        lane_decision(&runtime, 4, "c-three")["category"],
        "replenishment"
    );
    // Due periods are dispatched whatever the cap: one lane at 8, three at 16.
    let dispatched_at = |tick: u64| {
        verbs(&runtime)
            .into_iter()
            .filter(|(t, verb)| *t == tick && verb == "dispatch")
            .count()
    };
    assert_eq!((dispatched_at(8), dispatched_at(16)), (1, 3));
    assert_eq!(
        lane_decision(&runtime, 8, "c-three")["category"],
        "obligations"
    );
    assert!(blocked(&runtime).is_empty());
    let state: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        state["canonical"]["planner"]["rotation_cursor"],
        json!({"kind": "organization", "id": 3})
    );
    let mut restored = Runtime::load_json(&save).unwrap();
    restored.step_n(10).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
}

/// The per-organization cap spreads one run's orders across organizations.
#[test]
fn an_org_cap_spreads_a_run_across_organizations() {
    let mut scenario = market_fixture(
        &[ORG_SIX, MARKET, ORG_FIVE],
        &four_lanes(LaneTier::Replenishment),
    );
    {
        let planner = scenario.config.planner.as_mut().unwrap();
        planner.max_orders_per_run = 3;
        planner.max_orders_per_org = 1;
    }
    let mut runtime = observed_market(scenario);
    runtime.step_n(7).unwrap();
    assert_eq!(
        commitments_made(&runtime),
        vec![
            (4, "c-three".to_owned()),
            (4, "b-five".to_owned()),
            (4, "a-six".to_owned()),
            (8, "d-three".to_owned()),
        ]
    );
    assert_eq!(lane_decision(&runtime, 4, "d-three")["skipped"], "org_cap");
}

/// Essentials are examined before every other tier, whatever the rotation.
#[test]
fn essentials_are_ordered_before_replenishment() {
    let mut scenario = market_fixture(
        &[MARKET, ORG_SIX],
        &[
            ("a-six", ORG_SIX, LaneTier::Essentials),
            ("c-three", MARKET, LaneTier::Replenishment),
        ],
    );
    single_order_runs(&mut scenario);
    let mut runtime = observed_market(scenario);
    runtime.step_n(7).unwrap();
    assert_eq!(
        commitments_made(&runtime),
        vec![(4, "a-six".to_owned()), (8, "c-three".to_owned())]
    );
    let run = of_kind(&runtime, "planner_run")[0];
    let order: Vec<_> = run.inputs["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["lane"].as_str().unwrap(), d["category"].as_str().unwrap()))
        .collect();
    assert_eq!(
        order,
        vec![("a-six", "essentials"), ("c-three", "replenishment")]
    );
}

fn single_order_runs(scenario: &mut Scenario) {
    let planner = scenario.config.planner.as_mut().unwrap();
    planner.max_orders_per_run = 1;
    planner.max_orders_per_org = 1;
}

/// A resume is a new commitment too: two suspended lanes short in the same
/// run resume one per run under a cap of one.
#[test]
fn resumes_count_against_the_run_cap() {
    let mut scenario = market_fixture(
        &[MARKET, ORG_SIX],
        &[
            ("a-six", ORG_SIX, LaneTier::Replenishment),
            ("c-three", MARKET, LaneTier::Replenishment),
        ],
    );
    single_order_runs(&mut scenario);
    let accounts = scenario.accounts.clone();
    let mut runtime = observed_market(scenario);
    runtime.step_n(31).unwrap();
    let contracts = &runtime.world().economy().contracts;
    assert!(contracts.values().all(|contract| contract.suspended));
    for (n, customer) in [accounts[1], accounts[3]].into_iter().enumerate() {
        let held = bucket(&runtime, customer, FOOD).0;
        submit(
            &mut runtime,
            &format!("sold-{n}"),
            CommandPayload::Transfer {
                from: customer,
                to: accounts[5],
                resource: FOOD,
                amount: held,
            },
        );
    }
    runtime.step_n(8).unwrap();
    let resumed: Vec<_> = commitments_made(&runtime)
        .into_iter()
        .filter(|(tick, _)| *tick > 32)
        .collect();
    assert_eq!(
        resumed,
        vec![(36, "c-three".to_owned()), (40, "a-six".to_owned())]
    );
    assert_eq!(lane_decision(&runtime, 36, "a-six")["skipped"], "run_cap");
}

/// A unit-priced lane: a 500-food period ceiling at 0.2 credits per food.
fn unit_priced(setup: Setup, edit: &dyn Fn(&mut SupplyLane)) -> Fixture {
    let mut f = fixture(setup);
    {
        let lane = &mut f.scenario.config.planner.as_mut().unwrap().lanes[0];
        lane.quantity_per_period = q(500);
        lane.price_per_period = q(100);
        lane.price_per_unit = Some(Quantity::from_scaled(200).unwrap());
        edit(lane);
    }
    f
}

/// The created contract's `(quantity, price)` and the decision at tick 4.
fn sized_order(f: Fixture, capacity: i64) -> ((Quantity, Quantity), Value) {
    let mut runtime = Runtime::new(f.scenario).unwrap();
    let mut observed = evidence(1);
    observed.route.capacity = q(capacity);
    observe(&mut runtime, "lane-1", LANE, observed);
    runtime.step_n(4).unwrap();
    let decision = decision(&runtime, 4);
    let terms = runtime
        .world()
        .economy()
        .contracts
        .values()
        .next()
        .map(|c| (c.quantity_per_period, c.wage_per_period))
        .unwrap_or_else(|| panic!("no contract: {decision}"));
    (terms, decision)
}

/// User decision 6: a unit-priced lane orders the deficit to the target
/// cover (170 food for burn 40, P 4, L 1), priced at the unit price.
#[test]
fn a_unit_priced_lane_orders_up_to_the_target_cover() {
    let (terms, decision) = sized_order(unit_priced(Setup::default(), &|_| {}), 500);
    assert_eq!(terms, (q(170), q(34)));
    assert_eq!(decision["quantity"], qv(170));
    assert_eq!(decision["price"], qv(34));
    assert_eq!(decision["target"], qv(170));
    let held = Setup {
        customer_food: 80,
        ..Setup::default()
    };
    assert_eq!(
        sized_order(unit_priced(held, &|_| {}), 500).0,
        (q(90), q(18))
    );
}

/// The size is capped by the supplier's ceiling, the lane capacity and what
/// the escrow (plus a declared funder) can pay.
#[test]
fn the_order_size_is_capped_by_offer_capacity_and_funds() {
    let ceiling = unit_priced(Setup::default(), &|lane| {
        lane.quantity_per_period = q(60);
        lane.price_per_period = q(12);
    });
    assert_eq!(sized_order(ceiling, 500).0, (q(60), q(12)), "offer");
    let wide = unit_priced(Setup::default(), &|_| {});
    assert_eq!(sized_order(wide, 100).0, (q(100), q(20)), "capacity");
    let poor = Setup {
        escrow_credits: 10,
        ..Setup::default()
    };
    assert_eq!(
        sized_order(unit_priced(poor, &|_| {}), 500).0,
        (q(50), q(10)),
        "funds"
    );
    // 10 credits at 0.3 buy 33.333 food (rounded down), costing 9.9999 -> 10.
    let thirds = Setup {
        escrow_credits: 10,
        ..Setup::default()
    };
    let thirds = unit_priced(thirds, &|lane| {
        lane.price_per_unit = Some(Quantity::from_scaled(300).unwrap());
        lane.price_per_period = q(150);
    });
    assert_eq!(
        sized_order(thirds, 500).0,
        (Quantity::from_scaled(33_333).unwrap(), q(10)),
        "affordable rounds down"
    );
    let mut backed = unit_priced(
        Setup {
            escrow_credits: 10,
            funder_credits: 1_000,
            ..Setup::default()
        },
        &|_| {},
    );
    let funder = backed.funder;
    fund_from(&mut backed.scenario, funder, 0);
    let (terms, decision) = sized_order(backed, 500);
    assert_eq!(terms, (q(170), q(34)));
    assert_eq!(decision["funded"], qv(24));
    let mut reserved = unit_priced(
        Setup {
            escrow_credits: 10,
            funder_credits: 1_000,
            ..Setup::default()
        },
        &|_| {},
    );
    let funder = reserved.funder;
    fund_from(&mut reserved.scenario, funder, 990);
    assert_eq!(
        sized_order(reserved, 500).0,
        (q(100), q(20)),
        "reserve kept"
    );
}

/// Fractional quantities round the price up, never down.
#[test]
fn the_computed_price_rounds_up() {
    let f = unit_priced(Setup::default(), &|lane| {
        lane.burn_per_period = Quantity::from_scaled(40_001).unwrap();
        lane.price_per_unit = Some(Quantity::from_scaled(3).unwrap());
        lane.price_per_period = Quantity::from_scaled(1_500).unwrap();
    });
    // Target ceil(40.001 * 17 / 4) = 170.005; price ceil(170.005 * 0.003) = 0.511.
    let (terms, _) = sized_order(f, 500);
    assert_eq!(
        terms,
        (
            Quantity::from_scaled(170_005).unwrap(),
            Quantity::from_scaled(511).unwrap()
        )
    );
}

/// Resume and dispatch use the contract's own terms (170 food for 34), not
/// the lane ceiling's 100 credits. Suspending at the due tick 12 keeps one
/// arrear, so the dispatch at 20 reserves 68 of the escrow's 110.
#[test]
fn later_periods_use_the_contract_terms() {
    let f = unit_priced(
        Setup {
            escrow_credits: 110,
            ..Setup::default()
        },
        &|_| {},
    );
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    runtime.step_n(13).unwrap();
    submit(
        &mut runtime,
        "sold",
        CommandPayload::Transfer {
            from: f.customer,
            to: f.pantry,
            resource: FOOD,
            amount: q(170),
        },
    );
    runtime.step_n(8).unwrap();
    assert_eq!(
        verbs(&runtime),
        [
            (4, "create"),
            (8, "dispatch"),
            (12, "suspend"),
            (16, "resume"),
            (20, "dispatch")
        ]
        .into_iter()
        .map(|(tick, verb)| (tick, verb.to_owned()))
        .collect::<Vec<_>>()
    );
    assert!(blocked(&runtime).is_empty());
    let last = runtime.world().economy().shipments.values().last().unwrap();
    assert_eq!(last.quantity, q(340), "the arrear plus period 5");
}

/// When nothing is affordable the block names why, as a fixed lane would.
#[test]
fn a_unit_lane_with_no_budget_blocks_with_the_funding_reason() {
    let reason = |setup: Setup, reserve: Option<i64>| {
        let mut f = unit_priced(setup, &|_| {});
        if let Some(reserve) = reserve {
            let funder = f.funder;
            fund_from(&mut f.scenario, funder, reserve);
        }
        let mut runtime = Runtime::new(f.scenario).unwrap();
        observe(&mut runtime, "lane-1", LANE, evidence(1));
        runtime.step_n(4).unwrap();
        assert!(runtime.world().economy().contracts.is_empty());
        blocked(&runtime).pop().unwrap().1
    };
    let broke = || Setup {
        escrow_credits: 0,
        ..Setup::default()
    };
    assert_eq!(reason(broke(), None), "escrow_unfunded");
    assert_eq!(reason(broke(), Some(0)), "customer_funds_unavailable");
    let reserved = Setup {
        escrow_credits: 0,
        funder_credits: 50,
        ..Setup::default()
    };
    assert_eq!(reason(reserved, Some(50)), "wage_reserve_protected");
}

/// A dispatch needs lane room for the contract's period, not the ceiling.
#[test]
fn a_unit_lane_dispatch_fits_the_contract_quantity() {
    let f = unit_priced(Setup::default(), &|_| {});
    let mut runtime = Runtime::new(f.scenario).unwrap();
    let mut narrow = evidence(1);
    narrow.route.capacity = q(200);
    observe(&mut runtime, "lane-1", LANE, narrow);
    runtime.step_n(8).unwrap();
    assert_eq!(
        verbs(&runtime),
        vec![(4, "create".to_owned()), (8, "dispatch".to_owned())]
    );
}

// --- Audited planner revisions -----------------------------------------------

fn revise(runtime: &mut Runtime, id: &str, revision: u64, config: PlannerConfig) {
    submit(runtime, id, CommandPayload::SetPlanner { revision, config });
    runtime.step().unwrap();
}

fn planner_of(runtime: &Runtime) -> PlannerConfig {
    runtime.config().planner.clone().unwrap()
}

fn journal(runtime: &Runtime) -> Value {
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    save["canonical"]
        .get("planner")
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn a_planner_revision_is_audited_and_takes_effect_at_the_next_run() {
    let held = Setup {
        customer_food: 90,
        ..Setup::default()
    };
    let (mut runtime, _) = started(held, 1);
    let mut revised = planner_of(&runtime);
    revised.lanes[0].burn_per_period = q(80);
    revised.max_orders_per_org = 3;
    revise(&mut runtime, "burn-80", 1, revised.clone());
    assert_eq!(
        outcome(&runtime, "burn-80"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert_eq!(runtime.planner_revision(), 1);
    assert_eq!(planner_of(&runtime), revised);
    let applied = runtime
        .events()
        .iter()
        .find(|event| event.kind == "command_applied" && event.inputs["result"]["revision"] == 1)
        .expect("the revision is an audited event");
    let result = &applied.inputs["result"];
    assert_eq!(result["before"]["lanes"][0]["burn_per_period"], qv(40));
    assert_eq!(result["after"]["lanes"][0]["burn_per_period"], qv(80));
    assert!(
        applied
            .effects
            .iter()
            .any(|change| change.path == "/runtime/config/planner/max_orders_per_org")
    );
    // Held at burn 40 (90 food is not below 90); burn 80 reorders below 180.
    runtime.step_n(2).unwrap();
    assert_eq!(verbs(&runtime), vec![(4, "create".to_owned())]);
    assert_eq!(decision(&runtime, 4)["burn"], qv(80));

    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(save["canonical"]["planner_revision"], 1);
    let restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
    assert_eq!(planner_of(&restored), revised);
    let (mut again, _) = started(
        Setup {
            customer_food: 90,
            ..Setup::default()
        },
        1,
    );
    revise(&mut again, "burn-80", 1, revised);
    again.step_n(2).unwrap();
    assert_eq!(again.state_hash().unwrap(), runtime.state_hash().unwrap());
}

#[test]
fn an_unrevised_planner_saves_no_revision() {
    let (runtime, _) = started(Setup::default(), 1);
    assert_eq!(runtime.planner_revision(), 0);
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert!(save["canonical"].get("planner_revision").is_none());
}

#[test]
fn invalid_planner_revisions_are_rejected_without_change() {
    let (mut runtime, f) = started(Setup::default(), 1);
    let current = planner_of(&runtime);
    let edit = |change: &dyn Fn(&mut PlannerConfig)| {
        let mut config = current.clone();
        change(&mut config);
        config
    };
    let cases: Vec<(&str, u64, PlannerConfig)> = vec![
        ("skipped revision", 2, current.clone()),
        ("stale revision", 0, current.clone()),
        ("invalid config", 1, edit(&|c| c.period_ticks = 0)),
        ("invalid lane", 1, edit(&|c| c.lanes[0].escrow = f.pantry)),
        (
            "opening lanes are tick-zero history",
            1,
            edit(&|c| {
                c.opening_lanes = vec![OpeningLane {
                    lane_id: LANE.into(),
                    input_id: "scenario.lane".into(),
                    evidence: evidence(1),
                }]
            }),
        ),
    ];
    let before = runtime.state_hash().unwrap();
    for (index, (why, revision, config)) in cases.into_iter().enumerate() {
        let id = format!("bad-{index}");
        revise(&mut runtime, &id, revision, config);
        assert_eq!(
            outcome(&runtime, &id),
            (CommandStatus::Rejected, ReasonCode::InvalidInput),
            "{why}"
        );
        assert_eq!(planner_of(&runtime), current, "{why}");
        assert_eq!(runtime.planner_revision(), 0, "{why}");
    }
    assert_ne!(
        before,
        runtime.state_hash().unwrap(),
        "the log records them"
    );
}

#[test]
fn a_run_without_a_planner_cannot_adopt_one() {
    let f = fixture(Setup::default());
    let planner = f.scenario.config.planner.clone().unwrap();
    for travel in [None, Some(TravelPolicy::default())] {
        let mut scenario = f.scenario.clone();
        scenario.config.planner = None;
        scenario.config.travel = travel;
        let mut runtime = Runtime::new(scenario).unwrap();
        revise(&mut runtime, "adopt", 1, planner.clone());
        assert_eq!(
            outcome(&runtime, "adopt"),
            (CommandStatus::Rejected, ReasonCode::InvalidInput),
            "travel {travel:?}"
        );
        assert_eq!(runtime.config().planner, None);
        assert_eq!(runtime.planner_revision(), 0);
    }
}

#[test]
fn a_live_commitment_pins_its_lane_and_the_period() {
    let (mut runtime, f) = started(Setup::default(), 1);
    runtime.step_n(3).unwrap();
    assert_eq!(verbs(&runtime), vec![(4, "create".to_owned())]);
    let current = planner_of(&runtime);
    let edit = |change: &dyn Fn(&mut PlannerConfig)| {
        let mut config = current.clone();
        change(&mut config);
        config
    };
    let refused = [
        ("lane removed", edit(&|c| c.lanes.clear())),
        ("lane renamed", edit(&|c| c.lanes[0].id = "food-b".into())),
        ("customer moved", edit(&|c| c.lanes[0].customer = f.pantry)),
        ("provider moved", edit(&|c| c.lanes[0].provider = f.till)),
        (
            "escrow moved",
            edit(&|c| {
                c.lanes[0].escrow = f.funder;
            }),
        ),
        ("resource swapped", edit(&|c| c.lanes[0].resource = CREDITS)),
        (
            "payment swapped",
            edit(&|c| c.lanes[0].payment_resource = FOOD),
        ),
        ("period changed", edit(&|c| c.period_ticks = 8)),
    ];
    for (index, (why, config)) in refused.into_iter().enumerate() {
        let id = format!("pinned-{index}");
        revise(&mut runtime, &id, 1, config);
        assert_eq!(
            outcome(&runtime, &id),
            (CommandStatus::Rejected, ReasonCode::InvalidInput),
            "{why}"
        );
        assert_eq!(planner_of(&runtime), current, "{why}");
    }
    // Tier, caps and offer terms stay revisable (burn too, see above); the
    // contract keeps its agreed terms.
    let terms = edit(&|c| {
        c.lanes[0].tier = LaneTier::Essentials;
        c.lanes[0].quantity_per_period = q(60);
        c.lanes[0].price_per_period = q(12);
        c.max_orders_per_run = 1;
        c.max_orders_per_org = 1;
    });
    revise(&mut runtime, "terms", 1, terms.clone());
    assert_eq!(outcome(&runtime, "terms").0, CommandStatus::Applied);
    assert_eq!(planner_of(&runtime), terms);
    // Each refused revision took a tick; "terms" applied at 13.
    assert_eq!(runtime.world().tick(), Tick::new(13));
    runtime.step_n(3).unwrap();
    assert_eq!(verbs(&runtime).last(), Some(&(16, "dispatch".to_owned())));
    let shipment = runtime.world().economy().shipments.values().last().unwrap();
    assert_eq!(shipment.dispatched_at, Tick::new(16));
    assert_eq!(shipment.quantity, q(50), "agreed terms, not the new offer");
}

#[test]
fn a_revision_drops_the_journal_of_removed_lanes() {
    // A blocked lane leaves an observation and a cooldown but no contract.
    let (mut runtime, f) = started(
        Setup {
            escrow_credits: 0,
            ..Setup::default()
        },
        1,
    );
    runtime.step_n(3).unwrap();
    assert_eq!(blocked(&runtime), vec![(4, "escrow_unfunded".to_owned())]);
    let lanes = &journal(&runtime)["lanes"];
    assert!(lanes.get(LANE).is_some());
    assert!(journal(&runtime)["cooldowns"].get(LANE).is_some());

    let mut renamed = planner_of(&runtime);
    renamed.lanes[0].id = "food-b".into();
    renamed.lanes[0].escrow = f.funder;
    revise(&mut runtime, "rename", 1, renamed);
    assert_eq!(outcome(&runtime, "rename").0, CommandStatus::Applied);
    assert_eq!(journal(&runtime), Value::Null, "nothing left to journal");
    let applied = runtime
        .events()
        .iter()
        .find(|event| event.kind == "command_applied" && event.inputs["result"]["revision"] == 1)
        .unwrap();
    for path in [
        format!("/runtime/planner/lanes/{LANE}"),
        format!("/runtime/planner/cooldowns/{LANE}"),
    ] {
        assert!(
            applied.effects.iter().any(|change| change.path == path),
            "{path}"
        );
    }
    // The renamed lane needs its own evidence before it can order.
    runtime.step_n(3).unwrap();
    assert_eq!(
        lane_decision(&runtime, 8, "food-b")["blocked"],
        "lane_unknown"
    );
    let restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
}

#[test]
fn a_revision_keeps_evidence_that_still_fits_and_drops_evidence_that_does_not() {
    let (mut runtime, f) = started(Setup::default(), 1);
    // Same id, same sites: the observation still describes the lane.
    let mut repriced = planner_of(&runtime);
    repriced.lanes[0].burn_per_period = q(30);
    revise(&mut runtime, "reprice", 1, repriced.clone());
    assert_eq!(outcome(&runtime, "reprice").0, CommandStatus::Applied);
    assert_eq!(journal(&runtime)["lanes"][LANE]["input_id"], "lane-1");
    // Same id, but now running the other way (site 2 to site 1): the old
    // route no longer runs provider to customer.
    let mut moved = repriced;
    moved.lanes[0].customer = f.funder;
    moved.lanes[0].provider = f.pantry;
    moved.lanes[0].escrow = f.customer;
    revise(&mut runtime, "move", 2, moved.clone());
    assert_eq!(outcome(&runtime, "move").0, CommandStatus::Applied);
    assert_eq!(runtime.planner_revision(), 2);
    assert!(journal(&runtime)["lanes"].get(LANE).is_none());
}

#[test]
fn an_ended_contract_pins_nothing() {
    let (mut runtime, _) = started(Setup::default(), 1);
    runtime.step_n(3).unwrap();
    let contract = *runtime.world().economy().contracts.keys().next().unwrap();
    // The farm ends the contract (core's provider `Cancel`): no longer live.
    submit(
        &mut runtime,
        "end",
        CommandPayload::Contract {
            input: ContractInput {
                input_id: "end".into(),
                observed_at: Tick::new(5),
                source: "host".into(),
                proof: "test".into(),
                command: ContractCommand::Cancel {
                    by: AccountOwner::Organization(FARM),
                    contract,
                },
            },
        },
    );
    runtime.step().unwrap();
    let end = runtime
        .input_log()
        .iter()
        .find(|r| r.command.command_id == "end")
        .unwrap();
    assert_eq!(
        end.outcome.status,
        CommandStatus::Applied,
        "{:?}",
        end.outcome
    );
    let ended = &runtime.world().economy().contracts[&contract];
    assert!(!ended.active && !ended.suspended, "{ended:?}");
    assert!(journal(&runtime)["commitments"].get(LANE).is_some());
    let mut revised = planner_of(&runtime);
    revised.lanes.clear();
    revised.period_ticks = 8;
    revise(&mut runtime, "retire", 1, revised.clone());
    assert_eq!(outcome(&runtime, "retire").0, CommandStatus::Applied);
    assert_eq!(planner_of(&runtime), revised);
    // Lane entries go; the rotation cursor names an organization, not a lane.
    assert_eq!(
        journal(&runtime),
        json!({"rotation_cursor": {"kind": "organization", "id": 3}})
    );
}

// ---------------------------------------------------------------------------
// Slice 9: planner remittance. Credits ride the corridor from a declared
// source at the customer's site to the lane's funder, as a real shipment.
// ---------------------------------------------------------------------------

const RETURN: &str = "credits-2-1";

/// The reverse corridor: from the market's site back to the farm's.
fn return_evidence(duration: u64) -> RouteEvidence {
    let mut evidence = evidence(duration);
    evidence.route.locations.reverse();
    evidence
}

/// An empty escrow, a funder holding exactly its reserve of 5, and a pantry
/// with `pantry` credits that keeps 20; the return route takes two ticks.
fn remitting(pantry: i64) -> Fixture {
    let mut f = fixture(Setup {
        escrow_credits: 0,
        funder_credits: 5,
        pantry_credits: pantry,
        ..Setup::default()
    });
    let lane = &mut f.scenario.config.planner.as_mut().unwrap().lanes[0];
    lane.funding = Some(LaneFunding {
        account: f.funder,
        reserve: q(5),
    });
    lane.remittance = Some(LaneRemittance {
        source: f.pantry,
        keep: q(20),
        lane_id: RETURN.into(),
    });
    f
}

fn observed_both(f: &Fixture) -> Runtime {
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    observe(&mut runtime, "return-1", RETURN, return_evidence(2));
    runtime.step().unwrap();
    assert_eq!(outcome(&runtime, "lane-1").0, CommandStatus::Applied);
    assert_eq!(outcome(&runtime, "return-1").0, CommandStatus::Applied);
    runtime
}

/// The remittance decisions recorded by the run at `tick`.
fn remittances(runtime: &Runtime, tick: u64) -> Value {
    of_kind(runtime, "planner_run")
        .into_iter()
        .find(|e| e.tick.get() == tick)
        .unwrap()
        .inputs
        .get("remittances")
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn a_short_funder_is_remitted_credits_over_the_return_route() {
    let f = remitting(100);
    let credits = total(&f.scenario.world, CREDITS);
    let mut runtime = observed_both(&f);
    runtime.step_n(3).unwrap();
    // Tick 4: the funder holds 5, below reserve 5 + one period's price 10.
    assert_eq!(of_kind(&runtime, "planner_remittance").len(), 1);
    let sent = of_kind(&runtime, "planner_remittance")[0].clone();
    let inputs = &sent.inputs;
    assert_eq!(sent.tick.get(), 4);
    assert_eq!(sent.rule_id, "runtime.planner.v1");
    assert_eq!(inputs["lane"], LANE);
    assert_eq!(inputs["return_lane"], RETURN);
    assert_eq!(inputs["amount"], qv(10));
    assert_eq!(inputs["keep"], qv(20));
    assert_eq!(inputs["funder_balance"], qv(5));
    assert_eq!(inputs["level"], qv(15));
    assert_eq!(inputs["input_id"], format!("planner:{LANE}:4:remit"));
    let run = of_kind(&runtime, "planner_run")[0];
    assert!(run.caused_by.contains(&sent.id));
    assert_eq!(remittances(&runtime, 4)[0]["outcome"], "remitted");
    // In transit: gone from the pantry, not yet at the funder.
    assert_eq!(bucket(&runtime, f.pantry, CREDITS).0, q(90));
    assert_eq!(bucket(&runtime, f.funder, CREDITS).0, q(5));
    assert_eq!(total(runtime.world(), CREDITS), credits);
    // The order itself still waits: the funder holds less than the period.
    assert_eq!(
        blocked(&runtime),
        vec![(4, "customer_funds_unavailable".into())]
    );
    let shipment = inputs["shipment"].clone();
    assert_eq!(journal(&runtime)["remittances"], json!({LANE: shipment}));

    let mut restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    runtime.step_n(2).unwrap();
    restored.step_n(2).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
    // Tick 6: two ticks of travel later the credits land at the funder.
    let landed = of_kind(&runtime, "planner_remittance_arrived");
    assert_eq!(landed.len(), 1);
    assert_eq!(landed[0].tick.get(), 6);
    assert_eq!(landed[0].inputs["shipment"], shipment);
    assert_eq!(landed[0].caused_by, vec![sent.id]);
    assert_eq!(bucket(&runtime, f.funder, CREDITS).0, q(15));
    assert!(journal(&runtime).get("remittances").is_none());
    // Tick 8: the funder can now front the period above its reserve, and it
    // is at the level again, so nothing more is sent.
    runtime.step_n(2).unwrap();
    assert_eq!(verbs(&runtime), vec![(8, "create".to_owned())]);
    assert_eq!(decision(&runtime, 8)["funded"], qv(10));
    assert_eq!(of_kind(&runtime, "planner_remittance").len(), 1);
    assert_eq!(remittances(&runtime, 8), Value::Null);
    assert_eq!(total(runtime.world(), CREDITS), credits);
    // Deterministic.
    let mut again = observed_both(&f);
    again.step_n(7).unwrap();
    assert_eq!(again.state_hash().unwrap(), runtime.state_hash().unwrap());
}

#[test]
fn a_remittance_respects_the_source_floor_and_one_in_transit() {
    // 25 in the pantry and 20 kept: only 5 can go.
    let f = remitting(25);
    let mut runtime = observed_both(&f);
    runtime.step_n(3).unwrap();
    assert_eq!(
        of_kind(&runtime, "planner_remittance")[0].inputs["amount"],
        qv(5)
    );
    assert_eq!(bucket(&runtime, f.pantry, CREDITS).0, q(20));
    // Tick 8: the first landed at 6 (funder 10, still short); the source is
    // at its floor, so nothing is sent.
    runtime.step_n(4).unwrap();
    assert_eq!(of_kind(&runtime, "planner_remittance").len(), 1);
    let skipped = &remittances(&runtime, 8)[0];
    assert_eq!(
        (&skipped["outcome"], &skipped["skipped"]),
        (&json!("skipped"), &json!("source_at_keep"))
    );

    // A slow return route: the second period finds the first still travelling.
    let f = remitting(100);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    observe(&mut runtime, "return-1", RETURN, return_evidence(6));
    runtime.step_n(8).unwrap();
    assert_eq!(of_kind(&runtime, "planner_remittance").len(), 1);
    let waiting = &remittances(&runtime, 8)[0];
    assert_eq!(
        (&waiting["outcome"], &waiting["skipped"]),
        (&json!("skipped"), &json!("in_transit"))
    );
    runtime.step_n(2).unwrap();
    assert_eq!(
        of_kind(&runtime, "planner_remittance_arrived")[0]
            .tick
            .get(),
        10
    );
}

#[test]
fn a_remittance_needs_usable_return_evidence() {
    let f = remitting(100);
    // No return observation at all.
    let (mut runtime, _) = {
        let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
        observe(&mut runtime, "lane-1", LANE, evidence(1));
        runtime.step_n(4).unwrap();
        (runtime, ())
    };
    assert!(of_kind(&runtime, "planner_remittance").is_empty());
    let unknown = &remittances(&runtime, 4)[0];
    assert_eq!(
        (&unknown["outcome"], &unknown["blocked"]),
        (&json!("blocked"), &json!("remit_lane_unknown"))
    );
    assert_eq!(bucket(&runtime, f.pantry, CREDITS).0, q(100));
    // The supply lane's own direction is not return evidence, and the supply
    // lane does not accept the return direction.
    observe(&mut runtime, "wrong-way", RETURN, evidence(1));
    observe(&mut runtime, "wrong-lane", LANE, return_evidence(1));
    runtime.step().unwrap();
    assert_eq!(outcome(&runtime, "wrong-way").0, CommandStatus::Rejected);
    assert_eq!(outcome(&runtime, "wrong-lane").0, CommandStatus::Rejected);
    // Blocked, then too small, then open.
    let mut closed = return_evidence(2);
    closed.availability = RouteAvailability::Blocked;
    observe(&mut runtime, "closed", RETURN, closed);
    runtime.step_n(3).unwrap();
    assert_eq!(
        remittances(&runtime, 8)[0]["blocked"],
        "remit_lane_temporarily_unavailable"
    );
    let mut narrow = return_evidence(2);
    narrow.route.capacity = q(9);
    observe(&mut runtime, "narrow", RETURN, narrow);
    runtime.step_n(4).unwrap();
    assert_eq!(
        remittances(&runtime, 12)[0]["blocked"],
        "remit_lane_capacity_exhausted"
    );
    observe(&mut runtime, "open", RETURN, return_evidence(2));
    runtime.step_n(4).unwrap();
    assert_eq!(of_kind(&runtime, "planner_remittance")[0].tick.get(), 16);
}

#[test]
fn invalid_remittance_declarations_are_refused() {
    let base = remitting(100);
    type Change = Box<dyn Fn(&Fixture, &mut SupplyLane)>;
    let cases: Vec<(&str, Change)> = vec![
        ("without funding", Box::new(|_, lane| lane.funding = None)),
        (
            "the source is the funder",
            Box::new(|f, lane| lane.remittance.as_mut().unwrap().source = f.funder),
        ),
        (
            "the source is not at the customer's site",
            Box::new(|f, lane| lane.remittance.as_mut().unwrap().source = f.escrow),
        ),
        (
            "the source belongs to someone else",
            Box::new(|f, lane| lane.remittance.as_mut().unwrap().source = f.till),
        ),
        (
            "the return id is the lane id",
            Box::new(|_, lane| lane.remittance.as_mut().unwrap().lane_id = LANE.into()),
        ),
        (
            "the return id is not an id",
            Box::new(|_, lane| lane.remittance.as_mut().unwrap().lane_id = "Not An Id".into()),
        ),
    ];
    for (name, change) in cases {
        let mut scenario = base.scenario.clone();
        change(
            &base,
            &mut scenario.config.planner.as_mut().unwrap().lanes[0],
        );
        assert_eq!(
            Runtime::new(scenario).err(),
            Some(RuntimeError::InvalidConfig),
            "{name}"
        );
    }
    // Absent, it leaves no trace in the configuration.
    let plain = fixture(Setup::default());
    let json = serde_json::to_value(&plain.scenario.config.planner).unwrap();
    assert!(json["lanes"][0].get("remittance").is_none());
    // An opening observation may name the return route.
    let mut scenario = base.scenario.clone();
    scenario.config.planner.as_mut().unwrap().opening_lanes = vec![OpeningLane {
        lane_id: RETURN.into(),
        input_id: "scenario.return".into(),
        evidence: return_evidence(2),
    }];
    let mut runtime = Runtime::new(scenario).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    runtime.step_n(4).unwrap();
    assert_eq!(of_kind(&runtime, "planner_remittance").len(), 1);
}

#[test]
fn a_revision_keeps_a_travelling_remittance_declared() {
    let f = remitting(100);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    observe(&mut runtime, "lane-1", LANE, evidence(1));
    observe(&mut runtime, "return-1", RETURN, return_evidence(6));
    runtime.step_n(4).unwrap();
    assert_eq!(of_kind(&runtime, "planner_remittance").len(), 1);
    // While the credits travel, the floor may change but the declaration stays.
    let mut dropped = planner_of(&runtime);
    dropped.lanes[0].remittance = None;
    revise(&mut runtime, "drop", 1, dropped.clone());
    assert_eq!(outcome(&runtime, "drop").0, CommandStatus::Rejected);
    let mut floor = planner_of(&runtime);
    floor.lanes[0].remittance.as_mut().unwrap().keep = q(50);
    revise(&mut runtime, "floor", 1, floor);
    assert_eq!(outcome(&runtime, "floor").0, CommandStatus::Applied);
    assert!(journal(&runtime).get("remittances").is_some());
    // Once it has landed the declaration can go, and its observation with it.
    runtime.step_n(5).unwrap();
    assert_eq!(of_kind(&runtime, "planner_remittance_arrived").len(), 1);
    revise(&mut runtime, "drop-later", 2, dropped);
    assert_eq!(outcome(&runtime, "drop-later").0, CommandStatus::Applied);
    assert!(journal(&runtime)["lanes"].get(RETURN).is_none());
}

/// A lane may declare what a side owes for falling short. The contract the
/// planner makes carries those terms, a shipment lost on the way makes the
/// provider owe the declared penalty at once, and each period the planner
/// pays what has fallen due between the two ends of a lane from what the
/// debtor holds.
#[test]
fn a_lane_declares_penalties_and_the_planner_pays_what_has_fallen_due() {
    use fde_core::economy::{LateTerms, Penalties, PenaltyDue};
    use fde_core::world::{ObligationKind, ObligationStatus};
    use fde_runtime::RouteLoss;
    let terms = LateTerms {
        due_after_ticks: 0,
        rate_ppm: 0,
        interest_period_ticks: 0,
        grace_ticks: 0,
        late_fee: Quantity::ZERO,
        compound: false,
        missed_limit: 0,
        penalties: Some(Penalties {
            shortage: Quantity::ZERO,
            deferral: Quantity::ZERO,
            lost_shipment: q(3),
            failure: Quantity::ZERO,
            due: PenaltyDue::AtFault,
        }),
    };
    let build = |late: Option<LateTerms>, provider_credits: i64| {
        let mut f = fixture(Setup {
            provider_credits,
            ..Setup::default()
        });
        let planner = f.scenario.config.planner.as_mut().unwrap();
        planner.lanes[0].late = late;
        f.scenario.config.route_losses = vec![RouteLoss {
            from: StockLocation(1),
            to: StockLocation(2),
            loss_ppm: 1_000_000,
        }];
        f
    };
    let run = |f: &Fixture| {
        let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
        observe(&mut runtime, "lane-1", LANE, evidence(1));
        runtime.step_n(16).unwrap();
        runtime
    };
    let penalties = |runtime: &Runtime| -> Vec<(ObligationStatus, Quantity)> {
        runtime
            .world()
            .obligations()
            .iter()
            .filter(|debt| {
                debt.terms.kind == ObligationKind::Supply && debt.terms.cause == "contract_penalty"
            })
            .map(|debt| (debt.status, debt.terms.principal))
            .collect()
    };
    // Nothing declared: shipments are lost and nothing is owed for it.
    let plain = build(None, 20);
    let runtime = run(&plain);
    let lost = of_kind(&runtime, "contract_shipment_lost").len();
    assert!(lost > 0, "nothing was lost");
    assert!(penalties(&runtime).is_empty());
    assert_eq!(bucket(&runtime, plain.provider, CREDITS).0, q(20));

    // Declared: the provider owes for each loss, and pays.
    let f = build(Some(terms), 20);
    let runtime = run(&f);
    let contract = runtime.world().economy().contracts.values().next().unwrap();
    assert_eq!(contract.late, Some(terms));
    let owed = penalties(&runtime);
    assert!(!owed.is_empty(), "no penalty was owed");
    let total_owed = owed
        .iter()
        .try_fold(Quantity::ZERO, |sum, (_, each)| sum.checked_add(*each))
        .unwrap();
    assert!(total_owed >= q(3) && total_owed <= q(20), "{owed:?}");
    // Whatever fell due before the last planner period is paid.
    let settled: Vec<_> = owed
        .iter()
        .filter(|(status, _)| *status == ObligationStatus::Settled)
        .collect();
    assert!(!settled.is_empty(), "{owed:?}");
    let paid = settled
        .iter()
        .try_fold(Quantity::ZERO, |sum, (_, each)| sum.checked_add(*each))
        .unwrap();
    assert_eq!(
        bucket(&runtime, f.provider, CREDITS).0,
        q(20).checked_sub(paid).unwrap()
    );
    // It is paid where the contract's money is: into the customer's escrow.
    let (held, reserved) = bucket(&runtime, f.escrow, CREDITS);
    assert_eq!(
        held.checked_add(reserved),
        q(100).checked_add(paid),
        "nothing arrived, so nothing was paid for"
    );
    let events = of_kind(&runtime, "planner_debt_paid");
    assert_eq!(events.len(), settled.len());
    for event in &events {
        assert_eq!(event.rule_id, "runtime.planner.v1");
        assert_eq!(event.inputs["lane"], LANE);
        assert!(!event.effects.is_empty());
    }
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
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());

    // A provider with nothing pays nothing; the debt stays open.
    let broke = build(Some(terms), 0);
    let runtime = run(&broke);
    let owed = penalties(&runtime);
    assert!(!owed.is_empty());
    assert!(
        owed.iter()
            .all(|(status, _)| *status != ObligationStatus::Settled),
        "{owed:?}"
    );
    assert!(of_kind(&runtime, "planner_debt_paid").is_empty());

    // Terms no debt can be made with are refused.
    let mut unsound = build(
        Some(LateTerms {
            rate_ppm: 5,
            ..terms
        }),
        20,
    );
    assert_eq!(
        Runtime::new(unsound.scenario.clone()).map(|_| ()),
        Err(RuntimeError::InvalidConfig)
    );
    unsound.scenario.config.planner.as_mut().unwrap().lanes[0].late = None;
    assert!(Runtime::new(unsound.scenario).is_ok());
}

/// Goods a provider still owes when a contract over a road has ended are
/// made good by the planner where the lane declares a landing account of
/// the provider at the customer's site: it ships what is owed there and
/// delivers the debt from it on arrival. What the road loses stays owed.
#[test]
fn the_planner_ships_the_goods_a_provider_owes_and_delivers_them_on_arrival() {
    use fde_core::economy::ShipmentStatus;
    use fde_core::world::{ObligationKind, ObligationStatus};
    use fde_runtime::RouteLoss;
    let build = |landing: bool, loss_ppm: u32| {
        let mut f = fixture(Setup::default());
        let at = f.landing;
        let planner = f.scenario.config.planner.as_mut().unwrap();
        planner.lanes[0].landing = landing.then_some(at);
        if loss_ppm > 0 {
            f.scenario.config.route_losses = vec![RouteLoss {
                from: StockLocation(1),
                to: StockLocation(2),
                loss_ppm,
            }];
        }
        f
    };
    let host = |runtime: &mut Runtime, id: &str, command: ContractCommand| {
        let input = ContractInput {
            input_id: id.into(),
            observed_at: Tick::new(runtime.world().tick().get() + 1),
            source: "host".into(),
            proof: "test".into(),
            command,
        };
        submit(runtime, id, CommandPayload::Contract { input });
        runtime.step().unwrap();
        assert_eq!(outcome(runtime, id).0, CommandStatus::Applied, "{id}");
    };
    // The first shipment is lost and the provider gives the contract up.
    let broken = |f: &Fixture, lose: bool| {
        let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
        observe(&mut runtime, "lane-1", LANE, evidence(2));
        let mut left = None;
        for _ in 0..24 {
            runtime.step().unwrap();
            left = runtime
                .world()
                .economy()
                .contracts
                .values()
                .find_map(|contract| Some((contract.id, contract.pending_shipment?)));
            if left.is_some() {
                break;
            }
        }
        let (contract, shipment) = left.expect("a shipment left");
        if lose {
            host(
                &mut runtime,
                "lose",
                ContractCommand::Lose {
                    shipment,
                    cause: "storm".into(),
                },
            );
        } else {
            runtime.step_n(2).unwrap();
        }
        assert_eq!(
            runtime.world().economy().shipments[&shipment].status,
            ShipmentStatus::Lost
        );
        host(
            &mut runtime,
            "fail",
            ContractCommand::Fail {
                by: AccountOwner::Organization(FARM),
                contract,
                cause: "storm".into(),
            },
        );
        runtime
    };
    let owed = |runtime: &Runtime| -> Vec<(ObligationStatus, Quantity)> {
        runtime
            .world()
            .obligations()
            .iter()
            .filter(|debt| debt.terms.kind == ObligationKind::Supply && debt.terms.resource == FOOD)
            .map(|debt| (debt.status, debt.principal_outstanding))
            .collect()
    };

    // No landing declared: the goods stay owed and nothing is shipped.
    let f = build(false, 0);
    let mut runtime = broken(&f, true);
    assert_eq!(owed(&runtime), vec![(ObligationStatus::Open, q(50))]);
    runtime.step_n(12).unwrap();
    assert_eq!(owed(&runtime)[0], (ObligationStatus::Open, q(50)));
    assert!(of_kind(&runtime, "planner_goods_sent").is_empty());

    // Declared: shipped at the next period, delivered on arrival.
    let f = build(true, 0);
    let mut runtime = broken(&f, true);
    let before = total(runtime.world(), FOOD);
    runtime.step_n(12).unwrap();
    assert_eq!(owed(&runtime)[0], (ObligationStatus::Settled, q(0)));
    let sent = of_kind(&runtime, "planner_goods_sent");
    assert_eq!(sent.len(), 1, "what is owed is shipped once");
    assert_eq!(sent[0].inputs["quantity"], qv(50));
    assert_eq!(of_kind(&runtime, "planner_goods_arrived").len(), 1);
    assert!(of_kind(&runtime, "planner_goods_lost").is_empty());
    let delivered: Vec<_> = of_kind(&runtime, "planner_debt_paid")
        .into_iter()
        .filter(|event| event.inputs["from"] == serde_json::json!(f.landing))
        .collect();
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].inputs["amount"], qv(50));
    assert_eq!(bucket(&runtime, f.landing, FOOD), (q(0), q(0)));
    assert_eq!(
        total(runtime.world(), FOOD),
        before,
        "nothing is made or lost"
    );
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
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());

    // A road that loses everything: what is sent is lost and stays owed.
    let f = build(true, 1_000_000);
    let mut runtime = broken(&f, false);
    runtime.step_n(12).unwrap();
    assert_eq!(owed(&runtime)[0], (ObligationStatus::Open, q(50)));
    assert!(!of_kind(&runtime, "planner_goods_lost").is_empty());
    assert!(of_kind(&runtime, "planner_goods_arrived").is_empty());
    assert_eq!(bucket(&runtime, f.landing, FOOD), (q(0), q(0)));

    // The landing is an account of the provider's owner at the customer's
    // site, and nothing else.
    for wrong in [f.provider, f.customer, f.pantry, f.till] {
        let mut f = build(true, 0);
        f.scenario.config.planner.as_mut().unwrap().lanes[0].landing = Some(wrong);
        assert_eq!(
            Runtime::new(f.scenario).map(|_| ()),
            Err(RuntimeError::InvalidConfig),
            "{wrong:?}"
        );
    }
}
