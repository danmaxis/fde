//! P04 boundary characterization, not evidence of a World resource-loss interrupt API.
//! Logistics Lose sinks dispatched cargo, never an active action's reserved stock.
use std::collections::BTreeMap;

use fde_core::{
    economy::{
        AccountId, AccountOwner, Economy, EconomyError, LedgerMovement, RouteSummary,
        ShipmentStatus, StockLocation, TariffSettlement,
    },
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig, DecisionConfig, Individual,
        Need, NeedRelief,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, CurrentPosition, LogisticsCommand, LogisticsInput,
        RelocationObservation, RouteAvailability, RouteEvidence, World, WorldError,
    },
};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const PHYSICAL: PersonId = PersonId(1);
const ABSTRACT: PersonId = PersonId(2);
const ORG: OrganizationId = OrganizationId(1);
const FOOD: ResourceId = ResourceId(1);
const MONEY: ResourceId = ResourceId(2);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

struct Fixture {
    world: World,
    physical: AccountId,
    abstract_wallet: AccountId,
    destination: AccountId,
    toll: AccountId,
}

fn fixture() -> Fixture {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(FOOD, "food"), (MONEY, "money")] {
        let mut definition = ResourceDefinition::stock(id, name, name, "unit");
        definition.transferable = true;
        catalogue.insert(definition).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let mut wallets = Vec::new();
    for person in [PHYSICAL, ABSTRACT] {
        let wallet = economy
            .create_account(AccountOwner::Person(person), Some(StockLocation(1)))
            .unwrap();
        economy
            .initialize(wallet, FOOD, q(4), "initial food")
            .unwrap();
        economy
            .initialize(wallet, MONEY, q(5), "initial money")
            .unwrap();
        wallets.push(wallet);
    }
    let destination = economy
        .create_account(AccountOwner::Organization(ORG), Some(StockLocation(2)))
        .unwrap();
    let toll = economy
        .create_account(AccountOwner::Organization(ORG), Some(StockLocation(1)))
        .unwrap();
    let template = |action_id, requires_freedom| ActionTemplate {
        action_id,
        kind: if requires_freedom {
            ActionKind::Eat
        } else {
            ActionKind::Rest
        },
        relief: NeedRelief::one(
            if requires_freedom {
                Need::Satiety
            } else {
                Need::Wellbeing
            },
            5,
        ),
        costs: vec![ActionCost {
            resource: FOOD,
            amount: q(2),
        }],
        payouts: vec![],
        duration: 3,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom,
        required_capabilities: vec![],
        required_skill: None,
        belief_subject: None,
    };
    let mut world = World::new(
        Tick::ZERO,
        [PHYSICAL, ABSTRACT]
            .map(|id| (id, Individual::new(id, "Independent")))
            .into(),
        economy,
        Institutions::new([Organization::new(
            ORG,
            "Depot",
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap()])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![template(10, true), template(20, false)],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    for (person, wallet, action_id) in [(PHYSICAL, wallets[0], 10), (ABSTRACT, wallets[1], 20)] {
        world
            .bind_actor(ActorBinding {
                person,
                account: wallet,
                capabilities: vec![],
                skills: BTreeMap::new(),
                location: Some(LocationId(1)),
            })
            .unwrap();
        world
            .bind_action(ActionBinding {
                actor: person,
                action_id,
                cost_destinations: vec![None],
                provisions: vec![],
                payout_accounts: vec![],
            })
            .unwrap();
        world
            .apply_relocation(RelocationObservation {
                input_id: format!("spawn-{}", person.0),
                subject: person,
                observed_at: Tick::ZERO,
                position: CurrentPosition::KnownAt(LocationId(1)),
                source: "host".into(),
                proof: "initial position".into(),
            })
            .unwrap();
    }
    Fixture {
        world,
        physical: wallets[0],
        abstract_wallet: wallets[1],
        destination,
        toll,
    }
}

fn input(id: &str, tick: u64, command: LogisticsCommand) -> LogisticsInput {
    LogisticsInput {
        input_id: id.into(),
        observed_at: Tick::new(tick),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

fn dispatch(f: &Fixture, quantity: i64) -> LogisticsInput {
    input(
        "dispatch",
        0,
        LogisticsCommand::Dispatch {
            by: AccountOwner::Person(PHYSICAL),
            from: f.physical,
            to: f.destination,
            resource: FOOD,
            quantity: q(quantity),
            evidence: RouteEvidence {
                route: RouteSummary {
                    locations: vec![StockLocation(1), StockLocation(2)],
                    duration: 3,
                    capacity: q(10),
                    risk: 0,
                    maximum_accepted_risk: 10,
                },
                claims: vec![],
                availability: RouteAvailability::Open,
                expires_at: Tick::new(10),
            },
            tariff: TariffSettlement {
                payer: f.physical,
                recipient: f.toll,
                resource: MONEY,
                amount: q(1),
            },
        },
    )
}

fn buckets(world: &World, account: AccountId, resource: ResourceId) -> [i64; 4] {
    let b = world.economy().try_balance(account, resource).unwrap();
    [
        b.available.scaled(),
        b.reserved.scaled(),
        b.in_transit.scaled(),
        b.inaccessible.scaled(),
    ]
}

fn conserved(world: &World, expected_food: [i64; 4], sunk: i64) {
    let totals = |resource| {
        world
            .economy()
            .accounts
            .keys()
            .fold([0; 4], |mut sum, account| {
                for (total, n) in sum.iter_mut().zip(buckets(world, *account, resource)) {
                    *total += n;
                }
                sum
            })
    };
    assert_eq!(totals(FOOD), expected_food);
    assert_eq!(expected_food.into_iter().sum::<i64>() + sunk, 8);
    let actual_sinks: i64 = world
        .economy()
        .ledger
        .iter()
        .filter(|e| e.resource == FOOD && e.movement == LedgerMovement::Sink)
        .map(|e| e.quantity.scaled())
        .sum();
    assert_eq!(actual_sinks, sunk);
    assert_eq!(totals(MONEY), [10, 0, 0, 0]);
    world.validate().unwrap();
    let restored: World = serde_json::from_str(&serde_json::to_string(world).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(&restored, world);
}

#[test]
fn held_physical_input_is_not_dispatchable_but_available_stock_is() {
    let mut f = fixture();
    let too_much = dispatch(&f, 3);
    let mut unreserved_control = f.world.clone();
    unreserved_control
        .apply_logistics(too_much.clone())
        .unwrap();
    assert_eq!(buckets(&unreserved_control, f.physical, FOOD), [1, 0, 3, 0]);
    conserved(&unreserved_control, [5, 0, 3, 0], 0);

    assert!(!f.world.start_action(PHYSICAL, 10).unwrap().completed);
    assert!(
        f.world.people()[&PHYSICAL]
            .activity
            .as_ref()
            .unwrap()
            .physical
    );
    assert_eq!(buckets(&f.world, f.physical, FOOD), [2, 2, 0, 0]);
    conserved(&f.world, [6, 2, 0, 0], 0);
    let held = f.world.clone();
    assert_eq!(
        f.world.apply_logistics(too_much),
        Err(WorldError::Economy(EconomyError::InsufficientAvailable))
    );
    assert_eq!(
        f.world, held,
        "including staged tariff, IDs, ledger, action, shipment and receipts"
    );

    let available_only = dispatch(&f, 2);
    f.world.apply_logistics(available_only).unwrap();
    assert_eq!(buckets(&f.world, f.physical, FOOD), [0, 2, 2, 0]);
    assert_eq!(buckets(&f.world, f.toll, MONEY), [1, 0, 0, 0]);
    assert_eq!(f.world.people()[&PHYSICAL], held.people()[&PHYSICAL]);
    assert_eq!(f.world.economy().reservations, held.economy().reservations);
    conserved(&f.world, [4, 2, 2, 0], 0);
}

#[test]
fn same_account_cargo_loss_preserves_physical_and_abstract_holds_until_real_consumption() {
    let mut f = fixture();
    let physical = f.world.start_action(PHYSICAL, 10).unwrap();
    let abstract_action = f.world.start_action(ABSTRACT, 20).unwrap();
    assert!(!physical.completed && !abstract_action.completed);
    assert!(
        f.world.people()[&PHYSICAL]
            .activity
            .as_ref()
            .unwrap()
            .physical
    );
    assert!(
        !f.world.people()[&ABSTRACT]
            .activity
            .as_ref()
            .unwrap()
            .physical
    );
    conserved(&f.world, [4, 4, 0, 0], 0);
    let cargo = dispatch(&f, 2);
    let shipment = f.world.apply_logistics(cargo).unwrap().shipment;
    conserved(&f.world, [2, 4, 2, 0], 0);
    f.world.set_tick(Tick::new(1)).unwrap();
    let before_loss = f.world.clone();
    let loss = input(
        "loss",
        1,
        LogisticsCommand::Lose {
            shipment,
            cause: "bandits".into(),
        },
    );
    let receipt = f.world.apply_logistics(loss.clone()).unwrap();
    assert_eq!(
        f.world.economy().shipments[&shipment].status,
        ShipmentStatus::Lost
    );
    assert_eq!(f.world.people(), before_loss.people());
    assert_eq!(
        f.world.economy().reservations,
        before_loss.economy().reservations
    );
    assert_eq!(buckets(&f.world, f.physical, FOOD), [0, 2, 0, 0]);
    assert_eq!(buckets(&f.world, f.abstract_wallet, FOOD), [2, 2, 0, 0]);
    let sink = f.world.economy().ledger.last().unwrap();
    assert_eq!(receipt.ledger_ids, vec![sink.id]);
    assert_eq!(
        (
            sink.movement,
            sink.from,
            sink.to,
            sink.resource,
            sink.quantity,
            sink.operation.as_str(),
            sink.cause.as_str()
        ),
        (
            LedgerMovement::Sink,
            Some(f.physical),
            None,
            FOOD,
            q(2),
            "loss",
            "bandits"
        )
    );
    assert!(f.world.receipts().is_empty());
    conserved(&f.world, [2, 4, 0, 0], 2);
    let lost = f.world.clone();
    assert_eq!(f.world.apply_logistics(loss), Ok(receipt));
    assert_eq!(f.world, lost, "same input loss replay is a no-op");
    assert_eq!(
        f.world.apply_logistics(input(
            "second-loss",
            1,
            LogisticsCommand::Lose {
                shipment,
                cause: "bandits".into()
            }
        )),
        Err(WorldError::Economy(EconomyError::InvalidState))
    );
    assert_eq!(f.world, lost);

    f.world.set_tick(Tick::new(2)).unwrap();
    for (person, started) in [(PHYSICAL, physical), (ABSTRACT, abstract_action)] {
        let completed = f.world.progress_action(person).unwrap();
        assert!(completed.completed);
        assert_eq!(completed.intent_id, started.intent_id);
    }
    assert!(f.world.economy().reservations.is_empty());
    assert_eq!(buckets(&f.world, f.physical, FOOD), [0, 0, 0, 0]);
    assert_eq!(buckets(&f.world, f.abstract_wallet, FOOD), [2, 0, 0, 0]);
    assert_eq!(f.world.receipts().len(), 2);
    for receipt in f.world.receipts() {
        assert_eq!(receipt.ledger_ids.len(), 1);
        let sink = f
            .world
            .economy()
            .ledger
            .iter()
            .find(|e| e.id == receipt.ledger_ids[0])
            .unwrap();
        assert_eq!(
            (
                sink.movement,
                sink.from,
                sink.to,
                sink.resource,
                sink.quantity,
                sink.operation.as_str()
            ),
            (
                LedgerMovement::Sink,
                Some(receipt.account),
                None,
                FOOD,
                q(2),
                "consume"
            )
        );
        assert!(f.world.people()[&receipt.intent.actor].activity.is_none());
        assert!(
            f.world.people()[&receipt.intent.actor]
                .suspended_activity
                .is_none()
        );
    }
    conserved(&f.world, [2, 0, 0, 0], 6);
    let completed = f.world.clone();
    assert_eq!(
        f.world.progress_action(PHYSICAL),
        Err(WorldError::MissingPendingAction)
    );
    assert_eq!(f.world, completed);
}
