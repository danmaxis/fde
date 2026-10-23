use fde_core::justice::*;
use fde_types::{OrganizationId, PersonId, Tick};

#[test]
fn legal_lifecycle_requires_competencies_and_profile_evidence_and_roundtrips() {
    let profile = LegalProfile {
        investigation_cost: LegalCost {
            resource: fde_types::ResourceId(3),
            amount: fde_types::Quantity::from_scaled(250).unwrap(),
        },
        ..LegalProfile::default()
    };
    let mut court = Justice::new(profile).unwrap();
    court
        .register_authority(AuthorityGrant {
            organization: OrganizationId(1),
            competencies: vec![
                Competency::Investigate,
                Competency::Prosecute,
                Competency::Judge,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    court
        .enqueue(LegalCase::new(
            "case-1",
            PersonId(9),
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    court
        .transition(
            "case-1",
            CaseStage::Reported,
            OrganizationId(1),
            Tick::new(1),
        )
        .unwrap();
    court
        .transition(
            "case-1",
            CaseStage::Investigating,
            OrganizationId(1),
            Tick::new(2),
        )
        .unwrap();
    assert!(court.effects.iter().any(|effect|matches!(effect,JusticeEffect::CaseCostIntent{case_id,stage:CaseStage::Investigating,amount,..} if case_id=="case-1"&&amount.scaled()==250)));
    let mut corrupt_cost = court.clone();
    if let Some(JusticeEffect::CaseCostIntent { amount, .. }) = corrupt_cost
        .effects
        .iter_mut()
        .find(|e| matches!(e, JusticeEffect::CaseCostIntent { .. }))
    {
        *amount = fde_types::Quantity::from_scaled(251).unwrap()
    };
    assert!(
        corrupt_cost.validate().is_err(),
        "cost intents must match the versioned profile"
    );
    court
        .add_evidence(
            "case-1",
            Evidence {
                id: "ev1".into(),
                allegation: "case-1".into(),
                polarity: EvidencePolarity::Inculpatory,
                origin: "record".into(),
                source: Some(PersonId(2)),
                reliability: 80,
                accessible: true,
                admissible: true,
                tick: Tick::new(2),
            },
        )
        .unwrap();
    court
        .transition(
            "case-1",
            CaseStage::Accused,
            OrganizationId(1),
            Tick::new(3),
        )
        .unwrap();
    court
        .transition(
            "case-1",
            CaseStage::Hearing,
            OrganizationId(1),
            Tick::new(4),
        )
        .unwrap();
    court
        .record_finding("case-1", OrganizationId(1), Finding::Guilty, Tick::new(5))
        .unwrap();
    assert!(court.effects.iter().any(|event|matches!(event,JusticeEffect::LegalFinding{case_id,subject,finding:Finding::Guilty,..} if case_id=="case-1"&&*subject==PersonId(9))));
    let encoded = serde_json::to_string(&court).unwrap();
    assert_eq!(serde_json::from_str::<Justice>(&encoded).unwrap(), court);
}

#[test]
fn orders_are_not_execution_and_physical_custody_needs_confirmation() {
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: OrganizationId(1),
            competencies: vec![Competency::IssueOrder, Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let order = justice
        .issue_order(
            OrganizationId(1),
            PersonId(4),
            OrderAction::Custody,
            "district",
            Tick::ZERO,
            None,
        )
        .unwrap();
    assert!(
        justice
            .confirm_execution(
                &order,
                OrganizationId(99),
                ExecutionConfirmation::Confirmed,
                Tick::ZERO,
                None
            )
            .is_err()
    );
    assert!(
        justice
            .confirm_execution(
                &order,
                OrganizationId(1),
                ExecutionConfirmation::Pending,
                Tick::ZERO,
                None
            )
            .is_err()
    );
    assert!(
        justice
            .confirm_execution(
                &order,
                OrganizationId(1),
                ExecutionConfirmation::Confirmed,
                Tick::ZERO,
                Some(
                    &CapabilityConfirmation::verified(
                        order.id + 1,
                        order.target,
                        OrderAction::Custody,
                        Tick::ZERO,
                        "wrong-order"
                    )
                    .unwrap()
                )
            )
            .is_err()
    );
    assert!(
        justice
            .confirm_execution(
                &order,
                OrganizationId(1),
                ExecutionConfirmation::Confirmed,
                Tick::ZERO,
                Some(
                    &CapabilityConfirmation::verified(
                        order.id,
                        order.target,
                        OrderAction::Custody,
                        Tick::ZERO,
                        "verified-1"
                    )
                    .unwrap()
                )
            )
            .is_ok()
    );
    let snapshot = serde_json::to_string(&justice).unwrap();
    assert_eq!(serde_json::from_str::<Justice>(&snapshot).unwrap(), justice);
    let mut missing_effect = justice.clone();
    missing_effect.effects.clear();
    assert!(
        missing_effect.validate().is_err(),
        "executed order must retain exactly one typed effect"
    );
}

#[test]
fn case_capacity_authority_denial_insufficient_evidence_and_acquittal_are_distinct() {
    let profile = LegalProfile {
        investigation_capacity: 1,
        ..LegalProfile::default()
    };
    let mut justice = Justice::new(profile).unwrap();
    justice
        .enqueue(LegalCase::new(
            "one",
            PersonId(8),
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    justice
        .enqueue(LegalCase::new(
            "two",
            PersonId(9),
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    assert_eq!(
        justice.queue.len(),
        2,
        "capacity limits processing, not intake"
    );
    assert!(
        justice
            .transition("one", CaseStage::Reported, OrganizationId(99), Tick::new(1))
            .is_err()
    );
    justice
        .register_authority(AuthorityGrant {
            organization: OrganizationId(1),
            competencies: vec![
                Competency::Investigate,
                Competency::Prosecute,
                Competency::Judge,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    assert_eq!(
        justice
            .process_queue(OrganizationId(1), Tick::new(1))
            .unwrap(),
        vec!["one".to_string()]
    );
    assert!(
        justice
            .process_queue(OrganizationId(1), Tick::new(1))
            .unwrap()
            .is_empty()
    );
    justice
        .transition("two", CaseStage::Reported, OrganizationId(1), Tick::new(1))
        .unwrap();
    let full = justice.clone();
    assert!(
        justice
            .transition(
                "two",
                CaseStage::Investigating,
                OrganizationId(1),
                Tick::new(2)
            )
            .is_err(),
        "direct transition cannot exceed full processing capacity"
    );
    assert_eq!(justice, full, "full-capacity denial is atomic");
    justice
        .transition("one", CaseStage::Reported, OrganizationId(1), Tick::new(1))
        .unwrap();
    justice
        .transition(
            "one",
            CaseStage::Investigating,
            OrganizationId(1),
            Tick::new(2),
        )
        .unwrap();
    assert!(
        justice
            .transition("one", CaseStage::Accused, OrganizationId(1), Tick::new(3))
            .is_err()
    );
    justice
        .transition(
            "one",
            CaseStage::InsufficientEvidence,
            OrganizationId(1),
            Tick::new(3),
        )
        .unwrap();
    justice
        .transition("one", CaseStage::Finalized, OrganizationId(1), Tick::new(4))
        .unwrap();
    assert!(
        justice.validate().is_ok(),
        "finalizing an insufficient-evidence case is a valid non-finding terminal path"
    );
    let final_snapshot = serde_json::to_string(&justice).unwrap();
    assert_eq!(
        serde_json::from_str::<Justice>(&final_snapshot).unwrap(),
        justice
    );
    assert_eq!(justice.queue, vec!["two"]);
    assert_eq!(
        justice
            .process_queue(OrganizationId(1), Tick::new(4))
            .unwrap(),
        vec!["two".to_string()]
    );
    justice
        .transition(
            "two",
            CaseStage::Investigating,
            OrganizationId(1),
            Tick::new(4),
        )
        .unwrap();
}

#[test]
fn forged_order_receipt_cannot_change_canonical_action() {
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: OrganizationId(1),
            competencies: vec![Competency::IssueOrder, Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let order = justice
        .issue_order(
            OrganizationId(1),
            PersonId(4),
            OrderAction::Custody,
            "district",
            Tick::ZERO,
            None,
        )
        .unwrap();
    let mut forged = order.clone();
    forged.action = OrderAction::VirtualRestriction;
    assert!(
        justice
            .confirm_execution(
                &forged,
                OrganizationId(1),
                ExecutionConfirmation::Confirmed,
                Tick::ZERO,
                None
            )
            .is_err()
    );
    assert!(!justice.orders[0].executed);
    let stale = CapabilityConfirmation::verified(
        order.id,
        order.target,
        OrderAction::Custody,
        Tick::ZERO,
        "stale",
    )
    .unwrap();
    assert!(
        justice
            .confirm_execution(
                &order,
                OrganizationId(1),
                ExecutionConfirmation::Confirmed,
                Tick::new(3),
                Some(&stale)
            )
            .is_err()
    );
    assert!(!justice.orders[0].executed);
}

#[test]
fn virtual_restriction_is_policy_gated_and_conflicts_resolve_strategically_with_costs() {
    let profile = LegalProfile {
        virtual_restrictions_allowed: false,
        ..LegalProfile::default()
    };
    let mut justice = Justice::new(profile).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: OrganizationId(1),
            competencies: vec![
                Competency::IssueOrder,
                Competency::ExecuteOrder,
                Competency::ResolveConflict,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    assert!(
        justice
            .issue_order(
                OrganizationId(1),
                PersonId(2),
                OrderAction::VirtualRestriction,
                "district",
                Tick::ZERO,
                None
            )
            .is_err()
    );
    justice
        .open_conflict(OpenConflictRequest {
            id: "border".into(),
            first: OrganizationId(1),
            second: OrganizationId(2),
            kind: ConflictType::Armed,
            jurisdiction: "district".into(),
            actor: OrganizationId(1),
            tick: Tick::ZERO,
        })
        .unwrap();
    let outcome = justice
        .resolve_conflict("border", OrganizationId(1), 7, 3, Tick::new(1))
        .unwrap();
    assert_eq!(outcome.outcome, ConflictOutcome::FirstPrevails);
    assert!(outcome.capability_required);
    assert_eq!(outcome.cost.first.scaled(), 7);
}

#[test]
fn virtual_restriction_execution_emits_virtual_effect_not_physical_custody() {
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: OrganizationId(1),
            competencies: vec![Competency::IssueOrder, Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let order = justice
        .issue_order(
            OrganizationId(1),
            PersonId(6),
            OrderAction::VirtualRestriction,
            "district",
            Tick::ZERO,
            Some(Tick::new(5)),
        )
        .unwrap();
    let effect = justice
        .confirm_execution(
            &order,
            OrganizationId(1),
            ExecutionConfirmation::Confirmed,
            Tick::new(1),
            None,
        )
        .unwrap();
    assert!(
        matches!(effect,JusticeEffect::VirtualRestriction{order_id,subject,..} if order_id==order.id&&subject==PersonId(6))
    );
}

#[test]
fn all_conflict_types_have_finite_tie_and_cost_resolution_and_overflow_is_atomic() {
    let profile = LegalProfile {
        conflict_cost_per_power: fde_types::Quantity::from_scaled(i64::MAX).unwrap(),
        ..LegalProfile::default()
    };
    let mut justice = Justice::new(profile).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: OrganizationId(1),
            competencies: vec![Competency::ResolveConflict],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let kinds = [
        ConflictType::Commercial,
        ConflictType::Institutional,
        ConflictType::Legal,
        ConflictType::Territorial,
        ConflictType::Logistic,
        ConflictType::Armed,
    ];
    for (n, kind) in kinds.into_iter().enumerate() {
        let id = format!("c{n}");
        justice
            .open_conflict(OpenConflictRequest {
                id: id.clone(),
                first: OrganizationId(1),
                second: OrganizationId(2),
                kind,
                jurisdiction: "district".into(),
                actor: OrganizationId(1),
                tick: Tick::ZERO,
            })
            .unwrap();
        if n == 0 {
            let before = justice.clone();
            assert!(
                justice
                    .resolve_conflict(&id, OrganizationId(1), u64::MAX, 1, Tick::new(1))
                    .is_err()
            );
            assert_eq!(justice, before);
        } else {
            let result = justice
                .resolve_conflict(&id, OrganizationId(1), 5, 5, Tick::new(1))
                .unwrap();
            assert_eq!(result.outcome, ConflictOutcome::Stalemate);
            assert_eq!(result.capability_required, kind == ConflictType::Armed);
        }
    }
}

#[test]
fn configurable_burdens_control_guilty_findings_and_rejection_is_atomic() {
    let prepare = |policy| {
        let profile = LegalProfile {
            decision: policy,
            ..LegalProfile::default()
        };
        let mut j = Justice::new(profile).unwrap();
        j.register_authority(AuthorityGrant {
            organization: OrganizationId(1),
            competencies: vec![
                Competency::Investigate,
                Competency::Prosecute,
                Competency::Judge,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
        j.enqueue(LegalCase::new(
            "burden",
            PersonId(8),
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
        j.transition(
            "burden",
            CaseStage::Reported,
            OrganizationId(1),
            Tick::new(1),
        )
        .unwrap();
        j.transition(
            "burden",
            CaseStage::Investigating,
            OrganizationId(1),
            Tick::new(2),
        )
        .unwrap();
        j.add_evidence(
            "burden",
            Evidence {
                id: "ev".into(),
                allegation: "burden".into(),
                polarity: EvidencePolarity::Inculpatory,
                origin: "audit".into(),
                source: None,
                reliability: 60,
                accessible: true,
                admissible: true,
                tick: Tick::new(2),
            },
        )
        .unwrap();
        j.transition(
            "burden",
            CaseStage::Accused,
            OrganizationId(1),
            Tick::new(3),
        )
        .unwrap();
        j.transition(
            "burden",
            CaseStage::Hearing,
            OrganizationId(1),
            Tick::new(4),
        )
        .unwrap();
        j
    };
    let mut preponderance = prepare(DecisionPolicy::Preponderance);
    preponderance
        .record_finding("burden", OrganizationId(1), Finding::Guilty, Tick::new(5))
        .unwrap();
    let mut clear = prepare(DecisionPolicy::ClearAndConvincing);
    let before = clear.clone();
    assert!(
        clear
            .record_finding("burden", OrganizationId(1), Finding::Guilty, Tick::new(5))
            .is_err()
    );
    assert_eq!(clear, before);
    assert!(
        clear
            .transition(
                "burden",
                CaseStage::Finalized,
                OrganizationId(1),
                Tick::new(5)
            )
            .is_err()
    );
}

#[test]
fn allegation_scoped_defense_evidence_counters_accusation_but_unrelated_claims_do_not() {
    let profile = LegalProfile {
        decision: DecisionPolicy::Preponderance,
        ..LegalProfile::default()
    };
    let mut j = Justice::new(profile).unwrap();
    j.register_authority(AuthorityGrant {
        organization: OrganizationId(1),
        competencies: vec![
            Competency::Investigate,
            Competency::Prosecute,
            Competency::Judge,
        ],
        jurisdictions: vec!["district".into()],
    })
    .unwrap();
    j.enqueue(LegalCase::new(
        "claim-a",
        PersonId(4),
        "district",
        CaseStage::Observed,
        Tick::ZERO,
    ))
    .unwrap();
    j.transition(
        "claim-a",
        CaseStage::Reported,
        OrganizationId(1),
        Tick::new(1),
    )
    .unwrap();
    j.transition(
        "claim-a",
        CaseStage::Investigating,
        OrganizationId(1),
        Tick::new(2),
    )
    .unwrap();
    for (id, allegation, polarity, confidence) in [
        ("inc", "claim-a", EvidencePolarity::Inculpatory, 80),
        ("def", "claim-a", EvidencePolarity::Exculpatory, 90),
        (
            "other",
            "unrelated-claim",
            EvidencePolarity::Exculpatory,
            100,
        ),
    ] {
        j.add_evidence(
            "claim-a",
            Evidence {
                id: id.into(),
                allegation: allegation.into(),
                polarity,
                origin: "record".into(),
                source: None,
                reliability: confidence,
                accessible: true,
                admissible: true,
                tick: Tick::new(2),
            },
        )
        .unwrap();
    }
    j.transition(
        "claim-a",
        CaseStage::Accused,
        OrganizationId(1),
        Tick::new(3),
    )
    .unwrap();
    j.transition(
        "claim-a",
        CaseStage::Hearing,
        OrganizationId(1),
        Tick::new(4),
    )
    .unwrap();
    let before = j.clone();
    assert!(
        j.record_finding("claim-a", OrganizationId(1), Finding::Guilty, Tick::new(5))
            .is_err(),
        "strong defense on the same allegation defeats weaker inculpatory evidence"
    );
    assert_eq!(j, before);
    j.record_finding(
        "claim-a",
        OrganizationId(1),
        Finding::Innocent,
        Tick::new(5),
    )
    .unwrap();
}

#[test]
fn validate_rejects_inconsistent_case_stage_outcome_filings_deadlines_and_effects() {
    let mut j = Justice::new(LegalProfile::default()).unwrap();
    let before = j.clone();
    let mut malformed = LegalCase::new(
        "malformed",
        PersonId(2),
        "district",
        CaseStage::Observed,
        Tick::ZERO,
    );
    malformed.allegation.clear();
    assert!(
        j.enqueue(malformed).is_err(),
        "malformed case intake is rejected at the atomic boundary"
    );
    assert_eq!(j, before);
    j.enqueue(LegalCase::new(
        "bad",
        PersonId(1),
        "district",
        CaseStage::Observed,
        Tick::ZERO,
    ))
    .unwrap();
    let mut bad = j.clone();
    bad.cases.get_mut("bad").unwrap().stage = CaseStage::Convicted;
    assert!(
        bad.validate().is_err(),
        "convicted cases require a finding outcome and matching filing"
    );
    let mut bad = j.clone();
    bad.cases.get_mut("bad").unwrap().stage = CaseStage::Finalized;
    assert!(
        bad.validate().is_err(),
        "finalized cases require a final filing"
    );
    let mut bad = j.clone();
    bad.cases.get_mut("bad").unwrap().outcome = Some(Finding::Guilty);
    assert!(
        bad.validate().is_err(),
        "a non-finding stage cannot carry a guilt outcome"
    );
    let mut bad = j.clone();
    bad.cases.get_mut("bad").unwrap().stage = CaseStage::Appeal;
    bad.cases.get_mut("bad").unwrap().appeal_pending = true;
    assert!(
        bad.validate().is_err(),
        "appeal state needs a prior finding and appeal filing"
    );
    let mut bad = j.clone();
    bad.cases.get_mut("bad").unwrap().deadline = Some(Tick::ZERO);
    bad.cases.get_mut("bad").unwrap().stage_since = Tick::new(1);
    assert!(
        bad.validate().is_err(),
        "deadline cannot predate stage time"
    );
    let mut bad = j.clone();
    bad.next_order = 0;
    assert!(
        bad.validate().is_err(),
        "next order counter must remain valid"
    );
    let mut bad = j.clone();
    bad.effects.push(JusticeEffect::CaseCostIntent {
        case_id: "bad".into(),
        authority: OrganizationId(1),
        stage: CaseStage::Hearing,
        resource: fde_types::ResourceId(1),
        amount: fde_types::Quantity::from_scaled(1).unwrap(),
    });
    assert!(bad.validate().is_err(), "orphan cost effects are rejected");
}

#[test]
fn evidence_must_not_be_future_or_stale_and_zero_staff_keeps_cases_queued() {
    let profile = LegalProfile {
        investigation_capacity: 0,
        maximum_evidence_age: 1,
        ..LegalProfile::default()
    };
    let mut justice = Justice::new(profile).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: OrganizationId(1),
            competencies: vec![Competency::Investigate, Competency::Prosecute],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    justice
        .enqueue(LegalCase::new(
            "old",
            PersonId(3),
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    justice
        .set_deadline("old", Tick::new(1), Tick::ZERO)
        .unwrap();
    assert!(
        justice
            .process_queue(OrganizationId(1), Tick::new(1))
            .unwrap()
            .is_empty()
    );
    assert_eq!(justice.queue.len(), 1);
    justice
        .transition("old", CaseStage::Reported, OrganizationId(1), Tick::new(1))
        .unwrap();
    let before = justice.clone();
    assert!(
        justice
            .transition(
                "old",
                CaseStage::Investigating,
                OrganizationId(1),
                Tick::new(1)
            )
            .is_err(),
        "direct transition cannot bypass zero processing capacity"
    );
    assert_eq!(
        justice, before,
        "failed investigation reservation is atomic; case remains queued"
    );
    justice.profile.investigation_capacity = 1;
    assert_eq!(
        justice
            .process_queue(OrganizationId(1), Tick::new(1))
            .unwrap(),
        vec!["old".to_string()]
    );
    justice
        .transition(
            "old",
            CaseStage::Investigating,
            OrganizationId(1),
            Tick::new(1),
        )
        .unwrap();
    justice
        .add_evidence(
            "old",
            Evidence {
                id: "future".into(),
                allegation: "old".into(),
                polarity: EvidencePolarity::Inculpatory,
                origin: "record".into(),
                source: None,
                reliability: 100,
                accessible: true,
                admissible: true,
                tick: Tick::new(5),
            },
        )
        .unwrap();
    assert!(
        justice
            .transition("old", CaseStage::Accused, OrganizationId(1), Tick::new(2))
            .is_err()
    );
    justice
        .transition("old", CaseStage::Archived, OrganizationId(1), Tick::new(2))
        .unwrap();
    let archived = serde_json::to_string(&justice).unwrap();
    assert_eq!(serde_json::from_str::<Justice>(&archived).unwrap(), justice);
    justice
        .enqueue(LegalCase::new(
            "stale",
            PersonId(4),
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    justice
        .transition(
            "stale",
            CaseStage::Reported,
            OrganizationId(1),
            Tick::new(1),
        )
        .unwrap();
    justice
        .transition(
            "stale",
            CaseStage::Investigating,
            OrganizationId(1),
            Tick::new(1),
        )
        .unwrap();
    justice
        .add_evidence(
            "stale",
            Evidence {
                id: "old-proof".into(),
                allegation: "stale".into(),
                polarity: EvidencePolarity::Inculpatory,
                origin: "record".into(),
                source: None,
                reliability: 100,
                accessible: true,
                admissible: true,
                tick: Tick::new(1),
            },
        )
        .unwrap();
    assert!(
        justice
            .transition("stale", CaseStage::Accused, OrganizationId(1), Tick::new(3))
            .is_err()
    );
}

#[test]
fn appeal_and_finalization_preserve_legal_outcome_without_changing_reputation() {
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: OrganizationId(1),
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
            "appeal",
            PersonId(5),
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    for (stage, tick) in [(CaseStage::Reported, 1), (CaseStage::Investigating, 2)] {
        justice
            .transition("appeal", stage, OrganizationId(1), Tick::new(tick))
            .unwrap();
    }
    justice
        .add_evidence(
            "appeal",
            Evidence {
                id: "ev".into(),
                allegation: "appeal".into(),
                polarity: EvidencePolarity::Inculpatory,
                origin: "testimony".into(),
                source: None,
                reliability: 70,
                accessible: true,
                admissible: true,
                tick: Tick::new(2),
            },
        )
        .unwrap();
    justice
        .transition(
            "appeal",
            CaseStage::Accused,
            OrganizationId(1),
            Tick::new(3),
        )
        .unwrap();
    justice
        .transition(
            "appeal",
            CaseStage::Hearing,
            OrganizationId(1),
            Tick::new(4),
        )
        .unwrap();
    justice
        .record_finding("appeal", OrganizationId(1), Finding::Innocent, Tick::new(5))
        .unwrap();
    assert!(
        justice.appeal_restoration_receipt("appeal").is_err(),
        "initial acquittal is not proof of an appeal reversal"
    );
    justice.set_reputation(PersonId(5), -80).unwrap();
    justice
        .transition("appeal", CaseStage::Appeal, OrganizationId(1), Tick::new(7))
        .unwrap();
    let appeal_json = serde_json::to_string(&justice).unwrap();
    assert_eq!(
        serde_json::from_str::<Justice>(&appeal_json).unwrap(),
        justice,
        "appeal-stage snapshots remain valid"
    );
    justice
        .transition(
            "appeal",
            CaseStage::Hearing,
            OrganizationId(1),
            Tick::new(9),
        )
        .unwrap();
    let rehearing_json = serde_json::to_string(&justice).unwrap();
    assert_eq!(
        serde_json::from_str::<Justice>(&rehearing_json).unwrap(),
        justice,
        "rehearing snapshots remain valid"
    );
    justice
        .record_finding("appeal", OrganizationId(1), Finding::Guilty, Tick::new(10))
        .unwrap();
    justice
        .transition(
            "appeal",
            CaseStage::Finalized,
            OrganizationId(1),
            Tick::new(11),
        )
        .unwrap();
    assert_eq!(justice.cases["appeal"].outcome, Some(Finding::Guilty));
    assert_eq!(justice.reputation[&PersonId(5)], -80);
}
