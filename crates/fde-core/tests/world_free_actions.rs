use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountOwner, Economy},
    institutions::Institutions,
    justice::{Justice, LegalProfile},
    people::{
        ActionCapability, ActionKind, ActionTemplate, ActionTemplateConfig, DecisionConfig,
        Individual, Need, NeedRelief, NeedValue,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{ActionBinding, ActorBinding, World},
};
use fde_types::{PersonId, Quantity, ResourceId, Tick};

const PERSON: PersonId = PersonId(1);

fn fixture(kind: ActionKind, need: Need, capability: ActionCapability, granted: bool) -> World {
    let mut catalogue = Catalogue::new(1);
    catalogue
        .insert(ResourceDefinition::stock(
            ResourceId(1),
            "stock",
            "goods",
            "unit",
        ))
        .unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Person(PERSON), None)
        .unwrap();
    economy
        .create_account(AccountOwner::Person(PersonId(2)), None)
        .unwrap();
    economy
        .initialize(
            account,
            ResourceId(1),
            Quantity::from_scaled(100).unwrap(),
            "seed",
        )
        .unwrap();
    let mut person = Individual::new(PERSON, "independent");
    person.needs.insert(need, NeedValue::new(95).unwrap());
    let template = ActionTemplate {
        action_id: 1,
        kind,
        relief: NeedRelief::one(need, 20),
        costs: vec![],
        payouts: vec![],
        duration: 3,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![capability],
        required_skill: None,
        belief_subject: None,
    };
    let mut world = World::new(
        Tick::ZERO,
        BTreeMap::from([
            (PERSON, person),
            (PersonId(2), Individual::new(PersonId(2), "other")),
        ]),
        economy,
        Institutions::new([]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![template],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world
        .bind_actor(ActorBinding {
            person: PERSON,
            account,
            capabilities: if granted { vec![capability] } else { vec![] },
            skills: BTreeMap::new(),
            location: None,
        })
        .unwrap();
    world
        .bind_action(ActionBinding {
            actor: PERSON,
            action_id: 1,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: vec![],
        })
        .unwrap();
    world
}

fn families() -> [(ActionKind, Need, ActionCapability); 6] {
    [
        (ActionKind::Rest, Need::Energy, ActionCapability::Shelter),
        (
            ActionKind::SeekSafety,
            Need::Safety,
            ActionCapability::Shelter,
        ),
        (
            ActionKind::Socialize,
            Need::Sociability,
            ActionCapability::SocialContact,
        ),
        (
            ActionKind::ShareInformation,
            Need::Sociability,
            ActionCapability::SocialContact,
        ),
        (
            ActionKind::Comfort,
            Need::Comfort,
            ActionCapability::Shelter,
        ),
        (
            ActionKind::Wellbeing,
            Need::Wellbeing,
            ActionCapability::HealthService,
        ),
    ]
}

#[test]
fn free_action_families_require_time_and_capability_without_creating_stock() {
    for (kind, need, capability) in families() {
        let mut world = fixture(kind, need, capability, true);
        let economy = world.economy().clone();
        let started = world.start_action(PERSON, 1).unwrap();
        assert!(!started.completed, "{kind:?}: starting is not completion");
        assert_eq!(world.people()[&PERSON].needs[&need].get(), 95);
        let before = world.clone();
        assert!(world.start_action(PERSON, 1).is_err());
        assert!(world.progress_action(PERSON).is_err());
        assert_eq!(world, before);
        world.set_tick(Tick::new(1)).unwrap();
        assert!(!world.progress_action(PERSON).unwrap().completed);
        assert_eq!(world.people()[&PERSON].needs[&need].get(), 95);
        assert_eq!(
            serde_json::from_value::<World>(serde_json::to_value(&world).unwrap()).unwrap(),
            world
        );
        world.set_tick(Tick::new(2)).unwrap();
        let finished = world.progress_action(PERSON).unwrap();
        assert!(finished.completed);
        assert_eq!(finished.intent_id, started.intent_id);
        assert_eq!(
            world.people()[&PERSON].needs[&need].get(),
            100,
            "relief is clamped"
        );
        assert_eq!(
            world.economy(),
            &economy,
            "{kind:?}: no inventory or money minted"
        );
        assert_eq!(world.receipts().len(), 1);
        assert!(world.receipts()[0].ledger_ids.is_empty());
        assert!(world.people()[&PERSON].relations.membership.is_none());
        // ShareInformation's need relief is not a claim that a message was sent.
        assert!(world.people()[&PERSON].beliefs.is_empty());
        let before = world.clone();
        assert!(world.progress_action(PERSON).is_err());
        assert!(world.start_action(PERSON, 1).is_err());
        assert_eq!(
            world, before,
            "completion cannot be repeated in the same tick"
        );
        assert_eq!(
            serde_json::from_value::<World>(serde_json::to_value(&world).unwrap()).unwrap(),
            world
        );
    }
}

#[test]
fn unavailable_free_action_capabilities_reject_without_receipts_or_relief() {
    for (kind, need, capability) in families() {
        let mut world = fixture(kind, need, capability, false);
        let before = world.clone();
        assert!(world.start_action(PERSON, 1).is_err(), "{kind:?}");
        assert_eq!(world, before);
        assert!(world.receipts().is_empty());
        assert_eq!(world.people()[&PERSON].needs[&need].get(), 95);
    }
}

#[test]
fn ledger_free_receipt_cannot_borrow_another_persons_account() {
    let mut world = fixture(
        ActionKind::Rest,
        Need::Energy,
        ActionCapability::Shelter,
        true,
    );
    world.start_action(PERSON, 1).unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    world.progress_action(PERSON).unwrap();
    let snapshot = serde_json::to_value(&world).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(snapshot.clone()).unwrap(),
        world
    );
    let mut forged = snapshot.clone();
    forged["receipts"][0]["account"] = serde_json::json!(2);
    assert_ne!(snapshot, forged);
    assert!(serde_json::from_value::<World>(forged).is_err());
}
