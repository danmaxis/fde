//! Deterministic cost regressions for admission, progress and load boundaries.
//!
//! These tests count operational work instead of measuring wall time: full
//! validations, whole-World clones, transactional batches and the rows a
//! derived lookup examines. They are per-thread counters, so they stay exact
//! while the rest of the suite runs in parallel, and they never enter canonical
//! state, saves or hashes.

use std::collections::BTreeMap;

use fde_core::{
    cost,
    economy::{AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionCapability, ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig,
        DecisionConfig, Individual, Need, NeedRelief, NeedValue, PaymentFlow,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{ActionBinding, ActorBinding, World},
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

const PEOPLE: [PersonId; 3] = [PersonId(1), PersonId(2), PersonId(3)];

/// Three people, one employer, one wallet each and one two-tick work action.
fn fixture() -> World {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(1, "credits"), (2, "provisions")] {
        let mut resource = ResourceDefinition::stock(ResourceId(id), name, name, name);
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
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
            .initialize(wallet, ResourceId(1), q(5_000), "initial")
            .unwrap();
        economy
            .initialize(wallet, ResourceId(2), q(1_000), "initial")
            .unwrap();
        wallets.push((person, wallet));
        let mut individual = Individual::new(person, "Worker");
        individual
            .needs
            .insert(Need::Satiety, NeedValue::new(40).unwrap());
        individual
            .needs
            .insert(Need::Wellbeing, NeedValue::new(40).unwrap());
        people.insert(person, individual);
    }
    let eat = ActionTemplate {
        action_id: 10,
        kind: ActionKind::Eat,
        relief: NeedRelief::one(Need::Satiety, 20),
        costs: vec![ActionCost {
            resource: ResourceId(2),
            amount: q(1_000),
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
        belief_subject: None,
    };
    let work = ActionTemplate {
        action_id: 11,
        kind: ActionKind::Work,
        relief: NeedRelief::one(Need::Wellbeing, 5),
        costs: vec![],
        payouts: vec![PaymentFlow {
            payer: organization,
            resource: ResourceId(1),
            amount: q(1_000),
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
    };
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
            templates: vec![eat, work],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    for (person, wallet) in wallets {
        world
            .bind_actor(ActorBinding {
                person,
                account: wallet,
                capabilities: vec![ActionCapability::Supplier],
                skills: BTreeMap::new(),
                location: None,
            })
            .unwrap();
        for (action_id, cost_destinations, payout_accounts) in
            [(10u64, vec![None], vec![]), (11, vec![], vec![shop])]
        {
            world
                .bind_action(ActionBinding {
                    actor: person,
                    action_id,
                    cost_destinations,
                    provisions: vec![],
                    payout_accounts,
                })
                .unwrap();
        }
    }
    world
}

/// Every actor starts the same two-tick work action; the next tick can progress.
fn working_world() -> World {
    let mut world = fixture();
    for person in PEOPLE {
        world.start_action(person, 11).unwrap();
    }
    world.set_tick(Tick::new(1)).unwrap();
    world
}

#[test]
fn batched_progress_matches_sequential_single_actor_progress() {
    let base = working_world();
    let mut sequential = base.clone();
    for person in PEOPLE {
        assert!(sequential.progress_action(person).unwrap().completed);
    }

    let mut batched = base;
    let records = batched.progress_actions(&PEOPLE).unwrap();
    assert_eq!(records.len(), PEOPLE.len());
    for (index, record) in records.iter().enumerate() {
        assert_eq!(record.actor, PEOPLE[index]);
        assert!(record.outcome.completed);
        assert!(!record.ledger.is_empty(), "settlement moved real accounts");
        assert!(
            !record.accounts_before.is_empty(),
            "touched accounts carry before/after evidence"
        );
        assert_eq!(record.accounts_before.len(), record.accounts_after.len());
    }

    assert_eq!(batched, sequential);
    assert_eq!(batched.receipts().len(), PEOPLE.len());
    assert_eq!(batched.economy().reservations.len(), 0);
}

#[test]
fn batched_progress_rejects_unordered_or_duplicate_actors() {
    let mut world = working_world();
    let before = world.clone();
    assert!(world.progress_actions(&[PersonId(2), PersonId(1)]).is_err());
    assert!(world.progress_actions(&[PersonId(1), PersonId(1)]).is_err());
    assert_eq!(world, before);
}

#[test]
fn one_transaction_and_one_validation_per_boundary() {
    let mut world = fixture();
    cost::reset();
    world.start_action(PersonId(1), 11).unwrap();
    let cost = cost::snapshot();
    assert_eq!(cost.transactions, 1);
    assert_eq!(cost.world_clones, 1);
    // Closure only: the published World is always valid at entry.
    assert_eq!(cost.validations, 1);

    cost::reset();
    world.set_tick(Tick::new(1)).unwrap();
    world.progress_actions(&[PersonId(1)]).unwrap();
    let cost = cost::snapshot();
    assert_eq!(cost.transactions, 1);
    assert_eq!(cost.world_clones, 1);
    assert_eq!(cost.validations, 2);
}

#[test]
fn rejected_transaction_does_not_publish_a_candidate() {
    let mut world = fixture();
    world.start_action(PersonId(1), 11).unwrap();
    let before = world.clone();
    cost::reset();
    // Already busy: the candidate is discarded, the committed World is kept.
    assert!(world.start_action(PersonId(1), 11).is_err());
    assert_eq!(world, before);
    assert_eq!(cost::snapshot().world_clones, 1);
}

#[test]
fn set_tick_rolls_back_in_place_without_cloning_or_validating_on_retrograde() {
    let mut world = fixture();
    world.set_tick(Tick::new(3)).unwrap();
    let before = world.clone();
    cost::reset();
    assert!(world.set_tick(Tick::new(2)).is_err());
    assert_eq!(world, before);
    assert_eq!(cost::snapshot(), cost::CostSnapshot::default());
}

#[test]
fn derived_binding_lookup_examines_only_the_actor_range() {
    let world = fixture();
    cost::reset();
    world.evaluate_bound_actions(PersonId(2)).unwrap();
    let examined = cost::snapshot().binding_rows_examined;
    assert_eq!(examined, 2, "one actor's two bindings, never all six");
}

#[test]
fn template_lookup_examines_a_bounded_configuration_set() {
    let world = fixture();
    cost::reset();
    world.plan_action(PersonId(1), 11).unwrap();
    let examined = cost::snapshot().template_rows_examined;
    assert!(examined > 0);
    assert!(
        examined <= 4,
        "at most both templates per lookup, got {examined}"
    );
}

#[test]
fn deserialization_rebuilds_the_settlement_index_once() {
    let mut world = fixture();
    world.start_action(PersonId(1), 10).unwrap();
    let json = serde_json::to_string(&world).unwrap();
    cost::reset();
    let mut restored: World = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, world);
    assert_eq!(cost::snapshot().index_rebuilds, 1);
    // The reconstructed settlement index is authoritative inside the boundary.
    assert!(restored.start_action(PersonId(1), 10).is_err());
}

#[test]
fn receipt_scans_happen_only_at_validation_boundaries() {
    let mut world = fixture();
    world.start_action(PersonId(1), 10).unwrap();
    assert_eq!(world.receipts().len(), 1);
    cost::reset();
    world.plan_action(PersonId(2), 11).unwrap();
    assert_eq!(cost::snapshot().receipt_rows_scanned, 0);
    cost::reset();
    world.validate().unwrap();
    assert_eq!(cost::snapshot().receipt_rows_scanned, 1);
}

/// Validation resolves the historical owner of every receipted ledger row.
/// With the ledger in id order that is a search, never a scan of the whole
/// ledger per receipt (which made every validation quadratic in history).
#[test]
fn historical_owner_lookups_do_not_scan_the_ledger() {
    let mut world = working_world();
    world.progress_actions(&PEOPLE).unwrap();
    assert_eq!(world.receipts().len(), PEOPLE.len());
    let ledger = world.economy().ledger.clone();
    assert!(ledger.windows(2).all(|pair| pair[0].id < pair[1].id));
    cost::reset();
    world.validate().unwrap();
    assert_eq!(cost::snapshot().ledger_rows_scanned, 0);
    // The lookup itself still answers as before, including for an unknown row.
    let wallet = world.receipts()[0].account;
    let known = world.receipts()[0].ledger_ids[0];
    assert_eq!(
        world.economy().owner_at_ledger(wallet, known).unwrap(),
        AccountOwner::Person(PEOPLE[0])
    );
    let unknown = fde_core::economy::LedgerId(ledger.last().unwrap().id.0 + 1);
    assert_eq!(
        world.economy().owner_at_ledger(wallet, unknown),
        Err(fde_core::economy::EconomyError::UnknownLedger)
    );
}
