//! Departure retires office entitlements, not legal proceedings or custody.
use std::collections::BTreeMap;

use fde_core::{
    economy::Economy,
    institutions::{
        Eligibility, GovernancePolicy, Institutions, Office, Organization,
        RestorationConflictPolicy,
    },
    justice::{
        AuthorityGrant, CaseStage, Competency, Evidence, EvidencePolarity, Finding, Justice,
        LegalCase, LegalProfile,
    },
    people::{ActionTemplateConfig, DecisionConfig, Individual, LegalStatus},
    resources::Catalogue,
    world::{DepartureInput, LifeChange, StatusObservation, World},
};
use fde_types::{OfficeId, OrganizationId, PersonId, Tick};

const COURT: OrganizationId = OrganizationId(7);
const SUBJECT: PersonId = PersonId(1);
const CASE: &str = "departure-case";

fn readback(world: &World) {
    world.validate().unwrap();
    assert_eq!(
        serde_json::from_str::<World>(&serde_json::to_string(world).unwrap()).unwrap(),
        *world
    );
    assert_eq!(
        serde_json::from_str::<Economy>(&serde_json::to_string(world.economy()).unwrap()).unwrap(),
        *world.economy()
    );
}

fn status(world: &mut World, change: LifeChange, id: &str) {
    world
        .apply_status(StatusObservation {
            input_id: id.into(),
            subject: SUBJECT,
            observed_at: world.tick(),
            change,
            source: "host".into(),
            proof: format!("confirmed:{id}"),
        })
        .unwrap();
}

fn hearing() -> World {
    hearing_with_other_office(false)
}

fn hearing_with_other_office(other: bool) -> World {
    let mut org = Organization::new(
        COURT,
        "Court",
        GovernancePolicy::Hierarchical {
            office: OfficeId(1),
        },
    )
    .unwrap();
    org.capacities = vec![("legal_staff".into(), 1)];
    let mut people = BTreeMap::new();
    for id in [SUBJECT, PersonId(2)] {
        org.add_member(id, Tick::ZERO).unwrap();
        let mut person = Individual::new(id, format!("Person {}", id.0));
        person.relations.membership = Some(COURT);
        people.insert(id, person);
    }
    if other {
        org.add_member(PersonId(3), Tick::ZERO).unwrap();
        let mut person = Individual::new(PersonId(3), "Other legal staff");
        person.relations.membership = Some(COURT);
        people.insert(person.id, person);
        org.define_office(Office::new(OfficeId(2), "Unrelated office", 1, vec![]))
            .unwrap();
        org.assign(
            OfficeId(2),
            &Eligibility {
                person: PersonId(2),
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
    }
    org.define_office(Office::new(OfficeId(1), "Judge", 1, vec![]))
        .unwrap();
    org.assign(
        OfficeId(1),
        &Eligibility {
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
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: COURT,
            competencies: vec![
                Competency::Investigate,
                Competency::Prosecute,
                Competency::Judge,
                Competency::Appeal,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        people,
        Economy::new(Catalogue::new(1)),
        Institutions::new([org]).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    status(&mut world, LifeChange::Detained, "detain");
    world
        .enqueue_case(LegalCase::new(
            CASE,
            SUBJECT,
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    world
        .associate_case_offices(CASE, COURT, &[OfficeId(1)])
        .unwrap();
    world
        .transition_case(CASE, CaseStage::Reported, COURT)
        .unwrap();
    world
        .transition_case(CASE, CaseStage::Investigating, COURT)
        .unwrap();
    world
        .add_case_evidence(
            CASE,
            Evidence {
                id: "proof".into(),
                allegation: CASE.into(),
                polarity: EvidencePolarity::Inculpatory,
                origin: "host-record".into(),
                source: None,
                reliability: 90,
                accessible: true,
                admissible: true,
                tick: Tick::ZERO,
            },
        )
        .unwrap();
    world
        .transition_case(CASE, CaseStage::Accused, COURT)
        .unwrap();
    world
        .transition_case(CASE, CaseStage::Hearing, COURT)
        .unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    assert!(
        world.institutions().organizations[&COURT].offices[0]
            .titular
            .iter()
            .any(|a| a.person == SUBJECT && a.suspended && a.end.is_none())
    );
    assert!(
        world.institutions().organizations[&COURT].offices[0]
            .acting
            .iter()
            .any(|a| a.end.is_none())
    );
    readback(&world);
    world
}

fn depart(world: &mut World) {
    world
        .record_departure(DepartureInput {
            input_id: "leave-court".into(),
            subject: SUBJECT,
            organization: COURT,
            observed_at: world.tick(),
            source: "host".into(),
            proof: "confirmed-departure".into(),
        })
        .expect("a living detained member with a genuine suspended case entitlement may depart");
    assert!(matches!(
        world.people()[&SUBJECT].legal_status,
        LegalStatus::Detained { .. }
    ));
    assert_departed(world);
    readback(world);
}

fn assert_departed(world: &World) {
    assert_eq!(world.people()[&SUBJECT].relations.membership, None);
    let org = &world.institutions().organizations[&COURT];
    assert!(
        org.members
            .iter()
            .filter(|m| m.person == SUBJECT)
            .all(|m| m.left.is_some())
    );
    assert!(
        org.offices[0]
            .titular
            .iter()
            .chain(&org.offices[0].acting)
            .filter(|a| a.person == SUBJECT)
            .all(|a| a.end.is_some())
    );
    assert_ne!(org.active_holder(OfficeId(1)), Some(SUBJECT));
}

fn release(world: &mut World) {
    world.set_tick(Tick::new(2)).unwrap();
    status(world, LifeChange::Released, "release");
}

fn innocent_appeal(world: &mut World) {
    world.set_tick(Tick::new(3)).unwrap();
    world
        .transition_case(CASE, CaseStage::Appeal, COURT)
        .unwrap();
    world.set_tick(Tick::new(5)).unwrap();
    world
        .transition_case(CASE, CaseStage::Hearing, COURT)
        .unwrap();
    world.set_tick(Tick::new(6)).unwrap();
    world
        .record_case_finding(CASE, COURT, Finding::Innocent)
        .unwrap();
    assert!(world.justice().appeal_restoration_receipt(CASE).is_ok());
}

fn completed_restorations(world: &World) -> Vec<String> {
    world
        .justice()
        .history
        .iter()
        .filter(|e| e.starts_with("world_restoration_completed:"))
        .cloned()
        .collect()
}

#[test]
fn nondeparted_initial_innocence_and_appeal_restore_through_real_legal_apis() {
    let mut initial = hearing();
    initial
        .record_case_finding(CASE, COURT, Finding::Innocent)
        .unwrap();
    readback(&initial);
    release(&mut initial);
    assert_eq!(
        initial.institutions().organizations[&COURT].active_holder(OfficeId(1)),
        Some(SUBJECT)
    );
    assert_eq!(completed_restorations(&initial).len(), 1);
    readback(&initial);

    let mut appeal = hearing();
    appeal
        .record_case_finding(CASE, COURT, Finding::Guilty)
        .unwrap();
    release(&mut appeal);
    innocent_appeal(&mut appeal);
    appeal
        .restore_case_after_appeal(CASE, RestorationConflictPolicy::DenyIfCardinalityExceeded)
        .unwrap();
    assert_eq!(
        appeal.institutions().organizations[&COURT].active_holder(OfficeId(1)),
        Some(SUBJECT)
    );
    readback(&appeal);
}

fn finding_after_suspended_departure(finding: Finding) {
    let mut world = hearing();
    depart(&mut world);
    world
        .record_case_finding(CASE, COURT, finding)
        .expect("departure must not block a later lawful finding");
    assert_departed(&world);
    readback(&world);
    release(&mut world);
    assert_departed(&world);
    assert!(completed_restorations(&world).is_empty());
    readback(&world);
}

#[test]
fn suspended_departure_allows_later_guilty_finding_without_resurrection() {
    finding_after_suspended_departure(Finding::Guilty);
}

#[test]
fn suspended_departure_allows_later_innocent_finding_without_resurrection() {
    finding_after_suspended_departure(Finding::Innocent);
}

#[test]
fn pending_innocence_departure_then_release_does_not_fake_a_completed_restoration() {
    let mut world = hearing();
    world
        .record_case_finding(CASE, COURT, Finding::Innocent)
        .unwrap();
    readback(&world);
    let completed = completed_restorations(&world);
    assert!(completed.is_empty());
    depart(&mut world);
    assert_eq!(completed_restorations(&world), completed);
    release(&mut world);
    assert_departed(&world);
    assert_eq!(completed_restorations(&world), completed);
    readback(&world);
}

#[test]
fn guilty_departure_allows_innocent_appeal_but_explicit_title_restoration_is_atomic_denial() {
    let mut world = hearing();
    world
        .record_case_finding(CASE, COURT, Finding::Guilty)
        .unwrap();
    readback(&world);
    depart(&mut world);
    release(&mut world);
    innocent_appeal(&mut world);
    assert_departed(&world);
    readback(&world);
    let before = world.clone();
    assert!(
        world
            .restore_case_after_appeal(CASE, RestorationConflictPolicy::DenyIfCardinalityExceeded)
            .is_err()
    );
    assert_eq!(
        world, before,
        "retired appeal entitlement must be rejected without any mutation"
    );
    readback(&world);
}

#[test]
fn initial_and_appeal_restorations_remain_historical_after_exact_restored_tenure_departs() {
    for appeal in [false, true] {
        let mut world = hearing();
        world
            .record_case_finding(
                CASE,
                COURT,
                if appeal {
                    Finding::Guilty
                } else {
                    Finding::Innocent
                },
            )
            .unwrap();
        release(&mut world);
        if appeal {
            innocent_appeal(&mut world);
            world
                .restore_case_after_appeal(
                    CASE,
                    RestorationConflictPolicy::DenyIfCardinalityExceeded,
                )
                .unwrap();
        }
        readback(&world);
        let before = serde_json::to_value(&world).unwrap();
        let old_restoration = before["cases"]["assignments"][0]["restoration"].clone();
        assert_eq!(before["cases"]["assignments"][0]["state"], "restored");
        let completed = completed_restorations(&world);
        world
            .record_departure(DepartureInput {
                input_id: "restored-tenure-leave".into(),
                subject: SUBJECT,
                organization: COURT,
                observed_at: world.tick(),
                source: "host".into(),
                proof: "confirmed".into(),
            })
            .unwrap();
        assert_departed(&world);
        let after = serde_json::to_value(&world).unwrap();
        assert_eq!(after["cases"]["assignments"][0]["state"], "restored");
        assert_eq!(
            after["cases"]["assignments"][0]["restoration"],
            old_restoration
        );
        assert!(after["cases"]["assignments"][0]["retirement"].is_object());
        assert_eq!(completed_restorations(&world), completed);
        readback(&world);
        let before = world.clone();
        assert_eq!(
            world.restore_case_after_appeal(
                CASE,
                RestorationConflictPolicy::DenyIfCardinalityExceeded
            ),
            Err(fde_core::world::WorldError::InvalidCase)
        );
        assert_eq!(world, before);
    }
}

#[test]
fn retirement_and_pending_closure_cannot_be_erased_or_disguised_as_completed() {
    let mut world = hearing();
    world
        .record_case_finding(CASE, COURT, Finding::Innocent)
        .unwrap();
    depart(&mut world);
    let original = serde_json::to_value(&world).unwrap();
    assert_eq!(
        original["departure_journal"]["receipts"][0]["retired_case_links"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        original["departure_journal"]["receipts"][0]["retired_pending"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    for kind in 0..3 {
        let mut forged = original.clone();
        match kind {
            0 => {
                forged["cases"]["assignments"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("retirement");
            }
            1 => forged["justice"]["history"]
                .as_array_mut()
                .unwrap()
                .retain(|e| {
                    !e.as_str()
                        .unwrap()
                        .starts_with("world_restoration_retired:")
                }),
            _ => {
                let input = "release-that-did-not-restore";
                forged["justice"]["history"].as_array_mut().unwrap().push(serde_json::json!(format!("world_restoration_completed:{}", serde_json::to_string(&(serde_json::json!({"case_id": CASE, "effect_index": original["cases"]["retired_pending"][0]["key"]["effect_index"]}), input, world.tick())).unwrap())));
            }
        }
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "retirement forgery {kind}"
        );
    }
    release(&mut world);
    assert_departed(&world);
    readback(&world);
}

#[test]
fn departure_retirement_does_not_remove_another_persons_suspended_office_or_restoration() {
    let mut world = hearing_with_other_office(true);
    depart(&mut world);
    world
        .record_case_finding(CASE, COURT, Finding::Guilty)
        .unwrap();
    world
        .apply_status(StatusObservation {
            input_id: "other-detain".into(),
            subject: PersonId(2),
            observed_at: world.tick(),
            change: LifeChange::Detained,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    let other = "other-case";
    world
        .enqueue_case(LegalCase::new(
            other,
            PersonId(2),
            "district",
            CaseStage::Observed,
            world.tick(),
        ))
        .unwrap();
    world
        .associate_case_offices(other, COURT, &[OfficeId(2)])
        .unwrap();
    for stage in [CaseStage::Reported, CaseStage::Investigating] {
        world.transition_case(other, stage, COURT).unwrap();
    }
    world
        .add_case_evidence(
            other,
            Evidence {
                id: "other-proof".into(),
                allegation: other.into(),
                polarity: EvidencePolarity::Inculpatory,
                origin: "record".into(),
                source: None,
                reliability: 90,
                accessible: true,
                admissible: true,
                tick: world.tick(),
            },
        )
        .unwrap();
    for stage in [CaseStage::Accused, CaseStage::Hearing] {
        world.transition_case(other, stage, COURT).unwrap();
    }
    world.set_tick(Tick::new(2)).unwrap();
    world
        .record_case_finding(other, COURT, Finding::Innocent)
        .unwrap();
    readback(&world);
    assert!(
        world.institutions().organizations[&COURT]
            .offices
            .iter()
            .find(|o| o.id == OfficeId(2))
            .unwrap()
            .titular
            .iter()
            .any(|a| a.person == PersonId(2) && a.suspended && a.end.is_none())
    );
    world.set_tick(Tick::new(3)).unwrap();
    world
        .apply_status(StatusObservation {
            input_id: "other-release".into(),
            subject: PersonId(2),
            observed_at: world.tick(),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    assert_eq!(
        world.institutions().organizations[&COURT].active_holder(OfficeId(2)),
        Some(PersonId(2))
    );
    assert_departed(&world);
    assert_eq!(completed_restorations(&world).len(), 1);
    assert!(completed_restorations(&world)[0].contains(other));
    readback(&world);
}

#[test]
fn new_association_cannot_be_coherently_resealed_as_a_legacy_bootstrap_link() {
    let mut world = hearing();
    depart(&mut world);
    let original = serde_json::to_value(&world).unwrap();
    let mut forged = original.clone();
    let association = original["cases"]["assignments"][0]["association_history_index"]
        .as_u64()
        .unwrap() as usize;
    forged["cases"]["assignments"][0]
        .as_object_mut()
        .unwrap()
        .remove("association_history_index");
    forged["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .remove(association);
    let field = format!(",\"association_history_index\":{association}");
    let audit = forged["justice"]["history"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| {
            e.as_str()
                .unwrap()
                .starts_with("world_case_office_associated:")
        })
        .unwrap();
    assert!(audit.as_str().unwrap().contains(&field));
    *audit = serde_json::json!(audit.as_str().unwrap().replace(&field, ""));
    let mut receipt: fde_core::world::DepartureReceipt =
        serde_json::from_value(forged["departure_journal"]["receipts"][0].clone()).unwrap();
    assert!(receipt.phase_history_index > association);
    receipt.phase_history_index -= 1;
    forged["departure_journal"]["receipts"][0] = serde_json::to_value(&receipt).unwrap();
    forged["institutions"]["history"][receipt.phase_history_index] = serde_json::json!(format!(
        "world_departure_phase:{}",
        serde_json::to_string(&receipt).unwrap()
    ));
    assert_eq!(forged["economy"], original["economy"]);
    serde_json::from_value::<Institutions>(forged["institutions"].clone()).unwrap();
    serde_json::from_value::<Justice>(forged["justice"].clone()).unwrap();
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "post-bootstrap association evidence cannot silently become legacy after all other markers are resealed"
    );
}

#[test]
fn association_requires_the_exact_tenure_to_be_suspended_at_its_shared_history_phase() {
    let world = hearing();
    readback(&world);
    let original = serde_json::to_value(&world).unwrap();
    let mut forged = original.clone();
    let association = original["cases"]["assignments"][0]["association_history_index"]
        .as_u64()
        .unwrap() as usize;
    let detention = original["institutions"]["history"]
        .as_array()
        .unwrap()
        .iter()
        .position(|e| e.as_str().unwrap().starts_with("world_status_phase:"))
        .unwrap();
    assert!(detention < association);
    forged["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .swap(detention, association);
    forged["cases"]["assignments"][0]["association_history_index"] = serde_json::json!(detention);
    let field = format!("\"association_history_index\":{association}");
    let replacement = format!("\"association_history_index\":{detention}");
    let marker = original["institutions"]["history"][association]
        .as_str()
        .unwrap()
        .replace(&field, &replacement);
    forged["institutions"]["history"][detention] = serde_json::json!(marker);
    let audit = forged["justice"]["history"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| {
            e.as_str()
                .unwrap()
                .starts_with("world_case_office_associated:")
        })
        .unwrap();
    *audit = serde_json::json!(marker);
    serde_json::from_value::<Institutions>(forged["institutions"].clone()).unwrap();
    serde_json::from_value::<Justice>(forged["justice"].clone()).unwrap();
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "a later suspension cannot authorize an earlier association"
    );
}

#[test]
fn legacy_phase_absence_preserves_exact_shared_marker_and_present_phase_strictness() {
    let world = hearing();
    let original = serde_json::to_value(&world).unwrap();
    let phase = original["cases"]["assignments"][0]["association_history_index"]
        .as_u64()
        .unwrap() as usize;
    let mut legacy = original.clone();
    legacy["cases"]["assignments"][0]
        .as_object_mut()
        .unwrap()
        .remove("association_phase");
    for event in legacy["justice"]["history"].as_array_mut().unwrap() {
        if let Some(payload) = event
            .as_str()
            .and_then(|event| event.strip_prefix("world_case_office_associated:"))
        {
            let mut key: serde_json::Value = serde_json::from_str(payload).unwrap();
            key.as_object_mut().unwrap().remove("association_phase");
            *event = serde_json::json!(format!(
                "world_case_office_associated:{}",
                serde_json::to_string(&key).unwrap()
            ));
        }
    }
    let loaded: World = serde_json::from_value(legacy.clone()).unwrap();
    readback(&loaded);
    assert!(
        serde_json::to_value(&loaded).unwrap()["cases"]["assignments"][0]
            .get("association_phase")
            .is_none()
    );
    for kind in 0..4 {
        let mut forged = if kind == 3 {
            original.clone()
        } else {
            legacy.clone()
        };
        let marker = forged["institutions"]["history"][phase].as_str().unwrap();
        match kind {
            0 => forged["institutions"]["history"][phase] = serde_json::json!(format!("{marker} ")),
            1 => {
                assert!(marker.contains("\"started\":0"));
                forged["institutions"]["history"][phase] =
                    serde_json::json!(marker.replace("\"started\":0", "\"started\":1"));
            }
            2 => forged["institutions"]["history"][phase] = serde_json::json!("erased-marker"),
            _ => {
                // A present phase cannot borrow the legacy omission rule.
                let start = marker.find(",\"association_phase\":{").unwrap();
                let end = start + marker[start..].find('}').unwrap() + 1;
                forged["institutions"]["history"][phase] =
                    serde_json::json!(format!("{}{}", &marker[..start], &marker[end..]));
            }
        }
        assert_eq!(forged["economy"], original["economy"]);
        serde_json::from_value::<Institutions>(forged["institutions"].clone()).unwrap();
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "marker forgery {kind}"
        );
    }
}

/// A seat held even in custody is outside what a court decides, like the
/// suspension before it: whoever leads a gang can be convicted, and it is the
/// gang that keeps them or not.
#[test]
fn a_finding_leaves_a_seat_held_even_in_custody_as_it_is() {
    use fde_core::world::{FoundInput, FoundOffice};
    for finding in [Finding::Guilty, Finding::Innocent] {
        for free in [false, true] {
            let mut world = hearing_with_other_office(true);
            depart(&mut world);
            let other = PersonId(3);
            world
                .record_departure(DepartureInput {
                    input_id: "other-leaves".into(),
                    subject: other,
                    organization: COURT,
                    observed_at: world.tick(),
                    source: "host".into(),
                    proof: "confirmed-departure".into(),
                })
                .unwrap();
            if free {
                status(&mut world, LifeChange::Released, "freed");
            }
            let ring = world
                .found_organization(FoundInput {
                    dynamic: false,
                    input_id: "found:ring".into(),
                    observed_at: world.tick(),
                    source: "host".into(),
                    proof: "rule".into(),
                    name: "Ring".into(),
                    founders: vec![SUBJECT, other],
                    rivals: vec![],
                    offices: vec![FoundOffice {
                        name: "leader".into(),
                        holder: SUBJECT,
                        held_in_custody: true,
                    }],
                })
                .unwrap()
                .organization;
            let seats = |world: &World| world.institutions().organizations[&ring].offices.clone();
            let before = seats(&world);
            world
                .record_case_finding(CASE, COURT, finding)
                .expect("whoever leads a ring can be judged");
            assert_eq!(
                world.justice().cases[CASE].stage,
                if finding == Finding::Guilty {
                    CaseStage::Convicted
                } else {
                    CaseStage::Acquitted
                }
            );
            assert_eq!(seats(&world), before);
            readback(&world);
        }
    }
}
