#![allow(dead_code)] // fixture helpers copied from world_split.rs; not every field is used here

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
    world::{
        LifecycleRequest, NativeConfirmationInput, NativeConfirmationReceipt,
        OrganizationSplitRequest, SplitOutcome, World, WorldConfirmation, WorldError,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

type Forgery = Box<dyn FnOnce(&mut Vec<NativeConfirmationReceipt>)>;

const SRC: OrganizationId = OrganizationId(10);
const THIRD: OrganizationId = OrganizationId(30);
const TARGET: OrganizationId = OrganizationId(40);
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
    a_ret: AccountId,
    a_person: AccountId,
    a_third: AccountId,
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
    fixture_governed(mode, false)
}

fn fixture_governed(mode: LifecycleMode, hierarchical: bool) -> Fx {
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
    src.capacities.push(("operating".into(), 1));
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
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world.set_tick(t()).unwrap();
    Fx {
        world,
        a_sel,
        a_ret,
        a_person,
        a_third,
    }
}

fn dynamic() -> Fx {
    fixture(LifecycleMode::Dynamic)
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

fn input(id: &str, confirmation: WorldConfirmation) -> NativeConfirmationInput {
    NativeConfirmationInput {
        input_id: id.into(),
        organization: TARGET,
        split_sequence: 1,
        observed_at: t(),
        confirmation,
        capability: "native-faction".into(),
        source: "host".into(),
        proof: "native projection exists".into(),
    }
}

fn split_world() -> Fx {
    let mut fx = dynamic();
    let req = request(&fx);
    fx.world.split_organization(req).unwrap();
    fx
}

fn merge_target_into_third(world: &mut World) {
    let mut merge = LifecycleRequest::merge(TARGET, THIRD, THIRD_MEMBER, t());
    merge.source_authorization.actor = LEADER;
    world.merge_organizations(merge).unwrap();
}

fn diff(path: &str, a: &serde_json::Value, b: &serde_json::Value, out: &mut Vec<String>) {
    use serde_json::Value;
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                let child = format!("{path}/{key}");
                match (x.get(key), y.get(key)) {
                    (Some(l), Some(r)) => diff(&child, l, r, out),
                    _ => out.push(child),
                }
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (l, r)) in x.iter().zip(y).enumerate() {
                diff(&format!("{path}/{i}"), l, r, out);
            }
        }
        _ => {
            if a != b {
                out.push(path.to_string());
            }
        }
    }
}

fn changed_paths(before: &World, after: &World) -> Vec<String> {
    let mut out = Vec::new();
    diff(
        "",
        &serde_json::to_value(before).unwrap(),
        &serde_json::to_value(after).unwrap(),
        &mut out,
    );
    out
}

fn without_store(world: &World) -> serde_json::Value {
    let mut value = serde_json::to_value(world).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .remove("native_confirmations");
    value
}

fn assert_rejected(world: &mut World, input: NativeConfirmationInput) -> WorldError {
    let before = json(world);
    let error = world
        .record_native_confirmation(input)
        .expect_err("input must be rejected");
    assert_eq!(json(world), before, "rejection must not mutate the World");
    assert!(world.native_confirmations().is_empty());
    error
}

#[test]
fn split_target_starts_unconfirmed_and_unreceipted() {
    let fx = split_world();
    let target = &fx.world.institutions().organizations[&TARGET];
    assert!(!target.native_confirmed);
    assert!(fx.world.native_confirmations().is_empty());
    fx.world.validate().unwrap();
}

#[test]
fn confirmed_receipt_sets_native_confirmed_only() {
    let mut fx = split_world();
    let before = fx.world.clone();
    let submitted = input("n-1", WorldConfirmation::Confirmed);
    let receipt = fx
        .world
        .record_native_confirmation(submitted.clone())
        .unwrap();
    assert!(receipt.applied);
    assert_eq!(receipt.sequence, 1);
    assert_eq!(receipt.input, submitted);
    assert_eq!(
        receipt.lifecycle_sequence,
        before.lifecycle_journal().len() as u64
    );
    assert_eq!(receipt.split_receipts, before.split_receipts().len() as u64);
    assert_eq!(receipt.rules_revision, before.rules_revision());
    assert_eq!(
        fx.world.native_confirmations(),
        std::slice::from_ref(&receipt)
    );
    assert!(fx.world.institutions().organizations[&TARGET].native_confirmed);
    fx.world.validate().unwrap();

    let mut paths = changed_paths(&before, &fx.world);
    paths.sort();
    assert_eq!(
        paths,
        vec![
            "/institutions/organizations/40/native_confirmed".to_string(),
            "/native_confirmations".to_string(),
        ]
    );
    assert!(!before.institutions().organizations[&TARGET].native_confirmed);
}

#[test]
fn pending_and_rejected_record_without_effect() {
    for (id, confirmation) in [
        ("p-1", WorldConfirmation::Pending),
        ("r-1", WorldConfirmation::Rejected),
    ] {
        let mut fx = split_world();
        let before = fx.world.clone();
        let receipt = fx
            .world
            .record_native_confirmation(input(id, confirmation))
            .unwrap();
        assert!(!receipt.applied);
        assert_eq!(receipt.sequence, 1);
        assert_eq!(without_store(&fx.world), without_store(&before));
        assert_eq!(
            changed_paths(&before, &fx.world),
            vec!["/native_confirmations"]
        );
        assert!(!fx.world.institutions().organizations[&TARGET].native_confirmed);
        fx.world.validate().unwrap();

        let applied = fx
            .world
            .record_native_confirmation(input("c-1", WorldConfirmation::Confirmed))
            .unwrap();
        assert!(applied.applied);
        assert_eq!(applied.sequence, 2);
        assert!(fx.world.institutions().organizations[&TARGET].native_confirmed);
        fx.world.validate().unwrap();
    }
}

#[test]
fn duplicate_input_idempotent_and_conflicting_rejected() {
    let mut fx = split_world();
    let first = fx
        .world
        .record_native_confirmation(input("n-1", WorldConfirmation::Pending))
        .unwrap();
    let encoded = json(&fx.world);
    let again = fx
        .world
        .record_native_confirmation(input("n-1", WorldConfirmation::Pending))
        .unwrap();
    assert_eq!(again, first);
    assert_eq!(fx.world.native_confirmations().len(), 1);
    assert_eq!(json(&fx.world), encoded);

    let mut changed = input("n-1", WorldConfirmation::Pending);
    changed.proof = "different proof".into();
    assert_eq!(
        fx.world.record_native_confirmation(changed),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(json(&fx.world), encoded);

    let mut flipped = input("n-1", WorldConfirmation::Confirmed);
    flipped.proof = "native projection exists".into();
    assert_eq!(
        fx.world.record_native_confirmation(flipped),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(json(&fx.world), encoded);
}

#[test]
fn rejects_invalid_inputs_with_byte_equal_rollback() {
    let mut cases: Vec<(&str, NativeConfirmationInput, WorldError)> = Vec::new();
    let ok = || input("n-1", WorldConfirmation::Confirmed);
    let mut c = ok();
    c.organization = OrganizationId(99);
    cases.push(("unknown organization", c, WorldError::InvalidReference));
    let mut c = ok();
    c.organization = SRC;
    cases.push((
        "source is not a split target",
        c,
        WorldError::InvalidReference,
    ));
    let mut c = ok();
    c.organization = THIRD;
    cases.push(("bootstrap organization", c, WorldError::InvalidReference));
    for seq in [0, 2] {
        let mut c = ok();
        c.split_sequence = seq;
        cases.push(("wrong split_sequence", c, WorldError::InvalidReference));
    }
    for bad in ["", " ", " padded", "padded ", "ctl\u{7}char", "new\nline"] {
        let mut c = ok();
        c.input_id = bad.into();
        cases.push(("bad input_id", c, WorldError::InvalidObservation));
        let mut c = ok();
        c.source = bad.into();
        cases.push(("bad source", c, WorldError::InvalidObservation));
        let mut c = ok();
        c.proof = bad.into();
        cases.push(("bad proof", c, WorldError::InvalidObservation));
        let mut c = ok();
        c.capability = bad.into();
        cases.push(("bad capability", c, WorldError::InvalidObservation));
    }
    for tick in [4, 6] {
        let mut c = ok();
        c.observed_at = Tick::new(tick);
        cases.push(("observed_at != tick", c, WorldError::InvalidObservation));
    }
    for (name, case, expected) in cases {
        let mut fx = split_world();
        let error = assert_rejected(&mut fx.world, case);
        assert_eq!(error, expected, "case: {name}");
    }

    let mut fx = fixture(LifecycleMode::InternalOnly);
    let req = request(&fx);
    let denied = fx.world.split_organization(req).unwrap();
    assert!(matches!(denied.outcome, SplitOutcome::Denied(_)));
    let before = json(&fx.world);
    assert_eq!(
        fx.world
            .record_native_confirmation(input("n-1", WorldConfirmation::Confirmed)),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(json(&fx.world), before);
    assert!(fx.world.native_confirmations().is_empty());
}

#[test]
fn second_confirmation_of_confirmed_org_rejected() {
    let mut fx = split_world();
    fx.world
        .record_native_confirmation(input("n-1", WorldConfirmation::Confirmed))
        .unwrap();
    let before = json(&fx.world);
    for confirmation in [
        WorldConfirmation::Confirmed,
        WorldConfirmation::Pending,
        WorldConfirmation::Rejected,
    ] {
        assert_eq!(
            fx.world
                .record_native_confirmation(input("n-2", confirmation)),
            Err(WorldError::InvalidReference)
        );
        assert_eq!(json(&fx.world), before);
    }
    assert_eq!(fx.world.native_confirmations().len(), 1);
}

#[test]
fn dissolved_target_cannot_be_confirmed() {
    let mut fx = split_world();
    merge_target_into_third(&mut fx.world);
    assert!(fx.world.institutions().organizations[&TARGET].dissolved);
    let error = assert_rejected(&mut fx.world, input("n-1", WorldConfirmation::Confirmed));
    assert_eq!(error, WorldError::InvalidReference);
}

#[test]
fn confirm_then_merge_keeps_world_valid() {
    let mut fx = split_world();
    let receipt = fx
        .world
        .record_native_confirmation(input("n-1", WorldConfirmation::Confirmed))
        .unwrap();
    merge_target_into_third(&mut fx.world);
    fx.world.validate().unwrap();
    let entry = fx.world.lifecycle_journal().last().unwrap();
    assert!(receipt.lifecycle_sequence < entry.sequence);
    assert!(fx.world.institutions().organizations[&TARGET].dissolved);
    let restored: World = serde_json::from_str(&json(&fx.world)).unwrap();
    assert_eq!(restored, fx.world);
}

#[test]
fn pending_then_later_tick_confirmation() {
    let mut fx = split_world();
    let pending = fx
        .world
        .record_native_confirmation(input("n-1", WorldConfirmation::Pending))
        .unwrap();
    fx.world.set_tick(Tick::new(6)).unwrap();
    let mut later = input("n-2", WorldConfirmation::Confirmed);
    later.observed_at = Tick::new(6);
    let confirmed = fx.world.record_native_confirmation(later).unwrap();
    assert!(!pending.applied);
    assert!(confirmed.applied);
    assert_eq!(confirmed.sequence, 2);
    assert_eq!(fx.world.native_confirmations(), &[pending, confirmed][..]);
    fx.world.validate().unwrap();
    let restored: World = serde_json::from_str(&json(&fx.world)).unwrap();
    assert_eq!(restored, fx.world);
}

#[test]
fn json_roundtrip_with_confirmations_is_equal() {
    let mut fx = split_world();
    fx.world
        .record_native_confirmation(input("n-1", WorldConfirmation::Rejected))
        .unwrap();
    fx.world
        .record_native_confirmation(input("n-2", WorldConfirmation::Confirmed))
        .unwrap();
    let encoded = json(&fx.world);
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored, fx.world);
    assert_eq!(json(&restored), encoded);
}

#[test]
fn legacy_world_json_without_confirmation_store_loads() {
    for world in [split_world().world, dynamic().world] {
        let mut value = serde_json::to_value(&world).unwrap();
        let removed = value
            .as_object_mut()
            .unwrap()
            .remove("native_confirmations");
        assert!(removed.is_some(), "worlds serialize the confirmation store");
        let restored: World = serde_json::from_value(value).unwrap();
        assert_eq!(restored, world);
        assert!(restored.native_confirmations().is_empty());
    }
}

/// Builds a world with the given recorded confirmations, then lets the
/// forgery rewrite the serialized receipts and/or flag before ingress.
fn forged(
    recorded: &[WorldConfirmation],
    flag: Option<bool>,
    mutate: impl FnOnce(&mut Vec<NativeConfirmationReceipt>),
) -> Result<World, serde_json::Error> {
    let mut fx = split_world();
    for (i, confirmation) in recorded.iter().enumerate() {
        fx.world
            .record_native_confirmation(input(&format!("n-{i}"), *confirmation))
            .unwrap();
    }
    let mut value = serde_json::to_value(&fx.world).unwrap();
    let mut receipts: Vec<NativeConfirmationReceipt> =
        serde_json::from_value(value["native_confirmations"].clone()).unwrap();
    mutate(&mut receipts);
    value["native_confirmations"] = serde_json::to_value(receipts).unwrap();
    if let Some(flag) = flag {
        value["institutions"]["organizations"]["40"]["native_confirmed"] = flag.into();
    }
    serde_json::from_value(value)
}

#[test]
fn ingress_rejects_forged_confirmations() {
    use WorldConfirmation::{Confirmed, Pending, Rejected};
    assert!(forged(&[Confirmed], None, |_| {}).is_ok());
    assert!(forged(&[Pending], None, |_| {}).is_ok());
    assert!(forged(&[], None, |_| {}).is_ok());

    let forgeries: Vec<(&str, &[WorldConfirmation], Option<bool>, Forgery)> = vec![
        (
            "flag true without receipt",
            &[],
            Some(true),
            Box::new(|_| {}),
        ),
        (
            "receipt removed while flag true",
            &[Confirmed],
            None,
            Box::new(|r| r.clear()),
        ),
        (
            "flag true with only rejected receipt",
            &[Rejected],
            Some(true),
            Box::new(|_| {}),
        ),
        (
            "flag true with only pending receipt",
            &[Pending],
            Some(true),
            Box::new(|_| {}),
        ),
        (
            "flag false with applied receipt",
            &[Confirmed],
            Some(false),
            Box::new(|_| {}),
        ),
        (
            "applied flipped to false",
            &[Confirmed],
            None,
            Box::new(|r| r[0].applied = false),
        ),
        (
            "applied flipped to true",
            &[Rejected],
            None,
            Box::new(|r| r[0].applied = true),
        ),
        (
            "confirmation changed keeping applied",
            &[Confirmed],
            None,
            Box::new(|r| r[0].input.confirmation = Rejected),
        ),
        (
            "wrong organization",
            &[Confirmed],
            None,
            Box::new(|r| r[0].input.organization = OrganizationId(41)),
        ),
        (
            "wrong split_sequence",
            &[Confirmed],
            None,
            Box::new(|r| r[0].input.split_sequence = 2),
        ),
        (
            "observed_at beyond world tick",
            &[Confirmed],
            None,
            Box::new(|r| r[0].input.observed_at = Tick::new(6)),
        ),
        (
            "duplicated input_id",
            &[Pending],
            None,
            Box::new(|r| {
                let mut copy = r[0].clone();
                copy.sequence = 2;
                r.push(copy);
            }),
        ),
        (
            "gapped sequence",
            &[Confirmed],
            None,
            Box::new(|r| r[0].sequence = 2),
        ),
        (
            "two applied receipts",
            &[Confirmed],
            None,
            Box::new(|r| {
                let mut copy = r[0].clone();
                copy.sequence = 2;
                copy.input.input_id = "other".into();
                r.push(copy);
            }),
        ),
        (
            "lifecycle witness beyond journal",
            &[Confirmed],
            None,
            Box::new(|r| r[0].lifecycle_sequence += 1000),
        ),
        (
            "split receipts witness beyond store",
            &[Confirmed],
            None,
            Box::new(|r| r[0].split_receipts += 1000),
        ),
        (
            "malformed proof",
            &[Confirmed],
            None,
            Box::new(|r| r[0].input.proof = " ".into()),
        ),
    ];
    for (name, recorded, flag, mutate) in forgeries {
        assert!(
            forged(recorded, flag, mutate).is_err(),
            "forgery accepted: {name}"
        );
    }
}

fn forged_world(
    world: &World,
    mutate: impl FnOnce(&mut Vec<NativeConfirmationReceipt>),
) -> Result<World, serde_json::Error> {
    let mut value = serde_json::to_value(world).unwrap();
    let mut receipts: Vec<NativeConfirmationReceipt> =
        serde_json::from_value(value["native_confirmations"].clone()).unwrap();
    mutate(&mut receipts);
    value["native_confirmations"] = serde_json::to_value(receipts).unwrap();
    serde_json::from_value(value)
}

#[test]
fn ingress_rejects_forged_confirmation_windows() {
    let mut fx = split_world();
    fx.world.set_tick(Tick::new(7)).unwrap();
    let mut confirm = input("n-1", WorldConfirmation::Confirmed);
    confirm.observed_at = Tick::new(7);
    fx.world.record_native_confirmation(confirm).unwrap();
    assert!(forged_world(&fx.world, |_| {}).is_ok(), "control must load");

    let forgeries: Vec<(&str, Forgery)> = vec![
        (
            "observed_at before split tick",
            Box::new(|r| r[0].input.observed_at = Tick::new(4)),
        ),
        (
            "rules revision above",
            Box::new(|r| r[0].rules_revision += 1),
        ),
        (
            "rules revision below",
            Box::new(|r| r[0].rules_revision -= 1),
        ),
        (
            "split receipts witness zero",
            Box::new(|r| r[0].split_receipts = 0),
        ),
    ];
    for (name, mutate) in forgeries {
        assert!(
            forged_world(&fx.world, mutate).is_err(),
            "forgery accepted: {name}"
        );
    }

    let mut merge = LifecycleRequest::merge(TARGET, THIRD, THIRD_MEMBER, Tick::new(7));
    merge.source_authorization.actor = LEADER;
    merge.source_authorization.tick = Tick::new(7);
    merge.successor_authorization.tick = Tick::new(7);
    fx.world.merge_organizations(merge).unwrap();
    fx.world.validate().unwrap();
    assert!(forged_world(&fx.world, |_| {}).is_ok(), "merged control");
    let after: Vec<(&str, Forgery)> = vec![
        (
            "receipt claims to follow the dissolution",
            Box::new(|r| r[0].lifecycle_sequence = 1),
        ),
        (
            "split receipts witness zero after merge",
            Box::new(|r| r[0].split_receipts = 0),
        ),
    ];
    for (name, mutate) in after {
        assert!(
            forged_world(&fx.world, mutate).is_err(),
            "forgery accepted: {name}"
        );
    }
}

const GRANDCHILD: OrganizationId = OrganizationId(41);

#[test]
fn chained_split_targets_each_require_their_own_receipt() {
    let mut fx = dynamic();
    let mut first = request(&fx);
    first.members = vec![LEADER, SEL, EXTRA];
    fx.world.split_organization(first).unwrap();
    // Splits create targets without capacity; widen the fixture through
    // ingress so the target can itself be split.
    let mut widened = serde_json::to_value(&fx.world).unwrap();
    widened["institutions"]["organizations"]["40"]["capacities"] =
        serde_json::json!([["operating", 1]]);
    fx.world = serde_json::from_value(widened).unwrap();
    let second = OrganizationSplitRequest {
        source: TARGET,
        target: GRANDCHILD,
        name: "Splinter two".into(),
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
    let receipt = fx.world.split_organization(second).unwrap();
    assert_eq!(receipt.outcome, SplitOutcome::Split);
    assert_eq!(receipt.sequence, 2);
    fx.world.validate().unwrap();

    let mut value = serde_json::to_value(&fx.world).unwrap();
    value["institutions"]["organizations"]["41"]["native_confirmed"] = true.into();
    assert!(
        serde_json::from_value::<World>(value).is_err(),
        "flag on 41 without receipt must be rejected"
    );

    let mut for_41 = input("n-41", WorldConfirmation::Confirmed);
    for_41.organization = GRANDCHILD;
    for_41.split_sequence = 2;
    assert!(fx.world.record_native_confirmation(for_41).unwrap().applied);
    let for_40 = input("n-40", WorldConfirmation::Confirmed);
    assert!(fx.world.record_native_confirmation(for_40).unwrap().applied);
    fx.world.validate().unwrap();
    let orgs = &fx.world.institutions().organizations;
    assert!(orgs[&TARGET].native_confirmed && orgs[&GRANDCHILD].native_confirmed);
    let encoded = json(&fx.world);
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored, fx.world);
    assert_eq!(json(&restored), encoded);
}
