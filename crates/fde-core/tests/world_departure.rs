use std::collections::BTreeMap;

use fde_core::{
    economy::Economy,
    institutions::{
        AssignmentEndReason, AuthorizationRequest, Eligibility, GovernancePolicy, Institutions,
        LifecycleMode, Office, Organization,
    },
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual, LegalStatus},
    resources::Catalogue,
    world::{
        DepartureInput, InternalGroupFormationRequest, LifeChange, StatusObservation, World,
        WorldError,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Tick};

fn fixture(count: u64, coholder: bool) -> World {
    let mut org = Organization::new(
        OrganizationId(1),
        "Guard",
        GovernancePolicy::Hierarchical {
            office: OfficeId(1),
        },
    )
    .unwrap();
    org.set_lifecycle_mode(LifecycleMode::Dynamic);
    let mut people = BTreeMap::new();
    for id in 1..=count {
        org.add_member(PersonId(id), Tick::ZERO).unwrap();
        let mut person = Individual::new(PersonId(id), format!("person{id}"));
        person.relations.membership = Some(org.id);
        person.relations.employment = Some(org.id);
        person.relations.protection = Some(org.id);
        person.relations.supplied_by = vec![org.id];
        people.insert(person.id, person);
    }
    org.define_office(Office::new(
        OfficeId(1),
        "Commander",
        if coholder { 2 } else { 1 },
        vec![],
    ))
    .unwrap();
    for id in 1..=if coholder { 2 } else { 1 } {
        org.assign(
            OfficeId(1),
            &Eligibility {
                person: PersonId(id),
                alive: true,
                in_custody: false,
                skills: vec![],
                support: 50,
                member_of: vec![org.id],
            },
            Tick::ZERO,
            false,
        )
        .unwrap();
    }
    World::new(
        Tick::ZERO,
        people,
        Economy::new(Catalogue::new(1)),
        Institutions::new([org]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap()
}

fn departure(person: u64) -> DepartureInput {
    DepartureInput {
        input_id: format!("leave-{person}"),
        subject: PersonId(person),
        organization: OrganizationId(1),
        observed_at: Tick::ZERO,
        source: "resolved-host".into(),
        proof: "confirmed departure".into(),
    }
}

fn status(person: u64, change: LifeChange) -> StatusObservation {
    StatusObservation {
        input_id: format!("{change:?}-{person}"),
        subject: PersonId(person),
        observed_at: Tick::ZERO,
        change,
        source: "host".into(),
        proof: "confirmed".into(),
    }
}

fn snapshot(world: &World) -> serde_json::Value {
    serde_json::to_value(world).unwrap()
}
fn roundtrip(world: &World) {
    assert_eq!(
        &serde_json::from_value::<World>(snapshot(world)).unwrap(),
        world
    );
}

#[test]
fn departure_preserves_custody_and_all_nonmembership_relations() {
    let mut world = fixture(3, false);
    world.apply_status(status(3, LifeChange::Detained)).unwrap();
    let before = world.people()[&PersonId(3)].clone();
    let economy = world.economy().clone();
    let justice = world.justice().clone();
    world.record_departure(departure(3)).unwrap();
    let after = &world.people()[&PersonId(3)];
    assert_eq!(after.relations.membership, None);
    let mut relations = before.relations.clone();
    relations.membership = None;
    assert_eq!(after.relations, relations);
    assert_eq!(after.legal_status, before.legal_status);
    assert!(matches!(after.legal_status, LegalStatus::Detained { .. }));
    assert_eq!(after.life, before.life);
    assert_eq!(after.reputation_history, before.reputation_history);
    assert_eq!(after.beliefs, before.beliefs);
    assert_eq!(after.desertion_history, vec![Tick::ZERO]);
    assert_eq!(world.economy(), &economy);
    assert_eq!(world.justice(), &justice);
    assert_eq!(world.departure_receipts().len(), 1);
    roundtrip(&world);
}

#[test]
fn exact_retry_survives_later_ticks_and_conflicting_ids_are_atomic() {
    let mut world = fixture(3, false);
    let input = departure(3);
    let receipt = world.record_departure(input.clone()).unwrap();
    world.set_tick(Tick::new(5)).unwrap();
    let before = snapshot(&world);
    assert_eq!(world.record_departure(input.clone()).unwrap(), receipt);
    let mut conflict = input;
    conflict.proof.push('!');
    assert_eq!(
        world.record_departure(conflict),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(snapshot(&world), before);
    roundtrip(&world);
}

#[test]
fn invalid_departure_inputs_reject_without_changing_any_store() {
    let mut world = fixture(3, false);
    for field in 0..6 {
        let mut input = departure(3);
        match field {
            0 => input.input_id.clear(),
            1 => input.source.clear(),
            2 => input.proof.clear(),
            3 => input.organization = OrganizationId(2),
            4 => input.observed_at = Tick::new(1),
            _ => input.subject = PersonId(4),
        }
        let before = snapshot(&world);
        assert!(world.record_departure(input).is_err());
        assert_eq!(snapshot(&world), before);
    }
    world.apply_status(status(3, LifeChange::Dead)).unwrap();
    let before = snapshot(&world);
    assert!(world.record_departure(departure(3)).is_err());
    assert_eq!(snapshot(&world), before);
    let mut live = fixture(3, false);
    live.record_departure(departure(3)).unwrap();
    let mut duplicate = departure(3);
    duplicate.input_id = "new-id".into();
    let before = snapshot(&live);
    assert!(live.record_departure(duplicate).is_err());
    assert_eq!(snapshot(&live), before);
}

#[test]
fn sole_titular_gets_successor_and_exact_departure_end_reason() {
    let mut world = fixture(3, false);
    world.record_departure(departure(1)).unwrap();
    let office = &world.institutions().organizations[&OrganizationId(1)].offices[0];
    assert!(
        office
            .titular
            .iter()
            .any(|a| a.person == PersonId(2) && a.end.is_none() && !a.temporary)
    );
    assert!(office.history.iter().any(|a| a.person == PersonId(1)
        && a.end == Some(Tick::ZERO)
        && a.end_reason == Some(AssignmentEndReason::Departure)));
    world.apply_status(status(2, LifeChange::Dead)).unwrap();
    roundtrip(&world);
}

#[test]
fn sole_titular_without_candidate_leaves_explicit_vacancy() {
    let mut world = fixture(1, false);
    world.record_departure(departure(1)).unwrap();
    let org = &world.institutions().organizations[&OrganizationId(1)];
    assert!(org.offices[0].titular.iter().all(|a| a.end.is_some()));
    assert!(
        org.history
            .iter()
            .any(|entry| entry == "vacancy:no_eligible_successor")
    );
    roundtrip(&world);
}

#[test]
fn coholder_is_preserved_without_extra_appointment() {
    let mut world = fixture(3, true);
    world.record_departure(departure(1)).unwrap();
    let office = &world.institutions().organizations[&OrganizationId(1)].offices[0];
    assert_eq!(
        office
            .titular
            .iter()
            .filter(|a| a.end.is_none())
            .map(|a| a.person)
            .collect::<Vec<_>>(),
        vec![PersonId(2)]
    );
    assert!(office.acting.is_empty());
    roundtrip(&world);
}

fn reject_omitted_departure_service(mut world: World, person: u64, acting: bool) {
    let receipt = world.record_departure(departure(person)).unwrap();
    assert_eq!(receipt.ended_service.len(), 1);
    assert_eq!(receipt.ended_service[0].temporary, acting);
    if acting {
        assert_eq!(receipt.acting_replacements.len(), 1);
    } else {
        assert_eq!(receipt.office_outcomes.len(), 1);
    }
    roundtrip(&world);
    let original = snapshot(&world);
    // Both are structurally supported reasons, but neither has a real cause
    // for this tenure. Changing the mirrored reason must not hide its scope.
    for reason in ["guilty_finding", "death"] {
        let mut forged = original.clone();
        forged["departure_journal"]["receipts"][0]["ended_service"] = serde_json::json!([]);
        forged["departure_journal"]["receipts"][0]["office_outcomes"] = serde_json::json!([]);
        forged["departure_journal"]["receipts"][0]["acting_replacements"] = serde_json::json!([]);
        let office = &mut forged["institutions"]["organizations"]["1"]["offices"][0];
        for table in [if acting { "acting" } else { "titular" }, "history"] {
            let mut changed = 0;
            for row in office[table].as_array_mut().unwrap() {
                if row["person"] == serde_json::json!(person) && row["end_reason"] == "departure" {
                    row["end_reason"] = serde_json::json!(reason);
                    changed += 1;
                }
            }
            assert_eq!(changed, 1);
        }
        reseal_departure(&mut forged);
        for (field, value) in original["departure_journal"].as_object().unwrap() {
            if field != "receipts" {
                assert_eq!(&forged["departure_journal"][field], value, "anchor {field}");
            }
        }
        let phase = receipt.phase_history_index;
        for (index, marker) in original["institutions"]["history"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            if index != phase {
                assert_eq!(&forged["institutions"]["history"][index], marker);
            }
        }
        for field in ["people", "economy", "justice"] {
            assert_eq!(forged[field], original[field], "unchanged {field}");
        }
        serde_json::from_value::<Institutions>(forged["institutions"].clone()).unwrap();
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "omitted {} service with uncaused {reason} must reject",
            if acting { "acting" } else { "titular" }
        );
    }
}

#[test]
fn coholder_departure_cannot_omit_all_service_and_outcomes_by_relabeling_its_ending() {
    reject_omitted_departure_service(fixture(2, true), 1, false);
}

#[test]
fn acting_departure_cannot_omit_all_service_and_replacement_by_relabeling_its_ending() {
    let mut world = fixture(3, false);
    world.apply_status(status(1, LifeChange::Detained)).unwrap();
    reject_omitted_departure_service(world, 2, true);
}

#[test]
fn departing_suspended_titular_preserves_existing_temporary_cover() {
    let mut world = fixture(3, false);
    world.apply_status(status(1, LifeChange::Detained)).unwrap();
    let acting = world.institutions().organizations[&OrganizationId(1)].offices[0]
        .acting
        .clone();
    world.record_departure(departure(1)).unwrap();
    assert_eq!(
        world.institutions().organizations[&OrganizationId(1)].offices[0].acting,
        acting
    );
    world.apply_status(status(1, LifeChange::Released)).unwrap();
    assert_eq!(world.people()[&PersonId(1)].relations.membership, None);
    roundtrip(&world);
}

#[test]
fn departing_acting_service_is_replaced_without_removing_suspended_titular() {
    let mut world = fixture(3, false);
    world.apply_status(status(1, LifeChange::Detained)).unwrap();
    world.record_departure(departure(2)).unwrap();
    let office = &world.institutions().organizations[&OrganizationId(1)].offices[0];
    assert!(
        office
            .titular
            .iter()
            .any(|a| a.person == PersonId(1) && a.end.is_none() && a.suspended)
    );
    assert!(
        office
            .acting
            .iter()
            .any(|a| a.person == PersonId(3) && a.end.is_none() && a.temporary)
    );
    assert!(
        office.history.iter().any(
            |a| a.person == PersonId(2) && a.end_reason == Some(AssignmentEndReason::Departure)
        )
    );
    roundtrip(&world);
}

fn group(actor: u64, members: Vec<PersonId>) -> InternalGroupFormationRequest {
    InternalGroupFormationRequest {
        parent: OrganizationId(1),
        id: 7,
        name: "Coalition".into(),
        leader: members[0],
        members,
        authorization: AuthorizationRequest {
            actor: PersonId(actor),
            local_scope: true,
            amount: 0,
            tick: Tick::ZERO,
            votes: vec![],
        },
        tick: Tick::ZERO,
    }
}

#[test]
fn original_group_leader_and_authorizer_may_leave_even_the_last_member() {
    let mut world = fixture(3, false);
    world
        .create_internal_group(group(1, vec![PersonId(1)]))
        .unwrap();
    world.record_departure(departure(1)).unwrap();
    assert!(world.institutions().internal_groups[&7].members.is_empty());
    assert_eq!(
        world.institutions().internal_groups[&7]
            .history
            .iter()
            .filter(|e| *e == "member_left:1")
            .count(),
        1
    );
    roundtrip(&world);
    let before = snapshot(&world);
    let mut request = group(2, vec![PersonId(1)]);
    request.id = 8;
    assert!(world.create_internal_group(request).is_err());
    assert_eq!(snapshot(&world), before);
}

#[test]
fn erasing_receipt_marker_and_desertion_cannot_orphan_real_membership_ending() {
    let mut world = fixture(3, false);
    world.record_departure(departure(3)).unwrap();
    roundtrip(&world);
    let mut forged = snapshot(&world);
    forged["departure_journal"]["receipts"] = serde_json::json!([]);
    forged["people"]["3"]["desertion_history"] = serde_json::json!([]);
    forged["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .retain(|e| !e.as_str().unwrap().starts_with("world_departure_phase:"));
    assert!(serde_json::from_value::<World>(forged).is_err());
}

fn reseal_departure(value: &mut serde_json::Value) {
    let receipt: fde_core::world::DepartureReceipt =
        serde_json::from_value(value["departure_journal"]["receipts"][0].clone()).unwrap();
    let index = receipt.phase_history_index;
    value["institutions"]["history"][index] = serde_json::json!(format!(
        "world_departure_phase:{}",
        serde_json::to_string(&receipt).unwrap()
    ));
}

#[test]
fn successor_outcome_cannot_be_erased_even_with_resealed_marker() {
    let mut world = fixture(3, false);
    world.record_departure(departure(1)).unwrap();
    roundtrip(&world);
    let mut forged = snapshot(&world);
    forged["departure_journal"]["receipts"][0]["office_outcomes"] = serde_json::json!([]);
    reseal_departure(&mut forged);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn successor_cannot_authorize_group_before_its_actual_departure_phase() {
    let mut world = fixture(3, false);
    world.record_departure(departure(1)).unwrap();
    world
        .create_internal_group(group(2, vec![PersonId(2)]))
        .unwrap();
    roundtrip(&world);
    let mut forged = snapshot(&world);
    let history = forged["institutions"]["history"].as_array_mut().unwrap();
    let departure_phase = history
        .iter()
        .position(|e| e.as_str().unwrap().starts_with("world_departure_phase:"))
        .unwrap();
    let group_phase = history
        .iter()
        .position(|e| {
            e.as_str()
                .unwrap()
                .starts_with("world_internal_group_created:")
        })
        .unwrap();
    history.swap(departure_phase, group_phase);
    forged["departure_journal"]["receipts"][0]["phase_history_index"] =
        serde_json::json!(group_phase);
    reseal_departure(&mut forged);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn ordinary_group_departure_and_raw_orphan_closures() {
    let mut world = fixture(4, false);
    world
        .create_internal_group(group(1, vec![PersonId(1), PersonId(3)]))
        .unwrap();
    world.record_departure(departure(3)).unwrap();
    assert_eq!(
        world.institutions().internal_groups[&7].members,
        vec![PersonId(1)]
    );
    roundtrip(&world);
    for kind in 0..3 {
        let mut forged = snapshot(&world);
        match kind {
            0 => forged["people"]["4"]["desertion_history"] = serde_json::json!([0]),
            1 => forged["institutions"]["organizations"]["1"]["history"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!("member_left:4:0")),
            _ => forged["institutions"]["internal_groups"]["7"]["history"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!("member_left:4")),
        }
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "orphan kind {kind}"
        );
    }
}

fn same_tick_cycle_fixture() -> (World, fde_core::economy::AccountId) {
    use fde_core::{economy::AccountOwner, resources::ResourceDefinition};
    use fde_types::{Quantity, ResourceId};

    let mut source = Organization::new(
        OrganizationId(1),
        "Source",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    source.set_lifecycle_mode(LifecycleMode::Dynamic);
    source.capacities = vec![("operating".into(), 2)];
    let mut people = BTreeMap::new();
    for id in 1..=3 {
        source.add_member(PersonId(id), Tick::ZERO).unwrap();
        let mut person = Individual::new(PersonId(id), format!("Person {id}"));
        person.relations.membership = Some(source.id);
        people.insert(person.id, person);
    }
    let mut catalogue = Catalogue::new(1);
    let mut stock = ResourceDefinition::stock(ResourceId(1), "stock", "stock", "unit");
    stock.transferable = true;
    catalogue.insert(stock).unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(source.id), None)
        .unwrap();
    economy
        .initialize(
            account,
            ResourceId(1),
            Quantity::from_scaled(10).unwrap(),
            "fixture",
        )
        .unwrap();
    let world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([source]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    (world, account)
}

fn same_tick_cycle(
    world: &mut World,
    account: fde_core::economy::AccountId,
    target: OrganizationId,
) {
    use fde_core::world::{LifecycleRequest, OrganizationSplitRequest};
    world
        .split_organization(OrganizationSplitRequest {
            source: OrganizationId(1),
            target,
            name: format!("Target {}", target.0),
            target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
            target_office_id: None,
            leader: PersonId(1),
            members: vec![PersonId(1), PersonId(2)],
            accounts: vec![account],
            offices: vec![],
            authorization: AuthorizationRequest {
                actor: PersonId(3),
                local_scope: true,
                amount: 0,
                tick: Tick::ZERO,
                votes: vec![],
            },
            tick: Tick::ZERO,
        })
        .unwrap();
    roundtrip(world);
    let mut merge = LifecycleRequest::merge(target, OrganizationId(1), PersonId(3), Tick::ZERO);
    merge.source_authorization.actor = PersonId(1);
    world.merge_organizations(merge).unwrap();
    roundtrip(world);
}

fn duplicate_closed_membership(world: &World) -> serde_json::Value {
    let mut forged = snapshot(world);
    let rows = forged["institutions"]["organizations"]["1"]["members"]
        .as_array_mut()
        .unwrap();
    let row = rows
        .iter()
        .find(|row| row["person"] == 1 && row["left"] == 0)
        .unwrap()
        .clone();
    let index = rows.iter().position(|candidate| *candidate == row).unwrap();
    rows.insert(index, row);
    forged
}

fn reject_membership_closure(world: &World, forged: serde_json::Value) {
    let institutions: Institutions =
        serde_json::from_value(forged["institutions"].clone()).unwrap();
    institutions.validate().unwrap();
    assert_eq!(forged["economy"], snapshot(world)["economy"]);
    let error = serde_json::from_value::<World>(forged).unwrap_err();
    assert!(error.to_string().contains("InvalidReceipt"), "{error}");
}

#[test]
fn extra_identical_membership_cannot_borrow_an_existing_transform() {
    let (mut world, account) = same_tick_cycle_fixture();
    same_tick_cycle(&mut world, account, OrganizationId(2));
    reject_membership_closure(&world, duplicate_closed_membership(&world));
}

#[test]
fn repeated_same_tick_tenures_have_exact_event_multiplicity_and_windows() {
    let (mut world, account) = same_tick_cycle_fixture();
    for target in 2..=4 {
        same_tick_cycle(&mut world, account, OrganizationId(target));
    }
    assert_eq!(
        world.institutions().organizations[&OrganizationId(1)]
            .members
            .iter()
            .filter(|m| m.person == PersonId(1)
                && m.joined == Tick::ZERO
                && m.left == Some(Tick::ZERO))
            .count(),
        3
    );
    reject_membership_closure(&world, duplicate_closed_membership(&world));
    let mut missing = snapshot(&world);
    let rows = missing["institutions"]["organizations"]["1"]["members"]
        .as_array_mut()
        .unwrap();
    let index = rows
        .iter()
        .position(|row| row["person"] == 1 && row["left"] == 0)
        .unwrap();
    rows.remove(index);
    reject_membership_closure(&world, missing);
    let mut wrong_window = snapshot(&world);
    wrong_window["split_receipts"][1]["lifecycle_sequence"] = serde_json::json!(0);
    assert!(serde_json::from_value::<World>(wrong_window).is_err());
}

#[test]
fn imported_cycle_boundaries_preserve_new_identical_tenure_occurrences() {
    let (mut world, account) = same_tick_cycle_fixture();
    same_tick_cycle(&mut world, account, OrganizationId(2));
    let mut legacy = snapshot(&world);
    legacy["schema_version"] = serde_json::json!(10);
    legacy.as_object_mut().unwrap().remove("departure_journal");
    let mut imported: World = serde_json::from_value(legacy).unwrap();
    roundtrip(&imported);
    for target in 3..=4 {
        same_tick_cycle(&mut imported, account, OrganizationId(target));
    }
    reject_membership_closure(&imported, duplicate_closed_membership(&imported));
    let mut wrong_bootstrap_window = snapshot(&imported);
    wrong_bootstrap_window["departure_journal"]["bootstrap_split_receipts"] = serde_json::json!(2);
    reject_membership_closure(&imported, wrong_bootstrap_window);
}

fn phase_fixture(governance: GovernancePolicy) -> (World, fde_core::economy::AccountId) {
    let (base, account) = same_tick_cycle_fixture();
    let mut institutions = base.institutions().clone();
    let source = institutions
        .organizations
        .get_mut(&OrganizationId(1))
        .unwrap();
    source.governance = governance;
    let mut people = base.people().clone();
    for id in 4..=5 {
        source.add_member(PersonId(id), Tick::ZERO).unwrap();
        let mut person = Individual::new(PersonId(id), format!("Person {id}"));
        person.relations.membership = Some(source.id);
        people.insert(person.id, person);
    }
    (
        World::new(
            Tick::ZERO,
            people,
            base.economy().clone(),
            institutions,
            base.justice().clone(),
            base.action_config().clone(),
            base.decision_config().clone(),
        )
        .unwrap(),
        account,
    )
}

fn phase_split(
    world: &World,
    account: fde_core::economy::AccountId,
    council: bool,
    departing_authorizer: bool,
) -> fde_core::world::OrganizationSplitRequest {
    fde_core::world::OrganizationSplitRequest {
        source: OrganizationId(1),
        target: OrganizationId(2),
        name: "Target".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: PersonId(1),
        members: vec![PersonId(1), PersonId(2)],
        accounts: vec![account],
        offices: vec![],
        authorization: AuthorizationRequest {
            actor: PersonId(if !council && departing_authorizer {
                3
            } else {
                5
            }),
            local_scope: true,
            amount: 0,
            tick: world.tick(),
            votes: if council {
                vec![(PersonId(if departing_authorizer { 3 } else { 5 }), true, 1)]
            } else {
                vec![]
            },
        },
        tick: world.tick(),
    }
}

fn phase_governance(council: bool) -> GovernancePolicy {
    if council {
        GovernancePolicy::Council {
            quorum: 1,
            majority: 1,
        }
    } else {
        GovernancePolicy::Decentralized { local_limit: 10 }
    }
}

#[test]
fn merge_closure_cannot_be_replaced_by_a_resealed_old_owner_departure() {
    use fde_core::world::LifecycleRequest;
    let (base, _) = phase_fixture(phase_governance(false));
    let mut institutions = base.institutions().clone();
    let mut target =
        Organization::new(OrganizationId(2), "Successor", phase_governance(false)).unwrap();
    target.set_lifecycle_mode(LifecycleMode::Dynamic);
    target.capacities = vec![("operating".into(), 1)];
    target.add_member(PersonId(6), Tick::ZERO).unwrap();
    institutions.organizations.insert(target.id, target);
    let mut people = base.people().clone();
    let mut actor = Individual::new(PersonId(6), "Successor member");
    actor.relations.membership = Some(OrganizationId(2));
    people.insert(actor.id, actor);
    let mut world = World::new(
        Tick::ZERO,
        people,
        base.economy().clone(),
        institutions,
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    let mut merge = LifecycleRequest::merge(
        OrganizationId(1),
        OrganizationId(2),
        PersonId(6),
        Tick::ZERO,
    );
    merge.source_authorization.actor = PersonId(3);
    world.merge_organizations(merge).unwrap();
    roundtrip(&world);
    let mut genuine = world.clone();
    let mut input = departure(1);
    input.organization = OrganizationId(2);
    let receipt = genuine.record_departure(input).unwrap();
    roundtrip(&genuine);
    let mut forged_receipt = receipt;
    forged_receipt.input.organization = OrganizationId(1);
    let mut forged = snapshot(&world);
    forged["people"]["1"]["desertion_history"] = serde_json::json!([0]);
    forged["people"]["1"]["last_event_tick"] = serde_json::json!(0);
    forged["institutions"]["organizations"]["1"]["history"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!("member_left:1:0"));
    forged["departure_journal"]["receipts"] = serde_json::json!([forged_receipt]);
    forged["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!("placeholder to reseal"));
    reseal_departure(&mut forged);
    assert_eq!(
        forged["departure_journal"]["bootstrap"],
        snapshot(&world)["departure_journal"]["bootstrap"]
    );
    reject_membership_closure(&world, forged);
}

#[test]
fn decentralized_and_council_group_markers_cannot_borrow_a_later_split_floor() {
    for council in [false, true] {
        let (mut world, account) = phase_fixture(phase_governance(council));
        let mut request = group(3, vec![PersonId(4)]);
        if council {
            request.authorization.votes = vec![(PersonId(3), true, 1)];
        }
        world.create_internal_group(request).unwrap();
        world
            .split_organization(phase_split(&world, account, council, false))
            .unwrap();
        world.record_departure(departure(3)).unwrap();
        roundtrip(&world);
        let mut forged = snapshot(&world);
        let history = forged["institutions"]["history"].as_array_mut().unwrap();
        let departed = history
            .iter()
            .position(|e| e.as_str().unwrap().starts_with("world_departure_phase:"))
            .unwrap();
        let created = history
            .iter()
            .position(|e| {
                e.as_str()
                    .unwrap()
                    .starts_with("world_internal_group_created:")
            })
            .unwrap();
        history.swap(departed, created);
        forged["departure_journal"]["receipts"][0]["phase_history_index"] =
            serde_json::json!(created);
        reseal_departure(&mut forged);
        reject_membership_closure(&world, forged);
    }
}

#[test]
fn departed_split_actor_or_voter_is_excluded_at_equal_split_floor() {
    for council in [false, true] {
        let (mut world, account) = phase_fixture(phase_governance(council));
        world
            .split_organization(phase_split(&world, account, council, true))
            .unwrap();
        world.record_departure(departure(3)).unwrap();
        roundtrip(&world);
        let mut forged = snapshot(&world);
        // Preserve the imported-office anchor; move departure to the first
        // post-bootstrap position, still before split index zero.
        let before_split = forged["departure_journal"]["bootstrap_history_len"]
            .as_u64()
            .unwrap() as usize;
        let history = forged["institutions"]["history"].as_array_mut().unwrap();
        let old = history
            .iter()
            .position(|e| e.as_str().unwrap().starts_with("world_departure_phase:"))
            .unwrap();
        let marker = history.remove(old);
        history.insert(before_split, marker);
        forged["departure_journal"]["receipts"][0]["phase_history_index"] =
            serde_json::json!(before_split);
        forged["departure_journal"]["receipts"][0]["split_receipts_before"] = serde_json::json!(0);
        reseal_departure(&mut forged);
        let error = serde_json::from_value::<World>(forged).unwrap_err();
        assert!(
            error.to_string().contains("InvalidReference"),
            "split authorization must reject after valid phase binding: {error}"
        );
        let (mut departed_first, account) = phase_fixture(phase_governance(council));
        departed_first.record_departure(departure(3)).unwrap();
        let before = snapshot(&departed_first);
        assert!(
            departed_first
                .split_organization(phase_split(&departed_first, account, council, true))
                .is_err()
        );
        assert_eq!(snapshot(&departed_first), before);
        departed_first
            .split_organization(phase_split(&departed_first, account, council, false))
            .unwrap();
        roundtrip(&departed_first);
    }
}

#[test]
fn partial_bootstrap_cannot_import_a_later_tick_split() {
    let (mut world, account) = phase_fixture(phase_governance(false));
    world.set_tick(Tick::new(1)).unwrap();
    world
        .split_organization(phase_split(&world, account, false, false))
        .unwrap();
    roundtrip(&world);
    let mut forged = snapshot(&world);
    forged["departure_journal"]["bootstrap_split_receipts"] = serde_json::json!(1);
    let ended: Vec<_> = world
        .institutions()
        .organizations
        .values()
        .flat_map(|org| {
            org.members.iter().filter_map(|m| {
                m.left
                    .map(|at| serde_json::json!([org.id, m.person, m.joined, at]))
            })
        })
        .collect();
    forged["departure_journal"]["bootstrap"]["memberships"] = serde_json::json!(ended);
    reject_membership_closure(&world, forged);
    let mut legacy = snapshot(&world);
    legacy["schema_version"] = serde_json::json!(10);
    legacy.as_object_mut().unwrap().remove("departure_journal");
    let imported: World = serde_json::from_value(legacy).unwrap();
    roundtrip(&imported);
}

#[test]
fn regular_legacy_schemas_capture_departure_bootstrap_without_fake_events() {
    for schema in 1..=10 {
        let world = fixture(3, false);
        let mut legacy = snapshot(&world);
        legacy["schema_version"] = serde_json::json!(schema);
        legacy.as_object_mut().unwrap().remove("departure_journal");
        let imported: World = serde_json::from_value(legacy).unwrap();
        assert!(imported.departure_receipts().is_empty());
        roundtrip(&imported);
    }
}

#[test]
fn bootstrap_only_former_member_without_journal_involvement_still_loads() {
    let (base, account) = phase_fixture(phase_governance(false));
    let mut institutions = base.institutions().clone();
    institutions
        .leave_member(OrganizationId(1), PersonId(4), Tick::ZERO)
        .unwrap();
    let mut people = base.people().clone();
    people.get_mut(&PersonId(4)).unwrap().relations.membership = None;
    let mut world = World::new(
        Tick::ZERO,
        people,
        base.economy().clone(),
        institutions,
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    roundtrip(&world);
    world
        .split_organization(phase_split(&world, account, false, false))
        .unwrap();
    roundtrip(&world);
}

#[test]
fn later_tick_split_cannot_be_ordered_before_an_earlier_departure() {
    let (mut world, account) = phase_fixture(phase_governance(false));
    world.set_tick(Tick::new(1)).unwrap();
    let mut input = departure(3);
    input.observed_at = world.tick();
    world.record_departure(input).unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    world
        .split_organization(phase_split(&world, account, false, false))
        .unwrap();
    roundtrip(&world);
    let mut forged = snapshot(&world);
    let history = forged["institutions"]["history"].as_array_mut().unwrap();
    let from = history
        .iter()
        .position(|e| e.as_str().unwrap().starts_with("world_departure_phase:"))
        .unwrap();
    let to = history
        .iter()
        .position(|e| e.as_str().unwrap().starts_with("world_split_phase:"))
        .unwrap();
    history.swap(from, to);
    forged["departure_journal"]["receipts"][0]["phase_history_index"] = serde_json::json!(to);
    forged["departure_journal"]["receipts"][0]["split_receipts_before"] = serde_json::json!(1);
    reseal_departure(&mut forged);
    reject_membership_closure(&world, forged);
    let mut missing_marker = snapshot(&world);
    missing_marker["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .retain(|entry| !entry.as_str().unwrap().starts_with("world_split_phase:"));
    reject_membership_closure(&world, missing_marker);
}
