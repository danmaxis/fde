//! Stage 2 Wave 2 slice 6e: the planner-enabled daily-life variant (user
//! decision 5). It appends one market-owned escrow at the generator site and
//! declares one essentials lane from the stranded generator store to the
//! market, funded from the store's surplus above its reserve. Plain daily
//! life is untouched.
use fde_core::economy::{AccountId, AccountOwner, StockLocation};
use fde_runtime::{
    CausalEvent, Command, CommandPayload, CommandStatus, LaboratoryKind, LaboratoryOptions,
    LaneTier, Runtime, Scenario,
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId};
use serde_json::Value;

const FOOD: ResourceId = ResourceId(2);
const MARKET_ORG: OrganizationId = OrganizationId(2);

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

fn of_kind<'a>(runtime: &'a Runtime, kind: &str) -> Vec<&'a CausalEvent> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == kind)
        .collect()
}

fn food(runtime: &Runtime, account: AccountId) -> Quantity {
    runtime.world().economy().accounts[&account]
        .balances
        .get(&FOOD)
        .map_or(Quantity::ZERO, |b| b.available)
}

/// Account ids 1..=96 keep their daily-life meaning; only 97 is new.
#[test]
fn the_variant_appends_one_escrow_and_keeps_every_daily_life_id() {
    let plain = scenario(LaboratoryKind::DailyLife, 30);
    let planned = scenario(LaboratoryKind::DailyLifePlanner, 30);
    let accounts = &planned.world.economy().accounts;
    assert_eq!(accounts.len(), plain.world.economy().accounts.len() + 1);
    for (id, account) in &plain.world.economy().accounts {
        assert_eq!(accounts.get(id), Some(account), "account {id:?}");
    }
    let escrow = &accounts[&AccountId(97)];
    assert_eq!(escrow.owner, AccountOwner::Organization(MARKET_ORG));
    assert_eq!(escrow.location, Some(StockLocation(1)));
    assert!(
        escrow
            .balances
            .values()
            .all(|b| b.available == Quantity::ZERO)
    );
    assert_eq!(planned.accounts.last(), Some(&AccountId(97)));

    let planner = planned.config.planner.as_ref().expect("a planner");
    assert_eq!(planner.lanes.len(), 1);
    let lane = &planner.lanes[0];
    assert_eq!(lane.id, "food-generator-market");
    assert_eq!(
        (lane.customer, lane.provider, lane.escrow),
        (AccountId(2), AccountId(95), AccountId(97))
    );
    assert_eq!(lane.tier, LaneTier::Essentials);
    assert_eq!(lane.resource, FOOD);
    assert_eq!(lane.burn_per_period, Quantity::from_scaled(12_000).unwrap());
    assert!(lane.price_per_unit.is_some());
    let funding = lane.funding.as_ref().expect("store funding");
    assert_eq!(funding.account, AccountId(95));
    assert!(funding.reserve > Quantity::ZERO);
    assert_eq!(planner.opening_lanes.len(), 1);
    assert_eq!(planner.opening_lanes[0].lane_id, lane.id);

    let runtime = Runtime::new(planned).unwrap();
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(save["canonical"]["pipeline_version"], 2);
    let observed = &save["canonical"]["planner"]["lanes"]["food-generator-market"];
    assert_eq!(observed["observed_at"], 0);
    assert_eq!(
        observed["input_id"],
        "scenario.daily_life.lane:food-generator-market"
    );
}

/// Plain daily life declares no planner and stays pipeline v1.
#[test]
fn plain_daily_life_declares_no_planner() {
    let plain = scenario(LaboratoryKind::DailyLife, 30);
    assert!(plain.config.planner.is_none());
    let json: Value = serde_json::to_value(&plain).unwrap();
    assert!(json["config"].get("planner").is_none());
    let runtime = Runtime::new(plain).unwrap();
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(save["canonical"]["pipeline_version"], 1);
    assert!(save["canonical"].get("planner").is_none());
}

/// When the market runs low, the store's stranded food is ordered, funded
/// from the store, dispatched and delivered, and the run replays.
#[test]
fn a_low_market_is_supplied_from_the_generator_store() {
    let planned = scenario(LaboratoryKind::DailyLifePlanner, 8);
    let lane = planned.config.planner.as_ref().unwrap().lanes[0].clone();
    let steward = *planned
        .accounts
        .iter()
        .find(|id| planned.world.economy().accounts[id].owner == AccountOwner::Person(PersonId(3)))
        .unwrap();
    let mut runtime = Runtime::new(planned).unwrap();
    let keep = Quantity::from_scaled(5_000).unwrap();
    let held = food(&runtime, lane.customer);
    let command = Command::new(
        "stock-moved",
        &runtime,
        CommandPayload::Transfer {
            from: lane.customer,
            to: steward,
            resource: FOOD,
            amount: held.checked_sub(keep).unwrap(),
        },
    );
    runtime.enqueue(command).unwrap();
    runtime.step_n(9).unwrap();
    let record = runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == "stock-moved")
        .unwrap();
    assert_eq!(record.outcome.status, CommandStatus::Applied);
    let orders = of_kind(&runtime, "planner_order");
    let verbs: Vec<_> = orders
        .iter()
        .map(|e| (e.tick.get(), e.inputs["verb"].as_str().unwrap()))
        .collect();
    assert_eq!(verbs, vec![(4, "create"), (8, "dispatch")]);
    let created = &orders[0].inputs;
    assert_eq!(created["category"], "essentials");
    assert_eq!(
        created["funded"], created["price"],
        "the store funds the escrow"
    );
    let contract = runtime.world().economy().contracts.values().next().unwrap();
    assert_eq!(
        (
            contract.customer,
            contract.provider,
            contract.payment_account
        ),
        (lane.customer, lane.provider, Some(lane.escrow))
    );
    let arrived = of_kind(&runtime, "contract_shipment_arrived");
    assert_eq!(arrived.len(), 1);
    assert!(arrived[0].caused_by.contains(&orders[1].id));
    let shipment = runtime.world().economy().shipments.values().next().unwrap();
    assert_eq!((shipment.from, shipment.to), (lane.provider, lane.customer));
    assert_eq!(shipment.quantity, contract.quantity_per_period);

    let mut restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
    restored.step_n(4).unwrap();
    runtime.step_n(4).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
}

/// A reseed keeps the variant; a population change regenerates its lane for
/// the new account ids.
#[test]
fn resets_keep_the_planner_variant() {
    let mut runtime = Runtime::new(scenario(LaboratoryKind::DailyLifePlanner, 8)).unwrap();
    runtime.reset(99).unwrap();
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(save["canonical"]["pipeline_version"], 2);
    runtime.reset_laboratory(99, 12).unwrap();
    // The resized epoch keeps the original space; a fresh fixture with the
    // same space has the same account ids and so the same lane.
    let fresh = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifePlanner,
        99,
        LaboratoryOptions {
            population: 12,
            household_size: 0,
        },
        runtime.scenario().laboratory_space.clone(),
    )
    .unwrap();
    assert_eq!(
        runtime.scenario().laboratory_kind,
        LaboratoryKind::DailyLifePlanner
    );
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        save["canonical"]["config"]["planner"],
        serde_json::to_value(fresh.config.planner.as_ref().unwrap()).unwrap()
    );
    assert_eq!(save["canonical"]["pipeline_version"], 2);
}
