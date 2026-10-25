use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountOwner, Economy, StockLocation},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig, Belief, BeliefScope,
        DecisionConfig, FactValue, Individual, Need, NeedRelief,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{ActionBinding, ActorBinding, Provision, World, WorldError},
};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const ORG: OrganizationId = OrganizationId(1);
const ACTOR: PersonId = PersonId(1);
const GHOST: PersonId = PersonId(999);
const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const SUBJECT: &str = "supplier:1";
const NOW: u64 = 5;

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn compose(belief: Option<Belief>) -> Result<World, WorldError> {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FOOD, "food")] {
        let mut resource = ResourceDefinition::stock(id, name, "goods", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let wallet = economy
        .create_account(AccountOwner::Person(ACTOR), Some(StockLocation(1)))
        .unwrap();
    let seller = economy
        .create_account(AccountOwner::Organization(ORG), Some(StockLocation(1)))
        .unwrap();
    economy.initialize(wallet, CREDITS, q(100), "seed").unwrap();
    economy.initialize(seller, FOOD, q(10), "seed").unwrap();
    let mut person = Individual::new(ACTOR, "buyer");
    person.relations.membership = Some(ORG);
    if let Some(belief) = belief {
        person.beliefs.insert(SUBJECT.into(), belief);
    }
    let mut organization = Organization::new(
        ORG,
        "seller org",
        GovernancePolicy::Decentralized { local_limit: 1 },
    )
    .unwrap();
    organization.add_member(ACTOR, Tick::ZERO).unwrap();
    let template = ActionTemplate {
        action_id: 1,
        kind: ActionKind::PurchaseFood,
        relief: NeedRelief::one(Need::Satiety, 20),
        costs: vec![ActionCost {
            resource: CREDITS,
            amount: q(5),
        }],
        payouts: vec![],
        duration: 1,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![],
        required_skill: None,
        belief_subject: Some(SUBJECT.into()),
    };
    let mut world = World::new(
        Tick::new(NOW),
        BTreeMap::from([(ACTOR, person)]),
        economy,
        Institutions::new([organization]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![template],
        },
        DecisionConfig::default(),
    )?;
    world.bind_actor(ActorBinding {
        person: ACTOR,
        account: wallet,
        capabilities: vec![],
        skills: BTreeMap::new(),
        location: Some(LocationId(1)),
    })?;
    world.apply_relocation(fde_core::world::RelocationObservation {
        input_id: "place".into(),
        subject: ACTOR,
        observed_at: Tick::new(NOW),
        position: fde_core::world::CurrentPosition::KnownAt(LocationId(1)),
        source: "host".into(),
        proof: "placed".into(),
    })?;
    world.bind_action(ActionBinding {
        actor: ACTOR,
        action_id: 1,
        cost_destinations: vec![Some(seller)],
        provisions: vec![Provision {
            from: seller,
            resource: FOOD,
            amount: q(1),
        }],
        payout_accounts: vec![],
    })?;
    Ok(world)
}

fn belief(at: u64, source: Option<PersonId>) -> Belief {
    Belief::new(
        SUBJECT,
        FactValue::Availability(true),
        source,
        100,
        Tick::new(at),
        None,
        BeliefScope::Global,
    )
    .unwrap()
}

#[test]
fn fixture_purchase_is_gated_on_a_live_belief() {
    let mut without = compose(None).unwrap();
    assert_eq!(
        without.start_action(ACTOR, 1),
        Err(WorldError::InfeasibleAction)
    );
    for source in [None, Some(ACTOR)] {
        let mut with = compose(Some(belief(NOW, source))).unwrap();
        assert!(with.start_action(ACTOR, 1).is_ok());
    }
}

#[test]
fn belief_observed_after_the_world_clock_is_rejected() {
    assert_eq!(
        compose(Some(belief(NOW + 495, None))),
        Err(WorldError::InvalidPeople)
    );
}

#[test]
fn belief_source_must_be_an_existing_person() {
    assert_eq!(
        compose(Some(belief(NOW, Some(GHOST)))),
        Err(WorldError::MissingPerson(GHOST))
    );
}

#[test]
fn forged_belief_is_rejected_at_json_ingress() {
    let reference = compose(Some(belief(NOW, None))).unwrap();
    let encoded = serde_json::to_value(&reference).unwrap();
    let actor = ACTOR.0.to_string();
    let mut future = encoded.clone();
    future["people"][&actor]["beliefs"][SUBJECT]["observed_at"] = serde_json::json!(NOW + 495);
    assert!(serde_json::from_value::<World>(future).is_err());
    let mut ghost = encoded.clone();
    ghost["people"][&actor]["beliefs"][SUBJECT]["source"] = serde_json::json!(GHOST.0);
    assert!(serde_json::from_value::<World>(ghost).is_err());
    assert_eq!(serde_json::from_value::<World>(encoded).unwrap(), reference);
}
