use std::collections::BTreeMap;

use fde_core::{
    assets::{AssetDescription, AssetId, AssetRegistry},
    economy::{
        AccountId, AccountOwner, CapacityClaim, Economy, LedgerId, LedgerMovement, RouteSummary,
        ShipmentId, ShipmentStatus, StockLocation, TariffSettlement,
    },
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig},
    resources::{Catalogue, ResourceDefinition},
    world::{
        LogisticsCommand, LogisticsInput, LogisticsReceipt, RouteAvailability, RouteEvidence,
        World, WorldError,
    },
};
use fde_types::{LocationId, OrganizationId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const A: OrganizationId = OrganizationId(1);
const B: OrganizationId = OrganizationId(2);
const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const TOLL_ACCOUNT: AccountId = AccountId(3);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn owner(org: OrganizationId) -> AccountOwner {
    AccountOwner::Organization(org)
}

fn route() -> RouteSummary {
    RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 3,
        capacity: q(10),
        risk: 0,
        maximum_accepted_risk: 10,
    }
}

fn evidence(availability: RouteAvailability, expires: u64) -> RouteEvidence {
    RouteEvidence {
        route: route(),
        claims: vec![],
        availability,
        expires_at: Tick::new(expires),
    }
}

fn toll(payer: AccountId, recipient: AccountId) -> TariffSettlement {
    TariffSettlement {
        payer,
        recipient,
        resource: CREDITS,
        amount: q(2),
    }
}

fn cmd(
    by: AccountOwner,
    from: AccountId,
    to: AccountId,
    tariff: TariffSettlement,
    evidence: RouteEvidence,
) -> LogisticsCommand {
    LogisticsCommand::Dispatch {
        by,
        from,
        to,
        resource: FOOD,
        quantity: q(3),
        evidence,
        tariff,
    }
}

fn input(id: &str, at: u64, command: LogisticsCommand) -> LogisticsInput {
    LogisticsInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

fn good(a: AccountId, b: AccountId) -> LogisticsInput {
    let open = evidence(RouteAvailability::Open, 100);
    input("d1", 0, cmd(owner(A), a, b, toll(a, TOLL_ACCOUNT), open))
}

/// Optional inherited cargo was dispatched before World construction.
fn build(bootstrap: bool) -> (World, AccountId, AccountId) {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FOOD, "food")] {
        let mut resource = ResourceDefinition::stock(id, name, "goods", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let a = economy
        .create_account(owner(A), Some(StockLocation(1)))
        .unwrap();
    let b = economy
        .create_account(owner(B), Some(StockLocation(2)))
        .unwrap();
    // Tariffs settle locally at origin; cargo alone crosses locations.
    assert_eq!(
        economy
            .create_account(owner(B), Some(StockLocation(1)))
            .unwrap(),
        TOLL_ACCOUNT
    );
    for (account, resource, amount) in [(a, CREDITS, 20), (a, FOOD, 4), (b, CREDITS, 5)] {
        economy
            .initialize(account, resource, q(amount), "seed")
            .unwrap();
    }
    if bootstrap {
        let free = TariffSettlement {
            amount: Quantity::ZERO,
            ..toll(a, TOLL_ACCOUNT)
        };
        economy
            .dispatch(a, b, FOOD, q(1), route(), free, Tick::ZERO)
            .unwrap();
    }
    let organizations = [A, B].map(|id| {
        let policy = GovernancePolicy::Decentralized { local_limit: 1 };
        Organization::new(id, format!("Organization {}", id.0), policy).unwrap()
    });
    let mut assets = AssetRegistry::new();
    assets
        .declare_asset(
            AssetId::new("depot").unwrap(),
            A,
            Some(LocationId(1)),
            AssetDescription {
                type_name: "depot".into(),
                metadata: json!({"name": "Depot"}),
            },
            Tick::ZERO,
            "founded",
            0,
        )
        .unwrap();
    let world = World::new_with_assets(
        Tick::ZERO,
        BTreeMap::new(),
        economy,
        Institutions::new(organizations).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        assets,
    )
    .unwrap();
    (world, a, b)
}

fn total(world: &World, resource: ResourceId) -> i64 {
    world
        .economy()
        .accounts
        .values()
        .filter_map(|account| account.balances.get(&resource))
        .map(|b| {
            b.available.scaled()
                + b.reserved.scaled()
                + b.in_transit.scaled()
                + b.inaccessible.scaled()
        })
        .sum()
}

fn held(world: &World, org: OrganizationId, resource: ResourceId) -> Quantity {
    world.institutions().organizations[&org]
        .resources
        .iter()
        .find(|(id, _)| *id == resource)
        .map_or(Quantity::ZERO, |(_, amount)| *amount)
}

fn balance(world: &World, account: AccountId, resource: ResourceId) -> fde_core::economy::Balance {
    world.economy().try_balance(account, resource).unwrap()
}

fn receipts(snapshot: &mut Value) -> &mut Vec<Value> {
    snapshot["logistics"]["receipts"]
        .as_array_mut()
        .expect("logistics receipts array")
}

#[test]
fn dispatch_delay_arrival_conserve_balances_summaries_and_link_receipts() {
    let (mut w, a, b) = build(false);
    let (ledger, events) = (w.economy().ledger.len(), w.economy().shipment_events.len());
    let r1 = w.apply_logistics(good(a, b)).unwrap();
    assert_eq!((r1.sequence, r1.tick), (1, w.tick()));
    let tail: Vec<_> = w.economy().ledger[ledger..].iter().map(|e| e.id).collect();
    assert_eq!(r1.ledger_ids, tail);
    assert_eq!(
        r1.ledger_ids.len(),
        2,
        "tariff transfer + dispatch movement"
    );
    let tail: Vec<_> = w.economy().shipment_events[events..]
        .iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(r1.shipment_events, tail);
    let history = w.economy().ownership_history.values().flatten();
    assert_eq!(
        r1.ownership_sequence,
        history.map(|e| e.sequence).max().unwrap()
    );
    assert_eq!(
        r1.parties,
        vec![(a, owner(A)), (b, owner(B)), (TOLL_ACCOUNT, owner(B))]
    );
    assert_eq!(w.logistics_receipts(), std::slice::from_ref(&r1));
    let ship = r1.shipment;
    assert_eq!(balance(&w, a, FOOD).available, q(1));
    assert_eq!(balance(&w, a, FOOD).in_transit, q(3));
    assert_eq!(balance(&w, b, FOOD).available, Quantity::ZERO);
    assert_eq!(balance(&w, a, CREDITS).available, q(18));
    assert_eq!(balance(&w, b, CREDITS).available, q(5));
    assert_eq!(balance(&w, TOLL_ACCOUNT, CREDITS).available, q(2));
    assert_eq!(held(&w, A, FOOD), q(4));
    assert_eq!(held(&w, B, FOOD), Quantity::ZERO);
    assert_eq!((held(&w, A, CREDITS), held(&w, B, CREDITS)), (q(18), q(7)));
    assert_eq!((total(&w, FOOD), total(&w, CREDITS)), (4, 25));

    w.set_tick(Tick::new(1)).unwrap();
    let delay = LogisticsCommand::Delay {
        shipment: ship,
        new_arrival: Tick::new(5),
        cause: "washout".into(),
    };
    let r2 = w.apply_logistics(input("x1", 1, delay)).unwrap();
    assert_eq!((r2.sequence, r2.tick, r2.shipment), (2, Tick::new(1), ship));
    assert!(r2.ledger_ids.is_empty());
    assert_eq!(r2.shipment_events.len(), 1);
    assert_eq!(w.economy().shipments[&ship].arrival_at, Tick::new(5));
    assert_eq!((total(&w, FOOD), total(&w, CREDITS)), (4, 25));
    w.set_tick(Tick::new(3)).unwrap();
    assert!(w.due_shipments().is_empty(), "delayed past the old arrival");
    w.set_tick(Tick::new(5)).unwrap();
    assert_eq!(w.due_shipments(), vec![ship]);

    let arrive = LogisticsCommand::Arrive { shipment: ship };
    let r3 = w.apply_logistics(input("a1", 5, arrive)).unwrap();
    assert_eq!((r3.sequence, r3.tick), (3, Tick::new(5)));
    assert_eq!((r3.ledger_ids.len(), r3.shipment_events.len()), (1, 1));
    assert_eq!(
        w.economy().shipments[&ship].status,
        ShipmentStatus::Delivered
    );
    assert_eq!(balance(&w, b, FOOD).available, q(3));
    assert_eq!(balance(&w, a, FOOD).in_transit, Quantity::ZERO);
    assert_eq!((held(&w, A, FOOD), held(&w, B, FOOD)), (q(1), q(3)));
    assert_eq!((total(&w, FOOD), total(&w, CREDITS)), (4, 25));
    assert!(w.due_shipments().is_empty());
    assert_eq!(w.logistics_receipts(), [r1, r2, r3]);
    w.validate().unwrap();
}

#[test]
fn early_arrival_rolls_back_and_due_query_is_deterministic_and_read_only() {
    let (mut w, a, b) = build(true);
    let boot = *w.economy().shipments.keys().next().unwrap();
    let fresh = w.apply_logistics(good(a, b)).unwrap().shipment;
    w.set_tick(Tick::new(2)).unwrap();
    let before = w.clone();
    assert!(
        w.apply_logistics(input("a1", 2, LogisticsCommand::Arrive { shipment: fresh }))
            .is_err()
    );
    assert_eq!(w, before, "early arrival must change nothing");
    assert!(w.due_shipments().is_empty());
    w.set_tick(Tick::new(3)).unwrap();
    let snapshot = w.clone();
    let due = w.due_shipments();
    assert_eq!(due, vec![boot, fresh], "ascending shipment id order");
    assert_eq!(due, w.due_shipments());
    assert_eq!(w, snapshot, "the query is read-only");
}

#[test]
fn replay_after_later_tick_returns_original_receipt_and_changed_input_conflicts() {
    let (mut w, a, b) = build(false);
    let original = good(a, b);
    let receipt = w.apply_logistics(original.clone()).unwrap();
    w.set_tick(Tick::new(2)).unwrap();
    let after = w.clone();
    assert_eq!(w.apply_logistics(original.clone()), Ok(receipt.clone()));
    assert_eq!(
        (receipt.tick, w.logistics_receipts().len()),
        (Tick::ZERO, 1)
    );
    assert_eq!(w, after, "a replay must not dispatch twice");
    let mut by_quantity = original.clone();
    if let LogisticsCommand::Dispatch { quantity, .. } = &mut by_quantity.command {
        *quantity = q(1);
    }
    let mut by_proof = original;
    by_proof.proof = "forged".into();
    for changed in [by_quantity, by_proof] {
        assert_eq!(
            w.apply_logistics(changed),
            Err(WorldError::ConflictingInput)
        );
        assert_eq!(w, after);
    }
}

#[test]
fn blocked_expired_and_unauthorized_inputs_reject_without_charging_tariff() {
    let (mut w, a, b) = build(false);
    w.set_tick(Tick::new(5)).unwrap();
    let open = || evidence(RouteAvailability::Open, 100);
    let mut cases = vec![
        (
            "expired",
            cmd(
                owner(A),
                a,
                b,
                toll(a, TOLL_ACCOUNT),
                evidence(RouteAvailability::Open, 4),
            ),
        ),
        ("source", cmd(owner(B), a, b, toll(b, a), open())),
        ("tariff payer", cmd(owner(A), a, b, toll(b, a), open())),
    ];
    for status in [
        RouteAvailability::Blocked,
        RouteAvailability::Unknown,
        RouteAvailability::Unsupported,
        RouteAvailability::TemporarilyUnavailable,
        RouteAvailability::Stale,
    ] {
        cases.push((
            "route",
            cmd(owner(A), a, b, toll(a, TOLL_ACCOUNT), evidence(status, 100)),
        ));
    }
    let before = w.clone();
    for (n, (name, command)) in cases.into_iter().enumerate() {
        assert!(
            w.apply_logistics(input(&format!("r{n}"), 5, command))
                .is_err(),
            "{name} was accepted"
        );
        assert_eq!(w, before, "{name} changed the world");
    }
    assert!(w.logistics_receipts().is_empty());
    assert_eq!(balance(&w, a, CREDITS).available, q(20));
    assert_eq!(balance(&w, b, CREDITS).available, q(5));
    let ok = w
        .apply_logistics(input(
            "ok",
            5,
            cmd(owner(A), a, b, toll(a, TOLL_ACCOUNT), open()),
        ))
        .unwrap();
    assert_eq!((ok.sequence, ok.tick), (1, Tick::new(5)));
}

#[test]
fn json_roundtrip_keeps_receipts_and_forged_receipts_are_rejected() {
    let (mut w, a, b) = build(false);
    let ship = w.apply_logistics(good(a, b)).unwrap().shipment;
    w.set_tick(Tick::new(1)).unwrap();
    w.apply_logistics(input(
        "x1",
        1,
        LogisticsCommand::Delay {
            shipment: ship,
            new_arrival: Tick::new(5),
            cause: "washout".into(),
        },
    ))
    .unwrap();
    let snapshot = serde_json::to_value(&w).unwrap();
    let restored: World = serde_json::from_value(snapshot.clone()).unwrap();
    assert_eq!(restored, w);
    assert_eq!(restored.logistics_receipts().len(), 2);
    type Tamper = fn(&mut Value);
    let forgeries: [(&str, Tamper); 4] = [
        ("deleted receipt", |s| {
            receipts(s).remove(0);
        }),
        ("input quantity", |s| {
            receipts(s)[0]["input"]["command"]["quantity"] = serde_json::to_value(q(9)).unwrap();
        }),
        ("unknown ledger id", |s| {
            receipts(s)[0]["ledger_ids"] = serde_json::to_value(vec![LedgerId(9999)]).unwrap();
        }),
        ("wrong existing ledger id", |s| {
            receipts(s)[0]["ledger_ids"] = serde_json::to_value(vec![LedgerId(1)]).unwrap();
        }),
    ];
    for (name, tamper) in forgeries {
        let mut forged = snapshot.clone();
        tamper(&mut forged);
        assert_ne!(forged, snapshot, "{name} did not alter the snapshot");
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "{name} was accepted"
        );
    }
}

#[test]
fn bootstrap_shipment_without_dispatch_receipt_can_arrive() {
    let (mut w, _, b) = build(true);
    let boot = *w.economy().shipments.keys().next().unwrap();
    w.validate().unwrap();
    assert!(w.logistics_receipts().is_empty());
    w.set_tick(Tick::new(3)).unwrap();
    assert_eq!(w.due_shipments(), vec![boot]);
    let ledger = w.economy().ledger.len();
    let r = w
        .apply_logistics(input(
            "boot",
            3,
            LogisticsCommand::Arrive { shipment: boot },
        ))
        .unwrap();
    assert_eq!((r.sequence, r.shipment, r.tick), (1, boot, Tick::new(3)));
    assert_eq!(r.ledger_ids.len(), w.economy().ledger.len() - ledger);
    assert_eq!(
        w.economy().shipments[&boot].status,
        ShipmentStatus::Delivered
    );
    assert_eq!(balance(&w, b, FOOD).available, q(1));
    assert_eq!(held(&w, B, FOOD), q(1));
    assert_eq!(total(&w, FOOD), 4);
    assert!(w.due_shipments().is_empty());
    let restored: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(restored, w);
}

#[test]
fn schema_four_requires_logistics_and_schema_three_migrates_with_assets_intact() {
    let (world, _, _) = build(true);
    // Keep the historical schema-4 presence requirement explicit after upgrades.
    let mut snapshot = serde_json::to_value(&world).unwrap();
    snapshot["schema_version"] = json!(4);
    snapshot.as_object_mut().unwrap().remove("contract_journal");
    assert_eq!(snapshot["schema_version"], 4);
    serde_json::from_value::<World>(snapshot.clone()).unwrap();
    assert!(!world.assets().assets().is_empty());
    let mut missing = snapshot.clone();
    missing.as_object_mut().unwrap().remove("logistics");
    assert!(serde_json::from_value::<World>(missing).is_err());
    let mut legacy = snapshot.clone();
    legacy["schema_version"] = json!(3);
    legacy.as_object_mut().unwrap().remove("logistics");
    let upgraded: World = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(upgraded, world);
    assert_eq!(upgraded.assets(), world.assets());
    assert!(!upgraded.assets().assets().is_empty());
    assert!(upgraded.logistics_receipts().is_empty());
    assert_eq!(
        serde_json::to_value(&upgraded).unwrap()["schema_version"],
        World::SCHEMA_VERSION
    );
    let mut erased = legacy;
    erased["assets"] = serde_json::to_value(AssetRegistry::new()).unwrap();
    assert!(
        serde_json::from_value::<World>(erased).is_err(),
        "migration must not drop asset state"
    );
}

fn merge_world() -> (World, AccountId, AccountId) {
    let (base, a, b) = build(false);
    let mut people = BTreeMap::new();
    let orgs = [(A, fde_types::PersonId(1)), (B, fde_types::PersonId(2))].map(|(id, person)| {
        let policy = GovernancePolicy::Decentralized { local_limit: 10 };
        let mut org = Organization::new(id, format!("Organization {}", id.0), policy).unwrap();
        org.set_lifecycle_mode(fde_core::institutions::LifecycleMode::Dynamic);
        org.capacities = vec![("operating".into(), 1)];
        org.add_member(person, Tick::ZERO).unwrap();
        let mut member = fde_core::people::Individual::new(person, "Member");
        member.relations.membership = Some(id);
        people.insert(person, member);
        org
    });
    let world = World::new_with_assets(
        Tick::ZERO,
        people,
        base.economy().clone(),
        Institutions::new(orgs).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        base.assets().clone(),
    )
    .unwrap();
    (world, a, b)
}

fn delivered_after_delay() -> World {
    let (mut w, a, b) = build(false);
    let ship = w.apply_logistics(good(a, b)).unwrap().shipment;
    w.set_tick(Tick::new(1)).unwrap();
    w.apply_logistics(input(
        "x1",
        1,
        LogisticsCommand::Delay {
            shipment: ship,
            new_arrival: Tick::new(5),
            cause: "washout".into(),
        },
    ))
    .unwrap();
    w.set_tick(Tick::new(5)).unwrap();
    w.apply_logistics(input("a1", 5, LogisticsCommand::Arrive { shipment: ship }))
        .unwrap();
    w
}

#[test]
fn duplicate_arrival_with_fresh_id_rejects_atomically_and_original_replays_later() {
    let (mut w, a, b) = build(false);
    let ship = w.apply_logistics(good(a, b)).unwrap().shipment;
    w.set_tick(Tick::new(3)).unwrap();
    let arrive = input("a1", 3, LogisticsCommand::Arrive { shipment: ship });
    let receipt = w.apply_logistics(arrive.clone()).unwrap();
    let delivered = w.clone();
    let again = input("a2", 3, LogisticsCommand::Arrive { shipment: ship });
    assert!(
        w.apply_logistics(again).is_err(),
        "a delivered shipment has no new arrival effect"
    );
    assert_eq!(
        w, delivered,
        "the rejected duplicate must not append a receipt"
    );
    w.set_tick(Tick::new(6)).unwrap();
    let later = w.clone();
    assert_eq!(w.apply_logistics(arrive), Ok(receipt));
    assert_eq!((w.logistics_receipts().len(), &w), (2, &later));
}

#[test]
fn stale_future_and_malformed_inputs_reject_without_changing_world() {
    let (mut w, a, b) = build(false);
    w.set_tick(Tick::new(2)).unwrap();
    let command = good(a, b).command;
    let mut bad: Vec<(&str, LogisticsInput)> = [("stale", 1), ("future", 3)]
        .map(|(name, at)| (name, input("t", at, command.clone())))
        .into();
    type Edit = fn(&mut LogisticsInput);
    let edits: [(&str, Edit); 6] = [
        ("empty id", |i| i.input_id.clear()),
        ("blank id", |i| i.input_id = "  ".into()),
        ("empty source", |i| i.source.clear()),
        ("empty proof", |i| i.proof.clear()),
        ("blank proof", |i| i.proof = "\t".into()),
        ("zero quantity", |i| {
            if let LogisticsCommand::Dispatch { quantity, .. } = &mut i.command {
                *quantity = Quantity::ZERO;
            }
        }),
    ];
    for (name, edit) in edits {
        let mut i = input("m", 2, command.clone());
        edit(&mut i);
        bad.push((name, i));
    }
    let before = w.clone();
    for (name, i) in bad {
        assert!(w.apply_logistics(i).is_err(), "{name} was accepted");
        assert_eq!(w, before, "{name} changed the world");
    }
    let ship = w.apply_logistics(input("ok", 2, command)).unwrap().shipment;
    let before = w.clone();
    let delay = |cause: &str, to: u64| LogisticsCommand::Delay {
        shipment: ship,
        new_arrival: Tick::new(to),
        cause: cause.into(),
    };
    for (name, command, at) in [
        ("empty cause", delay("", 9), 2),
        ("arrival before now", delay("late", 1), 2),
        ("stale delay", delay("late", 9), 1),
    ] {
        assert!(
            w.apply_logistics(input("d", at, command)).is_err(),
            "{name} was accepted"
        );
        assert_eq!(w, before, "{name} changed the world");
    }
}

#[test]
fn forged_delay_arrival_or_delivery_trust_is_rejected_even_when_score_is_coherent() {
    let w = delivered_after_delay();
    let snapshot = serde_json::to_value(&w).unwrap();
    assert_eq!(w.logistics_receipts().len(), 3);
    assert_eq!(
        serde_json::from_value::<World>(snapshot.clone()).unwrap(),
        w
    );
    type Tamper = fn(&mut Value);
    let forgeries: [(&str, Tamper); 4] = [
        ("receipt delay arrival", |s| {
            receipts(s)[1]["input"]["command"]["new_arrival"] = json!(6);
        }),
        ("shipment arrival_at", |s| {
            s["economy"]["shipments"]
                .as_object_mut()
                .unwrap()
                .values_mut()
                .next()
                .unwrap()["arrival_at"] = json!(6);
        }),
        ("coherent extra success", |s| {
            s["economy"]["delivery_trust"][0]["successful"] = json!(7);
        }),
        ("unwitnessed reverse trust", |s| {
            s["economy"]["delivery_trust"]
                .as_array_mut()
                .unwrap()
                .push(json!({
                    "provider": 2, "customer": 1,
                    "successful": 7, "failed": 0, "score": 1000,
                }));
        }),
    ];
    for (name, tamper) in forgeries {
        let mut forged = snapshot.clone();
        tamper(&mut forged);
        assert_ne!(forged, snapshot, "{name} did not alter the snapshot");
        if name.contains("trust") || name == "coherent extra success" {
            serde_json::from_value::<Economy>(forged["economy"].clone()).unwrap();
        }
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "{name} was accepted"
        );
    }
}

#[test]
fn schema_four_null_logistics_and_schema_three_missing_asset_fields_reject() {
    let (world, _, _) = build(true);
    let snapshot = serde_json::to_value(&world).unwrap();
    let mut null4 = snapshot.clone();
    null4["logistics"] = Value::Null;
    assert!(
        serde_json::from_value::<World>(null4).is_err(),
        "null is not absence"
    );
    let mut legacy = snapshot;
    legacy["schema_version"] = json!(3);
    legacy.as_object_mut().unwrap().remove("logistics");
    let mut null3 = legacy.clone();
    null3["logistics"] = Value::Null;
    assert!(
        serde_json::from_value::<World>(null3).is_err(),
        "explicit null is not legacy"
    );
    for field in ["assets", "asset_bootstrap"] {
        let mut missing = legacy.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<World>(missing).is_err(),
            "{field} was defaulted"
        );
    }
    assert!(
        serde_json::from_value::<World>(legacy).is_ok(),
        "control: schema 3 stays valid"
    );
}

#[test]
fn schema_three_import_trusts_economy_ledger_after_first_rules_snapshot() {
    let (mut w, a, b) = build(false);
    let ship = w.apply_logistics(good(a, b)).unwrap().shipment;
    let mut legacy = serde_json::to_value(&w).unwrap();
    let boundary = legacy["rules_history"][0]["ledger_boundary"]
        .as_u64()
        .unwrap();
    assert!(
        boundary < w.economy().ledger.last().unwrap().id.0,
        "dispatch ledger is newer"
    );
    legacy["schema_version"] = json!(3);
    legacy.as_object_mut().unwrap().remove("logistics");
    let mut upgraded: World = serde_json::from_value(legacy).unwrap();
    assert_eq!(
        upgraded.economy(),
        w.economy(),
        "imported boundary must not rewrite economy"
    );
    assert_eq!(upgraded.assets(), w.assets());
    assert!(
        upgraded.logistics_receipts().is_empty(),
        "legacy dispatch has no receipt"
    );
    upgraded.set_tick(Tick::new(3)).unwrap();
    assert_eq!(upgraded.due_shipments(), vec![ship]);
    let receipt = upgraded
        .apply_logistics(input(
            "legacy",
            3,
            LogisticsCommand::Arrive { shipment: ship },
        ))
        .unwrap();
    assert_eq!((receipt.sequence, receipt.shipment), (1, ship));
    assert_eq!(
        upgraded.economy().shipments[&ship].status,
        ShipmentStatus::Delivered
    );
    let restored: World = serde_json::from_value(serde_json::to_value(&upgraded).unwrap()).unwrap();
    assert_eq!(restored, upgraded);
}

#[test]
fn same_tick_merge_while_in_transit_keeps_historical_receipt_and_arrives_after_json_roundtrip() {
    let (mut w, a, b) = merge_world();
    let dispatch = w.apply_logistics(good(a, b)).unwrap();
    let ship = dispatch.shipment;
    assert_eq!(dispatch.parties[0], (a, owner(A)));
    let mut request =
        fde_core::world::LifecycleRequest::merge(A, B, fde_types::PersonId(2), w.tick());
    request.source_authorization.actor = fde_types::PersonId(1);
    w.merge_organizations(request).unwrap();
    assert!(w.institutions().organizations[&A].dissolved);
    assert_eq!(
        w.economy().accounts[&a].owner,
        owner(B),
        "account follows the successor"
    );
    assert_eq!(
        w.economy().shipments[&ship].status,
        ShipmentStatus::InTransit
    );
    assert_eq!(
        w.logistics_receipts(),
        std::slice::from_ref(&dispatch),
        "receipt keeps historical owner"
    );
    assert_eq!(w.assets().assets().values().next().unwrap().owner(), B);
    w.validate().unwrap();
    let mid: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(mid, w, "mid-flight snapshot restores after novation");
    let mut restored = mid;
    for world in [&mut w, &mut restored] {
        world.set_tick(Tick::new(3)).unwrap();
        let receipt = world
            .apply_logistics(input("a1", 3, LogisticsCommand::Arrive { shipment: ship }))
            .unwrap();
        assert_eq!((receipt.sequence, receipt.tick), (2, Tick::new(3)));
    }
    assert_eq!(restored, w, "restored and live worlds arrive identically");
    assert_eq!(
        w.logistics_receipts()[0],
        dispatch,
        "arrival must not rewrite history"
    );
    assert_eq!(
        w.economy().shipments[&ship].status,
        ShipmentStatus::Delivered
    );
    assert_eq!(balance(&w, b, FOOD).available, q(3));
    assert_eq!(
        (held(&w, A, FOOD), held(&w, B, FOOD)),
        (Quantity::ZERO, q(4))
    );
    assert_eq!((total(&w, FOOD), total(&w, CREDITS)), (4, 25));
    let again: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(again, w);
}

#[test]
fn ledger_free_delay_cannot_move_before_a_same_tick_ownership_change() {
    let (mut world, a, b) = merge_world();
    let dispatch = world.apply_logistics(good(a, b)).unwrap();
    let mut request =
        fde_core::world::LifecycleRequest::merge(A, B, fde_types::PersonId(2), world.tick());
    request.source_authorization.actor = fde_types::PersonId(1);
    world.merge_organizations(request).unwrap();
    let delay = world
        .apply_logistics(input(
            "after-merge",
            0,
            LogisticsCommand::Delay {
                shipment: dispatch.shipment,
                new_arrival: Tick::new(5),
                cause: "washout".into(),
            },
        ))
        .unwrap();
    assert!(delay.ledger_ids.is_empty());
    assert!(delay.ownership_sequence > dispatch.ownership_sequence);
    assert_eq!(delay.parties[0], (a, owner(B)));
    let mut forged = serde_json::to_value(&world).unwrap();
    receipts(&mut forged)[1]["ownership_sequence"] = json!(dispatch.ownership_sequence);
    receipts(&mut forged)[1]["parties"][0] = serde_json::to_value((a, owner(A))).unwrap();
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "a ledger-free delay must retain its actual ownership phase"
    );
}

#[test]
fn imported_rules_revision_cannot_be_rewritten_on_the_first_logistics_receipt() {
    let (mut world, a, b) = build(false);
    world
        .configure_operations(fde_core::world::OperationalConfig::default())
        .unwrap();
    let mut legacy = serde_json::to_value(&world).unwrap();
    legacy["schema_version"] = json!(3);
    legacy.as_object_mut().unwrap().remove("logistics");
    let mut imported: World = serde_json::from_value(legacy).unwrap();
    let receipt = imported.apply_logistics(good(a, b)).unwrap();
    assert_eq!(receipt.rules_revision, 2);
    let mut forged = serde_json::to_value(&imported).unwrap();
    receipts(&mut forged)[0]["rules_revision"] = json!(1);
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "the imported rules revision is the minimum for new receipts"
    );
}

#[test]
fn schemas_one_and_two_without_logistics_rebuild_a_trusted_bootstrap() {
    let (base, _, _) = build(true);
    let world = World::new(
        base.tick(),
        base.people().clone(),
        base.economy().clone(),
        base.institutions().clone(),
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    for version in [1, 2] {
        let mut legacy = serde_json::to_value(&world).unwrap();
        legacy["schema_version"] = json!(version);
        for field in ["assets", "asset_bootstrap", "logistics"] {
            legacy.as_object_mut().unwrap().remove(field);
        }
        let upgraded: World = serde_json::from_value(legacy).unwrap();
        assert_eq!(upgraded, world);
        assert!(upgraded.logistics_receipts().is_empty());
    }
}

fn pool_claims(n: i64) -> Vec<fde_core::economy::CapacityClaim> {
    vec![fde_core::economy::CapacityClaim {
        pool: fde_core::economy::CapacityPoolId(7),
        normalized_quantity: q(n),
        unit_profile: "std_load".into(),
    }]
}

/// Only bootstrap construction edits Economy directly; World exposes no pool API yet.
fn world_from(economy: Economy, tick: Tick, base: &World) -> World {
    World::new_with_assets(
        tick,
        BTreeMap::new(),
        economy,
        base.institutions().clone(),
        base.justice().clone(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        base.assets().clone(),
    )
    .unwrap()
}

fn pooled() -> (World, AccountId, AccountId) {
    let (base, a, b) = build(false);
    let mut economy = base.economy().clone();
    economy
        .register_capacity_pool(fde_core::economy::CapacityPoolId(7), q(3), "std_load")
        .unwrap();
    (world_from(economy, Tick::ZERO, &base), a, b)
}

fn claimed(
    id: &str,
    at: u64,
    (a, b): (AccountId, AccountId),
    quantity: i64,
    claims: Vec<fde_core::economy::CapacityClaim>,
) -> LogisticsInput {
    let mut open = evidence(RouteAvailability::Open, 100);
    open.claims = claims;
    input(
        id,
        at,
        LogisticsCommand::Dispatch {
            by: owner(A),
            from: a,
            to: b,
            resource: FOOD,
            quantity: q(quantity),
            evidence: open,
            tariff: toll(a, TOLL_ACCOUNT),
        },
    )
}

fn parts(i: &mut LogisticsInput) -> (&mut Quantity, &mut RouteEvidence) {
    match &mut i.command {
        LogisticsCommand::Dispatch {
            quantity, evidence, ..
        } => (quantity, evidence),
        _ => unreachable!("dispatch only"),
    }
}

#[test]
fn pool_claims_roundtrip_hold_capacity_atomically_and_release_on_arrival() {
    let (mut w, a, b) = pooled();
    let c1 = claimed("c1", 0, (a, b), 1, pool_claims(2));
    let ship = w.apply_logistics(c1.clone()).unwrap().shipment;
    assert_eq!(w.economy().shipments[&ship].capacity_claims, pool_claims(2));
    w.validate().unwrap();
    let restored: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(restored, w);
    assert_eq!(restored.logistics_receipts()[0].input, c1);
    let before = w.clone();
    assert_eq!(
        w.apply_logistics(claimed("c2", 0, (a, b), 1, pool_claims(2))),
        Err(WorldError::Economy(
            fde_core::economy::EconomyError::InvalidRouteCapacity
        )),
        "2 held + 2 requested > pool capacity 3"
    );
    assert_eq!(w, before, "no tariff, stock, shipment or receipt change");
    assert_eq!(balance(&w, a, FOOD).available, q(3));
    assert_eq!(balance(&w, a, CREDITS).available, q(18));
    w.set_tick(Tick::new(3)).unwrap();
    w.apply_logistics(input("a1", 3, LogisticsCommand::Arrive { shipment: ship }))
        .unwrap();
    let second = w
        .apply_logistics(claimed("c3", 3, (a, b), 1, pool_claims(2)))
        .unwrap();
    assert_eq!(second.sequence, 3);
    assert_eq!(
        w.economy().shipments[&second.shipment].capacity_claims,
        pool_claims(2)
    );
    assert_eq!(balance(&w, b, FOOD).available, q(1));
    assert_eq!(balance(&w, a, FOOD).in_transit, q(1));
    assert_eq!((total(&w, FOOD), total(&w, CREDITS)), (4, 25));
    w.validate().unwrap();
    let again: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(again, w);
}

#[test]
fn tampered_claim_input_or_shipment_claims_are_rejected_on_load() {
    let (mut w, a, b) = pooled();
    w.apply_logistics(claimed("c1", 0, (a, b), 1, pool_claims(2)))
        .unwrap();
    let snapshot = serde_json::to_value(&w).unwrap();
    let restored: World = serde_json::from_value(snapshot.clone()).unwrap();
    assert_eq!(restored, w);
    type Tamper = fn(&mut Value);
    let forgeries: [(&str, Tamper); 4] = [
        ("receipt claim quantity", |s| {
            receipts(s)[0]["input"]["command"]["evidence"]["claims"][0]["normalized_quantity"] =
                json!(1);
        }),
        ("receipt claims dropped", |s| {
            receipts(s)[0]["input"]["command"]["evidence"]["claims"] = json!([]);
        }),
        ("receipt claim profile", |s| {
            receipts(s)[0]["input"]["command"]["evidence"]["claims"][0]["unit_profile"] =
                json!("other_load");
        }),
        ("shipment claim quantity", |s| {
            let ships = s["economy"]["shipments"].as_object_mut().unwrap();
            ships.values_mut().next().unwrap()["capacity_claims"][0]["normalized_quantity"] =
                json!(1);
        }),
    ];
    for (name, tamper) in forgeries {
        let mut forged = snapshot.clone();
        tamper(&mut forged);
        assert_ne!(forged, snapshot, "{name} did not alter the snapshot");
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "{name} was accepted"
        );
    }
}

#[test]
fn claimed_dispatch_rejects_stock_risk_and_duration_overflow_atomically() {
    use fde_core::economy::EconomyError as E;
    let (mut w, a, b) = pooled();
    let stock = claimed("s", 0, (a, b), 5, pool_claims(1));
    let mut risk = claimed("r", 0, (a, b), 1, pool_claims(1));
    parts(&mut risk).1.route.risk = 11;
    let before = w.clone();
    for (name, rejected, want) in [
        ("stock 5 > available 4", stock, E::InsufficientAvailable),
        ("risk above accepted", risk, E::ExcessiveRouteRisk),
    ] {
        assert_eq!(w.apply_logistics(rejected), Err(WorldError::Economy(want)));
        assert_eq!(w, before, "{name} changed the world");
    }
    let late = u64::MAX - 1;
    w.set_tick(Tick::new(late)).unwrap();
    let mut over = claimed("o", late, (a, b), 1, pool_claims(1));
    parts(&mut over).1.expires_at = Tick::new(u64::MAX);
    let before = w.clone();
    assert_eq!(
        w.apply_logistics(over),
        Err(WorldError::Economy(E::Overflow))
    );
    assert_eq!(w, before);
}

fn contract_world() -> (World, fde_core::economy::ShipmentId) {
    let (base, a, b) = build(false);
    let mut economy = base.economy().clone();
    economy
        .initialize(TOLL_ACCOUNT, CREDITS, q(2), "escrow seed")
        .unwrap();
    let contract = economy
        .create_remote_contract(
            b,
            a,
            TOLL_ACCOUNT,
            FOOD,
            CREDITS,
            q(1),
            q(1),
            1,
            route(),
            Tick::ZERO,
        )
        .unwrap();
    let ship = economy
        .dispatch_remote_contract_period(contract, Tick::new(1))
        .unwrap();
    (world_from(economy, Tick::new(1), &base), ship)
}

#[test]
fn contract_bound_shipment_cannot_arrive_through_logistics_and_settles_no_escrow() {
    let (mut w, ship) = contract_world();
    w.validate().unwrap();
    w.set_tick(Tick::new(4)).unwrap();
    assert_eq!(w.economy().shipments[&ship].arrival_at, Tick::new(4));
    assert!(
        w.due_shipments().is_empty(),
        "contract shipments are excluded"
    );
    let before = w.clone();
    let arrive = input("k", 4, LogisticsCommand::Arrive { shipment: ship });
    assert_eq!(w.apply_logistics(arrive), Err(WorldError::InvalidReference));
    assert_eq!(w, before);
    assert!(w.logistics_receipts().is_empty());
    assert_eq!(
        w.economy().shipments[&ship].status,
        ShipmentStatus::InTransit
    );
    assert_eq!(balance(&w, TOLL_ACCOUNT, CREDITS).reserved, q(1));
}

#[test]
fn ledger_free_delay_phase_is_pinned_in_both_merge_orders() {
    let (mut world, a, b) = merge_world();
    let dispatch = world.apply_logistics(good(a, b)).unwrap();
    let delay = |id: &str, to: u64| {
        input(
            id,
            0,
            LogisticsCommand::Delay {
                shipment: dispatch.shipment,
                new_arrival: Tick::new(to),
                cause: "washout".into(),
            },
        )
    };
    let before = world.apply_logistics(delay("before-merge", 4)).unwrap();
    let mut request =
        fde_core::world::LifecycleRequest::merge(A, B, fde_types::PersonId(2), world.tick());
    request.source_authorization.actor = fde_types::PersonId(1);
    world.merge_organizations(request).unwrap();
    let after = world.apply_logistics(delay("after-merge", 5)).unwrap();
    assert_eq!(before.parties[0], (a, owner(A)));
    assert_eq!(after.parties[0], (a, owner(B)));
    assert!(after.ownership_sequence > before.ownership_sequence);
    let round: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(round, world, "both honest merge orders round-trip");
    let mut forged = serde_json::to_value(&world).unwrap();
    receipts(&mut forged)[1]["ownership_sequence"] = json!(after.ownership_sequence);
    receipts(&mut forged)[1]["parties"][0] = serde_json::to_value((a, owner(B))).unwrap();
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "a delay before the merge must not be rewritten to after it"
    );
}

fn tripod() -> (World, AccountId, AccountId, AccountId) {
    let (base, a, b) = build(false);
    let mut economy = base.economy().clone();
    let c = economy
        .create_account(owner(A), Some(StockLocation(3)))
        .unwrap();
    (world_from(economy, Tick::ZERO, &base), a, b, c)
}

fn step(w: &mut World, id: &str, tick: u64, command: LogisticsCommand) -> LogisticsReceipt {
    w.set_tick(Tick::new(tick)).unwrap();
    w.apply_logistics(input(id, tick, command)).unwrap()
}

fn shipment_command(kind: &str, shipment: ShipmentId, cause: &str) -> LogisticsCommand {
    let cause = cause.to_string();
    match kind {
        "block" => LogisticsCommand::Block { shipment, cause },
        "resume" => LogisticsCommand::ResumeDiverted { shipment, cause },
        "cancel" => LogisticsCommand::Cancel {
            by: owner(A),
            shipment,
            cause,
        },
        "lose" => LogisticsCommand::Lose { shipment, cause },
        "delay" => LogisticsCommand::Delay {
            shipment,
            new_arrival: Tick::new(6),
            cause,
        },
        _ => panic!("unknown test command"),
    }
}

fn divert(shipment: ShipmentId, to: AccountId, payer: AccountId) -> LogisticsCommand {
    let mut open = evidence(RouteAvailability::Open, 100);
    open.route.locations = vec![StockLocation(2), StockLocation(3)];
    (open.route.duration, open.route.risk) = (4, 5);
    LogisticsCommand::Divert {
        by: owner(A),
        shipment,
        to,
        evidence: open,
        tariff: toll(payer, TOLL_ACCOUNT),
    }
}

#[test]
fn blocked_shipment_rejects_arrival_until_a_delay_reopens_it() {
    let (mut w, a, b) = build(false);
    let ship = w.apply_logistics(good(a, b)).unwrap().shipment;
    let r = step(&mut w, "b1", 1, shipment_command("block", ship, "washout"));
    assert_eq!((r.sequence, r.ledger_ids.len()), (2, 0));
    assert_eq!(r.parties, vec![(a, owner(A)), (b, owner(B))]);
    assert_eq!(w.economy().shipments[&ship].status, ShipmentStatus::Blocked);
    w.set_tick(Tick::new(3)).unwrap();
    assert!(w.due_shipments().is_empty(), "blocked cargo is not due");
    let before = w.clone();
    assert!(
        w.apply_logistics(input("a1", 3, LogisticsCommand::Arrive { shipment: ship }))
            .is_err()
    );
    assert_eq!(w, before, "a rejected arrival leaves no receipt");
    step(&mut w, "x1", 3, shipment_command("delay", ship, "reopened"));
    step(&mut w, "a2", 6, LogisticsCommand::Arrive { shipment: ship });
    assert_eq!(balance(&w, b, FOOD).available, q(3));
}

#[test]
fn divert_resume_delay_reaches_the_new_account_without_instant_goods() {
    let (mut w, a, b, c) = tripod();
    let ship = w.apply_logistics(good(a, b)).unwrap().shipment;
    w.set_tick(Tick::new(1)).unwrap();
    let d = w
        .apply_logistics(input("dv", 1, divert(ship, c, a)))
        .unwrap();
    assert_eq!(
        d.parties,
        vec![(a, owner(A)), (TOLL_ACCOUNT, owner(B)), (c, owner(A))]
    );
    let tariff = w.economy().ledger.last().unwrap();
    assert_eq!(d.ledger_ids, vec![tariff.id]);
    assert_eq!(tariff.cause, format!("shipment_tariff:{}:1", ship.0));
    let s = &w.economy().shipments[&ship];
    assert_eq!(
        (s.status, s.to, s.arrival_at),
        (ShipmentStatus::Diverted, c, Tick::new(5))
    );
    assert_eq!(balance(&w, a, FOOD).in_transit, q(3));
    assert_eq!(
        balance(&w, c, FOOD).available,
        Quantity::ZERO,
        "no instant goods"
    );
    let risks = &w.economy().risk_exposures;
    assert_eq!(
        (risks.len(), risks[1].risk, risks[1].realized_loss),
        (2, 5, false)
    );
    assert_eq!(risks[1].affected_accounts, vec![b, c]);
    w.set_tick(Tick::new(2)).unwrap();
    assert!(
        w.due_shipments().is_empty(),
        "diverted cargo is not commandable"
    );
    step(&mut w, "r1", 2, shipment_command("resume", ship, "cleared"));
    step(&mut w, "x1", 3, shipment_command("delay", ship, "storm"));
    step(&mut w, "a1", 6, LogisticsCommand::Arrive { shipment: ship });
    assert_eq!(balance(&w, c, FOOD).available, q(3));
    assert_eq!((total(&w, FOOD), total(&w, CREDITS)), (4, 25));
}

#[test]
fn cancel_returns_cargo_and_loss_sinks_it_while_both_release_pool_claims() {
    let (mut w, a, b) = pooled();
    let ship = w
        .apply_logistics(claimed("c1", 0, (a, b), 1, pool_claims(2)))
        .unwrap()
        .shipment;
    let mut foreign = shipment_command("cancel", ship, "mine");
    if let LogisticsCommand::Cancel { by, .. } = &mut foreign {
        *by = owner(B);
    }
    let before = w.clone();
    assert!(w.apply_logistics(input("k0", 0, foreign)).is_err());
    assert_eq!(w, before, "only the source owner may cancel");
    let r = step(
        &mut w,
        "k1",
        1,
        shipment_command("cancel", ship, "operator_cancel"),
    );
    let e = w.economy().ledger.last().unwrap();
    assert_eq!(r.ledger_ids, vec![e.id]);
    assert_eq!(e.movement, LedgerMovement::BucketMovement);
    assert_eq!(
        (e.from, e.to, e.cause.as_str()),
        (Some(a), Some(a), "operator_cancel")
    );
    assert_eq!(balance(&w, a, FOOD).available, q(4));
    assert_eq!(
        balance(&w, a, CREDITS).available,
        q(18),
        "tariff is not refunded"
    );
    assert_eq!(w.economy().delivery_trust(a, b), None);
    let second = w
        .apply_logistics(claimed("c2", 1, (a, b), 1, pool_claims(2)))
        .unwrap()
        .shipment;
    let r = step(&mut w, "l1", 2, shipment_command("lose", second, "bandits"));
    let e = w.economy().ledger.last().unwrap();
    assert_eq!(r.ledger_ids, vec![e.id]);
    assert_eq!(
        (e.movement, e.from, e.to),
        (LedgerMovement::Sink, Some(a), None)
    );
    assert_eq!(e.cause, "bandits");
    assert_eq!(w.economy().shipments[&second].status, ShipmentStatus::Lost);
    assert_eq!((total(&w, FOOD), total(&w, CREDITS)), (3, 25));
    assert_eq!(w.economy().delivery_trust(a, b), Some(0));
    let risks = &w.economy().risk_exposures;
    assert_eq!(
        (risks[0].realized_loss, risks[1].realized_loss),
        (false, true)
    );
    w.apply_logistics(claimed("c3", 2, (a, b), 1, pool_claims(3)))
        .expect("cancel and loss released every claim");
}

#[test]
fn new_commands_reject_contract_targets_before_any_authority_check() {
    let (mut w, ship) = contract_world();
    let before = w.clone();
    let mut all = ["block", "resume", "cancel", "lose"]
        .map(|k| shipment_command(k, ship, "c"))
        .to_vec();
    all.push(divert(ship, AccountId(2), AccountId(1)));
    for (n, command) in all.into_iter().enumerate() {
        assert_eq!(
            w.apply_logistics(input(&format!("k{n}"), 1, command)),
            Err(WorldError::InvalidReference)
        );
        assert_eq!(w, before, "contract bookkeeping owns contract shipments");
    }
}

fn variants() -> World {
    let (mut w, a, b, c) = tripod();
    let ids: Vec<_> = (1..=4)
        .map(|n| claimed(&format!("d{n}"), 0, (a, b), 1, vec![]))
        .map(|i| w.apply_logistics(i).unwrap().shipment)
        .collect();
    for (tick, id, command) in [
        (1, "b", shipment_command("block", ids[0], "washout")),
        (1, "v", divert(ids[1], c, a)),
        (2, "r", shipment_command("resume", ids[1], "cleared")),
        (2, "x", shipment_command("delay", ids[0], "reopened")),
        (
            2,
            "k",
            shipment_command("cancel", ids[2], "operator_cancel"),
        ),
        (2, "l", shipment_command("lose", ids[3], "bandits")),
    ] {
        step(&mut w, id, tick, command);
    }
    w
}

#[test]
fn variant_receipts_link_ledger_and_events_replay_exactly_and_reject_forgeries() {
    let w = variants();
    let rs = w.logistics_receipts();
    let ledger = &w.economy().ledger;
    let ids: Vec<_> = rs.iter().flat_map(|r| r.ledger_ids.clone()).collect();
    let tail: Vec<_> = ledger[ledger.len() - ids.len()..]
        .iter()
        .map(|e| e.id)
        .collect();
    assert_eq!((rs.len(), ids), (10, tail));
    let ids: Vec<_> = rs.iter().flat_map(|r| r.shipment_events.clone()).collect();
    let events: Vec<_> = w.economy().shipment_events.iter().map(|e| e.id).collect();
    assert_eq!(ids, events, "every event has exactly one receipt");
    let snapshot = serde_json::to_value(&w).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(snapshot.clone()).unwrap(),
        w
    );
    let mut live = w.clone();
    for r in rs {
        assert_eq!(live.apply_logistics(r.input.clone()), Ok(r.clone()));
    }
    assert_eq!(live, w, "exact replays are no-ops");
    let mut changed = rs[8].input.clone();
    if let LogisticsCommand::Cancel { cause, .. } = &mut changed.command {
        *cause = "other".into();
    }
    assert_eq!(
        live.apply_logistics(changed),
        Err(WorldError::ConflictingInput)
    );
    type Tamper = fn(&mut Value);
    let forgeries: [(&str, Tamper); 5] = [
        ("lose cause", |s| {
            receipts(s)[9]["input"]["command"]["cause"] = json!("x")
        }),
        ("cancel ledger dropped", |s| {
            receipts(s)[8]["ledger_ids"] = json!([])
        }),
        ("divert tariff", |s| {
            receipts(s)[5]["input"]["command"]["tariff"]["amount"] = json!(q(1));
        }),
        ("realized loss", |s| {
            s["economy"]["risk_exposures"][3]["realized_loss"] = json!(false)
        }),
        ("divert exposure", |s| {
            s["economy"]["risk_exposures"][4]["risk"] = json!(0)
        }),
    ];
    for (name, tamper) in forgeries {
        let mut forged = snapshot.clone();
        tamper(&mut forged);
        assert_ne!(forged, snapshot, "{name} did not alter the snapshot");
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "{name} was accepted"
        );
    }
}

fn claim_of(pool: u64, n: i64, profile: &str) -> CapacityClaim {
    CapacityClaim {
        pool: fde_core::economy::CapacityPoolId(pool),
        normalized_quantity: q(n),
        unit_profile: profile.into(),
    }
}

fn divert_on(shipment: ShipmentId, to: AccountId, claims: Vec<CapacityClaim>) -> LogisticsCommand {
    let mut open = evidence(RouteAvailability::Open, 100);
    open.claims = claims;
    LogisticsCommand::Divert {
        by: owner(A),
        shipment,
        to,
        evidence: open,
        tariff: toll(AccountId(1), TOLL_ACCOUNT),
    }
}

fn two_claimed(sizes: (i64, i64)) -> (World, AccountId, AccountId, ShipmentId, ShipmentId) {
    let (mut w, a, b) = pooled();
    let s1 = w
        .apply_logistics(claimed("c1", 0, (a, b), 1, pool_claims(sizes.0)))
        .unwrap()
        .shipment;
    let s2 = w
        .apply_logistics(claimed("c2", 0, (a, b), 1, pool_claims(sizes.1)))
        .unwrap()
        .shipment;
    (w, a, b, s1, s2)
}

#[test]
fn divert_same_route_and_destination_does_not_double_count_its_own_claim() {
    let (mut w, a, b) = pooled();
    let ship = w
        .apply_logistics(claimed("c1", 0, (a, b), 1, pool_claims(3)))
        .unwrap()
        .shipment;
    w.set_tick(Tick::new(1)).unwrap();
    let d = w
        .apply_logistics(input("dv", 1, divert_on(ship, b, pool_claims(3))))
        .unwrap();
    let s = &w.economy().shipments[&ship];
    assert_eq!(
        (s.status, s.to, s.arrival_at),
        (ShipmentStatus::Diverted, b, Tick::new(4))
    );
    assert_eq!(s.capacity_claims, pool_claims(3), "exact pool binding");
    let tariff = w.economy().ledger.last().unwrap();
    assert_eq!(d.ledger_ids, vec![tariff.id]);
    assert_eq!(tariff.cause, format!("shipment_tariff:{}:1", ship.0));
    assert_eq!(balance(&w, a, CREDITS).available, q(16));
    assert_eq!(balance(&w, TOLL_ACCOUNT, CREDITS).available, q(4));
    w.validate().unwrap();
    let again: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(again, w);
    assert_eq!(again.logistics_receipts()[1], d);
    let before = w.clone();
    assert!(
        w.apply_logistics(claimed("c2", 1, (a, b), 1, pool_claims(1)))
            .is_err()
    );
    assert_eq!(w, before, "the diverted shipment still holds the full pool");
    step(&mut w, "r1", 2, shipment_command("resume", ship, "cleared"));
    step(&mut w, "a1", 4, LogisticsCommand::Arrive { shipment: ship });
    assert_eq!(balance(&w, b, FOOD).available, q(1));
    assert_eq!((total(&w, FOOD), total(&w, CREDITS)), (4, 25));
    w.apply_logistics(claimed("c3", 4, (a, b), 1, pool_claims(3)))
        .expect("claims released");
}

#[test]
fn divert_over_sibling_claims_foreign_actor_or_bad_route_rejects_atomically() {
    let (mut w, _a, b, s1, _s2) = two_claimed((1, 2));
    w.set_tick(Tick::new(1)).unwrap();
    let mut foreign = divert_on(s1, b, pool_claims(1));
    let mut expired = divert_on(s1, b, pool_claims(1));
    let mut unknown = divert_on(s1, b, pool_claims(1));
    match (&mut foreign, &mut expired, &mut unknown) {
        (
            LogisticsCommand::Divert { by, .. },
            LogisticsCommand::Divert { evidence: e, .. },
            LogisticsCommand::Divert { evidence: u, .. },
        ) => {
            *by = owner(B);
            e.expires_at = Tick::ZERO;
            u.availability = RouteAvailability::Unknown;
        }
        _ => unreachable!(),
    }
    let cases = [
        ("sibling holds 2, claim 2", divert_on(s1, b, pool_claims(2))),
        (
            "sibling holds 2, claims 1+1",
            divert_on(s1, b, vec![claim_of(7, 1, "std_load"); 2]),
        ),
        ("foreign actor", foreign),
        ("expired route", expired),
        ("unknown route", unknown),
    ];
    let before = w.clone();
    for (n, (name, command)) in cases.into_iter().enumerate() {
        assert!(
            w.apply_logistics(input(&format!("v{n}"), 1, command))
                .is_err(),
            "{name}"
        );
        assert_eq!(w, before, "{name} changed claims, fees, events or receipts");
        assert_eq!(w.economy().shipments[&s1].status, ShipmentStatus::InTransit);
    }
    let (mut solo, _, b2, only, _) = two_claimed((1, 1));
    solo.set_tick(Tick::new(1)).unwrap();
    let before = solo.clone();
    let both = vec![claim_of(7, 2, "std_load"); 2];
    assert!(
        solo.apply_logistics(input("v", 1, divert_on(only, b2, both)))
            .is_err()
    );
    assert_eq!(solo, before, "2+2 on a pool of 3 is rejected as a sum");
}

#[test]
fn second_divert_with_unknown_pool_profile_or_excess_rejects_but_remaining_capacity_works() {
    let (mut w, a, b, s1, _s2) = two_claimed((1, 1));
    step(&mut w, "v1", 1, divert_on(s1, b, pool_claims(2)));
    step(&mut w, "r1", 2, shipment_command("resume", s1, "cleared"));
    let before = w.clone();
    let cases = [
        ("unknown pool", vec![claim_of(9, 1, "std_load")]),
        ("wrong profile", vec![claim_of(7, 1, "other_load")]),
        ("1 held by sibling + 3 > 3", pool_claims(3)),
    ];
    for (n, (name, claims)) in cases.into_iter().enumerate() {
        assert!(
            w.apply_logistics(input(&format!("v{n}x"), 2, divert_on(s1, b, claims)))
                .is_err(),
            "{name}"
        );
        assert_eq!(w, before, "{name} changed the world");
    }
    step(&mut w, "v2", 2, divert_on(s1, b, pool_claims(2)));
    assert_eq!(w.economy().shipments[&s1].capacity_claims, pool_claims(2));
    assert_eq!(
        w.economy().ledger.last().unwrap().cause,
        format!("shipment_tariff:{}:2", s1.0)
    );
    assert_eq!(balance(&w, a, CREDITS).available, q(12));
    w.validate().unwrap();
}

#[test]
fn losing_diverted_cargo_before_resume_hits_the_new_destination_and_every_exposure() {
    let (mut w, a, b, c) = tripod();
    let ship = w.apply_logistics(good(a, b)).unwrap().shipment;
    step(&mut w, "dv", 1, divert(ship, c, a));
    let r = step(&mut w, "l1", 2, shipment_command("lose", ship, "bandits"));
    let e = w.economy().ledger.last().unwrap();
    assert_eq!(r.ledger_ids, vec![e.id]);
    assert_eq!(
        (e.movement, e.from, e.to),
        (LedgerMovement::Sink, Some(a), None)
    );
    assert_eq!(w.economy().shipments[&ship].status, ShipmentStatus::Lost);
    assert_eq!(w.economy().delivery_trust(a, c), Some(0));
    assert_eq!(w.economy().delivery_trust(a, b), None);
    let risks = &w.economy().risk_exposures;
    assert_eq!(
        (risks.len(), risks[0].realized_loss, risks[1].realized_loss),
        (2, true, true)
    );
    assert_eq!(balance(&w, a, FOOD).in_transit, Quantity::ZERO);
    assert_eq!((total(&w, FOOD), total(&w, CREDITS)), (1, 25));
    w.validate().unwrap();
    let again: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(again, w);
}

#[test]
fn terminal_shipments_reject_every_new_command_with_a_fresh_id_atomically() {
    let (mut w, a, b, c) = tripod();
    let ids: Vec<_> = (1..=3)
        .map(|n| {
            w.apply_logistics(claimed(&format!("d{n}"), 0, (a, b), 1, vec![]))
                .unwrap()
                .shipment
        })
        .collect();
    step(
        &mut w,
        "k",
        1,
        shipment_command("cancel", ids[1], "operator_cancel"),
    );
    step(&mut w, "l", 1, shipment_command("lose", ids[2], "bandits"));
    step(
        &mut w,
        "a",
        3,
        LogisticsCommand::Arrive { shipment: ids[0] },
    );
    let statuses = [
        ShipmentStatus::Delivered,
        ShipmentStatus::Cancelled,
        ShipmentStatus::Lost,
    ];
    let before = w.clone();
    for (ship, status) in ids.into_iter().zip(statuses) {
        assert_eq!(w.economy().shipments[&ship].status, status);
        let mut all = ["block", "resume", "cancel", "lose"]
            .map(|k| shipment_command(k, ship, "again"))
            .to_vec();
        all.push(divert(ship, c, a));
        for (n, command) in all.into_iter().enumerate() {
            let id = format!("t{}-{n}", ship.0);
            assert!(
                w.apply_logistics(input(&id, 3, command)).is_err(),
                "{status:?} {id}"
            );
            assert_eq!(w, before, "{status:?} {id} changed the world");
        }
    }
}

#[test]
fn terminal_shipment_cannot_hide_a_historical_duplicate_pool_overclaim() {
    let (mut world, a, b) = pooled();
    let ship = world
        .apply_logistics(claimed("c1", 0, (a, b), 1, pool_claims(2)))
        .unwrap()
        .shipment;
    step(
        &mut world,
        "cancel",
        1,
        shipment_command("cancel", ship, "recalled"),
    );
    let mut forged = serde_json::to_value(&world).unwrap();
    let excessive = serde_json::to_value(vec![claim_of(7, 2, "std_load"); 2]).unwrap();
    receipts(&mut forged)[0]["input"]["command"]["evidence"]["claims"] = excessive.clone();
    forged["economy"]["shipments"][ship.0.to_string()]["capacity_claims"] = excessive;
    serde_json::from_value::<Economy>(forged["economy"].clone()).unwrap();
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "terminal cargo must not conceal 2+2 claimed against historical capacity 3"
    );
}

#[test]
fn terminal_shipments_cannot_hide_inconsistent_historical_route_capacity() {
    let (mut world, a, b) = build(false);
    let first = world
        .apply_logistics(claimed("first", 0, (a, b), 1, vec![]))
        .unwrap()
        .shipment;
    let second = world
        .apply_logistics(claimed("second", 0, (a, b), 1, vec![]))
        .unwrap()
        .shipment;
    for (id, ship) in [("cancel-first", first), ("cancel-second", second)] {
        step(
            &mut world,
            id,
            1,
            shipment_command("cancel", ship, "recalled"),
        );
    }
    let mut forged = serde_json::to_value(&world).unwrap();
    receipts(&mut forged)[1]["input"]["command"]["evidence"]["route"]["capacity"] = json!(9);
    forged["economy"]["shipments"][second.0.to_string()]["route_capacity"] = json!(9);
    serde_json::from_value::<Economy>(forged["economy"].clone()).unwrap();
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "concurrent cargo shared one route and must have agreed on its capacity"
    );
}

#[test]
fn duplicate_claims_are_valid_when_their_combined_load_fits() {
    let (mut world, a, b) = pooled();
    let claims = vec![claim_of(7, 1, "std_load"); 2];
    let ship = world
        .apply_logistics(claimed("dispatch", 0, (a, b), 1, claims.clone()))
        .unwrap()
        .shipment;
    step(&mut world, "divert", 1, divert_on(ship, b, claims));
    world.validate().unwrap();
    let restored: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
}
