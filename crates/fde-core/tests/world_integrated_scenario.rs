use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    assets::{AssetDescription, AssetId, AssetLabelBinding, AssetRegistry},
    economy::{AccountId, AccountOwner, Economy, LedgerMovement, RouteSummary, StockLocation},
    institutions::{
        AuthorizationRequest, GovernancePolicy, Institutions, LifecycleMode, Organization,
    },
    justice::{AuthorityGrant, CaseStage, Competency, Justice, LegalCase, LegalCost, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        AssetRole, BudgetAuthorization, BudgetCancellationPolicy, BudgetCommitRequest,
        BudgetSettlementRequest, ContractCommand, ContractInput, FundingKind, FundingOutcome,
        FundingRegistration, FundingSettlementRequest, LifeChange, LifecycleRequest,
        OperationAssessmentRequest, OperationRequest, OperationTemplate, OperationalConfig,
        RouteAvailability, RouteEvidence, StatusObservation, World,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const GUARD: OrganizationId = OrganizationId(1);
const SUPPLIER: OrganizationId = OrganizationId(2);
const COURT: OrganizationId = OrganizationId(3);
const FUEL: ResourceId = ResourceId(1);
const MONEY: ResourceId = ResourceId(2);
const DEPOT: AccountId = AccountId(1);
const ORIGIN: AccountId = AccountId(2);
const ESCROW: AccountId = AccountId(3);
const COURT_ACCOUNT: AccountId = AccountId(4);
const PAYEE: AccountId = AccountId(5);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}
fn owner(id: OrganizationId) -> AccountOwner {
    AccountOwner::Organization(id)
}
fn authorization(actor: u64, amount: u64, at: u64) -> AuthorizationRequest {
    AuthorizationRequest {
        actor: PersonId(actor),
        amount,
        tick: Tick::new(at),
        local_scope: true,
        votes: vec![],
    }
}
fn input(id: &str, at: u64, command: ContractCommand) -> ContractInput {
    ContractInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "scenario".into(),
        proof: id.into(),
        command,
    }
}
fn evidence() -> RouteEvidence {
    RouteEvidence {
        route: RouteSummary {
            locations: vec![StockLocation(1), StockLocation(2)],
            duration: 3,
            capacity: q(60),
            risk: 0,
            maximum_accepted_risk: 10,
        },
        claims: vec![],
        availability: RouteAvailability::Open,
        expires_at: Tick::new(100),
    }
}
fn totals(world: &World, resource: ResourceId) -> i64 {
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
fn roundtrip(world: &World) {
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(world).unwrap()).unwrap(),
        *world
    );
}
fn fixture() -> (World, Vec<AssetId>) {
    let mut people = BTreeMap::new();
    let mut organizations = Vec::new();
    for (id, members) in [
        (GUARD, (1..=12).collect::<Vec<_>>()),
        (SUPPLIER, vec![20]),
        (COURT, vec![30]),
    ] {
        let mut organization = Organization::new(
            id,
            "institution",
            GovernancePolicy::Decentralized { local_limit: 100 },
        )
        .unwrap();
        organization.set_lifecycle_mode(LifecycleMode::Dynamic);
        organization.capacities = vec![("operating".into(), 1)];
        if id == COURT {
            organization.capacities.push(("legal_staff".into(), 1));
            organization.capacities.sort();
        }
        for member in members {
            organization
                .add_member(PersonId(member), Tick::ZERO)
                .unwrap();
            let mut person = Individual::new(PersonId(member), "member");
            person.relations.membership = Some(id);
            people.insert(person.id, person);
        }
        organizations.push(organization);
    }
    people.insert(
        PersonId(40),
        Individual::new(PersonId(40), "independent supplier"),
    );
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(FUEL, "fuel"), (MONEY, "credits")] {
        let mut resource = ResourceDefinition::stock(id, name, "goods", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    for (who, at) in [
        (owner(GUARD), 2),
        (owner(SUPPLIER), 1),
        (owner(GUARD), 1),
        (owner(COURT), 1),
        (AccountOwner::Person(PersonId(40)), 1),
    ] {
        economy
            .create_account(who, Some(StockLocation(at)))
            .unwrap();
    }
    economy
        .initialize(DEPOT, FUEL, q(20), "seed guard fuel")
        .unwrap();
    economy
        .initialize(ORIGIN, FUEL, q(60), "seed supplier fuel")
        .unwrap();
    economy
        .initialize(ESCROW, MONEY, q(100), "seed treasury")
        .unwrap();
    let vehicles: Vec<_> = ["v1", "v2", "v3"]
        .map(|name| AssetId::new(name).unwrap())
        .into();
    let known = BTreeSet::from([GUARD, SUPPLIER, COURT]);
    let mut assets = AssetRegistry::new();
    for vehicle in &vehicles {
        assets
            .declare_asset(
                vehicle.clone(),
                GUARD,
                None,
                AssetDescription {
                    type_name: "vehicle".into(),
                    metadata: serde_json::json!({}),
                },
                Tick::ZERO,
                "seed",
                0,
            )
            .unwrap();
        // Labels are scenario references, distinct from canonical asset IDs.
    }
    for (label, vehicle) in ["v1", "v2", "v3"].into_iter().zip(&vehicles) {
        assets
            .bind_asset_label(
                AssetLabelBinding::new(GUARD, label, vehicle.clone()),
                &known,
                &economy,
            )
            .unwrap();
        organizations[0].assets.push(label.into());
    }
    let mut justice = Justice::new(LegalProfile {
        investigation_cost: LegalCost {
            resource: MONEY,
            amount: q(5),
        },
        ..LegalProfile::default()
    })
    .unwrap();
    for (organization, competencies) in [
        (GUARD, vec![Competency::ExecuteOrder]),
        (COURT, vec![Competency::Investigate]),
    ] {
        justice
            .register_authority(AuthorityGrant {
                organization,
                competencies,
                jurisdictions: vec!["district".into()],
            })
            .unwrap();
    }
    let mut world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        Institutions::new(organizations).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        assets,
    )
    .unwrap();
    world
        .configure_operations(OperationalConfig {
            templates: vec![OperationTemplate {
                id: 1,
                name: "patrol".into(),
                competency: Competency::ExecuteOrder,
                jurisdiction: "district".into(),
                per_operation: vec![(FUEL, q(10))],
                personnel: 2,
                vehicles: 1,
                facilities: 0,
                duration: 2,
                required_capabilities: vec![],
            }],
            asset_roles: vehicles
                .iter()
                .map(|id| (id.clone(), AssetRole::Vehicle, 1))
                .collect(),
            schedule_slots: vec![],
        })
        .unwrap();
    world
        .bind_legal_account(COURT, CaseStage::Investigating, MONEY, COURT_ACCOUNT)
        .unwrap();
    world
        .enqueue_case(LegalCase::new(
            "case",
            PersonId(20),
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    (world, vehicles)
}

#[test]
fn headless_guard_supplier_court_chain_preserves_stock_history_and_real_costs() {
    let (mut world, vehicles) = fixture();
    let assessment = OperationAssessmentRequest {
        template: 1,
        organization: GUARD,
        accounts: vec![DEPOT],
    };
    assert_eq!(world.assess_operation(&assessment).unwrap().potential, 2);
    let grant = world
        .register_funding(FundingRegistration {
            input_id: "court grant".into(),
            kind: FundingKind::Dotation,
            source: ESCROW,
            beneficiary: COURT_ACCOUNT,
            resource: MONEY,
            amount_per_period: q(20),
            period_ticks: 10,
            source_authorization: authorization(1, 20, 0),
            beneficiary_authorization: authorization(30, 20, 0),
            tick: Tick::ZERO,
        })
        .unwrap();
    let contract = world
        .apply_contract(input(
            "supply",
            0,
            ContractCommand::CreateRemote {
                customer_by: owner(GUARD),
                provider_by: owner(SUPPLIER),
                customer: DEPOT,
                provider: ORIGIN,
                escrow: ESCROW,
                resource: FUEL,
                payment_resource: MONEY,
                quantity_per_period: q(30),
                wage_per_period: q(10),
                period_ticks: 10,
                evidence: evidence(),
                late: None,
            },
        ))
        .unwrap()
        .contract
        .unwrap();
    world.set_tick(Tick::new(10)).unwrap();
    let shipment = world
        .apply_contract(input(
            "dispatch",
            10,
            ContractCommand::DispatchPeriod {
                contract,
                evidence: evidence(),
            },
        ))
        .unwrap()
        .shipment
        .unwrap();
    assert_eq!(world.economy().try_available(DEPOT, FUEL).unwrap(), q(20));
    assert_eq!(
        world
            .economy()
            .try_balance(ORIGIN, FUEL)
            .unwrap()
            .in_transit,
        q(30)
    );
    assert_eq!(
        world.assess_operation(&assessment).unwrap().potential,
        2,
        "cargo is not delivered stock"
    );
    let mut merge = LifecycleRequest::merge(SUPPLIER, GUARD, PersonId(1), world.tick());
    merge.source_authorization.actor = PersonId(20);
    world.merge_organizations(merge).unwrap();
    assert_eq!(world.economy().accounts[&ORIGIN].owner, owner(GUARD));
    assert!(
        world.contract_receipts()[1]
            .parties
            .contains(&(ORIGIN, owner(SUPPLIER))),
        "novation does not rewrite the dispatch's historical provider"
    );
    assert!(world.institutions().organizations[&SUPPLIER].dissolved);
    assert_eq!(totals(&world, FUEL), 80);
    roundtrip(&world);
    world.set_tick(Tick::new(13)).unwrap();
    world
        .apply_contract(input("arrive", 13, ContractCommand::Arrive { shipment }))
        .unwrap();
    assert_eq!(world.economy().try_available(DEPOT, FUEL).unwrap(), q(50));
    assert_eq!(
        world.assess_operation(&assessment).unwrap().potential,
        3,
        "vehicles now bind, not fuel"
    );
    let operation = world
        .execute_operation(OperationRequest {
            input_id: 1,
            template: 1,
            organization: GUARD,
            accounts: vec![DEPOT],
            personnel: (1..=6).map(PersonId).collect(),
            assets: vehicles,
            count: 3,
            tick: Tick::new(13),
        })
        .unwrap();
    assert!(!operation.ledger_ids.is_empty());
    assert_eq!(world.economy().try_available(DEPOT, FUEL).unwrap(), q(20));
    let funding = world
        .settle_funding(FundingSettlementRequest {
            input_id: "court funding".into(),
            obligation: grant.id,
            tick: world.tick(),
        })
        .unwrap();
    assert!(matches!(funding.outcome, FundingOutcome::Settled { .. }));
    let line = world
        .authorize_budget(BudgetAuthorization {
            input_id: "supplier budget".into(),
            organization: COURT,
            account: COURT_ACCOUNT,
            resource: MONEY,
            limit: q(5),
            purpose: "separate supplier invoice".into(),
            payee: Some(PAYEE),
            policy_version: 1,
            cancellation_policy: BudgetCancellationPolicy::RestoreHeadroom,
            valid_from: world.tick(),
            valid_until: None,
            authorization: authorization(30, 5, 13),
            tick: world.tick(),
        })
        .unwrap();
    let held = world
        .commit_budget_expense(BudgetCommitRequest {
            input_id: "invoice hold".into(),
            line: line.id,
            payee: PAYEE,
            amount: q(5),
            tick: world.tick(),
        })
        .unwrap();
    world
        .settle_budget_expense(BudgetSettlementRequest {
            input_id: "invoice pay".into(),
            commitment: held.id,
            tick: world.tick(),
        })
        .unwrap();
    world.set_tick(Tick::new(14)).unwrap();
    world
        .apply_status(StatusObservation {
            input_id: "detained director".into(),
            subject: PersonId(20),
            observed_at: world.tick(),
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed custody".into(),
        })
        .unwrap();
    // This scenario explicitly pauses the supply agreement. Custody is not a
    // universal cancellation, finding of guilt, stock loss or ownership change.
    world
        .apply_contract(input(
            "pause supply",
            14,
            ContractCommand::Suspend {
                by: owner(GUARD),
                contract,
                cause: "scenario supply pause during custody".into(),
            },
        ))
        .unwrap();
    world
        .transition_case("case", CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case("case", CaseStage::Investigating, COURT)
        .unwrap();
    assert_eq!(world.justice().cases["case"].outcome, None);
    assert_eq!(
        world.economy().contracts[&contract].last_paid_period,
        Some(1)
    );
    assert!(world.economy().contracts[&contract].suspended);
    assert_eq!(world.economy().try_available(ORIGIN, FUEL).unwrap(), q(30));
    assert_eq!(world.economy().try_available(PAYEE, MONEY).unwrap(), q(5));
    assert!(world.people()[&PersonId(40)].relations.membership.is_none());
    for (resource, initial, expected_sink) in [(FUEL, 80, 30), (MONEY, 100, 5)] {
        let sink: i64 = world
            .economy()
            .ledger
            .iter()
            .filter(|e| e.resource == resource && e.movement == LedgerMovement::Sink)
            .map(|e| e.quantity.scaled())
            .sum();
        assert_eq!(sink, expected_sink);
        assert_eq!(
            totals(&world, resource) + sink,
            initial,
            "conservation includes every bucket"
        );
    }
    world.set_tick(Tick::new(20)).unwrap();
    assert!(
        world.due_contract_periods().is_empty(),
        "paused periods do not dispatch themselves"
    );
    world.validate().unwrap();
    roundtrip(&world);
    let snapshot = serde_json::to_value(&world).unwrap();
    let mut forged_stock = snapshot.clone();
    forged_stock["economy"]["accounts"][DEPOT.0.to_string()]["balances"][FUEL.0.to_string()]["available"] =
        serde_json::to_value(q(21)).unwrap();
    assert_ne!(forged_stock, snapshot);
    assert!(
        serde_json::from_value::<World>(forged_stock).is_err(),
        "integrated conservation rejects invented stock"
    );
    let mut forged_arrival = snapshot.clone();
    forged_arrival["contract_journal"]["receipts"][2]["input"]["command"]["shipment"] =
        serde_json::json!(999);
    assert_ne!(forged_arrival, snapshot);
    assert!(
        serde_json::from_value::<World>(forged_arrival).is_err(),
        "paid delivery requires its actual shipment"
    );
}
