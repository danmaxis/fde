//! Circulation Part C: a tax is an obligation the authority imposes. The
//! debtor does not bind itself; the creditor does it, and only the declared
//! issuer of the resource may. Everything after that is an ordinary debt.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        InterestRule, IssuerCommand, IssuerInput, ObligationCommand, ObligationId, ObligationInput,
        ObligationKind, ObligationOutcome, ObligationReceipt, ObligationStatus, ObligationTerms,
        World, WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const TREASURY: AccountId = AccountId(1);
const SHOP: AccountId = AccountId(2);
const WALLET: AccountId = AccountId(3);
const OFFICE: AccountId = AccountId(4);
const CREDITS: ResourceId = ResourceId(1);
const WORKER: PersonId = PersonId(9);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}
fn org(id: u64) -> AccountOwner {
    AccountOwner::Organization(OrganizationId(id))
}
fn worker() -> AccountOwner {
    AccountOwner::Person(WORKER)
}

/// The worker holds 5 credits; the treasury is the declared issuer when asked.
fn fixture(declared: bool) -> World {
    let mut catalogue = Catalogue::new(1);
    let mut credits = ResourceDefinition::stock(CREDITS, "credits", "currency", "credit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut economy = Economy::new(catalogue);
    economy.create_account(org(1), None).unwrap();
    economy.create_account(org(2), None).unwrap();
    economy.create_account(worker(), None).unwrap();
    // A second account of the treasury's owner: a local office.
    economy.create_account(org(1), None).unwrap();
    economy
        .initialize(WALLET, CREDITS, q(5_000), "seed")
        .unwrap();
    let organizations = [1, 2].map(|id| {
        Organization::new(
            OrganizationId(id),
            "organization",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap()
    });
    let mut w = World::new(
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
    .unwrap();
    if declared {
        w.apply_issuer(IssuerInput {
            input_id: "declare".into(),
            observed_at: Tick::ZERO,
            source: "host".into(),
            proof: "charter".into(),
            by: org(1),
            command: IssuerCommand::Declare {
                account: TREASURY,
                resource: CREDITS,
            },
        })
        .unwrap();
    }
    w
}

/// The worker owes the treasury 2 credits, due at tick 4, 10 % per 2 ticks late.
fn tax() -> ObligationTerms {
    ObligationTerms {
        kind: ObligationKind::Tax,
        debtor: WALLET,
        creditor: TREASURY,
        resource: CREDITS,
        principal: q(2_000),
        due_at: Tick::new(4),
        interest: Some(InterestRule {
            rate_ppm: 100_000,
            period_ticks: 2,
        }),
        index: None,
        arrears: None,
        cause: "levy on wages".into(),
    }
}

fn act(
    w: &mut World,
    id: &str,
    command: ObligationCommand,
) -> Result<ObligationReceipt, WorldError> {
    w.apply_obligation(ObligationInput {
        input_id: id.into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    })
}

fn impose(
    w: &mut World,
    id: &str,
    by: AccountOwner,
    terms: ObligationTerms,
) -> Result<ObligationReceipt, WorldError> {
    act(w, id, ObligationCommand::Impose { by, terms })
}

fn balance(w: &World, account: AccountId) -> i64 {
    w.economy()
        .try_available(account, CREDITS)
        .unwrap()
        .scaled()
}

fn command(v: &mut Value) -> &mut Value {
    &mut v["obligation_journal"]["receipts"][0]["input"]["command"]
}

fn value(w: &World) -> Value {
    serde_json::to_value(w).unwrap()
}

#[test]
fn the_authority_imposes_a_tax_without_the_debtor_and_nothing_moves() {
    let mut w = fixture(true);
    let receipt = impose(&mut w, "levy", org(1), tax()).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Created);
    assert!(receipt.ledger_ids.is_empty());
    assert_eq!((balance(&w, WALLET), balance(&w, TREASURY)), (5_000, 0));
    let debt = &w.obligations()[0];
    assert_eq!(debt.terms, tax());
    assert_eq!(debt.status, ObligationStatus::Open);
    assert_eq!((debt.debtor_owner, debt.creditor_owner), (worker(), org(1)));
    w.validate().unwrap();
    assert_eq!(serde_json::from_value::<World>(value(&w)).unwrap(), w);
    // An identical resend answers from the receipt.
    assert_eq!(impose(&mut w, "levy", org(1), tax()).unwrap(), receipt);
    assert_eq!(w.obligations().len(), 1);
}

/// Only accounts at one site can pay each other, so the authority collects
/// through whichever of its accounts stands beside the debtor.
#[test]
fn the_authority_may_collect_through_any_of_its_own_accounts() {
    let mut w = fixture(true);
    let mut local = tax();
    local.creditor = OFFICE;
    impose(&mut w, "levy", org(1), local).unwrap();
    act(
        &mut w,
        "pay",
        ObligationCommand::Pay {
            by: worker(),
            obligation: ObligationId(1),
            amount: q(2_000),
        },
    )
    .unwrap();
    assert_eq!((balance(&w, OFFICE), balance(&w, TREASURY)), (2_000, 0));
    w.validate().unwrap();
    assert_eq!(serde_json::from_value::<World>(value(&w)).unwrap(), w);
}

#[test]
fn an_imposed_tax_is_then_an_ordinary_debt() {
    let mut w = fixture(true);
    impose(&mut w, "levy", org(1), tax()).unwrap();
    // Two whole periods late: 2 x 10 % of 2 credits.
    w.set_tick(Tick::new(8)).unwrap();
    let owed = w.obligation_owed(ObligationId(1), Tick::new(8)).unwrap();
    assert_eq!((owed.principal, owed.interest), (q(2_000), q(400)));
    let paid = act(
        &mut w,
        "pay",
        ObligationCommand::Pay {
            by: worker(),
            obligation: ObligationId(1),
            amount: q(2_400),
        },
    )
    .unwrap();
    assert_eq!(
        paid.outcome,
        ObligationOutcome::Paid {
            principal: q(2_000),
            interest: q(400)
        }
    );
    assert_eq!((balance(&w, WALLET), balance(&w, TREASURY)), (2_600, 2_400));
    assert_eq!(w.obligations()[0].status, ObligationStatus::Settled);
    w.validate().unwrap();
}

#[test]
fn only_the_declared_issuer_imposes_and_only_a_tax() {
    let mut w = fixture(true);
    let before = w.clone();
    let refused = |w: &mut World, by: AccountOwner, terms: ObligationTerms| {
        assert_eq!(
            impose(w, "levy", by, terms),
            Err(WorldError::InvalidBinding)
        );
    };
    // The debtor, or anyone who is not the creditor, cannot impose.
    refused(&mut w, worker(), tax());
    refused(&mut w, org(2), tax());
    // Another creditor is not the authority, whoever asks.
    let mut private = tax();
    private.creditor = SHOP;
    refused(&mut w, org(2), private.clone());
    refused(&mut w, org(1), private);
    // The authority imposes taxes, not loans or wages.
    for kind in [
        ObligationKind::Wage,
        ObligationKind::Loan,
        ObligationKind::Supply,
        ObligationKind::Other,
    ] {
        let mut other = tax();
        other.kind = kind;
        refused(&mut w, org(1), other);
    }
    // Not on itself.
    let mut own = tax();
    own.debtor = TREASURY;
    assert!(impose(&mut w, "levy", org(1), own).is_err());
    assert_eq!(w, before);
    // Without a declared issuer nobody is the authority.
    let mut none = fixture(false);
    let before = none.clone();
    refused(&mut none, org(1), tax());
    assert_eq!(none, before);
    // The debtor still cannot be bound by Create from the creditor's side.
    assert_eq!(
        act(
            &mut w,
            "bind",
            ObligationCommand::Create {
                by: org(1),
                terms: tax()
            }
        ),
        Err(WorldError::InvalidBinding)
    );
}

#[test]
fn a_forged_imposition_is_rejected_on_load() {
    let mut w = fixture(true);
    impose(&mut w, "levy", org(1), tax()).unwrap();
    let good = value(&w);
    serde_json::from_value::<World>(good.clone()).unwrap();
    let reject = |name: &str, forge: &dyn Fn(&mut Value)| {
        let mut forged = good.clone();
        forge(&mut forged);
        assert_ne!(forged, good, "{name}: the forgery changed nothing");
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "{name} was accepted"
        );
    };
    let shop = json!({"kind": "organization", "id": 2});
    assert_eq!(serde_json::to_value(org(2)).unwrap(), shop);
    // Not by the creditor's owner.
    reject("imposed by someone else", &|v| {
        command(v)["by"] = shop.clone()
    });
    reject("imposed as a loan", &|v| {
        command(v)["terms"]["kind"] = json!("loan");
        v["obligation_journal"]["obligations"][0]["terms"]["kind"] = json!("loan");
    });
    // By the authority, for an account that is not its own.
    reject("imposed by the authority for another creditor", &|v| {
        command(v)["terms"]["creditor"] = json!(2);
        v["obligation_journal"]["obligations"][0]["terms"]["creditor"] = json!(2);
        v["obligation_journal"]["obligations"][0]["creditor_owner"] = shop.clone();
    });
    // By the creditor's owner, who does not hold the issuer.
    reject("imposed for a creditor that is not the authority", &|v| {
        command(v)["by"] = shop.clone();
        command(v)["terms"]["creditor"] = json!(2);
        v["obligation_journal"]["obligations"][0]["terms"]["creditor"] = json!(2);
        v["obligation_journal"]["obligations"][0]["creditor_owner"] = shop.clone();
    });
    reject("imposed with no issuer declared", &|v| {
        v.as_object_mut().unwrap().remove("issuer_journal");
    });
}

#[test]
fn an_imposition_from_before_the_issuer_was_declared_is_rejected() {
    // The same receipts in the other order cannot be produced, so build the
    // forgery: a world that imposed, with the declaration moved after it.
    let mut w = fixture(true);
    w.set_tick(Tick::new(2)).unwrap();
    impose(&mut w, "levy", org(1), tax()).unwrap();
    let mut forged = value(&w);
    serde_json::from_value::<World>(forged.clone()).unwrap();
    forged["issuer_journal"][0]["tick"] = json!(3);
    forged["issuer_journal"][0]["input"]["observed_at"] = json!(3);
    forged["tick"] = json!(3);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn a_checkpoint_carries_an_imposed_tax_still_owed() {
    let mut w = fixture(true);
    impose(&mut w, "levy", org(1), tax()).unwrap();
    w.set_tick(Tick::new(3)).unwrap();
    let segment = w.checkpoint(Tick::new(2)).unwrap();
    assert_eq!(segment.obligation_receipts.len(), 1);
    w.validate().unwrap();
    assert_eq!(serde_json::from_value::<World>(value(&w)).unwrap(), w);
    // The folded world still imposes and collects.
    let mut second = tax();
    second.due_at = Tick::new(5);
    impose(&mut w, "levy-2", org(1), second).unwrap();
    act(
        &mut w,
        "pay",
        ObligationCommand::Pay {
            by: worker(),
            obligation: ObligationId(1),
            amount: q(2_000),
        },
    )
    .unwrap();
    assert_eq!(balance(&w, TREASURY), 2_000);
    w.validate().unwrap();
    // A later checkpoint folds the tax imposed after the issuer's
    // declaration left the journal.
    w.set_tick(Tick::new(6)).unwrap();
    let later = w.checkpoint(Tick::new(5)).unwrap();
    assert_eq!(later.obligation_receipts.len(), 2);
    w.validate().unwrap();
    assert_eq!(serde_json::from_value::<World>(value(&w)).unwrap(), w);
}
