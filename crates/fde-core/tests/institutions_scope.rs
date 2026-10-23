use fde_core::institutions::{Eligibility, Finding, GovernancePolicy, Office, Organization};
use fde_types::{OfficeId, OrganizationId, PersonId, Tick};

fn eligible(id: u64) -> Eligibility {
    Eligibility {
        person: PersonId(id),
        alive: true,
        in_custody: false,
        skills: vec![],
        support: 50,
        member_of: vec![OrganizationId(1)],
    }
}

fn suspended() -> Organization {
    let mut organization = Organization::new(
        OrganizationId(1),
        "Guild",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    for person in [PersonId(1), PersonId(2)] {
        organization.add_member(person, Tick::ZERO).unwrap();
    }
    for id in [OfficeId(1), OfficeId(2)] {
        organization
            .define_office(Office::new(id, format!("office{}", id.0), 1, vec![]))
            .unwrap();
        organization
            .assign(id, &eligible(1), Tick::ZERO, false)
            .unwrap();
    }
    let mut detained = eligible(1);
    detained.in_custody = true;
    organization
        .suspend(PersonId(1), Tick::new(1), &[detained, eligible(2)])
        .unwrap();
    organization
}

#[test]
fn scoped_innocence_restores_only_selected_titular_and_temporary_service() {
    let mut organization = suspended();
    let untouched = organization.offices[1].clone();
    organization
        .resolve_suspension_for_offices(
            PersonId(1),
            Finding::Innocent,
            Tick::new(2),
            &[eligible(1), eligible(2)],
            &[OfficeId(1)],
        )
        .unwrap();
    assert!(!organization.offices[0].titular[0].suspended);
    assert!(organization.offices[0].acting[0].end.is_some());
    assert_eq!(organization.offices[1], untouched);
    organization.validate().unwrap();
}

#[test]
fn scoped_guilt_removes_only_selected_assignment_and_preserves_other_history() {
    let mut organization = suspended();
    let untouched = organization.offices[1].clone();
    organization
        .resolve_suspension_for_offices(
            PersonId(1),
            Finding::Guilty,
            Tick::new(2),
            &[eligible(1), eligible(2)],
            &[OfficeId(1)],
        )
        .unwrap();
    assert_eq!(organization.offices[0].titular[0].end, Some(Tick::new(2)));
    assert_eq!(organization.offices[1], untouched);
    organization.validate().unwrap();
}

#[test]
fn empty_duplicate_unknown_or_backdated_scope_fails_atomically() {
    let mut organization = suspended();
    let before = organization.clone();
    for offices in [
        vec![],
        vec![OfficeId(1), OfficeId(1)],
        vec![OfficeId(1), OfficeId(999)],
    ] {
        assert!(
            organization
                .resolve_suspension_for_offices(
                    PersonId(1),
                    Finding::Innocent,
                    Tick::new(2),
                    &[eligible(1), eligible(2)],
                    &offices
                )
                .is_err()
        );
        assert_eq!(organization, before);
    }
    assert!(
        organization
            .resolve_suspension_for_offices(
                PersonId(1),
                Finding::Innocent,
                Tick::ZERO,
                &[eligible(1), eligible(2)],
                &[OfficeId(1)]
            )
            .is_err()
    );
    assert_eq!(organization, before);
    assert!(
        organization
            .resolve_suspension_for_offices(
                PersonId(2),
                Finding::Innocent,
                Tick::new(2),
                &[eligible(1), eligible(2)],
                &[OfficeId(1)]
            )
            .is_err()
    );
    assert_eq!(organization, before);
}
