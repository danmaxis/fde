//! Explicit-reason succession primitive: departure must end titular service as
//! `Departure`, never as a fabricated death, while reusing the established
//! candidate selection, tenure, history and vacancy semantics.
use fde_core::institutions::*;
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

fn organization() -> Organization {
    let mut organization = Organization::new(
        OrganizationId(1),
        "guild",
        GovernancePolicy::Hierarchical {
            office: OfficeId(1),
        },
    )
    .unwrap();
    for id in 1..=3 {
        organization.add_member(PersonId(id), Tick::ZERO).unwrap();
        organization.set_board_weight(PersonId(id), 1).unwrap();
    }
    organization.assets = vec!["depot".into()];
    organization
        .relations
        .push(fde_core::institutions::Relation {
            target: OrganizationId(2),
            trust: 40,
            hostility: 10,
            dependence: 60,
            legal_cooperation: 30,
        });
    organization
}

fn single_office() -> Organization {
    let mut organization = organization();
    organization
        .define_office(Office::new(OfficeId(1), "chief", 1, vec![]))
        .unwrap();
    organization
        .assign(OfficeId(1), &eligible(1), Tick::ZERO, false)
        .unwrap();
    organization
}

#[test]
fn departure_succession_ends_exact_row_and_retains_history() {
    let mut organization = single_office();
    let vacated = organization.offices[0].titular[0].clone();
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
    let ended = &organization.offices[0].titular[0];
    assert_eq!(ended.person, vacated.person);
    assert_eq!(ended.start, vacated.start);
    assert_eq!(ended.temporary, vacated.temporary);
    assert_eq!(ended.suspended, vacated.suspended);
    assert_eq!(ended.end, Some(Tick::new(5)));
    assert_eq!(ended.end_reason, Some(AssignmentEndReason::Departure));
    assert_eq!(organization.offices[0].history, vec![ended.clone()]);
    assert_eq!(organization.history.last().unwrap(), "successor:2");
    assert_eq!(organization.active_holder(OfficeId(1)), Some(PersonId(2)));
    organization.validate().unwrap();
}

#[test]
fn departure_and_death_select_the_same_eligible_successor() {
    let mut by_death = single_office();
    let mut by_departure = single_office();
    let death = by_death
        .succession(
            OfficeId(1),
            PersonId(1),
            Tick::new(4),
            &[eligible(3), eligible(2)],
        )
        .unwrap();
    let departure = by_departure
        .succession_with_reason(
            OfficeId(1),
            PersonId(1),
            AssignmentEndReason::Departure,
            Tick::new(4),
            &[eligible(3), eligible(2)],
        )
        .unwrap();
    assert_eq!(death, Some(PersonId(2)));
    assert_eq!(departure, death);
    assert_eq!(
        by_death.offices[0].titular[1],
        by_departure.offices[0].titular[1]
    );
    assert_eq!(
        by_death.offices[0].titular[1].start,
        by_departure.offices[0].titular[1].start
    );
    assert_eq!(
        by_death.offices[0].history[0].end_reason,
        Some(AssignmentEndReason::Death)
    );
    assert_eq!(
        by_departure.offices[0].history[0].end_reason,
        Some(AssignmentEndReason::Departure)
    );
}

#[test]
fn departure_without_eligible_successor_opens_explicit_vacancy() {
    let mut organization = single_office();
    assert_eq!(
        organization
            .succession_with_reason(
                OfficeId(1),
                PersonId(1),
                AssignmentEndReason::Departure,
                Tick::new(3),
                &[],
            )
            .unwrap(),
        None
    );
    assert!(!organization.dissolved);
    assert_eq!(organization.active_holder(OfficeId(1)), None);
    assert_eq!(organization.offices[0].titular.len(), 1);
    assert_eq!(organization.offices[0].titular[0].end, Some(Tick::new(3)));
    assert_eq!(
        organization.offices[0].titular[0].end_reason,
        Some(AssignmentEndReason::Departure)
    );
    assert_eq!(
        organization.history.last().unwrap(),
        "vacancy:no_eligible_successor"
    );
    organization.validate().unwrap();
}

#[test]
fn existing_succession_keeps_recording_death() {
    let mut organization = single_office();
    assert_eq!(
        organization
            .succession(OfficeId(1), PersonId(1), Tick::new(2), &[eligible(2)])
            .unwrap(),
        Some(PersonId(2))
    );
    assert_eq!(
        organization.offices[0].titular[0].end_reason,
        Some(AssignmentEndReason::Death)
    );
    assert_eq!(
        organization.offices[0].history[0].end_reason,
        Some(AssignmentEndReason::Death)
    );
    assert_eq!(organization.offices[0].titular[1].end_reason, None);
    organization.validate().unwrap();
}

#[test]
fn departure_succession_leaves_unrelated_office_and_membership_untouched() {
    let mut organization = single_office();
    organization
        .define_office(Office::new(OfficeId(2), "quartermaster", 1, vec![]))
        .unwrap();
    organization
        .assign(OfficeId(2), &eligible(3), Tick::ZERO, false)
        .unwrap();
    let unrelated_office = organization.offices[1].clone();
    let members = organization.members.clone();
    let board_weights = organization.board_weights.clone();
    let relations = organization.relations.clone();
    let assets = organization.assets.clone();
    let resources = organization.resources.clone();
    let capacities = organization.capacities.clone();
    let contracts = organization.contracts.clone();
    organization
        .succession_with_reason(
            OfficeId(1),
            PersonId(1),
            AssignmentEndReason::Departure,
            Tick::new(6),
            &[eligible(2)],
        )
        .unwrap();
    assert_eq!(organization.offices[1], unrelated_office);
    assert_eq!(organization.members, members);
    assert_eq!(organization.board_weights, board_weights);
    assert_eq!(organization.relations, relations);
    assert_eq!(organization.assets, assets);
    assert_eq!(organization.resources, resources);
    assert_eq!(organization.capacities, capacities);
    assert_eq!(organization.contracts, contracts);
    assert!(!organization.dissolved);
    organization.validate().unwrap();
}

#[test]
fn unsupported_reason_unknown_office_nonholder_and_backdate_fail_atomically() {
    let mut organization = single_office();
    let established = organization.clone();
    for reason in [
        AssignmentEndReason::GuiltyFinding,
        AssignmentEndReason::RestoredByAppeal,
        AssignmentEndReason::TemporaryServiceEnded,
        AssignmentEndReason::DisplacedForAppealRestoration,
    ] {
        assert!(
            organization
                .succession_with_reason(
                    OfficeId(1),
                    PersonId(1),
                    reason,
                    Tick::new(7),
                    &[eligible(2)]
                )
                .is_err(),
            "{reason:?} has its own legal restoration path"
        );
        assert_eq!(organization, established);
    }
    assert!(
        organization
            .succession_with_reason(
                OfficeId(9),
                PersonId(1),
                AssignmentEndReason::Departure,
                Tick::new(7),
                &[eligible(2)]
            )
            .is_err()
    );
    assert_eq!(organization, established);
    assert!(
        organization
            .succession_with_reason(
                OfficeId(1),
                PersonId(2),
                AssignmentEndReason::Departure,
                Tick::new(7),
                &[eligible(3)]
            )
            .is_err()
    );
    assert_eq!(organization, established);
    let mut later = organization.clone();
    later
        .define_office(Office::new(OfficeId(2), "steward", 1, vec![]))
        .unwrap();
    later
        .assign(OfficeId(2), &eligible(3), Tick::new(4), false)
        .unwrap();
    let before_backdate = later.clone();
    assert!(
        later
            .succession_with_reason(
                OfficeId(2),
                PersonId(3),
                AssignmentEndReason::Departure,
                Tick::new(2),
                &[eligible(2)]
            )
            .is_err()
    );
    assert_eq!(later, before_backdate);
    assert!(later.validate().is_ok());
}

#[test]
fn departure_succession_snapshot_roundtrips_json() {
    let mut organization = single_office();
    organization
        .succession_with_reason(
            OfficeId(1),
            PersonId(1),
            AssignmentEndReason::Departure,
            Tick::new(8),
            &[eligible(2)],
        )
        .unwrap();
    let json = serde_json::to_string(&organization).unwrap();
    let restored: Organization = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, organization);
    assert_eq!(
        restored.offices[0].history[0].end_reason,
        Some(AssignmentEndReason::Departure)
    );
    restored.validate().unwrap();
}
