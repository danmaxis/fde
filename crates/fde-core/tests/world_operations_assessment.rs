//! G08-O1a: operational configuration and read-only capacity assessment.
//! Spec: FDE-05 section 5 (`max_operations = min_r floor(q/d)` also limited by
//! workers, vehicles, schedule, authority); capacity is not execution.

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
        ActionBinding, ActorBinding, AssetRole, Bottleneck, LifeChange, LifecycleRequest,
        OperationAssessment, OperationAssessmentRequest, OperationTemplate, OperationalConfig,
        StatusObservation, World,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const GUARD: OrganizationId = OrganizationId(10);
const OTHER: OrganizationId = OrganizationId(20);
const FUEL: ResourceId = ResourceId(1);

type VehicleSeed = (&'static str, OrganizationId);
type PrepareFn = fn(&mut BTreeMap<PersonId, Individual>);
type RoleSeed = (&'static str, AssetRole, u32);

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
            .initialize(acct, FUEL, q(spec.fuel), "seed fuel")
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

fn patrol_template() -> OperationTemplate {
    OperationTemplate {
        id: 1,
        name: "Patrol".into(),
        competency: Competency::ExecuteOrder,
        jurisdiction: "district".into(),
        per_operation: vec![(FUEL, q(5))],
        personnel: 1,
        vehicles: 1,
        facilities: 0,
        duration: 1,
        required_capabilities: vec![],
    }
}

fn config(roles: &[RoleSeed]) -> OperationalConfig {
    OperationalConfig {
        templates: vec![patrol_template()],
        asset_roles: roles
            .iter()
            .map(|(name, role, cap)| (AssetId::new(*name).unwrap(), *role, *cap))
            .collect(),
        schedule_slots: vec![],
    }
}

fn configured(spec: &Spec, roles: &[RoleSeed]) -> Fx {
    let mut fx = build(spec);
    fx.world.configure_operations(config(roles)).unwrap();
    fx
}

fn request(org: OrganizationId, accounts: &[AccountId]) -> OperationAssessmentRequest {
    OperationAssessmentRequest {
        template: 1,
        organization: org,
        accounts: accounts.to_vec(),
    }
}

fn assess(world: &World, accounts: &[AccountId]) -> OperationAssessment {
    world
        .assess_operation(&request(GUARD, accounts))
        .expect("assessment succeeds")
}

fn limit(assessment: &OperationAssessment, which: Bottleneck) -> Option<u32> {
    assessment
        .limits
        .iter()
        .find(|(b, _)| *b == which)
        .map(|(_, n)| *n)
}

fn status(id: &str, subject: u64, change: LifeChange) -> StatusObservation {
    StatusObservation {
        input_id: id.into(),
        subject: PersonId(subject),
        observed_at: Tick::ZERO,
        change,
        source: "host/game".into(),
        proof: format!("confirmed:{id}"),
    }
}

#[test]
fn patrol_example_bottlenecks() {
    // Spec example: 2 guards, vehicle capacity 2, 10 fuel at 5 per op -> 2.
    let fx = configured(&Spec::patrol(), &[("veh-1", AssetRole::Vehicle, 2)]);
    let a = assess(&fx.world, &[fx.acct]);
    assert_eq!(a.potential, 2);
    assert_eq!(
        a.limits,
        vec![
            (Bottleneck::Resource(FUEL), 2),
            (Bottleneck::Personnel, 2),
            (Bottleneck::Vehicles, 2),
        ]
    );
    assert_eq!(
        a.binding,
        vec![
            Bottleneck::Resource(FUEL),
            Bottleneck::Personnel,
            Bottleneck::Vehicles
        ]
    );

    // Spec: 12 agents / 3 vehicles / 20 fuel would allow more, but a single
    // scarce input binds alone. 5 guards, 20 fuel (4 ops), two capacity-1
    // vehicles (2 total); a vehicle owned by someone else does not count.
    let spec = Spec {
        guards: vec![1, 3, 4, 5, 6],
        fuel: 20,
        assets: vec![("veh-1", GUARD), ("veh-2", GUARD), ("veh-3", OTHER)],
        ..Spec::patrol()
    };
    let fx = configured(
        &spec,
        &[
            ("veh-1", AssetRole::Vehicle, 1),
            ("veh-2", AssetRole::Vehicle, 1),
            ("veh-3", AssetRole::Vehicle, 5),
        ],
    );
    let a = assess(&fx.world, &[fx.acct]);
    assert_eq!(a.potential, 2);
    assert_eq!(
        a.limits,
        vec![
            (Bottleneck::Resource(FUEL), 4),
            (Bottleneck::Personnel, 5),
            (Bottleneck::Vehicles, 2),
        ]
    );
    assert_eq!(a.binding, vec![Bottleneck::Vehicles]);
}

#[test]
fn non_binding_input_increase_keeps_capacity() {
    let roles = [
        ("veh-1", AssetRole::Vehicle, 1),
        ("veh-2", AssetRole::Vehicle, 1),
    ];
    let base = Spec {
        guards: vec![1, 3, 4, 5, 6],
        fuel: 20,
        assets: vec![("veh-1", GUARD), ("veh-2", GUARD)],
        ..Spec::patrol()
    };
    let fx = configured(&base, &roles);
    let low = assess(&fx.world, &[fx.acct]);
    let rich = Spec {
        guards: vec![1, 3, 4, 5, 6, 7, 8],
        fuel: 40,
        ..base
    };
    let fx_rich = configured(&rich, &roles);
    let high = assess(&fx_rich.world, &[fx_rich.acct]);
    assert_eq!(low.potential, 2);
    assert_eq!(high.potential, 2);
    assert_eq!(low.binding, vec![Bottleneck::Vehicles]);
    assert_eq!(high.binding, low.binding);
    assert_eq!(limit(&high, Bottleneck::Resource(FUEL)), Some(8));
    assert_eq!(limit(&high, Bottleneck::Personnel), Some(7));
}

#[test]
fn rich_org_without_vehicles_or_drivers() {
    // Plenty of stock and personnel but no vehicle asset at all.
    let spec = Spec {
        guards: vec![1, 3, 4],
        fuel: 1000,
        assets: vec![],
        ..Spec::patrol()
    };
    let fx = configured(&spec, &[]);
    let a = assess(&fx.world, &[fx.acct]);
    assert_eq!(a.potential, 0);
    assert_eq!(limit(&a, Bottleneck::Resource(FUEL)), Some(200));
    assert_eq!(limit(&a, Bottleneck::Personnel), Some(3));
    assert_eq!(limit(&a, Bottleneck::Vehicles), Some(0));
    assert_eq!(a.binding, vec![Bottleneck::Vehicles]);

    // Vehicles and fuel but no eligible personnel (everyone dead).
    fn all_dead(people: &mut BTreeMap<PersonId, Individual>) {
        for person in people.values_mut() {
            if person.relations.membership == Some(GUARD) {
                person.die(Tick::ZERO).unwrap();
            }
        }
    }
    let spec = Spec {
        guards: vec![1, 3, 4],
        fuel: 1000,
        prepare: all_dead,
        ..Spec::patrol()
    };
    let fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 5)]);
    let a = assess(&fx.world, &[fx.acct]);
    assert_eq!(a.potential, 0);
    assert_eq!(limit(&a, Bottleneck::Personnel), Some(0));
    assert_eq!(limit(&a, Bottleneck::Vehicles), Some(5));
    assert_eq!(a.binding, vec![Bottleneck::Personnel]);

    // A required facility the organization does not own.
    let mut fx = build(&Spec::patrol());
    let mut cfg = config(&[("veh-1", AssetRole::Vehicle, 5)]);
    cfg.templates[0].facilities = 1;
    fx.world.configure_operations(cfg).unwrap();
    let a = assess(&fx.world, &[fx.acct]);
    assert_eq!(limit(&a, Bottleneck::Facilities), Some(0));
    assert_eq!(a.potential, 0);
    assert!(a.binding.contains(&Bottleneck::Facilities));
}

#[test]
fn assessment_never_spends() {
    let fx = configured(&Spec::patrol(), &[("veh-1", AssetRole::Vehicle, 2)]);
    fx.world
        .assess_operation(&request(GUARD, &[fx.acct]))
        .unwrap();
    let before_json = serde_json::to_string(&fx.world).unwrap();
    let before_ledger = fx.world.economy().ledger.len();
    let before_world = fx.world.clone();
    for _ in 0..25 {
        let a = assess(&fx.world, &[fx.acct]);
        assert_eq!(a.potential, 2);
        let _ = fx
            .world
            .assess_operation(&request(OTHER, &[fx.other_org_acct]));
        let _ = fx
            .world
            .assess_operation(&request(GUARD, &[fx.person_acct]));
    }
    assert_eq!(serde_json::to_string(&fx.world).unwrap(), before_json);
    assert_eq!(fx.world.economy().ledger.len(), before_ledger);
    assert_eq!(fx.world, before_world);
}

#[test]
fn personnel_eligibility() {
    fn prepare(people: &mut BTreeMap<PersonId, Individual>) {
        people
            .get_mut(&PersonId(3))
            .unwrap()
            .die(Tick::ZERO)
            .unwrap();
        people
            .get_mut(&PersonId(4))
            .unwrap()
            .detain(Tick::ZERO)
            .unwrap();
    }
    let spec = Spec {
        guards: vec![1, 3, 4, 5, 6, 7],
        fuel: 1000,
        busy: vec![5],
        prepare,
        ..Spec::patrol()
    };
    let mut fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 50)]);
    // 1, 6, 7 eligible; dead 3, detained 4, busy 5; person 2 belongs to another
    // organization and person 99 to none.
    let a = assess(&fx.world, &[fx.acct]);
    assert_eq!(limit(&a, Bottleneck::Personnel), Some(3));
    assert_eq!(a.potential, 3);

    // The same exclusions through the real status API.
    fx.world
        .apply_status(status("arrest-6", 6, LifeChange::Detained))
        .unwrap();
    assert_eq!(
        limit(&assess(&fx.world, &[fx.acct]), Bottleneck::Personnel),
        Some(2)
    );
    fx.world
        .apply_status(status("death-7", 7, LifeChange::Dead))
        .unwrap();
    assert_eq!(
        limit(&assess(&fx.world, &[fx.acct]), Bottleneck::Personnel),
        Some(1)
    );
    fx.world
        .apply_status(status("release-6", 6, LifeChange::Released))
        .unwrap();
    assert_eq!(
        limit(&assess(&fx.world, &[fx.acct]), Bottleneck::Personnel),
        Some(2)
    );
}

#[test]
fn authority_bottleneck() {
    // No competency/jurisdiction authority: fuel intact, still zero.
    let spec = Spec {
        grant: false,
        ..Spec::patrol()
    };
    let fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 2)]);
    let a = assess(&fx.world, &[fx.acct]);
    assert_eq!(a.potential, 0);
    assert_eq!(limit(&a, Bottleneck::Authority), Some(0));
    assert_eq!(limit(&a, Bottleneck::Resource(FUEL)), Some(2));
    assert_eq!(a.binding, vec![Bottleneck::Authority]);
    assert_eq!(
        fx.world.economy().account(fx.acct).unwrap().balances[&FUEL].available,
        q(10)
    );

    // Authority for another jurisdiction does not authorize this template.
    let mut fx = build(&Spec::patrol());
    let mut cfg = config(&[("veh-1", AssetRole::Vehicle, 2)]);
    cfg.templates[0].jurisdiction = "harbor".into();
    fx.world.configure_operations(cfg).unwrap();
    let a = assess(&fx.world, &[fx.acct]);
    assert_eq!(limit(&a, Bottleneck::Authority), Some(0));
    assert_eq!(a.potential, 0);

    // Held authority is omitted from limits and does not bound the count.
    let fx = configured(&Spec::patrol(), &[("veh-1", AssetRole::Vehicle, 2)]);
    assert_eq!(
        limit(&assess(&fx.world, &[fx.acct]), Bottleneck::Authority),
        None
    );

    // Dead commander: the office passes to an acting holder, authority of the
    // organization is unchanged, only the dead person leaves the workforce.
    let spec = Spec {
        guards: vec![1, 3, 4],
        hierarchical: true,
        ..Spec::patrol()
    };
    let mut fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 9)]);
    assert_eq!(
        limit(&assess(&fx.world, &[fx.acct]), Bottleneck::Personnel),
        Some(3)
    );
    fx.world
        .apply_status(status("commander-death", 1, LifeChange::Dead))
        .unwrap();
    let org = &fx.world.institutions().organizations[&GUARD];
    assert!(
        org.active_holder(OfficeId(1))
            .is_some_and(|p| p != PersonId(1))
    );
    let a = assess(&fx.world, &[fx.acct]);
    assert_eq!(limit(&a, Bottleneck::Authority), None);
    assert_eq!(limit(&a, Bottleneck::Personnel), Some(2));
    assert_eq!(a.potential, 2);
}

#[test]
fn available_not_total() {
    let spec = Spec {
        fuel: 20,
        reserved: 10,
        extra_fuel: 10,
        ..Spec::patrol()
    };
    let fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 9)]);
    let a = assess(&fx.world, &[fx.acct]);
    // 20 total but 10 reserved -> available 10 -> 2 operations.
    assert_eq!(limit(&a, Bottleneck::Resource(FUEL)), Some(2));
    // Available stock is summed across the selected accounts.
    let mut both = [fx.acct, fx.extra];
    both.sort();
    let a = assess(&fx.world, &both);
    assert_eq!(limit(&a, Bottleneck::Resource(FUEL)), Some(4));
    // An organization account that is not selected is not counted.
    let a = assess(&fx.world, &[fx.extra]);
    assert_eq!(limit(&a, Bottleneck::Resource(FUEL)), Some(2));
}

#[test]
fn account_and_reference_errors() {
    let fx = configured(&Spec::patrol(), &[("veh-1", AssetRole::Vehicle, 2)]);
    let w = &fx.world;
    let mut unknown_template = request(GUARD, &[fx.acct]);
    unknown_template.template = 404;
    assert!(w.assess_operation(&unknown_template).is_err());
    assert!(
        w.assess_operation(&request(OrganizationId(999), &[fx.acct]))
            .is_err()
    );
    assert!(
        w.assess_operation(&request(GUARD, &[AccountId(9999)]))
            .is_err()
    );
    // Owned by another organization or by a person.
    assert!(
        w.assess_operation(&request(GUARD, &[fx.other_org_acct]))
            .is_err()
    );
    assert!(
        w.assess_operation(&request(GUARD, &[fx.person_acct]))
            .is_err()
    );
    // A duplicated account must not double count stock.
    assert!(
        w.assess_operation(&request(GUARD, &[fx.acct, fx.acct]))
            .is_err()
    );
    // Unsorted account list is not canonical.
    let mut unsorted = [fx.acct, fx.extra];
    unsorted.sort();
    unsorted.reverse();
    assert!(w.assess_operation(&request(GUARD, &unsorted)).is_err());

    // Dissolved organization.
    let mut fx = configured(&Spec::patrol(), &[("veh-1", AssetRole::Vehicle, 2)]);
    let mut dissolve = LifecycleRequest::dissolve(GUARD, OTHER, PersonId(2), Tick::ZERO);
    dissolve.source_authorization.actor = PersonId(1);
    fx.world.dissolve_organization(dissolve).unwrap();
    assert!(fx.world.institutions().organizations[&GUARD].dissolved);
    assert!(
        fx.world
            .assess_operation(&request(GUARD, &[fx.acct]))
            .is_err()
    );
}

#[test]
fn configure_operations_validation_and_audit() {
    let good_roles = [("veh-1", AssetRole::Vehicle, 2)];
    let mut fx = build(&Spec::patrol());
    assert_eq!(*fx.world.operational_config(), OperationalConfig::default());

    type Mutation = (&'static str, fn(&mut OperationalConfig));
    let mutations: Vec<Mutation> = vec![
        ("duplicate template ids", |c| {
            c.templates.push(patrol_template());
        }),
        ("unsorted template ids", |c| {
            c.templates.insert(
                0,
                OperationTemplate {
                    id: 5,
                    ..patrol_template()
                },
            );
        }),
        ("zero per-op quantity", |c| {
            c.templates[0].per_operation = vec![(FUEL, q(0))];
        }),
        ("unsorted per-op resources", |c| {
            c.templates[0].per_operation = vec![(ResourceId(2), q(1)), (FUEL, q(1))];
        }),
        ("duplicate per-op resources", |c| {
            c.templates[0].per_operation = vec![(FUEL, q(1)), (FUEL, q(1))];
        }),
        ("zero duration", |c| c.templates[0].duration = 0),
        ("empty name", |c| c.templates[0].name = "   ".into()),
        ("no cost or requirement", |c| {
            c.templates[0].per_operation = vec![];
            c.templates[0].personnel = 0;
            c.templates[0].vehicles = 0;
            c.templates[0].facilities = 0;
        }),
        ("role for unknown asset", |c| {
            c.asset_roles = vec![(AssetId::new("ghost").unwrap(), AssetRole::Vehicle, 1)];
        }),
        ("zero capacity", |c| c.asset_roles[0].2 = 0),
        ("unsorted roles", |c| {
            c.asset_roles = vec![
                (AssetId::new("veh-2").unwrap(), AssetRole::Vehicle, 1),
                (AssetId::new("veh-1").unwrap(), AssetRole::Vehicle, 1),
            ];
        }),
        ("duplicate roles", |c| {
            c.asset_roles = vec![
                (AssetId::new("veh-1").unwrap(), AssetRole::Vehicle, 1),
                (AssetId::new("veh-1").unwrap(), AssetRole::Facility, 1),
            ];
        }),
    ];
    let spec = Spec {
        assets: vec![("veh-1", GUARD), ("veh-2", GUARD)],
        ..Spec::patrol()
    };
    fx.world = build(&spec).world;
    let before = fx.world.clone();
    for (name, mutate) in mutations {
        let mut cfg = config(&good_roles);
        mutate(&mut cfg);
        assert!(
            fx.world.configure_operations(cfg).is_err(),
            "must reject: {name}"
        );
        assert_eq!(fx.world, before, "atomic rejection: {name}");
    }

    // Valid configuration captures a new rules revision carrying the config.
    let history_len = fx.world.rules_history().len();
    let revision = fx.world.rules_history().last().unwrap().revision;
    let first = config(&good_roles);
    fx.world.configure_operations(first.clone()).unwrap();
    assert_eq!(*fx.world.operational_config(), first);
    assert_eq!(fx.world.rules_history().len(), history_len + 1);
    let snapshot = fx.world.rules_history().last().unwrap();
    assert_eq!(snapshot.revision, revision + 1);
    assert_eq!(snapshot.operations, first);
    assert_eq!(
        fx.world.rules_history()[history_len - 1].operations,
        OperationalConfig::default()
    );

    // Reconfiguration is audited as another revision; history is preserved.
    let mut second = config(&[
        ("veh-1", AssetRole::Vehicle, 3),
        ("veh-2", AssetRole::Facility, 1),
    ]);
    second.schedule_slots = vec![(GUARD, 2)];
    fx.world.configure_operations(second.clone()).unwrap();
    assert_eq!(fx.world.rules_history().len(), history_len + 2);
    assert_eq!(fx.world.rules_history()[history_len].operations, first);
    assert_eq!(fx.world.rules_history()[history_len + 1].operations, second);
    assert_eq!(*fx.world.operational_config(), second);
    fx.world.validate().unwrap();
    let json = serde_json::to_string(&fx.world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&json).unwrap(), fx.world);
}

#[test]
fn schedule_slots_bound_operations() {
    let mut fx = build(&Spec::patrol());
    let mut cfg = config(&[("veh-1", AssetRole::Vehicle, 9)]);
    cfg.schedule_slots = vec![(GUARD, 1)];
    fx.world.configure_operations(cfg).unwrap();
    let a = assess(&fx.world, &[fx.acct]);
    assert_eq!(limit(&a, Bottleneck::Schedule), Some(1));
    assert_eq!(a.potential, 1);
    assert_eq!(a.binding, vec![Bottleneck::Schedule]);
}

#[test]
fn asset_role_follows_ownership() {
    let spec = Spec {
        guards: vec![1, 3],
        fuel: 10,
        ..Spec::patrol()
    };
    let mut fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 2)]);
    let before_guard = assess(&fx.world, &[fx.acct]);
    assert_eq!(limit(&before_guard, Bottleneck::Vehicles), Some(2));
    let before_other = fx
        .world
        .assess_operation(&request(OTHER, &[fx.other_org_acct]))
        .unwrap();
    assert_eq!(limit(&before_other, Bottleneck::Vehicles), Some(0));

    let mut merge = LifecycleRequest::merge(GUARD, OTHER, PersonId(2), Tick::ZERO);
    merge.source_authorization.actor = PersonId(1);
    fx.world.merge_organizations(merge).unwrap();

    // The role (configuration) is unchanged; the owner (state) moved.
    let after = fx
        .world
        .assess_operation(&request(OTHER, &[fx.acct, fx.other_org_acct]))
        .unwrap();
    assert_eq!(limit(&after, Bottleneck::Vehicles), Some(2));
    assert!(
        fx.world
            .assess_operation(&request(GUARD, &[fx.acct]))
            .is_err()
    );
}

#[test]
fn ingress_and_legacy() {
    let fx = configured(&Spec::patrol(), &[("veh-1", AssetRole::Vehicle, 2)]);
    let value = serde_json::to_value(&fx.world).unwrap();
    let decoded: World = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(decoded, fx.world);
    assert_eq!(decoded.operational_config(), fx.world.operational_config());

    let last = fx.world.rules_history().len() - 1;

    // Role for an asset that does not exist, forged consistently in both the
    // current state and the latest snapshot.
    let mut forged = value.clone();
    let roles = serde_json::json!([["ghost", "vehicle", 1]]);
    forged["operations"]["asset_roles"] = roles.clone();
    forged["rules_history"][last]["operations"]["asset_roles"] = roles;
    assert!(serde_json::from_value::<World>(forged).is_err());

    // Current state diverges from the rules snapshot.
    let mut forged = value.clone();
    forged["operations"]["asset_roles"] = serde_json::json!([["veh-1", "vehicle", 7]]);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged = value.clone();
    forged["rules_history"][last]["operations"] = serde_json::json!({
        "templates": [], "asset_roles": [], "schedule_slots": []
    });
    assert!(serde_json::from_value::<World>(forged).is_err());

    // Invalid template forged consistently in state and snapshot.
    let mut forged = value.clone();
    forged["operations"]["templates"][0]["duration"] = serde_json::json!(0);
    forged["rules_history"][last]["operations"]["templates"][0]["duration"] = serde_json::json!(0);
    assert!(serde_json::from_value::<World>(forged).is_err());

    // Zero capacity forged consistently.
    let mut forged = value.clone();
    forged["operations"]["asset_roles"][0][2] = serde_json::json!(0);
    forged["rules_history"][last]["operations"]["asset_roles"][0][2] = serde_json::json!(0);
    assert!(serde_json::from_value::<World>(forged).is_err());

    // Legacy world: no operations fields anywhere loads with an empty config.
    let legacy_source = build(&Spec::patrol()).world;
    let mut legacy = serde_json::to_value(&legacy_source).unwrap();
    legacy.as_object_mut().unwrap().remove("operations");
    for snapshot in legacy["rules_history"].as_array_mut().unwrap() {
        snapshot.as_object_mut().unwrap().remove("operations");
    }
    let loaded: World = serde_json::from_value(legacy).unwrap();
    assert_eq!(*loaded.operational_config(), OperationalConfig::default());
    assert_eq!(loaded, legacy_source);
}
