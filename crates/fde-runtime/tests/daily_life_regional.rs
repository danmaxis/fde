//! Stage 2 slice 8c: the regional daily-life kind. It is the planner variant
//! plus a price configuration with one market per inhabited site, each with
//! its own buy and work action templates. The other kinds are untouched.
use fde_core::economy::AccountId;
use fde_runtime::{LaboratoryKind, LaboratoryOptions, Runtime, Scenario};
use fde_types::{PersonId, Quantity, ResourceId};
use serde_json::Value;

const FOOD: ResourceId = ResourceId(2);

fn scenario(kind: LaboratoryKind, population: usize) -> Scenario {
    Scenario::laboratory_of_kind(
        kind,
        1517,
        LaboratoryOptions {
            population,
            household_size: 0,
        },
        None,
    )
    .unwrap()
}

fn q(scaled: i64) -> Quantity {
    Quantity::from_scaled(scaled).unwrap()
}

/// `(buy cost, work payout)` amounts of one template pair.
fn pair(scenario: &Scenario, buy: u64, work: u64) -> (Quantity, Quantity) {
    let templates = &scenario.world.action_config().templates;
    let of = |id: u64| templates.iter().find(|t| t.action_id == id).unwrap();
    (of(buy).costs[0].amount, of(work).payouts[0].amount)
}

fn bound(scenario: &Scenario, person: u64) -> Vec<u64> {
    scenario
        .world
        .action_bindings()
        .iter()
        .filter(|binding| binding.actor == PersonId(person))
        .map(|binding| binding.action_id)
        .collect()
}

#[test]
fn the_regional_kind_declares_one_market_per_site() {
    let planned = scenario(LaboratoryKind::DailyLifePlanner, 30);
    let regional = scenario(LaboratoryKind::DailyLifeRegional, 30);
    // The planner variant's accounts plus one market-owned escrow at the court.
    let accounts = &regional.world.economy().accounts;
    assert_eq!(accounts.len(), planned.world.economy().accounts.len() + 1);
    for (id, account) in &planned.world.economy().accounts {
        assert_eq!(accounts.get(id), Some(account), "{id:?}");
    }
    let court_escrow = &accounts[&AccountId(98)];
    assert_eq!(
        (court_escrow.owner, court_escrow.location),
        (
            accounts[&AccountId(97)].owner,
            accounts[&AccountId(96)].location
        )
    );
    assert_ne!(court_escrow.location, accounts[&AccountId(97)].location);

    // Two supply lanes into the market, each funded by its own site store
    // above 16 periods of payroll at 0.5 credit per resident and period.
    let planner = regional.config.planner.as_ref().unwrap();
    let baseline = &planned.config.planner.as_ref().unwrap().lanes[0];
    let lanes: Vec<_> = planner
        .lanes
        .iter()
        .map(|lane| {
            let funding = lane.funding.as_ref().unwrap();
            (
                lane.id.as_str(),
                lane.customer,
                lane.provider,
                lane.escrow,
                funding.account,
                funding.reserve,
            )
        })
        .collect();
    assert_eq!(
        lanes,
        vec![
            (
                "food-court-market",
                AccountId(2),
                AccountId(96),
                AccountId(98),
                AccountId(96),
                q(8_000)
            ),
            (
                "food-generator-market",
                AccountId(2),
                AccountId(95),
                AccountId(97),
                AccountId(95),
                q(16_000)
            ),
        ]
    );
    for lane in &planner.lanes {
        assert_eq!(
            (
                lane.quantity_per_period,
                lane.price_per_period,
                lane.burn_per_period,
                lane.price_per_unit,
                lane.tier
            ),
            (
                baseline.quantity_per_period,
                baseline.price_per_period,
                baseline.burn_per_period,
                baseline.price_per_unit,
                baseline.tier
            )
        );
    }
    let opened: Vec<_> = planner
        .opening_lanes
        .iter()
        .map(|lane| lane.lane_id.as_str())
        .collect();
    assert_eq!(
        opened,
        [
            "credits-market-court",
            "credits-market-generator",
            "food-court-market",
            "food-generator-market"
        ]
    );
    // Slice 9: each store is replenished from the market's own account,
    // which keeps 16 periods of the market site's payroll (27 residents).
    let remittances: Vec<_> = planner
        .lanes
        .iter()
        .map(|lane| {
            let remittance = lane.remittance.as_ref().unwrap();
            (
                remittance.lane_id.as_str(),
                remittance.source,
                remittance.keep,
            )
        })
        .collect();
    assert_eq!(
        remittances,
        vec![
            ("credits-market-court", AccountId(2), q(216_000)),
            ("credits-market-generator", AccountId(2), q(216_000)),
        ]
    );
    assert!(baseline.remittance.is_none());
    assert_eq!(baseline.funding.as_ref().unwrap().reserve, q(500_000));

    let prices = regional.config.prices.as_ref().expect("a price config");
    assert_eq!((prices.version, prices.period_ticks), (1, 4));
    let declared: Vec<_> = prices
        .markets
        .iter()
        .map(|m| {
            (
                m.id.as_str(),
                m.stock,
                m.buy_action,
                m.work_action,
                m.burn_per_period,
            )
        })
        .collect();
    // Daily life homes persons 1 and 2 at the generator, 4 at the court and
    // the other 27 at the market; burn is 0.4 food per resident and period.
    assert_eq!(
        declared,
        vec![
            ("court", AccountId(96), 11, Some(12), q(400)),
            ("generator", AccountId(95), 9, Some(10), q(800)),
            ("market", AccountId(2), 2, Some(3), q(10_800)),
        ]
    );
    for market in &prices.markets {
        assert_eq!(market.resource, FOOD);
        assert_eq!(
            (market.base_price, market.base_wage),
            (q(1_000), Some(q(1_000)))
        );
        // Six bands, and one period of hysteresis before a price falls.
        let bands: Vec<_> = market
            .bands
            .iter()
            .map(|band| (band.below_periods, band.multiplier_percent))
            .collect();
        assert_eq!(
            bands,
            vec![
                (2, 300),
                (4, 250),
                (8, 200),
                (16, 175),
                (32, 150),
                (48, 125)
            ]
        );
        assert_eq!(market.hysteresis_periods, 1);
    }
    for (buy, work) in [(2, 3), (9, 10), (11, 12)] {
        assert_eq!(pair(&regional, buy, work), (q(1_000), q(1_000)));
    }
    // Each person is bound to the pair of their home site only.
    assert_eq!(bound(&regional, 1), vec![1, 4, 5, 6, 7, 8, 9, 10]);
    assert_eq!(bound(&regional, 3), vec![1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(bound(&regional, 4), vec![1, 4, 5, 6, 7, 8, 11, 12]);
    let buy_at = |person: u64, action: u64| {
        regional
            .world
            .action_bindings()
            .iter()
            .find(|b| b.actor == PersonId(person) && b.action_id == action)
            .unwrap()
            .cost_destinations
            .clone()
    };
    assert_eq!(buy_at(1, 9), vec![Some(AccountId(95))]);
    assert_eq!(buy_at(4, 11), vec![Some(AccountId(96))]);
}

#[test]
fn the_other_daily_life_kinds_declare_no_prices() {
    for kind in [LaboratoryKind::DailyLife, LaboratoryKind::DailyLifePlanner] {
        let scenario = scenario(kind, 30);
        assert!(scenario.config.prices.is_none());
        assert!(
            scenario
                .world
                .action_config()
                .templates
                .iter()
                .all(|t| t.action_id <= 8)
        );
        assert_eq!(bound(&scenario, 1), vec![1, 2, 3, 4, 5, 6, 7, 8]);
        let json: Value = serde_json::to_value(&scenario).unwrap();
        assert!(json["config"].get("prices").is_none());
    }
}

#[test]
fn the_regional_kind_runs_replays_and_resets() {
    let mut runtime = Runtime::new(scenario(LaboratoryKind::DailyLifeRegional, 8)).unwrap();
    assert_eq!(runtime.pipeline_version(), 2);
    runtime.step_n(40).unwrap();
    // People at the generator site act through their own site's pair.
    let acted: std::collections::BTreeSet<u64> = runtime
        .world()
        .receipts()
        .iter()
        .filter(|receipt| receipt.intent.actor == PersonId(1))
        .map(|receipt| receipt.intent.action_id)
        .collect();
    assert!(
        acted.contains(&10),
        "person 1 works at the generator: {acted:?}"
    );
    assert!(!acted.contains(&2) && !acted.contains(&3));
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(save["scenario"]["laboratory_kind"], "daily_life_regional");
    let mut restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    runtime.step_n(8).unwrap();
    restored.step_n(8).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );

    // A resize rebuilds the markets for the new population.
    runtime
        .reset_laboratory_kind(LaboratoryKind::DailyLifeRegional, 1517, 30, None)
        .unwrap();
    let market = |runtime: &Runtime| {
        let prices = runtime.config().prices.clone().unwrap();
        prices
            .markets
            .into_iter()
            .find(|m| m.id == "market")
            .unwrap()
    };
    assert_eq!(market(&runtime).burn_per_period, q(10_800));
    runtime.reset(1518).unwrap();
    assert_eq!(market(&runtime).burn_per_period, q(10_800));
    assert_eq!(market(&runtime).stock, AccountId(2));
    // The farm is rebuilt for the new population too.
    let farm = runtime.config().production[0].clone();
    assert_eq!((farm.id.as_str(), farm.quantity), ("farm", q(9_000)));
}

/// Slice 8f: the regional kind grows food at the court store, 0.3 food per
/// person every four ticks, as receipted production runs.
#[test]
fn the_regional_kind_grows_food_at_the_court_store() {
    let regional = scenario(LaboratoryKind::DailyLifeRegional, 30);
    let farm = regional
        .config
        .production
        .iter()
        .find(|schedule| schedule.id == "farm")
        .expect("a farm schedule");
    assert_eq!(
        (
            farm.account,
            farm.quantity,
            farm.labor,
            farm.first_tick,
            farm.every
        ),
        (AccountId(96), q(9_000), q(9_000), 4, 4)
    );
    assert_eq!(
        farm.by,
        regional.world.economy().accounts[&AccountId(96)].owner
    );
    let recipe = &regional.world.economy().recipes[&farm.recipe];
    assert_eq!(
        (recipe.source.as_str(), recipe.output, recipe.inputs.len()),
        ("lab_farm", FOOD, 0)
    );
    for kind in [LaboratoryKind::DailyLife, LaboratoryKind::DailyLifePlanner] {
        let other = scenario(kind, 30);
        assert!(other.config.production.iter().all(|s| s.id != "farm"));
        assert_eq!(
            other.world.economy().recipes.len() + 1,
            regional.world.economy().recipes.len()
        );
    }

    let mut runtime = Runtime::new(scenario(LaboratoryKind::DailyLifeRegional, 8)).unwrap();
    runtime.step_n(13).unwrap();
    let runs: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| {
            event.kind == "production_completed" && event.message == "Scheduled production farm"
        })
        .map(|event| event.tick.get())
        .collect();
    assert_eq!(runs, vec![4, 8, 12]);
}
