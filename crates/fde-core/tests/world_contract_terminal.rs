use std::collections::BTreeMap;

use fde_core::{
    economy::{
        AccountId, AccountOwner, ContractEventKind, ContractId, Economy, EconomyError,
        RouteSummary, ShipmentEventKind, ShipmentId, ShipmentStatus, StockLocation,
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
const FAIL_CAUSE: &str = "provider default";

#[derive(Clone, Copy, Debug)]
enum Kind {
    Cancel,
    Fail,
}

const KINDS: [Kind; 2] = [Kind::Cancel, Kind::Fail];

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::Cancel => "cancel",
            Kind::Fail => "fail",
        }
    }

    fn other(self) -> Kind {
        match self {
            Kind::Cancel => Kind::Fail,
            Kind::Fail => Kind::Cancel,
        }
    }

    fn cause(self) -> &'static str {
        match self {
            Kind::Cancel => "contract_cancelled",
            Kind::Fail => FAIL_CAUSE,
        }
    }

    fn event(self) -> ContractEventKind {
        match self {
            Kind::Cancel => ContractEventKind::Cancelled,
            Kind::Fail => ContractEventKind::Failed,
        }
    }
}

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

fn create_with_period(period_ticks: u64) -> ContractInput {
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
            period_ticks,
            evidence: evidence(),
            late: None,
        },
    )
}

fn create() -> ContractInput {
    create_with_period(10)
}

fn terminal_with(
    kind: Kind,
    id: &str,
    at: u64,
    contract: ContractId,
    by: AccountOwner,
) -> ContractInput {
    let command = match kind {
        Kind::Cancel => ContractCommand::Cancel { by, contract },
        Kind::Fail => ContractCommand::Fail {
            by,
            contract,
            cause: FAIL_CAUSE.into(),
        },
    };
    input(id, at, command)
}

fn terminal(kind: Kind, at: u64, contract: ContractId) -> ContractInput {
    terminal_with(
        kind,
        &format!("{}-{at}", kind.label()),
        at,
        contract,
        PROVIDER_OWNER,
    )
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

fn resume(at: u64, contract: ContractId) -> ContractInput {
    input(
        &format!("resume-{at}"),
        at,
        ContractCommand::Resume {
            by: PROVIDER_OWNER,
            contract,
        },
    )
}

fn defer(at: u64, contract: ContractId) -> ContractInput {
    input(
        &format!("defer-{at}"),
        at,
        ContractCommand::DeferPeriod {
            by: PROVIDER_OWNER,
            contract,
            cause: "port closed".into(),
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

fn arrive(w: &mut World, at: u64, shipment: ShipmentId) {
    w.set_tick(Tick::new(at)).unwrap();
    w.apply_contract(input(
        &format!("arrive-{at}"),
        at,
        ContractCommand::Arrive { shipment },
    ))
    .unwrap();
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

fn tail_kinds(w: &World, count: usize) -> Vec<ContractEventKind> {
    let kinds: Vec<_> = w
        .economy()
        .contract_events
        .iter()
        .map(|event| event.kind)
        .collect();
    kinds[kinds.len() - count..].to_vec()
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

fn assert_terminal_state(w: &World, contract: ContractId, kind: Kind) {
    let state = &w.economy().contracts[&contract];
    assert!(!state.active && !state.suspended);
    assert_eq!(state.failed, matches!(kind, Kind::Fail));
    assert_eq!(
        state.failure_cause.as_deref(),
        match kind {
            Kind::Cancel => None,
            Kind::Fail => Some(FAIL_CAUSE),
        }
    );
    assert!(state.goods_reservation.is_none() && state.payment_reservation.is_none());
    assert!(state.pending_shipment.is_none());
    let event = w.economy().contract_events.last().unwrap();
    assert_eq!(
        (event.kind, event.cause.as_str()),
        (kind.event(), kind.cause())
    );
}

fn assert_inert(w: &mut World, contract: ContractId, at: u64) {
    w.set_tick(Tick::new(at)).unwrap();
    assert!(w.due_contract_periods().is_empty());
    assert!(w.due_contract_arrivals().is_empty());
    let before = w.clone();
    for request in [
        dispatch(at, contract),
        resume(at, contract),
        suspend(at, contract),
        defer(at, contract),
        terminal_with(Kind::Cancel, "late-cancel", at, contract, PROVIDER_OWNER),
        terminal_with(Kind::Fail, "late-fail", at, contract, PROVIDER_OWNER),
    ] {
        assert!(w.apply_contract(request).is_err());
        assert_eq!(*w, before);
    }
}

#[test]
fn pre_due_terminal_releases_standing_holds_and_records_only_the_terminal_event() {
    for kind in KINDS {
        let mut w = world();
        let created = w.apply_contract(create()).unwrap();
        let contract = created.contract.unwrap();
        assert_eq!(balance(&w, PROVIDER, FOOD), (9, 1, 0));
        assert_eq!(balance(&w, ESCROW, MONEY), (9, 1, 0));
        w.set_tick(Tick::new(5)).unwrap();
        let events_before = w.economy().contract_events.len();
        let receipt = w.apply_contract(terminal(kind, 5, contract)).unwrap();
        assert_eq!(receipt.contract, Some(contract));
        assert_eq!(receipt.shipment, None);
        assert_eq!(receipt.reservation_ids, created.reservation_ids);
        assert_eq!(operations(&w, &receipt.ledger_ids), ["release", "release"]);
        assert!(receipt.shipment_events.is_empty());
        assert_eq!(receipt.contract_event_count, 1);
        assert_eq!(
            receipt.parties,
            vec![
                (PROVIDER, PROVIDER_OWNER),
                (CUSTOMER, CUSTOMER_OWNER),
                (ESCROW, CUSTOMER_OWNER),
            ]
        );
        assert_eq!(w.economy().contract_events.len(), events_before + 1);
        assert_terminal_state(&w, contract, kind);
        let state = &w.economy().contracts[&contract];
        assert_eq!((state.arrears, state.next_period), (0, 1));
        assert_eq!(state.last_paid_period, None);
        assert_eq!(balance(&w, PROVIDER, FOOD), (10, 0, 0));
        assert_eq!(balance(&w, ESCROW, MONEY), (10, 0, 0));
        assert_eq!(balance(&w, CUSTOMER, FOOD), (0, 0, 0));
        assert_eq!(balance(&w, PROVIDER, MONEY), (0, 0, 0));
        assert_eq!(roundtrip(&w), w);
        assert_inert(&mut w, contract, 50);
        assert_eq!(roundtrip(&w), w);
    }
}

#[test]
fn suspended_terminal_keeps_recorded_arrears_and_accrues_nothing_for_the_suspension() {
    for kind in KINDS {
        let mut w = world();
        let contract = w.apply_contract(create()).unwrap().contract.unwrap();
        w.set_tick(Tick::new(10)).unwrap();
        w.apply_contract(suspend(10, contract)).unwrap();
        let suspended = w.economy().contracts[&contract].clone();
        assert!(suspended.suspended);
        assert_eq!((suspended.arrears, suspended.next_period), (1, 2));
        w.set_tick(Tick::new(45)).unwrap();
        let ledger_len = w.economy().ledger.len();
        let events_before = w.economy().contract_events.len();
        let receipt = w.apply_contract(terminal(kind, 45, contract)).unwrap();
        assert_eq!(receipt.shipment, None);
        assert!(receipt.reservation_ids.is_empty() && receipt.ledger_ids.is_empty());
        assert!(receipt.shipment_events.is_empty());
        assert_eq!(receipt.contract_event_count, 1);
        assert_eq!(w.economy().ledger.len(), ledger_len);
        assert_eq!(w.economy().contract_events.len(), events_before + 1);
        assert_terminal_state(&w, contract, kind);
        let state = &w.economy().contracts[&contract];
        assert_eq!(
            (state.arrears, state.next_period, state.last_paid_period),
            (1, 2, suspended.last_paid_period),
            "suspended intervals are neither accrued nor erased"
        );
        assert_eq!(balance(&w, PROVIDER, FOOD), (10, 0, 0));
        assert_eq!(balance(&w, ESCROW, MONEY), (10, 0, 0));
        assert_eq!(roundtrip(&w), w);
        assert_inert(&mut w, contract, 60);
    }
}

#[test]
fn active_terminal_with_late_pending_cargo_retains_every_owed_period_exactly_once() {
    for kind in KINDS {
        let mut w = world();
        let contract = w.apply_contract(create()).unwrap().contract.unwrap();
        w.set_tick(Tick::new(10)).unwrap();
        let shipment = w
            .apply_contract(dispatch(10, contract))
            .unwrap()
            .shipment
            .unwrap();
        assert_eq!(
            w.economy().shipments[&shipment].status,
            ShipmentStatus::InTransit
        );
        w.set_tick(Tick::new(35)).unwrap();
        let events_before = w.economy().contract_events.len();
        let receipt = w.apply_contract(terminal(kind, 35, contract)).unwrap();
        assert_eq!(receipt.shipment, Some(shipment));
        assert_eq!(receipt.reservation_ids.len(), 1);
        assert_eq!(
            operations(&w, &receipt.ledger_ids),
            ["shipment_cancel", "release"]
        );
        assert_eq!(receipt.shipment_events.len(), 1);
        let cancelled = w
            .economy()
            .shipment_events
            .iter()
            .find(|event| event.id == receipt.shipment_events[0])
            .unwrap();
        assert_eq!(cancelled.kind, ShipmentEventKind::Cancelled);
        assert_eq!(cancelled.cause, kind.cause());
        assert_eq!(receipt.contract_event_count, 3);
        assert_eq!(w.economy().contract_events.len(), events_before + 3);
        assert_eq!(
            tail_kinds(&w, 3),
            [
                ContractEventKind::Arrears,
                ContractEventKind::Arrears,
                kind.event()
            ],
            "cargo cancellation span, later elapsed periods, then the terminal event"
        );
        assert_terminal_state(&w, contract, kind);
        let state = &w.economy().contracts[&contract];
        assert_eq!((state.arrears, state.next_period), (3, 4));
        assert_eq!(
            w.economy().shipments[&shipment].status,
            ShipmentStatus::Cancelled
        );
        assert_eq!(balance(&w, PROVIDER, FOOD), (10, 0, 0));
        assert_eq!(balance(&w, ESCROW, MONEY), (10, 0, 0));
        assert_eq!(balance(&w, CUSTOMER, FOOD), (0, 0, 0));
        assert_eq!(balance(&w, PROVIDER, MONEY), (0, 0, 0));
        assert_eq!(w.economy().delivery_trust(PROVIDER, CUSTOMER), None);
        assert_eq!(roundtrip(&w), w);
        let before = w.clone();
        w.set_tick(Tick::new(39)).unwrap();
        assert!(
            w.apply_contract(input(
                "late-arrival",
                39,
                ContractCommand::Arrive { shipment }
            ))
            .is_err()
        );
        assert_inert(&mut w, contract, 60);
        assert_eq!(w.economy().contracts, before.economy().contracts);
    }
}

#[test]
fn terminal_preserves_paid_history_and_blocks_all_later_activity() {
    for kind in KINDS {
        let mut w = world();
        let contract = w.apply_contract(create()).unwrap().contract.unwrap();
        w.set_tick(Tick::new(10)).unwrap();
        let shipment = w
            .apply_contract(dispatch(10, contract))
            .unwrap()
            .shipment
            .unwrap();
        arrive(&mut w, 14, shipment);
        let paid = w.economy().contracts[&contract].clone();
        assert!(paid.last_paid_period.is_some());
        assert_eq!(paid.arrears, 0);
        assert_eq!(balance(&w, CUSTOMER, FOOD), (1, 0, 0));
        assert_eq!(balance(&w, PROVIDER, MONEY), (1, 0, 0));
        let trust = w.economy().delivery_trust(PROVIDER, CUSTOMER);
        assert!(trust.is_some());
        w.set_tick(Tick::new(25)).unwrap();
        let receipt = w.apply_contract(terminal(kind, 25, contract)).unwrap();
        assert_eq!(receipt.shipment, None);
        assert_terminal_state(&w, contract, kind);
        let state = &w.economy().contracts[&contract];
        assert_eq!(state.last_paid_period, paid.last_paid_period);
        assert_eq!(state.arrears, paid.arrears + 1, "period 2 was owed at 25");
        assert_eq!(balance(&w, CUSTOMER, FOOD), (1, 0, 0));
        assert_eq!(balance(&w, PROVIDER, MONEY), (1, 0, 0));
        assert_eq!(balance(&w, PROVIDER, FOOD), (9, 0, 0));
        assert_eq!(balance(&w, ESCROW, MONEY), (9, 0, 0));
        assert_eq!(w.economy().delivery_trust(PROVIDER, CUSTOMER), trust);
        assert_eq!(roundtrip(&w), w);
        let before = w.clone();
        assert!(
            w.apply_contract(input("again", 25, ContractCommand::Arrive { shipment }))
                .is_err()
        );
        assert_eq!(w, before);
        assert_inert(&mut w, contract, 60);
    }
}

#[test]
fn invalid_unauthorized_repeated_and_already_terminal_requests_reject_atomically() {
    for kind in KINDS {
        let mut w = world();
        let contract = w.apply_contract(create()).unwrap().contract.unwrap();
        w.set_tick(Tick::new(5)).unwrap();
        let before = w.clone();
        let customer = terminal_with(kind, "customer", 5, contract, CUSTOMER_OWNER);
        assert!(w.apply_contract(customer).is_err());
        assert_eq!(w, before);
        let mut wrong_clock = terminal(kind, 5, contract);
        wrong_clock.observed_at = Tick::new(4);
        assert!(w.apply_contract(wrong_clock).is_err());
        assert_eq!(w, before);
        let mut blank_source = terminal(kind, 5, contract);
        blank_source.source = " ".into();
        assert!(w.apply_contract(blank_source).is_err());
        assert_eq!(w, before);
        assert!(
            w.apply_contract(terminal(kind, 5, ContractId(999)))
                .is_err()
        );
        assert_eq!(w, before);
        if matches!(kind, Kind::Fail) {
            for cause in ["", "   "] {
                let mut blank = terminal(kind, 5, contract);
                if let ContractCommand::Fail { cause: c, .. } = &mut blank.command {
                    *c = cause.into();
                }
                assert!(w.apply_contract(blank).is_err());
                assert_eq!(w, before);
            }
        }
        w.apply_contract(terminal(kind, 5, contract)).unwrap();
        let done = w.clone();
        for (index, request_kind) in [kind, kind.other()].into_iter().enumerate() {
            let again = terminal_with(
                request_kind,
                &format!("new-id-{index}"),
                5,
                contract,
                PROVIDER_OWNER,
            );
            assert!(w.apply_contract(again).is_err());
            assert_eq!(w, done);
        }
        w.set_tick(Tick::new(40)).unwrap();
        let done = w.clone();
        for (index, request_kind) in [kind, kind.other()].into_iter().enumerate() {
            let again = terminal_with(
                request_kind,
                &format!("later-id-{index}"),
                40,
                contract,
                PROVIDER_OWNER,
            );
            assert!(w.apply_contract(again).is_err());
            assert_eq!(w, done);
        }
    }
}

#[test]
fn local_contracts_are_rejected_without_effects() {
    let base = world();
    let mut economy = base.economy().clone();
    let local = economy
        .create_account(PROVIDER_OWNER, Some(StockLocation(2)))
        .unwrap();
    economy
        .initialize(local, FOOD, q(2), "local-stock")
        .unwrap();
    economy
        .initialize(CUSTOMER, MONEY, q(4), "local-funds")
        .unwrap();
    let active = economy
        .create_contract(CUSTOMER, local, FOOD, MONEY, q(1), q(1), 10, Tick::ZERO)
        .unwrap();
    let suspended = economy
        .create_contract(CUSTOMER, local, FOOD, MONEY, q(1), q(1), 10, Tick::ZERO)
        .unwrap();
    economy
        .suspend_contract(suspended, Tick::ZERO, "local")
        .unwrap();
    for kind in KINDS {
        for contract in [active, suspended] {
            let mut w = rebuild(economy.clone(), &base);
            let before = w.clone();
            assert_eq!(
                w.apply_contract(terminal(kind, 0, contract)),
                Err(WorldError::InvalidReference)
            );
            assert_eq!(w, before);
            assert_eq!(roundtrip(&w), w);
        }
    }
}

#[test]
fn late_retries_replay_the_original_receipt_and_changed_payloads_conflict() {
    for kind in KINDS {
        let mut w = world();
        let contract = w.apply_contract(create()).unwrap().contract.unwrap();
        w.set_tick(Tick::new(5)).unwrap();
        let done = w.apply_contract(terminal(kind, 5, contract)).unwrap();
        assert_eq!(done.sequence, 2);
        w.set_tick(Tick::new(40)).unwrap();
        let before = w.clone();
        assert_eq!(w.apply_contract(terminal(kind, 5, contract)), Ok(done));
        assert_eq!(w, before);
        let mut changed_proof = terminal(kind, 5, contract);
        changed_proof.proof = "different".into();
        let mut changed_by = terminal(kind, 5, contract);
        match &mut changed_by.command {
            ContractCommand::Cancel { by, .. } | ContractCommand::Fail { by, .. } => {
                *by = CUSTOMER_OWNER
            }
            _ => unreachable!(),
        }
        let mut changed_contract = terminal(kind, 5, ContractId(999));
        changed_contract.input_id = terminal(kind, 5, contract).input_id;
        let swapped = terminal_with(
            kind.other(),
            &terminal(kind, 5, contract).input_id,
            5,
            contract,
            PROVIDER_OWNER,
        );
        let mut requests = vec![changed_proof, changed_by, changed_contract, swapped];
        if matches!(kind, Kind::Fail) {
            let mut changed_cause = terminal(kind, 5, contract);
            if let ContractCommand::Fail { cause, .. } = &mut changed_cause.command {
                *cause = "rewritten".into();
            }
            requests.push(changed_cause);
        }
        for request in requests {
            assert_eq!(w.apply_contract(request), Err(WorldError::ConflictingInput));
            assert_eq!(w, before);
        }
        assert_eq!(w.contract_receipts().len(), 2);
        assert_eq!(roundtrip(&w), w);
    }
}

#[test]
fn serialized_terminal_restores_exactly_and_forged_state_or_receipts_are_rejected() {
    for kind in KINDS {
        let mut w = world();
        let created = w.apply_contract(create()).unwrap();
        let contract = created.contract.unwrap();
        w.set_tick(Tick::new(5)).unwrap();
        let done = w.apply_contract(terminal(kind, 5, contract)).unwrap();
        let snapshot = serde_json::to_value(&w).unwrap();
        assert_eq!(
            serde_json::from_value::<World>(snapshot.clone()).unwrap(),
            w
        );
        let honest = w.institutions().history[done.phase_history_index].clone();
        let mut forged = snapshot.clone();
        forged["economy"]["contract_events"]
            .as_array_mut()
            .unwrap()
            .pop();
        assert!(serde_json::from_value::<World>(forged).is_err());
        let mut forged = snapshot.clone();
        let touched = rewrite_field(&mut forged["economy"]["contracts"], "failed", &|old| {
            serde_json::json!(!old.as_bool().unwrap())
        });
        assert_eq!(touched, 1);
        assert!(serde_json::from_value::<World>(forged).is_err());
        let mut forged = snapshot.clone();
        let (failed, cause) = match kind {
            Kind::Cancel => (true, serde_json::json!("forged")),
            Kind::Fail => (true, serde_json::json!("rewritten")),
        };
        assert_eq!(
            rewrite_field(
                &mut forged["economy"]["contracts"],
                "failed",
                &|_| serde_json::json!(failed)
            ),
            1
        );
        assert_eq!(
            rewrite_field(
                &mut forged["economy"]["contracts"],
                "failure_cause",
                &|_| cause.clone()
            ),
            1
        );
        assert_ne!(forged, snapshot);
        assert!(serde_json::from_value::<World>(forged).is_err());
        let mut forged = snapshot.clone();
        let consumed = serde_json::to_value(done.reservation_ids[0]).unwrap();
        let touched = rewrite_field(
            &mut forged["economy"]["contracts"],
            "goods_reservation",
            &|_| consumed.clone(),
        );
        assert_eq!(touched, 1);
        assert!(serde_json::from_value::<World>(forged).is_err());
        let mut forged = snapshot.clone();
        forged["contract_journal"]["receipts"][1]["input"]["command"]["by"] =
            serde_json::to_value(CUSTOMER_OWNER).unwrap();
        assert_ne!(forged, snapshot);
        assert!(serde_json::from_value::<World>(forged).is_err());
        if matches!(kind, Kind::Fail) {
            let mut forged = snapshot.clone();
            forged["contract_journal"]["receipts"][1]["input"]["command"]["cause"] =
                serde_json::json!("rewritten");
            assert_ne!(forged, snapshot);
            assert!(serde_json::from_value::<World>(forged).is_err());
        }
        let mut forged = snapshot.clone();
        forged["contract_journal"]["receipts"][1]["reservation_ids"] = serde_json::json!([]);
        let ids = serde_json::to_string(&done.reservation_ids).unwrap();
        let replaced = honest.replace(
            &format!("\"reservation_ids\":{ids}"),
            "\"reservation_ids\":[]",
        );
        assert_ne!(replaced, honest);
        forged["institutions"]["history"][done.phase_history_index] = serde_json::json!(replaced);
        assert!(serde_json::from_value::<World>(forged).is_err());
        let mut forged = snapshot.clone();
        forged["contract_journal"]["receipts"][1]["contract_event_count"] = serde_json::json!(0);
        let replaced = honest.replace("\"contract_event_count\":1", "\"contract_event_count\":0");
        assert_ne!(replaced, honest);
        forged["institutions"]["history"][done.phase_history_index] = serde_json::json!(replaced);
        assert!(serde_json::from_value::<World>(forged).is_err());
    }
}

#[test]
fn terminal_cursor_overflow_rolls_back_pending_cargo_and_standing_holds() {
    for kind in KINDS {
        let mut standing = world();
        let contract = standing
            .apply_contract(create_with_period(1))
            .unwrap()
            .contract
            .unwrap();
        standing.set_tick(Tick::new(u64::MAX)).unwrap();
        let before = standing.clone();
        assert_eq!(
            standing.apply_contract(terminal(kind, u64::MAX, contract)),
            Err(WorldError::Economy(EconomyError::Overflow))
        );
        assert_eq!(standing, before);
        assert_eq!(balance(&standing, PROVIDER, FOOD), (9, 1, 0));
        assert_eq!(balance(&standing, ESCROW, MONEY), (9, 1, 0));
        let state = &standing.economy().contracts[&contract];
        assert!(state.active && !state.failed);
        assert!(state.goods_reservation.is_some() && state.payment_reservation.is_some());
        assert_eq!((state.arrears, state.next_period), (0, 1));
        assert_eq!(standing.contract_receipts().len(), 1);
        let mut pending = world();
        let contract = pending
            .apply_contract(create_with_period(1))
            .unwrap()
            .contract
            .unwrap();
        pending.set_tick(Tick::new(1)).unwrap();
        let shipment = pending
            .apply_contract(dispatch(1, contract))
            .unwrap()
            .shipment
            .unwrap();
        pending.set_tick(Tick::new(u64::MAX)).unwrap();
        let before = pending.clone();
        assert!(
            pending
                .apply_contract(terminal(kind, u64::MAX, contract))
                .is_err()
        );
        assert_eq!(pending, before);
        assert_eq!(
            pending.economy().shipments[&shipment].status,
            ShipmentStatus::InTransit
        );
        let state = &pending.economy().contracts[&contract];
        assert_eq!(state.pending_shipment, Some(shipment));
        assert!(state.active && !state.failed);
    }
}

/// A remote contract that ends owes what its provider put off or lost on
/// the way: the goods of those periods, to the customer.
#[test]
fn a_remote_contract_that_ends_owes_the_periods_the_provider_deferred_or_lost() {
    use fde_core::economy::{ShortCause, ShortSide, Shortfall};
    use fde_core::world::ObligationKind;
    for kind in KINDS {
        // Deferred by the provider.
        let mut w = world();
        let id = w.apply_contract(create()).unwrap().contract.unwrap();
        w.set_tick(Tick::new(10)).unwrap();
        w.apply_contract(defer(10, id)).unwrap();
        assert_eq!(
            w.economy().contracts[&id].shortfalls,
            [Shortfall {
                periods: 1,
                side: ShortSide::Provider,
                cause: ShortCause::Deferral,
            }]
        );
        assert!(w.obligations().is_empty());
        w.set_tick(Tick::new(15)).unwrap();
        w.apply_contract(terminal(kind, 15, id)).unwrap();
        let debts = w.obligations();
        assert_eq!(debts.len(), 1, "{kind:?}");
        let terms = &debts[0].terms;
        assert_eq!(
            (terms.kind, terms.debtor, terms.creditor, terms.resource),
            (ObligationKind::Supply, PROVIDER, CUSTOMER, FOOD)
        );
        assert_eq!((terms.principal, terms.due_at), (q(1), Tick::new(15)));
        w.validate().unwrap();
        assert_eq!(roundtrip(&w), w);

        // Lost on the way.
        let mut w = world();
        let id = w.apply_contract(create()).unwrap().contract.unwrap();
        w.set_tick(Tick::new(10)).unwrap();
        let shipment = w
            .apply_contract(dispatch(10, id))
            .unwrap()
            .shipment
            .unwrap();
        w.set_tick(Tick::new(11)).unwrap();
        w.apply_contract(input(
            "lose",
            11,
            ContractCommand::Lose {
                shipment,
                cause: "sunk".into(),
            },
        ))
        .unwrap();
        let lost = w.economy().contracts[&id].clone();
        assert_eq!(
            lost.shortfalls,
            [Shortfall {
                periods: lost.arrears,
                side: ShortSide::Provider,
                cause: ShortCause::LostShipment,
            }]
        );
        w.set_tick(Tick::new(12)).unwrap();
        w.apply_contract(terminal(kind, 12, id)).unwrap();
        let debts = w.obligations();
        assert_eq!(debts.len(), 1, "{kind:?}");
        assert_eq!(debts[0].terms.debtor, PROVIDER);
        assert_eq!(
            debts[0].terms.principal,
            q(i64::try_from(lost.arrears).unwrap())
        );
        w.validate().unwrap();
        assert_eq!(roundtrip(&w), w);
    }
}
