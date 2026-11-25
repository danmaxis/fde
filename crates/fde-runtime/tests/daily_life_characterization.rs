//! Explicit long-horizon characterization; not a timing-threshold benchmark.
use std::collections::BTreeMap;

use fde_core::people::Need;
use fde_runtime::{LaboratoryKind, LaboratoryOptions, LaboratorySpace, Runtime, Scenario};
use fde_types::{LocationId, PersonId};

fn available_stocks(runtime: &Runtime) -> BTreeMap<String, BTreeMap<String, i64>> {
    runtime
        .world()
        .economy()
        .accounts
        .iter()
        .map(|(account, state)| {
            (
                account.0.to_string(),
                state
                    .balances
                    .iter()
                    .map(|(resource, balance)| (resource.0.to_string(), balance.available.scaled()))
                    .collect(),
            )
        })
        .collect()
}

#[test]
#[ignore = "explicit 1000-tick daily-life depletion and operating-cost characterization"]
fn daily_life_thousand_tick_characterization() {
    characterize(LaboratoryKind::DailyLife);
}

/// The same run with the organization planner supplying the market from the
/// generator store (Wave 2 slice 6e).
#[test]
#[ignore = "explicit 1000-tick planner-enabled daily-life characterization"]
fn daily_life_planner_thousand_tick_characterization() {
    characterize(LaboratoryKind::DailyLifePlanner);
}

/// The planner run with stepped regional prices and wages (slice 8c).
#[test]
#[ignore = "explicit 1000-tick regional-price daily-life characterization"]
fn daily_life_regional_thousand_tick_characterization() {
    characterize(LaboratoryKind::DailyLifeRegional);
}

fn characterize(kind: LaboratoryKind) {
    let space = LaboratorySpace {
        source: "generated.v1".into(),
        market: Some(LocationId(2)),
        locations: (1..=30)
            .map(|id| {
                (
                    PersonId(id),
                    LocationId(match id {
                        1 | 2 => 1,
                        4 => 3,
                        _ => 2,
                    }),
                )
            })
            .collect(),
    };
    let scenario = Scenario::laboratory_of_kind(
        kind,
        1517,
        LaboratoryOptions { population: 30 },
        Some(space),
    )
    .unwrap();
    let mut runtime = Runtime::new(scenario).unwrap();
    let opening_available_scaled = available_stocks(&runtime);
    let mut minima: BTreeMap<String, u16> = BTreeMap::new();
    let mut blocked = BTreeMap::<String, usize>::new();
    let lane = runtime
        .config()
        .planner
        .as_ref()
        .map(|p| p.lanes[0].clone());
    let mut planner = BTreeMap::<String, usize>::new();
    let mut customer_minimum: Option<(i64, u64)> = None;
    // `(tick, market, multiplier after)` of every price change.
    let mut price_changes = Vec::<(u64, String, u64)>::new();
    for tick in 1..=1000 {
        let result = runtime
            .step()
            .unwrap_or_else(|error| panic!("daily-life stopped at tick {tick}: {error:?}"));
        for person in runtime.world().people().values() {
            for need in Need::ALL {
                let value = person.needs[&need].get();
                minima
                    .entry(format!("{need:?}"))
                    .and_modify(|old| *old = (*old).min(value))
                    .or_insert(value);
            }
        }
        if let Some(lane) = &lane {
            let food = runtime.world().economy().accounts[&lane.customer]
                .balances
                .get(&lane.resource)
                .map_or(0, |b| b.available.scaled());
            if customer_minimum.is_none_or(|(low, _)| food < low) {
                customer_minimum = Some((food, tick));
            }
        }
        for event in result.events {
            if event.kind == "planner_order" {
                *planner
                    .entry(format!(
                        "order:{}",
                        event.inputs["verb"].as_str().unwrap_or("?")
                    ))
                    .or_default() += 1;
            }
            if event.kind == "price_changed" {
                price_changes.push((
                    tick,
                    event.inputs["market"].as_str().unwrap_or("?").to_owned(),
                    event.inputs["multiplier_after"].as_u64().unwrap_or(0),
                ));
            }
            if event.kind == "planner_blocked" {
                *planner
                    .entry(format!(
                        "blocked:{}",
                        event.inputs["blocked"].as_str().unwrap_or("?")
                    ))
                    .or_default() += 1;
            }
            if event.kind.ends_with("_blocked") || event.kind.ends_with("_rejected") {
                *blocked
                    .entry(format!("{}:{:?}", event.kind, event.reason_code))
                    .or_default() += 1;
            }
        }
        if tick % 100 == 0 {
            println!(
                "{}",
                serde_json::json!({
                    "progress_tick": tick,
                    "minimum_needs_so_far": minima,
                    "ledger_entries": runtime.world().economy().ledger.len(),
                })
            );
        }
    }
    assert_eq!(runtime.world().people().len(), 30);
    let mut completed = BTreeMap::<String, usize>::new();
    for receipt in runtime.world().receipts() {
        *completed
            .entry(format!("{:?}", receipt.intent.kind))
            .or_default() += 1;
    }
    println!(
        "{}",
        serde_json::json!({
            "ticks": 1000, "population": 30, "minimum_needs": minima,
            "completed_actions": completed, "blocked_or_rejected": blocked,
            "ledger_entries": runtime.world().economy().ledger.len(),
            "opening_available_scaled_by_account_resource": opening_available_scaled,
            "kind": format!("{kind:?}"),
            "planner_events": planner,
            "price_changes": price_changes,
            "customer_minimum_available_scaled_at": customer_minimum,
            "shipments": runtime.world().economy().shipments.len(),
            "closing_available_scaled_by_account_resource": available_stocks(&runtime),
        })
    );
}
