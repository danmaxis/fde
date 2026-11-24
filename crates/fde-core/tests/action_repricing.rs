//! Stage 2 slice 8a: an audited repricing of one action template. Only the
//! cost and payout amounts change; the change is a rules revision, so actions
//! agreed earlier keep settling at the price they were agreed under.
use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, StockLocation},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig, DecisionConfig,
        DecisionWeights, Individual, Need, NeedRelief, NeedValue, PaymentFlow,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, CurrentPosition, Provision, RelocationObservation, World,
        WorldError,
    },
};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const ADA: PersonId = PersonId(1);
const ORG: OrganizationId = OrganizationId(3);
const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const BUY: u64 = 2;
const WORK: u64 = 3;

fn q(units: i64) -> Quantity {
    Quantity::from_scaled(units * 1_000).unwrap()
}

fn template(action_id: u64, kind: ActionKind, need: Need) -> ActionTemplate {
    ActionTemplate {
        action_id,
        kind,
        relief: NeedRelief::one(need, 5),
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

struct Fixture {
    world: World,
    wallet: AccountId,
    shop: AccountId,
}

/// Ada buys food from, and works for, one cooperative account at her site.
fn fixture(work_duration: u32) -> Fixture {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FOOD, "food")] {
        let mut resource = ResourceDefinition::stock(id, name, name, name);
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let site = Some(StockLocation(1));
    let wallet = economy
        .create_account(AccountOwner::Person(ADA), site)
        .unwrap();
    let shop = economy
        .create_account(AccountOwner::Organization(ORG), site)
        .unwrap();
    for (account, resource, units) in [
        (wallet, CREDITS, 300),
        (shop, CREDITS, 1_000),
        (shop, FOOD, 100),
    ] {
        economy
            .initialize(account, resource, q(units), "initial")
            .unwrap();
    }
    let mut ada = Individual::new(ADA, "Ada");
    ada.needs.insert(Need::Satiety, NeedValue::new(20).unwrap());
    let mut buy = template(BUY, ActionKind::PurchaseFood, Need::Satiety);
    buy.costs.push(ActionCost {
        resource: CREDITS,
        amount: q(1),
    });
    let mut work = template(WORK, ActionKind::Work, Need::Wellbeing);
    work.duration = work_duration;
    work.payouts.push(PaymentFlow {
        payer: ORG,
        resource: CREDITS,
        amount: q(12),
    });
    let mut world = World::new(
        Tick::ZERO,
        BTreeMap::from([(ADA, ada)]),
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
            templates: vec![buy, work],
        },
        DecisionConfig {
            version: 1,
            weights: DecisionWeights::default(),
        },
    )
    .unwrap()
    .with_initial_positions(vec![RelocationObservation {
        input_id: "spawn:1".into(),
        subject: ADA,
        observed_at: Tick::ZERO,
        position: CurrentPosition::KnownAt(LocationId(1)),
        source: "test".into(),
        proof: "test:spawn".into(),
    }])
    .unwrap();
    world
        .bind_actor(ActorBinding {
            person: ADA,
            account: wallet,
            capabilities: vec![],
            skills: BTreeMap::new(),
            location: None,
        })
        .unwrap();
    for binding in [
        ActionBinding {
            actor: ADA,
            action_id: BUY,
            cost_destinations: vec![Some(shop)],
            provisions: vec![Provision {
                from: shop,
                resource: FOOD,
                amount: q(1),
            }],
            payout_accounts: vec![],
        },
        ActionBinding {
            actor: ADA,
            action_id: WORK,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: vec![shop],
        },
    ] {
        world.bind_action(binding).unwrap();
    }
    Fixture {
        world,
        wallet,
        shop,
    }
}

fn credits(world: &World, account: AccountId) -> Quantity {
    world.economy().account(account).unwrap().balances[&CREDITS].available
}

fn total(world: &World, resource: ResourceId) -> i64 {
    world
        .economy()
        .accounts
        .values()
        .filter_map(|account| account.balances.get(&resource))
        .flat_map(|b| [b.available, b.reserved, b.in_transit, b.inaccessible])
        .map(|quantity| quantity.scaled())
        .sum()
}

fn revision(world: &World) -> u64 {
    world.rules_history().last().unwrap().revision
}

#[test]
fn a_reprice_changes_what_the_next_purchase_pays() {
    let Fixture {
        mut world,
        wallet,
        shop,
    } = fixture(1);
    world.start_action(ADA, BUY).unwrap();
    assert_eq!(
        (credits(&world, wallet), credits(&world, shop)),
        (q(299), q(1_001))
    );
    let before = revision(&world);
    assert_eq!(world.reprice_action(BUY, &[q(3)], &[]), Ok(true));
    assert_eq!(revision(&world), before + 1, "one audited rules revision");
    let snapshot = world.rules_history().last().unwrap();
    let priced = |world: &World, at: usize| {
        let template = &world.rules_history()[at].actions.templates[0];
        (template.action_id, template.costs[0].amount)
    };
    let last = world.rules_history().len() - 1;
    assert_eq!(priced(&world, last), (BUY, q(3)));
    assert_eq!(
        priced(&world, last - 1),
        (BUY, q(1)),
        "history keeps the old price"
    );
    assert_eq!(
        snapshot.bindings,
        world.rules_history()[last - 1].bindings,
        "bindings are untouched"
    );
    world.set_tick(Tick::new(1)).unwrap();
    world.start_action(ADA, BUY).unwrap();
    assert_eq!(
        (credits(&world, wallet), credits(&world, shop)),
        (q(296), q(1_004))
    );
    assert_eq!(total(&world, CREDITS), q(1_300).scaled());
    assert_eq!(
        total(&world, FOOD),
        q(98).scaled(),
        "one unit eaten per purchase"
    );
    world.validate().unwrap();
    let restored: World = serde_json::from_str(&serde_json::to_string(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
}

#[test]
fn a_pending_action_settles_at_its_agreed_price() {
    let Fixture {
        mut world, wallet, ..
    } = fixture(3);
    world.start_action(ADA, WORK).unwrap();
    assert_eq!(world.reprice_action(WORK, &[], &[q(20)]), Ok(true));
    world.validate().unwrap();
    for tick in 1..=2 {
        world.set_tick(Tick::new(tick)).unwrap();
        world.progress_action(ADA).unwrap();
    }
    assert_eq!(world.receipts().len(), 1);
    assert_eq!(credits(&world, wallet), q(312), "paid the agreed 12");
    world.set_tick(Tick::new(3)).unwrap();
    world.start_action(ADA, WORK).unwrap();
    for tick in 4..=5 {
        world.set_tick(Tick::new(tick)).unwrap();
        world.progress_action(ADA).unwrap();
    }
    assert_eq!(credits(&world, wallet), q(332), "then the new 20");
    world.validate().unwrap();
    let restored: World = serde_json::from_str(&serde_json::to_string(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
}

#[test]
fn invalid_reprices_change_nothing() {
    let Fixture { mut world, .. } = fixture(1);
    world.start_action(ADA, BUY).unwrap();
    let before = world.clone();
    let zero = Quantity::ZERO;
    for (action, costs, payouts) in [
        (99, vec![q(2)], vec![]),
        (BUY, vec![], vec![]),
        (BUY, vec![q(2), q(2)], vec![]),
        (BUY, vec![q(2)], vec![q(2)]),
        (BUY, vec![zero], vec![]),
        (WORK, vec![], vec![zero]),
        (WORK, vec![q(2)], vec![q(2)]),
    ] {
        assert_eq!(
            world.reprice_action(action, &costs, &payouts),
            Err(WorldError::InvalidBinding),
            "{action} {costs:?} {payouts:?}"
        );
        assert_eq!(world, before);
    }
}

#[test]
fn an_equal_reprice_is_a_no_op() {
    let Fixture { mut world, .. } = fixture(1);
    let before = world.clone();
    assert_eq!(world.reprice_action(BUY, &[q(1)], &[]), Ok(false));
    assert_eq!(world.reprice_action(WORK, &[], &[q(12)]), Ok(false));
    assert_eq!(world, before);
}
