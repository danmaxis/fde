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

fn lifecycle_world() -> (World, OrganizationId, OrganizationId, OrganizationId) {
    use fde_core::institutions::LifecycleMode;

    let (base, _) = fixture(LegalProfile::default(), 1, 0);
    let source = COURT;
    let middle = OrganizationId(8);
    let final_org = OrganizationId(9);
    let independent_court = OrganizationId(10);
    let middle_holder = PersonId(3);
    let final_holder = PersonId(4);
    let court_staff = PersonId(5);
    let mut people = base.people().clone();
    for (id, name, organization) in [
        (middle_holder, "Middle holder", middle),
        (final_holder, "Final holder", final_org),
        (court_staff, "Independent court staff", independent_court),
    ] {
        let mut person = Individual::new(id, name);
        person.relations.membership = Some(organization);
        people.insert(id, person);
    }

    let mut institutions = base.institutions().clone();
    let source_org = institutions.organizations.get_mut(&source).unwrap();
    source_org.set_lifecycle_mode(LifecycleMode::Dynamic);
    source_org.capacities.push(("operating".into(), 1));
    source_org.capacities.sort();

    let mut middle_org = Organization::new(
        middle,
        "Middle successor",
        GovernancePolicy::Decentralized { local_limit: 4 },
    )
    .unwrap();
    middle_org.set_lifecycle_mode(LifecycleMode::Dynamic);
    middle_org.capacities = vec![("operating".into(), 1)];
    middle_org.add_member(middle_holder, Tick::ZERO).unwrap();
    middle_org
        .define_office(Office::new(
            OfficeId(20),
            "Middle unrelated office",
            1,
            vec![],
        ))
        .unwrap();
    middle_org
        .assign(
            OfficeId(20),
            &fde_core::institutions::Eligibility {
                person: middle_holder,
                alive: true,
                in_custody: false,
                skills: vec![],
                support: 50,
                member_of: vec![middle],
            },
            Tick::ZERO,
            false,
        )
        .unwrap();

    let mut final_organization = Organization::new(
        final_org,
        "Final successor",
        GovernancePolicy::Decentralized { local_limit: 4 },
    )
    .unwrap();
    final_organization.set_lifecycle_mode(LifecycleMode::Dynamic);
    final_organization.capacities = vec![("operating".into(), 1)];
    final_organization
        .add_member(final_holder, Tick::ZERO)
        .unwrap();
    final_organization
        .define_office(Office::new(
            OfficeId(30),
            "Final unrelated office",
            1,
            vec![],
        ))
        .unwrap();
    final_organization
        .assign(
            OfficeId(30),
            &fde_core::institutions::Eligibility {
                person: final_holder,
                alive: true,
                in_custody: false,
                skills: vec![],
                support: 50,
                member_of: vec![final_org],
            },
            Tick::ZERO,
            false,
        )
        .unwrap();

    let mut court = Organization::new(
        independent_court,
        "Independent Court",
        GovernancePolicy::Decentralized { local_limit: 4 },
    )
    .unwrap();
    court.capacities = vec![("legal_staff".into(), 1)];
    court.add_member(court_staff, Tick::ZERO).unwrap();
    institutions.organizations.insert(middle, middle_org);
    institutions
        .organizations
        .insert(final_org, final_organization);
    institutions.organizations.insert(independent_court, court);

    let mut justice = base.justice().clone();
    justice
        .register_authority(fde_core::justice::AuthorityGrant {
            organization: independent_court,
            competencies: vec![
                fde_core::justice::Competency::Investigate,
                fde_core::justice::Competency::Prosecute,
                fde_core::justice::Competency::Judge,
                fde_core::justice::Competency::Appeal,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();

    let world = World::new(
        base.tick(),
        people,
        base.economy().clone(),
        institutions,
        justice,
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    (world, source, middle, final_org)
}

fn authorize_transfer(request: &mut fde_core::world::LifecycleRequest, source_actor: PersonId) {
    request.source_authorization.actor = source_actor;
}

fn prepare_detained_case(world: &mut World, case_id: &str) {
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: format!("custody:{case_id}"),
            subject: SUBJECT,
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: format!("confirmed:{case_id}"),
        })
        .unwrap();
    world.enqueue_case(case(case_id)).unwrap();
    world
        .associate_case_offices(case_id, COURT, &[OfficeId(1)])
        .unwrap();
    world
        .transition_case(case_id, CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case(case_id, CaseStage::Investigating, COURT)
        .unwrap();
    world
        .add_case_evidence(case_id, incriminating(&format!("proof:{case_id}"), case_id))
        .unwrap();
    world
        .transition_case(case_id, CaseStage::Accused, COURT)
        .unwrap();
    world
        .transition_case(case_id, CaseStage::Hearing, COURT)
        .unwrap();
    world.set_tick(Tick::new(1)).unwrap();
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

#[test]
fn suspended_case_office_must_survive_real_merger() {
    use fde_core::institutions::LifecycleMode;
    use fde_core::world::LifecycleRequest;

    let (base, _) = fixture(LegalProfile::default(), 1, 0);
    let successor = OrganizationId(8);
    let voter = PersonId(3);
    let mut people = base.people().clone();
    let mut person = Individual::new(voter, "Successor voter");
    person.relations.membership = Some(successor);
    people.insert(voter, person);
    let mut institutions = base.institutions().clone();
    let source = institutions.organizations.get_mut(&COURT).unwrap();
    source.set_lifecycle_mode(LifecycleMode::Dynamic);
    source.capacities.push(("operating".into(), 1));
    source.capacities.sort();
    let mut target = Organization::new(
        successor,
        "Successor",
        GovernancePolicy::Decentralized { local_limit: 1 },
    )
    .unwrap();
    target.set_lifecycle_mode(LifecycleMode::Dynamic);
    target.capacities = vec![("operating".into(), 1)];
    target.add_member(voter, Tick::ZERO).unwrap();
    institutions.organizations.insert(successor, target);
    let mut world = World::new(
        base.tick(),
        people,
        base.economy().clone(),
        institutions,
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "custody".into(),
            subject: SUBJECT,
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    world.enqueue_case(case("pending")).unwrap();
    world
        .associate_case_offices("pending", COURT, &[OfficeId(1)])
        .unwrap();
    let mut request = LifecycleRequest::merge(COURT, successor, voter, Tick::ZERO);
    request.source_authorization.actor = PersonId(2);
    world.merge_organizations(request).unwrap();
    world.validate().unwrap();
    let restored: World = serde_json::from_str(&serde_json::to_string(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
}

#[test]
fn lifecycle_journal_rejects_a_forged_office_remap() {
    use fde_core::institutions::LifecycleMode;
    use fde_core::world::LifecycleRequest;

    let (base, _) = fixture(LegalProfile::default(), 1, 0);
    let source = COURT;
    let successor = OrganizationId(8);
    let voter = PersonId(3);
    let mut people = base.people().clone();
    let mut person = Individual::new(voter, "Successor voter");
    person.relations.membership = Some(successor);
    people.insert(voter, person);
    let mut institutions = base.institutions().clone();
    let source_org = institutions.organizations.get_mut(&source).unwrap();
    source_org.set_lifecycle_mode(LifecycleMode::Dynamic);
    source_org.capacities.push(("operating".into(), 1));
    source_org.capacities.sort();
    let mut target = Organization::new(
        successor,
        "Successor",
        GovernancePolicy::Decentralized { local_limit: 1 },
    )
    .unwrap();
    target.set_lifecycle_mode(LifecycleMode::Dynamic);
    target.capacities = vec![("operating".into(), 1)];
    target.add_member(voter, Tick::ZERO).unwrap();
    institutions.organizations.insert(successor, target);
    let mut world = World::new(
        base.tick(),
        people,
        base.economy().clone(),
        institutions,
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    let mut request = LifecycleRequest::merge(source, successor, voter, Tick::ZERO);
    request.source_authorization.actor = SUBJECT;
    world.merge_organizations(request).unwrap();
    assert_eq!(
        world.lifecycle_journal()[0].office_remaps,
        vec![(OfficeId(1), OfficeId(2))]
    );

    let mut forged = serde_json::to_value(&world).unwrap();
    forged["lifecycle_journal"][0]["office_remaps"] = serde_json::json!([[1, 999]]);
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "journal remaps must match the canonical institutional transformation"
    );
}

#[test]
fn suspended_case_office_survives_dissolution_and_resolves_after_transfer() {
    use fde_core::world::LifecycleRequest;

    let (mut world, source, successor, _) = lifecycle_world();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "dissolution-custody".into(),
            subject: SUBJECT,
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    world.enqueue_case(case("dissolution-innocence")).unwrap();
    world
        .associate_case_offices("dissolution-innocence", source, &[OfficeId(1)])
        .unwrap();
    world
        .transition_case("dissolution-innocence", CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case("dissolution-innocence", CaseStage::Investigating, COURT)
        .unwrap();
    world
        .add_case_evidence(
            "dissolution-innocence",
            incriminating("dissolution-proof", "dissolution-innocence"),
        )
        .unwrap();
    world
        .transition_case("dissolution-innocence", CaseStage::Accused, COURT)
        .unwrap();
    world
        .transition_case("dissolution-innocence", CaseStage::Hearing, COURT)
        .unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .record_case_finding("dissolution-innocence", COURT, Finding::Innocent)
        .unwrap();
    let original_links = serde_json::to_value(&world).unwrap()["cases"]["assignments"].clone();

    let mut request = LifecycleRequest::dissolve(source, successor, PersonId(3), world.tick());
    authorize_transfer(&mut request, PersonId(2));
    world.dissolve_organization(request).unwrap();
    assert_eq!(
        serde_json::to_value(&world).unwrap()["cases"]["assignments"],
        original_links,
        "the immutable case-office association key retains its original organization/office"
    );
    assert_eq!(
        world.lifecycle_journal()[0].office_remaps,
        vec![(OfficeId(1), OfficeId(31))]
    );
    world.set_tick(Tick::new(2)).unwrap();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "release-after-dissolution".into(),
            subject: SUBJECT,
            observed_at: Tick::new(2),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "released".into(),
        })
        .unwrap();
    assert_eq!(
        world.institutions().organizations[&successor].active_holder(OfficeId(31)),
        Some(SUBJECT),
        "the old association resolves to the transferred office"
    );
    assert_eq!(
        world.institutions().organizations[&successor].active_holder(OfficeId(20)),
        Some(PersonId(3)),
        "an unrelated successor office remains untouched"
    );
    assert!(
        world.institutions().organizations[&successor]
            .offices
            .iter()
            .find(|office| office.id == OfficeId(31))
            .unwrap()
            .acting
            .iter()
            .all(|assignment| assignment.end.is_some())
    );
    world.validate().unwrap();
    let json = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&json).unwrap(), world);
}

#[test]
fn same_tick_chained_merge_and_dissolution_resolve_original_case_link_at_final_office() {
    use fde_core::world::LifecycleRequest;

    let (mut world, source, middle, final_org) = lifecycle_world();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "chain-custody".into(),
            subject: SUBJECT,
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    world.enqueue_case(case("chain-innocence")).unwrap();
    world
        .associate_case_offices("chain-innocence", source, &[OfficeId(1)])
        .unwrap();
    world
        .transition_case("chain-innocence", CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case("chain-innocence", CaseStage::Investigating, COURT)
        .unwrap();
    world
        .add_case_evidence(
            "chain-innocence",
            incriminating("chain-proof", "chain-innocence"),
        )
        .unwrap();
    world
        .transition_case("chain-innocence", CaseStage::Accused, COURT)
        .unwrap();
    world
        .transition_case("chain-innocence", CaseStage::Hearing, COURT)
        .unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .record_case_finding("chain-innocence", COURT, Finding::Innocent)
        .unwrap();
    let original_links = serde_json::to_value(&world).unwrap()["cases"]["assignments"].clone();

    let mut merge = LifecycleRequest::merge(source, middle, PersonId(3), world.tick());
    authorize_transfer(&mut merge, PersonId(2));
    world.merge_organizations(merge).unwrap();
    let after_merge = world.clone();
    let mut failed_dissolution =
        LifecycleRequest::dissolve(middle, final_org, SUBJECT, world.tick());
    authorize_transfer(&mut failed_dissolution, PersonId(3));
    assert!(world.dissolve_organization(failed_dissolution).is_err());
    assert_eq!(
        world, after_merge,
        "a failed second transformation rolls back all stores"
    );

    let mut dissolution = LifecycleRequest::dissolve(middle, final_org, PersonId(4), world.tick());
    authorize_transfer(&mut dissolution, PersonId(3));
    world.dissolve_organization(dissolution).unwrap();
    assert_eq!(
        serde_json::to_value(&world).unwrap()["cases"]["assignments"],
        original_links,
        "both transformations preserve the historical association key byte-for-byte"
    );
    assert_eq!(
        world.lifecycle_journal()[0].office_remaps,
        vec![(OfficeId(1), OfficeId(31))]
    );
    assert_eq!(
        world.lifecycle_journal()[1].office_remaps,
        vec![(OfficeId(20), OfficeId(32)), (OfficeId(31), OfficeId(33))]
    );
    assert_eq!(
        world.institutions().organizations[&final_org].active_holder(OfficeId(30)),
        Some(PersonId(4)),
        "the pre-existing final-organization office is not captured by an ID collision"
    );
    world.set_tick(Tick::new(2)).unwrap();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "chain-release".into(),
            subject: SUBJECT,
            observed_at: Tick::new(2),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "released".into(),
        })
        .unwrap();
    assert_eq!(
        world.institutions().organizations[&final_org].active_holder(OfficeId(33)),
        Some(SUBJECT)
    );
    assert_eq!(
        world.institutions().organizations[&final_org].active_holder(OfficeId(32)),
        Some(PersonId(3))
    );
    assert!(
        world.institutions().organizations[&final_org]
            .offices
            .iter()
            .find(|office| office.id == OfficeId(33))
            .unwrap()
            .acting
            .iter()
            .all(|assignment| assignment.end.is_some())
    );
    world.validate().unwrap();
    let json = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&json).unwrap(), world);
}

#[test]
fn guilty_ended_assignment_link_remains_historical_when_its_office_is_merged() {
    use fde_core::world::LifecycleRequest;

    let (mut world, source, middle, _) = lifecycle_world();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "guilty-transfer-custody".into(),
            subject: SUBJECT,
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    world.enqueue_case(case("guilty-transfer")).unwrap();
    world
        .associate_case_offices("guilty-transfer", source, &[OfficeId(1)])
        .unwrap();
    world
        .transition_case("guilty-transfer", CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case("guilty-transfer", CaseStage::Investigating, COURT)
        .unwrap();
    world
        .add_case_evidence(
            "guilty-transfer",
            incriminating("guilty-transfer-proof", "guilty-transfer"),
        )
        .unwrap();
    world
        .transition_case("guilty-transfer", CaseStage::Accused, COURT)
        .unwrap();
    world
        .transition_case("guilty-transfer", CaseStage::Hearing, COURT)
        .unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .record_case_finding("guilty-transfer", COURT, Finding::Guilty)
        .unwrap();
    let linked = serde_json::to_value(&world).unwrap()["cases"]["assignments"].clone();
    assert_eq!(linked[0]["state"], "guilty_ended");

    let mut request = LifecycleRequest::merge(source, middle, PersonId(3), world.tick());
    authorize_transfer(&mut request, PersonId(2));
    world.merge_organizations(request).unwrap();
    let wire = serde_json::to_value(&world).unwrap();
    assert_eq!(wire["cases"]["assignments"], linked);
    assert_eq!(
        wire["lifecycle_journal"][0]["office_remaps"],
        serde_json::json!([[1, 31]])
    );
    world.validate().unwrap();
    let json = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&json).unwrap(), world);
}

#[test]
fn innocence_and_appeal_restored_links_survive_transfer_after_restoration() {
    use fde_core::world::LifecycleRequest;

    let (mut innocent, source, middle, _) = lifecycle_world();
    prepare_detained_case(&mut innocent, "restored-before-transfer");
    innocent
        .record_case_finding("restored-before-transfer", COURT, Finding::Innocent)
        .unwrap();
    innocent.set_tick(Tick::new(2)).unwrap();
    innocent
        .apply_status(fde_core::world::StatusObservation {
            input_id: "release-before-transfer".into(),
            subject: SUBJECT,
            observed_at: Tick::new(2),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "released".into(),
        })
        .unwrap();
    let innocent_link = serde_json::to_value(&innocent).unwrap()["cases"]["assignments"].clone();
    assert_eq!(innocent_link[0]["state"], "restored");
    let mut request = LifecycleRequest::merge(source, middle, PersonId(3), innocent.tick());
    authorize_transfer(&mut request, SUBJECT);
    innocent.merge_organizations(request).unwrap();
    let innocent_wire = serde_json::to_value(&innocent).unwrap();
    assert_eq!(innocent_wire["cases"]["assignments"], innocent_link);
    assert_eq!(
        innocent_wire["lifecycle_journal"][0]["office_remaps"],
        serde_json::json!([[1, 31]])
    );
    assert_eq!(
        innocent.institutions().organizations[&middle].active_holder(OfficeId(31)),
        Some(SUBJECT)
    );
    innocent.validate().unwrap();
    let snapshot = serde_json::to_string(&innocent).unwrap();
    assert_eq!(serde_json::from_str::<World>(&snapshot).unwrap(), innocent);

    let (mut appealed, source, middle, _) = lifecycle_world();
    prepare_detained_case(&mut appealed, "appeal-restored-before-transfer");
    appealed
        .record_case_finding("appeal-restored-before-transfer", COURT, Finding::Guilty)
        .unwrap();
    appealed.set_tick(Tick::new(2)).unwrap();
    appealed
        .apply_status(fde_core::world::StatusObservation {
            input_id: "appeal-release-before-transfer".into(),
            subject: SUBJECT,
            observed_at: Tick::new(2),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "released".into(),
        })
        .unwrap();
    appealed.set_tick(Tick::new(3)).unwrap();
    appealed
        .transition_case("appeal-restored-before-transfer", CaseStage::Appeal, COURT)
        .unwrap();
    appealed.set_tick(Tick::new(5)).unwrap();
    appealed
        .transition_case("appeal-restored-before-transfer", CaseStage::Hearing, COURT)
        .unwrap();
    appealed.set_tick(Tick::new(6)).unwrap();
    appealed
        .record_case_finding("appeal-restored-before-transfer", COURT, Finding::Innocent)
        .unwrap();
    appealed
        .restore_case_after_appeal(
            "appeal-restored-before-transfer",
            fde_core::institutions::RestorationConflictPolicy::DenyIfCardinalityExceeded,
        )
        .unwrap();
    let appeal_link = serde_json::to_value(&appealed).unwrap()["cases"]["assignments"].clone();
    assert_eq!(appeal_link[0]["state"], "restored");
    assert_eq!(appeal_link[0]["restoration"]["kind"], "appeal_reversal");
    let mut request = LifecycleRequest::merge(source, middle, PersonId(3), appealed.tick());
    authorize_transfer(&mut request, SUBJECT);
    appealed.merge_organizations(request).unwrap();
    let appeal_wire = serde_json::to_value(&appealed).unwrap();
    assert_eq!(appeal_wire["cases"]["assignments"], appeal_link);
    assert_eq!(
        appeal_wire["lifecycle_journal"][0]["office_remaps"],
        serde_json::json!([[1, 31]])
    );
    assert_eq!(
        appealed.institutions().organizations[&middle].active_holder(OfficeId(31)),
        Some(SUBJECT)
    );
    appealed.validate().unwrap();
    let snapshot = serde_json::to_string(&appealed).unwrap();
    assert_eq!(serde_json::from_str::<World>(&snapshot).unwrap(), appealed);
}

#[test]
fn unresolved_case_office_cannot_be_reassociated_through_a_lifecycle_remap() {
    use fde_core::world::LifecycleRequest;

    let (mut world, source, successor, _) = lifecycle_world();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "association-remap-custody".into(),
            subject: SUBJECT,
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    world.enqueue_case(case("association-original")).unwrap();
    world
        .associate_case_offices("association-original", source, &[OfficeId(1)])
        .unwrap();
    let mut merge = LifecycleRequest::merge(source, successor, PersonId(3), Tick::ZERO);
    authorize_transfer(&mut merge, PersonId(2));
    world.merge_organizations(merge).unwrap();

    let mut another_case = world.clone();
    another_case
        .enqueue_case(case("association-bypass"))
        .unwrap();
    let before_new_case_association = another_case.clone();
    let new_case_rejected = another_case
        .associate_case_offices("association-bypass", successor, &[OfficeId(31)])
        .is_err();
    let new_case_rolled_back = another_case == before_new_case_association;

    let mut same_case = world;
    let before_same_case_association = same_case.clone();
    let same_case_rejected = same_case
        .associate_case_offices("association-original", successor, &[OfficeId(31)])
        .is_err();
    let same_case_rolled_back = same_case == before_same_case_association;

    assert!(
        new_case_rejected,
        "a remapped view of an unresolved historical assignment is already bound"
    );
    assert!(
        new_case_rolled_back,
        "failed association under a new case must roll back exactly"
    );
    assert!(
        same_case_rejected,
        "the same case cannot acquire a second key for its already-bound assignment"
    );
    assert!(
        same_case_rolled_back,
        "failed duplicate association must roll back exactly"
    );
}

#[test]
fn independent_court_finding_and_appeal_resolve_original_office_after_two_transfers() {
    use fde_core::world::LifecycleRequest;

    const INDEPENDENT_COURT: OrganizationId = OrganizationId(10);
    let (mut world, source, middle, final_org) = lifecycle_world();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "post-transfer-finding-custody".into(),
            subject: SUBJECT,
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    world.enqueue_case(case("post-transfer-appeal")).unwrap();
    world
        .associate_case_offices("post-transfer-appeal", source, &[OfficeId(1)])
        .unwrap();
    let initial_link = serde_json::to_value(&world).unwrap()["cases"]["assignments"][0].clone();

    let mut merge = LifecycleRequest::merge(source, middle, PersonId(3), Tick::ZERO);
    authorize_transfer(&mut merge, PersonId(2));
    world.merge_organizations(merge).unwrap();
    world
        .transition_case(
            "post-transfer-appeal",
            CaseStage::Reported,
            INDEPENDENT_COURT,
        )
        .unwrap();
    world
        .transition_case(
            "post-transfer-appeal",
            CaseStage::Investigating,
            INDEPENDENT_COURT,
        )
        .unwrap();
    world
        .add_case_evidence(
            "post-transfer-appeal",
            incriminating("post-transfer-proof", "post-transfer-appeal"),
        )
        .unwrap();
    world
        .transition_case(
            "post-transfer-appeal",
            CaseStage::Accused,
            INDEPENDENT_COURT,
        )
        .unwrap();
    world
        .transition_case(
            "post-transfer-appeal",
            CaseStage::Hearing,
            INDEPENDENT_COURT,
        )
        .unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .record_case_finding("post-transfer-appeal", INDEPENDENT_COURT, Finding::Guilty)
        .unwrap();
    let guilty_wire = serde_json::to_value(&world).unwrap();
    let guilty_link = &guilty_wire["cases"]["assignments"][0];
    for key in [
        "case_id",
        "organization",
        "office",
        "person",
        "started",
        "associated_at",
    ] {
        assert_eq!(
            guilty_link[key], initial_link[key],
            "historical key field {key}"
        );
    }
    assert_eq!(guilty_link["state"], "guilty_ended");
    assert_eq!(
        world.institutions().organizations[&middle]
            .offices
            .iter()
            .find(|office| office.id == OfficeId(31))
            .unwrap()
            .titular
            .iter()
            .find(|assignment| assignment.person == SUBJECT)
            .unwrap()
            .end,
        Some(Tick::new(1)),
        "the actual post-transfer guilty finding ends the remapped title at its finding tick"
    );
    world.set_tick(Tick::new(2)).unwrap();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "post-transfer-appeal-release".into(),
            subject: SUBJECT,
            observed_at: Tick::new(2),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "released".into(),
        })
        .unwrap();
    let mut dissolution = LifecycleRequest::dissolve(middle, final_org, PersonId(4), world.tick());
    authorize_transfer(&mut dissolution, PersonId(3));
    world.dissolve_organization(dissolution).unwrap();
    let after_second_transfer = serde_json::to_value(&world).unwrap();
    assert_eq!(
        after_second_transfer["cases"]["assignments"][0]["organization"],
        initial_link["organization"]
    );
    assert_eq!(
        after_second_transfer["cases"]["assignments"][0]["office"],
        initial_link["office"]
    );
    assert_eq!(
        after_second_transfer["lifecycle_journal"][1]["office_remaps"],
        serde_json::json!([[20, 32], [31, 33]])
    );

    world.set_tick(Tick::new(3)).unwrap();
    world
        .transition_case("post-transfer-appeal", CaseStage::Appeal, INDEPENDENT_COURT)
        .unwrap();
    world.set_tick(Tick::new(5)).unwrap();
    world
        .transition_case(
            "post-transfer-appeal",
            CaseStage::Hearing,
            INDEPENDENT_COURT,
        )
        .unwrap();
    world.set_tick(Tick::new(6)).unwrap();
    world
        .record_case_finding("post-transfer-appeal", INDEPENDENT_COURT, Finding::Innocent)
        .unwrap();
    world
        .restore_case_after_appeal(
            "post-transfer-appeal",
            fde_core::institutions::RestorationConflictPolicy::DenyIfCardinalityExceeded,
        )
        .unwrap();

    let final_wire = serde_json::to_value(&world).unwrap();
    let final_link = &final_wire["cases"]["assignments"][0];
    for key in [
        "case_id",
        "organization",
        "office",
        "person",
        "started",
        "associated_at",
    ] {
        assert_eq!(
            final_link[key], initial_link[key],
            "historical key field {key}"
        );
    }
    assert_eq!(final_link["state"], "restored");
    assert_eq!(final_link["restoration"]["kind"], "appeal_reversal");
    assert_eq!(
        world.institutions().organizations[&final_org].active_holder(OfficeId(33)),
        Some(SUBJECT),
        "appeal reversal restores the linked title at the twice-remapped destination"
    );
    assert_eq!(
        world.institutions().organizations[&final_org].active_holder(OfficeId(32)),
        Some(PersonId(3)),
        "the other transferred office remains unchanged"
    );
    assert_eq!(
        world.institutions().organizations[&final_org].active_holder(OfficeId(30)),
        Some(PersonId(4)),
        "the pre-existing final-organization office remains unchanged"
    );
    assert!(
        world.institutions().organizations[&final_org]
            .offices
            .iter()
            .find(|office| office.id == OfficeId(33))
            .unwrap()
            .acting
            .iter()
            .all(|assignment| assignment.end.is_some())
    );
    world.validate().unwrap();
    let snapshot = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&snapshot).unwrap(), world);
}

#[test]
fn independent_court_initial_innocence_finding_restores_office_after_merge() {
    use fde_core::world::LifecycleRequest;

    const INDEPENDENT_COURT: OrganizationId = OrganizationId(10);
    let (mut world, source, successor, _) = lifecycle_world();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "post-merge-innocence-custody".into(),
            subject: SUBJECT,
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    world.enqueue_case(case("post-merge-innocence")).unwrap();
    world
        .associate_case_offices("post-merge-innocence", source, &[OfficeId(1)])
        .unwrap();
    world
        .transition_case(
            "post-merge-innocence",
            CaseStage::Reported,
            INDEPENDENT_COURT,
        )
        .unwrap();
    world
        .transition_case(
            "post-merge-innocence",
            CaseStage::Investigating,
            INDEPENDENT_COURT,
        )
        .unwrap();
    world
        .add_case_evidence(
            "post-merge-innocence",
            incriminating("post-merge-innocence-proof", "post-merge-innocence"),
        )
        .unwrap();
    world
        .transition_case(
            "post-merge-innocence",
            CaseStage::Accused,
            INDEPENDENT_COURT,
        )
        .unwrap();
    world
        .transition_case(
            "post-merge-innocence",
            CaseStage::Hearing,
            INDEPENDENT_COURT,
        )
        .unwrap();
    let original_link = serde_json::to_value(&world).unwrap()["cases"]["assignments"][0].clone();

    let mut merge = LifecycleRequest::merge(source, successor, PersonId(3), Tick::ZERO);
    authorize_transfer(&mut merge, PersonId(2));
    world.merge_organizations(merge).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "release-before-post-merge-finding".into(),
            subject: SUBJECT,
            observed_at: Tick::new(1),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "released".into(),
        })
        .unwrap();
    assert_ne!(
        world.institutions().organizations[&successor].active_holder(OfficeId(31)),
        Some(SUBJECT),
        "release alone must not restore the case-linked office"
    );

    world
        .record_case_finding("post-merge-innocence", INDEPENDENT_COURT, Finding::Innocent)
        .unwrap();
    let wire = serde_json::to_value(&world).unwrap();
    let link = &wire["cases"]["assignments"][0];
    for key in [
        "case_id",
        "organization",
        "office",
        "person",
        "started",
        "associated_at",
    ] {
        assert_eq!(link[key], original_link[key], "historical key field {key}");
    }
    assert_eq!(link["state"], "restored");
    assert_eq!(link["restoration"]["kind"], "initial_innocence");
    assert_eq!(
        world.institutions().organizations[&successor].active_holder(OfficeId(31)),
        Some(SUBJECT),
        "the post-transfer innocent finding resolves to the successor office"
    );
    assert_eq!(
        world.institutions().organizations[&successor].active_holder(OfficeId(20)),
        Some(PersonId(3)),
        "the unrelated office is unchanged"
    );
    assert!(
        world.institutions().organizations[&successor]
            .offices
            .iter()
            .find(|office| office.id == OfficeId(31))
            .unwrap()
            .acting
            .iter()
            .all(|assignment| assignment.end.is_some()),
        "initial innocence restoration ends temporary cover"
    );
    world.validate().unwrap();
    let snapshot = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&snapshot).unwrap(), world);
}

#[test]
fn identical_legal_costs_cannot_exchange_their_actual_ledger_receipts() {
    let cost = LegalCost {
        resource: ResourceId(1),
        amount: q(10),
    };
    let (mut world, account) = fixture(
        LegalProfile {
            investigation_capacity: 2,
            investigation_cost: cost,
            ..LegalProfile::default()
        },
        2,
        100,
    );
    world
        .bind_legal_account(COURT, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    for case_id in ["first-paid-case", "second-paid-case"] {
        world.enqueue_case(case(case_id)).unwrap();
        world
            .transition_case(case_id, CaseStage::Reported, COURT)
            .unwrap();
        world
            .transition_case(case_id, CaseStage::Investigating, COURT)
            .unwrap();
    }
    assert_eq!(world.case_cost_receipts().len(), 2);
    let mut snapshot = serde_json::to_value(&world).unwrap();
    let first = snapshot["cases"]["cost_receipts"][0]["ledger_id"].clone();
    let second = snapshot["cases"]["cost_receipts"][1]["ledger_id"].clone();
    assert_ne!(first, second);
    snapshot["cases"]["cost_receipts"][0]["ledger_id"] = second;
    snapshot["cases"]["cost_receipts"][1]["ledger_id"] = first;
    assert!(
        serde_json::from_value::<World>(snapshot).is_err(),
        "equal same-tick costs must retain their own exact payment identity"
    );
}

#[test]
fn dissolved_bootstrap_authority_cannot_issue_new_world_orders() {
    let mut organization = Organization::new(
        COURT,
        "Historical court",
        GovernancePolicy::Decentralized { local_limit: 1 },
    )
    .unwrap();
    organization.dissolved = true;
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: COURT,
            competencies: vec![Competency::IssueOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        BTreeMap::from([(SUBJECT, Individual::new(SUBJECT, "Subject"))]),
        Economy::new(Catalogue::new(1)),
        Institutions::new([organization]).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    let before = world.clone();
    assert!(
        world
            .issue_legal_order(COURT, SUBJECT, OrderAction::Custody, "district", None)
            .is_err()
    );
    assert_eq!(world, before);
}

#[test]
fn appeal_by_another_authority_preserves_the_original_judges_provenance() {
    use fde_core::world::LifecycleRequest;

    let (mut world, source, successor, _) = lifecycle_world();
    let appeal_court = OrganizationId(10);
    prepare_detained_case(&mut world, "different-appeal-court");
    world
        .record_case_finding("different-appeal-court", COURT, Finding::Guilty)
        .unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "different-appeal-court-release".into(),
            subject: SUBJECT,
            observed_at: world.tick(),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "released".into(),
        })
        .unwrap();
    let mut request = LifecycleRequest::merge(source, successor, PersonId(3), world.tick());
    authorize_transfer(&mut request, PersonId(2));
    world.merge_organizations(request).unwrap();
    world.set_tick(Tick::new(3)).unwrap();
    world
        .transition_case("different-appeal-court", CaseStage::Appeal, appeal_court)
        .unwrap();
    world.set_tick(Tick::new(5)).unwrap();
    world
        .transition_case("different-appeal-court", CaseStage::Hearing, appeal_court)
        .unwrap();
    world.set_tick(Tick::new(6)).unwrap();
    world
        .record_case_finding("different-appeal-court", appeal_court, Finding::Innocent)
        .unwrap();
    world
        .restore_case_after_appeal(
            "different-appeal-court",
            fde_core::institutions::RestorationConflictPolicy::DenyIfCardinalityExceeded,
        )
        .unwrap();
    let case = &world.justice().cases["different-appeal-court"];
    assert_eq!(
        case.filings
            .iter()
            .find(|filing| filing.stage == CaseStage::Convicted)
            .unwrap()
            .authority,
        COURT
    );
    assert_eq!(case.filings.last().unwrap().authority, appeal_court);
    world.validate().unwrap();
    let restored: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
}

#[test]
fn world_construction_preserves_valid_preexisting_uncosted_case_history() {
    let (base, _) = fixture(LegalProfile::default(), 1, 0);
    let mut justice = base.justice().clone();
    justice.enqueue(case("bootstrap-case")).unwrap();
    justice
        .transition("bootstrap-case", CaseStage::Reported, COURT, Tick::ZERO)
        .unwrap();
    justice.validate().unwrap();
    let world = World::new(
        base.tick(),
        base.people().clone(),
        base.economy().clone(),
        base.institutions().clone(),
        justice.clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    assert_eq!(world.justice().cases, justice.cases);
    assert_eq!(world.justice().effects, justice.effects);
    world.validate().unwrap();
    let restored: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
}

fn ordered_authority_transfer_fixture(transfer_at: Tick) -> World {
    use fde_core::{justice::AuthorityScope, world::LifecycleRequest};

    let (mut world, source, successor, _) = lifecycle_world();
    assert_eq!(
        world
            .issue_legal_order(source, SUBJECT, OrderAction::Custody, "district", None)
            .unwrap(),
        1
    );
    world.set_tick(transfer_at).unwrap();
    let mut request = LifecycleRequest::merge(source, successor, PersonId(3), world.tick());
    authorize_transfer(&mut request, SUBJECT);
    request.authority_successions = vec![AuthorityScope {
        organization: successor,
        competency: Competency::IssueOrder,
        jurisdiction: "district".into(),
    }];
    world.merge_organizations(request).unwrap();
    world
}

#[test]
fn historical_order_cannot_be_backdated_to_a_pre_dissolution_authority_sequence() {
    let mut world = ordered_authority_transfer_fixture(Tick::new(1));
    world.set_tick(Tick::new(2)).unwrap();
    let mut snapshot = serde_json::to_value(&world).unwrap();
    snapshot["justice"]["orders"][0]["issued"] = serde_json::json!(2);
    assert!(
        serde_json::from_value::<World>(snapshot).is_err(),
        "a sequence valid before dissolution cannot authorize an order issued afterward"
    );
}

#[test]
fn same_tick_authority_stamp_cannot_rewrite_an_original_order_issuer() {
    let world = ordered_authority_transfer_fixture(Tick::ZERO);
    let mut snapshot = serde_json::to_value(&world).unwrap();
    snapshot["justice"]["orders"][0]["issuer"] = serde_json::json!(8);
    snapshot["cases"]["order_authority_sequences"]["1"] = serde_json::json!(1);
    assert!(
        serde_json::from_value::<World>(snapshot).is_err(),
        "rewriting a same-tick stamp must not change the original issuing authority"
    );
}

fn same_tick_legal_provenance_fixture() -> World {
    use fde_core::{justice::AuthorityScope, world::LifecycleRequest};

    let (mut world, source, successor, _) = lifecycle_world();
    world
        .issue_legal_order(source, SUBJECT, OrderAction::Custody, "district", None)
        .unwrap();
    let mut request = LifecycleRequest::merge(source, successor, PersonId(3), Tick::ZERO);
    authorize_transfer(&mut request, SUBJECT);
    request.authority_successions = [
        Competency::Investigate,
        Competency::IssueOrder,
        Competency::ExecuteOrder,
    ]
    .into_iter()
    .map(|competency| AuthorityScope {
        organization: successor,
        competency,
        jurisdiction: "district".into(),
    })
    .collect();
    world.merge_organizations(request).unwrap();
    world
}

fn rewrite_authority_marker(
    snapshot: &mut serde_json::Value,
    prefix: &str,
    authority_field: &str,
    matches: impl Fn(&serde_json::Value) -> bool,
) {
    let mut count = 0;
    for event in snapshot["justice"]["history"].as_array_mut().unwrap() {
        let Some(payload) = event.as_str().and_then(|event| event.strip_prefix(prefix)) else {
            continue;
        };
        let mut payload: serde_json::Value = serde_json::from_str(payload).unwrap();
        if matches(&payload) {
            payload[authority_field] = serde_json::json!(COURT.0);
            payload["lifecycle_sequence"] = serde_json::json!(0);
            *event = serde_json::json!(format!(
                "{prefix}{}",
                serde_json::to_string(&payload).unwrap()
            ));
            count += 1;
        }
    }
    assert_eq!(count, 1);
}

#[test]
fn lifecycle_boundary_rejects_coordinated_same_tick_order_reattribution() {
    let mut world = same_tick_legal_provenance_fixture();
    let order_id = world
        .issue_legal_order(
            OrganizationId(8),
            SUBJECT,
            OrderAction::Custody,
            "district",
            None,
        )
        .unwrap();
    assert_eq!(order_id, 2);
    let mut snapshot = serde_json::to_value(&world).unwrap();
    snapshot["justice"]["orders"][1]["issuer"] = serde_json::json!(COURT.0);
    snapshot["cases"]["order_authority_sequences"]["2"] = serde_json::json!(0);
    let audit = snapshot["cases"]["order_authority_audits"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|audit| audit["order_id"] == order_id)
        .unwrap();
    audit["issuer"] = serde_json::json!(COURT.0);
    audit["lifecycle_sequence"] = serde_json::json!(0);
    rewrite_authority_marker(&mut snapshot, "world_order_authority:", "issuer", |audit| {
        audit["order_id"] == order_id
    });
    assert!(serde_json::from_value::<World>(snapshot).is_err());
}

#[test]
fn lifecycle_boundary_rejects_coordinated_same_tick_filing_reattribution() {
    let mut world = same_tick_legal_provenance_fixture();
    world.enqueue_case(case("post-transfer-filing")).unwrap();
    world
        .transition_case(
            "post-transfer-filing",
            CaseStage::Reported,
            OrganizationId(8),
        )
        .unwrap();
    let mut snapshot = serde_json::to_value(&world).unwrap();
    snapshot["justice"]["cases"]["post-transfer-filing"]["filings"][0]["authority"] =
        serde_json::json!(COURT.0);
    let record = &mut snapshot["cases"]["case_authority_uses"][0];
    record["authority"] = serde_json::json!(COURT.0);
    record["lifecycle_sequence"] = serde_json::json!(0);
    rewrite_authority_marker(
        &mut snapshot,
        "world_case_authority_use:",
        "authority",
        |_| true,
    );
    assert!(serde_json::from_value::<World>(snapshot).is_err());
}

#[test]
fn lifecycle_boundary_rejects_coordinated_same_tick_execution_reattribution() {
    let mut world = same_tick_legal_provenance_fixture();
    world
        .execute_legal_order(
            OrderExecutionInput {
                input_id: "post-transfer-execution".into(),
                order_id: 1,
                target: SUBJECT,
                action: OrderAction::Custody,
                observed_at: Tick::ZERO,
                confirmation: WorldConfirmation::Confirmed,
                source: "host".into(),
                proof: "canonical confirmation".into(),
            },
            OrganizationId(8),
        )
        .unwrap();
    let mut snapshot = serde_json::to_value(&world).unwrap();
    snapshot["justice"]["orders"][0]["executor"] = serde_json::json!(COURT.0);
    let record = &mut snapshot["cases"]["order_inputs"]["post-transfer-execution"];
    record["executor"] = serde_json::json!(COURT.0);
    record["authority_sequence"] = serde_json::json!(0);
    let audit = &mut snapshot["cases"]["order_execution_authority_audits"][0];
    audit["executor"] = serde_json::json!(COURT.0);
    audit["lifecycle_sequence"] = serde_json::json!(0);
    rewrite_authority_marker(
        &mut snapshot,
        "world_order_execution_authority:",
        "executor",
        |_| true,
    );
    assert!(serde_json::from_value::<World>(snapshot).is_err());
}
#[test]
fn legal_case_advancement_rejects_staff_occupied_by_an_active_operation() {
    use fde_core::world::{
        Bottleneck, OperationAssessmentRequest, OperationRequest, OperationTemplate,
        OperationalConfig,
    };

    let (mut world, _) = fixture(LegalProfile::default(), 1, 0);
    world
        .configure_operations(OperationalConfig {
            templates: vec![OperationTemplate {
                id: 1,
                name: "Court escort".into(),
                competency: Competency::ExecuteOrder,
                jurisdiction: "district".into(),
                per_operation: vec![],
                personnel: 2,
                vehicles: 0,
                facilities: 0,
                duration: 3,
                required_capabilities: vec![],
            }],
            asset_roles: vec![],
            schedule_slots: vec![],
        })
        .unwrap();
    world.enqueue_case(case("busy-staff")).unwrap();
    world
        .transition_case("busy-staff", CaseStage::Reported, COURT)
        .unwrap();
    let personnel_limit = |world: &World| {
        world
            .assess_operation(&OperationAssessmentRequest {
                template: 1,
                organization: COURT,
                accounts: vec![],
            })
            .unwrap()
            .limits
            .iter()
            .find(|(bottleneck, _)| *bottleneck == Bottleneck::Personnel)
            .map(|(_, limit)| *limit)
    };
    assert_eq!(personnel_limit(&world), Some(1), "both members start idle");
    let mut idle_control = world.clone();
    idle_control
        .transition_case("busy-staff", CaseStage::Investigating, COURT)
        .expect("idle staff may advance the case");
    world
        .execute_operation(OperationRequest {
            input_id: 1,
            template: 1,
            organization: COURT,
            count: 1,
            accounts: vec![],
            personnel: vec![PersonId(1), PersonId(2)],
            assets: vec![],
            tick: Tick::ZERO,
        })
        .unwrap();
    assert_eq!(world.operation_receipts()[0].ends_at, Tick::new(3));
    assert_eq!(
        personnel_limit(&world),
        Some(0),
        "every court member is occupied"
    );
    let before = world.clone();
    assert!(
        world
            .transition_case("busy-staff", CaseStage::Investigating, COURT)
            .is_err(),
        "legal staff executing an operation must not count as free"
    );
    assert_eq!(world, before, "rejection must be atomic");
    assert_eq!(
        world.justice().cases["busy-staff"].stage,
        CaseStage::Reported
    );
    world.set_tick(Tick::new(3)).unwrap();
    world
        .transition_case("busy-staff", CaseStage::Investigating, COURT)
        .expect("staff is free again once the operation ends");
    assert_eq!(
        world.justice().cases["busy-staff"].stage,
        CaseStage::Investigating
    );
    world.validate().unwrap();
}
#[test]
fn operation_admission_rejects_court_members_held_by_an_investigating_case() {
    use fde_core::world::{
        Bottleneck, OperationAssessmentRequest, OperationRequest, OperationTemplate,
        OperationalConfig,
    };

    let (mut world, _) = fixture(LegalProfile::default(), 1, 0);
    world
        .configure_operations(OperationalConfig {
            templates: vec![OperationTemplate {
                id: 1,
                name: "Court escort".into(),
                competency: Competency::ExecuteOrder,
                jurisdiction: "district".into(),
                per_operation: vec![],
                personnel: 2,
                vehicles: 0,
                facilities: 0,
                duration: 3,
                required_capabilities: vec![],
            }],
            asset_roles: vec![],
            schedule_slots: vec![],
        })
        .unwrap();
    let personnel_limit = |world: &World| {
        world
            .assess_operation(&OperationAssessmentRequest {
                template: 1,
                organization: COURT,
                accounts: vec![],
            })
            .unwrap()
            .limits
            .iter()
            .find(|(bottleneck, _)| *bottleneck == Bottleneck::Personnel)
            .map(|(_, limit)| *limit)
    };
    let escort_all = || OperationRequest {
        input_id: 1,
        template: 1,
        organization: COURT,
        count: 1,
        accounts: vec![],
        personnel: vec![PersonId(1), PersonId(2)],
        assets: vec![],
        tick: Tick::ZERO,
    };

    world.enqueue_case(case("held-staff")).unwrap();
    world
        .transition_case("held-staff", CaseStage::Reported, COURT)
        .unwrap();
    assert_eq!(personnel_limit(&world), Some(1), "no case holds staff yet");
    world
        .transition_case("held-staff", CaseStage::Investigating, COURT)
        .unwrap();
    assert_eq!(
        personnel_limit(&world),
        Some(0),
        "assessment must subtract the occupied legal slot"
    );
    let before = world.clone();
    assert!(
        world.execute_operation(escort_all()).is_err(),
        "an operation must not take every member while a case holds a legal slot"
    );
    assert_eq!(world, before, "rejection must be atomic");
    assert!(world.operation_receipts().is_empty());

    world
        .transition_case("held-staff", CaseStage::Archived, COURT)
        .unwrap();
    assert_eq!(
        personnel_limit(&world),
        Some(1),
        "archived case frees the slot"
    );
    world.execute_operation(escort_all()).unwrap();
    assert_eq!(world.operation_receipts()[0].ends_at, Tick::new(3));
    world.validate().unwrap();
}
fn legal_escort_config(personnel: u32) -> fde_core::world::OperationalConfig {
    fde_core::world::OperationalConfig {
        templates: vec![fde_core::world::OperationTemplate {
            id: 1,
            name: "Court escort".into(),
            competency: Competency::ExecuteOrder,
            jurisdiction: "district".into(),
            per_operation: vec![],
            personnel,
            vehicles: 0,
            facilities: 0,
            duration: 3,
            required_capabilities: vec![],
        }],
        asset_roles: vec![],
        schedule_slots: vec![],
    }
}

fn legal_personnel_limit(world: &World) -> Option<u32> {
    world
        .assess_operation(&fde_core::world::OperationAssessmentRequest {
            template: 1,
            organization: COURT,
            accounts: vec![],
        })
        .unwrap()
        .limits
        .iter()
        .find(|(bottleneck, _)| *bottleneck == fde_core::world::Bottleneck::Personnel)
        .map(|(_, limit)| *limit)
}

fn legal_escort(input_id: u64, personnel: Vec<PersonId>) -> fde_core::world::OperationRequest {
    fde_core::world::OperationRequest {
        input_id,
        template: 1,
        organization: COURT,
        count: 1,
        accounts: vec![],
        personnel,
        assets: vec![],
        tick: Tick::ZERO,
    }
}

fn open_legal_case(world: &mut World, id: &str, stage: CaseStage) {
    world.enqueue_case(case(id)).unwrap();
    world
        .transition_case(id, CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case(id, CaseStage::Investigating, COURT)
        .unwrap();
    if stage == CaseStage::Hearing {
        world
            .add_case_evidence(id, incriminating(&format!("proof-{id}"), id))
            .unwrap();
        world
            .transition_case(id, CaseStage::Accused, COURT)
            .unwrap();
        world
            .transition_case(id, CaseStage::Hearing, COURT)
            .unwrap();
    }
}

#[test]
fn spare_court_member_can_operate_while_a_case_holds_one_anonymous_slot() {
    let (mut world, _) = fixture(profile(LegalCost::default()), 1, 0);
    world.configure_operations(legal_escort_config(1)).unwrap();
    assert_eq!(legal_personnel_limit(&world), Some(2));
    open_legal_case(&mut world, "held", CaseStage::Investigating);
    assert_eq!(legal_personnel_limit(&world), Some(1));
    world
        .execute_operation(legal_escort(1, vec![PersonId(2)]))
        .expect("the spare member may operate");
    assert_eq!(legal_personnel_limit(&world), Some(0));
    assert_eq!(
        world.justice().cases["held"].stage,
        CaseStage::Investigating
    );
    world.validate().unwrap();
}

#[test]
fn cases_in_two_stages_consume_both_members_though_each_stage_cap_is_one() {
    let (mut world, _) = fixture(profile(LegalCost::default()), 1, 0);
    world.configure_operations(legal_escort_config(1)).unwrap();
    open_legal_case(&mut world, "hearing-case", CaseStage::Hearing);
    open_legal_case(&mut world, "investigating-case", CaseStage::Investigating);
    assert_eq!(
        world.justice().cases["hearing-case"].stage,
        CaseStage::Hearing
    );
    assert_eq!(
        world.justice().cases["investigating-case"].stage,
        CaseStage::Investigating
    );
    assert_eq!(
        legal_personnel_limit(&world),
        Some(0),
        "two stages hold two people despite a per-stage cap of one"
    );
    let before = world.clone();
    assert!(
        world
            .execute_operation(legal_escort(1, vec![PersonId(1)]))
            .is_err()
    );
    assert_eq!(world, before, "rejection must be atomic");
    world
        .transition_case("investigating-case", CaseStage::Archived, COURT)
        .unwrap();
    assert_eq!(legal_personnel_limit(&world), Some(1));
    world
        .execute_operation(legal_escort(1, vec![PersonId(2)]))
        .unwrap();
    world.validate().unwrap();
}

#[test]
fn staff_shortage_after_detention_keeps_cases_valid_and_blocks_only_new_operations() {
    let (mut world, _) = fixture(profile(LegalCost::default()), 1, 0);
    world.configure_operations(legal_escort_config(1)).unwrap();
    open_legal_case(&mut world, "hearing-case", CaseStage::Hearing);
    open_legal_case(&mut world, "investigating-case", CaseStage::Investigating);
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "detain-court-member".into(),
            subject: PersonId(2),
            observed_at: Tick::ZERO,
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "detain-court-member-proof".into(),
        })
        .unwrap();
    world
        .validate()
        .expect("a shortage must not invalidate state");
    assert_eq!(
        world.justice().cases["hearing-case"].stage,
        CaseStage::Hearing
    );
    assert_eq!(
        world.justice().cases["investigating-case"].stage,
        CaseStage::Investigating
    );
    assert_eq!(legal_personnel_limit(&world), Some(0));
    let before = world.clone();
    assert!(
        world
            .execute_operation(legal_escort(1, vec![PersonId(1)]))
            .is_err()
    );
    assert_eq!(world, before, "rejection must be atomic");
    world
        .transition_case("investigating-case", CaseStage::Archived, COURT)
        .expect("ending a case needs no staff");
    assert_eq!(legal_personnel_limit(&world), Some(0));
    world.validate().unwrap();
}

fn court_member_status(
    world: &mut World,
    id: &str,
    person: PersonId,
    change: LifeChange,
    at: Tick,
) {
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: id.into(),
            subject: person,
            observed_at: at,
            change,
            source: "host".into(),
            proof: format!("proof:{id}"),
        })
        .unwrap();
}

#[test]
fn detained_member_makes_other_held_cases_block_a_new_stage_until_released() {
    let (mut world, _) = fixture(profile(LegalCost::default()), 1, 0);
    open_legal_case(&mut world, "held", CaseStage::Hearing);
    world.enqueue_case(case("next")).unwrap();
    world
        .transition_case("next", CaseStage::Reported, COURT)
        .unwrap();
    court_member_status(
        &mut world,
        "detain-p2",
        PersonId(2),
        LifeChange::Detained,
        Tick::ZERO,
    );
    let before = world.clone();
    assert!(
        world
            .transition_case("next", CaseStage::Investigating, COURT)
            .is_err(),
        "the one raw idle member is shared with the held hearing case"
    );
    assert_eq!(world, before, "rejection must be atomic");
    world.set_tick(Tick::new(1)).unwrap();
    court_member_status(
        &mut world,
        "release-p2",
        PersonId(2),
        LifeChange::Released,
        Tick::new(1),
    );
    world
        .transition_case("next", CaseStage::Investigating, COURT)
        .expect("releasing the member restores the second idle slot");
    assert_eq!(world.justice().cases["held"].stage, CaseStage::Hearing);
    world.validate().unwrap();
}

#[test]
fn hearing_finding_excludes_its_own_case_when_one_member_is_detained() {
    let mut legal = profile(LegalCost::default());
    legal.hearing_duration = 2;
    let (mut world, _) = fixture(legal, 1, 0);
    world.configure_operations(legal_escort_config(1)).unwrap();
    open_legal_case(&mut world, "solo", CaseStage::Hearing);
    court_member_status(
        &mut world,
        "detain-p2",
        PersonId(2),
        LifeChange::Detained,
        Tick::ZERO,
    );
    assert_eq!(
        legal_personnel_limit(&world),
        Some(0),
        "hearing reserves the only idle member"
    );
    world.set_tick(Tick::new(1)).unwrap();
    let early = world.clone();
    assert!(
        world
            .record_case_finding("solo", COURT, Finding::Innocent)
            .is_err()
    );
    assert_eq!(world, early, "an early finding is rejected atomically");
    world.set_tick(Tick::new(2)).unwrap();
    let history = world.justice().history.clone();
    world
        .record_case_finding("solo", COURT, Finding::Innocent)
        .expect("the finding's own reservation is not counted against it");
    assert_eq!(world.justice().cases["solo"].stage, CaseStage::Acquitted);
    assert_eq!(
        legal_personnel_limit(&world),
        Some(1),
        "staffing is released"
    );
    assert!(world.justice().history.starts_with(&history));
    assert!(world.justice().history.len() > history.len());
    world.validate().unwrap();
}

#[test]
fn another_courts_case_does_not_reduce_this_courts_operations() {
    let second = OrganizationId(8);
    let (world, _) = fixture(profile(LegalCost::default()), 1, 0);
    let mut world = add_second_court(world);
    world.configure_operations(legal_escort_config(2)).unwrap();
    // Two members support one two-person operation, not two operations.
    assert_eq!(legal_personnel_limit(&world), Some(1));
    world.enqueue_case(case("other-court")).unwrap();
    world
        .transition_case("other-court", CaseStage::Reported, second)
        .unwrap();
    world
        .transition_case("other-court", CaseStage::Investigating, second)
        .unwrap();
    assert_eq!(
        world.justice().cases["other-court"].stage,
        CaseStage::Investigating
    );
    assert_eq!(legal_personnel_limit(&world), Some(1));
    world
        .execute_operation(legal_escort(1, vec![PersonId(1), PersonId(2)]))
        .unwrap();
    world.validate().unwrap();
}

/// A case nobody can decide any more is closed as lapsed: a stage of its
/// own, without a verdict, that needs no free legal staff. It is final, it
/// is refused once a verdict exists, and the history is kept.
#[test]
fn a_case_under_way_can_be_closed_as_lapsed_without_a_verdict_or_free_staff() {
    let (mut world, _) = fixture(profile(LegalCost::default()), 2, 0);
    world.enqueue_case(case("trial")).unwrap();
    world
        .add_case_evidence("trial", incriminating("ev", "trial"))
        .unwrap();
    for stage in [
        CaseStage::Reported,
        CaseStage::Investigating,
        CaseStage::Accused,
        CaseStage::Hearing,
    ] {
        world.transition_case("trial", stage, COURT).unwrap();
    }
    // Nobody of the court is alive to decide.
    for id in 1..=2 {
        world
            .apply_status(fde_core::world::StatusObservation {
                input_id: format!("dead-{id}"),
                subject: PersonId(id),
                observed_at: Tick::ZERO,
                change: LifeChange::Dead,
                source: "host".into(),
                proof: format!("dead-proof-{id}"),
            })
            .unwrap();
    }
    assert!(
        world
            .record_case_finding("trial", COURT, Finding::Guilty)
            .is_err()
    );
    world
        .transition_case("trial", CaseStage::Lapsed, COURT)
        .unwrap();
    let lapsed = &world.justice().cases["trial"];
    assert_eq!(lapsed.stage, CaseStage::Lapsed);
    assert_eq!(lapsed.outcome, None);
    assert_eq!(
        lapsed.filings.iter().map(|f| f.stage).collect::<Vec<_>>(),
        vec![
            CaseStage::Reported,
            CaseStage::Investigating,
            CaseStage::Accused,
            CaseStage::Hearing,
            CaseStage::Lapsed,
        ]
    );
    assert!(!world.queued_cases().contains(&"trial".to_owned()));
    // Final: nothing follows it.
    for next in [
        CaseStage::Hearing,
        CaseStage::Finalized,
        CaseStage::Archived,
    ] {
        let before = world.clone();
        assert!(world.transition_case("trial", next, COURT).is_err());
        assert_eq!(world, before);
    }
    assert!(
        world
            .record_case_finding("trial", COURT, Finding::Innocent)
            .is_err()
    );
    let value = serde_json::to_value(&world).unwrap();
    assert_eq!(value["justice"]["cases"]["trial"]["stage"], "lapsed");
    assert_eq!(
        serde_json::from_value::<World>(value.clone()).unwrap(),
        world
    );
    // A lapsed case with a verdict is not a valid state.
    let mut forged = value;
    forged["justice"]["cases"]["trial"]["outcome"] = serde_json::json!("guilty");
    assert!(serde_json::from_value::<World>(forged).is_err());

    // A case waiting in the queue lapses too and leaves the queue.
    let (mut world, _) = fixture(profile(LegalCost::default()), 2, 0);
    world.enqueue_case(case("queued")).unwrap();
    world
        .transition_case("queued", CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case("queued", CaseStage::Lapsed, COURT)
        .unwrap();
    assert!(!world.queued_cases().contains(&"queued".to_owned()));
    serde_json::from_value::<World>(serde_json::to_value(&world).unwrap()).unwrap();

    // Once there is a verdict the case is not lapsed: it is finalized.
    let (mut world, _) = fixture(profile(LegalCost::default()), 2, 0);
    world.enqueue_case(case("decided")).unwrap();
    world
        .add_case_evidence("decided", incriminating("ev", "decided"))
        .unwrap();
    for stage in [
        CaseStage::Reported,
        CaseStage::Investigating,
        CaseStage::Accused,
        CaseStage::Hearing,
    ] {
        world.transition_case("decided", stage, COURT).unwrap();
    }
    world.set_tick(Tick::new(1)).unwrap();
    world
        .record_case_finding("decided", COURT, Finding::Guilty)
        .unwrap();
    let before = world.clone();
    assert!(
        world
            .transition_case("decided", CaseStage::Lapsed, COURT)
            .is_err()
    );
    assert_eq!(world, before);
}

/// A case that lapses holds nobody's office any longer: the holder suspended
/// over it returns once free and the temporary holder ends service. The
/// record says the case lapsed; no innocence was found.
#[test]
fn a_lapsed_case_returns_the_suspended_holder_and_ends_temporary_service() {
    let status = |world: &mut World, input_id: &str, at: u64, change: LifeChange| {
        world
            .apply_status(fde_core::world::StatusObservation {
                input_id: input_id.into(),
                subject: SUBJECT,
                observed_at: Tick::new(at),
                change,
                source: "host".into(),
                proof: format!("proof:{input_id}"),
            })
            .unwrap();
    };
    let to_hearing = |world: &mut World, id: &str| {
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
            .add_case_evidence(id, incriminating("proof", id))
            .unwrap();
        world
            .transition_case(id, CaseStage::Accused, COURT)
            .unwrap();
        world
            .transition_case(id, CaseStage::Hearing, COURT)
            .unwrap();
    };
    let holder = |world: &World| {
        world.institutions().organizations[&COURT].offices[0]
            .titular
            .iter()
            .find(|a| a.person == SUBJECT && a.end.is_none())
            .cloned()
            .expect("still the titular holder")
    };
    let temporary_serving = |world: &World| {
        world.institutions().organizations[&COURT].offices[0]
            .acting
            .iter()
            .any(|a| a.temporary && a.end.is_none())
    };

    // Still held when the case lapses: the return waits for the release.
    let (mut held, _) = fixture(profile(LegalCost::default()), 1, 0);
    status(&mut held, "detained", 0, LifeChange::Detained);
    to_hearing(&mut held, "lapse");
    held.set_tick(Tick::new(1)).unwrap();
    held.transition_case("lapse", CaseStage::Lapsed, COURT)
        .unwrap();
    held.validate().unwrap();
    assert!(holder(&held).suspended);
    assert!(temporary_serving(&held));
    let waiting = held.clone();
    held.set_tick(Tick::new(2)).unwrap();
    status(&mut held, "release", 2, LifeChange::Released);
    assert!(!holder(&held).suspended);
    assert!(!temporary_serving(&held));
    held.validate().unwrap();
    let case = &held.justice().cases["lapse"];
    assert_eq!((case.stage, case.outcome), (CaseStage::Lapsed, None));
    let restored: Vec<&String> = held
        .justice()
        .history
        .iter()
        .filter(|event| event.starts_with("world_case_office_restored:"))
        .collect();
    assert_eq!(restored.len(), 1, "{restored:?}");
    assert!(restored[0].contains("\"kind\":\"lapse\""), "{restored:?}");
    for world in [&waiting, &held] {
        let value = serde_json::to_value(world).unwrap();
        assert_eq!(&serde_json::from_value::<World>(value).unwrap(), world);
    }
    // The return cannot be taken out of the record.
    let mut forged = serde_json::to_value(&held).unwrap();
    forged["cases"]["assignments"] = serde_json::json!([]);
    assert!(serde_json::from_value::<World>(forged).is_err());
    // A pending return needs its lapsed case.
    let mut forged = serde_json::to_value(&waiting).unwrap();
    forged["justice"]["cases"]["lapse"]["stage"] = serde_json::json!("hearing");
    assert!(serde_json::from_value::<World>(forged).is_err());

    // Free again before the case lapses: the office stays suspended while
    // the case is open, and the lapse returns it at once.
    let (mut free, _) = fixture(profile(LegalCost::default()), 1, 0);
    status(&mut free, "detained", 0, LifeChange::Detained);
    to_hearing(&mut free, "lapse");
    free.set_tick(Tick::new(1)).unwrap();
    status(&mut free, "release", 1, LifeChange::Released);
    assert!(holder(&free).suspended, "the case still holds the office");
    free.set_tick(Tick::new(2)).unwrap();
    free.transition_case("lapse", CaseStage::Lapsed, COURT)
        .unwrap();
    assert!(!holder(&free).suspended);
    assert!(!temporary_serving(&free));
    free.validate().unwrap();
    let value = serde_json::to_value(&free).unwrap();
    assert_eq!(serde_json::from_value::<World>(value).unwrap(), free);
}
