use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        AuthorizationRequest, Eligibility, GovernancePolicy, Institutions, LifecycleMode, Office,
        Organization,
    },
    justice::{AuthorityGrant, Competency, Justice, LegalProfile, OrderAction},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        LifecyclePolicy, LifecycleRequest, NativeConfirmationInput, OrderExecutionInput,
        OrganizationSplitRequest, SplitDenial, SplitOutcome, World, WorldConfirmation, WorldError,
    },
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

fn fixture(mode: LifecycleMode) -> Fx {
    fixture_governed(mode, false, 1)
}

fn fixture_governed(mode: LifecycleMode, hierarchical: bool, cap: u64) -> Fx {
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
        justice(),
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

fn justice() -> Justice {
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: THIRD,
            competencies: vec![Competency::IssueOrder, Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    justice
}

fn dynamic() -> Fx {
    fixture(LifecycleMode::Dynamic)
}

fn dynamic_cap(cap: u64) -> Fx {
    fixture_governed(LifecycleMode::Dynamic, false, cap)
}

fn request(fx: &Fx) -> OrganizationSplitRequest {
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
        authorization: AuthorizationRequest {
            actor: RET,
            local_scope: true,
            amount: 0,
            tick: t(),
            votes: vec![],
        },
        tick: t(),
    }
}

fn json(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

fn active_members(world: &World, org: OrganizationId) -> BTreeSet<PersonId> {
    world.institutions().organizations[&org]
        .members
        .iter()
        .filter(|m| m.left.is_none())
        .map(|m| m.person)
        .collect()
}

type Rows = Vec<(Tick, Option<Tick>)>;

fn policy(minimum_operating_capacity: u64) -> LifecyclePolicy {
    LifecyclePolicy {
        minimum_operating_capacity,
        ..LifecyclePolicy::default()
    }
}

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

fn rows(world: &World, org: OrganizationId, person: PersonId) -> Rows {
    world.institutions().organizations[&org]
        .members
        .iter()
        .filter(|m| m.person == person)
        .map(|m| (m.joined, m.left))
        .collect()
}

fn merge_back(
    world: &mut World,
    from: OrganizationId,
    to: OrganizationId,
) -> Result<(), WorldError> {
    let mut merge = LifecycleRequest::merge(from, to, RET, t());
    merge.source_authorization.actor = LEADER;
    world.merge_organizations(merge)
}

fn office_held_by(world: &World, org: OrganizationId, person: PersonId) -> OfficeId {
    world.institutions().organizations[&org]
        .offices
        .iter()
        .find(|o| {
            o.titular
                .iter()
                .any(|a| a.person == person && a.end.is_none())
        })
        .expect("office holder")
        .id
}

/// Split SRC->TARGET, merge TARGET->SRC, split SRC->TARGET2 (same tick).
fn rejoined_then_left_again() -> Fx {
    let mut fx = dynamic();
    let first = request(&fx);
    fx.world.split_organization(first).unwrap();
    merge_back(&mut fx.world, TARGET, SRC).unwrap();
    let mut second = request(&fx);
    second.target = TARGET2;
    second.offices = vec![office_held_by(&fx.world, SRC, SEL)];
    fx.world.split_organization(second).unwrap();
    fx.world.validate().unwrap();
    fx
}

fn forge_world(
    world: &World,
    mutate: impl FnOnce(&mut serde_json::Value),
) -> Result<World, serde_json::Error> {
    let mut value = serde_json::to_value(world).unwrap();
    mutate(&mut value);
    serde_json::from_value(value)
}

fn native(id: &str) -> NativeConfirmationInput {
    NativeConfirmationInput {
        input_id: id.into(),
        organization: TARGET,
        split_sequence: 1,
        observed_at: t(),
        confirmation: WorldConfirmation::Confirmed,
        capability: "native-faction".into(),
        source: "host".into(),
        proof: "native projection exists".into(),
    }
}

fn custody(id: &str, order: u64, target: PersonId) -> OrderExecutionInput {
    OrderExecutionInput {
        input_id: id.into(),
        order_id: order,
        target,
        action: OrderAction::Custody,
        observed_at: t(),
        confirmation: WorldConfirmation::Confirmed,
        source: "host".into(),
        proof: "provider-confirmed".into(),
    }
}

// ---------------------------------------------------------------- (h)

#[test]
fn native_input_id_reused_by_legal_order_is_conflicting() {
    let mut fx = dynamic();
    let req = request(&fx);
    fx.world.split_organization(req).unwrap();
    let order_a = fx
        .world
        .issue_legal_order(THIRD, EXTRA, OrderAction::Custody, "district", None)
        .unwrap();
    let order_b = fx
        .world
        .issue_legal_order(THIRD, RET2, OrderAction::Custody, "district", None)
        .unwrap();

    // Positive control: a legal order with its own id executes, and an
    // identical resend is an idempotent no-op.
    let legal = custody("legal-1", order_a, EXTRA);
    assert!(fx.world.execute_legal_order(legal.clone(), THIRD).unwrap());
    let after_legal = fx.world.clone();
    assert!(!fx.world.execute_legal_order(legal, THIRD).unwrap());
    assert_eq!(fx.world, after_legal);

    let receipt = fx
        .world
        .record_native_confirmation(native("native-1"))
        .unwrap();
    let before = json(&fx.world);
    let error = fx
        .world
        .execute_legal_order(custody("native-1", order_b, RET2), THIRD)
        .expect_err("native id reused by a legal order must conflict");
    assert_eq!(error, WorldError::ConflictingInput);
    assert_eq!(json(&fx.world), before, "rejection must be byte-equal");

    // The native receipt itself is untouched and its identical resend still works.
    assert_eq!(
        fx.world.record_native_confirmation(native("native-1")),
        Ok(receipt)
    );
    assert_eq!(json(&fx.world), before);
    fx.world.validate().unwrap();

    // The order stays executable under a fresh id.
    assert!(
        fx.world
            .execute_legal_order(custody("legal-2", order_b, RET2), THIRD)
            .unwrap()
    );
    fx.world.validate().unwrap();
}

#[test]
fn legal_input_id_reused_by_native_confirmation_stays_conflicting() {
    let mut fx = dynamic();
    let req = request(&fx);
    fx.world.split_organization(req).unwrap();
    let order = fx
        .world
        .issue_legal_order(THIRD, EXTRA, OrderAction::Custody, "district", None)
        .unwrap();
    assert!(
        fx.world
            .execute_legal_order(custody("shared", order, EXTRA), THIRD)
            .unwrap()
    );
    let before = json(&fx.world);
    assert_eq!(
        fx.world.record_native_confirmation(native("shared")),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(json(&fx.world), before);
    assert!(fx.world.native_confirmations().is_empty());
}

// ---------------------------------------------------------------- (f)

#[test]
fn same_tick_one_hop_merge_back_keeps_world_valid() {
    let mut fx = dynamic();
    let req = request(&fx);
    fx.world.split_organization(req).unwrap();
    merge_back(&mut fx.world, TARGET, SRC).unwrap();
    fx.world.validate().unwrap();
    for person in [LEADER, SEL] {
        assert_eq!(
            rows(&fx.world, SRC, person),
            vec![(Tick::ZERO, Some(t())), (t(), None)]
        );
        assert_eq!(fx.world.people()[&person].relations.membership, Some(SRC));
    }
    let restored: World = serde_json::from_str(&json(&fx.world)).unwrap();
    assert_eq!(restored, fx.world);
}

#[test]
fn same_tick_rejoin_after_second_split_succeeds_with_exact_rows() {
    let mut fx = rejoined_then_left_again();
    let rows_before = [LEADER, SEL].map(|p| rows(&fx.world, SRC, p));
    let receipts_before = fx.world.split_receipts().to_vec();
    assert_eq!(receipts_before.len(), 2);

    // Closed rows now: (0,5) from split 1 and the zero-length (5,5) from split 2.
    for rows in &rows_before {
        assert_eq!(
            rows,
            &vec![(Tick::ZERO, Some(t())), (t(), Some(t()))],
            "precondition: rejoined then left again"
        );
    }

    merge_back(&mut fx.world, TARGET2, SRC)
        .expect("same-tick rejoin must append a new open row, not collide with (person, joined)");
    fx.world.validate().unwrap();

    for (person, before) in [LEADER, SEL].into_iter().zip(&rows_before) {
        let now = rows(&fx.world, SRC, person);
        assert_eq!(now.len(), before.len() + 1);
        assert_eq!(&now[..before.len()], before.as_slice(), "closed rows kept");
        assert_eq!(now.last(), Some(&(t(), None)), "new open row appended");
        assert_eq!(
            now,
            vec![(Tick::ZERO, Some(t())), (t(), Some(t())), (t(), None)],
            "closed-before-open at equal joined"
        );
        assert_eq!(fx.world.people()[&person].relations.membership, Some(SRC));
    }
    let members = &fx.world.institutions().organizations[&SRC].members;
    let keys: Vec<_> = members
        .iter()
        .map(|m| (m.person, m.joined, m.left.is_none()))
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted, "rows ordered by (person, joined, open-last)");
    assert_eq!(active_members(&fx.world, SRC).len(), 5);

    assert_eq!(fx.world.split_receipts(), receipts_before.as_slice());
    let encoded = json(&fx.world);
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored, fx.world);
    assert_eq!(json(&restored), encoded);
}

#[test]
fn ingress_rejects_duplicate_open_or_overlapping_membership_rows() {
    // Positive controls: legacy-shaped world and the valid rejoined world load unchanged.
    let legacy = dynamic();
    let reloaded = forge_world(&legacy.world, |_| {}).unwrap();
    assert_eq!(reloaded, legacy.world);
    let mut fx = rejoined_then_left_again();
    merge_back(&mut fx.world, TARGET2, SRC).unwrap();
    assert_eq!(forge_world(&fx.world, |_| {}).unwrap(), fx.world);

    let leader_rows = |value: &mut serde_json::Value| -> Vec<usize> {
        value["institutions"]["organizations"]["10"]["members"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .filter(|(_, row)| row["person"] == 1)
            .map(|(i, _)| i)
            .collect()
    };
    type Edit = Box<dyn Fn(&mut serde_json::Value)>;
    let forgeries: Vec<(&str, Edit)> = vec![
        (
            "duplicate open row",
            Box::new(move |value| {
                let idx = *leader_rows(value).last().unwrap();
                let members = value["institutions"]["organizations"]["10"]["members"]
                    .as_array_mut()
                    .unwrap();
                let copy = members[idx].clone();
                members.insert(idx + 1, copy);
            }),
        ),
        (
            "earlier row left open overlaps the next",
            Box::new(move |value| {
                let idx = leader_rows(value)[0];
                value["institutions"]["organizations"]["10"]["members"][idx]["left"] =
                    serde_json::Value::Null;
            }),
        ),
        (
            "left before joined",
            Box::new(move |value| {
                let idx = *leader_rows(value).last().unwrap();
                let row = &mut value["institutions"]["organizations"]["10"]["members"][idx];
                row["joined"] = serde_json::json!(5);
                row["left"] = serde_json::json!(4);
            }),
        ),
        (
            "same joined with earlier row still open",
            Box::new(move |value| {
                let idx = leader_rows(value)[1];
                value["institutions"]["organizations"]["10"]["members"][idx]["left"] =
                    serde_json::Value::Null;
            }),
        ),
    ];
    for (name, edit) in forgeries {
        assert!(
            forge_world(&fx.world, &*edit).is_err(),
            "forged membership accepted: {name}"
        );
    }
}

// ---------------------------------------------------------------- (g)

fn cap_world(cap: u64, min: u64) -> Fx {
    let mut fx = dynamic_cap(cap);
    fx.world.configure_lifecycle(policy(min)).unwrap();
    fx
}

#[test]
fn capacity_split_conserves_operating_capacity() {
    let mut fx = cap_world(10, 2);
    let total_before = total_cap(&fx.world);
    let mut req = request(&fx);
    // Move enough members that the target itself satisfies the existing split
    // shape rules (two movers and one retained member) for the second split.
    req.members = vec![LEADER, SEL, EXTRA];
    let receipt = fx.world.split_organization_with_capacity(req, 4).unwrap();
    assert_eq!(receipt.outcome, SplitOutcome::Split);
    assert_eq!(receipt.moved_capacity, 4);
    assert_eq!(receipt.source_capacity_before, 10);
    assert_eq!(op_cap(&fx.world, SRC), 6);
    assert_eq!(op_cap(&fx.world, TARGET), 4);
    assert_eq!(total_cap(&fx.world), total_before);
    assert_eq!(op_cap(&fx.world, THIRD), 1, "unrelated capacity untouched");
    fx.world.validate().unwrap();

    // The target can split again through public APIs only.
    let second = OrganizationSplitRequest {
        source: TARGET,
        target: TARGET2,
        name: "Second splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: SEL,
        members: vec![SEL, EXTRA],
        accounts: vec![fx.a_sel],
        offices: vec![SEL_OFFICE],
        authorization: AuthorizationRequest {
            actor: LEADER,
            local_scope: true,
            amount: 0,
            tick: t(),
            votes: vec![],
        },
        tick: t(),
    };
    let receipt2 = fx
        .world
        .split_organization_with_capacity(second, 2)
        .unwrap();
    assert_eq!(receipt2.moved_capacity, 2);
    assert_eq!(receipt2.source_capacity_before, 4);
    assert_eq!(op_cap(&fx.world, SRC), 6);
    assert_eq!(op_cap(&fx.world, TARGET), 2);
    assert_eq!(op_cap(&fx.world, TARGET2), 2);
    assert_eq!(total_cap(&fx.world), total_before);
    assert_eq!(fx.world.split_receipts().len(), 2);
    fx.world.validate().unwrap();
    let restored: World = serde_json::from_str(&json(&fx.world)).unwrap();
    assert_eq!(restored, fx.world);
}

#[test]
fn invalid_capacity_rejected_byte_equal() {
    // (capacity, policy minimum, requested) -> all InvalidConfiguration.
    let cases: [(&str, u64, u64, u64); 3] = [
        ("more than the source holds", 10, 1, 11),
        ("below the policy minimum", 10, 3, 2),
        ("source remainder below the policy minimum", 10, 3, 9),
    ];
    for (name, cap, min, k) in cases {
        let mut fx = cap_world(cap, min);
        let before = json(&fx.world);
        let req = request(&fx);
        let error = fx
            .world
            .split_organization_with_capacity(req, k)
            .expect_err(name);
        assert_eq!(error, WorldError::InvalidConfiguration, "{name}");
        assert_eq!(json(&fx.world), before, "{name}: must be byte-equal");
        assert!(fx.world.split_receipts().is_empty(), "{name}");
    }

    // k == 0 is exactly split_organization.
    let mut with_zero = cap_world(10, 2);
    let mut legacy = cap_world(10, 2);
    let req_a = request(&with_zero);
    let req_b = request(&legacy);
    let a = with_zero
        .world
        .split_organization_with_capacity(req_a, 0)
        .unwrap();
    let b = legacy.world.split_organization(req_b).unwrap();
    assert_eq!((a.moved_capacity, a.source_capacity_before), (0, 0));
    assert_eq!((b.moved_capacity, b.source_capacity_before), (0, 0));
    assert_eq!(a, b);
    assert_eq!(json(&with_zero.world), json(&legacy.world));
    assert_eq!(op_cap(&with_zero.world, SRC), 10);
    assert_eq!(op_cap(&with_zero.world, TARGET), 0);
}

#[test]
fn internal_only_capacity_request() {
    let mut fx = fixture_governed(LifecycleMode::InternalOnly, false, 10);
    fx.world.configure_lifecycle(policy(2)).unwrap();
    let before = fx.world.clone();
    let req = request(&fx);
    let receipt = fx.world.split_organization_with_capacity(req, 3).unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InternalOnly)
    );
    assert_eq!(receipt.moved_capacity, 0);
    assert_eq!(receipt.source_capacity_before, 0);
    assert_eq!(op_cap(&fx.world, SRC), 10);
    assert!(!fx.world.institutions().organizations.contains_key(&TARGET));
    assert_eq!(total_cap(&fx.world), total_cap(&before));
    fx.world.validate().unwrap();
    let restored: World = serde_json::from_str(&json(&fx.world)).unwrap();
    assert_eq!(restored, fx.world);
}

fn capacity_split_world() -> World {
    let mut fx = cap_world(10, 2);
    let req = request(&fx);
    fx.world.split_organization_with_capacity(req, 4).unwrap();
    fx.world
}

#[test]
fn ingress_rejects_forged_capacity() {
    let world = capacity_split_world();
    assert_eq!(
        forge_world(&world, |_| {}).unwrap(),
        world,
        "unmodified control must load"
    );
    type Edit = Box<dyn Fn(&mut serde_json::Value)>;
    let forgeries: Vec<(&str, Edit)> = vec![
        (
            "altered receipt moved_capacity",
            Box::new(|v| v["split_receipts"][0]["moved_capacity"] = serde_json::json!(3)),
        ),
        (
            "altered receipt source_capacity_before",
            Box::new(|v| v["split_receipts"][0]["source_capacity_before"] = serde_json::json!(9)),
        ),
        (
            "altered target operating capacity",
            Box::new(|v| {
                v["institutions"]["organizations"]["40"]["capacities"] =
                    serde_json::json!([["operating", 5]]);
            }),
        ),
        (
            "altered source operating capacity",
            Box::new(|v| {
                v["institutions"]["organizations"]["10"]["capacities"] =
                    serde_json::json!([["operating", 7]]);
            }),
        ),
        (
            "consistent forgery below the recorded policy minimum",
            Box::new(|v| {
                v["split_receipts"][0]["moved_capacity"] = serde_json::json!(1);
                v["institutions"]["organizations"]["40"]["capacities"] =
                    serde_json::json!([["operating", 1]]);
                v["institutions"]["organizations"]["10"]["capacities"] =
                    serde_json::json!([["operating", 9]]);
            }),
        ),
    ];
    for (name, edit) in forgeries {
        assert!(
            forge_world(&world, &*edit).is_err(),
            "forgery accepted: {name}"
        );
    }

    // Denied receipts must record 0/0.
    let mut denied = fixture_governed(LifecycleMode::InternalOnly, false, 10);
    let req = request(&denied);
    denied.world.split_organization(req).unwrap();
    assert!(forge_world(&denied.world, |_| {}).is_ok());
    for (name, field, value) in [
        ("denied with moved capacity", "moved_capacity", 1),
        ("denied with source capacity", "source_capacity_before", 10),
    ] {
        assert!(
            forge_world(&denied.world, |v| {
                v["split_receipts"][0][field] = serde_json::json!(value);
            })
            .is_err(),
            "forgery accepted: {name}"
        );
    }
}

#[test]
fn legacy_receipts_without_capacity_fields_load() {
    let mut fx = dynamic();
    let req = request(&fx);
    fx.world.split_organization(req).unwrap();
    let mut value = serde_json::to_value(&fx.world).unwrap();
    for receipt in value["split_receipts"].as_array_mut().unwrap() {
        let object = receipt.as_object_mut().unwrap();
        assert!(object.remove("moved_capacity").is_some());
        assert!(object.remove("source_capacity_before").is_some());
    }
    let restored: World = serde_json::from_value(value).unwrap();
    assert_eq!(restored, fx.world);
    assert_eq!(restored.split_receipts()[0].moved_capacity, 0);
    assert_eq!(restored.split_receipts()[0].source_capacity_before, 0);
}

#[test]
fn full_roundtrip_capacity_split_then_merge_back() {
    let mut fx = cap_world(10, 2);
    let total = total_cap(&fx.world);
    let req = request(&fx);
    fx.world.split_organization_with_capacity(req, 4).unwrap();
    fx.world
        .record_native_confirmation(native("native-1"))
        .unwrap();
    merge_back(&mut fx.world, TARGET, SRC).unwrap();
    fx.world.validate().unwrap();
    assert!(fx.world.institutions().organizations[&TARGET].dissolved);
    assert_eq!(total_cap(&fx.world), total, "no capacity minted or lost");
    assert_eq!(fx.world.split_receipts().len(), 1);
    assert_eq!(fx.world.split_receipts()[0].moved_capacity, 4);
    assert_eq!(fx.world.split_receipts()[0].source_capacity_before, 10);
    for person in [LEADER, SEL] {
        assert_eq!(fx.world.people()[&person].relations.membership, Some(SRC));
    }
    let encoded = json(&fx.world);
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored, fx.world);
    assert_eq!(json(&restored), encoded);
}
