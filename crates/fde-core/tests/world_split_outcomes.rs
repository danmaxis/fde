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
        DowngradeGroup, InternalGroupFormationRequest, LifeChange, LifecyclePolicy,
        OrganizationSplitRequest, SplitDenial, SplitHoldings, SplitOutcome, SplitReceipt,
        StatusObservation, World, WorldError,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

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

type Forgery = Box<dyn FnOnce(&mut Vec<SplitReceipt>)>;

fn t() -> Tick {
    Tick::new(5)
}

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

#[allow(dead_code)]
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
    // Two units so a split can move the minimum and keep the minimum.
    src.capacities.push(("operating".into(), 2));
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

const GID: u64 = 71;
const OTHER_GID: u64 = 72;

fn json(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

fn value(world: &World) -> serde_json::Value {
    serde_json::to_value(world).unwrap()
}

fn without_receipts(world: &World) -> serde_json::Value {
    let mut v = value(world);
    v.as_object_mut().unwrap().remove("split_receipts");
    v
}

/// An Ok recorded denial adds only its receipt and one exact audit event.
/// Err commands keep their existing, unnormalized whole-World equality checks.
fn without_recorded_denial_audit(
    world: &World,
    before: &World,
    receipt: &SplitReceipt,
) -> serde_json::Value {
    let marker = format!(
        "world_split_phase:{}:{}:{}:{}:{}",
        receipt.sequence,
        receipt.lifecycle_sequence,
        receipt.request.source.0,
        receipt.request.target.0,
        receipt.request.tick.get()
    );
    let mut expected_history = before.institutions().history.clone();
    expected_history.push(marker.clone());
    assert_eq!(world.institutions().history, expected_history);
    let mut actual = without_receipts(world);
    assert_eq!(
        actual["institutions"]["history"]
            .as_array_mut()
            .unwrap()
            .pop(),
        Some(serde_json::json!(marker))
    );
    actual
}

fn observe(world: &mut World, subject: PersonId, change: LifeChange, id: &str) {
    world
        .apply_status(StatusObservation {
            input_id: id.into(),
            subject,
            observed_at: t(),
            change,
            source: "host".into(),
            proof: "fixture status".into(),
        })
        .unwrap();
}

fn downgrade() -> Option<DowngradeGroup> {
    Some(DowngradeGroup {
        id: GID,
        name: "Reform caucus".into(),
    })
}

fn assert_attempt_rejected(
    world: &mut World,
    request: OrganizationSplitRequest,
    group: Option<DowngradeGroup>,
) -> WorldError {
    let before = json(world);
    let error = world
        .attempt_split(request, SplitHoldings::default(), group)
        .expect_err("attempt must be rejected");
    assert_eq!(json(world), before, "rejection must not mutate the World");
    assert!(world.split_receipts().is_empty());
    error
}

fn set_minimum(world: &mut World, minimum: u32) {
    let mut policy: LifecyclePolicy = world.lifecycle_policy().clone();
    policy.minimum_support = minimum;
    world.configure_lifecycle(policy).unwrap();
}

#[test]
fn existing_entry_points_unchanged() {
    let mut fixed = fixture(LifecycleMode::Fixed);
    let req = request(&fixed);
    let before = json(&fixed.world);
    assert_eq!(
        fixed.world.split_organization(req).unwrap_err(),
        WorldError::InvalidConfiguration
    );
    assert_eq!(json(&fixed.world), before);

    let mut internal = fixture(LifecycleMode::InternalOnly);
    let req = request(&internal);
    let receipt = internal.world.split_organization(req).unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InternalOnly)
    );
    assert!(internal.world.institutions().internal_groups.is_empty());
}

#[test]
fn fixed_mode_recorded_as_denied() {
    let mut fx = fixture(LifecycleMode::Fixed);
    let before = fx.world.clone();
    let req = request(&fx);
    let receipt = fx
        .world
        .attempt_split(req.clone(), SplitHoldings::default(), None)
        .unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::FixedMode)
    );
    assert_eq!(receipt.sequence, 1);
    assert!(receipt.old_owners.is_empty());
    assert!(receipt.moved_resources.is_empty());
    assert!(receipt.moved_board_weights.is_empty());
    assert!(receipt.moved_assets.is_empty());
    assert_eq!(receipt.moved_capacity, 0);
    assert_eq!(fx.world.split_receipts(), std::slice::from_ref(&receipt));
    assert_eq!(
        without_recorded_denial_audit(&fx.world, &before, &receipt),
        without_receipts(&before)
    );
    fx.world.validate().unwrap();

    let mut with_group = fixture(LifecycleMode::Fixed);
    let before = with_group.world.clone();
    let receipt = with_group
        .world
        .attempt_split(req, SplitHoldings::default(), downgrade())
        .unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::FixedMode)
    );
    assert!(with_group.world.institutions().internal_groups.is_empty());
    assert_eq!(
        without_recorded_denial_audit(&with_group.world, &before, &receipt),
        without_receipts(&before)
    );
}

#[test]
fn internal_only_downgrade_creates_group() {
    let mut fx = fixture(LifecycleMode::InternalOnly);
    let before = fx.world.clone();
    let req = request(&fx);
    let receipt = fx
        .world
        .attempt_split(req.clone(), SplitHoldings::default(), downgrade())
        .unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Downgraded {
            cause: SplitDenial::InternalOnly,
            group_id: GID
        }
    );
    assert!(receipt.old_owners.is_empty());
    assert!(receipt.moved_resources.is_empty());
    assert!(receipt.moved_board_weights.is_empty());
    assert!(receipt.moved_assets.is_empty());
    assert!(receipt.moved_asset_labels.is_empty());
    assert!(receipt.moved_contract_labels.is_empty());
    assert_eq!(receipt.moved_capacity, 0);
    assert_eq!(receipt.source_capacity_before, 0);

    let world = &fx.world;
    let group = &world.institutions().internal_groups[&GID];
    assert_eq!(group.parent, SRC);
    assert_eq!(group.name, "Reform caucus");
    assert_eq!(group.members, req.members);
    let audit = group
        .history
        .iter()
        .find_map(|e| e.strip_prefix("world_internal_group_created:"))
        .expect("World-authored group receipt");
    let group_receipt: serde_json::Value = serde_json::from_str(audit).unwrap();
    assert_eq!(group_receipt["id"], GID);
    assert_eq!(group_receipt["parent"], SRC.0);
    assert_eq!(group_receipt["leader"], LEADER.0);
    assert_eq!(group_receipt["members"], serde_json::json!(req.members));
    assert_eq!(group_receipt["created_at"], serde_json::json!(t()));
    assert_eq!(world.split_receipts(), std::slice::from_ref(&receipt));

    // No membership/account/office/asset change.
    assert_eq!(world.economy(), before.economy());
    assert_eq!(world.people(), before.people());
    assert_eq!(world.justice(), before.justice());
    assert_eq!(world.assets(), before.assets());
    assert_eq!(
        world.institutions().organizations,
        before.institutions().organizations
    );
    assert!(!world.institutions().organizations.contains_key(&TARGET));
    world.validate().unwrap();
    let restored: World = serde_json::from_str(&json(world)).unwrap();
    assert_eq!(&restored, world);
}

#[test]
fn internal_only_without_downgrade_denied() {
    let mut fx = fixture(LifecycleMode::InternalOnly);
    let before = fx.world.clone();
    let req = request(&fx);
    let receipt = fx
        .world
        .attempt_split(req, SplitHoldings::default(), None)
        .unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InternalOnly)
    );
    assert!(fx.world.institutions().internal_groups.is_empty());
    assert_eq!(
        without_recorded_denial_audit(&fx.world, &before, &receipt),
        without_receipts(&before)
    );
}

#[test]
fn insufficient_support_recorded() {
    let mut fx = dynamic();
    set_minimum(&mut fx.world, 51);
    let before = fx.world.clone();
    let req = request(&fx);
    let receipt = fx
        .world
        .attempt_split(req.clone(), SplitHoldings::default(), downgrade())
        .unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InsufficientSupport)
    );
    assert_eq!(receipt.support, 50);
    assert_eq!(receipt.minimum_support, 51);
    assert!(receipt.old_owners.is_empty());
    assert!(receipt.moved_resources.is_empty());
    assert!(fx.world.institutions().internal_groups.is_empty());
    assert_eq!(
        without_recorded_denial_audit(&fx.world, &before, &receipt),
        without_receipts(&before)
    );
    fx.world.validate().unwrap();
    let restored: World = serde_json::from_str(&json(&fx.world)).unwrap();
    assert_eq!(restored, fx.world);

    let mut exact = dynamic();
    set_minimum(&mut exact.world, 50);
    let receipt = exact
        .world
        .attempt_split(req, SplitHoldings::default(), None)
        .unwrap();
    assert_eq!(receipt.outcome, SplitOutcome::Split);
    assert!(
        exact
            .world
            .institutions()
            .organizations
            .contains_key(&TARGET)
    );
}

#[test]
fn hard_errors_remain_errors() {
    type Edit = Box<dyn Fn(&mut OrganizationSplitRequest)>;
    let cases: Vec<(&str, Edit)> = vec![
        (
            "tick mismatch",
            Box::new(|r| {
                r.tick = Tick::new(6);
                r.authorization.tick = Tick::new(6);
            }),
        ),
        (
            "unsorted members",
            Box::new(|r| r.members = vec![SEL, LEADER]),
        ),
        (
            "foreign account",
            Box::new(|r| r.accounts = vec![AccountId(4)]),
        ),
        (
            "governance denied actor",
            Box::new(|r| r.authorization.actor = THIRD_MEMBER),
        ),
    ];
    for mode in [
        LifecycleMode::Dynamic,
        LifecycleMode::Fixed,
        LifecycleMode::InternalOnly,
    ] {
        for (name, edit) in &cases {
            let mut fx = fixture(mode);
            let mut req = request(&fx);
            edit(&mut req);
            if *name == "foreign account" {
                req.accounts = vec![fx.a_third];
            }
            let before = json(&fx.world);
            let error = fx
                .world
                .attempt_split(req.clone(), SplitHoldings::default(), downgrade());
            assert!(error.is_err(), "{name} in {mode:?} must be an error");
            assert_eq!(json(&fx.world), before, "{name} in {mode:?} mutated");
            assert!(fx.world.split_receipts().is_empty());
        }
        let mut fx = fixture(mode);
        observe(&mut fx.world, LEADER, LifeChange::Dead, "leader-dead");
        let req = request(&fx);
        assert_attempt_rejected(&mut fx.world, req, downgrade());
    }
}

#[test]
fn downgrade_group_errors_are_atomic() {
    let mut fx = fixture(LifecycleMode::InternalOnly);
    let req = request(&fx);
    fx.world
        .create_internal_group(InternalGroupFormationRequest {
            parent: SRC,
            id: GID,
            name: "Existing".into(),
            leader: LEADER,
            members: vec![LEADER, SEL],
            authorization: req.authorization.clone(),
            tick: t(),
        })
        .unwrap();
    let before = json(&fx.world);
    let error = fx
        .world
        .attempt_split(req.clone(), SplitHoldings::default(), downgrade());
    assert!(error.is_err(), "duplicate group id");
    assert_eq!(json(&fx.world), before);
    assert!(fx.world.split_receipts().is_empty());

    for name in ["", "  ", " padded", "padded ", "bad\nname"] {
        let group = Some(DowngradeGroup {
            id: OTHER_GID,
            name: name.into(),
        });
        let before = json(&fx.world);
        let error = fx
            .world
            .attempt_split(req.clone(), SplitHoldings::default(), group);
        assert!(error.is_err(), "name {name:?} accepted");
        assert_eq!(json(&fx.world), before);
        assert!(fx.world.split_receipts().is_empty());
    }
}

#[test]
fn dynamic_attempt_equals_plain_split() {
    let mut a = dynamic();
    let mut b = dynamic();
    let req = request(&a);
    let holdings = SplitHoldings {
        operating_capacity: 1,
        ..SplitHoldings::default()
    };
    let attempted = a
        .world
        .attempt_split(req.clone(), holdings.clone(), downgrade())
        .unwrap();
    let plain = b
        .world
        .split_organization_with_holdings(req, holdings)
        .unwrap();
    assert_eq!(attempted.outcome, SplitOutcome::Split);
    assert_eq!(attempted, plain);
    assert_eq!(json(&a.world), json(&b.world));
    assert!(a.world.institutions().internal_groups.is_empty());
}

fn downgraded_world() -> World {
    let mut fx = fixture(LifecycleMode::InternalOnly);
    let req = request(&fx);
    fx.world
        .create_internal_group(InternalGroupFormationRequest {
            parent: SRC,
            id: OTHER_GID,
            name: "Other".into(),
            leader: LEADER,
            members: vec![LEADER, EXTRA],
            authorization: req.authorization.clone(),
            tick: t(),
        })
        .unwrap();
    fx.world
        .attempt_split(req, SplitHoldings::default(), downgrade())
        .unwrap();
    fx.world
}

fn forge(world: &World, mutate: Forgery) -> Result<World, serde_json::Error> {
    let mut v = value(world);
    let mut receipts: Vec<SplitReceipt> =
        serde_json::from_value(v["split_receipts"].clone()).unwrap();
    mutate(&mut receipts);
    v["split_receipts"] = serde_json::to_value(receipts).unwrap();
    serde_json::from_value(v)
}

#[test]
fn ingress_rejects_forged_outcomes() {
    // Controls load for every outcome kind.
    let downgraded = downgraded_world();
    assert!(forge(&downgraded, Box::new(|_| {})).is_ok());
    let mut fixed = fixture(LifecycleMode::Fixed);
    let req = request(&fixed);
    fixed
        .world
        .attempt_split(req.clone(), SplitHoldings::default(), None)
        .unwrap();
    assert!(forge(&fixed.world, Box::new(|_| {})).is_ok());
    let mut low = dynamic();
    set_minimum(&mut low.world, 51);
    low.world
        .attempt_split(req.clone(), SplitHoldings::default(), None)
        .unwrap();
    assert!(forge(&low.world, Box::new(|_| {})).is_ok());

    // Split -> Denied(InsufficientSupport) although support met the minimum.
    let mut split = dynamic();
    split
        .world
        .attempt_split(req.clone(), SplitHoldings::default(), None)
        .unwrap();
    assert!(forge(&split.world, Box::new(|_| {})).is_ok());
    assert!(
        forge(
            &split.world,
            Box::new(|r| r[0].outcome = SplitOutcome::Denied(SplitDenial::InsufficientSupport))
        )
        .is_err(),
        "InsufficientSupport with met minimum"
    );
    // Denied with a recorded minimum lowered below the support.
    assert!(
        forge(&low.world, Box::new(|r| r[0].minimum_support = 50)).is_err(),
        "lowered recorded minimum"
    );
    // Cause changed after the fact on a real denial.
    assert!(
        forge(
            &low.world,
            Box::new(|r| r[0].outcome = SplitOutcome::Denied(SplitDenial::FixedMode))
        )
        .is_err(),
        "cause changed to FixedMode on Dynamic"
    );
    assert!(
        forge(
            &fixed.world,
            Box::new(|r| r[0].outcome = SplitOutcome::Denied(SplitDenial::InternalOnly))
        )
        .is_err(),
        "cause InternalOnly on Fixed source"
    );
    assert!(
        forge(
            &fixed.world,
            Box::new(|r| r[0].outcome = SplitOutcome::Denied(SplitDenial::InsufficientSupport))
        )
        .is_err(),
        "cause InsufficientSupport on Fixed source"
    );

    // Downgraded group pointers.
    let bad_group = |group_id: u64| -> Forgery {
        Box::new(move |r| {
            r[0].outcome = SplitOutcome::Downgraded {
                cause: SplitDenial::InternalOnly,
                group_id,
            }
        })
    };
    assert!(
        forge(&downgraded, bad_group(9999)).is_err(),
        "missing group"
    );
    assert!(
        forge(&downgraded, bad_group(OTHER_GID)).is_err(),
        "different group"
    );
    // Downgraded on a Dynamic source / wrong cause.
    assert!(
        forge(
            &downgraded,
            Box::new(|r| r[0].outcome = SplitOutcome::Downgraded {
                cause: SplitDenial::FixedMode,
                group_id: GID
            })
        )
        .is_err(),
        "wrong downgrade cause"
    );

    // Group members differ from the split request.
    let mut v = value(&downgraded);
    v["institutions"]["internal_groups"][GID.to_string()]["members"] =
        serde_json::json!([LEADER.0, EXTRA.0]);
    assert!(
        serde_json::from_value::<World>(v).is_err(),
        "group members differ"
    );

    // Denied -> Downgraded without any group.
    let mut internal = fixture(LifecycleMode::InternalOnly);
    let req = request(&internal);
    internal
        .world
        .attempt_split(req, SplitHoldings::default(), None)
        .unwrap();
    assert!(forge(&internal.world, Box::new(|_| {})).is_ok());
    assert!(
        forge(&internal.world, bad_group(GID)).is_err(),
        "Denied -> Downgraded without group"
    );
}

#[test]
fn json_roundtrip_and_legacy() {
    let worlds = {
        let downgraded = downgraded_world();
        let mut fixed = fixture(LifecycleMode::Fixed);
        let req = request(&fixed);
        fixed
            .world
            .attempt_split(req.clone(), SplitHoldings::default(), None)
            .unwrap();
        let mut low = dynamic();
        set_minimum(&mut low.world, 51);
        low.world
            .attempt_split(req, SplitHoldings::default(), None)
            .unwrap();
        vec![downgraded, fixed.world, low.world]
    };
    for world in worlds {
        let encoded = json(&world);
        let restored: World = serde_json::from_str(&encoded).unwrap();
        assert_eq!(restored, world);
        assert_eq!(json(&restored), encoded);
    }

    // Legacy receipts (existing variants) keep loading.
    let mut legacy = fixture(LifecycleMode::InternalOnly);
    let req = request(&legacy);
    legacy.world.split_organization(req).unwrap();
    let encoded = json(&legacy.world);
    assert!(encoded.contains("\"denied\":\"internal_only\""));
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored, legacy.world);
    let mut split = dynamic();
    let req = request(&split);
    split.world.split_organization(req).unwrap();
    let restored: World = serde_json::from_str(&json(&split.world)).unwrap();
    assert_eq!(restored, split.world);
}
