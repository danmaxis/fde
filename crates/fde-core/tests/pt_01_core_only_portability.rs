//! PT-01: a laboratory scenario runs on `fde-core` alone.
//!
//! This test deliberately imports no environment, region, renderer, host or UI
//! crate. `fde-types` supplies the shared IDs/quantities/tick that `fde-core`
//! already depends on; every behavioural type comes from `fde_core`.
use fde_core::institutions::{
    Assignment, AssignmentEndReason, Eligibility, GovernancePolicy, Office, Organization,
};
use fde_core::people::{ActivityKind, Individual, Need, NeedConfig, PeopleError};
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

fn laboratory_organization() -> Organization {
    let mut organization = Organization::new(
        OrganizationId(1),
        "laboratory",
        GovernancePolicy::Hierarchical {
            office: OfficeId(1),
        },
    )
    .unwrap();
    for id in 1..=3 {
        organization.add_member(PersonId(id), Tick::ZERO).unwrap();
        organization.set_board_weight(PersonId(id), 1).unwrap();
    }
    organization
        .define_office(Office::new(OfficeId(1), "chief", 1, vec![]))
        .unwrap();
    organization
        .assign(OfficeId(1), &eligible(1), Tick::ZERO, false)
        .unwrap();
    organization
}

#[test]
fn laboratory_domain_succession_and_needs_need_no_environment_or_renderer() {
    let mut organization = laboratory_organization();
    let predecessor = organization.offices[0].titular[0].clone();

    let successor = organization
        .succession_with_reason(
            OfficeId(1),
            PersonId(1),
            AssignmentEndReason::Departure,
            Tick::new(5),
            &[eligible(2)],
        )
        .unwrap();

    assert_eq!(successor, Some(PersonId(2)));
    assert_eq!(
        organization.active_holder(OfficeId(1)),
        Some(PersonId(2)),
        "the office keeps a titular holder after succession"
    );
    assert_eq!(
        organization.offices[0].history,
        vec![Assignment {
            end: Some(Tick::new(5)),
            end_reason: Some(AssignmentEndReason::Departure),
            ..predecessor
        }],
        "the ended tenure is preserved with its exact reason"
    );
    organization.validate().unwrap();

    let mut person = Individual::new(PersonId(1), "captain");
    assert_eq!(person.needs[&Need::Satiety].get(), 100);
    let config = NeedConfig::default();
    person
        .advance_needs(ActivityKind::Working, Tick::new(1), &config)
        .unwrap();
    for need in Need::ALL {
        assert_eq!(
            person.needs[&need].get(),
            99,
            "the default decay is applied exactly once to {need:?}"
        );
    }
    assert_eq!(
        person.advance_needs(ActivityKind::Working, Tick::new(1), &config),
        Err(PeopleError::StaleObservation),
        "needs never move backwards in time"
    );
    person
        .advance_needs(ActivityKind::Working, Tick::new(2), &config)
        .unwrap();
    assert_eq!(person.needs[&Need::Satiety].get(), 98);
    person.validate().unwrap();
}
