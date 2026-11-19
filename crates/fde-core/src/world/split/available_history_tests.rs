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

