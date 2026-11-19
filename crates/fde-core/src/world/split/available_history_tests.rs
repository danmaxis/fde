use super::*;
use crate::{
    economy::{Economy, ProductionPlan, RouteSummary, StockLocation, TariffSettlement},
    institutions::Institutions,
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig},
    resources::{Catalogue, ProductionAuthority, ResourceDefinition},
};

#[test]
fn available_history_matches_real_balances_at_each_ledger_boundary() {
    let q = |amount| Quantity::from_scaled(amount).unwrap();
    let resource = ResourceId(1);
    let owner = OrganizationId(1);
    let mut catalogue = Catalogue::new(1);
    let mut definition = ResourceDefinition::stock(resource, "provisions", "food", "unit");
    definition.transferable = true;
    catalogue.insert(definition).unwrap();
    let mut economy = Economy::new(catalogue);
    let a = economy
        .create_account(AccountOwner::Organization(owner), Some(StockLocation(1)))
        .unwrap();
    let b = economy
        .create_account(AccountOwner::Organization(owner), Some(StockLocation(1)))
        .unwrap();
    let c = economy
        .create_account(AccountOwner::Organization(owner), Some(StockLocation(2)))
        .unwrap();
    let mut checkpoints = Vec::new();
    macro_rules! record {
        ($operation:expr) => {{
            let result = $operation.unwrap();
            economy.validate().unwrap();
            checkpoints.push((
                economy.ledger.last().unwrap().id.0,
                [a, b, c].map(|account| economy.try_available(account, resource).unwrap()),
            ));
            result
        }};
    }
    record!(economy.initialize(a, resource, q(100), "seed"));
    record!(economy.initialize(b, resource, q(100), "seed"));
    let held = record!(economy.reserve(a, resource, q(10), "held", Tick::ZERO));
    record!(economy.settle_reservation(held, Tick::ZERO));
    let held = record!(economy.reserve(a, resource, q(5), "held", Tick::ZERO));
    record!(economy.release(held, Tick::ZERO));
    record!(economy.set_inaccessible(a, resource, q(7), true, Tick::ZERO, "blocked"));
    record!(economy.set_inaccessible(a, resource, q(7), false, Tick::ZERO, "restored"));
    record!(economy.consume(a, resource, q(1), Tick::ZERO));
    record!(economy.transfer(a, b, resource, q(2), Tick::ZERO));
    record!(economy.import_stock(a, resource, q(2), Tick::ZERO, "import"));
    let recipe = economy
        .register_recipe(
            "source",
            resource,
            q(2),
            q(2),
            vec![],
            ProductionAuthority::Fde,
        )
        .unwrap();
    record!(economy.produce(
        &ProductionPlan {
            account: a,
            recipe,
            quantity: q(2),
            labor: q(2),
            access_granted: true,
            maintenance_current: true
        },
        Tick::ZERO
    ));
    let offer = record!(economy.make_offer(
        a,
        b,
        resource,
        q(2),
        resource,
        q(3),
        Tick::new(10),
        Tick::ZERO
    ));
    record!(economy.accept_offer(offer, Tick::ZERO));
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 1,
        capacity: q(100),
        risk: 0,
        maximum_accepted_risk: 0,
    };
    let tariff = TariffSettlement {
        payer: a,
        recipient: b,
        resource,
        amount: q(0),
    };
    let delivered =
        record!(economy.dispatch(a, c, resource, q(10), route.clone(), tariff, Tick::ZERO));
    record!(economy.arrive(delivered, Tick::new(1)));
    let cancelled =
        record!(economy.dispatch(a, c, resource, q(5), route.clone(), tariff, Tick::new(1)));
    record!(economy.cancel_shipment(cancelled, Tick::new(1), "cancel"));
    let lost = record!(economy.dispatch(a, c, resource, q(5), route, tariff, Tick::new(1)));
    record!(economy.lose_shipment(lost, Tick::new(1), "loss"));
    let world = World::new(
        Tick::new(1),
        BTreeMap::new(),
        economy,
        Institutions::new([Organization::new(
            owner,
            "Owner",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap()])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    for (boundary, balances) in checkpoints {
        for (account, balance) in [a, b, c].into_iter().zip(balances) {
            let expected = if balance == Quantity::ZERO {
                vec![]
            } else {
                vec![(resource, balance)]
            };
            assert_eq!(
                world.ledger_available_at(&[account], boundary).unwrap(),
                expected,
                "account {account:?}, boundary {boundary}"
            );
        }
        let expected = balances
            .into_iter()
            .try_fold(Quantity::ZERO, Quantity::checked_add)
            .unwrap();
        assert_eq!(
            world.ledger_available_at(&[a, b, c], boundary).unwrap(),
            vec![(resource, expected)]
        );
    }
}

/// Travel cargo moves stock between buckets and accounts with its own ledger
/// operations. Every later replay of spendable stock (splits, production,
/// offers, contracts) must read them as exactly what they did to `available`.
#[test]
fn available_history_reads_travel_cargo_operations() {
    use crate::world::{
        CargoLine, CurrentPosition, LifeChange, RelocationObservation, RouteAvailability,
        RouteObservation, StatusObservation, TravelCargoRequest,
    };
    use fde_types::LocationId;

    let q = |units: i64| Quantity::from_scaled(units * 1_000).unwrap();
    let person = PersonId(1);
    let food = ResourceId(1);
    let (home, town) = (LocationId(1), LocationId(2));
    let observation = |input_id: &str, at: u64, position| RelocationObservation {
        input_id: input_id.into(),
        subject: person,
        observed_at: Tick::new(at),
        position,
        source: "test".into(),
        proof: format!("test:{input_id}"),
    };
    let fresh = || {
        let mut catalogue = Catalogue::new(1);
        let mut definition = ResourceDefinition::stock(food, "food", "food", "unit");
        definition.transferable = true;
        catalogue.insert(definition).unwrap();
        let mut economy = Economy::new(catalogue);
        let purse = economy
            .create_account(AccountOwner::Person(person), Some(StockLocation(home.0)))
            .unwrap();
        let destination = economy
            .create_account(AccountOwner::Person(person), Some(StockLocation(town.0)))
            .unwrap();
        economy.initialize(purse, food, q(40), "seed").unwrap();
        let mut world = World::new(
            Tick::ZERO,
            BTreeMap::from([(person, crate::people::Individual::new(person, "Ada"))]),
            economy,
            Institutions::new([Organization::new(
                OrganizationId(1),
                "Owner",
                GovernancePolicy::Decentralized { local_limit: 1 },
            )
            .unwrap()])
            .unwrap(),
            Justice::new(LegalProfile::default()).unwrap(),
            ActionTemplateConfig {
                version: 1,
                templates: vec![],
            },
            DecisionConfig::default(),
        )
        .unwrap()
        .with_initial_positions(vec![observation(
            "spawn",
            0,
            CurrentPosition::KnownAt(home),
        )])
        .unwrap();
        world
            .apply_route_observation(RouteObservation {
                input_id: "route".into(),
                route_id: "road".into(),
                from: home,
                to: town,
                path: vec![home, town],
                duration: 1,
                costs: vec![],
                fees: vec![],
                status: RouteAvailability::Open,
                schema_version: 1,
                observed_at: Tick::ZERO,
                expires_at: Tick::new(20),
                source: "test".into(),
                proof: "test:route".into(),
            })
            .unwrap();
        let request = TravelCargoRequest {
            purse,
            destination_account: destination,
            lines: vec![CargoLine {
                resource: food,
                quantity: q(25),
            }],
        };
        let (_, cargo) = world
            .start_travel_with_cargo(person, "road", request)
            .unwrap();
        let departed = (
            world.economy.ledger.last().unwrap().id.0,
            [q(15), Quantity::ZERO],
        );
        assert_eq!(world.economy.try_available(purse, food), Ok(q(15)));
        world.set_tick(Tick::new(1)).unwrap();
        (world, purse, destination, cargo, departed)
    };
    type Checkpoint = (u64, [Quantity; 2]);
    let snapshot = |world: &World, accounts: [AccountId; 2]| -> Checkpoint {
        (
            world.economy.ledger.last().unwrap().id.0,
            accounts.map(|account| world.economy.try_available(account, food).unwrap()),
        )
    };
    let check = |world: &World, accounts: [AccountId; 2], checkpoints: &[Checkpoint], op: &str| {
        assert!(
            world
                .economy
                .ledger
                .iter()
                .any(|entry| entry.operation == op),
            "scenario must record {op}"
        );
        world.validate().unwrap();
        for (boundary, balances) in checkpoints {
            for (account, balance) in accounts.into_iter().zip(balances) {
                let expected = if *balance == Quantity::ZERO {
                    vec![]
                } else {
                    vec![(food, *balance)]
                };
                assert_eq!(
                    world.ledger_available_at(&[account], *boundary),
                    Ok(expected),
                    "{op}: account {account:?}, boundary {boundary}"
                );
            }
        }
    };

    // Departure then confirmed arrival.
    let (mut arrived, purse, destination, _, departed) = fresh();
    let accounts = [purse, destination];
    arrived.progress_travel(person).unwrap();
    let points = [departed, snapshot(&arrived, accounts)];
    check(&arrived, accounts, &points, "cargo_arrival");

    // Departure then detention: retained, not refunded.
    let (mut detained, purse, destination, _, departed) = fresh();
    let accounts = [purse, destination];
    detained
        .apply_status(StatusObservation {
            input_id: "held".into(),
            subject: person,
            observed_at: Tick::new(1),
            change: LifeChange::Detained,
            source: "test".into(),
            proof: "test:held".into(),
        })
        .unwrap();
    let points = [departed, snapshot(&detained, accounts)];
    check(&detained, accounts, &points, "cargo_retain");

    // Departure, relocation, then recovery at the confirmed site.
    let (mut recovered, purse, destination, cargo, departed) = fresh();
    let accounts = [purse, destination];
    recovered
        .apply_relocation(observation("found", 1, CurrentPosition::KnownAt(town)))
        .unwrap();
    recovered
        .recover_travel_cargo(cargo, "found", destination)
        .unwrap();
    let points = [departed, snapshot(&recovered, accounts)];
    check(&recovered, accounts, &points, "cargo_recovery");

    // Departure, detention, release, then a reclaim at the destination site
    // (a transfer) or back at the origin into the purse (a bucket movement).
    for (site, operation) in [(town, "cargo_reclaim"), (home, "cargo_reclaim_local")] {
        let (mut reclaimed, purse, destination, cargo, departed) = fresh();
        let accounts = [purse, destination];
        for (input_id, change) in [
            ("held", LifeChange::Detained),
            ("free", LifeChange::Released),
        ] {
            reclaimed
                .apply_status(StatusObservation {
                    input_id: input_id.into(),
                    subject: person,
                    observed_at: Tick::new(1),
                    change,
                    source: "test".into(),
                    proof: format!("test:{input_id}"),
                })
                .unwrap();
        }
        let retained = snapshot(&reclaimed, accounts);
        reclaimed
            .apply_relocation(observation("seen", 1, CurrentPosition::KnownAt(site)))
            .unwrap();
        let account = if site == home { purse } else { destination };
        reclaimed
            .reclaim_travel_cargo(cargo, "free", "seen", account)
            .unwrap();
        let points = [departed, retained, snapshot(&reclaimed, accounts)];
        check(&reclaimed, accounts, &points, operation);
    }
}
