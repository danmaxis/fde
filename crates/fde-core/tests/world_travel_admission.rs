//! Focused contract test for post-travel autonomy eligibility. A person whose
//! bound wallet stays at another physical site is legitimately unavailable for
//! self-directed actions; evaluation must report that through the ordinary
//! people decision path (configured weights, canonical rejection order), while
//! direct admission and movement validation remain strict.
use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, StockLocation},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig, DecisionConfig,
        DecisionWeights, Individual, Need, NeedRelief, NeedValue, RejectionReason,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{
        ActorBinding, CurrentPosition, RelocationObservation, RouteAvailability, RouteObservation,
        TravelOutcome, World, WorldError,
    },
};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const PERSON: PersonId = PersonId(1);
const ORG: OrganizationId = OrganizationId(2);
const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const A: LocationId = LocationId(1);
const B: LocationId = LocationId(2);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn template(action_id: u64, kind: ActionKind, need: Need, relief: i16) -> ActionTemplate {
    ActionTemplate {
        action_id,
        kind,
        relief: NeedRelief::one(need, relief),
        costs: vec![],
        payouts: vec![],
        duration: 1,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![],
        required_skill: None,
        belief_subject: None,
    }
}

fn fixture() -> (World, DecisionWeights, AccountId) {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FOOD, "food")] {
        let mut resource = ResourceDefinition::stock(id, name, name, name);
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let wallet = economy
        .create_account(AccountOwner::Person(PERSON), Some(StockLocation(A.0)))
        .unwrap();
    for (resource, amount) in [(CREDITS, 5_000), (FOOD, 2_000)] {
        economy
            .initialize(wallet, resource, q(amount), "initial")
            .unwrap();
    }
    let mut person = Individual::new(PERSON, "Ada");
    for need in [Need::Satiety, Need::Energy, Need::Sociability] {
        person.needs.insert(need, NeedValue::new(40).unwrap());
    }
    let mut eat = template(10, ActionKind::Eat, Need::Satiety, 20);
    eat.costs = vec![ActionCost {
        resource: FOOD,
        amount: q(1_000),
    }];
    let templates = vec![
        eat,
        template(11, ActionKind::Rest, Need::Energy, 10),
        template(12, ActionKind::Socialize, Need::Sociability, 10),
    ];
    let weights = DecisionWeights {
        need: 17,
        economic: 2,
        commitment: 3,
        affinity: 4,
        cost: 5,
        risk: 6,
        principles: 7,
        resource_cost: BTreeMap::from([(CREDITS, 9)]),
        wealth: None,
        debt: None,
    };
    let world = World::new(
        Tick::ZERO,
        BTreeMap::from([(PERSON, person)]),
        economy,
        Institutions::new([Organization::new(
            ORG,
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
        DecisionConfig {
            version: 1,
            weights: weights.clone(),
        },
    )
    .unwrap();
    let mut world = world
        .with_initial_positions(vec![RelocationObservation {
            input_id: "spawn".into(),
            subject: PERSON,
            observed_at: Tick::ZERO,
            position: CurrentPosition::KnownAt(A),
            source: "test".into(),
            proof: "test:spawn".into(),
        }])
        .unwrap();
    world
        .bind_actor(ActorBinding {
            person: PERSON,
            account: wallet,
            capabilities: vec![],
            skills: BTreeMap::new(),
            location: None,
        })
        .unwrap();
    // Bind out of order: the canonical rejected order must still follow action
    // IDs, not insertion order.
    for (action_id, cost_destinations) in [(12, vec![]), (10, vec![None]), (11, vec![])] {
        world
            .bind_action(fde_core::world::ActionBinding {
                actor: PERSON,
                action_id,
                cost_destinations,
                provisions: vec![],
                payout_accounts: vec![],
            })
            .unwrap();
    }
    world
        .apply_route_observation(RouteObservation {
            input_id: "route:ab".into(),
            route_id: "road-ab".into(),
            from: A,
            to: B,
            path: vec![A, B],
            duration: 1,
            costs: vec![],
            fees: vec![],
            status: RouteAvailability::Open,
            schema_version: 1,
            observed_at: Tick::ZERO,
            expires_at: Tick::new(10),
            source: "test".into(),
            proof: "test:route-ab".into(),
        })
        .unwrap();
    (world, weights, wallet)
}

#[test]
fn unavailable_evaluation_preserves_configured_weights_and_canonical_rejection_order() {
    let (mut world, weights, wallet) = fixture();
    // The ordinary path and the unavailable path must agree on the configured
    // weights; the default weights are deliberately different.
    assert_eq!(
        world.evaluate_bound_actions(PERSON).unwrap().weights,
        weights
    );
    world.start_travel(PERSON, "road-ab").unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    assert!(matches!(
        world.progress_travel(PERSON).unwrap(),
        TravelOutcome::Arrived { .. }
    ));
    assert_eq!(
        world.current_position(PERSON),
        Some(CurrentPosition::KnownAt(B))
    );
    assert_eq!(
        world.economy().account(wallet).unwrap().location,
        Some(StockLocation(A.0)),
        "the bound wallet does not move with the traveler"
    );
    let decision = world.evaluate_bound_actions(PERSON).unwrap();
    assert_eq!(
        decision.weights, weights,
        "unavailable evaluation must keep the configured weights, not defaults"
    );
    assert!(decision.selected.is_none());
    assert!(decision.scores.is_empty());
    assert_eq!(
        decision
            .rejected
            .iter()
            .map(|candidate| candidate.action_id)
            .collect::<Vec<_>>(),
        vec![10, 11, 12],
        "rejected action IDs keep canonical order"
    );
    assert!(
        decision
            .rejected
            .iter()
            .all(|candidate| candidate.reason == RejectionReason::KnownUnavailable)
    );
    // Direct admission and movement validation stay strict.
    assert_eq!(
        world.start_action(PERSON, 10),
        Err(WorldError::InvalidMovement)
    );
    world.validate().unwrap();
}
