use std::collections::BTreeMap;

use fde_core::{
    economy::{
        AccountId, AccountOwner, ContractEventKind, ContractId, Economy, RouteSummary,
        ShipmentStatus, StockLocation, TariffSettlement,
    },
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig},
    resources::{Catalogue, ResourceDefinition},
    world::{
        ContractCommand, ContractInput, LogisticsCommand, LogisticsInput, RouteAvailability,
        RouteEvidence, World, WorldError,
    },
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
    assemble(economy)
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

fn suspend(at: u64, contract: ContractId, by: AccountOwner, cause: &str) -> ContractInput {
    input(
        &format!("suspend-{at}"),
        at,
        ContractCommand::Suspend {
            by,
            contract,
            cause: cause.into(),
        },
    )
}

fn resume(at: u64, contract: ContractId, by: AccountOwner) -> ContractInput {
    input(
        &format!("resume-{at}"),
        at,
        ContractCommand::Resume { by, contract },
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

fn operations(w: &World, receipt_ledger: &[fde_core::economy::LedgerId]) -> Vec<String> {
    w.economy()
        .ledger
        .iter()
        .filter(|entry| receipt_ledger.contains(&entry.id))
        .map(|entry| entry.operation.clone())
        .collect()
}

#[test]
fn pre_dispatch_suspension_releases_standing_holds_and_resume_rebooks_them() {
    let mut w = world();
    let created = w.apply_contract(create()).unwrap();
    let contract = created.contract.unwrap();
    assert_eq!(balance(&w, PROVIDER, FOOD), (3, 1, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (1, 1, 0));

    w.set_tick(Tick::new(5)).unwrap();
    let before = w.clone();
    assert!(
        w.apply_contract(suspend(5, contract, CUSTOMER_OWNER, "audit"))
            .is_err(),
        "the customer does not control the provider account"
    );
    assert_eq!(w, before);
    assert!(
        w.apply_contract(suspend(5, contract, PROVIDER_OWNER, " "))
            .is_err()
    );
    assert_eq!(w, before);

    let receipt = w
        .apply_contract(suspend(5, contract, PROVIDER_OWNER, "audit"))
        .unwrap();
    assert_eq!(receipt.contract, Some(contract));
    assert_eq!(receipt.shipment, None);
    assert_eq!(receipt.reservation_ids, created.reservation_ids);
    assert_eq!(operations(&w, &receipt.ledger_ids), ["release", "release"]);
    assert!(receipt.shipment_events.is_empty());
    assert_eq!(receipt.contract_event_count, 1);
    assert_eq!(
        w.economy().contract_events.last().unwrap().kind,
        ContractEventKind::Suspended
    );
    assert_eq!(
        receipt.parties,
        vec![
            (PROVIDER, PROVIDER_OWNER),
            (CUSTOMER, CUSTOMER_OWNER),
            (ESCROW, CUSTOMER_OWNER),
        ]
    );
    assert_eq!(balance(&w, PROVIDER, FOOD), (4, 0, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (2, 0, 0));
    let state = &w.economy().contracts[&contract];
    assert!(!state.active && state.suspended && !state.failed);
    assert!(state.goods_reservation.is_none() && state.payment_reservation.is_none());
    assert_eq!(state.next_period, 1);

    w.set_tick(Tick::new(10)).unwrap();
    assert!(w.due_contract_periods().is_empty());
    let before = w.clone();
    assert!(w.apply_contract(dispatch(10, contract)).is_err());
    assert!(
        w.apply_contract(suspend(10, contract, PROVIDER_OWNER, "again"))
            .is_err()
    );
    assert!(
        w.apply_contract(resume(10, contract, CUSTOMER_OWNER))
            .is_err()
    );
    assert_eq!(w, before);

    w.set_tick(Tick::new(12)).unwrap();
    let resumed = w
        .apply_contract(resume(12, contract, PROVIDER_OWNER))
        .unwrap();
    assert_eq!(resumed.contract, Some(contract));
    assert_eq!(resumed.shipment, None);
    assert_eq!(operations(&w, &resumed.ledger_ids), ["reserve", "reserve"]);
    assert_eq!(resumed.reservation_ids.len(), 2);
    assert!(
        resumed
            .reservation_ids
            .iter()
            .all(|id| !created.reservation_ids.contains(id))
    );
    assert!(resumed.shipment_events.is_empty());
    assert_eq!(resumed.contract_event_count, 1);
    assert_eq!(
        w.economy().contract_events.last().unwrap().kind,
        ContractEventKind::Resumed
    );
    assert_eq!(balance(&w, PROVIDER, FOOD), (3, 1, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (1, 1, 0));
    let state = &w.economy().contracts[&contract];
    assert!(state.active && !state.suspended && !state.failed);
    assert_eq!((state.next_period, state.arrears), (2, 0));
    assert_eq!(
        [state.goods_reservation, state.payment_reservation],
        [
            Some(resumed.reservation_ids[0]),
            Some(resumed.reservation_ids[1])
        ]
    );

    w.set_tick(Tick::new(20)).unwrap();
    assert_eq!(w.due_contract_periods(), vec![contract]);
    let shipment = w
        .apply_contract(dispatch(20, contract))
        .unwrap()
        .shipment
        .unwrap();
    assert_eq!(w.economy().shipments[&shipment].quantity, q(1));
    w.set_tick(Tick::new(24)).unwrap();
    w.apply_contract(input("arrive", 24, ContractCommand::Arrive { shipment }))
        .unwrap();
    assert_eq!(balance(&w, CUSTOMER, FOOD), (1, 0, 0));
    assert_eq!(balance(&w, PROVIDER, MONEY), (1, 0, 0));
    assert_eq!(
        balance(&w, ESCROW, MONEY),
        (1, 0, 0),
        "only the delivered period is paid; the second hold was never due"
    );
    assert_eq!(w.economy().contracts[&contract].last_paid_period, Some(2));
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn suspending_a_pending_shipment_cancels_it_and_resume_settles_the_catchup_later() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let dispatched = w.apply_contract(dispatch(10, contract)).unwrap();
    let shipment = dispatched.shipment.unwrap();
    let escrow = dispatched.reservation_ids[0];
    assert_eq!(
        w.economy().shipments[&shipment].status,
        ShipmentStatus::InTransit
    );
    assert_eq!(balance(&w, ESCROW, MONEY), (1, 1, 0));

    w.set_tick(Tick::new(11)).unwrap();
    let receipt = w
        .apply_contract(suspend(11, contract, PROVIDER_OWNER, "detained"))
        .unwrap();
    assert_eq!(receipt.contract, Some(contract));
    assert_eq!(receipt.shipment, Some(shipment));
    assert_eq!(receipt.reservation_ids, vec![escrow]);
    assert_eq!(
        operations(&w, &receipt.ledger_ids),
        ["shipment_cancel", "release"]
    );
    assert_eq!(receipt.shipment_events.len(), 1);
    let event = w
        .economy()
        .shipment_events
        .iter()
        .find(|event| event.id == receipt.shipment_events[0])
        .unwrap();
    assert_eq!(event.kind, fde_core::economy::ShipmentEventKind::Cancelled);
    assert_eq!(event.cause, "detained");
    let kinds: Vec<_> = w
        .economy()
        .contract_events
        .iter()
        .map(|event| event.kind)
        .collect();
    assert_eq!(
        kinds[kinds.len() - 2..],
        [ContractEventKind::Arrears, ContractEventKind::Suspended]
    );
    assert_eq!(
        w.economy().contract_events.last().unwrap().cause,
        "detained"
    );
    let state = &w.economy().contracts[&contract];
    assert!((state.arrears, state.next_period) == (1, 2));
    assert!(!state.active && state.suspended);
    assert!(state.pending_shipment.is_none() && state.payment_reservation.is_none());
    assert_eq!(
        w.economy().shipments[&shipment].status,
        ShipmentStatus::Cancelled
    );
    assert_eq!(balance(&w, PROVIDER, FOOD), (4, 0, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (2, 0, 0));
    assert_eq!(
        w.economy().delivery_trust(PROVIDER, CUSTOMER),
        None,
        "a voluntary suspension cancellation is not a delivery event"
    );

    w.set_tick(Tick::new(12)).unwrap();
    assert!(w.due_contract_arrivals().is_empty());
    let before = w.clone();
    assert!(
        w.apply_contract(input(
            "late-arrival",
            12,
            ContractCommand::Arrive { shipment }
        ))
        .is_err()
    );
    assert_eq!(w, before);

    let resumed = w
        .apply_contract(resume(12, contract, PROVIDER_OWNER))
        .unwrap();
    assert_eq!(resumed.reservation_ids.len(), 2);
    let state = &w.economy().contracts[&contract];
    assert!((state.next_period, state.arrears) == (2, 1));
    assert_eq!(balance(&w, ESCROW, MONEY), (1, 1, 0));

    w.set_tick(Tick::new(20)).unwrap();
    let second = w.apply_contract(dispatch(20, contract)).unwrap();
    let shipment = second.shipment.unwrap();
    assert_eq!(
        w.economy().shipments[&shipment].quantity,
        q(2),
        "the cancelled period is delivered once as arrears"
    );
    assert_eq!(
        w.economy().shipments[&shipment].contract_period_count,
        Some(2)
    );
    assert_eq!(balance(&w, ESCROW, MONEY), (0, 2, 0));

    w.set_tick(Tick::new(24)).unwrap();
    w.apply_contract(input("arrive-2", 24, ContractCommand::Arrive { shipment }))
        .unwrap();
    assert_eq!(balance(&w, CUSTOMER, FOOD), (2, 0, 0));
    assert_eq!(balance(&w, PROVIDER, MONEY), (2, 0, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (0, 0, 0));
    assert_eq!(w.economy().delivery_trust(PROVIDER, CUSTOMER), Some(1000));
    let state = &w.economy().contracts[&contract];
    assert!((state.next_period, state.arrears) == (3, 0));
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn unauthorized_or_unfunded_resumption_rolls_back_completely() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(5)).unwrap();
    let before = w.clone();
    assert!(
        w.apply_contract(resume(5, contract, PROVIDER_OWNER))
            .is_err()
    );
    assert_eq!(w, before);
    w.apply_contract(suspend(5, contract, PROVIDER_OWNER, "audit"))
        .unwrap();
    assert!(w.economy().reservations.is_empty());

    w.set_tick(Tick::new(6)).unwrap();
    let before = w.clone();
    assert!(
        w.apply_contract(resume(6, contract, CUSTOMER_OWNER))
            .is_err()
    );
    assert_eq!(w, before);

    // Spend the released goods on an ordinary shipment before resuming.
    w.apply_logistics(LogisticsInput {
        input_id: "drain-goods".into(),
        observed_at: Tick::new(6),
        source: "host".into(),
        proof: "drain".into(),
        command: LogisticsCommand::Dispatch {
            by: PROVIDER_OWNER,
            from: PROVIDER,
            to: CUSTOMER,
            resource: FOOD,
            quantity: q(4),
            evidence: evidence(),
            tariff: TariffSettlement {
                payer: PROVIDER,
                recipient: ESCROW,
                resource: MONEY,
                amount: Quantity::ZERO,
            },
        },
    })
    .unwrap();
    assert_eq!(balance(&w, PROVIDER, FOOD), (0, 0, 4));
    w.set_tick(Tick::new(7)).unwrap();
    let before = w.clone();
    let ledger_len = w.economy().ledger.len();
    assert!(
        w.apply_contract(resume(7, contract, PROVIDER_OWNER))
            .is_err()
    );
    assert_eq!(w, before);
    assert_eq!(w.economy().ledger.len(), ledger_len);
    assert!(w.economy().reservations.is_empty());
    let state = &w.economy().contracts[&contract];
    assert!(state.suspended && !state.active);
    assert!(state.goods_reservation.is_none() && state.payment_reservation.is_none());
    assert_eq!(balance(&w, ESCROW, MONEY), (2, 0, 0));

    // The same holds for payment funds: goods can be reserved first but the
    // whole candidate must roll back when the wage cannot be reserved.
    let mut funded = world();
    let contract = funded.apply_contract(create()).unwrap().contract.unwrap();
    funded.set_tick(Tick::new(5)).unwrap();
    funded
        .apply_contract(suspend(5, contract, PROVIDER_OWNER, "audit"))
        .unwrap();
    funded.set_tick(Tick::new(6)).unwrap();
    funded
        .apply_logistics(LogisticsInput {
            input_id: "drain-funds".into(),
            observed_at: Tick::new(6),
            source: "host".into(),
            proof: "drain".into(),
            command: LogisticsCommand::Dispatch {
                by: CUSTOMER_OWNER,
                from: ESCROW,
                to: CUSTOMER,
                resource: MONEY,
                quantity: q(2),
                evidence: evidence(),
                tariff: TariffSettlement {
                    payer: ESCROW,
                    recipient: CUSTOMER,
                    resource: MONEY,
                    amount: Quantity::ZERO,
                },
            },
        })
        .unwrap();
    assert_eq!(balance(&funded, ESCROW, MONEY), (0, 0, 2));
    funded.set_tick(Tick::new(7)).unwrap();
    let before = funded.clone();
    assert!(
        funded
            .apply_contract(resume(7, contract, PROVIDER_OWNER))
            .is_err()
    );
    assert_eq!(funded, before);
    assert_eq!(balance(&funded, PROVIDER, FOOD), (4, 0, 0));
    assert_eq!(balance(&funded, ESCROW, MONEY), (0, 0, 2));
    assert!(funded.economy().reservations.is_empty());
    assert!(funded.economy().contracts[&contract].suspended);
}

#[test]
fn late_control_retries_replay_exactly_and_conflicts_are_rejected() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(5)).unwrap();
    let suspended = w
        .apply_contract(suspend(5, contract, PROVIDER_OWNER, "audit"))
        .unwrap();
    w.set_tick(Tick::new(12)).unwrap();
    let resumed = w
        .apply_contract(resume(12, contract, PROVIDER_OWNER))
        .unwrap();

    w.set_tick(Tick::new(40)).unwrap();
    let before = w.clone();
    assert_eq!(
        w.apply_contract(suspend(5, contract, PROVIDER_OWNER, "audit")),
        Ok(suspended.clone())
    );
    assert_eq!(
        w.apply_contract(resume(12, contract, PROVIDER_OWNER)),
        Ok(resumed)
    );
    assert_eq!(w, before);

    let mut changed = suspend(5, contract, PROVIDER_OWNER, "audit");
    changed.proof = "different".into();
    assert_eq!(w.apply_contract(changed), Err(WorldError::ConflictingInput));
    let mut changed_command = suspend(5, contract, PROVIDER_OWNER, "audit");
    if let ContractCommand::Suspend { cause, .. } = &mut changed_command.command {
        *cause = "rewritten".into();
    }
    assert_eq!(
        w.apply_contract(changed_command),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(w, before);

    // A genuinely new suspension after resumption is accepted and occupies a
    // new receipt slot rather than silently reusing the earlier one.
    let again = w
        .apply_contract(suspend(40, contract, PROVIDER_OWNER, "second"))
        .unwrap();
    assert_eq!(again.sequence, 4);
    assert_eq!(w.contract_receipts().len(), 4);
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn contract_control_receipts_and_phase_witnesses_reject_forgery() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    w.apply_contract(dispatch(10, contract)).unwrap();
    w.set_tick(Tick::new(11)).unwrap();
    let suspended = w
        .apply_contract(suspend(11, contract, PROVIDER_OWNER, "detained"))
        .unwrap();
    w.set_tick(Tick::new(12)).unwrap();
    let resumed = w
        .apply_contract(resume(12, contract, PROVIDER_OWNER))
        .unwrap();
    let snapshot = serde_json::to_value(&w).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(snapshot.clone()).unwrap(),
        w
    );

    // Drop the consumed escrow identity from both the receipt and its copied
    // phase marker. The semantic replay must still reject it.
    let mut forged = snapshot.clone();
    forged["contract_journal"]["receipts"][2]["reservation_ids"] = serde_json::json!([]);
    let ids = serde_json::to_string(&suspended.reservation_ids).unwrap();
    let marker = &mut forged["institutions"]["history"][suspended.phase_history_index];
    let honest = w.institutions().history[suspended.phase_history_index].as_str();
    *marker = serde_json::json!(honest.replace(
        &format!("\"reservation_ids\":{ids}"),
        "\"reservation_ids\":[]",
    ));
    assert!(serde_json::from_value::<World>(forged).is_err());

    // Rewrite the suspension cause in the receipt only; the cause is not part
    // of the phase witness, so only the paired contract/shipment events expose it.
    let mut forged = snapshot.clone();
    forged["contract_journal"]["receipts"][2]["input"]["command"]["cause"] =
        serde_json::json!("rewritten");
    assert_ne!(forged, snapshot);
    assert!(serde_json::from_value::<World>(forged).is_err());

    // Reuse the released identities for the resumption while rewriting the
    // matching phase marker consistently.
    let mut forged = snapshot.clone();
    forged["contract_journal"]["receipts"][3]["reservation_ids"] =
        serde_json::to_value(&suspended.reservation_ids).unwrap();
    let ids = serde_json::to_string(&resumed.reservation_ids).unwrap();
    let marker = &mut forged["institutions"]["history"][resumed.phase_history_index];
    let honest = w.institutions().history[resumed.phase_history_index].as_str();
    *marker = serde_json::json!(honest.replace(
        &format!("\"reservation_ids\":{ids}"),
        &format!(
            "\"reservation_ids\":{}",
            serde_json::to_string(&suspended.reservation_ids).unwrap()
        ),
    ));
    assert!(serde_json::from_value::<World>(forged).is_err());

    // Truncate the witnessed contract-event count for the suspension.
    let mut forged = snapshot.clone();
    forged["contract_journal"]["receipts"][2]["contract_event_count"] = serde_json::json!(1);
    let marker = &mut forged["institutions"]["history"][suspended.phase_history_index];
    let honest = w.institutions().history[suspended.phase_history_index].as_str();
    *marker = serde_json::json!(
        honest.replace("\"contract_event_count\":2", "\"contract_event_count\":1",)
    );
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn suspension_cancels_a_blocked_pending_shipment_and_witnesses_no_extra_holds() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let shipment = w
        .apply_contract(dispatch(10, contract))
        .unwrap()
        .shipment
        .unwrap();
    w.set_tick(Tick::new(11)).unwrap();
    w.apply_contract(input(
        "block",
        11,
        ContractCommand::Block {
            shipment,
            cause: "storm".into(),
        },
    ))
    .unwrap();
    w.set_tick(Tick::new(12)).unwrap();
    let receipt = w
        .apply_contract(suspend(12, contract, PROVIDER_OWNER, "storm"))
        .unwrap();
    assert_eq!(receipt.shipment, Some(shipment));
    assert_eq!(receipt.reservation_ids.len(), 1);
    assert_eq!(
        operations(&w, &receipt.ledger_ids),
        ["shipment_cancel", "release"]
    );
    let kinds: Vec<_> = w
        .economy()
        .contract_events
        .iter()
        .map(|event| event.kind)
        .collect();
    assert_eq!(
        kinds[kinds.len() - 2..],
        [ContractEventKind::Arrears, ContractEventKind::Suspended],
        "the interrupted period is owed once, then the contract is suspended"
    );
    let state = &w.economy().contracts[&contract];
    assert!((state.arrears, state.next_period) == (1, 2));
    assert!(!state.active && state.suspended);
    assert_eq!(
        w.economy().shipments[&shipment].status,
        ShipmentStatus::Cancelled
    );
    assert_eq!(balance(&w, PROVIDER, FOOD), (4, 0, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (2, 0, 0));
    assert!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).is_ok(),
        "a blocked pending suspension must leave a replayable snapshot"
    );
}

#[test]
fn contract_controls_reject_local_contracts_without_effects() {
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
    let active = economy
        .create_contract(CUSTOMER, local, FOOD, MONEY, q(1), q(1), 10, Tick::ZERO)
        .unwrap();
    let mut w = rebuild(economy.clone(), &base);
    let before = w.clone();
    assert_eq!(
        w.apply_contract(suspend(0, active, PROVIDER_OWNER, "local")),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(w, before);

    let suspended = economy
        .create_contract(CUSTOMER, local, FOOD, MONEY, q(1), q(1), 10, Tick::ZERO)
        .unwrap();
    economy
        .suspend_contract(suspended, Tick::ZERO, "local")
        .unwrap();
    let mut w = rebuild(economy, &base);
    let before = w.clone();
    assert_eq!(
        w.apply_contract(resume(0, suspended, PROVIDER_OWNER)),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(w, before);
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn instant_suspension_preserves_due_periods_before_and_after_a_delivery() {
    for paid_first in [false, true] {
        let base = world();
        let mut economy = base.economy().clone();
        economy
            .initialize(ESCROW, MONEY, q(8), "extra funds")
            .unwrap();
        let mut w = rebuild(economy, &base);
        let contract = w.apply_contract(create()).unwrap().contract.unwrap();
        if paid_first {
            w.set_tick(Tick::new(10)).unwrap();
            let shipment = w
                .apply_contract(dispatch(10, contract))
                .unwrap()
                .shipment
                .unwrap();
            w.set_tick(Tick::new(14)).unwrap();
            w.apply_contract(input(
                "first-arrival",
                14,
                ContractCommand::Arrive { shipment },
            ))
            .unwrap();
        }
        let at = if paid_first { 20 } else { 10 };
        w.set_tick(Tick::new(at)).unwrap();
        assert_eq!(w.due_contract_periods(), vec![contract]);
        let receipt = w
            .apply_contract(suspend(at, contract, PROVIDER_OWNER, "pause"))
            .unwrap();
        assert_eq!(receipt.contract_event_count, 2);
        let state = &w.economy().contracts[&contract];
        assert_eq!(state.arrears, 1);
        w.apply_contract(resume(at, contract, PROVIDER_OWNER))
            .unwrap();
        assert_eq!(w.economy().contracts[&contract].arrears, 1);
        w.set_tick(Tick::new(at + 10)).unwrap();
        let shipment = w
            .apply_contract(dispatch(at + 10, contract))
            .unwrap()
            .shipment
            .unwrap();
        assert_eq!(w.economy().shipments[&shipment].quantity, q(2));
        assert_eq!(
            w.economy().shipments[&shipment].contract_period_count,
            Some(2)
        );
        w.set_tick(Tick::new(at + 14)).unwrap();
        w.apply_contract(input(
            "catchup-arrival",
            at + 14,
            ContractCommand::Arrive { shipment },
        ))
        .unwrap();
        let total = if paid_first { 3 } else { 2 };
        assert_eq!(balance(&w, CUSTOMER, FOOD), (total, 0, 0));
        assert_eq!(balance(&w, PROVIDER, MONEY), (total, 0, 0));
        assert_eq!(w.economy().contracts[&contract].arrears, 0);
        assert_eq!(
            serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
            w
        );
    }
}

#[test]
fn repeated_boundary_suspensions_do_not_erase_or_double_count_due_periods() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    for (index, at) in [10, 20, 30].into_iter().enumerate() {
        w.set_tick(Tick::new(at)).unwrap();
        w.apply_contract(suspend(at, contract, PROVIDER_OWNER, "pause"))
            .unwrap();
        w.apply_contract(resume(at, contract, PROVIDER_OWNER))
            .unwrap();
        assert_eq!(w.economy().contracts[&contract].arrears, index as u64 + 1);
        assert_eq!(
            serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
            w
        );
    }
    assert_eq!(balance(&w, CUSTOMER, FOOD), (0, 0, 0));
    assert_eq!(balance(&w, PROVIDER, MONEY), (0, 0, 0));
}

#[test]
fn late_pending_shipment_suspension_preserves_later_due_periods_too() {
    let base = world();
    let mut economy = base.economy().clone();
    economy
        .initialize(ESCROW, MONEY, q(8), "extra funds")
        .unwrap();
    let mut w = rebuild(economy, &base);
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    w.apply_contract(dispatch(10, contract)).unwrap();
    w.set_tick(Tick::new(35)).unwrap();
    let receipt = w
        .apply_contract(suspend(35, contract, PROVIDER_OWNER, "late cargo"))
        .unwrap();
    assert_eq!(receipt.contract_event_count, 3);
    assert_eq!(w.economy().contracts[&contract].arrears, 3);
    w.apply_contract(resume(35, contract, PROVIDER_OWNER))
        .unwrap();
    w.set_tick(Tick::new(40)).unwrap();
    let shipment = w
        .apply_contract(dispatch(40, contract))
        .unwrap()
        .shipment
        .unwrap();
    assert_eq!(w.economy().shipments[&shipment].quantity, q(4));
    assert_eq!(
        w.economy().shipments[&shipment].contract_period_count,
        Some(4)
    );
    w.set_tick(Tick::new(44)).unwrap();
    w.apply_contract(input("arrival", 44, ContractCommand::Arrive { shipment }))
        .unwrap();
    assert_eq!(balance(&w, CUSTOMER, FOOD), (4, 0, 0));
    assert_eq!(balance(&w, PROVIDER, MONEY), (4, 0, 0));
    assert_eq!(w.economy().contracts[&contract].arrears, 0);
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn suspension_due_cursor_overflow_rolls_back_all_released_holds() {
    let mut w = world();
    let mut request = create();
    if let ContractCommand::CreateRemote { period_ticks, .. } = &mut request.command {
        *period_ticks = 1;
    }
    let contract = w.apply_contract(request).unwrap().contract.unwrap();
    w.set_tick(Tick::new(u64::MAX)).unwrap();
    let before = w.clone();
    assert_eq!(
        w.apply_contract(suspend(u64::MAX, contract, PROVIDER_OWNER, "overflow")),
        Err(WorldError::Economy(
            fde_core::economy::EconomyError::Overflow
        ))
    );
    assert_eq!(w, before);
    assert_eq!(balance(&w, PROVIDER, FOOD), (3, 1, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (1, 1, 0));
}
