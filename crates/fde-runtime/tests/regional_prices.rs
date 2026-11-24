//! Stage 2 slice 8b: the runtime-owned price phase. Each declared market's
//! price moves between stepped scarcity bands computed from its on-shelf
//! cover; the wage follows the same multiplier. Every change is one audited
//! core repricing, and no credit is created.
use serde_json::{Value, json};

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, OpeningAccount, OpeningStock, StockLocation},
    institutions::{GovernancePolicy, Institutions, Organization},
    resources::{Catalogue, ResourceDefinition},
    world::World,
};
use fde_runtime::{
    Band, CausalEvent, Command, CommandPayload, CommandStatus, LaboratoryOptions, Market,
    PriceConfig, Runtime, RuntimeError, Scenario,
};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};

const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const MARKET: OrganizationId = OrganizationId(3);
const BUY: u64 = 2;
const WORK: u64 = 3;
const ID: &str = "market";

fn q(units: i64) -> Quantity {
    Quantity::from_scaled(units * 1_000).unwrap()
}

struct Fixture {
    scenario: Scenario,
    shelf: AccountId,
    pantry: AccountId,
}

/// A market shelf with `food` units and a second market account at the same
/// site to move stock to and from. Burn is 40 per four-tick period.
fn fixture(food: i64) -> Fixture {
    let lab = Scenario::laboratory_with_options(5, LaboratoryOptions { population: 2 }).unwrap();
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FOOD, "food")] {
        let mut definition = ResourceDefinition::stock(id, name, name, name);
        definition.transferable = true;
        catalogue.insert(definition).unwrap();
    }
    let open = |food: i64| OpeningAccount {
        owner: AccountOwner::Organization(MARKET),
        location: Some(StockLocation(2)),
        stock: [(CREDITS, 500), (FOOD, food)]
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
        .with_opening_accounts(vec![open(food), open(0)])
        .unwrap();
    let institutions = Institutions::new([Organization::new(
        MARKET,
        "Market",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap()])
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
    config.prices = Some(PriceConfig {
        version: 1,
        period_ticks: 4,
        markets: vec![Market {
            id: ID.into(),
            stock: accounts[0],
            resource: FOOD,
            burn_per_period: q(40),
            buy_action: BUY,
            base_price: q(1),
            work_action: Some(WORK),
            base_wage: Some(q(1)),
            bands: vec![
                Band {
                    below_periods: 1,
                    multiplier_percent: 250,
                },
                Band {
                    below_periods: 2,
                    multiplier_percent: 150,
                },
            ],
        }],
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
        shelf: accounts[0],
        pantry: accounts[1],
    }
}

fn move_food(runtime: &mut Runtime, id: &str, from: AccountId, to: AccountId, units: i64) {
    let command = Command::new(
        id,
        runtime,
        CommandPayload::Transfer {
            from,
            to,
            resource: FOOD,
            amount: q(units),
        },
    );
    runtime.enqueue(command).unwrap();
}

fn of_kind<'a>(runtime: &'a Runtime, kind: &str) -> Vec<&'a CausalEvent> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == kind)
        .collect()
}

/// `(buy cost, work payout)` of the live templates.
fn prices(runtime: &Runtime) -> (Quantity, Quantity) {
    let templates = &runtime.world().action_config().templates;
    let of = |id: u64| templates.iter().find(|t| t.action_id == id).unwrap();
    (of(BUY).costs[0].amount, of(WORK).payouts[0].amount)
}

fn journal(runtime: &Runtime) -> Value {
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    save["canonical"]
        .get("prices")
        .cloned()
        .unwrap_or(Value::Null)
}

fn total(world: &World, resource: ResourceId) -> i64 {
    world
        .economy()
        .accounts
        .values()
        .filter_map(|account| account.balances.get(&resource))
        .flat_map(|b| [b.available, b.reserved, b.in_transit, b.inaccessible])
        .map(|quantity| quantity.scaled())
        .sum()
}

#[test]
fn a_covered_market_keeps_its_base_price_and_its_bytes() {
    let f = fixture(100);
    let mut runtime = Runtime::new(f.scenario).unwrap();
    assert_eq!(runtime.pipeline_version(), 2, "prices select pipeline v2");
    let revision = runtime.world().rules_revision();
    runtime.step_n(8).unwrap();
    assert_eq!(prices(&runtime), (q(1), q(1)));
    assert_eq!(runtime.world().rules_revision(), revision);
    assert!(of_kind(&runtime, "price_changed").is_empty());
    assert_eq!(
        journal(&runtime),
        Value::Null,
        "no entry while at the base price"
    );
}

#[test]
fn the_price_and_the_wage_step_with_the_shelf_cover() {
    let f = fixture(100);
    let credits = total(&f.scenario.world, CREDITS);
    let mut runtime = Runtime::new(f.scenario).unwrap();
    // 80 on the shelf is exactly two periods of cover: not below the band.
    move_food(&mut runtime, "sell-1", f.shelf, f.pantry, 20);
    runtime.step_n(4).unwrap();
    assert_eq!(prices(&runtime), (q(1), q(1)), "the threshold is strict");
    // 79 is below two periods: 150 %, rounded up to the scaled unit.
    move_food(&mut runtime, "sell-2", f.shelf, f.pantry, 1);
    runtime.step_n(3).unwrap();
    assert_eq!(prices(&runtime), (q(1), q(1)), "only on the cadence");
    runtime.step().unwrap();
    let dear = Quantity::from_scaled(1_500).unwrap();
    assert_eq!(prices(&runtime), (dear, dear));
    assert_eq!(journal(&runtime), json!({ID: 150}));
    // 39 is below one period: 250 %.
    move_food(&mut runtime, "sell-3", f.shelf, f.pantry, 40);
    runtime.step_n(4).unwrap();
    let scarce = Quantity::from_scaled(2_500).unwrap();
    assert_eq!(prices(&runtime), (scarce, scarce));
    assert_eq!(journal(&runtime), json!({ID: 250}));
    // Restocked: back to the base price and no journal entry.
    move_food(&mut runtime, "restock", f.pantry, f.shelf, 61);
    runtime.step_n(4).unwrap();
    assert_eq!(prices(&runtime), (q(1), q(1)));
    assert_eq!(journal(&runtime), Value::Null);

    let changes = of_kind(&runtime, "price_changed");
    let seen: Vec<_> = changes
        .iter()
        .map(|e| {
            (
                e.tick.get(),
                e.inputs["multiplier_before"].as_u64().unwrap(),
                e.inputs["multiplier_after"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(seen, vec![(8, 100, 150), (12, 150, 250), (16, 250, 100)]);
    let first = &changes[0].inputs;
    assert_eq!(first["market"], ID);
    assert_eq!(first["available"], serde_json::to_value(q(79)).unwrap());
    assert_eq!(first["below_periods"], 2);
    assert_eq!(first["price_after"], serde_json::to_value(dear).unwrap());
    assert_eq!(first["wage_after"], serde_json::to_value(dear).unwrap());
    assert_eq!(changes[2].inputs["below_periods"], Value::Null);
    assert_eq!(
        total(runtime.world(), CREDITS),
        credits,
        "a price change creates no credit"
    );
    for id in ["sell-1", "sell-2", "sell-3", "restock"] {
        let record = runtime
            .input_log()
            .iter()
            .find(|record| record.command.command_id == id)
            .unwrap();
        assert_eq!(record.outcome.status, CommandStatus::Applied);
    }
}

#[test]
fn the_price_journal_saves_and_replays() {
    let f = fixture(60);
    let mut runtime = Runtime::new(f.scenario).unwrap();
    runtime.step_n(5).unwrap();
    assert_eq!(journal(&runtime), json!({ID: 150}));
    let mut restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
    move_food(&mut runtime, "sell", f.shelf, f.pantry, 30);
    move_food(&mut restored, "sell", f.shelf, f.pantry, 30);
    runtime.step_n(4).unwrap();
    restored.step_n(4).unwrap();
    assert_eq!(journal(&restored), json!({ID: 250}));
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
}

#[test]
fn a_market_without_a_wage_reprices_only_the_purchase() {
    let mut f = fixture(10);
    {
        let market = &mut f.scenario.config.prices.as_mut().unwrap().markets[0];
        market.work_action = None;
        market.base_wage = None;
    }
    let mut runtime = Runtime::new(f.scenario).unwrap();
    runtime.step_n(4).unwrap();
    assert_eq!(
        prices(&runtime),
        (Quantity::from_scaled(2_500).unwrap(), q(1))
    );
    assert_eq!(
        of_kind(&runtime, "price_changed")[0].inputs["wage_after"],
        Value::Null
    );
}

#[test]
fn invalid_price_configs_are_refused() {
    let refused = |edit: &dyn Fn(&mut PriceConfig)| {
        let mut f = fixture(100);
        edit(f.scenario.config.prices.as_mut().unwrap());
        matches!(Runtime::new(f.scenario), Err(RuntimeError::InvalidConfig))
    };
    assert!(!refused(&|_| {}), "the fixture itself is valid");
    type Edit = Box<dyn Fn(&mut PriceConfig)>;
    let cases: Vec<(&str, Edit)> = vec![
        ("version", Box::new(|p| p.version = 2)),
        ("zero period", Box::new(|p| p.period_ticks = 0)),
        ("long period", Box::new(|p| p.period_ticks = 65)),
        ("no markets", Box::new(|p| p.markets.clear())),
        (
            "duplicate market",
            Box::new(|p| p.markets.push(p.markets[0].clone())),
        ),
        ("bad id", Box::new(|p| p.markets[0].id = "Market".into())),
        (
            "unknown account",
            Box::new(|p| p.markets[0].stock = AccountId(999)),
        ),
        (
            "unknown resource",
            Box::new(|p| p.markets[0].resource = ResourceId(99)),
        ),
        (
            "zero burn",
            Box::new(|p| p.markets[0].burn_per_period = Quantity::ZERO),
        ),
        (
            "unknown buy action",
            Box::new(|p| p.markets[0].buy_action = 99),
        ),
        (
            "base price differs from the template",
            Box::new(|p| p.markets[0].base_price = q(2)),
        ),
        (
            "wage without action",
            Box::new(|p| p.markets[0].work_action = None),
        ),
        (
            "action without wage",
            Box::new(|p| p.markets[0].base_wage = None),
        ),
        (
            "base wage differs from the template",
            Box::new(|p| p.markets[0].base_wage = Some(q(2))),
        ),
        (
            "work action has no payout",
            Box::new(|p| p.markets[0].work_action = Some(4)),
        ),
        (
            "one action named twice",
            Box::new(|p| p.markets[0].work_action = Some(BUY)),
        ),
        ("no bands", Box::new(|p| p.markets[0].bands.clear())),
        (
            "band cover not rising",
            Box::new(|p| p.markets[0].bands[1].below_periods = 1),
        ),
        (
            "multiplier not falling",
            Box::new(|p| p.markets[0].bands[1].multiplier_percent = 250),
        ),
        (
            "multiplier at base",
            Box::new(|p| p.markets[0].bands[1].multiplier_percent = 100),
        ),
        (
            "multiplier too high",
            Box::new(|p| p.markets[0].bands[0].multiplier_percent = 1_001),
        ),
        (
            "zero cover band",
            Box::new(|p| p.markets[0].bands[0].below_periods = 0),
        ),
        (
            "cover band too long",
            Box::new(|p| p.markets[0].bands[1].below_periods = 65),
        ),
    ];
    for (name, edit) in cases {
        assert!(refused(&*edit), "{name}");
    }
}

#[test]
fn the_budget_names_the_price_phase() {
    let f = fixture(100);
    let budget = fde_runtime::estimate_tick_budget(&f.scenario.world, &f.scenario.config).unwrap();
    let names: Vec<_> = budget.phases.iter().map(|p| p.phase).collect();
    assert_eq!(
        &names[..4],
        ["commands", "scheduled_work", "prices", "needs"]
    );
    assert_eq!(budget.phases[2].events, 1, "at most one event per market");
}
