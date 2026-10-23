use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionCapability, ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig,
        DecisionConfig, Individual, Need, NeedRelief, NeedValue, PaymentFlow,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{ActionBinding, ActorBinding, LifeChange, Provision, StatusObservation, World},
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn fixture(duration: u32) -> (World, AccountId, AccountId) {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(1, "credits"), (2, "provisions")] {
        let mut resource = ResourceDefinition::stock(ResourceId(id), name, name, name);
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let person = PersonId(1);
    let organization = OrganizationId(2);
    let wallet = economy
        .create_account(AccountOwner::Person(person), None)
        .unwrap();
    let shop = economy
        .create_account(AccountOwner::Organization(organization), None)
        .unwrap();
    economy
        .initialize(wallet, ResourceId(1), q(5_000), "initial")
        .unwrap();
    economy
        .initialize(wallet, ResourceId(2), q(1_000), "initial")
        .unwrap();
    economy
        .initialize(shop, ResourceId(1), q(10_000), "initial")
        .unwrap();
    economy
        .initialize(shop, ResourceId(2), q(3_000), "initial")
        .unwrap();
    let mut individual = Individual::new(person, "Ada");
    individual
        .needs
        .insert(Need::Satiety, NeedValue::new(40).unwrap());
    let mut template = ActionTemplate {
        action_id: 10,
        kind: ActionKind::PurchaseFood,
        relief: NeedRelief::one(Need::Satiety, 20),
        costs: vec![ActionCost {
            resource: ResourceId(1),
            amount: q(2_000),
        }],
        payouts: vec![],
        duration,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![ActionCapability::Supplier],
        required_skill: None,
        belief_subject: None,
    };
    let purchase = template.clone();
    template.action_id = 11;
    template.kind = ActionKind::Eat;
    template.costs = vec![ActionCost {
        resource: ResourceId(2),
        amount: q(1_000),
    }];
    template.required_capabilities.clear();
    template.duration = 1;
    let eat = template.clone();
    template.action_id = 12;
    template.kind = ActionKind::Work;
    template.costs.clear();
    template.relief = NeedRelief::one(Need::Wellbeing, 5);
    template.payouts = vec![PaymentFlow {
        payer: organization,
        resource: ResourceId(1),
        amount: q(1_000),
    }];
    let mut world = World::new(
        Tick::ZERO,
        BTreeMap::from([(person, individual)]),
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
            templates: vec![purchase, eat, template],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world
        .bind_actor(ActorBinding {
            person,
            account: wallet,
            capabilities: vec![ActionCapability::Supplier],
            skills: BTreeMap::new(),
            location: None,
        })
        .unwrap();
    for binding in [
        ActionBinding {
            actor: person,
            action_id: 10,
            cost_destinations: vec![Some(shop)],
            provisions: vec![Provision {
                from: shop,
                resource: ResourceId(2),
                amount: q(1_000),
            }],
            payout_accounts: vec![],
        },
        ActionBinding {
            actor: person,
            action_id: 11,
            cost_destinations: vec![None],
            provisions: vec![],
            payout_accounts: vec![],
        },
        ActionBinding {
            actor: person,
            action_id: 12,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: vec![shop],
        },
    ] {
        world.bind_action(binding).unwrap();
    }
    (world, wallet, shop)
}

#[test]
fn purchase_pays_real_seller_consumes_real_goods_and_links_receipt() {
    let (mut world, wallet, shop) = fixture(1);
    let outcome = world.start_action(PersonId(1), 10).unwrap();
    assert!(outcome.completed);
    assert_eq!(
        world
            .economy()
            .try_available(wallet, ResourceId(1))
            .unwrap(),
        q(3_000)
    );
    assert_eq!(
        world.economy().try_available(shop, ResourceId(1)).unwrap(),
        q(12_000)
    );
    assert_eq!(
        world.economy().try_available(shop, ResourceId(2)).unwrap(),
        q(2_000)
    );
    assert_eq!(
        world
            .economy()
            .try_available(wallet, ResourceId(2))
            .unwrap(),
        q(1_000)
    );
    assert_eq!(world.people()[&PersonId(1)].needs[&Need::Satiety].get(), 60);
    assert_eq!(world.receipts().len(), 1);
    assert_eq!(world.receipts()[0].ledger_ids.len(), 3);
    assert_eq!(world.receipts()[0].intent.intent_id, outcome.intent_id);
    assert!(world.people()[&PersonId(1)].relations.membership.is_none());
    world.validate().unwrap();
}

#[test]
fn eating_and_work_use_actual_inventory_and_employer_money() {
    let (mut world, wallet, shop) = fixture(1);
    world.start_action(PersonId(1), 11).unwrap();
    assert_eq!(
        world
            .economy()
            .try_available(wallet, ResourceId(2))
            .unwrap(),
        Quantity::ZERO
    );
    world.set_tick(Tick::new(1)).unwrap();
    world.start_action(PersonId(1), 12).unwrap();
    assert_eq!(
        world
            .economy()
            .try_available(wallet, ResourceId(1))
            .unwrap(),
        q(6_000)
    );
    assert_eq!(
        world.economy().try_available(shop, ResourceId(1)).unwrap(),
        q(9_000)
    );
    assert!(world.people()[&PersonId(1)].relations.membership.is_none());
    world.validate().unwrap();
}

#[test]
fn failed_settlement_rolls_back_every_store_and_cannot_reuse_completion() {
    let (mut world, _, _) = fixture(1);
    world.start_action(PersonId(1), 11).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    let before = world.clone();
    assert!(world.start_action(PersonId(1), 11).is_err());
    assert_eq!(world, before);
    world.start_action(PersonId(1), 10).unwrap();
    let committed = world.clone();
    assert!(world.start_action(PersonId(1), 12).is_err());
    assert!(world.progress_action(PersonId(1)).is_err());
    assert_eq!(world, committed);
}

#[test]
fn duration_reserves_all_inputs_then_settles_original_intent_once() {
    let (mut world, wallet, shop) = fixture(3);
    let started = world.start_action(PersonId(1), 10).unwrap();
    assert!(!started.completed);
    assert_eq!(
        world
            .economy()
            .try_balance(wallet, ResourceId(1))
            .unwrap()
            .reserved,
        q(2_000)
    );
    assert_eq!(
        world
            .economy()
            .try_balance(shop, ResourceId(2))
            .unwrap()
            .reserved,
        q(1_000)
    );
    assert_eq!(world.people()[&PersonId(1)].needs[&Need::Satiety].get(), 40);
    let before = world.clone();
    assert!(world.progress_action(PersonId(1)).is_err());
    assert_eq!(world, before);
    world.set_tick(Tick::new(1)).unwrap();
    assert!(!world.progress_action(PersonId(1)).unwrap().completed);
    world.set_tick(Tick::new(2)).unwrap();
    let completed = world.progress_action(PersonId(1)).unwrap();
    assert!(completed.completed);
    assert_eq!(started.intent_id, completed.intent_id);
    assert_eq!(world.receipts()[0].settled_at, Tick::new(2));
    assert!(world.economy().reservations.is_empty());
    assert_eq!(world.people()[&PersonId(1)].needs[&Need::Satiety].get(), 60);
    world.validate().unwrap();
}

#[test]
fn receipts_and_pending_actions_roundtrip_and_forged_payment_is_rejected() {
    let (mut world, _, _) = fixture(3);
    world.start_action(PersonId(1), 10).unwrap();
    let json = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&json).unwrap(), world);
    world.set_tick(Tick::new(2)).unwrap();
    world.progress_action(PersonId(1)).unwrap();
    let json = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&json).unwrap(), world);
    let mut forged: serde_json::Value = serde_json::from_str(&json).unwrap();
    forged["receipts"][0]["ledger_ids"][0] = serde_json::json!(999_999);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged: serde_json::Value = serde_json::from_str(&json).unwrap();
    forged["receipts"][0]["intent"]["relief"]["satiety"] = serde_json::json!(99);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn late_inventory_overflow_rolls_back_already_staged_payment() {
    let (world, wallet, _) = fixture(1);
    let mut economy = world.economy().clone();
    economy
        .initialize(wallet, ResourceId(2), q(i64::MAX - 1_000), "full_inventory")
        .unwrap();
    let mut encoded = serde_json::to_value(&world).unwrap();
    encoded["economy"] = serde_json::to_value(economy).unwrap();
    let mut world: World = serde_json::from_value(encoded).unwrap();
    let before = world.clone();
    assert!(world.start_action(PersonId(1), 10).is_err());
    assert_eq!(world, before);
}

#[test]
fn impossible_completion_tick_rejects_action_before_reserving_anything() {
    let (mut world, _, _) = fixture(3);
    world.set_tick(Tick::new(u64::MAX)).unwrap();
    let before = world.clone();
    assert!(world.start_action(PersonId(1), 10).is_err());
    assert_eq!(world, before);
}

#[test]
fn snapshot_cannot_detach_or_reuse_settlement_proofs() {
    let (mut world, _, _) = fixture(1);
    world.start_action(PersonId(1), 10).unwrap();
    let encoded = serde_json::to_value(&world).unwrap();
    for field in ["receipts", "committed_intents"] {
        let mut forged = encoded.clone();
        if field == "receipts" {
            forged[field] = serde_json::json!([]);
        } else {
            forged["people"]["1"][field] = serde_json::json!([]);
        }
        assert!(serde_json::from_value::<World>(forged).is_err());
    }
    let mut forged = encoded;
    forged["next_transaction"] = serde_json::json!(1);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

fn status(input_id: &str, change: LifeChange, tick: u64) -> StatusObservation {
    StatusObservation {
        input_id: input_id.to_owned(),
        subject: PersonId(1),
        observed_at: Tick::new(tick),
        change,
        source: "test-host".to_owned(),
        proof: format!("proof:{input_id}"),
    }
}

#[test]
fn detention_releases_world_holds_and_resume_renews_then_settles_once() {
    let (mut world, wallet, shop) = fixture(3);
    let started = world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    assert!(!world.progress_action(PersonId(1)).unwrap().completed);
    world.set_tick(Tick::new(2)).unwrap();
    let detention = status("detain-1", LifeChange::Detained, 2);
    assert!(world.apply_status(detention.clone()).unwrap());
    assert!(world.economy().reservations.is_empty());
    assert_eq!(
        world
            .economy()
            .try_balance(wallet, ResourceId(1))
            .unwrap()
            .reserved,
        Quantity::ZERO
    );
    assert_eq!(
        world
            .economy()
            .try_available(wallet, ResourceId(1))
            .unwrap(),
        q(5_000)
    );
    assert_eq!(
        world.people()[&PersonId(1)]
            .suspended_activity
            .as_ref()
            .unwrap()
            .activity
            .remaining,
        1
    );
    let suspended = world.clone();
    assert!(world.progress_action(PersonId(1)).is_err());
    assert_eq!(world, suspended);

    world.set_tick(Tick::new(3)).unwrap();
    assert!(
        world
            .apply_status(status("release-1", LifeChange::Released, 3))
            .unwrap()
    );
    assert!(!world.apply_status(detention).unwrap());
    let resumed = world.resume_action(PersonId(1)).unwrap();
    assert_eq!(resumed.intent_id, started.intent_id);
    assert!(!resumed.completed);
    assert_eq!(
        world
            .economy()
            .try_balance(wallet, ResourceId(1))
            .unwrap()
            .reserved,
        q(2_000)
    );
    assert_eq!(
        world
            .economy()
            .try_balance(shop, ResourceId(2))
            .unwrap()
            .reserved,
        q(1_000)
    );

    world.set_tick(Tick::new(4)).unwrap();
    let completed = world.progress_action(PersonId(1)).unwrap();
    assert!(completed.completed);
    assert_eq!(completed.intent_id, started.intent_id);
    assert_eq!(world.receipts().len(), 1);
    assert_eq!(world.receipts()[0].settled_at, Tick::new(4));
    assert!(world.economy().reservations.is_empty());
    assert!(world.progress_action(PersonId(1)).is_err());
    assert_eq!(world.receipts().len(), 1);
    let completed = world.clone();
    assert!(world.set_tick(Tick::new(3)).is_err());
    assert_eq!(world, completed);
    world.validate().unwrap();
}

#[test]
fn death_releases_world_holds_and_terminal_action_cannot_resume() {
    let (mut world, wallet, shop) = fixture(3);
    world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_status(status("death-1", LifeChange::Dead, 1))
        .unwrap();
    assert!(
        serde_json::to_value(&world).unwrap()["pending"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    assert!(world.economy().reservations.is_empty());
    assert_eq!(
        world
            .economy()
            .try_available(wallet, ResourceId(1))
            .unwrap(),
        q(5_000)
    );
    assert_eq!(
        world.economy().try_available(shop, ResourceId(2)).unwrap(),
        q(3_000)
    );
    assert!(world.resume_action(PersonId(1)).is_err());
    assert!(world.people()[&PersonId(1)].suspended_activity.is_none());
    world.validate().unwrap();
}

#[test]
fn suspended_snapshot_must_match_the_exact_pending_continuation() {
    let (mut world, _, _) = fixture(3);
    world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_status(status("detain-corrupt", LifeChange::Detained, 1))
        .unwrap();
    let mut forged = serde_json::to_value(&world).unwrap();
    forged["pending"]["1"]["remaining"] = serde_json::json!(1);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn unbound_activity_cannot_be_loaded_as_a_world_owned_completion() {
    let (world, _, _) = fixture(3);
    let mut person = world.people()[&PersonId(1)].clone();
    person
        .start_activity(fde_core::people::Activity::physical(
            ActionKind::Work,
            2,
            Tick::ZERO,
            None,
        ))
        .unwrap();
    let mut encoded = serde_json::to_value(&world).unwrap();
    encoded["people"]["1"] = serde_json::to_value(person).unwrap();
    assert!(serde_json::from_value::<World>(encoded).is_err());
}

#[test]
fn failed_second_reservation_on_resume_rolls_back_the_first() {
    let (mut world, wallet, shop) = fixture(3);
    world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_status(status("detain", LifeChange::Detained, 1))
        .unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    world
        .apply_status(status("release", LifeChange::Released, 2))
        .unwrap();
    // A consistent snapshot in which another operation used the now-unreserved
    // shop stock. The actor can still pay; the second reservation must fail.
    let mut economy = world.economy().clone();
    economy
        .consume(shop, ResourceId(2), q(3_000), Tick::new(2))
        .unwrap();
    let mut encoded = serde_json::to_value(&world).unwrap();
    encoded["economy"] = serde_json::to_value(economy).unwrap();
    encoded["institutions"]["organizations"]["2"]["resources"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row[0] != serde_json::json!(2));
    let mut world: World = serde_json::from_value(encoded).unwrap();
    let before = world.clone();
    assert!(world.resume_action(PersonId(1)).is_err());
    assert_eq!(world, before);
    assert_eq!(
        world
            .economy()
            .try_balance(wallet, ResourceId(1))
            .unwrap()
            .reserved,
        Quantity::ZERO
    );
}
