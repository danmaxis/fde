//! G08-L4b-6: plain members of World-authored internal groups may leave their
//! group when a World split moves them; the departures are receipted.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        AuthorizationRequest, Eligibility, GovernancePolicy, Institutions, LifecycleMode, Office,
        Organization,
    },
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        InternalGroupFormationRequest, InternalGroupReceipt, LifecycleRequest,
        OrganizationSplitRequest, SplitOutcome, SplitReceipt, World, WorldError,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::Value;

const SRC: OrganizationId = OrganizationId(10);
const THIRD: OrganizationId = OrganizationId(30);
const TARGET: OrganizationId = OrganizationId(40);
const SECOND: OrganizationId = OrganizationId(50);
const LEADER: PersonId = PersonId(1);
const SEL: PersonId = PersonId(2);
const RET: PersonId = PersonId(3);
const RET2: PersonId = PersonId(4);
const THIRD_MEMBER: PersonId = PersonId(5);
const EXTRA: PersonId = PersonId(6);
const SEL_OFFICE: OfficeId = OfficeId(1);
const RET_OFFICE: OfficeId = OfficeId(2);
const CREDITS: ResourceId = ResourceId(1);
const PREFIX: &str = "world_internal_group_created:";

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

fn fixture(mode: LifecycleMode) -> Fx {
    let mut src = Organization::new(
        SRC,
        "Source",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    src.set_lifecycle_mode(mode);
    for person in [LEADER, SEL, RET, RET2, EXTRA] {
        src.add_member(person, Tick::ZERO).unwrap();
    }
    // Two units so a split target can receive the minimum and split again.
    src.capacities.push(("operating".into(), 2));
    src.define_office(Office::new(SEL_OFFICE, "Selected office", 1, vec![]))
        .unwrap();
    src.define_office(Office::new(RET_OFFICE, "Retained office", 1, vec![]))
        .unwrap();
    src.assign(SEL_OFFICE, &eligibility(SEL), Tick::ZERO, false)
        .unwrap();
    src.assign(RET_OFFICE, &eligibility(RET2), Tick::ZERO, false)
        .unwrap();
    src.confirm_native_projection(true).unwrap();

    let mut third = Organization::new(
        THIRD,
        "Third",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    third.set_lifecycle_mode(LifecycleMode::Dynamic);
    third.add_member(THIRD_MEMBER, Tick::ZERO).unwrap();
    third.capacities.push(("operating".into(), 1));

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
    let mut definition = ResourceDefinition::stock(CREDITS, "credits", "currency", "unit");
    definition.transferable = true;
    catalogue.insert(definition).unwrap();
    let mut economy = Economy::new(catalogue);
    let a_sel = economy
        .create_account(AccountOwner::Organization(SRC), None)
        .unwrap();
    economy
        .initialize(a_sel, CREDITS, q(25), "fixture funds")
        .unwrap();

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

fn dynamic() -> Fx {
    fixture(LifecycleMode::Dynamic)
}

fn auth(actor: PersonId, votes: Vec<(PersonId, bool, u64)>) -> AuthorizationRequest {
    AuthorizationRequest {
        actor,
        local_scope: true,
        amount: 0,
        tick: t(),
        votes,
    }
}

fn split_request(fx: &Fx) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source: SRC,
        target: TARGET,
        name: "Splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: LEADER,
        members: vec![LEADER, SEL],
        accounts: vec![fx.a_sel],
        offices: vec![SEL_OFFICE],
        authorization: auth(RET, vec![]),
        tick: t(),
    }
}

/// Moves LEADER and EXTRA (no offices).
fn plain_split_request(fx: &Fx) -> OrganizationSplitRequest {
    let mut request = split_request(fx);
    request.members = vec![LEADER, EXTRA];
    request.offices = vec![];
    request
}

fn group_with(
    world: &mut World,
    id: u64,
    leader: PersonId,
    members: Vec<PersonId>,
    actor: PersonId,
    votes: Vec<(PersonId, bool, u64)>,
) -> Result<InternalGroupReceipt, WorldError> {
    world.create_internal_group(InternalGroupFormationRequest {
        parent: SRC,
        id,
        name: format!("Caucus {id}"),
        leader,
        members,
        authorization: auth(actor, votes),
        tick: t(),
    })
}

/// Group {LEADER, RET2, EXTRA}: leader RET2, authorizer RET.
fn default_group(world: &mut World, id: u64) -> InternalGroupReceipt {
    group_with(world, id, RET2, vec![LEADER, RET2, EXTRA], RET, vec![]).unwrap()
}

fn json(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

fn roundtrip(world: &World) {
    let encoded = json(world);
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(&restored, world);
    assert_eq!(json(&restored), encoded);
}

fn assert_rejected(world: &mut World, request: OrganizationSplitRequest) -> WorldError {
    let before = json(world);
    let error = world
        .split_organization(request)
        .expect_err("request must be rejected");
    assert_eq!(json(world), before, "rejection must not mutate the World");
    error
}

fn group_members(world: &World, id: u64) -> Vec<PersonId> {
    world.institutions().internal_groups[&id].members.clone()
}

fn history_count(world: &World, id: u64, entry: &str) -> usize {
    world.institutions().internal_groups[&id]
        .history
        .iter()
        .filter(|e| e.as_str() == entry)
        .count()
}

fn marker_receipt(world: &World, id: u64) -> InternalGroupReceipt {
    let marker = world.institutions().internal_groups[&id]
        .history
        .iter()
        .find(|e| e.starts_with(PREFIX))
        .expect("group keeps its creation receipt marker");
    serde_json::from_str(&marker[PREFIX.len()..]).unwrap()
}

fn departures(world: &World) -> Vec<Vec<(u64, Vec<PersonId>)>> {
    world
        .split_receipts()
        .iter()
        .map(|r| r.group_departures.clone())
        .collect()
}

#[test]
fn plain_member_departs_group_on_split() {
    let mut fx = dynamic();
    let created = default_group(&mut fx.world, 71);
    assert_eq!(created.existing_split_receipts, 0);
    let request = split_request(&fx);
    let receipt = fx.world.split_organization(request).unwrap();
    let world = &fx.world;

    assert_eq!(receipt.outcome, SplitOutcome::Split);
    assert_eq!(receipt.group_departures, vec![(71, vec![LEADER])]);
    assert_eq!(group_members(world, 71), vec![RET2, EXTRA]);
    assert_eq!(
        marker_receipt(world, 71),
        created,
        "receipt never rewritten"
    );
    assert_eq!(created.members, vec![LEADER, RET2, EXTRA]);
    assert_eq!(
        history_count(world, 71, &format!("member_left_split:{}:5", LEADER.0)),
        1
    );
    assert_eq!(world.split_receipts(), std::slice::from_ref(&receipt));
    world.validate().unwrap();
    roundtrip(world);

    // The mover joins the target but never a group there.
    let target: BTreeSet<_> = world.institutions().organizations[&TARGET]
        .members
        .iter()
        .map(|m| m.person)
        .collect();
    assert_eq!(target, BTreeSet::from([LEADER, SEL]));
    assert!(
        world
            .institutions()
            .internal_groups
            .values()
            .all(|g| g.parent == SRC)
    );
}

#[test]
fn group_leader_authorizer_or_voter_selected_rejected() {
    // Group leader selected.
    let mut fx = dynamic();
    group_with(&mut fx.world, 71, EXTRA, vec![RET2, EXTRA], RET, vec![]).unwrap();
    let request = plain_split_request(&fx);
    assert_eq!(
        assert_rejected(&mut fx.world, request),
        WorldError::InvalidReference
    );
    let mut ok = dynamic();
    group_with(&mut ok.world, 71, RET2, vec![RET2, EXTRA], RET, vec![]).unwrap();
    let request = plain_split_request(&ok);
    ok.world.split_organization(request).unwrap();
    ok.world.validate().unwrap();

    // Group authorization actor selected.
    let mut fx = dynamic();
    group_with(&mut fx.world, 71, RET2, vec![LEADER, RET2], EXTRA, vec![]).unwrap();
    let request = plain_split_request(&fx);
    assert_eq!(
        assert_rejected(&mut fx.world, request),
        WorldError::InvalidReference
    );
    let mut ok = dynamic();
    group_with(&mut ok.world, 71, RET2, vec![LEADER, RET2], RET, vec![]).unwrap();
    let request = plain_split_request(&ok);
    ok.world.split_organization(request).unwrap();
    ok.world.validate().unwrap();

    // Group authorization voter selected.
    let mut fx = dynamic();
    group_with(
        &mut fx.world,
        71,
        RET2,
        vec![LEADER, RET2],
        RET,
        vec![(EXTRA, true, 1)],
    )
    .unwrap();
    let request = plain_split_request(&fx);
    assert_eq!(
        assert_rejected(&mut fx.world, request),
        WorldError::InvalidReference
    );
    let mut ok = dynamic();
    group_with(
        &mut ok.world,
        71,
        RET2,
        vec![LEADER, RET2],
        RET,
        vec![(RET2, true, 1)],
    )
    .unwrap();
    let request = plain_split_request(&ok);
    ok.world.split_organization(request).unwrap();
    ok.world.validate().unwrap();
}

#[test]
fn departure_emptying_group_rejected() {
    // Every member of the group (leader included) is moved.
    let mut fx = dynamic();
    group_with(&mut fx.world, 71, SEL, vec![LEADER, SEL], RET, vec![]).unwrap();
    let request = split_request(&fx);
    assert_eq!(
        assert_rejected(&mut fx.world, request),
        WorldError::InvalidReference
    );
    fx.world.validate().unwrap();

    // A second group untouched by the split does not rescue the first.
    let mut fx = dynamic();
    group_with(&mut fx.world, 71, SEL, vec![SEL], RET, vec![]).unwrap();
    default_group(&mut fx.world, 72);
    let request = split_request(&fx);
    assert_eq!(
        assert_rejected(&mut fx.world, request),
        WorldError::InvalidReference
    );
}

#[test]
fn same_tick_group_creation_then_split_and_split_then_creation() {
    // Group first, split second.
    let mut fx = dynamic();
    let created = default_group(&mut fx.world, 71);
    assert_eq!(created.existing_split_receipts, 0);
    let request = split_request(&fx);
    fx.world.split_organization(request).unwrap();
    fx.world.validate().unwrap();
    assert_eq!(group_members(&fx.world, 71), vec![RET2, EXTRA]);
    roundtrip(&fx.world);

    // Split first, group second (same tick).
    let mut fx = dynamic();
    let request = split_request(&fx);
    let receipt = fx.world.split_organization(request).unwrap();
    assert!(receipt.group_departures.is_empty());
    let created = group_with(&mut fx.world, 71, RET2, vec![RET, RET2, EXTRA], RET, vec![]).unwrap();
    assert_eq!(
        created.existing_split_receipts,
        u64::try_from(fx.world.split_receipts().len()).unwrap()
    );
    assert_eq!(created.existing_split_receipts, 1);
    fx.world.validate().unwrap();
    assert_eq!(group_members(&fx.world, 71), vec![RET, RET2, EXTRA]);
    assert_eq!(departures(&fx.world), vec![vec![]]);
    roundtrip(&fx.world);
}

#[test]
fn multiple_groups_and_chained_splits() {
    let mut fx = dynamic();
    default_group(&mut fx.world, 71);
    group_with(&mut fx.world, 72, RET, vec![LEADER, RET], RET, vec![]).unwrap();
    let mut first = split_request(&fx);
    first.members = vec![LEADER, SEL, EXTRA];
    let receipt = fx.world.split_organization_with_capacity(first, 1).unwrap();
    assert_eq!(
        receipt.group_departures,
        vec![(71, vec![LEADER, EXTRA]), (72, vec![LEADER])]
    );
    assert_eq!(group_members(&fx.world, 71), vec![RET2]);
    assert_eq!(group_members(&fx.world, 72), vec![RET]);
    fx.world.validate().unwrap();
    let groups_after_first = fx.world.institutions().internal_groups.clone();

    // A later split of the target never touches the source's groups.
    let second = OrganizationSplitRequest {
        source: TARGET,
        target: SECOND,
        name: "Second splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: LEADER,
        members: vec![LEADER, EXTRA],
        accounts: vec![fx.a_sel],
        offices: vec![],
        authorization: auth(SEL, vec![]),
        tick: t(),
    };
    let receipt = fx.world.split_organization(second).unwrap();
    assert!(receipt.group_departures.is_empty());
    assert_eq!(fx.world.institutions().internal_groups, groups_after_first);
    fx.world.validate().unwrap();
    roundtrip(&fx.world);
}

#[test]
fn merge_after_departure_keeps_groups_valid() {
    let mut fx = dynamic();
    default_group(&mut fx.world, 71);
    let request = split_request(&fx);
    fx.world.split_organization(request).unwrap();
    let mut merge = LifecycleRequest::merge(TARGET, THIRD, THIRD_MEMBER, t());
    merge.source_authorization.actor = LEADER;
    fx.world.merge_organizations(merge).unwrap();
    fx.world.validate().unwrap();
    assert_eq!(group_members(&fx.world, 71), vec![RET2, EXTRA]);
    roundtrip(&fx.world);

    // The group's own parent merged away after the departure.
    let mut fx = dynamic();
    default_group(&mut fx.world, 71);
    let request = split_request(&fx);
    fx.world.split_organization(request).unwrap();
    let mut merge = LifecycleRequest::merge(SRC, THIRD, THIRD_MEMBER, t());
    merge.source_authorization.actor = RET;
    fx.world.merge_organizations(merge).unwrap();
    fx.world.validate().unwrap();
    roundtrip(&fx.world);
}

fn forged_value(
    world: &World,
    mutate: impl FnOnce(&mut Value),
) -> Result<World, serde_json::Error> {
    let mut value = serde_json::to_value(world).unwrap();
    mutate(&mut value);
    serde_json::from_value(value)
}

fn edit_departures(value: &mut Value, edit: impl FnOnce(&mut Vec<(u64, Vec<PersonId>)>)) {
    let mut receipts: Vec<SplitReceipt> =
        serde_json::from_value(value["split_receipts"].clone()).unwrap();
    edit(&mut receipts[0].group_departures);
    value["split_receipts"] = serde_json::to_value(receipts).unwrap();
}

fn edit_group_members(value: &mut Value, id: u64, members: &[PersonId]) {
    value["institutions"]["internal_groups"][id.to_string()]["members"] =
        serde_json::to_value(members).unwrap();
}

/// Rewrites the creation receipt in both canonical stores.
fn edit_group_receipt(value: &mut Value, id: u64, edit: impl Fn(&mut InternalGroupReceipt)) {
    let rewrite = |entry: &mut Value| {
        let Some(text) = entry.as_str() else { return };
        let Some(body) = text.strip_prefix(PREFIX) else {
            return;
        };
        let mut receipt: InternalGroupReceipt = serde_json::from_str(body).unwrap();
        if receipt.id != id {
            return;
        }
        edit(&mut receipt);
        *entry = Value::String(format!(
            "{PREFIX}{}",
            serde_json::to_string(&receipt).unwrap()
        ));
    };
    for entry in value["institutions"]["history"].as_array_mut().unwrap() {
        rewrite(entry);
    }
    let history = value["institutions"]["internal_groups"][id.to_string()]["history"]
        .as_array_mut()
        .unwrap();
    for entry in history {
        rewrite(entry);
    }
}

#[test]
fn ingress_rejects_forged_departures() {
    let mut fx = dynamic();
    default_group(&mut fx.world, 71);
    let request = split_request(&fx);
    fx.world.split_organization(request).unwrap();
    let world = &fx.world;
    assert!(forged_value(world, |_| {}).is_ok(), "control must load");

    type Forgery = Box<dyn FnOnce(&mut Value)>;
    let forgeries: Vec<(&str, Forgery)> = vec![
        (
            "departure of a person who was not moved",
            Box::new(|v| edit_departures(v, |d| d[0].1 = vec![LEADER, RET2])),
        ),
        (
            "recorded departure dropped, members unchanged",
            Box::new(|v| {
                edit_departures(v, |d| d.clear());
            }),
        ),
        (
            "wrong group id",
            Box::new(|v| edit_departures(v, |d| d[0].0 = 72)),
        ),
        (
            "departed person restored into group members",
            Box::new(|v| edit_group_members(v, 71, &[LEADER, RET2, EXTRA])),
        ),
        (
            "member_left_split history entry removed",
            Box::new(|v| {
                let history = v["institutions"]["internal_groups"]["71"]["history"]
                    .as_array_mut()
                    .unwrap();
                history.retain(|e| !e.as_str().unwrap().starts_with("member_left_split:"));
            }),
        ),
        (
            "group witnessed as created after the split",
            Box::new(|v| edit_group_receipt(v, 71, |r| r.existing_split_receipts = 1)),
        ),
    ];
    for (name, forgery) in forgeries {
        assert!(
            forged_value(world, forgery).is_err(),
            "forgery accepted: {name}"
        );
    }

    // A group created after the split cannot record a departure.
    let mut late = dynamic();
    let request = split_request(&late);
    late.world.split_organization(request).unwrap();
    group_with(
        &mut late.world,
        71,
        RET2,
        vec![RET, RET2, EXTRA],
        RET,
        vec![],
    )
    .unwrap();
    assert!(forged_value(&late.world, |_| {}).is_ok());
    let result = forged_value(&late.world, |v| {
        edit_departures(v, |d| d.push((71, vec![EXTRA])));
        edit_group_members(v, 71, &[RET, RET2]);
        let history = v["institutions"]["internal_groups"]["71"]["history"]
            .as_array_mut()
            .unwrap();
        history.push(Value::String("member_left_split:6:5".into()));
    });
    assert!(result.is_err(), "departure from a later group accepted");
}

fn strip_text(text: &str, field: &str) -> String {
    let with_leading = format!(",\"{field}\":");
    let start = text.find(&with_leading).expect("field serialized");
    let rest = &text[start + 1..];
    let end = rest.find([',', '}']).expect("field value terminated");
    let mut out = String::from(&text[..start]);
    out.push_str(&rest[end..]);
    out
}

#[test]
fn legacy_receipts_without_departure_fields_load() {
    // The group is created before the split and shares no member with it.
    let mut fx = dynamic();
    group_with(&mut fx.world, 71, RET2, vec![RET, RET2], RET, vec![]).unwrap();
    let request = split_request(&fx);
    fx.world.split_organization(request).unwrap();
    fx.world.validate().unwrap();
    assert_eq!(departures(&fx.world), vec![vec![]]);

    let mut value = serde_json::to_value(&fx.world).unwrap();
    for receipt in value["split_receipts"].as_array_mut().unwrap() {
        assert!(
            receipt
                .as_object_mut()
                .unwrap()
                .remove("group_departures")
                .is_some()
        );
    }
    let strip = |entry: &mut Value| {
        if let Some(text) = entry.as_str().filter(|s| s.starts_with(PREFIX)) {
            *entry = Value::String(strip_text(text, "existing_split_receipts"));
        }
    };
    for entry in value["institutions"]["history"].as_array_mut().unwrap() {
        strip(entry);
    }
    for entry in value["institutions"]["internal_groups"]["71"]["history"]
        .as_array_mut()
        .unwrap()
    {
        strip(entry);
    }
    let restored: World = serde_json::from_value(value).unwrap();
    assert_eq!(restored, fx.world);
    restored.validate().unwrap();
}

#[test]
fn denied_internal_only_records_no_departures() {
    let mut fx = fixture(LifecycleMode::InternalOnly);
    default_group(&mut fx.world, 71);
    let members_before = group_members(&fx.world, 71);
    let history_before = fx.world.institutions().internal_groups[&71].history.clone();
    let request = split_request(&fx);
    let receipt = fx.world.split_organization(request).unwrap();
    assert!(matches!(receipt.outcome, SplitOutcome::Denied(_)));
    assert!(receipt.group_departures.is_empty());
    assert_eq!(group_members(&fx.world, 71), members_before);
    assert_eq!(
        fx.world.institutions().internal_groups[&71].history,
        history_before
    );
    fx.world.validate().unwrap();
    roundtrip(&fx.world);
}

#[test]
fn legacy_group_created_after_split_without_witness_loads() {
    // Split at tick 5, then a group of retained members at tick 6.
    let mut fx = dynamic();
    let request = split_request(&fx);
    fx.world.split_organization(request).unwrap();
    fx.world.set_tick(Tick::new(6)).unwrap();
    let at = Tick::new(6);
    let created = fx
        .world
        .create_internal_group(InternalGroupFormationRequest {
            parent: SRC,
            id: 71,
            name: "Late caucus".into(),
            leader: RET2,
            members: vec![RET, RET2, EXTRA],
            authorization: AuthorizationRequest {
                actor: RET,
                local_scope: true,
                amount: 0,
                tick: at,
                votes: vec![],
            },
            tick: at,
        })
        .unwrap();
    assert_eq!(created.existing_split_receipts, 1);
    fx.world.validate().unwrap();

    let mut value = serde_json::to_value(&fx.world).unwrap();
    let strip = |entry: &mut Value| {
        if let Some(text) = entry.as_str().filter(|s| s.starts_with(PREFIX)) {
            *entry = Value::String(strip_text(text, "existing_split_receipts"));
        }
    };
    for entry in value["institutions"]["history"].as_array_mut().unwrap() {
        strip(entry);
    }
    for entry in value["institutions"]["internal_groups"]["71"]["history"]
        .as_array_mut()
        .unwrap()
    {
        strip(entry);
    }
    let restored: World = serde_json::from_value(value).unwrap();
    assert_eq!(marker_receipt(&restored, 71).existing_split_receipts, 1);
    restored.validate().unwrap();
}
