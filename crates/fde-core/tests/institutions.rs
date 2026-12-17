use fde_core::institutions::*;
use fde_types::{OfficeId, OrganizationId, PersonId, Tick};

fn org(policy: GovernancePolicy) -> Organization {
    let mut organization = Organization::new(OrganizationId(1), "guild", policy).unwrap();
    for id in 1..=3 {
        organization.add_member(PersonId(id), Tick::ZERO).unwrap();
        organization.set_board_weight(PersonId(id), 1).unwrap();
    }
    organization
}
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
fn appeal_restoration_receipt(
    case_id: &str,
    subject: PersonId,
) -> fde_core::justice::AppealRestorationReceipt {
    use fde_core::justice::*;
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: OrganizationId(9),
            competencies: vec![
                Competency::Investigate,
                Competency::Prosecute,
                Competency::Judge,
                Competency::Appeal,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    justice
        .enqueue(LegalCase::new(
            case_id,
            subject,
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    justice
        .transition(
            case_id,
            CaseStage::Reported,
            OrganizationId(9),
            Tick::new(1),
        )
        .unwrap();
    justice
        .transition(
            case_id,
            CaseStage::Investigating,
            OrganizationId(9),
            Tick::new(2),
        )
        .unwrap();
    justice
        .add_evidence(
            case_id,
            Evidence {
                id: "proof".into(),
                allegation: case_id.into(),
                polarity: EvidencePolarity::Inculpatory,
                origin: "record".into(),
                source: None,
                reliability: 80,
                accessible: true,
                admissible: true,
                tick: Tick::new(2),
            },
        )
        .unwrap();
    justice
        .transition(case_id, CaseStage::Accused, OrganizationId(9), Tick::new(3))
        .unwrap();
    justice
        .transition(case_id, CaseStage::Hearing, OrganizationId(9), Tick::new(4))
        .unwrap();
    justice
        .record_finding(case_id, OrganizationId(9), Finding::Guilty, Tick::new(5))
        .unwrap();
    justice
        .transition(case_id, CaseStage::Appeal, OrganizationId(9), Tick::new(7))
        .unwrap();
    justice
        .transition(case_id, CaseStage::Hearing, OrganizationId(9), Tick::new(9))
        .unwrap();
    justice
        .record_finding(case_id, OrganizationId(9), Finding::Innocent, Tick::new(10))
        .unwrap();
    justice.appeal_restoration_receipt(case_id).unwrap()
}

#[test]
fn all_governance_policies_authorize_or_deny_with_explicit_inputs() {
    let members = vec![eligible(1), eligible(2), eligible(3)];
    let policies = vec![
        GovernancePolicy::Hierarchical {
            office: OfficeId(1),
        },
        GovernancePolicy::Council {
            quorum: 2,
            majority: 2,
        },
        GovernancePolicy::Democracy {
            quorum: 2,
            majority: 2,
            period: 10,
        },
        GovernancePolicy::Board {
            quorum_weight: 2,
            majority_weight: 2,
        },
        GovernancePolicy::Charismatic {
            leader: PersonId(1),
            minimum_support: 40,
        },
        GovernancePolicy::Decentralized { local_limit: 5 },
    ];
    for policy in policies {
        let mut o = org(policy.clone());
        if matches!(policy, GovernancePolicy::Hierarchical { .. }) {
            o.define_office(Office::new(OfficeId(1), "chief", 1, vec![]))
                .unwrap();
            o.assign(OfficeId(1), &eligible(1), Tick::ZERO, false)
                .unwrap();
        }
        let decision = o
            .authorize(
                AuthorizationRequest {
                    actor: PersonId(1),
                    local_scope: true,
                    amount: 3,
                    tick: if matches!(policy, GovernancePolicy::Democracy { .. }) {
                        Tick::new(10)
                    } else {
                        Tick::new(1)
                    },
                    votes: vec![(PersonId(1), true, 1), (PersonId(2), true, 1)],
                },
                &members,
            )
            .unwrap();
        assert!(decision.allowed, "{policy:?}");
    }
    let mut o = org(GovernancePolicy::Council {
        quorum: 3,
        majority: 2,
    });
    assert!(
        !o.authorize(
            AuthorizationRequest {
                actor: PersonId(1),
                local_scope: false,
                amount: 1,
                tick: Tick::new(1),
                votes: vec![]
            },
            &members
        )
        .unwrap()
        .allowed
    );
}

#[test]
fn custody_uses_active_coholder_then_temporary_and_finding_restores_or_removes() {
    let mut o = org(GovernancePolicy::Hierarchical {
        office: OfficeId(1),
    });
    o.define_office(Office::new(OfficeId(1), "chief", 2, vec![]))
        .unwrap();
    o.assign(OfficeId(1), &eligible(1), Tick::ZERO, false)
        .unwrap();
    o.assign(OfficeId(1), &eligible(2), Tick::ZERO, false)
        .unwrap();
    o.suspend(
        PersonId(1),
        Tick::new(2),
        &[eligible(1), eligible(2), eligible(3)],
    )
    .unwrap();
    assert_eq!(o.active_holder(OfficeId(1)), Some(PersonId(2)));
    let decision = o
        .authorize(
            AuthorizationRequest {
                actor: PersonId(2),
                local_scope: false,
                amount: 1,
                tick: Tick::new(2),
                votes: vec![],
            },
            &[eligible(1), eligible(2)],
        )
        .unwrap();
    assert!(
        decision.allowed,
        "temporary acting holder carries authority"
    );
    o.resolve_suspension(
        PersonId(1),
        Finding::Innocent,
        Tick::new(3),
        &[eligible(1), eligible(2)],
    )
    .unwrap();
    assert!(o.validate().is_ok());
}

#[test]
fn custody_without_coholder_appoints_temporary_and_guilt_removes_titular() {
    let mut o = org(GovernancePolicy::Hierarchical {
        office: OfficeId(1),
    });
    o.define_office(Office::new(OfficeId(1), "chief", 1, vec![]))
        .unwrap();
    o.assign(OfficeId(1), &eligible(1), Tick::ZERO, false)
        .unwrap();
    o.suspend(PersonId(1), Tick::new(2), &[eligible(1), eligible(2)])
        .unwrap();
    assert_eq!(o.active_holder(OfficeId(1)), Some(PersonId(2)));
    o.resolve_suspension(
        PersonId(1),
        Finding::Guilty,
        Tick::new(3),
        &[eligible(1), eligible(2)],
    )
    .unwrap();
    assert_eq!(o.active_holder(OfficeId(1)), Some(PersonId(2)));
    assert!(o.offices[0].titular[0].end.is_some());
    let before = o.clone();
    assert!(
        o.resolve_suspension(
            PersonId(1),
            Finding::Innocent,
            Tick::new(4),
            &[Eligibility {
                alive: false,
                ..eligible(1)
            }]
        )
        .is_err()
    );
    assert_eq!(o, before);
}

#[test]
fn transformation_requires_complete_remaps_and_preserves_history() {
    let mut o = org(GovernancePolicy::Decentralized { local_limit: 10 });
    let mut target = Organization::new(
        OrganizationId(2),
        "successor",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    target.add_member(PersonId(4), Tick::ZERO).unwrap();
    target.set_lifecycle_mode(LifecycleMode::Dynamic);
    let conditions = FormationConditions {
        leader: Eligibility {
            person: PersonId(4),
            member_of: vec![OrganizationId(2)],
            support: 60,
            alive: true,
            in_custody: false,
            skills: vec![],
        },
        support: 60,
        minimum_support: 50,
        operating_capacity: 2,
        minimum_capacity: 1,
        resource_support: 2,
        minimum_resource_support: 1,
    };
    let fixed_store = Institutions::new([o.clone(), target.clone()]).unwrap();
    let mut denied = fixed_store.clone();
    assert!(
        denied
            .dissolve(
                OrganizationId(1),
                OrganizationId(2),
                &conditions,
                Tick::new(1)
            )
            .is_err()
    );
    assert_eq!(denied, fixed_store);
    o.set_lifecycle_mode(LifecycleMode::Dynamic);
    let mut store = Institutions::new([o, target]).unwrap();
    store
        .dissolve(
            OrganizationId(1),
            OrganizationId(2),
            &conditions,
            Tick::new(1),
        )
        .unwrap();
    assert!(store.organizations[&OrganizationId(1)].dissolved);
    assert!(store.validate().is_ok());
}

#[test]
fn death_vacates_office_without_deleting_organization_and_json_is_validated() {
    let mut o = org(GovernancePolicy::Hierarchical {
        office: OfficeId(1),
    });
    o.define_office(Office::new(OfficeId(1), "chief", 1, vec![]))
        .unwrap();
    o.assign(OfficeId(1), &eligible(1), Tick::ZERO, false)
        .unwrap();
    assert_eq!(
        o.succession(OfficeId(1), PersonId(1), Tick::new(1), &[])
            .unwrap(),
        None
    );
    assert!(!o.dissolved);
    assert_eq!(o.active_holder(OfficeId(1)), None);
    let json = serde_json::to_string(&o).unwrap();
    assert_eq!(serde_json::from_str::<Organization>(&json).unwrap(), o);
}

#[test]
fn repeated_votes_do_not_inflate_quorum_and_invalid_policy_is_rejected() {
    let mut o = org(GovernancePolicy::Council {
        quorum: 2,
        majority: 2,
    });
    let result = o
        .authorize(
            AuthorizationRequest {
                actor: PersonId(1),
                local_scope: false,
                amount: 0,
                tick: Tick::new(1),
                votes: vec![(PersonId(1), true, 1), (PersonId(1), true, 1)],
            },
            &[eligible(1)],
        )
        .unwrap();
    assert!(!result.allowed);
    assert!(
        Organization::new(
            OrganizationId(2),
            "invalid",
            GovernancePolicy::Council {
                quorum: 0,
                majority: 0
            }
        )
        .is_err()
    );
}

#[test]
fn voting_requires_strict_majority_of_valid_cast_votes_and_weights() {
    let mut council = org(GovernancePolicy::Council {
        quorum: 2,
        majority: 1,
    });
    let vote = |votes| AuthorizationRequest {
        actor: PersonId(1),
        local_scope: false,
        amount: 0,
        tick: Tick::new(1),
        votes,
    };
    let ties = council
        .authorize(
            vote(vec![(PersonId(1), true, 1), (PersonId(2), false, 1)]),
            &[eligible(1), eligible(2)],
        )
        .unwrap();
    assert!(
        !ties.allowed,
        "tie must fail even when configured minimum yes is met"
    );
    assert!(
        !council
            .authorize(vote(vec![(PersonId(1), true, 1)]), &[eligible(1)])
            .unwrap()
            .allowed,
        "council turnout quorum applies"
    );
    assert!(
        !council
            .authorize(
                vote(vec![(PersonId(1), true, 99), (PersonId(2), true, 1)]),
                &[eligible(1), eligible(2)]
            )
            .unwrap()
            .allowed,
        "council ballots cannot carry forged weights"
    );
    let minority = council
        .authorize(
            vote(vec![
                (PersonId(1), true, 1),
                (PersonId(2), false, 1),
                (PersonId(3), false, 1),
            ]),
            &[eligible(1), eligible(2), eligible(3)],
        )
        .unwrap();
    assert!(!minority.allowed, "minority yes must fail");
    assert!(
        council
            .authorize(
                vote(vec![
                    (PersonId(1), true, 1),
                    (PersonId(2), true, 1),
                    (PersonId(3), false, 1)
                ]),
                &[eligible(1), eligible(2), eligible(3)]
            )
            .unwrap()
            .allowed
    );

    let mut democracy = org(GovernancePolicy::Democracy {
        quorum: 2,
        majority: 1,
        period: 1,
    });
    assert!(
        !democracy
            .authorize(
                vote(vec![(PersonId(1), true, 1), (PersonId(2), false, 1)]),
                &[eligible(1), eligible(2)]
            )
            .unwrap()
            .allowed
    );
    assert!(
        !democracy
            .authorize(vote(vec![(PersonId(1), true, 1)]), &[eligible(1)])
            .unwrap()
            .allowed,
        "democracy turnout quorum applies"
    );
    assert!(
        !democracy
            .authorize(
                vote(vec![(PersonId(1), true, 1), (PersonId(1), true, 1)]),
                &[eligible(1)]
            )
            .unwrap()
            .allowed,
        "duplicate democracy ballots are rejected"
    );
    assert!(
        democracy
            .authorize(
                vote(vec![
                    (PersonId(1), true, 1),
                    (PersonId(2), true, 1),
                    (PersonId(3), false, 1)
                ]),
                &[eligible(1), eligible(2), eligible(3)]
            )
            .unwrap()
            .allowed
    );

    let mut board = org(GovernancePolicy::Board {
        quorum_weight: 3,
        majority_weight: 1,
    });
    for id in 1..=3 {
        board.set_board_weight(PersonId(id), 1).unwrap()
    }
    assert!(
        !board
            .authorize(
                vote(vec![(PersonId(1), true, 1), (PersonId(2), false, 1)]),
                &[eligible(1), eligible(2)]
            )
            .unwrap()
            .allowed,
        "one of two cast weights is a tie"
    );
    assert!(
        !board
            .authorize(
                vote(vec![(PersonId(1), true, 1), (PersonId(1), true, 1)]),
                &[eligible(1)]
            )
            .unwrap()
            .allowed,
        "duplicate weighted ballots are rejected"
    );
    assert!(
        !board
            .authorize(
                vote(vec![
                    (PersonId(1), true, 1),
                    (PersonId(2), false, 1),
                    (PersonId(3), false, 1)
                ]),
                &[eligible(1), eligible(2), eligible(3)]
            )
            .unwrap()
            .allowed,
        "yes weight is a minority"
    );
    assert!(
        board
            .authorize(
                vote(vec![
                    (PersonId(1), true, 1),
                    (PersonId(2), true, 1),
                    (PersonId(3), false, 1)
                ]),
                &[eligible(1), eligible(2), eligible(3)]
            )
            .unwrap()
            .allowed
    );
    assert!(
        !board
            .authorize(vote(vec![(PersonId(1), true, 1)]), &[eligible(1)])
            .unwrap()
            .allowed,
        "turnout quorum remains required"
    );
}

#[test]
fn institutions_json_ingress_validates_global_references_and_office_ids() {
    let mut a = org(GovernancePolicy::Decentralized { local_limit: 4 });
    a.relations = vec![Relation {
        target: OrganizationId(2),
        trust: 10,
        hostility: 0,
        dependence: 0,
        legal_cooperation: 0,
    }];
    let mut b = Organization::new(
        OrganizationId(2),
        "other",
        GovernancePolicy::Decentralized { local_limit: 4 },
    )
    .unwrap();
    a.define_office(Office::new(OfficeId(7), "one", 1, vec![]))
        .unwrap();
    b.define_office(Office::new(OfficeId(8), "unique", 1, vec![]))
        .unwrap();
    let store = Institutions::new([a, b]).unwrap();
    let mut json: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&store).unwrap()).unwrap();
    let mut ghost_share = json.clone();
    ghost_share["organizations"]["1"]["board_weights"][0][0] = serde_json::json!(99);
    assert_eq!(ghost_share["organizations"]["1"]["board_weights"][0][0], 99);
    assert!(
        serde_json::from_value::<Institutions>(ghost_share).is_err(),
        "board shares must reference active members"
    );
    json["organizations"]["2"]["offices"][0]["id"] = serde_json::json!(7);
    assert!(
        serde_json::from_value::<Institutions>(json.clone()).is_err(),
        "global office id collision rejected"
    );
    let mut mismatched = json.clone();
    mismatched["organizations"]["2"]["id"] = serde_json::json!(9);
    assert!(
        serde_json::from_value::<Institutions>(mismatched).is_err(),
        "map key/id mismatch rejected"
    );
    json["organizations"]["1"]["relations"][0]["target"] = serde_json::json!(99);
    assert!(
        serde_json::from_value::<Institutions>(json).is_err(),
        "missing relation target rejected"
    );
}

#[test]
fn organization_deserialization_rejects_assignment_time_and_end_reason_corruption() {
    let mut org = org(GovernancePolicy::Hierarchical {
        office: OfficeId(1),
    });
    org.define_office(Office::new(OfficeId(1), "chief", 1, vec![]))
        .unwrap();
    org.assign(OfficeId(1), &eligible(1), Tick::new(2), false)
        .unwrap();
    let mut json: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&org).unwrap()).unwrap();
    json["offices"][0]["titular"][0]["end"] = serde_json::json!(1);
    assert_eq!(json["offices"][0]["titular"][0]["end"], 1);
    json["offices"][0]["titular"][0]["end_reason"] = serde_json::json!("departure");
    assert!(
        serde_json::from_value::<Organization>(json).is_err(),
        "ending before assignment is invalid"
    );
}

#[test]
fn hierarchical_split_clones_governing_office_with_unique_explicit_remap_atomically() {
    let mut source = org(GovernancePolicy::Hierarchical {
        office: OfficeId(7),
    });
    source.set_lifecycle_mode(LifecycleMode::Dynamic);
    source.resources = vec![(
        fde_types::ResourceId(4),
        fde_types::Quantity::from_scaled(20).unwrap(),
    )];
    source
        .define_office(Office::new(OfficeId(7), "chief", 1, vec![]))
        .unwrap();
    source
        .assign(OfficeId(7), &eligible(1), Tick::ZERO, false)
        .unwrap();
    let mut store = Institutions::new([source]).unwrap();
    let before = store.clone();
    let request = |office| SplitRequest {
        source: OrganizationId(1),
        target: OrganizationId(2),
        name: "branch".into(),
        target_governance: GovernancePolicy::Hierarchical { office },
        target_office_id: Some(office),
        selection: Selection {
            people: vec![PersonId(2), PersonId(3)],
            assets: vec![],
            contracts: vec![],
            offices: vec![],
            resources: vec![(
                fde_types::ResourceId(4),
                fde_types::Quantity::from_scaled(5).unwrap(),
            )],
        },
        leader: eligible(2),
        support: 60,
        minimum_support: 50,
        capacity: 3,
        minimum_capacity: 2,
        tick: Tick::new(2),
    };
    assert!(
        store.split(request(OfficeId(7))).is_err(),
        "colliding target office ID is rejected"
    );
    assert_eq!(store, before);
    let result = store.split(request(OfficeId(99))).unwrap();
    assert!(
        store.organizations[&OrganizationId(1)]
            .offices
            .iter()
            .any(|o| o.id == OfficeId(7))
    );
    assert!(
        store.organizations[&OrganizationId(2)]
            .offices
            .iter()
            .any(|o| o.id == OfficeId(99))
    );
    assert_eq!(result.office_remaps, vec![(OfficeId(7), OfficeId(99))]);
    assert_eq!(result.plan.office_remaps, result.office_remaps);
    assert!(store.validate().is_ok());
}

#[test]
fn board_uses_registered_shares_and_democracy_only_accepts_periodic_votes() {
    let mut board = org(GovernancePolicy::Board {
        quorum_weight: 2,
        majority_weight: 2,
    });
    board.set_board_weight(PersonId(1), 2).unwrap();
    board.set_board_weight(PersonId(2), 1).unwrap();
    let forged = board
        .authorize(
            AuthorizationRequest {
                actor: PersonId(1),
                local_scope: false,
                amount: 0,
                tick: Tick::new(1),
                votes: vec![(PersonId(1), true, 100)],
            },
            &[eligible(1)],
        )
        .unwrap();
    assert!(!forged.allowed);
    let mut democracy = org(GovernancePolicy::Democracy {
        quorum: 1,
        majority: 1,
        period: 10,
    });
    let req = |tick| AuthorizationRequest {
        actor: PersonId(1),
        local_scope: false,
        amount: 0,
        tick: Tick::new(tick),
        votes: vec![(PersonId(1), true, 1)],
    };
    assert!(!democracy.authorize(req(1), &[eligible(1)]).unwrap().allowed);
    assert!(
        democracy
            .authorize(req(10), &[eligible(1)])
            .unwrap()
            .allowed
    );
}

#[test]
fn suspended_titular_still_consumes_singular_cardinality() {
    let mut o = org(GovernancePolicy::Hierarchical {
        office: OfficeId(1),
    });
    o.define_office(Office::new(OfficeId(1), "sole", 1, vec![]))
        .unwrap();
    o.assign(OfficeId(1), &eligible(1), Tick::ZERO, false)
        .unwrap();
    o.suspend(PersonId(1), Tick::new(1), &[eligible(1), eligible(2)])
        .unwrap();
    assert!(
        o.assign(OfficeId(1), &eligible(2), Tick::new(2), false)
            .is_err()
    );
}

#[test]
fn assignment_checks_liveness_membership_skills_and_authorization_scope() {
    let mut o = org(GovernancePolicy::Hierarchical {
        office: OfficeId(1),
    });
    o.define_office(Office::new(
        OfficeId(1),
        "finance",
        1,
        vec!["ledger".into()],
    ))
    .unwrap();
    let before = o.clone();
    assert!(
        o.assign(OfficeId(1), &eligible(1), Tick::ZERO, false)
            .is_err()
    );
    assert!(
        o.assign(
            OfficeId(1),
            &Eligibility {
                person: PersonId(99),
                alive: true,
                in_custody: false,
                skills: vec!["ledger".into()],
                support: 90,
                member_of: vec![OrganizationId(1)]
            },
            Tick::ZERO,
            false
        )
        .is_err()
    );
    assert_eq!(o, before);
    assert!(
        o.assign(
            OfficeId(1),
            &Eligibility {
                skills: vec!["ledger".into()],
                ..eligible(1)
            },
            Tick::ZERO,
            false
        )
        .is_ok()
    );
    let deny = o
        .authorize(
            AuthorizationRequest {
                actor: PersonId(2),
                local_scope: false,
                amount: 0,
                tick: Tick::new(1),
                votes: vec![],
            },
            &[eligible(2)],
        )
        .unwrap();
    assert!(!deny.allowed);
}

#[test]
fn innocence_ends_only_temporary_service_for_affected_offices() {
    let mut o = org(GovernancePolicy::Hierarchical {
        office: OfficeId(1),
    });
    o.define_office(Office::new(OfficeId(1), "one", 1, vec![]))
        .unwrap();
    o.define_office(Office::new(OfficeId(2), "two", 1, vec![]))
        .unwrap();
    o.assign(OfficeId(1), &eligible(1), Tick::ZERO, false)
        .unwrap();
    o.assign(OfficeId(2), &eligible(2), Tick::ZERO, false)
        .unwrap();
    o.suspend(
        PersonId(1),
        Tick::new(1),
        &[eligible(1), eligible(2), eligible(3)],
    )
    .unwrap();
    o.suspend(
        PersonId(2),
        Tick::new(1),
        &[eligible(1), eligible(2), eligible(3)],
    )
    .unwrap();
    o.resolve_suspension(
        PersonId(1),
        Finding::Innocent,
        Tick::new(2),
        &[eligible(1), eligible(2), eligible(3)],
    )
    .unwrap();
    assert!(o.offices[0].acting[0].end.is_some());
    assert!(o.offices[1].acting[0].end.is_none());
}

#[test]
fn appeal_restores_guilty_ended_assignment_with_explicit_cardinality_conflict_policy() {
    let mut o = org(GovernancePolicy::Hierarchical {
        office: OfficeId(1),
    });
    o.define_office(Office::new(OfficeId(1), "chief", 1, vec![]))
        .unwrap();
    o.assign(OfficeId(1), &eligible(1), Tick::ZERO, false)
        .unwrap();
    o.suspend(
        PersonId(1),
        Tick::new(1),
        &[eligible(1), eligible(2), eligible(3)],
    )
    .unwrap();
    o.resolve_suspension(
        PersonId(1),
        Finding::Guilty,
        Tick::new(2),
        &[eligible(1), eligible(2), eligible(3)],
    )
    .unwrap();
    o.assign(OfficeId(1), &eligible(3), Tick::new(3), false)
        .unwrap();
    let receipt = appeal_restoration_receipt("appeal-17", PersonId(1));
    let request = |policy| AppealRestorationRequest {
        person: PersonId(1),
        offices: vec![OfficeId(1)],
        receipt: receipt.clone(),
        tick: Tick::new(11),
        eligibility: eligible(1),
        conflict_policy: policy,
    };
    let before = o.clone();
    assert!(
        o.restore_after_appeal(&request(
            RestorationConflictPolicy::DenyIfCardinalityExceeded
        ))
        .is_err()
    );
    assert_eq!(o, before);
    o.restore_after_appeal(&request(RestorationConflictPolicy::DisplaceNewestTitular))
        .unwrap();
    assert_eq!(o.active_holder(OfficeId(1)), Some(PersonId(1)));
    assert!(
        o.offices[0]
            .acting
            .iter()
            .any(|a| a.temporary && a.end == Some(Tick::new(11)))
    );
    assert!(o.offices[0].titular.iter().any(|a| a.person == PersonId(3)
        && a.end_reason == Some(AssignmentEndReason::DisplacedForAppealRestoration)));
    let dead = AppealRestorationRequest {
        eligibility: Eligibility {
            alive: false,
            ..eligible(1)
        },
        ..request(RestorationConflictPolicy::DenyIfCardinalityExceeded)
    };
    assert!(o.restore_after_appeal(&dead).is_err());
    assert!(o.validate().is_ok());
}

#[test]
fn repeated_or_unknown_death_cannot_duplicate_or_remove_succession() {
    let mut o = org(GovernancePolicy::Hierarchical {
        office: OfficeId(1),
    });
    o.define_office(Office::new(OfficeId(1), "chief", 1, vec![]))
        .unwrap();
    o.assign(OfficeId(1), &eligible(1), Tick::ZERO, false)
        .unwrap();
    assert_eq!(
        o.succession(OfficeId(1), PersonId(1), Tick::new(1), &[eligible(2)])
            .unwrap(),
        Some(PersonId(2))
    );
    let before = o.clone();
    assert!(
        o.succession(OfficeId(1), PersonId(1), Tick::new(2), &[eligible(2)])
            .is_err()
    );
    assert_eq!(o, before);
}

#[test]
fn invalid_transform_membership_is_not_accepted_as_a_remap() {
    let mut o = org(GovernancePolicy::Decentralized { local_limit: 10 });
    o.set_lifecycle_mode(LifecycleMode::Dynamic);
    o.resources = vec![(
        fde_types::ResourceId(1),
        fde_types::Quantity::from_scaled(10).unwrap(),
    )];
    let mut store = Institutions::new([o]).unwrap();
    let before = store.clone();
    let selection = Selection {
        people: vec![PersonId(99)],
        assets: vec![],
        contracts: vec![],
        offices: vec![],
        resources: vec![(
            fde_types::ResourceId(1),
            fde_types::Quantity::from_scaled(1).unwrap(),
        )],
    };
    assert!(
        store
            .split(SplitRequest {
                source: OrganizationId(1),
                target: OrganizationId(2),
                name: "invalid".into(),
                target_governance: GovernancePolicy::Decentralized { local_limit: 5 },
                target_office_id: None,
                selection,
                leader: eligible(1),
                support: 60,
                minimum_support: 50,
                capacity: 2,
                minimum_capacity: 1,
                tick: Tick::new(1)
            })
            .is_err()
    );
    assert_eq!(store, before);
}

#[test]
fn store_split_moves_only_owned_references_and_keeps_source_identity() {
    let mut source = org(GovernancePolicy::Decentralized { local_limit: 10 });
    source.set_lifecycle_mode(LifecycleMode::Dynamic);
    source.assets = vec!["mill".into()];
    source.contracts = vec!["grain".into()];
    source.resources = vec![(
        fde_types::ResourceId(1),
        fde_types::Quantity::from_scaled(100).unwrap(),
    )];
    source
        .define_office(Office::new(OfficeId(7), "steward", 1, vec![]))
        .unwrap();
    source
        .assign(OfficeId(7), &eligible(1), Tick::ZERO, false)
        .unwrap();
    source.relations = vec![Relation {
        target: OrganizationId(3),
        trust: 60,
        hostility: 20,
        dependence: 40,
        legal_cooperation: 50,
    }];
    let mut peer = Organization::new(
        OrganizationId(3),
        "peer",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    peer.relations = vec![Relation {
        target: OrganizationId(1),
        trust: 55,
        hostility: 15,
        dependence: 35,
        legal_cooperation: 45,
    }];
    let mut store = Institutions::new([source, peer]).unwrap();
    let moved = Selection {
        people: vec![PersonId(1), PersonId(2)],
        assets: vec!["mill".into()],
        contracts: vec!["grain".into()],
        offices: vec![OfficeId(7)],
        resources: vec![(
            fde_types::ResourceId(1),
            fde_types::Quantity::from_scaled(10).unwrap(),
        )],
    };
    let result = store
        .split(SplitRequest {
            source: OrganizationId(1),
            target: OrganizationId(2),
            name: "dissent".into(),
            target_governance: GovernancePolicy::Decentralized { local_limit: 5 },
            target_office_id: None,
            selection: moved.clone(),
            leader: Eligibility {
                support: 60,
                ..eligible(1)
            },
            support: 60,
            minimum_support: 50,
            capacity: 3,
            minimum_capacity: 2,
            tick: Tick::new(4),
        })
        .unwrap();
    assert_eq!(result.moved, moved);
    assert_eq!(result.plan.resources[0].1.scaled(), 10);
    assert!(!store.organizations[&OrganizationId(1)].dissolved);
    assert_eq!(
        store.organizations[&OrganizationId(1)].assets,
        Vec::<String>::new()
    );
    assert_eq!(store.organizations[&OrganizationId(2)].assets, vec!["mill"]);
    assert!(
        store.organizations[&OrganizationId(2)]
            .offices
            .iter()
            .any(|o| o.id == OfficeId(7) && o.titular[0].person == PersonId(1))
    );
    assert!(
        store.organizations[&OrganizationId(3)]
            .relations
            .iter()
            .any(|r| r.target == OrganizationId(2))
    );
    assert!(
        result
            .remapped_relations
            .contains(&(OrganizationId(3), OrganizationId(2)))
    );
    assert!(store.validate().is_ok());
}

#[test]
fn internal_only_group_never_creates_an_organization_or_native_projection() {
    let mut source = org(GovernancePolicy::Decentralized { local_limit: 10 });
    source.set_lifecycle_mode(LifecycleMode::InternalOnly);
    let mut store = Institutions::new([source]).unwrap();
    store
        .create_internal_group(InternalGroupRequest {
            parent: OrganizationId(1),
            id: 10,
            name: "local caucus".into(),
            members: vec![PersonId(2), PersonId(1)],
            minimum_support: 20,
            support: 40,
            tick: Tick::new(2),
        })
        .unwrap();
    assert_eq!(store.organizations.len(), 1);
    assert_eq!(
        store.internal_groups[&10].members,
        vec![PersonId(1), PersonId(2)]
    );
    assert!(!store.organizations[&OrganizationId(1)].native_confirmed);
    store
        .leave_member(OrganizationId(1), PersonId(1), Tick::new(3))
        .unwrap();
    assert_eq!(store.internal_groups[&10].members, vec![PersonId(2)]);
    assert!(
        store.organizations[&OrganizationId(1)]
            .members
            .iter()
            .any(|m| m.person == PersonId(1) && m.left == Some(Tick::new(3)))
    );
}

#[test]
fn formation_validates_mode_founder_support_capacity_and_commits_atomically() {
    let parent = org(GovernancePolicy::Decentralized { local_limit: 10 });
    let mut store = Institutions::new([parent]).unwrap();
    let mut candidate = Organization::new(
        OrganizationId(9),
        "new guild",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    candidate.set_lifecycle_mode(LifecycleMode::Dynamic);
    candidate.add_member(PersonId(1), Tick::new(2)).unwrap();
    let conditions = FormationConditions {
        leader: Eligibility {
            member_of: vec![OrganizationId(9)],
            ..eligible(1)
        },
        support: 70,
        minimum_support: 60,
        operating_capacity: 4,
        minimum_capacity: 3,
        resource_support: 2,
        minimum_resource_support: 1,
    };
    let before = store.clone();
    let mut fixed_candidate = candidate.clone();
    fixed_candidate.id = OrganizationId(8);
    fixed_candidate.set_lifecycle_mode(LifecycleMode::Fixed);
    let mut native_candidate = candidate.clone();
    native_candidate.id = OrganizationId(7);
    native_candidate.native_confirmed = true;
    let fixed_conditions = FormationConditions {
        leader: Eligibility {
            member_of: vec![OrganizationId(8)],
            ..conditions.leader.clone()
        },
        ..conditions.clone()
    };
    let native_conditions = FormationConditions {
        leader: Eligibility {
            member_of: vec![OrganizationId(7)],
            ..conditions.leader.clone()
        },
        ..conditions.clone()
    };
    assert!(
        store
            .form(fixed_candidate, &fixed_conditions, Tick::new(2))
            .is_err()
    );
    assert!(
        store
            .form(native_candidate, &native_conditions, Tick::new(2))
            .is_err()
    );
    assert!(
        store
            .form(
                candidate.clone(),
                &FormationConditions {
                    support: 10,
                    ..conditions.clone()
                },
                Tick::new(2)
            )
            .is_err()
    );
    assert_eq!(store, before);
    store.form(candidate, &conditions, Tick::new(2)).unwrap();
    assert!(store.organizations.contains_key(&OrganizationId(9)));
    assert!(store.validate().is_ok());
}

#[test]
fn dynamic_formation_remaps_resources_assets_contracts_and_members_from_source() {
    let mut source = org(GovernancePolicy::Decentralized { local_limit: 10 });
    source.set_lifecycle_mode(LifecycleMode::Dynamic);
    source.assets = vec!["cart".into()];
    source.contracts = vec!["route-contract".into()];
    source.resources = vec![(
        fde_types::ResourceId(5),
        fde_types::Quantity::from_scaled(100).unwrap(),
    )];
    let mut shell = Organization::new(
        OrganizationId(9),
        "new cell",
        GovernancePolicy::Decentralized { local_limit: 5 },
    )
    .unwrap();
    shell.set_lifecycle_mode(LifecycleMode::Dynamic);
    let mut store = Institutions::new([source]).unwrap();
    let selection = Selection {
        people: vec![PersonId(1), PersonId(2)],
        assets: vec!["cart".into()],
        contracts: vec!["route-contract".into()],
        offices: vec![],
        resources: vec![(
            fde_types::ResourceId(5),
            fde_types::Quantity::from_scaled(25).unwrap(),
        )],
    };
    let conditions = FormationConditions {
        leader: Eligibility {
            person: PersonId(1),
            member_of: vec![OrganizationId(9)],
            support: 70,
            alive: true,
            in_custody: false,
            skills: vec![],
        },
        support: 70,
        minimum_support: 60,
        operating_capacity: 3,
        minimum_capacity: 2,
        resource_support: 5,
        minimum_resource_support: 1,
    };
    let result = store
        .form_from(
            OrganizationId(1),
            shell,
            selection,
            Eligibility {
                support: 70,
                ..eligible(1)
            },
            &conditions,
            Tick::new(4),
        )
        .unwrap();
    assert_eq!(result.kind, TransformKind::Form);
    assert_eq!(store.organizations[&OrganizationId(9)].assets, vec!["cart"]);
    assert_eq!(
        store.organizations[&OrganizationId(9)].resources[0]
            .1
            .scaled(),
        25
    );
    assert!(!store.organizations[&OrganizationId(1)].dissolved);
    assert!(store.validate().is_ok());
}

#[test]
fn merge_conserves_stock_remaps_members_and_retains_dissolved_identity() {
    let mut a = org(GovernancePolicy::Decentralized { local_limit: 10 });
    a.set_lifecycle_mode(LifecycleMode::Dynamic);
    a.resources = vec![(
        fde_types::ResourceId(1),
        fde_types::Quantity::from_scaled(25).unwrap(),
    )];
    a.assets = vec!["cart".into()];
    a.relations = vec![Relation {
        target: OrganizationId(3),
        trust: 30,
        hostility: 20,
        dependence: 50,
        legal_cooperation: 10,
    }];
    let mut b = Organization::new(
        OrganizationId(2),
        "target",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    b.set_lifecycle_mode(LifecycleMode::Dynamic);
    b.add_member(PersonId(4), Tick::ZERO).unwrap();
    let mut peer = Organization::new(
        OrganizationId(3),
        "peer",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    peer.relations = vec![Relation {
        target: OrganizationId(1),
        trust: 45,
        hostility: 15,
        dependence: 40,
        legal_cooperation: 25,
    }];
    let mut store = Institutions::new([a, b, peer]).unwrap();
    let conditions = FormationConditions {
        leader: Eligibility {
            person: PersonId(4),
            member_of: vec![OrganizationId(2)],
            support: 60,
            alive: true,
            in_custody: false,
            skills: vec![],
        },
        support: 60,
        minimum_support: 50,
        operating_capacity: 5,
        minimum_capacity: 2,
        resource_support: 3,
        minimum_resource_support: 1,
    };
    let r = store
        .merge(
            OrganizationId(1),
            OrganizationId(2),
            &conditions,
            Tick::new(5),
        )
        .unwrap();
    assert_eq!(r.kind, TransformKind::Merge);
    assert!(store.organizations[&OrganizationId(1)].dissolved);
    assert!(store.organizations[&OrganizationId(1)].assets.is_empty());
    assert_eq!(
        store.organizations[&OrganizationId(2)].resources[0]
            .1
            .scaled(),
        25
    );
    assert!(
        store.organizations[&OrganizationId(2)]
            .relations
            .iter()
            .any(|r| r.target == OrganizationId(3))
    );
    assert!(
        store.organizations[&OrganizationId(3)]
            .relations
            .iter()
            .any(|r| r.target == OrganizationId(2))
    );
    assert!(
        r.remapped_relations
            .contains(&(OrganizationId(3), OrganizationId(2)))
    );
    assert!(
        store.organizations[&OrganizationId(2)]
            .members
            .iter()
            .any(|m| m.person == PersonId(1) && m.left.is_none())
    );
    assert!(store.validate().is_ok());
}

/// An office may say which other office of its organization it answers to:
/// one that is there, and no office above itself.
#[test]
fn an_office_answers_to_another_of_its_organization() {
    let seat = |id: u64, above: Option<u64>| {
        let mut office = Office::new(OfficeId(id), format!("seat {id}"), 1, vec![]);
        office.answers_to = above.map(OfficeId);
        office
    };
    let with = |seats: &[(u64, Option<u64>)]| {
        let mut organization = org(GovernancePolicy::Hierarchical {
            office: OfficeId(1),
        });
        organization.set_lifecycle_mode(LifecycleMode::Dynamic);
        for (id, above) in seats {
            organization.define_office(seat(*id, *above)).unwrap();
        }
        organization
    };
    let chain = with(&[(1, None), (2, Some(1)), (3, Some(2))]);
    assert!(chain.validate().is_ok());
    // Nothing said, nothing written.
    let raw = serde_json::to_value(&chain).unwrap();
    assert!(raw["offices"][0].get("answers_to").is_none());
    assert_eq!(raw["offices"][1]["answers_to"], 1);
    assert_eq!(serde_json::from_value::<Organization>(raw).unwrap(), chain);

    assert!(with(&[(1, None), (2, Some(9))]).validate().is_err());
    assert!(with(&[(1, None), (2, Some(2))]).validate().is_err());
    assert!(
        with(&[(1, None), (2, Some(3)), (3, Some(2))])
            .validate()
            .is_err()
    );

    // A split leaves nobody answering to an office of the other side.
    let mut source = with(&[(1, None), (2, Some(1)), (3, Some(2)), (4, Some(2))]);
    source
        .assign(OfficeId(1), &eligible(1), Tick::ZERO, false)
        .unwrap();
    source.resources = vec![(
        fde_types::ResourceId(4),
        fde_types::Quantity::from_scaled(20).unwrap(),
    )];
    let mut store = Institutions::new([source]).unwrap();
    store
        .split(SplitRequest {
            source: OrganizationId(1),
            target: OrganizationId(2),
            name: "branch".into(),
            target_governance: GovernancePolicy::Hierarchical {
                office: OfficeId(99),
            },
            target_office_id: Some(OfficeId(99)),
            selection: Selection {
                people: vec![PersonId(2), PersonId(3)],
                assets: vec![],
                contracts: vec![],
                offices: vec![OfficeId(2), OfficeId(3)],
                resources: vec![(
                    fde_types::ResourceId(4),
                    fde_types::Quantity::from_scaled(5).unwrap(),
                )],
            },
            leader: eligible(2),
            support: 60,
            minimum_support: 50,
            capacity: 3,
            minimum_capacity: 2,
            tick: Tick::new(2),
        })
        .unwrap();
    let above = |store: &Institutions, organization: u64| -> Vec<(u64, Option<u64>)> {
        store.organizations[&OrganizationId(organization)]
            .offices
            .iter()
            .map(|office| (office.id.0, office.answers_to.map(|id| id.0)))
            .collect()
    };
    assert_eq!(above(&store, 1), [(1, None), (4, None)]);
    assert_eq!(above(&store, 2), [(2, None), (3, Some(2)), (99, None)]);

    // Merged, they answer to the same offices under the ids these now have.
    let mut host = Organization::new(
        OrganizationId(5),
        "host",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    host.set_lifecycle_mode(LifecycleMode::Dynamic);
    host.add_member(PersonId(4), Tick::ZERO).unwrap();
    let mut store = Institutions::new([chain, host]).unwrap();
    store
        .merge(
            OrganizationId(1),
            OrganizationId(5),
            &FormationConditions {
                leader: Eligibility {
                    person: PersonId(4),
                    member_of: vec![OrganizationId(5)],
                    ..eligible(4)
                },
                support: 60,
                minimum_support: 50,
                operating_capacity: 5,
                minimum_capacity: 2,
                resource_support: 3,
                minimum_resource_support: 1,
            },
            Tick::new(5),
        )
        .unwrap();
    assert_eq!(above(&store, 5), [(4, None), (5, Some(4)), (6, Some(5))]);
}
