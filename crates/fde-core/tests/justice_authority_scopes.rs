use fde_core::justice::*;
use fde_types::{OrganizationId, PersonId, Tick};

fn authority(organization: u64, competency: Competency, jurisdiction: &str) -> AuthorityScope {
    AuthorityScope {
        organization: OrganizationId(organization),
        competency,
        jurisdiction: jurisdiction.to_owned(),
    }
}

fn reported_case(justice: &mut Justice, id: &str, jurisdiction: &str) {
    justice
        .enqueue(LegalCase::new(
            id,
            PersonId(9),
            jurisdiction,
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    justice
        .transition(id, CaseStage::Reported, OrganizationId(1), Tick::new(1))
        .unwrap();
}

fn assert_ingress_rejected(justice: &Justice) {
    let encoded = serde_json::to_string(justice).unwrap();
    assert!(serde_json::from_str::<Justice>(&encoded).is_err());
}

#[test]
fn scopes_authorize_only_exact_competency_jurisdiction_pairs() {
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority_scope(authority(1, Competency::Investigate, "district-a"))
        .unwrap();
    justice
        .register_authority_scope(authority(1, Competency::Judge, "district-b"))
        .unwrap();

    reported_case(&mut justice, "case-a", "district-a");
    justice
        .transition(
            "case-a",
            CaseStage::Investigating,
            OrganizationId(1),
            Tick::new(2),
        )
        .unwrap();
    justice
        .register_authority_scope(authority(1, Competency::IssueOrder, "district-a"))
        .unwrap();
    justice
        .register_authority_scope(authority(1, Competency::ExecuteOrder, "district-b"))
        .unwrap();
    let order = justice
        .issue_order(
            OrganizationId(1),
            PersonId(4),
            OrderAction::VirtualRestriction,
            "district-a",
            Tick::ZERO,
            None,
        )
        .unwrap();
    assert!(
        justice
            .issue_order(
                OrganizationId(1),
                PersonId(4),
                OrderAction::VirtualRestriction,
                "district-b",
                Tick::ZERO,
                None,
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
                None,
            )
            .is_err()
    );
    justice
        .register_authority_scope(authority(1, Competency::ExecuteOrder, "district-a"))
        .unwrap();
    justice
        .confirm_execution(
            &order,
            OrganizationId(1),
            ExecutionConfirmation::Confirmed,
            Tick::ZERO,
            None,
        )
        .unwrap();

    let encoded = serde_json::to_string(&justice).unwrap();
    let decoded: Justice = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, justice);
}

#[test]
fn authority_scopes_reject_duplicate_blank_and_noncanonical_ingress() {
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    let scope = authority(2, Competency::Investigate, "district");
    justice.register_authority_scope(scope.clone()).unwrap();
    let before = justice.clone();
    assert!(justice.register_authority_scope(scope).is_err());
    assert_eq!(justice, before, "failed registration must be atomic");
    assert!(
        justice
            .register_authority_scope(authority(3, Competency::Judge, "  "))
            .is_err()
    );

    let mut unsorted = before.clone();
    unsorted
        .authority_scopes
        .push(authority(1, Competency::Judge, "district"));
    assert_ingress_rejected(&unsorted);

    let mut duplicate = before.clone();
    duplicate
        .authority_scopes
        .push(duplicate.authority_scopes[0].clone());
    assert_ingress_rejected(&duplicate);

    let mut blank = before;
    blank.authority_scopes[0].jurisdiction = "\t".into();
    assert_ingress_rejected(&blank);
}

#[test]
fn legacy_json_without_authority_scopes_defaults_to_empty() {
    let justice = Justice::new(LegalProfile::default()).unwrap();
    let mut value = serde_json::to_value(justice).unwrap();
    value.as_object_mut().unwrap().remove("authority_scopes");
    let decoded: Justice = serde_json::from_value(value).unwrap();
    assert!(decoded.authority_scopes.is_empty());
    decoded.validate().unwrap();
}

#[test]
fn scoped_judgment_preserves_history_without_authorizing_other_jurisdictions() {
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: OrganizationId(2),
            competencies: vec![Competency::Investigate, Competency::Prosecute],
            jurisdictions: vec!["district-a".into(), "district-b".into()],
        })
        .unwrap();
    justice
        .register_authority_scope(authority(1, Competency::Investigate, "district-a"))
        .unwrap();
    justice
        .register_authority_scope(authority(1, Competency::Judge, "district-b"))
        .unwrap();
    for (case_id, jurisdiction) in [("a", "district-a"), ("b", "district-b")] {
        justice
            .enqueue(LegalCase::new(
                case_id,
                PersonId(9),
                jurisdiction,
                CaseStage::Observed,
                Tick::ZERO,
            ))
            .unwrap();
        for stage in [CaseStage::Reported, CaseStage::Investigating] {
            justice
                .transition(case_id, stage, OrganizationId(2), Tick::ZERO)
                .unwrap();
        }
        justice
            .add_evidence(
                case_id,
                Evidence {
                    id: format!("evidence-{case_id}"),
                    allegation: case_id.into(),
                    polarity: EvidencePolarity::Inculpatory,
                    origin: "canonical record".into(),
                    source: None,
                    reliability: 100,
                    accessible: true,
                    admissible: true,
                    tick: Tick::ZERO,
                },
            )
            .unwrap();
        justice
            .transition(case_id, CaseStage::Accused, OrganizationId(2), Tick::ZERO)
            .unwrap();
    }
    let before = justice.clone();
    assert!(
        justice
            .transition("a", CaseStage::Hearing, OrganizationId(1), Tick::ZERO)
            .is_err()
    );
    assert_eq!(justice, before);
    justice
        .transition("b", CaseStage::Hearing, OrganizationId(1), Tick::ZERO)
        .unwrap();
    justice
        .record_finding("b", OrganizationId(1), Finding::Guilty, Tick::new(1))
        .unwrap();
    justice.validate().unwrap();
    let restored: Justice =
        serde_json::from_value(serde_json::to_value(&justice).unwrap()).unwrap();
    assert_eq!(restored, justice);
}
