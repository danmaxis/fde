use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    assets::{AssetDescription, AssetId, AssetRegistry},
    economy::{AccountOwner, Economy},
    institutions::{
        AuthorizationRequest, GovernancePolicy, Institutions, LifecycleMode, Organization, Relation,
    },
    justice::{Justice, LegalProfile},
    people::{
        ActionTemplateConfig, DecisionConfig, Individual, LegalStatus, LifeState, ReputationCause,
        ReputationRecord,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{InternalGroupFormationRequest, LifecyclePolicy, LifecycleRequest, World},
};
use fde_types::{LocationId, OrganizationId, PersonId, ResourceId, Tick};

const PARENT: OrganizationId = OrganizationId(10);
const OTHER: OrganizationId = OrganizationId(20);
const THIRD: OrganizationId = OrganizationId(30);
const LEADER: PersonId = PersonId(1);
const MEMBER: PersonId = PersonId(2);
const CHIEF: PersonId = PersonId(3);
const OTHER_MEMBER: PersonId = PersonId(4);
const THIRD_MEMBER: PersonId = PersonId(5);
const UNKNOWN_PARENT: OrganizationId = OrganizationId(999);
type RequestMutation = Box<dyn Fn(&mut InternalGroupFormationRequest)>;

fn fixture(mode: LifecycleMode) -> World {
    fixture_with(
        mode,
        GovernancePolicy::Decentralized { local_limit: 10 },
        None,
        LifeState::Alive,
        LegalStatus::Free,
        LegalStatus::Free,
    )
}

fn fixture_with(
    mode: LifecycleMode,
    governance: GovernancePolicy,
    leader_reputation: Option<i16>,
    leader_life: LifeState,
    leader_status: LegalStatus,
    member_status: LegalStatus,
) -> World {
    let mut parent = Organization::new(PARENT, "Parent", governance).unwrap();
    parent.set_lifecycle_mode(mode);
    for person in [LEADER, MEMBER, CHIEF] {
        parent.add_member(person, Tick::ZERO).unwrap();
    }
    parent.capacities.push(("operating".into(), 1));
    parent
        .confirm_native_projection(true)
        .expect("the fixture starts with an already-confirmed native parent");
    parent.relations.push(Relation {
        target: OTHER,
        trust: 31,
        hostility: 47,
        dependence: 59,
        legal_cooperation: 23,
    });

    let mut other = Organization::new(
        OTHER,
        "Other",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    other.set_lifecycle_mode(mode);
    other.add_member(OTHER_MEMBER, Tick::ZERO).unwrap();
    other.capacities.push(("operating".into(), 1));
    other
        .confirm_native_projection(true)
        .expect("the fixture starts with an already-confirmed native peer");

    let mut third = Organization::new(
        THIRD,
        "Third",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    third.set_lifecycle_mode(mode);
    third.add_member(THIRD_MEMBER, Tick::ZERO).unwrap();
    third.capacities.push(("operating".into(), 1));

    let mut people = BTreeMap::new();
    for (id, name, membership) in [
        (LEADER, "Leader", PARENT),
        (MEMBER, "Member", PARENT),
        (CHIEF, "Chief", PARENT),
        (OTHER_MEMBER, "Other member", OTHER),
        (THIRD_MEMBER, "Third member", THIRD),
    ] {
        let mut person = Individual::new(id, name);
        person.relations.membership = Some(membership);
        if id == LEADER {
            person.life = leader_life;
            person.legal_status = leader_status;
            if let Some(score) = leader_reputation {
                person.reputation_by_audience.insert(
                    PARENT,
                    ReputationRecord {
                        score,
                        source: CHIEF,
                        confidence: 100,
                        cause: ReputationCause::Support,
                        tick: Tick::ZERO,
                    },
                );
            }
        } else if id == MEMBER {
            person.legal_status = member_status;
        }
        person.last_event_tick = Some(Tick::ZERO);
        people.insert(id, person);
    }

    let mut catalogue = Catalogue::new(1);
    let mut credits = ResourceDefinition::stock(ResourceId(1), "credits", "currency", "credit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut economy = Economy::new(catalogue);
    let parent_account = economy
        .create_account(AccountOwner::Organization(PARENT), None)
        .unwrap();
    economy
        .initialize(
            parent_account,
            ResourceId(1),
            fde_types::Quantity::from_scaled(25).unwrap(),
            "fixture funds",
        )
        .unwrap();
    let leader_account = economy
        .create_account(AccountOwner::Person(LEADER), None)
        .unwrap();
    economy
        .initialize(
            leader_account,
            ResourceId(1),
            fde_types::Quantity::from_scaled(7).unwrap(),
            "fixture personal funds",
        )
        .unwrap();

    let organizations = Institutions::new([parent, other, third]).unwrap();
    let known: BTreeSet<_> = [PARENT, OTHER, THIRD].into_iter().collect();
    let mut assets = AssetRegistry::new();
    assets
        .declare_asset(
            AssetId::new("asset:parent-hall").unwrap(),
            PARENT,
            Some(LocationId(9)),
            AssetDescription {
                type_name: "hall".into(),
                metadata: serde_json::json!({"capacity": 3}),
            },
            Tick::ZERO,
            "fixture asset",
            0,
        )
        .unwrap();
    assets
        .validate(&known, &economy)
        .expect("fixture asset must be valid in its canonical stores");

    World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        organizations,
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        assets,
    )
    .unwrap()
}

fn request(parent: OrganizationId, id: u64) -> InternalGroupFormationRequest {
    InternalGroupFormationRequest {
        parent,
        id,
        name: "Reform caucus".into(),
        leader: LEADER,
        members: vec![LEADER, MEMBER],
        authorization: AuthorizationRequest {
            actor: CHIEF,
            local_scope: true,
            amount: 0,
            tick: Tick::ZERO,
            votes: vec![],
        },
        tick: Tick::ZERO,
    }
}

#[test]
fn fixed_parent_rejects_internal_group_without_mutating_world_or_audit() {
    let mut world = fixture(LifecycleMode::Fixed);
    let before = world.clone();

    let result = world.create_internal_group(request(PARENT, 71));

    assert!(
        result.is_err(),
        "fixed lifecycle mode rejects group creation"
    );
    assert_eq!(world, before, "rejection must not append audit history");
    assert!(world.institutions().internal_groups.is_empty());
}

#[test]
fn internal_only_group_is_audited_without_native_or_cross_store_effects() {
    let mut world = fixture(LifecycleMode::InternalOnly);
    let before_world = world.clone();
    let before_people = world.people().clone();
    let before_economy = world.economy().clone();
    let before_organizations = world.institutions().organizations.clone();
    let before_institution_history = world.institutions().history.clone();
    let before_justice = world.justice().clone();
    let before_assets = world.assets().clone();

    let receipt = world
        .create_internal_group(request(PARENT, 71))
        .expect("internal-only mode supports a purely simulated group");

    assert_eq!(receipt.id, 71);
    assert_eq!(receipt.parent, PARENT);
    assert_eq!(receipt.leader, LEADER);
    assert_eq!(receipt.members, [LEADER, MEMBER]);
    assert_eq!(receipt.name, "Reform caucus");
    assert_eq!(receipt.created_at, Tick::ZERO);
    let source_reputation = before_people[&LEADER].reputation(PARENT);
    let expected_support = (i32::from(source_reputation) + 100) / 2;
    assert_eq!(expected_support, 50, "unset audience reputation maps to 0");
    assert_eq!(receipt.support, u32::try_from(expected_support).unwrap());
    assert_eq!(
        receipt.minimum_support,
        world.lifecycle_policy().minimum_support
    );
    assert_eq!(receipt.lifecycle_sequence, 0);
    assert!(receipt.authorization.allowed);
    assert_eq!(receipt.authorization_request.actor, CHIEF);
    assert!(receipt.authorization_request.votes.is_empty());

    assert_eq!(world.people(), &before_people);
    assert_eq!(world.economy(), &before_economy);
    assert_eq!(world.institutions().organizations, before_organizations);
    assert_eq!(world.justice(), &before_justice);
    assert_eq!(world.assets(), &before_assets);
    assert_eq!(world.institutions().internal_groups[&71].parent, PARENT);
    assert_eq!(
        world.institutions().internal_groups[&71].members,
        [LEADER, MEMBER]
    );
    assert!(world.institutions().internal_groups[&71].history[0].starts_with("created:0"));
    assert_eq!(world.institutions().internal_groups[&71].history.len(), 2);
    let group_audit = world.institutions().internal_groups[&71].history[1]
        .strip_prefix("world_internal_group_created:")
        .expect("typed creation receipt is recorded in group history");
    let audited_receipt: serde_json::Value = serde_json::from_str(group_audit).unwrap();
    assert_eq!(audited_receipt["id"], 71);
    assert_eq!(audited_receipt["parent"], 10);
    assert_eq!(
        &world.institutions().history[..before_institution_history.len()],
        before_institution_history
    );
    assert_eq!(
        world.institutions().history.len(),
        before_institution_history.len() + 2
    );
    assert_eq!(
        world.institutions().history[before_institution_history.len()],
        "internal_group:10:71"
    );
    assert_eq!(
        world.institutions().history[before_institution_history.len() + 1],
        format!("world_internal_group_created:{group_audit}")
    );
    assert_only_institutions_changed(&before_world, &world);
    assert!(world.institutions().organizations[&PARENT].native_confirmed);
    assert!(world.institutions().organizations[&OTHER].native_confirmed);
    assert_eq!(
        world.institutions().organizations[&PARENT].relations[0].hostility,
        47
    );
    assert_eq!(world.assets().assets().len(), 1);
    assert_eq!(
        world.assets().assets().values().next().unwrap().owner(),
        PARENT
    );
    assert!(
        world
            .economy()
            .accounts
            .values()
            .any(|account| { account.owner == AccountOwner::Organization(PARENT) })
    );
}

fn request_with_votes(
    parent: OrganizationId,
    id: u64,
    votes: Vec<(PersonId, bool, u64)>,
) -> InternalGroupFormationRequest {
    let mut request = request(parent, id);
    request.authorization.votes = votes;
    request
}

fn assert_only_institutions_changed(before: &World, after: &World) {
    let mut expected = serde_json::to_value(before).unwrap();
    let actual = serde_json::to_value(after).unwrap();
    expected["institutions"] = actual["institutions"].clone();
    assert_eq!(actual, expected, "only institution state may change");
}

#[test]
fn dynamic_parent_allows_an_internal_group_without_native_materialization() {
    let mut world = fixture(LifecycleMode::Dynamic);
    let receipt = world.create_internal_group(request(PARENT, 72)).unwrap();
    assert_eq!(receipt.id, 72);
    assert!(!world.institutions().organizations[&PARENT].dissolved);
    assert!(world.institutions().organizations[&PARENT].native_confirmed);
    assert_eq!(
        world.institutions().organizations[&PARENT].relations[0].hostility,
        47
    );
}

#[test]
fn dissolved_parent_rejects_group_creation_atomically() {
    let mut snapshot = serde_json::to_value(fixture(LifecycleMode::InternalOnly)).unwrap();
    snapshot["institutions"]["organizations"]["10"]["dissolved"] = serde_json::json!(true);
    snapshot["assets"] = serde_json::to_value(AssetRegistry::new()).unwrap();
    snapshot["asset_bootstrap"] = serde_json::to_value(AssetRegistry::new()).unwrap();
    let mut world: World = serde_json::from_value(snapshot).unwrap();
    let before = world.clone();
    let result = world.create_internal_group(request(PARENT, 73));
    assert!(result.is_err());
    assert_eq!(world, before);
}

#[test]
fn canonical_leader_support_is_derived_and_checked_at_exact_threshold() {
    let mut world = fixture_with(
        LifecycleMode::InternalOnly,
        GovernancePolicy::Decentralized { local_limit: 10 },
        Some(20),
        LifeState::Alive,
        LegalStatus::Free,
        LegalStatus::Free,
    );
    world
        .configure_lifecycle(LifecyclePolicy {
            version: 1,
            minimum_support: 60,
            minimum_operating_capacity: 1,
            required_available: vec![],
        })
        .unwrap();
    let receipt = world.create_internal_group(request(PARENT, 74)).unwrap();
    assert_eq!(receipt.support, 60);
    assert_eq!(receipt.minimum_support, 60);

    let mut below = fixture_with(
        LifecycleMode::InternalOnly,
        GovernancePolicy::Decentralized { local_limit: 10 },
        Some(19),
        LifeState::Alive,
        LegalStatus::Free,
        LegalStatus::Free,
    );
    below
        .configure_lifecycle(LifecyclePolicy {
            version: 1,
            minimum_support: 60,
            minimum_operating_capacity: 1,
            required_available: vec![],
        })
        .unwrap();
    let before = below.clone();
    assert!(below.create_internal_group(request(PARENT, 74)).is_err());
    assert_eq!(below, before);
}

#[test]
fn leader_must_be_alive_free_active_parent_member_and_selected() {
    for (life, status, members) in [
        (
            LifeState::Dead { at: Tick::ZERO },
            LegalStatus::Free,
            vec![LEADER, MEMBER],
        ),
        (
            LifeState::Alive,
            LegalStatus::Detained { since: Tick::ZERO },
            vec![LEADER, MEMBER],
        ),
        (LifeState::Alive, LegalStatus::Free, vec![MEMBER, CHIEF]),
    ] {
        let mut world = fixture_with(
            LifecycleMode::InternalOnly,
            GovernancePolicy::Decentralized { local_limit: 10 },
            None,
            life,
            status,
            LegalStatus::Free,
        );
        let mut request = request(PARENT, 75);
        request.members = members;
        let before = world.clone();
        assert!(world.create_internal_group(request).is_err());
        assert_eq!(world, before);
    }
}

#[test]
fn nonleader_may_be_detained_but_must_remain_an_active_parent_member() {
    let mut world = fixture_with(
        LifecycleMode::InternalOnly,
        GovernancePolicy::Decentralized { local_limit: 10 },
        None,
        LifeState::Alive,
        LegalStatus::Free,
        LegalStatus::Detained { since: Tick::ZERO },
    );
    let receipt = world.create_internal_group(request(PARENT, 76)).unwrap();
    assert_eq!(receipt.members, [LEADER, MEMBER]);
}

#[test]
fn invalid_group_id_name_tick_and_member_selection_are_atomic() {
    let cases: Vec<RequestMutation> = vec![
        Box::new(|r| r.name.clear()),
        Box::new(|r| r.tick = Tick::new(1)),
        Box::new(|r| r.members.clear()),
        Box::new(|r| r.members = vec![LEADER, LEADER]),
        Box::new(|r| r.members = vec![MEMBER, LEADER]),
        Box::new(|r| r.members = vec![LEADER, PersonId(999)]),
        Box::new(|r| r.members = vec![LEADER, OTHER_MEMBER]),
        Box::new(|r| {
            r.leader = OTHER_MEMBER;
            r.members = vec![MEMBER, OTHER_MEMBER];
        }),
    ];
    for mutate in cases {
        let mut world = fixture(LifecycleMode::InternalOnly);
        let mut request = request(PARENT, 77);
        mutate(&mut request);
        let before = world.clone();
        assert!(world.create_internal_group(request).is_err());
        assert_eq!(world, before);
    }
    let mut world = fixture(LifecycleMode::InternalOnly);
    let unknown_parent_request = request(UNKNOWN_PARENT, 77);
    let before = world.clone();
    assert!(world.create_internal_group(unknown_parent_request).is_err());
    assert_eq!(world, before);

    let mut stale_world = fixture(LifecycleMode::InternalOnly);
    stale_world.set_tick(Tick::new(1)).unwrap();
    let before = stale_world.clone();
    assert!(
        stale_world
            .create_internal_group(request(PARENT, 77))
            .is_err()
    );
    assert_eq!(stale_world, before);

    let mut dead_member = serde_json::to_value(fixture(LifecycleMode::InternalOnly)).unwrap();
    dead_member["people"]["2"]["life"] = serde_json::json!({"dead": {"at": 0}});
    let mut dead_member: World = serde_json::from_value(dead_member).unwrap();
    let before = dead_member.clone();
    assert!(
        dead_member
            .create_internal_group(request(PARENT, 77))
            .is_err()
    );
    assert_eq!(dead_member, before);

    let mut inactive_member = fixture(LifecycleMode::InternalOnly);
    // A current-schema membership ending must have its canonical departure
    // receipt; this fixture tests later group eligibility, not orphan ingress.
    inactive_member
        .record_departure(fde_core::world::DepartureInput {
            input_id: "group-fixture-departure".into(),
            subject: MEMBER,
            organization: PARENT,
            observed_at: Tick::ZERO,
            source: "host".into(),
            proof: "confirmed membership departure".into(),
        })
        .unwrap();
    let mut inactive_member: World =
        serde_json::from_value(serde_json::to_value(inactive_member).unwrap()).unwrap();
    let before = inactive_member.clone();
    assert!(
        inactive_member
            .create_internal_group(request(PARENT, 77))
            .is_err()
    );
    assert_eq!(inactive_member, before);
}

#[test]
fn canonical_parent_governance_not_leader_authorizes_group_creation() {
    let governance = GovernancePolicy::Council {
        quorum: 2,
        majority: 2,
    };
    let mut world = fixture_with(
        LifecycleMode::InternalOnly,
        governance,
        None,
        LifeState::Alive,
        LegalStatus::Free,
        LegalStatus::Free,
    );
    let mut valid = request_with_votes(PARENT, 78, vec![(CHIEF, true, 1), (MEMBER, true, 1)]);
    valid.authorization.actor = CHIEF;
    let receipt = world.create_internal_group(valid).unwrap();
    assert!(receipt.authorization.allowed);
    assert_eq!(receipt.authorization_request.actor, CHIEF);

    let rejected = [
        vec![(CHIEF, true, 2), (MEMBER, true, 1)],
        vec![(CHIEF, true, 1), (CHIEF, true, 1)],
        vec![(CHIEF, true, 1)],
    ];
    for (index, votes) in rejected.into_iter().enumerate() {
        let mut world = fixture_with(
            LifecycleMode::InternalOnly,
            GovernancePolicy::Council {
                quorum: 2,
                majority: 2,
            },
            None,
            LifeState::Alive,
            LegalStatus::Free,
            LegalStatus::Free,
        );
        let mut request = request_with_votes(PARENT, 79 + index as u64, votes);
        request.authorization.actor = CHIEF;
        let before = world.clone();
        assert!(world.create_internal_group(request).is_err());
        assert_eq!(world, before);
    }

    for (local_scope, amount, actor) in [
        (false, 0, CHIEF),
        (true, 1, CHIEF),
        (true, 0, PersonId(999)),
    ] {
        let mut world = fixture_with(
            LifecycleMode::InternalOnly,
            GovernancePolicy::Council {
                quorum: 2,
                majority: 2,
            },
            None,
            LifeState::Alive,
            LegalStatus::Free,
            LegalStatus::Free,
        );
        let mut request = request_with_votes(PARENT, 83, vec![(CHIEF, true, 1), (MEMBER, true, 1)]);
        request.authorization.actor = actor;
        request.authorization.local_scope = local_scope;
        request.authorization.amount = amount;
        let before = world.clone();
        assert!(world.create_internal_group(request).is_err());
        assert_eq!(world, before);
    }
}

#[test]
fn duplicate_global_group_id_is_rejected_without_changing_existing_group() {
    let mut world = fixture(LifecycleMode::InternalOnly);
    world.create_internal_group(request(PARENT, 84)).unwrap();
    let before = world.clone();
    assert!(world.create_internal_group(request(PARENT, 84)).is_err());
    assert_eq!(world, before);
}

#[test]
fn bootstrap_group_roundtrip_and_post_creation_leader_status_changes_remain_valid() {
    let mut bootstrap = serde_json::to_value(fixture(LifecycleMode::InternalOnly)).unwrap();
    bootstrap["institutions"]["internal_groups"]["70"] = serde_json::json!({
        "id": 70,
        "name": "Imported caucus",
        "parent": 10,
        "members": [1, 2],
        "history": ["created:0"]
    });
    let bootstrap: World = serde_json::from_value(bootstrap).unwrap();
    let roundtrip: World =
        serde_json::from_value(serde_json::to_value(&bootstrap).unwrap()).unwrap();
    assert_eq!(roundtrip, bootstrap);
    assert!(
        roundtrip.institutions().internal_groups[&70]
            .history
            .iter()
            .all(|event| !event.starts_with("world_internal_group_created:"))
    );

    let mut world = fixture(LifecycleMode::InternalOnly);
    world.create_internal_group(request(PARENT, 85)).unwrap();
    let restored: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(restored, world);

    let mut dead_afterward = fixture(LifecycleMode::InternalOnly);
    dead_afterward
        .create_internal_group(request(PARENT, 86))
        .unwrap();
    dead_afterward
        .apply_status(fde_core::world::StatusObservation {
            input_id: "leader-died-after-group".into(),
            subject: LEADER,
            observed_at: Tick::ZERO,
            change: fde_core::world::LifeChange::Dead,
            source: "host".into(),
            proof: "confirmed later death".into(),
        })
        .unwrap();
    let restored: World =
        serde_json::from_value(serde_json::to_value(&dead_afterward).unwrap()).unwrap();
    assert_eq!(restored, dead_afterward);
    assert_eq!(
        restored.institutions().internal_groups[&86].members,
        [LEADER, MEMBER]
    );

    let mut detained_afterward = fixture(LifecycleMode::InternalOnly);
    detained_afterward
        .create_internal_group(request(PARENT, 87))
        .unwrap();
    detained_afterward
        .apply_status(fde_core::world::StatusObservation {
            input_id: "leader-detained-after-group".into(),
            subject: LEADER,
            observed_at: Tick::ZERO,
            change: fde_core::world::LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed later custody".into(),
        })
        .unwrap();
    let restored: World =
        serde_json::from_value(serde_json::to_value(&detained_afterward).unwrap()).unwrap();
    assert_eq!(restored, detained_afterward);
    assert_eq!(
        restored.institutions().internal_groups[&87].members,
        [LEADER, MEMBER]
    );
}

#[test]
fn groups_created_before_and_after_same_tick_merge_and_dissolution_follow_parent() {
    let mut world = fixture(LifecycleMode::Dynamic);
    world.create_internal_group(request(PARENT, 88)).unwrap();

    let mut merge = LifecycleRequest::merge(PARENT, OTHER, OTHER_MEMBER, Tick::ZERO);
    merge.source_authorization.actor = CHIEF;
    merge.successor_authorization.actor = OTHER_MEMBER;
    world.merge_organizations(merge).unwrap();
    assert_eq!(world.institutions().internal_groups[&88].parent, OTHER);

    world.create_internal_group(request(OTHER, 89)).unwrap();
    let mut dissolve = LifecycleRequest::dissolve(OTHER, THIRD, THIRD_MEMBER, Tick::ZERO);
    dissolve.source_authorization.actor = OTHER_MEMBER;
    dissolve.successor_authorization.actor = THIRD_MEMBER;
    world.dissolve_organization(dissolve).unwrap();

    assert_eq!(world.institutions().internal_groups[&88].parent, THIRD);
    assert_eq!(world.institutions().internal_groups[&89].parent, THIRD);
    assert_eq!(
        world.institutions().internal_groups[&88].members,
        [LEADER, MEMBER]
    );
    assert_eq!(
        world.institutions().internal_groups[&89].members,
        [LEADER, MEMBER]
    );
    let restored: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
}

fn join(organization: OrganizationId) -> fde_core::world::JoinInput {
    fde_core::world::JoinInput {
        input_id: "join:9".into(),
        subject: CHIEF,
        organization,
        observed_at: Tick::ZERO,
        source: "test".into(),
        proof: "rule".into(),
        loyalty: None,
    }
}

fn bridge(group: u64) -> fde_core::world::BridgeInput {
    fde_core::world::BridgeInput {
        input_id: format!("bridge:{group}"),
        group,
        name: "Reform caucus, within".into(),
        loyalty: 70,
        observed_at: Tick::ZERO,
        source: "test".into(),
        proof: "rule".into(),
    }
}

#[test]
fn a_group_gets_a_hidden_organization_its_members_belong_to_besides() {
    let mut world = fixture(LifecycleMode::InternalOnly);
    world.create_internal_group(request(PARENT, 71)).unwrap();
    let organizations = world.institutions().organizations.len();

    let receipt = world.bridge_internal_group(bridge(71)).unwrap();

    let hidden = receipt.organization;
    assert_eq!(world.institutions().organizations.len(), organizations + 1);
    assert_eq!(receipt.members, [LEADER, MEMBER]);
    assert_eq!(world.bridge_of(71), Some(hidden));
    assert_eq!(world.bound_to(hidden), Some(PARENT));
    assert_eq!(world.bound_to(PARENT), None);
    let made = &world.institutions().organizations[&hidden];
    assert!(made.members.is_empty() && made.offices.is_empty());
    assert_eq!(made.lifecycle_mode, LifecycleMode::Fixed);
    // They stay of the parent, and are of it besides, in secret, each
    // knowing of the other and nobody else of either.
    for (person, other) in [(LEADER, MEMBER), (MEMBER, LEADER)] {
        assert_eq!(world.people()[&person].relations.membership, Some(PARENT));
        let row = world.affiliation(person, hidden).unwrap();
        assert!(row.secret && row.ended.is_none());
        assert_eq!(row.loyalty, 70);
        assert!(world.knows_affiliation(other, person, hidden));
        assert!(!world.knows_affiliation(CHIEF, person, hidden));
    }
    assert!(world.affiliation(CHIEF, hidden).is_none());
    // An exact retry is the same receipt; the same id for another is not.
    assert_eq!(world.bridge_internal_group(bridge(71)).unwrap(), receipt);
    let mut other = bridge(71);
    other.loyalty = 60;
    assert!(world.bridge_internal_group(other).is_err());
    // It is saved and read back whole.
    let saved = serde_json::to_string(&world).unwrap();
    let loaded: World = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded, world);
    assert_eq!(loaded.bridges(), [receipt]);
}

#[test]
fn a_bridge_is_refused_where_it_cannot_be_and_nobody_joins_one_openly() {
    let mut world = fixture(LifecycleMode::InternalOnly);
    world.create_internal_group(request(PARENT, 71)).unwrap();
    let before = world.clone();
    // No such group; too loyal to be a number; no name; another tick.
    let mut wrong = vec![bridge(72), bridge(71), bridge(71), bridge(71)];
    wrong[1].loyalty = 101;
    wrong[2].name = " ".into();
    wrong[3].observed_at = Tick::new(3);
    for input in wrong {
        assert!(world.bridge_internal_group(input).is_err());
        assert_eq!(world, before);
    }
    // A group of one has nobody to plot with.
    let mut alone = request(PARENT, 73);
    alone.members = vec![LEADER];
    world.create_internal_group(alone).unwrap();
    let before = world.clone();
    assert!(world.bridge_internal_group(bridge(73)).is_err());
    assert_eq!(world, before);

    let hidden = world
        .bridge_internal_group(bridge(71))
        .unwrap()
        .organization;
    // One bridge for a group.
    let mut second = bridge(71);
    second.input_id = "bridge:71:again".into();
    assert!(world.bridge_internal_group(second).is_err());
    // Nobody who belongs nowhere joins it as their own.
    world
        .record_departure(fde_core::world::DepartureInput {
            input_id: "leave:9".into(),
            subject: CHIEF,
            organization: PARENT,
            observed_at: Tick::ZERO,
            source: "test".into(),
            proof: "rule".into(),
        })
        .unwrap();
    let mut open = world.clone();
    let mut elsewhere = join(OTHER);
    elsewhere.input_id = "join:elsewhere".into();
    open.record_joining(elsewhere).unwrap();
    let before = world.clone();
    let joined = world.record_joining(join(hidden));
    // It is refused as what it is, not found out afterwards.
    assert!(matches!(
        joined,
        Err(fde_core::world::WorldError::InvalidReference)
    ));
    assert_eq!(world, before);
    // A saved world whose bound organization has a member is not read.
    let mut wire = serde_json::to_value(&world).unwrap();
    wire["bridge_journal"]["receipts"][0]["organization"] = serde_json::json!(PARENT);
    assert!(serde_json::from_value::<World>(wire).is_err());
}
