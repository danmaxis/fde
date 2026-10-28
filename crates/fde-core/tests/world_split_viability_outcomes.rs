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
        DowngradeGroup, LifecyclePolicy, LifecycleRequest, OrganizationSplitRequest, SplitDenial,
        SplitHoldings, SplitOutcome, SplitReceipt, World, WorldError,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const SRC: OrganizationId = OrganizationId(10);
const THIRD: OrganizationId = OrganizationId(30);
const TARGET2: OrganizationId = OrganizationId(41);
const TARGET: OrganizationId = OrganizationId(40);
const LEADER: PersonId = PersonId(1);
const SEL: PersonId = PersonId(2);
const RET: PersonId = PersonId(3);
const RET2: PersonId = PersonId(4);
const THIRD_MEMBER: PersonId = PersonId(5);
const EXTRA: PersonId = PersonId(6);
const SEL_OFFICE: OfficeId = OfficeId(1);
const RET_OFFICE: OfficeId = OfficeId(2);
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
    fixture_with(mode, 2, 0)
}

/// Source operating capacity `cap`; `reserved` scaled credits reserved on the
/// selected account (at Tick::ZERO).
fn fixture_with(mode: LifecycleMode, cap: u64, reserved: i64) -> Fx {
    let governance = GovernancePolicy::Decentralized { local_limit: 10 };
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

    if reserved > 0 {
        economy
            .reserve(
                a_sel,
                CREDITS,
                q(reserved),
                "fixture reservation",
                Tick::ZERO,
            )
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

fn value(world: &World) -> serde_json::Value {
    serde_json::to_value(world).unwrap()
}

fn policy(
    minimum_support: u32,
    minimum_capacity: u64,
    required: &[(ResourceId, i64)],
) -> LifecyclePolicy {
    LifecyclePolicy {
        minimum_support,
        minimum_operating_capacity: minimum_capacity,
        required_available: required.iter().map(|(r, n)| (*r, q(*n))).collect(),
        ..LifecyclePolicy::default()
    }
}

fn configure(world: &mut World, policy: LifecyclePolicy) {
    world.configure_lifecycle(policy).unwrap();
}

fn holdings(capacity: u64) -> SplitHoldings {
    SplitHoldings {
        operating_capacity: capacity,
        ..SplitHoldings::default()
    }
}

/// Dynamic world with 25 credits on the selected account, 10 reserved, so 15
/// are available; the policy requires 20 available credits.
fn short_resources() -> Fx {
    let mut fx = fixture_with(LifecycleMode::Dynamic, 2, 10);
    configure(&mut fx.world, policy(0, 1, &[(CREDITS, 20)]));
    fx
}

fn assert_nothing_moved(fx: &Fx, before: &World, receipt: &SplitReceipt) {
    assert!(receipt.old_owners.is_empty());
    assert!(receipt.moved_resources.is_empty());
    assert!(receipt.moved_board_weights.is_empty());
    assert!(receipt.moved_assets.is_empty());
    assert!(receipt.moved_asset_labels.is_empty());
    assert!(receipt.moved_contract_labels.is_empty());
    assert_eq!(receipt.moved_capacity, 0);
    // Recorded Denied is Ok: its receipt and one exact audit event are allowed.
    // The Err-command helper below still compares the entire unchanged World.
    let marker = format!(
        "world_split_phase:{}:{}:{}:{}:{}",
        receipt.sequence,
        receipt.lifecycle_sequence,
        receipt.request.source.0,
        receipt.request.target.0,
        receipt.request.tick.get()
    );
    let before_history = &before.institutions().history;
    let actual_history = &fx.world.institutions().history;
    assert_eq!(actual_history.len(), before_history.len() + 1);
    assert_eq!(&actual_history[..before_history.len()], before_history);
    let mut expected_history = before_history.clone();
    expected_history.push(marker.clone());
    assert_eq!(actual_history, &expected_history);
    let mut after = value(&fx.world);
    let mut prior = value(before);
    after.as_object_mut().unwrap().remove("split_receipts");
    prior.as_object_mut().unwrap().remove("split_receipts");
    assert_eq!(
        after["institutions"]["history"]
            .as_array_mut()
            .unwrap()
            .pop(),
        Some(serde_json::json!(marker))
    );
    assert_eq!(
        after, prior,
        "only the receipt and its exact audit marker may be added"
    );
    assert_eq!(
        fx.world.economy().account(fx.a_sel).unwrap().owner,
        AccountOwner::Organization(SRC)
    );
    assert!(!fx.world.institutions().organizations.contains_key(&TARGET));
    assert_eq!(
        fx.world.split_receipts().len(),
        before.split_receipts().len() + 1
    );
    fx.world.validate().unwrap();
    let encoded = json(&fx.world);
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored, fx.world);
    assert_eq!(json(&restored), encoded);
}

fn assert_legacy_err_byte_equal(fx: &Fx, holdings: SplitHoldings) {
    let mut world = fx.world.clone();
    let before = json(&world);
    let error = world
        .split_organization_with_holdings(request(fx), holdings)
        .expect_err("legacy entry must stay an error");
    assert_eq!(error, WorldError::InvalidConfiguration);
    assert_eq!(json(&world), before, "legacy rejection must not mutate");
}

type RequestMutation = Box<dyn Fn(&mut OrganizationSplitRequest, &Fx)>;

#[test]
fn insufficient_available_resources_recorded() {
    let mut fx = short_resources();
    let before = fx.world.clone();
    let req = request(&fx);
    assert_legacy_err_byte_equal(&fx, holdings(1));
    let receipt = fx
        .world
        .attempt_split(req.clone(), holdings(1), None)
        .unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InsufficientResources)
    );
    assert_eq!(receipt.sequence, 1);
    assert_eq!(receipt.requested_capacity, 1);
    assert_eq!(fx.world.split_receipts(), std::slice::from_ref(&receipt));
    assert_nothing_moved(&fx, &before, &receipt);
    // Atomic with a downgrade group request too: no group is created.
    let mut with_group = short_resources();
    let group = Some(DowngradeGroup {
        id: 71,
        name: "Reform caucus".into(),
    });
    let receipt = with_group
        .world
        .attempt_split(req, holdings(1), group)
        .unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InsufficientResources)
    );
    assert!(with_group.world.institutions().internal_groups.is_empty());

    // Control: exactly the required available amount proceeds.
    let mut ok = fixture_with(LifecycleMode::Dynamic, 2, 10);
    configure(&mut ok.world, policy(0, 1, &[(CREDITS, 15)]));
    let req = request(&ok);
    let receipt = ok.world.attempt_split(req, holdings(1), None).unwrap();
    assert_eq!(receipt.outcome, SplitOutcome::Split);
}

#[test]
fn insufficient_capacity_recorded() {
    // (name, source capacity, minimum, requested)
    let cases = [
        ("requested below minimum", 4_u64, 2_u64, 1_u64),
        ("remainder below minimum", 2, 1, 2),
        ("exceeds source capacity", 2, 1, 3),
    ];
    for (name, cap, minimum, requested) in cases {
        let mut fx = fixture_with(LifecycleMode::Dynamic, cap, 0);
        configure(&mut fx.world, policy(0, minimum, &[]));
        let before = fx.world.clone();
        let req = request(&fx);
        assert_legacy_err_byte_equal(&fx, holdings(requested));
        let receipt = fx
            .world
            .attempt_split(req, holdings(requested), None)
            .unwrap();
        assert_eq!(
            receipt.outcome,
            SplitOutcome::Denied(SplitDenial::InsufficientCapacity),
            "{name}"
        );
        assert_eq!(receipt.requested_capacity, requested, "{name}");
        assert_eq!(receipt.source_capacity_before, cap, "{name}");
        assert_nothing_moved(&fx, &before, &receipt);
    }
    // Source capacity itself below the policy minimum.
    let mut fx = fixture_with(LifecycleMode::Dynamic, 2, 0);
    configure(&mut fx.world, policy(0, 3, &[]));
    let before = fx.world.clone();
    let req = request(&fx);
    let receipt = fx.world.attempt_split(req, holdings(0), None).unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InsufficientCapacity)
    );
    assert_eq!(receipt.requested_capacity, 0);
    assert_eq!(receipt.source_capacity_before, 2);
    assert_nothing_moved(&fx, &before, &receipt);
}

#[test]
fn cause_ordering() {
    // Fixed beats capacity and resources.
    let mut fx = fixture_with(LifecycleMode::Fixed, 2, 10);
    configure(&mut fx.world, policy(0, 2, &[(CREDITS, 20)]));
    let req = request(&fx);
    let receipt = fx.world.attempt_split(req, holdings(1), None).unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::FixedMode)
    );

    // InsufficientSupport beats capacity (and resources).
    let mut fx = fixture_with(LifecycleMode::Dynamic, 2, 10);
    configure(&mut fx.world, policy(51, 2, &[(CREDITS, 20)]));
    let req = request(&fx);
    let receipt = fx.world.attempt_split(req, holdings(1), None).unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InsufficientSupport)
    );

    // Capacity beats resources.
    let mut fx = fixture_with(LifecycleMode::Dynamic, 2, 10);
    configure(&mut fx.world, policy(0, 2, &[(CREDITS, 20)]));
    let req = request(&fx);
    let receipt = fx.world.attempt_split(req, holdings(1), None).unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InsufficientCapacity)
    );
}

#[test]
fn successful_splits_record_requested_capacity() {
    let mut a = dynamic();
    let mut b = dynamic();
    let req = request(&a);
    let attempted = a
        .world
        .attempt_split(req.clone(), holdings(1), None)
        .unwrap();
    let plain = b
        .world
        .split_organization_with_holdings(req, holdings(1))
        .unwrap();
    assert_eq!(attempted.outcome, SplitOutcome::Split);
    assert_eq!(attempted.requested_capacity, 1);
    assert_eq!(attempted.moved_capacity, 1);
    assert_eq!(plain.requested_capacity, 1);
    assert_eq!(plain.moved_capacity, 1);
    assert_eq!(attempted, plain);
    assert_eq!(json(&a.world), json(&b.world));
}

#[test]
fn hard_errors_stay_errors_in_attempt_mode() {
    let cases: Vec<(&str, RequestMutation)> = vec![
        (
            "unknown account",
            Box::new(|r, _| r.accounts = vec![AccountId(999)]),
        ),
        (
            "account not owned by source",
            Box::new(|r, fx| r.accounts = vec![fx.a_third]),
        ),
    ];
    for (name, edit) in &cases {
        // Make the viability shortfalls present too, so errors cannot be masked.
        let mut fx = short_resources();
        let mut req = request(&fx);
        edit(&mut req, &fx);
        let before = json(&fx.world);
        let result = fx.world.attempt_split(req, holdings(1), None);
        assert!(result.is_err(), "{name} must be an error");
        assert_eq!(json(&fx.world), before, "{name} mutated the World");
        assert!(fx.world.split_receipts().is_empty());
    }
}

fn forge(world: &World, mutate: Forgery) -> Result<World, serde_json::Error> {
    let mut v = value(world);
    let mut receipts: Vec<SplitReceipt> =
        serde_json::from_value(v["split_receipts"].clone()).unwrap();
    mutate(&mut receipts);
    v["split_receipts"] = serde_json::to_value(receipts).unwrap();
    serde_json::from_value(v)
}

fn capacity_denied(cap: u64, minimum: u64, requested: u64) -> World {
    let mut fx = fixture_with(LifecycleMode::Dynamic, cap, 0);
    configure(&mut fx.world, policy(0, minimum, &[]));
    let req = request(&fx);
    fx.world
        .attempt_split(req, holdings(requested), None)
        .unwrap();
    fx.world
}

#[test]
fn ingress_rejects_forged_viability_denials() {
    // Controls load.
    let resources = short_resources();
    let mut resources_world = resources.world.clone();
    let req = request(&resources);
    resources_world
        .attempt_split(req.clone(), holdings(1), None)
        .unwrap();
    assert!(forge(&resources_world, Box::new(|_| {})).is_ok());
    let capacity = capacity_denied(2, 1, 3);
    assert!(forge(&capacity, Box::new(|_| {})).is_ok());

    // Real support denial with sufficient available resources -> resources.
    let mut support = fixture_with(LifecycleMode::Dynamic, 2, 0);
    configure(&mut support.world, policy(51, 1, &[(CREDITS, 10)]));
    support
        .world
        .attempt_split(req.clone(), holdings(1), None)
        .unwrap();
    assert!(forge(&support.world, Box::new(|_| {})).is_ok());
    assert!(
        forge(
            &support.world,
            Box::new(|r| r[0].outcome = SplitOutcome::Denied(SplitDenial::InsufficientResources))
        )
        .is_err(),
        "InsufficientResources although available balances suffice"
    );
    // Real Fixed denial relabelled as resources.
    let mut fixed = fixture_with(LifecycleMode::Fixed, 2, 0);
    fixed
        .world
        .attempt_split(req.clone(), holdings(1), None)
        .unwrap();
    assert!(
        forge(
            &fixed.world,
            Box::new(|r| r[0].outcome = SplitOutcome::Denied(SplitDenial::InsufficientResources))
        )
        .is_err(),
        "InsufficientResources on a Fixed source"
    );
    // Real resources denial relabelled as capacity: numbers satisfy the minimum.
    assert!(
        forge(
            &resources_world,
            Box::new(|r| r[0].outcome = SplitOutcome::Denied(SplitDenial::InsufficientCapacity))
        )
        .is_err(),
        "InsufficientCapacity although capacity numbers satisfy the minimum"
    );
    // Real capacity denial with a requested capacity that satisfies the minimum.
    assert!(
        forge(&capacity, Box::new(|r| r[0].requested_capacity = 1)).is_err(),
        "requested capacity changed to a satisfying value"
    );
    // Forged source_capacity_before (still derivable as a denial).
    assert!(
        forge(&capacity, Box::new(|r| r[0].source_capacity_before = 1)).is_err(),
        "source_capacity_before differs from the tracked chain"
    );
    assert!(
        forge(&capacity, Box::new(|r| r[0].source_capacity_before = 5)).is_err(),
        "source_capacity_before inflated to satisfy the minimum"
    );
    // Denial with moved stock.
    assert!(
        forge(
            &resources_world,
            Box::new(|r| r[0].moved_resources = vec![(CREDITS, q(1))])
        )
        .is_err(),
        "denial with nonempty moved_resources"
    );
    assert!(
        forge(
            &capacity,
            Box::new(|r| r[0].moved_resources = vec![(CREDITS, q(1))])
        )
        .is_err(),
        "capacity denial with nonempty moved_resources"
    );

    // Applied split: requested_capacity must match moved_capacity.
    let mut split = dynamic();
    let req = request(&split);
    split.world.attempt_split(req, holdings(1), None).unwrap();
    assert!(forge(&split.world, Box::new(|_| {})).is_ok());
    assert!(
        forge(&split.world, Box::new(|r| r[0].requested_capacity = 2)).is_err(),
        "requested_capacity changed on an applied split"
    );
}

fn strip_requested(world: &World) -> serde_json::Value {
    let mut v = value(world);
    for receipt in v["split_receipts"].as_array_mut().unwrap() {
        let object = receipt.as_object_mut().unwrap();
        assert!(
            object.remove("requested_capacity").is_some(),
            "requested_capacity must always be serialized"
        );
    }
    v
}

#[test]
fn legacy_receipts_without_requested_capacity_load() {
    let mut internal = fixture(LifecycleMode::InternalOnly);
    let req = request(&internal);
    internal.world.split_organization(req).unwrap();
    let mut split = dynamic();
    let req = request(&split);
    split.world.split_organization(req).unwrap();
    let mut with_capacity = dynamic();
    let req = request(&with_capacity);
    with_capacity
        .world
        .split_organization_with_holdings(req, holdings(1))
        .unwrap();
    for (name, world) in [
        ("denied internal_only", &internal.world),
        ("split without capacity", &split.world),
        ("split with moved capacity", &with_capacity.world),
    ] {
        let legacy = strip_requested(world);
        let restored: World = serde_json::from_value(legacy)
            .unwrap_or_else(|e| panic!("{name}: legacy receipt must load: {e}"));
        restored.validate().unwrap();
        let reencoded = serde_json::to_value(&restored).unwrap();
        for receipt in reencoded["split_receipts"].as_array().unwrap() {
            assert!(receipt.get("requested_capacity").is_some(), "{name}");
        }
        let again: World = serde_json::from_value(reencoded).unwrap();
        assert_eq!(again, restored, "{name}");
    }
}

#[test]
fn ingress_rejects_resource_denial_naming_foreign_account() {
    let mut fx = short_resources();
    let req = request(&fx);
    fx.world.attempt_split(req, holdings(1), None).unwrap();
    assert!(forge(&fx.world, Box::new(|_| {})).is_ok());

    let poor_person = fx.a_person;
    let foreign_org = fx.a_third;
    let replacements = [
        ("person-owned poor account", poor_person),
        ("nonexistent account", AccountId(999)),
        ("account owned by another organization", foreign_org),
    ];
    let mut accepted = Vec::new();
    for (name, account) in replacements {
        let result = forge(
            &fx.world,
            Box::new(move |r| r[0].request.accounts = vec![account]),
        );
        if result.is_ok() {
            accepted.push(name);
        }
    }
    assert!(accepted.is_empty(), "forgeries accepted: {accepted:?}");
}

fn assert_roundtrip(world: &World, name: &str) {
    world
        .validate()
        .unwrap_or_else(|e| panic!("{name}: validate: {e:?}"));
    let encoded = json(world);
    let restored: World =
        serde_json::from_str(&encoded).unwrap_or_else(|e| panic!("{name}: reload failed: {e}"));
    assert_eq!(&restored, world, "{name}");
    assert_eq!(json(&restored), encoded, "{name}");
}

fn lifecycle_request(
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

fn capacity_denial_world() -> Fx {
    let mut fx = fixture_with(LifecycleMode::Dynamic, 2, 0);
    configure(&mut fx.world, policy(0, 1, &[]));
    let req = request(&fx);
    let receipt = fx.world.attempt_split(req, holdings(3), None).unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InsufficientCapacity)
    );
    fx
}

#[test]
fn capacity_denial_survives_later_transforms() {
    // (A) capacity denial, then THIRD merges into SRC.
    let mut a = capacity_denial_world();
    a.world
        .merge_organizations(lifecycle_request(THIRD, SRC, THIRD_MEMBER, RET, false))
        .expect("merge THIRD into SRC");
    assert_roundtrip(&a.world, "A");

    // (B) capacity denial, then SRC dissolves into THIRD.
    let mut b = capacity_denial_world();
    b.world
        .dissolve_organization(lifecycle_request(SRC, THIRD, RET, THIRD_MEMBER, true))
        .expect("dissolve SRC into THIRD");
    assert_roundtrip(&b.world, "B");

    // (D) applied capacity-moving split (3 -> 2), then a same-tick denial
    // whose source_capacity_before is the post-split value.
    let mut d = fixture_with(LifecycleMode::Dynamic, 3, 0);
    configure(&mut d.world, policy(0, 1, &[]));
    let req = request(&d);
    let applied = d.world.attempt_split(req, holdings(1), None).unwrap();
    assert_eq!(applied.outcome, SplitOutcome::Split);
    assert_eq!(applied.source_capacity_before, 3);
    let mut second = request(&d);
    second.target = TARGET2;
    second.leader = EXTRA;
    second.members = vec![RET2, EXTRA];
    second.accounts = vec![d.a_ret];
    second.offices = vec![];
    let denied = d.world.attempt_split(second, holdings(2), None).unwrap();
    assert_eq!(
        denied.outcome,
        SplitOutcome::Denied(SplitDenial::InsufficientCapacity)
    );
    assert_eq!(denied.source_capacity_before, 2);
    assert_roundtrip(&d.world, "D");
}
