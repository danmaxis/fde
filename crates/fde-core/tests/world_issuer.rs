//! The issuer: once a resource has a declared issuer, new units of it enter the
//! world only through that issuer's receipted acts.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, LedgerMovement},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig},
    resources::{Catalogue, ResourceDefinition},
    world::{IssuerChannel, IssuerCommand, IssuerInput, IssuerReceipt, World, WorldError},
};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const TREASURY: AccountId = AccountId(1);
const SHOP: AccountId = AccountId(2);
const CREDITS: ResourceId = ResourceId(1);
const GRAIN: ResourceId = ResourceId(2);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}
fn org(id: u64) -> AccountOwner {
    AccountOwner::Organization(OrganizationId(id))
}

fn fixture() -> World {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (GRAIN, "grain")] {
        let mut resource = ResourceDefinition::stock(id, name, name, name);
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    economy.create_account(org(1), None).unwrap();
    economy.create_account(org(2), None).unwrap();
    economy
        .initialize(TREASURY, CREDITS, q(10_000), "seed")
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
        BTreeMap::new(),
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

fn act(
    w: &mut World,
    id: &str,
    by: AccountOwner,
    command: IssuerCommand,
) -> Result<IssuerReceipt, WorldError> {
    w.apply_issuer(IssuerInput {
        input_id: id.into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: format!("proof-{id}"),
        by,
        command,
    })
}

fn declare(w: &mut World) -> IssuerReceipt {
    act(
        w,
        "declare",
        org(1),
        IssuerCommand::Declare {
            account: TREASURY,
            resource: CREDITS,
        },
    )
    .unwrap()
}

fn issue(amount: i64) -> IssuerCommand {
    IssuerCommand::Issue {
        resource: CREDITS,
        amount: q(amount),
        channel: IssuerChannel::Discretion,
    }
}

fn retire(amount: i64) -> IssuerCommand {
    IssuerCommand::Retire {
        resource: CREDITS,
        amount: q(amount),
        channel: IssuerChannel::Rule,
    }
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
fn a_world_without_an_issuer_is_unchanged_and_still_accepts_imports() {
    let mut w = fixture();
    assert!(
        serde_json::to_value(&w)
            .unwrap()
            .get("issuer_journal")
            .is_none()
    );
    assert_eq!(w.issuer(CREDITS), None);
    w.inject_resource(SHOP, CREDITS, q(1_000), "host grant")
        .unwrap();
    assert_eq!(
        act(&mut w, "i", org(1), issue(1_000)).ok(),
        None,
        "no issuer declared"
    );
}

#[test]
fn the_owner_declares_one_issuer_per_resource() {
    let mut w = fixture();
    let before = w.clone();
    let declare_as = |w: &mut World, id: &str, by, account| {
        act(
            w,
            id,
            by,
            IssuerCommand::Declare {
                account,
                resource: CREDITS,
            },
        )
    };
    assert!(
        declare_as(&mut w, "d", org(2), TREASURY).is_err(),
        "not the owner"
    );
    assert!(declare_as(&mut w, "d", org(1), AccountId(9)).is_err());
    assert_eq!(w, before);
    let receipt = declare(&mut w);
    assert_eq!((receipt.sequence, receipt.account), (1, TREASURY));
    assert!(receipt.ledger_ids.is_empty());
    assert_eq!(w.issuer(CREDITS), Some(TREASURY));
    assert_eq!(w.issuer(GRAIN), None);
    assert!(
        declare_as(&mut w, "d2", org(2), SHOP).is_err(),
        "already declared"
    );
    // A resend is answered from the journal.
    let after = w.clone();
    assert_eq!(declare(&mut w), receipt);
    assert_eq!(w, after);
    roundtrip(&w);
}

#[test]
fn issuing_creates_units_on_the_issuer_account_as_one_claimed_source_row() {
    let mut w = fixture();
    declare(&mut w);
    let rows = w.economy().ledger.len();
    let receipt = act(&mut w, "i-1", org(1), issue(2_500)).unwrap();
    assert_eq!(balance(&w, TREASURY), 12_500);
    assert_eq!(w.economy().ledger.len(), rows + 1);
    let row = &w.economy().ledger[rows];
    assert_eq!(receipt.ledger_ids, vec![row.id]);
    assert_eq!(
        (
            row.movement,
            row.operation.as_str(),
            row.cause.as_str(),
            row.to,
            row.quantity
        ),
        (
            LedgerMovement::Source,
            "import",
            "issue",
            Some(TREASURY),
            q(2_500)
        )
    );
    assert!(
        act(&mut w, "i-2", org(2), issue(1_000)).is_err(),
        "not the issuer"
    );
    assert!(act(&mut w, "i-3", org(1), issue(0)).is_err());
    assert!(
        act(
            &mut w,
            "i-4",
            org(1),
            IssuerCommand::Issue {
                resource: GRAIN,
                amount: q(1_000),
                channel: IssuerChannel::Rule
            }
        )
        .is_err(),
        "no issuer for grain"
    );
    roundtrip(&w);
}

#[test]
fn retiring_destroys_units_the_issuer_holds_and_never_more() {
    let mut w = fixture();
    declare(&mut w);
    let rows = w.economy().ledger.len();
    let receipt = act(&mut w, "r-1", org(1), retire(4_000)).unwrap();
    assert_eq!(balance(&w, TREASURY), 6_000);
    let row = &w.economy().ledger[rows];
    assert_eq!(receipt.ledger_ids, vec![row.id]);
    assert_eq!(
        (row.movement, row.operation.as_str(), row.from, row.quantity),
        (LedgerMovement::Sink, "consume", Some(TREASURY), q(4_000))
    );
    let before = w.clone();
    assert!(act(&mut w, "r-2", org(1), retire(6_001)).is_err());
    assert_eq!(w, before);
    roundtrip(&w);
}

#[test]
fn after_a_declaration_units_enter_only_through_the_issuer() {
    let mut w = fixture();
    declare(&mut w);
    let before = w.clone();
    assert!(
        w.inject_resource(SHOP, CREDITS, q(1_000), "host grant")
            .is_err(),
        "an unreceipted import of an issued resource is refused"
    );
    assert_eq!(w, before);
    // Other resources are untouched by the declaration.
    w.inject_resource(SHOP, GRAIN, q(1_000), "harvest").unwrap();
    // What the issuer creates circulates by ordinary transfers.
    act(&mut w, "i-1", org(1), issue(1_000)).unwrap();
    w.transfer_resource(TREASURY, SHOP, CREDITS, q(1_000))
        .unwrap();
    assert_eq!((balance(&w, TREASURY), balance(&w, SHOP)), (10_000, 1_000));
    roundtrip(&w);
}

#[test]
fn validation_ties_every_issuer_receipt_to_its_ledger_row() {
    let mut w = fixture();
    declare(&mut w);
    act(&mut w, "i-1", org(1), issue(1_000)).unwrap();
    act(&mut w, "r-1", org(1), retire(500)).unwrap();
    w.validate().unwrap();
    let journal = "issuer_journal";
    rejects(&w, |s| s[journal][1]["ledger_ids"] = json!([]));
    rejects(&w, |s| {
        let other = s[journal][2]["ledger_ids"].clone();
        s[journal][1]["ledger_ids"] = other;
    });
    rejects(&w, |s| {
        s[journal][1]["input"]["command"]["amount"] = json!(9_000)
    });
    rejects(&w, |s| s[journal][1]["sequence"] = json!(7));
    rejects(&w, |s| {
        s[journal].as_array_mut().unwrap().remove(1);
    });
    rejects(&w, |s| {
        s[journal][0]["input"]["by"] = serde_json::to_value(org(2)).unwrap()
    });
    rejects(&w, |s| {
        s[journal][1]["input"]["by"] = serde_json::to_value(org(2)).unwrap()
    });
}

/// ADR-0007: a checkpoint folds the old issuer receipts; who issues what is
/// carried by the summary.
#[test]
fn a_checkpoint_folds_issuer_receipts_and_keeps_the_declaration() {
    let mut w = fixture();
    declare(&mut w);
    act(&mut w, "i-1", org(1), issue(2_500)).unwrap();
    w.set_tick(Tick::new(3)).unwrap();
    act(&mut w, "r-1", org(1), retire(500)).unwrap();
    act(&mut w, "i-2", org(1), issue(700)).unwrap();
    w.set_tick(Tick::new(5)).unwrap();
    let plain = w.clone();

    let segment = w.checkpoint(Tick::new(2)).unwrap();
    assert_eq!(segment.issuer_receipts, plain.issuer_receipts()[..2]);
    assert_eq!(w.issuer_receipts(), &plain.issuer_receipts()[2..]);
    assert_eq!(w.issuer(CREDITS), Some(TREASURY));
    assert_eq!(w.issuer(GRAIN), None);
    let folded = serde_json::to_value(&w).unwrap();
    assert_eq!(folded["checkpoint"]["issuers"]["receipts"], 2);
    roundtrip(&w);

    // The folded World goes on exactly as the plain one.
    let (mut a, mut b) = (w.clone(), plain.clone());
    assert_eq!(
        act(&mut a, "i-3", org(1), issue(100)).unwrap(),
        act(&mut b, "i-3", org(1), issue(100)).unwrap()
    );
    assert_eq!(a.economy().accounts, b.economy().accounts);
    assert!(
        act(
            &mut a,
            "d-2",
            org(2),
            IssuerCommand::Declare {
                account: SHOP,
                resource: CREDITS
            }
        )
        .is_err(),
        "still declared"
    );
    roundtrip(&a);
    // A resend from before the boundary can no longer be answered.
    let before = a.clone();
    assert_eq!(
        a.apply_issuer(IssuerInput {
            input_id: "declare".into(),
            observed_at: Tick::ZERO,
            source: "host".into(),
            proof: "proof-declare".into(),
            by: org(1),
            command: IssuerCommand::Declare {
                account: TREASURY,
                resource: CREDITS,
            },
        })
        .unwrap_err(),
        WorldError::ConflictingInput
    );
    assert_eq!(a, before);
    // Folding everything keeps the issuer.
    a.set_tick(Tick::new(9)).unwrap();
    assert_eq!(a.checkpoint(Tick::new(8)).unwrap().issuer_receipts.len(), 3);
    assert!(a.issuer_receipts().is_empty());
    assert_eq!(a.issuer(CREDITS), Some(TREASURY));
    assert_eq!(act(&mut a, "i-4", org(1), issue(100)).unwrap().sequence, 6);
    roundtrip(&a);

    rejects(&w, |v| v["checkpoint"]["issuers"]["receipts"] = 1.into());
    rejects(&w, |v| {
        v["checkpoint"]["issuers"]["declared"] = serde_json::json!({})
    });
    rejects(&w, |v| {
        v["checkpoint"]["issuers"]["declared"]["1"]["account"] = SHOP.0.into()
    });
    rejects(&w, |v| v["checkpoint"]["issuers"]["tick"] = 4.into());
    rejects(&w, |v| v["checkpoint"]["issuers"]["ledger"] = 99.into());
    rejects(&w, |v| {
        let row = serde_json::to_value(segment.issuer_receipts.last().unwrap()).unwrap();
        v["issuer_journal"].as_array_mut().unwrap().insert(0, row);
    });
    // The boundary cannot move over a kept receipt.
    rejects(&w, |v| v["checkpoint"]["through_tick"] = 3.into());
    // A summary of obligations in a World that has none.
    rejects(&w, |v| {
        v["checkpoint"]["obligations"] = serde_json::json!({
            "receipts": 1, "obligations": 0, "tick": 0, "ledger": 0,
            "ownership_sequence": 0, "open": {}
        })
    });
    // An import after the declaration still needs its receipt.
    rejects(&w, |v| {
        v["issuer_journal"].as_array_mut().unwrap().remove(1);
    });
}
