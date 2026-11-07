//! Independent H3/H4 regressions: receipt claims and relocated office history.
use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        AssignmentEndReason, AuthorizationRequest, Eligibility, GovernancePolicy, Institutions,
        LifecycleMode, Office, Organization,
    },
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        DepartureInput, DepartureOfficeOutcome, DepartureReceipt, InternalGroupFormationRequest,
        LifeChange, LifecycleRequest, OrganizationSplitRequest, StatusObservation, World,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const SOURCE: OrganizationId = OrganizationId(1);
const TARGET: OrganizationId = OrganizationId(2);
const OFFICE: OfficeId = OfficeId(1);

fn eligibility(person: u64, organization: OrganizationId) -> Eligibility {
    Eligibility {
        person: PersonId(person),
        alive: true,
        in_custody: false,
        skills: vec![],
        support: 50,
        member_of: vec![organization],
    }
}

// Small subset of the committed split/lifecycle fixtures: dynamic governance,
// operating capacity, real transferable stock and a genuinely owned account.
// Distinct globally valid office IDs also exercise merge's office remapping.
fn fixture(hierarchical: bool, imported_departure: bool) -> (World, AccountId) {
    let governance = if hierarchical {
        GovernancePolicy::Hierarchical { office: OFFICE }
    } else {
        GovernancePolicy::Decentralized { local_limit: 10 }
    };
    let mut source = Organization::new(SOURCE, "Source", governance).unwrap();
    let mut target = Organization::new(
        TARGET,
        "Target",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    let mut people = BTreeMap::new();
    for (org, ids) in [(&mut source, 1..=5), (&mut target, 6..=6)] {
        org.set_lifecycle_mode(LifecycleMode::Dynamic);
        org.capacities = vec![("operating".into(), 2)];
        for id in ids {
            org.add_member(PersonId(id), Tick::ZERO).unwrap();
            let mut person = Individual::new(PersonId(id), format!("Person {id}"));
            person.relations.membership = Some(org.id);
            people.insert(person.id, person);
        }
        let office = if org.id == SOURCE {
            OFFICE
        } else {
            OfficeId(2)
        };
        org.define_office(Office::new(office, "Office", 1, vec![]))
            .unwrap();
        let holder = if org.id == SOURCE { 1 } else { 6 };
        org.assign(office, &eligibility(holder, org.id), Tick::ZERO, false)
            .unwrap();
    }
    if imported_departure {
        // Genuine pre-World history through domain APIs, not edited snapshots.
        assert_eq!(
            source
                .succession_with_reason(
                    OFFICE,
                    PersonId(1),
                    AssignmentEndReason::Departure,
                    Tick::ZERO,
                    &(2..=5)
                        .map(|id| eligibility(id, SOURCE))
                        .collect::<Vec<_>>(),
                )
                .unwrap(),
            Some(PersonId(2))
        );
        source.leave_member(PersonId(1), Tick::ZERO).unwrap();
        people
            .get_mut(&PersonId(1))
            .unwrap()
            .desert(Tick::ZERO)
            .unwrap();
        source.validate().unwrap();
    }
    let mut catalogue = Catalogue::new(1);
    let mut stock = ResourceDefinition::stock(ResourceId(1), "stock", "stock", "unit");
    stock.transferable = true;
    catalogue.insert(stock).unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(SOURCE), None)
        .unwrap();
    economy
        .initialize(
            account,
            ResourceId(1),
            Quantity::from_scaled(40).unwrap(),
            "fixture",
        )
        .unwrap();
    let world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([source, target]).unwrap(),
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

fn departure(subject: u64) -> DepartureInput {
    DepartureInput {
        input_id: format!("departure-{subject}"),
        subject: PersonId(subject),
        organization: SOURCE,
        observed_at: Tick::ZERO,
        source: "resolved-host".into(),
        proof: "confirmed".into(),
    }
}

fn load_control(world: &World, label: &str) -> Value {
    world.validate().unwrap();
    let value = serde_json::to_value(world).unwrap();
    assert_eq!(value["schema_version"], World::SCHEMA_VERSION);
    assert_eq!(
        serde_json::from_value::<World>(value.clone()).unwrap(),
        *world
    );
    assert_eq!(
        serde_json::from_value::<Economy>(value["economy"].clone()).unwrap(),
        *world.economy()
    );
    println!("positive control: {label}: current-schema World and Economy load");
    value
}

fn phase_marker(receipt: &DepartureReceipt) -> String {
    format!(
        "world_departure_phase:{}",
        serde_json::to_string(receipt).unwrap()
    )
}

fn reseal(value: &mut Value, receipt: &DepartureReceipt) {
    value["departure_journal"]["receipts"][0] = serde_json::to_value(receipt).unwrap();
    value["institutions"]["history"][receipt.phase_history_index] = json!(phase_marker(receipt));
}

fn group(actor: u64) -> InternalGroupFormationRequest {
    InternalGroupFormationRequest {
        parent: SOURCE,
        id: 7,
        name: "Coalition".into(),
        leader: PersonId(actor),
        members: vec![PersonId(actor)],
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

fn group_before_departure(world: &World) -> (Value, DepartureReceipt) {
    let mut value = load_control(world, "honest departure then successor-authorized group");
    let mut receipt = world.departure_receipts()[0].clone();
    // Check typed serialization against the actual honest marker first.
    assert_eq!(
        value["institutions"]["history"][receipt.phase_history_index],
        phase_marker(&receipt)
    );
    let mut unchanged = value.clone();
    reseal(&mut unchanged, &receipt);
    assert_eq!(unchanged, value);
    assert_eq!(serde_json::from_value::<World>(unchanged).unwrap(), *world);
    let history = value["institutions"]["history"].as_array_mut().unwrap();
    let group_phase = history
        .iter()
        .position(|entry| {
            entry
                .as_str()
                .unwrap()
                .starts_with("world_internal_group_created:")
        })
        .unwrap();
    assert!(receipt.phase_history_index < group_phase);
    history.swap(receipt.phase_history_index, group_phase);
    receipt.phase_history_index = group_phase;
    reseal(&mut value, &receipt);
    // The real IDs/markers and unmodified outcome already reject bad ordering.
    let error = serde_json::from_value::<World>(value.clone()).unwrap_err();
    println!("positive control: phase reversal with honest appointment claim rejects: {error}");
    (value, receipt)
}

#[test]
fn vacancy_relabel_cannot_launder_successor_authority_before_departure() {
    let (mut world, _) = fixture(true, false);
    let receipt = world.record_departure(departure(1)).unwrap();
    assert!(
        matches!(&receipt.office_outcomes[..], [DepartureOfficeOutcome::Successor(s)] if s.person == PersonId(2))
    );
    world.create_internal_group(group(2)).unwrap();
    let (mut forged, mut receipt) = group_before_departure(&world);
    receipt.office_outcomes = vec![DepartureOfficeOutcome::Vacancy { office: OFFICE }];
    reseal(&mut forged, &receipt);
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "H3: resealed Vacancy accepted successor 2 authorizing group 7 before the departure that appointed them"
    );
}

#[test]
fn acting_replacement_cannot_be_dropped_or_set_none_to_launder_authority() {
    let (mut world, _) = fixture(true, false);
    world
        .apply_status(StatusObservation {
            input_id: "detain-titular".into(),
            subject: PersonId(1),
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    let receipt = world.record_departure(departure(2)).unwrap();
    assert_eq!(receipt.acting_replacements.len(), 1);
    assert_eq!(
        receipt.acting_replacements[0].1.as_ref().unwrap().person,
        PersonId(3)
    );
    world.create_internal_group(group(3)).unwrap();
    let (forged, receipt) = group_before_departure(&world);
    let mut accepted = Vec::new();
    for omit in [true, false] {
        let mut receipt = receipt.clone();
        if omit {
            receipt.acting_replacements.clear();
        } else {
            receipt.acting_replacements[0].1 = None;
        }
        let mut value = forged.clone();
        reseal(&mut value, &receipt);
        if serde_json::from_value::<World>(value).is_ok() {
            accepted.push(if omit { "dropped" } else { "None" });
        }
    }
    assert!(
        accepted.is_empty(),
        "H3: acting replacement forged liveness accepted: {accepted:?}"
    );
}

fn merge_request() -> LifecycleRequest {
    let mut request = LifecycleRequest::merge(SOURCE, TARGET, PersonId(6), Tick::new(1));
    request.source_authorization.actor = PersonId(3);
    request
}

fn merge_without_departure_control() {
    let (mut world, account) = fixture(false, false);
    world.set_tick(Tick::new(1)).unwrap();
    world.merge_organizations(merge_request()).unwrap();
    assert_eq!(
        world.economy().account(account).unwrap().owner,
        AccountOwner::Organization(TARGET)
    );
    load_control(&world, "merge without departure");
}

fn assert_moved_history(world: &World, owner: OrganizationId) {
    assert!(
        world.institutions().organizations[&owner]
            .offices
            .iter()
            .any(|office| {
                office.history.iter().any(|assignment| {
                    assignment.person == PersonId(1)
                        && assignment.end_reason == Some(AssignmentEndReason::Departure)
                })
            })
    );
}

#[test]
fn real_departure_ended_office_can_follow_real_merge() {
    merge_without_departure_control();
    let (mut world, _) = fixture(false, false);
    world.record_departure(departure(1)).unwrap();
    load_control(&world, "real departure before merge");
    world.set_tick(Tick::new(1)).unwrap();
    let before = world.clone();
    let result = world.merge_organizations(merge_request());
    if result.is_err() {
        assert_eq!(world, before);
    }
    assert!(
        result.is_ok(),
        "H4: valid departure-ended office history must follow merge: {result:?}"
    );
    assert_moved_history(&world, TARGET);
    load_control(&world, "departure then merge");
}

#[test]
fn genuine_pre_world_departure_history_can_follow_real_merge() {
    merge_without_departure_control();
    let (mut world, _) = fixture(false, true);
    assert!(world.departure_receipts().is_empty());
    assert_moved_history(&world, SOURCE);
    load_control(&world, "genuine imported pre-World Departure history");
    world.set_tick(Tick::new(1)).unwrap();
    let before = world.clone();
    let result = world.merge_organizations(merge_request());
    if result.is_err() {
        assert_eq!(world, before);
    }
    assert!(
        result.is_ok(),
        "H4: imported Departure-ended history must follow merge: {result:?}"
    );
    assert_moved_history(&world, TARGET);
    load_control(&world, "imported departure then merge");
}

fn split_request(account: AccountId) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source: SOURCE,
        target: OrganizationId(3),
        name: "Splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: PersonId(2),
        members: vec![PersonId(2), PersonId(3)],
        accounts: vec![account],
        offices: vec![OFFICE],
        authorization: AuthorizationRequest {
            actor: PersonId(4),
            local_scope: true,
            amount: 0,
            tick: Tick::new(1),
            votes: vec![],
        },
        tick: Tick::new(1),
    }
}

#[test]
fn real_departure_ended_office_can_follow_real_office_split() {
    // Same selected office, members, account and capacities; only the honest
    // departure/succession changes. The control must move its active holder.
    let (mut control, account) = fixture(false, false);
    control.set_tick(Tick::new(1)).unwrap();
    let mut request = split_request(account);
    request.members = vec![PersonId(1), PersonId(2), PersonId(3)];
    control.split_organization(request).unwrap();
    load_control(&control, "office split without departure");
    let (mut world, account) = fixture(false, false);
    world.record_departure(departure(1)).unwrap();
    load_control(&world, "real departure before office split");
    world.set_tick(Tick::new(1)).unwrap();
    let before = world.clone();
    let result = world.split_organization(split_request(account));
    if result.is_err() {
        assert_eq!(world, before);
    }
    assert!(
        result.is_ok(),
        "H4: valid departure-ended office history must follow split: {result:?}"
    );
    assert_moved_history(&world, OrganizationId(3));
    load_control(&world, "departure then office split");
}

#[test]
fn already_serving_cover_keeps_earlier_authority_when_another_acting_holder_leaves() {
    use fde_core::institutions::Assignment;
    let (base, _) = fixture(true, false);
    let mut institutions = base.institutions().clone();
    let source = institutions.organizations.get_mut(&SOURCE).unwrap();
    source.offices[0].cardinality = 2;
    let mut people = base.people().clone();
    people
        .get_mut(&PersonId(1))
        .unwrap()
        .detain(Tick::ZERO)
        .unwrap();
    let candidates: Vec<_> = (2..=5).map(|id| eligibility(id, SOURCE)).collect();
    source
        .suspend(PersonId(1), Tick::ZERO, &candidates)
        .unwrap();
    // A supported, validated imported office with two already-serving covers.
    // No receipt/history forgery: both assignments exist before World creation.
    source.offices[0].acting.push(Assignment {
        person: PersonId(3),
        start: Tick::ZERO,
        end: None,
        temporary: true,
        suspended: false,
        end_reason: None,
    });
    institutions.validate().unwrap();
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
    world.create_internal_group(group(3)).unwrap();
    load_control(
        &world,
        "existing cover genuinely authorized the earlier group",
    );
    let receipt = world.record_departure(departure(2)).unwrap();
    assert_eq!(
        receipt.acting_replacements,
        vec![(OFFICE, None)],
        "None means no newly appointed cover, not no coverage"
    );
    assert!(
        world.institutions().organizations[&SOURCE].offices[0]
            .acting
            .iter()
            .any(|a| a.person == PersonId(3) && a.end.is_none())
    );
    load_control(
        &world,
        "existing cover and old authorization survive another cover's departure",
    );
}

#[test]
fn historical_successor_survives_same_tick_death_detention_and_later_remapping() {
    let (mut world, _) = fixture(false, false);
    let receipt = world.record_departure(departure(1)).unwrap();
    for (person, change) in [(2, LifeChange::Dead), (3, LifeChange::Detained)] {
        world
            .apply_status(StatusObservation {
                input_id: format!("later-{person}"),
                subject: PersonId(person),
                observed_at: Tick::ZERO,
                change,
                source: "host".into(),
                proof: "confirmed later status".into(),
            })
            .unwrap();
        load_control(&world, "historical outcome survives later same-tick status");
    }
    world.set_tick(Tick::new(1)).unwrap();
    let mut request = merge_request();
    request.source_authorization.actor = PersonId(5);
    world.merge_organizations(request).unwrap();
    assert_eq!(world.departure_receipts()[0], receipt);
    load_control(
        &world,
        "historical successor identity survives remapped office",
    );
}

#[test]
fn successor_identity_cannot_borrow_an_older_identical_tick_tenure() {
    use fde_core::institutions::Finding;
    let (base, _) = fixture(true, false);
    let mut institutions = base.institutions().clone();
    let source = institutions.organizations.get_mut(&SOURCE).unwrap();
    source.offices.clear();
    source
        .define_office(Office::new(OFFICE, "Office", 1, vec![]))
        .unwrap();
    source
        .assign(OFFICE, &eligibility(2, SOURCE), Tick::ZERO, false)
        .unwrap();
    source.suspend(PersonId(2), Tick::ZERO, &[]).unwrap();
    source
        .resolve_suspension(PersonId(2), Finding::Guilty, Tick::ZERO, &[])
        .unwrap();
    source
        .assign(OFFICE, &eligibility(1, SOURCE), Tick::ZERO, false)
        .unwrap();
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
    let receipt = world.record_departure(departure(1)).unwrap();
    let value = load_control(
        &world,
        "two different titular tenures share person/start/temporary",
    );
    assert_eq!(
        value["departure_journal"]["receipts"][0]["office_outcomes"][0]["Successor"]["occurrence"],
        1
    );
    let mut forged = value;
    forged["departure_journal"]["receipts"][0]["office_outcomes"][0]["Successor"]["occurrence"] =
        json!(0);
    let forged_receipt: DepartureReceipt =
        serde_json::from_value(forged["departure_journal"]["receipts"][0].clone()).unwrap();
    assert_eq!(forged_receipt.input, receipt.input);
    reseal(&mut forged, &forged_receipt);
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "an older same-tick tenure is not the new successor"
    );
}

#[test]
fn split_created_governing_office_has_receipt_derived_lineage_through_departure_and_merge() {
    for imported_history in [false, true] {
        for detained in [false, true] {
            for later in [false, true] {
                for imported_prefix in [false, true] {
                    let (mut world, account) = fixture(true, imported_history);
                    world.set_tick(Tick::new(1)).unwrap();
                    let (leader, companion, authorizer) = if imported_history {
                        (3, 4, 2)
                    } else {
                        (2, 3, 1)
                    };
                    let clone_id = OfficeId(3);
                    let mut request = split_request(account);
                    request.target_governance = GovernancePolicy::Hierarchical { office: clone_id };
                    request.target_office_id = Some(clone_id);
                    request.leader = PersonId(leader);
                    request.members = vec![PersonId(leader), PersonId(companion)];
                    request.offices.clear(); // Create a governing clone, do NOT move source office.
                    request.authorization.actor = PersonId(authorizer);
                    world.split_organization(request).unwrap();
                    assert!(
                        world.institutions().organizations[&SOURCE]
                            .offices
                            .iter()
                            .any(|o| o.id == OFFICE)
                    );
                    let created =
                        &world.institutions().organizations[&OrganizationId(3)].offices[0];
                    assert_eq!(created.id, clone_id);
                    assert_eq!(created.titular.len(), 1);
                    assert_eq!(created.titular[0].person, PersonId(leader));
                    assert_eq!(created.history.len(), usize::from(imported_history));
                    let mut earlier = group(leader);
                    earlier.parent = OrganizationId(3);
                    earlier.leader = PersonId(companion);
                    earlier.members = vec![PersonId(companion)];
                    earlier.tick = world.tick();
                    earlier.authorization.tick = world.tick();
                    world.create_internal_group(earlier).unwrap();
                    load_control(
                        &world,
                        "new hierarchical office really authorizes before departure",
                    );
                    let mut wrong_definition = serde_json::to_value(&world).unwrap();
                    wrong_definition["institutions"]["organizations"]["3"]["offices"][0]["name"] =
                        json!("Unreceipted office definition");
                    assert!(
                        serde_json::from_value::<World>(wrong_definition).is_err(),
                        "clone definition must come from the real source office"
                    );
                    let mut extra_ending = serde_json::to_value(&world).unwrap();
                    let mut row = extra_ending["institutions"]["organizations"]["3"]["offices"][0]
                        ["titular"][0]
                        .clone();
                    row["end"] = json!(1);
                    row["end_reason"] = json!("guilty_finding");
                    extra_ending["institutions"]["organizations"]["3"]["offices"][0]["history"]
                        .as_array_mut()
                        .unwrap()
                        .push(row);
                    serde_json::from_value::<Institutions>(extra_ending["institutions"].clone())
                        .unwrap();
                    assert!(
                        serde_json::from_value::<World>(extra_ending).is_err(),
                        "a new office cannot acquire an ending without a canonical cause"
                    );
                    if imported_prefix {
                        let mut legacy = serde_json::to_value(&world).unwrap();
                        legacy["schema_version"] = json!(10);
                        legacy.as_object_mut().unwrap().remove("departure_journal");
                        world = serde_json::from_value(legacy).unwrap();
                        load_control(
                            &world,
                            "genuine split-created office and earlier group survive imported prefix",
                        );
                    }
                    if detained {
                        world
                            .apply_status(StatusObservation {
                                input_id: "clone-leader-detained".into(),
                                subject: PersonId(leader),
                                observed_at: world.tick(),
                                change: LifeChange::Detained,
                                source: "host".into(),
                                proof: "confirmed".into(),
                            })
                            .unwrap();
                    }
                    if later {
                        world.set_tick(Tick::new(2)).unwrap();
                    }
                    let mut input = departure(leader);
                    input.organization = OrganizationId(3);
                    input.observed_at = world.tick();
                    world.record_departure(input).unwrap();
                    load_control(
                        &world,
                        "departure in newly cloned office preserves earlier authority",
                    );
                    if imported_history {
                        let mut missing_copy = serde_json::to_value(&world).unwrap();
                        missing_copy["institutions"]["organizations"]["3"]["offices"][0]["history"]
                            .as_array_mut()
                            .unwrap()
                            .remove(0);
                        assert!(
                            serde_json::from_value::<World>(missing_copy).is_err(),
                            "copied canonical service history cannot be erased"
                        );
                    }
                    let mut wrong_origin = serde_json::to_value(&world).unwrap();
                    wrong_origin["split_receipts"][0]["request"]["leader"] = json!(companion);
                    assert!(
                        serde_json::from_value::<World>(wrong_origin).is_err(),
                        "another real member is not the actual office founder"
                    );
                    world.set_tick(Tick::new(3)).unwrap();
                    let mut merge = LifecycleRequest::merge(
                        OrganizationId(3),
                        TARGET,
                        PersonId(6),
                        world.tick(),
                    );
                    merge.source_authorization.actor = PersonId(companion);
                    world.merge_organizations(merge).unwrap();
                    load_control(
                        &world,
                        "new-office origin and exact histories survive later remapping",
                    );
                }
            }
        }
    }
}

fn evidenced_office_hearing(
    world: &mut World,
    case: &str,
    subject: PersonId,
    owner: OrganizationId,
    office: OfficeId,
) {
    use fde_core::justice::{CaseStage, Evidence, EvidencePolarity, LegalCase};
    world
        .apply_status(StatusObservation {
            input_id: format!("{case}-detain"),
            subject,
            observed_at: world.tick(),
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    world
        .enqueue_case(LegalCase::new(
            case,
            subject,
            "district",
            CaseStage::Observed,
            world.tick(),
        ))
        .unwrap();
    world
        .associate_case_offices(case, owner, &[office])
        .unwrap();
    for stage in [CaseStage::Reported, CaseStage::Investigating] {
        world.transition_case(case, stage, SOURCE).unwrap();
    }
    world
        .add_case_evidence(
            case,
            Evidence {
                id: format!("{case}-proof"),
                allegation: case.into(),
                polarity: EvidencePolarity::Inculpatory,
                origin: "record".into(),
                source: None,
                reliability: 90,
                accessible: true,
                admissible: true,
                tick: world.tick(),
            },
        )
        .unwrap();
    for stage in [CaseStage::Accused, CaseStage::Hearing] {
        world.transition_case(case, stage, SOURCE).unwrap();
    }
}

#[test]
fn evidenced_guilt_appeal_and_release_replay_through_office_clone_departure_and_remap() {
    use fde_core::{
        institutions::RestorationConflictPolicy,
        justice::{AuthorityGrant, CaseStage, Competency, Finding},
    };
    let (base, account) = fixture(true, false);
    let mut institutions = base.institutions().clone();
    let source = institutions.organizations.get_mut(&SOURCE).unwrap();
    source.capacities.push(("legal_staff".into(), 1));
    source.capacities.sort();
    let mut justice = base.justice().clone();
    justice
        .register_authority(AuthorityGrant {
            organization: SOURCE,
            competencies: vec![
                Competency::Investigate,
                Competency::Prosecute,
                Competency::Judge,
                Competency::Appeal,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        base.people().clone(),
        base.economy().clone(),
        institutions,
        justice,
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    let old_case = "source-office-history";
    evidenced_office_hearing(&mut world, old_case, PersonId(1), SOURCE, OFFICE);
    world.set_tick(Tick::new(1)).unwrap();
    world
        .record_case_finding(old_case, SOURCE, Finding::Guilty)
        .unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    world
        .apply_status(StatusObservation {
            input_id: "old-release".into(),
            subject: PersonId(1),
            observed_at: world.tick(),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    world.set_tick(Tick::new(3)).unwrap();
    world
        .transition_case(old_case, CaseStage::Appeal, SOURCE)
        .unwrap();
    world.set_tick(Tick::new(5)).unwrap();
    world
        .transition_case(old_case, CaseStage::Hearing, SOURCE)
        .unwrap();
    world.set_tick(Tick::new(6)).unwrap();
    world
        .record_case_finding(old_case, SOURCE, Finding::Innocent)
        .unwrap();
    world
        .restore_case_after_appeal(
            old_case,
            RestorationConflictPolicy::DenyIfCardinalityExceeded,
        )
        .unwrap();
    load_control(
        &world,
        "case-driven source history is canonical before clone birth",
    );
    let mut request = split_request(account);
    request.tick = world.tick();
    request.authorization.tick = world.tick();
    request.authorization.actor = PersonId(1);
    request.leader = PersonId(3);
    request.members = vec![PersonId(3), PersonId(4)];
    request.offices.clear();
    request.target_governance = GovernancePolicy::Hierarchical {
        office: OfficeId(3),
    };
    request.target_office_id = Some(OfficeId(3));
    world.split_organization(request).unwrap();
    assert_eq!(
        world.institutions().organizations[&OrganizationId(3)].offices[0]
            .history
            .len(),
        2
    );
    let mut before_custody = group(3);
    before_custody.parent = OrganizationId(3);
    before_custody.leader = PersonId(4);
    before_custody.members = vec![PersonId(4)];
    before_custody.tick = world.tick();
    before_custody.authorization.tick = world.tick();
    world.create_internal_group(before_custody).unwrap();
    let clone_case = "clone-office-history";
    evidenced_office_hearing(
        &mut world,
        clone_case,
        PersonId(3),
        OrganizationId(3),
        OfficeId(3),
    );
    world.set_tick(Tick::new(7)).unwrap();
    world
        .record_case_finding(clone_case, SOURCE, Finding::Innocent)
        .unwrap();
    world.set_tick(Tick::new(8)).unwrap();
    world
        .apply_status(StatusObservation {
            input_id: "clone-release".into(),
            subject: PersonId(3),
            observed_at: world.tick(),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    let mut restored_group = group(3);
    restored_group.id = 8;
    restored_group.parent = OrganizationId(3);
    restored_group.leader = PersonId(4);
    restored_group.members = vec![PersonId(4)];
    restored_group.tick = world.tick();
    restored_group.authorization.tick = world.tick();
    world.create_internal_group(restored_group).unwrap();
    let mut input = departure(3);
    input.organization = OrganizationId(3);
    input.observed_at = world.tick();
    world.record_departure(input).unwrap();
    load_control(
        &world,
        "both earlier authorizations survive exact restored-title departure",
    );
    world.set_tick(Tick::new(9)).unwrap();
    let mut merge = LifecycleRequest::merge(OrganizationId(3), TARGET, PersonId(6), world.tick());
    merge.source_authorization.actor = PersonId(4);
    world.merge_organizations(merge).unwrap();
    let original = load_control(
        &world,
        "case-driven clone history remains exact after remap",
    );
    let mut missing_event = original.clone();
    let event = missing_event["cases"]["office_events"]
        .as_array_mut()
        .unwrap()
        .pop()
        .unwrap();
    assert!(
        serde_json::from_value::<World>(missing_event).is_err(),
        "actual case office effects cannot lose their phase evidence"
    );
    let phase = event["phase_history_index"].as_u64().unwrap() as usize;
    let actual_marker = original["institutions"]["history"][phase].as_str().unwrap();
    let fragment = "\"change\":{\"innocent\":{\"release_input\":\"clone-release\"}}";
    assert!(actual_marker.contains(fragment));
    let forged_marker = actual_marker.replace(fragment, "\"change\":\"guilty\"");
    let mut wrong_cause = original.clone();
    wrong_cause["cases"]["office_events"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap()["change"] = json!("guilty");
    wrong_cause["institutions"]["history"][phase] = json!(forged_marker);
    let audit = wrong_cause["justice"]["history"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| **e == json!(actual_marker))
        .unwrap();
    *audit = json!(forged_marker);
    assert_eq!(wrong_cause["economy"], original["economy"]);
    serde_json::from_value::<Institutions>(wrong_cause["institutions"].clone()).unwrap();
    serde_json::from_value::<Justice>(wrong_cause["justice"].clone()).unwrap();
    assert!(
        serde_json::from_value::<World>(wrong_cause).is_err(),
        "resealed event kind must agree with the actual legal finding and office effects"
    );
}
