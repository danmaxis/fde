use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, EconomyError, LedgerMovement},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig, ActivityKind, DecisionConfig,
        Individual, Need, NeedConfig, NeedMapping, NeedRelief, NeedValue, PaymentFlow, PeopleError,
        RejectionReason,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{ActionBinding, ActorBinding, World, WorldError},
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

fn q(value: i64) -> Quantity {
    Quantity::from_scaled(value).unwrap()
}

#[test]
fn initial_positions_are_ordered_validated_observations_not_tile_dependencies() {
    use fde_core::world::{CurrentPosition, RelocationObservation};
    use fde_types::LocationId;
    let (existing, _, _) = fixture(1_000, 5_000, 1);
    let world = World::new(
        Tick::ZERO,
        existing.people().clone(),
        existing.economy().clone(),
        existing.institutions().clone(),
        existing.justice().clone(),
        existing.action_config().clone(),
        DecisionConfig::default(),
    )
    .unwrap();
    let input = RelocationObservation {
        input_id: "initial-1".into(),
        subject: PersonId(1),
        observed_at: Tick::ZERO,
        position: CurrentPosition::KnownAt(LocationId(7)),
        source: "synthetic-host".into(),
        proof: "declared-location".into(),
    };
    let positioned = world
        .clone()
        .with_initial_positions(vec![input.clone()])
        .unwrap();
    assert_eq!(
        positioned.current_position(PersonId(1)),
        Some(CurrentPosition::KnownAt(LocationId(7)))
    );
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&positioned).unwrap()).unwrap(),
        positioned
    );
    assert!(
        world
            .clone()
            .with_initial_positions(vec![input.clone(), input])
            .is_err()
    );
    assert!(existing.with_initial_positions(vec![]).is_err());
    world.validate().unwrap();
}

#[test]
fn admission_planning_is_pure_and_matches_checked_execution() {
    for stock in [0, 1_000, 5_000] {
        for wages in [0, 1_000, 5_000] {
            for duration in [1, 3] {
                let (world, _, _) = fixture(stock, wages, duration);
                let before = world.clone();
                for action in [10, 20, 30, 31] {
                    let plan = world.plan_action(PersonId(1), action);
                    let executed = world.clone().start_action(PersonId(1), action);
                    assert_eq!(
                        plan.is_ok(),
                        executed.is_ok(),
                        "stock={stock} wages={wages} duration={duration} action={action}: {plan:?} / {executed:?}"
                    );
                    if let Ok(intent) = plan {
                        assert_eq!(intent.intent_id, executed.unwrap().intent_id);
                    }
                }
                assert_eq!(world, before);
            }
        }
    }
}

#[test]
fn batch_needs_match_individual_updates_and_reject_duplicates_atomically() {
    let (mut batch, _, _) = fixture(1_000, 5_000, 1);
    batch.set_tick(Tick::new(7)).unwrap();
    let mut individual = batch.clone();
    let config = NeedConfig::default();
    individual
        .advance_person_needs(PersonId(1), ActivityKind::Working, &config)
        .unwrap();
    batch
        .advance_needs_batch(&[(PersonId(1), ActivityKind::Working)], &config)
        .unwrap();
    assert_eq!(batch, individual);
    batch.set_tick(Tick::new(8)).unwrap();
    let before = batch.clone();
    assert!(
        batch
            .advance_needs_batch(
                &[
                    (PersonId(1), ActivityKind::Working),
                    (PersonId(1), ActivityKind::Idle)
                ],
                &config
            )
            .is_err()
    );
    assert_eq!(batch, before);
    assert!(
        batch
            .advance_needs_batch(
                &[
                    (PersonId(1), ActivityKind::Working),
                    (PersonId(99), ActivityKind::Idle)
                ],
                &config
            )
            .is_err()
    );
    assert_eq!(batch, before);
}

#[test]
fn bootstrap_bindings_are_validated_as_one_atomic_revision() {
    let (existing, wallet, _) = fixture(10_000, 10_000, 1);
    let world = World::new(
        Tick::ZERO,
        existing.people().clone(),
        existing.economy().clone(),
        existing.institutions().clone(),
        existing.justice().clone(),
        existing.action_config().clone(),
        DecisionConfig::default(),
    )
    .unwrap();
    let actor = ActorBinding {
        person: PersonId(1),
        account: wallet,
        capabilities: vec![],
        skills: BTreeMap::new(),
        location: None,
    };
    let action = ActionBinding {
        actor: PersonId(1),
        action_id: 30,
        cost_destinations: vec![],
        provisions: vec![],
        payout_accounts: vec![],
    };
    let populated = world
        .clone()
        .with_bootstrap_bindings(vec![actor.clone()], vec![action.clone()])
        .unwrap();
    populated.validate().unwrap();
    let wire = serde_json::to_value(&populated).unwrap();
    assert_eq!(wire["rules_history"].as_array().unwrap().len(), 2);
    assert_eq!(wire["rules_revision"], 2);
    assert_eq!(
        populated
            .evaluate_bound_actions(PersonId(1))
            .unwrap()
            .selected
            .unwrap()
            .action_id,
        30
    );
    assert!(
        world
            .clone()
            .with_bootstrap_bindings(vec![actor.clone(), actor.clone()], vec![])
            .is_err()
    );
    assert!(
        world
            .clone()
            .with_bootstrap_bindings(vec![], vec![action])
            .is_err()
    );
    assert!(
        populated
            .with_bootstrap_bindings(vec![actor], vec![])
            .is_err()
    );
    world.validate().unwrap();
}

fn fixture(stock: i64, wages: i64, duration: u32) -> (World, AccountId, AccountId) {
    fixture_with_person(stock, wages, duration, |_| {})
}

fn fixture_with_person(
    stock: i64,
    wages: i64,
    duration: u32,
    configure: impl FnOnce(&mut Individual),
) -> (World, AccountId, AccountId) {
    let mut catalogue = Catalogue::new(1);
    for id in 1..=2 {
        let mut resource = ResourceDefinition::stock(
            ResourceId(id),
            format!("stock-{id}"),
            format!("stock-{id}"),
            "stock",
        );
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let wallet = economy
        .create_account(AccountOwner::Person(PersonId(1)), None)
        .unwrap();
    let provider = economy
        .create_account(AccountOwner::Organization(OrganizationId(2)), None)
        .unwrap();
    economy
        .initialize(wallet, ResourceId(1), q(10_000), "initial")
        .unwrap();
    economy
        .initialize(provider, ResourceId(1), q(wages), "initial")
        .unwrap();
    economy
        .initialize(provider, ResourceId(2), q(stock), "initial")
        .unwrap();
    let mut person = Individual::new(PersonId(1), "Ada");
    person
        .needs
        .insert(Need::Satiety, NeedValue::new(10).unwrap());
    configure(&mut person);
    let free = ActionTemplate {
        action_id: 30,
        kind: ActionKind::Rest,
        relief: NeedRelief::one(Need::Energy, 1),
        costs: vec![],
        payouts: vec![],
        duration: 1,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: false,
        required_capabilities: vec![],
        required_skill: None,
        belief_subject: None,
    };
    let mut purchase = free.clone();
    purchase.action_id = 10;
    purchase.kind = ActionKind::PurchaseFood;
    purchase.relief = NeedRelief::one(Need::Satiety, 50);
    purchase.costs = vec![ActionCost {
        resource: ResourceId(1),
        amount: q(1_000),
    }];
    purchase.duration = duration;
    let mut work = free.clone();
    work.action_id = 20;
    work.kind = ActionKind::Work;
    work.relief = NeedRelief::ZERO;
    work.economic_value = 100;
    work.payouts = vec![PaymentFlow {
        payer: OrganizationId(2),
        resource: ResourceId(1),
        amount: q(2_000),
    }];
    let mut tie = free.clone();
    tie.action_id = 31;
    let mut world = World::new(
        Tick::ZERO,
        BTreeMap::from([(PersonId(1), person)]),
        economy,
        Institutions::new([Organization::new(
            OrganizationId(2),
            "shop",
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap()])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![purchase, work, free, tie],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world
        .bind_actor(ActorBinding {
            person: PersonId(1),
            account: wallet,
            capabilities: vec![],
            skills: BTreeMap::new(),
            location: None,
        })
        .unwrap();
    for binding in [
        ActionBinding {
            actor: PersonId(1),
            action_id: 10,
            cost_destinations: vec![Some(provider)],
            provisions: vec![fde_core::world::Provision {
                from: provider,
                resource: ResourceId(2),
                amount: q(1_000),
            }],
            payout_accounts: vec![],
        },
        ActionBinding {
            actor: PersonId(1),
            action_id: 20,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: vec![provider],
        },
        ActionBinding {
            actor: PersonId(1),
            action_id: 30,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: vec![],
        },
        ActionBinding {
            actor: PersonId(1),
            action_id: 31,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: vec![],
        },
    ] {
        world.bind_action(binding).unwrap();
    }
    (world, wallet, provider)
}

#[test]
fn needs_use_current_tick_and_double_update_is_whole_world_atomic() {
    let (mut world, _, _) = fixture(1_000, 5_000, 1);
    world.set_tick(Tick::new(7)).unwrap();
    let mut expected = world.people()[&PersonId(1)].clone();
    let config = NeedConfig::default();
    expected
        .advance_needs(ActivityKind::Working, Tick::new(7), &config)
        .unwrap();
    world
        .advance_person_needs(PersonId(1), ActivityKind::Working, &config)
        .unwrap();
    assert_eq!(world.people()[&PersonId(1)], expected);
    assert_eq!(expected.needs[&Need::Satiety].get(), 9);
    let before = world.clone();
    assert_eq!(
        world.advance_person_needs(PersonId(1), ActivityKind::Idle, &config),
        Err(WorldError::People(PeopleError::StaleObservation))
    );
    assert_eq!(world, before);
    world.set_tick(Tick::new(8)).unwrap();
    world
        .advance_person_needs(PersonId(1), ActivityKind::Idle, &config)
        .unwrap();
    assert_eq!(world.people()[&PersonId(1)].needs[&Need::Satiety].get(), 8);
}

#[test]
fn need_advancement_preserves_external_authority_and_rejects_dead_people_atomically() {
    for mapping in [
        NeedMapping::NativeObserved,
        NeedMapping::Aggregate,
        NeedMapping::Unsupported,
    ] {
        let (mut world, _, _) = fixture_with_person(1_000, 5_000, 1, |person| {
            person.mappings.insert(Need::Satiety, mapping);
        });
        world.set_tick(Tick::new(1)).unwrap();
        world
            .advance_person_needs(PersonId(1), ActivityKind::Working, &NeedConfig::default())
            .unwrap();
        assert_eq!(world.people()[&PersonId(1)].needs[&Need::Satiety].get(), 10);
        assert_eq!(
            world.people()[&PersonId(1)].last_need_update,
            Some(Tick::new(1))
        );
        world.validate().unwrap();
        assert_eq!(
            serde_json::from_value::<World>(serde_json::to_value(&world).unwrap()).unwrap(),
            world
        );
    }
    let (mut world, _, _) = fixture(1_000, 5_000, 1);
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "death".into(),
            subject: PersonId(1),
            observed_at: Tick::ZERO,
            change: fde_core::world::LifeChange::Dead,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    let before = world.clone();
    assert_eq!(
        world.advance_person_needs(PersonId(1), ActivityKind::Idle, &NeedConfig::default()),
        Err(WorldError::People(PeopleError::Dead))
    );
    assert_eq!(world, before);
}

#[test]
fn bound_decisions_are_read_only_exact_and_purchase_takes_real_goods() {
    let (mut world, wallet, provider) = fixture(1_000, 5_000, 3);
    let before = world.clone();
    let decision = world.evaluate_bound_actions(PersonId(1)).unwrap();
    assert_eq!(decision, world.evaluate_bound_actions(PersonId(1)).unwrap());
    assert_eq!(world, before);
    assert_eq!(decision.scores.len(), 4);
    assert_eq!(decision.selected.as_ref().unwrap().action_id, 10);
    assert!(!world.start_action(PersonId(1), 10).unwrap().completed);
    assert_eq!(world.people()[&PersonId(1)].needs[&Need::Satiety].get(), 10);
    assert_eq!(
        world.evaluate_bound_actions(PersonId(1)),
        Err(WorldError::Busy)
    );
    world
        .advance_person_needs(PersonId(1), ActivityKind::Working, &NeedConfig::default())
        .unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    assert!(!world.progress_action(PersonId(1)).unwrap().completed);
    world.set_tick(Tick::new(2)).unwrap();
    assert!(world.progress_action(PersonId(1)).unwrap().completed);
    assert_eq!(
        world
            .economy()
            .try_available(wallet, ResourceId(1))
            .unwrap(),
        q(9_000)
    );
    assert_eq!(
        world
            .economy()
            .try_available(provider, ResourceId(2))
            .unwrap(),
        Quantity::ZERO
    );
    assert_eq!(world.receipts()[0].ledger_ids.len(), 3);
    world.validate().unwrap();
}

#[test]
fn unrepresentable_completion_is_not_reported_as_missing_goods() {
    let (world, _, _) = fixture(1_000, 5_000, 3);
    let mut world = world;
    world.set_tick(Tick::new(u64::MAX)).unwrap();
    let before = world.clone();
    let decision = world.evaluate_bound_actions(PersonId(1)).unwrap();
    assert!(decision.rejected.iter().any(|rejected| {
        rejected.action_id == 10 && rejected.reason == RejectionReason::InvalidCandidate
    }));
    assert_ne!(decision.selected.unwrap().action_id, 10);
    assert_eq!(world, before);
}

#[test]
fn unavailable_provisions_and_payers_do_not_hide_feasible_choices_or_mint_goods() {
    let (mut world, wallet, provider) = fixture(0, 5_000, 1);
    let decision = world.evaluate_bound_actions(PersonId(1)).unwrap();
    assert_eq!(decision.selected.as_ref().unwrap().action_id, 20);
    assert!(
        decision
            .rejected
            .iter()
            .any(|r| r.action_id == 10 && r.reason == RejectionReason::KnownUnavailable)
    );
    world.start_action(PersonId(1), 20).unwrap();
    assert_eq!(
        world
            .economy()
            .try_available(wallet, ResourceId(1))
            .unwrap(),
        q(12_000)
    );
    assert_eq!(
        world
            .economy()
            .try_available(provider, ResourceId(1))
            .unwrap(),
        q(3_000)
    );
    assert_eq!(world.people()[&PersonId(1)].needs[&Need::Satiety].get(), 10);
    let (mut world, _, _) = fixture(0, 0, 1);
    let decision = world.evaluate_bound_actions(PersonId(1)).unwrap();
    assert_eq!(decision.selected.as_ref().unwrap().action_id, 30);
    assert_eq!(
        decision
            .scores
            .iter()
            .map(|s| s.action_id)
            .collect::<Vec<_>>(),
        vec![30, 31]
    );
    assert_eq!(decision.rejected.len(), 2);
    assert!(
        decision
            .rejected
            .iter()
            .any(|r| r.action_id == 20 && r.reason == RejectionReason::OverBudget)
    );
    world.start_action(PersonId(1), 30).unwrap();
    assert!(world.receipts()[0].ledger_ids.is_empty());
    assert_eq!(world.people()[&PersonId(1)].needs[&Need::Satiety].get(), 10);
}

#[test]
fn explicit_mutations_return_exact_real_ledger_ids_and_roundtrip() {
    let (mut world, wallet, provider) = fixture(0, 0, 1);
    world.set_tick(Tick::new(4)).unwrap();
    let first = world.economy().ledger.len();
    let ids = world
        .inject_resource(provider, ResourceId(2), q(2_000), "debug:command-1")
        .unwrap();
    assert_eq!(
        ids,
        world.economy().ledger[first..]
            .iter()
            .map(|e| e.id)
            .collect::<Vec<_>>()
    );
    assert_eq!(ids.len(), 1);
    let entry = &world.economy().ledger[first];
    assert_eq!(entry.movement, LedgerMovement::Source);
    assert_eq!(entry.operation, "import");
    assert_eq!(entry.tick, Tick::new(4));
    let next = world.economy().ledger.len();
    let ids = world
        .transfer_resource(provider, wallet, ResourceId(2), q(1_000))
        .unwrap();
    assert_eq!(
        ids,
        world.economy().ledger[next..]
            .iter()
            .map(|e| e.id)
            .collect::<Vec<_>>()
    );
    assert_eq!(ids.len(), 1);
    assert_eq!(
        world.economy().ledger[next].movement,
        LedgerMovement::Transfer
    );
    world.validate().unwrap();
    assert_eq!(
        serde_json::from_str::<World>(&serde_json::to_string(&world).unwrap()).unwrap(),
        world
    );
}

#[test]
fn rejected_mutations_preserve_every_store_and_quantity_contract() {
    let (mut world, wallet, provider) = fixture(0, 0, 1);
    let before = world.clone();
    assert_eq!(
        world.inject_resource(AccountId(999), ResourceId(1), q(1_000), "debug"),
        Err(WorldError::Economy(EconomyError::UnknownAccount))
    );
    assert_eq!(world, before);
    assert!(
        world
            .inject_resource(wallet, ResourceId(1), q(1_000), " ")
            .is_err()
    );
    assert_eq!(world, before);
    assert!(
        world
            .transfer_resource(provider, wallet, ResourceId(1), q(1_000))
            .is_err()
    );
    assert_eq!(world, before);
    assert!(Quantity::from_scaled(-1).is_none());
    assert!(serde_json::from_str::<Quantity>("-1").is_err());
    // Zero follows Economy's existing contract, including its ledger behavior.
    let mut economy = world.economy().clone();
    let expected = economy.import_stock(wallet, ResourceId(1), Quantity::ZERO, Tick::ZERO, "zero");
    let actual = world.inject_resource(wallet, ResourceId(1), Quantity::ZERO, "zero");
    assert_eq!(actual.is_ok(), expected.is_ok());
    assert_eq!(world.economy(), &economy);
}

#[test]
fn composed_consumption_destroys_stock_with_a_real_sink_entry_atomically() {
    let (mut world, _, provider) = fixture(0, 0, 1);
    world
        .inject_resource(provider, ResourceId(2), q(2_000), "debug:parts")
        .unwrap();
    world.set_tick(Tick::new(3)).unwrap();
    let held = world
        .economy()
        .try_available(provider, ResourceId(2))
        .unwrap();
    let first = world.economy().ledger.len();
    let ids = world
        .consume_resource(provider, ResourceId(2), q(1_500))
        .unwrap();
    assert_eq!(
        ids,
        world.economy().ledger[first..]
            .iter()
            .map(|e| e.id)
            .collect::<Vec<_>>()
    );
    assert_eq!(ids.len(), 1);
    let entry = &world.economy().ledger[first];
    assert_eq!(entry.movement, LedgerMovement::Sink);
    assert_eq!(entry.tick, Tick::new(3));
    assert_eq!(
        world
            .economy()
            .try_available(provider, ResourceId(2))
            .unwrap(),
        held.checked_sub(q(1_500)).unwrap()
    );
    world.validate().unwrap();
    // A shortfall or an unknown account changes nothing.
    let before = world.clone();
    assert_eq!(
        world.consume_resource(provider, ResourceId(2), q(1_000)),
        Err(WorldError::Economy(EconomyError::InsufficientAvailable))
    );
    assert_eq!(world, before);
    assert!(
        world
            .consume_resource(AccountId(999), ResourceId(2), q(1))
            .is_err()
    );
    assert_eq!(world, before);
}
