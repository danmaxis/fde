//! Indexed debts (arrears plan, slice A1): a debt may follow a price level
//! published by an account both parties name. Prices raise what is owed and
//! never shrink it; late interest runs on the indexed principal.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        InterestRule, ObligationCommand, ObligationId, ObligationInput, ObligationKind,
        ObligationOutcome, ObligationReceipt, ObligationStatus, ObligationTerms, PriceLevelInput,
        World, WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const EMPLOYER: AccountId = AccountId(1);
const MARKET: AccountId = AccountId(2);
const WALLET: AccountId = AccountId(3);
const CREDITS: ResourceId = ResourceId(1);
const WORKER: PersonId = PersonId(9);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}
fn org(id: u64) -> AccountOwner {
    AccountOwner::Organization(OrganizationId(id))
}

/// The employer holds 50 credits; the market publishes the price level.
fn fixture() -> World {
    let mut catalogue = Catalogue::new(1);
    let mut credits = ResourceDefinition::stock(CREDITS, "credits", "currency", "credit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut economy = Economy::new(catalogue);
    economy.create_account(org(1), None).unwrap();
    economy.create_account(org(2), None).unwrap();
    economy
        .create_account(AccountOwner::Person(WORKER), None)
        .unwrap();
    economy
        .initialize(EMPLOYER, CREDITS, q(50_000), "seed")
        .unwrap();
    let organizations = [1, 2].map(|id| {
        Organization::new(
            OrganizationId(id),
            "organization",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap()
    });
    World::new(
        Tick::ZERO,
        BTreeMap::from([(WORKER, Individual::new(WORKER, "worker"))]),
        economy,
        Institutions::new(organizations).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap()
}

fn level(w: &World, id: &str, percent: u32) -> PriceLevelInput {
    PriceLevelInput {
        input_id: id.into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: format!("proof-{id}"),
        by: org(2),
        account: MARKET,
        resource: CREDITS,
        percent,
    }
}

fn publish(w: &mut World, id: &str, percent: u32) {
    let input = level(w, id, percent);
    w.publish_price_level(input).unwrap();
}

fn at(w: &mut World, tick: u64) {
    w.set_tick(Tick::new(tick)).unwrap();
}

/// The employer owes the worker 10 credits, due at tick 4, 5 % per 2 ticks
/// late, indexed to the market's level.
fn terms() -> ObligationTerms {
    ObligationTerms {
        kind: ObligationKind::Wage,
        debtor: EMPLOYER,
        creditor: WALLET,
        resource: CREDITS,
        principal: q(10_000),
        due_at: Tick::new(4),
        interest: Some(InterestRule {
            rate_ppm: 50_000,
            period_ticks: 2,
        }),
        index: Some(MARKET),
        cause: "unpaid work".into(),
    }
}

fn command(w: &World, id: &str, command: ObligationCommand) -> ObligationInput {
    ObligationInput {
        input_id: id.into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

fn create(w: &mut World, terms: ObligationTerms) -> Result<ObligationReceipt, WorldError> {
    let input = command(w, "owe-1", ObligationCommand::Create { by: org(1), terms });
    w.apply_obligation(input)
}

fn pay(w: &mut World, id: &str, amount: i64) -> ObligationReceipt {
    let input = command(
        w,
        id,
        ObligationCommand::Pay {
            by: org(1),
            obligation: ObligationId(1),
            amount: q(amount),
        },
    );
    w.apply_obligation(input).unwrap()
}

fn owed(w: &World, tick: u64) -> (i64, i64) {
    let owed = w.obligation_owed(ObligationId(1), Tick::new(tick)).unwrap();
    (owed.principal.scaled(), owed.interest.scaled())
}

/// Level 100 from tick 1, the debt made at tick 1.
fn indexed() -> World {
    let mut w = fixture();
    publish(&mut w, "level-1", 100);
    at(&mut w, 1);
    create(&mut w, terms()).unwrap();
    w
}

fn rejects(w: &World, edit: impl FnOnce(&mut Value)) {
    let original = serde_json::to_value(w).unwrap();
    let mut forged = original.clone();
    edit(&mut forged);
    assert_ne!(original, forged, "unchanged forgery");
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn a_published_level_takes_effect_at_the_next_tick_and_raises_the_principal() {
    let mut w = indexed();
    assert_eq!(w.obligations()[0].index_base, Some(100));
    at(&mut w, 2);
    publish(&mut w, "level-2", 120);
    assert_eq!(owed(&w, 2), (10_000, 0), "not yet in force");
    assert_eq!(owed(&w, 3), (12_000, 0));
    // The record keeps the nominal principal; the level is applied on reading.
    assert_eq!(w.obligations()[0].principal_outstanding, q(10_000));
    w.validate().unwrap();
}

#[test]
fn falling_prices_never_shrink_a_debt() {
    let mut w = indexed();
    at(&mut w, 2);
    publish(&mut w, "level-2", 80);
    assert_eq!(owed(&w, 3), (10_000, 0));
    // A period's interest is not reduced either.
    assert_eq!(owed(&w, 6), (10_000, 500));
}

#[test]
fn late_interest_runs_on_the_indexed_principal_of_each_period() {
    let mut w = indexed();
    at(&mut w, 2);
    publish(&mut w, "level-2", 120);
    at(&mut w, 9);
    publish(&mut w, "level-3", 150);
    // Periods end at ticks 6 and 8 under level 120, at tick 10 under 150.
    assert_eq!(owed(&w, 9), (12_000, 1_200));
    assert_eq!(owed(&w, 10), (15_000, 1_950));
    // The same figures whenever the interest is first added to the record.
    at(&mut w, 10);
    let receipt = pay(&mut w, "pay-1", 1_950);
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Paid {
            principal: Quantity::ZERO,
            interest: q(1_950)
        }
    );
    assert_eq!(owed(&w, 10), (15_000, 0));
    w.validate().unwrap();
}

#[test]
fn a_payment_retires_the_principal_in_proportion_to_the_level() {
    let mut w = indexed();
    at(&mut w, 2);
    publish(&mut w, "level-2", 120);
    at(&mut w, 8);
    assert_eq!(owed(&w, 8), (12_000, 1_200));
    let receipt = pay(&mut w, "pay-1", 7_200);
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Paid {
            principal: q(6_000),
            interest: q(1_200)
        }
    );
    // Half the indexed principal was paid: half the nominal one is left.
    assert_eq!(w.obligations()[0].principal_outstanding, q(5_000));
    assert_eq!(owed(&w, 8), (6_000, 0));
    let receipt = pay(&mut w, "pay-2", 99_000);
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Paid {
            principal: q(6_000),
            interest: Quantity::ZERO
        }
    );
    assert_eq!(w.obligations()[0].status, ObligationStatus::Settled);
    let held = |account| {
        w.economy()
            .try_available(account, CREDITS)
            .unwrap()
            .scaled()
    };
    assert_eq!((held(EMPLOYER), held(WALLET)), (36_800, 13_200));
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
}

#[test]
fn a_debt_cannot_be_indexed_to_an_unknown_level() {
    let mut w = fixture();
    assert_eq!(create(&mut w, terms()), Err(WorldError::InvalidBinding));
    // Published this tick, it is not in force yet.
    publish(&mut w, "level-1", 100);
    assert_eq!(create(&mut w, terms()), Err(WorldError::InvalidBinding));
    at(&mut w, 1);
    create(&mut w, terms()).unwrap();
}

#[test]
fn only_the_owner_publishes_a_sound_level_once() {
    let mut w = fixture();
    let mut foreign = level(&w, "level-1", 100);
    foreign.by = org(1);
    assert_eq!(
        w.publish_price_level(foreign),
        Err(WorldError::InvalidBinding)
    );
    assert_eq!(
        w.publish_price_level(level(&w, "level-1", 0)),
        Err(WorldError::InvalidBinding)
    );
    let first = w.publish_price_level(level(&w, "level-1", 100)).unwrap();
    assert_eq!(w.publish_price_level(level(&w, "level-1", 100)), Ok(first));
    assert_eq!(
        w.publish_price_level(level(&w, "level-1", 110)),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(w.price_levels().len(), 1);
    // An obligation input cannot reuse a level's id.
    at(&mut w, 1);
    let reused = command(
        &w,
        "level-1",
        ObligationCommand::Create {
            by: org(1),
            terms: terms(),
        },
    );
    assert_eq!(
        w.apply_obligation(reused),
        Err(WorldError::ConflictingInput)
    );
}

#[test]
fn validation_rederives_the_base_and_trusts_no_level() {
    let mut w = indexed();
    at(&mut w, 2);
    publish(&mut w, "level-2", 120);
    at(&mut w, 8);
    pay(&mut w, "pay-1", 7_200);
    w.validate().unwrap();
    let journal = "obligation_journal";
    rejects(&w, |s| {
        s[journal]["obligations"][0]["index_base"] = json!(120)
    });
    rejects(&w, |s| {
        s[journal]["levels"][1]["input"]["percent"] = json!(100)
    });
    rejects(&w, |s| {
        s[journal]["levels"][0]["input"]["by"] = json!({"organization": 1})
    });
    rejects(&w, |s| {
        s[journal]["levels"].as_array_mut().unwrap().remove(1);
    });
}

#[test]
fn a_plain_debt_is_stored_exactly_as_before() {
    let mut w = fixture();
    let mut plain = terms();
    plain.index = None;
    create(&mut w, plain).unwrap();
    let json = serde_json::to_value(&w).unwrap();
    let journal = &json["obligation_journal"];
    assert!(journal.get("levels").is_none());
    assert!(journal["obligations"][0].get("index_base").is_none());
    assert!(journal["obligations"][0]["terms"].get("index").is_none());
    assert_eq!(owed(&w, 6), (10_000, 500));
}
