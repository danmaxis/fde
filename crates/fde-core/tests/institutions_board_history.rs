use fde_core::institutions::{
    Eligibility, FormationConditions, GovernancePolicy, Institutions, LifecycleMode, Organization,
};
use fde_types::{OrganizationId, PersonId, Tick};

fn board() -> Organization {
    let mut org = Organization::new(
        OrganizationId(1),
        "Board",
        GovernancePolicy::Board {
            quorum_weight: 1,
            majority_weight: 1,
        },
    )
    .unwrap();
    org.set_lifecycle_mode(LifecycleMode::Dynamic);
    for person in [PersonId(1), PersonId(2)] {
        org.add_member(person, Tick::ZERO).unwrap();
    }
    org.set_board_weight(PersonId(1), 3).unwrap();
    org.set_board_weight(PersonId(2), 5).unwrap();
    org
}

fn historical_board() -> Organization {
    let mut org = board();
    org.dissolved = true;
    for row in &mut org.members {
        row.left = Some(Tick::new(1));
    }
    org
}

#[test]
fn genuine_merge_retains_board_history_without_granting_current_membership() {
    let source = board();
    let mut successor = Organization::new(
        OrganizationId(2),
        "Successor",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    successor.set_lifecycle_mode(LifecycleMode::Dynamic);
    successor.add_member(PersonId(3), Tick::ZERO).unwrap();
    let conditions = FormationConditions {
        leader: Eligibility {
            person: PersonId(3),
            alive: true,
            in_custody: false,
            skills: vec![],
            support: 50,
            member_of: vec![OrganizationId(2)],
        },
        support: 50,
        minimum_support: 0,
        operating_capacity: 1,
        minimum_capacity: 1,
        resource_support: 1,
        minimum_resource_support: 1,
    };
    let mut institutions = Institutions::new([source, successor]).unwrap();
    institutions
        .merge(
            OrganizationId(1),
            OrganizationId(2),
            &conditions,
            Tick::new(1),
        )
        .unwrap();
    institutions.validate().unwrap();
    let source = &institutions.organizations[&OrganizationId(1)];
    assert!(source.dissolved);
    assert!(source.members.iter().all(|m| m.left == Some(Tick::new(1))));
    assert_eq!(
        source.board_weights,
        vec![(PersonId(1), 3), (PersonId(2), 5)]
    );
    assert!(
        institutions.organizations[&OrganizationId(2)]
            .members
            .iter()
            .any(|m| m.person == PersonId(1) && m.left.is_none())
    );
    let mut denied = source.clone();
    assert!(
        denied
            .authorize(
                fde_core::institutions::AuthorizationRequest {
                    actor: PersonId(1),
                    local_scope: true,
                    amount: 0,
                    tick: Tick::new(1),
                    votes: vec![(PersonId(1), true, 3)]
                },
                &[]
            )
            .is_err()
    );
}

#[test]
fn active_board_still_requires_current_membership() {
    let mut org = board();
    org.members[0].left = Some(Tick::new(1));
    assert!(org.validate().is_err());
}

#[test]
fn dissolved_board_requires_a_real_former_tenure_not_an_unrelated_holder() {
    let org = historical_board();
    org.validate().unwrap();
    let mut forged = org;
    forged.board_weights = vec![(PersonId(3), 3)];
    assert!(forged.validate().is_err());
}

#[test]
fn dissolved_board_keeps_positive_unique_checked_weight_invariants() {
    let valid = historical_board();
    valid.validate().unwrap();
    for weights in [
        vec![(PersonId(1), 0)],
        vec![(PersonId(1), 3), (PersonId(1), 3)],
        vec![(PersonId(1), u64::MAX), (PersonId(2), 1)],
    ] {
        let mut forged = valid.clone();
        forged.board_weights = weights;
        assert!(forged.validate().is_err());
    }
}
