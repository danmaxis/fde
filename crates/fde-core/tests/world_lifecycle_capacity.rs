use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        AuthorizationRequest, Eligibility, GovernancePolicy, Institutions, LifecycleMode, Office,
        Organization,
    },
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{LifecyclePolicy, LifecycleRequest, OrganizationSplitRequest, World, WorldError},
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const SRC: OrganizationId = OrganizationId(10);
const THIRD: OrganizationId = OrganizationId(30);
const TARGET: OrganizationId = OrganizationId(40);
const TARGET2: OrganizationId = OrganizationId(41);
const LEADER: PersonId = PersonId(1);
const SEL: PersonId = PersonId(2);
const RET: PersonId = PersonId(3);
const RET2: PersonId = PersonId(4);
const THIRD_MEMBER: PersonId = PersonId(5);
const EXTRA: PersonId = PersonId(6);
const SEL_OFFICE: OfficeId = OfficeId(1);
const RET_OFFICE: OfficeId = OfficeId(2);
const GOV_OFFICE: OfficeId = OfficeId(3);
const CREDITS: ResourceId = ResourceId(1);
const GOODS: ResourceId = ResourceId(2);

fn t() -> Tick {
    Tick::new(5)
}

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

struct Fx {
    world: World,
    a_sel: AccountId,
}

fn eligibility(person: PersonId) -> Eligibility {
    Eligibility {
        person,
        alive: true,
        in_custody: false,
        skills: vec![],
        support: 0,
        member_of: vec![SRC],
    }
}

fn fixture_governed(mode: LifecycleMode, hierarchical: bool, cap: u64, third_cap: u64) -> Fx {
    let governance = if hierarchical {
        GovernancePolicy::Hierarchical { office: GOV_OFFICE }
    } else {
        GovernancePolicy::Decentralized { local_limit: 10 }
    };
    let mut src = Organization::new(SRC, "Source", governance).unwrap();
    src.set_lifecycle_mode(mode);
    for person in [LEADER, SEL, RET, RET2, EXTRA] {
        src.add_member(person, Tick::ZERO).unwrap();
    }
    src.capacities.push(("operating".into(), cap));
    src.define_office(Office::new(SEL_OFFICE, "Selected office", 1, vec![]))
        .unwrap();
    src.define_office(Office::new(RET_OFFICE, "Retained office", 1, vec![]))
        .unwrap();
    src.assign(SEL_OFFICE, &eligibility(SEL), Tick::ZERO, false)
        .unwrap();
    src.assign(RET_OFFICE, &eligibility(RET2), Tick::ZERO, false)
        .unwrap();
    if hierarchical {
        src.define_office(Office::new(GOV_OFFICE, "Governing office", 1, vec![]))
            .unwrap();
        src.assign(GOV_OFFICE, &eligibility(RET), Tick::ZERO, false)
            .unwrap();
    }
    src.confirm_native_projection(true).unwrap();

    let mut third = Organization::new(
        THIRD,
        "Third",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    third.set_lifecycle_mode(LifecycleMode::Dynamic);
    third.add_member(THIRD_MEMBER, Tick::ZERO).unwrap();
    if third_cap > 0 {
        third.capacities.push(("operating".into(), third_cap));
    }

    let mut people = BTreeMap::new();
    for (id, name, membership) in [
        (LEADER, "Leader", SRC),
        (SEL, "Selected", SRC),
        (RET, "Retained chief", SRC),
        (RET2, "Retained officer", SRC),
        (EXTRA, "Extra", SRC),
        (THIRD_MEMBER, "Third member", THIRD),
    ] {
        let mut person = Individual::new(id, name);
        person.relations.membership = Some(membership);
        person.last_event_tick = Some(Tick::ZERO);
        people.insert(id, person);
    }

    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (GOODS, "goods")] {
        let mut definition = ResourceDefinition::stock(id, name, "currency", "unit");
        definition.transferable = true;
        catalogue.insert(definition).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let a_sel = economy
        .create_account(AccountOwner::Organization(SRC), None)
        .unwrap();
    let a_ret = economy
        .create_account(AccountOwner::Organization(SRC), None)
        .unwrap();
    let a_person = economy
        .create_account(AccountOwner::Person(LEADER), None)
        .unwrap();
    let a_third = economy
        .create_account(AccountOwner::Organization(THIRD), None)
        .unwrap();
    for (account, resource, amount) in [
        (a_sel, CREDITS, 25),
        (a_sel, GOODS, 4),
        (a_ret, CREDITS, 11),
        (a_person, CREDITS, 7),
        (a_third, CREDITS, 13),
    ] {
        economy
            .initialize(account, resource, q(amount), "fixture funds")
            .unwrap();
    }

    let mut world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([src, third]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world.set_tick(t()).unwrap();
    Fx { world, a_sel }
}

fn cap_world(cap: u64, third_cap: u64, min: u64) -> Fx {
    let mut fx = fixture_governed(LifecycleMode::Dynamic, false, cap, third_cap);
    fx.world
        .configure_lifecycle(LifecyclePolicy {
            minimum_operating_capacity: min,
            ..LifecyclePolicy::default()
        })
        .unwrap();
    fx
}

/// Sum of "operating" entries; an absent entry counts as 0.
fn op_cap(world: &World, org: OrganizationId) -> u64 {
    world.institutions().organizations[&org]
        .capacities
        .iter()
        .filter(|(key, _)| key == "operating")
        .map(|(_, value)| *value)
        .sum()
}

fn total_cap(world: &World) -> u64 {
    world
        .institutions()
        .organizations
        .keys()
        .map(|org| op_cap(world, *org))
        .sum()
}

fn json(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

fn split_request(
    source: OrganizationId,
    target: OrganizationId,
    leader: PersonId,
    members: Vec<PersonId>,
    actor: PersonId,
    fx: &Fx,
) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source,
        target,
        name: "Splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader,
        members,
        accounts: vec![fx.a_sel],
        offices: vec![SEL_OFFICE],
        authorization: AuthorizationRequest {
            actor,
            local_scope: true,
            amount: 0,
            tick: t(),
            votes: vec![],
        },
        tick: t(),
    }
}

fn first_split(fx: &Fx) -> OrganizationSplitRequest {
    split_request(SRC, TARGET, LEADER, vec![LEADER, SEL], RET, fx)
}

fn merge_req(
    from: OrganizationId,
    to: OrganizationId,
    source_actor: PersonId,
    successor_actor: PersonId,
    dissolve: bool,
) -> LifecycleRequest {
    let mut request = if dissolve {
        LifecycleRequest::dissolve(from, to, successor_actor, t())
    } else {
        LifecycleRequest::merge(from, to, successor_actor, t())
    };
    request.source_authorization.actor = source_actor;
    request
}

/// THIRD (source) merged/dissolved into SRC (successor).
fn lifecycle_third_into_src(fx: &mut Fx, dissolve: bool) -> Result<(), WorldError> {
    let request = merge_req(THIRD, SRC, THIRD_MEMBER, RET, dissolve);
    if dissolve {
        fx.world.dissolve_organization(request)
    } else {
        fx.world.merge_organizations(request)
    }
}

fn forge_world(
    world: &World,
    mutate: impl FnOnce(&mut serde_json::Value),
) -> Result<World, serde_json::Error> {
    let mut value = serde_json::to_value(world).unwrap();
    mutate(&mut value);
    serde_json::from_value(value)
}

fn roundtrip_equal(world: &World) {
    let encoded = json(world);
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(&restored, world);
    assert_eq!(json(&restored), encoded);
}

fn returns_capacity(dissolve: bool) {
    let (c, s) = (3, 10);
    let mut fx = cap_world(s, c, 1);
    let total = total_cap(&fx.world);
    lifecycle_third_into_src(&mut fx, dissolve).unwrap();
    assert_eq!(op_cap(&fx.world, SRC), s + c);
    assert_eq!(op_cap(&fx.world, THIRD), 0);
    assert!(fx.world.institutions().organizations[&THIRD].dissolved);
    let journal = fx.world.lifecycle_journal();
    assert_eq!(journal.len(), 1);
    assert_eq!(journal[0].moved_capacity, c);
    assert_eq!(total_cap(&fx.world), total);
    fx.world.validate().unwrap();
    roundtrip_equal(&fx.world);
}

#[test]
fn merge_returns_operating_capacity() {
    returns_capacity(false);
}

#[test]
fn dissolve_returns_operating_capacity() {
    returns_capacity(true);
}

#[test]
fn split_with_capacity_then_merge_back_restores_original() {
    let mut fx = cap_world(10, 1, 2);
    let total = total_cap(&fx.world);
    let req = first_split(&fx);
    fx.world.split_organization_with_capacity(req, 4).unwrap();
    assert_eq!((op_cap(&fx.world, SRC), op_cap(&fx.world, TARGET)), (6, 4));
    fx.world
        .merge_organizations(merge_req(TARGET, SRC, LEADER, RET, false))
        .unwrap();
    assert_eq!(op_cap(&fx.world, SRC), 10);
    assert_eq!(op_cap(&fx.world, TARGET), 0);
    assert_eq!(total_cap(&fx.world), total);
    assert_eq!(fx.world.lifecycle_journal()[0].moved_capacity, 4);
    fx.world.validate().unwrap();
    roundtrip_equal(&fx.world);
}

#[test]
fn chained_split_merge_capacity_chain_valid() {
    let mut fx = cap_world(10, 1, 2);
    let total = total_cap(&fx.world);
    let mut first = first_split(&fx);
    first.members = vec![LEADER, SEL, EXTRA];
    fx.world.split_organization_with_capacity(first, 4).unwrap();
    let second = split_request(TARGET, TARGET2, SEL, vec![SEL, EXTRA], LEADER, &fx);
    fx.world
        .split_organization_with_capacity(second, 2)
        .unwrap();
    fx.world.validate().unwrap();
    assert_eq!(
        (
            op_cap(&fx.world, SRC),
            op_cap(&fx.world, TARGET),
            op_cap(&fx.world, TARGET2)
        ),
        (6, 2, 2)
    );

    fx.world
        .merge_organizations(merge_req(TARGET2, SRC, SEL, RET, false))
        .unwrap();
    fx.world.validate().unwrap();
    assert_eq!(op_cap(&fx.world, SRC), 8);
    fx.world
        .merge_organizations(merge_req(TARGET, THIRD, LEADER, THIRD_MEMBER, false))
        .unwrap();
    fx.world.validate().unwrap();
    assert_eq!(op_cap(&fx.world, THIRD), 3);
    assert_eq!(op_cap(&fx.world, TARGET), 0);
    assert_eq!(op_cap(&fx.world, TARGET2), 0);
    assert_eq!(total_cap(&fx.world), total);
    roundtrip_equal(&fx.world);
}

#[test]
fn ingress_rejects_forged_capacity_moves() {
    let mut fx = cap_world(10, 3, 1);
    lifecycle_third_into_src(&mut fx, false).unwrap();
    assert_eq!(
        forge_world(&fx.world, |_| {}).unwrap(),
        fx.world,
        "unmodified control must load"
    );
    type Edit = Box<dyn Fn(&mut serde_json::Value)>;
    let forgeries: Vec<(&str, Edit)> = vec![
        (
            "journal moved_capacity + 1",
            Box::new(|v| v["lifecycle_journal"][0]["moved_capacity"] = serde_json::json!(4)),
        ),
        (
            "journal moved_capacity - 1",
            Box::new(|v| v["lifecycle_journal"][0]["moved_capacity"] = serde_json::json!(2)),
        ),
        (
            "forged successor operating capacity",
            Box::new(|v| {
                v["institutions"]["organizations"]["10"]["capacities"] =
                    serde_json::json!([["operating", 14]]);
            }),
        ),
        (
            "nonzero capacity on dissolved source",
            Box::new(|v| {
                v["institutions"]["organizations"]["30"]["capacities"] =
                    serde_json::json!([["operating", 3]]);
            }),
        ),
    ];
    for (name, edit) in forgeries {
        assert!(
            forge_world(&fx.world, &*edit).is_err(),
            "forgery accepted: {name}"
        );
    }
}

#[test]
fn legacy_journal_without_moved_capacity_loads() {
    // Legacy state is built deliberately by JSON surgery: the current API can no
    // longer produce a merge that leaves capacity on the dissolved source.
    let mut fx = cap_world(10, 3, 1);
    lifecycle_third_into_src(&mut fx, false).unwrap();
    let legacy = forge_world(&fx.world, |v| {
        let entries = v["lifecycle_journal"].as_array_mut().unwrap();
        for entry in entries {
            assert!(
                entry
                    .as_object_mut()
                    .unwrap()
                    .remove("moved_capacity")
                    .is_some()
            );
            // A true legacy entry predates both capacity witness fields.
            entry
                .as_object_mut()
                .unwrap()
                .remove("successor_capacity_before");
        }
        v["institutions"]["organizations"]["30"]["capacities"] =
            serde_json::json!([["operating", 3]]);
        v["institutions"]["organizations"]["10"]["capacities"] =
            serde_json::json!([["operating", 10]]);
    })
    .expect("legacy journal entry must load");
    assert_eq!(legacy.lifecycle_journal()[0].moved_capacity, 0);
    assert_eq!(op_cap(&legacy, THIRD), 3, "legacy source keeps capacity");
    assert_eq!(op_cap(&legacy, SRC), 10);
    legacy.validate().unwrap();

    // A zero-capacity source stripped of the field loads equal to the original.
    let mut zero = cap_world(10, 0, 1);
    lifecycle_third_into_src(&mut zero, false).unwrap();
    assert_eq!(zero.world.lifecycle_journal()[0].moved_capacity, 0);
    let stripped = forge_world(&zero.world, |v| {
        for entry in v["lifecycle_journal"].as_array_mut().unwrap() {
            assert!(
                entry
                    .as_object_mut()
                    .unwrap()
                    .remove("moved_capacity")
                    .is_some()
            );
        }
    })
    .unwrap();
    assert_eq!(stripped, zero.world);
}

#[test]
fn overflow_rejected_byte_equal() {
    let mut fx = cap_world(u64::MAX, 1, 1);
    let before = json(&fx.world);
    let error = lifecycle_third_into_src(&mut fx, false).expect_err("overflow must be rejected");
    assert_eq!(error, WorldError::Overflow);
    assert_eq!(json(&fx.world), before, "rejection must be byte-equal");
}

fn merged_third_into_src() -> World {
    let mut fx = cap_world(10, 3, 1);
    lifecycle_third_into_src(&mut fx, false).unwrap();
    fx.world
}

fn set_caps(v: &mut serde_json::Value, org: &str, caps: serde_json::Value) {
    v["institutions"]["organizations"][org]["capacities"] = caps;
}

#[test]
fn ingress_rejects_partial_legacy_capacity_forgeries() {
    let world = merged_third_into_src();
    assert_eq!(
        forge_world(&world, |_| {}).unwrap(),
        world,
        "unmodified control must load"
    );
    type Edit = Box<dyn Fn(&mut serde_json::Value)>;
    let forgeries: Vec<(&str, Edit)> = vec![
        (
            "null successor_capacity_before with forged successor 99",
            Box::new(|v| {
                v["lifecycle_journal"][0]["successor_capacity_before"] = serde_json::Value::Null;
                set_caps(v, "10", serde_json::json!([["operating", 99]]));
            }),
        ),
        (
            "null successor_capacity_before with forged moved 50 and consistent successor",
            Box::new(|v| {
                v["lifecycle_journal"][0]["successor_capacity_before"] = serde_json::Value::Null;
                v["lifecycle_journal"][0]["moved_capacity"] = serde_json::json!(50);
                set_caps(v, "10", serde_json::json!([["operating", 60]]));
            }),
        ),
        (
            "moved 0 with Some(10) and source capacity restored",
            Box::new(|v| {
                v["lifecycle_journal"][0]["moved_capacity"] = serde_json::json!(0);
                set_caps(v, "30", serde_json::json!([["operating", 3]]));
                set_caps(v, "10", serde_json::json!([["operating", 10]]));
            }),
        ),
    ];
    let accepted: Vec<&str> = forgeries
        .iter()
        .filter(|(_, edit)| forge_world(&world, &**edit).is_ok())
        .map(|(name, _)| *name)
        .collect();
    assert!(accepted.is_empty(), "forgeries accepted: {accepted:?}");
}

#[test]
fn true_legacy_entry_with_both_fields_absent_loads() {
    // Deliberate JSON surgery: the API can no longer produce this legacy shape.
    let world = merged_third_into_src();
    let legacy = forge_world(&world, |v| {
        for entry in v["lifecycle_journal"].as_array_mut().unwrap() {
            let object = entry.as_object_mut().unwrap();
            assert!(object.remove("moved_capacity").is_some());
            assert!(object.remove("successor_capacity_before").is_some());
        }
        set_caps(v, "30", serde_json::json!([["operating", 3]]));
        set_caps(v, "10", serde_json::json!([["operating", 10]]));
    })
    .expect("true legacy entry must load");
    let entry = &legacy.lifecycle_journal()[0];
    assert_eq!(entry.moved_capacity, 0);
    assert_eq!(entry.successor_capacity_before, None);
    assert_eq!(op_cap(&legacy, THIRD), 3);
    assert_eq!(op_cap(&legacy, SRC), 10);
    legacy.validate().unwrap();
}
