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
        InternalGroupFormationRequest, LifeChange, LifecyclePolicy, LifecycleRequest,
        OrganizationSplitRequest, SplitDenial, SplitOutcome, SplitReceipt, StatusObservation,
        World, WorldError,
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

type RequestEdit = Box<dyn Fn(&mut OrganizationSplitRequest)>;
type ReceiptForgery = Box<dyn FnOnce(&mut Vec<SplitReceipt>, &Fx)>;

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

fn totals(world: &World) -> BTreeMap<ResourceId, i64> {
    let mut sums = BTreeMap::new();
    for account in world.economy().accounts.values() {
        for (resource, balance) in &account.balances {
            let sum: i64 = [
                balance.available,
                balance.reserved,
                balance.in_transit,
                balance.inaccessible,
            ]
            .iter()
            .map(|quantity| quantity.scaled())
            .sum();
            *sums.entry(*resource).or_insert(0) += sum;
        }
    }
    sums
}

fn assert_rejected(world: &mut World, request: OrganizationSplitRequest) -> WorldError {
    let before = json(world);
    let error = world
        .split_organization(request)
        .expect_err("request must be rejected");
    assert_eq!(json(world), before, "rejection must not mutate the World");
    assert!(world.split_receipts().is_empty());
    error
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

fn active_members(world: &World, org: OrganizationId) -> BTreeSet<PersonId> {
    world.institutions().organizations[&org]
        .members
        .iter()
        .filter(|m| m.left.is_none())
        .map(|m| m.person)
        .collect()
}

#[test]
fn fixture_validates_before_any_split() {
    let fx = dynamic();
    fx.world.validate().unwrap();
    assert!(fx.world.split_receipts().is_empty());
    assert_eq!(fx.world.tick(), t());
}

#[test]
fn dynamic_split_moves_accounts_members_and_conserves_economy() {
    let mut fx = dynamic();
    let before = fx.world.clone();
    let before_totals = totals(&before);
    let request = request(&fx);
    let receipt = fx.world.split_organization(request).unwrap();
    let world = &fx.world;

    assert_eq!(receipt.outcome, SplitOutcome::Split);
    assert_eq!(receipt.sequence, 1);
    assert!(receipt.native_projection_pending);
    assert!(receipt.authorization.allowed);
    assert_eq!(receipt.support, 50);
    assert_eq!(
        receipt.minimum_support,
        before.lifecycle_policy().minimum_support
    );
    let target = &world.institutions().organizations[&TARGET];
    assert_eq!(target.lifecycle_mode, LifecycleMode::Dynamic);
    assert!(!target.native_confirmed);
    assert!(!target.dissolved);
    assert_eq!(target.name, "Splinter");

    assert_eq!(totals(world), before_totals);
    assert_eq!(world.economy().ledger, before.economy().ledger);
    for (id, account) in &before.economy().accounts {
        assert_eq!(
            world.economy().accounts[id].balances,
            account.balances,
            "balances unchanged for {id:?}"
        );
    }

    let history_before = before.economy().ownership_history(fx.a_sel).unwrap();
    let history_after = world.economy().ownership_history(fx.a_sel).unwrap();
    assert_eq!(history_after.len(), history_before.len() + 1);
    assert_eq!(&history_after[..history_before.len()], history_before);
    let event = history_after.last().unwrap();
    assert_eq!(event.cause, "world_split");
    assert_eq!(event.previous_owner, Some(AccountOwner::Organization(SRC)));
    assert_eq!(event.new_owner, AccountOwner::Organization(TARGET));
    assert_eq!(event.tick, t());
    assert_eq!(event.ledger_boundary.0, receipt.ledger_boundary);
    assert_eq!(
        world.economy().accounts[&fx.a_sel].owner,
        AccountOwner::Organization(TARGET)
    );
    for untouched in [fx.a_ret, fx.a_person, fx.a_third] {
        assert_eq!(
            world.economy().accounts[&untouched],
            before.economy().accounts[&untouched]
        );
        assert_eq!(
            world.economy().ownership_history(untouched).unwrap(),
            before.economy().ownership_history(untouched).unwrap()
        );
    }

    assert_eq!(
        receipt.old_owners,
        vec![(fx.a_sel, AccountOwner::Organization(SRC))]
    );
    assert_eq!(
        receipt.moved_resources,
        vec![(CREDITS, q(25)), (GOODS, q(4))]
    );
    assert_eq!(world.split_receipts(), std::slice::from_ref(&receipt));
    assert_eq!(target.resources, receipt.moved_resources);
    world.validate().unwrap();
}

#[test]
fn split_updates_membership_and_people_relations() {
    let mut fx = dynamic();
    let request = request(&fx);
    fx.world.split_organization(request).unwrap();
    let world = &fx.world;

    assert_eq!(active_members(world, TARGET), BTreeSet::from([LEADER, SEL]));
    assert_eq!(
        active_members(world, SRC),
        BTreeSet::from([RET, RET2, EXTRA])
    );
    for person in [LEADER, SEL] {
        assert_eq!(world.people()[&person].relations.membership, Some(TARGET));
        let source_row = world.institutions().organizations[&SRC]
            .members
            .iter()
            .find(|m| m.person == person)
            .unwrap();
        assert_eq!(source_row.joined, Tick::ZERO);
        assert_eq!(source_row.left, Some(t()));
        let target_row = world.institutions().organizations[&TARGET]
            .members
            .iter()
            .find(|m| m.person == person)
            .unwrap();
        assert_eq!(target_row.joined, t());
        assert_eq!(target_row.left, None);
    }
    for person in [RET, RET2, EXTRA] {
        assert_eq!(world.people()[&person].relations.membership, Some(SRC));
        let row = world.institutions().organizations[&SRC]
            .members
            .iter()
            .find(|m| m.person == person)
            .unwrap();
        assert_eq!(row.left, None);
    }
    assert_eq!(
        world.people()[&THIRD_MEMBER].relations.membership,
        Some(THIRD)
    );
}

#[test]
fn source_retains_identity_governance_offices_and_authority() {
    let mut fx = dynamic();
    let before = fx.world.clone();
    let request = request(&fx);
    fx.world.split_organization(request).unwrap();
    let world = &fx.world;
    let (old, new) = (
        &before.institutions().organizations[&SRC],
        &world.institutions().organizations[&SRC],
    );
    assert_eq!(new.id, old.id);
    assert_eq!(new.name, old.name);
    assert_eq!(new.governance, old.governance);
    assert_eq!(new.lifecycle_mode, LifecycleMode::Dynamic);
    assert!(!new.dissolved);
    assert_eq!(new.native_confirmed, old.native_confirmed);
    assert_eq!(new.charter, old.charter);
    assert_eq!(new.relations, old.relations);
    let retained = new.offices.iter().find(|o| o.id == RET_OFFICE).unwrap();
    assert_eq!(
        retained,
        old.offices.iter().find(|o| o.id == RET_OFFICE).unwrap()
    );
    assert_eq!(world.justice(), before.justice());
    assert_eq!(world.justice().authorities, before.justice().authorities);
    assert_eq!(
        world.justice().authority_scopes,
        before.justice().authority_scopes
    );
    assert_eq!(world.lifecycle_journal(), before.lifecycle_journal());
    assert!(world.lifecycle_journal().is_empty());
    assert!(
        !world.institutions().organizations[&THIRD].dissolved,
        "unrelated organizations are untouched"
    );
}

#[test]
fn selected_office_moves_with_holder_and_mismatched_holder_rejected() {
    let mut fx = dynamic();
    let request_ok = request(&fx);
    fx.world.split_organization(request_ok).unwrap();
    let source = &fx.world.institutions().organizations[&SRC];
    let target = &fx.world.institutions().organizations[&TARGET];
    assert!(source.offices.iter().all(|o| o.id != SEL_OFFICE));
    assert!(source.offices.iter().any(|o| o.id == RET_OFFICE));
    let moved = target.offices.iter().find(|o| o.id == SEL_OFFICE).unwrap();
    assert!(
        moved
            .titular
            .iter()
            .any(|a| a.person == SEL && a.end.is_none())
    );
    fx.world.validate().unwrap();

    // Selected office whose holder (SEL) is not selected.
    let mut fx = dynamic();
    let mut bad = request(&fx);
    bad.members = vec![LEADER, EXTRA];
    assert_rejected(&mut fx.world, bad);

    // Selected member holds an office that is not selected.
    let mut bad = request(&fx);
    bad.offices = vec![];
    assert_rejected(&mut fx.world, bad);

    // Retained office holder (RET2) is not selected.
    let mut bad = request(&fx);
    bad.offices = vec![SEL_OFFICE, RET_OFFICE];
    assert_rejected(&mut fx.world, bad);

    // Unknown office.
    let mut bad = request(&fx);
    bad.offices = vec![SEL_OFFICE, OfficeId(99)];
    assert_rejected(&mut fx.world, bad);
}

#[test]
fn fixed_mode_rejects_without_mutation() {
    let mut fx = fixture(LifecycleMode::Fixed);
    let request = request(&fx);
    let error = assert_rejected(&mut fx.world, request);
    assert_eq!(error, WorldError::InvalidConfiguration);
    assert!(!fx.world.institutions().organizations.contains_key(&TARGET));
}

#[test]
fn internal_only_is_denied_with_recorded_cause() {
    let mut fx = fixture(LifecycleMode::InternalOnly);
    let before = fx.world.clone();
    let request = request(&fx);
    let receipt = fx.world.split_organization(request).unwrap();
    let world = &fx.world;
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InternalOnly)
    );
    assert_eq!(receipt.sequence, 1);
    assert!(receipt.old_owners.is_empty());
    assert!(receipt.moved_resources.is_empty());
    assert!(!world.institutions().organizations.contains_key(&TARGET));
    // Recorded Denied returns Ok with a receipt and one audit entry; rejected
    // commands above still require the entire World to remain unchanged.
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
    let mut institutions_without_audit = world.institutions().clone();
    assert_eq!(institutions_without_audit.history.pop(), Some(marker));
    assert_eq!(&institutions_without_audit, before.institutions());
    assert_eq!(world.economy(), before.economy());
    assert_eq!(world.people(), before.people());
    assert_eq!(world.justice(), before.justice());
    assert_eq!(
        world.economy().accounts[&fx.a_sel].owner,
        AccountOwner::Organization(SRC)
    );
    assert_eq!(world.split_receipts(), std::slice::from_ref(&receipt));
    world.validate().unwrap();

    let restored: World = serde_json::from_str(&json(world)).unwrap();
    assert_eq!(&restored, world);
    assert_eq!(restored.split_receipts(), [receipt]);
}

#[test]
fn support_threshold_exact_passes_and_above_rejects() {
    let policy = |minimum_support| LifecyclePolicy {
        version: 1,
        minimum_support,
        minimum_operating_capacity: 1,
        required_available: vec![],
    };
    let mut fx = dynamic();
    fx.world.configure_lifecycle(policy(51)).unwrap();
    let request_high = request(&fx);
    let error = assert_rejected(&mut fx.world, request_high);
    assert_eq!(error, WorldError::InvalidConfiguration);

    let mut fx = dynamic();
    fx.world.configure_lifecycle(policy(50)).unwrap();
    let request_exact = request(&fx);
    let receipt = fx.world.split_organization(request_exact).unwrap();
    assert_eq!(receipt.support, 50);
    assert_eq!(receipt.minimum_support, 50);
    assert_eq!(receipt.outcome, SplitOutcome::Split);
}

#[test]
fn leader_not_member_dead_or_detained_rejected() {
    // Leader not contained in the selected members.
    let mut fx = dynamic();
    let mut bad = request(&fx);
    bad.leader = RET;
    assert_rejected(&mut fx.world, bad);

    // Leader is a member of another organization.
    let mut bad = request(&fx);
    bad.leader = THIRD_MEMBER;
    bad.members = vec![SEL, THIRD_MEMBER];
    assert_rejected(&mut fx.world, bad);

    // Leader is dead.
    let mut fx = dynamic();
    observe(&mut fx.world, LEADER, LifeChange::Dead, "leader-dead");
    let bad = request(&fx);
    assert_rejected(&mut fx.world, bad);

    // Leader is in custody.
    let mut fx = dynamic();
    observe(
        &mut fx.world,
        LEADER,
        LifeChange::Detained,
        "leader-detained",
    );
    let bad = request(&fx);
    assert_rejected(&mut fx.world, bad);
}

#[test]
fn selected_member_dead_or_nonmember_rejected() {
    let mut fx = dynamic();
    observe(&mut fx.world, EXTRA, LifeChange::Dead, "extra-dead");
    let mut bad = request(&fx);
    bad.members = vec![LEADER, EXTRA];
    bad.offices = vec![];
    assert_eq!(
        assert_rejected(&mut fx.world, bad),
        WorldError::InvalidReference
    );

    let mut fx = dynamic();
    let mut bad = request(&fx);
    bad.members = vec![LEADER, THIRD_MEMBER];
    bad.offices = vec![];
    assert_eq!(
        assert_rejected(&mut fx.world, bad),
        WorldError::InvalidReference
    );

    let mut bad = request(&fx);
    bad.members = vec![LEADER, PersonId(999)];
    bad.offices = vec![];
    assert_eq!(
        assert_rejected(&mut fx.world, bad),
        WorldError::MissingPerson(PersonId(999))
    );
}

#[test]
fn account_not_owned_by_source_rejected() {
    let mut fx = dynamic();
    for accounts in [
        vec![fx.a_sel, fx.a_person],
        vec![fx.a_sel, fx.a_third],
        vec![fx.a_sel, AccountId(9999)],
        vec![fx.a_person],
        vec![AccountId(9999)],
    ] {
        let mut bad = request(&fx);
        bad.accounts = accounts;
        assert_eq!(
            assert_rejected(&mut fx.world, bad),
            WorldError::InvalidReference
        );
    }
}

#[test]
fn unsorted_duplicate_or_empty_selection_rejected() {
    let mut fx = dynamic();
    let cases: Vec<RequestEdit> = vec![
        Box::new(|r| r.members = vec![SEL, LEADER]),
        Box::new(|r| r.members = vec![LEADER, LEADER, SEL]),
        Box::new(|r| r.members.clear()),
        Box::new(|r| r.members = vec![LEADER]),
        Box::new(|r| r.members = vec![LEADER, SEL, RET, RET2, EXTRA]),
        Box::new(|r| r.accounts.clear()),
        Box::new(|r| r.accounts = vec![r.accounts[0], r.accounts[0]]),
        Box::new(|r| {
            r.accounts = vec![AccountId(2), AccountId(1)];
        }),
        Box::new(|r| r.offices = vec![RET_OFFICE, SEL_OFFICE]),
        Box::new(|r| r.offices = vec![SEL_OFFICE, SEL_OFFICE]),
    ];
    for mutate in cases {
        let mut bad = request(&fx);
        mutate(&mut bad);
        assert_rejected(&mut fx.world, bad);
    }
}

#[test]
fn governance_denial_and_wrong_tick_rejected() {
    let mut fx = dynamic();

    let mut bad = request(&fx);
    bad.tick = Tick::ZERO;
    assert_eq!(
        assert_rejected(&mut fx.world, bad),
        WorldError::RetrogradeTick
    );

    let mut bad = request(&fx);
    bad.authorization.tick = Tick::ZERO;
    assert_eq!(
        assert_rejected(&mut fx.world, bad),
        WorldError::RetrogradeTick
    );

    let mut bad = request(&fx);
    bad.tick = Tick::new(6);
    bad.authorization.tick = Tick::new(6);
    assert_eq!(
        assert_rejected(&mut fx.world, bad),
        WorldError::RetrogradeTick
    );

    let mut bad = request(&fx);
    bad.authorization.actor = THIRD_MEMBER;
    assert!(matches!(
        assert_rejected(&mut fx.world, bad),
        WorldError::Institution(_)
    ));

    let mut bad = request(&fx);
    bad.authorization.local_scope = false;
    assert_eq!(
        assert_rejected(&mut fx.world, bad),
        WorldError::InvalidConfiguration
    );

    let mut bad = request(&fx);
    bad.authorization.amount = 1;
    assert_eq!(
        assert_rejected(&mut fx.world, bad),
        WorldError::InvalidConfiguration
    );

    let mut bad = request(&fx);
    bad.source = OrganizationId(999);
    assert_eq!(
        assert_rejected(&mut fx.world, bad),
        WorldError::MissingOrganization(OrganizationId(999))
    );
}

#[test]
fn failed_split_rollback_is_byte_equal() {
    let mut fx = dynamic();
    let cases: Vec<RequestEdit> = vec![
        Box::new(|r| r.target = THIRD),
        Box::new(|r| r.target = SRC),
        Box::new(|r| r.name.clear()),
        Box::new(|r| r.name = " padded ".into()),
        Box::new(|r| r.name = "bad\u{7}name".into()),
        Box::new(|r| r.target_office_id = Some(OfficeId(77))),
        Box::new(|r| {
            r.target_governance = GovernancePolicy::Hierarchical {
                office: OfficeId(77),
            };
            r.target_office_id = None;
        }),
        Box::new(|r| r.authorization.actor = THIRD_MEMBER),
        Box::new(|r| r.tick = Tick::ZERO),
        Box::new(|r| r.members = vec![LEADER, EXTRA]),
        Box::new(|r| r.offices = vec![]),
        Box::new(|r| r.accounts = vec![AccountId(9999)]),
    ];
    for mutate in cases {
        let mut bad = request(&fx);
        mutate(&mut bad);
        assert_rejected(&mut fx.world, bad);
    }
    fx.world.validate().unwrap();
}

#[test]
fn world_json_roundtrip_after_split_is_equal() {
    let mut fx = dynamic();
    let request = request(&fx);
    fx.world.split_organization(request).unwrap();
    let encoded = json(&fx.world);
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored, fx.world);
    assert_eq!(json(&restored), encoded);
}

fn forged(mutate: impl FnOnce(&mut Vec<SplitReceipt>, &Fx)) -> Result<World, serde_json::Error> {
    let mut fx = dynamic();
    let request = request(&fx);
    fx.world.split_organization(request).unwrap();
    let mut value = serde_json::to_value(&fx.world).unwrap();
    let mut receipts: Vec<SplitReceipt> =
        serde_json::from_value(value["split_receipts"].clone()).unwrap();
    mutate(&mut receipts, &fx);
    value["split_receipts"] = serde_json::to_value(receipts).unwrap();
    serde_json::from_value(value)
}

#[test]
fn ingress_rejects_forged_split_receipts() {
    assert!(forged(|_, _| {}).is_ok(), "unmodified control must load");

    let forgeries: Vec<(&str, ReceiptForgery)> = vec![
        (
            "wrong target",
            Box::new(|r, _| r[0].request.target = OrganizationId(41)),
        ),
        (
            "old owner of unmoved account",
            Box::new(|r, fx| {
                r[0].old_owners = vec![(fx.a_ret, AccountOwner::Organization(SRC))];
            }),
        ),
        (
            "altered moved resources",
            Box::new(|r, _| r[0].moved_resources[0].1 = q(26)),
        ),
        (
            "altered rules revision",
            Box::new(|r, _| r[0].rules_revision += 1),
        ),
        (
            "duplicate sequence",
            Box::new(|r, _| {
                let copy = r[0].clone();
                r.push(copy);
            }),
        ),
        ("gapped sequence", Box::new(|r, _| r[0].sequence = 2)),
        ("receipt removed", Box::new(|r, _| r.clear())),
        (
            "altered ledger boundary",
            Box::new(|r, _| r[0].ledger_boundary += 1),
        ),
        (
            "outcome changed to denied",
            Box::new(|r, _| r[0].outcome = SplitOutcome::Denied(SplitDenial::InternalOnly)),
        ),
    ];
    for (name, mutate) in forgeries {
        assert!(forged(mutate).is_err(), "forgery accepted: {name}");
    }
}

#[test]
fn legacy_world_json_without_split_store_loads() {
    let fx = dynamic();
    let mut value = serde_json::to_value(&fx.world).unwrap();
    let removed = value.as_object_mut().unwrap().remove("split_receipts");
    assert!(removed.is_some(), "new worlds serialize the split store");
    let restored: World = serde_json::from_value(value).unwrap();
    assert_eq!(restored, fx.world);
    assert!(restored.split_receipts().is_empty());
}

#[test]
fn later_merge_of_split_target_keeps_world_valid() {
    let mut fx = dynamic();
    let request = request(&fx);
    fx.world.split_organization(request).unwrap();
    let mut merge = LifecycleRequest::merge(TARGET, THIRD, THIRD_MEMBER, t());
    merge.source_authorization.actor = LEADER;
    fx.world.merge_organizations(merge).unwrap();
    fx.world.validate().unwrap();
    assert!(fx.world.institutions().organizations[&TARGET].dissolved);
    assert_eq!(
        fx.world.economy().accounts[&fx.a_sel].owner,
        AccountOwner::Organization(THIRD)
    );
    let restored: World = serde_json::from_str(&json(&fx.world)).unwrap();
    assert_eq!(restored, fx.world);
}

#[test]
fn selected_member_with_internal_group_receipt_rejected() {
    let mut fx = dynamic();
    fx.world
        .create_internal_group(InternalGroupFormationRequest {
            parent: SRC,
            id: 71,
            name: "Caucus".into(),
            leader: SEL,
            members: vec![SEL, EXTRA],
            authorization: AuthorizationRequest {
                actor: RET,
                local_scope: true,
                amount: 0,
                tick: t(),
                votes: vec![],
            },
            tick: t(),
        })
        .unwrap();
    fx.world.validate().unwrap();
    let bad = request(&fx);
    assert_eq!(
        assert_rejected(&mut fx.world, bad),
        WorldError::InvalidReference
    );
}

fn forge_receipts(world: &World, mutate: impl FnOnce(&mut Vec<SplitReceipt>)) -> serde_json::Value {
    let mut value = serde_json::to_value(world).unwrap();
    let mut receipts: Vec<SplitReceipt> =
        serde_json::from_value(value["split_receipts"].clone()).unwrap();
    mutate(&mut receipts);
    value["split_receipts"] = serde_json::to_value(receipts).unwrap();
    value
}

#[test]
fn ingress_rejects_forged_split_support() {
    let mut fx = dynamic();
    let request = request(&fx);
    let receipt = fx.world.split_organization(request).unwrap();
    assert_eq!(receipt.support, 50);
    let control = forge_receipts(&fx.world, |_| {});
    assert!(serde_json::from_value::<World>(control).is_ok());
    for support in [100, 51] {
        let value = forge_receipts(&fx.world, |r| r[0].support = support);
        assert!(
            serde_json::from_value::<World>(value).is_err(),
            "forged support {support} accepted"
        );
    }
}

#[test]
fn ingress_rejects_authorizer_unavailable_at_split() {
    for change in [LifeChange::Dead, LifeChange::Detained] {
        // EXTRA is an uninvolved retained source member made unavailable before the split.
        let mut fx = dynamic();
        observe(&mut fx.world, EXTRA, change, "extra-unavailable");
        let request = request(&fx);
        fx.world.split_organization(request).unwrap();
        fx.world.validate().unwrap();
        let value = forge_receipts(&fx.world, |r| {
            r[0].request.authorization.actor = EXTRA;
            r[0].authorization.allowed = true;
        });
        assert!(
            serde_json::from_value::<World>(value).is_err(),
            "unavailable authorizer accepted"
        );
    }
}

#[test]
fn later_status_changes_keep_split_receipt_valid() {
    for later_tick in [false, true] {
        let mut fx = dynamic();
        let request = request(&fx);
        fx.world.split_organization(request).unwrap();
        if later_tick {
            fx.world.set_tick(Tick::new(6)).unwrap();
        }
        let at = fx.world.tick();
        for (subject, change, id) in [
            (RET, LifeChange::Detained, "chief-detained"),
            (LEADER, LifeChange::Dead, "leader-dead"),
        ] {
            fx.world
                .apply_status(StatusObservation {
                    input_id: id.into(),
                    subject,
                    observed_at: at,
                    change,
                    source: "host".into(),
                    proof: "later status".into(),
                })
                .unwrap();
        }
        fx.world.validate().unwrap();
        let restored: World = serde_json::from_str(&json(&fx.world)).unwrap();
        assert_eq!(restored, fx.world);
    }
}

#[test]
fn hierarchical_source_requires_governing_office_holder() {
    let mut fx = fixture_governed(LifecycleMode::Dynamic, true);
    fx.world.validate().unwrap();

    // Live: a retained member who never held the governing office is rejected.
    let mut bad = request(&fx);
    bad.authorization.actor = RET2;
    assert!(matches!(
        assert_rejected(&mut fx.world, bad),
        WorldError::Institution(_)
    ));

    let request = request(&fx);
    let receipt = fx.world.split_organization(request).unwrap();
    assert!(receipt.authorization.allowed);
    fx.world.validate().unwrap();

    let value = forge_receipts(&fx.world, |r| {
        r[0].request.authorization.actor = RET2;
    });
    assert!(
        serde_json::from_value::<World>(value).is_err(),
        "non-holder authorizer accepted"
    );
}
