use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, ContractId, Economy, RouteSummary, StockLocation},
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

fn balance(w: &World, account: AccountId, resource: ResourceId) -> (i64, i64, i64) {
    let b = w.economy().try_balance(account, resource).unwrap();
    (
        b.available.scaled(),
        b.reserved.scaled(),
        b.in_transit.scaled(),
    )
}

#[test]
fn recurring_contract_reserves_and_delivers_two_periods_with_real_escrow() {
    let mut w = world();
    let created = w.apply_contract(create()).unwrap();
    assert_eq!(created.contract, Some(ContractId(1)));
    assert_eq!(
        (created.ledger_ids.len(), created.contract_event_count),
        (2, 1)
    );
    assert_eq!(balance(&w, PROVIDER, FOOD), (3, 1, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (1, 1, 0));
    let contract = created.contract.unwrap();
    for (period, dispatch_tick, ledger_count) in [(1, 10, 6), (2, 20, 4)] {
        w.set_tick(Tick::new(dispatch_tick)).unwrap();
        assert_eq!(w.due_contract_periods(), vec![contract]);
        let dispatch = input(
            &format!("dispatch-{period}"),
            dispatch_tick,
            ContractCommand::DispatchPeriod {
                contract,
                evidence: evidence(),
            },
        );
        let receipt = w.apply_contract(dispatch.clone()).unwrap();
        assert_eq!(receipt.ledger_ids.len(), ledger_count);
        assert_eq!(receipt.shipment_events.len(), 1);
        let shipment = receipt.shipment.unwrap();
        let before = w.clone();
        let mut fresh = dispatch.clone();
        fresh.input_id.push_str("-duplicate");
        assert!(w.apply_contract(fresh).is_err());
        assert_eq!(w, before);
        assert!(w.due_contract_periods().is_empty());
        assert!(
            w.apply_contract(input(
                "too-early",
                dispatch_tick,
                ContractCommand::Arrive { shipment },
            ))
            .is_err()
        );
        assert_eq!(w, before);
        w.set_tick(Tick::new(dispatch_tick + 4)).unwrap();
        assert_eq!(w.due_contract_arrivals(), vec![shipment]);
        let arrival = w
            .apply_contract(input(
                &format!("arrive-{period}"),
                dispatch_tick + 4,
                ContractCommand::Arrive { shipment },
            ))
            .unwrap();
        assert_eq!(
            (arrival.ledger_ids.len(), arrival.contract_event_count),
            (2, 1)
        );
        assert_eq!(balance(&w, CUSTOMER, FOOD), (period, 0, 0));
        assert_eq!(balance(&w, PROVIDER, MONEY), (period, 0, 0));
        assert_eq!(
            w.economy().contracts[&contract].next_period,
            period as u64 + 1
        );
        let before = w.clone();
        assert_eq!(w.apply_contract(dispatch), Ok(receipt));
        assert_eq!(w, before);
        assert_eq!(
            serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
            w
        );
    }
    assert_eq!(balance(&w, PROVIDER, FOOD), (2, 0, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (0, 0, 0));
    assert_eq!(w.contract_receipts().len(), 5);
    let before = w.clone();
    let first = w.contract_receipts()[0].clone();
    assert_eq!(w.apply_contract(create()), Ok(first));
    assert_eq!(w, before);
    let mut changed = create();
    changed.proof = "different".into();
    assert_eq!(w.apply_contract(changed), Err(WorldError::ConflictingInput));
    assert_eq!(w, before);
}

#[test]
fn schema_five_requires_contract_journal_without_weakening_schema_four() {
    let w = world();
    // Keep version-5 ingress coverage explicit after later schema additions.
    let mut snapshot = serde_json::to_value(&w).unwrap();
    snapshot["schema_version"] = serde_json::json!(5);
    snapshot.as_object_mut().unwrap().remove("finance");
    assert_eq!(
        serde_json::from_value::<World>(snapshot.clone()).unwrap(),
        w
    );
    for null in [false, true] {
        let mut forged = snapshot.clone();
        if null {
            forged["contract_journal"] = serde_json::Value::Null;
        } else {
            forged.as_object_mut().unwrap().remove("contract_journal");
        }
        assert!(serde_json::from_value::<World>(forged).is_err());
    }
    let mut legacy = snapshot;
    legacy["schema_version"] = serde_json::json!(4);
    legacy.as_object_mut().unwrap().remove("contract_journal");
    assert_eq!(serde_json::from_value::<World>(legacy.clone()).unwrap(), w);
    for field in ["logistics", "assets", "asset_bootstrap"] {
        let mut missing = legacy.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<World>(missing).is_err(),
            "missing {field}"
        );
    }
}

#[test]
fn contract_and_logistics_input_ids_remain_local_to_their_journals() {
    use fde_core::{
        economy::TariffSettlement,
        world::{LogisticsCommand, LogisticsInput},
    };
    let mut w = world();
    let plain = LogisticsInput {
        input_id: "create".into(),
        observed_at: Tick::ZERO,
        source: "host".into(),
        proof: "plain-shipment".into(),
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
    };
    let sent = w.apply_logistics(plain.clone()).unwrap();
    let created = w.apply_contract(create()).unwrap();
    let before = w.clone();
    assert_eq!(w.apply_logistics(plain), Ok(sent));
    assert_eq!(w.apply_contract(create()), Ok(created));
    assert_eq!(w, before);
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn a_delivered_contract_retains_its_exact_escrow_reservation_identity() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let dispatched = w
        .apply_contract(input(
            "dispatch",
            10,
            ContractCommand::DispatchPeriod {
                contract,
                evidence: evidence(),
            },
        ))
        .unwrap();
    let shipment = dispatched.shipment.unwrap();
    w.set_tick(Tick::new(14)).unwrap();
    w.apply_contract(input("arrival", 14, ContractCommand::Arrive { shipment }))
        .unwrap();
    let mut forged = serde_json::to_value(&w).unwrap();
    forged["economy"]["shipments"][shipment.0.to_string()]["escrow_reservation"] =
        serde_json::json!(9999);
    serde_json::from_value::<Economy>(forged["economy"].clone()).unwrap();
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "a terminal shipment cannot substitute an unwitnessed escrow reservation"
    );
}

fn dispatch(at: u64, contract: ContractId, evidence: RouteEvidence) -> ContractInput {
    input(
        "dispatch",
        at,
        ContractCommand::DispatchPeriod { contract, evidence },
    )
}

fn delivered() -> World {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let shipment = w
        .apply_contract(dispatch(10, contract, evidence()))
        .unwrap()
        .shipment
        .unwrap();
    w.set_tick(Tick::new(14)).unwrap();
    w.apply_contract(input("arrive", 14, ContractCommand::Arrive { shipment }))
        .unwrap();
    w
}

#[test]
fn invalid_authority_funds_and_evidence_reject_without_effects() {
    let mut w = world();
    for case in 0..7 {
        let mut bad = create();
        if let ContractCommand::CreateRemote {
            customer_by,
            provider_by,
            escrow,
            quantity_per_period,
            wage_per_period,
            evidence,
            ..
        } = &mut bad.command
        {
            match case {
                0 => *customer_by = AccountOwner::Organization(OrganizationId(1)),
                1 => *provider_by = AccountOwner::Organization(OrganizationId(2)),
                2 => *escrow = PROVIDER,
                3 => *quantity_per_period = q(5),
                4 => *wage_per_period = q(3),
                5 => evidence.availability = RouteAvailability::Unknown,
                6 => evidence.route.locations.reverse(),
                _ => unreachable!(),
            }
        }
        let before = w.clone();
        assert!(w.apply_contract(bad).is_err(), "case {case}");
        assert_eq!(w, before);
    }
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    for case in 0..5 {
        let mut route = evidence();
        let (at, id) = match case {
            0 => (9, contract),
            1 => (10, ContractId(999)),
            2 => {
                route.expires_at = Tick::new(9);
                (10, contract)
            }
            3 => {
                route.route.duration += 1;
                (10, contract)
            }
            4 => {
                route.availability = RouteAvailability::Blocked;
                (10, contract)
            }
            _ => unreachable!(),
        };
        let before = w.clone();
        assert!(w.apply_contract(dispatch(at, id, route)).is_err());
        assert_eq!(w, before);
    }
}

#[test]
fn forged_contract_journals_and_reordered_receipts_reject_on_ingress() {
    let w = delivered();
    let snapshot = serde_json::to_value(&w).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(snapshot.clone()).unwrap(),
        w
    );
    for case in 0..7 {
        let mut forged = snapshot.clone();
        let receipts = forged["contract_journal"]["receipts"]
            .as_array_mut()
            .unwrap();
        match case {
            0 => receipts[0]["input"]["command"]["wage_per_period"] = serde_json::json!(2),
            1 => receipts[1]["shipment"] = serde_json::json!(999),
            2 => receipts[2]["contract_event_count"] = serde_json::json!(7),
            3 => receipts[2]["ledger_ids"][1] = serde_json::json!(9999),
            4 => {
                receipts.pop();
            }
            5 => receipts.swap(0, 1),
            6 => receipts[2]["contract_event_start"] = serde_json::json!(0),
            _ => unreachable!(),
        }
        assert_ne!(forged, snapshot);
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "forgery {case}"
        );
    }
    let mut live = w.clone();
    live.set_tick(Tick::new(30)).unwrap();
    let before = live.clone();
    for receipt in w.contract_receipts() {
        assert_eq!(
            live.apply_contract(receipt.input.clone()),
            Ok(receipt.clone())
        );
        assert_eq!(live, before);
    }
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

#[test]
fn imported_pending_contract_arrival_settles_its_existing_escrow() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let shipment = w
        .apply_contract(dispatch(10, contract, evidence()))
        .unwrap()
        .shipment
        .unwrap();
    let mut imported = rebuild(w.economy().clone(), &w);
    assert!(imported.contract_receipts().is_empty());
    imported.set_tick(Tick::new(14)).unwrap();
    imported
        .apply_contract(input(
            "imported-arrival",
            14,
            ContractCommand::Arrive { shipment },
        ))
        .unwrap();
    assert_eq!(balance(&imported, CUSTOMER, FOOD), (1, 0, 0));
    assert_eq!(balance(&imported, PROVIDER, MONEY), (1, 0, 0));
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&imported).unwrap()).unwrap(),
        imported
    );
}

#[test]
fn plain_and_contract_cargo_share_capacity_but_contract_creation_does_not_hold_it() {
    use fde_core::{
        economy::{CapacityClaim, CapacityPoolId, TariffSettlement},
        world::{LogisticsCommand, LogisticsInput},
    };
    let base = world();
    let mut economy = base.economy().clone();
    economy
        .register_capacity_pool(CapacityPoolId(7), q(3), "load")
        .unwrap();
    let mut w = rebuild(economy, &base);
    let mut route = evidence();
    route.claims = vec![CapacityClaim {
        pool: CapacityPoolId(7),
        normalized_quantity: q(2),
        unit_profile: "load".into(),
    }];
    let plain = |id: &str, at: u64| LogisticsInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: "plain".into(),
        command: LogisticsCommand::Dispatch {
            by: AccountOwner::Organization(OrganizationId(1)),
            from: PROVIDER,
            to: CUSTOMER,
            resource: FOOD,
            quantity: q(1),
            evidence: route.clone(),
            tariff: TariffSettlement {
                payer: PROVIDER,
                recipient: ESCROW,
                resource: MONEY,
                amount: Quantity::ZERO,
            },
        },
    };
    let ordinary = w.apply_logistics(plain("create", 0)).unwrap().shipment;
    let mut creation = create();
    if let ContractCommand::CreateRemote { evidence, .. } = &mut creation.command {
        *evidence = route.clone();
    }
    let contract = w.apply_contract(creation).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let before = w.clone();
    assert!(
        w.apply_contract(dispatch(10, contract, route.clone()))
            .is_err()
    );
    assert_eq!(w, before);
    w.apply_logistics(LogisticsInput {
        input_id: "land".into(),
        observed_at: Tick::new(10),
        source: "host".into(),
        proof: "arrival".into(),
        command: LogisticsCommand::Arrive { shipment: ordinary },
    })
    .unwrap();
    let before = w.clone();
    let mut wrong = route.clone();
    wrong.claims.clear();
    assert!(w.apply_contract(dispatch(10, contract, wrong)).is_err());
    assert_eq!(w, before);
    w.apply_contract(dispatch(10, contract, route.clone()))
        .unwrap();
    let before = w.clone();
    assert!(w.apply_logistics(plain("another", 10)).is_err());
    assert_eq!(w, before);
    let mut wrong = route.clone();
    wrong.claims.clear();
    let mut wrong_input = dispatch(10, contract, wrong);
    wrong_input.input_id = "wrong-claims".into();
    assert!(w.apply_contract(wrong_input).is_err());
    assert_eq!(w, before);
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn due_contract_queries_are_sorted_and_read_only() {
    let mut w = world();
    let first = w.apply_contract(create()).unwrap().contract.unwrap();
    let mut second = create();
    second.input_id = "second-contract".into();
    let second = w.apply_contract(second).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let before = w.clone();
    assert_eq!(w.due_contract_periods(), vec![first, second]);
    assert_eq!(w.due_contract_periods(), vec![first, second]);
    assert!(w.due_contract_arrivals().is_empty());
    assert_eq!(w, before);
}

#[test]
fn schema_four_migration_preserves_existing_plain_receipts_before_new_contracts() {
    let mut w = world();
    // Obtain an ordinary shipping receipt without any contract effects.
    let ordinary = fde_core::world::LogisticsInput {
        input_id: "plain".into(),
        observed_at: Tick::ZERO,
        source: "host".into(),
        proof: "ordinary".into(),
        command: fde_core::world::LogisticsCommand::Dispatch {
            by: AccountOwner::Organization(OrganizationId(1)),
            from: PROVIDER,
            to: CUSTOMER,
            resource: FOOD,
            quantity: q(1),
            evidence: evidence(),
            tariff: fde_core::economy::TariffSettlement {
                payer: PROVIDER,
                recipient: ESCROW,
                resource: MONEY,
                amount: Quantity::ZERO,
            },
        },
    };
    let receipt = w.apply_logistics(ordinary).unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let mut legacy = serde_json::to_value(&w).unwrap();
    legacy["schema_version"] = serde_json::json!(4);
    legacy.as_object_mut().unwrap().remove("contract_journal");
    // Schema 4 predates both journals. Retaining a current offer bootstrap
    // while rebuilding the contract bootstrap would be a mixed-era envelope,
    // not this test's legacy migration (covered separately by offer ingress).
    legacy.as_object_mut().unwrap().remove("offer_journal");
    let mut migrated: World = serde_json::from_value(legacy).unwrap();
    assert_eq!(
        migrated.logistics_receipts(),
        std::slice::from_ref(&receipt)
    );
    let mut creation = create();
    creation.observed_at = Tick::new(10);
    migrated.apply_contract(creation).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&migrated).unwrap()).unwrap(),
        migrated
    );
}

#[test]
fn same_tick_merge_preserves_contract_receipts_and_later_settlement() {
    use fde_core::{institutions::LifecycleMode, people::Individual, world::LifecycleRequest};
    use fde_types::PersonId;
    let base = world();
    let mut people = BTreeMap::new();
    let organizations = [1, 2].map(|id| {
        let mut org = Organization::new(
            OrganizationId(id),
            format!("Organization {id}"),
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap();
        org.set_lifecycle_mode(LifecycleMode::Dynamic);
        org.capacities = vec![("operating".into(), 1)];
        org.add_member(PersonId(id), Tick::ZERO).unwrap();
        let mut person = Individual::new(PersonId(id), "member");
        person.relations.membership = Some(OrganizationId(id));
        people.insert(PersonId(id), person);
        org
    });
    let mut w = World::new(
        Tick::ZERO,
        people,
        base.economy().clone(),
        Institutions::new(organizations).unwrap(),
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    let created = w.apply_contract(create()).unwrap();
    let contract = created.contract.unwrap();
    let mut request = LifecycleRequest::merge(
        OrganizationId(1),
        OrganizationId(2),
        PersonId(2),
        Tick::ZERO,
    );
    request.source_authorization.actor = PersonId(1);
    w.merge_organizations(request).unwrap();
    assert_eq!(w.contract_receipts(), std::slice::from_ref(&created));
    assert_eq!(
        w.economy().accounts[&PROVIDER].owner,
        AccountOwner::Organization(OrganizationId(2))
    );
    w.set_tick(Tick::new(10)).unwrap();
    let shipment = w
        .apply_contract(dispatch(10, contract, evidence()))
        .unwrap()
        .shipment
        .unwrap();
    w.set_tick(Tick::new(14)).unwrap();
    w.apply_contract(input("arrive", 14, ContractCommand::Arrive { shipment }))
        .unwrap();
    assert_eq!(balance(&w, CUSTOMER, FOOD), (1, 0, 0));
    assert_eq!(w.contract_receipts()[0], created);
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn contract_block_and_delay_preserve_escrow_until_the_actual_arrival() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let shipment = w
        .apply_contract(dispatch(10, contract, evidence()))
        .unwrap()
        .shipment
        .unwrap();
    w.set_tick(Tick::new(11)).unwrap();
    let blocked = w
        .apply_contract(input(
            "block",
            11,
            ContractCommand::Block {
                shipment,
                cause: "landslide".into(),
            },
        ))
        .unwrap();
    assert!(blocked.ledger_ids.is_empty() && blocked.reservation_ids.is_empty());
    assert_eq!(blocked.shipment_events.len(), 1);
    assert_eq!(blocked.contract_event_count, 0);
    assert_eq!(balance(&w, ESCROW, MONEY), (1, 1, 0));
    w.set_tick(Tick::new(14)).unwrap();
    let before = w.clone();
    assert!(
        w.apply_contract(input(
            "blocked-arrival",
            14,
            ContractCommand::Arrive { shipment }
        ))
        .is_err()
    );
    assert_eq!(w, before);
    let delayed = w
        .apply_contract(input(
            "delay",
            14,
            ContractCommand::Delay {
                shipment,
                new_arrival: Tick::new(18),
                cause: "reopened".into(),
            },
        ))
        .unwrap();
    assert!(delayed.ledger_ids.is_empty());
    w.set_tick(Tick::new(17)).unwrap();
    let before = w.clone();
    assert!(
        w.apply_contract(input(
            "early-arrival",
            17,
            ContractCommand::Arrive { shipment }
        ))
        .is_err()
    );
    assert_eq!(w, before);
    w.set_tick(Tick::new(18)).unwrap();
    assert_eq!(w.due_contract_arrivals(), vec![shipment]);
    let arrival = w
        .apply_contract(input("arrive", 18, ContractCommand::Arrive { shipment }))
        .unwrap();
    assert_eq!(arrival.ledger_ids.len(), 2);
    assert_eq!(balance(&w, CUSTOMER, FOOD), (1, 0, 0));
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn contract_cancellation_returns_cargo_and_escrow_then_pays_catchup_once() {
    use fde_core::economy::ContractEventKind;
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let dispatched = w
        .apply_contract(dispatch(10, contract, evidence()))
        .unwrap();
    let shipment = dispatched.shipment.unwrap();
    w.set_tick(Tick::new(11)).unwrap();
    let cancel = input(
        "cancel",
        11,
        ContractCommand::CancelShipment {
            by: AccountOwner::Organization(OrganizationId(1)),
            shipment,
            cause: "recalled".into(),
        },
    );
    let ledger_start = w.economy().ledger.len();
    let receipt = w.apply_contract(cancel.clone()).unwrap();
    let tail = &w.economy().ledger[ledger_start..];
    assert_eq!(
        receipt.ledger_ids,
        tail.iter().map(|entry| entry.id).collect::<Vec<_>>()
    );
    assert_eq!(
        tail.iter()
            .map(|entry| entry.operation.as_str())
            .collect::<Vec<_>>(),
        ["shipment_cancel", "release"]
    );
    assert_eq!(receipt.reservation_ids, dispatched.reservation_ids);
    assert_eq!(receipt.contract_event_count, 1);
    assert_eq!(balance(&w, PROVIDER, FOOD), (4, 0, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (2, 0, 0));
    assert_eq!(balance(&w, PROVIDER, MONEY), (0, 0, 0));
    let state = &w.economy().contracts[&contract];
    assert_eq!((state.arrears, state.next_period), (1, 2));
    assert!(state.active && state.pending_shipment.is_none());
    assert_eq!(
        w.economy().contract_events.last().unwrap().kind,
        ContractEventKind::Arrears
    );
    w.set_tick(Tick::new(12)).unwrap();
    let before = w.clone();
    assert_eq!(w.apply_contract(cancel), Ok(receipt));
    assert_eq!(w, before);
    assert!(
        w.apply_contract(input(
            "terminal-block",
            12,
            ContractCommand::Block {
                shipment,
                cause: "again".into(),
            }
        ))
        .is_err()
    );
    assert_eq!(w, before);
    w.set_tick(Tick::new(20)).unwrap();
    let mut catchup = dispatch(20, contract, evidence());
    catchup.input_id = "catchup".into();
    let second = w.apply_contract(catchup).unwrap().shipment.unwrap();
    assert_eq!(w.economy().shipments[&second].quantity, q(2));
    assert_eq!(balance(&w, ESCROW, MONEY), (0, 2, 0));
    w.set_tick(Tick::new(24)).unwrap();
    w.apply_contract(input(
        "arrive",
        24,
        ContractCommand::Arrive { shipment: second },
    ))
    .unwrap();
    assert_eq!(balance(&w, CUSTOMER, FOOD), (2, 0, 0));
    assert_eq!(balance(&w, PROVIDER, MONEY), (2, 0, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (0, 0, 0));
    let state = &w.economy().contracts[&contract];
    assert_eq!((state.arrears, state.next_period), (0, 3));
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn contract_loss_sinks_goods_releases_escrow_and_checks_source_control_for_cancellation() {
    use fde_core::economy::{ContractEventKind, LedgerMovement};
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let dispatched = w
        .apply_contract(dispatch(10, contract, evidence()))
        .unwrap();
    let shipment = dispatched.shipment.unwrap();
    let before = w.clone();
    assert!(
        w.apply_contract(input(
            "wrong-owner",
            10,
            ContractCommand::CancelShipment {
                by: AccountOwner::Organization(OrganizationId(2)),
                shipment,
                cause: "mine".into(),
            }
        ))
        .is_err()
    );
    assert_eq!(w, before);
    let start = w.economy().ledger.len();
    let receipt = w
        .apply_contract(input(
            "loss",
            10,
            ContractCommand::Lose {
                shipment,
                cause: "bandits".into(),
            },
        ))
        .unwrap();
    let entries = &w.economy().ledger[start..];
    assert_eq!(
        receipt.ledger_ids,
        entries.iter().map(|entry| entry.id).collect::<Vec<_>>()
    );
    assert_eq!(receipt.reservation_ids, dispatched.reservation_ids);
    assert_eq!(entries.len(), 2);
    assert_eq!(
        (
            entries[0].operation.as_str(),
            entries[0].movement,
            entries[0].to
        ),
        ("loss", LedgerMovement::Sink, None)
    );
    assert_eq!(entries[1].operation, "release");
    assert_eq!(balance(&w, PROVIDER, FOOD), (3, 0, 0));
    assert_eq!(balance(&w, ESCROW, MONEY), (2, 0, 0));
    assert_eq!(w.economy().delivery_trust(PROVIDER, CUSTOMER), Some(0));
    assert!(w.economy().risk_exposures[0].realized_loss);
    assert_eq!(
        w.economy().contract_events.last().unwrap().kind,
        ContractEventKind::Arrears
    );
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn interruption_receipt_must_witness_exactly_the_reservations_it_consumes() {
    let mut w = world();
    let contract = w.apply_contract(create()).unwrap().contract.unwrap();
    w.set_tick(Tick::new(10)).unwrap();
    let shipment = w
        .apply_contract(dispatch(10, contract, evidence()))
        .unwrap()
        .shipment
        .unwrap();
    let receipt = w
        .apply_contract(input(
            "cancel",
            10,
            ContractCommand::CancelShipment {
                by: AccountOwner::Organization(OrganizationId(1)),
                shipment,
                cause: "recalled".into(),
            },
        ))
        .unwrap();
    assert_eq!(receipt.reservation_ids.len(), 1);
    let mut forged = serde_json::to_value(&w).unwrap();
    forged["contract_journal"]["receipts"][2]["reservation_ids"] = serde_json::json!([]);
    // Even a matching copied phase cannot excuse a semantically false witness.
    let marker = &mut forged["institutions"]["history"][receipt.phase_history_index];
    // Preserve the typed marker's field order when changing the copied witness.
    let honest_marker = w.institutions().history[receipt.phase_history_index].as_str();
    let original_ids = serde_json::to_string(&receipt.reservation_ids).unwrap();
    *marker = serde_json::json!(honest_marker.replace(
        &format!("\"reservation_ids\":{original_ids}"),
        "\"reservation_ids\":[]",
    ));
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn every_contract_interruption_rejects_ordinary_cargo_atomically() {
    use fde_core::{
        economy::TariffSettlement,
        world::{LogisticsCommand, LogisticsInput},
    };
    let mut w = world();
    let shipment = w
        .apply_logistics(LogisticsInput {
            input_id: "ordinary".into(),
            observed_at: Tick::ZERO,
            source: "host".into(),
            proof: "plain".into(),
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
        })
        .unwrap()
        .shipment;
    let before = w.clone();
    for (i, command) in [
        ContractCommand::Block {
            shipment,
            cause: "blocked".into(),
        },
        ContractCommand::Delay {
            shipment,
            new_arrival: Tick::new(8),
            cause: "late".into(),
        },
        ContractCommand::Lose {
            shipment,
            cause: "lost".into(),
        },
        ContractCommand::CancelShipment {
            by: AccountOwner::Organization(OrganizationId(1)),
            shipment,
            cause: "recalled".into(),
        },
    ]
    .into_iter()
    .enumerate()
    {
        assert!(
            w.apply_contract(input(&format!("reject-{i}"), 0, command))
                .is_err()
        );
        assert_eq!(w, before);
    }
}
