//! G08-O1d: environment capability input for operations.
//! Spec: FDE-12. Unknown, Unsupported, TemporarilyUnavailable, Stale and
//! Known(0) are distinct states. Core consumes canonical observations only and
//! stays valid with no environment.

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
        ActionBinding, ActorBinding, AssetRole, Bottleneck, CapabilityObservation, CapabilityState,
        CapabilityStatus, OperationAssessment, OperationAssessmentRequest, OperationRequest,
        OperationTemplate, OperationalConfig, World, WorldError,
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
    Fx { world, acct }
}

const RADIO: &str = "radio";
const OBSERVATIONS: &str = "capability_observations";
const RECEIPTS: &str = "operation_receipts";

fn template(duration: u32, caps: &[&str]) -> OperationTemplate {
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
        required_capabilities: caps.iter().map(|c| (*c).to_string()).collect(),
    }
}

fn config(roles: &[RoleSeed], duration: u32, caps: &[&str]) -> OperationalConfig {
    OperationalConfig {
        templates: vec![template(duration, caps)],
        asset_roles: roles
            .iter()
            .map(|(name, role, cap)| (AssetId::new(*name).unwrap(), *role, *cap))
            .collect(),
        schedule_slots: vec![],
    }
}

/// Three guards, 20 fuel (4 ops), vehicle capacity 10: without a capability
/// requirement the potential is bounded by personnel at 3.
fn spec() -> Spec {
    Spec {
        guards: vec![1, 3, 4],
        fuel: 20,
        assets: vec![("veh-1", GUARD), ("veh-2", GUARD)],
        ..Spec::patrol()
    }
}

const ROLES: [RoleSeed; 2] = [
    ("veh-1", AssetRole::Vehicle, 10),
    ("veh-2", AssetRole::Vehicle, 10),
];

fn configured(caps: &[&str]) -> Fx {
    let mut fx = build(&spec());
    fx.world
        .configure_operations(config(&ROLES, 3, caps))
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

fn obs(
    input_id: &str,
    organization: OrganizationId,
    capability: &str,
    status: CapabilityStatus,
    at: u64,
    expires: u64,
) -> CapabilityObservation {
    CapabilityObservation {
        input_id: input_id.into(),
        organization,
        capability: capability.into(),
        status,
        schema_version: 1,
        observed_at: Tick::new(at),
        expires_at: Tick::new(expires),
        source: "native-host".into(),
        proof: format!("proof:{input_id}"),
    }
}

fn radio(input_id: &str, status: CapabilityStatus, at: u64, expires: u64) -> CapabilityObservation {
    obs(input_id, GUARD, RADIO, status, at, expires)
}

fn assess(world: &World, accounts: &[AccountId]) -> OperationAssessment {
    world
        .assess_operation(&OperationAssessmentRequest {
            template: 1,
            organization: GUARD,
            accounts: accounts.to_vec(),
        })
        .unwrap()
}

fn radio_state(world: &World, accounts: &[AccountId]) -> CapabilityState {
    let a = assess(world, accounts);
    assert_eq!(a.capabilities.len(), 1);
    assert_eq!(a.capabilities[0].0, RADIO);
    a.capabilities[0].1.clone()
}

fn radio_limit(world: &World, accounts: &[AccountId]) -> Option<u32> {
    assess(world, accounts)
        .limits
        .iter()
        .find(|(b, _)| *b == Bottleneck::Capability(RADIO.into()))
        .map(|(_, n)| *n)
}

fn assert_rejected(world: &World, request: OperationRequest, why: &str) {
    let mut candidate = world.clone();
    let before = json(&candidate);
    assert!(candidate.execute_operation(request).is_err(), "{why}");
    assert_eq!(json(&candidate), before, "byte-equal: {why}");
    assert_eq!(&candidate, world, "equal: {why}");
}

#[test]
fn five_states_are_distinct() {
    type Case = (
        &'static str,
        Option<CapabilityStatus>,
        u64,
        CapabilityState,
        u32,
    );
    let cases: Vec<Case> = vec![
        ("missing", None, 0, CapabilityState::Missing, 0),
        (
            "unknown",
            Some(CapabilityStatus::Unknown),
            0,
            CapabilityState::Unknown,
            0,
        ),
        (
            "unsupported",
            Some(CapabilityStatus::Unsupported),
            0,
            CapabilityState::Unsupported,
            0,
        ),
        (
            "temporarily unavailable",
            Some(CapabilityStatus::TemporarilyUnavailable),
            0,
            CapabilityState::TemporarilyUnavailable,
            0,
        ),
        (
            "explicit stale",
            Some(CapabilityStatus::Stale),
            0,
            CapabilityState::Stale,
            0,
        ),
        (
            "expired known",
            Some(CapabilityStatus::Known { capacity: 5 }),
            2,
            CapabilityState::Stale,
            0,
        ),
        (
            "known zero",
            Some(CapabilityStatus::Known { capacity: 0 }),
            0,
            CapabilityState::Known { capacity: 0 },
            0,
        ),
        (
            "known one",
            Some(CapabilityStatus::Known { capacity: 1 }),
            0,
            CapabilityState::Known { capacity: 1 },
            1,
        ),
    ];
    let mut distinct: Vec<CapabilityState> = vec![];
    for (name, status, tick, state, expected) in cases {
        let mut fx = configured(&[RADIO]);
        if let Some(status) = status {
            // The expired case expires at tick 1 and is assessed at tick 2.
            let expires = if tick == 2 { 1 } else { 10 };
            fx.world
                .apply_capability_observation(radio("o", status, 0, expires))
                .unwrap();
        }
        fx.world.set_tick(Tick::new(tick)).unwrap();
        let before = json(&fx.world);
        let a = assess(&fx.world, &[fx.acct]);
        assert_eq!(json(&fx.world), before, "assessment is read-only: {name}");
        assert_eq!(
            a.capabilities,
            vec![(RADIO.to_string(), state.clone())],
            "{name}"
        );
        assert_eq!(radio_limit(&fx.world, &[fx.acct]), Some(expected), "{name}");
        assert_eq!(a.potential, expected, "potential {name}");
        if expected == 0 {
            assert!(
                a.binding.contains(&Bottleneck::Capability(RADIO.into())),
                "capability binds: {name}"
            );
        }
        if !distinct.contains(&state) {
            distinct.push(state);
        }
    }
    assert_eq!(distinct.len(), 7, "seven distinguishable states");

    // Potential is the minimum with the other bottlenecks (personnel = 3).
    for (capacity, potential, binding) in [(5u32, 3u32, false), (3, 3, true), (2, 2, true)] {
        let mut fx = configured(&[RADIO]);
        fx.world
            .apply_capability_observation(radio("o", CapabilityStatus::Known { capacity }, 0, 10))
            .unwrap();
        let a = assess(&fx.world, &[fx.acct]);
        assert_eq!(a.potential, potential);
        assert_eq!(
            a.binding.contains(&Bottleneck::Capability(RADIO.into())),
            binding
        );
        assert!(a.binding.contains(&Bottleneck::Personnel) || potential < 3);
    }
}

#[test]
fn no_environment_required_without_requirements() {
    let plain = configured(&[]);
    let baseline = assess(&plain.world, &[plain.acct]);
    assert_eq!(baseline.potential, 3);
    assert!(baseline.capabilities.is_empty());
    assert!(
        baseline
            .limits
            .iter()
            .all(|(b, _)| !matches!(b, Bottleneck::Capability(_)))
    );

    // Observations for other capabilities, in any state, are ignored.
    let mut observed = configured(&[]);
    for (i, status) in [
        CapabilityStatus::Unsupported,
        CapabilityStatus::Known { capacity: 0 },
        CapabilityStatus::Unknown,
    ]
    .into_iter()
    .enumerate()
    {
        observed
            .world
            .apply_capability_observation(radio(&format!("o{i}"), status, 0, 10))
            .unwrap();
    }
    assert_eq!(assess(&observed.world, &[observed.acct]), baseline);

    // Execution needs no environment and records no capability input.
    let mut fx = configured(&[]);
    let receipt = fx
        .world
        .execute_operation(req(1, 3, &[fx.acct], &[1, 3, 4], &["veh-1"], 0))
        .unwrap();
    assert!(receipt.capability_inputs.is_empty());

    // A requirement on a capability that another one satisfies does not apply.
    let mut required = configured(&[RADIO]);
    required
        .world
        .apply_capability_observation(obs(
            "gps",
            GUARD,
            "gps",
            CapabilityStatus::Known { capacity: 9 },
            0,
            10,
        ))
        .unwrap();
    assert_eq!(
        radio_state(&required.world, &[required.acct]),
        CapabilityState::Missing
    );
    assert_eq!(assess(&required.world, &[required.acct]).potential, 0);
}

#[test]
fn latest_observation_wins_and_expiry() {
    let mut fx = configured(&[RADIO]);
    let a = [fx.acct];
    assert_eq!(fx.world.capability_observations().len(), 0);
    fx.world
        .apply_capability_observation(radio("k3", CapabilityStatus::Known { capacity: 3 }, 0, 10))
        .unwrap();
    assert_eq!(
        radio_state(&fx.world, &a),
        CapabilityState::Known { capacity: 3 }
    );
    assert_eq!(assess(&fx.world, &a).potential, 3);

    fx.world.set_tick(Tick::new(1)).unwrap();
    fx.world
        .apply_capability_observation(radio(
            "down",
            CapabilityStatus::TemporarilyUnavailable,
            1,
            10,
        ))
        .unwrap();
    assert_eq!(
        radio_state(&fx.world, &a),
        CapabilityState::TemporarilyUnavailable
    );
    assert_eq!(assess(&fx.world, &a).potential, 0);

    fx.world.set_tick(Tick::new(2)).unwrap();
    fx.world
        .apply_capability_observation(radio("k1", CapabilityStatus::Known { capacity: 1 }, 2, 3))
        .unwrap();
    // An observation about another organization does not apply to the guard.
    fx.world
        .apply_capability_observation(obs(
            "other",
            OTHER,
            RADIO,
            CapabilityStatus::Known { capacity: 9 },
            2,
            10,
        ))
        .unwrap();
    assert_eq!(
        radio_state(&fx.world, &a),
        CapabilityState::Known { capacity: 1 }
    );
    assert_eq!(assess(&fx.world, &a).potential, 1);
    assert_eq!(fx.world.capability_observations().len(), 4);

    // Still valid at its expiry tick, stale strictly after it.
    fx.world.set_tick(Tick::new(3)).unwrap();
    assert_eq!(
        radio_state(&fx.world, &a),
        CapabilityState::Known { capacity: 1 }
    );
    fx.world.set_tick(Tick::new(4)).unwrap();
    assert_eq!(radio_state(&fx.world, &a), CapabilityState::Stale);
    assert_eq!(radio_limit(&fx.world, &a), Some(0));
    assert_eq!(assess(&fx.world, &a).potential, 0);
    // Older Known{3} is never resurrected by expiry of the newer one.
    fx.world.validate().unwrap();
}

#[test]
fn observation_input_rules() {
    let mut fx = configured(&[RADIO]);
    fx.world.set_tick(Tick::new(1)).unwrap();
    let valid = radio("a", CapabilityStatus::Known { capacity: 2 }, 1, 5);
    let stock = |w: &World| {
        (
            serde_json::to_string(w.economy()).unwrap(),
            serde_json::to_string(w.people()).unwrap(),
            serde_json::to_string(w.institutions()).unwrap(),
            serde_json::to_string(w.justice()).unwrap(),
        )
    };
    let untouched = stock(&fx.world);
    assert!(
        fx.world
            .apply_capability_observation(valid.clone())
            .unwrap()
    );
    assert_eq!(
        stock(&fx.world),
        untouched,
        "environment never changes state"
    );
    assert_eq!(
        fx.world.capability_observations(),
        std::slice::from_ref(&valid)
    );
    // Zero capability never revokes jurisdiction either.
    fx.world.set_tick(Tick::new(2)).unwrap();
    assert!(
        fx.world
            .apply_capability_observation(radio("z", CapabilityStatus::Known { capacity: 0 }, 2, 5))
            .unwrap()
    );
    assert_eq!(stock(&fx.world), untouched);
    assert!(
        !assess(&fx.world, &[fx.acct])
            .limits
            .contains(&(Bottleneck::Authority, 0))
    );

    // Idempotent replay.
    let snapshot = fx.world.clone();
    let before = json(&fx.world);
    assert!(
        !fx.world
            .apply_capability_observation(valid.clone())
            .unwrap()
    );
    assert_eq!(json(&fx.world), before);
    assert_eq!(fx.world, snapshot);

    // Conflicting reuse of an id.
    let mut conflict = valid.clone();
    conflict.status = CapabilityStatus::Unsupported;
    assert!(matches!(
        fx.world.apply_capability_observation(conflict),
        Err(WorldError::ConflictingInput)
    ));
    assert_eq!(json(&fx.world), before);

    type Mutate = fn(&mut CapabilityObservation);
    let invalid: Vec<(&str, Mutate)> = vec![
        ("schema version", |o| o.schema_version = 2),
        ("schema version zero", |o| o.schema_version = 0),
        ("empty id", |o| o.input_id = String::new()),
        ("empty capability", |o| o.capability = String::new()),
        ("untrimmed capability", |o| o.capability = " radio".into()),
        ("empty source", |o| o.source = String::new()),
        ("empty proof", |o| o.proof = String::new()),
        ("observed in the past", |o| o.observed_at = Tick::new(1)),
        ("observed in the future", |o| o.observed_at = Tick::new(3)),
        ("expires before observed", |o| o.expires_at = Tick::new(1)),
        ("unknown organization", |o| {
            o.organization = OrganizationId(777)
        }),
    ];
    for (name, mutate) in invalid {
        let mut candidate = fx.world.clone();
        let before = json(&candidate);
        let mut o = radio("fresh", CapabilityStatus::Known { capacity: 1 }, 2, 5);
        mutate(&mut o);
        assert!(
            candidate.apply_capability_observation(o).is_err(),
            "must reject: {name}"
        );
        assert_eq!(json(&candidate), before, "byte-equal: {name}");
        assert_eq!(candidate, fx.world, "equal: {name}");
    }
}

#[test]
fn execution_requires_known_capacity() {
    let mut fx = configured(&[RADIO]);
    let a = [fx.acct];
    // No observation at all: nothing executes.
    assert_rejected(&fx.world, req(1, 1, &a, &[1], &["veh-1"], 0), "missing");
    fx.world
        .apply_capability_observation(radio(
            "cap-1",
            CapabilityStatus::Known { capacity: 1 },
            0,
            10,
        ))
        .unwrap();
    assert_rejected(
        &fx.world,
        req(1, 2, &a, &[1, 3], &["veh-1"], 0),
        "count above known capacity",
    );
    let receipt = fx
        .world
        .execute_operation(req(1, 1, &a, &[1], &["veh-1"], 0))
        .unwrap();
    assert_eq!(
        receipt.capability_inputs,
        vec![(RADIO.to_string(), "cap-1".to_string())]
    );
    fx.world.validate().unwrap();

    // The user-selected contract shares capacity across concurrent operations.
    assert_eq!(
        radio_state(&fx.world, &a),
        CapabilityState::Known { capacity: 1 }
    );
    assert_eq!(radio_limit(&fx.world, &a), Some(0));

    for (i, status) in [
        CapabilityStatus::Unsupported,
        CapabilityStatus::Unknown,
        CapabilityStatus::TemporarilyUnavailable,
        CapabilityStatus::Stale,
        CapabilityStatus::Known { capacity: 0 },
    ]
    .into_iter()
    .enumerate()
    {
        let mut other = configured(&[RADIO]);
        other
            .world
            .apply_capability_observation(radio(&format!("s{i}"), status, 0, 10))
            .unwrap();
        assert_rejected(
            &other.world,
            req(1, 1, &[other.acct], &[1], &["veh-1"], 0),
            "non-usable capability",
        );
    }
}

#[test]
fn template_validation() {
    let mut fx = build(&spec());
    let before = json(&fx.world);
    let bad: Vec<(&str, Vec<&str>)> = vec![
        ("unsorted", vec!["radio", "gps"]),
        ("duplicate", vec!["radio", "radio"]),
        ("empty", vec![""]),
        ("untrimmed", vec![" radio"]),
        ("untrimmed trailing", vec!["radio "]),
    ];
    for (name, caps) in bad {
        assert!(
            fx.world
                .configure_operations(config(&ROLES, 3, &caps))
                .is_err(),
            "must reject: {name}"
        );
        assert_eq!(json(&fx.world), before, "atomic: {name}");
    }
    fx.world
        .configure_operations(config(&ROLES, 3, &["gps", "radio"]))
        .unwrap();
    assert_eq!(
        fx.world.operational_config().templates[0].required_capabilities,
        vec!["gps".to_string(), "radio".to_string()]
    );
    // Both requirements are reported in template order and bound the count.
    let a = assess(&fx.world, &[fx.acct]);
    let names: Vec<&str> = a.capabilities.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, vec!["gps", "radio"]);
    assert!(
        a.capabilities
            .iter()
            .all(|(_, s)| *s == CapabilityState::Missing)
    );
    assert_eq!(a.potential, 0);
}

fn ingress_world() -> World {
    let mut fx = configured(&[RADIO]);
    let a = fx.acct;
    fx.world
        .apply_capability_observation(radio(
            "cap-a",
            CapabilityStatus::Known { capacity: 3 },
            0,
            5,
        ))
        .unwrap();
    fx.world
        .execute_operation(req(1, 1, &[a], &[1], &["veh-1"], 0))
        .unwrap();
    fx.world.set_tick(Tick::new(1)).unwrap();
    fx.world
        .apply_capability_observation(radio(
            "cap-b",
            CapabilityStatus::Known { capacity: 3 },
            1,
            9,
        ))
        .unwrap();
    fx.world
        .execute_operation(req(2, 1, &[a], &[3], &["veh-2"], 1))
        .unwrap();
    fx.world
}

fn set_json(value: &mut serde_json::Value, path: &[&str], new: serde_json::Value) {
    let mut cursor = value;
    for key in path {
        cursor = match key.parse::<usize>() {
            Ok(i) => &mut cursor[i],
            Err(_) => &mut cursor[*key],
        };
    }
    *cursor = new;
}

fn strip_legacy(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            map.remove(OBSERVATIONS);
            map.remove("capability_inputs");
            if map.contains_key("per_operation") {
                map.remove("required_capabilities");
            }
            for v in map.values_mut() {
                strip_legacy(v);
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(strip_legacy),
        _ => {}
    }
}

#[test]
fn ingress() {
    let world = ingress_world();
    world.validate().unwrap();
    assert_eq!(world.capability_observations().len(), 2);
    assert_eq!(
        world.operation_receipts()[1].capability_inputs,
        vec![(RADIO.to_string(), "cap-b".to_string())]
    );
    let value = serde_json::to_value(&world).unwrap();
    assert!(
        value.get(OBSERVATIONS).is_some_and(|v| v.is_array()),
        "World serializes observations under `{OBSERVATIONS}`"
    );
    let text = json(&world);
    let decoded: World = serde_json::from_str(&text).unwrap();
    assert_eq!(decoded, world);
    assert_eq!(json(&decoded), text);
    assert_eq!(
        decoded.capability_observations(),
        world.capability_observations()
    );

    let load = |forged: serde_json::Value| serde_json::from_value::<World>(forged);
    assert!(load(value.clone()).is_ok(), "control loads");
    let reject = |name: &str, mutate: &dyn Fn(&mut serde_json::Value)| {
        let mut forged = value.clone();
        mutate(&mut forged);
        assert!(load(forged).is_err(), "must reject forged ingress: {name}");
    };
    let input = |receipt: usize, id: &'static str| {
        move |v: &mut serde_json::Value| {
            set_json(
                v,
                &[RECEIPTS, &receipt.to_string(), "capability_inputs"],
                serde_json::json!([[RADIO, id]]),
            );
        }
    };

    reject("input names a missing observation", &input(1, "nope"));
    reject("input names a superseded observation", &input(1, "cap-a"));
    reject(
        "input names an observation applied later",
        &input(0, "cap-b"),
    );
    reject("input names another organization", &|v| {
        let mut other = v[OBSERVATIONS][1].clone();
        other["input_id"] = serde_json::json!("cap-o");
        other["organization"] = serde_json::json!(OTHER.0);
        v[OBSERVATIONS].as_array_mut().unwrap().push(other);
        input(1, "cap-o")(v);
    });
    reject("input names another capability", &|v| {
        let mut other = v[OBSERVATIONS][1].clone();
        other["input_id"] = serde_json::json!("cap-g");
        other["capability"] = serde_json::json!("gps");
        v[OBSERVATIONS].as_array_mut().unwrap().push(other);
        input(1, "cap-g")(v);
    });
    reject("observation is not Known", &|v| {
        set_json(
            v,
            &[OBSERVATIONS, "1", "status"],
            serde_json::json!("unsupported"),
        );
    });
    reject("known capacity too small", &|v| {
        set_json(
            v,
            &[OBSERVATIONS, "1", "status"],
            serde_json::json!({"known": {"capacity": 0}}),
        );
    });
    reject("observation expired at the receipt tick", &|v| {
        v[OBSERVATIONS].as_array_mut().unwrap().remove(1);
        set_json(v, &[OBSERVATIONS, "0", "expires_at"], serde_json::json!(0));
        input(1, "cap-a")(v);
    });
    reject("capability input removed", &|v| {
        set_json(
            v,
            &[RECEIPTS, "0", "capability_inputs"],
            serde_json::json!([]),
        );
    });
    reject("duplicate observation input_id", &|v| {
        set_json(
            v,
            &[OBSERVATIONS, "1", "input_id"],
            serde_json::json!("cap-a"),
        );
        input(1, "cap-a")(v);
    });
    reject("observation with unknown organization", &|v| {
        set_json(
            v,
            &[OBSERVATIONS, "0", "organization"],
            serde_json::json!(999),
        );
    });
    reject("observation with bad schema version", &|v| {
        set_json(
            v,
            &[OBSERVATIONS, "0", "schema_version"],
            serde_json::json!(2),
        );
    });
    reject("observation from the future", &|v| {
        set_json(
            v,
            &[OBSERVATIONS, "1", "observed_at"],
            serde_json::json!(50),
        );
    });
    reject("observations out of application order", &|v| {
        v[OBSERVATIONS].as_array_mut().unwrap().reverse();
    });

    // Legacy world: no observations, requirements or capability inputs.
    let mut fx = build(&spec());
    fx.world
        .configure_operations(config(&ROLES, 3, &[]))
        .unwrap();
    fx.world
        .execute_operation(req(1, 1, &[fx.acct], &[1], &["veh-1"], 0))
        .unwrap();
    let mut legacy = serde_json::to_value(&fx.world).unwrap();
    strip_legacy(&mut legacy);
    let loaded: World = serde_json::from_value(legacy).unwrap();
    assert!(loaded.capability_observations().is_empty());
    assert!(loaded.operation_receipts()[0].capability_inputs.is_empty());
    assert_eq!(loaded, fx.world);
}
#[test]
fn shared_capability_capacity_bounds_concurrent_operations() {
    let mut fx = configured(&[RADIO]);
    fx.world
        .apply_capability_observation(radio(
            "shared",
            CapabilityStatus::Known { capacity: 2 },
            0,
            10,
        ))
        .unwrap();
    let accounts = [fx.acct];
    assert_eq!(assess(&fx.world, &accounts).potential, 2);
    fx.world
        .execute_operation(req(1, 2, &accounts, &[1, 3], &["veh-1"], 0))
        .unwrap();
    assert_eq!(
        radio_state(&fx.world, &accounts),
        CapabilityState::Known { capacity: 2 }
    );
    assert_eq!(
        radio_limit(&fx.world, &accounts),
        Some(0),
        "shared capacity must subtract active operations"
    );
    assert_rejected(
        &fx.world,
        req(2, 1, &accounts, &[4], &["veh-2"], 0),
        "capability exhausted despite disjoint personnel and assets",
    );
    fx.world.set_tick(Tick::new(3)).unwrap();
    assert_eq!(radio_limit(&fx.world, &accounts), Some(2));
    fx.world
        .execute_operation(req(2, 2, &accounts, &[1, 3], &["veh-1"], 3))
        .unwrap();
    fx.world.validate().unwrap();
}
#[test]
fn shared_capacity_ingress_rejects_historical_overlapping_use() {
    let world = ingress_world();
    let original = serde_json::to_value(&world).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(original.clone()).unwrap(),
        world
    );
    let mut forged = original.clone();
    set_json(
        &mut forged,
        &[OBSERVATIONS, "1", "status"],
        serde_json::json!({"known": {"capacity": 1}}),
    );
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut exact = original;
    set_json(
        &mut exact,
        &[OBSERVATIONS, "1", "status"],
        serde_json::json!({"known": {"capacity": 2}}),
    );
    assert!(serde_json::from_value::<World>(exact).is_ok());
}
