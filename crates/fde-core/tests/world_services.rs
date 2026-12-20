use std::collections::BTreeMap;

use fde_core::{
    assets::{AssetDescription, AssetId},
    economy::{AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, LifecycleMode, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionKind, ActionTemplate, ActionTemplateConfig, ActivityInterruptionReason,
        DecisionConfig, Individual, Need, NeedRelief,
    },
    resources::Catalogue,
    world::{
        ActionBinding, ActorBinding, AssetRole, CurrentPosition, LifeChange, LifecycleRequest,
        OperationalConfig, RelocationObservation, RouteAvailability, RouteObservation,
        ServiceBinding, ServiceCapacity, ServiceDefinition, ServiceId, ServiceStaffing,
        StatusObservation, World,
    },
};
use fde_types::{LocationId, OrganizationId, PersonId, Tick};

fn fixture() -> World {
    fixture_with(
        2,
        ServiceCapacity {
            concurrent: 1,
            per_tick: 1,
        },
    )
}

fn fixture_with(duration: u32, capacity: ServiceCapacity) -> World {
    fixture_configured(
        duration,
        capacity,
        ServiceStaffing {
            minimum: 1,
            eligible_staff: vec![PersonId(2), PersonId(3)],
        },
        true,
    )
}

#[test]
fn explicit_cancel_of_suspended_service_is_audited_and_releases_person() {
    let mut world = fixture();
    world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_status(StatusObservation {
            input_id: "detain-cancel".into(),
            subject: PersonId(1),
            observed_at: Tick::new(1),
            change: LifeChange::Detained,
            source: "test".into(),
            proof: "proof".into(),
        })
        .unwrap();
    assert!(world.cancel_suspended_action(PersonId(1)).unwrap());
    assert!(!world.cancel_suspended_action(PersonId(1)).unwrap());
    assert!(world.resume_action(PersonId(1)).is_err());
    let event = serde_json::to_value(&world).unwrap();
    assert_eq!(
        event["service_store"]["events"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["kind"],
        "cancelled"
    );
    world.set_tick(Tick::new(2)).unwrap();
    world
        .apply_status(StatusObservation {
            input_id: "release-cancel".into(),
            subject: PersonId(1),
            observed_at: Tick::new(2),
            change: LifeChange::Released,
            source: "test".into(),
            proof: "proof".into(),
        })
        .unwrap();
    assert!(world.start_action(PersonId(1), 10).is_ok());
}

#[test]
fn cancellation_does_not_allow_same_tick_intent_id_reuse() {
    let mut world = fixture_with(
        2,
        ServiceCapacity {
            concurrent: 2,
            per_tick: 2,
        },
    );
    let started = world.start_action(PersonId(1), 10).unwrap();
    world
        .apply_relocation(RelocationObservation {
            input_id: "away-now".into(),
            subject: PersonId(1),
            observed_at: Tick::ZERO,
            position: CurrentPosition::Unknown,
            source: "host".into(),
            proof: "left".into(),
        })
        .unwrap();
    assert!(world.cancel_suspended_action(PersonId(1)).unwrap());
    world
        .apply_relocation(RelocationObservation {
            input_id: "back-now".into(),
            subject: PersonId(1),
            observed_at: Tick::ZERO,
            position: CurrentPosition::KnownAt(LocationId(9)),
            source: "host".into(),
            proof: "returned".into(),
        })
        .unwrap();
    assert!(world.start_action(PersonId(1), 10).is_err());
    world.set_tick(Tick::new(1)).unwrap();
    assert_ne!(
        world.start_action(PersonId(1), 10).unwrap().intent_id,
        started.intent_id
    );
}

#[test]
fn authoritative_relocation_suspends_service_and_preserves_intent() {
    let mut world = fixture();
    let started = world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    assert!(
        world
            .apply_relocation(RelocationObservation {
                input_id: "actor-left".into(),
                subject: PersonId(1),
                observed_at: Tick::new(1),
                position: CurrentPosition::Unknown,
                source: "host".into(),
                proof: "relocation".into(),
            })
            .is_ok()
    );
    assert!(world.people()[&PersonId(1)].activity.is_none());
    assert_eq!(
        world.people()[&PersonId(1)]
            .suspended_activity
            .as_ref()
            .unwrap()
            .reason,
        ActivityInterruptionReason::ServiceUnavailable
    );
    assert_eq!(
        world.resume_action(PersonId(1)).unwrap_err(),
        fde_core::world::WorldError::InfeasibleAction
    );
    assert_eq!(
        serde_json::to_value(&world).unwrap()["service_store"]["claims"]["1"]["intent_id"],
        serde_json::to_value(started.intent_id).unwrap()
    );
}

#[test]
fn resumes_consume_the_service_per_tick_quota() {
    let mut world = fixture_configured(
        2,
        ServiceCapacity {
            concurrent: 2,
            per_tick: 1,
        },
        ServiceStaffing {
            minimum: 0,
            eligible_staff: vec![],
        },
        true,
    );
    let first = world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    let second = world.start_action(PersonId(3), 10).unwrap();
    for (input, person) in [("d1", PersonId(1)), ("d3", PersonId(3))] {
        world
            .apply_status(StatusObservation {
                input_id: input.into(),
                subject: person,
                observed_at: Tick::new(1),
                change: LifeChange::Detained,
                source: "host".into(),
                proof: "custody".into(),
            })
            .unwrap();
    }
    world.set_tick(Tick::new(2)).unwrap();
    for (input, person) in [("r1", PersonId(1)), ("r3", PersonId(3))] {
        world
            .apply_status(StatusObservation {
                input_id: input.into(),
                subject: person,
                observed_at: Tick::new(2),
                change: LifeChange::Released,
                source: "host".into(),
                proof: "release".into(),
            })
            .unwrap();
    }
    assert_eq!(
        world.resume_action(PersonId(1)).unwrap().intent_id,
        first.intent_id
    );
    let before = serde_json::to_value(&world).unwrap();
    assert!(world.resume_action(PersonId(3)).is_err());
    assert_eq!(serde_json::to_value(&world).unwrap(), before);
    world.set_tick(Tick::new(3)).unwrap();
    assert_eq!(
        world.resume_action(PersonId(3)).unwrap().intent_id,
        second.intent_id
    );
    world.validate().unwrap();
    let mut forged = serde_json::to_value(&world).unwrap();
    let uses = forged["service_store"]["tick_use"].as_array_mut().unwrap();
    let current = uses.iter_mut().find(|entry| entry["tick"] == 2).unwrap();
    current["used"] = serde_json::json!(2);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn ingress_rejects_nonphysical_service_action_templates() {
    let world = fixture();
    let mut forged = serde_json::to_value(&world).unwrap();
    forged["actions"]["templates"][0]["requires_freedom"] = serde_json::json!(false);
    for snapshot in forged["rules_history"].as_array_mut().unwrap() {
        snapshot["actions"]["templates"][0]["requires_freedom"] = serde_json::json!(false);
    }
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn relocated_staff_suspends_claim_but_same_site_observation_does_not() {
    let mut world = fixture();
    world.start_action(PersonId(1), 10).unwrap();
    assert!(
        world
            .apply_relocation(RelocationObservation {
                input_id: "staff-same-site".into(),
                subject: PersonId(2),
                observed_at: Tick::ZERO,
                position: CurrentPosition::KnownAt(LocationId(9)),
                source: "host".into(),
                proof: "same".into(),
            })
            .unwrap()
    );
    assert!(world.people()[&PersonId(1)].activity.is_some());
    assert!(
        world
            .apply_relocation(RelocationObservation {
                input_id: "staff-left".into(),
                subject: PersonId(2),
                observed_at: Tick::ZERO,
                position: CurrentPosition::Unknown,
                source: "host".into(),
                proof: "left".into(),
            })
            .unwrap()
    );
    assert!(world.people()[&PersonId(1)].activity.is_none());
    assert_eq!(
        world.people()[&PersonId(1)]
            .suspended_activity
            .as_ref()
            .unwrap()
            .reason,
        ActivityInterruptionReason::ServiceUnavailable
    );
    assert!(
        !world
            .apply_relocation(RelocationObservation {
                input_id: "staff-left".into(),
                subject: PersonId(2),
                observed_at: Tick::ZERO,
                position: CurrentPosition::Unknown,
                source: "host".into(),
                proof: "left".into(),
            })
            .unwrap()
    );
}

#[test]
fn active_service_staff_cannot_begin_logical_travel() {
    let mut world = fixture();
    world.start_action(PersonId(1), 10).unwrap();
    assert!(
        world
            .apply_route_observation(RouteObservation {
                input_id: "route".into(),
                route_id: "out".into(),
                from: LocationId(9),
                to: LocationId(10),
                path: vec![LocationId(9), LocationId(10)],
                duration: 1,
                costs: vec![],
                fees: vec![],
                status: RouteAvailability::Open,
                schema_version: 1,
                observed_at: Tick::ZERO,
                expires_at: Tick::new(10),
                source: "host".into(),
                proof: "route".into(),
            })
            .unwrap()
    );
    let before = world.clone();
    assert_eq!(
        world.start_travel(PersonId(2), "out").unwrap_err(),
        fde_core::world::WorldError::Busy
    );
    assert_eq!(world, before);
}

#[test]
fn all_staff_loss_can_be_explicitly_cancelled_without_settlement() {
    let mut world = fixture();
    let start = world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    for (input, person) in [("staff2-dead", PersonId(2)), ("staff3-dead", PersonId(3))] {
        world
            .apply_status(StatusObservation {
                input_id: input.into(),
                subject: person,
                observed_at: Tick::new(1),
                change: LifeChange::Dead,
                source: "host".into(),
                proof: "dead".into(),
            })
            .unwrap();
    }
    assert!(world.people()[&PersonId(1)].suspended_activity.is_some());
    assert!(world.cancel_suspended_action(PersonId(1)).unwrap());
    world.validate().unwrap();
    let restored: World = serde_json::from_str(&serde_json::to_string(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
    assert!(
        world
            .receipts()
            .iter()
            .all(|receipt| receipt.intent.intent_id != start.intent_id)
    );
}

fn fixture_configured(
    duration: u32,
    capacity: ServiceCapacity,
    staffing: ServiceStaffing,
    requires_freedom: bool,
) -> World {
    let organization = OrganizationId(1);
    let actor = PersonId(1);
    let staff = PersonId(2);
    let competitor = PersonId(3);
    let site = LocationId(9);
    let mut economy = Economy::new(Catalogue::new(1));
    let wallet = economy
        .create_account_at(
            AccountOwner::Person(actor),
            Some(fde_core::economy::StockLocation(site.0)),
            Tick::ZERO,
            "fixture",
        )
        .unwrap();
    let staff_wallet = economy
        .create_account_at(
            AccountOwner::Person(staff),
            Some(fde_core::economy::StockLocation(site.0)),
            Tick::ZERO,
            "fixture",
        )
        .unwrap();
    let competitor_wallet = economy
        .create_account_at(
            AccountOwner::Person(competitor),
            Some(fde_core::economy::StockLocation(site.0)),
            Tick::ZERO,
            "fixture",
        )
        .unwrap();
    let facility = AssetId::new("clinic").unwrap();
    let mut assets = fde_core::assets::AssetRegistry::new();
    assets
        .declare_asset(
            facility.clone(),
            organization,
            Some(site),
            AssetDescription {
                type_name: "facility".into(),
                metadata: serde_json::json!({"facility_kind":"clinic"}),
            },
            Tick::ZERO,
            "scenario",
            0,
        )
        .unwrap();
    let mut clinic = Organization::new(
        organization,
        "Clinic",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    clinic.set_lifecycle_mode(LifecycleMode::Dynamic);
    clinic.capacities = vec![("operating".into(), 1)];
    clinic.add_member(actor, Tick::ZERO).unwrap();
    let mut successor = Organization::new(
        OrganizationId(2),
        "Successor",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    successor.set_lifecycle_mode(LifecycleMode::Dynamic);
    successor.capacities = vec![("operating".into(), 1)];
    successor.add_member(staff, Tick::ZERO).unwrap();
    let institutions = Institutions::new([clinic, successor]).unwrap();
    let mut actor_person = Individual::new(actor, "Actor");
    actor_person.relations.membership = Some(organization);
    let mut staff_person = Individual::new(staff, "Staff");
    staff_person.relations.membership = Some(OrganizationId(2));
    let mut world = World::new_with_assets(
        Tick::ZERO,
        BTreeMap::from([
            (actor, actor_person),
            (staff, staff_person),
            (competitor, Individual::new(competitor, "Competitor")),
        ]),
        economy,
        institutions,
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![ActionTemplate {
                action_id: 10,
                kind: ActionKind::SeekSafety,
                relief: NeedRelief::one(Need::Safety, 10),
                costs: vec![],
                payouts: vec![],
                duration,
                economic_value: 0,
                affinity: 0,
                perceived_risk: 0,
                principle_penalty: 0,
                requires_freedom,
                required_capabilities: vec![],
                required_skill: None,
                belief_subject: None,
            }],
        },
        DecisionConfig::default(),
        assets,
    )
    .unwrap();
    world = world
        .with_bootstrap_bindings(
            vec![
                ActorBinding {
                    person: actor,
                    account: wallet,
                    capabilities: vec![],
                    skills: BTreeMap::new(),
                    location: Some(site),
                },
                ActorBinding {
                    person: competitor,
                    account: competitor_wallet,
                    capabilities: vec![],
                    skills: BTreeMap::new(),
                    location: Some(site),
                },
                ActorBinding {
                    person: staff,
                    account: staff_wallet,
                    capabilities: vec![],
                    skills: BTreeMap::new(),
                    location: Some(site),
                },
            ],
            vec![
                ActionBinding {
                    actor,
                    action_id: 10,
                    cost_destinations: vec![],
                    provisions: vec![],
                    payout_accounts: vec![],
                },
                ActionBinding {
                    actor: competitor,
                    action_id: 10,
                    cost_destinations: vec![],
                    provisions: vec![],
                    payout_accounts: vec![],
                },
                ActionBinding {
                    actor: staff,
                    action_id: 10,
                    cost_destinations: vec![],
                    provisions: vec![],
                    payout_accounts: vec![],
                },
            ],
        )
        .unwrap();
    world
        .configure_operations(OperationalConfig {
            templates: vec![],
            asset_roles: vec![(facility.clone(), AssetRole::Facility, capacity.concurrent)],
            schedule_slots: vec![],
        })
        .unwrap();
    assert!(
        serde_json::to_value(&world)
            .unwrap()
            .get("service_store")
            .is_none()
    );
    let services = vec![ServiceDefinition {
        version: 1,
        id: ServiceId(1),
        facility,
        owner: organization,
        site,
        allowed_action_ids: vec![10],
        allowed_action_kinds: vec![ActionKind::SeekSafety],
        capacity,
        staffing,
    }];
    let bindings = vec![
        ServiceBinding {
            version: 1,
            actor,
            action_id: 10,
            service_id: ServiceId(1),
        },
        ServiceBinding {
            version: 1,
            actor: competitor,
            action_id: 10,
            service_id: ServiceId(1),
        },
    ];
    world = world.with_bootstrap_services(services, bindings).unwrap();
    for (input_id, subject) in [
        ("actor", actor),
        ("staff", staff),
        ("competitor", competitor),
    ] {
        world
            .apply_relocation(RelocationObservation {
                input_id: input_id.into(),
                subject,
                observed_at: Tick::ZERO,
                position: CurrentPosition::KnownAt(site),
                source: "scenario".into(),
                proof: "fixture".into(),
            })
            .unwrap();
    }
    world
}

#[test]
fn declared_facility_service_is_assessable_and_persisted() {
    let world = fixture();
    assert!(
        world
            .assess_service(PersonId(1), 10)
            .unwrap()
            .is_available()
    );
    let encoded = serde_json::to_string(&world).unwrap();
    let decoded: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(world, decoded);
}

#[test]
fn action_admission_uses_finite_service_capacity_and_releases_on_completion() {
    let mut world = fixture();
    let started = world.start_action(PersonId(1), 10).unwrap();
    assert!(!started.completed);
    assert!(
        !world
            .assess_service(PersonId(3), 10)
            .unwrap()
            .is_available()
    );
    world.set_tick(Tick::new(1)).unwrap();
    assert!(world.progress_action(PersonId(1)).unwrap().completed);
    assert!(
        world
            .assess_service(PersonId(3), 10)
            .unwrap()
            .is_available()
    );
    world.validate().unwrap();
}

#[test]
fn immediate_completion_still_spends_this_ticks_admission() {
    let mut world = fixture_with(
        1,
        ServiceCapacity {
            concurrent: 1,
            per_tick: 1,
        },
    );
    assert!(world.start_action(PersonId(1), 10).unwrap().completed);
    let before = world.clone();
    assert!(world.start_action(PersonId(3), 10).is_err());
    assert_eq!(world, before);
    assert!(
        !world
            .assess_service(PersonId(3), 10)
            .unwrap()
            .is_available()
    );
    assert!(
        world
            .evaluate_bound_actions(PersonId(3))
            .unwrap()
            .rejected
            .iter()
            .any(|candidate| candidate.action_id == 10)
    );
}

#[test]
fn explicit_zero_minimum_staffing_allows_self_service() {
    let mut world = fixture_configured(
        2,
        ServiceCapacity {
            concurrent: 1,
            per_tick: 1,
        },
        ServiceStaffing {
            minimum: 0,
            eligible_staff: vec![PersonId(2)],
        },
        true,
    );
    assert!(
        world
            .assess_service(PersonId(1), 10)
            .unwrap()
            .is_available()
    );
    world.start_action(PersonId(1), 10).unwrap();
    world.validate().unwrap();
}

#[test]
fn identical_bootstrap_is_idempotent_even_after_admission() {
    let mut world = fixture();
    let serialized = serde_json::to_value(&world).unwrap();
    let definitions: Vec<ServiceDefinition> =
        serde_json::from_value(serialized["service_store"]["definitions"].clone()).unwrap();
    let bindings: Vec<ServiceBinding> =
        serde_json::from_value(serialized["service_store"]["bindings"].clone()).unwrap();
    let same = world
        .clone()
        .with_bootstrap_services(definitions.clone(), bindings.clone())
        .unwrap();
    assert_eq!(same, world);
    world.start_action(PersonId(1), 10).unwrap();
    let same = world
        .clone()
        .with_bootstrap_services(definitions, bindings)
        .unwrap();
    assert_eq!(same, world);
}

#[test]
fn staff_cannot_be_double_allocated_across_concurrent_claims() {
    let mut world = fixture_with(
        2,
        ServiceCapacity {
            concurrent: 2,
            per_tick: 2,
        },
    );
    assert!(world.start_action(PersonId(1), 10).is_ok());
    let before_staff_attempt = world.clone();
    assert!(world.start_action(PersonId(2), 10).is_err());
    assert_eq!(world, before_staff_attempt);
    assert!(
        !world
            .assess_service(PersonId(3), 10)
            .unwrap()
            .is_available()
    );
}

#[test]
fn wrong_site_is_an_unavailable_candidate_and_serde_rejects_claim_tampering() {
    let mut world = fixture();
    world
        .apply_relocation(RelocationObservation {
            input_id: "move-actor".into(),
            subject: PersonId(1),
            observed_at: Tick::ZERO,
            position: CurrentPosition::KnownAt(LocationId(10)),
            source: "scenario".into(),
            proof: "moved".into(),
        })
        .unwrap();
    assert!(
        !world
            .assess_service(PersonId(1), 10)
            .unwrap()
            .is_available()
    );
    world
        .apply_relocation(RelocationObservation {
            input_id: "return-actor".into(),
            subject: PersonId(1),
            observed_at: Tick::ZERO,
            position: CurrentPosition::KnownAt(LocationId(9)),
            source: "scenario".into(),
            proof: "returned".into(),
        })
        .unwrap();
    world.start_action(PersonId(1), 10).unwrap();
    let mut forged = serde_json::to_value(&world).unwrap();
    forged["service_store"]["claims"]["1"]["staff"] = serde_json::json!([3]);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn ingress_rejects_overstaffed_claim_even_when_history_matches() {
    let mut world = fixture();
    world.start_action(PersonId(1), 10).unwrap();
    let mut forged = serde_json::to_value(&world).unwrap();
    forged["service_store"]["claims"]["1"]["staff"] = serde_json::json!([2, 3]);
    forged["service_store"]["events"][0]["staff"] = serde_json::json!([2, 3]);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn ingress_rejects_malformed_asset_history_even_without_service_claims() {
    let world = fixture();
    let mut forged = serde_json::to_value(&world).unwrap();
    forged.as_object_mut().unwrap().remove("service_store");
    for snapshot in forged["rules_history"].as_array_mut().unwrap() {
        snapshot["service_definitions"] = serde_json::json!([]);
        snapshot["service_bindings"] = serde_json::json!([]);
    }
    assert!(serde_json::from_value::<World>(forged.clone()).is_ok());
    forged["assets"]["assets"]["clinic"]["owner"] = serde_json::json!(2);
    forged["assets"]["assets"]["clinic"]["history"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "sequence": 2,
            "owner": 2,
            "tick": 0,
            "cause": "scenario_transfer",
            "operation_boundary": 0
        }));
    forged["assets"]["next_sequence"] = serde_json::json!(3);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn completed_service_does_not_block_later_facility_ownership_merge() {
    let mut world = fixture_with(
        1,
        ServiceCapacity {
            concurrent: 1,
            per_tick: 1,
        },
    );
    assert!(world.start_action(PersonId(1), 10).unwrap().completed);
    let mut request = LifecycleRequest::merge(
        OrganizationId(1),
        OrganizationId(2),
        PersonId(2),
        Tick::ZERO,
    );
    request.source_authorization.actor = PersonId(1);
    request.successor_authorization.actor = PersonId(2);
    world.merge_organizations(request).unwrap();
    assert!(world.validate().is_ok());
    assert!(
        !world
            .assess_service(PersonId(3), 10)
            .unwrap()
            .is_available()
    );
}

#[test]
fn authorized_merge_suspends_active_service_and_keeps_it_unavailable() {
    let mut world = fixture();
    world.start_action(PersonId(1), 10).unwrap();
    let mut request = LifecycleRequest::merge(
        OrganizationId(1),
        OrganizationId(2),
        PersonId(2),
        Tick::ZERO,
    );
    request.source_authorization.actor = PersonId(1);
    request.successor_authorization.actor = PersonId(2);
    world.merge_organizations(request).unwrap();
    assert!(world.validate().is_ok());
    assert!(world.people()[&PersonId(1)].activity.is_none());
    assert_eq!(
        world.people()[&PersonId(1)]
            .suspended_activity
            .as_ref()
            .unwrap()
            .reason,
        ActivityInterruptionReason::ServiceUnavailable
    );
    let claim = &serde_json::to_value(&world).unwrap()["service_store"]["claims"]["1"];
    assert_eq!(claim["active"], serde_json::json!(false));
    assert_eq!(claim["staff"], serde_json::json!([]));
    let restored: World = serde_json::from_str(&serde_json::to_string(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
    let before_resume = world.clone();
    assert!(world.resume_action(PersonId(1)).is_err());
    assert_eq!(world, before_resume);
}

#[test]
fn failed_authorization_does_not_interrupt_active_service() {
    let mut world = fixture();
    world.start_action(PersonId(1), 10).unwrap();
    let before = world.clone();
    let mut request = LifecycleRequest::merge(
        OrganizationId(1),
        OrganizationId(2),
        PersonId(2),
        Tick::ZERO,
    );
    request.source_authorization.actor = PersonId(3);
    request.successor_authorization.actor = PersonId(2);
    assert!(world.merge_organizations(request).is_err());
    assert_eq!(world, before);
}

#[test]
fn facility_owner_and_action_kind_tampering_are_rejected_on_ingress() {
    let world = fixture();
    let mut wrong_owner = serde_json::to_value(&world).unwrap();
    wrong_owner["service_store"]["definitions"][0]["owner"] = serde_json::json!(99);
    assert!(serde_json::from_value::<World>(wrong_owner).is_err());
    let mut wrong_site = serde_json::to_value(&world).unwrap();
    wrong_site["service_store"]["definitions"][0]["site"] = serde_json::json!(10);
    assert!(serde_json::from_value::<World>(wrong_site).is_err());
    let mut wrong_role = serde_json::to_value(&world).unwrap();
    wrong_role["operations"]["asset_roles"][0][1] = serde_json::json!("vehicle");
    assert!(serde_json::from_value::<World>(wrong_role).is_err());
    let mut wrong_kind = serde_json::to_value(&world).unwrap();
    wrong_kind["service_store"]["definitions"][0]["allowed_action_kinds"] =
        serde_json::json!(["work"]);
    assert!(serde_json::from_value::<World>(wrong_kind).is_err());
    let mut erased = serde_json::to_value(&world).unwrap();
    erased["service_store"] = serde_json::Value::Null;
    assert!(serde_json::from_value::<World>(erased).is_err());
    let mut dropped = serde_json::to_value(&world).unwrap();
    dropped["service_store"]["definitions"] = serde_json::json!([]);
    dropped["service_store"]["bindings"] = serde_json::json!([]);
    assert!(serde_json::from_value::<World>(dropped).is_err());
}

#[test]
fn ingress_rejects_forged_claim_start_and_event_action_provenance() {
    let mut world = fixture();
    world.start_action(PersonId(1), 10).unwrap();
    let mut forged_start = serde_json::to_value(&world).unwrap();
    forged_start["service_store"]["claims"]["1"]["started_at"] = serde_json::json!(1);
    assert!(serde_json::from_value::<World>(forged_start).is_err());
    let mut forged_event = serde_json::to_value(&world).unwrap();
    forged_event["service_store"]["events"][0]["action_id"] = serde_json::json!(11);
    assert!(serde_json::from_value::<World>(forged_event).is_err());
}

#[test]
fn bootstrap_rejects_shared_facility_concurrency_above_declared_capacity() {
    let mut data = serde_json::to_value(fixture()).unwrap();
    data["service_store"] = serde_json::json!({
        "definitions": [],
        "bindings": [],
        "claims": {},
        "tick_use": [],
        "events": []
    });
    for snapshot in data["rules_history"].as_array_mut().unwrap() {
        snapshot["service_definitions"] = serde_json::json!([]);
        snapshot["service_bindings"] = serde_json::json!([]);
    }
    let world: World = serde_json::from_value(data).unwrap();
    let mut first: ServiceDefinition = serde_json::from_value(
        serde_json::to_value(fixture()).unwrap()["service_store"]["definitions"][0].clone(),
    )
    .unwrap();
    first.capacity.concurrent = 1;
    let mut second = first.clone();
    second.id = ServiceId(2);
    second.staffing = ServiceStaffing {
        minimum: 0,
        eligible_staff: vec![],
    };
    let result = world.with_bootstrap_services(
        vec![first, second],
        vec![
            ServiceBinding {
                version: 1,
                actor: PersonId(1),
                action_id: 10,
                service_id: ServiceId(1),
            },
            ServiceBinding {
                version: 1,
                actor: PersonId(3),
                action_id: 10,
                service_id: ServiceId(2),
            },
        ],
    );
    assert!(result.is_err());
}

#[test]
fn suspension_releases_service_staff_and_resume_keeps_the_same_action() {
    let mut world = fixture();
    let started = world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    let input = StatusObservation {
        input_id: "detain".into(),
        subject: PersonId(1),
        observed_at: Tick::new(1),
        change: LifeChange::Detained,
        source: "host".into(),
        proof: "custody".into(),
    };
    world.apply_status(input).unwrap();
    assert!(
        world
            .assess_service(PersonId(3), 10)
            .unwrap()
            .is_available()
    );
    world.set_tick(Tick::new(2)).unwrap();
    world
        .apply_status(StatusObservation {
            input_id: "release".into(),
            subject: PersonId(1),
            observed_at: Tick::new(2),
            change: LifeChange::Released,
            source: "host".into(),
            proof: "released".into(),
        })
        .unwrap();
    assert_eq!(
        world.resume_action(PersonId(1)).unwrap().intent_id,
        started.intent_id
    );
    world.set_tick(Tick::new(3)).unwrap();
    assert!(world.progress_action(PersonId(1)).unwrap().completed);
    world.validate().unwrap();
}

#[test]
fn death_cancels_service_claim_and_duplicate_status_is_idempotent() {
    let mut world = fixture();
    world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    let death = StatusObservation {
        input_id: "death".into(),
        subject: PersonId(1),
        observed_at: Tick::new(1),
        change: LifeChange::Dead,
        source: "host".into(),
        proof: "dead".into(),
    };
    assert!(world.apply_status(death.clone()).unwrap());
    assert!(!world.apply_status(death).unwrap());
    world.set_tick(Tick::new(2)).unwrap();
    assert!(
        world
            .assess_service(PersonId(3), 10)
            .unwrap()
            .is_available()
    );
    world.start_action(PersonId(3), 10).unwrap();
    world.validate().unwrap();
}

#[test]
fn detained_service_staff_suspends_dependent_action_and_release_allows_resume() {
    let mut world = fixture();
    let started = world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    let detention = StatusObservation {
        input_id: "staff-detained".into(),
        subject: PersonId(2),
        observed_at: Tick::new(1),
        change: LifeChange::Detained,
        source: "host".into(),
        proof: "custody".into(),
    };
    assert!(world.apply_status(detention).unwrap());
    assert!(world.people()[&PersonId(1)].activity.is_none());
    assert!(world.people()[&PersonId(1)].suspended_activity.is_some());
    assert_eq!(
        world.people()[&PersonId(1)]
            .suspended_activity
            .as_ref()
            .unwrap()
            .reason,
        ActivityInterruptionReason::ServiceUnavailable
    );
    world.set_tick(Tick::new(2)).unwrap();
    assert!(
        world
            .apply_status(StatusObservation {
                input_id: "staff-released".into(),
                subject: PersonId(2),
                observed_at: Tick::new(2),
                change: LifeChange::Released,
                source: "host".into(),
                proof: "released".into(),
            })
            .unwrap()
    );
    assert_eq!(
        world.resume_action(PersonId(1)).unwrap().intent_id,
        started.intent_id
    );
    world.set_tick(Tick::new(3)).unwrap();
    assert!(world.progress_action(PersonId(1)).unwrap().completed);
    world.validate().unwrap();
}

#[test]
fn dead_service_staff_suspends_claim_and_resume_selects_another_eligible_person() {
    let mut world = fixture();
    let started = world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    assert!(
        world
            .apply_status(StatusObservation {
                input_id: "staff-dead".into(),
                subject: PersonId(2),
                observed_at: Tick::new(1),
                change: LifeChange::Dead,
                source: "host".into(),
                proof: "dead".into(),
            })
            .unwrap()
    );
    assert!(world.people()[&PersonId(2)].life != fde_core::people::LifeState::Alive);
    world.set_tick(Tick::new(2)).unwrap();
    assert_eq!(
        world.resume_action(PersonId(1)).unwrap().intent_id,
        started.intent_id
    );
    assert!(world.people()[&PersonId(1)].activity.is_some());
    let claims = serde_json::to_value(&world).unwrap();
    assert_eq!(
        claims["service_store"]["claims"]["1"]["staff"],
        serde_json::json!([3])
    );
    world.validate().unwrap();
}

/// ADR-0007: a stay that began before the checkpoint boundary and ends after
/// it is carried by the summary, so its later events still have an admission.
#[test]
fn a_checkpoint_carries_a_service_stay_in_progress() {
    let mut world = fixture();
    let started = world.start_action(PersonId(1), 10).unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    let plain = serde_json::to_value(&world).unwrap();

    let segment = world.checkpoint(Tick::ZERO).unwrap();
    assert_eq!(segment.service_events.len(), 1);
    let folded = serde_json::to_value(&world).unwrap();
    assert_eq!(folded["service_store"]["events"], serde_json::json!([]));
    assert_eq!(
        folded["checkpoint"]["services"]["open"]["1"]["intent_id"],
        serde_json::to_value(started.intent_id).unwrap()
    );
    // The running activity keeps its own start; the claim itself is untouched.
    assert_eq!(
        folded["people"]["1"]["activity_history"],
        plain["people"]["1"]["activity_history"]
    );
    assert_eq!(
        folded["service_store"]["claims"],
        plain["service_store"]["claims"]
    );
    let loaded: World = serde_json::from_value(folded.clone()).unwrap();
    assert_eq!(loaded, world);

    for (name, forge) in [
        (
            "the carried stay dropped",
            Box::new(|w: &mut serde_json::Value| {
                w["checkpoint"]["services"]["open"] = serde_json::json!({})
            }) as Box<dyn Fn(&mut serde_json::Value)>,
        ),
        (
            "another member of staff",
            Box::new(|w| {
                w["checkpoint"]["services"]["open"]["1"]["staff"] = serde_json::json!([3])
            }),
        ),
        (
            "a suspended stay that is active",
            Box::new(|w| {
                w["checkpoint"]["services"]["open"]["1"]["active"] = serde_json::json!(false);
                w["checkpoint"]["services"]["open"]["1"]["staff"] = serde_json::json!([]);
            }),
        ),
        (
            "a stay that began after the boundary",
            Box::new(|w| {
                w["checkpoint"]["services"]["open"]["1"]["started_at"] = serde_json::json!(1)
            }),
        ),
        (
            "a stay of somebody else",
            Box::new(|w| {
                let claim = w["checkpoint"]["services"]["open"]["1"].clone();
                w["checkpoint"]["services"]["open"]["3"] = claim;
            }),
        ),
        (
            "fewer events than stays",
            Box::new(|w| w["checkpoint"]["services"]["events"] = serde_json::json!(0)),
        ),
    ] {
        let mut forged = folded.clone();
        forge(&mut forged);
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "{name} was accepted"
        );
    }

    // The stay ends after the boundary, and that World loads too.
    assert!(world.progress_action(PersonId(1)).unwrap().completed);
    world.validate().unwrap();
    let done = serde_json::to_value(&world).unwrap();
    assert_eq!(done["service_store"]["events"].as_array().unwrap().len(), 1);
    assert_eq!(serde_json::from_value::<World>(done).unwrap(), world);
    // A second checkpoint closes the carried stay.
    world.set_tick(Tick::new(2)).unwrap();
    world.checkpoint(Tick::new(1)).unwrap();
    let closed = serde_json::to_value(&world).unwrap();
    assert_eq!(
        closed["checkpoint"]["services"]["open"],
        serde_json::json!({})
    );
    assert_eq!(closed["checkpoint"]["services"]["events"], 2);
    serde_json::from_value::<World>(closed).unwrap();
}

/// P2 of the simul-tick plan: a service action claims a use of the tick, a
/// concurrent place, a place of the facility, and as many of the staff who
/// are free as it needs, taken from them in the configured order.
#[test]
fn a_service_action_claims_its_use_its_places_and_a_pool_of_staff() {
    use fde_core::arbitration::{Claim, Pool, Thing};

    let world = fixture_with(
        2,
        ServiceCapacity {
            concurrent: 2,
            per_tick: 2,
        },
    );
    let facility = world.service_definitions()[0].facility.clone();
    let proposal = world.propose_bound_actions(PersonId(1)).unwrap();
    let alternative = proposal
        .alternatives
        .iter()
        .find(|alternative| alternative.intent.action_id == 10)
        .unwrap();
    for thing in [
        Thing::ServiceUse {
            service: ServiceId(1),
        },
        Thing::ServiceConcurrent {
            service: ServiceId(1),
        },
        Thing::FacilityPlace { facility },
        Thing::PersonTime {
            person: PersonId(1),
        },
        Thing::PersonalAction {
            person: PersonId(1),
        },
    ] {
        assert!(
            alternative.bundle.claims.contains(&Claim {
                thing: thing.clone(),
                amount: 1
            }),
            "{thing:?} in {:?}",
            alternative.bundle.claims
        );
    }
    assert_eq!(alternative.bundle.claims.len(), 5);
    assert_eq!(
        alternative.bundle.pools,
        vec![Pool {
            candidates: vec![
                Thing::PersonTime {
                    person: PersonId(2)
                },
                Thing::PersonTime {
                    person: PersonId(3)
                },
            ],
            count: 1,
        }]
    );
    // The staff member the present admission takes is the first of the pool.
    let mut started = world.clone();
    started.start_action(PersonId(1), 10).unwrap();
    assert_eq!(
        serde_json::to_value(&started).unwrap()["service_store"]["claims"]["1"]["staff"],
        serde_json::json!([2])
    );
}

/// P3 of the simul-tick plan: the staff who serve are those the plan names,
/// not the first who stand free.
#[test]
fn a_planned_service_action_is_served_by_the_staff_the_plan_names() {
    use fde_core::world::{PlannedAction, WorldError};

    let world = fixture_with(
        2,
        ServiceCapacity {
            concurrent: 2,
            per_tick: 2,
        },
    );
    let proposal = world.propose_bound_actions(PersonId(1)).unwrap();
    let alternative = proposal
        .alternatives
        .iter()
        .find(|alternative| alternative.intent.action_id == 10)
        .unwrap();
    let plan = |staff: Vec<PersonId>| PlannedAction {
        intent: alternative.intent.clone(),
        deferred: alternative.deferred.clone(),
        staff,
    };

    // The first of the pool: the same world as the admission of today.
    let mut first = world.clone();
    first
        .admit_planned_actions(world.frame(), &[plan(vec![PersonId(2)])])
        .unwrap();
    let mut today = world.clone();
    today.start_action(PersonId(1), 10).unwrap();
    assert_eq!(first, today);

    // The second of the pool.
    let mut second = world.clone();
    second
        .admit_planned_actions(world.frame(), &[plan(vec![PersonId(3)])])
        .unwrap();
    assert_eq!(
        serde_json::to_value(&second).unwrap()["service_store"]["claims"]["1"]["staff"],
        serde_json::json!([3])
    );
    let decoded: World = serde_json::from_value(serde_json::to_value(&second).unwrap()).unwrap();
    assert_eq!(decoded, second);

    // Nobody named, too many, somebody who is not staff, the customer.
    for staff in [
        vec![],
        vec![PersonId(2), PersonId(3)],
        vec![PersonId(4)],
        vec![PersonId(1)],
    ] {
        let mut tried = world.clone();
        assert_eq!(
            tried.admit_planned_actions(world.frame(), &[plan(staff.clone())]),
            Err(WorldError::InfeasibleAction),
            "{staff:?}"
        );
        assert_eq!(tried, world);
    }

    // Somebody who serves another customer already.
    let mut taken = world.clone();
    taken.start_action(PersonId(3), 10).unwrap();
    let before = taken.clone();
    let late = taken.propose_bound_actions(PersonId(1));
    assert!(late.is_ok());
    assert_eq!(
        taken.admit_planned_actions(taken.frame(), &[plan(vec![PersonId(2)])]),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(taken, before);
}

/// V3: a batch of plans is checked against the state read. A place or a
/// staff member freed by a stay that ends at once is not there for a later
/// plan of the same tick.
#[test]
fn a_batch_cannot_reuse_a_place_or_staff_freed_in_the_same_tick() {
    use fde_core::world::{PlannedAction, WorldError};

    let plan = |world: &World, customer: u64, staff: Vec<PersonId>| {
        let proposal = world.propose_bound_actions(PersonId(customer)).unwrap();
        let alternative = proposal
            .alternatives
            .iter()
            .find(|alternative| alternative.intent.action_id == 10)
            .unwrap();
        PlannedAction {
            intent: alternative.intent.clone(),
            deferred: alternative.deferred.clone(),
            staff,
        }
    };
    let capacity = ServiceCapacity {
        concurrent: 2,
        per_tick: 2,
    };

    // The same staff member twice; somebody who acts (the staff member's
    // own action is not a service) and then serves.
    let world = fixture_with(1, capacity);
    for (first, second) in [
        (
            plan(&world, 1, vec![PersonId(2)]),
            plan(&world, 3, vec![PersonId(2)]),
        ),
        (plan(&world, 2, vec![]), plan(&world, 1, vec![PersonId(2)])),
    ] {
        let mut tried = world.clone();
        assert_eq!(
            tried.admit_planned_actions(world.frame(), &[first.clone(), second]),
            Err(WorldError::InfeasibleAction)
        );
        assert_eq!(tried, world);
        tried
            .admit_planned_actions(world.frame(), &[first])
            .unwrap();
    }
    // One place, two self-service stays that each end at once.
    let world = fixture_configured(
        1,
        ServiceCapacity {
            concurrent: 1,
            per_tick: 2,
        },
        ServiceStaffing {
            minimum: 0,
            eligible_staff: vec![PersonId(2)],
        },
        true,
    );
    let mut tried = world.clone();
    assert_eq!(
        tried.admit_planned_actions(
            world.frame(),
            &[plan(&world, 1, vec![]), plan(&world, 3, vec![])]
        ),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(tried, world);
}

#[test]
fn the_staff_of_a_plan_are_named_in_the_configured_order() {
    use fde_core::world::{PlannedAction, WorldError};

    let world = fixture_configured(
        2,
        ServiceCapacity {
            concurrent: 2,
            per_tick: 2,
        },
        ServiceStaffing {
            minimum: 2,
            eligible_staff: vec![PersonId(2), PersonId(3)],
        },
        true,
    );
    let proposal = world.propose_bound_actions(PersonId(1)).unwrap();
    let alternative = proposal
        .alternatives
        .iter()
        .find(|alternative| alternative.intent.action_id == 10)
        .unwrap();
    let plan = |staff: Vec<PersonId>| PlannedAction {
        intent: alternative.intent.clone(),
        deferred: alternative.deferred.clone(),
        staff,
    };
    let mut tried = world.clone();
    assert_eq!(
        tried.admit_planned_actions(world.frame(), &[plan(vec![PersonId(3), PersonId(2)])]),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(tried, world);
    tried
        .admit_planned_actions(world.frame(), &[plan(vec![PersonId(2), PersonId(3)])])
        .unwrap();
}

/// V3: somebody whose action was cancelled in this tick cannot start another
/// in it, so nothing is proposed for them.
#[test]
fn nothing_is_proposed_for_somebody_cancelled_in_this_tick() {
    let mut world = fixture_with(
        2,
        ServiceCapacity {
            concurrent: 2,
            per_tick: 2,
        },
    );
    world.start_action(PersonId(1), 10).unwrap();
    world
        .apply_relocation(RelocationObservation {
            input_id: "away-now".into(),
            subject: PersonId(1),
            observed_at: Tick::ZERO,
            position: CurrentPosition::Unknown,
            source: "host".into(),
            proof: "left".into(),
        })
        .unwrap();
    assert!(world.cancel_suspended_action(PersonId(1)).unwrap());
    world
        .apply_relocation(RelocationObservation {
            input_id: "back-now".into(),
            subject: PersonId(1),
            observed_at: Tick::ZERO,
            position: CurrentPosition::KnownAt(LocationId(9)),
            source: "host".into(),
            proof: "returned".into(),
        })
        .unwrap();
    assert_eq!(
        world.start_action(PersonId(1), 10).map(|_| ()),
        Err(fde_core::world::WorldError::Busy)
    );
    assert_eq!(
        world.propose_bound_actions(PersonId(1)),
        Err(fde_core::world::WorldError::Busy)
    );
    // The evaluation of the sequential tick is as it was.
    assert!(world.evaluate_bound_actions(PersonId(1)).is_ok());
    world.set_tick(Tick::new(1)).unwrap();
    assert!(
        !world
            .propose_bound_actions(PersonId(1))
            .unwrap()
            .alternatives
            .is_empty()
    );
}
