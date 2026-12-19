//! The court's staff investigate (A14, step 6): one person, one case at a
//! time, for as long as their work takes.
use std::collections::BTreeMap;

use fde_core::{
    economy::Economy,
    institutions::{GovernancePolicy, Institutions, Office, Organization},
    justice::{
        AuthorityGrant, CaseStage, Competency, DecisionPolicy, Evidence, EvidencePolarity, Justice,
        LegalCase, LegalProfile,
    },
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::Catalogue,
    world::{AssignInvestigator, LifeChange, StatusObservation, World},
};
use fde_types::{OfficeId, OrganizationId, PersonId, Tick};

const COURT: OrganizationId = OrganizationId(7);
const JUDGE: PersonId = PersonId(1);
const FIRST: PersonId = PersonId(2);
const SECOND: PersonId = PersonId(3);
const CLERK: PersonId = PersonId(4);
const SUBJECT: PersonId = PersonId(5);
const BENCH: OfficeId = OfficeId(1);
const INQUIRY: OfficeId = OfficeId(2);

/// A judge, two investigators, a clerk with no office and an outsider.
fn fixture(staff: u64, capacity: u32) -> World {
    let mut org = Organization::new(
        COURT,
        "Court",
        GovernancePolicy::Hierarchical {
            office: OfficeId(1),
        },
    )
    .unwrap();
    org.capacities = vec![("legal_staff".into(), staff)];
    let mut people = BTreeMap::new();
    for id in 1..=5 {
        let mut person = Individual::new(PersonId(id), format!("Person {id}"));
        if id < 5 {
            org.add_member(PersonId(id), Tick::ZERO).unwrap();
            person.relations.membership = Some(COURT);
        }
        people.insert(person.id, person);
    }
    org.define_office(Office::new(BENCH, "Judge", 1, vec![]))
        .unwrap();
    org.define_office(Office::new(INQUIRY, "Investigator", 2, vec![]))
        .unwrap();
    for (office, person) in [(BENCH, JUDGE), (INQUIRY, FIRST), (INQUIRY, SECOND)] {
        org.assign(
            office,
            &fde_core::institutions::Eligibility {
                person,
                alive: true,
                in_custody: false,
                skills: vec![],
                support: 50,
                member_of: vec![COURT],
            },
            Tick::ZERO,
            false,
        )
        .unwrap();
    }

    let economy = Economy::new(Catalogue::new(1));
    let mut justice = Justice::new(LegalProfile {
        decision: DecisionPolicy::Preponderance,
        investigation_capacity: capacity,
        ..LegalProfile::default()
    })
    .unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: COURT,
            competencies: vec![
                Competency::Investigate,
                Competency::Prosecute,
                Competency::Judge,
                Competency::Appeal,
                Competency::IssueOrder,
                Competency::ExecuteOrder,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([org]).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap()
}

/// A case against the outsider, reported and not yet taken up.
fn reported(world: &mut World, id: &str, subject: PersonId) {
    world
        .enqueue_case(LegalCase::new(
            id,
            subject,
            "district",
            CaseStage::Observed,
            world.tick(),
        ))
        .unwrap();
    world
        .transition_case(id, CaseStage::Reported, COURT)
        .unwrap();
}

fn put(case: &str, person: PersonId, until: u64) -> AssignInvestigator {
    AssignInvestigator {
        case_id: case.into(),
        authority: COURT,
        office: INQUIRY,
        person,
        until: Tick::new(until),
    }
}

fn prove(world: &mut World, case: &str) {
    world
        .add_case_evidence(
            case,
            Evidence {
                id: format!("proof-{case}"),
                allegation: case.into(),
                polarity: EvidencePolarity::Inculpatory,
                origin: "host-record".into(),
                source: None,
                reliability: 90,
                accessible: true,
                admissible: true,
                tick: world.tick(),
            },
        )
        .unwrap();
}

fn changes(world: &mut World, person: PersonId, change: LifeChange) {
    world
        .apply_status(StatusObservation {
            input_id: format!("{change:?}-{}", person.0),
            subject: person,
            observed_at: world.tick(),
            change,
            source: "host".into(),
            proof: "seen".into(),
        })
        .unwrap();
}

/// Refused, and nothing of it left behind.
fn refused(world: &mut World, input: AssignInvestigator) {
    let before = world.clone();
    assert!(
        world.assign_investigator(input.clone()).is_err(),
        "{input:?}"
    );
    assert_eq!(*world, before);
}

#[test]
fn one_investigator_works_one_case_and_it_goes_on_when_their_work_is_done() {
    let mut world = fixture(4, 8);
    for id in ["a", "b", "c"] {
        reported(&mut world, id, SUBJECT);
    }
    world.assign_investigator(put("a", FIRST, 6)).unwrap();
    assert_eq!(
        world.justice().cases["a"].stage,
        CaseStage::Investigating,
        "taking a case up opens its investigation"
    );
    assert_eq!(world.justice().investigator_of("a").unwrap().person, FIRST);
    assert_eq!(world.justice().case_of(FIRST, world.tick()), Some("a"));
    // Already on a case, though there is staff and capacity to spare.
    refused(&mut world, put("b", FIRST, 6));
    world.assign_investigator(put("b", SECOND, 2)).unwrap();
    // Nobody left to take the third.
    refused(&mut world, put("c", FIRST, 9));
    refused(&mut world, put("c", SECOND, 9));
    // Somebody at work is not replaced.
    refused(&mut world, put("a", SECOND, 9));
    // The proof is there, the work is not done.
    prove(&mut world, "a");
    prove(&mut world, "b");
    world.set_tick(Tick::new(2)).unwrap();
    assert!(
        world
            .transition_case("a", CaseStage::Accused, COURT)
            .is_err()
    );
    world
        .transition_case("b", CaseStage::Accused, COURT)
        .unwrap();
    // Who is done is free for the next, and the record says when.
    assert_eq!(world.justice().case_of(SECOND, world.tick()), None);
    let done = &world.justice().investigations["b"];
    assert_eq!(
        (done.len(), done[0].person, done[0].office, done[0].ended),
        (1, SECOND, INQUIRY, Some(Tick::new(2)))
    );
    world.assign_investigator(put("c", SECOND, 4)).unwrap();
    world.set_tick(Tick::new(6)).unwrap();
    world
        .transition_case("a", CaseStage::Accused, COURT)
        .unwrap();
    let raw = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&raw).unwrap(), world);
}

#[test]
fn only_somebody_able_to_is_put_on_a_case() {
    let mut world = fixture(4, 8);
    reported(&mut world, "a", SUBJECT);
    refused(&mut world, put("a", JUDGE, 6));
    refused(&mut world, put("a", CLERK, 6));
    refused(&mut world, put("a", PersonId(99), 6));
    refused(&mut world, put("missing", FIRST, 6));
    // Work takes time.
    refused(&mut world, put("a", FIRST, 0));
    let mut elsewhere = put("a", FIRST, 6);
    elsewhere.authority = OrganizationId(8);
    refused(&mut world, elsewhere);
    // Not their own case.
    reported(&mut world, "own", FIRST);
    refused(&mut world, put("own", FIRST, 6));
    world.assign_investigator(put("own", SECOND, 6)).unwrap();
    changes(&mut world, FIRST, LifeChange::Detained);
    refused(&mut world, put("a", FIRST, 6));
}

#[test]
fn a_case_whose_investigator_is_lost_waits_for_another() {
    for change in [LifeChange::Detained, LifeChange::Dead] {
        let mut world = fixture(4, 8);
        reported(&mut world, "a", SUBJECT);
        world.assign_investigator(put("a", FIRST, 2)).unwrap();
        prove(&mut world, "a");
        changes(&mut world, FIRST, change);
        world.set_tick(Tick::new(3)).unwrap();
        // Their time has passed, but nobody is there to bring it.
        assert!(
            world
                .transition_case("a", CaseStage::Accused, COURT)
                .is_err()
        );
        world.assign_investigator(put("a", SECOND, 5)).unwrap();
        let both = &world.justice().investigations["a"];
        assert_eq!(
            both.iter()
                .map(|row| (row.person, row.ended))
                .collect::<Vec<_>>(),
            [(FIRST, Some(Tick::new(3))), (SECOND, None)]
        );
        assert!(
            world
                .transition_case("a", CaseStage::Accused, COURT)
                .is_err()
        );
        world.set_tick(Tick::new(5)).unwrap();
        world
            .transition_case("a", CaseStage::Accused, COURT)
            .unwrap();
    }
}

#[test]
fn the_declared_limits_still_bound_the_staff() {
    for (staff, capacity) in [(1, 8), (4, 1)] {
        let mut world = fixture(staff, capacity);
        reported(&mut world, "a", SUBJECT);
        reported(&mut world, "b", SUBJECT);
        world.assign_investigator(put("a", FIRST, 4)).unwrap();
        refused(&mut world, put("b", SECOND, 4));
        // A case closed with no accusation frees whoever was on it at once.
        world
            .transition_case("a", CaseStage::Archived, COURT)
            .unwrap();
        assert_eq!(world.justice().case_of(FIRST, world.tick()), None);
        world.assign_investigator(put("b", FIRST, 4)).unwrap();
    }
}

#[test]
fn a_saved_investigation_that_cannot_be_is_refused() {
    let mut world = fixture(4, 8);
    reported(&mut world, "a", SUBJECT);
    assert!(
        serde_json::to_value(&world).unwrap()["justice"]
            .get("investigations")
            .is_none(),
        "a world that puts nobody on a case is saved as before"
    );
    reported(&mut world, "b", SUBJECT);
    world.assign_investigator(put("a", FIRST, 4)).unwrap();
    world.assign_investigator(put("b", SECOND, 4)).unwrap();
    let good = serde_json::to_value(&world).unwrap();
    assert!(serde_json::from_value::<World>(good.clone()).is_ok());
    let row = |raw: &mut serde_json::Value, key: &str, value: serde_json::Value| {
        raw["justice"]["investigations"]["b"][0][key] = value;
    };
    for (key, value) in [
        ("person", serde_json::json!(FIRST)),
        ("person", serde_json::json!(99)),
        ("person", serde_json::json!(SUBJECT)),
        ("until", serde_json::json!(0)),
        ("ended", serde_json::json!(0)),
    ] {
        let mut raw = good.clone();
        row(&mut raw, key, value.clone());
        assert!(
            serde_json::from_value::<World>(raw).is_err(),
            "{key} {value}"
        );
    }
    let mut raw = good.clone();
    let rows = raw["justice"]["investigations"]["b"].take();
    raw["justice"]["investigations"]
        .as_object_mut()
        .unwrap()
        .remove("b");
    raw["justice"]["investigations"]["nowhere"] = rows;
    assert!(serde_json::from_value::<World>(raw).is_err());
}

#[test]
fn whoever_is_named_to_a_case_is_not_counted_against_the_others() {
    let mut world = fixture(4, 8);
    for id in ["a", "b", "heard"] {
        reported(&mut world, id, SUBJECT);
    }
    world.assign_investigator(put("a", FIRST, 4)).unwrap();
    for person in [FIRST, JUDGE, CLERK] {
        changes(&mut world, person, LifeChange::Detained);
    }
    // The one left is free: the case of the one lost takes no place of theirs.
    let mut free = world.clone();
    free.assign_investigator(put("b", SECOND, 4)).unwrap();
    // On a case of their own they are nobody's unnamed staff.
    assert!(
        free.transition_case("heard", CaseStage::Investigating, COURT)
            .is_err()
    );
    // And at work as the unnamed staff of another they take no case.
    world
        .transition_case("heard", CaseStage::Investigating, COURT)
        .unwrap();
    refused(&mut world, put("b", SECOND, 4));
}

#[test]
fn an_operation_takes_nobody_off_a_case_nor_a_case_off_an_operation() {
    use fde_core::world::{OperationRequest, OperationTemplate, OperationalConfig};
    let mut world = fixture(4, 8);
    world
        .configure_operations(OperationalConfig {
            templates: vec![OperationTemplate {
                id: 1,
                name: "Court escort".into(),
                competency: Competency::ExecuteOrder,
                jurisdiction: "district".into(),
                per_operation: vec![],
                personnel: 1,
                vehicles: 0,
                facilities: 0,
                duration: 3,
                required_capabilities: vec![],
            }],
            asset_roles: vec![],
            schedule_slots: vec![],
        })
        .unwrap();
    let escort = |input_id, person| OperationRequest {
        input_id,
        template: 1,
        organization: COURT,
        count: 1,
        accounts: vec![],
        personnel: vec![person],
        assets: vec![],
        tick: Tick::ZERO,
    };
    reported(&mut world, "a", SUBJECT);
    reported(&mut world, "b", SUBJECT);
    world.assign_investigator(put("a", FIRST, 4)).unwrap();
    let before = world.clone();
    assert!(world.execute_operation(escort(1, FIRST)).is_err());
    assert_eq!(world, before);
    world.execute_operation(escort(1, SECOND)).unwrap();
    refused(&mut world, put("b", SECOND, 4));
    world.set_tick(Tick::new(3)).unwrap();
    world.assign_investigator(put("b", SECOND, 7)).unwrap();
}

#[test]
fn somebody_is_free_from_the_tick_their_work_is_done() {
    // Room for one investigation under way at a time.
    let mut world = fixture(1, 8);
    reported(&mut world, "a", SUBJECT);
    reported(&mut world, "b", SUBJECT);
    world.assign_investigator(put("a", FIRST, 4)).unwrap();
    world.set_tick(Tick::new(3)).unwrap();
    refused(&mut world, put("b", FIRST, 9));
    world.set_tick(Tick::new(4)).unwrap();
    // The first is not brought yet, but nobody works on it any more.
    assert_eq!(world.justice().case_of(FIRST, world.tick()), None);
    world.assign_investigator(put("b", FIRST, 8)).unwrap();
    assert_eq!(world.justice().case_of(FIRST, world.tick()), Some("b"));
    prove(&mut world, "a");
    world
        .transition_case("a", CaseStage::Accused, COURT)
        .unwrap();
    let raw = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&raw).unwrap(), world);
}
