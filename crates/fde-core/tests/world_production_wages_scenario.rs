//! G08 integrated scenario extension: recipe-backed supply, real independent
//! wages and a custody intervention against a *live* supplier.
//!
//! The scenario is a small, connected headless composition of accepted APIs
//! only. It deliberately covers what the earlier `world_integrated_scenario.rs`
//! chain did not:
//!
//! 1. the supplier's fuel is produced through a real `apply_production` recipe
//!    registration (raw input consumed, output created by the canonical ledger);
//! 2. the produced fuel reaches the guard depot by an actual recurring remote
//!    shipment whose arrival is a separate, later tick — never a teleport;
//! 3. the guard's operational capacity is measured before and after that
//!    actual arrival and a paid patrol sink is executed;
//! 4. an unaffiliated independent is paid a wage-only `CreateLocal` contract
//!    from the supplier's own co-located account, with a real
//!    `reserved_transfer` per settled period;
//! 5. confirmed custody of the supplier's real office holder is applied while
//!    the supplier remains live and independent (no merger), and custody alone
//!    is shown not to change ownership, stock or contract status;
//! 6. the remote agreement is then suspended as an explicit host-scenario
//!    policy, retaining the paid period, the arrears and the recorded history.
//!
//! Amounts are `Quantity` values in thousandths of a canonical unit: `q(30_000)`
//! is 30.000 units. Every quantity assertion compares scaled integers, so no
//! assertion silently rounds a fraction up to a "whole unit".
//!
//! Declared (not hidden) limitations, all already accepted by the production
//! slice: recipe `labor_capacity` is aggregate per-tick capacity with no worker
//! identities or shared-crew exclusivity, `source`/`proof` are consistency
//! provenance rather than authentication, and no physical installation or named
//! worker is required. This test adds no production behavior, policy or wrapper.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    assets::{AssetDescription, AssetId, AssetLabelBinding, AssetRegistry},
    economy::{
        AccountId, AccountOwner, Balance, ContractId, Economy, LedgerMovement, RecipeId,
        RouteSummary, StockLocation,
    },
    institutions::{
        Eligibility, GovernancePolicy, Institutions, LifecycleMode, Office, Organization,
    },
    justice::{AuthorityGrant, Competency, Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ProductionAuthority, ResourceDefinition},
    world::{
        AssetRole, Bottleneck, ContractCommand, ContractInput, LifeChange, OperationAssessment,
        OperationAssessmentRequest, OperationRequest, OperationTemplate, OperationalConfig,
        ProductionCommand, ProductionEvidence, ProductionInput, ProductionOutcome,
        ProductionReceipt, RouteAvailability, RouteEvidence, StatusObservation, World,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const GUARD: OrganizationId = OrganizationId(1);
const SUPPLIER: OrganizationId = OrganizationId(2);

/// The supplier's real director: a member *and* the titular office holder.
const DIRECTOR: PersonId = PersonId(20);
/// Another supplier member, eligible for temporary acting cover.
const DEPUTY: PersonId = PersonId(21);
/// The unaffiliated independent who is paid a wage and never becomes a member.
const INDEPENDENT_PERSON: PersonId = PersonId(40);

const ORE: ResourceId = ResourceId(1);
const FUEL: ResourceId = ResourceId(2);
const MONEY: ResourceId = ResourceId(3);

/// Supplier worksite: the remote end of the route and the production account.
const SUPPLY_ORIGIN: AccountId = AccountId(1);
/// Guard fuel depot: the destination of the route and the patrol account.
const DEPOT: AccountId = AccountId(2);
/// Guard-owned escrow, which must sit at the route origin.
const ESCROW: AccountId = AccountId(3);
/// The supplier's own co-located account that pays the independent's wage.
const SUPPLIER_LOCAL: AccountId = AccountId(4);
/// The independent's personal account, co-located with the supplier's account.
const INDEPENDENT: AccountId = AccountId(5);

const ORIGIN_SITE: StockLocation = StockLocation(1);
const GUARD_SITE: StockLocation = StockLocation(2);

/// One canonical unit is `Quantity::SCALE` = 1_000 scaled units.
fn q(scaled: i64) -> Quantity {
    Quantity::from_scaled(scaled).expect("nonnegative scaled quantity")
}

fn organization(id: OrganizationId) -> AccountOwner {
    AccountOwner::Organization(id)
}

fn personnel(ids: impl IntoIterator<Item = u64>) -> Vec<PersonId> {
    ids.into_iter().map(PersonId).collect()
}

fn contract_input(id: &str, at: u64, command: ContractCommand) -> ContractInput {
    ContractInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "scenario".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

fn production_input(id: &str, at: u64, command: ProductionCommand) -> ProductionInput {
    ProductionInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "scenario".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

/// Two sites, three ticks of travel, generous route capacity and no risk.
fn route() -> RouteEvidence {
    RouteEvidence {
        route: RouteSummary {
            locations: vec![ORIGIN_SITE, GUARD_SITE],
            duration: 3,
            capacity: q(60_000),
            risk: 0,
            maximum_accepted_risk: 10,
        },
        claims: vec![],
        availability: RouteAvailability::Open,
        expires_at: Tick::new(100),
    }
}

fn granted_evidence() -> ProductionEvidence {
    ProductionEvidence {
        access: fde_core::world::ProductionAvailability::Granted,
        maintenance: fde_core::world::ProductionAvailability::Granted,
        expires_at: Tick::new(100),
    }
}

fn buckets_total(world: &World, resource: ResourceId) -> i64 {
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

/// Sum of every canonical ledger row of one movement kind for a resource, so
/// conservation includes *all* Source and Sink rows — production input
/// consumption, production output creation, patrol consumption and seed stock.
fn ledger_quantity(world: &World, resource: ResourceId, movement: LedgerMovement) -> i64 {
    world
        .economy()
        .ledger
        .iter()
        .filter(|entry| entry.resource == resource && entry.movement == movement)
        .map(|entry| entry.quantity.scaled())
        .sum()
}

fn balance(world: &World, account: AccountId, resource: ResourceId) -> Balance {
    world
        .economy()
        .try_balance(account, resource)
        .expect("known account and resource")
}

fn roundtrip(world: &World) {
    let json = serde_json::to_value(world).expect("serializable World");
    let decoded: World = serde_json::from_value(json).expect("genuine snapshot loads");
    assert_eq!(&decoded, world);
}

fn assessment(world: &World) -> OperationAssessment {
    world
        .assess_operation(&OperationAssessmentRequest {
            template: 1,
            organization: GUARD,
            accounts: vec![DEPOT],
        })
        .expect("guard patrol assessment")
}

struct Fixture {
    world: World,
    vehicles: Vec<AssetId>,
    recipe: RecipeId,
    remote: ContractId,
    local: ContractId,
}

/// Test-only observation points inside the shared fixture. The fixture itself
/// gains no behavior: with no observer every callback is a no-op, so the two
/// behavioral tests keep exactly the world they had before.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FixtureMoment {
    /// Trusted seeded state, before any recipe registration or production.
    BeforeProduction,
    /// The real recipe registration receipt, before any output exists.
    AfterRegistration,
    /// The completed production receipt and its real ledger rows.
    AfterProduction,
    /// Both recurring agreements exist and the wage reserve is held.
    AfterContracts,
}

/// Seeds the two sites, the three vehicles, the recipe-backed fuel, and the two
/// live recurring agreements. Everything here is trusted opening state except
/// the recipe registration and production, which go through `apply_production`.
fn fixture() -> Fixture {
    fixture_with_observer(|_, _| {})
}

fn fixture_with_observer(observer: impl FnMut(FixtureMoment, &World)) -> Fixture {
    fixture_named_with_observer(&FixtureNames::default(), observer)
}

fn fixture_named_with_observer(
    names: &FixtureNames,
    mut observer: impl FnMut(FixtureMoment, &World),
) -> Fixture {
    let mut people = BTreeMap::new();
    let mut guard = Organization::new(
        GUARD,
        names.organization(GUARD, "district guard"),
        GovernancePolicy::Decentralized { local_limit: 100 },
    )
    .expect("valid guard organization");
    guard.set_lifecycle_mode(LifecycleMode::Dynamic);
    guard.capacities = vec![("operating".into(), 1)];
    for member in 1..=12u64 {
        guard
            .add_member(PersonId(member), Tick::ZERO)
            .expect("join");
        let mut person = Individual::new(PersonId(member), names.person(PersonId(member), "guard"));
        person.relations.membership = Some(GUARD);
        people.insert(person.id, person);
    }
    let mut supplier = Organization::new(
        SUPPLIER,
        names.organization(SUPPLIER, "fuel supplier"),
        GovernancePolicy::Decentralized { local_limit: 100 },
    )
    .expect("valid supplier organization");
    supplier.set_lifecycle_mode(LifecycleMode::Dynamic);
    for (id, name) in [(DIRECTOR, "supplier director"), (DEPUTY, "supplier deputy")] {
        supplier.add_member(id, Tick::ZERO).expect("join");
        let mut person = Individual::new(id, names.person(id, name));
        person.relations.membership = Some(SUPPLIER);
        people.insert(person.id, person);
    }
    // A real office: the director is an actual titular holder, so `Detained`
    // exercises the accepted suspension path instead of an inferred non-office
    // detention. Aggregate labour below still needs no named workers.
    supplier
        .define_office(Office::new(OfficeId(1), "director", 1, vec![]))
        .expect("define director office");
    supplier
        .assign(
            OfficeId(1),
            &Eligibility {
                person: DIRECTOR,
                alive: true,
                in_custody: false,
                skills: vec![],
                support: 50,
                member_of: vec![SUPPLIER],
            },
            Tick::ZERO,
            false,
        )
        .expect("assign director");
    people.insert(
        INDEPENDENT_PERSON,
        Individual::new(
            INDEPENDENT_PERSON,
            names.person(INDEPENDENT_PERSON, "independent hauler"),
        ),
    );

    let mut catalogue = Catalogue::new(1);
    for (id, name, dimension, unit) in [
        (ORE, "ore", "mass", "tonne"),
        (FUEL, "fuel", "energy", "litre"),
        (MONEY, "credits", "value", "credit"),
    ] {
        let mut resource = ResourceDefinition::stock(id, name, dimension, unit);
        resource.transferable = true;
        catalogue.insert(resource).expect("unique resource");
    }
    let mut economy = Economy::new(catalogue);
    for (expected, who, at) in [
        (SUPPLY_ORIGIN, organization(SUPPLIER), ORIGIN_SITE),
        (DEPOT, organization(GUARD), GUARD_SITE),
        (ESCROW, organization(GUARD), ORIGIN_SITE),
        (SUPPLIER_LOCAL, organization(SUPPLIER), GUARD_SITE),
        (
            INDEPENDENT,
            AccountOwner::Person(INDEPENDENT_PERSON),
            GUARD_SITE,
        ),
    ] {
        let created = economy
            .create_account(who, Some(at))
            .expect("create scenario account");
        assert_eq!(created, expected, "fixture account order is pinned");
    }
    // Seed stock: 20 guard fuel, 40 supplier ore, escrow and the supplier's own
    // wage account. Seeding is trusted opening state, never production.
    economy
        .initialize(DEPOT, FUEL, q(20_000), "seed guard fuel")
        .expect("seed depot");
    economy
        .initialize(SUPPLY_ORIGIN, ORE, q(40_000), "seed supplier ore")
        .expect("seed ore");
    economy
        .initialize(ESCROW, MONEY, q(100_000), "seed treasury")
        .expect("seed escrow");
    economy
        .initialize(SUPPLIER_LOCAL, MONEY, q(10_000), "seed supplier wages")
        .expect("seed wage account");

    let vehicles: Vec<AssetId> = ["v1", "v2", "v3"]
        .map(|name| AssetId::new(name).expect("valid asset id"))
        .into();
    let known: BTreeSet<OrganizationId> = BTreeSet::from([GUARD, SUPPLIER]);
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
            .expect("declare vehicle");
    }
    for (label, vehicle) in ["v1", "v2", "v3"].into_iter().zip(&vehicles) {
        assets
            .bind_asset_label(
                AssetLabelBinding::new(GUARD, label, vehicle.clone()),
                &known,
                &economy,
            )
            .expect("bind label");
        guard.assets.push(label.into());
    }

    let mut justice = Justice::new(LegalProfile::default()).expect("valid justice");
    justice
        .register_authority(AuthorityGrant {
            organization: GUARD,
            competencies: vec![Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .expect("guard authority");

    let mut world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([guard, supplier]).expect("valid institutions"),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        assets,
    )
    .expect("valid world");
    world
        .configure_operations(OperationalConfig {
            templates: vec![OperationTemplate {
                id: 1,
                name: "patrol".into(),
                competency: Competency::ExecuteOrder,
                jurisdiction: "district".into(),
                per_operation: vec![(FUEL, q(10_000))],
                personnel: 2,
                vehicles: 1,
                facilities: 0,
                duration: 2,
                required_capabilities: vec![],
            }],
            asset_roles: vehicles
                .iter()
                .map(|asset| (asset.clone(), AssetRole::Vehicle, 1))
                .collect(),
            schedule_slots: vec![],
        })
        .expect("patrol configuration");

    observer(FixtureMoment::BeforeProduction, &world);

    // Real recipe registration through the audited World surface: 10 ore ->
    // 30 fuel, with aggregate per-recipe labour capacity (no named workers).
    let recipe = match world
        .apply_production(production_input(
            "register fuel refining",
            0,
            ProductionCommand::RegisterRecipe {
                source: "refinery".into(),
                output: FUEL,
                output_capacity: q(30_000),
                labor_capacity: q(30_000),
                inputs: vec![(ORE, q(10_000))],
                authority: ProductionAuthority::Fde,
            },
        ))
        .expect("register recipe")
        .outcome
    {
        ProductionOutcome::Registered(id) => id,
        other => panic!("expected registration, got {other:?}"),
    };
    observer(FixtureMoment::AfterRegistration, &world);
    let produced = world
        .apply_production(production_input(
            "produce fuel",
            0,
            ProductionCommand::Produce {
                by: organization(SUPPLIER),
                plan: fde_core::economy::ProductionPlan {
                    account: SUPPLY_ORIGIN,
                    recipe,
                    quantity: q(30_000),
                    labor: q(30_000),
                    access_granted: true,
                    maintenance_current: true,
                },
                evidence: granted_evidence(),
            },
        ))
        .expect("completed production");
    assert_eq!(produced.outcome, ProductionOutcome::Completed);
    assert_eq!(
        world.production_usage(recipe, Tick::ZERO),
        (q(30_000), q(30_000)),
        "30.000 units of fuel and labour are cumulatively consumed"
    );
    assert_eq!(
        balance(&world, SUPPLY_ORIGIN, ORE).available.scaled(),
        30_000,
        "40.000 seeded ore minus 10.000 consumed"
    );
    assert_eq!(
        balance(&world, SUPPLY_ORIGIN, FUEL).available.scaled(),
        30_000
    );
    // Production consumed input and created output through the real ledger.
    assert!(world.economy().ledger.iter().any(|entry| {
        entry.operation == "consume"
            && entry.cause == "consumption"
            && entry.quantity.scaled() == 10_000
            && entry.from == Some(SUPPLY_ORIGIN)
    }));
    assert!(world.economy().ledger.iter().any(|entry| {
        entry.operation == "production"
            && entry.cause == "refinery"
            && entry.quantity.scaled() == 30_000
            && entry.to == Some(SUPPLY_ORIGIN)
            && entry.movement == LedgerMovement::Source
    }));
    roundtrip(&world);
    observer(FixtureMoment::AfterProduction, &world);

    let remote = world
        .apply_contract(contract_input(
            "remote supply",
            0,
            ContractCommand::CreateRemote {
                customer_by: organization(GUARD),
                provider_by: organization(SUPPLIER),
                customer: DEPOT,
                provider: SUPPLY_ORIGIN,
                escrow: ESCROW,
                resource: FUEL,
                payment_resource: MONEY,
                quantity_per_period: q(30_000),
                wage_per_period: q(10_000),
                period_ticks: 10,
                evidence: route(),
                late: None,
            },
        ))
        .expect("create remote supply")
        .contract
        .expect("remote contract id");

    // Wage-only local contract: the supplier's own co-located account pays the
    // independent each period. Zero goods, no route, no escrow, no membership.
    let local = world
        .apply_contract(contract_input(
            "local independent wage",
            0,
            ContractCommand::CreateLocal {
                customer_by: organization(SUPPLIER),
                provider_by: AccountOwner::Person(INDEPENDENT_PERSON),
                customer: SUPPLIER_LOCAL,
                provider: INDEPENDENT,
                resource: MONEY,
                payment_resource: MONEY,
                quantity_per_period: Quantity::ZERO,
                wage_per_period: q(2_000),
                period_ticks: 10,
                late: None,
            },
        ))
        .expect("create local wage contract")
        .contract
        .expect("local contract id");
    assert_eq!(
        balance(&world, SUPPLIER_LOCAL, MONEY).reserved.scaled(),
        2_000,
        "the wage is really reserved, not promised"
    );
    observer(FixtureMoment::AfterContracts, &world);

    Fixture {
        world,
        vehicles,
        recipe,
        remote,
        local,
    }
}

fn dispatch_remote(world: &mut World, remote: ContractId) -> fde_core::economy::ShipmentId {
    world
        .apply_contract(contract_input(
            "dispatch period one",
            10,
            ContractCommand::DispatchPeriod {
                contract: remote,
                evidence: route(),
            },
        ))
        .expect("dispatch remote period")
        .shipment
        .expect("dispatch creates a shipment")
}

fn arrive(world: &mut World, at: u64, shipment: fde_core::economy::ShipmentId) {
    world
        .apply_contract(contract_input(
            "arrive period one",
            at,
            ContractCommand::Arrive { shipment },
        ))
        .expect("cargo actually arrives");
}

#[test]
fn recipe_fed_patrol_wages_and_live_supplier_custody_chain_is_conserved() {
    let Fixture {
        mut world,
        vehicles,
        recipe,
        remote,
        local,
    } = fixture();

    // --- Capacity is potential, and cargo in transit is not depot stock. ---
    let before = assessment(&world);
    assert_eq!(before.potential, 2, "20.000 fuel / 10.000 per patrol");
    assert!(before.binding.contains(&Bottleneck::Resource(FUEL)));

    world.set_tick(Tick::new(10)).expect("advance to dispatch");
    let shipment = dispatch_remote(&mut world, remote);
    assert_eq!(
        balance(&world, DEPOT, FUEL).available.scaled(),
        20_000,
        "a dispatch is not an arrival: the depot still holds 20.000"
    );
    assert_eq!(
        balance(&world, SUPPLY_ORIGIN, FUEL).in_transit.scaled(),
        30_000
    );
    assert_eq!(
        world.economy().shipments[&shipment].status,
        fde_core::economy::ShipmentStatus::InTransit
    );
    assert_eq!(
        assessment(&world).potential,
        2,
        "in-transit fuel cannot pay for a patrol"
    );
    roundtrip(&world);

    // The independent's first wage period settles while the cargo is travelling.
    let first_wage = world
        .apply_contract(contract_input(
            "settle local wage one",
            10,
            ContractCommand::SettleLocalPeriod { contract: local },
        ))
        .expect("settle first wage period");
    let rows: Vec<_> = first_wage
        .ledger_ids
        .iter()
        .map(|id| {
            world
                .economy()
                .ledger
                .iter()
                .find(|entry| entry.id == *id)
                .expect("receipt row exists")
                .clone()
        })
        .collect();
    let paid = rows
        .iter()
        .find(|entry| entry.operation == "reserved_transfer")
        .expect("a real reserved_transfer paid the wage");
    assert_eq!(paid.cause, "contract_wage_payment");
    assert_eq!(paid.from, Some(SUPPLIER_LOCAL));
    assert_eq!(paid.to, Some(INDEPENDENT));
    assert_eq!(paid.quantity.scaled(), 2_000);
    assert_eq!(
        balance(&world, INDEPENDENT, MONEY).available.scaled(),
        2_000
    );
    assert_eq!(
        balance(&world, INDEPENDENT, MONEY).reserved.scaled(),
        0,
        "the wage is the independent's, not held for anyone"
    );
    assert_eq!(
        balance(&world, SUPPLIER_LOCAL, MONEY).available.scaled(),
        6_000
    );
    assert_eq!(
        world.people()[&INDEPENDENT_PERSON].relations,
        fde_core::people::Relations::default(),
        "a paid wage implies no membership, employment, residence or protection"
    );
    assert!(
        !world.institutions().organizations[&SUPPLIER]
            .members
            .iter()
            .any(|member| member.person == INDEPENDENT_PERSON),
        "the independent never becomes a supplier member"
    );
    // --- Actual arrival raises capacity; the vehicle count then binds. ---
    world.set_tick(Tick::new(13)).expect("advance to arrival");
    arrive(&mut world, 13, shipment);
    assert_eq!(
        balance(&world, DEPOT, FUEL).available.scaled(),
        50_000,
        "20.000 depot + 30.000 produced fuel actually delivered"
    );
    assert_eq!(balance(&world, SUPPLY_ORIGIN, FUEL).in_transit.scaled(), 0);
    let after = assessment(&world);
    assert_eq!(
        after.potential, 3,
        "50.000 fuel allows five, three vehicles bind"
    );
    assert!(after.binding.contains(&Bottleneck::Vehicles));

    // --- Real paid patrol: the fuel leaves the depot through a Sink row. ---
    let patrol = world
        .execute_operation(OperationRequest {
            input_id: 1,
            template: 1,
            organization: GUARD,
            accounts: vec![DEPOT],
            personnel: personnel(1..=6),
            assets: vehicles.clone(),
            count: 3,
            tick: Tick::new(13),
        })
        .expect("three patrols are affordable");
    assert_eq!(
        patrol
            .costs
            .iter()
            .filter(|(_, resource, _)| *resource == FUEL)
            .map(|(_, _, amount)| amount.scaled())
            .sum::<i64>(),
        30_000,
        "the receipt records the real 30.000 fuel cost"
    );
    assert_eq!(
        balance(&world, DEPOT, FUEL).available.scaled(),
        20_000,
        "30.000 units really consumed, not merely assessed"
    );
    let sink = world
        .economy()
        .ledger
        .iter()
        .find(|entry| {
            entry.operation == "consume" && entry.cause == format!("operation:{}", patrol.sequence)
        })
        .expect("patrol payment row");
    assert_eq!(sink.movement, LedgerMovement::Sink);
    assert_eq!(sink.from, Some(DEPOT));
    assert_eq!(sink.quantity.scaled(), 30_000);

    // --- Confirmed custody of the supplier's real director. ---
    world.set_tick(Tick::new(14)).expect("advance to custody");
    let owners_before: Vec<_> = world
        .economy()
        .accounts
        .iter()
        .map(|(id, account)| (*id, account.owner))
        .collect();
    let fuel_before = buckets_total(&world, FUEL);
    let contract_before = world.economy().contracts[&remote].clone();
    let contract_events_before = world.economy().contract_events.len();
    let production_receipts_before = world.production_receipts().len();
    world
        .apply_status(StatusObservation {
            input_id: "confirmed custody of supplier director".into(),
            subject: DIRECTOR,
            observed_at: Tick::new(14),
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed custody order".into(),
        })
        .expect("apply confirmed custody");

    // Custody alone changes neither ownership, stock nor the agreement.
    assert_eq!(
        world.people()[&DIRECTOR].legal_status,
        legal_status_detained(14)
    );
    assert_eq!(
        world
            .economy()
            .accounts
            .iter()
            .map(|(id, account)| (*id, account.owner))
            .collect::<Vec<_>>(),
        owners_before,
        "custody does not move any account"
    );
    assert_eq!(
        buckets_total(&world, FUEL),
        fuel_before,
        "no stock destroyed"
    );
    assert_eq!(
        world.economy().contracts[&remote],
        contract_before,
        "custody is not an automatic suspension, cancellation or guilt finding"
    );
    assert_eq!(
        world.economy().contract_events.len(),
        contract_events_before,
        "custody writes no contract event"
    );
    assert_eq!(
        world.production_receipts().len(),
        production_receipts_before,
        "custody does not rewrite production history"
    );
    assert!(!world.institutions().organizations[&SUPPLIER].dissolved);
    assert!(world.economy().contracts[&local].active);
    // The office itself is suspended with temporary cover, not vacated.
    let director_office = &world.institutions().organizations[&SUPPLIER].offices[0];
    assert!(director_office.titular[0].suspended);
    assert!(director_office.titular[0].end.is_none());
    assert_eq!(director_office.acting[0].person, DEPUTY);
    assert!(director_office.acting[0].temporary);
    assert!(
        world.justice().cases.is_empty(),
        "no legal outcome is invented"
    );

    // --- Explicit host-scenario policy at tick 20: defer, keep paying, suspend.
    world
        .set_tick(Tick::new(20))
        .expect("advance to policy tick");
    assert_eq!(world.due_contract_periods(), vec![remote]);
    // Uncovered period two becomes real arrears, preserving the debt.
    world
        .apply_contract(contract_input(
            "supplier cannot cover period two",
            20,
            ContractCommand::DeferPeriod {
                by: organization(SUPPLIER),
                contract: remote,
                cause: "no delivery during unresolved custody".into(),
            },
        ))
        .expect("record uncovered period as arrears");
    assert_eq!(world.economy().contracts[&remote].arrears, 1);
    assert_eq!(
        world.economy().contracts[&remote].last_paid_period,
        Some(1),
        "the settled period stays settled"
    );

    // Detaining the director does not cancel the independent's wage contract.
    let second_wage = world
        .apply_contract(contract_input(
            "settle local wage two",
            20,
            ContractCommand::SettleLocalPeriod { contract: local },
        ))
        .expect("the independent's second wage still settles during custody");
    assert_eq!(
        second_wage
            .ledger_ids
            .iter()
            .filter(|id| {
                world
                    .economy()
                    .ledger
                    .iter()
                    .any(|entry| entry.id == **id && entry.operation == "reserved_transfer")
            })
            .count(),
        1,
        "each settled period is one real reserved_transfer"
    );
    assert_eq!(
        balance(&world, INDEPENDENT, MONEY).available.scaled(),
        4_000
    );
    assert!(world.economy().contracts[&local].active);
    assert!(
        world.people()[&INDEPENDENT_PERSON]
            .relations
            .membership
            .is_none()
    );
    assert!(
        world.people()[&INDEPENDENT_PERSON]
            .relations
            .employment
            .is_none()
    );

    assert!(
        world
            .economy()
            .delivery_trust
            .iter()
            .any(|trust| { trust.provider == SUPPLY_ORIGIN && trust.customer == DEPOT }),
        "actual supply delivery creates a trust record before checking wage isolation"
    );
    assert!(
        world
            .economy()
            .delivery_trust
            .iter()
            .all(|trust| trust.provider != INDEPENDENT && trust.customer != INDEPENDENT),
        "neither wage settlement creates a delivery-trust record for the independent"
    );

    // Now — and only now — the scenario suspends the remote agreement.
    world
        .apply_contract(contract_input(
            "scenario suspends supply",
            20,
            ContractCommand::Suspend {
                by: organization(SUPPLIER),
                contract: remote,
                cause: "scenario policy: pause supply during custody".into(),
            },
        ))
        .expect("explicit suspension");
    let suspended = &world.economy().contracts[&remote];
    assert!(!suspended.active && suspended.suspended && !suspended.failed);
    assert_eq!(suspended.last_paid_period, Some(1), "paid period retained");
    assert_eq!(suspended.arrears, 1, "the recorded debt is retained");
    assert_eq!(suspended.quantity_per_period, q(30_000), "terms retained");
    assert_eq!(suspended.wage_per_period, q(10_000));
    let kinds: Vec<_> = world
        .economy()
        .contract_events
        .iter()
        .filter(|event| event.contract == remote)
        .map(|event| event.kind)
        .collect();
    assert_eq!(
        kinds,
        vec![
            fde_core::economy::ContractEventKind::Created,
            fde_core::economy::ContractEventKind::Settled,
            fde_core::economy::ContractEventKind::Arrears,
            fde_core::economy::ContractEventKind::Suspended,
        ],
        "history is appended, never rewritten"
    );
    assert!(
        world.due_contract_periods().is_empty(),
        "a suspended agreement does not dispatch itself"
    );
    assert_eq!(
        balance(&world, SUPPLY_ORIGIN, ORE).available.scaled(),
        30_000,
        "the supplier's raw stock survives the intervention"
    );

    // --- Conservation over every bucket and every Source/Sink row. ---
    for (resource, scaled_total) in [(FUEL, 20_000), (ORE, 30_000), (MONEY, 110_000)] {
        let sources = ledger_quantity(&world, resource, LedgerMovement::Source);
        let sinks = ledger_quantity(&world, resource, LedgerMovement::Sink);
        assert_eq!(
            sources - sinks,
            buckets_total(&world, resource),
            "resource {resource:?} conserves every Source and Sink row"
        );
        assert_eq!(buckets_total(&world, resource), scaled_total);
    }
    assert_eq!(
        ledger_quantity(&world, ORE, LedgerMovement::Sink),
        10_000,
        "production input consumption is a real Sink row"
    );
    assert_eq!(
        ledger_quantity(&world, FUEL, LedgerMovement::Source),
        50_000,
        "20.000 seeded + 30.000 produced"
    );
    assert_eq!(
        ledger_quantity(&world, FUEL, LedgerMovement::Sink),
        30_000,
        "the patrol is the only fuel sink"
    );
    assert_eq!(
        ledger_quantity(&world, MONEY, LedgerMovement::Sink),
        0,
        "no money is destroyed to balance the scenario"
    );
    assert!(
        world
            .economy()
            .ledger
            .iter()
            .all(|entry| entry.quantity > Quantity::ZERO),
        "no zero-quantity filler rows"
    );
    assert_eq!(world.production_receipts().len(), 2);
    assert_eq!(
        world.production_receipts()[1].outcome,
        ProductionOutcome::Completed
    );
    assert_eq!(world.production_receipts()[1].recipe_snapshot.id, recipe);

    world
        .set_tick(Tick::new(30))
        .expect("advance past the next period");
    assert!(
        world.due_contract_periods().is_empty(),
        "period three never becomes due while suspended"
    );
    world.validate().expect("final world is valid");
    roundtrip(&world);
}

fn legal_status_detained(since: u64) -> fde_core::people::LegalStatus {
    fde_core::people::LegalStatus::Detained {
        since: Tick::new(since),
    }
}

#[test]
fn invalid_attempts_and_a_borrowed_real_ledger_row_fail_closed() {
    let Fixture {
        mut world,
        vehicles,
        remote,
        recipe,
        ..
    } = fixture();

    world.set_tick(Tick::new(10)).expect("advance to dispatch");
    let shipment = dispatch_remote(&mut world, remote);
    roundtrip(&world);

    // A production call whose declared access is coherently denied records a
    // typed Blocked outcome and consumes nothing: no half-applied debit.
    let ore_before = balance(&world, SUPPLY_ORIGIN, ORE).available;
    let ledger_before = world.economy().ledger.len();
    let blocked = world
        .apply_production(production_input(
            "blocked access",
            10,
            ProductionCommand::Produce {
                by: organization(SUPPLIER),
                plan: fde_core::economy::ProductionPlan {
                    account: SUPPLY_ORIGIN,
                    recipe,
                    quantity: q(30_000),
                    labor: q(30_000),
                    access_granted: false,
                    maintenance_current: true,
                },
                evidence: ProductionEvidence {
                    access: fde_core::world::ProductionAvailability::Denied,
                    maintenance: fde_core::world::ProductionAvailability::Granted,
                    expires_at: Tick::new(100),
                },
            },
        ))
        .expect("a denial is a recorded outcome, not an error");
    assert!(matches!(
        blocked.outcome,
        ProductionOutcome::Blocked(ref causes)
            if causes.contains(&fde_core::world::ProductionBottleneck::Access(
                fde_core::world::ProductionAvailability::Denied))
    ));
    assert!(blocked.ledger_ids.is_empty(), "no half-applied debit");
    assert_eq!(balance(&world, SUPPLY_ORIGIN, ORE).available, ore_before);
    assert_eq!(world.economy().ledger.len(), ledger_before);

    // A production plan whose declared evidence is incoherent is rejected
    // atomically: no ledger row, no receipt, no history marker.
    let before_production = world.clone();
    assert!(
        world
            .apply_production(production_input(
                "incoherent evidence",
                10,
                ProductionCommand::Produce {
                    by: organization(SUPPLIER),
                    plan: fde_core::economy::ProductionPlan {
                        account: SUPPLY_ORIGIN,
                        recipe,
                        quantity: q(30_000),
                        labor: q(30_000),
                        access_granted: true,
                        maintenance_current: true,
                    },
                    evidence: ProductionEvidence {
                        access: fde_core::world::ProductionAvailability::Denied,
                        maintenance: fde_core::world::ProductionAvailability::Granted,
                        expires_at: Tick::new(100),
                    },
                },
            ))
            .is_err(),
        "the plan booleans must state exactly what the typed evidence says"
    );
    assert_eq!(
        world, before_production,
        "a rejected production changes nothing"
    );

    // A plan above the recipe's own output capacity is not a valid plan either.
    let before_production = world.clone();
    assert!(
        world
            .apply_production(production_input(
                "oversized batch",
                10,
                ProductionCommand::Produce {
                    by: organization(SUPPLIER),
                    plan: fde_core::economy::ProductionPlan {
                        account: SUPPLY_ORIGIN,
                        recipe,
                        quantity: q(31_000),
                        labor: q(31_000),
                        access_granted: true,
                        maintenance_current: true,
                    },
                    evidence: granted_evidence(),
                },
            ))
            .is_err(),
        "31.000 exceeds the recipe's 30.000 output capacity"
    );
    assert_eq!(
        world, before_production,
        "a rejected production changes nothing"
    );
    roundtrip(&world);

    // Arriving before the route duration is rejected atomically.
    let before = world.clone();
    assert!(
        world
            .apply_contract(contract_input(
                "premature arrival",
                10,
                ContractCommand::Arrive { shipment }
            ))
            .is_err()
    );
    assert_eq!(world, before, "a rejected arrival changes nothing");

    world.set_tick(Tick::new(13)).expect("advance to arrival");
    arrive(&mut world, 13, shipment);
    // More patrols than the three vehicles allow is rejected atomically.
    let before = world.clone();
    assert!(
        world
            .execute_operation(OperationRequest {
                input_id: 1,
                template: 1,
                organization: GUARD,
                accounts: vec![DEPOT],
                personnel: personnel(1..=8),
                assets: vehicles.clone(),
                count: 4,
                tick: Tick::new(13),
            })
            .is_err()
    );
    assert_eq!(world, before, "an infeasible patrol batch changes nothing");
    world
        .execute_operation(OperationRequest {
            input_id: 1,
            template: 1,
            organization: GUARD,
            accounts: vec![DEPOT],
            personnel: personnel(1..=6),
            assets: vehicles,
            count: 3,
            tick: Tick::new(13),
        })
        .expect("the feasible batch still executes");
    roundtrip(&world);

    // A coherent forgery: the completed production receipt borrows a *real*
    // ledger row from the patrol (no invented id). The receipt, its canonical
    // inputs and its history marker stay internally consistent, and the embedded
    // Economy is still valid on its own; only replay re-derivation rejects it.
    let snapshot = serde_json::to_value(&world).expect("snapshot");
    let genuine: World = serde_json::from_value(snapshot.clone()).expect("control loads");
    assert_eq!(genuine, world);
    let patrol_row = world
        .economy()
        .ledger
        .iter()
        .find(|entry| entry.operation == "consume" && entry.cause == "operation:1")
        .expect("the patrol wrote a real consume row")
        .id;
    let forged = reseal_production_receipt(&world, 1, |receipt| {
        *receipt
            .ledger_ids
            .last_mut()
            .expect("completed receipt has ledger rows") = patrol_row;
    });
    assert_ne!(forged, snapshot);
    assert!(
        serde_json::from_value::<Economy>(forged["economy"].clone()).is_ok(),
        "control: the embedded economy stays valid, so the forgery is not economic"
    );
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "production replay refuses a borrowed real ledger row"
    );

    // A second coherent forgery: the receipt claims a smaller output than the
    // ledger it points at, keeping the Economy untouched.
    let forged = reseal_production_receipt(&world, 1, |receipt| {
        let ProductionCommand::Produce { plan, .. } = &mut receipt.input.command else {
            panic!("receipt two is a production call");
        };
        plan.quantity = q(20_000);
        plan.labor = q(20_000);
    });
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "a receipt that disagrees with its own ledger window is rejected"
    );
}

/// Edit one production receipt and re-seal the phase marker it authored, so the
/// only thing the forgery changes is the semantic content under test.
fn reseal_production_receipt(
    world: &World,
    index: usize,
    edit: impl FnOnce(&mut ProductionReceipt),
) -> serde_json::Value {
    let mut snapshot = serde_json::to_value(world).expect("snapshot");
    let mut receipt: ProductionReceipt =
        serde_json::from_value(snapshot["production_journal"]["receipts"][index].clone())
            .expect("receipt decodes");
    edit(&mut receipt);
    snapshot["production_journal"]["receipts"][index] =
        serde_json::to_value(&receipt).expect("receipt encodes");
    let at = receipt.phase_history_index;
    let marker = snapshot["institutions"]["history"][at]
        .as_str()
        .expect("receipt marker")
        .to_owned();
    let prefix = &marker[..marker.find('{').expect("marker carries a JSON body")];
    let body = serde_json::to_string(&receipt).expect("marker body");
    snapshot["institutions"]["history"][at] = serde_json::json!(format!("{prefix}{body}"));
    snapshot
}

// --- Scripted replay projection -------------------------------------------
//
// The frames below are produced by replaying the *same* fixture and the *same*
// `World` commands the behavioural tests above use. Nothing here invents a
// snapshot, a ledger row, a receipt id or an explanation: each frame carries the
// serialized canonical `World` at that moment and an evidence list derived from
// the real delta against the previous frame. Browser data is never an input.

/// One real observation moment inside the shared fixture.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum CapturedMoment {
    BeforeProduction,
    AfterRegistration,
    AfterProduction,
    AfterContracts,
}

impl From<FixtureMoment> for CapturedMoment {
    fn from(moment: FixtureMoment) -> Self {
        match moment {
            FixtureMoment::BeforeProduction => Self::BeforeProduction,
            FixtureMoment::AfterRegistration => Self::AfterRegistration,
            FixtureMoment::AfterProduction => Self::AfterProduction,
            FixtureMoment::AfterContracts => Self::AfterContracts,
        }
    }
}

#[derive(Clone, Debug)]
struct ReplayReceipt {
    store: &'static str,
    id: String,
}

#[derive(Clone, Debug)]
struct ReplayFrame {
    id: String,
    title: String,
    description: String,
    tick: u64,
    world: World,
    potential: u32,
    binding: Vec<Bottleneck>,
    ledger_ids: Vec<u64>,
    receipts: Vec<ReplayReceipt>,
}

#[derive(Clone, Debug)]
struct ScriptedReplay {
    frames: Vec<ReplayFrame>,
    final_world: World,
}

/// Builds the canonical frame list by executing the accepted production/wage/
/// custody chain. Used by the projection test (no I/O) and by the explicitly
/// ignored export test.
fn scripted_replay() -> ScriptedReplay {
    scripted_replay_with_names(&FixtureNames::default())
}

fn scripted_replay_with_names(names: &FixtureNames) -> ScriptedReplay {
    let mut captured = BTreeMap::new();
    let Fixture {
        mut world,
        vehicles,
        remote,
        local,
        ..
    } = fixture_named_with_observer(names, |moment, snapshot| {
        captured.insert(CapturedMoment::from(moment), snapshot.clone());
    });

    let before_production = captured
        .remove(&CapturedMoment::BeforeProduction)
        .expect("fixture captured the pre-production state");
    let after_registration = captured
        .remove(&CapturedMoment::AfterRegistration)
        .expect("fixture captured the registration state");
    let after_production = captured
        .remove(&CapturedMoment::AfterProduction)
        .expect("fixture captured the produced state");
    let after_contracts = captured
        .remove(&CapturedMoment::AfterContracts)
        .expect("fixture captured both agreements");

    let mut frames = Vec::new();
    let mut push =
        |id: &str, title: &str, description: &str, world: &World, status_inputs: &[&str]| {
            let previous = frames.last().map(|frame: &ReplayFrame| frame.world.clone());
            frames.push(replay_frame(
                id,
                title,
                description,
                world,
                previous.as_ref(),
                status_inputs,
            ));
        };

    push(
        "f00-opening",
        "Opening state before any production",
        "Trusted seeded state: guard depot 20.000 fuel, supplier worksite 40.000 ore, guard escrow 100.000 credits and supplier payroll 10.000 credits. No recipe is registered and no output exists; the patrol assessment on this state is potential 2, bound by fuel.",
        &before_production,
        &[],
    );
    push(
        "f01-recipe-registered",
        "Fuel recipe registered",
        "World::apply_production(\"register fuel refining\") with ProductionCommand::RegisterRecipe: 10 ore in, up to 30 fuel out per tick, 30 aggregate labour, authority Fde. Registration creates no stock and consumes nothing.",
        &after_registration,
        &[],
    );
    push(
        "f02-fuel-produced",
        "30.000 fuel produced from 10.000 ore",
        "World::apply_production(\"produce fuel\") with ProductionCommand::Produce for 30.000 fuel and 30.000 labour. The canonical ledger records a 10.000 ore Sink consumption row and a 30.000 fuel Source row, so the worksite ore falls to 30.000 and its produced fuel is 30.000.",
        &after_production,
        &[],
    );
    push(
        "f03-contracts-live",
        "Recurring supply and independent wage agreements",
        "World::apply_contract(\"remote supply\") creates the guard-to-supplier remote recurring contract (30.000 fuel per period, 10.000 credits wage, 10-tick periods, 3-tick route) and World::apply_contract(\"local independent wage\") creates the supplier's co-located wage-only contract (zero goods, 2.000 credits per period) for the unaffiliated independent. The 2.000 first-period wage is reserved, not promised.",
        &after_contracts,
        &[],
    );

    world.set_tick(Tick::new(10)).expect("advance to dispatch");
    dispatch_remote(&mut world, remote);
    push(
        "f04-dispatch-10",
        "Period one dispatched at tick 10",
        "World::apply_contract(\"dispatch period one\") with ContractCommand::DispatchPeriod at tick 10. 30.000 produced fuel moves to the worksite's in-transit bucket and cannot be spent; the depot still holds 20.000 and the assessment stays potential 2.",
        &world,
        &[],
    );
    world
        .apply_contract(contract_input(
            "settle local wage one",
            10,
            ContractCommand::SettleLocalPeriod { contract: local },
        ))
        .expect("settle first wage period");
    push(
        "f05-wage-one-10",
        "First independent wage settled at tick 10",
        "World::apply_contract(\"settle local wage one\") with ContractCommand::SettleLocalPeriod: one real reserved_transfer row moves 2.000 credits from supplier payroll to the independent wallet, during the same tick the cargo is in transit. The independent gains no membership, employment or protection.",
        &world,
        &[],
    );

    world.set_tick(Tick::new(13)).expect("advance to arrival");
    let shipment = world
        .economy()
        .shipments
        .values()
        .find(|shipment| shipment.contract == Some(remote))
        .expect("period one shipment exists")
        .id;
    arrive(&mut world, 13, shipment);
    push(
        "f06-arrival-13",
        "Cargo arrives at the depot at tick 13",
        "World::apply_contract(\"arrive period one\") with ContractCommand::Arrive at tick 13, the route duration after dispatch. The 30.000 fuel leaves in-transit and becomes depot stock: 20.000 seeded + 30.000 delivered = 50.000, so the assessment rises to potential 3 and vehicles bind.",
        &world,
        &[],
    );
    world
        .execute_operation(OperationRequest {
            input_id: 1,
            template: 1,
            organization: GUARD,
            accounts: vec![DEPOT],
            personnel: personnel(1..=6),
            assets: vehicles.clone(),
            count: 3,
            tick: Tick::new(13),
        })
        .expect("three patrols are affordable");
    push(
        "f07-patrols-13",
        "Three paid patrols executed at tick 13",
        "World::execute_operation with input_id 1 executes three patrol batches, each costing 10.000 fuel. The receipt and ledger record a 30.000 fuel Sink, leaving 20.000 available. Immediate capacity is zero because all three vehicles are occupied until tick 15; remaining stock is not immediately executable capacity.",
        &world,
        &[],
    );

    world.set_tick(Tick::new(14)).expect("advance to custody");
    world
        .apply_status(StatusObservation {
            input_id: "confirmed custody of supplier director".into(),
            subject: DIRECTOR,
            observed_at: Tick::new(14),
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed custody order".into(),
        })
        .expect("apply confirmed custody");
    push(
        "f08-custody-14",
        "Confirmed custody of the supplier director at tick 14",
        "World::apply_status(\"confirmed custody of supplier director\") records the host-confirmed Detained life change for person 20. The office is suspended with temporary acting cover by person 21; ownership, stock, both agreements and all production history are unchanged, and no legal case or guilt finding is invented.",
        &world,
        &["confirmed custody of supplier director"],
    );

    world
        .set_tick(Tick::new(20))
        .expect("advance to policy tick");
    world
        .apply_contract(contract_input(
            "supplier cannot cover period two",
            20,
            ContractCommand::DeferPeriod {
                by: organization(SUPPLIER),
                contract: remote,
                cause: "no delivery during unresolved custody".into(),
            },
        ))
        .expect("record uncovered period as arrears");
    push(
        "f09-defer-20",
        "Period two explicitly deferred into arrears at tick 20",
        "World::apply_contract(\"supplier cannot cover period two\") with ContractCommand::DeferPeriod records period two as one open arrear. Period one stays settled and the unpaid debt is preserved instead of being hidden or cancelled.",
        &world,
        &[],
    );
    world
        .apply_contract(contract_input(
            "settle local wage two",
            20,
            ContractCommand::SettleLocalPeriod { contract: local },
        ))
        .expect("the independent's second wage still settles during custody");
    push(
        "f10-wage-two-20",
        "Second independent wage settled during custody at tick 20",
        "World::apply_contract(\"settle local wage two\") with ContractCommand::SettleLocalPeriod pays the independent a second real 2.000 credit period from supplier payroll. The wage contract is unaffected by the director's custody, so the independent wallet holds 4.000 and still has no membership or employment.",
        &world,
        &[],
    );
    world
        .apply_contract(contract_input(
            "scenario suspends supply",
            20,
            ContractCommand::Suspend {
                by: organization(SUPPLIER),
                contract: remote,
                cause: "scenario policy: pause supply during custody".into(),
            },
        ))
        .expect("explicit suspension");
    push(
        "f11-suspend-20",
        "Remote supply explicitly suspended at tick 20",
        "World::apply_contract(\"scenario suspends supply\") with ContractCommand::Suspend pauses the remote agreement as an explicit host-scenario policy. The settled period, the one arrear, the 30.000 quantity and 10.000 wage terms, and the append-only contract history (Created, Settled, Arrears, Suspended) are all retained.",
        &world,
        &[],
    );

    world
        .set_tick(Tick::new(30))
        .expect("advance past the next period");
    push(
        "f12-final-30",
        "Final tick 30 with no automatic contract change",
        "World::set_tick(30) alone. The suspended agreement dispatches nothing, no period three becomes due, and no automatic contract event is written; the final world validates and serializes losslessly.",
        &world,
        &[],
    );

    ScriptedReplay {
        frames,
        final_world: world,
    }
}

fn replay_frame(
    id: &str,
    title: &str,
    description: &str,
    world: &World,
    previous: Option<&World>,
    status_inputs: &[&str],
) -> ReplayFrame {
    let operation_assessment = assessment(world);
    let ledger_ids = new_ledger_ids(world, previous);
    let mut receipts = new_store_receipts(world, previous);
    receipts.extend(status_inputs.iter().map(|input| ReplayReceipt {
        store: "status",
        id: (*input).to_string(),
    }));
    ReplayFrame {
        id: id.into(),
        title: title.into(),
        description: description.into(),
        tick: world.tick().get(),
        world: world.clone(),
        potential: operation_assessment.potential,
        binding: operation_assessment.binding,
        ledger_ids,
        receipts,
    }
}

/// Ledger rows that exist in `world` and not in `previous`, in canonical order.
fn new_ledger_ids(world: &World, previous: Option<&World>) -> Vec<u64> {
    let known: BTreeSet<u64> = previous
        .into_iter()
        .flat_map(|previous| previous.economy().ledger.iter().map(|entry| entry.id.0))
        .collect();
    let current: Vec<u64> = world
        .economy()
        .ledger
        .iter()
        .map(|entry| entry.id.0)
        .collect();
    assert!(
        current.len() >= known.len(),
        "the canonical ledger is append-only between frames"
    );
    current
        .into_iter()
        .filter(|id| !known.contains(id))
        .collect()
}

/// Real receipts appended to each World journal since `previous`.
fn new_store_receipts(world: &World, previous: Option<&World>) -> Vec<ReplayReceipt> {
    let mut receipts = Vec::new();
    let production_before = previous.map_or(0, |previous| previous.production_receipts().len());
    for receipt in &world.production_receipts()[production_before..] {
        receipts.push(ReplayReceipt {
            store: "production",
            id: receipt.input.input_id.clone(),
        });
    }
    let contract_before = previous.map_or(0, |previous| previous.contract_receipts().len());
    for receipt in &world.contract_receipts()[contract_before..] {
        receipts.push(ReplayReceipt {
            store: "contract",
            id: receipt.input.input_id.clone(),
        });
    }
    let operation_before = previous.map_or(0, |previous| previous.operation_receipts().len());
    for receipt in &world.operation_receipts()[operation_before..] {
        receipts.push(ReplayReceipt {
            store: "operation",
            id: receipt.request.input_id.to_string(),
        });
    }
    receipts
}

/// The fixed JSON contract consumed by the read-only Lab replay viewer.
fn replay_projection(frames: &[ReplayFrame]) -> serde_json::Value {
    let accounts: serde_json::Map<String, serde_json::Value> = [
        ("1", "Supplier worksite"),
        ("2", "Guard depot"),
        ("3", "Guard escrow"),
        ("4", "Supplier payroll"),
        ("5", "Independent wallet"),
    ]
    .into_iter()
    .map(|(id, label)| (id.to_string(), serde_json::json!(label)))
    .collect();
    let resources: serde_json::Map<String, serde_json::Value> =
        [("1", "Ore"), ("2", "Fuel"), ("3", "Credits")]
            .into_iter()
            .map(|(id, label)| (id.to_string(), serde_json::json!(label)))
            .collect();
    let people: serde_json::Map<String, serde_json::Value> = [
        ("20", "Supplier director"),
        ("21", "Acting deputy"),
        ("40", "Independent worker"),
    ]
    .into_iter()
    .map(|(id, label)| (id.to_string(), serde_json::json!(label)))
    .collect();
    let organizations: serde_json::Map<String, serde_json::Value> =
        [("1", "District guard"), ("2", "Fuel supplier")]
            .into_iter()
            .map(|(id, label)| (id.to_string(), serde_json::json!(label)))
            .collect();

    let frames: Vec<serde_json::Value> = frames
        .iter()
        .map(|frame| {
            let receipts: Vec<serde_json::Value> = frame
                .receipts
                .iter()
                .map(|receipt| serde_json::json!({ "store": receipt.store, "id": receipt.id }))
                .collect();
            serde_json::json!({
                "id": frame.id,
                "title": frame.title,
                "description": frame.description,
                "tick": frame.tick,
                "world": serde_json::to_value(&frame.world)
                    .expect("frame world serializes losslessly"),
                "assessment": {
                    "potential": frame.potential,
                    "binding": serde_json::to_value(&frame.binding)
                        .expect("bottlenecks serialize"),
                },
                "evidence": {
                    "ledger_ids": frame.ledger_ids,
                    "receipts": receipts,
                },
            })
        })
        .collect();

    serde_json::json!({
        "schema_version": 1,
        "title": "Fuel, wages and institutional continuity",
        "description": "Scripted replay of the accepted production, logistics, wage and custody chain: canonical World snapshots captured from real World commands, not an autonomous simulation.",
        "quantity_scale": 1000,
        "source": {
            "scenario": "world_production_wages_scenario",
            "mode": "scripted_replay",
            "note": "Canonical World snapshots; this is not autonomous simulation",
        },
        "labels": {
            "accounts": accounts,
            "resources": resources,
            "people": people,
            "organizations": organizations,
        },
        "frames": frames,
    })
}

fn decoded_world(frame: &serde_json::Value) -> World {
    serde_json::from_value(frame["world"].clone()).expect("frame world decodes as a real World")
}

/// Frames stay a small, ordered, explicit set: a viewer never sorts or infers
/// order from the tick, and same-tick frames keep their execution order.
#[test]
fn scripted_replay_projection_is_canonical_and_frame_local() {
    let ScriptedReplay {
        frames,
        final_world,
    } = scripted_replay();
    assert!(
        (10..=14).contains(&frames.len()),
        "the scripted replay keeps a bounded frame count, got {}",
        frames.len()
    );
    final_world.validate().expect("the final world validates");

    let ids: Vec<&str> = frames.iter().map(|frame| frame.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "f00-opening",
            "f01-recipe-registered",
            "f02-fuel-produced",
            "f03-contracts-live",
            "f04-dispatch-10",
            "f05-wage-one-10",
            "f06-arrival-13",
            "f07-patrols-13",
            "f08-custody-14",
            "f09-defer-20",
            "f10-wage-two-20",
            "f11-suspend-20",
            "f12-final-30",
        ],
        "frame order is explicit, not derived from ticks"
    );
    assert_eq!(
        frames.iter().map(|frame| frame.tick).collect::<Vec<_>>(),
        vec![0, 0, 0, 0, 10, 10, 13, 13, 14, 20, 20, 20, 30]
    );
    assert_eq!(
        frames.last().expect("frames").world,
        final_world,
        "the last frame is the world the scenario actually ended on"
    );

    for (index, frame) in frames.iter().enumerate() {
        frame.world.validate().expect("every frame world validates");
        let json = serde_json::to_value(&frame.world).expect("frame serializes");
        let decoded: World = serde_json::from_value(json.clone()).expect("frame reloads");
        assert_eq!(decoded, frame.world, "frame {} is lossless", frame.id);
        assert_eq!(
            json["economy"]["ledger"]
                .as_array()
                .expect("raw ledger included")
                .len(),
            frame.world.economy().ledger.len(),
            "each frame carries the complete raw ledger"
        );
        assert_eq!(
            json["people"]
                .as_object()
                .expect("raw people included")
                .len(),
            frame.world.people().len(),
            "each frame carries every person"
        );
        // Conservation over every bucket and every Source/Sink row, per frame.
        for resource in [ORE, FUEL, MONEY] {
            let sources = ledger_quantity(&frame.world, resource, LedgerMovement::Source);
            let sinks = ledger_quantity(&frame.world, resource, LedgerMovement::Sink);
            assert_eq!(
                sources - sinks,
                buckets_total(&frame.world, resource),
                "frame {} conserves {resource:?}",
                frame.id
            );
        }
        // Evidence is the real delta against the immediately preceding frame.
        let previous = index.checked_sub(1).map(|prior| &frames[prior]);
        assert_eq!(
            frame.ledger_ids,
            new_ledger_ids(&frame.world, previous.map(|prior| &prior.world)),
            "frame {} evidence lists only the ledger rows it actually added",
            frame.id
        );
        for id in &frame.ledger_ids {
            assert!(
                frame
                    .world
                    .economy()
                    .ledger
                    .iter()
                    .any(|entry| entry.id.0 == *id),
                "frame {} cites a real ledger row {id}",
                frame.id
            );
        }
        for receipt in &frame.receipts {
            match receipt.store {
                "production" => assert!(
                    frame
                        .world
                        .production_receipts()
                        .iter()
                        .any(|real| real.input.input_id == receipt.id),
                    "frame {} cites a real production receipt",
                    frame.id
                ),
                "contract" => assert!(
                    frame
                        .world
                        .contract_receipts()
                        .iter()
                        .any(|real| real.input.input_id == receipt.id),
                    "frame {} cites a real contract receipt",
                    frame.id
                ),
                "operation" => assert!(
                    frame.world.operation_receipts().iter().any(|real| real
                        .request
                        .input_id
                        .to_string()
                        == receipt.id),
                    "frame {} cites a real operation receipt",
                    frame.id
                ),
                "status" => assert!(
                    matches!(
                        frame.world.people()[&DIRECTOR].legal_status,
                        fde_core::people::LegalStatus::Detained { since } if since == Tick::new(frame.tick)
                    ),
                    "frame {} status evidence names an applied custody input",
                    frame.id
                ),
                other => panic!("unexpected receipt store {other}"),
            }
        }
    }

    let projection = replay_projection(&frames);
    assert_eq!(projection["schema_version"], 1);
    assert_eq!(projection["quantity_scale"], 1000);
    assert_eq!(
        projection["source"]["scenario"],
        "world_production_wages_scenario"
    );
    assert_eq!(projection["source"]["mode"], "scripted_replay");
    assert_eq!(projection["labels"]["accounts"]["1"], "Supplier worksite");
    assert_eq!(projection["labels"]["accounts"]["5"], "Independent wallet");
    assert_eq!(projection["labels"]["resources"]["2"], "Fuel");
    assert_eq!(projection["labels"]["people"]["21"], "Acting deputy");
    assert_eq!(projection["labels"]["organizations"]["2"], "Fuel supplier");
    let serialized_frames = projection["frames"].as_array().expect("frames array");
    assert_eq!(serialized_frames.len(), frames.len());
    for (frame, serialized) in frames.iter().zip(serialized_frames) {
        let field_ids: Vec<&str> = serialized
            .as_object()
            .expect("frame object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            field_ids,
            vec![
                "assessment",
                "description",
                "evidence",
                "id",
                "tick",
                "title",
                "world"
            ],
            "the fixed frame contract is not extended per frame"
        );
        assert_eq!(
            decoded_world(serialized),
            frame.world,
            "the exported JSON is the canonical World, byte-identical after a round trip"
        );
        assert!(
            serialized["description"]
                .as_str()
                .is_some_and(|text| !text.is_empty()),
            "demands a plaintext explanation of the actual command"
        );
        // No formatted quantity strings leak into canonical world data.
        assert!(
            !serialized["world"]["economy"]["ledger"]
                .as_array()
                .expect("ledger")
                .iter()
                .any(|entry| entry["quantity"].is_string()),
            "scaled integers stay integers in canonical world data"
        );
    }

    // The scenario's own headline facts, read from the real frames.
    assert_eq!(
        balance(&frames[0].world, DEPOT, FUEL).available.scaled(),
        20_000,
        "frame 0 opens with 20.000 depot fuel"
    );
    assert!(frames[0].world.production_receipts().is_empty());
    assert_eq!(
        balance(&frames[2].world, SUPPLY_ORIGIN, FUEL)
            .available
            .scaled(),
        30_000,
        "frame 2 produced 30.000 fuel"
    );
    assert_eq!(
        balance(&frames[4].world, SUPPLY_ORIGIN, FUEL)
            .in_transit
            .scaled(),
        30_000,
        "frame 4 keeps 30.000 fuel in transit"
    );
    assert_eq!(
        balance(&frames[6].world, DEPOT, FUEL).available.scaled(),
        50_000,
        "frame 6 arrives at 20.000 + 30.000 = 50.000"
    );
    assert_eq!(
        balance(&frames[7].world, DEPOT, FUEL).available.scaled(),
        20_000,
        "frame 7 spends 30.000 on three patrols"
    );
    assert_eq!(
        balance(&frames[5].world, INDEPENDENT, MONEY)
            .available
            .scaled(),
        2_000
    );
    assert_eq!(
        balance(&frames[10].world, INDEPENDENT, MONEY)
            .available
            .scaled(),
        4_000
    );
    assert_eq!(
        frames[8].world.economy().contracts[&remote_id(&frames[8].world)],
        frames[7].world.economy().contracts[&remote_id(&frames[7].world)],
        "custody alone changes no contract term"
    );
    assert_eq!(
        frames[8].world.economy().contract_events.len(),
        frames[7].world.economy().contract_events.len(),
        "custody writes no automatic contract event"
    );
    assert_eq!(
        frames[9].world.economy().contracts[&remote_id(&frames[9].world)].arrears,
        1,
        "the defer is explicit evidence, not an inferred consequence"
    );
    assert!(
        frames[11].world.economy().contracts[&remote_id(&frames[11].world)].suspended,
        "the suspension is explicit"
    );
    assert_eq!(
        balance(&frames[11].world, SUPPLY_ORIGIN, ORE)
            .available
            .scaled(),
        30_000,
        "the supplier's raw stock survives the intervention"
    );
    assert!(frames[12].world.due_contract_periods().is_empty());
}

fn remote_id(world: &World) -> ContractId {
    world
        .economy()
        .contracts
        .values()
        .find(|contract| contract.route.is_some())
        .expect("one remote recurring contract exists")
        .id
}

// Trusted inline label inputs, not simulated host output or a naming generator.
fn naming_test_manifest() -> serde_json::Value {
    let entries: Vec<_> = (1..=12)
        .chain([20, 21, 40])
        .map(|id| ("character", id, match id {
            20 => "Supplier director",
            21 => "Acting deputy",
            40 => "Independent worker",
            _ => "Guard member",
        }))
        .chain([("faction", 1, "District guard"), ("faction", 2, "Fuel supplier")])
        .map(|(kind, id, role)| {
            let subject = serde_json::json!({kind: id});
            serde_json::json!({
                "request": {"world_seed": 7, "namespace": "inline-label-fixture",
                    "subject": subject, "pack": null, "native": null},
                "resolved": {"namespace": "inline-label-fixture", "subject": subject,
                    "display": format!("Étiquette {kind} {id}"),
                    "origin": {"kind": "native", "source": "trusted test labels", "reference": "inline"}},
                "role": role,
            })
        }).collect();
    serde_json::json!({"schema_version": 1, "scenario": "world_production_wages_scenario",
        "config": {"schema_version": 1, "revision": "inline", "packs": {}}, "entries": entries})
}

/// Test-only trusted label ingress. Configuration, requests and origins are
/// retained verbatim for artifact pinning, NOT authenticated here. Generation,
/// remapping and authority remain exclusively the host's responsibility.
#[derive(Default)]
struct FixtureNames {
    people: BTreeMap<PersonId, (String, String)>,
    organizations: BTreeMap<OrganizationId, (String, String)>,
    manifest: Option<serde_json::Value>,
}

impl FixtureNames {
    fn from_manifest(manifest: serde_json::Value) -> Result<Self, String> {
        fn fields(value: &serde_json::Value, expected: &[&str]) -> Result<(), String> {
            let object = value.as_object().ok_or("expected naming object")?;
            if object.len() != expected.len()
                || expected.iter().any(|key| !object.contains_key(*key))
            {
                return Err("unexpected naming fields".into());
            }
            Ok(())
        }
        fn text(value: &serde_json::Value) -> Result<&str, String> {
            let text = value.as_str().ok_or("expected naming text")?;
            // A fixture ingress bound, not a configurable domain invariant.
            if text.trim().is_empty()
                || text.chars().count() > 256
                || text.chars().any(char::is_control)
            {
                return Err("empty, overlong or control-containing naming text".into());
            }
            Ok(text)
        }
        fields(
            &manifest,
            &["schema_version", "scenario", "config", "entries"],
        )?;
        if manifest["schema_version"].as_u64() != Some(1)
            || manifest["scenario"] != "world_production_wages_scenario"
            || !manifest["config"].is_object()
        {
            return Err("unsupported naming manifest".into());
        }
        let mut names = Self::default();
        let entries = manifest["entries"]
            .as_array()
            .ok_or("expected naming entries")?;
        if entries.len() != 17 {
            return Err("naming manifest must cover 15 people and 2 factions".into());
        }
        for entry in entries {
            fields(entry, &["request", "resolved", "role"])?;
            let request = &entry["request"];
            let resolved = &entry["resolved"];
            fields(
                request,
                &["world_seed", "namespace", "subject", "pack", "native"],
            )?;
            fields(resolved, &["namespace", "subject", "display", "origin"])?;
            text(&request["namespace"])?;
            if request["namespace"] != resolved["namespace"]
                || request["subject"] != resolved["subject"]
                || request["world_seed"].as_u64().is_none()
                || !(request["pack"].is_null() || request["pack"].is_string())
                || !(request["native"].is_null() || request["native"].is_object())
                || !resolved["origin"].is_object()
            {
                return Err("inconsistent naming request/result".into());
            }
            let subject = resolved["subject"]
                .as_object()
                .ok_or("expected tagged subject")?;
            if subject.len() != 1 {
                return Err("expected exactly one subject kind".into());
            }
            let (kind, id) = subject.iter().next().expect("one subject");
            let id = id.as_u64().ok_or("expected integer subject id")?;
            let role = text(&entry["role"])?;
            let display = text(&resolved["display"])?;
            let label = (display.to_owned(), role.to_owned());
            let (expected_role, duplicate) = match (kind.as_str(), id) {
                ("character", 1..=12 | 20 | 21 | 40) => {
                    let expected_role = match id {
                        20 => "Supplier director",
                        21 => "Acting deputy",
                        40 => "Independent worker",
                        _ => "Guard member",
                    };
                    (
                        expected_role,
                        names.people.insert(PersonId(id), label).is_some(),
                    )
                }
                ("faction", 1 | 2) => {
                    let expected_role = if id == 1 {
                        "District guard"
                    } else {
                        "Fuel supplier"
                    };
                    (
                        expected_role,
                        names
                            .organizations
                            .insert(OrganizationId(id), label)
                            .is_some(),
                    )
                }
                _ => return Err("unknown naming subject kind or id".into()),
            };
            if duplicate || role != expected_role {
                return Err("duplicate naming entity or incorrect role".into());
            }
        }
        if names.people.len() != 15 || names.organizations.len() != 2 {
            return Err("incomplete naming coverage".into());
        }
        names.manifest = Some(manifest);
        Ok(names)
    }

    fn person<'a>(&'a self, id: PersonId, fallback: &'a str) -> &'a str {
        self.people.get(&id).map_or(fallback, |(name, _)| name)
    }

    fn organization<'a>(&'a self, id: OrganizationId, fallback: &'a str) -> &'a str {
        self.organizations
            .get(&id)
            .map_or(fallback, |(name, _)| name)
    }
}

fn replay_projection_named(frames: &[ReplayFrame], names: &FixtureNames) -> serde_json::Value {
    let mut projection = replay_projection(frames);
    if let Some(manifest) = &names.manifest {
        projection["naming"] = manifest.clone();
        projection["labels"]["people"] = names
            .people
            .iter()
            .map(|(id, (display, role))| {
                (
                    id.0.to_string(),
                    serde_json::json!(format!("{display} — {role}")),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into();
        projection["labels"]["organizations"] = names
            .organizations
            .iter()
            .map(|(id, (display, role))| {
                (
                    id.0.to_string(),
                    serde_json::json!(format!("{display} — {role}")),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into();
    }
    projection
}

fn without_entity_names(world: &World) -> serde_json::Value {
    let mut value = serde_json::to_value(world).expect("world JSON");
    for person in value["people"]
        .as_object_mut()
        .expect("people")
        .values_mut()
    {
        person.as_object_mut().expect("person").remove("name");
    }
    for organization in value["institutions"]["organizations"]
        .as_object_mut()
        .expect("organizations")
        .values_mut()
    {
        organization
            .as_object_mut()
            .expect("organization")
            .remove("name");
    }
    value
}

#[test]
fn naming_labels_are_initial_and_stable_without_domain_changes() {
    let manifest = naming_test_manifest();
    let names = FixtureNames::from_manifest(manifest.clone()).expect("trusted labels");
    let mut opening_seen = false;
    fixture_named_with_observer(&names, |moment, world| {
        if moment == FixtureMoment::BeforeProduction {
            opening_seen = true;
            assert!(world.production_receipts().is_empty());
            assert_eq!(world.people()[&DIRECTOR].name, "Étiquette character 20");
            assert_eq!(
                world.institutions().organizations[&GUARD].name,
                "Étiquette faction 1"
            );
        }
    });
    assert!(opening_seen);
    let baseline = scripted_replay();
    let named = scripted_replay_with_names(&names);
    assert_eq!(named.frames.len(), 13);
    let projection = replay_projection_named(&named.frames, &names);
    assert_eq!(projection["naming"], manifest);
    assert_eq!(
        projection["labels"]["people"].as_object().unwrap().len(),
        15
    );
    assert_eq!(
        projection["labels"]["organizations"]
            .as_object()
            .unwrap()
            .len(),
        2
    );
    for (plain, frame) in baseline.frames.iter().zip(&named.frames) {
        frame.world.validate().expect("named frame validates");
        roundtrip(&frame.world);
        assert_eq!(
            without_entity_names(&plain.world),
            without_entity_names(&frame.world)
        );
        assert_eq!(plain.id, frame.id);
        assert_eq!(plain.potential, frame.potential);
        assert_eq!(plain.binding, frame.binding);
        assert_eq!(plain.ledger_ids, frame.ledger_ids);
        for entry in manifest["entries"].as_array().unwrap() {
            let subject = &entry["resolved"]["subject"];
            let display = entry["resolved"]["display"].as_str().unwrap();
            let (group, id, raw) = if let Some(id) = subject["character"].as_u64() {
                (
                    "people",
                    id,
                    frame.world.people()[&PersonId(id)].name.as_str(),
                )
            } else {
                let id = subject["faction"].as_u64().unwrap();
                (
                    "organizations",
                    id,
                    frame.world.institutions().organizations[&OrganizationId(id)]
                        .name
                        .as_str(),
                )
            };
            assert_eq!(raw, display, "raw name stays unformatted in {}", frame.id);
            assert_eq!(
                projection["labels"][group][id.to_string()],
                format!("{display} — {}", entry["role"].as_str().unwrap())
            );
        }
        for resource in [ORE, FUEL, MONEY] {
            assert_eq!(
                ledger_quantity(&frame.world, resource, LedgerMovement::Source)
                    - ledger_quantity(&frame.world, resource, LedgerMovement::Sink),
                buckets_total(&frame.world, resource)
            );
        }
    }
    assert_eq!(
        without_entity_names(&baseline.final_world),
        without_entity_names(&named.final_world)
    );
}

#[test]
fn naming_input_errors_fail_closed_but_cross_kind_ids_are_allowed() {
    let valid = naming_test_manifest();
    assert!(
        FixtureNames::from_manifest(valid.clone()).is_ok(),
        "person and faction 1 coexist"
    );
    let invalid = |edit: fn(&mut serde_json::Value)| {
        let mut manifest = valid.clone();
        edit(&mut manifest);
        assert!(FixtureNames::from_manifest(manifest).is_err());
    };
    invalid(|m| {
        let duplicate = m["entries"][0].clone();
        m["entries"][1] = duplicate;
    });
    invalid(|m| m["scenario"] = serde_json::json!("another-scenario"));
    invalid(|m| m["schema_version"] = serde_json::json!(2));
    invalid(|m| m["entries"][0]["request"]["subject"] = serde_json::json!({"character": 2}));
    invalid(|m| m["entries"][0]["request"]["namespace"] = serde_json::json!("other"));
    invalid(|m| m["entries"][0]["resolved"]["display"] = serde_json::json!(""));
    invalid(|m| m["entries"][0]["resolved"]["display"] = serde_json::json!("  "));
    invalid(|m| m["entries"][0]["resolved"]["display"] = serde_json::json!("bad\nname"));
    invalid(|m| m["entries"][0]["resolved"]["display"] = serde_json::json!("é".repeat(257)));
    invalid(|m| {
        m["entries"].as_array_mut().unwrap().pop();
    });
    invalid(|m| {
        for field in ["request", "resolved"] {
            m["entries"][0][field]["subject"] = serde_json::json!({"character": 99});
        }
    });
    invalid(|m| {
        for field in ["request", "resolved"] {
            m["entries"][0][field]["subject"] = serde_json::json!({"organization": 1});
        }
    });
    invalid(|m| m["entries"][0]["role"] = serde_json::json!("Director"));
    // Display labels are not identities; repeated names are valid.
    let mut repeated = valid;
    let display = repeated["entries"][0]["resolved"]["display"].clone();
    repeated["entries"][1]["resolved"]["display"] = display;
    assert!(FixtureNames::from_manifest(repeated).is_ok());
}

/// Explicit opt-in export. Ignored by default so an ordinary test run performs
/// no filesystem I/O at all; the path comes only from `FDE_REPLAY_OUTPUT`.
#[test]
#[ignore = "writes the Lab replay export; run explicitly with FDE_REPLAY_OUTPUT set"]
fn export_scripted_replay() {
    // The optional manifest is read only by this ignored exporter. Invalid
    // supplied input fails closed before executing any scenario commands.
    let names = match std::env::var_os("FDE_REPLAY_NAMES") {
        Some(path) => {
            let path = std::path::PathBuf::from(path);
            assert!(
                path.is_absolute(),
                "FDE_REPLAY_NAMES must be an absolute path"
            );
            let bytes = std::fs::read(path).expect("read host naming manifest");
            let manifest = serde_json::from_slice(&bytes).expect("host naming manifest JSON");
            FixtureNames::from_manifest(manifest).expect("valid trusted host label inputs")
        }
        None => FixtureNames::default(),
    };
    let output = std::env::var_os("FDE_REPLAY_OUTPUT").expect(
        "set FDE_REPLAY_OUTPUT to the absolute replay.json path before running this ignored test",
    );
    let output = std::path::PathBuf::from(output);
    assert!(
        output.is_absolute(),
        "FDE_REPLAY_OUTPUT must be an absolute path, got {output:?}"
    );
    let ScriptedReplay {
        frames,
        final_world,
    } = scripted_replay_with_names(&names);
    final_world
        .validate()
        .expect("the exported final world validates");
    let projection = replay_projection_named(&frames, &names);
    let encoded = serde_json::to_vec_pretty(&projection).expect("projection encodes");
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).expect("create the export directory");
    }
    std::fs::write(&output, &encoded).expect("write the replay export");

    // Verify the written file, not the in-memory value.
    let written = std::fs::read(&output).expect("read back the export");
    let decoded: serde_json::Value = serde_json::from_slice(&written).expect("valid JSON on disk");
    assert_eq!(decoded["labels"], projection["labels"]);
    assert_eq!(decoded.get("naming"), names.manifest.as_ref());
    assert_eq!(decoded["schema_version"], 1);
    assert_eq!(decoded["quantity_scale"], 1000);
    assert_eq!(decoded["title"], "Fuel, wages and institutional continuity");
    assert!(
        decoded["description"]
            .as_str()
            .is_some_and(|text| !text.is_empty())
    );
    assert_eq!(
        decoded["source"]["scenario"],
        "world_production_wages_scenario"
    );
    assert_eq!(decoded["source"]["mode"], "scripted_replay");
    assert_eq!(
        decoded["source"]["note"],
        "Canonical World snapshots; this is not autonomous simulation"
    );
    for (field, expected) in [
        ("accounts", vec!["Supplier payroll", "Independent wallet"]),
        ("resources", vec!["Ore", "Fuel", "Credits"]),
        ("people", vec!["Supplier director", "Acting deputy"]),
        ("organizations", vec!["District guard", "Fuel supplier"]),
    ] {
        if names.manifest.is_some() && ["people", "organizations"].contains(&field) {
            // Dynamic labels are checked in full against the named projection
            // above; retain the original fixed assertions for unnamed exports.
            continue;
        }
        let labels = decoded["labels"][field]
            .as_object()
            .unwrap_or_else(|| panic!("labels.{field} must be an id-keyed object"));
        for label in expected {
            assert!(
                labels.values().any(|value| value == label),
                "labels.{field} carries {label}"
            );
        }
    }
    // The export must not leak machine paths or credentials.
    let text = String::from_utf8_lossy(&written);
    for forbidden in ["/home/", "ai-debian", "FDE_REPLAY_OUTPUT", "token"] {
        assert!(
            !text.contains(forbidden),
            "exported replay must not contain {forbidden:?}"
        );
    }
    let written_frames = decoded["frames"].as_array().expect("frames array");
    assert_eq!(written_frames.len(), frames.len());
    for (frame, written_frame) in frames.iter().zip(written_frames) {
        frame
            .world
            .validate()
            .expect("every exported frame validates");
        roundtrip(&frame.world);
        for resource in [ORE, FUEL, MONEY] {
            assert_eq!(
                ledger_quantity(&frame.world, resource, LedgerMovement::Source)
                    - ledger_quantity(&frame.world, resource, LedgerMovement::Sink),
                buckets_total(&frame.world, resource)
            );
        }
        assert_eq!(decoded_world(written_frame), frame.world);
        assert_eq!(written_frame["id"], frame.id);
        assert_eq!(written_frame["tick"], frame.tick);
        assert_eq!(written_frame["assessment"]["potential"], frame.potential);
        assert_eq!(written_frame["evidence"]["ledger_ids"], {
            serde_json::json!(frame.ledger_ids)
        });
        assert_eq!(
            written_frame["evidence"]["receipts"]
                .as_array()
                .expect("receipts array")
                .len(),
            frame.receipts.len()
        );
        let binding = written_frame["assessment"]["binding"]
            .as_array()
            .expect("binding array");
        assert_eq!(
            binding.len(),
            frame.binding.len(),
            "binding is serialized, not summarized away"
        );
        let stores: Vec<&str> = written_frame["evidence"]["receipts"]
            .as_array()
            .expect("receipts")
            .iter()
            .map(|receipt| {
                receipt["store"]
                    .as_str()
                    .expect("receipt store is a string")
            })
            .collect();
        for store in stores {
            assert!(
                ["production", "contract", "operation", "status"].contains(&store),
                "receipt store {store} is part of the fixed contract"
            );
        }
    }
    assert_eq!(
        decoded_world(written_frames.last().expect("final frame")),
        final_world
    );
    let ledger_rows: usize = frames
        .iter()
        .map(|frame| frame.world.economy().ledger.len())
        .max()
        .expect("frames");
    println!(
        "exported {} frames, {} bytes, {} ledger rows at the final frame, {} receipts cited",
        frames.len(),
        written.len(),
        ledger_rows,
        frames
            .iter()
            .map(|frame| frame.receipts.len())
            .sum::<usize>(),
    );
}
