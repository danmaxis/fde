use fde_core::economy::{
    AccountId, AccountOwner, CapacityClaim, CapacityPoolId, ContractEventKind, ContractId, Economy,
    EconomyError, ProductionPlan, RouteSummary, ShipmentStatus, StockLocation, TariffSettlement,
};
use fde_core::resources::{Catalogue, ProductionAuthority, ResourceDefinition};
use fde_types::{OrganizationId, Quantity, ResourceId};

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

#[test]
fn opening_accounts_batch_matches_all_sequential_ids_balances_and_history() {
    use fde_core::economy::{OpeningAccount, OpeningStock};
    let mut sequential = setup();
    let mut openings = Vec::new();
    let mut ids = Vec::new();
    for actor in 1..=3 {
        let owner = AccountOwner::Person(fde_types::PersonId(actor));
        let account = sequential.create_account(owner, None).unwrap();
        ids.push(account);
        let cause = format!("opening-{actor}");
        sequential
            .initialize(account, ResourceId(1), q(5_000), &cause)
            .unwrap();
        openings.push(OpeningAccount {
            owner,
            location: None,
            stock: vec![OpeningStock {
                resource: ResourceId(1),
                quantity: q(5_000),
                cause,
            }],
        });
    }
    let (batched, generated_ids) = setup().with_opening_accounts(openings.clone()).unwrap();
    assert_eq!(ids, generated_ids);
    assert_eq!(
        serde_json::to_value(&sequential).unwrap(),
        serde_json::to_value(&batched).unwrap()
    );
    batched.validate().unwrap();
    assert!(batched.with_opening_accounts(openings.clone()).is_err());
    openings[1].stock[0].cause.clear();
    assert!(setup().with_opening_accounts(openings).is_err());
}
fn setup() -> Economy {
    let mut catalogue = Catalogue::new(Catalogue::SCHEMA_VERSION);
    let mut credits = ResourceDefinition::stock(ResourceId(1), "credits", "money", "credit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut goods = ResourceDefinition::stock(ResourceId(2), "food", "food", "unit");
    goods.transferable = true;
    catalogue.insert(goods).unwrap();
    Economy::new(catalogue)
}

#[test]
fn trade_reserves_both_sides_and_cancellation_releases_stock() {
    let mut e = setup();
    let seller = e
        .create_account(AccountOwner::Organization(OrganizationId(1)), None)
        .unwrap();
    let buyer = e
        .create_account(AccountOwner::Organization(OrganizationId(2)), None)
        .unwrap();
    e.initialize(seller, ResourceId(2), q(5_000), "seed")
        .unwrap();
    e.initialize(buyer, ResourceId(1), q(4_000), "seed")
        .unwrap();
    let id = e
        .make_offer(
            seller,
            buyer,
            ResourceId(2),
            q(2_000),
            ResourceId(1),
            q(1_000),
            fde_types::Tick::new(20),
            fde_types::Tick::new(1),
        )
        .unwrap();
    assert_eq!(
        e.try_balance(seller, ResourceId(2)).unwrap().reserved,
        q(2_000)
    );
    e.cancel_offer(id, fde_types::Tick::new(2)).unwrap();
    assert_eq!(e.try_available(seller, ResourceId(2)).unwrap(), q(5_000));
}

#[test]
fn accepted_trade_is_conserved_logged_and_completion_is_idempotent() {
    let mut e = setup();
    let s = e
        .create_account(AccountOwner::Organization(OrganizationId(1)), None)
        .unwrap();
    let b = e
        .create_account(AccountOwner::Organization(OrganizationId(2)), None)
        .unwrap();
    e.initialize(s, ResourceId(2), q(2_000), "seed").unwrap();
    e.initialize(b, ResourceId(1), q(1_000), "seed").unwrap();
    let offer = e
        .make_offer(
            s,
            b,
            ResourceId(2),
            q(1_000),
            ResourceId(1),
            q(500),
            fde_types::Tick::new(8),
            fde_types::Tick::new(1),
        )
        .unwrap();
    e.accept_offer(offer, fde_types::Tick::new(2)).unwrap();
    let after = e.clone();
    assert_eq!(
        e.accept_offer(offer, fde_types::Tick::new(3)),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, after);
    assert_eq!(e.try_available(b, ResourceId(2)).unwrap(), q(1_000));
    assert_eq!(e.try_available(s, ResourceId(1)).unwrap(), q(500));
    e.validate().unwrap();
}

#[test]
fn remote_trade_requires_route_and_origin_payment_account() {
    let mut e = setup();
    let seller = e
        .create_account(
            AccountOwner::Organization(OrganizationId(1)),
            Some(StockLocation(1)),
        )
        .unwrap();
    let owner = AccountOwner::Person(fde_types::PersonId(9));
    let buyer_goods = e.create_account(owner, Some(StockLocation(2))).unwrap();
    let buyer_funds = e.create_account(owner, Some(StockLocation(1))).unwrap();
    e.initialize(seller, ResourceId(2), q(2_000), "stock")
        .unwrap();
    e.initialize(buyer_funds, ResourceId(1), q(1_000), "funds")
        .unwrap();
    let offer = e
        .make_offer(
            seller,
            buyer_goods,
            ResourceId(2),
            q(1_000),
            ResourceId(1),
            q(500),
            fde_types::Tick::new(20),
            fde_types::Tick::new(1),
        )
        .unwrap();
    assert_eq!(
        e.accept_offer(offer, fde_types::Tick::new(2)),
        Err(EconomyError::InvalidLocation)
    );
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 3,
        capacity: q(1_000),
        risk: 0,
        maximum_accepted_risk: 100,
    };
    let tariff = TariffSettlement {
        payer: seller,
        recipient: seller,
        resource: ResourceId(1),
        amount: Quantity::ZERO,
    };
    let shipment = e
        .accept_offer_shipped(offer, buyer_funds, route, tariff, fde_types::Tick::new(2))
        .unwrap();
    assert_eq!(
        e.try_available(buyer_goods, ResourceId(2)).unwrap(),
        Quantity::ZERO
    );
    assert_eq!(e.try_available(seller, ResourceId(1)).unwrap(), q(500));
    e.arrive(shipment, fde_types::Tick::new(5)).unwrap();
    assert_eq!(
        e.try_available(buyer_goods, ResourceId(2)).unwrap(),
        q(1_000)
    );
    e.validate().unwrap();
    let json = serde_json::to_string(&e).unwrap();
    assert_eq!(serde_json::from_str::<Economy>(&json).unwrap(), e);
}

#[test]
fn production_requires_fde_authority_and_real_conditions_and_shipment_arrives_once() {
    let mut e = setup();
    let a = e
        .create_account(
            AccountOwner::Organization(OrganizationId(1)),
            Some(StockLocation(10)),
        )
        .unwrap();
    let b = e
        .create_account(
            AccountOwner::Organization(OrganizationId(2)),
            Some(StockLocation(11)),
        )
        .unwrap();
    let game_recipe = e
        .register_recipe(
            "native mill",
            ResourceId(2),
            q(2_000),
            q(2_000),
            vec![],
            ProductionAuthority::Game,
        )
        .unwrap();
    let game_plan = ProductionPlan {
        account: a,
        recipe: game_recipe,
        quantity: q(1_000),
        labor: q(1_000),
        access_granted: true,
        maintenance_current: true,
    };
    assert_eq!(
        e.produce(&game_plan, fde_types::Tick::new(1)),
        Err(EconomyError::NativeAuthority)
    );
    let recipe = e
        .register_recipe(
            "fde mill",
            ResourceId(2),
            q(2_000),
            q(2_000),
            vec![],
            ProductionAuthority::Fde,
        )
        .unwrap();
    let plan = ProductionPlan {
        account: a,
        recipe,
        quantity: q(1_000),
        labor: q(1_000),
        access_granted: true,
        maintenance_current: true,
    };
    e.produce(&plan, fde_types::Tick::new(1)).unwrap();
    let toll = e
        .create_account(
            AccountOwner::Organization(OrganizationId(3)),
            Some(StockLocation(10)),
        )
        .unwrap();
    e.initialize(a, ResourceId(1), q(2_000), "fees").unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(10), StockLocation(11)],
        duration: 3,
        capacity: q(1_000),
        risk: 25,
        maximum_accepted_risk: 50,
    };
    let fee = TariffSettlement {
        payer: a,
        recipient: toll,
        resource: ResourceId(1),
        amount: q(500),
    };
    let ship = e
        .dispatch(
            a,
            b,
            ResourceId(2),
            q(500),
            route,
            fee,
            fde_types::Tick::new(2),
        )
        .unwrap();
    assert_eq!(e.try_available(b, ResourceId(2)).unwrap(), Quantity::ZERO);
    e.arrive(ship, fde_types::Tick::new(5)).unwrap();
    e.arrive(ship, fde_types::Tick::new(6)).unwrap();
    assert_eq!(e.try_available(b, ResourceId(2)).unwrap(), q(500));
    assert_eq!(e.shipments[&ship].status, ShipmentStatus::Delivered);
    assert_eq!(e.try_available(toll, ResourceId(1)).unwrap(), q(500));
    assert_eq!(e.delivery_trust(a, b), Some(1000));
    let relation = e
        .assess_dependence(b, a, ResourceId(2), q(1_000), q(1_000), 0)
        .unwrap();
    assert_eq!(relation.influence, 1000);
    assert_eq!(relation.shared_risk_load, 25);
}

#[test]
fn wages_settle_once_per_period() {
    let mut e = setup();
    let employer = e
        .create_account(AccountOwner::Organization(OrganizationId(1)), None)
        .unwrap();
    let worker = e
        .create_account(AccountOwner::Person(fde_types::PersonId(2)), None)
        .unwrap();
    e.initialize(worker, ResourceId(1), q(2_000), "earned_income")
        .unwrap();
    let contract = e
        .create_contract(
            worker,
            employer,
            ResourceId(2),
            ResourceId(1),
            Quantity::ZERO,
            q(2_000),
            10,
            fde_types::Tick::ZERO,
        )
        .unwrap();
    assert!(
        e.settle_contract_period(contract, fde_types::Tick::new(11))
            .unwrap()
    );
    assert!(
        !e.settle_contract_period(contract, fde_types::Tick::new(12))
            .unwrap()
    );
    assert_eq!(e.try_available(employer, ResourceId(1)).unwrap(), q(2_000));
}

#[test]
fn explicit_contract_suspension_and_cancellation_release_future_reservations() {
    let mut e = setup();
    let customer = e
        .create_account(AccountOwner::Person(fde_types::PersonId(4)), None)
        .unwrap();
    let provider = e
        .create_account(AccountOwner::Organization(OrganizationId(5)), None)
        .unwrap();
    e.initialize(customer, ResourceId(1), q(2_000), "income")
        .unwrap();
    e.initialize(provider, ResourceId(2), q(2_000), "inventory")
        .unwrap();
    let id = e
        .create_contract(
            customer,
            provider,
            ResourceId(2),
            ResourceId(1),
            q(1_000),
            q(1_000),
            10,
            fde_types::Tick::ZERO,
        )
        .unwrap();
    assert_eq!(
        e.try_balance(customer, ResourceId(1)).unwrap().reserved,
        q(1_000)
    );
    e.suspend_contract(id, fde_types::Tick::new(1), "review")
        .unwrap();
    assert_eq!(e.try_available(customer, ResourceId(1)).unwrap(), q(2_000));
    assert!(e.contracts[&id].suspended);
    e.resume_contract(id, fde_types::Tick::new(2)).unwrap();
    assert!(e.contracts[&id].active);
    e.cancel_contract(id, fde_types::Tick::new(3)).unwrap();
    assert!(!e.contracts[&id].active);
    assert_eq!(e.try_available(customer, ResourceId(1)).unwrap(), q(2_000));
    e.validate().unwrap();
    let json = serde_json::to_string(&e).unwrap();
    assert_eq!(serde_json::from_str::<Economy>(&json).unwrap(), e);
}

#[test]
fn scarcity_dependency_and_nonbinding_inputs_are_deterministic() {
    assert!(Economy::scarcity_price(q(1_000), q(2_000), q(1_000)).unwrap() > q(1_000));
    assert!(
        Economy::dependence_strength(q(1_000), q(1_000), 0)
            > Economy::dependence_strength(q(1_000), q(1_000), 2)
    );
    assert_eq!(
        Economy::operational_capacity(
            &[(q(10_000), q(1_000)), (q(2_000), q(1_000))],
            9,
            9,
            9,
            9,
            true,
            true
        ),
        2
    );
    assert_eq!(
        Economy::operational_capacity(&[(q(10_000), q(1_000))], 9, 9, 9, 9, false, true),
        0
    );
}

#[test]
fn blocked_shipment_requires_explicit_loss_and_records_sink() {
    let mut e = setup();
    let a = e
        .create_account(
            AccountOwner::Organization(OrganizationId(1)),
            Some(StockLocation(1)),
        )
        .unwrap();
    let b = e
        .create_account(
            AccountOwner::Organization(OrganizationId(2)),
            Some(StockLocation(2)),
        )
        .unwrap();
    e.initialize(a, ResourceId(2), q(3_000), "seed").unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 3,
        capacity: q(1_000),
        risk: 0,
        maximum_accepted_risk: 1000,
    };
    let tariff = TariffSettlement {
        payer: a,
        recipient: a,
        resource: ResourceId(1),
        amount: Quantity::ZERO,
    };
    let id = e
        .dispatch(
            a,
            b,
            ResourceId(2),
            q(1_000),
            route,
            tariff,
            fde_types::Tick::new(1),
        )
        .unwrap();
    e.block_shipment(id, fde_types::Tick::new(2), "route_blocked")
        .unwrap();
    assert_eq!(
        e.try_balance(a, ResourceId(2)).unwrap().in_transit,
        q(1_000)
    );
    e.delay_shipment(
        id,
        fde_types::Tick::new(10),
        fde_types::Tick::new(3),
        "storm_delay",
    )
    .unwrap();
    assert_eq!(e.shipments[&id].arrival_at, fde_types::Tick::new(10));
    e.lose_shipment(id, fde_types::Tick::new(11), "route_loss")
        .unwrap();
    assert_eq!(
        e.try_balance(a, ResourceId(2)).unwrap().in_transit,
        Quantity::ZERO
    );
    assert_eq!(e.shipments[&id].status, ShipmentStatus::Lost);
    assert!(
        e.shipment_events
            .iter()
            .any(|x| x.shipment == id && x.kind == fde_core::economy::ShipmentEventKind::Delayed)
    );
}

#[test]
fn transfer_is_conserved_and_failed_spend_is_atomic() {
    let mut e = setup();
    let a = e
        .create_account(
            AccountOwner::Organization(OrganizationId(1)),
            Some(StockLocation(1)),
        )
        .unwrap();
    let b = e
        .create_account(
            AccountOwner::Organization(OrganizationId(2)),
            Some(StockLocation(1)),
        )
        .unwrap();
    e.initialize(a, ResourceId(1), q(10_000), "scenario_seed")
        .unwrap();
    e.transfer(a, b, ResourceId(1), q(4_000), fde_types::Tick::new(1))
        .unwrap();
    assert_eq!(e.try_available(a, ResourceId(1)).unwrap(), q(6_000));
    assert_eq!(e.try_available(b, ResourceId(1)).unwrap(), q(4_000));
    let before = e.clone();
    assert_eq!(
        e.consume(a, ResourceId(1), q(7_000), fde_types::Tick::new(2)),
        Err(EconomyError::InsufficientAvailable)
    );
    assert_eq!(e, before);
}

#[test]
fn state_roundtrips_with_json_map_keys_and_history() {
    let mut e = setup();
    let a = e
        .create_account(AccountOwner::Organization(OrganizationId(7)), None)
        .unwrap();
    e.initialize(a, ResourceId(1), q(2_000), "scenario_seed")
        .unwrap();
    let json = serde_json::to_string(&e).unwrap();
    let restored: Economy = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, e);
    restored.validate().unwrap();
}

#[test]
fn typed_queries_distinguish_unknown_accounts_from_known_zero() {
    let mut e = setup();
    assert_eq!(
        e.try_available(fde_core::economy::AccountId(999), ResourceId(1)),
        Err(EconomyError::UnknownAccount)
    );
    let a = e
        .create_account(AccountOwner::Organization(OrganizationId(1)), None)
        .unwrap();
    assert_eq!(e.try_available(a, ResourceId(1)).unwrap(), Quantity::ZERO);
    assert_eq!(
        e.try_available(a, ResourceId(999)),
        Err(EconomyError::UnknownResource)
    );
}

#[test]
fn nontransferable_stock_can_be_initialized_consumed_and_reserved_but_not_traded() {
    let mut e = setup();
    let mut private = ResourceDefinition::stock(ResourceId(3), "private_stock", "units", "unit");
    private.transferable = false;
    e.catalogue.insert(private).unwrap();
    let a = e
        .create_account(AccountOwner::Organization(OrganizationId(1)), None)
        .unwrap();
    let b = e
        .create_account(AccountOwner::Organization(OrganizationId(2)), None)
        .unwrap();
    e.initialize(a, ResourceId(3), q(2_000), "import").unwrap();
    let reservation = e
        .reserve(a, ResourceId(3), q(1_000), "work", fde_types::Tick::new(1))
        .unwrap();
    e.release(reservation, fde_types::Tick::new(2)).unwrap();
    e.consume(a, ResourceId(3), q(500), fde_types::Tick::new(3))
        .unwrap();
    let before = e.clone();
    assert_eq!(
        e.make_offer(
            a,
            b,
            ResourceId(3),
            q(100),
            ResourceId(1),
            Quantity::ZERO,
            fde_types::Tick::new(10),
            fde_types::Tick::new(4)
        ),
        Err(EconomyError::NotTransferable)
    );
    assert_eq!(e, before);
    assert_eq!(
        e.transfer(a, b, ResourceId(3), q(1), fde_types::Tick::new(4)),
        Err(EconomyError::NotTransferable)
    );
}

#[test]
fn malformed_allocator_and_reservation_aggregate_are_rejected_on_json_ingress() {
    let mut e = setup();
    let a = e
        .create_account(AccountOwner::Organization(OrganizationId(1)), None)
        .unwrap();
    e.initialize(a, ResourceId(1), q(3_000), "seed").unwrap();
    e.reserve(a, ResourceId(1), q(1_000), "hold", fde_types::Tick::new(1))
        .unwrap();
    let mut value: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    value["next_account"] = serde_json::json!(a.0);
    assert!(serde_json::from_value::<Economy>(value).is_err());
    let mut value: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    value["reservations"] = serde_json::json!({});
    assert!(serde_json::from_value::<Economy>(value).is_err());
}

#[test]
fn allocator_overflow_is_atomic_and_price_zero_supply_is_explicit() {
    let mut e = setup();
    let a = e
        .create_account(AccountOwner::Organization(OrganizationId(1)), None)
        .unwrap();
    let mut value: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    value["next_account"] = serde_json::json!(u64::MAX);
    e = serde_json::from_value(value).unwrap();
    let before = e.clone();
    assert_eq!(
        e.create_account(AccountOwner::Organization(OrganizationId(2)), None),
        Err(EconomyError::Overflow)
    );
    assert_eq!(e, before);
    assert_eq!(
        Economy::scarcity_price(q(1000), q(2000), Quantity::ZERO),
        Err(EconomyError::NoSupply)
    );
    let _ = a;
}

#[test]
fn active_route_capacity_is_aggregate_and_inaccessible_stock_is_not_available() {
    let mut e = setup();
    let a = e
        .create_account(
            AccountOwner::Organization(OrganizationId(1)),
            Some(StockLocation(1)),
        )
        .unwrap();
    let b = e
        .create_account(
            AccountOwner::Organization(OrganizationId(2)),
            Some(StockLocation(2)),
        )
        .unwrap();
    e.initialize(a, ResourceId(2), q(2_000), "seed").unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 2,
        capacity: q(1_000),
        risk: 0,
        maximum_accepted_risk: 10,
    };
    let fee = TariffSettlement {
        payer: a,
        recipient: a,
        resource: ResourceId(1),
        amount: Quantity::ZERO,
    };
    let first = e
        .dispatch(
            a,
            b,
            ResourceId(2),
            q(600),
            route.clone(),
            fee,
            fde_types::Tick::new(1),
        )
        .unwrap();
    let before = e.clone();
    assert_eq!(
        e.dispatch(
            a,
            b,
            ResourceId(2),
            q(500),
            route,
            fee,
            fde_types::Tick::new(1)
        ),
        Err(EconomyError::InvalidRouteCapacity)
    );
    assert_eq!(e, before);
    e.block_shipment(first, fde_types::Tick::new(2), "bridge_closed")
        .unwrap();
    e.set_inaccessible(
        a,
        ResourceId(2),
        q(500),
        true,
        fde_types::Tick::new(2),
        "access_revoked",
    )
    .unwrap();
    assert_eq!(e.try_available(a, ResourceId(2)).unwrap(), q(900));
    assert_eq!(
        e.try_balance(a, ResourceId(2)).unwrap().inaccessible,
        q(500)
    );
    e.set_inaccessible(
        a,
        ResourceId(2),
        q(500),
        false,
        fde_types::Tick::new(3),
        "access_restored",
    )
    .unwrap();
    e.validate().unwrap();
}

#[test]
fn json_ingress_rejects_cargo_bucket_and_ledger_history_corruption() {
    let mut e = setup();
    let a = e
        .create_account(
            AccountOwner::Organization(OrganizationId(1)),
            Some(StockLocation(1)),
        )
        .unwrap();
    let b = e
        .create_account(
            AccountOwner::Organization(OrganizationId(2)),
            Some(StockLocation(2)),
        )
        .unwrap();
    e.initialize(a, ResourceId(2), q(1_000), "seed").unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 2,
        capacity: q(1_000),
        risk: 0,
        maximum_accepted_risk: 10,
    };
    let fee = TariffSettlement {
        payer: a,
        recipient: a,
        resource: ResourceId(1),
        amount: Quantity::ZERO,
    };
    e.dispatch(
        a,
        b,
        ResourceId(2),
        q(500),
        route,
        fee,
        fde_types::Tick::new(1),
    )
    .unwrap();
    let mut value: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    value["shipments"] = serde_json::json!({});
    assert!(serde_json::from_value::<Economy>(value).is_err());
    let mut value: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    value["ledger"][0]["quantity"] = serde_json::json!(2_000);
    assert!(serde_json::from_value::<Economy>(value).is_err());
}

#[test]
fn route_capacity_and_risk_rejections_leave_tariff_and_cargo_unchanged() {
    let mut e = setup();
    let a = e
        .create_account(
            AccountOwner::Organization(OrganizationId(1)),
            Some(StockLocation(1)),
        )
        .unwrap();
    let b = e
        .create_account(
            AccountOwner::Organization(OrganizationId(2)),
            Some(StockLocation(2)),
        )
        .unwrap();
    let toll = e
        .create_account(
            AccountOwner::Organization(OrganizationId(3)),
            Some(StockLocation(1)),
        )
        .unwrap();
    e.initialize(a, ResourceId(2), q(2_000), "stock").unwrap();
    e.initialize(a, ResourceId(1), q(2_000), "money").unwrap();
    let fee = TariffSettlement {
        payer: a,
        recipient: toll,
        resource: ResourceId(1),
        amount: q(500),
    };
    let too_small = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 2,
        capacity: q(400),
        risk: 0,
        maximum_accepted_risk: 10,
    };
    let before = e.clone();
    assert_eq!(
        e.dispatch(
            a,
            b,
            ResourceId(2),
            q(500),
            too_small,
            fee,
            fde_types::Tick::new(1)
        ),
        Err(EconomyError::InvalidRouteCapacity)
    );
    assert_eq!(e, before);
    let too_risky = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 2,
        capacity: q(500),
        risk: 11,
        maximum_accepted_risk: 10,
    };
    assert_eq!(
        e.dispatch(
            a,
            b,
            ResourceId(2),
            q(500),
            too_risky,
            fee,
            fde_types::Tick::new(1)
        ),
        Err(EconomyError::ExcessiveRouteRisk)
    );
    assert_eq!(e, before);
    let valid_route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 2,
        capacity: q(500),
        risk: 0,
        maximum_accepted_risk: 10,
    };
    let excessive_tariff = TariffSettlement {
        payer: a,
        recipient: toll,
        resource: ResourceId(1),
        amount: q(3_000),
    };
    assert_eq!(
        e.dispatch(
            a,
            b,
            ResourceId(2),
            q(500),
            valid_route,
            excessive_tariff,
            fde_types::Tick::new(1)
        ),
        Err(EconomyError::InsufficientAvailable)
    );
    assert_eq!(e, before);
}

#[test]
fn contract_delivery_is_provider_to_customer_and_arrears_are_caught_up_once() {
    let mut e = setup();
    let customer = e
        .create_account(AccountOwner::Person(fde_types::PersonId(1)), None)
        .unwrap();
    let provider = e
        .create_account(AccountOwner::Organization(OrganizationId(2)), None)
        .unwrap();
    e.initialize(customer, ResourceId(1), q(1_000), "customer_funds")
        .unwrap();
    e.initialize(provider, ResourceId(2), q(1_000), "provider_stock")
        .unwrap();
    let before = e.clone();
    assert_eq!(
        e.create_contract(
            fde_core::economy::AccountId(999),
            provider,
            ResourceId(2),
            ResourceId(1),
            q(1_000),
            q(1_000),
            10,
            fde_types::Tick::ZERO
        ),
        Err(EconomyError::UnknownAccount)
    );
    assert_eq!(e, before);
    let id = e
        .create_contract(
            customer,
            provider,
            ResourceId(2),
            ResourceId(1),
            q(1_000),
            q(1_000),
            10,
            fde_types::Tick::ZERO,
        )
        .unwrap();
    assert_eq!(
        e.try_available(provider, ResourceId(2)).unwrap(),
        Quantity::ZERO
    );
    assert_eq!(
        e.try_available(customer, ResourceId(1)).unwrap(),
        Quantity::ZERO
    );
    e.defer_contract_period(id, fde_types::Tick::new(11), "delivery_interrupted")
        .unwrap();
    assert_eq!(e.contracts[&id].arrears, 1);
    e.initialize(customer, ResourceId(1), q(1_000), "new_income")
        .unwrap();
    e.initialize(provider, ResourceId(2), q(1_000), "new_supply")
        .unwrap();
    assert!(
        e.settle_contract_period(id, fde_types::Tick::new(21))
            .unwrap()
    );
    assert_eq!(e.try_available(customer, ResourceId(2)).unwrap(), q(2_000));
    assert_eq!(e.try_available(provider, ResourceId(1)).unwrap(), q(2_000));
    assert_eq!(e.contracts[&id].arrears, 0);
    assert!(
        !e.settle_contract_period(id, fde_types::Tick::new(22))
            .unwrap()
    );
    e.validate().unwrap();
    let json = serde_json::to_string(&e).unwrap();
    assert_eq!(serde_json::from_str::<Economy>(&json).unwrap(), e);
}

#[test]
fn recipe_cost_execution_and_overflow_are_checked_and_atomic() {
    let mut e = setup();
    let a = e
        .create_account(AccountOwner::Organization(OrganizationId(1)), None)
        .unwrap();
    e.initialize(a, ResourceId(1), q(500), "input").unwrap();
    let recipe = e
        .register_recipe(
            "processor",
            ResourceId(2),
            q(2_000),
            q(2_000),
            vec![(ResourceId(1), q(1_000))],
            ProductionAuthority::Fde,
        )
        .unwrap();
    let plan = ProductionPlan {
        account: a,
        recipe,
        quantity: q(1_000),
        labor: q(1_000),
        access_granted: true,
        maintenance_current: true,
    };
    e.produce(&plan, fde_types::Tick::new(1)).unwrap();
    assert_eq!(e.try_available(a, ResourceId(1)).unwrap(), Quantity::ZERO);
    assert_eq!(e.try_available(a, ResourceId(2)).unwrap(), q(1_000));
    let before = e.clone();
    assert_eq!(
        e.execute_costs(
            a,
            &[(ResourceId(2), q(900)), (ResourceId(2), q(200))],
            fde_types::Tick::new(2),
            "operation"
        ),
        Err(EconomyError::InsufficientAvailable)
    );
    assert_eq!(e, before);
    let max = Quantity::from_scaled(i64::MAX).unwrap();
    assert_eq!(
        Economy::scarcity_price(max, max, q(1)),
        Err(EconomyError::Overflow)
    );
    assert_eq!(
        Economy::operational_capacity(
            &[(max, q(1))],
            u32::MAX,
            u32::MAX,
            u32::MAX,
            u32::MAX,
            true,
            true
        ),
        u32::MAX
    );
}

#[test]
fn diverted_shipment_changes_delivery_customer_and_cancellation_returns_cargo() {
    let mut e = setup();
    let a = e
        .create_account(
            AccountOwner::Organization(OrganizationId(1)),
            Some(StockLocation(1)),
        )
        .unwrap();
    let b = e
        .create_account(
            AccountOwner::Organization(OrganizationId(2)),
            Some(StockLocation(2)),
        )
        .unwrap();
    let c = e
        .create_account(
            AccountOwner::Organization(OrganizationId(3)),
            Some(StockLocation(3)),
        )
        .unwrap();
    e.initialize(a, ResourceId(2), q(3_000), "stock").unwrap();
    let initial = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 2,
        capacity: q(2_000),
        risk: 10,
        maximum_accepted_risk: 20,
    };
    let no_fee = TariffSettlement {
        payer: a,
        recipient: a,
        resource: ResourceId(1),
        amount: Quantity::ZERO,
    };
    let id = e
        .dispatch(
            a,
            b,
            ResourceId(2),
            q(1_000),
            initial.clone(),
            no_fee,
            fde_types::Tick::new(1),
        )
        .unwrap();
    let diverted = RouteSummary {
        locations: vec![StockLocation(2), StockLocation(3)],
        duration: 3,
        capacity: q(1_500),
        risk: 30,
        maximum_accepted_risk: 40,
    };
    e.divert_shipment(id, c, diverted, no_fee, fde_types::Tick::new(2))
        .unwrap();
    e.resume_diverted(id, fde_types::Tick::new(3), "route_confirmed")
        .unwrap();
    e.arrive(id, fde_types::Tick::new(5)).unwrap();
    assert_eq!(e.try_available(c, ResourceId(2)).unwrap(), q(1_000));
    assert_eq!(e.delivery_trust(a, c), Some(1000));
    let second = e
        .dispatch(
            a,
            b,
            ResourceId(2),
            q(500),
            initial,
            no_fee,
            fde_types::Tick::new(6),
        )
        .unwrap();
    e.cancel_shipment(second, fde_types::Tick::new(7), "cancelled_by_dispatcher")
        .unwrap();
    assert_eq!(e.try_available(a, ResourceId(2)).unwrap(), q(2_000));
    e.validate().unwrap();
}

#[test]
fn shipment_events_reject_backdating_atomically_and_roundtrip_history() {
    let mut e = setup();
    let a = e
        .create_account(
            AccountOwner::Organization(OrganizationId(31)),
            Some(StockLocation(31)),
        )
        .unwrap();
    let b = e
        .create_account(
            AccountOwner::Organization(OrganizationId(32)),
            Some(StockLocation(32)),
        )
        .unwrap();
    e.initialize(a, ResourceId(2), q(2_000), "shipment_seed")
        .unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(31), StockLocation(32)],
        duration: 3,
        capacity: q(2_000),
        risk: 0,
        maximum_accepted_risk: 10,
    };
    let tariff = TariffSettlement {
        payer: a,
        recipient: a,
        resource: ResourceId(1),
        amount: Quantity::ZERO,
    };
    let id = e
        .dispatch(
            a,
            b,
            ResourceId(2),
            q(1_000),
            route.clone(),
            tariff,
            fde_types::Tick::new(10),
        )
        .unwrap();
    e.divert_shipment(id, b, route, tariff, fde_types::Tick::new(100))
        .unwrap();
    let diverted = e.clone();
    assert_eq!(
        e.resume_diverted(id, fde_types::Tick::new(99), "backdated_resume"),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, diverted);
    e.resume_diverted(id, fde_types::Tick::new(200), "resume")
        .unwrap();
    let before = e.clone();
    assert_eq!(
        e.arrive(id, fde_types::Tick::new(103)),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, before);
    assert_eq!(e.shipments[&id].status, ShipmentStatus::InTransit);
    assert!(e.shipment_events.last().unwrap().tick == fde_types::Tick::new(200));
    e.arrive(id, fde_types::Tick::new(203)).unwrap();
    let arrived = e.clone();
    assert_eq!(
        e.cancel_shipment(id, fde_types::Tick::new(202), "late_cancel"),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, arrived);
    assert_eq!(
        serde_json::from_str::<Economy>(&serde_json::to_string(&e).unwrap()).unwrap(),
        e
    );
    assert_ne!(before, e);
}

#[test]
fn shipment_loss_cancel_and_contract_events_reject_backdating_without_mutation() {
    let mut e = setup();
    let a = e
        .create_account(
            AccountOwner::Organization(OrganizationId(41)),
            Some(StockLocation(41)),
        )
        .unwrap();
    let b = e
        .create_account(
            AccountOwner::Organization(OrganizationId(42)),
            Some(StockLocation(42)),
        )
        .unwrap();
    e.initialize(a, ResourceId(2), q(2_000), "shipment_seed")
        .unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(41), StockLocation(42)],
        duration: 3,
        capacity: q(2_000),
        risk: 0,
        maximum_accepted_risk: 10,
    };
    let tariff = TariffSettlement {
        payer: a,
        recipient: a,
        resource: ResourceId(1),
        amount: Quantity::ZERO,
    };
    let id = e
        .dispatch(
            a,
            b,
            ResourceId(2),
            q(500),
            route,
            tariff,
            fde_types::Tick::new(10),
        )
        .unwrap();
    e.block_shipment(id, fde_types::Tick::new(12), "blocked")
        .unwrap();
    let before = e.clone();
    assert_eq!(
        e.lose_shipment(id, fde_types::Tick::new(11), "backdated_loss"),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, before);
    assert_eq!(
        e.cancel_shipment(id, fde_types::Tick::new(11), "backdated_cancel"),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, before);

    let c = e
        .create_account(AccountOwner::Person(fde_types::PersonId(43)), None)
        .unwrap();
    let p = e
        .create_account(AccountOwner::Organization(OrganizationId(44)), None)
        .unwrap();
    e.initialize(c, ResourceId(1), q(2_000), "customer_seed")
        .unwrap();
    e.initialize(p, ResourceId(2), q(2_000), "provider_seed")
        .unwrap();
    let contract = e
        .create_contract(
            c,
            p,
            ResourceId(2),
            ResourceId(1),
            q(500),
            q(500),
            10,
            fde_types::Tick::new(5),
        )
        .unwrap();
    let state = e.clone();
    assert_eq!(
        e.defer_contract_period(contract, fde_types::Tick::new(9), "early"),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, state);
    assert_eq!(
        e.cancel_contract(contract, fde_types::Tick::new(4)),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, state);
    assert_eq!(
        e.settle_contract_period(contract, fde_types::Tick::new(4)),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, state);
}

#[test]
fn malformed_trust_duplicates_and_negative_quantity_json_are_rejected() {
    let mut e = setup();
    let a = e
        .create_account(AccountOwner::Organization(OrganizationId(51)), None)
        .unwrap();
    let b = e
        .create_account(AccountOwner::Organization(OrganizationId(52)), None)
        .unwrap();
    e.initialize(a, ResourceId(2), q(1_000), "seed").unwrap();
    let offer = e
        .make_offer(
            a,
            b,
            ResourceId(2),
            q(1_000),
            ResourceId(1),
            Quantity::ZERO,
            fde_types::Tick::new(10),
            fde_types::Tick::new(1),
        )
        .unwrap();
    e.accept_offer(offer, fde_types::Tick::new(2)).unwrap();
    let mut value: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    let duplicate = value["delivery_trust"][0].clone();
    value["delivery_trust"]
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    assert!(serde_json::from_value::<Economy>(value).is_err());
    let mut value: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    let account_key = a.0.to_string();
    value["accounts"][&account_key]["balances"]["2"]["available"] = serde_json::json!(-1);
    assert!(serde_json::from_value::<Economy>(value).is_err());
}

#[test]
fn shared_capacity_pool_rejects_overlapping_route_claim_without_charging_tariff() {
    let mut e = setup();
    let a = e
        .create_account(
            AccountOwner::Organization(OrganizationId(61)),
            Some(StockLocation(1)),
        )
        .unwrap();
    let mid = e
        .create_account(
            AccountOwner::Organization(OrganizationId(62)),
            Some(StockLocation(2)),
        )
        .unwrap();
    let b = e
        .create_account(
            AccountOwner::Organization(OrganizationId(63)),
            Some(StockLocation(3)),
        )
        .unwrap();
    let c = e
        .create_account(
            AccountOwner::Organization(OrganizationId(64)),
            Some(StockLocation(4)),
        )
        .unwrap();
    let toll = e
        .create_account(
            AccountOwner::Organization(OrganizationId(65)),
            Some(StockLocation(1)),
        )
        .unwrap();
    e.initialize(a, ResourceId(2), q(2_000), "goods").unwrap();
    e.initialize(mid, ResourceId(2), q(2_000), "goods").unwrap();
    e.initialize(a, ResourceId(1), q(2_000), "money").unwrap();
    e.register_capacity_pool(CapacityPoolId(9), q(1_000), "standard_load")
        .unwrap();
    let one = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2), StockLocation(3)],
        duration: 5,
        capacity: q(1_000),
        risk: 0,
        maximum_accepted_risk: 10,
    };
    let two = RouteSummary {
        locations: vec![StockLocation(2), StockLocation(3), StockLocation(4)],
        ..one.clone()
    };
    let claim = |n| {
        vec![CapacityClaim {
            pool: CapacityPoolId(9),
            normalized_quantity: q(n),
            unit_profile: "standard_load".into(),
        }]
    };
    let fee = TariffSettlement {
        payer: a,
        recipient: toll,
        resource: ResourceId(1),
        amount: q(200),
    };
    e.dispatch_with_claims(
        a,
        b,
        ResourceId(2),
        q(600),
        one,
        fee,
        claim(600),
        fde_types::Tick::new(1),
    )
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Economy>(&serde_json::to_string(&e).unwrap()).unwrap(),
        e
    );
    let before = e.clone();
    assert_eq!(
        e.dispatch_with_claims(
            mid,
            c,
            ResourceId(2),
            q(500),
            two,
            fee,
            claim(500),
            fde_types::Tick::new(1)
        ),
        Err(EconomyError::InvalidRouteCapacity)
    );
    assert_eq!(e, before);
    assert_eq!(e.try_available(mid, ResourceId(1)).unwrap(), Quantity::ZERO);
}

#[test]
fn remote_recurring_contract_escrows_payment_until_idempotent_arrival() {
    let mut e = setup();
    let owner = AccountOwner::Person(fde_types::PersonId(71));
    let customer = e.create_account(owner, Some(StockLocation(2))).unwrap();
    let escrow = e.create_account(owner, Some(StockLocation(1))).unwrap();
    let provider = e
        .create_account(
            AccountOwner::Organization(OrganizationId(72)),
            Some(StockLocation(1)),
        )
        .unwrap();
    e.initialize(escrow, ResourceId(1), q(2_000), "funds")
        .unwrap();
    e.initialize(provider, ResourceId(2), q(2_000), "inventory")
        .unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 4,
        capacity: q(2_000),
        risk: 0,
        maximum_accepted_risk: 100,
    };
    let contract = e
        .create_remote_contract(
            customer,
            provider,
            escrow,
            ResourceId(2),
            ResourceId(1),
            q(500),
            q(500),
            10,
            route,
            fde_types::Tick::ZERO,
        )
        .unwrap();
    assert_eq!(
        e.try_available(customer, ResourceId(2)).unwrap(),
        Quantity::ZERO
    );
    assert_eq!(
        e.try_balance(escrow, ResourceId(1)).unwrap().reserved,
        q(500)
    );
    let shipment = e
        .dispatch_remote_contract_period(contract, fde_types::Tick::new(10))
        .unwrap();
    assert_eq!(
        e.dispatch_remote_contract_period(contract, fde_types::Tick::new(10))
            .unwrap(),
        shipment
    );
    assert_eq!(
        e.try_available(customer, ResourceId(2)).unwrap(),
        Quantity::ZERO
    );
    assert_eq!(
        e.try_balance(provider, ResourceId(1)).unwrap().available,
        Quantity::ZERO
    );
    e.arrive(shipment, fde_types::Tick::new(14)).unwrap();
    let arrived = e.clone();
    e.arrive(shipment, fde_types::Tick::new(14)).unwrap();
    assert_eq!(e, arrived);
    assert_eq!(e.try_available(customer, ResourceId(2)).unwrap(), q(500));
    assert_eq!(e.try_available(provider, ResourceId(1)).unwrap(), q(500));
    assert_eq!(
        serde_json::from_str::<Economy>(&serde_json::to_string(&e).unwrap()).unwrap(),
        e
    );
}

#[test]
fn remote_contract_failure_cancels_pending_cargo_and_contract_cancel_releases_escrow() {
    let mut e = setup();
    let owner = AccountOwner::Person(fde_types::PersonId(91));
    let customer = e.create_account(owner, Some(StockLocation(2))).unwrap();
    let escrow = e.create_account(owner, Some(StockLocation(1))).unwrap();
    let provider = e
        .create_account(
            AccountOwner::Organization(OrganizationId(92)),
            Some(StockLocation(1)),
        )
        .unwrap();
    e.initialize(escrow, ResourceId(1), q(3_000), "funds")
        .unwrap();
    e.initialize(provider, ResourceId(2), q(3_000), "inventory")
        .unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 3,
        capacity: q(2_000),
        risk: 0,
        maximum_accepted_risk: 20,
    };
    let contract = e
        .create_remote_contract(
            customer,
            provider,
            escrow,
            ResourceId(2),
            ResourceId(1),
            q(500),
            q(500),
            10,
            route.clone(),
            fde_types::Tick::ZERO,
        )
        .unwrap();
    let ship = e
        .dispatch_remote_contract_period(contract, fde_types::Tick::new(10))
        .unwrap();
    e.fail_contract(contract, fde_types::Tick::new(11), "provider_default")
        .unwrap();
    assert_eq!(e.shipments[&ship].status, ShipmentStatus::Cancelled);
    assert!(e.contracts[&contract].failed);
    assert_eq!(
        e.try_balance(escrow, ResourceId(1)).unwrap().reserved,
        Quantity::ZERO
    );
    let second = e
        .create_remote_contract(
            customer,
            provider,
            escrow,
            ResourceId(2),
            ResourceId(1),
            q(500),
            q(500),
            10,
            route,
            fde_types::Tick::new(12),
        )
        .unwrap();
    e.cancel_contract(second, fde_types::Tick::new(13)).unwrap();
    assert!(!e.contracts[&second].active);
    assert_eq!(
        e.try_balance(escrow, ResourceId(1)).unwrap().reserved,
        Quantity::ZERO
    );
    e.validate().unwrap();
}

#[test]
fn remote_contract_block_cancel_and_catchup_preserve_arrears_and_escrow() {
    let mut e = setup();
    let owner = AccountOwner::Person(fde_types::PersonId(81));
    let customer = e.create_account(owner, Some(StockLocation(2))).unwrap();
    let escrow = e.create_account(owner, Some(StockLocation(1))).unwrap();
    let provider = e
        .create_account(
            AccountOwner::Organization(OrganizationId(82)),
            Some(StockLocation(1)),
        )
        .unwrap();
    e.initialize(escrow, ResourceId(1), q(3_000), "funds")
        .unwrap();
    e.initialize(provider, ResourceId(2), q(3_000), "inventory")
        .unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 4,
        capacity: q(3_000),
        risk: 0,
        maximum_accepted_risk: 20,
    };
    e.register_capacity_pool(CapacityPoolId(81), q(1_500), "normalized_load")
        .unwrap();
    let claims = vec![CapacityClaim {
        pool: CapacityPoolId(81),
        normalized_quantity: q(500),
        unit_profile: "normalized_load".into(),
    }];
    let id = e
        .create_remote_contract_with_claims(
            customer,
            provider,
            escrow,
            ResourceId(2),
            ResourceId(1),
            q(500),
            q(500),
            10,
            route,
            claims,
            fde_types::Tick::ZERO,
        )
        .unwrap();
    let first = e
        .dispatch_remote_contract_period(id, fde_types::Tick::new(10))
        .unwrap();
    e.arrive(first, fde_types::Tick::new(14)).unwrap();
    let blocked = e
        .dispatch_remote_contract_period(id, fde_types::Tick::new(20))
        .unwrap();
    e.block_shipment(blocked, fde_types::Tick::new(21), "corridor_closed")
        .unwrap();
    assert_eq!(
        e.dispatch_remote_contract_period(id, fde_types::Tick::new(22))
            .unwrap(),
        blocked
    );
    let before = e.clone();
    assert_eq!(
        e.cancel_shipment(blocked, fde_types::Tick::new(20), "backdated_cancel"),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, before);
    e.cancel_shipment(blocked, fde_types::Tick::new(22), "failed_trip")
        .unwrap();
    assert_eq!(e.contracts[&id].arrears, 1);
    assert_eq!(
        e.try_balance(escrow, ResourceId(1)).unwrap().reserved,
        Quantity::ZERO
    );
    let catchup = e
        .dispatch_remote_contract_period(id, fde_types::Tick::new(30))
        .unwrap();
    assert_eq!(e.shipments[&catchup].quantity, q(1_000));
    assert_eq!(
        e.shipments[&catchup].capacity_claims[0].normalized_quantity,
        q(1_000)
    );
    assert_eq!(e.try_available(customer, ResourceId(2)).unwrap(), q(500));
    assert_eq!(
        e.try_balance(provider, ResourceId(2)).unwrap().in_transit,
        q(1_000)
    );
    assert_eq!(
        e.try_balance(escrow, ResourceId(1)).unwrap().reserved,
        q(1_000)
    );
    e.validate().unwrap();
    e.arrive(catchup, fde_types::Tick::new(34)).unwrap();
    assert_eq!(e.try_available(customer, ResourceId(2)).unwrap(), q(1_500));
    assert_eq!(e.try_available(provider, ResourceId(1)).unwrap(), q(1_500));
    assert_eq!(e.contracts[&id].arrears, 0);
    assert_eq!(e.contracts[&id].next_period, 4);
    assert_eq!(e.contracts[&id].last_paid_period, Some(3));
    let settled = e.contract_events.last().unwrap();
    assert_eq!(settled.kind, ContractEventKind::Settled);
    assert_eq!(settled.period, 3);
    let next = e
        .dispatch_remote_contract_period(id, fde_types::Tick::new(40))
        .unwrap();
    assert_eq!(e.shipments[&next].quantity, q(500));
    assert_eq!(e.shipments[&next].contract_period, Some(4));
    assert_eq!(e.shipments[&next].contract_period_count, Some(1));
    e.validate().unwrap();
    assert_eq!(
        serde_json::from_str::<Economy>(&serde_json::to_string(&e).unwrap()).unwrap(),
        e
    );
}

type RemoteFixture = (Economy, AccountId, AccountId, AccountId, ContractId);

fn remote_fixture(funds: i64, stock: i64) -> RemoteFixture {
    let mut e = setup();
    let owner = AccountOwner::Person(fde_types::PersonId(101));
    let customer = e.create_account(owner, Some(StockLocation(2))).unwrap();
    let escrow = e.create_account(owner, Some(StockLocation(1))).unwrap();
    let provider = e
        .create_account(
            AccountOwner::Organization(OrganizationId(102)),
            Some(StockLocation(1)),
        )
        .unwrap();
    e.initialize(escrow, ResourceId(1), q(funds), "funds")
        .unwrap();
    e.initialize(provider, ResourceId(2), q(stock), "inventory")
        .unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 4,
        capacity: q(5_000),
        risk: 0,
        maximum_accepted_risk: 20,
    };
    let id = e
        .create_remote_contract(
            customer,
            provider,
            escrow,
            ResourceId(2),
            ResourceId(1),
            q(500),
            q(500),
            10,
            route,
            fde_types::Tick::ZERO,
        )
        .unwrap();
    (e, customer, escrow, provider, id)
}

#[test]
fn remote_contract_repeated_failed_catchups_do_not_double_count_arrears() {
    let (mut e, customer, escrow, provider, id) = remote_fixture(5_000, 5_000);
    let t = fde_types::Tick::new;
    let first = e.dispatch_remote_contract_period(id, t(10)).unwrap();
    e.cancel_shipment(first, t(11), "failed_1").unwrap();
    assert_eq!(e.contracts[&id].arrears, 1);
    assert_eq!(e.contracts[&id].next_period, 2);

    let second = e.dispatch_remote_contract_period(id, t(20)).unwrap();
    assert_eq!(e.shipments[&second].quantity, q(1_000));
    assert_eq!(e.shipments[&second].contract_period_count, Some(2));
    e.cancel_shipment(second, t(21), "failed_2").unwrap();
    assert_eq!(e.contracts[&id].arrears, 2);
    assert_eq!(e.contracts[&id].next_period, 3);
    assert_eq!(
        e.try_balance(escrow, ResourceId(1)).unwrap().reserved,
        Quantity::ZERO
    );

    let third = e.dispatch_remote_contract_period(id, t(30)).unwrap();
    assert_eq!(e.shipments[&third].quantity, q(1_500));
    assert_eq!(e.shipments[&third].contract_period, Some(3));
    assert_eq!(e.shipments[&third].contract_period_count, Some(3));
    assert_eq!(
        e.try_balance(escrow, ResourceId(1)).unwrap().reserved,
        q(1_500)
    );
    e.arrive(third, t(34)).unwrap();
    assert_eq!(e.contracts[&id].arrears, 0);
    assert_eq!(e.contracts[&id].next_period, 4);
    assert_eq!(e.contracts[&id].last_paid_period, Some(3));
    let settled = e.contract_events.last().unwrap();
    assert_eq!(settled.kind, ContractEventKind::Settled);
    assert_eq!((settled.tick, settled.period), (t(34), 3));
    assert_eq!(e.try_available(customer, ResourceId(2)).unwrap(), q(1_500));
    assert_eq!(e.try_available(provider, ResourceId(2)).unwrap(), q(3_500));
    assert_eq!(e.try_available(provider, ResourceId(1)).unwrap(), q(1_500));
    assert_eq!(e.try_available(escrow, ResourceId(1)).unwrap(), q(3_500));
    for resource in [ResourceId(1), ResourceId(2)] {
        let total: i64 = [customer, escrow, provider]
            .iter()
            .map(|account| {
                let b = e.try_balance(*account, resource).unwrap();
                b.available.scaled()
                    + b.reserved.scaled()
                    + b.in_transit.scaled()
                    + b.inaccessible.scaled()
            })
            .sum();
        assert_eq!(total, q(5_000).scaled());
    }
    e.validate().unwrap();
    let fourth = e.dispatch_remote_contract_period(id, t(40)).unwrap();
    assert_eq!(e.shipments[&fourth].quantity, q(500));
    assert_eq!(e.shipments[&fourth].contract_period, Some(4));
    assert_eq!(
        serde_json::from_str::<Economy>(&serde_json::to_string(&e).unwrap()).unwrap(),
        e
    );
}

#[test]
fn remote_contract_delayed_arrival_advances_cursor_from_dispatch_not_arrival() {
    let (mut e, customer, _escrow, provider, id) = remote_fixture(5_000, 5_000);
    let t = fde_types::Tick::new;
    let first = e.dispatch_remote_contract_period(id, t(10)).unwrap();
    e.arrive(first, t(34)).unwrap();
    assert_eq!(e.contracts[&id].next_period, 2);
    assert_eq!(e.contracts[&id].last_paid_period, Some(1));
    assert_eq!(e.contracts[&id].arrears, 0);
    let catchup = e.dispatch_remote_contract_period(id, t(40)).unwrap();
    assert_eq!(e.shipments[&catchup].contract_period, Some(2));
    assert_eq!(e.shipments[&catchup].contract_period_count, Some(3));
    assert_eq!(e.shipments[&catchup].quantity, q(1_500));
    assert_eq!(e.try_available(customer, ResourceId(2)).unwrap(), q(500));
    assert_eq!(
        e.try_balance(provider, ResourceId(2)).unwrap().in_transit,
        q(1_500)
    );
    e.validate().unwrap();
}

#[test]
fn legacy_remote_catchup_overshoot_loads_without_silent_history_repair() {
    let (mut economy, _, _, _, id) = remote_fixture(5_000, 5_000);
    let t = fde_types::Tick::new;
    let first = economy.dispatch_remote_contract_period(id, t(10)).unwrap();
    economy
        .cancel_shipment(first, t(11), "interrupted")
        .unwrap();
    let catchup = economy.dispatch_remote_contract_period(id, t(20)).unwrap();
    economy.arrive(catchup, t(24)).unwrap();
    assert_eq!(economy.contracts[&id].next_period, 3);
    // The previous algorithm persisted cursor 4 and paid-period 3 here.
    let mut legacy = serde_json::to_value(&economy).unwrap();
    legacy["contracts"][id.0.to_string()]["next_period"] = serde_json::json!(4);
    legacy["contracts"][id.0.to_string()]["last_paid_period"] = serde_json::json!(3);
    legacy["contract_events"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap()["period"] = serde_json::json!(3);
    let restored: Economy = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(serde_json::to_value(&restored).unwrap(), legacy);
    assert_eq!(restored.contracts[&id].next_period, 4);
    assert_eq!(restored.ledger, economy.ledger);
}

type DispatchedContract = (
    Economy,
    AccountId,
    AccountId,
    AccountId,
    AccountId,
    fde_core::economy::ShipmentId,
);

fn dispatched_remote_contract() -> DispatchedContract {
    let (mut e, customer, escrow, provider, id) = remote_fixture(5_000, 5_000);
    let shipment = e
        .dispatch_remote_contract_period(id, fde_types::Tick::new(10))
        .unwrap();
    let stranger = e
        .create_account(
            AccountOwner::Organization(OrganizationId(103)),
            Some(StockLocation(3)),
        )
        .unwrap();
    (e, customer, escrow, provider, stranger, shipment)
}

#[test]
fn contract_shipment_cannot_be_diverted_to_a_third_party() {
    let (mut e, customer, escrow, provider, stranger, shipment) = dispatched_remote_contract();
    let before = e.clone();
    let claims = e.shipments[&shipment].capacity_claims.clone();
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(3)],
        duration: 4,
        capacity: q(5_000),
        risk: 0,
        maximum_accepted_risk: 20,
    };
    let tariff = TariffSettlement {
        payer: escrow,
        recipient: escrow,
        resource: ResourceId(1),
        amount: Quantity::ZERO,
    };
    assert_eq!(
        e.divert_shipment(shipment, stranger, route, tariff, fde_types::Tick::new(11)),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, before);
    assert_eq!(e.shipments[&shipment].to, customer);
    assert_eq!(e.shipments[&shipment].status, ShipmentStatus::InTransit);
    assert_eq!(e.shipments[&shipment].capacity_claims, claims);
    e.arrive(shipment, fde_types::Tick::new(14)).unwrap();
    assert_eq!(e.try_available(customer, ResourceId(2)).unwrap(), q(500));
    assert_eq!(
        e.try_available(stranger, ResourceId(2)).unwrap(),
        Quantity::ZERO
    );
    assert_eq!(e.try_available(provider, ResourceId(1)).unwrap(), q(500));
    e.validate().unwrap();
}

#[test]
fn forged_contract_shipment_endpoint_is_rejected_on_json_ingress() {
    let (e, _, _, _, stranger, shipment) = dispatched_remote_contract();
    let mut value = serde_json::to_value(&e).unwrap();
    let forged = &mut value["shipments"][shipment.0.to_string()];
    forged["to"] = serde_json::to_value(stranger).unwrap();
    forged["route"] = serde_json::to_value(vec![StockLocation(1), StockLocation(3)]).unwrap();
    assert!(serde_json::from_value::<Economy>(value).is_err());
    let clean: Economy = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    assert_eq!(clean, e);
}

#[test]
fn delivered_contract_cargo_retains_its_provider_customer_resource_and_amount() {
    let (mut e, _, _, _, stranger, shipment) = dispatched_remote_contract();
    e.arrive(shipment, fde_types::Tick::new(14)).unwrap();
    let clean = serde_json::to_value(&e).unwrap();
    let mut accepted = Vec::new();
    for (field, replacement) in [
        ("from", serde_json::to_value(stranger).unwrap()),
        ("to", serde_json::to_value(stranger).unwrap()),
        ("resource", serde_json::to_value(ResourceId(1)).unwrap()),
        ("quantity", serde_json::to_value(q(250)).unwrap()),
    ] {
        let mut forged = clean.clone();
        forged["shipments"][shipment.0.to_string()][field] = replacement;
        if serde_json::from_value::<Economy>(forged).is_ok() {
            accepted.push(field);
        }
    }
    assert!(
        accepted.is_empty(),
        "accepted contract cargo rewrites: {accepted:?}"
    );
    assert_eq!(serde_json::from_value::<Economy>(clean).unwrap(), e);
}
