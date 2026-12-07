//! Slice 17d (ADR-0007): the contract journal and the logistics store fold
//! with the ledger. Their validators already start from an imported baseline;
//! a checkpoint moves that baseline to the boundary, drops the receipts it now
//! covers and hands them, with the baseline they started from, to the archive.
use std::collections::BTreeMap;

use fde_core::{
    economy::{
        AccountId, AccountOwner, ContractId, Economy, RouteSummary, ShipmentId, StockLocation,
        TariffSettlement,
    },
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig},
    resources::{Catalogue, ResourceDefinition},
    world::{
        ContractCommand, ContractInput, HistorySegment, LogisticsCommand, LogisticsInput,
        RouteAvailability, RouteEvidence, World, WorldError,
    },
};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const PROVIDER: AccountId = AccountId(1);
const CUSTOMER: AccountId = AccountId(2);
const ESCROW: AccountId = AccountId(3);
const FOOD: ResourceId = ResourceId(2);
const MONEY: ResourceId = ResourceId(1);

fn q(value: i64) -> Quantity {
    Quantity::from_scaled(value).unwrap()
}

fn evidence() -> RouteEvidence {
    RouteEvidence {
        route: RouteSummary {
            locations: vec![StockLocation(1), StockLocation(2)],
            duration: 4,
            capacity: q(10),
            risk: 0,
            maximum_accepted_risk: 10,
        },
        claims: vec![],
        availability: RouteAvailability::Open,
        expires_at: Tick::new(100),
    }
}

fn world() -> World {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(MONEY, "credits"), (FOOD, "food")] {
        let mut resource = ResourceDefinition::stock(id, name, "goods", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    for (org, location) in [(1, 1), (2, 2), (2, 1)] {
        economy
            .create_account(
                AccountOwner::Organization(OrganizationId(org)),
                Some(StockLocation(location)),
            )
            .unwrap();
    }
    economy.initialize(PROVIDER, FOOD, q(4), "stock").unwrap();
    economy.initialize(ESCROW, MONEY, q(2), "funds").unwrap();
    let organizations = [1, 2].map(|id| {
        Organization::new(
            OrganizationId(id),
            format!("Organization {id}"),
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

fn input(id: &str, at: u64, command: ContractCommand) -> ContractInput {
    ContractInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

fn create() -> ContractInput {
    input(
        "create",
        0,
        ContractCommand::CreateRemote {
            customer_by: AccountOwner::Organization(OrganizationId(2)),
            provider_by: AccountOwner::Organization(OrganizationId(1)),
            customer: CUSTOMER,
            provider: PROVIDER,
            escrow: ESCROW,
            resource: FOOD,
            payment_resource: MONEY,
            quantity_per_period: q(1),
            wage_per_period: q(1),
            period_ticks: 10,
            evidence: evidence(),
            late: None,
        },
    )
}

fn cargo(id: &str, at: u64) -> LogisticsInput {
    LogisticsInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command: LogisticsCommand::Dispatch {
            by: AccountOwner::Organization(OrganizationId(1)),
            from: PROVIDER,
            to: CUSTOMER,
            resource: FOOD,
            quantity: q(1),
            evidence: evidence(),
            tariff: TariffSettlement {
                payer: PROVIDER,
                recipient: ESCROW,
                resource: MONEY,
                amount: Quantity::ZERO,
            },
        },
    }
}

fn land(id: &str, at: u64, shipment: ShipmentId) -> LogisticsInput {
    LogisticsInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command: LogisticsCommand::Arrive { shipment },
    }
}

fn dispatch(id: &str, at: u64) -> ContractInput {
    input(
        id,
        at,
        ContractCommand::DispatchPeriod {
            contract: ContractId(1),
            evidence: evidence(),
        },
    )
}

fn arrive(id: &str, at: u64, shipment: u64) -> ContractInput {
    input(
        id,
        at,
        ContractCommand::Arrive {
            shipment: ShipmentId(shipment),
        },
    )
}

/// The world's whole story, one step at a time: a recurring contract over two
/// periods with ordinary cargo travelling beside it.
const STEPS: usize = 8;
fn step(w: &mut World, index: usize) {
    match index {
        0 => {
            w.apply_contract(create()).unwrap();
            w.apply_logistics(cargo("cargo-1", 0)).unwrap();
        }
        1 => {
            w.set_tick(Tick::new(4)).unwrap();
            w.apply_logistics(land("land-1", 4, ShipmentId(1))).unwrap();
        }
        2 => {
            w.set_tick(Tick::new(10)).unwrap();
            w.apply_contract(dispatch("dispatch-1", 10)).unwrap();
        }
        3 => {
            w.set_tick(Tick::new(12)).unwrap();
            w.apply_logistics(cargo("cargo-2", 12)).unwrap();
        }
        4 => {
            w.set_tick(Tick::new(14)).unwrap();
            w.apply_contract(arrive("arrive-1", 14, 2)).unwrap();
        }
        5 => {
            w.set_tick(Tick::new(16)).unwrap();
            w.apply_logistics(land("land-2", 16, ShipmentId(3)))
                .unwrap();
        }
        6 => {
            w.set_tick(Tick::new(20)).unwrap();
            w.apply_contract(dispatch("dispatch-2", 20)).unwrap();
        }
        _ => {
            w.set_tick(Tick::new(24)).unwrap();
            w.apply_contract(arrive("arrive-2", 24, 4)).unwrap();
        }
    }
}

fn after(steps: usize) -> World {
    let mut w = world();
    for index in 0..steps {
        step(&mut w, index);
    }
    w
}

fn value(w: &World) -> Value {
    serde_json::to_value(w).unwrap()
}

fn load(v: &Value) -> Result<World, serde_json::Error> {
    serde_json::from_value(v.clone())
}

fn prepend(rows: &mut Value, folded: &Value) {
    let mut all = folded.as_array().unwrap().clone();
    all.extend(rows.as_array().unwrap().iter().cloned());
    *rows = Value::Array(all);
}

/// The folded World with one segment put back in front.
fn rejoin(mut w: Value, segment: &HistorySegment) -> Value {
    let s = serde_json::to_value(segment).unwrap();
    prepend(&mut w["economy"]["ledger"], &s["ledger"]);
    for (store, receipts, bootstrap) in [
        (
            "contract_journal",
            "contract_receipts",
            "contract_bootstrap",
        ),
        ("logistics", "logistics_receipts", "logistics_bootstrap"),
    ] {
        prepend(&mut w[store]["receipts"], &s[receipts]);
        if !s[bootstrap].is_null() {
            w[store]["bootstrap"] = s[bootstrap].clone();
        }
    }
    w
}

/// What a World that never folded does not carry.
fn drop_summaries(mut w: Value, schema: &Value) -> Value {
    w.as_object_mut().unwrap().remove("checkpoint");
    w["economy"].as_object_mut().unwrap().remove("opening");
    w["production_journal"]
        .as_object_mut()
        .unwrap()
        .remove("opening");
    for store in ["contract_journal", "logistics"] {
        w[store].as_object_mut().unwrap().remove("folded");
    }
    w["logistics"].as_object_mut().unwrap().remove("last_phase");
    w["schema_version"] = schema.clone();
    w
}

#[test]
fn contracts_and_cargo_fold_at_the_boundary_and_go_on_unchanged() {
    // At tick 14, before the first arrival: a contract shipment and ordinary
    // cargo are both on the road across the boundary.
    let mut plain = after(4);
    plain.set_tick(Tick::new(14)).unwrap();
    let mut folded = plain.clone();
    let segment = folded.checkpoint(Tick::new(13)).unwrap();
    assert_eq!(segment.contract_receipts.len(), 2);
    assert_eq!(segment.logistics_receipts.len(), 3);
    assert!(folded.contract_receipts().is_empty());
    assert!(folded.logistics_receipts().is_empty());
    assert!(folded.economy().ledger.is_empty());
    folded.validate().unwrap();
    assert_eq!(load(&value(&folded)).unwrap(), folded);
    // Nothing is lost: the segment put back gives the World that never folded.
    let schema = value(&plain)["schema_version"].clone();
    assert_eq!(
        drop_summaries(rejoin(value(&folded), &segment), &schema),
        value(&plain)
    );

    // Both go on through the same commands to the same end.
    for index in 4..STEPS {
        step(&mut plain, index);
        step(&mut folded, index);
    }
    assert_eq!(folded.contract_receipts(), &plain.contract_receipts()[2..]);
    assert_eq!(
        folded.logistics_receipts(),
        &plain.logistics_receipts()[3..]
    );
    assert_eq!(folded.contract_receipts().last().unwrap().sequence, 5);
    let economy = |w: &World| {
        let mut economy = value(w)["economy"].clone();
        economy.as_object_mut().unwrap().remove("ledger");
        economy.as_object_mut().unwrap().remove("opening");
        economy
    };
    assert_eq!(economy(&folded), economy(&plain));
    assert_eq!(
        drop_summaries(rejoin(value(&folded), &segment), &schema),
        value(&plain)
    );
    assert_eq!(load(&value(&folded)).unwrap(), folded);

    // A second fold continues the first, and two folds leave what one leaves.
    let mut once = plain.clone();
    let whole = once.checkpoint(Tick::new(20)).unwrap();
    let second = folded.checkpoint(Tick::new(20)).unwrap();
    assert_eq!(
        (
            whole.contract_receipts.len(),
            second.contract_receipts.len()
        ),
        (4, 2)
    );
    let mut twice = value(&folded);
    assert_eq!(twice["checkpoint"]["sequence"], 2);
    twice["checkpoint"]["sequence"] = json!(1);
    assert_eq!(twice, value(&once));
    assert_eq!(
        drop_summaries(rejoin(rejoin(value(&folded), &second), &segment), &schema),
        value(&plain)
    );
}

#[test]
fn a_resend_from_before_the_boundary_is_refused_not_redone() {
    let mut w = after(5);
    let before = w.clone();
    assert_eq!(
        w.apply_contract(create()).unwrap(),
        w.contract_receipts()[0]
    );
    w.checkpoint(Tick::new(13)).unwrap();
    let folded = w.clone();
    assert_eq!(
        w.apply_contract(create()),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(
        w.apply_logistics(cargo("cargo-1", 0)),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(w, folded);
    // An input inside the window is still answered from its receipt.
    assert_eq!(
        w.apply_contract(arrive("arrive-1", 14, 2)).unwrap(),
        *before.contract_receipts().last().unwrap()
    );
    assert_eq!(w, folded);
}

#[test]
fn a_forged_baseline_or_a_moved_receipt_is_rejected() {
    // After step 5 a contract receipt and a cargo receipt are kept.
    let mut w = after(6);
    let segment = w.checkpoint(Tick::new(13)).unwrap();
    assert_eq!(
        (w.contract_receipts().len(), w.logistics_receipts().len()),
        (1, 1)
    );
    let good = value(&w);
    load(&good).expect("the honest state loads");
    let s = serde_json::to_value(&segment).unwrap();
    let reject = |name: &str, forge: &dyn Fn(&mut Value)| {
        let mut forged = good.clone();
        forge(&mut forged);
        assert_ne!(forged, good, "{name}: the forgery changed nothing");
        assert!(load(&forged).is_err(), "{name} was accepted");
    };
    let bump = |value: &mut Value, by: i64| {
        *value = json!(value.as_i64().expect("a number") + by);
    };
    for store in ["contract_journal", "logistics"] {
        reject(&format!("{store}: a folded count that skips"), &|v| {
            bump(&mut v[store]["folded"], 1)
        });
        reject(&format!("{store}: a folded count forgotten"), &|v| {
            v[store].as_object_mut().unwrap().remove("folded");
        });
        reject(
            &format!("{store}: a kept receipt passed off as folded"),
            &|v| {
                v[store]["receipts"].as_array_mut().unwrap().remove(0);
            },
        );
        reject(&format!("{store}: a baseline in the future"), &|v| {
            v[store]["bootstrap"]["tick"] = v["tick"].clone();
            bump(&mut v[store]["bootstrap"]["tick"], 1);
        });
    }
    reject("a folded contract receipt put back", &|v| {
        let row = s["contract_receipts"].as_array().unwrap().last().unwrap();
        v["contract_journal"]["receipts"]
            .as_array_mut()
            .unwrap()
            .insert(0, row.clone());
    });
    reject("a folded cargo receipt put back", &|v| {
        let row = s["logistics_receipts"].as_array().unwrap().last().unwrap();
        v["logistics"]["receipts"]
            .as_array_mut()
            .unwrap()
            .insert(0, row.clone());
    });
    for by in [-1, 1] {
        reject("contract events at the boundary miscounted", &|v| {
            bump(
                &mut v["contract_journal"]["bootstrap"]["contract_event_boundary"],
                by,
            )
        });
        reject("shipment events at the boundary miscounted", &|v| {
            bump(&mut v["logistics"]["bootstrap"]["event_boundary"], by)
        });
        reject("the last folded phase moved", &|v| {
            bump(&mut v["logistics"]["last_phase"], by)
        });
    }
    reject("the last folded phase forgotten", &|v| {
        v["logistics"].as_object_mut().unwrap().remove("last_phase");
    });
    reject("a contract on other terms at the boundary", &|v| {
        bump(
            &mut v["contract_journal"]["bootstrap"]["contracts"]["1"]["wage_per_period"],
            1000,
        )
    });
    reject("a contract missing at the boundary", &|v| {
        v["contract_journal"]["bootstrap"]["contracts"]
            .as_object_mut()
            .unwrap()
            .remove("1");
    });
    reject("a hold missing at the boundary", &|v| {
        let holds = v["contract_journal"]["bootstrap"]["reservations"]
            .as_object_mut()
            .unwrap();
        let id = holds.keys().next().unwrap().clone();
        holds.remove(&id);
    });
    reject("a hold nobody owns at the boundary", &|v| {
        let holds = v["contract_journal"]["bootstrap"]["reservations"]
            .as_object_mut()
            .unwrap();
        let id = holds.keys().next().unwrap().clone();
        let mut hold = holds[&id].clone();
        hold["id"] = json!(99);
        holds.insert("99".into(), hold);
    });
    reject("cargo that was not on the road at the boundary", &|v| {
        v["logistics"]["bootstrap"]["shipments"]
            .as_object_mut()
            .unwrap()
            .remove("3");
    });
    reject("more cargo on the road at the boundary", &|v| {
        bump(
            &mut v["logistics"]["bootstrap"]["shipments"]["3"]["quantity"],
            1000,
        )
    });
}

/// With no receipt kept, only the baselines' own rules stand guard.
#[test]
fn a_baseline_with_nothing_kept_is_still_checked() {
    let mut w = after(4);
    w.set_tick(Tick::new(14)).unwrap();
    w.checkpoint(Tick::new(13)).unwrap();
    let good = value(&w);
    load(&good).unwrap();
    let reject = |name: &str, forge: &dyn Fn(&mut Value)| {
        let mut forged = good.clone();
        forge(&mut forged);
        assert_ne!(forged, good, "{name}: the forgery changed nothing");
        assert!(load(&forged).is_err(), "{name} was accepted");
    };
    for store in ["contract_journal", "logistics"] {
        reject(&format!("{store}: a baseline after the boundary"), &|v| {
            v[store]["bootstrap"]["tick"] = json!(14)
        });
    }
    reject("a last folded phase that is no phase", &|v| {
        v["logistics"]["last_phase"] = json!(10_000)
    });

    // The boundary cannot move over a kept receipt of either store.
    for (steps, kept_at) in [(5, 14), (6, 16)] {
        let mut w = after(steps);
        w.checkpoint(Tick::new(13)).unwrap();
        if steps == 6 {
            // Leave only the cargo receipt of tick 16 behind the forgery.
            w.set_tick(Tick::new(17)).unwrap();
            w.checkpoint(Tick::new(15)).unwrap();
            assert!(w.contract_receipts().is_empty());
            assert_eq!(w.logistics_receipts().len(), 1);
        }
        w.set_tick(Tick::new(18)).unwrap();
        let mut forged = value(&w);
        load(&forged).unwrap();
        forged["checkpoint"]["through_tick"] = json!(kept_at);
        assert!(load(&forged).is_err(), "boundary moved to {kept_at}");
    }
}
