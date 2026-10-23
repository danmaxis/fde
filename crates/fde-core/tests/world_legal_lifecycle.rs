use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, LifecycleMode, Organization},
    justice::{
        AuthorityGrant, AuthorityScope, CaseStage, Competency, Justice, LegalCase, LegalCost,
        LegalProfile, OrderAction,
    },
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{LifecycleRequest, OrderExecutionInput, World, WorldConfirmation},
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const SOURCE: OrganizationId = OrganizationId(7);
const MIDDLE: OrganizationId = OrganizationId(8);
const SUCCESSOR: OrganizationId = OrganizationId(9);
const DISTRICT: &str = "district";

fn q(value: i64) -> Quantity {
    Quantity::from_scaled(value).unwrap()
}

fn fixture() -> (World, fde_core::economy::AccountId) {
    fixture_with_funds(100)
}

fn fixture_with_funds(funds: i64) -> (World, fde_core::economy::AccountId) {
    let mut organizations = Vec::new();
    let mut people = BTreeMap::new();
    for (organization, actor, name) in [
        (SOURCE, PersonId(1), "Source"),
        (MIDDLE, PersonId(2), "Middle"),
        (SUCCESSOR, PersonId(3), "Successor"),
    ] {
        let mut org = Organization::new(
            organization,
            name,
            GovernancePolicy::Decentralized { local_limit: 4 },
        )
        .unwrap();
        org.set_lifecycle_mode(LifecycleMode::Dynamic);
        org.capacities = vec![("operating".into(), 1)];
        org.capacities.push(("legal_staff".into(), 1));
        org.capacities.sort();
        org.add_member(actor, Tick::ZERO).unwrap();
        let mut person = Individual::new(actor, format!("Person {}", actor.0));
        person.relations.membership = Some(organization);
        people.insert(actor, person);
        organizations.push(org);
    }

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
        .create_account(AccountOwner::Organization(SOURCE), None)
        .unwrap();
    economy
        .initialize(account, ResourceId(1), q(funds), "legal appropriation")
        .unwrap();

    let profile = LegalProfile {
        investigation_cost: LegalCost {
            resource: ResourceId(1),
            amount: q(10),
        },
        ..LegalProfile::default()
    };
    let mut justice = Justice::new(profile).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: SOURCE,
            competencies: vec![
                Competency::Investigate,
                Competency::Prosecute,
                Competency::IssueOrder,
                Competency::ExecuteOrder,
            ],
            jurisdictions: vec![DISTRICT.into()],
        })
        .unwrap();

    let world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new(organizations).unwrap(),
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

fn authorize(request: &mut LifecycleRequest, source_actor: PersonId, successor_actor: PersonId) {
    request.source_authorization.actor = source_actor;
    request.successor_authorization.actor = successor_actor;
}

fn selected_scopes(
    organization: OrganizationId,
    competencies: &[Competency],
) -> Vec<AuthorityScope> {
    let mut scopes: Vec<_> = competencies
        .iter()
        .map(|competency| AuthorityScope {
            organization,
            competency: *competency,
            jurisdiction: DISTRICT.into(),
        })
        .collect();
    scopes.sort();
    scopes
}

fn dissolve_source_to_successor(
    world: &mut World,
    middle_scopes: Vec<AuthorityScope>,
    successor_scopes: Vec<AuthorityScope>,
) {
    let mut merge = LifecycleRequest::merge(SOURCE, MIDDLE, PersonId(2), Tick::ZERO);
    authorize(&mut merge, PersonId(1), PersonId(2));
    merge.authority_successions = middle_scopes;
    world.merge_organizations(merge).unwrap();
    let mut dissolve = LifecycleRequest::dissolve(MIDDLE, SUCCESSOR, PersonId(3), Tick::ZERO);
    authorize(&mut dissolve, PersonId(2), PersonId(3));
    dissolve.authority_successions = successor_scopes;
    world.dissolve_organization(dissolve).unwrap();
}

fn pay_investigation(world: &mut World, case_id: &str, authority: OrganizationId) {
    world
        .enqueue_case(LegalCase::new(
            case_id,
            PersonId(3),
            DISTRICT,
            CaseStage::Observed,
            world.tick(),
        ))
        .unwrap();
    world
        .transition_case(case_id, CaseStage::Reported, authority)
        .unwrap();
    world
        .transition_case(case_id, CaseStage::Investigating, authority)
        .unwrap();
}

fn legacy_v1_snapshot(world: &World) -> serde_json::Value {
    let mut value = serde_json::to_value(world).unwrap();
    value["schema_version"] = serde_json::json!(1);

    value["justice"]
        .as_object_mut()
        .unwrap()
        .remove("authority_scopes");

    let cases = value["cases"].as_object_mut().unwrap();
    for field in [
        "cost_settlement_audit",
        "case_authority_uses",
        "order_authority_sequences",
        "order_authority_audits",
        "order_execution_authority_audits",
    ] {
        cases.remove(field);
    }
    for binding in cases["authority_accounts"].as_array_mut().unwrap() {
        let fields = binding.as_object_mut().unwrap();
        for field in [
            "authority_sequence",
            "ownership_sequence",
            "ledger_boundary",
        ] {
            fields.remove(field);
        }
    }
    for receipt in cases["cost_receipts"].as_array_mut().unwrap() {
        receipt
            .as_object_mut()
            .unwrap()
            .remove("authority_sequence");
    }
    for input in cases["order_inputs"].as_object_mut().unwrap().values_mut() {
        let fields = input.as_object_mut().unwrap();
        fields.remove("executor");
        fields.remove("authority_sequence");
    }

    let history = value["justice"]["history"].as_array_mut().unwrap();
    history.retain(|event| {
        let Some(event) = event.as_str() else {
            return true;
        };
        ![
            "world_legal_account_bound:",
            "world_case_authority_use:",
            "world_case_cost_settled:",
            "world_order_authority:",
            "world_order_execution_authority:",
        ]
        .iter()
        .any(|prefix| event.starts_with(prefix))
    });
    if let Some(journal) = value["lifecycle_journal"].as_array_mut() {
        for entry in journal {
            for field in [
                "max_issued_order_id",
                "case_filing_lengths",
                "justice_effect_length",
                "existing_order_input_ids",
                "existing_internal_group_ids",
                "existing_legal_bindings",
            ] {
                entry.as_object_mut().unwrap().remove(field);
            }
            if entry["authority_successions"]
                .as_array()
                .is_some_and(Vec::is_empty)
            {
                entry
                    .as_object_mut()
                    .unwrap()
                    .remove("authority_successions");
            }
        }
    }
    value
}

fn legacy_receipt_projection(receipt: &serde_json::Value) -> serde_json::Value {
    let mut old_fields = receipt.clone();
    old_fields
        .as_object_mut()
        .unwrap()
        .remove("authority_sequence");
    old_fields
}

fn legacy_binding_projection(binding: &serde_json::Value) -> serde_json::Value {
    let mut old_fields = binding.clone();
    let fields = old_fields.as_object_mut().unwrap();
    for field in [
        "authority_sequence",
        "ownership_sequence",
        "ledger_boundary",
    ] {
        fields.remove(field);
    }
    old_fields
}

#[test]
fn paid_legal_cost_receipt_and_ledger_identity_survive_merge_then_dissolution() {
    let (mut world, account) = fixture();
    world
        .bind_legal_account(SOURCE, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    pay_investigation(&mut world, "historical-cost", SOURCE);
    assert_eq!(
        world
            .economy()
            .try_available(account, ResourceId(1))
            .unwrap(),
        q(90)
    );
    let original_receipt = world.case_cost_receipts()[0].clone();
    let original_ledger = world
        .economy()
        .ledger
        .iter()
        .find(|entry| entry.id == original_receipt.ledger_id)
        .unwrap()
        .clone();
    let source_binding =
        serde_json::to_value(&world).unwrap()["cases"]["authority_accounts"][0].clone();

    let legal_scopes = [Competency::Investigate, Competency::Prosecute];
    let mut merge = LifecycleRequest::merge(SOURCE, MIDDLE, PersonId(2), world.tick());
    authorize(&mut merge, PersonId(1), PersonId(2));
    merge.authority_successions = selected_scopes(MIDDLE, &legal_scopes);
    world.merge_organizations(merge).unwrap();
    world
        .bind_legal_account(MIDDLE, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    pay_investigation(&mut world, "middle-cost", MIDDLE);

    let mut dissolve = LifecycleRequest::dissolve(MIDDLE, SUCCESSOR, PersonId(3), world.tick());
    authorize(&mut dissolve, PersonId(2), PersonId(3));
    dissolve.authority_successions = selected_scopes(SUCCESSOR, &legal_scopes);
    world.dissolve_organization(dissolve).unwrap();
    world
        .bind_legal_account(SUCCESSOR, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    pay_investigation(&mut world, "successor-cost", SUCCESSOR);

    assert_eq!(world.case_cost_receipts().len(), 3);
    assert_eq!(world.case_cost_receipts()[0], original_receipt);
    assert_eq!(world.case_cost_receipts()[0].authority, SOURCE);
    assert_eq!(world.case_cost_receipts()[1].authority, MIDDLE);
    assert_eq!(world.case_cost_receipts()[2].authority, SUCCESSOR);
    assert_eq!(
        serde_json::to_value(&world).unwrap()["cases"]["authority_accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|binding| binding["authority"] == SOURCE.0)
            .unwrap(),
        &source_binding,
        "novations must not rewrite the original account binding"
    );
    assert_eq!(
        world
            .economy()
            .ledger
            .iter()
            .find(|entry| entry.id == original_receipt.ledger_id),
        Some(&original_ledger),
        "novations must not rewrite the original payment record"
    );
    assert_eq!(
        world.economy().account(account).unwrap().owner,
        AccountOwner::Organization(SUCCESSOR)
    );
    assert_eq!(
        world
            .economy()
            .try_available(account, ResourceId(1))
            .unwrap(),
        q(70)
    );
    assert_eq!(
        world.economy().account(account).unwrap().balances[&ResourceId(1)]
            .available
            .checked_add(
                world.economy().account(account).unwrap().balances[&ResourceId(1)].reserved
            )
            .unwrap(),
        q(70),
        "three stage costs across two same-tick lifecycle hops are conserved"
    );
    world.validate().unwrap();
    let json = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&json).unwrap(), world);
}

#[test]
fn dissolved_source_cannot_use_old_legal_grant_and_successor_needs_explicit_grant() {
    let (mut world, account) = fixture();
    world
        .bind_legal_account(SOURCE, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    world
        .enqueue_case(LegalCase::new(
            "old-accused-after-dissolution",
            PersonId(3),
            DISTRICT,
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    world
        .transition_case("old-accused-after-dissolution", CaseStage::Reported, SOURCE)
        .unwrap();
    world
        .transition_case(
            "old-accused-after-dissolution",
            CaseStage::Investigating,
            SOURCE,
        )
        .unwrap();
    world
        .add_case_evidence(
            "old-accused-after-dissolution",
            fde_core::justice::Evidence {
                id: "old-accused-proof".into(),
                allegation: "old-accused-after-dissolution".into(),
                polarity: fde_core::justice::EvidencePolarity::Inculpatory,
                origin: "test".into(),
                source: None,
                reliability: 90,
                accessible: true,
                admissible: true,
                tick: Tick::ZERO,
            },
        )
        .unwrap();
    let order_id = world
        .issue_legal_order(SOURCE, PersonId(3), OrderAction::Custody, DISTRICT, None)
        .unwrap();
    dissolve_source_to_successor(
        &mut world,
        selected_scopes(MIDDLE, &[Competency::ExecuteOrder]),
        selected_scopes(SUCCESSOR, &[Competency::ExecuteOrder]),
    );

    let mut old_authority_case = LegalCase::new(
        "old-authority-after-dissolution",
        PersonId(3),
        DISTRICT,
        CaseStage::Observed,
        Tick::ZERO,
    );
    old_authority_case.allegation = "test allegation".into();
    world.enqueue_case(old_authority_case).unwrap();
    let after_enqueue = world.clone();
    assert!(
        world
            .transition_case(
                "old-authority-after-dissolution",
                CaseStage::Reported,
                SUCCESSOR,
            )
            .is_err(),
        "account/entity succession must not imply legal authority"
    );
    assert_eq!(world, after_enqueue);
    let before = world.clone();
    assert!(
        world
            .transition_case(
                "old-authority-after-dissolution",
                CaseStage::Reported,
                SOURCE
            )
            .is_err()
    );
    assert_eq!(world, before, "denial must leave all state unchanged");
    let before_accused = world.clone();
    assert!(
        world
            .transition_case("old-accused-after-dissolution", CaseStage::Accused, SOURCE)
            .is_err()
    );
    assert_eq!(world, before_accused, "denied accusation must be atomic");

    let input = OrderExecutionInput {
        input_id: "execute-from-dissolved-source".into(),
        order_id,
        target: PersonId(3),
        action: OrderAction::Custody,
        observed_at: Tick::ZERO,
        confirmation: WorldConfirmation::Confirmed,
        source: "host".into(),
        proof: "confirmed".into(),
    };
    assert!(world.execute_legal_order(input, SOURCE).is_err());
    assert_eq!(world, before, "rejected execution must be atomic");
}

#[test]
fn dissolved_source_cannot_issue_or_execute_orders_with_its_old_grant() {
    let (mut world, _) = fixture();
    let order_id = world
        .issue_legal_order(SOURCE, PersonId(3), OrderAction::Custody, DISTRICT, None)
        .unwrap();
    dissolve_source_to_successor(
        &mut world,
        selected_scopes(MIDDLE, &[Competency::IssueOrder]),
        selected_scopes(SUCCESSOR, &[Competency::IssueOrder]),
    );
    let before_issue = world.clone();

    let input = OrderExecutionInput {
        input_id: "execute-from-dissolved-source".into(),
        order_id,
        target: PersonId(3),
        action: OrderAction::Custody,
        observed_at: Tick::ZERO,
        confirmation: WorldConfirmation::Confirmed,
        source: "host".into(),
        proof: "confirmed".into(),
    };
    assert!(world.execute_legal_order(input, SOURCE).is_err());
    assert_eq!(world, before_issue, "denied execution must be atomic");

    let before_issue = world.clone();
    assert!(
        world
            .issue_legal_order(SOURCE, PersonId(3), OrderAction::Custody, DISTRICT, None)
            .is_err()
    );
    assert_eq!(world, before_issue, "denied order issuance must be atomic");
}

#[test]
fn dissolved_source_cannot_issue_a_new_order_with_its_old_grant() {
    let (mut world, _) = fixture();
    dissolve_source_to_successor(
        &mut world,
        selected_scopes(MIDDLE, &[Competency::IssueOrder]),
        selected_scopes(SUCCESSOR, &[Competency::IssueOrder]),
    );
    let before = world.clone();
    assert!(
        world
            .issue_legal_order(SOURCE, PersonId(3), OrderAction::Custody, DISTRICT, None)
            .is_err()
    );
    assert_eq!(world, before, "denied order issuance must be atomic");
}

#[test]
fn empty_succession_is_valid_but_grants_no_successor_authority() {
    let (mut world, _) = fixture();
    dissolve_source_to_successor(&mut world, vec![], vec![]);
    world
        .enqueue_case(LegalCase::new(
            "no-inherited-authority",
            PersonId(3),
            DISTRICT,
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    let before = world.clone();
    assert!(
        world
            .transition_case("no-inherited-authority", CaseStage::Reported, SUCCESSOR)
            .is_err()
    );
    assert_eq!(world, before, "default empty succession grants no power");
}

#[test]
fn explicitly_selected_execute_scope_allows_the_successor_to_execute_original_order() {
    let (mut world, _) = fixture();
    let order_id = world
        .issue_legal_order(SOURCE, PersonId(3), OrderAction::Custody, DISTRICT, None)
        .unwrap();
    dissolve_source_to_successor(
        &mut world,
        selected_scopes(MIDDLE, &[Competency::ExecuteOrder]),
        selected_scopes(SUCCESSOR, &[Competency::ExecuteOrder]),
    );
    let input = OrderExecutionInput {
        input_id: "successor-executes-original-order".into(),
        order_id,
        target: PersonId(3),
        action: OrderAction::Custody,
        observed_at: Tick::ZERO,
        confirmation: WorldConfirmation::Confirmed,
        source: "host".into(),
        proof: "confirmed".into(),
    };
    assert!(world.execute_legal_order(input, SUCCESSOR).unwrap());
    assert_eq!(world.justice().orders[0].issuer, SOURCE);
    assert_eq!(world.justice().orders[0].executor, Some(SUCCESSOR));
    world.validate().unwrap();
}

#[test]
fn explicitly_selected_issue_scope_allows_successor_but_not_unselected_source() {
    let (mut world, _) = fixture();
    dissolve_source_to_successor(
        &mut world,
        selected_scopes(MIDDLE, &[Competency::IssueOrder]),
        selected_scopes(SUCCESSOR, &[Competency::IssueOrder]),
    );
    let before = world.clone();
    assert!(
        world
            .issue_legal_order(SOURCE, PersonId(3), OrderAction::Custody, DISTRICT, None)
            .is_err()
    );
    assert_eq!(world, before);
    let order = world
        .issue_legal_order(SUCCESSOR, PersonId(3), OrderAction::Custody, DISTRICT, None)
        .unwrap();
    assert_eq!(world.justice().orders.last().unwrap().id, order);
    assert_eq!(world.justice().orders.last().unwrap().issuer, SUCCESSOR);
}

#[test]
fn invalid_authority_successions_are_rejected_atomically() {
    let invalid_sets = [
        vec![AuthorityScope {
            organization: MIDDLE,
            competency: Competency::Investigate,
            jurisdiction: " \t".into(),
        }],
        vec![
            AuthorityScope {
                organization: MIDDLE,
                competency: Competency::Investigate,
                jurisdiction: DISTRICT.into(),
            },
            AuthorityScope {
                organization: MIDDLE,
                competency: Competency::Investigate,
                jurisdiction: DISTRICT.into(),
            },
        ],
        vec![
            AuthorityScope {
                organization: MIDDLE,
                competency: Competency::Prosecute,
                jurisdiction: DISTRICT.into(),
            },
            AuthorityScope {
                organization: MIDDLE,
                competency: Competency::Investigate,
                jurisdiction: DISTRICT.into(),
            },
        ],
        vec![AuthorityScope {
            organization: MIDDLE,
            competency: Competency::Judge,
            jurisdiction: DISTRICT.into(),
        }],
        vec![AuthorityScope {
            organization: MIDDLE,
            competency: Competency::Investigate,
            jurisdiction: "outside-district".into(),
        }],
        vec![AuthorityScope {
            organization: SUCCESSOR,
            competency: Competency::Investigate,
            jurisdiction: DISTRICT.into(),
        }],
    ];

    for scopes in invalid_sets {
        let (mut world, _) = fixture();
        let mut request = LifecycleRequest::merge(SOURCE, MIDDLE, PersonId(2), Tick::ZERO);
        authorize(&mut request, PersonId(1), PersonId(2));
        request.authority_successions = scopes;
        let before = world.clone();
        assert!(world.merge_organizations(request).is_err());
        assert_eq!(
            world, before,
            "invalid scope list must roll back lifecycle state"
        );
    }
}

#[test]
fn a_revoked_scope_cannot_be_retransferred_and_replay_is_atomic() {
    let (mut world, _) = fixture();
    let mut merge = LifecycleRequest::merge(SOURCE, MIDDLE, PersonId(2), Tick::ZERO);
    authorize(&mut merge, PersonId(1), PersonId(2));
    merge.authority_successions = selected_scopes(MIDDLE, &[Competency::Prosecute]);
    world.merge_organizations(merge.clone()).unwrap();
    let after_first_transfer = world.clone();

    assert!(world.merge_organizations(merge).is_err());
    assert_eq!(
        world, after_first_transfer,
        "replayed source transfer must be atomic"
    );

    let mut unauthorized_dissolve =
        LifecycleRequest::dissolve(MIDDLE, SUCCESSOR, PersonId(3), Tick::ZERO);
    authorize(&mut unauthorized_dissolve, PersonId(2), PersonId(3));
    unauthorized_dissolve.authority_successions =
        selected_scopes(SUCCESSOR, &[Competency::Investigate]);
    assert!(world.dissolve_organization(unauthorized_dissolve).is_err());
    assert_eq!(
        world, after_first_transfer,
        "revoked competency cannot be retransferred"
    );
}

#[test]
fn successor_scopes_do_not_gain_a_cross_product_from_an_unrelated_original_grant() {
    let (base, account) = fixture();
    let mut justice = base.justice().clone();
    justice
        .register_authority(AuthorityGrant {
            organization: SUCCESSOR,
            competencies: vec![Competency::Judge],
            jurisdictions: vec!["other-district".into()],
        })
        .unwrap();
    let mut world = World::new(
        base.tick(),
        base.people().clone(),
        base.economy().clone(),
        base.institutions().clone(),
        justice,
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    dissolve_source_to_successor(
        &mut world,
        selected_scopes(MIDDLE, &[Competency::Investigate, Competency::Prosecute]),
        selected_scopes(SUCCESSOR, &[Competency::Investigate, Competency::Prosecute]),
    );

    world
        .bind_legal_account(SUCCESSOR, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    pay_investigation(&mut world, "cross-product", SUCCESSOR);
    world
        .add_case_evidence(
            "cross-product",
            fde_core::justice::Evidence {
                id: "cross-product-proof".into(),
                allegation: "cross-product".into(),
                polarity: fde_core::justice::EvidencePolarity::Inculpatory,
                origin: "test".into(),
                source: None,
                reliability: 90,
                accessible: true,
                admissible: true,
                tick: Tick::ZERO,
            },
        )
        .unwrap();
    world
        .transition_case("cross-product", CaseStage::Accused, SUCCESSOR)
        .unwrap();
    let before = world.clone();
    assert!(
        world
            .transition_case("cross-product", CaseStage::Hearing, SUCCESSOR)
            .is_err(),
        "Judge/other-district must not combine with transferred Investigate/district"
    );
    assert_eq!(world, before);
    assert!(
        world
            .issue_legal_order(SUCCESSOR, PersonId(3), OrderAction::Custody, DISTRICT, None)
            .is_err(),
        "unselected IssueOrder scope must remain unavailable"
    );
    assert_eq!(world, before);
}

#[test]
fn insufficient_successor_cost_rolls_back_case_receipt_ledger_and_authority_metadata() {
    let (mut world, account) = fixture_with_funds(10);
    world
        .bind_legal_account(SOURCE, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    pay_investigation(&mut world, "first-and-only-funded-stage", SOURCE);
    let mut merge = LifecycleRequest::merge(SOURCE, MIDDLE, PersonId(2), Tick::ZERO);
    authorize(&mut merge, PersonId(1), PersonId(2));
    merge.authority_successions =
        selected_scopes(MIDDLE, &[Competency::Investigate, Competency::Prosecute]);
    world.merge_organizations(merge).unwrap();
    world
        .bind_legal_account(MIDDLE, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    world
        .enqueue_case(LegalCase::new(
            "unfunded-successor-stage",
            PersonId(3),
            DISTRICT,
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    world
        .transition_case("unfunded-successor-stage", CaseStage::Reported, MIDDLE)
        .unwrap();
    let before = world.clone();
    assert!(
        world
            .transition_case("unfunded-successor-stage", CaseStage::Investigating, MIDDLE)
            .is_err()
    );
    assert_eq!(
        world, before,
        "failed debit must roll back all legal provenance"
    );
}

#[test]
fn ingress_rejects_erased_succession_and_forged_receipt_provenance() {
    let (mut world, account) = fixture();
    world
        .bind_legal_account(SOURCE, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    pay_investigation(&mut world, "snapshot-receipt", SOURCE);
    let mut merge = LifecycleRequest::merge(SOURCE, MIDDLE, PersonId(2), Tick::ZERO);
    authorize(&mut merge, PersonId(1), PersonId(2));
    merge.authority_successions =
        selected_scopes(MIDDLE, &[Competency::Investigate, Competency::Prosecute]);
    world.merge_organizations(merge).unwrap();
    world.validate().unwrap();
    let valid = serde_json::to_value(&world).unwrap();

    let mut erased = valid.clone();
    erased["lifecycle_journal"] = serde_json::json!([]);
    assert!(serde_json::from_value::<World>(erased).is_err());

    let mut missing_scope = valid.clone();
    missing_scope["lifecycle_journal"][0]["authority_successions"] = serde_json::json!([]);
    assert!(serde_json::from_value::<World>(missing_scope).is_err());

    let mut forged_owner = valid.clone();
    forged_owner["cases"]["cost_receipts"][0]["authority"] = serde_json::json!(MIDDLE.0);
    assert!(serde_json::from_value::<World>(forged_owner).is_err());

    let mut forged_ledger = valid;
    forged_ledger["cases"]["cost_receipts"][0]["ledger_id"] = serde_json::json!(u64::MAX);
    assert!(serde_json::from_value::<World>(forged_ledger).is_err());
}

#[test]
fn schema_v1_without_lifecycle_legal_history_migrates_paid_bindings_and_unexecuted_orders() {
    let (mut world, account) = fixture();
    world
        .bind_legal_account(SOURCE, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    pay_investigation(&mut world, "legacy-paid-case", SOURCE);
    world
        .issue_legal_order(SOURCE, PersonId(3), OrderAction::Custody, DISTRICT, None)
        .unwrap();

    let mut legacy = legacy_v1_snapshot(&world);
    let old_receipt = legacy["cases"]["cost_receipts"][0].clone();
    let old_binding = legacy["cases"]["authority_accounts"][0].clone();
    let receipt_id = old_receipt["ledger_id"].clone();
    let old_ledger = legacy["economy"]["ledger"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == receipt_id)
        .unwrap()
        .clone();
    legacy["schema_version"] = serde_json::json!(1);

    let upgraded: World = serde_json::from_value(legacy).unwrap();
    upgraded.validate().unwrap();
    let upgraded_json = serde_json::to_value(&upgraded).unwrap();
    assert_eq!(upgraded_json["schema_version"], World::SCHEMA_VERSION);
    assert_eq!(
        legacy_receipt_projection(&upgraded_json["cases"]["cost_receipts"][0]),
        old_receipt
    );
    assert_eq!(
        legacy_binding_projection(&upgraded_json["cases"]["authority_accounts"][0]),
        old_binding
    );
    assert_eq!(
        upgraded_json["economy"]["ledger"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["id"] == receipt_id)
            .unwrap(),
        &old_ledger,
        "migration preserves the original ledger record exactly"
    );
    assert_eq!(upgraded.justice().cases, world.justice().cases);
    assert_eq!(upgraded.justice().orders, world.justice().orders);
    let roundtrip =
        serde_json::from_str::<World>(&serde_json::to_string(&upgraded).unwrap()).unwrap();
    assert_eq!(roundtrip, upgraded);
}

#[test]
fn schema_v1_executed_order_migrates_while_preserving_host_confirmation() {
    let (mut world, _) = fixture();
    let order_id = world
        .issue_legal_order(SOURCE, PersonId(3), OrderAction::Custody, DISTRICT, None)
        .unwrap();
    let input = OrderExecutionInput {
        input_id: "legacy-confirmed-order".into(),
        order_id,
        target: PersonId(3),
        action: OrderAction::Custody,
        observed_at: Tick::ZERO,
        confirmation: WorldConfirmation::Confirmed,
        source: "host/game".into(),
        proof: "provider-confirmed".into(),
    };
    assert!(world.execute_legal_order(input.clone(), SOURCE).unwrap());
    let legacy = legacy_v1_snapshot(&world);

    let upgraded: World = serde_json::from_value(legacy).unwrap();
    upgraded.validate().unwrap();
    assert_eq!(
        serde_json::to_value(&upgraded).unwrap()["schema_version"],
        World::SCHEMA_VERSION
    );
    assert_eq!(upgraded.justice().orders, world.justice().orders);
    assert_eq!(
        upgraded.people()[&PersonId(3)].legal_status,
        world.people()[&PersonId(3)].legal_status
    );
    let upgraded_inputs = serde_json::to_value(&upgraded).unwrap()["cases"]["order_inputs"].clone();
    assert_eq!(
        upgraded_inputs["legacy-confirmed-order"]["input"]["proof"],
        "provider-confirmed"
    );
    assert_eq!(
        upgraded_inputs["legacy-confirmed-order"]["input"]["confirmation"],
        "confirmed"
    );
    assert_eq!(
        serde_json::from_str::<World>(&serde_json::to_string(&upgraded).unwrap()).unwrap(),
        upgraded
    );
}

#[test]
fn schema_v1_headless_world_with_lifecycle_journal_migrates_when_no_legal_history_exists() {
    let (mut world, _) = fixture();
    let mut merge = LifecycleRequest::merge(SOURCE, MIDDLE, PersonId(2), Tick::ZERO);
    authorize(&mut merge, PersonId(1), PersonId(2));
    world.merge_organizations(merge).unwrap();
    assert!(world.justice().cases.is_empty());
    assert!(world.justice().orders.is_empty());

    let legacy = legacy_v1_snapshot(&world);
    for field in [
        "max_issued_order_id",
        "case_filing_lengths",
        "justice_effect_length",
        "existing_order_input_ids",
        "existing_internal_group_ids",
        "existing_legal_bindings",
    ] {
        assert!(legacy["lifecycle_journal"][0].get(field).is_none());
    }
    let upgraded: World = serde_json::from_value(legacy).unwrap();
    upgraded.validate().unwrap();
    assert_eq!(
        serde_json::to_value(&upgraded).unwrap()["schema_version"],
        World::SCHEMA_VERSION
    );
    assert_eq!(upgraded.lifecycle_journal(), world.lifecycle_journal());
}

#[test]
fn schema_v1_with_same_tick_legal_history_and_nonempty_lifecycle_journal_is_rejected() {
    let (mut world, account) = fixture();
    world
        .bind_legal_account(SOURCE, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    pay_investigation(&mut world, "ambiguous-legacy-authority", SOURCE);
    let mut merge = LifecycleRequest::merge(SOURCE, MIDDLE, PersonId(2), Tick::ZERO);
    authorize(&mut merge, PersonId(1), PersonId(2));
    world.merge_organizations(merge).unwrap();
    let legacy = legacy_v1_snapshot(&world);
    assert!(serde_json::from_value::<World>(legacy).is_err());
}

#[test]
fn schema_v1_cannot_retain_l2_audit_metadata_and_schema_v2_cannot_erase_it() {
    let (mut world, account) = fixture();
    world
        .bind_legal_account(SOURCE, CaseStage::Investigating, ResourceId(1), account)
        .unwrap();
    pay_investigation(&mut world, "audit-downgrade", SOURCE);

    let mut false_v1 = serde_json::to_value(&world).unwrap();
    false_v1["schema_version"] = serde_json::json!(1);
    assert!(serde_json::from_value::<World>(false_v1).is_err());

    let mut missing_v2_audit = serde_json::to_value(&world).unwrap();
    let cases = missing_v2_audit["cases"].as_object_mut().unwrap();
    for field in ["cost_settlement_audit", "case_authority_uses"] {
        cases.remove(field);
    }
    assert!(serde_json::from_value::<World>(missing_v2_audit).is_err());
}
