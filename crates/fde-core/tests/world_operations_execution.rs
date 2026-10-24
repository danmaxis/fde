//! G08-O1b: atomic costed operation execution with occupancy.
//! Spec: FDE-05 section 5 ("capacity is not execution": pay the actual
//! bottleneck costs and record the action). Receipts are World-authored from
//! real ledger ids; every failure leaves the World byte-equal.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    assets::{AssetDescription, AssetId, AssetLabelBinding, AssetRegistry},
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        Eligibility, GovernancePolicy, Institutions, LifecycleMode, Office, Organization,
    },
    justice::{AuthorityGrant, Competency, Justice, LegalProfile},
    people::{
        ActionCapability, ActionKind, ActionTemplate, ActionTemplateConfig, DecisionConfig,
        Individual, Need, NeedRelief,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, AssetRole, Bottleneck, LifecycleRequest,
        OperationAssessmentRequest, OperationReceipt, OperationRequest, OperationTemplate,
        OperationalConfig, World, WorldError,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const GUARD: OrganizationId = OrganizationId(10);
const OTHER: OrganizationId = OrganizationId(20);
const FUEL: ResourceId = ResourceId(1);

type VehicleSeed = (&'static str, OrganizationId);
type PrepareFn = fn(&mut BTreeMap<PersonId, Individual>);
type RoleSeed = (&'static str, AssetRole, u32);
type Slots = Vec<(OrganizationId, u32)>;

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn no_prepare(_: &mut BTreeMap<PersonId, Individual>) {}

struct Spec {
    /// Members of the guard organization (person 1 is the lifecycle actor).
    guards: Vec<u64>,
    fuel: i64,
    reserved: i64,
    extra_fuel: i64,
    assets: Vec<VehicleSeed>,
    busy: Vec<u64>,
    grant: bool,
    hierarchical: bool,
    prepare: PrepareFn,
    seed_cause: &'static str,
}

impl Spec {
    fn patrol() -> Self {
        Self {
            guards: vec![1, 3],
            fuel: 10,
            reserved: 0,
            extra_fuel: 0,
            assets: vec![("veh-1", GUARD)],
            busy: vec![],
            grant: true,
            hierarchical: false,
            prepare: no_prepare,
            seed_cause: "seed fuel",
        }
    }
}

struct Fx {
    world: World,
    acct: AccountId,
    extra: AccountId,
    other_org_acct: AccountId,
    person_acct: AccountId,
}

fn build(spec: &Spec) -> Fx {
    let governance = if spec.hierarchical {
        GovernancePolicy::Hierarchical {
            office: OfficeId(1),
        }
    } else {
        GovernancePolicy::Decentralized { local_limit: 10 }
    };
    let mut guard = Organization::new(GUARD, "Guard", governance).unwrap();
    let mut other = Organization::new(
        OTHER,
        "Other",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    if !spec.hierarchical {
        guard.set_lifecycle_mode(LifecycleMode::Dynamic);
    }
    other.set_lifecycle_mode(LifecycleMode::Dynamic);
    guard.capacities = vec![("operating".into(), 1)];
    other.capacities = vec![("operating".into(), 1)];
    let mut people = BTreeMap::new();
    for id in &spec.guards {
        guard.add_member(PersonId(*id), Tick::ZERO).unwrap();
        let mut person = Individual::new(PersonId(*id), format!("guard{id}"));
        person.relations.membership = Some(GUARD);
        people.insert(PersonId(*id), person);
    }
    other.add_member(PersonId(2), Tick::ZERO).unwrap();
    let mut two = Individual::new(PersonId(2), "other member");
    two.relations.membership = Some(OTHER);
    people.insert(PersonId(2), two);
    // A person who belongs to no organization at all.
    people.insert(PersonId(99), Individual::new(PersonId(99), "outsider"));
    if spec.hierarchical {
        guard
            .define_office(Office::new(OfficeId(1), "Commander", 1, vec![]))
            .unwrap();
        guard
            .assign(
                OfficeId(1),
                &Eligibility {
                    person: PersonId(spec.guards[0]),
                    alive: true,
                    in_custody: false,
                    skills: vec![],
                    support: 50,
                    member_of: vec![GUARD],
                },
                Tick::ZERO,
                false,
            )
            .unwrap();
    }
    (spec.prepare)(&mut people);

    let mut catalogue = Catalogue::new(1);
    let mut fuel = ResourceDefinition::stock(FUEL, "fuel", "energy", "litre");
    fuel.transferable = true;
    catalogue.insert(fuel).unwrap();
    let mut economy = Economy::new(catalogue);
    let acct = economy
        .create_account(AccountOwner::Organization(GUARD), None)
        .unwrap();
    if spec.fuel > 0 {
        economy
            .initialize(acct, FUEL, q(spec.fuel), spec.seed_cause)
            .unwrap();
    }
    if spec.reserved > 0 {
        economy
            .reserve(acct, FUEL, q(spec.reserved), "future patrol", Tick::ZERO)
            .unwrap();
    }
    let extra = economy
        .create_account(AccountOwner::Organization(GUARD), None)
        .unwrap();
    if spec.extra_fuel > 0 {
        economy
            .initialize(extra, FUEL, q(spec.extra_fuel), "seed extra fuel")
            .unwrap();
    }
    let other_org_acct = economy
        .create_account(AccountOwner::Organization(OTHER), None)
        .unwrap();
    economy
        .initialize(other_org_acct, FUEL, q(1000), "seed other fuel")
        .unwrap();
    let person_acct = economy
        .create_account(AccountOwner::Person(PersonId(99)), None)
        .unwrap();
    economy
        .initialize(person_acct, FUEL, q(1000), "seed person fuel")
        .unwrap();

    let wallets: Vec<(u64, AccountId)> = spec
        .busy
        .iter()
        .map(|id| {
            (
                *id,
                economy
                    .create_account(AccountOwner::Person(PersonId(*id)), None)
                    .unwrap(),
            )
        })
        .collect();
    let known = BTreeSet::from([GUARD, OTHER]);
    let mut registry = AssetRegistry::new();
    for (name, owner) in &spec.assets {
        let id = AssetId::new(*name).unwrap();
        registry
            .declare_asset(
                id.clone(),
                *owner,
                None,
                AssetDescription {
                    type_name: "vehicle".into(),
                    metadata: serde_json::json!({}),
                },
                Tick::ZERO,
                "seed vehicle",
                0,
            )
            .unwrap();
        registry
            .bind_asset_label(AssetLabelBinding::new(*owner, *name, id), &known, &economy)
            .unwrap();
        if *owner == GUARD {
            guard.assets.push((*name).into());
        } else {
            other.assets.push((*name).into());
        }
    }
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    if spec.grant {
        justice
            .register_authority(AuthorityGrant {
                organization: GUARD,
                competencies: vec![Competency::ExecuteOrder],
                jurisdictions: vec!["district".into()],
            })
            .unwrap();
    }
    let mut world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([guard, other]).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![ActionTemplate {
                action_id: 12,
                kind: ActionKind::Rest,
                relief: NeedRelief::one(Need::Wellbeing, 5),
                costs: vec![],
                payouts: vec![],
                duration: 5,
                economic_value: 0,
                affinity: 0,
                perceived_risk: 0,
                principle_penalty: 0,
                requires_freedom: true,
                required_capabilities: vec![],
                required_skill: None,
                belief_subject: None,
            }],
        },
        DecisionConfig::default(),
        registry,
    )
    .unwrap();
    // A genuinely busy guard: a multi-tick Rest action started through the
    // real action API.
    for (id, wallet) in wallets {
        world
            .bind_actor(ActorBinding {
                person: PersonId(id),
                account: wallet,
                capabilities: vec![ActionCapability::Supplier],
                skills: BTreeMap::new(),
                location: None,
            })
            .unwrap();
        world
            .bind_action(ActionBinding {
                actor: PersonId(id),
                action_id: 12,
                cost_destinations: vec![],
                provisions: vec![],
                payout_accounts: vec![],
            })
            .unwrap();
        let outcome = world.start_action(PersonId(id), 12).unwrap();
        assert!(!outcome.completed, "busy guard must still be mid-action");
    }
    Fx {
        world,
        acct,
        extra,
        other_org_acct,
        person_acct,
    }
}

fn patrol_template(duration: u32) -> OperationTemplate {
    OperationTemplate {
        id: 1,
        name: "Patrol".into(),
        competency: Competency::ExecuteOrder,
        jurisdiction: "district".into(),
        per_operation: vec![(FUEL, q(5))],
        personnel: 1,
        vehicles: 1,
        facilities: 0,
        duration,
        required_capabilities: vec![],
    }
}

fn config(roles: &[RoleSeed], duration: u32, slots: Slots) -> OperationalConfig {
    OperationalConfig {
        templates: vec![patrol_template(duration)],
        asset_roles: roles
            .iter()
            .map(|(name, role, cap)| (AssetId::new(*name).unwrap(), *role, *cap))
            .collect(),
        schedule_slots: slots,
    }
}

fn configured(spec: &Spec, roles: &[RoleSeed], duration: u32, slots: Slots) -> Fx {
    let mut fx = build(spec);
    fx.world
        .configure_operations(config(roles, duration, slots))
        .unwrap();
    fx
}

fn asset(name: &str) -> AssetId {
    AssetId::new(name).unwrap()
}

fn req(
    input_id: u64,
    count: u32,
    accounts: &[AccountId],
    personnel: &[u64],
    assets: &[&str],
    tick: u64,
) -> OperationRequest {
    OperationRequest {
        input_id,
        template: 1,
        organization: GUARD,
        count,
        accounts: accounts.to_vec(),
        personnel: personnel.iter().map(|p| PersonId(*p)).collect(),
        assets: assets.iter().map(|a| asset(a)).collect(),
        tick: Tick::new(tick),
    }
}

fn json(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

fn available(world: &World, account: AccountId) -> Quantity {
    world.economy().account(account).unwrap().balances[&FUEL].available
}

fn limit(world: &World, accounts: &[AccountId], which: Bottleneck) -> Option<u32> {
    world
        .assess_operation(&OperationAssessmentRequest {
            template: 1,
            organization: GUARD,
            accounts: accounts.to_vec(),
        })
        .unwrap()
        .limits
        .iter()
        .find(|(b, _)| *b == which)
        .map(|(_, n)| *n)
}

fn potential(world: &World, accounts: &[AccountId]) -> u32 {
    world
        .assess_operation(&OperationAssessmentRequest {
            template: 1,
            organization: GUARD,
            accounts: accounts.to_vec(),
        })
        .unwrap()
        .potential
}

/// The request must be rejected and the World must be byte-equal afterwards.
fn assert_rejected(world: &World, request: OperationRequest, why: &str) {
    let mut candidate = world.clone();
    let before = json(&candidate);
    let result = candidate.execute_operation(request);
    assert!(result.is_err(), "must reject: {why}");
    assert_eq!(
        json(&candidate),
        before,
        "byte-equal after rejection: {why}"
    );
    assert_eq!(&candidate, world, "equal after rejection: {why}");
}

fn two_vehicles() -> [RoleSeed; 2] {
    [
        ("veh-1", AssetRole::Vehicle, 1),
        ("veh-2", AssetRole::Vehicle, 1),
    ]
}

#[test]
fn patrol_executes_and_pays_actual_costs() {
    let mut fx = configured(
        &Spec::patrol(),
        &[("veh-1", AssetRole::Vehicle, 2)],
        3,
        vec![],
    );
    assert_eq!(potential(&fx.world, &[fx.acct]), 2);
    let ledger_before = fx.world.economy().ledger.len();
    let request = req(1, 2, &[fx.acct], &[1, 3], &["veh-1"], 0);
    let receipt = fx.world.execute_operation(request.clone()).unwrap();

    assert_eq!(receipt.sequence, 1);
    assert_eq!(receipt.request, request);
    assert_eq!(receipt.template, patrol_template(3));
    assert_eq!(
        receipt.rules_revision,
        fx.world.rules_history().last().unwrap().revision
    );
    assert_eq!(receipt.ends_at, Tick::new(3));
    assert_eq!(receipt.costs, vec![(fx.acct, FUEL, q(10))]);
    assert_eq!(receipt.ledger_ids.len(), 1);
    assert_eq!(
        fx.world.operation_receipts(),
        std::slice::from_ref(&receipt)
    );

    // Fuel is paid exactly and the ledger gained exactly the consume entries.
    assert_eq!(available(&fx.world, fx.acct), q(0));
    let added = &fx.world.economy().ledger[ledger_before..];
    assert_eq!(added.len(), 1);
    let ids: Vec<_> = added.iter().map(|e| e.id).collect();
    assert_eq!(ids, receipt.ledger_ids);
    for entry in added {
        assert_eq!(entry.cause, "operation:1");
        assert_eq!(entry.from, Some(fx.acct));
        assert_eq!(entry.to, None);
        assert_eq!(entry.resource, FUEL);
        assert_eq!(entry.quantity, q(10));
        assert_eq!(entry.tick, Tick::ZERO);
    }
    fx.world.validate().unwrap();

    // Occupied now and until ends_at (exclusive).
    assert_eq!(potential(&fx.world, &[fx.acct]), 0);
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Personnel), Some(0));
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Vehicles), Some(0));
    fx.world.set_tick(Tick::new(2)).unwrap();
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Personnel), Some(0));
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Vehicles), Some(0));

    // Free again at ends_at with no tick processing; only the fuel remains short.
    fx.world.set_tick(Tick::new(3)).unwrap();
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Personnel), Some(2));
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Vehicles), Some(2));
    assert_eq!(
        limit(&fx.world, &[fx.acct], Bottleneck::Resource(FUEL)),
        Some(0)
    );
    let assessment = fx
        .world
        .assess_operation(&OperationAssessmentRequest {
            template: 1,
            organization: GUARD,
            accounts: vec![fx.acct],
        })
        .unwrap();
    assert_eq!(assessment.potential, 0);
    assert_eq!(assessment.binding, vec![Bottleneck::Resource(FUEL)]);
    fx.world.validate().unwrap();
}

#[test]
fn count_above_capacity_rejected_byte_equal() {
    let spec = Spec {
        guards: vec![1, 3, 4],
        fuel: 20,
        ..Spec::patrol()
    };
    let fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 2)], 3, vec![]);
    assert_eq!(potential(&fx.world, &[fx.acct]), 2);
    assert_rejected(
        &fx.world,
        req(1, 3, &[fx.acct], &[1, 3, 4], &["veh-1"], 0),
        "count 3 above vehicle capacity 2",
    );
    assert_rejected(
        &fx.world,
        req(1, 0, &[fx.acct], &[], &["veh-1"], 0),
        "count 0",
    );
    // Control: count 2 is accepted.
    let mut ok = fx.world.clone();
    ok.execute_operation(req(1, 2, &[fx.acct], &[1, 3], &["veh-1"], 0))
        .unwrap();
}

#[test]
fn insufficient_funds_rollback() {
    // Enough in total but 15 of 20 reserved: only 5 available, 10 needed.
    let spec = Spec {
        fuel: 20,
        reserved: 15,
        ..Spec::patrol()
    };
    let fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 2)], 3, vec![]);
    assert_rejected(
        &fx.world,
        req(1, 2, &[fx.acct], &[1, 3], &["veh-1"], 0),
        "reserved stock is not available",
    );

    // Selected accounts are short in sum even though another org account of the
    // same organization or other owners hold plenty.
    let spec = Spec {
        fuel: 3,
        extra_fuel: 3,
        ..Spec::patrol()
    };
    let fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 2)], 3, vec![]);
    let mut both = [fx.acct, fx.extra];
    both.sort();
    assert_rejected(
        &fx.world,
        req(1, 2, &both, &[1, 3], &["veh-1"], 0),
        "6 available, 10 needed",
    );
    assert_rejected(
        &fx.world,
        req(1, 2, &[fx.acct], &[1, 3], &["veh-1"], 0),
        "only selected account counts",
    );

    // Deterministic split in ascending account order when the first is short.
    let spec = Spec {
        fuel: 7,
        extra_fuel: 5,
        ..Spec::patrol()
    };
    let mut fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 2)], 3, vec![]);
    assert!(fx.acct < fx.extra);
    let mut both = [fx.acct, fx.extra];
    both.sort();
    let ledger_before = fx.world.economy().ledger.len();
    let receipt = fx
        .world
        .execute_operation(req(1, 2, &both, &[1, 3], &["veh-1"], 0))
        .unwrap();
    assert_eq!(
        receipt.costs,
        vec![(fx.acct, FUEL, q(7)), (fx.extra, FUEL, q(3))]
    );
    assert_eq!(receipt.ledger_ids.len(), 2);
    assert!(receipt.ledger_ids[0] < receipt.ledger_ids[1]);
    assert_eq!(available(&fx.world, fx.acct), q(0));
    assert_eq!(available(&fx.world, fx.extra), q(2));
    let added = &fx.world.economy().ledger[ledger_before..];
    assert_eq!(added.len(), 2);
    assert_eq!(added[0].from, Some(fx.acct));
    assert_eq!(added[0].quantity, q(7));
    assert_eq!(added[1].from, Some(fx.extra));
    assert_eq!(added[1].quantity, q(3));
    assert!(added.iter().all(|e| e.cause == "operation:1"));
    fx.world.validate().unwrap();
}

fn base_pool_prepare(people: &mut BTreeMap<PersonId, Individual>) {
    people
        .get_mut(&PersonId(4))
        .unwrap()
        .die(Tick::ZERO)
        .unwrap();
    people
        .get_mut(&PersonId(5))
        .unwrap()
        .detain(Tick::ZERO)
        .unwrap();
}

#[test]
fn selection_revalidated() {
    let spec = Spec {
        guards: vec![1, 3, 4, 5, 6, 7, 8],
        fuel: 100,
        assets: vec![
            ("veh-1", GUARD),
            ("veh-2", GUARD), // no configured role
            ("veh-3", OTHER), // role, but owned by another organization
            ("veh-4", GUARD),
            ("veh-5", GUARD),
        ],
        busy: vec![6],
        prepare: base_pool_prepare,
        ..Spec::patrol()
    };
    let roles = [
        ("veh-1", AssetRole::Vehicle, 1),
        ("veh-3", AssetRole::Vehicle, 1),
        ("veh-4", AssetRole::Vehicle, 1),
        ("veh-5", AssetRole::Vehicle, 1),
    ];
    let mut fx = configured(&spec, &roles, 3, vec![]);
    let a = fx.acct;
    // Establish an active operation: person 1 and veh-1 are occupied.
    fx.world
        .execute_operation(req(1, 1, &[a], &[1], &["veh-1"], 0))
        .unwrap();
    let w = &fx.world;

    // Control: a clean disjoint selection is accepted.
    let mut ok = w.clone();
    ok.execute_operation(req(50, 1, &[a], &[3], &["veh-4"], 0))
        .unwrap();

    assert_rejected(
        w,
        req(50, 2, &[a], &[3], &["veh-4", "veh-5"], 0),
        "personnel count below count * template.personnel",
    );
    assert_rejected(
        w,
        req(50, 1, &[a], &[3, 7], &["veh-4"], 0),
        "personnel count above count * template.personnel",
    );
    assert_rejected(w, req(50, 1, &[a], &[], &["veh-4"], 0), "no personnel");
    assert_rejected(
        w,
        req(50, 1, &[a], &[2], &["veh-4"], 0),
        "member of another organization",
    );
    assert_rejected(
        w,
        req(50, 1, &[a], &[99], &["veh-4"], 0),
        "belongs to no organization",
    );
    assert_rejected(w, req(50, 1, &[a], &[4], &["veh-4"], 0), "dead person");
    assert_rejected(w, req(50, 1, &[a], &[5], &["veh-4"], 0), "detained person");
    assert_rejected(
        w,
        req(50, 1, &[a], &[6], &["veh-4"], 0),
        "person busy in an action",
    );
    assert_rejected(
        w,
        req(50, 1, &[a], &[1], &["veh-4"], 0),
        "person occupied by an active operation",
    );
    assert_rejected(
        w,
        req(50, 1, &[a], &[3], &["veh-3"], 0),
        "asset not owned by the organization",
    );
    assert_rejected(
        w,
        req(50, 1, &[a], &[3], &["veh-2"], 0),
        "asset without operational role",
    );
    assert_rejected(w, req(50, 1, &[a], &[3], &["ghost"], 0), "unknown asset");
    assert_rejected(
        w,
        req(50, 1, &[a], &[3], &["veh-1"], 0),
        "asset occupied by an active operation",
    );
    assert_rejected(w, req(50, 1, &[a], &[3], &[], 0), "no vehicle selected");
    assert_rejected(
        w,
        req(50, 2, &[a], &[7, 3], &["veh-4", "veh-5"], 0),
        "unsorted personnel",
    );
    assert_rejected(
        w,
        req(50, 2, &[a], &[3, 3], &["veh-4", "veh-5"], 0),
        "duplicate personnel",
    );
    assert_rejected(
        w,
        req(50, 1, &[a], &[3], &["veh-5", "veh-4"], 0),
        "unsorted assets",
    );
    assert_rejected(
        w,
        req(50, 2, &[a], &[3, 7], &["veh-4", "veh-4"], 0),
        "duplicate assets must not double capacity",
    );
    assert_rejected(w, req(50, 1, &[a], &[3], &["veh-4"], 1), "future tick");
    let mut stale = w.clone();
    stale.set_tick(Tick::new(1)).unwrap();
    assert_rejected(&stale, req(50, 1, &[a], &[3], &["veh-4"], 0), "stale tick");
    let mut unknown_template = req(50, 1, &[a], &[3], &["veh-4"], 0);
    unknown_template.template = 404;
    assert_rejected(w, unknown_template, "unknown template");
    let mut unknown_org = req(50, 1, &[a], &[3], &["veh-4"], 0);
    unknown_org.organization = OrganizationId(999);
    assert_rejected(w, unknown_org, "unknown organization");
    assert_rejected(
        w,
        req(50, 1, &[fx.other_org_acct], &[3], &["veh-4"], 0),
        "account of another organization",
    );
    assert_rejected(
        w,
        req(50, 1, &[fx.person_acct], &[3], &["veh-4"], 0),
        "person account",
    );
    assert_rejected(
        w,
        req(50, 1, &[a, a], &[3], &["veh-4"], 0),
        "duplicate accounts",
    );
    assert_rejected(w, req(50, 1, &[], &[3], &["veh-4"], 0), "no accounts");

    // Missing authority.
    let ungranted = configured(
        &Spec {
            grant: false,
            ..Spec::patrol()
        },
        &[("veh-1", AssetRole::Vehicle, 2)],
        3,
        vec![],
    );
    let acct = ungranted.acct;
    assert_rejected(
        &ungranted.world,
        req(1, 1, &[acct], &[1], &["veh-1"], 0),
        "missing operational authority",
    );
    ungranted.world.validate().unwrap();

    // Dissolved organization.
    let mut dissolved = configured(
        &Spec::patrol(),
        &[("veh-1", AssetRole::Vehicle, 2)],
        3,
        vec![],
    );
    let mut dissolve = LifecycleRequest::dissolve(GUARD, OTHER, PersonId(2), Tick::ZERO);
    dissolve.source_authorization.actor = PersonId(1);
    dissolved.world.dissolve_organization(dissolve).unwrap();
    let acct = dissolved.acct;
    assert_rejected(
        &dissolved.world,
        req(1, 1, &[acct], &[1], &["veh-1"], 0),
        "dissolved organization",
    );
}

#[test]
fn idempotent_input() {
    let mut fx = configured(
        &Spec::patrol(),
        &[("veh-1", AssetRole::Vehicle, 2)],
        3,
        vec![],
    );
    let request = req(7, 1, &[fx.acct], &[1], &["veh-1"], 0);
    let first = fx.world.execute_operation(request.clone()).unwrap();
    let snapshot = json(&fx.world);
    let ledger_len = fx.world.economy().ledger.len();
    let fuel = available(&fx.world, fx.acct);
    assert_eq!(fuel, q(5));

    let again = fx.world.execute_operation(request.clone()).unwrap();
    assert_eq!(again, first);
    assert_eq!(fx.world.operation_receipts().len(), 1);
    assert_eq!(fx.world.economy().ledger.len(), ledger_len);
    assert_eq!(available(&fx.world, fx.acct), fuel);
    assert_eq!(json(&fx.world), snapshot);

    // Same input id, different request.
    let mut different = request.clone();
    different.personnel = vec![PersonId(3)];
    let mut candidate = fx.world.clone();
    assert_eq!(
        candidate.execute_operation(different),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(json(&candidate), snapshot);
    let other_count = req(7, 2, &[fx.acct], &[1, 3], &["veh-1"], 0);
    assert_eq!(
        candidate.execute_operation(other_count),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(json(&candidate), snapshot);

    // Identity survives time: the original request is still idempotent after
    // the operation ended and resources are free again.
    fx.world.set_tick(Tick::new(10)).unwrap();
    let after = fx.world.operation_receipts().to_vec();
    assert_eq!(fx.world.execute_operation(request).unwrap(), first);
    assert_eq!(fx.world.operation_receipts(), after.as_slice());
}

#[test]
fn schedule_slots_limit_concurrency() {
    // Both role assets must exist in the fixture registry.
    let two_vehicle_spec = Spec {
        assets: vec![("veh-1", GUARD), ("veh-2", GUARD)],
        ..Spec::patrol()
    };
    let mut fx = configured(&two_vehicle_spec, &two_vehicles(), 3, vec![(GUARD, 1)]);
    let first = fx
        .world
        .execute_operation(req(1, 1, &[fx.acct], &[1], &["veh-1"], 0))
        .unwrap();
    assert_eq!(first.ends_at, Tick::new(3));
    // Disjoint person and vehicle: only the slot limit can reject this.
    let second = req(2, 1, &[fx.acct], &[3], &["veh-2"], 0);
    assert_rejected(&fx.world, second, "slot limit reached at tick 0");
    fx.world.set_tick(Tick::new(2)).unwrap();
    assert_rejected(
        &fx.world,
        req(2, 1, &[fx.acct], &[3], &["veh-2"], 2),
        "slot still taken at tick 2",
    );
    fx.world.set_tick(Tick::new(3)).unwrap();
    let second = fx
        .world
        .execute_operation(req(2, 1, &[fx.acct], &[3], &["veh-2"], 3))
        .unwrap();
    assert_eq!(second.sequence, 2);
    assert_eq!(second.ends_at, Tick::new(6));
    assert_eq!(fx.world.operation_receipts().len(), 2);
    fx.world.validate().unwrap();

    // Control: without a configured slot limit the same pair is concurrent.
    let mut free = configured(&two_vehicle_spec, &two_vehicles(), 3, vec![]);
    free.world
        .execute_operation(req(1, 1, &[free.acct], &[1], &["veh-1"], 0))
        .unwrap();
    free.world
        .execute_operation(req(2, 1, &[free.acct], &[3], &["veh-2"], 0))
        .unwrap();
}

#[test]
fn capacity_is_not_execution() {
    let mut fx = configured(
        &Spec::patrol(),
        &[("veh-1", AssetRole::Vehicle, 2)],
        3,
        vec![],
    );
    let before = json(&fx.world);
    for _ in 0..10 {
        assert_eq!(potential(&fx.world, &[fx.acct]), 2);
    }
    assert_eq!(json(&fx.world), before);
    assert!(fx.world.operation_receipts().is_empty());
    assert_eq!(available(&fx.world, fx.acct), q(10));

    fx.world
        .execute_operation(req(1, 1, &[fx.acct], &[1], &["veh-1"], 0))
        .unwrap();
    assert_ne!(json(&fx.world), before);
    assert_eq!(fx.world.operation_receipts().len(), 1);
    assert_eq!(available(&fx.world, fx.acct), q(5));
    // Potential reflects occupancy and spent stock, and stays read-only.
    let after = json(&fx.world);
    assert_eq!(potential(&fx.world, &[fx.acct]), 0);
    assert_eq!(json(&fx.world), after);
}

fn ingress_world() -> (World, AccountId) {
    let spec = Spec {
        guards: vec![1, 3, 4],
        fuel: 20,
        assets: vec![("veh-1", GUARD), ("veh-2", GUARD)],
        ..Spec::patrol()
    };
    let mut fx = configured(&spec, &two_vehicles(), 3, vec![]);
    let a = fx.acct;
    fx.world
        .execute_operation(req(1, 1, &[a], &[1], &["veh-1"], 0))
        .unwrap();
    fx.world
        .execute_operation(req(2, 1, &[a], &[3], &["veh-2"], 0))
        .unwrap();
    fx.world.set_tick(Tick::new(3)).unwrap();
    fx.world
        .execute_operation(req(3, 1, &[a], &[4], &["veh-1"], 3))
        .unwrap();
    (fx.world, a)
}

const RECEIPTS: &str = "operation_receipts";

#[test]
fn ingress() {
    let (world, _) = ingress_world();
    world.validate().unwrap();
    assert_eq!(world.operation_receipts().len(), 3);
    let value = serde_json::to_value(&world).unwrap();
    assert!(
        value.get(RECEIPTS).is_some_and(|v| v.is_array()),
        "World serializes receipts under `{RECEIPTS}`"
    );

    // Roundtrip is equal and byte-stable.
    let text = json(&world);
    let decoded: World = serde_json::from_str(&text).unwrap();
    assert_eq!(decoded, world);
    assert_eq!(json(&decoded), text);
    assert_eq!(decoded.operation_receipts(), world.operation_receipts());
    let _typed: &[OperationReceipt] = decoded.operation_receipts();

    let load = |forged: serde_json::Value| serde_json::from_value::<World>(forged);
    assert!(load(value.clone()).is_ok(), "control loads");

    let reject = |name: &str, mutate: &dyn Fn(&mut serde_json::Value)| {
        let mut forged = value.clone();
        mutate(&mut forged);
        assert!(load(forged).is_err(), "must reject forged ingress: {name}");
    };

    reject("receipt cost changed", &|v| {
        v[RECEIPTS][0]["costs"][0][2] = serde_json::json!(9999);
    });
    reject("ledger entry removed", &|v| {
        let ledger = v["economy"]["ledger"].as_array_mut().unwrap();
        let at = ledger
            .iter()
            .position(|e| e["cause"] == "operation:1")
            .expect("operation ledger entry present");
        ledger.remove(at);
    });
    reject("operation ledger entry added", &|v| {
        let ledger = v["economy"]["ledger"].as_array_mut().unwrap();
        let mut extra = ledger
            .iter()
            .find(|e| e["cause"] == "operation:1")
            .cloned()
            .unwrap();
        let next = ledger.last().unwrap()["id"].as_u64().unwrap() + 1;
        extra["id"] = serde_json::json!(next);
        ledger.push(extra);
    });
    reject("orphan operation cause without receipt", &|v| {
        let ledger = v["economy"]["ledger"].as_array_mut().unwrap();
        let mut extra = ledger
            .iter()
            .find(|e| e["cause"] == "operation:1")
            .cloned()
            .unwrap();
        let next = ledger.last().unwrap()["id"].as_u64().unwrap() + 1;
        extra["id"] = serde_json::json!(next);
        extra["cause"] = serde_json::json!("operation:42");
        ledger.push(extra);
    });
    reject("ledger id points to a wrong entry", &|v| {
        let first = v["economy"]["ledger"][0]["id"].clone();
        v[RECEIPTS][0]["ledger_ids"][0] = first;
    });
    reject("duplicate input_id", &|v| {
        let id = v[RECEIPTS][0]["request"]["input_id"].clone();
        v[RECEIPTS][1]["request"]["input_id"] = id;
    });
    reject("overlapping occupancy of the same person", &|v| {
        let person = v[RECEIPTS][0]["request"]["personnel"].clone();
        v[RECEIPTS][1]["request"]["personnel"] = person;
    });
    reject("overlapping occupancy of the same asset", &|v| {
        let assets = v[RECEIPTS][0]["request"]["assets"].clone();
        v[RECEIPTS][1]["request"]["assets"] = assets;
    });
    reject("template differs from the rules snapshot", &|v| {
        v[RECEIPTS][0]["template"]["name"] = serde_json::json!("Forged patrol");
    });
    reject("template duration differs from the snapshot", &|v| {
        v[RECEIPTS][0]["template"]["duration"] = serde_json::json!(1);
    });
    reject("ends_at changed", &|v| {
        v[RECEIPTS][2]["ends_at"] = serde_json::json!(99);
    });
    reject("sequence gap", &|v| {
        v[RECEIPTS][2]["sequence"] = serde_json::json!(5);
    });
    reject("receipt removed leaving a gap", &|v| {
        v[RECEIPTS].as_array_mut().unwrap().remove(1);
    });
    reject("receipt in the future", &|v| {
        v[RECEIPTS][2]["request"]["tick"] = serde_json::json!(50);
        v[RECEIPTS][2]["ends_at"] = serde_json::json!(53);
    });

    // Legacy world: no receipts field loads with none.
    let legacy_source = configured(
        &Spec::patrol(),
        &[("veh-1", AssetRole::Vehicle, 2)],
        3,
        vec![],
    )
    .world;
    let mut legacy = serde_json::to_value(&legacy_source).unwrap();
    legacy.as_object_mut().unwrap().remove(RECEIPTS);
    let loaded: World = serde_json::from_value(legacy).unwrap();
    assert!(loaded.operation_receipts().is_empty());
    assert_eq!(loaded, legacy_source);
}

#[test]
fn ingress_rejects_zero_ledger_id_without_panic() {
    let (world, _) = ingress_world();
    let mut value = serde_json::to_value(&world).unwrap();
    value[RECEIPTS][0]["ledger_ids"][0] = serde_json::json!(0);
    let outcome = std::panic::catch_unwind(|| serde_json::from_value::<World>(value));
    match outcome {
        Ok(result) => assert!(result.is_err(), "zero ledger id must be rejected"),
        Err(_) => panic!("loading a zero ledger id panicked instead of returning Err"),
    }
}

#[test]
fn non_consume_operation_cause_is_not_an_operation_payment() {
    // A real, non-consume ledger entry whose free-form cause merely starts
    // with `operation:` is not an operation payment and needs no receipt.
    let spec = Spec {
        seed_cause: "operation:7 seed",
        ..Spec::patrol()
    };
    let mut fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 2)], 3, vec![]);
    let seeded = fx
        .world
        .economy()
        .ledger
        .iter()
        .find(|e| e.cause.starts_with("operation:"))
        .expect("seed entry present");
    assert_eq!(seeded.from, None);
    fx.world.validate().unwrap();
    let text = json(&fx.world);
    let decoded: World = serde_json::from_str(&text).unwrap();
    assert_eq!(decoded, fx.world);
    assert_eq!(json(&decoded), text);

    // A real operation still works alongside it.
    let receipt = fx
        .world
        .execute_operation(req(1, 2, &[fx.acct], &[1, 3], &["veh-1"], 0))
        .unwrap();
    assert_eq!(receipt.ledger_ids.len(), 1);
    fx.world.validate().unwrap();
    let text = json(&fx.world);
    assert_eq!(serde_json::from_str::<World>(&text).unwrap(), fx.world);
}
