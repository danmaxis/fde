//! Independent-review regressions for historical split invariants.
use std::collections::BTreeMap;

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
        LifeChange, LifecyclePolicy, LifecycleRequest, OrganizationSplitRequest, SplitHoldings,
        StatusObservation, World, WorldError,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const SRC: OrganizationId = OrganizationId(10);
const TARGET: OrganizationId = OrganizationId(40);
const LEADER: PersonId = PersonId(1);
const SEL: PersonId = PersonId(2);
const RET: PersonId = PersonId(3);
const RET2: PersonId = PersonId(4);
const EXTRA: PersonId = PersonId(6);
const SEL_OFFICE: OfficeId = OfficeId(1);
const RET_OFFICE: OfficeId = OfficeId(2);
const CREDITS: ResourceId = ResourceId(1);
const GOODS: ResourceId = ResourceId(2);

fn t() -> Tick {
    Tick::new(5)
}

fn q(amount: i64) -> Quantity {
    Quantity::from_scaled(amount).unwrap()
}

struct Fixture {
    world: World,
    selected_account: AccountId,
    retained_account: AccountId,
}

fn fixture(weights: Vec<(PersonId, u64)>, reserved: bool, legal: bool) -> Fixture {
    let governance = if weights.is_empty() {
        GovernancePolicy::Decentralized { local_limit: 10 }
    } else {
        GovernancePolicy::Board {
            quorum_weight: 1,
            majority_weight: 1,
        }
    };
    let mut source = Organization::new(SRC, "Source", governance).unwrap();
    source.set_lifecycle_mode(LifecycleMode::Dynamic);
    let mut people = BTreeMap::new();
    for person in [LEADER, SEL, RET, RET2, EXTRA] {
        source.add_member(person, Tick::ZERO).unwrap();
        let mut individual = Individual::new(person, format!("Person {}", person.0));
        individual.relations.membership = Some(SRC);
        individual.last_event_tick = Some(Tick::ZERO);
        people.insert(person, individual);
    }
    source.capacities = vec![("operating".into(), 2)];
    source.board_weights = weights;
    for (id, person) in [(SEL_OFFICE, SEL), (RET_OFFICE, RET2)] {
        source
            .define_office(Office::new(id, format!("Office {}", id.0), 1, vec![]))
            .unwrap();
        source
            .assign(
                id,
                &Eligibility {
                    person,
                    alive: true,
                    in_custody: false,
                    skills: vec![],
                    support: 50,
                    member_of: vec![SRC],
                },
                Tick::ZERO,
                false,
            )
            .unwrap();
    }
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (GOODS, "goods")] {
        let mut definition = ResourceDefinition::stock(id, name, "stock", "unit");
        definition.transferable = true;
        catalogue.insert(definition).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let selected_account = economy
        .create_account(AccountOwner::Organization(SRC), None)
        .unwrap();
    let retained_account = economy
        .create_account(AccountOwner::Organization(SRC), None)
        .unwrap();
    for (account, resource, amount) in [
        (selected_account, CREDITS, 25),
        (selected_account, GOODS, 4),
        (retained_account, CREDITS, 11),
    ] {
        economy
            .initialize(account, resource, q(amount), "fixture")
            .unwrap();
    }
    if reserved {
        for (resource, amount) in [(CREDITS, 25), (GOODS, 4)] {
            economy
                .reserve(
                    selected_account,
                    resource,
                    q(amount),
                    "committed",
                    Tick::ZERO,
                )
                .unwrap();
        }
    }
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    if legal {
        justice
            .register_authority(AuthorityGrant {
                organization: SRC,
                competencies: vec![Competency::IssueOrder, Competency::ExecuteOrder],
                jurisdictions: vec!["district".into()],
            })
            .unwrap();
    }
    let mut world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([source]).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world.set_tick(t()).unwrap();
    Fixture {
        world,
        selected_account,
        retained_account,
    }
}

fn request(fixture: &Fixture) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source: SRC,
        target: TARGET,
        name: "Splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: LEADER,
        members: vec![LEADER, SEL],
        accounts: vec![fixture.selected_account],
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

fn roundtrip(world: &World) {
    world.validate().unwrap();
    let encoded = serde_json::to_string(world).unwrap();
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(&restored, world);
    assert_eq!(serde_json::to_string(&restored).unwrap(), encoded);
}

fn detain(world: &mut World, subject: PersonId) {
    world
        .apply_status(StatusObservation {
            input_id: "detention".into(),
            subject,
            observed_at: t(),
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
}

#[test]
fn review_dead_bootstrap_leader_must_not_load() {
    let mut fixture = fixture(vec![], false, false);
    let request = request(&fixture);
    fixture.world.split_organization(request).unwrap();
    let mut value = serde_json::to_value(&fixture.world).unwrap();
    let mut leader = fixture.world.people()[&LEADER].clone();
    leader.die(Tick::ZERO).unwrap();
    leader.validate().unwrap();
    value["people"][LEADER.0.to_string()] = serde_json::to_value(leader).unwrap();
    assert!(
        serde_json::from_value::<World>(value).is_err(),
        "accepted bootstrap-dead split leader"
    );
}

#[test]
fn review_pre_split_detained_leader_must_not_load() {
    let mut fixture = fixture(vec![], false, false);
    let request = request(&fixture);
    fixture.world.split_organization(request).unwrap();
    detain(&mut fixture.world, LEADER);
    roundtrip(&fixture.world);
    let mut value = serde_json::to_value(&fixture.world).unwrap();
    value["status"]["events"][0]["existing_split_receipts"] = serde_json::json!(0);
    assert!(
        serde_json::from_value::<World>(value).is_err(),
        "accepted leader detention ordered before split"
    );
}

fn split_merge_split(later_tick: bool) {
    let mut fixture = fixture(vec![], false, false);
    let first = request(&fixture);
    fixture.world.split_organization(first).unwrap();
    let mut merge = LifecycleRequest::merge(TARGET, SRC, RET, t());
    merge.source_authorization.actor = LEADER;
    fixture.world.merge_organizations(merge).unwrap();
    let mut next = request(&fixture);
    next.target = OrganizationId(41);
    next.offices = vec![
        fixture.world.institutions().organizations[&SRC]
            .offices
            .iter()
            .find(|office| {
                office
                    .titular
                    .iter()
                    .any(|assignment| assignment.person == SEL && assignment.end.is_none())
            })
            .unwrap()
            .id,
    ];
    next.authorization.actor = LEADER;
    if later_tick {
        next.tick = Tick::new(6);
        next.authorization.tick = next.tick;
        fixture.world.set_tick(next.tick).unwrap();
    }
    let before = fixture.world.clone();
    let result = fixture.world.split_organization(next);
    if result.is_err() {
        assert_eq!(fixture.world, before);
    }
    assert!(
        result.is_ok(),
        "rejoined member cannot authorize: {result:?}"
    );
    roundtrip(&fixture.world);
}

#[test]
fn review_rejoined_member_can_authorize_another_split() {
    split_merge_split(false);
}

#[test]
fn review_rejoined_authorizer_next_tick_control_passes() {
    split_merge_split(true);
}

#[test]
fn review_later_board_voter_departure_keeps_old_receipt_valid() {
    let mut fixture = fixture(vec![(RET, 1), (EXTRA, 1)], false, false);
    let mut first = request(&fixture);
    first.authorization.votes = vec![(EXTRA, true, 1)];
    fixture.world.split_organization(first).unwrap();
    let mut next = request(&fixture);
    next.target = OrganizationId(41);
    next.leader = EXTRA;
    next.members = vec![RET2, EXTRA];
    next.accounts = vec![fixture.retained_account];
    next.offices = vec![RET_OFFICE];
    next.authorization.votes = vec![(RET, true, 1)];
    let before = fixture.world.clone();
    let result = fixture.world.split_organization(next);
    if result.is_err() {
        assert_eq!(fixture.world, before);
    }
    assert!(
        result.is_ok(),
        "departing voter invalidates old receipt: {result:?}"
    );
    roundtrip(&fixture.world);
}

#[test]
fn review_board_weights_return_through_merge_must_work() {
    let mut fixture = fixture(vec![(LEADER, 1), (RET, 1)], false, false);
    let mut first = request(&fixture);
    first.authorization.votes = vec![(RET, true, 1)];
    fixture.world.split_organization(first).unwrap();
    let mut merge = LifecycleRequest::merge(TARGET, SRC, RET, t());
    merge.source_authorization.actor = LEADER;
    merge.successor_authorization.votes = vec![(RET, true, 1)];
    let result = fixture.world.merge_organizations(merge);
    assert!(
        result.is_ok(),
        "returning weights invalidate old split: {result:?}"
    );
    roundtrip(&fixture.world);
}

#[test]
fn review_reserved_only_plain_split_must_meet_viability() {
    let mut fixture = fixture(vec![], true, false);
    fixture
        .world
        .configure_lifecycle(LifecyclePolicy {
            required_available: vec![(CREDITS, q(20))],
            ..LifecyclePolicy::default()
        })
        .unwrap();
    let request = request(&fixture);
    let before = fixture.world.clone();
    let mut formation_control = before.clone();
    assert_eq!(
        formation_control
            .form_organization(
                request.clone(),
                SplitHoldings {
                    operating_capacity: 1,
                    ..SplitHoldings::default()
                },
                "Charter".into(),
            )
            .unwrap_err(),
        WorldError::InvalidConfiguration
    );
    assert_eq!(formation_control, before);
    let result = fixture.world.split_organization_with_capacity(request, 1);
    assert!(result.is_err(), "reserved-only split accepted: {result:?}");
    assert_eq!(fixture.world, before);
}

#[test]
fn review_source_legal_authority_is_preserved_control() {
    let mut fixture = fixture(vec![], false, true);
    let justice_before = fixture.world.justice().clone();
    let request = request(&fixture);
    fixture.world.split_organization(request).unwrap();
    assert_eq!(fixture.world.justice(), &justice_before);
    fixture
        .world
        .issue_legal_order(SRC, EXTRA, OrderAction::Custody, "district", None)
        .unwrap();
    assert_eq!(
        fixture
            .world
            .issue_legal_order(TARGET, EXTRA, OrderAction::Custody, "district", None)
            .unwrap_err(),
        WorldError::InvalidLegalOrder
    );
    roundtrip(&fixture.world);
}

#[test]
fn selected_plain_member_must_have_been_alive_but_may_be_detained() {
    let mut detained = fixture(vec![], false, false);
    detain(&mut detained.world, EXTRA);
    let mut selection = request(&detained);
    selection.members = vec![LEADER, EXTRA];
    selection.offices.clear();
    detained.world.split_organization(selection).unwrap();
    roundtrip(&detained.world);

    let mut unobserved = fixture(vec![], false, false);
    let mut selection = request(&unobserved);
    selection.members = vec![LEADER, EXTRA];
    selection.offices.clear();
    unobserved.world.split_organization(selection).unwrap();
    roundtrip(&unobserved.world);
    let mut value = serde_json::to_value(&unobserved.world).unwrap();
    // Use a valid bootstrap death rather than incompatible raw status flags.
    let mut dead = Individual::new(EXTRA, "Dead member");
    dead.relations.membership = Some(TARGET);
    dead.die(Tick::ZERO).unwrap();
    dead.validate().unwrap();
    value["people"][EXTRA.0.to_string()] = serde_json::to_value(dead).unwrap();
    assert!(serde_json::from_value::<World>(value).is_err());
}

#[test]
fn ordinary_split_ingress_replays_required_available_stock() {
    let mut fixture = fixture(vec![], true, false);
    let request = request(&fixture);
    fixture.world.split_organization(request).unwrap();
    roundtrip(&fixture.world);
    let mut value = serde_json::to_value(&fixture.world).unwrap();
    let required = serde_json::json!([[CREDITS.0, 20]]);
    value["lifecycle_policy"]["required_available"] = required.clone();
    for snapshot in value["rules_history"].as_array_mut().unwrap() {
        snapshot["lifecycle_policy"]["required_available"] = required.clone();
    }
    assert!(
        serde_json::from_value::<World>(value).is_err(),
        "ordinary split history counted reserved stock as maintenance support"
    );
}

#[test]
fn board_weight_evidence_cannot_be_removed_after_merge_back() {
    let mut fixture = fixture(vec![(LEADER, 1), (RET, 1)], false, false);
    let mut request = request(&fixture);
    request.authorization.votes = vec![(RET, true, 1)];
    fixture.world.split_organization(request).unwrap();
    let mut merge = LifecycleRequest::merge(TARGET, SRC, RET, t());
    merge.source_authorization.actor = LEADER;
    merge.successor_authorization.votes = vec![(RET, true, 1)];
    fixture.world.merge_organizations(merge).unwrap();
    roundtrip(&fixture.world);
    for evidence in [serde_json::json!([]), serde_json::json!([[LEADER.0, 2]])] {
        let mut value = serde_json::to_value(&fixture.world).unwrap();
        value["split_receipts"][0]["moved_board_weights"] = evidence;
        assert!(serde_json::from_value::<World>(value).is_err());
    }
}

#[test]
fn repeated_zero_tick_cycles_preserve_operation_phase_membership() {
    let mut fixture = fixture(vec![], false, false);
    fixture.world = World::new(
        Tick::ZERO,
        fixture.world.people().clone(),
        fixture.world.economy().clone(),
        fixture.world.institutions().clone(),
        fixture.world.justice().clone(),
        fixture.world.action_config().clone(),
        fixture.world.decision_config().clone(),
    )
    .unwrap();
    for id in 40..43 {
        let mut request = request(&fixture);
        request.target = OrganizationId(id);
        request.tick = Tick::ZERO;
        request.authorization.tick = Tick::ZERO;
        request.authorization.actor = LEADER;
        request.offices = vec![
            fixture.world.institutions().organizations[&SRC]
                .offices
                .iter()
                .find(|office| {
                    office
                        .titular
                        .iter()
                        .any(|assignment| assignment.person == SEL && assignment.end.is_none())
                })
                .unwrap()
                .id,
        ];
        fixture.world.split_organization(request).unwrap();
        roundtrip(&fixture.world);
        let mut merge = LifecycleRequest::merge(OrganizationId(id), SRC, RET, Tick::ZERO);
        merge.source_authorization.actor = LEADER;
        fixture.world.merge_organizations(merge).unwrap();
        roundtrip(&fixture.world);
    }
}
