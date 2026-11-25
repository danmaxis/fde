//! Deferred wage payout: an employer that declared a deferral and cannot fund
//! a wage still gets the work done, and owes the wage as an obligation.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionKind, ActionTemplate, ActionTemplateConfig, DecisionConfig, Individual, Need,
        NeedRelief, NeedValue, PaymentFlow,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, DeferredPayout, InterestRule, ObligationCommand, ObligationId,
        ObligationInput, ObligationKind, ObligationStatus, WageDeferral, WageDeferralInput, World,
        WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const CREDITS: ResourceId = ResourceId(1);
const EMPLOYER: OrganizationId = OrganizationId(2);
const SHOP: AccountId = AccountId(1);
const WALLET: AccountId = AccountId(2);
const WORKER: PersonId = PersonId(1);
const WORK: u64 = 11;

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

/// One employer holding `shop_credits`, one worker, one two-tick work action
/// paying 1 credit.
fn fixture(shop_credits: i64) -> World {
    let mut catalogue = Catalogue::new(1);
    let mut credits = ResourceDefinition::stock(CREDITS, "credits", "currency", "credit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut economy = Economy::new(catalogue);
    economy
        .create_account(AccountOwner::Organization(EMPLOYER), None)
        .unwrap();
    economy
        .create_account(AccountOwner::Person(WORKER), None)
        .unwrap();
    if shop_credits > 0 {
        economy
            .initialize(SHOP, CREDITS, q(shop_credits), "initial")
            .unwrap();
    }
    economy
        .initialize(WALLET, CREDITS, q(5_000), "initial")
        .unwrap();
    let mut worker = Individual::new(WORKER, "Worker");
    worker
        .needs
        .insert(Need::Wellbeing, NeedValue::new(40).unwrap());
    let work = ActionTemplate {
        action_id: WORK,
        kind: ActionKind::Work,
        relief: NeedRelief::one(Need::Wellbeing, 5),
        costs: vec![],
        payouts: vec![PaymentFlow {
            payer: EMPLOYER,
            resource: CREDITS,
            amount: q(1_000),
        }],
        duration: 2,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![],
        required_skill: None,
        belief_subject: None,
    };
    let mut world = World::new(
        Tick::ZERO,
        BTreeMap::from([(WORKER, worker)]),
        economy,
        Institutions::new([Organization::new(
            EMPLOYER,
            "Cooperative",
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap()])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![work],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world
        .bind_actor(ActorBinding {
            person: WORKER,
            account: WALLET,
            capabilities: vec![],
            skills: BTreeMap::new(),
            location: None,
        })
        .unwrap();
    world
        .bind_action(ActionBinding {
            actor: WORKER,
            action_id: WORK,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: vec![SHOP],
        })
        .unwrap();
    world
}

fn terms() -> WageDeferral {
    WageDeferral {
        due_after_ticks: 8,
        interest: Some(InterestRule {
            rate_ppm: 100_000,
            period_ticks: 4,
        }),
    }
}

fn declare(w: &mut World, id: &str, terms: Option<WageDeferral>) -> Result<u64, WorldError> {
    w.set_wage_deferral(WageDeferralInput {
        input_id: id.into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: format!("proof-{id}"),
        by: AccountOwner::Organization(EMPLOYER),
        account: SHOP,
        terms,
    })
    .map(|record| record.sequence)
}

/// Start the work at the current tick and complete it on the next one.
fn work_once(w: &mut World) {
    w.start_action(WORKER, WORK).unwrap();
    w.set_tick(Tick::new(w.tick().get() + 1)).unwrap();
    assert!(w.progress_action(WORKER).unwrap().completed);
}

fn balance(w: &World, account: AccountId) -> i64 {
    w.economy()
        .try_available(account, CREDITS)
        .unwrap()
        .scaled()
}

fn roundtrip(w: &World) {
    let decoded: World = serde_json::from_value(serde_json::to_value(w).unwrap()).unwrap();
    assert_eq!(&decoded, w);
}

fn rejects(w: &World, edit: impl FnOnce(&mut Value)) {
    let original = serde_json::to_value(w).unwrap();
    let mut forged = original.clone();
    edit(&mut forged);
    assert_ne!(original, forged, "unchanged forgery");
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn without_a_declared_deferral_an_unfunded_wage_stays_infeasible() {
    let mut w = fixture(0);
    assert_eq!(
        w.start_action(WORKER, WORK),
        Err(WorldError::InfeasibleAction)
    );
    assert!(w.wage_deferrals().is_empty());
    let json = serde_json::to_value(&w).unwrap();
    assert!(json.get("obligation_journal").is_none());
}

#[test]
fn a_declared_deferral_lets_unfunded_work_finish_as_a_wage_obligation() {
    let mut w = fixture(0);
    assert_eq!(declare(&mut w, "defer-1", Some(terms())), Ok(1));
    let ledger = w.economy().ledger.len();
    w.start_action(WORKER, WORK).unwrap();
    assert!(
        w.economy().reservations.is_empty(),
        "nothing to reserve on a broke employer"
    );
    w.set_tick(Tick::new(1)).unwrap();
    assert!(w.progress_action(WORKER).unwrap().completed);

    assert_eq!(w.economy().ledger.len(), ledger, "no balance moved");
    assert_eq!((balance(&w, SHOP), balance(&w, WALLET)), (0, 5_000));
    let receipt = &w.receipts()[0];
    assert!(receipt.ledger_ids.is_empty());
    assert_eq!(
        receipt.deferred,
        vec![DeferredPayout {
            payout: 0,
            policy: 1,
            obligation: Some(ObligationId(1)),
        }]
    );
    let debt = &w.obligations()[0];
    assert_eq!(debt.status, ObligationStatus::Open);
    assert_eq!(
        (
            debt.terms.kind,
            debt.terms.debtor,
            debt.terms.creditor,
            debt.terms.resource,
            debt.terms.principal,
            debt.terms.due_at,
            debt.terms.interest,
        ),
        (
            ObligationKind::Wage,
            SHOP,
            WALLET,
            CREDITS,
            q(1_000),
            Tick::new(9),
            terms().interest,
        )
    );
    // The work itself counted: its relief was applied.
    assert_eq!(w.people()[&WORKER].needs[&Need::Wellbeing].get(), 45);
    // The debt is an ordinary obligation: late interest, then payable.
    let owed = w.obligation_owed(ObligationId(1), Tick::new(13)).unwrap();
    assert_eq!((owed.principal, owed.interest), (q(1_000), q(100)));
    roundtrip(&w);
}

#[test]
fn a_funded_employer_pays_in_cash_even_with_a_deferral_declared() {
    let mut w = fixture(3_000);
    declare(&mut w, "defer-1", Some(terms())).unwrap();
    work_once(&mut w);
    assert_eq!((balance(&w, SHOP), balance(&w, WALLET)), (2_000, 6_000));
    assert!(w.receipts()[0].deferred.is_empty());
    assert_eq!(w.receipts()[0].ledger_ids.len(), 1);
    assert!(w.obligations().is_empty());
    roundtrip(&w);
}

#[test]
fn withdrawing_the_deferral_stops_new_unpaid_work_but_honours_work_in_progress() {
    let mut w = fixture(0);
    declare(&mut w, "defer-1", Some(terms())).unwrap();
    w.start_action(WORKER, WORK).unwrap();
    assert_eq!(declare(&mut w, "defer-2", None), Ok(2));
    w.set_tick(Tick::new(1)).unwrap();
    assert!(w.progress_action(WORKER).unwrap().completed);
    assert_eq!(w.obligations().len(), 1, "the started work is still owed");
    w.set_tick(Tick::new(2)).unwrap();
    assert_eq!(
        w.start_action(WORKER, WORK),
        Err(WorldError::InfeasibleAction)
    );
    roundtrip(&w);
}

#[test]
fn only_the_account_owner_declares_and_a_resend_is_safe() {
    let mut w = fixture(0);
    let input = |id: &str, by: AccountOwner, account: AccountId| WageDeferralInput {
        input_id: id.into(),
        observed_at: Tick::ZERO,
        source: "host".into(),
        proof: "proof".into(),
        by,
        account,
        terms: Some(terms()),
    };
    let before = w.clone();
    assert!(
        w.set_wage_deferral(input("d", AccountOwner::Person(WORKER), SHOP))
            .is_err()
    );
    assert!(
        w.set_wage_deferral(input(
            "d",
            AccountOwner::Organization(EMPLOYER),
            AccountId(9)
        ))
        .is_err()
    );
    let mut bad = input("d", AccountOwner::Organization(EMPLOYER), SHOP);
    bad.terms = Some(WageDeferral {
        due_after_ticks: 4,
        interest: Some(InterestRule {
            rate_ppm: 0,
            period_ticks: 1,
        }),
    });
    assert!(w.set_wage_deferral(bad).is_err());
    assert_eq!(w, before);
    let good = input("d", AccountOwner::Organization(EMPLOYER), SHOP);
    let record = w.set_wage_deferral(good.clone()).unwrap();
    let after = w.clone();
    assert_eq!(w.set_wage_deferral(good.clone()).unwrap(), record);
    assert_eq!(w, after);
    let mut changed = good;
    changed.terms = None;
    assert_eq!(
        w.set_wage_deferral(changed),
        Err(WorldError::ConflictingInput)
    );
}

#[test]
fn a_host_cannot_author_an_action_obligation() {
    let mut w = fixture(0);
    declare(&mut w, "defer-1", Some(terms())).unwrap();
    work_once(&mut w);
    let stolen = w.obligation_receipts()[0].input.clone();
    let forged = ObligationInput {
        input_id: "action:1:5:11:0".into(),
        observed_at: w.tick(),
        ..stolen.clone()
    };
    assert!(w.apply_obligation(forged).is_err());
    let forged = ObligationInput {
        input_id: "host-1".into(),
        observed_at: w.tick(),
        ..stolen
    };
    assert!(
        w.apply_obligation(forged).is_err(),
        "the action source is reserved"
    );
    // An ordinary host command on the wage debt is fine: the worker forgives it.
    w.apply_obligation(ObligationInput {
        input_id: "forgive".into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: "proof".into(),
        command: ObligationCommand::WriteOff {
            by: AccountOwner::Person(WORKER),
            obligation: ObligationId(1),
        },
    })
    .unwrap();
}

#[test]
fn validation_ties_every_deferred_wage_to_its_work_and_policy() {
    let mut w = fixture(0);
    declare(&mut w, "defer-1", Some(terms())).unwrap();
    work_once(&mut w);
    w.validate().unwrap();
    // The receipt cannot drop or redirect its debt.
    rejects(&w, |s| {
        s["receipts"][0].as_object_mut().unwrap().remove("deferred");
    });
    rejects(&w, |s| {
        s["receipts"][0]["deferred"][0]["obligation"] = json!(2)
    });
    rejects(&w, |s| s["receipts"][0]["deferred"][0]["policy"] = json!(2));
    // The debt cannot be inflated, re-dated or made interest-free.
    let terms =
        |s: &mut Value| s["obligation_journal"]["receipts"][0]["input"]["command"]["terms"].take();
    rejects(&w, |s| {
        let mut t = terms(s);
        t["principal"] = json!(9_000);
        s["obligation_journal"]["receipts"][0]["input"]["command"]["terms"] = t.clone();
        s["obligation_journal"]["obligations"][0]["terms"] = t;
        s["obligation_journal"]["obligations"][0]["principal_outstanding"] = json!(9_000);
    });
    rejects(&w, |s| {
        let mut t = terms(s);
        t["due_at"] = json!(400);
        s["obligation_journal"]["receipts"][0]["input"]["command"]["terms"] = t.clone();
        s["obligation_journal"]["obligations"][0]["terms"] = t;
    });
    // A deferral policy cannot be rewritten after work relied on it.
    rejects(&w, |s| {
        s["obligation_journal"]["deferrals"][0]["input"]["terms"]["due_after_ticks"] = json!(1)
    });
    rejects(&w, |s| {
        s["obligation_journal"]["deferrals"][0]["input"]["terms"] = Value::Null
    });
}

#[test]
fn work_in_progress_keeps_its_deferral_through_save_and_load() {
    let mut w = fixture(0);
    declare(&mut w, "defer-1", Some(terms())).unwrap();
    w.start_action(WORKER, WORK).unwrap();
    roundtrip(&w);
    // The pending action cannot quietly lose its deferral mark.
    rejects(&w, |s| {
        s["pending"]["1"]
            .as_object_mut()
            .unwrap()
            .remove("deferred");
    });
}
