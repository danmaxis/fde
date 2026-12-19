use std::collections::BTreeMap;

use fde_core::{
    economy::{
        AccountId, AccountOwner, ContractEventKind, ContractId, Economy, EconomyError,
        RouteSummary, StockLocation,
    },
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig},
    resources::{Catalogue, ResourceDefinition},
    world::{ContractCommand, ContractInput, RouteAvailability, RouteEvidence, World, WorldError},
};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};

const PROVIDER: AccountId = AccountId(1);
const CUSTOMER: AccountId = AccountId(2);
const ESCROW: AccountId = AccountId(3);
const FOOD: ResourceId = ResourceId(2);
const MONEY: ResourceId = ResourceId(1);
const PROVIDER_OWNER: AccountOwner = AccountOwner::Organization(OrganizationId(1));
const CUSTOMER_OWNER: AccountOwner = AccountOwner::Organization(OrganizationId(2));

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

fn assemble(economy: Economy) -> World {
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
    economy.initialize(PROVIDER, FOOD, q(10), "stock").unwrap();
    economy.initialize(ESCROW, MONEY, q(10), "funds").unwrap();
    assemble(economy)
}

fn rebuild(economy: Economy, base: &World) -> World {
    World::new(
        base.tick(),
        base.people().clone(),
        economy,
        base.institutions().clone(),
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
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
            customer_by: CUSTOMER_OWNER,
            provider_by: PROVIDER_OWNER,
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

fn defer_as(
    label: &str,
    at: u64,
    contract: ContractId,
    by: AccountOwner,
    cause: &str,
) -> ContractInput {
    input(
        &format!("{label}-{at}"),
        at,
        ContractCommand::DeferPeriod {
            by,
            contract,
            cause: cause.into(),
        },
    )
}

fn defer(at: u64, contract: ContractId) -> ContractInput {
    defer_as("defer", at, contract, PROVIDER_OWNER, "port closed")
}

fn suspend(at: u64, contract: ContractId) -> ContractInput {
    input(
        &format!("suspend-{at}"),
        at,
        ContractCommand::Suspend {
            by: PROVIDER_OWNER,
            contract,
            cause: "audit".into(),
        },
    )
}

fn dispatch(at: u64, contract: ContractId) -> ContractInput {
    input(
        &format!("dispatch-{at}"),
        at,
        ContractCommand::DispatchPeriod {
            contract,
            evidence: evidence(),
        },
    )
}

fn balance(w: &World, account: AccountId, resource: ResourceId) -> (i64, i64, i64) {
    let b = w.economy().try_balance(account, resource).unwrap();
    (
        b.available.scaled(),
        b.reserved.scaled(),
        b.in_transit.scaled(),
    )
}

fn operations(w: &World, ledger: &[fde_core::economy::LedgerId]) -> Vec<String> {
    w.economy()
        .ledger
        .iter()
        .filter(|entry| ledger.contains(&entry.id))
        .map(|entry| entry.operation.clone())
        .collect()
}

fn roundtrip(w: &World) -> World {
    serde_json::from_value::<World>(serde_json::to_value(w).unwrap()).unwrap()
}

fn rewrite_field(
    value: &mut serde_json::Value,
    key: &str,
    f: &dyn Fn(&serde_json::Value) -> serde_json::Value,
) -> usize {
    let mut count = 0;
    match value {
        serde_json::Value::Object(map) => {
            for (name, child) in map.iter_mut() {
                if name == key {
                    *child = f(child);
                    count += 1;
                } else {
                    count += rewrite_field(child, key, f);
                }
            }
        }
        serde_json::Value::Array(items) => {
            for child in items {
                count += rewrite_field(child, key, f);
            }
        }
        _ => {}
    }
    count
}

fn arrive_latest(w: &mut World, at: u64, shipment: fde_core::economy::ShipmentId) {
    w.set_tick(Tick::new(at)).unwrap();
    w.apply_contract(input(
        &format!("arrive-{at}"),
        at,
        ContractCommand::Arrive { shipment },
    ))
    .unwrap();
}

#[test]
fn single_due_period_deferral_releases_holds_once_and_is_delivered_and_paid_later() {
    let mut w = world();
    let created = w.apply_contract(create()).unwrap();
    let contract = created.contract.unwrap();
    assert_eq!(balance(&w, PROVIDER, FOOD), (9, 1, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (9, 1, 0));

    w.set_tick(Tick::new(10)).unwrap();
    assert_eq!(w.due_contract_periods(), vec![contract]);
    let events_before = w.economy().contract_events.len();
    let receipt = w.apply_contract(defer(10, contract)).unwrap();
    assert_eq!(receipt.contract, Some(contract));
    assert_eq!(receipt.shipment, None);
    assert_eq!(receipt.reservation_ids, created.reservation_ids);
    assert_eq!(operations(&w, &receipt.ledger_ids), ["release", "release"]);
    assert!(receipt.shipment_events.is_empty());
    assert_eq!(receipt.contract_event_count, 1);
    assert_eq!(w.economy().contract_events.len(), events_before + 1);
    let event = w.economy().contract_events.last().unwrap();
    assert_eq!(event.kind, ContractEventKind::Arrears);
    assert_eq!(event.cause, "port closed");
    assert_eq!(
        receipt.parties,
        vec![
            (PROVIDER, PROVIDER_OWNER),
            (CUSTOMER, CUSTOMER_OWNER),
            (ESCROW, CUSTOMER_OWNER),
        ]
    );

    assert_eq!(balance(&w, PROVIDER, FOOD), (10, 0, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (10, 0, 0));
    assert_eq!(balance(&w, CUSTOMER, FOOD), (0, 0, 0));
    assert_eq!(balance(&w, PROVIDER, MONEY), (0, 0, 0));
    let state = &w.economy().contracts[&contract];
    assert!(state.active && !state.suspended && !state.failed);
    assert!(state.goods_reservation.is_none() && state.payment_reservation.is_none());
    assert!(state.pending_shipment.is_none());
    assert_eq!((state.arrears, state.next_period), (1, 2));
    assert!(w.due_contract_periods().is_empty());
    assert_eq!(roundtrip(&w), w);

    w.set_tick(Tick::new(20)).unwrap();
    assert_eq!(w.due_contract_periods(), vec![contract]);
    let shipment = w
        .apply_contract(dispatch(20, contract))
        .unwrap()
        .shipment
        .unwrap();
    assert_eq!(w.economy().shipments[&shipment].quantity, q(2));
    assert_eq!(
        w.economy().shipments[&shipment].contract_period_count,
        Some(2),
        "the deferred period is delivered once together with the current one"
    );
    arrive_latest(&mut w, 24, shipment);
    assert_eq!(balance(&w, CUSTOMER, FOOD), (2, 0, 0));
    assert_eq!(balance(&w, PROVIDER, MONEY), (2, 0, 0));
    let state = &w.economy().contracts[&contract];
    assert_eq!(state.arrears, 0);
    assert_eq!(state.last_paid_period, Some(2));
    assert_eq!(roundtrip(&w), w);
}

#[test]
fn multi_period_skip_counts_every_elapsed_period_and_preserves_existing_arrears() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();

    w.set_tick(Tick::new(35)).unwrap();
    let receipt = w.apply_contract(defer(35, contract)).unwrap();
    assert_eq!(receipt.contract_event_count, 1);
    let state = &w.economy().contracts[&contract];
    assert_eq!((state.arrears, state.next_period), (3, 4));
    assert_eq!(balance(&w, PROVIDER, FOOD), (10, 0, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (10, 0, 0));

    w.set_tick(Tick::new(55)).unwrap();
    w.apply_contract(defer(55, contract)).unwrap();
    let state = &w.economy().contracts[&contract];
    assert_eq!((state.arrears, state.next_period), (5, 6));
    assert_eq!(roundtrip(&w), w);

    w.set_tick(Tick::new(60)).unwrap();
    let shipment = w
        .apply_contract(dispatch(60, contract))
        .unwrap()
        .shipment
        .unwrap();
    assert_eq!(w.economy().shipments[&shipment].quantity, q(6));
    assert_eq!(
        w.economy().shipments[&shipment].contract_period_count,
        Some(6)
    );
    arrive_latest(&mut w, 64, shipment);
    assert_eq!(balance(&w, CUSTOMER, FOOD), (6, 0, 0));
    assert_eq!(balance(&w, PROVIDER, MONEY), (6, 0, 0));
    assert_eq!(w.economy().contracts[&contract].arrears, 0);
    assert_eq!(roundtrip(&w), w);
}

#[test]
fn repeated_due_deferrals_do_not_double_count_or_release_holds_twice() {
    let mut w = world();
    let created = w.apply_contract(create()).unwrap();
    let contract = created.contract.unwrap();
    for (index, at) in [10, 20, 30].into_iter().enumerate() {
        w.set_tick(Tick::new(at)).unwrap();
        let ledger_len = w.economy().ledger.len();
        let receipt = w.apply_contract(defer(at, contract)).unwrap();
        assert_eq!(receipt.contract_event_count, 1);
        if index == 0 {
            assert_eq!(receipt.reservation_ids, created.reservation_ids);
            assert_eq!(w.economy().ledger.len(), ledger_len + 2);
        } else {
            assert!(
                receipt.reservation_ids.is_empty() && receipt.ledger_ids.is_empty(),
                "no standing hold exists to release again"
            );
            assert_eq!(w.economy().ledger.len(), ledger_len);
        }
        let state = &w.economy().contracts[&contract];
        assert_eq!(state.arrears, index as u64 + 1);
        assert_eq!(state.next_period, index as u64 + 2);
        assert_eq!(roundtrip(&w), w);
    }
    assert_eq!(balance(&w, PROVIDER, FOOD), (10, 0, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (10, 0, 0));
    assert_eq!(balance(&w, CUSTOMER, FOOD), (0, 0, 0));
    assert_eq!(balance(&w, PROVIDER, MONEY), (0, 0, 0));

    w.set_tick(Tick::new(40)).unwrap();
    let shipment = w
        .apply_contract(dispatch(40, contract))
        .unwrap()
        .shipment
        .unwrap();
    assert_eq!(w.economy().shipments[&shipment].quantity, q(4));
    arrive_latest(&mut w, 44, shipment);
    assert_eq!(balance(&w, CUSTOMER, FOOD), (4, 0, 0));
    assert_eq!(balance(&w, PROVIDER, MONEY), (4, 0, 0));
    assert_eq!(w.economy().contracts[&contract].arrears, 0);
}

#[test]
fn early_repeated_unauthorized_malformed_inactive_pending_and_local_deferrals_reject_atomically() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();

    w.set_tick(Tick::new(5)).unwrap();
    let before = w.clone();
    assert!(w.apply_contract(defer(5, contract)).is_err());
    assert_eq!(w, before);

    w.set_tick(Tick::new(10)).unwrap();
    let before = w.clone();
    assert!(
        w.apply_contract(defer_as(
            "customer",
            10,
            contract,
            CUSTOMER_OWNER,
            "port closed"
        ))
        .is_err(),
        "the customer does not control the provider account"
    );
    assert_eq!(w, before);
    for cause in ["", "   "] {
        assert!(
            w.apply_contract(defer_as("blank", 10, contract, PROVIDER_OWNER, cause))
                .is_err()
        );
        assert_eq!(w, before);
    }
    let mut wrong_clock = defer(10, contract);
    wrong_clock.observed_at = Tick::new(9);
    assert!(w.apply_contract(wrong_clock).is_err());
    assert_eq!(w, before);
    let mut blank_source = defer(10, contract);
    blank_source.source = " ".into();
    assert!(w.apply_contract(blank_source).is_err());
    assert_eq!(w, before);
    assert!(w.apply_contract(defer(10, ContractId(999))).is_err());
    assert_eq!(w, before);

    w.apply_contract(defer(10, contract)).unwrap();
    let deferred = w.clone();
    assert!(
        w.apply_contract(defer_as("again", 10, contract, PROVIDER_OWNER, "again"))
            .is_err()
    );
    w.set_tick(Tick::new(19)).unwrap();
    let deferred = {
        let mut next = deferred;
        next.set_tick(Tick::new(19)).unwrap();
        next
    };
    assert!(
        w.apply_contract(defer_as("again", 19, contract, PROVIDER_OWNER, "again"))
            .is_err()
    );
    assert_eq!(w, deferred);

    let mut suspended = world();
    let contract = suspended
        .apply_contract(create())
        .unwrap()
        .contract
        .unwrap();
    suspended.set_tick(Tick::new(10)).unwrap();
    suspended.apply_contract(suspend(10, contract)).unwrap();
    let before = suspended.clone();
    assert!(suspended.apply_contract(defer(10, contract)).is_err());
    assert_eq!(suspended, before);

    let mut pending = world();
    let contract = pending.apply_contract(create()).unwrap().contract.unwrap();
    pending.set_tick(Tick::new(10)).unwrap();
    let shipment = pending
        .apply_contract(dispatch(10, contract))
        .unwrap()
        .shipment
        .unwrap();
    pending.set_tick(Tick::new(20)).unwrap();
    let before = pending.clone();
    assert!(pending.apply_contract(defer(20, contract)).is_err());
    assert_eq!(pending, before);
    assert_eq!(
        pending.economy().contracts[&contract].pending_shipment,
        Some(shipment)
    );

    let base = world();
    let mut economy = base.economy().clone();
    let local = economy
        .create_account(PROVIDER_OWNER, Some(StockLocation(2)))
        .unwrap();
    economy
        .initialize(local, FOOD, q(2), "local-stock")
        .unwrap();
    economy
        .initialize(CUSTOMER, MONEY, q(2), "local-funds")
        .unwrap();
    let local_contract = economy
        .create_contract(CUSTOMER, local, FOOD, MONEY, q(1), q(1), 10, Tick::ZERO)
        .unwrap();
    let mut w = rebuild(economy, &base);
    w.set_tick(Tick::new(10)).unwrap();
    let before = w.clone();
    assert_eq!(
        w.apply_contract(defer(10, local_contract)),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(w, before);
}

#[test]
fn late_retries_replay_the_original_receipt_and_changed_payloads_conflict() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let deferred = w.apply_contract(defer(10, contract)).unwrap();
    assert_eq!(deferred.sequence, 2);

    w.set_tick(Tick::new(40)).unwrap();
    let before = w.clone();
    assert_eq!(w.apply_contract(defer(10, contract)), Ok(deferred.clone()));
    assert_eq!(w, before);

    let mut changed_proof = defer(10, contract);
    changed_proof.proof = "different".into();
    assert_eq!(
        w.apply_contract(changed_proof),
        Err(WorldError::ConflictingInput)
    );
    let mut changed_cause = defer(10, contract);
    if let ContractCommand::DeferPeriod { cause, .. } = &mut changed_cause.command {
        *cause = "rewritten".into();
    }
    assert_eq!(
        w.apply_contract(changed_cause),
        Err(WorldError::ConflictingInput)
    );
    let mut changed_by = defer(10, contract);
    if let ContractCommand::DeferPeriod { by, .. } = &mut changed_by.command {
        *by = CUSTOMER_OWNER;
    }
    assert_eq!(
        w.apply_contract(changed_by),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(w, before);

    let later = w.apply_contract(defer(40, contract)).unwrap();
    assert_eq!(later.sequence, 3);
    assert_eq!(w.contract_receipts().len(), 3);
    let state = &w.economy().contracts[&contract];
    assert_eq!((state.arrears, state.next_period), (4, 5));
    assert_eq!(roundtrip(&w), w);
}

#[test]
fn serialized_deferral_restores_exactly_and_forged_receipts_or_state_are_rejected() {
    let mut w = world();
    let created = w.apply_contract(create()).unwrap();
    let contract = created.contract.unwrap();
    w.set_tick(Tick::new(20)).unwrap();
    let deferred = w.apply_contract(defer(20, contract)).unwrap();
    assert_eq!(deferred.reservation_ids, created.reservation_ids);
    assert_eq!(w.economy().contracts[&contract].arrears, 2);
    let snapshot = serde_json::to_value(&w).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(snapshot.clone()).unwrap(),
        w
    );
    let honest = w.institutions().history[deferred.phase_history_index].clone();

    let mut forged = snapshot.clone();
    forged["contract_journal"]["receipts"][1]["reservation_ids"] = serde_json::json!([]);
    let ids = serde_json::to_string(&deferred.reservation_ids).unwrap();
    let replaced = honest.replace(
        &format!("\"reservation_ids\":{ids}"),
        "\"reservation_ids\":[]",
    );
    assert_ne!(replaced, honest);
    forged["institutions"]["history"][deferred.phase_history_index] = serde_json::json!(replaced);
    assert!(serde_json::from_value::<World>(forged).is_err());

    let mut forged = snapshot.clone();
    forged["contract_journal"]["receipts"][1]["input"]["command"]["cause"] =
        serde_json::json!("rewritten");
    assert_ne!(forged, snapshot);
    assert!(serde_json::from_value::<World>(forged).is_err());

    let mut forged = snapshot.clone();
    forged["contract_journal"]["receipts"][1]["contract_event_count"] = serde_json::json!(0);
    let replaced = honest.replace("\"contract_event_count\":1", "\"contract_event_count\":0");
    assert_ne!(replaced, honest);
    forged["institutions"]["history"][deferred.phase_history_index] = serde_json::json!(replaced);
    assert!(serde_json::from_value::<World>(forged).is_err());

    for delta in [-1_i64, 1] {
        let mut forged = snapshot.clone();
        let touched = rewrite_field(&mut forged["economy"]["contracts"], "arrears", &|old| {
            serde_json::json!(old.as_i64().unwrap() + delta)
        });
        assert_eq!(touched, 1);
        assert!(serde_json::from_value::<World>(forged).is_err());
    }

    let mut forged = snapshot.clone();
    let consumed = serde_json::to_value(deferred.reservation_ids[0]).unwrap();
    let touched = rewrite_field(
        &mut forged["economy"]["contracts"],
        "goods_reservation",
        &|_| consumed.clone(),
    );
    assert_eq!(touched, 1);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn deferral_due_cursor_overflow_rolls_back_all_released_holds() {
    let mut w = world();
    let mut request = create();
    if let ContractCommand::CreateRemote { period_ticks, .. } = &mut request.command {
        *period_ticks = 1;
    }
    let contract = w.apply_contract(request).unwrap().contract.unwrap();
    w.set_tick(Tick::new(u64::MAX)).unwrap();
    let before = w.clone();
    assert_eq!(
        w.apply_contract(defer(u64::MAX, contract)),
        Err(WorldError::Economy(EconomyError::Overflow))
    );
    assert_eq!(w, before);
    assert_eq!(balance(&w, PROVIDER, FOOD), (9, 1, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (9, 1, 0));
    let state = &w.economy().contracts[&contract];
    assert!(state.goods_reservation.is_some() && state.payment_reservation.is_some());
    assert_eq!((state.arrears, state.next_period), (0, 1));
    assert_eq!(w.contract_receipts().len(), 1);
}
