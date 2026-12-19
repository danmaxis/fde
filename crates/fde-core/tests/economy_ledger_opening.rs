//! ADR-0007: the ledger folds its oldest rows into a checked opening summary.
//!
//! The folded rows leave the Economy and are handed to the caller; what stays
//! is the per-account position they produced, and every later validation
//! starts from it.
use fde_core::economy::{
    AccountId, AccountOwner, Economy, EconomyError, LedgerId, OwnershipRemap, RouteSummary,
    StockLocation, TariffSettlement,
};
use fde_core::resources::{Catalogue, ResourceDefinition};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}
fn t(n: u64) -> Tick {
    Tick::new(n)
}

fn setup() -> (Economy, AccountId, AccountId) {
    let mut catalogue = Catalogue::new(Catalogue::SCHEMA_VERSION);
    for (id, name, kind, unit) in [
        (CREDITS, "credits", "money", "credit"),
        (FOOD, "food", "food", "unit"),
    ] {
        let mut definition = ResourceDefinition::stock(id, name, kind, unit);
        definition.transferable = true;
        catalogue.insert(definition).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let shop = economy
        .create_account(AccountOwner::Organization(OrganizationId(1)), None)
        .unwrap();
    let person = economy
        .create_account(AccountOwner::Person(PersonId(1)), None)
        .unwrap();
    economy.initialize(shop, FOOD, q(50_000), "seed").unwrap();
    economy
        .initialize(person, CREDITS, q(40_000), "seed")
        .unwrap();
    (economy, shop, person)
}

/// Five ticks of trade, with a reservation left open across every boundary.
fn traded() -> (Economy, AccountId, AccountId) {
    let (mut economy, shop, person) = setup();
    economy
        .reserve(person, CREDITS, q(3_000), "held", t(1))
        .unwrap();
    for tick in 1..=5 {
        economy
            .transfer(person, shop, CREDITS, q(2_000), t(tick))
            .unwrap();
        economy
            .transfer(shop, person, FOOD, q(1_000), t(tick))
            .unwrap();
        economy.consume(person, FOOD, q(1_000), t(tick)).unwrap();
    }
    (economy, shop, person)
}

fn json(economy: &Economy) -> serde_json::Value {
    serde_json::to_value(economy).unwrap()
}

#[test]
fn an_economy_that_never_folded_serializes_as_before() {
    let (economy, _, _) = traded();
    assert!(economy.opening().is_none());
    assert!(json(&economy).get("opening").is_none());
}

#[test]
fn folding_hands_back_the_old_rows_and_keeps_every_balance() {
    let (mut economy, shop, person) = traded();
    let before = economy.clone();
    let last = economy.last_ledger_id();

    let rows = economy.fold_ledger(t(3)).unwrap();

    // Every row at or before tick 3 left, in order; the rest stayed.
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|row| row.tick <= t(3)));
    assert!(economy.ledger.iter().all(|row| row.tick > t(3)));
    let mut whole = rows.clone();
    whole.extend(economy.ledger.iter().cloned());
    assert_eq!(whole, before.ledger);

    let opening = economy.opening().expect("an opening after the fold");
    assert_eq!(opening.through, rows.last().unwrap().id);
    assert_eq!(opening.tick, t(3));
    assert_eq!(opening.rows, rows.len() as u64);

    // Nothing else moved, and the id of the newest row is still known.
    assert_eq!(economy.accounts, before.accounts);
    assert_eq!(economy.reservations, before.reservations);
    assert_eq!(economy.last_ledger_id(), last);
    economy.validate().unwrap();

    // The economy keeps working from the opening.
    economy
        .transfer(person, shop, CREDITS, q(1_000), t(6))
        .unwrap();
    assert_eq!(economy.last_ledger_id(), LedgerId(last.0 + 1));
    economy.validate().unwrap();
}

#[test]
fn a_folded_economy_survives_a_save_and_a_load() {
    let (mut economy, _, _) = traded();
    economy.fold_ledger(t(3)).unwrap();
    let text = serde_json::to_string(&economy).unwrap();
    let loaded: Economy = serde_json::from_str(&text).unwrap();
    assert_eq!(loaded, economy);
}

#[test]
fn folding_twice_extends_the_same_opening() {
    let (mut economy, _, _) = traded();
    let (mut once, _, _) = traded();
    let first = economy.fold_ledger(t(2)).unwrap();
    let second = economy.fold_ledger(t(4)).unwrap();
    let both = once.fold_ledger(t(4)).unwrap();
    let mut joined = first;
    joined.extend(second);
    assert_eq!(joined, both);
    assert_eq!(economy, once);
}

#[test]
fn folding_everything_leaves_an_economy_that_still_knows_its_last_row() {
    let (mut economy, shop, person) = traded();
    let last = economy.last_ledger_id();
    economy.fold_ledger(t(5)).unwrap();
    assert!(economy.ledger.is_empty());
    assert_eq!(economy.last_ledger_id(), last);
    economy.validate().unwrap();
    // A row may not be written before the folded ones.
    assert_eq!(
        economy.transfer(person, shop, CREDITS, q(1_000), t(4)),
        Err(EconomyError::InvalidState)
    );
    economy
        .transfer(person, shop, CREDITS, q(1_000), t(5))
        .unwrap();
    assert_eq!(economy.ledger[0].id, LedgerId(last.0 + 1));
    // A change of owner after the fold is anchored at the last row written.
    let boundary = economy.last_ledger_id();
    economy
        .remap_ownership_batch(
            &[OwnershipRemap {
                account: person,
                expected_owner: AccountOwner::Person(PersonId(1)),
                new_owner: AccountOwner::Person(PersonId(2)),
            }],
            t(6),
            "inheritance",
        )
        .unwrap();
    assert_eq!(
        economy
            .ownership_history(person)
            .unwrap()
            .last()
            .unwrap()
            .ledger_boundary,
        boundary
    );
}

#[test]
fn a_fold_that_reaches_no_row_changes_nothing() {
    let (mut economy, _, _) = traded();
    economy.fold_ledger(t(3)).unwrap();
    let folded = economy.clone();
    assert_eq!(economy.fold_ledger(t(3)).unwrap(), vec![]);
    assert_eq!(economy, folded);
    // The boundary never moves back.
    assert_eq!(economy.fold_ledger(t(2)), Err(EconomyError::InvalidState));
    assert_eq!(economy, folded);
}

#[test]
fn a_folded_row_is_no_longer_answerable() {
    let (mut economy, _, person) = traded();
    let first = economy.ledger[0].id;
    let kept = economy.ledger.last().unwrap().id;
    economy.fold_ledger(t(3)).unwrap();
    assert_eq!(
        economy.owner_at_ledger(person, first),
        Err(EconomyError::UnknownLedger)
    );
    assert_eq!(
        economy.owner_at_ledger(person, kept),
        Ok(AccountOwner::Person(PersonId(1)))
    );
}

#[test]
fn a_forged_opening_is_rejected() {
    let (mut economy, shop, person) = traded();
    economy.fold_ledger(t(3)).unwrap();
    let good = json(&economy);
    let load = |value: &serde_json::Value| serde_json::from_value::<Economy>(value.clone());
    load(&good).expect("the honest state loads");

    let person_key = person.0.to_string();
    let shop_key = shop.0.to_string();
    let credit_key = CREDITS.0.to_string();

    // More money at the boundary than the folded rows gave.
    let mut forged = good.clone();
    let total = &mut forged["opening"]["balances"][&person_key][&credit_key]["total"];
    *total = serde_json::json!(total.as_i64().unwrap() + 1_000);
    assert!(load(&forged).is_err(), "inflated total");

    // The spendable part moved without a row.
    let mut forged = good.clone();
    let available = &mut forged["opening"]["balances"][&person_key][&credit_key]["available"];
    *available = serde_json::json!(available.as_i64().unwrap() - 1_000);
    assert!(load(&forged).is_err(), "shifted available");

    // A holder's opening dropped.
    let mut forged = good.clone();
    forged["opening"]["balances"]
        .as_object_mut()
        .unwrap()
        .remove(&shop_key);
    assert!(load(&forged).is_err(), "missing holder");

    // The opening removed while the rows stay folded.
    let mut forged = good.clone();
    forged.as_object_mut().unwrap().remove("opening");
    assert!(load(&forged).is_err(), "missing opening");

    // A boundary that claims rows still present.
    let mut forged = good.clone();
    let kept = forged["ledger"][0]["id"].as_u64().unwrap();
    forged["opening"]["through"] = serde_json::json!(kept);
    assert!(load(&forged).is_err(), "boundary inside the kept rows");

    let mut forged = good.clone();
    let kept_tick = forged["ledger"][0]["tick"].as_u64().unwrap();
    forged["opening"]["tick"] = serde_json::json!(kept_tick + 1);
    assert!(load(&forged).is_err(), "tick past the kept rows");

    // A boundary past the allocator.
    let mut forged = good.clone();
    forged["opening"]["through"] = forged["next_ledger"].clone();
    forged["ledger"] = serde_json::json!([]);
    assert!(load(&forged).is_err(), "boundary past the allocator");

    // A row count that does not match the boundary.
    let mut forged = good.clone();
    forged["opening"]["rows"] = serde_json::json!(0);
    assert!(load(&forged).is_err(), "no rows folded");

    // An unknown holder, an unknown resource, an empty entry, an unknown field.
    let mut forged = good.clone();
    let entry = forged["opening"]["balances"][&person_key].clone();
    forged["opening"]["balances"]["9999"] = entry;
    assert!(load(&forged).is_err(), "unknown holder");

    let mut forged = good.clone();
    forged["opening"]["balances"][&person_key]["77"] =
        serde_json::json!({"total": 0, "available": 0});
    assert!(load(&forged).is_err(), "unknown resource");

    let mut forged = good.clone();
    forged["opening"]["balances"][&person_key][FOOD.0.to_string()] =
        serde_json::json!({"total": 0, "available": 0});
    assert!(load(&forged).is_err(), "empty entry");

    let mut forged = good.clone();
    forged["opening"]["extra"] = serde_json::json!(1);
    assert!(load(&forged).is_err(), "unknown field");

    // A kept row altered after the fold.
    let mut forged = good;
    let quantity = &mut forged["ledger"][0]["quantity"];
    *quantity = serde_json::json!(quantity.as_i64().unwrap() + 1_000);
    assert!(load(&forged).is_err(), "altered kept row");
}

#[test]
fn a_shipment_whose_tariff_row_would_leave_blocks_the_fold() {
    let (mut economy, _, _) = setup();
    let from = StockLocation(1);
    let to = StockLocation(2);
    let seller = economy
        .create_account(AccountOwner::Organization(OrganizationId(1)), Some(from))
        .unwrap();
    let buyer = economy
        .create_account(AccountOwner::Person(PersonId(1)), Some(to))
        .unwrap();
    let toll = economy
        .create_account(AccountOwner::Organization(OrganizationId(2)), Some(from))
        .unwrap();
    economy.initialize(seller, FOOD, q(5_000), "seed").unwrap();
    economy
        .initialize(seller, CREDITS, q(5_000), "seed")
        .unwrap();
    economy
        .dispatch(
            seller,
            buyer,
            FOOD,
            q(1_000),
            RouteSummary {
                locations: vec![from, to],
                duration: 4,
                capacity: q(10_000),
                risk: 0,
                maximum_accepted_risk: 0,
            },
            TariffSettlement {
                payer: seller,
                recipient: toll,
                resource: CREDITS,
                amount: q(1_000),
            },
            t(2),
        )
        .unwrap();
    let before = economy.clone();
    assert_eq!(economy.fold_ledger(t(2)), Err(EconomyError::InvalidState));
    assert_eq!(economy, before);
}
