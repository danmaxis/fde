//! Penalty orders (arrears plan, slice A5): death as a penalty is an executed
//! legal order, so the death names the order and who carried it out.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{AuthorityGrant, Competency, Justice, LegalProfile, OrderAction},
    people::{ActionTemplateConfig, DecisionConfig, Individual, LifeState},
    resources::{Catalogue, ResourceDefinition},
    world::{
        ArrearsTerms, JoinInput, ObligationCommand, ObligationInput, ObligationKind,
        ObligationTerms, OrderExecutionInput, World, WorldConfirmation, WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const LENDER: AccountId = AccountId(1);
const WALLET: AccountId = AccountId(3);
const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const CUSTODY: AccountId = AccountId(2);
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
    fixture_with(false)
}

/// As `fixture`; with `member` the debtor belongs to the lender's organization.
fn fixture_with(member: bool) -> World {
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
    let mut organizations = [LENDER_ORG, COURT].map(|id| {
        Organization::new(
            id,
            "organization",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap()
    });
    if member {
        organizations[0].add_member(DEBTOR, Tick::ZERO).unwrap();
    }
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: COURT,
            competencies: vec![Competency::IssueOrder, Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let people = [DEBTOR, OTHER].map(|id| {
        let mut person = Individual::new(id, "person");
        if member && id == DEBTOR {
            person.relations.membership = Some(LENDER_ORG);
        }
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

fn execute(
    w: &mut World,
    id: &str,
    order_id: u64,
    executor: OrganizationId,
    confirmation: WorldConfirmation,
) -> Result<bool, WorldError> {
    execute_as(w, id, order_id, executor, confirmation, OrderAction::Death)
}

fn execute_as(
    w: &mut World,
    id: &str,
    order_id: u64,
    executor: OrganizationId,
    confirmation: WorldConfirmation,
    action: OrderAction,
) -> Result<bool, WorldError> {
    w.execute_legal_order(
        OrderExecutionInput {
            input_id: id.into(),
            order_id,
            target: DEBTOR,
            action,
            observed_at: w.tick(),
            confirmation,
            source: "host".into(),
            proof: format!("proof-{id}"),
        },
        executor,
    )
}

fn alive(w: &World, person: PersonId) -> bool {
    w.people()[&person].life == LifeState::Alive
}

#[test]
fn an_executed_death_order_kills_its_target_and_the_death_names_the_order() {
    let mut w = fixture();
    let id = order(&mut w, DEBTOR, OrderAction::Death, None);
    assert!(alive(&w, DEBTOR), "issuing kills nobody");
    assert!(execute(&mut w, "kill", id, COURT, WorldConfirmation::Confirmed).unwrap());
    assert!(matches!(w.people()[&DEBTOR].life, LifeState::Dead { .. }));
    assert!(alive(&w, OTHER));
    let executed = w.justice().orders.iter().find(|o| o.id == id).unwrap();
    assert!(executed.executed);
    assert_eq!(executed.executor, Some(COURT));
    w.validate().unwrap();
    let json = serde_json::to_value(&w).unwrap();
    assert!(json.to_string().contains("legal-order:kill"));
    assert!(json.to_string().contains("\"action\":\"death\""));
    let back: World = serde_json::from_value(json).unwrap();
    back.validate().unwrap();
    // The debt of the dead stays on the record.
    assert_eq!(w.obligations().len(), 1);
}

#[test]
fn a_death_order_needs_authority_and_confirmation() {
    let mut w = fixture();
    let id = order(&mut w, DEBTOR, OrderAction::Death, None);
    assert_eq!(
        execute(
            &mut w,
            "kill-1",
            id,
            LENDER_ORG,
            WorldConfirmation::Confirmed
        ),
        Err(WorldError::InvalidLegalOrder)
    );
    assert!(!execute(&mut w, "kill-2", id, COURT, WorldConfirmation::Rejected).unwrap());
    assert!(alive(&w, DEBTOR));
    // An order for something else does not kill.
    let custody = order(&mut w, DEBTOR, OrderAction::Custody, None);
    assert_eq!(
        execute(
            &mut w,
            "kill-3",
            custody,
            COURT,
            WorldConfirmation::Confirmed
        ),
        Err(WorldError::InvalidLegalOrder)
    );
    assert!(alive(&w, DEBTOR));
    w.validate().unwrap();
}

#[test]
fn validation_rejects_a_death_order_marked_executed_without_the_death() {
    let mut w = fixture();
    let id = order(&mut w, DEBTOR, OrderAction::Death, None);
    execute(&mut w, "kill", id, COURT, WorldConfirmation::Confirmed).unwrap();
    let mut json = serde_json::to_value(&w).unwrap();
    // Forge: the person lives on.
    let text = json.to_string();
    assert!(text.contains("legal-order:kill"));
    let forged = text.replace("legal-order:kill", "legal-order:other");
    json = serde_json::from_str(&forged).unwrap();
    let rejected = serde_json::from_value::<World>(json)
        .map_err(|_| ())
        .and_then(|world| world.validate().map_err(|_| ()));
    assert!(rejected.is_err());
}

fn member_of(w: &World, person: PersonId) -> Option<OrganizationId> {
    w.people()[&person].relations.membership
}

/// Exile ends the person's membership of their faction; they stay alive,
/// free and unfactioned, and still owe what they owed.
#[test]
fn an_executed_exile_order_ends_the_target_s_membership_and_names_the_order() {
    let mut w = fixture_with(true);
    assert_eq!(member_of(&w, DEBTOR), Some(LENDER_ORG));
    let id = order(&mut w, DEBTOR, OrderAction::Exile, None);
    assert_eq!(
        member_of(&w, DEBTOR),
        Some(LENDER_ORG),
        "issuing expels nobody"
    );
    assert!(
        execute_as(
            &mut w,
            "expel",
            id,
            COURT,
            WorldConfirmation::Confirmed,
            OrderAction::Exile
        )
        .unwrap()
    );
    assert_eq!(member_of(&w, DEBTOR), None);
    assert!(alive(&w, DEBTOR));
    let org = &w.institutions().organizations[&LENDER_ORG];
    assert!(
        org.members
            .iter()
            .all(|m| m.person != DEBTOR || m.left == Some(w.tick()))
    );
    let receipt = w.departure_receipts().last().unwrap();
    assert_eq!(receipt.input.input_id, "legal-order:expel");
    assert_eq!(
        (receipt.input.subject, receipt.input.organization),
        (DEBTOR, LENDER_ORG)
    );
    assert_eq!(w.obligations().len(), 1);
    w.validate().unwrap();
    let json = serde_json::to_value(&w).unwrap();
    assert!(json.to_string().contains("\"action\":\"exile\""));
    let back: World = serde_json::from_value(json).unwrap();
    back.validate().unwrap();
}

#[test]
fn an_exile_order_needs_a_member_authority_and_confirmation() {
    // Someone with no faction cannot be expelled from one.
    let mut w = fixture();
    let id = order(&mut w, DEBTOR, OrderAction::Exile, None);
    assert_eq!(
        execute_as(
            &mut w,
            "expel-0",
            id,
            COURT,
            WorldConfirmation::Confirmed,
            OrderAction::Exile
        ),
        Err(WorldError::InvalidLegalOrder)
    );
    assert!(!w.justice().orders.iter().any(|o| o.executed));
    let mut w = fixture_with(true);
    let id = order(&mut w, DEBTOR, OrderAction::Exile, None);
    assert_eq!(
        execute_as(
            &mut w,
            "expel-1",
            id,
            LENDER_ORG,
            WorldConfirmation::Confirmed,
            OrderAction::Exile
        ),
        Err(WorldError::InvalidLegalOrder)
    );
    assert!(
        !execute_as(
            &mut w,
            "expel-2",
            id,
            COURT,
            WorldConfirmation::Rejected,
            OrderAction::Exile
        )
        .unwrap()
    );
    assert_eq!(member_of(&w, DEBTOR), Some(LENDER_ORG));
    w.validate().unwrap();
}

#[test]
fn validation_rejects_an_exile_order_marked_executed_without_the_departure() {
    let mut w = fixture_with(true);
    let id = order(&mut w, DEBTOR, OrderAction::Exile, None);
    execute_as(
        &mut w,
        "expel",
        id,
        COURT,
        WorldConfirmation::Confirmed,
        OrderAction::Exile,
    )
    .unwrap();
    let text = serde_json::to_value(&w).unwrap().to_string();
    assert!(text.contains("legal-order:expel"));
    let forged = text.replace("legal-order:expel", "legal-order:other");
    let rejected = serde_json::from_str::<World>(&forged)
        .map_err(|_| ())
        .and_then(|world| world.validate().map_err(|_| ()));
    assert!(rejected.is_err());
}

fn join(w: &mut World, id: &str, person: PersonId, organization: OrganizationId) -> JoinInput {
    JoinInput {
        input_id: id.into(),
        subject: person,
        organization,
        observed_at: w.tick(),
        source: "host".into(),
        proof: format!("proof-{id}"),
        loyalty: None,
    }
}

#[test]
fn an_unfactioned_person_joins_an_organization() {
    let mut w = fixture();
    w.set_tick(Tick::new(3)).unwrap();
    let input = join(&mut w, "join-1", DEBTOR, LENDER_ORG);
    let receipt = w.record_joining(input.clone()).unwrap();
    assert_eq!(receipt.input, input);
    assert_eq!(member_of(&w, DEBTOR), Some(LENDER_ORG));
    let org = &w.institutions().organizations[&LENDER_ORG];
    assert!(
        org.members
            .iter()
            .any(|m| m.person == DEBTOR && m.joined == Tick::new(3) && m.left.is_none())
    );
    assert_eq!(w.join_receipts(), std::slice::from_ref(&receipt));
    w.validate().unwrap();
    // The same input again changes nothing; another under its id is refused.
    assert_eq!(w.record_joining(input).unwrap(), receipt);
    assert_eq!(w.join_receipts().len(), 1);
    let other = join(&mut w, "join-1", OTHER, LENDER_ORG);
    assert_eq!(w.record_joining(other), Err(WorldError::ConflictingInput));
    let back: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    back.validate().unwrap();
    assert_eq!(back.join_receipts().len(), 1);
}

#[test]
fn joining_needs_a_living_unfactioned_person_and_a_real_organization() {
    let mut w = fixture_with(true);
    w.set_tick(Tick::new(3)).unwrap();
    // Already a member of one organization.
    let input = join(&mut w, "join-1", DEBTOR, COURT);
    assert_eq!(w.record_joining(input), Err(WorldError::InvalidReference));
    let input = join(&mut w, "join-2", OTHER, OrganizationId(99));
    assert!(matches!(
        w.record_joining(input),
        Err(WorldError::MissingOrganization(_))
    ));
    let mut stale = join(&mut w, "join-3", OTHER, COURT);
    stale.observed_at = Tick::new(2);
    assert_eq!(w.record_joining(stale), Err(WorldError::InvalidObservation));
    // The dead join nothing.
    let id = order(&mut w, OTHER, OrderAction::Death, None);
    w.execute_legal_order(
        OrderExecutionInput {
            input_id: "kill-other".into(),
            order_id: id,
            target: OTHER,
            action: OrderAction::Death,
            observed_at: w.tick(),
            confirmation: WorldConfirmation::Confirmed,
            source: "host".into(),
            proof: "proof".into(),
        },
        COURT,
    )
    .unwrap();
    let input = join(&mut w, "join-4", OTHER, COURT);
    assert_eq!(w.record_joining(input), Err(WorldError::InvalidReference));
    assert!(w.join_receipts().is_empty());
    w.validate().unwrap();
}

#[test]
fn an_exiled_person_joins_another_faction_and_can_be_expelled_again() {
    let mut w = fixture_with(true);
    let expel = |w: &mut World, id: &str| {
        let order_id = order(w, DEBTOR, OrderAction::Exile, None);
        execute_as(
            w,
            id,
            order_id,
            COURT,
            WorldConfirmation::Confirmed,
            OrderAction::Exile,
        )
        .unwrap()
    };
    w.set_tick(Tick::new(2)).unwrap();
    assert!(expel(&mut w, "expel-1"));
    w.validate().unwrap();
    w.set_tick(Tick::new(5)).unwrap();
    let input = join(&mut w, "join-court", DEBTOR, COURT);
    w.record_joining(input).unwrap();
    assert_eq!(member_of(&w, DEBTOR), Some(COURT));
    w.validate().unwrap();
    w.set_tick(Tick::new(9)).unwrap();
    assert!(expel(&mut w, "expel-2"));
    assert_eq!(member_of(&w, DEBTOR), None);
    assert_eq!(w.departure_receipts().len(), 2);
    assert_eq!(w.departure_receipts()[1].joined_at, Tick::new(5));
    w.validate().unwrap();
    // And back to the first faction.
    w.set_tick(Tick::new(12)).unwrap();
    let input = join(&mut w, "join-back", DEBTOR, LENDER_ORG);
    w.record_joining(input).unwrap();
    w.validate().unwrap();
    let back: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    back.validate().unwrap();
}

#[test]
fn validation_rejects_a_join_receipt_without_its_membership() {
    let mut w = fixture();
    w.set_tick(Tick::new(3)).unwrap();
    let input = join(&mut w, "join-1", DEBTOR, LENDER_ORG);
    w.record_joining(input).unwrap();
    let mut json = serde_json::to_value(&w).unwrap();
    let receipt = &mut json["join_journal"]["receipts"][0];
    assert_eq!(receipt["input"]["organization"], 1);
    receipt["input"]["organization"] = 7.into();
    let rejected = serde_json::from_value::<World>(json)
        .map_err(|_| ())
        .and_then(|world| world.validate().map_err(|_| ()));
    assert!(rejected.is_err());
}
