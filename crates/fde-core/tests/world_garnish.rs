//! Garnishment (arrears plan, slice A2): the executor of a seizure order pays
//! a debt past its grace from the debtor's own account, without the debtor's
//! consent, leaving a protected balance. Authority is checked in core.
//!
//! Seizure (slice A3): under the same order the executor moves the debtor's
//! goods into its own custody account, and pays the debt from that account
//! with what their sale brought.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, LifecycleMode, Organization},
    justice::{AuthorityGrant, Competency, Justice, LegalProfile, OrderAction},
    people::{ActionTemplateConfig, DecisionConfig, Health, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        ArrearsTerms, Bond, DissolutionWarrant, Hostage, Household, Injury, InterestRule,
        LifeChange, LifecycleRequest, ObligationCommand, ObligationId, ObligationInput,
        ObligationKind, ObligationOutcome, ObligationReceipt, ObligationStatus, ObligationTerms,
        OfferTerms, RestitutionInput, RestitutionReceipt, RobberyInput, RobberyReceipt, Servitude,
        StatusObservation, World, WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const LENDER: AccountId = AccountId(1);
const WALLET: AccountId = AccountId(3);
const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const CUSTODY: AccountId = AccountId(2);
const DEBTOR: PersonId = PersonId(9);
const OTHER: PersonId = PersonId(10);
const LENDER_ORG: OrganizationId = OrganizationId(1);
const COURT: OrganizationId = OrganizationId(7);
const FIRM_ORG: OrganizationId = OrganizationId(8);
const FIRM: AccountId = AccountId(4);
const RECEIVER: PersonId = PersonId(11);
const KIN_WALLET: AccountId = AccountId(5);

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
    let mut food = ResourceDefinition::stock(FOOD, "food", "goods", "unit");
    food.transferable = true;
    catalogue.insert(food).unwrap();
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
    economy.initialize(WALLET, FOOD, q(5_000), "seed").unwrap();
    economy
        .initialize(CUSTODY, CREDITS, q(4_000), "seed")
        .unwrap();
    // A firm holding 6 credits, with one member.
    economy
        .create_account(AccountOwner::Organization(FIRM_ORG), None)
        .unwrap();
    economy.initialize(FIRM, CREDITS, q(6_000), "seed").unwrap();
    // The debtor's relative holds 3 credits.
    economy
        .create_account(AccountOwner::Person(OTHER), None)
        .unwrap();
    economy
        .initialize(KIN_WALLET, CREDITS, q(3_000), "seed")
        .unwrap();
    let mut organizations = [LENDER_ORG, COURT, FIRM_ORG].map(|id| {
        Organization::new(
            id,
            "organization",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap()
    });
    organizations[2].add_member(OTHER, Tick::ZERO).unwrap();
    // The scenario marks the firm as dissolvable; the lender is not.
    organizations[2].set_lifecycle_mode(LifecycleMode::Dynamic);
    organizations[2].capacities = vec![("operating".into(), 1)];
    organizations[0].add_member(RECEIVER, Tick::ZERO).unwrap();
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: COURT,
            competencies: vec![Competency::IssueOrder, Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let people = [DEBTOR, OTHER, RECEIVER].map(|id| {
        let mut person = Individual::new(id, "person");
        person.relations.membership = match id {
            OTHER => Some(FIRM_ORG),
            RECEIVER => Some(LENDER_ORG),
            _ => None,
        };
        (id, person)
    });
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

fn seize(
    w: &mut World,
    id: &str,
    order: u64,
    good: ResourceId,
    amount: i64,
) -> Result<ObligationReceipt, WorldError> {
    seize_into(w, id, order, (WALLET, CUSTODY), good, amount)
}

fn seize_into(
    w: &mut World,
    id: &str,
    order: u64,
    (from, custody): (AccountId, AccountId),
    good: ResourceId,
    amount: i64,
) -> Result<ObligationReceipt, WorldError> {
    let input = command(
        w,
        id,
        ObligationCommand::Seize {
            executor: COURT,
            order,
            obligation: ObligationId(1),
            from,
            custody,
            good,
            amount: q(amount),
        },
    );
    w.apply_obligation(input)
}

fn goods(w: &World, account: AccountId) -> i64 {
    w.economy().try_available(account, FOOD).unwrap().scaled()
}

#[test]
fn seized_goods_move_into_custody_and_the_debt_is_paid_only_by_money() {
    let mut w = fixture();
    let order = order(&mut w, DEBTOR, OrderAction::Seizure, None);
    w.set_tick(Tick::new(7)).unwrap();
    let receipt = seize(&mut w, "seize-1", order, FOOD, 3_000).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Seized { amount: q(3_000) }
    );
    assert_eq!(receipt.ledger_ids.len(), 1);
    assert_eq!((goods(&w, WALLET), goods(&w, CUSTODY)), (2_000, 3_000));
    // Taking goods pays nothing by itself.
    assert_eq!(w.obligations()[0].principal_outstanding, q(10_000));
    // More than is there: what is there.
    let receipt = seize(&mut w, "seize-2", order, FOOD, 9_000).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Seized { amount: q(2_000) }
    );
    let receipt = seize(&mut w, "seize-3", order, FOOD, 1_000).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Short {
            available: Quantity::ZERO
        }
    );
    assert_eq!((goods(&w, WALLET), goods(&w, CUSTODY)), (0, 5_000));
    // The executor pays the debt from its custody account.
    let input = command(
        &w,
        "remit-1",
        ObligationCommand::Remit {
            executor: COURT,
            order,
            obligation: ObligationId(1),
            custody: CUSTODY,
            amount: q(99_000),
        },
    );
    let receipt = w.apply_obligation(input).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Paid {
            principal: q(4_000),
            interest: Quantity::ZERO
        }
    );
    assert_eq!((held(&w, CUSTODY), held(&w, LENDER)), (0, 4_000));
    assert_eq!(
        held(&w, WALLET),
        8_000,
        "the debtor's money was not touched"
    );
    assert_eq!(w.obligations()[0].principal_outstanding, q(6_000));
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
}

#[test]
fn a_seizure_needs_the_order_the_debtor_s_goods_and_the_executor_s_custody() {
    let mut w = fixture();
    let standing = order(&mut w, DEBTOR, OrderAction::Seizure, None);
    w.set_tick(Tick::new(6)).unwrap();
    assert_eq!(
        seize(&mut w, "s-0", standing, FOOD, 1_000),
        Err(WorldError::InvalidReference),
        "inside the grace"
    );
    w.set_tick(Tick::new(7)).unwrap();
    assert_eq!(
        seize(&mut w, "s-1", 999, FOOD, 1_000),
        Err(WorldError::InvalidLegalOrder)
    );
    let binding = Err(WorldError::InvalidBinding);
    // Not the debtor's account; not the executor's custody; money is garnished,
    // not seized.
    assert_eq!(
        seize_into(&mut w, "s-2", standing, (LENDER, CUSTODY), FOOD, 1_000),
        binding
    );
    assert_eq!(
        seize_into(&mut w, "s-3", standing, (WALLET, LENDER), FOOD, 1_000),
        binding
    );
    assert_eq!(seize(&mut w, "s-4", standing, CREDITS, 1_000), binding);
    assert_eq!(goods(&w, WALLET), 5_000);
}

#[test]
fn validation_rechecks_a_seizure() {
    let mut w = fixture();
    let standing = order(&mut w, DEBTOR, OrderAction::Seizure, None);
    w.set_tick(Tick::new(7)).unwrap();
    seize(&mut w, "seize-1", standing, FOOD, 3_000).unwrap();
    w.validate().unwrap();
    let rejects = |edit: &dyn Fn(&mut Value)| {
        let mut forged = serde_json::to_value(&w).unwrap();
        edit(&mut forged);
        assert!(serde_json::from_value::<World>(forged).is_err());
    };
    fn receipt(s: &mut Value) -> &mut Value {
        &mut s["obligation_journal"]["receipts"][1]
    }
    rejects(&|s| receipt(s)["input"]["command"]["custody"] = json!(1));
    rejects(&|s| receipt(s)["input"]["command"]["amount"] = json!(1_000));
    rejects(&|s| receipt(s)["outcome"]["amount"] = json!(1_000));
    rejects(&|s| receipt(s)["ledger_ids"] = json!([]));
}

/// The firm owes the person 5 credits of wages, due at tick 4.
fn firm_owes(w: &mut World) -> ObligationId {
    let terms = ObligationTerms {
        kind: ObligationKind::Wage,
        debtor: FIRM,
        creditor: WALLET,
        resource: CREDITS,
        principal: q(5_000),
        due_at: Tick::new(4),
        interest: None,
        index: None,
        arrears: None,
        cause: "wages".into(),
    };
    let input = command(
        w,
        "owe-firm",
        ObligationCommand::Create {
            by: AccountOwner::Organization(FIRM_ORG),
            terms,
        },
    );
    w.apply_obligation(input).unwrap().obligation
}

fn garnish_debt(
    w: &mut World,
    id: &str,
    order: u64,
    obligation: ObligationId,
    protected: i64,
) -> Result<ObligationReceipt, WorldError> {
    let input = command(
        w,
        id,
        ObligationCommand::Garnish {
            executor: COURT,
            order,
            obligation,
            amount: q(99_000),
            protected: q(protected),
        },
    );
    w.apply_obligation(input)
}

#[test]
fn a_seizure_order_against_an_organization_lets_its_late_debt_be_garnished() {
    let mut w = fixture();
    let wages = firm_owes(&mut w);
    let against_firm = w
        .issue_seizure_order_against(COURT, FIRM_ORG, OTHER, "district", None)
        .unwrap();
    let issued = w
        .justice()
        .orders
        .iter()
        .find(|o| o.id == against_firm)
        .unwrap();
    assert_eq!(
        (issued.action, issued.target, issued.against),
        (OrderAction::Seizure, OTHER, Some(FIRM_ORG))
    );
    w.set_tick(Tick::new(7)).unwrap();
    let receipt = garnish_debt(&mut w, "garnish-firm", against_firm, wages, 2_000).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Paid {
            principal: q(4_000),
            interest: Quantity::ZERO
        }
    );
    assert_eq!((held(&w, FIRM), held(&w, WALLET)), (2_000, 12_000));
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
}

#[test]
fn an_order_reaches_only_the_debtor_it_names() {
    let mut w = fixture();
    let wages = firm_owes(&mut w);
    let against_person = order(&mut w, DEBTOR, OrderAction::Seizure, None);
    let against_member = order(&mut w, OTHER, OrderAction::Seizure, None);
    let against_firm = w
        .issue_seizure_order_against(COURT, FIRM_ORG, OTHER, "district", None)
        .unwrap();
    w.set_tick(Tick::new(7)).unwrap();
    // Neither an order against a person, nor one against the firm's own
    // member, reaches the firm.
    for (id, order) in [("a", against_person), ("b", against_member)] {
        assert_eq!(
            garnish_debt(&mut w, id, order, wages, 0),
            Err(WorldError::InvalidLegalOrder)
        );
    }
    // An order against the firm does not reach the person it was served on,
    // nor anyone else.
    assert_eq!(
        garnish_debt(&mut w, "c", against_firm, ObligationId(1), 0),
        Err(WorldError::InvalidLegalOrder)
    );
    assert_eq!((held(&w, FIRM), held(&w, WALLET)), (6_000, 8_000));
    // It is served on a living member of the organization.
    assert_eq!(
        w.issue_seizure_order_against(COURT, FIRM_ORG, DEBTOR, "district", None),
        Err(WorldError::InvalidLegalOrder)
    );
    assert!(matches!(
        w.issue_seizure_order_against(COURT, OrganizationId(99), OTHER, "district", None),
        Err(WorldError::MissingOrganization(_))
    ));
    assert_eq!(
        w.issue_seizure_order_against(LENDER_ORG, FIRM_ORG, OTHER, "district", None),
        Err(WorldError::InvalidLegalOrder)
    );
    w.validate().unwrap();
}

#[test]
fn validation_rejects_a_garnishment_of_an_organization_under_an_order_against_a_person() {
    let mut w = fixture();
    let wages = firm_owes(&mut w);
    let against_firm = w
        .issue_seizure_order_against(COURT, FIRM_ORG, OTHER, "district", None)
        .unwrap();
    w.set_tick(Tick::new(7)).unwrap();
    garnish_debt(&mut w, "garnish-firm", against_firm, wages, 0).unwrap();
    let mut json = serde_json::to_value(&w).unwrap();
    let orders = json["justice"]["orders"].as_array_mut().unwrap();
    let forged = orders
        .iter_mut()
        .find(|o| o["against"] == FIRM_ORG.0)
        .expect("the order names the firm");
    forged.as_object_mut().unwrap().remove("against");
    let rejected = serde_json::from_value::<World>(json)
        .map_err(|_| ())
        .and_then(|world| world.validate().map_err(|_| ()));
    assert!(rejected.is_err());
}

/// A dissolution of `source` into the lender's organization that `source`
/// itself has not authorized: the named actor is no member of it.
fn forced(w: &World, source: OrganizationId, order: Option<u64>) -> LifecycleRequest {
    let mut request = LifecycleRequest::dissolve(source, LENDER_ORG, RECEIVER, w.tick());
    request.source_authorization.actor = DEBTOR;
    request.warrant = order.map(|order| DissolutionWarrant {
        order,
        executor: COURT,
    });
    request
}

#[test]
fn a_court_s_dissolution_order_dissolves_a_dissolvable_organization_without_its_consent() {
    let mut w = fixture();
    firm_owes(&mut w);
    // Without an order the firm's own consent is needed.
    let unordered = forced(&w, FIRM_ORG, None);
    assert!(w.dissolve_organization(unordered).is_err());
    let order = w
        .issue_dissolution_order(COURT, FIRM_ORG, OTHER, "district", None)
        .unwrap();
    let request = forced(&w, FIRM_ORG, Some(order));
    w.dissolve_organization(request).unwrap();
    assert!(w.institutions().organizations[&FIRM_ORG].dissolved);
    // Its account, with what it holds and owes, passes to the successor.
    assert_eq!(
        w.economy().accounts[&FIRM].owner,
        AccountOwner::Organization(LENDER_ORG)
    );
    assert_eq!(held(&w, FIRM), 6_000);
    assert_eq!(w.obligations()[1].status, ObligationStatus::Open);
    let entry = w.lifecycle_journal().last().unwrap();
    assert_eq!(
        entry
            .warrant
            .as_ref()
            .map(|warrant| (warrant.order, warrant.executor)),
        Some((order, COURT))
    );
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
}

#[test]
fn a_dissolution_order_must_stand_against_that_organization_and_respect_its_mark() {
    let mut w = fixture();
    let seizure = w
        .issue_seizure_order_against(COURT, FIRM_ORG, OTHER, "district", None)
        .unwrap();
    let against_lender = w
        .issue_dissolution_order(COURT, LENDER_ORG, RECEIVER, "district", None)
        .unwrap();
    let against_firm = w
        .issue_dissolution_order(COURT, FIRM_ORG, OTHER, "district", None)
        .unwrap();
    // A seizure order, or an order against someone else, dissolves nothing.
    for order in [seizure, against_lender, 99] {
        let request = forced(&w, FIRM_ORG, Some(order));
        assert_eq!(
            w.dissolve_organization(request),
            Err(WorldError::InvalidLegalOrder)
        );
    }
    // The executor needs the authority.
    let mut request = forced(&w, FIRM_ORG, Some(against_firm));
    request.warrant.as_mut().unwrap().executor = LENDER_ORG;
    assert_eq!(
        w.dissolve_organization(request),
        Err(WorldError::InvalidLegalOrder)
    );
    // A warrant dissolves; it does not merge.
    let mut request = forced(&w, FIRM_ORG, Some(against_firm));
    request.dissolve = false;
    assert!(w.merge_organizations(request).is_err());
    // An organization the scenario did not mark as dissolvable stays.
    let mut request = LifecycleRequest::dissolve(LENDER_ORG, FIRM_ORG, OTHER, w.tick());
    request.source_authorization.actor = DEBTOR;
    request.warrant = Some(DissolutionWarrant {
        order: against_lender,
        executor: COURT,
    });
    assert!(matches!(
        w.dissolve_organization(request),
        Err(WorldError::Institution(_))
    ));
    assert!(
        w.institutions()
            .organizations
            .values()
            .all(|o| !o.dissolved)
    );
    // Only orders of that kind name an organization this way.
    assert!(matches!(
        w.issue_dissolution_order(COURT, OrganizationId(99), OTHER, "district", None),
        Err(WorldError::MissingOrganization(_))
    ));
    w.validate().unwrap();
}

#[test]
fn validation_rejects_a_forced_dissolution_whose_order_does_not_stand() {
    let mut w = fixture();
    let seizure = w
        .issue_seizure_order_against(COURT, FIRM_ORG, OTHER, "district", None)
        .unwrap();
    let order = w
        .issue_dissolution_order(COURT, FIRM_ORG, OTHER, "district", None)
        .unwrap();
    let request = forced(&w, FIRM_ORG, Some(order));
    w.dissolve_organization(request).unwrap();
    let json = serde_json::to_value(&w).unwrap();
    let forge = |change: &dyn Fn(&mut Value)| {
        let mut forged = json.clone();
        change(&mut forged["lifecycle_journal"][0]["warrant"]);
        serde_json::from_value::<World>(forged)
            .map_err(|_| ())
            .and_then(|world| world.validate().map_err(|_| ()))
    };
    assert!(forge(&|_| {}).is_ok());
    assert!(forge(&|warrant| warrant["order"] = json!(seizure)).is_err());
    assert!(forge(&|warrant| warrant["executor"] = json!(LENDER_ORG.0)).is_err());
    assert!(forge(&|warrant| warrant["order"] = json!(99)).is_err());
}

fn take(
    w: &mut World,
    id: &str,
    taker: AccountOwner,
    protected: i64,
) -> Result<ObligationReceipt, WorldError> {
    take_by(w, id, taker, RECEIVER, protected)
}

fn take_by(
    w: &mut World,
    id: &str,
    taker: AccountOwner,
    hand: PersonId,
    protected: i64,
) -> Result<ObligationReceipt, WorldError> {
    let input = command(
        w,
        id,
        ObligationCommand::Take {
            taker,
            hand,
            from: None,
            obligation: ObligationId(1),
            amount: q(99_000),
            protected: q(protected),
        },
    );
    w.apply_obligation(input)
}

/// Force without legal authority: the creditor takes a late debt from the
/// debtor with no order at all. It happens, it conserves money, and it is
/// on the record as an offence.
#[test]
fn a_creditor_takes_a_late_debt_by_force_and_it_is_recorded_as_an_offence() {
    let mut w = fixture();
    let lender = AccountOwner::Organization(LENDER_ORG);
    w.set_tick(Tick::new(7)).unwrap();
    assert!(w.justice().orders.is_empty());
    let receipt = take(&mut w, "take-1", lender, 3_000).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Paid {
            principal: q(5_000),
            interest: Quantity::ZERO
        }
    );
    assert_eq!(receipt.authority_sequence, None);
    assert_eq!((held(&w, WALLET), held(&w, LENDER)), (3_000, 5_000));
    let offences = w.offences();
    assert_eq!(offences.len(), 1);
    let offence = &offences[0];
    assert_eq!(
        (offence.sequence, offence.receipt, offence.tick),
        (1, receipt.sequence, Tick::new(7))
    );
    assert_eq!(
        (offence.offender, offence.hand, offence.victim),
        (lender, RECEIVER, AccountOwner::Person(DEBTOR))
    );
    assert_eq!(
        (offence.obligation, offence.resource, offence.taken),
        (ObligationId(1), CREDITS, q(5_000))
    );
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
    // Nothing above the protected balance: nothing taken, no new offence.
    let receipt = take(&mut w, "take-2", lender, 3_000).unwrap();
    assert!(matches!(receipt.outcome, ObligationOutcome::Short { .. }));
    assert_eq!(w.offences().len(), 1);
    // A taking under a court's order is not an offence.
    let seizure = order(&mut w, DEBTOR, OrderAction::Seizure, None);
    garnish(&mut w, "garnish-1", COURT, seizure, 0).unwrap();
    assert_eq!(w.offences().len(), 1);
    w.validate().unwrap();
}

#[test]
fn only_the_creditor_takes_and_only_a_late_debt() {
    let mut w = fixture();
    let lender = AccountOwner::Organization(LENDER_ORG);
    w.set_tick(Tick::new(6)).unwrap();
    // Inside the grace nothing is owed yet that could be taken.
    assert_eq!(
        take(&mut w, "early", lender, 0),
        Err(WorldError::InvalidReference)
    );
    w.set_tick(Tick::new(7)).unwrap();
    for (id, taker) in [
        ("court", AccountOwner::Organization(COURT)),
        ("stranger", AccountOwner::Person(OTHER)),
        ("debtor", AccountOwner::Person(DEBTOR)),
    ] {
        assert_eq!(take(&mut w, id, taker, 0), Err(WorldError::InvalidBinding));
    }
    assert!(w.offences().is_empty());
    assert_eq!(held(&w, WALLET), 8_000);
    w.validate().unwrap();
}

#[test]
fn validation_requires_the_offence_of_every_taking() {
    let mut w = fixture();
    w.set_tick(Tick::new(7)).unwrap();
    take(&mut w, "take-1", AccountOwner::Organization(LENDER_ORG), 0).unwrap();
    let json = serde_json::to_value(&w).unwrap();
    let forge = |change: &dyn Fn(&mut Value)| {
        let mut forged = json.clone();
        change(&mut forged["obligation_journal"]);
        serde_json::from_value::<World>(forged)
            .map_err(|_| ())
            .and_then(|world| world.validate().map_err(|_| ()))
    };
    assert!(forge(&|_| {}).is_ok());
    // The offence erased, shrunk, or blamed on someone else.
    assert!(
        forge(&|journal| {
            journal.as_object_mut().unwrap().remove("offences");
        })
        .is_err()
    );
    assert!(forge(&|journal| journal["offences"][0]["taken"] = json!(1_000)).is_err());
    assert!(
        forge(&|journal| journal["offences"][0]["offender"] = json!({"organization": COURT.0}))
            .is_err()
    );
    // An offence nobody committed.
    assert!(
        forge(&|journal| {
            let mut extra = journal["offences"][0].clone();
            extra["sequence"] = json!(2);
            journal["offences"].as_array_mut().unwrap().push(extra);
        })
        .is_err()
    );
}

/// The taking is done by a named person: a living, free member of the
/// creditor organization. The offence names them.
#[test]
fn a_taking_needs_a_free_living_member_of_the_creditor_as_its_hand() {
    let mut w = fixture();
    let lender = AccountOwner::Organization(LENDER_ORG);
    w.set_tick(Tick::new(7)).unwrap();
    // Not a member of the lender, or nobody at all.
    for (id, hand) in [
        ("other", OTHER),
        ("debtor", DEBTOR),
        ("nobody", PersonId(999)),
    ] {
        assert_eq!(
            take_by(&mut w, id, lender, hand, 0),
            Err(WorldError::InvalidBinding)
        );
    }
    // A member in custody collects nothing.
    let custody = order(&mut w, RECEIVER, OrderAction::Custody, None);
    w.execute_legal_order(
        fde_core::world::OrderExecutionInput {
            input_id: "detain".into(),
            order_id: custody,
            target: RECEIVER,
            action: OrderAction::Custody,
            observed_at: w.tick(),
            confirmation: fde_core::world::WorldConfirmation::Confirmed,
            source: "host".into(),
            proof: "proof-detain".into(),
        },
        COURT,
    )
    .unwrap();
    assert_eq!(
        take_by(&mut w, "detained", lender, RECEIVER, 0),
        Err(WorldError::InvalidBinding)
    );
    assert!(w.offences().is_empty());
    assert_eq!(held(&w, WALLET), 8_000);
    w.validate().unwrap();
}

fn harm(
    w: &mut World,
    id: &str,
    taker: AccountOwner,
    hand: PersonId,
    severity: u16,
    heal_ticks: u64,
) -> Result<ObligationReceipt, WorldError> {
    let input = command(
        w,
        id,
        ObligationCommand::Harm {
            taker,
            hand,
            victim: None,
            obligation: ObligationId(1),
            severity,
            heal_ticks,
        },
    );
    w.apply_obligation(input)
}

/// Violence over a late debt: the creditor's collector injures the debtor.
/// No money moves and the debt is untouched; the debtor is injured for the
/// declared time and then heals; the act is an offence on the record.
#[test]
fn a_collector_injures_a_late_debtor_who_then_heals() {
    let mut w = fixture();
    let lender = AccountOwner::Organization(LENDER_ORG);
    w.set_tick(Tick::new(7)).unwrap();
    let owed = w.obligation_owed(ObligationId(1), Tick::new(7)).unwrap();
    let receipt = harm(&mut w, "harm-1", lender, RECEIVER, 40, 6).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Harmed);
    assert!(receipt.ledger_ids.is_empty());
    assert_eq!((held(&w, WALLET), held(&w, LENDER)), (8_000, 0));
    assert_eq!(
        w.obligation_owed(ObligationId(1), Tick::new(7)).unwrap(),
        owed
    );
    let debtor = &w.people()[&DEBTOR];
    assert_eq!(debtor.health, Health::Injured(40));
    assert_eq!(debtor.injured_until, Some(Tick::new(13)));
    let offence = &w.offences()[0];
    assert_eq!(
        (offence.offender, offence.hand, offence.victim),
        (lender, RECEIVER, AccountOwner::Person(DEBTOR))
    );
    assert_eq!(offence.taken, Quantity::ZERO);
    assert_eq!(
        offence.injury,
        Some(Injury {
            severity: 40,
            heals_at: Tick::new(13)
        })
    );
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
    // A lighter blow does not shorten or soften what is already there.
    w.set_tick(Tick::new(9)).unwrap();
    harm(&mut w, "harm-2", lender, RECEIVER, 10, 1).unwrap();
    let debtor = &w.people()[&DEBTOR];
    assert_eq!(debtor.health, Health::Injured(40));
    assert_eq!(debtor.injured_until, Some(Tick::new(13)));
    assert_eq!(w.offences().len(), 2);
    w.set_tick(Tick::new(12)).unwrap();
    assert_eq!(w.people()[&DEBTOR].health, Health::Injured(40));
    w.set_tick(Tick::new(13)).unwrap();
    let debtor = &w.people()[&DEBTOR];
    assert_eq!(
        (debtor.health, debtor.injured_until),
        (Health::Healthy, None)
    );
    w.validate().unwrap();
}

#[test]
fn harm_is_refused_without_a_late_debt_the_creditor_and_a_real_injury() {
    let mut w = fixture();
    let lender = AccountOwner::Organization(LENDER_ORG);
    w.set_tick(Tick::new(6)).unwrap();
    assert_eq!(
        harm(&mut w, "early", lender, RECEIVER, 40, 6),
        Err(WorldError::InvalidReference)
    );
    w.set_tick(Tick::new(7)).unwrap();
    let bound = Err(WorldError::InvalidBinding);
    assert_eq!(
        harm(
            &mut w,
            "court",
            AccountOwner::Organization(COURT),
            RECEIVER,
            40,
            6
        ),
        bound
    );
    assert_eq!(harm(&mut w, "hand", lender, OTHER, 40, 6), bound);
    for (id, severity, heal_ticks) in [("none", 0, 6), ("over", 101, 6), ("instant", 40, 0)] {
        assert_eq!(
            harm(&mut w, id, lender, RECEIVER, severity, heal_ticks),
            bound
        );
    }
    assert!(w.offences().is_empty());
    assert_eq!(w.people()[&DEBTOR].health, Health::Healthy);
    w.validate().unwrap();
}

fn household(id: u32, members: &[PersonId]) -> Household {
    Household {
        id,
        members: members.to_vec(),
    }
}

/// A scenario declares who lives as one household.
#[test]
fn households_are_declared_validated_and_kept() {
    let mut w = fixture();
    assert!(w.households().is_empty());
    assert_eq!(w.household_of(DEBTOR), None);
    w.declare_households(vec![household(1, &[DEBTOR, OTHER])])
        .unwrap();
    assert_eq!(w.household_of(OTHER).map(|h| h.id), Some(1));
    assert_eq!(w.household_of(RECEIVER), None);
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
    for bad in [
        // Nobody, a stranger, the same person twice.
        vec![household(1, &[])],
        vec![household(1, &[DEBTOR, PersonId(999)])],
        vec![household(1, &[DEBTOR, DEBTOR])],
        // Out of order, and one person in two households.
        vec![household(1, &[OTHER, DEBTOR])],
        vec![household(2, &[DEBTOR]), household(1, &[OTHER])],
        vec![
            household(1, &[DEBTOR, OTHER]),
            household(2, &[OTHER, RECEIVER]),
        ],
    ] {
        assert_eq!(w.declare_households(bad), Err(WorldError::InvalidBinding));
    }
    assert_eq!(w.household_of(DEBTOR).map(|h| h.id), Some(1));
}

fn take_from(w: &mut World, id: &str, from: AccountId) -> Result<ObligationReceipt, WorldError> {
    let input = command(
        w,
        id,
        ObligationCommand::Take {
            taker: AccountOwner::Organization(LENDER_ORG),
            hand: RECEIVER,
            from: Some(from),
            obligation: ObligationId(1),
            amount: q(99_000),
            protected: Quantity::ZERO,
        },
    );
    w.apply_obligation(input)
}

/// Kin liability: the creditor takes a late debt from a member of the
/// debtor's household. It pays the debtor's debt, and the relative is the
/// victim on the record.
#[test]
fn a_late_debt_is_taken_from_the_debtor_s_household() {
    let mut w = fixture();
    w.set_tick(Tick::new(7)).unwrap();
    // No household declared: the relative is a stranger.
    assert_eq!(
        take_from(&mut w, "stranger", KIN_WALLET),
        Err(WorldError::InvalidBinding)
    );
    w.declare_households(vec![household(1, &[DEBTOR, OTHER])])
        .unwrap();
    // Not a relative's account, and not the debtor's own.
    for (id, from) in [("firm", FIRM), ("own", WALLET), ("lender", LENDER)] {
        assert_eq!(take_from(&mut w, id, from), Err(WorldError::InvalidBinding));
    }
    let receipt = take_from(&mut w, "kin", KIN_WALLET).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Paid {
            principal: q(3_000),
            interest: Quantity::ZERO
        }
    );
    assert_eq!(
        (held(&w, WALLET), held(&w, KIN_WALLET), held(&w, LENDER)),
        (8_000, 0, 3_000)
    );
    let owed = w.obligation_owed(ObligationId(1), Tick::new(7)).unwrap();
    assert_eq!(owed.principal, q(7_000));
    let offence = &w.offences()[0];
    assert_eq!(offence.victim, AccountOwner::Person(OTHER));
    assert_eq!(offence.taken, q(3_000));
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
}

fn bind(
    w: &mut World,
    id: &str,
    taker: AccountOwner,
    hand: PersonId,
    employer: AccountId,
) -> Result<ObligationReceipt, WorldError> {
    let input = command(
        w,
        id,
        ObligationCommand::Bind {
            taker,
            hand,
            obligation: ObligationId(1),
            employer,
        },
    );
    w.apply_obligation(input)
}

/// Debt bondage: the creditor binds the debtor of a late debt to work for a
/// named employer. Nothing moves; the bond is an offence on the record, it
/// keeps the person where they are, and it ends when the debt is closed.
#[test]
fn a_late_debtor_is_bound_to_an_employer_until_the_debt_is_closed() {
    let mut w = fixture();
    let lender = AccountOwner::Organization(LENDER_ORG);
    w.set_tick(Tick::new(7)).unwrap();
    assert_eq!(w.bond_of(DEBTOR), None);
    // Free people who try to travel fail on the route, not on a bond.
    let free = w.start_travel(DEBTOR, "nowhere").unwrap_err();
    assert_ne!(free, WorldError::Busy);
    let receipt = bind(&mut w, "bind-1", lender, RECEIVER, FIRM).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Bound);
    assert!(receipt.ledger_ids.is_empty());
    assert_eq!(
        w.bond_of(DEBTOR),
        Some(Bond {
            obligation: ObligationId(1),
            employer: FIRM,
            since: Tick::new(7),
        })
    );
    let offence = &w.offences()[0];
    assert_eq!(
        (offence.offender, offence.hand, offence.victim),
        (lender, RECEIVER, AccountOwner::Person(DEBTOR))
    );
    assert_eq!(
        (offence.taken, offence.bound_to),
        (Quantity::ZERO, Some(FIRM))
    );
    // The bound cannot leave.
    assert_eq!(w.start_travel(DEBTOR, "nowhere"), Err(WorldError::Busy));
    // Nobody is bound twice.
    assert_eq!(
        bind(&mut w, "bind-2", lender, RECEIVER, FIRM),
        Err(WorldError::InvalidBinding)
    );
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
    // The creditor writes the debt off: the bond is over.
    let input = command(
        &w,
        "forgive",
        ObligationCommand::WriteOff {
            by: lender,
            obligation: ObligationId(1),
        },
    );
    w.apply_obligation(input).unwrap();
    assert_eq!(w.bond_of(DEBTOR), None);
    assert_ne!(w.start_travel(DEBTOR, "nowhere"), Err(WorldError::Busy));
    w.validate().unwrap();
}

#[test]
fn a_bond_needs_a_late_debt_the_creditor_and_an_employing_organization() {
    let mut w = fixture();
    let lender = AccountOwner::Organization(LENDER_ORG);
    w.set_tick(Tick::new(6)).unwrap();
    assert_eq!(
        bind(&mut w, "early", lender, RECEIVER, FIRM),
        Err(WorldError::InvalidReference)
    );
    w.set_tick(Tick::new(7)).unwrap();
    let bound = Err(WorldError::InvalidBinding);
    assert_eq!(
        bind(
            &mut w,
            "court",
            AccountOwner::Organization(COURT),
            RECEIVER,
            FIRM
        ),
        bound
    );
    assert_eq!(bind(&mut w, "hand", lender, OTHER, FIRM), bound);
    // A person's wallet and a missing account employ nobody.
    assert_eq!(bind(&mut w, "kin", lender, RECEIVER, KIN_WALLET), bound);
    assert_eq!(bind(&mut w, "none", lender, RECEIVER, AccountId(99)), bound);
    assert!(w.offences().is_empty());
    assert_eq!(w.bond_of(DEBTOR), None);
    w.validate().unwrap();
}

fn harm_kin(w: &mut World, id: &str, victim: PersonId) -> Result<ObligationReceipt, WorldError> {
    let input = command(
        w,
        id,
        ObligationCommand::Harm {
            taker: AccountOwner::Organization(LENDER_ORG),
            hand: RECEIVER,
            victim: Some(victim),
            obligation: ObligationId(1),
            severity: 30,
            heal_ticks: 4,
        },
    );
    w.apply_obligation(input)
}

/// Harm to kin: the collector injures a member of the debtor's household
/// over the debtor's late debt. The relative is the victim on the record.
#[test]
fn a_relative_of_a_late_debtor_is_injured_in_their_place() {
    let mut w = fixture();
    w.set_tick(Tick::new(7)).unwrap();
    // A stranger to the debtor is not harmed over this debt.
    assert_eq!(
        harm_kin(&mut w, "stranger", OTHER),
        Err(WorldError::InvalidBinding)
    );
    w.declare_households(vec![household(1, &[DEBTOR, OTHER, RECEIVER])])
        .unwrap();
    // Not the debtor named as a relative, not the hand, not a nobody.
    for (id, victim) in [
        ("self", DEBTOR),
        ("hand", RECEIVER),
        ("none", PersonId(999)),
    ] {
        assert_eq!(
            harm_kin(&mut w, id, victim),
            Err(WorldError::InvalidBinding)
        );
    }
    let receipt = harm_kin(&mut w, "kin", OTHER).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Harmed);
    assert_eq!(w.people()[&OTHER].health, Health::Injured(30));
    assert_eq!(w.people()[&OTHER].injured_until, Some(Tick::new(11)));
    assert_eq!(w.people()[&DEBTOR].health, Health::Healthy);
    let offence = &w.offences()[0];
    assert_eq!(offence.victim, AccountOwner::Person(OTHER));
    assert_eq!(offence.obligation, ObligationId(1));
    assert!(offence.injury.is_some());
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
}

/// The debt outlives the debtor: after their death it is still taken from
/// the household they left.
#[test]
fn a_dead_debtor_s_debt_is_taken_from_the_household() {
    let mut w = fixture();
    w.declare_households(vec![household(1, &[DEBTOR, OTHER])])
        .unwrap();
    w.set_tick(Tick::new(7)).unwrap();
    let death = order(&mut w, DEBTOR, OrderAction::Death, None);
    w.execute_legal_order(
        fde_core::world::OrderExecutionInput {
            input_id: "kill".into(),
            order_id: death,
            target: DEBTOR,
            action: OrderAction::Death,
            observed_at: w.tick(),
            confirmation: fde_core::world::WorldConfirmation::Confirmed,
            source: "host".into(),
            proof: "proof-kill".into(),
        },
        COURT,
    )
    .unwrap();
    // The dead are not harmed or bound, but the relative still pays.
    assert_eq!(
        harm(
            &mut w,
            "harm",
            AccountOwner::Organization(LENDER_ORG),
            RECEIVER,
            40,
            6
        ),
        Err(WorldError::InvalidBinding)
    );
    assert_eq!(
        bind(
            &mut w,
            "bind",
            AccountOwner::Organization(LENDER_ORG),
            RECEIVER,
            FIRM
        ),
        Err(WorldError::InvalidBinding)
    );
    let receipt = take_from(&mut w, "kin", KIN_WALLET).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Paid {
            principal: q(3_000),
            interest: Quantity::ZERO
        }
    );
    assert_eq!(w.offences()[0].victim, AccountOwner::Person(OTHER));
    // And a relative can be hurt for it.
    w.declare_households(vec![household(1, &[DEBTOR, OTHER])])
        .unwrap();
    assert!(harm_kin(&mut w, "harm-kin", OTHER).is_ok());
    w.validate().unwrap();
}

fn rob(
    w: &mut World,
    id: &str,
    robber: PersonId,
    from: AccountId,
    to: AccountId,
    amount: i64,
) -> Result<RobberyReceipt, WorldError> {
    let input = RobberyInput {
        input_id: id.into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: format!("proof-{id}"),
        robber,
        from,
        to,
        resource: CREDITS,
        amount: q(amount),
    };
    w.rob(input)
}

/// Robbery: a person takes money that is not theirs, with no debt and no
/// order. It moves, it is conserved, and it is on the record with a victim.
#[test]
fn a_robbery_moves_money_and_is_recorded_against_the_robber() {
    let mut w = fixture();
    w.set_tick(Tick::new(3)).unwrap();
    assert!(w.robberies().is_empty());
    // Asking for more than is there takes what is there.
    let receipt = rob(&mut w, "rob-1", OTHER, CUSTODY, KIN_WALLET, 9_000).unwrap();
    assert_eq!(
        (receipt.sequence, receipt.tick, receipt.taken),
        (1, Tick::new(3), q(4_000))
    );
    assert_eq!(receipt.victim, AccountOwner::Organization(COURT));
    assert_eq!((held(&w, CUSTODY), held(&w, KIN_WALLET)), (0, 7_000));
    assert_eq!(w.robberies(), std::slice::from_ref(&receipt));
    // An exact retry is the same robbery; a changed one is a conflict.
    assert_eq!(
        rob(&mut w, "rob-1", OTHER, CUSTODY, KIN_WALLET, 9_000).unwrap(),
        receipt
    );
    assert_eq!(
        rob(&mut w, "rob-1", OTHER, CUSTODY, KIN_WALLET, 1_000),
        Err(WorldError::ConflictingInput)
    );
    // Nothing left to take: nothing happens and nothing is recorded.
    assert_eq!(
        rob(&mut w, "rob-2", OTHER, CUSTODY, KIN_WALLET, 1_000),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(w.robberies().len(), 1);
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
    // The record cannot be altered or erased.
    let json = serde_json::to_value(&w).unwrap();
    let mut forged = json.clone();
    forged["robbery_journal"]["receipts"][0]["taken"] = json!(1_000);
    assert!(
        serde_json::from_value::<World>(forged)
            .map_err(|_| ())
            .and_then(|world| world.validate().map_err(|_| ()))
            .is_err()
    );
}

#[test]
fn a_robbery_needs_a_free_living_robber_and_someone_else_s_money() {
    let mut w = fixture();
    w.set_tick(Tick::new(3)).unwrap();
    let bound = Err(WorldError::InvalidBinding);
    // Their own money, into an account that is not theirs, a nobody, nothing.
    assert_eq!(
        rob(&mut w, "own", OTHER, KIN_WALLET, KIN_WALLET, 1_000),
        bound
    );
    assert_eq!(rob(&mut w, "other", OTHER, CUSTODY, WALLET, 1_000), bound);
    assert_eq!(
        rob(&mut w, "nobody", PersonId(999), CUSTODY, KIN_WALLET, 1_000),
        bound
    );
    assert_eq!(rob(&mut w, "zero", OTHER, CUSTODY, KIN_WALLET, 0), bound);
    // In custody nobody robs.
    let custody = order(&mut w, OTHER, OrderAction::Custody, None);
    w.execute_legal_order(
        fde_core::world::OrderExecutionInput {
            input_id: "detain".into(),
            order_id: custody,
            target: OTHER,
            action: OrderAction::Custody,
            observed_at: w.tick(),
            confirmation: fde_core::world::WorldConfirmation::Confirmed,
            source: "host".into(),
            proof: "proof-detain".into(),
        },
        COURT,
    )
    .unwrap();
    assert_eq!(
        rob(&mut w, "held", OTHER, CUSTODY, KIN_WALLET, 1_000),
        bound
    );
    assert!(w.robberies().is_empty());
    assert_eq!(held(&w, CUSTODY), 4_000);
    w.validate().unwrap();
}

fn restore(
    w: &mut World,
    id: &str,
    executor: OrganizationId,
    order: u64,
    from: AccountId,
    amount: i64,
    protected: i64,
) -> Result<RestitutionReceipt, WorldError> {
    let input = RestitutionInput {
        input_id: id.into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: format!("proof-{id}"),
        robbery: 1,
        executor,
        order,
        from,
        amount: q(amount),
        protected: q(protected),
    };
    w.restore_robbery(input)
}

/// Restitution: under a seizure order against the robber, the executor
/// returns what was robbed to the account it was taken from, never more than
/// was taken, and leaves the robber the protected balance.
#[test]
fn an_order_s_executor_returns_what_was_robbed_to_the_victim() {
    let mut w = fixture();
    w.set_tick(Tick::new(3)).unwrap();
    rob(&mut w, "rob-1", OTHER, CUSTODY, KIN_WALLET, 9_000).unwrap();
    assert_eq!((held(&w, CUSTODY), held(&w, KIN_WALLET)), (0, 7_000));
    assert_eq!(w.robbery_outstanding(1), Some(q(4_000)));
    assert_eq!(w.robbery_outstanding(2), None);
    // No order against the robber, or an executor without the authority.
    let wrong = order(&mut w, DEBTOR, OrderAction::Seizure, None);
    let unlawful = Err(WorldError::InvalidLegalOrder);
    assert_eq!(
        restore(&mut w, "r0", COURT, wrong, KIN_WALLET, 1_000, 0),
        unlawful
    );
    let seizure = order(&mut w, OTHER, OrderAction::Seizure, None);
    assert_eq!(
        restore(&mut w, "r0", LENDER_ORG, seizure, KIN_WALLET, 1_000, 0),
        unlawful
    );
    // Only from the robber's own accounts, and a real amount.
    let bound = Err(WorldError::InvalidBinding);
    assert_eq!(
        restore(&mut w, "r0", COURT, seizure, WALLET, 1_000, 0),
        bound
    );
    assert_eq!(
        restore(&mut w, "r0", COURT, seizure, KIN_WALLET, 0, 0),
        bound
    );
    assert!(w.restitutions().is_empty());
    // A part, then what is above the protected balance, then the rest: never
    // more than was taken.
    let first = restore(&mut w, "r1", COURT, seizure, KIN_WALLET, 1_000, 0).unwrap();
    assert_eq!((first.sequence, first.returned), (1, q(1_000)));
    assert_eq!(
        restore(&mut w, "r1", COURT, seizure, KIN_WALLET, 1_000, 0).unwrap(),
        first
    );
    assert_eq!(
        restore(&mut w, "r1", COURT, seizure, KIN_WALLET, 2_000, 0),
        Err(WorldError::ConflictingInput)
    );
    let second = restore(&mut w, "r2", COURT, seizure, KIN_WALLET, 9_000, 5_000).unwrap();
    assert_eq!(second.returned, q(1_000));
    let third = restore(&mut w, "r3", COURT, seizure, KIN_WALLET, 9_000, 0).unwrap();
    assert_eq!(third.returned, q(2_000));
    assert_eq!((held(&w, CUSTODY), held(&w, KIN_WALLET)), (4_000, 3_000));
    assert_eq!(w.robbery_outstanding(1), Some(Quantity::ZERO));
    assert_eq!(
        restore(&mut w, "r4", COURT, seizure, KIN_WALLET, 9_000, 0),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(w.restitutions().len(), 3);
    w.validate().unwrap();
    let json = serde_json::to_value(&w).unwrap();
    let decoded: World = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(decoded, w);
    // More returned than was taken is not a record core accepts.
    let mut forged = json.clone();
    forged["robbery_journal"]["restitutions"][2]["returned"] = json!(3_000);
    assert!(
        serde_json::from_value::<World>(forged)
            .map_err(|_| ())
            .and_then(|world| world.validate().map_err(|_| ()))
            .is_err()
    );
}

fn slay(
    w: &mut World,
    id: &str,
    victim: Option<PersonId>,
) -> Result<ObligationReceipt, WorldError> {
    let input = command(
        w,
        id,
        ObligationCommand::Slay {
            taker: AccountOwner::Organization(LENDER_ORG),
            hand: RECEIVER,
            victim,
            obligation: ObligationId(1),
        },
    );
    w.apply_obligation(input)
}

/// Killing over a debt, with no order: the collector kills a member of the
/// debtor's household. The relative is dead, the debt is untouched, and the
/// killing is an offence on the record against the hand that did it.
#[test]
fn a_relative_of_a_late_debtor_is_killed_and_the_debt_stands() {
    let mut w = fixture();
    w.set_tick(Tick::new(6)).unwrap();
    w.declare_households(vec![household(1, &[DEBTOR, OTHER, RECEIVER])])
        .unwrap();
    // Not before the debt is late.
    assert_eq!(
        slay(&mut w, "early", Some(OTHER)),
        Err(WorldError::InvalidReference)
    );
    w.set_tick(Tick::new(7)).unwrap();
    // Not the debtor named as a relative, not the hand, not a nobody.
    for (id, victim) in [
        ("self", DEBTOR),
        ("hand", RECEIVER),
        ("none", PersonId(999)),
    ] {
        assert_eq!(
            slay(&mut w, id, Some(victim)),
            Err(WorldError::InvalidBinding)
        );
    }
    let owed = w.obligation_owed(ObligationId(1), w.tick()).unwrap();
    let receipt = slay(&mut w, "kin", Some(OTHER)).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Slain);
    assert_ne!(w.people()[&OTHER].life, fde_core::people::LifeState::Alive);
    assert_eq!(w.people()[&DEBTOR].life, fde_core::people::LifeState::Alive);
    assert_eq!(w.obligation_owed(ObligationId(1), w.tick()).unwrap(), owed);
    let offence = &w.offences()[0];
    assert!(offence.killed);
    assert_eq!(offence.victim, AccountOwner::Person(OTHER));
    assert_eq!(offence.hand, RECEIVER);
    assert_eq!(
        (offence.taken, offence.injury, offence.bound_to),
        (q(0), None, None)
    );
    // The same request again is the same killing; the dead are not killed.
    assert_eq!(slay(&mut w, "kin", Some(OTHER)).unwrap(), receipt);
    assert_eq!(
        slay(&mut w, "again", Some(OTHER)),
        Err(WorldError::InvalidBinding)
    );
    assert_eq!(w.offences().len(), 1);
    w.validate().unwrap();
    let json = serde_json::to_value(&w).unwrap();
    let decoded: World = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(decoded, w);
    // A killing cannot be struck from the record.
    let mut forged = json.clone();
    forged["obligation_journal"]["offences"][0]["killed"] = json!(false);
    assert!(
        serde_json::from_value::<World>(forged)
            .map_err(|_| ())
            .and_then(|world| world.validate().map_err(|_| ()))
            .is_err()
    );
}

/// The debtor themself may be killed by the collector: unlike a death the
/// court orders, nothing is settled by it, and the debt stays open.
#[test]
fn a_collector_kills_a_late_debtor_and_the_debt_stays_open() {
    let mut w = fixture();
    w.set_tick(Tick::new(7)).unwrap();
    let receipt = slay(&mut w, "debtor", None).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Slain);
    assert_ne!(w.people()[&DEBTOR].life, fde_core::people::LifeState::Alive);
    assert_eq!(w.offences()[0].victim, AccountOwner::Person(DEBTOR));
    assert!(w.offences()[0].killed);
    assert_eq!(w.obligations()[0].status, ObligationStatus::Open);
    // Nobody else is killed for the debt of the dead.
    w.declare_households(vec![household(1, &[DEBTOR, OTHER])])
        .unwrap();
    assert_eq!(
        slay(&mut w, "after", Some(OTHER)),
        Err(WorldError::InvalidBinding)
    );
    assert_eq!(w.offences().len(), 1);
    w.validate().unwrap();
}

/// A second debt of the debtor's, with interest: 1 credit due at tick 4, 10 %
/// of the principal for every 2 ticks late.
fn interest_debt(w: &mut World) -> ObligationId {
    let terms = ObligationTerms {
        kind: ObligationKind::Loan,
        debtor: WALLET,
        creditor: LENDER,
        resource: CREDITS,
        principal: q(1_000),
        due_at: Tick::new(4),
        interest: Some(InterestRule {
            rate_ppm: 100_000,
            period_ticks: 2,
        }),
        index: None,
        arrears: None,
        cause: "loan".into(),
    };
    let input = command(
        w,
        "owe-2",
        ObligationCommand::Create {
            by: AccountOwner::Person(DEBTOR),
            terms,
        },
    );
    w.apply_obligation(input).unwrap().obligation
}

fn act(w: &mut World, id: &str, what: ObligationCommand) -> Result<ObligationReceipt, WorldError> {
    let input = command(w, id, what);
    w.apply_obligation(input)
}

fn owed(w: &World, debt: ObligationId) -> (i64, i64) {
    let owed = w.obligation_owed(debt, w.tick()).unwrap();
    (owed.principal.scaled(), owed.interest.scaled())
}

/// Voluntary servitude: the debtor binds themself to an employer for a term.
/// It is no offence. The debt stops growing while it lasts, the debtor pays
/// as they go, and may leave: then the debt grows again, without the time
/// served being charged.
#[test]
fn a_debtor_enters_servitude_freely_and_the_debt_stops_growing() {
    let mut w = fixture();
    let debt = interest_debt(&mut w);
    let debtor = AccountOwner::Person(DEBTOR);
    w.set_tick(Tick::new(8)).unwrap();
    assert_eq!(owed(&w, debt), (1_000, 200));
    assert_eq!(w.servitude_of(DEBTOR), None);
    let enter = |by| ObligationCommand::Indenture {
        by,
        obligation: debt,
        employer: FIRM,
        term_ticks: 10,
        index_frozen: false,
    };
    // Only the debtor, to an employing organization, for a real term.
    let bound = Err(WorldError::InvalidBinding);
    assert_eq!(
        act(&mut w, "other", enter(AccountOwner::Person(OTHER))),
        bound
    );
    assert_eq!(
        act(
            &mut w,
            "wallet",
            ObligationCommand::Indenture {
                by: debtor,
                obligation: debt,
                employer: KIN_WALLET,
                term_ticks: 10,
                index_frozen: false,
            }
        ),
        bound
    );
    assert_eq!(
        act(
            &mut w,
            "no-term",
            ObligationCommand::Indenture {
                by: debtor,
                obligation: debt,
                employer: FIRM,
                term_ticks: 0,
                index_frozen: false,
            }
        ),
        bound
    );
    let receipt = act(&mut w, "enter", enter(debtor)).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Indentured);
    assert!(w.offences().is_empty(), "it is a contract, not an offence");
    assert_eq!(
        w.servitude_of(DEBTOR),
        Some(Servitude {
            obligation: debt,
            forced: false,
            employer: FIRM,
            since: Tick::new(8),
            until: Tick::new(18),
            order: None,
            servant: None,
            unending: false,
            index_frozen: false,
            fled_at: None,
        })
    );
    // Nobody serves twice at once, on this debt or another.
    assert_eq!(
        act(&mut w, "twice", enter(debtor)),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(
        act(
            &mut w,
            "other-debt",
            ObligationCommand::Indenture {
                by: debtor,
                obligation: ObligationId(1),
                employer: FIRM,
                term_ticks: 10,
                index_frozen: false,
            }
        ),
        bound
    );
    // Those who serve do not leave the place.
    assert_eq!(w.start_travel(DEBTOR, "nowhere"), Err(WorldError::Busy));
    // Four ticks on, nothing more is owed, and what is paid counts.
    w.set_tick(Tick::new(12)).unwrap();
    assert_eq!(owed(&w, debt), (1_000, 200));
    act(
        &mut w,
        "pay",
        ObligationCommand::Pay {
            by: debtor,
            obligation: debt,
            amount: q(300),
        },
    )
    .unwrap();
    assert_eq!(owed(&w, debt), (900, 0));
    // Somebody else cannot end it; the debtor can.
    let leave = |by| ObligationCommand::Leave {
        by,
        obligation: debt,
    };
    assert_eq!(
        act(&mut w, "pushed", leave(AccountOwner::Person(OTHER))),
        bound
    );
    let left = act(&mut w, "leave", leave(debtor)).unwrap();
    assert_eq!(left.outcome, ObligationOutcome::Left);
    assert_eq!(w.servitude_of(DEBTOR), None);
    assert_ne!(w.start_travel(DEBTOR, "nowhere"), Err(WorldError::Busy));
    // The debt grows again from here: one period two ticks later, on what
    // is left, and nothing for the four ticks served.
    assert_eq!(owed(&w, debt), (900, 0));
    w.set_tick(Tick::new(14)).unwrap();
    assert_eq!(owed(&w, debt), (900, 90));
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
}

/// Servitude ends a debt in bounded time: once the term is served, what is
/// left is written off, whoever asks.
#[test]
fn a_served_term_writes_off_what_is_left_of_the_debt() {
    let mut w = fixture();
    let debt = interest_debt(&mut w);
    w.set_tick(Tick::new(8)).unwrap();
    let discharge = ObligationCommand::Discharge { obligation: debt };
    // Not a debt nobody serves for.
    assert_eq!(
        act(&mut w, "free", discharge.clone()),
        Err(WorldError::InvalidReference)
    );
    act(
        &mut w,
        "enter",
        ObligationCommand::Indenture {
            by: AccountOwner::Person(DEBTOR),
            obligation: debt,
            employer: FIRM,
            term_ticks: 3,
            index_frozen: false,
        },
    )
    .unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    assert_eq!(
        act(&mut w, "early", discharge.clone()),
        Err(WorldError::InvalidReference)
    );
    w.set_tick(Tick::new(11)).unwrap();
    let receipt = act(&mut w, "served", discharge).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::WrittenOff {
            principal: q(1_000),
            interest: q(200),
        }
    );
    assert_eq!(w.obligations()[1].status, ObligationStatus::WrittenOff);
    assert_eq!(w.servitude_of(DEBTOR), None);
    assert_ne!(w.start_travel(DEBTOR, "nowhere"), Err(WorldError::Busy));
    w.validate().unwrap();
}

/// Forced servitude is lawful only under a court's servitude order, carried
/// out by an organization with the authority to execute it. The same order
/// lets that executor take what the servant holds. The servant cannot leave.
#[test]
fn a_court_orders_servitude_and_its_executor_carries_it_out() {
    let mut w = fixture();
    let debt = ObligationId(1);
    let seizure = order(&mut w, DEBTOR, OrderAction::Seizure, None);
    let servitude = order(&mut w, DEBTOR, OrderAction::Servitude, None);
    let other = order(&mut w, OTHER, OrderAction::Servitude, None);
    let sentence = |executor, order| ObligationCommand::Sentence {
        executor,
        order,
        obligation: debt,
        employer: FIRM,
        term_ticks: 20,
        index_frozen: false,
    };
    w.set_tick(Tick::new(6)).unwrap();
    assert_eq!(
        act(&mut w, "early", sentence(COURT, servitude)),
        Err(WorldError::InvalidReference)
    );
    w.set_tick(Tick::new(7)).unwrap();
    let unlawful = Err(WorldError::InvalidLegalOrder);
    assert_eq!(act(&mut w, "seizure", sentence(COURT, seizure)), unlawful);
    assert_eq!(act(&mut w, "not-theirs", sentence(COURT, other)), unlawful);
    assert_eq!(
        act(&mut w, "no-police", sentence(LENDER_ORG, servitude)),
        unlawful
    );
    assert_eq!(w.servitude_of(DEBTOR), None);
    // The order takes nothing before somebody is sentenced under it.
    assert_eq!(
        garnish(&mut w, "no-sentence", COURT, servitude, 3_000),
        unlawful
    );
    let receipt = act(&mut w, "sentence", sentence(COURT, servitude)).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Sentenced);
    assert!(w.offences().is_empty(), "an order was carried out");
    assert_eq!(
        w.servitude_of(DEBTOR),
        Some(Servitude {
            obligation: debt,
            forced: true,
            employer: FIRM,
            since: Tick::new(7),
            until: Tick::new(27),
            order: Some(servitude),
            servant: None,
            unending: false,
            index_frozen: false,
            fled_at: None,
        })
    );
    assert_eq!(w.start_travel(DEBTOR, "nowhere"), Err(WorldError::Busy));
    // The servant does not walk out of a sentence.
    assert_eq!(
        act(
            &mut w,
            "leave",
            ObligationCommand::Leave {
                by: AccountOwner::Person(DEBTOR),
                obligation: debt
            }
        ),
        Err(WorldError::InvalidBinding)
    );
    // Under the same order the executor takes what the servant holds above
    // the protected balance.
    let taken = garnish(&mut w, "serve-1", COURT, servitude, 3_000).unwrap();
    assert_eq!(
        taken.outcome,
        ObligationOutcome::Paid {
            principal: q(5_000),
            interest: q(0),
        }
    );
    assert_eq!(held(&w, WALLET), 3_000);
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
}

fn abduct(w: &mut World, id: &str, victim: PersonId) -> Result<ObligationReceipt, WorldError> {
    act(
        w,
        id,
        ObligationCommand::Abduct {
            taker: AccountOwner::Organization(LENDER_ORG),
            hand: RECEIVER,
            victim,
            obligation: ObligationId(1),
        },
    )
}

/// A hostage: the creditor's hand takes a member of a late debtor's
/// household and holds them. It is an offence. The hostage neither works
/// nor leaves, and is free the moment the debt is closed.
#[test]
fn a_relative_of_a_late_debtor_is_held_hostage_until_the_debt_is_closed() {
    let mut w = fixture();
    let bound = Err(WorldError::InvalidBinding);
    w.set_tick(Tick::new(7)).unwrap();
    // A stranger to the debtor is not taken over this debt.
    assert_eq!(abduct(&mut w, "stranger", OTHER), bound);
    w.declare_households(vec![household(1, &[DEBTOR, OTHER, RECEIVER])])
        .unwrap();
    for (id, victim) in [
        ("self", DEBTOR),
        ("hand", RECEIVER),
        ("none", PersonId(999)),
    ] {
        assert_eq!(abduct(&mut w, id, victim), bound);
    }
    assert_eq!(w.hostage_of(OTHER), None);
    let receipt = abduct(&mut w, "take", OTHER).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Abducted);
    assert!(receipt.ledger_ids.is_empty());
    assert_eq!(
        w.hostage_of(OTHER),
        Some(Hostage {
            obligation: ObligationId(1),
            person: OTHER,
            hand: RECEIVER,
            since: Tick::new(7),
        })
    );
    let offence = &w.offences()[0];
    assert_eq!(
        (offence.offender, offence.hand, offence.victim),
        (
            AccountOwner::Organization(LENDER_ORG),
            RECEIVER,
            AccountOwner::Person(OTHER)
        )
    );
    assert!(offence.held);
    assert_eq!(offence.taken, Quantity::ZERO);
    // The debt is untouched, and the hostage goes nowhere.
    assert_eq!(owed(&w, ObligationId(1)), (10_000, 0));
    assert_eq!(w.start_travel(OTHER, "nowhere"), Err(WorldError::Busy));
    // Nobody is taken twice at once.
    assert_eq!(abduct(&mut w, "again", OTHER), bound);
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
    // The debt is closed: the hostage is free.
    act(
        &mut w,
        "forgive",
        ObligationCommand::WriteOff {
            by: AccountOwner::Organization(LENDER_ORG),
            obligation: ObligationId(1),
        },
    )
    .unwrap();
    assert_eq!(w.hostage_of(OTHER), None);
    assert_ne!(w.start_travel(OTHER, "nowhere"), Err(WorldError::Busy));
    w.validate().unwrap();
}

/// Nobody is taken before the debt is late.
#[test]
fn a_hostage_needs_a_late_debt() {
    let mut w = fixture();
    w.declare_households(vec![household(1, &[DEBTOR, OTHER])])
        .unwrap();
    w.set_tick(Tick::new(6)).unwrap();
    assert_eq!(
        abduct(&mut w, "early", OTHER),
        Err(WorldError::InvalidReference)
    );
    assert!(w.offences().is_empty());
}

/// A court frees a hostage: under a protection order naming the hostage, an
/// organization with the authority to execute it takes them out. The debt
/// stands.
#[test]
fn a_court_frees_a_hostage_under_a_protection_order() {
    let mut w = fixture();
    w.declare_households(vec![household(1, &[DEBTOR, OTHER])])
        .unwrap();
    w.set_tick(Tick::new(7)).unwrap();
    let protection = order(&mut w, OTHER, OrderAction::Protection, None);
    let wrong_person = order(&mut w, DEBTOR, OrderAction::Protection, None);
    let seizure = order(&mut w, OTHER, OrderAction::Seizure, None);
    let free = |executor, order| ObligationCommand::Free {
        executor,
        order,
        obligation: ObligationId(1),
        victim: OTHER,
    };
    // Nobody is held yet.
    assert_eq!(
        act(&mut w, "nobody", free(COURT, protection)),
        Err(WorldError::InvalidBinding)
    );
    abduct(&mut w, "take", OTHER).unwrap();
    let unlawful = Err(WorldError::InvalidLegalOrder);
    assert_eq!(act(&mut w, "other", free(COURT, wrong_person)), unlawful);
    assert_eq!(act(&mut w, "seizure", free(COURT, seizure)), unlawful);
    assert_eq!(
        act(&mut w, "lender", free(LENDER_ORG, protection)),
        unlawful
    );
    assert!(w.hostage_of(OTHER).is_some());
    let receipt = act(&mut w, "free", free(COURT, protection)).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Freed);
    assert!(receipt.authority_sequence.is_some());
    assert_eq!(w.hostage_of(OTHER), None);
    assert_ne!(w.start_travel(OTHER, "nowhere"), Err(WorldError::Busy));
    assert_eq!(w.obligations()[0].status, ObligationStatus::Open);
    // Freeing is no offence; the taking stays on the record.
    assert_eq!(w.offences().len(), 1);
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
}

/// A creditor who is dead holds nobody.
#[test]
fn a_hostage_is_free_once_the_creditor_is_dead() {
    let mut w = fixture();
    // The debtor owes the neighbour 1 credit, due at tick 4.
    let terms = ObligationTerms {
        kind: ObligationKind::Loan,
        debtor: WALLET,
        creditor: KIN_WALLET,
        resource: CREDITS,
        principal: q(1_000),
        due_at: Tick::new(4),
        interest: None,
        index: None,
        arrears: None,
        cause: "loan".into(),
    };
    let debt = act(
        &mut w,
        "owe-neighbour",
        ObligationCommand::Create {
            by: AccountOwner::Person(DEBTOR),
            terms,
        },
    )
    .unwrap()
    .obligation;
    w.declare_households(vec![household(1, &[DEBTOR, RECEIVER])])
        .unwrap();
    w.set_tick(Tick::new(5)).unwrap();
    act(
        &mut w,
        "take",
        ObligationCommand::Abduct {
            taker: AccountOwner::Person(OTHER),
            hand: OTHER,
            victim: RECEIVER,
            obligation: debt,
        },
    )
    .unwrap();
    assert!(w.hostage_of(RECEIVER).is_some());
    assert_eq!(w.start_travel(RECEIVER, "nowhere"), Err(WorldError::Busy));
    w.apply_status(StatusObservation {
        input_id: "neighbour-dies".into(),
        subject: OTHER,
        observed_at: Tick::new(5),
        change: LifeChange::Dead,
        source: "host".into(),
        proof: "proof".into(),
    })
    .unwrap();
    assert_eq!(w.hostage_of(RECEIVER), None);
    assert_ne!(w.start_travel(RECEIVER, "nowhere"), Err(WorldError::Busy));
    w.validate().unwrap();
}

/// The debtor's housemate is held over the interest debt at tick 8, when
/// 1 credit and 0.2 interest are owed.
fn held_over_interest_debt() -> (World, ObligationId) {
    let mut w = fixture();
    let debt = interest_debt(&mut w);
    w.declare_households(vec![household(1, &[DEBTOR, OTHER])])
        .unwrap();
    w.set_tick(Tick::new(8)).unwrap();
    act(
        &mut w,
        "take",
        ObligationCommand::Abduct {
            taker: AccountOwner::Organization(LENDER_ORG),
            hand: RECEIVER,
            victim: OTHER,
            obligation: debt,
        },
    )
    .unwrap();
    (w, debt)
}

fn offer(
    w: &mut World,
    id: &str,
    by: PersonId,
    debt: ObligationId,
    employer: AccountId,
    terms: OfferTerms,
) -> Result<ObligationReceipt, WorldError> {
    act(
        w,
        id,
        ObligationCommand::Offer {
            by: AccountOwner::Person(by),
            obligation: debt,
            employer,
            terms,
            index_frozen: false,
        },
    )
}

fn contribute(
    w: &mut World,
    id: &str,
    by: PersonId,
    from: AccountId,
    debt: ObligationId,
    amount: i64,
) -> Result<ObligationReceipt, WorldError> {
    act(
        w,
        id,
        ObligationCommand::Contribute {
            by: AccountOwner::Person(by),
            from,
            obligation: debt,
            amount: q(amount),
        },
    )
}

/// A hostage offers to work off the debt they are held over. It is their
/// own act and no offence. On a volunteer's terms the debt stands still,
/// they pay from what they hold, and they may leave: then they are held
/// again. On bound terms they may not leave, and the term ends the debt.
#[test]
fn a_hostage_offers_to_work_off_the_debt_they_are_held_over() {
    let (mut w, debt) = held_over_interest_debt();
    let bound = Err(WorldError::InvalidBinding);
    let free = OfferTerms::Free { term_ticks: 10 };
    assert_eq!(owed(&w, debt), (1_000, 200));
    // Only somebody held over this debt, to an employing organization.
    assert_eq!(offer(&mut w, "debtor", DEBTOR, debt, FIRM, free), bound);
    assert_eq!(
        offer(&mut w, "wallet", OTHER, debt, KIN_WALLET, free),
        bound
    );
    assert_eq!(
        offer(&mut w, "elsewhere", OTHER, ObligationId(1), FIRM, free),
        bound
    );
    let receipt = offer(&mut w, "offer", OTHER, debt, FIRM, free).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Offered);
    assert_eq!(w.offences().len(), 1, "only the taking is an offence");
    assert_eq!(
        w.servitude_of(OTHER),
        Some(Servitude {
            obligation: debt,
            forced: false,
            employer: FIRM,
            since: Tick::new(8),
            until: Tick::new(18),
            order: None,
            servant: Some(OTHER),
            unending: false,
            index_frozen: false,
            fled_at: None,
        })
    );
    // The debtor serves nobody; the hostage is no longer just held.
    assert_eq!(w.servitude_of(DEBTOR), None);
    assert_eq!(w.hostage_of(OTHER), None);
    assert_eq!(w.start_travel(OTHER, "nowhere"), Err(WorldError::Busy));
    assert_ne!(w.start_travel(DEBTOR, "nowhere"), Err(WorldError::Busy));
    // The debt stands still, and the hostage pays it from their own account.
    w.set_tick(Tick::new(12)).unwrap();
    assert_eq!(owed(&w, debt), (1_000, 200));
    assert_eq!(
        contribute(&mut w, "debtor-pays", DEBTOR, WALLET, debt, 300),
        bound
    );
    assert_eq!(
        contribute(&mut w, "not-theirs", OTHER, WALLET, debt, 300),
        bound
    );
    let paid = contribute(&mut w, "pay", OTHER, KIN_WALLET, debt, 300).unwrap();
    assert_eq!(
        paid.outcome,
        ObligationOutcome::Paid {
            principal: q(100),
            interest: q(200),
        }
    );
    assert_eq!(held(&w, KIN_WALLET), 2_700);
    assert_eq!(owed(&w, debt), (900, 0));
    // The debtor owes the hostage nothing for it.
    assert_eq!(w.obligations().len(), 2);
    // They may leave, and are then held again.
    let leave = |by| ObligationCommand::Leave {
        by: AccountOwner::Person(by),
        obligation: debt,
    };
    assert_eq!(act(&mut w, "pushed", leave(DEBTOR)), bound);
    assert_eq!(
        act(&mut w, "leave", leave(OTHER)).unwrap().outcome,
        ObligationOutcome::Left
    );
    assert_eq!(w.servitude_of(OTHER), None);
    assert!(w.hostage_of(OTHER).is_some());
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
    // On bound terms there is no leaving, and the term ends the debt.
    offer(
        &mut w,
        "bound",
        OTHER,
        debt,
        FIRM,
        OfferTerms::Bound { term_ticks: 3 },
    )
    .unwrap();
    assert!(w.servitude_of(OTHER).is_some_and(|served| served.forced));
    assert_eq!(act(&mut w, "stay", leave(OTHER)), bound);
    w.set_tick(Tick::new(15)).unwrap();
    assert_eq!(owed(&w, debt), (900, 0));
    let ended = act(
        &mut w,
        "served",
        ObligationCommand::Discharge { obligation: debt },
    )
    .unwrap();
    assert_eq!(
        ended.outcome,
        ObligationOutcome::WrittenOff {
            principal: q(900),
            interest: q(0),
        }
    );
    assert_eq!(w.servitude_of(OTHER), None);
    assert_eq!(w.hostage_of(OTHER), None);
    assert_ne!(w.start_travel(OTHER, "nowhere"), Err(WorldError::Busy));
    w.validate().unwrap();
}

/// With no terms at all the hostage works until the debt is paid: it keeps
/// growing, no term ends it, and they may not leave.
#[test]
fn a_hostage_without_terms_works_until_the_growing_debt_is_paid() {
    let (mut w, debt) = held_over_interest_debt();
    offer(&mut w, "offer", OTHER, debt, FIRM, OfferTerms::Unending).unwrap();
    let served = w.servitude_of(OTHER).unwrap();
    assert!(served.unending && served.forced);
    assert_eq!(served.servant, Some(OTHER));
    w.set_tick(Tick::new(12)).unwrap();
    assert_eq!(owed(&w, debt), (1_000, 400));
    assert_eq!(
        act(
            &mut w,
            "leave",
            ObligationCommand::Leave {
                by: AccountOwner::Person(OTHER),
                obligation: debt
            }
        ),
        Err(WorldError::InvalidBinding)
    );
    w.set_tick(Tick::new(1_000)).unwrap();
    assert_eq!(
        act(
            &mut w,
            "never",
            ObligationCommand::Discharge { obligation: debt }
        ),
        Err(WorldError::InvalidReference)
    );
    w.validate().unwrap();
    // Paid in full, it is over.
    let mut w = held_over_interest_debt().0;
    offer(&mut w, "offer", OTHER, debt, FIRM, OfferTerms::Unending).unwrap();
    contribute(&mut w, "all", OTHER, KIN_WALLET, debt, 1_200).unwrap();
    assert_eq!(w.obligations()[1].status, ObligationStatus::Settled);
    assert_eq!(w.servitude_of(OTHER), None);
    assert_eq!(w.hostage_of(OTHER), None);
    w.validate().unwrap();
}

/// A court that frees a hostage who works the debt off ends the work too.
#[test]
fn a_court_that_frees_a_serving_hostage_ends_the_servitude() {
    let (mut w, debt) = held_over_interest_debt();
    offer(
        &mut w,
        "offer",
        OTHER,
        debt,
        FIRM,
        OfferTerms::Bound { term_ticks: 20 },
    )
    .unwrap();
    let protection = order(&mut w, OTHER, OrderAction::Protection, None);
    w.set_tick(Tick::new(12)).unwrap();
    let freed = act(
        &mut w,
        "free",
        ObligationCommand::Free {
            executor: COURT,
            order: protection,
            obligation: debt,
            victim: OTHER,
        },
    )
    .unwrap();
    assert_eq!(freed.outcome, ObligationOutcome::Freed);
    assert_eq!(w.servitude_of(OTHER), None);
    assert_eq!(w.hostage_of(OTHER), None);
    assert_ne!(w.start_travel(OTHER, "nowhere"), Err(WorldError::Busy));
    // The debt grows again from here, without the four ticks served.
    assert_eq!(owed(&w, debt), (1_000, 200));
    w.set_tick(Tick::new(14)).unwrap();
    assert_eq!(owed(&w, debt), (1_000, 300));
    w.validate().unwrap();
}

/// The holder puts a hostage to work with no order: a second offence, the
/// bondage of the hostage. The debt keeps growing; the hostage works for
/// the named employer only, and what is taken from them is taken by force.
#[test]
fn a_holder_forces_a_hostage_to_work_as_a_second_offence() {
    let (mut w, debt) = held_over_interest_debt();
    let lender = AccountOwner::Organization(LENDER_ORG);
    let press = |victim, employer| ObligationCommand::Press {
        taker: lender,
        hand: RECEIVER,
        victim,
        obligation: debt,
        employer,
    };
    let bound = Err(WorldError::InvalidBinding);
    // Only somebody held over this debt, for an employing organization.
    assert_eq!(act(&mut w, "debtor", press(DEBTOR, FIRM)), bound);
    assert_eq!(act(&mut w, "wallet", press(OTHER, KIN_WALLET)), bound);
    assert_eq!(w.bond_of(OTHER), None);
    let receipt = act(&mut w, "press", press(OTHER, FIRM)).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Pressed);
    assert_eq!(w.offences().len(), 2);
    let offence = &w.offences()[1];
    assert_eq!(offence.victim, AccountOwner::Person(OTHER));
    assert_eq!(offence.bound_to, Some(FIRM));
    assert!(!offence.held);
    assert_eq!(
        w.bond_of(OTHER),
        Some(Bond {
            obligation: debt,
            employer: FIRM,
            since: Tick::new(8),
        })
    );
    // Still a hostage, and not pressed twice.
    assert!(w.hostage_of(OTHER).is_some());
    assert_eq!(act(&mut w, "again", press(OTHER, FIRM)), bound);
    // The debt keeps growing.
    w.set_tick(Tick::new(12)).unwrap();
    assert_eq!(owed(&w, debt), (1_000, 400));
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
    // Freed by a court, the hostage is bound to nobody.
    let protection = order(&mut w, OTHER, OrderAction::Protection, None);
    act(
        &mut w,
        "free",
        ObligationCommand::Free {
            executor: COURT,
            order: protection,
            obligation: debt,
            victim: OTHER,
        },
    )
    .unwrap();
    assert_eq!(w.bond_of(OTHER), None);
    assert_eq!(w.hostage_of(OTHER), None);
    w.validate().unwrap();
}

/// Where servitude is lawful a court may order a hostage to work off the
/// relative's debt: an order naming the hostage, carried out by an executor
/// with authority, who then takes what the servant holds under it. No
/// offence beyond the taking of the hostage.
#[test]
fn a_court_orders_a_hostage_into_servitude_for_the_relative_s_debt() {
    let (mut w, debt) = held_over_interest_debt();
    let on_hostage = order(&mut w, OTHER, OrderAction::Servitude, None);
    let on_debtor = order(&mut w, DEBTOR, OrderAction::Servitude, None);
    let sentence = |executor, order, servant| ObligationCommand::SentenceKin {
        executor,
        order,
        obligation: debt,
        servant,
        employer: FIRM,
        term_ticks: 6,
        index_frozen: false,
    };
    let unlawful = Err(WorldError::InvalidLegalOrder);
    assert_eq!(
        act(&mut w, "wrong-order", sentence(COURT, on_debtor, OTHER)),
        unlawful
    );
    assert_eq!(
        act(&mut w, "no-police", sentence(LENDER_ORG, on_hostage, OTHER)),
        unlawful
    );
    // Somebody not held over the debt is not sentenced for it.
    assert_eq!(
        act(&mut w, "debtor", sentence(COURT, on_debtor, DEBTOR)),
        Err(WorldError::InvalidBinding)
    );
    let receipt = act(&mut w, "sentence", sentence(COURT, on_hostage, OTHER)).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Sentenced);
    assert!(receipt.authority_sequence.is_some());
    assert_eq!(w.offences().len(), 1);
    assert_eq!(
        w.servitude_of(OTHER),
        Some(Servitude {
            obligation: debt,
            forced: true,
            employer: FIRM,
            since: Tick::new(8),
            until: Tick::new(14),
            order: Some(on_hostage),
            servant: Some(OTHER),
            unending: false,
            index_frozen: false,
            fled_at: None,
        })
    );
    assert_eq!(w.hostage_of(OTHER), None);
    // The executor takes what the servant holds above the protected balance.
    let garnish = |executor, order, from| ObligationCommand::GarnishServant {
        executor,
        order,
        obligation: debt,
        from,
        amount: q(99_000),
        protected: q(2_500),
    };
    assert_eq!(
        act(&mut w, "debtor-wallet", garnish(COURT, on_hostage, WALLET)),
        Err(WorldError::InvalidBinding)
    );
    assert_eq!(
        act(&mut w, "other-order", garnish(COURT, on_debtor, KIN_WALLET)),
        unlawful
    );
    let taken = act(&mut w, "garnish", garnish(COURT, on_hostage, KIN_WALLET)).unwrap();
    assert_eq!(
        taken.outcome,
        ObligationOutcome::Paid {
            principal: q(300),
            interest: q(200),
        }
    );
    assert_eq!(held(&w, KIN_WALLET), 2_500);
    assert_eq!(w.offences().len(), 1);
    // The term ends the debt, frozen where it stood.
    w.set_tick(Tick::new(14)).unwrap();
    assert_eq!(owed(&w, debt), (700, 0));
    act(
        &mut w,
        "served",
        ObligationCommand::Discharge { obligation: debt },
    )
    .unwrap();
    assert_eq!(w.servitude_of(OTHER), None);
    w.validate().unwrap();
}

/// A servitude may fix the price level too: while it lasts the debt is owed
/// at the level it was entered at. Without that, prices still raise what is
/// owed while interest stands still. Left, the debt follows prices again.
#[test]
fn a_servitude_may_hold_the_debt_at_the_price_level_it_was_entered_at() {
    use fde_core::world::PriceLevelInput;
    let run = |index_frozen: bool, flees: bool| {
        let mut w = fixture();
        let level = |w: &World, id: &str, percent| PriceLevelInput {
            input_id: id.into(),
            observed_at: w.tick(),
            source: "host".into(),
            proof: format!("proof-{id}"),
            by: AccountOwner::Organization(LENDER_ORG),
            account: LENDER,
            resource: CREDITS,
            percent,
        };
        let first = level(&w, "level-1", 100);
        w.publish_price_level(first).unwrap();
        w.set_tick(Tick::new(1)).unwrap();
        let terms = ObligationTerms {
            kind: ObligationKind::Loan,
            debtor: WALLET,
            creditor: LENDER,
            resource: CREDITS,
            principal: q(1_000),
            due_at: Tick::new(4),
            interest: Some(InterestRule {
                rate_ppm: 100_000,
                period_ticks: 2,
            }),
            index: Some(LENDER),
            arrears: None,
            cause: "loan".into(),
        };
        let by = AccountOwner::Person(DEBTOR);
        let debt = act(&mut w, "owe", ObligationCommand::Create { by, terms })
            .unwrap()
            .obligation;
        let sentence = flees.then(|| order(&mut w, DEBTOR, OrderAction::Servitude, None));
        w.set_tick(Tick::new(8)).unwrap();
        assert_eq!(owed(&w, debt), (1_000, 200));
        let enter = match sentence {
            Some(order) => ObligationCommand::Sentence {
                executor: COURT,
                order,
                obligation: debt,
                employer: FIRM,
                term_ticks: 10,
                index_frozen,
            },
            None => ObligationCommand::Indenture {
                by,
                obligation: debt,
                employer: FIRM,
                term_ticks: 10,
                index_frozen,
            },
        };
        act(&mut w, "enter", enter).unwrap();
        assert_eq!(w.servitude_of(DEBTOR).unwrap().index_frozen, index_frozen);
        w.set_tick(Tick::new(9)).unwrap();
        let dearer = level(&w, "level-2", 150);
        w.publish_price_level(dearer).unwrap();
        w.set_tick(Tick::new(12)).unwrap();
        let serving = owed(&w, debt);
        w.validate().unwrap();
        let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
        assert_eq!(decoded, w);
        let obligation = debt;
        let leave = if flees {
            ObligationCommand::Flee { by, obligation }
        } else {
            ObligationCommand::Leave { by, obligation }
        };
        act(&mut w, "leave", leave).unwrap();
        let left = owed(&w, debt);
        w.validate().unwrap();
        // Dearer again after the servitude: that rise counts for both.
        let dearest = level(&w, "level-3", 300);
        w.publish_price_level(dearest).unwrap();
        w.set_tick(Tick::new(13)).unwrap();
        let later = owed(&w, debt).0;
        w.validate().unwrap();
        let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
        assert_eq!(decoded, w);
        (serving, left, later)
    };
    // Interest stands still either way; only the level differs. The rise
    // held back while serving stays forgiven once the servitude has ended.
    // Leaving and fleeing end the fixed stretch alike.
    for flees in [false, true] {
        assert_eq!(run(true, flees), ((1_000, 200), (1_000, 200), 2_000));
        assert_eq!(run(false, flees), ((1_500, 200), (1_500, 200), 3_000));
    }
}

/// Flight: a servant sentenced by a court walks out. While away they are
/// out of the order's reach, the debt grows again and the term does not
/// run. An executor with the authority brings them back under the same
/// order to serve what was left.
#[test]
fn a_sentenced_servant_who_flees_is_out_of_reach_until_brought_back() {
    let mut w = fixture();
    let debt = interest_debt(&mut w);
    let servitude = order(&mut w, DEBTOR, OrderAction::Servitude, None);
    let debtor = AccountOwner::Person(DEBTOR);
    let flee = |by| ObligationCommand::Flee {
        by,
        obligation: debt,
    };
    let back = |executor| ObligationCommand::Recapture {
        executor,
        order: servitude,
        obligation: debt,
    };
    let take = ObligationCommand::Garnish {
        executor: COURT,
        order: servitude,
        obligation: debt,
        amount: q(100),
        protected: q(0),
    };
    w.set_tick(Tick::new(8)).unwrap();
    // Nobody flees what they are not sentenced to.
    assert_eq!(
        act(&mut w, "free", flee(debtor)),
        Err(WorldError::InvalidReference)
    );
    act(
        &mut w,
        "sentence",
        ObligationCommand::Sentence {
            executor: COURT,
            order: servitude,
            obligation: debt,
            employer: FIRM,
            term_ticks: 10,
            index_frozen: false,
        },
    )
    .unwrap();
    assert_eq!(owed(&w, debt), (1_000, 200));
    w.set_tick(Tick::new(12)).unwrap();
    assert_eq!(owed(&w, debt), (1_000, 200));
    assert_eq!(
        act(&mut w, "nobody-back", back(COURT)),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(
        act(&mut w, "other", flee(AccountOwner::Person(OTHER))),
        Err(WorldError::InvalidBinding)
    );
    let receipt = act(&mut w, "flee", flee(debtor)).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Fled);
    assert!(w.offences().is_empty(), "flight takes nothing from anybody");
    let served = w.servitude_of(DEBTOR).unwrap();
    assert_eq!(served.fled_at, Some(Tick::new(12)));
    assert_eq!(w.bound_employer(DEBTOR), None);
    assert_ne!(w.start_travel(DEBTOR, "nowhere"), Err(WorldError::Busy));
    assert_eq!(
        act(&mut w, "again", flee(debtor)),
        Err(WorldError::InvalidReference)
    );
    // Out of reach: the order takes nothing from a fugitive.
    assert_eq!(
        act(&mut w, "take", take.clone()),
        Err(WorldError::InvalidLegalOrder)
    );
    // The debt grows again from the flight on.
    w.set_tick(Tick::new(16)).unwrap();
    assert_eq!(owed(&w, debt), (1_000, 400));
    // The term does not run out while they are away.
    w.set_tick(Tick::new(18)).unwrap();
    let discharge = ObligationCommand::Discharge { obligation: debt };
    assert_eq!(
        act(&mut w, "served", discharge.clone()),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(
        act(&mut w, "no-police", back(LENDER_ORG)),
        Err(WorldError::InvalidLegalOrder)
    );
    let receipt = act(&mut w, "back", back(COURT)).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Recaptured);
    let served = w.servitude_of(DEBTOR).unwrap();
    // Six of the ten ticks were still to serve.
    assert_eq!(
        (served.since, served.until, served.fled_at),
        (Tick::new(18), Tick::new(24), None)
    );
    assert_eq!(w.bound_employer(DEBTOR), Some(FIRM));
    assert_eq!(owed(&w, debt), (1_000, 500));
    act(&mut w, "take-2", take).unwrap();
    w.set_tick(Tick::new(23)).unwrap();
    assert_eq!(owed(&w, debt), (1_000, 400));
    assert_eq!(
        act(&mut w, "early", discharge.clone()),
        Err(WorldError::InvalidReference)
    );
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
    w.set_tick(Tick::new(24)).unwrap();
    act(&mut w, "done", discharge).unwrap();
    w.validate().unwrap();

    // A volunteer leaves; they do not flee.
    let mut w = fixture();
    let debt = interest_debt(&mut w);
    w.set_tick(Tick::new(8)).unwrap();
    act(
        &mut w,
        "enter",
        ObligationCommand::Indenture {
            by: debtor,
            obligation: debt,
            employer: FIRM,
            term_ticks: 10,
            index_frozen: false,
        },
    )
    .unwrap();
    assert_eq!(
        act(
            &mut w,
            "flee",
            ObligationCommand::Flee {
                by: debtor,
                obligation: debt
            }
        ),
        Err(WorldError::InvalidBinding)
    );
}

/// The creditor may let a served term end without writing anything off: the
/// servant goes, still owing, and the debt's record says a term was served.
#[test]
fn a_served_term_may_end_with_the_debt_still_owed() {
    let mut w = fixture();
    let debt = interest_debt(&mut w);
    w.set_tick(Tick::new(8)).unwrap();
    let creditor = w.obligations()[1].creditor_owner;
    let expire = |by| ObligationCommand::Expire {
        by,
        obligation: debt,
    };
    // Not a debt nobody serves for.
    assert_eq!(
        act(&mut w, "none", expire(creditor)),
        Err(WorldError::InvalidReference)
    );
    act(
        &mut w,
        "enter",
        ObligationCommand::Indenture {
            by: AccountOwner::Person(DEBTOR),
            obligation: debt,
            employer: FIRM,
            term_ticks: 3,
            index_frozen: false,
        },
    )
    .unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    assert_eq!(
        act(&mut w, "early", expire(creditor)),
        Err(WorldError::InvalidReference)
    );
    w.set_tick(Tick::new(11)).unwrap();
    // Only the creditor.
    let before = w.clone();
    assert_eq!(
        act(&mut w, "debtor", expire(AccountOwner::Person(DEBTOR))),
        Err(WorldError::InvalidBinding)
    );
    assert_eq!(w, before);
    let owed_before = owed(&w, debt);
    let receipt = act(&mut w, "served", expire(creditor)).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Expired);
    let record = &w.obligations()[1];
    assert!(matches!(
        record.status,
        ObligationStatus::Open | ObligationStatus::Defaulted
    ));
    assert_eq!(record.terms_served, 1);
    assert_eq!(owed(&w, debt), owed_before);
    assert_eq!(w.servitude_of(DEBTOR), None);
    assert_ne!(w.start_travel(DEBTOR, "nowhere"), Err(WorldError::Busy));
    // The time served is never charged as late: the debt grows again only
    // from here.
    w.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(decoded, w);
    // Nothing is left to write off by the term.
    assert_eq!(
        act(
            &mut w,
            "late",
            ObligationCommand::Discharge { obligation: debt }
        ),
        Err(WorldError::InvalidReference)
    );
}
