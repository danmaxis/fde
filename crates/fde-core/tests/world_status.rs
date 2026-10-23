use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    assets::{AssetDescription, AssetId, AssetLabelBinding, AssetRegistry},
    economy::{AccountOwner, Economy},
    institutions::{Eligibility, GovernancePolicy, Institutions, Office, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual, LegalStatus, LifeState},
    resources::{Catalogue, ResourceDefinition},
    world::{LifeChange, StatusObservation, World},
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

fn eligibility(person: u64) -> Eligibility {
    Eligibility {
        person: PersonId(person),
        alive: true,
        in_custody: false,
        skills: vec![],
        support: 50,
        member_of: vec![OrganizationId(1)],
    }
}

fn fixture(coholder: bool) -> World {
    let mut organization = Organization::new(
        OrganizationId(1),
        "Guard",
        GovernancePolicy::Hierarchical {
            office: OfficeId(1),
        },
    )
    .unwrap();
    organization.assets = vec!["headquarters".into()];
    let mut people = BTreeMap::new();
    for id in 1..=3 {
        organization.add_member(PersonId(id), Tick::ZERO).unwrap();
        let mut person = Individual::new(PersonId(id), format!("person{id}"));
        person.relations.membership = Some(organization.id);
        people.insert(person.id, person);
    }
    organization
        .define_office(Office::new(
            OfficeId(1),
            "Commander",
            if coholder { 2 } else { 1 },
            vec![],
        ))
        .unwrap();
    organization
        .assign(OfficeId(1), &eligibility(1), Tick::ZERO, false)
        .unwrap();
    if coholder {
        organization
            .assign(OfficeId(1), &eligibility(2), Tick::ZERO, false)
            .unwrap();
    }
    let mut catalogue = Catalogue::new(1);
    catalogue
        .insert(ResourceDefinition::stock(
            ResourceId(1),
            "provisions",
            "food",
            "unit",
        ))
        .unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(OrganizationId(1)), None)
        .unwrap();
    economy
        .initialize(
            account,
            ResourceId(1),
            Quantity::from_scaled(5_000).unwrap(),
            "initial",
        )
        .unwrap();
    let mut assets = AssetRegistry::new();
    let headquarters = AssetId::new("guard:headquarters").unwrap();
    assets
        .declare_asset(
            headquarters.clone(),
            organization.id,
            None,
            AssetDescription {
                type_name: "facility".into(),
                metadata: serde_json::Value::Null,
            },
            Tick::ZERO,
            "initial headquarters",
            0,
        )
        .unwrap();
    assets
        .bind_asset_label(
            AssetLabelBinding::new(organization.id, "headquarters", headquarters),
            &BTreeSet::from([organization.id]),
            &economy,
        )
        .unwrap();
    World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([organization]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        assets,
    )
    .unwrap()
}

fn input(id: &str, subject: u64, at: u64, change: LifeChange) -> StatusObservation {
    StatusObservation {
        input_id: id.into(),
        subject: PersonId(subject),
        observed_at: Tick::new(at),
        change,
        source: "host/game".into(),
        proof: format!("confirmed:{id}"),
    }
}

#[test]
fn confirmed_detention_preserves_title_and_assets_and_appoints_temporary() {
    let mut world = fixture(false);
    world.set_tick(Tick::new(1)).unwrap();
    let economy = world.economy().clone();
    let assets = world.assets().clone();
    assert!(
        world
            .apply_status(input("arrest", 1, 1, LifeChange::Detained))
            .unwrap()
    );
    assert!(matches!(
        world.people()[&PersonId(1)].legal_status,
        LegalStatus::Detained { .. }
    ));
    let office = &world.institutions().organizations[&OrganizationId(1)].offices[0];
    assert!(office.titular[0].suspended);
    assert!(office.titular[0].end.is_none());
    assert_eq!(office.acting[0].person, PersonId(2));
    assert!(office.acting[0].temporary);
    assert_eq!(world.economy(), &economy);
    assert_eq!(world.assets(), &assets);
    assert_eq!(
        world.institutions().organizations[&OrganizationId(1)].assets,
        vec!["headquarters"]
    );
    world.validate().unwrap();
}

#[test]
fn serving_coholder_covers_detention_without_temporary_appointment() {
    let mut world = fixture(true);
    assert!(
        world
            .apply_status(input("arrest", 1, 0, LifeChange::Detained))
            .unwrap()
    );
    let office = &world.institutions().organizations[&OrganizationId(1)].offices[0];
    assert!(office.titular[0].suspended);
    assert!(!office.titular[1].suspended);
    assert!(office.acting.is_empty());
}

#[test]
fn death_is_terminal_idempotent_and_successes_without_deleting_organization() {
    let mut world = fixture(false);
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_status(input("death", 1, 1, LifeChange::Dead))
        .unwrap();
    assert!(matches!(
        world.people()[&PersonId(1)].life,
        LifeState::Dead { .. }
    ));
    assert_eq!(
        world.institutions().organizations[&OrganizationId(1)].active_holder(OfficeId(1)),
        Some(PersonId(2))
    );
    let office_history = world.institutions().clone();
    assert!(
        !world
            .apply_status(input("another-death", 1, 1, LifeChange::Dead))
            .unwrap()
    );
    assert_eq!(world.institutions(), &office_history);
    let before = world.clone();
    assert!(
        world
            .apply_status(input("resurrect", 1, 1, LifeChange::Released))
            .is_err()
    );
    assert_eq!(world, before);
}

#[test]
fn death_of_acting_holder_ends_temporary_service_and_finds_new_cover() {
    let mut world = fixture(false);
    world
        .apply_status(input("arrest", 1, 0, LifeChange::Detained))
        .unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_status(input("death", 2, 1, LifeChange::Dead))
        .unwrap();
    let office = &world.institutions().organizations[&OrganizationId(1)].offices[0];
    assert!(office.titular[0].suspended);
    assert!(office.acting[0].end.is_some());
    assert_eq!(
        office
            .acting
            .iter()
            .find(|assignment| assignment.end.is_none())
            .unwrap()
            .person,
        PersonId(3)
    );
    let json = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&json).unwrap(), world);
}

#[test]
fn canonical_input_replay_is_exact_and_conflicts_or_invalid_inputs_roll_back() {
    let mut world = fixture(false);
    let observation = input("arrest", 1, 0, LifeChange::Detained);
    world.apply_status(observation.clone()).unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    let before = world.clone();
    assert!(!world.apply_status(observation.clone()).unwrap());
    assert_eq!(world, before);
    let mut conflict = observation;
    conflict.change = LifeChange::Dead;
    assert!(world.apply_status(conflict).is_err());
    assert!(
        world
            .apply_status(input("stale", 1, 1, LifeChange::Released))
            .is_err()
    );
    assert!(
        world
            .apply_status(input("future", 1, 3, LifeChange::Released))
            .is_err()
    );
    assert!(
        world
            .apply_status(input("missing", 999, 2, LifeChange::Dead))
            .is_err()
    );
    let mut unconfirmed = input("empty", 1, 2, LifeChange::Released);
    unconfirmed.proof.clear();
    assert!(world.apply_status(unconfirmed).is_err());
    assert_eq!(world, before);
}

#[test]
fn status_snapshots_cannot_restore_contradictory_offices_or_forged_input_times() {
    let mut world = fixture(false);
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_status(input("arrest", 1, 1, LifeChange::Detained))
        .unwrap();
    let encoded = serde_json::to_value(&world).unwrap();
    let mut forged = encoded.clone();
    forged["institutions"]["organizations"]["1"]["offices"][0]["titular"][0]["suspended"] =
        serde_json::json!(false);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged = encoded;
    forged["status"]["observations"]["arrest"]["observed_at"] = serde_json::json!(2);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn no_eligible_successor_leaves_explicit_vacancy_and_retains_resources() {
    let mut world = fixture(false);
    world
        .apply_status(input("deputy-death", 2, 0, LifeChange::Dead))
        .unwrap();
    world
        .apply_status(input("third-death", 3, 0, LifeChange::Dead))
        .unwrap();
    let economy = world.economy().clone();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_status(input("leader-death", 1, 1, LifeChange::Dead))
        .unwrap();
    let organization = &world.institutions().organizations[&OrganizationId(1)];
    assert_eq!(organization.active_holder(OfficeId(1)), None);
    assert!(
        organization
            .history
            .iter()
            .any(|entry| entry == "vacancy:no_eligible_successor")
    );
    assert!(!organization.dissolved);
    assert_eq!(world.economy(), &economy);
}

#[test]
fn acting_cover_becomes_successor_when_suspended_titular_dies() {
    let mut world = fixture(false);
    world
        .apply_status(input("arrest", 1, 0, LifeChange::Detained))
        .unwrap();
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_status(input("leader-death", 1, 1, LifeChange::Dead))
        .unwrap();
    let organization = &world.institutions().organizations[&OrganizationId(1)];
    assert_eq!(organization.active_holder(OfficeId(1)), Some(PersonId(2)));
    assert!(
        organization.offices[0]
            .acting
            .iter()
            .all(|assignment| assignment.end.is_some())
    );
    assert_eq!(
        organization.offices[0]
            .titular
            .iter()
            .filter(|assignment| assignment.end.is_none())
            .count(),
        1
    );
    world.validate().unwrap();
}
