use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        AuthorizationRequest, GovernancePolicy, Institutions, LifecycleMode, Organization,
    },
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        DepartureInput, DepartureReceipt, InternalGroupFormationRequest, LifecycleRequest,
        OrganizationSplitRequest, World,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const A: OrganizationId = OrganizationId(1);
const B: OrganizationId = OrganizationId(2);
const C: OrganizationId = OrganizationId(3);

fn board() -> GovernancePolicy {
    GovernancePolicy::Board {
        quorum_weight: 1,
        majority_weight: 1,
    }
}

fn fixture() -> (World, AccountId) {
    let mut a = Organization::new(A, "Board", board()).unwrap();
    let mut b = Organization::new(
        B,
        "Successor",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    let mut people = BTreeMap::new();
    for (org, ids) in [(&mut a, 1..=5), (&mut b, 6..=6)] {
        org.set_lifecycle_mode(LifecycleMode::Dynamic);
        org.capacities = vec![("operating".into(), 4)];
        for id in ids {
            org.add_member(PersonId(id), Tick::ZERO).unwrap();
            let mut person = Individual::new(PersonId(id), format!("Person {id}"));
            person.relations.membership = Some(org.id);
            people.insert(person.id, person);
        }
    }
    a.board_weights = vec![
        (PersonId(1), 3),
        (PersonId(2), 2),
        (PersonId(3), 5),
        (PersonId(4), 7),
        (PersonId(5), 1),
    ];
    let mut catalogue = Catalogue::new(1);
    let mut stock = ResourceDefinition::stock(ResourceId(1), "stock", "stock", "unit");
    stock.transferable = true;
    catalogue.insert(stock).unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(A), None)
        .unwrap();
    economy
        .initialize(
            account,
            ResourceId(1),
            Quantity::from_scaled(40).unwrap(),
            "fixture",
        )
        .unwrap();
    (
        World::new(
            Tick::ZERO,
            people,
            economy,
            Institutions::new([a, b]).unwrap(),
            Justice::new(LegalProfile::default()).unwrap(),
            ActionTemplateConfig {
                version: 1,
                templates: vec![],
            },
            DecisionConfig::default(),
        )
        .unwrap(),
        account,
    )
}

fn authorization(actor: u64, weight: u64, tick: Tick) -> AuthorizationRequest {
    AuthorizationRequest {
        actor: PersonId(actor),
        local_scope: true,
        amount: 0,
        tick,
        votes: vec![(PersonId(actor), true, weight)],
    }
}

fn group(
    parent: OrganizationId,
    actor: u64,
    weight: u64,
    leader: u64,
    tick: Tick,
) -> InternalGroupFormationRequest {
    InternalGroupFormationRequest {
        parent,
        id: 7,
        name: "Coalition".into(),
        leader: PersonId(leader),
        members: vec![PersonId(leader)],
        authorization: authorization(actor, weight, tick),
        tick,
    }
}

fn split(world: &World, account: AccountId, actor: u64, weight: u64) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source: A,
        target: C,
        name: "Split board".into(),
        target_governance: board(),
        target_office_id: None,
        leader: PersonId(1),
        members: vec![PersonId(1), PersonId(2)],
        accounts: vec![account],
        offices: vec![],
        authorization: authorization(actor, weight, world.tick()),
        tick: world.tick(),
    }
}

fn departure(world: &World, subject: u64, organization: OrganizationId) -> DepartureInput {
    DepartureInput {
        input_id: format!("leave-{subject}"),
        subject: PersonId(subject),
        organization,
        observed_at: world.tick(),
        source: "resolved host".into(),
        proof: "confirmed".into(),
    }
}

fn snapshot(world: &World) -> Value {
    serde_json::to_value(world).unwrap()
}
fn roundtrip(world: &World) {
    world.validate().unwrap();
    assert_eq!(
        serde_json::from_value::<World>(snapshot(world)).unwrap(),
        *world
    );
}
fn reject(world: &World, value: Value) {
    assert_eq!(value["economy"], snapshot(world)["economy"]);
    serde_json::from_value::<Institutions>(value["institutions"].clone()).unwrap();
    assert!(serde_json::from_value::<World>(value).is_err());
}
fn reseal(value: &mut Value) {
    let receipt: DepartureReceipt =
        serde_json::from_value(value["departure_journal"]["receipts"][0].clone()).unwrap();
    value["institutions"]["history"][receipt.phase_history_index] = json!(format!(
        "world_departure_phase:{}",
        serde_json::to_string(&receipt).unwrap()
    ));
}

#[test]
fn board_group_voter_departure_preserves_exact_historical_standing_and_rejects_forgeries() {
    for later in [0, 1] {
        let (mut world, account) = fixture();
        world
            .create_internal_group(group(A, 3, 5, 4, Tick::ZERO))
            .unwrap();
        roundtrip(&world);
        world.set_tick(Tick::new(later)).unwrap();
        let economy = world.economy().clone();
        let receipt = world.record_departure(departure(&world, 3, A)).unwrap();
        assert_eq!(receipt.ended_board_weight, Some(5));
        assert!(
            !world.institutions().organizations[&A]
                .board_weights
                .iter()
                .any(|(p, _)| *p == PersonId(3))
        );
        assert_eq!(world.economy(), &economy);
        roundtrip(&world);
        let mut wrong_weight = snapshot(&world);
        wrong_weight["departure_journal"]["receipts"][0]["ended_board_weight"] = json!(6);
        let history = wrong_weight["institutions"]["organizations"]["1"]["history"]
            .as_array_mut()
            .unwrap();
        let ending = history
            .iter_mut()
            .find(|e| **e == json!("board_share_ended:3:5"))
            .unwrap();
        *ending = json!("board_share_ended:3:6");
        reseal(&mut wrong_weight);
        reject(&world, wrong_weight);
        let mut erased_standing = snapshot(&world);
        erased_standing["departure_journal"]["receipts"][0]["ended_board_weight"] = Value::Null;
        erased_standing["institutions"]["organizations"]["1"]["history"]
            .as_array_mut()
            .unwrap()
            .retain(|e| *e != json!("board_share_ended:3:5"));
        reseal(&mut erased_standing);
        reject(&world, erased_standing);
        let mut extra = snapshot(&world);
        extra["institutions"]["organizations"]["1"]["history"]
            .as_array_mut()
            .unwrap()
            .push(json!("board_share_ended:3:5"));
        reject(&world, extra);
        let mut reordered = snapshot(&world);
        let history = reordered["institutions"]["history"].as_array_mut().unwrap();
        let g = history
            .iter()
            .position(|e| {
                e.as_str()
                    .unwrap()
                    .starts_with("world_internal_group_created:")
            })
            .unwrap();
        let d = receipt.phase_history_index;
        history.swap(g, d);
        reordered["departure_journal"]["receipts"][0]["phase_history_index"] = json!(g);
        reseal(&mut reordered);
        reject(&world, reordered);
        let before = snapshot(&world);
        let mut new_group = group(A, 3, 5, 4, world.tick());
        new_group.id = 8;
        assert!(world.create_internal_group(new_group).is_err());
        assert_eq!(snapshot(&world), before);
        let mut request = split(&world, account, 4, 7);
        request.authorization.votes = vec![(PersonId(3), true, 5)];
        assert!(world.split_organization(request).is_err());
        assert_eq!(snapshot(&world), before);
        world
            .split_organization(split(&world, account, 4, 7))
            .unwrap();
        roundtrip(&world);
    }
}

#[test]
fn historical_board_split_voter_may_leave_at_the_same_or_next_tick() {
    for later in [0, 1] {
        let (mut world, account) = fixture();
        world
            .split_organization(split(&world, account, 3, 5))
            .unwrap();
        roundtrip(&world);
        world.set_tick(Tick::new(later)).unwrap();
        world.record_departure(departure(&world, 3, A)).unwrap();
        roundtrip(&world);
    }
}

#[test]
fn split_merge_depart_and_imported_prefix_reconstruct_original_board_weights() {
    for imported in [false, true] {
        for later in [false, true] {
            let (mut world, account) = fixture();
            world
                .split_organization(split(&world, account, 3, 5))
                .unwrap();
            world
                .create_internal_group(group(C, 1, 3, 2, Tick::ZERO))
                .unwrap();
            let mut merge = LifecycleRequest::merge(C, B, PersonId(6), Tick::ZERO);
            merge.source_authorization = authorization(1, 3, Tick::ZERO);
            world.merge_organizations(merge).unwrap();
            roundtrip(&world);
            if imported {
                let mut legacy = snapshot(&world);
                legacy["schema_version"] = json!(10);
                legacy.as_object_mut().unwrap().remove("departure_journal");
                world = serde_json::from_value(legacy).unwrap();
                roundtrip(&world);
            }
            if later {
                world.set_tick(Tick::new(1)).unwrap();
            }
            let receipt = world.record_departure(departure(&world, 1, B)).unwrap();
            assert_eq!(receipt.ended_board_weight, Some(3));
            assert!(
                world.institutions().organizations[&C]
                    .board_weights
                    .contains(&(PersonId(1), 3)),
                "dissolved source retains historical weights, not current standing"
            );
            assert!(
                !world.institutions().organizations[&B]
                    .board_weights
                    .iter()
                    .any(|(p, _)| *p == PersonId(1))
            );
            roundtrip(&world);
            let before = snapshot(&world);
            let mut stale = departure(&world, 1, C);
            stale.input_id = "stale-source".into();
            assert!(world.record_departure(stale).is_err());
            assert_eq!(snapshot(&world), before);
        }
    }
}

#[test]
fn board_departure_before_merge_does_not_move_the_departed_person_or_weight() {
    for later in [false, true] {
        let (mut world, _) = fixture();
        world
            .create_internal_group(group(A, 3, 5, 4, Tick::ZERO))
            .unwrap();
        if later {
            world.set_tick(Tick::new(1)).unwrap();
        }
        world.record_departure(departure(&world, 3, A)).unwrap();
        let mut merge = LifecycleRequest::merge(A, B, PersonId(6), world.tick());
        merge.source_authorization = authorization(4, 7, world.tick());
        world.merge_organizations(merge).unwrap();
        assert_eq!(world.people()[&PersonId(3)].relations.membership, None);
        assert!(
            !world.institutions().organizations[&B]
                .board_weights
                .iter()
                .any(|(p, _)| *p == PersonId(3))
        );
        roundtrip(&world);
        let mut erased = snapshot(&world);
        erased["departure_journal"]["receipts"] = json!([]);
        erased["people"]["3"]["desertion_history"] = json!([]);
        erased["institutions"]["history"]
            .as_array_mut()
            .unwrap()
            .retain(|e| !e.as_str().unwrap().starts_with("world_departure_phase:"));
        reject(&world, erased);
    }
}

#[test]
fn unreceipted_board_weight_change_cannot_replace_bootstrap_standing() {
    let (world, _) = fixture();
    roundtrip(&world);
    let mut changed = snapshot(&world);
    changed["institutions"]["organizations"]["1"]["board_weights"][2][1] = json!(6);
    reject(&world, changed);
}

#[test]
fn charismatic_departure_preserves_earlier_static_support_without_inventing_a_leader() {
    for later in [false, true] {
        let (base, _) = fixture();
        let mut institutions = base.institutions().clone();
        institutions.organizations.get_mut(&A).unwrap().governance =
            GovernancePolicy::Charismatic {
                leader: PersonId(1),
                minimum_support: 0,
            };
        let mut world = World::new(
            Tick::ZERO,
            base.people().clone(),
            base.economy().clone(),
            institutions,
            base.justice().clone(),
            base.action_config().clone(),
            base.decision_config().clone(),
        )
        .unwrap();
        let mut request = group(A, 1, 3, 4, Tick::ZERO);
        request.authorization.votes.clear(); // Charismatic authority is not a weighted ballot.
        world.create_internal_group(request).unwrap();
        if later {
            world.set_tick(Tick::new(1)).unwrap();
        }
        world.record_departure(departure(&world, 1, A)).unwrap();
        assert_eq!(
            world.institutions().organizations[&A].governance,
            GovernancePolicy::Charismatic {
                leader: PersonId(1),
                minimum_support: 0
            }
        );
        roundtrip(&world);
        let before = snapshot(&world);
        let mut unauthorized = group(A, 4, 7, 4, world.tick());
        unauthorized.id = 8;
        unauthorized.authorization.votes.clear();
        assert!(world.create_internal_group(unauthorized).is_err());
        assert_eq!(snapshot(&world), before);
    }
}

#[test]
fn board_source_merge_without_any_departure_preserves_historical_weight_control() {
    let (mut world, _) = fixture();
    roundtrip(&world);
    assert!(world.departure_receipts().is_empty());
    let before = world.clone();
    let mut merge = LifecycleRequest::merge(A, B, PersonId(6), Tick::ZERO);
    merge.source_authorization = authorization(4, 7, Tick::ZERO);
    let result = world.merge_organizations(merge);
    if result.is_err() {
        assert_eq!(world, before, "failed merge is atomic");
    }
    assert!(
        result.is_ok(),
        "genuine Board source merge fails even without departure: {result:?}"
    );
    assert!(world.institutions().organizations[&A].dissolved);
    assert_eq!(
        world.institutions().organizations[&A].board_weights,
        before.institutions().organizations[&A].board_weights
    );
    roundtrip(&world);
}
