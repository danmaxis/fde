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
        ArrearsTerms, ObligationCommand, ObligationInput, ObligationKind, ObligationTerms,
        OrderExecutionInput, World, WorldConfirmation, WorldError,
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

fn execute(
    w: &mut World,
    id: &str,
    order_id: u64,
    executor: OrganizationId,
    confirmation: WorldConfirmation,
) -> Result<bool, WorldError> {
    w.execute_legal_order(
        OrderExecutionInput {
            input_id: id.into(),
            order_id,
            target: DEBTOR,
            action: OrderAction::Death,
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
