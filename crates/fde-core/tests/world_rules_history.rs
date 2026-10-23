use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, LifecycleMode, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionTemplate, ActionTemplateConfig, DecisionConfig, Individual, Need, NeedRelief,
        PaymentFlow,
    },
    resources::{Catalogue, ResourceDefinition, ResourceKind},
    world::{ActionBinding, ActorBinding, LifecycleRequest, World},
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn payroll(
    duration: u32,
) -> (
    World,
    fde_core::economy::AccountId,
    fde_core::economy::AccountId,
) {
    let (source, successor) = (OrganizationId(2), OrganizationId(3));
    let (worker, source_voter, target_voter) = (PersonId(1), PersonId(2), PersonId(3));
    let mut source_org = Organization::new(
        source,
        "Old employer",
        GovernancePolicy::Decentralized { local_limit: 1 },
    )
    .unwrap();
    let mut target_org = Organization::new(
        successor,
        "Successor",
        GovernancePolicy::Decentralized { local_limit: 1 },
    )
    .unwrap();
    source_org.set_lifecycle_mode(LifecycleMode::Dynamic);
    target_org.set_lifecycle_mode(LifecycleMode::Dynamic);
    source_org.capacities = vec![("operating".into(), 1)];
    target_org.capacities = vec![("operating".into(), 1)];
    source_org.add_member(source_voter, Tick::ZERO).unwrap();
    target_org.add_member(target_voter, Tick::ZERO).unwrap();
    let mut people = BTreeMap::from([
        (worker, Individual::new(worker, "Independent worker")),
        (source_voter, Individual::new(source_voter, "Source voter")),
        (target_voter, Individual::new(target_voter, "Target voter")),
    ]);
    people.get_mut(&worker).unwrap().relations.employment = Some(source);
    people.get_mut(&source_voter).unwrap().relations.membership = Some(source);
    people.get_mut(&target_voter).unwrap().relations.membership = Some(successor);
    let mut catalogue = Catalogue::new(1);
    catalogue
        .insert(ResourceDefinition::new(
            ResourceId(1),
            "credits",
            ResourceKind::Stock,
            "currency",
            "credit",
            3,
            true,
        ))
        .unwrap();
    let mut economy = Economy::new(catalogue);
    let worker_wallet = economy
        .create_account(AccountOwner::Person(worker), None)
        .unwrap();
    let source_wallet = economy
        .create_account(AccountOwner::Organization(source), None)
        .unwrap();
    let target_wallet = economy
        .create_account(AccountOwner::Organization(successor), None)
        .unwrap();
    economy
        .initialize(source_wallet, ResourceId(1), q(5_000), "payroll")
        .unwrap();
    economy
        .initialize(target_wallet, ResourceId(1), q(10_000), "target-funds")
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([source_org, target_org]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![ActionTemplate {
                action_id: 55,
                kind: fde_core::people::ActionKind::Work,
                relief: NeedRelief::one(Need::Wellbeing, 5),
                costs: vec![],
                payouts: vec![PaymentFlow {
                    payer: source,
                    resource: ResourceId(1),
                    amount: q(1_000),
                }],
                duration,
                economic_value: 0,
                affinity: 0,
                perceived_risk: 0,
                principle_penalty: 0,
                requires_freedom: true,
                required_capabilities: vec![],
                required_skill: None,
                belief_subject: None,
            }],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world
        .bind_actor(ActorBinding {
            person: worker,
            account: worker_wallet,
            capabilities: vec![],
            skills: BTreeMap::new(),
            location: None,
        })
        .unwrap();
    world
        .bind_action(ActionBinding {
            actor: worker,
            action_id: 55,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: vec![source_wallet],
        })
        .unwrap();
    (world, source_wallet, target_wallet)
}

fn merge(world: &mut World) {
    let mut request = LifecycleRequest::merge(
        OrganizationId(2),
        OrganizationId(3),
        PersonId(3),
        world.tick(),
    );
    request.source_authorization.actor = PersonId(2);
    world.merge_organizations(request).unwrap();
}

#[test]
fn paid_premerge_payroll_receipt_validates_after_merge_and_json_roundtrip() {
    let (mut world, source_wallet, _) = payroll(1);
    world.start_action(PersonId(1), 55).unwrap();
    let receipt = world.receipts()[0].clone();
    assert_eq!(
        world
            .economy()
            .owner_at_ledger(source_wallet, receipt.ledger_ids[0])
            .unwrap(),
        AccountOwner::Organization(OrganizationId(2))
    );
    merge(&mut world);
    world.validate().unwrap();
    let decoded: World = serde_json::from_str(&serde_json::to_string(&world).unwrap()).unwrap();
    assert_eq!(decoded, world);
    assert_eq!(world.receipts()[0], receipt);
}

#[test]
fn pending_premerge_wage_keeps_original_intent_and_pays_from_novated_account_once() {
    let (mut world, source_wallet, _) = payroll(3);
    let started = world.start_action(PersonId(1), 55).unwrap();
    merge(&mut world);
    world.set_tick(Tick::new(2)).unwrap();
    let completed = world.progress_action(PersonId(1)).unwrap();
    assert!(completed.completed);
    assert_eq!(completed.intent_id, started.intent_id);
    assert_eq!(world.receipts()[0].rules_revision, 3);
    assert_eq!(
        world
            .economy()
            .try_available(source_wallet, ResourceId(1))
            .unwrap(),
        q(4_000)
    );
    assert_eq!(
        world.receipts()[0].intent.payouts[0].payer,
        OrganizationId(2)
    );
    assert!(world.progress_action(PersonId(1)).is_err());
    world.validate().unwrap();
}

#[test]
fn pending_wage_survives_two_successive_mergers_with_its_original_terms() {
    let (base, source_wallet, _) = payroll(3);
    let final_org = OrganizationId(4);
    let final_voter = PersonId(4);
    let mut people = base.people().clone();
    let mut voter = Individual::new(final_voter, "Final successor voter");
    voter.relations.membership = Some(final_org);
    people.insert(final_voter, voter);
    let mut institutions = base.institutions().clone();
    let mut org = Organization::new(
        final_org,
        "Final successor",
        GovernancePolicy::Decentralized { local_limit: 1 },
    )
    .unwrap();
    org.set_lifecycle_mode(LifecycleMode::Dynamic);
    org.capacities = vec![("operating".into(), 1)];
    org.add_member(final_voter, Tick::ZERO).unwrap();
    institutions.organizations.insert(final_org, org);
    let mut world = World::new(
        base.tick(),
        people,
        base.economy().clone(),
        institutions,
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    let bindings = base.rules_history().last().unwrap();
    world
        .bind_actor(bindings.actors[&PersonId(1)].clone())
        .unwrap();
    world.bind_action(bindings.bindings[0].clone()).unwrap();
    let started = world.start_action(PersonId(1), 55).unwrap();
    merge(&mut world);
    let mut second =
        LifecycleRequest::merge(OrganizationId(3), final_org, final_voter, world.tick());
    second.source_authorization.actor = PersonId(3);
    world.merge_organizations(second).unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    assert!(world.progress_action(PersonId(1)).unwrap().completed);
    assert_eq!(world.receipts()[0].intent.intent_id, started.intent_id);
    assert_eq!(
        world.receipts()[0].intent.payouts[0].payer,
        OrganizationId(2)
    );
    assert_eq!(
        world.economy().account(source_wallet).unwrap().owner,
        AccountOwner::Organization(final_org)
    );
    assert_eq!(
        world
            .economy()
            .try_available(source_wallet, ResourceId(1))
            .unwrap(),
        q(4_000)
    );
    world.validate().unwrap();
    assert_eq!(
        serde_json::from_str::<World>(&serde_json::to_string(&world).unwrap()).unwrap(),
        world
    );
}

#[test]
fn postmerge_payroll_uses_successor_rules_and_source_account_now_owned_by_successor() {
    let (mut world, source_wallet, _) = payroll(1);
    merge(&mut world);
    world.set_tick(Tick::new(1)).unwrap();
    world.start_action(PersonId(1), 55).unwrap();
    assert_eq!(world.receipts().last().unwrap().rules_revision, 4);
    assert_eq!(
        world.receipts().last().unwrap().intent.payouts[0].payer,
        OrganizationId(3)
    );
    assert_eq!(
        world
            .economy()
            .try_available(source_wallet, ResourceId(1))
            .unwrap(),
        q(4_000)
    );
}

#[test]
fn independent_employee_is_novated_without_becoming_a_member() {
    let (mut world, _, _) = payroll(1);
    assert_eq!(world.people()[&PersonId(1)].relations.membership, None);
    merge(&mut world);
    assert_eq!(
        world.people()[&PersonId(1)].relations.employment,
        Some(OrganizationId(3))
    );
    assert_eq!(world.people()[&PersonId(1)].relations.membership, None);
    assert_eq!(world.people()[&PersonId(1)].relations.residence, None);
}

#[test]
fn changed_historical_terms_or_missing_snapshot_are_rejected_on_ingress() {
    let (mut world, _, _) = payroll(1);
    world.start_action(PersonId(1), 55).unwrap();
    merge(&mut world);
    let mut json = serde_json::to_value(&world).unwrap();
    json["rules_history"][2]["actions"]["templates"][0]["payouts"][0]["amount"] =
        serde_json::json!(900);
    assert!(serde_json::from_value::<World>(json).is_err());
    let mut json = serde_json::to_value(&world).unwrap();
    json["rules_history"].as_array_mut().unwrap().remove(2);
    assert!(serde_json::from_value::<World>(json).is_err());
}

#[test]
fn rules_snapshot_ledger_and_ownership_boundaries_cannot_regress() {
    let (world, _, _) = payroll(1);
    let mut json = serde_json::to_value(&world).unwrap();
    json["rules_history"][2]["ledger_boundary"] = serde_json::json!(0);
    assert!(serde_json::from_value::<World>(json).is_err());

    let mut json = serde_json::to_value(&world).unwrap();
    json["rules_history"][1]["ownership_sequence"] = serde_json::json!(0);
    assert!(serde_json::from_value::<World>(json).is_err());
}

#[test]
fn novation_history_must_match_the_account_source_organization() {
    let (mut world, _, _) = payroll(1);
    world.start_action(PersonId(1), 55).unwrap();
    merge(&mut world);
    let mut json = serde_json::to_value(&world).unwrap();
    json["lifecycle_journal"][0]["source"] = serde_json::json!(3);
    assert!(serde_json::from_value::<World>(json).is_err());
}

#[test]
fn action_receipt_cannot_precede_its_rule_snapshot_capture() {
    let (mut world, _, _) = payroll(1);
    world.start_action(PersonId(1), 55).unwrap();
    merge(&mut world);
    world.set_tick(Tick::new(2)).unwrap();
    let mut json = serde_json::to_value(&world).unwrap();
    json["rules_history"][2]["captured_at"] = serde_json::json!(1);
    json["rules_history"][3]["captured_at"] = serde_json::json!(1);
    assert!(serde_json::from_value::<World>(json).is_err());
}

#[test]
fn historical_snapshot_actor_identity_and_account_are_validated_without_bindings() {
    let (world, _, _) = payroll(1);
    let mut json = serde_json::to_value(&world).unwrap();
    json["rules_history"][1]["actors"]["1"]["person"] = serde_json::json!(999);
    assert!(serde_json::from_value::<World>(json).is_err());
}

#[test]
fn same_tick_owner_at_ledger_distinguishes_pre_and_postnovation_payroll() {
    let (mut world, source_wallet, _) = payroll(1);
    world.start_action(PersonId(1), 55).unwrap();
    let before = world.receipts()[0].ledger_ids[0];
    merge(&mut world);
    world.set_tick(Tick::new(1)).unwrap();
    world.start_action(PersonId(1), 55).unwrap();
    let after = world.receipts()[1].ledger_ids[0];
    assert_eq!(before, fde_core::economy::LedgerId(5));
    assert!(after > before);
    assert_eq!(
        world
            .economy()
            .owner_at_ledger(source_wallet, before)
            .unwrap(),
        AccountOwner::Organization(OrganizationId(2))
    );
    assert_eq!(
        world
            .economy()
            .owner_at_ledger(source_wallet, after)
            .unwrap(),
        AccountOwner::Organization(OrganizationId(3))
    );
}
