use std::collections::BTreeMap;

use fde_core::{
    economy::{
        AccountId, AccountOwner, CapacityClaim, CapacityPoolId, Economy, EconomyError,
        RouteSummary, StockLocation, TariffSettlement,
    },
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig},
    resources::{Catalogue, ResourceDefinition},
    world::{
        CapacityPoolInput, CapacityReceipt, ContractCommand, ContractInput, LogisticsCommand,
        LogisticsInput, RouteAvailability, RouteEvidence, World, WorldError,
    },
};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const SRC: AccountId = AccountId(1);
const DST: AccountId = AccountId(2);
const ESCROW: AccountId = AccountId(3);
const FOOD: ResourceId = ResourceId(1);
const MONEY: ResourceId = ResourceId(2);
const PREFIX: &str = "world_capacity_phase:";

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}
fn owner(id: u64) -> AccountOwner {
    AccountOwner::Organization(OrganizationId(id))
}

fn fixture(bootstrap: bool) -> World {
    let mut catalogue = Catalogue::new(1);
    for id in [FOOD, MONEY] {
        let mut resource =
            ResourceDefinition::stock(id, format!("goods-{}", id.0), "stock", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    for (org, at) in [(1, 1), (2, 2), (2, 1)] {
        economy
            .create_account(owner(org), Some(StockLocation(at)))
            .unwrap();
    }
    economy.initialize(SRC, FOOD, q(20), "seed").unwrap();
    economy.initialize(ESCROW, MONEY, q(20), "seed").unwrap();
    if bootstrap {
        economy
            .register_capacity_pool(CapacityPoolId(7), q(3), "load")
            .unwrap();
    }
    let organizations = [1, 2].map(|id| {
        Organization::new(
            OrganizationId(id),
            "organization",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap()
    });
    World::new(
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
    )
    .unwrap()
}

fn registration(id: &str, at: u64, pool: u64) -> CapacityPoolInput {
    CapacityPoolInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        pool: CapacityPoolId(pool),
        capacity: q(3),
        unit_profile: "load".into(),
    }
}
fn claim(amount: i64) -> CapacityClaim {
    CapacityClaim {
        pool: CapacityPoolId(7),
        normalized_quantity: q(amount),
        unit_profile: "load".into(),
    }
}
fn evidence(claims: Vec<CapacityClaim>) -> RouteEvidence {
    RouteEvidence {
        route: RouteSummary {
            locations: vec![StockLocation(1), StockLocation(2)],
            duration: 3,
            capacity: q(20),
            risk: 0,
            maximum_accepted_risk: 10,
        },
        claims,
        availability: RouteAvailability::Open,
        expires_at: Tick::new(100),
    }
}
fn logistics(id: &str, at: u64, command: LogisticsCommand) -> LogisticsInput {
    LogisticsInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: id.into(),
        command,
    }
}
fn dispatch(id: &str, at: u64, claims: Vec<CapacityClaim>) -> LogisticsInput {
    logistics(
        id,
        at,
        LogisticsCommand::Dispatch {
            by: owner(1),
            from: SRC,
            to: DST,
            resource: FOOD,
            quantity: q(1),
            evidence: evidence(claims),
            tariff: TariffSettlement {
                payer: SRC,
                recipient: ESCROW,
                resource: MONEY,
                amount: Quantity::ZERO,
            },
        },
    )
}
fn contract(id: &str, at: u64, command: ContractCommand) -> ContractInput {
    ContractInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: id.into(),
        command,
    }
}
fn create(claimed: bool) -> ContractInput {
    contract(
        "create",
        0,
        ContractCommand::CreateRemote {
            customer_by: owner(2),
            provider_by: owner(1),
            customer: DST,
            provider: SRC,
            escrow: ESCROW,
            resource: FOOD,
            payment_resource: MONEY,
            quantity_per_period: q(1),
            wage_per_period: q(1),
            period_ticks: 10,
            evidence: evidence(if claimed { vec![claim(2)] } else { vec![] }),
            late: None,
        },
    )
}
fn snapshot(w: &World) -> Value {
    serde_json::to_value(w).unwrap()
}
fn roundtrip(w: &World) {
    assert_eq!(serde_json::from_value::<World>(snapshot(w)).unwrap(), *w);
}
fn seal(s: &mut Value, index: usize) {
    let receipt: CapacityReceipt =
        serde_json::from_value(s["capacity_journal"]["receipts"][index].clone()).unwrap();
    s["institutions"]["history"][receipt.phase_history_index] = json!(format!(
        "{PREFIX}{}",
        serde_json::to_string(&receipt).unwrap()
    ));
}
fn reject(original: &Value, forged: Value, name: &str) {
    assert_ne!(original, &forged, "{name}: unchanged forgery");
    assert!(serde_json::from_value::<World>(forged).is_err(), "{name}");
}
fn tail(w: &World) -> u64 {
    w.economy().ledger.iter().map(|e| e.id.0).max().unwrap_or(0)
}

/// Move the registration after an adjacent later phase. Only the capacity
/// marker includes its phase index; existing shipping witnesses stay unchanged.
fn move_registration(w: &World, journal: &str, index: usize) -> Value {
    let mut s = snapshot(w);
    let a = w.capacity_receipts()[0].phase_history_index;
    let b = usize::try_from(
        s[journal]["receipts"][index]["phase_history_index"]
            .as_u64()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(b, a + 1);
    s["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .swap(a, b);
    s["capacity_journal"]["receipts"][0]["phase_history_index"] = json!(b);
    s["capacity_journal"]["receipts"][0]["ledger_before"] = json!(tail(w));
    s[journal]["receipts"][index]["phase_history_index"] = json!(a);
    seal(&mut s, 0);
    s
}

#[test]
fn runtime_pool_gates_shared_claims_and_releases_capacity_after_arrival_and_cancel() {
    let mut w = fixture(false);
    let before = w.clone();
    assert_eq!(
        w.apply_logistics(dispatch("early", 0, vec![claim(2)])),
        Err(WorldError::Economy(EconomyError::InvalidState))
    );
    assert_eq!(w, before);
    let input = registration("register", 0, 7);
    let receipt = w.register_capacity_pool(input.clone()).unwrap();
    assert_eq!(
        (receipt.sequence, receipt.tick, receipt.input.clone()),
        (1, Tick::ZERO, input)
    );
    assert_eq!(receipt.ledger_before, tail(&before));
    let mut expected = before.economy().clone();
    expected
        .register_capacity_pool(CapacityPoolId(7), q(3), "load")
        .unwrap();
    assert_eq!(
        w.economy(),
        &expected,
        "registration changes no stock, holds, ledger or cargo"
    );
    assert_eq!(w.capacity_receipts(), std::slice::from_ref(&receipt));
    let first = w
        .apply_logistics(dispatch("first", 0, vec![claim(2)]))
        .unwrap()
        .shipment;
    let before = w.clone();
    assert_eq!(
        w.apply_logistics(dispatch("over", 0, vec![claim(2)])),
        Err(WorldError::Economy(EconomyError::InvalidRouteCapacity))
    );
    assert_eq!(w, before);
    w.set_tick(Tick::new(3)).unwrap();
    w.apply_logistics(logistics(
        "arrive",
        3,
        LogisticsCommand::Arrive { shipment: first },
    ))
    .unwrap();
    let second = w
        .apply_logistics(dispatch("second", 3, vec![claim(2)]))
        .unwrap()
        .shipment;
    w.apply_logistics(logistics(
        "cancel",
        3,
        LogisticsCommand::Cancel {
            by: owner(1),
            shipment: second,
            cause: "recall".into(),
        },
    ))
    .unwrap();
    w.apply_logistics(dispatch("third", 3, vec![claim(3)]))
        .unwrap();
    roundtrip(&w);
}

#[test]
fn registration_retries_conflicts_shapes_and_duplicate_pool_ids_are_atomic() {
    let mut w = fixture(false);
    let input = registration("pool", 0, 7);
    let receipt = w.register_capacity_pool(input.clone()).unwrap();
    w.set_tick(Tick::new(4)).unwrap();
    let before = w.clone();
    assert_eq!(w.register_capacity_pool(input.clone()), Ok(receipt));
    assert_eq!(w, before);
    type Edit = fn(&mut CapacityPoolInput);
    let conflicts: [Edit; 5] = [
        |i| i.capacity = q(2),
        |i| i.source = "other".into(),
        |i| i.proof = "other".into(),
        |i| i.pool = CapacityPoolId(8),
        |i| i.unit_profile = "other".into(),
    ];
    for edit in conflicts {
        let mut changed = input.clone();
        edit(&mut changed);
        assert_eq!(
            w.register_capacity_pool(changed),
            Err(WorldError::ConflictingInput)
        );
        assert_eq!(w, before);
    }
    let edits: [Edit; 13] = [
        |i| i.capacity = Quantity::ZERO,
        |i| i.pool = CapacityPoolId(0),
        |i| i.input_id.clear(),
        |i| i.input_id = " padded".into(),
        |i| i.source.clear(),
        |i| i.source = "bad\nsource".into(),
        |i| i.proof.clear(),
        |i| i.proof = "p".repeat(257),
        |i| i.unit_profile.clear(),
        |i| i.unit_profile = " load".into(),
        |i| i.unit_profile = "bad\tunit".into(),
        |i| i.unit_profile = "u".repeat(257),
        |i| i.observed_at = Tick::new(3),
    ];
    for edit in edits {
        let mut bad = registration("new", 4, 8);
        edit(&mut bad);
        assert_eq!(
            w.register_capacity_pool(bad),
            Err(WorldError::InvalidObservation)
        );
        assert_eq!(w, before);
    }
    assert_eq!(
        w.register_capacity_pool(registration("duplicate", 4, 7)),
        Err(WorldError::Economy(EconomyError::InvalidState))
    );
    assert_eq!(w, before);
    roundtrip(&w);
}

#[test]
fn forged_claim_before_registration_is_rejected_despite_valid_final_economy() {
    let mut w = fixture(false);
    let first = w
        .apply_logistics(dispatch("first", 0, vec![]))
        .unwrap()
        .shipment;
    w.register_capacity_pool(registration("pool", 0, 7))
        .unwrap();
    w.apply_logistics(dispatch("second", 0, vec![claim(1)]))
        .unwrap();
    roundtrip(&w);
    let original = snapshot(&w);
    let mut forged = original.clone();
    let claims = serde_json::to_value(vec![claim(1)]).unwrap();
    forged["logistics"]["receipts"][0]["input"]["command"]["evidence"]["claims"] = claims.clone();
    forged["economy"]["shipments"][first.0.to_string()]["capacity_claims"] = claims;
    serde_json::from_value::<Economy>(forged["economy"].clone()).unwrap();
    reject(&original, forged, "earlier dispatch borrowed a future pool");
}

#[test]
fn coherent_registration_reordering_is_rejected_only_when_later_phase_claims_pool() {
    for claimed in [false, true] {
        let mut w = fixture(false);
        w.register_capacity_pool(registration("pool", 0, 7))
            .unwrap();
        w.apply_logistics(dispatch(
            "dispatch",
            0,
            if claimed { vec![claim(1)] } else { vec![] },
        ))
        .unwrap();
        let forged = move_registration(&w, "logistics", 0);
        if claimed {
            reject(&snapshot(&w), forged, "registration after its claim");
        } else {
            let moved: World = serde_json::from_value(forged).expect("unclaimed reorder control");
            assert_eq!(moved.economy(), w.economy());
            assert_eq!(
                moved.capacity_receipts()[0].phase_history_index,
                w.capacity_receipts()[0].phase_history_index + 1
            );
        }
    }
}

#[test]
fn remote_contract_creation_and_cargo_use_the_same_chronological_pool_map() {
    let mut w = fixture(false);
    let before = w.clone();
    assert!(w.apply_contract(create(true)).is_err());
    assert_eq!(w, before);
    w.register_capacity_pool(registration("pool", 0, 7))
        .unwrap();
    let id = w.apply_contract(create(true)).unwrap().contract.unwrap();
    let created = w.clone();
    reject(
        &snapshot(&created),
        move_registration(&created, "contract_journal", 0),
        "contract created before pool",
    );
    w.set_tick(Tick::new(10)).unwrap();
    let ship = w
        .apply_contract(contract(
            "period",
            10,
            ContractCommand::DispatchPeriod {
                contract: id,
                evidence: evidence(vec![claim(2)]),
            },
        ))
        .unwrap()
        .shipment
        .unwrap();
    let before = w.clone();
    assert!(
        w.apply_logistics(dispatch("over", 10, vec![claim(2)]))
            .is_err()
    );
    assert_eq!(w, before);
    w.set_tick(Tick::new(13)).unwrap();
    w.apply_contract(contract(
        "land",
        13,
        ContractCommand::Arrive { shipment: ship },
    ))
    .unwrap();
    w.apply_logistics(dispatch("after", 13, vec![claim(2)]))
        .unwrap();
    roundtrip(&w);
    let mut free = fixture(false);
    free.register_capacity_pool(registration("pool", 0, 7))
        .unwrap();
    free.apply_contract(create(false)).unwrap();
    let control: World = serde_json::from_value(move_registration(&free, "contract_journal", 0))
        .expect("unclaimed contract reorder control");
    assert_eq!(control.economy(), free.economy());
}

#[test]
fn capacity_journal_tampering_and_unexplained_pools_fail_closed() {
    let mut w = fixture(false);
    w.register_capacity_pool(registration("pool", 0, 7))
        .unwrap();
    let original = snapshot(&w);
    type Tamper = fn(&mut Value);
    let edits: [(&str, Tamper); 15] = [
        ("missing journal", |s| {
            s.as_object_mut().unwrap().remove("capacity_journal");
        }),
        ("null journal", |s| s["capacity_journal"] = Value::Null),
        ("deleted receipt", |s| {
            s["capacity_journal"]["receipts"] = json!([])
        }),
        ("deleted marker", |s| {
            s["institutions"]["history"].as_array_mut().unwrap().pop();
        }),
        ("deleted both", |s| {
            s["capacity_journal"]["receipts"] = json!([]);
            s["institutions"]["history"].as_array_mut().unwrap().pop();
        }),
        ("extra receipt field", |s| {
            s["capacity_journal"]["receipts"][0]["shipment"] = json!(1)
        }),
        ("extra input field", |s| {
            s["capacity_journal"]["receipts"][0]["input"]["by"] = json!("host")
        }),
        ("extra journal field", |s| {
            s["capacity_journal"]["unknown"] = json!(true)
        }),
        ("changed capacity", |s| {
            s["economy"]["capacity_pools"]["7"]["capacity"] = serde_json::to_value(q(4)).unwrap()
        }),
        ("future tick", |s| {
            s["capacity_journal"]["receipts"][0]["tick"] = json!(5);
            s["capacity_journal"]["receipts"][0]["input"]["observed_at"] = json!(5);
            seal(s, 0);
        }),
        ("future revision", |s| {
            s["capacity_journal"]["receipts"][0]["rules_revision"] = json!(99);
            seal(s, 0);
        }),
        ("future ledger", |s| {
            s["capacity_journal"]["receipts"][0]["ledger_before"] = json!(999);
            seal(s, 0);
        }),
        ("sequence gap", |s| {
            s["capacity_journal"]["receipts"][0]["sequence"] = json!(2);
            seal(s, 0);
        }),
        ("runtime pool absorbed by bootstrap", |s| {
            s["capacity_journal"]["bootstrap_pools"]["7"] =
                s["economy"]["capacity_pools"]["7"].clone()
        }),
        ("orphan marker", |s| {
            s["institutions"]["history"]
                .as_array_mut()
                .unwrap()
                .push(json!(format!("{PREFIX}{{}}")))
        }),
    ];
    for (name, edit) in edits {
        let mut forged = original.clone();
        edit(&mut forged);
        reject(&original, forged, name);
    }
    let mut empty = snapshot(&fixture(false));
    let clean = empty.clone();
    empty["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .push(json!(format!("{PREFIX}{{}}")));
    reject(&clean, empty, "orphan capacity marker without any receipts");
    roundtrip(&w);
}

#[test]
fn schema_seven_imports_bootstrap_pools_but_schema_eight_requires_journal() {
    assert_eq!(World::SCHEMA_VERSION, 12);
    let mut w = fixture(true);
    w.apply_logistics(dispatch("old", 0, vec![claim(1)]))
        .unwrap();
    let original = snapshot(&w);
    // An explicit schema-8 save is the capacity-era format: it has the capacity
    // journal but predates the schema-9 production journal.
    let mut schema_eight = original.clone();
    schema_eight["schema_version"] = json!(8);
    schema_eight
        .as_object_mut()
        .unwrap()
        .remove("production_journal");
    let mut upgraded: World = serde_json::from_value(schema_eight.clone()).unwrap();
    // A genuine legacy import freezes its import-time ledger tail as the new
    // production baseline, so the economic state, phase history and receipts
    // must match even though the bootstrap watermark is later.
    assert_eq!(upgraded.economy(), w.economy());
    assert_eq!(upgraded.institutions(), w.institutions());
    assert_eq!(upgraded.logistics_receipts(), w.logistics_receipts());
    assert_eq!(
        snapshot(&upgraded)["schema_version"],
        json!(World::SCHEMA_VERSION)
    );
    assert!(upgraded.capacity_receipts().is_empty());
    assert!(upgraded.production_receipts().is_empty());
    let before = upgraded.clone();
    assert!(
        upgraded
            .register_capacity_pool(registration("duplicate", 0, 7))
            .is_err()
    );
    assert_eq!(upgraded, before);
    upgraded
        .register_capacity_pool(registration("new", 0, 8))
        .unwrap();
    roundtrip(&upgraded);
    // The capacity schema-8 presence guards are unchanged.
    let mut absent = original.clone();
    absent.as_object_mut().unwrap().remove("capacity_journal");
    reject(
        &original,
        absent.clone(),
        "schema10 missing capacity journal",
    );
    absent["schema_version"] = json!(9);
    absent.as_object_mut().unwrap().remove("offer_journal");
    reject(&original, absent, "schema9 missing capacity journal");
    let mut absent8 = schema_eight.clone();
    absent8.as_object_mut().unwrap().remove("capacity_journal");
    reject(&schema_eight, absent8, "schema8 missing capacity journal");
    let mut null = schema_eight.clone();
    null["capacity_journal"] = Value::Null;
    assert!(serde_json::from_value::<World>(null).is_err());
    // The current schema additionally requires an explicit production journal.
    let mut no_production = original.clone();
    no_production
        .as_object_mut()
        .unwrap()
        .remove("production_journal");
    reject(
        &original,
        no_production,
        "schema9 missing production journal",
    );
    let mut null_production = original.clone();
    null_production["production_journal"] = Value::Null;
    reject(
        &original,
        null_production,
        "schema9 null production journal",
    );
    // Genuine schema-7 saves predate both journals and still bootstrap.
    let mut legacy = schema_eight.clone();
    legacy["schema_version"] = json!(7);
    legacy.as_object_mut().unwrap().remove("capacity_journal");
    let mut imported: World = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(imported.economy(), w.economy());
    assert!(imported.capacity_receipts().is_empty());
    assert!(imported.production_receipts().is_empty());
    // A supplied capacity journal in the older schema still gets full
    // validation: a runtime receipt survives, but deleting it while its phase
    // marker remains is rejected.
    imported
        .register_capacity_pool(registration("new", 0, 8))
        .unwrap();
    let mut present = snapshot(&imported);
    present["schema_version"] = json!(7);
    assert_eq!(
        serde_json::from_value::<World>(present.clone()).unwrap(),
        serde_json::from_value::<World>(snapshot(&imported)).unwrap()
    );
    present["capacity_journal"]["receipts"] = json!([]);
    assert!(serde_json::from_value::<World>(present).is_err());
    roundtrip(&imported);
}

#[test]
fn capacity_input_namespaces_are_independent_and_bootstrap_stays_immutable() {
    let mut w = fixture(true);
    let receipt = w
        .register_capacity_pool(registration("same", 0, 8))
        .unwrap();
    w.apply_logistics(dispatch("same", 0, vec![claim(1)]))
        .unwrap();
    w.apply_contract(contract("same", 0, create(false).command))
        .unwrap();
    let value = snapshot(&w);
    assert_eq!(
        value["capacity_journal"]["bootstrap_pools"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["7"]
    );
    assert_eq!(w.capacity_receipts(), std::slice::from_ref(&receipt));
    assert_eq!(w.logistics_receipts().len(), 1);
    assert_eq!(w.contract_receipts().len(), 1);
    roundtrip(&w);
}

/// ADR-0007: the capacity replay has no checkpoint summary yet, so a World
/// holding its history refuses to checkpoint instead of folding rows that
/// replay still needs.
#[test]
fn a_world_with_unsummarized_history_refuses_to_checkpoint() {
    let mut w = fixture(false);
    w.set_tick(Tick::new(4)).unwrap();
    // Without such history the same World folds.
    let mut folded = w.clone();
    folded.checkpoint(Tick::new(2)).unwrap();
    // The boundary is always behind the present.
    let mut forged = serde_json::to_value(&folded).unwrap();
    serde_json::from_value::<World>(forged.clone()).unwrap();
    forged["checkpoint"]["through_tick"] = json!(4);
    assert!(serde_json::from_value::<World>(forged).is_err());

    // History that arrives after a fold is still proven, and ends the folding.
    let mut later = folded.clone();
    later
        .register_capacity_pool(registration("register", 4, 7))
        .unwrap();
    later
        .apply_logistics(dispatch("first", 4, vec![claim(2)]))
        .unwrap();
    later.validate().unwrap();
    roundtrip(&later);
    later.set_tick(Tick::new(6)).unwrap();
    assert_eq!(
        later.checkpoint(Tick::new(5)).unwrap_err(),
        WorldError::ConfigurationLocked
    );
    roundtrip(&later);

    let mut registered = w.clone();
    registered
        .register_capacity_pool(registration("register", 4, 7))
        .unwrap();
    let before = registered.clone();
    assert_eq!(
        registered.checkpoint(Tick::new(2)).unwrap_err(),
        WorldError::ConfigurationLocked
    );
    assert_eq!(registered, before);

    let mut shipped = fixture(true);
    shipped.set_tick(Tick::new(4)).unwrap();
    shipped
        .apply_logistics(dispatch("first", 4, vec![claim(2)]))
        .unwrap();
    // Cargo history alone folds (slice 17d): the logistics baseline moves to
    // the boundary with the shipment still holding its capacity claim.
    shipped.set_tick(Tick::new(6)).unwrap();
    let segment = shipped.checkpoint(Tick::new(5)).unwrap();
    assert_eq!(segment.logistics_receipts.len(), 1);
    assert!(shipped.logistics_receipts().is_empty());
    shipped.validate().unwrap();
    roundtrip(&shipped);
}
