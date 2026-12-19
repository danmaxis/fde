//! What a controlled organization buys and whom it hires (A14, step 7.2):
//! its controller's people are asked first, and its controller's offer is
//! taken before another's.
mod doers;

use std::collections::BTreeSet;

use fde_core::{
    economy::{AccountOwner, StockLocation},
    world::AffiliateInput,
};
use fde_runtime::{
    Allegiance, Controlled, Favours, LaboratoryKind, LaboratoryOptions, Runtime, RuntimeError,
    Scenario,
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId};
use serde_json::{Value, json};

const MARKET: OrganizationId = OrganizationId(2);
const RING: OrganizationId = OrganizationId(5);
/// They exercise the market's offices.
const HOLDERS: [PersonId; 2] = [PersonId(3), PersonId(5)];
const FOOD: ResourceId = ResourceId(2);
const TICKS: u32 = 48;

const HIRES: Favours = Favours {
    hires: true,
    contracts: false,
};
const CONTRACTS: Favours = Favours {
    hires: false,
    contracts: true,
};

/// The world of the factions with nothing going on but what the market does
/// for whom its office holders serve: the ring, or `honest`, nobody.
fn opening(favours: Option<Favours>, honest: bool) -> Scenario {
    let mut scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeFactions,
        9,
        LaboratoryOptions {
            population: 27,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    // Changed by hand, it is no longer the laboratory its seed makes.
    scenario.laboratory = false;
    scenario.laboratory_kind = LaboratoryKind::Standard;
    scenario.laboratory_space = None;
    if !honest {
        for holder in HOLDERS {
            let world = &mut scenario.world;
            world.shift_loyalty(holder, None, -80).unwrap();
            world
                .affiliate(AffiliateInput {
                    subject: holder,
                    organization: RING,
                    secret: true,
                    loyalty: 80,
                })
                .unwrap();
        }
    }
    let regime = scenario.config.regime.as_mut().unwrap();
    regime.offences = None;
    regime.investigators.clear();
    regime.allegiance = Some(Allegiance {
        suspicion: 1,
        controlled: Some(Controlled {
            favours,
            ..Controlled::default()
        }),
        ..Allegiance::default()
    });
    scenario
}

fn run(scenario: Scenario) -> Runtime {
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(TICKS).unwrap();
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    assert_eq!(doers::unaccounted(&runtime), Vec::<String>::new());
    runtime
}

fn favoured(runtime: &Runtime, what: &str) -> Vec<Value> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_allegiance")
        .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
        .filter(|row| row["act"] == "favoured" && row["what"] == what)
        .collect()
}

fn is_the_rings(runtime: &Runtime, person: PersonId) -> bool {
    runtime.world().people()[&person].relations.membership == Some(RING)
        || runtime.world().affiliation(person, RING).is_some()
}

/// What people of the ring and of nobody's were paid at once for work.
fn paid_to_the_ring(runtime: &Runtime) -> usize {
    runtime
        .world()
        .receipts()
        .iter()
        .filter(|receipt| !receipt.intent.payouts.is_empty() && receipt.deferred.is_empty())
        .filter(|receipt| is_the_rings(runtime, receipt.intent.actor))
        .count()
}

#[test]
fn the_controllers_people_are_hired_before_others() {
    let plain = run(opening(None, false));
    assert!(favoured(&plain, "hire").is_empty());
    let runtime = run(opening(Some(HIRES), false));
    let rows = favoured(&runtime, "hire");
    assert!(!rows.is_empty());
    for row in &rows {
        assert_eq!(row["organization"], json!(MARKET));
        assert_eq!(row["for"], json!(RING));
        let people = |field: &str| -> BTreeSet<PersonId> {
            serde_json::from_value(row[field].clone()).unwrap()
        };
        assert!(HOLDERS.contains(&serde_json::from_value(row["by"].clone()).unwrap()));
        let (hired, passed) = (people("people"), people("passed_over"));
        assert!(!hired.is_empty() && !passed.is_empty());
        assert!(hired.iter().all(|person| is_the_rings(&runtime, *person)));
        assert!(passed.iter().all(|person| !is_the_rings(&runtime, *person)));
    }
    assert!(paid_to_the_ring(&runtime) > paid_to_the_ring(&plain));
    // It shows to those who work beside whoever did it.
    let seen = |runtime: &Runtime| {
        let by: PersonId = serde_json::from_value(rows[0]["by"].clone()).unwrap();
        (1..=24)
            .map(PersonId)
            .filter(|observer| *observer != by)
            .map(|observer| runtime.world().seen_loyalty(observer, by))
            .min()
            .unwrap()
    };
    assert_eq!(seen(&plain), 100);
    assert!(seen(&runtime) < 100);
}

/// simul-tick S2: under `shuffled` the controller's people are still asked
/// before the rest, whatever the tick's drawn order, and who was passed over
/// is told by the same drawn order without the favour.
#[test]
fn under_shuffled_the_controllers_people_are_still_hired_before_others() {
    let shuffled = |favours| {
        let mut scenario = opening(favours, false);
        scenario.config.pipeline = fde_runtime::Pipeline::Shuffled;
        run(scenario)
    };
    let plain = shuffled(None);
    assert!(favoured(&plain, "hire").is_empty());
    let runtime = shuffled(Some(HIRES));
    let rows = favoured(&runtime, "hire");
    assert!(!rows.is_empty());
    for row in &rows {
        assert_eq!(row["organization"], json!(MARKET));
        assert_eq!(row["for"], json!(RING));
        let people = |field: &str| -> BTreeSet<PersonId> {
            serde_json::from_value(row[field].clone()).unwrap()
        };
        let (hired, passed) = (people("people"), people("passed_over"));
        assert!(!hired.is_empty() && !passed.is_empty());
        assert!(hired.iter().all(|person| is_the_rings(&runtime, *person)));
        assert!(passed.iter().all(|person| !is_the_rings(&runtime, *person)));
    }
    assert!(paid_to_the_ring(&runtime) > paid_to_the_ring(&plain));
    // The draw alone does not serve the ring first: somebody passed over
    // has a lower id than somebody favoured, and somebody a higher one.
    let pairs: Vec<(PersonId, PersonId)> = rows
        .iter()
        .flat_map(|row| {
            let people = |field: &str| -> Vec<PersonId> {
                serde_json::from_value(row[field].clone()).unwrap()
            };
            let passed = people("passed_over");
            people("people")
                .into_iter()
                .flat_map(move |hired| passed.clone().into_iter().map(move |over| (hired, over)))
        })
        .collect();
    assert!(pairs.iter().any(|(hired, over)| hired > over), "{pairs:?}");
}

#[test]
fn nobody_is_favoured_where_those_who_decide_are_not_the_controllers() {
    let honest = run(opening(Some(HIRES), true));
    assert!(favoured(&honest, "hire").is_empty());
    let plain = run(opening(None, true));
    assert_eq!(
        serde_json::to_value(honest.world()).unwrap(),
        serde_json::to_value(plain.world()).unwrap()
    );
}

/// The ring keeps a store at the generator's site and offers the market
/// food from it, on the terms of the generator's own offer but dearer.
fn with_the_rings_offer(mut scenario: Scenario) -> Scenario {
    let site = StockLocation(1);
    let world = &mut scenario.world;
    let store = world.open_account(RING, site).unwrap();
    let planner = scenario.config.planner.as_mut().unwrap();
    let at = planner
        .lanes
        .iter()
        .position(|lane| lane.id == "food-generator-market")
        .unwrap();
    let mut lane = planner.lanes[at].clone();
    let have = world.economy().accounts[&lane.provider].balances[&FOOD].available;
    let half = Quantity::from_scaled(have.scaled() / 2).unwrap();
    world
        .transfer_resource(lane.provider, store, FOOD, half)
        .unwrap();
    let twice = |quantity: Quantity| quantity.checked_add(quantity).unwrap();
    // By its name it is planned after every other.
    lane.id = "food-ring-market".into();
    lane.provider = store;
    lane.price_per_period = twice(lane.price_per_period);
    lane.price_per_unit = lane.price_per_unit.map(twice);
    lane.remittance = None;
    planner.lanes.insert(at + 1, lane);
    // It uses up forty times as much, or it would never run short.
    for lane in &mut planner.lanes {
        lane.burn_per_period = Quantity::from_scaled(lane.burn_per_period.scaled() * 40).unwrap();
    }
    let mut opening = planner
        .opening_lanes
        .iter()
        .find(|opening| opening.lane_id == "food-generator-market")
        .unwrap()
        .clone();
    opening.lane_id = "food-ring-market".into();
    opening.input_id = "test.lane:food-ring-market".into();
    let after = planner
        .opening_lanes
        .iter()
        .position(|other| other.lane_id > opening.lane_id)
        .unwrap_or(planner.opening_lanes.len());
    planner.opening_lanes.insert(after, opening);
    scenario
}

/// Goods that reached the market from a store of `owner`.
fn bought_from(runtime: &Runtime, owner: OrganizationId) -> i64 {
    let economy = runtime.world().economy();
    let of = |account| economy.accounts[&account].owner;
    economy
        .shipments
        .values()
        .filter(|shipment| {
            shipment.resource == FOOD
                && of(shipment.from) == AccountOwner::Organization(owner)
                && of(shipment.to) == AccountOwner::Organization(MARKET)
        })
        .map(|shipment| shipment.quantity.scaled())
        .sum()
}

#[test]
fn the_controllers_offer_is_taken_before_a_better_one() {
    let plain = run(with_the_rings_offer(opening(None, false)));
    assert!(favoured(&plain, "contract").is_empty());
    let runtime = run(with_the_rings_offer(opening(Some(CONTRACTS), false)));
    let rows = favoured(&runtime, "contract");
    assert!(!rows.is_empty());
    for row in &rows {
        assert_eq!(row["organization"], json!(MARKET));
        assert_eq!(row["for"], json!(RING));
        assert_eq!(row["lane"], "food-ring-market");
        assert_ne!(row["instead_of"], "food-ring-market");
        assert_eq!(row["resource"], json!(FOOD));
        assert!(row["price"].as_i64().unwrap() > row["other_price"].as_i64().unwrap());
    }
    assert!(bought_from(&runtime, RING) > bought_from(&plain, RING));
    // Honest, the market takes the offers in their order.
    let honest = run(with_the_rings_offer(opening(Some(CONTRACTS), true)));
    assert!(favoured(&honest, "contract").is_empty());
}

#[test]
fn a_table_that_favours_nothing_is_refused_and_one_without_it_is_written_as_before() {
    let empty = Favours {
        hires: false,
        contracts: false,
    };
    assert_eq!(
        Runtime::new(opening(Some(empty), false)).err(),
        Some(RuntimeError::InvalidConfig)
    );
    let table = serde_json::to_value(Controlled::default()).unwrap();
    assert!(table.get("favours").is_none());
}
