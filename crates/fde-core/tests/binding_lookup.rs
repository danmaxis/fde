//! Historical action binding lookups stay exact when the snapshot binding list
//! is large: several actions per actor, several actors per action, and keys at
//! the start, middle, end, and outside the stored ranges.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionKind, ActionTemplate, ActionTemplateConfig, DecisionConfig, Individual, Need,
        NeedRelief, NeedValue, PaymentFlow,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{ActionBinding, ActorBinding, World},
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const PEOPLE: [PersonId; 8] = [
    PersonId(1),
    PersonId(2),
    PersonId(3),
    PersonId(4),
    PersonId(5),
    PersonId(6),
    PersonId(7),
    PersonId(8),
];
const ACTIONS: [u64; 4] = [10, 11, 12, 13];

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn fixture() -> World {
    let mut catalogue = Catalogue::new(1);
    let mut resource = ResourceDefinition::stock(ResourceId(1), "credits", "credits", "credits");
    resource.transferable = true;
    catalogue.insert(resource).unwrap();
    let mut economy = Economy::new(catalogue);
    let organization = OrganizationId(2);
    let shop = economy
        .create_account(AccountOwner::Organization(organization), None)
        .unwrap();
    economy
        .initialize(shop, ResourceId(1), q(100_000), "initial")
        .unwrap();
    let mut people = BTreeMap::new();
    let mut wallets = Vec::new();
    for person in PEOPLE {
        let wallet = economy
            .create_account(AccountOwner::Person(person), None)
            .unwrap();
        economy
            .initialize(wallet, ResourceId(1), q(1_000), "initial")
            .unwrap();
        wallets.push((person, wallet));
        let mut individual = Individual::new(person, "Worker");
        individual
            .needs
            .insert(Need::Wellbeing, NeedValue::new(40).unwrap());
        people.insert(person, individual);
    }
    let templates = ACTIONS
        .into_iter()
        .map(|action_id| ActionTemplate {
            action_id,
            kind: ActionKind::Work,
            relief: NeedRelief::one(Need::Wellbeing, 5),
            costs: vec![],
            payouts: vec![PaymentFlow {
                payer: organization,
                resource: ResourceId(1),
                amount: q(100),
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
        })
        .collect();
    let mut world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([Organization::new(
            organization,
            "Cooperative",
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap()])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates,
        },
        DecisionConfig::default(),
    )
    .unwrap();
    for (person, wallet) in wallets {
        world
            .bind_actor(ActorBinding {
                person,
                account: wallet,
                capabilities: vec![],
                skills: BTreeMap::new(),
                location: None,
            })
            .unwrap();
        for action_id in ACTIONS {
            world
                .bind_action(ActionBinding {
                    actor: person,
                    action_id,
                    cost_destinations: vec![],
                    provisions: vec![],
                    payout_accounts: vec![shop],
                })
                .unwrap();
        }
    }
    world
}

#[test]
fn validation_with_receipts_across_many_bindings_is_unchanged() {
    let mut world = fixture();
    let snapshot = world.rules_history().last().unwrap();
    assert_eq!(snapshot.bindings.len(), PEOPLE.len() * ACTIONS.len());
    assert!(
        snapshot.bindings.windows(2).all(|pair| {
            (pair[0].actor, pair[0].action_id) < (pair[1].actor, pair[1].action_id)
        })
    );

    let mut tick = 0u64;
    for (round, action_id) in ACTIONS.into_iter().enumerate() {
        if round > 0 {
            tick += 1;
            world.set_tick(Tick::new(tick)).unwrap();
        }
        for person in PEOPLE {
            world.start_action(person, action_id).unwrap();
        }
        tick += 1;
        world.set_tick(Tick::new(tick)).unwrap();
        let records = world.progress_actions(&PEOPLE).unwrap();
        assert!(records.iter().all(|record| record.outcome.completed));
        assert_eq!(world.receipts().len(), (round + 1) * PEOPLE.len());
    }
    assert_eq!(world.receipts().len(), PEOPLE.len() * ACTIONS.len());

    // A pending action exercises the hold lookup; its key is the last actor's
    // last bound action.
    tick += 1;
    world.set_tick(Tick::new(tick)).unwrap();
    world
        .start_action(PEOPLE[PEOPLE.len() - 1], ACTIONS[ACTIONS.len() - 1])
        .unwrap();
    world.validate().unwrap();
    let encoded = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&encoded).unwrap(), world);
}

#[test]
fn missing_binding_key_still_fails_with_invalid_binding() {
    let mut world = fixture();
    world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world.progress_actions(&[PersonId(1)]).unwrap();
    world.validate().unwrap();
    assert_eq!(world.receipts().len(), 1);

    let mut forged = serde_json::to_value(&world).unwrap();
    let remove = |bindings: &mut Vec<serde_json::Value>| {
        bindings.retain(|binding| {
            !(binding["actor"] == serde_json::json!(1)
                && binding["action_id"] == serde_json::json!(10))
        });
    };
    remove(forged["bindings"].as_array_mut().unwrap());
    let last = forged["rules_history"].as_array().unwrap().len() - 1;
    remove(
        forged["rules_history"][last]["bindings"]
            .as_array_mut()
            .unwrap(),
    );

    let error = serde_json::from_value::<World>(forged)
        .unwrap_err()
        .to_string();
    assert!(error.contains("InvalidBinding"), "{error}");
}
