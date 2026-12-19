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
            hysteresis_periods: 0,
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

fn revise(runtime: &mut Runtime, id: &str, revision: u64, config: PriceConfig) {
    let command = Command::new(id, runtime, CommandPayload::SetPrices { revision, config });
    runtime.enqueue(command).unwrap();
}

fn status(runtime: &Runtime, id: &str) -> CommandStatus {
    runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == id)
        .unwrap()
        .outcome
        .status
}

fn config_of(runtime: &Runtime) -> PriceConfig {
    runtime.config().prices.clone().unwrap()
}

/// A revision applies at once: the market keeps its multiplier when the
/// revised bands still declare it, and is repriced at the revised base.
#[test]
fn a_price_revision_is_audited_and_reprices_at_once() {
    let f = fixture(60);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    runtime.step_n(4).unwrap();
    assert_eq!(journal(&runtime), json!({ID: 150}));
    assert_eq!(runtime.prices_revision(), 0);
    let unrevised: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert!(unrevised["canonical"].get("prices_revision").is_none());

    let mut revised = config_of(&runtime);
    revised.markets[0].base_price = q(2);
    revised.markets[0].base_wage = Some(q(4));
    revised.markets[0].burn_per_period = q(50);
    revise(&mut runtime, "dearer", 1, revised.clone());
    runtime.step().unwrap();
    assert_eq!(status(&runtime, "dearer"), CommandStatus::Applied);
    assert_eq!(runtime.prices_revision(), 1);
    assert_eq!(config_of(&runtime), revised);
    assert_eq!(prices(&runtime), (q(3), q(6)), "the new bases at 150 %");
    assert_eq!(journal(&runtime), json!({ID: 150}));
    let applied = runtime
        .events()
        .iter()
        .find(|event| event.kind == "command_applied" && event.inputs["result"]["revision"] == 1)
        .expect("the revision is an audited event");
    let result = &applied.inputs["result"];
    assert_eq!(
        result["before"]["markets"][0]["base_price"],
        serde_json::to_value(q(1)).unwrap()
    );
    assert_eq!(
        result["after"]["markets"][0]["base_price"],
        serde_json::to_value(q(2)).unwrap()
    );
    assert!(
        applied
            .effects
            .iter()
            .any(|change| change.path == "/runtime/config/prices/markets/0/burn_per_period")
    );

    // Dropping the 150 % band returns the market to its base at once.
    let mut flat = revised.clone();
    flat.markets[0].bands.truncate(1);
    revise(&mut runtime, "flat", 2, flat);
    runtime.step().unwrap();
    assert_eq!(status(&runtime, "flat"), CommandStatus::Applied);
    assert_eq!(prices(&runtime), (q(2), q(4)));
    assert_eq!(journal(&runtime), Value::Null);
    let flattened = runtime
        .events()
        .iter()
        .find(|event| event.kind == "command_applied" && event.inputs["result"]["revision"] == 2)
        .unwrap();
    assert!(
        flattened
            .effects
            .iter()
            .any(|change| change.path == format!("/runtime/prices/{ID}"))
    );

    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(save["canonical"]["prices_revision"], 2);
    let mut restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    runtime.step_n(4).unwrap();
    restored.step_n(4).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
}

#[test]
fn invalid_price_revisions_are_rejected_without_change() {
    let f = fixture(60);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    runtime.step_n(4).unwrap();
    let current = config_of(&runtime);
    let edit = |change: &dyn Fn(&mut PriceConfig)| {
        let mut config = current.clone();
        change(&mut config);
        config
    };
    let cases: Vec<(&str, u64, PriceConfig)> = vec![
        ("skipped revision", 2, current.clone()),
        ("stale revision", 0, current.clone()),
        ("invalid config", 1, edit(&|c| c.period_ticks = 0)),
        (
            "invalid band",
            1,
            edit(&|c| c.markets[0].bands[0].multiplier_percent = 100),
        ),
        (
            "a market cannot be removed",
            1,
            edit(&|c| c.markets.clear()),
        ),
        (
            "a market cannot be renamed",
            1,
            edit(&|c| c.markets[0].id = "other".into()),
        ),
        (
            "the shelf is fixed",
            1,
            edit(&|c| c.markets[0].stock = f.pantry),
        ),
        (
            "the buy action is fixed",
            1,
            edit(&|c| c.markets[0].buy_action = 4),
        ),
        (
            "the wage keeps following",
            1,
            edit(&|c| {
                c.markets[0].work_action = None;
                c.markets[0].base_wage = None;
            }),
        ),
    ];
    for (index, (name, revision, config)) in cases.into_iter().enumerate() {
        let before = runtime.state_hash().unwrap();
        let world = runtime.world().clone();
        let id = format!("bad-{index}");
        revise(&mut runtime, &id, revision, config);
        runtime.step().unwrap();
        assert_eq!(status(&runtime, &id), CommandStatus::Rejected, "{name}");
        assert_eq!(config_of(&runtime), current, "{name}");
        assert_eq!(runtime.prices_revision(), 0, "{name}");
        assert_eq!(
            prices(&runtime),
            (
                Quantity::from_scaled(1_500).unwrap(),
                Quantity::from_scaled(1_500).unwrap()
            )
        );
        assert_eq!(
            runtime.world().rules_revision(),
            world.rules_revision(),
            "{name}"
        );
        assert_ne!(
            runtime.state_hash().unwrap(),
            before,
            "the rejection is audited"
        );
    }
}

#[test]
fn a_run_without_prices_cannot_adopt_them() {
    let mut f = fixture(60);
    let config = f.scenario.config.prices.take().unwrap();
    let mut runtime = Runtime::new(f.scenario).unwrap();
    assert_eq!(runtime.pipeline_version(), 1);
    revise(&mut runtime, "adopt", 1, config);
    runtime.step().unwrap();
    assert_eq!(status(&runtime, "adopt"), CommandStatus::Rejected);
    assert!(runtime.config().prices.is_none());
}

/// Bands below 2 and 4 periods with one period of hysteresis: a price rises
/// as soon as the shelf falls below a band, but falls only once the shelf is
/// a full period above the band in force.
fn sticky(food: i64) -> Fixture {
    let mut f = fixture(food);
    let market = &mut f.scenario.config.prices.as_mut().unwrap().markets[0];
    market.bands = vec![
        Band {
            below_periods: 2,
            multiplier_percent: 250,
        },
        Band {
            below_periods: 4,
            multiplier_percent: 150,
        },
    ];
    market.hysteresis_periods = 1;
    f
}

#[test]
fn a_price_falls_only_past_the_hysteresis_margin() {
    let f = sticky(300);
    let mut runtime = Runtime::new(f.scenario).unwrap();
    let step = |runtime: &mut Runtime, id: &str, from, to, units| {
        move_food(runtime, id, from, to, units);
        runtime.step_n(4).unwrap();
        for record in runtime.input_log() {
            assert_eq!(record.outcome.status, CommandStatus::Applied);
        }
        journal(runtime)
    };
    // 79 on the shelf is below two periods.
    assert_eq!(
        step(&mut runtime, "open", f.shelf, f.pantry, 221),
        json!({ID: 250})
    );
    // 119: above the band (80) but not a full period above it (120).
    assert_eq!(
        step(&mut runtime, "a", f.pantry, f.shelf, 40),
        json!({ID: 250})
    );
    // 120 leaves the 250 % band; below four periods (160) it is 150 %.
    assert_eq!(
        step(&mut runtime, "b", f.pantry, f.shelf, 1),
        json!({ID: 150})
    );
    // 199: above 160 but not a full period above it (200).
    assert_eq!(
        step(&mut runtime, "c", f.pantry, f.shelf, 79),
        json!({ID: 150})
    );
    assert_eq!(step(&mut runtime, "d", f.pantry, f.shelf, 1), Value::Null);
    // Rising is never delayed: 159 is below four periods.
    assert_eq!(
        step(&mut runtime, "e", f.shelf, f.pantry, 41),
        json!({ID: 150})
    );
    assert_eq!(
        step(&mut runtime, "f", f.shelf, f.pantry, 80),
        json!({ID: 250})
    );
    // A recovery may skip a band: 200 is past both margins.
    assert_eq!(step(&mut runtime, "g", f.pantry, f.shelf, 121), Value::Null);
    let seen: Vec<_> = of_kind(&runtime, "price_changed")
        .iter()
        .map(|e| {
            (
                e.tick.get(),
                e.inputs["multiplier_after"].as_u64().unwrap(),
                e.inputs["hysteresis_periods"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        vec![
            (4, 250, 1),
            (12, 150, 1),
            (20, 100, 1),
            (24, 150, 1),
            (28, 250, 1),
            (32, 100, 1)
        ]
    );
}

#[test]
fn hysteresis_is_validated_and_absent_while_zero() {
    let plain = fixture(100);
    let json = serde_json::to_value(&plain.scenario.config.prices).unwrap();
    assert!(json["markets"][0].get("hysteresis_periods").is_none());
    let event_free = {
        let mut runtime = Runtime::new(fixture(79).scenario).unwrap();
        runtime.step_n(4).unwrap();
        of_kind(&runtime, "price_changed")[0].inputs.clone()
    };
    assert!(event_free.get("hysteresis_periods").is_none());
    for (name, margin) in [("reaches the next band", 2), ("past the ceiling", 65)] {
        let mut f = sticky(100);
        f.scenario.config.prices.as_mut().unwrap().markets[0].hysteresis_periods = margin;
        assert!(
            matches!(Runtime::new(f.scenario), Err(RuntimeError::InvalidConfig)),
            "{name}"
        );
    }
    // A revision may change the margin.
    let mut runtime = Runtime::new(sticky(100).scenario).unwrap();
    let mut revised = config_of(&runtime);
    revised.markets[0].hysteresis_periods = 0;
    revise(&mut runtime, "no-margin", 1, revised);
    runtime.step().unwrap();
    assert_eq!(status(&runtime, "no-margin"), CommandStatus::Applied);
}
