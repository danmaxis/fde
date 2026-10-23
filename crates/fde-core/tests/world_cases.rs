use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, Office, Organization},
    justice::{
        AuthorityGrant, CaseStage, Competency, DecisionPolicy, Evidence, EvidencePolarity, Finding,
        Justice, LegalCase, LegalCost, LegalProfile, OrderAction,
    },
    people::{ActionTemplateConfig, DecisionConfig, Individual, LegalStatus, LifeState},
    resources::{Catalogue, ResourceDefinition},
    world::{LifeChange, OrderExecutionInput, World, WorldConfirmation},
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const COURT: OrganizationId = OrganizationId(7);
const SUBJECT: PersonId = PersonId(1);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn fixture(profile: LegalProfile, staff: u64, funds: i64) -> (World, AccountId) {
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
    for id in 1..=2 {
        org.add_member(PersonId(id), Tick::ZERO).unwrap();
        let mut person = Individual::new(PersonId(id), format!("Person {id}"));
        person.relations.membership = Some(COURT);
        people.insert(person.id, person);
    }
    org.define_office(Office::new(OfficeId(1), "Judge", 1, vec![]))
        .unwrap();
    org.assign(
        OfficeId(1),
        &fde_core::institutions::Eligibility {
            person: SUBJECT,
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

    let mut catalogue = Catalogue::new(1);
    catalogue
        .insert(ResourceDefinition::stock(
            ResourceId(1),
            "credits",
            "currency",
            "credit",
        ))
        .unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(COURT), None)
        .unwrap();
    if funds > 0 {
        economy
            .initialize(account, ResourceId(1), q(funds), "court funds")
            .unwrap();
    }

    let mut justice = Justice::new(profile).unwrap();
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
    let world = World::new(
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
    .unwrap();
    (world, account)
}

fn add_second_court(world: World) -> World {
    let second = OrganizationId(8);
    let mut org = Organization::new(
        second,
        "Second Court",
        GovernancePolicy::Decentralized { local_limit: 4 },
    )
    .unwrap();
    org.capacities = vec![("legal_staff".into(), 1)];
    org.add_member(PersonId(3), Tick::ZERO).unwrap();
    let mut people = world.people().clone();
    let mut person = Individual::new(PersonId(3), "Second judge");
    person.relations.membership = Some(second);
    people.insert(person.id, person);
    let mut institutions = world.institutions().clone();
    institutions.organizations.insert(second, org);
    let mut justice = world.justice().clone();
    justice
        .register_authority(AuthorityGrant {
            organization: second,
            competencies: vec![
                Competency::Investigate,
                Competency::Prosecute,
                Competency::Judge,
                Competency::Appeal,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    World::new(
        world.tick(),
        people,
        world.economy().clone(),
        institutions,
        justice,
        world.action_config().clone(),
        world.decision_config().clone(),
    )
    .unwrap()
}

fn eligibility(person: PersonId) -> fde_core::institutions::Eligibility {
    fde_core::institutions::Eligibility {
        person,
        alive: true,
        in_custody: false,
        skills: vec![],
        support: 50,
        member_of: vec![COURT],
    }
}

fn profile(cost: LegalCost) -> LegalProfile {
    LegalProfile {
        decision: DecisionPolicy::Preponderance,
        investigation_capacity: 1,
        investigation_cost: cost,
        ..LegalProfile::default()
    }
}

fn case(id: &str) -> LegalCase {
    LegalCase::new(id, SUBJECT, "district", CaseStage::Observed, Tick::ZERO)
}

fn incriminating(id: &str, allegation: &str) -> Evidence {
    Evidence {
        id: id.into(),
        allegation: allegation.into(),
        polarity: EvidencePolarity::Inculpatory,
        origin: "host-record".into(),
        source: None,
        reliability: 90,
        accessible: true,
        admissible: true,
        tick: Tick::ZERO,
    }
}

#[test]
fn staffed_case_cost_is_paid_from_explicit_authority_account_and_insufficient_funds_roll_back() {
    let cost = LegalCost {
        resource: ResourceId(1),
        amount: q(600),
    };
    let (mut world, account) = fixture(profile(cost), 1, 1_000);
    assert_eq!(
        world.justice().profile.investigation_cost,
        cost,
        "World preserves scenario legal tuning"
    );
    world
        .bind_legal_account(COURT, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    world.enqueue_case(case("paid")).unwrap();
    world
        .transition_case("paid", CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case("paid", CaseStage::Investigating, COURT)
        .unwrap();
    assert_eq!(
        world
            .economy()
            .try_available(account, ResourceId(1))
            .unwrap(),
        q(400)
    );
    assert_eq!(world.case_cost_receipts().len(), 1);
    world.validate().unwrap();

    let (mut poor, account) = fixture(profile(cost), 1, 500);
    poor.bind_legal_account(COURT, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    poor.enqueue_case(case("poor")).unwrap();
    poor.transition_case("poor", CaseStage::Reported, COURT)
        .unwrap();
    let before = poor.clone();
    assert!(
        poor.transition_case("poor", CaseStage::Investigating, COURT)
            .is_err()
    );
    assert_eq!(
        poor, before,
        "a failed legal cost must roll back Justice and World"
    );
}

#[test]
fn legal_cost_stages_can_bind_distinct_authority_accounts_without_account_guessing() {
    let investigation = LegalCost {
        resource: ResourceId(1),
        amount: q(600),
    };
    let hearing = LegalCost {
        resource: ResourceId(1),
        amount: q(200),
    };
    let mut configured = profile(investigation);
    configured.hearing_cost = hearing;
    let (base, investigation_account) = fixture(configured, 1, 1_000);
    let mut economy = base.economy().clone();
    let hearing_account = economy
        .create_account(AccountOwner::Organization(COURT), None)
        .unwrap();
    economy
        .initialize(
            hearing_account,
            ResourceId(1),
            q(300),
            "hearing appropriation",
        )
        .unwrap();
    let mut world = World::new(
        base.tick(),
        base.people().clone(),
        economy,
        base.institutions().clone(),
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    world
        .bind_legal_account(
            COURT,
            CaseStage::Investigating,
            ResourceId(1),
            investigation_account,
        )
        .unwrap();
    world
        .bind_legal_account(COURT, CaseStage::Hearing, ResourceId(1), hearing_account)
        .unwrap();
    world.enqueue_case(case("multi-account")).unwrap();
    world
        .transition_case("multi-account", CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case("multi-account", CaseStage::Investigating, COURT)
        .unwrap();
    world
        .add_case_evidence("multi-account", incriminating("proof", "multi-account"))
        .unwrap();
    world
        .transition_case("multi-account", CaseStage::Accused, COURT)
        .unwrap();
    world
        .transition_case("multi-account", CaseStage::Hearing, COURT)
        .unwrap();
    assert_eq!(
        world
            .economy()
            .try_available(investigation_account, ResourceId(1))
            .unwrap(),
        q(400)
    );
    assert_eq!(
        world
            .economy()
            .try_available(hearing_account, ResourceId(1))
            .unwrap(),
        q(100)
    );
    assert_eq!(world.case_cost_receipts().len(), 2);
    world.validate().unwrap();
}

#[test]
fn direct_investigation_and_hearing_require_free_staff_and_queue_respects_capacity() {
    let (mut world, _) = fixture(profile(LegalCost::default()), 0, 0);
    world.enqueue_case(case("zero")).unwrap();
    world
        .transition_case("zero", CaseStage::Reported, COURT)
        .unwrap();
    let before = world.clone();
    assert!(
        world
            .transition_case("zero", CaseStage::Investigating, COURT)
            .is_err()
    );
    assert_eq!(world, before);
    assert!(world.queued_cases().contains(&"zero".to_owned()));

    let (mut unavailable, _) = fixture(profile(LegalCost::default()), 2, 0);
    for id in 1..=2 {
        unavailable
            .apply_status(fde_core::world::StatusObservation {
                input_id: format!("hold-{id}"),
                subject: PersonId(id),
                observed_at: Tick::ZERO,
                change: LifeChange::Detained,
                source: "host".into(),
                proof: format!("hold-proof-{id}"),
            })
            .unwrap();
    }
    unavailable.enqueue_case(case("no-free-staff")).unwrap();
    unavailable
        .transition_case("no-free-staff", CaseStage::Reported, COURT)
        .unwrap();
    assert!(
        unavailable
            .transition_case("no-free-staff", CaseStage::Investigating, COURT)
            .is_err()
    );

    let (mut world, _) = fixture(profile(LegalCost::default()), 1, 0);
    world.enqueue_case(case("one")).unwrap();
    world
        .transition_case("one", CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case("one", CaseStage::Investigating, COURT)
        .unwrap();
    world.enqueue_case(case("two")).unwrap();
    world
        .transition_case("two", CaseStage::Reported, COURT)
        .unwrap();
    assert!(
        world
            .transition_case("two", CaseStage::Investigating, COURT)
            .is_err()
    );
    world
        .add_case_evidence("one", incriminating("proof", "one"))
        .unwrap();
    world
        .transition_case("one", CaseStage::Accused, COURT)
        .unwrap();
    world
        .transition_case("one", CaseStage::Hearing, COURT)
        .unwrap();
    world
        .transition_case("two", CaseStage::Investigating, COURT)
        .unwrap();
    world
        .add_case_evidence("two", incriminating("proof", "two"))
        .unwrap();
    world
        .transition_case("two", CaseStage::Accused, COURT)
        .unwrap();
    assert!(
        world
            .transition_case("two", CaseStage::Hearing, COURT)
            .is_err()
    );
}

#[test]
fn legal_staff_capacity_is_scoped_to_each_authority_not_world_global() {
    let mut configured = profile(LegalCost::default());
    configured.investigation_capacity = 2;
    let (base, _) = fixture(configured, 1, 0);
    let mut world = add_second_court(base);
    world.enqueue_case(case("court-a")).unwrap();
    world
        .transition_case("court-a", CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case("court-a", CaseStage::Investigating, COURT)
        .unwrap();
    world.enqueue_case(case("court-b")).unwrap();
    world
        .transition_case("court-b", CaseStage::Reported, OrganizationId(8))
        .unwrap();
    world
        .transition_case("court-b", CaseStage::Investigating, OrganizationId(8))
        .unwrap();
    world.enqueue_case(case("court-a-second")).unwrap();
    world
        .transition_case("court-a-second", CaseStage::Reported, COURT)
        .unwrap();
    assert!(
        world
            .transition_case("court-a-second", CaseStage::Investigating, COURT)
            .is_err()
    );

    for (id, authority) in [("court-a", COURT), ("court-b", OrganizationId(8))] {
        world
            .add_case_evidence(id, incriminating(&format!("proof-{id}"), id))
            .unwrap();
        world
            .transition_case(id, CaseStage::Accused, authority)
            .unwrap();
        world
            .transition_case(id, CaseStage::Hearing, authority)
            .unwrap();
    }
    world.validate().unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "second-court-staff-dies".into(),
            subject: PersonId(3),
            observed_at: Tick::new(1),
            change: LifeChange::Dead,
            source: "host".into(),
            proof: "death-confirmed".into(),
        })
        .unwrap();
    world.validate().unwrap();
}

#[test]
fn two_case_bindings_in_one_organization_restore_only_the_bound_office() {
    let (base, _) = fixture(profile(LegalCost::default()), 2, 0);
    let mut organization = base.institutions().organizations[&COURT].clone();
    organization
        .define_office(Office::new(OfficeId(2), "Deputy", 1, vec![]))
        .unwrap();
    organization
        .assign(OfficeId(2), &eligibility(SUBJECT), Tick::ZERO, false)
        .unwrap();
    let institutions = Institutions::new([organization]).unwrap();
    let world = World::new(
        Tick::ZERO,
        base.people().clone(),
        base.economy().clone(),
        institutions,
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    let mut world = world;
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "detain-two-offices".into(),
            subject: SUBJECT,
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "detained".into(),
        })
        .unwrap();

    for (case_id, office) in [("office-a", OfficeId(1)), ("office-b", OfficeId(2))] {
        world.enqueue_case(case(case_id)).unwrap();
        world
            .associate_case_offices(case_id, COURT, &[office])
            .unwrap();
    }
    for case_id in ["office-a", "office-b"] {
        world
            .transition_case(case_id, CaseStage::Reported, COURT)
            .unwrap();
        world
            .transition_case(case_id, CaseStage::Investigating, COURT)
            .unwrap();
        world
            .add_case_evidence(case_id, incriminating(&format!("proof-{case_id}"), case_id))
            .unwrap();
        world
            .transition_case(case_id, CaseStage::Accused, COURT)
            .unwrap();
        if case_id == "office-a" {
            world
                .transition_case(case_id, CaseStage::Hearing, COURT)
                .unwrap();
            world.set_tick(Tick::new(1)).unwrap();
            world
                .record_case_finding(case_id, COURT, Finding::Innocent)
                .unwrap();
        }
    }
    world.set_tick(Tick::new(2)).unwrap();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "release-office-a".into(),
            subject: SUBJECT,
            observed_at: Tick::new(2),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "released".into(),
        })
        .unwrap();
    let offices = &world.institutions().organizations[&COURT].offices;
    assert!(
        offices
            .iter()
            .find(|office| office.id == OfficeId(1))
            .unwrap()
            .titular
            .iter()
            .any(|assignment| assignment.person == SUBJECT
                && !assignment.suspended
                && assignment.end.is_none())
    );
    assert!(
        offices
            .iter()
            .find(|office| office.id == OfficeId(2))
            .unwrap()
            .titular
            .iter()
            .any(|assignment| assignment.person == SUBJECT
                && assignment.suspended
                && assignment.end.is_none())
    );

    world.set_tick(Tick::new(3)).unwrap();
    let offices = &world.institutions().organizations[&COURT].offices;
    assert!(
        offices
            .iter()
            .find(|office| office.id == OfficeId(2))
            .unwrap()
            .titular
            .iter()
            .any(|assignment| assignment.person == SUBJECT
                && assignment.suspended
                && assignment.end.is_none())
    );
    world.validate().unwrap();
}

#[test]
fn detention_guilt_and_initial_innocence_update_assignments_without_freeing_host_custody() {
    let (mut world, _) = fixture(profile(LegalCost::default()), 1, 0);
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "detention-guilty".into(),
            subject: SUBJECT,
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    assert!(
        world.institutions().organizations[&COURT].offices[0]
            .acting
            .iter()
            .any(|a| a.temporary && a.end.is_none())
    );
    world.enqueue_case(case("guilty")).unwrap();
    world
        .associate_case_offices("guilty", COURT, &[OfficeId(1)])
        .unwrap();
    world
        .transition_case("guilty", CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case("guilty", CaseStage::Investigating, COURT)
        .unwrap();
    world
        .add_case_evidence("guilty", incriminating("proof", "guilty"))
        .unwrap();
    world
        .transition_case("guilty", CaseStage::Accused, COURT)
        .unwrap();
    world
        .transition_case("guilty", CaseStage::Hearing, COURT)
        .unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .record_case_finding("guilty", COURT, Finding::Guilty)
        .unwrap();
    assert!(
        matches!(
            world.people()[&SUBJECT].legal_status,
            LegalStatus::Detained { .. }
        ),
        "guilt must not convert confirmed custody into free activity"
    );
    let office = &world.institutions().organizations[&COURT].offices[0];
    assert!(office.titular.iter().any(|a| a.person == SUBJECT
        && a.end_reason == Some(fde_core::institutions::AssignmentEndReason::GuiltyFinding)));

    let (mut held, _) = fixture(profile(LegalCost::default()), 1, 0);
    held.apply_status(fde_core::world::StatusObservation {
        input_id: "detained".into(),
        subject: SUBJECT,
        observed_at: Tick::ZERO,
        change: LifeChange::Detained,
        source: "host".into(),
        proof: "confirmed".into(),
    })
    .unwrap();
    held.enqueue_case(case("innocent")).unwrap();
    held.associate_case_offices("innocent", COURT, &[OfficeId(1)])
        .unwrap();
    held.transition_case("innocent", CaseStage::Reported, COURT)
        .unwrap();
    held.transition_case("innocent", CaseStage::Investigating, COURT)
        .unwrap();
    held.add_case_evidence("innocent", incriminating("proof", "innocent"))
        .unwrap();
    held.transition_case("innocent", CaseStage::Accused, COURT)
        .unwrap();
    held.transition_case("innocent", CaseStage::Hearing, COURT)
        .unwrap();
    held.set_tick(Tick::new(1)).unwrap();
    held.record_case_finding("innocent", COURT, Finding::Innocent)
        .unwrap();
    let pending_snapshot = held.clone();
    assert!(matches!(
        held.people()[&SUBJECT].legal_status,
        LegalStatus::Detained { .. }
    ));
    assert!(
        held.institutions().organizations[&COURT].offices[0]
            .titular
            .iter()
            .any(|a| a.person == SUBJECT && a.suspended && a.end.is_none())
    );
    held.set_tick(Tick::new(2)).unwrap();
    held.apply_status(fde_core::world::StatusObservation {
        input_id: "release-after-acquittal".into(),
        subject: SUBJECT,
        observed_at: Tick::new(2),
        change: LifeChange::Released,
        source: "host".into(),
        proof: "released".into(),
    })
    .unwrap();
    assert!(
        held.institutions().organizations[&COURT].offices[0]
            .titular
            .iter()
            .any(|a| a.person == SUBJECT && !a.suspended && a.end.is_none())
    );
    assert!(
        held.institutions().organizations[&COURT].offices[0]
            .acting
            .iter()
            .all(|a| a.end.is_some())
    );
    for (input_id, change) in [
        ("death-after-initial-restoration", LifeChange::Dead),
        ("detain-after-initial-restoration", LifeChange::Detained),
    ] {
        let mut later = held.clone();
        later.set_tick(Tick::new(3)).unwrap();
        later
            .apply_status(fde_core::world::StatusObservation {
                input_id: input_id.into(),
                subject: SUBJECT,
                observed_at: Tick::new(3),
                change,
                source: "host".into(),
                proof: format!("confirmed:{input_id}"),
            })
            .unwrap();
        later.validate().unwrap();
    }
    {
        let field = "assignments";
        let mut forged: serde_json::Value = serde_json::to_value(&held).unwrap();
        forged["cases"][field] = serde_json::json!([]);
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "removing mandatory {field} linkage must fail"
        );
    }
    let mut forged: serde_json::Value = serde_json::to_value(&pending_snapshot).unwrap();
    forged["cases"]["assignments"] = serde_json::json!([]);
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "detained innocence must retain its office association"
    );
    let mut forged: serde_json::Value = serde_json::to_value(&pending_snapshot).unwrap();
    forged["cases"]["pending_restoration"] = serde_json::json!([]);
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "detained innocence must retain pending restoration"
    );
    let mut forged: serde_json::Value = serde_json::to_value(&world).unwrap();
    forged["cases"]["assignments"] = serde_json::json!([]);
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "guilty effect must retain reverse-linked office binding"
    );
}

#[test]
fn a_new_custody_episode_can_associate_and_restore_the_same_office_again() {
    let (mut world, _) = fixture(profile(LegalCost::default()), 1, 0);
    for (id, arrested_at) in [("first-episode", 0), ("second-episode", 2)] {
        world.set_tick(Tick::new(arrested_at)).unwrap();
        world
            .apply_status(fde_core::world::StatusObservation {
                input_id: format!("detain:{id}"),
                subject: SUBJECT,
                observed_at: Tick::new(arrested_at),
                change: LifeChange::Detained,
                source: "host".into(),
                proof: format!("confirmed-detain:{id}"),
            })
            .unwrap();
        world.enqueue_case(case(id)).unwrap();
        world
            .associate_case_offices(id, COURT, &[OfficeId(1)])
            .unwrap();
        world
            .transition_case(id, CaseStage::Reported, COURT)
            .unwrap();
        world
            .transition_case(id, CaseStage::Investigating, COURT)
            .unwrap();
        world
            .add_case_evidence(id, incriminating(&format!("proof:{id}"), id))
            .unwrap();
        world
            .transition_case(id, CaseStage::Accused, COURT)
            .unwrap();
        world
            .transition_case(id, CaseStage::Hearing, COURT)
            .unwrap();
        world.set_tick(Tick::new(arrested_at + 1)).unwrap();
        world
            .record_case_finding(id, COURT, Finding::Innocent)
            .unwrap();
        world.set_tick(Tick::new(arrested_at + 2)).unwrap();
        world
            .apply_status(fde_core::world::StatusObservation {
                input_id: format!("release:{id}"),
                subject: SUBJECT,
                observed_at: Tick::new(arrested_at + 2),
                change: LifeChange::Released,
                source: "host".into(),
                proof: format!("confirmed-release:{id}"),
            })
            .unwrap();
        assert_eq!(
            world.institutions().organizations[&COURT].active_holder(OfficeId(1)),
            Some(SUBJECT)
        );
        world.validate().unwrap();
    }
    let json = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&json).unwrap(), world);
}

#[test]
fn successful_appeal_restores_only_its_case_assignment_and_dead_people_stay_ended() {
    let (mut world, _) = fixture(profile(LegalCost::default()), 1, 0);
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "detain-for-case".into(),
            subject: SUBJECT,
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "held".into(),
        })
        .unwrap();
    world.enqueue_case(case("appeal-A")).unwrap();
    world
        .associate_case_offices("appeal-A", COURT, &[OfficeId(1)])
        .unwrap();
    world
        .transition_case("appeal-A", CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case("appeal-A", CaseStage::Investigating, COURT)
        .unwrap();
    world
        .add_case_evidence("appeal-A", incriminating("proof-A", "appeal-A"))
        .unwrap();
    world
        .transition_case("appeal-A", CaseStage::Accused, COURT)
        .unwrap();
    world
        .transition_case("appeal-A", CaseStage::Hearing, COURT)
        .unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .record_case_finding("appeal-A", COURT, Finding::Guilty)
        .unwrap();
    assert!(
        world.institutions().organizations[&COURT].offices[0]
            .titular
            .iter()
            .any(|a| a.person == SUBJECT
                && a.end_reason
                    == Some(fde_core::institutions::AssignmentEndReason::GuiltyFinding))
    );
    world.set_tick(Tick::new(2)).unwrap();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "release-before-appeal".into(),
            subject: SUBJECT,
            observed_at: Tick::new(2),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "released".into(),
        })
        .unwrap();
    assert_ne!(
        world.institutions().organizations[&COURT].active_holder(OfficeId(1)),
        Some(SUBJECT),
        "ordinary release alone cannot restore a guilty-ended title"
    );
    let mut forged: serde_json::Value = serde_json::to_value(&world).unwrap();
    forged["cases"]["assignments"][0]["office"] = serde_json::json!(999);
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "office linkage must point to the exact historical assignment"
    );
    world.set_tick(Tick::new(3)).unwrap();
    world
        .transition_case("appeal-A", CaseStage::Appeal, COURT)
        .unwrap();
    world.set_tick(Tick::new(5)).unwrap();
    world
        .transition_case("appeal-A", CaseStage::Hearing, COURT)
        .unwrap();
    world.set_tick(Tick::new(6)).unwrap();
    world
        .record_case_finding("appeal-A", COURT, Finding::Innocent)
        .unwrap();
    assert!(
        world
            .justice()
            .appeal_restoration_receipt("appeal-A")
            .is_ok()
    );
    assert!(world.people()[&SUBJECT].life == LifeState::Alive);
    assert_eq!(
        world.people()[&SUBJECT].legal_status,
        LegalStatus::Acquitted { at: Tick::new(6) }
    );
    let wire = serde_json::to_value(&world).unwrap();
    assert_eq!(
        wire["cases"]["assignments"][0]["state"], "guilty_ended",
        "case must own its exact guilty-ended assignment link: {wire}"
    );
    world
        .restore_case_after_appeal(
            "appeal-A",
            fde_core::institutions::RestorationConflictPolicy::DenyIfCardinalityExceeded,
        )
        .unwrap();
    assert_eq!(
        world.institutions().organizations[&COURT].active_holder(OfficeId(1)),
        Some(SUBJECT)
    );
    for (input_id, change) in [
        ("death-after-appeal-restoration", LifeChange::Dead),
        ("detain-after-appeal-restoration", LifeChange::Detained),
    ] {
        let mut later = world.clone();
        later.set_tick(Tick::new(7)).unwrap();
        later
            .apply_status(fde_core::world::StatusObservation {
                input_id: input_id.into(),
                subject: SUBJECT,
                observed_at: Tick::new(7),
                change,
                source: "host".into(),
                proof: format!("confirmed:{input_id}"),
            })
            .unwrap();
        later.validate().unwrap();
    }
    let mut subsequent_guilt = world.clone();
    subsequent_guilt.set_tick(Tick::new(7)).unwrap();
    subsequent_guilt
        .enqueue_case(case("guilt-after-appeal"))
        .unwrap();
    subsequent_guilt
        .transition_case("guilt-after-appeal", CaseStage::Reported, COURT)
        .unwrap();
    subsequent_guilt
        .transition_case("guilt-after-appeal", CaseStage::Investigating, COURT)
        .unwrap();
    subsequent_guilt
        .add_case_evidence(
            "guilt-after-appeal",
            incriminating("proof-new", "guilt-after-appeal"),
        )
        .unwrap();
    subsequent_guilt
        .transition_case("guilt-after-appeal", CaseStage::Accused, COURT)
        .unwrap();
    subsequent_guilt
        .transition_case("guilt-after-appeal", CaseStage::Hearing, COURT)
        .unwrap();
    subsequent_guilt.set_tick(Tick::new(8)).unwrap();
    subsequent_guilt
        .record_case_finding("guilt-after-appeal", COURT, Finding::Guilty)
        .unwrap();
    subsequent_guilt.validate().unwrap();

    let (mut unrelated, _) = fixture(profile(LegalCost::default()), 1, 0);
    unrelated.enqueue_case(case("unrelated")).unwrap();
    unrelated
        .transition_case("unrelated", CaseStage::Reported, COURT)
        .unwrap();
    unrelated
        .transition_case("unrelated", CaseStage::Investigating, COURT)
        .unwrap();
    unrelated
        .add_case_evidence("unrelated", incriminating("proof-U", "unrelated"))
        .unwrap();
    unrelated
        .transition_case("unrelated", CaseStage::Accused, COURT)
        .unwrap();
    unrelated
        .transition_case("unrelated", CaseStage::Hearing, COURT)
        .unwrap();
    unrelated.set_tick(Tick::new(1)).unwrap();
    unrelated
        .record_case_finding("unrelated", COURT, Finding::Innocent)
        .unwrap();
    assert!(
        unrelated
            .restore_case_after_appeal(
                "unrelated",
                fde_core::institutions::RestorationConflictPolicy::DenyIfCardinalityExceeded
            )
            .is_err()
    );

    let (mut dead, _) = fixture(profile(LegalCost::default()), 1, 0);
    dead.apply_status(fde_core::world::StatusObservation {
        input_id: "detain-dead".into(),
        subject: SUBJECT,
        observed_at: Tick::ZERO,
        change: LifeChange::Detained,
        source: "host".into(),
        proof: "held".into(),
    })
    .unwrap();
    dead.enqueue_case(case("dead-appeal")).unwrap();
    dead.associate_case_offices("dead-appeal", COURT, &[OfficeId(1)])
        .unwrap();
    dead.transition_case("dead-appeal", CaseStage::Reported, COURT)
        .unwrap();
    dead.transition_case("dead-appeal", CaseStage::Investigating, COURT)
        .unwrap();
    dead.add_case_evidence("dead-appeal", incriminating("proof-D", "dead-appeal"))
        .unwrap();
    dead.transition_case("dead-appeal", CaseStage::Accused, COURT)
        .unwrap();
    dead.transition_case("dead-appeal", CaseStage::Hearing, COURT)
        .unwrap();
    dead.set_tick(Tick::new(1)).unwrap();
    dead.record_case_finding("dead-appeal", COURT, Finding::Guilty)
        .unwrap();
    dead.set_tick(Tick::new(2)).unwrap();
    dead.apply_status(fde_core::world::StatusObservation {
        input_id: "dead-terminal".into(),
        subject: SUBJECT,
        observed_at: Tick::new(2),
        change: LifeChange::Dead,
        source: "host".into(),
        proof: "dead".into(),
    })
    .unwrap();
    assert!(
        dead.restore_case_after_appeal(
            "dead-appeal",
            fde_core::institutions::RestorationConflictPolicy::DisplaceNewestTitular
        )
        .is_err()
    );
    assert_ne!(
        dead.institutions().organizations[&COURT].active_holder(OfficeId(1)),
        Some(SUBJECT)
    );
}

#[test]
fn issued_orders_do_not_custody_until_matching_confirmed_input_and_duplicates_are_idempotent() {
    let (mut world, _) = fixture(profile(LegalCost::default()), 1, 0);
    let order = world
        .issue_legal_order(COURT, SUBJECT, OrderAction::Custody, "district", None)
        .unwrap();
    assert!(!matches!(
        world.people()[&SUBJECT].legal_status,
        LegalStatus::Detained { .. }
    ));
    let pending = OrderExecutionInput {
        input_id: "pending".into(),
        order_id: order,
        target: SUBJECT,
        action: OrderAction::Custody,
        observed_at: Tick::ZERO,
        confirmation: WorldConfirmation::Pending,
        source: "host/game".into(),
        proof: "pending-proof".into(),
    };
    assert!(!world.execute_legal_order(pending, COURT).unwrap());
    let input = OrderExecutionInput {
        input_id: "custody-1".into(),
        order_id: order,
        target: SUBJECT,
        action: OrderAction::Custody,
        observed_at: Tick::ZERO,
        confirmation: WorldConfirmation::Confirmed,
        source: "host/game".into(),
        proof: "provider-confirmed".into(),
    };
    assert!(world.execute_legal_order(input.clone(), COURT).unwrap());
    assert!(matches!(
        world.people()[&SUBJECT].legal_status,
        LegalStatus::Detained { .. }
    ));
    let after = world.clone();
    let mut forged: serde_json::Value = serde_json::to_value(&world).unwrap();
    forged["cases"]["order_inputs"]["custody-1"]["input"]["proof"] = serde_json::json!("forged");
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "confirmation provenance is linked to the canonical effect"
    );
    assert!(!world.execute_legal_order(input.clone(), COURT).unwrap());
    assert_eq!(world, after);
    let mut conflict = input;
    conflict.action = OrderAction::VirtualRestriction;
    assert!(world.execute_legal_order(conflict, COURT).is_err());
    assert_eq!(world, after);

    let virtual_order = world
        .issue_legal_order(
            COURT,
            PersonId(2),
            OrderAction::VirtualRestriction,
            "district",
            None,
        )
        .unwrap();
    let virtual_input = OrderExecutionInput {
        input_id: "virtual-1".into(),
        order_id: virtual_order,
        target: PersonId(2),
        action: OrderAction::VirtualRestriction,
        observed_at: Tick::ZERO,
        confirmation: WorldConfirmation::Confirmed,
        source: "host/game".into(),
        proof: "provider-confirmed".into(),
    };
    world.execute_legal_order(virtual_input, COURT).unwrap();
    assert!(!matches!(
        world.people()[&PersonId(2)].legal_status,
        LegalStatus::Detained { .. }
    ));
    let snapshot = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&snapshot).unwrap(), world);
}

#[test]
fn nonempty_legal_world_roundtrips_and_rejects_forged_cost_cursor_and_case_links() {
    let cost = LegalCost {
        resource: ResourceId(1),
        amount: q(100),
    };
    let (mut world, account) = fixture(profile(cost), 1, 1_000);
    world
        .bind_legal_account(COURT, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    world.enqueue_case(case("json")).unwrap();
    world
        .transition_case("json", CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case("json", CaseStage::Investigating, COURT)
        .unwrap();
    let json = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&json).unwrap(), world);
    let mut forged: serde_json::Value = serde_json::from_str(&json).unwrap();
    forged["cases"]["cost_receipts"][0]["ledger_id"] = serde_json::json!(999999);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged: serde_json::Value = serde_json::from_str(&json).unwrap();
    forged["cases"]["effect_cursor"] = serde_json::json!(0);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged: serde_json::Value = serde_json::from_str(&json).unwrap();
    forged["justice"]["cases"]["json"]["subject"] = serde_json::json!(999);
    assert!(serde_json::from_value::<World>(forged).is_err());
}
