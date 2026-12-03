//! Garnishment (arrears plan, slice A2): the executor of a seizure order pays
//! a debt past its grace from the debtor's own account, without the debtor's
//! consent, leaving a protected balance. Authority is checked in core.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{AuthorityGrant, Competency, Justice, LegalProfile, OrderAction},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        ArrearsTerms, ObligationCommand, ObligationId, ObligationInput, ObligationKind,
        ObligationOutcome, ObligationReceipt, ObligationStatus, ObligationTerms, World, WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const LENDER: AccountId = AccountId(1);
const WALLET: AccountId = AccountId(3);
const CREDITS: ResourceId = ResourceId(1);
const DEBTOR: PersonId = PersonId(9);
const OTHER: PersonId = PersonId(10);
const LENDER_ORG: OrganizationId = OrganizationId(1);
const COURT: OrganizationId = OrganizationId(7);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

/// The debtor holds 8 credits and owes the lender 10, due at tick 4 with a
/// grace of 2 ticks. The court may issue and execute orders in the district.
fn fixture() -> World {
    let mut catalogue = Catalogue::new(1);
    let mut credits = ResourceDefinition::stock(CREDITS, "credits", "currency", "credit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut economy = Economy::new(catalogue);
    economy
        .create_account(AccountOwner::Organization(LENDER_ORG), None)
        .unwrap();
    economy
        .create_account(AccountOwner::Organization(COURT), None)
        .unwrap();
    economy
        .create_account(AccountOwner::Person(DEBTOR), None)
        .unwrap();
    economy
        .initialize(WALLET, CREDITS, q(8_000), "seed")
        .unwrap();
    let organizations = [LENDER_ORG, COURT].map(|id| {
        Organization::new(
            id,
            "organization",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap()
    });
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: COURT,
            competencies: vec![Competency::IssueOrder, Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let people = [DEBTOR, OTHER].map(|id| (id, Individual::new(id, "person")));
    let mut w = World::new(
        Tick::ZERO,
        BTreeMap::from(people),
        economy,
        Institutions::new(organizations).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    let terms = ObligationTerms {
        kind: ObligationKind::Loan,
        debtor: WALLET,
        creditor: LENDER,
        resource: CREDITS,
        principal: q(10_000),
        due_at: Tick::new(4),
        interest: None,
        index: None,
        arrears: Some(ArrearsTerms {
            grace_ticks: 2,
            ..ArrearsTerms::default()
        }),
        cause: "loan".into(),
    };
    let input = command(
        &w,
        "owe-1",
        ObligationCommand::Create {
            by: AccountOwner::Person(DEBTOR),
            terms,
        },
    );
    w.apply_obligation(input).unwrap();
    w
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

fn order(w: &mut World, target: PersonId, action: OrderAction, expiry: Option<u64>) -> u64 {
    w.issue_legal_order(COURT, target, action, "district", expiry.map(Tick::new))
        .unwrap()
}

fn garnish(
    w: &mut World,
    id: &str,
    executor: OrganizationId,
    order: u64,
    protected: i64,
) -> Result<ObligationReceipt, WorldError> {
    let input = command(
        w,
        id,
        ObligationCommand::Garnish {
            executor,
            order,
            obligation: ObligationId(1),
            amount: q(99_000),
            protected: q(protected),
        },
    );
    w.apply_obligation(input)
}

fn held(w: &World, account: AccountId) -> i64 {
    w.economy()
        .try_available(account, CREDITS)
        .unwrap()
        .scaled()
}

#[test]
fn an_order_s_executor_pays_a_late_debt_from_the_debtor_above_the_protected_balance() {
    let mut w = fixture();
    let seizure = order(&mut w, DEBTOR, OrderAction::Seizure, None);
    w.set_tick(Tick::new(7)).unwrap();
    let receipt = garnish(&mut w, "garnish-1", COURT, seizure, 3_000).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Paid {
            principal: q(5_000),
            interest: Quantity::ZERO
        }
    );
    assert_eq!(receipt.ledger_ids.len(), 1);
    assert!(receipt.authority_sequence.is_some());
    assert_eq!((held(&w, WALLET), held(&w, LENDER)), (3_000, 5_000));
    assert_eq!(w.obligations()[0].principal_outstanding, q(5_000));
    assert_eq!(w.obligations()[0].status, ObligationStatus::Open);
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
    // Nothing above the protected balance: receipted, nothing moves.
    let receipt = garnish(&mut w, "garnish-2", COURT, seizure, 3_000).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Short {
            available: q(3_000)
        }
    );
    assert_eq!((held(&w, WALLET), held(&w, LENDER)), (3_000, 5_000));
    w.validate().unwrap();
}

#[test]
fn nothing_is_taken_before_the_grace_ends() {
    let mut w = fixture();
    let seizure = order(&mut w, DEBTOR, OrderAction::Seizure, None);
    w.set_tick(Tick::new(6)).unwrap();
    assert_eq!(
        garnish(&mut w, "garnish-1", COURT, seizure, 0),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(held(&w, WALLET), 8_000);
}

#[test]
fn only_a_standing_seizure_order_against_the_debtor_and_its_authorized_executor_can_take() {
    let mut w = fixture();
    let seizure = order(&mut w, DEBTOR, OrderAction::Seizure, None);
    let custody = order(&mut w, DEBTOR, OrderAction::Custody, None);
    let stranger = order(&mut w, OTHER, OrderAction::Seizure, None);
    let lapsed = order(&mut w, DEBTOR, OrderAction::Seizure, Some(5));
    w.set_tick(Tick::new(7)).unwrap();
    let refused = Err(WorldError::InvalidLegalOrder);
    assert_eq!(garnish(&mut w, "g-1", COURT, 999, 0), refused);
    assert_eq!(garnish(&mut w, "g-2", COURT, custody, 0), refused);
    assert_eq!(garnish(&mut w, "g-3", COURT, stranger, 0), refused);
    assert_eq!(garnish(&mut w, "g-4", COURT, lapsed, 0), refused);
    // The creditor is not an executor.
    assert_eq!(garnish(&mut w, "g-5", LENDER_ORG, seizure, 0), refused);
    assert_eq!(held(&w, WALLET), 8_000);
    assert!(garnish(&mut w, "g-6", COURT, seizure, 0).is_ok());
    assert_eq!(held(&w, WALLET), 0);
}

#[test]
fn validation_rechecks_the_order_and_the_executor() {
    let mut w = fixture();
    let seizure = order(&mut w, DEBTOR, OrderAction::Seizure, None);
    let custody = order(&mut w, DEBTOR, OrderAction::Custody, None);
    w.set_tick(Tick::new(7)).unwrap();
    garnish(&mut w, "garnish-1", COURT, seizure, 3_000).unwrap();
    let rejects = |edit: &dyn Fn(&mut Value)| {
        let original = serde_json::to_value(&w).unwrap();
        let mut forged = original.clone();
        edit(&mut forged);
        assert_ne!(original, forged, "unchanged forgery");
        assert!(serde_json::from_value::<World>(forged).is_err());
    };
    fn command(s: &mut Value) -> &mut Value {
        &mut s["obligation_journal"]["receipts"][1]["input"]["command"]
    }
    rejects(&|s| command(s)["executor"] = json!(1));
    rejects(&|s| command(s)["order"] = json!(custody));
    rejects(&|s| command(s)["protected"] = json!(0));
    rejects(&|s| {
        s["obligation_journal"]["receipts"][1]
            .as_object_mut()
            .unwrap()
            .remove("authority_sequence");
    });
}
