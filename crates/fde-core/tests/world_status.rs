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

/// One person attacks another, with no order and no debt: core lets it
/// happen and keeps the record of who did what to whom. The victim is
/// injured for a time or dies; a death has everything any death has.
#[test]
fn an_attack_injures_or_kills_and_stays_on_record() {
    use fde_core::people::Health;
    use fde_core::world::{AssaultHarm, AssaultInput, WorldError};
    let mut world = fixture(false);
    world.set_tick(Tick::new(5)).unwrap();
    let attack = |id: &str, attacker: u64, victim: u64, harm| AssaultInput {
        input_id: id.into(),
        observed_at: Tick::new(5),
        source: "host".into(),
        proof: "seen".into(),
        attacker: PersonId(attacker),
        victim: PersonId(victim),
        harm,
    };
    let hurt = AssaultHarm::Injure {
        severity: 40,
        heal_ticks: 6,
    };
    let receipt = world.assault(attack("a1", 2, 3, hurt)).unwrap();
    assert_eq!((receipt.sequence, receipt.tick), (1, Tick::new(5)));
    assert_eq!(world.people()[&PersonId(3)].health, Health::Injured(40));
    assert_eq!(
        world.people()[&PersonId(3)].injured_until,
        Some(Tick::new(11))
    );
    // A resend is the same receipt; a different act under the same id is not.
    assert_eq!(world.assault(attack("a1", 2, 3, hurt)).unwrap(), receipt);
    assert_eq!(
        world.assault(attack("a1", 2, 1, hurt)),
        Err(WorldError::ConflictingInput)
    );
    // Nobody attacks themself, nobody unknown or dead attacks or is attacked,
    // and an injury has a severity and a time.
    for wrong in [
        attack("w1", 2, 2, hurt),
        attack("w2", 9, 3, hurt),
        attack("w3", 2, 9, hurt),
        attack(
            "w4",
            2,
            3,
            AssaultHarm::Injure {
                severity: 0,
                heal_ticks: 6,
            },
        ),
        attack(
            "w5",
            2,
            3,
            AssaultHarm::Injure {
                severity: 101,
                heal_ticks: 6,
            },
        ),
        attack(
            "w6",
            2,
            3,
            AssaultHarm::Injure {
                severity: 40,
                heal_ticks: 0,
            },
        ),
    ] {
        let before = world.clone();
        assert!(world.assault(wrong).is_err());
        assert_eq!(world, before);
    }
    // Taking somebody along by force is on record and does them no bodily
    // harm; who holds whom until when is the host's to keep.
    let health = world.people()[&PersonId(2)].health;
    let seized = world
        .assault(attack("a3", 3, 2, AssaultHarm::Seize))
        .unwrap();
    assert_eq!(seized.sequence, 2);
    assert_eq!(world.people()[&PersonId(2)].health, health);
    // A killing: the commander dies, and the office is vacated as for any
    // death.
    let killed = world
        .assault(attack("a2", 3, 1, AssaultHarm::Kill))
        .unwrap();
    assert_eq!(killed.sequence, 3);
    assert!(matches!(
        world.people()[&PersonId(1)].life,
        LifeState::Dead { .. }
    ));
    assert!(world.assault(attack("w7", 1, 2, hurt)).is_err());
    assert!(world.assault(attack("w8", 2, 1, hurt)).is_err());
    assert_eq!(world.assaults().len(), 3);
    world.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(decoded, world);
    // A forged record is refused.
    let mut forged = serde_json::to_value(&world).unwrap();
    forged["assault_journal"]["receipts"][0]["input"]["victim"] = serde_json::json!(2);
    forged["assault_journal"]["receipts"][0]["input"]["attacker"] = serde_json::json!(2);
    assert!(serde_json::from_value::<World>(forged).is_err());
    // A world nobody was attacked in writes no such store.
    let quiet = serde_json::to_value(fixture(false)).unwrap();
    assert!(quiet.get("assault_journal").is_none());
}

/// What one person makes of another: trust and hostility, each 0 to 100,
/// kept with the person who holds it. The host says what moves it.
#[test]
fn a_person_holds_trust_and_hostility_toward_another() {
    use fde_core::people::Regard;
    let mut world = fixture(false);
    let (a, b) = (PersonId(2), PersonId(3));
    assert_eq!(world.regard(a, b), Regard::default());
    assert_eq!(
        world.shift_regard(a, b, 0, 40).unwrap(),
        Regard {
            trust: 0,
            hostility: 40
        }
    );
    // One-sided, and bounded at both ends.
    assert_eq!(world.regard(b, a), Regard::default());
    assert_eq!(world.shift_regard(a, b, 10, 90).unwrap().hostility, 100);
    assert_eq!(
        world.shift_regard(a, b, -50, -30).unwrap(),
        Regard {
            trust: 0,
            hostility: 70
        }
    );
    world.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(decoded, world);
    // Nothing toward oneself or somebody unknown.
    for (from, toward) in [(a, a), (a, PersonId(9)), (PersonId(9), a)] {
        let before = world.clone();
        assert!(world.shift_regard(from, toward, 0, 5).is_err());
        assert_eq!(world, before);
    }
    // Back at nothing, nothing is kept or written.
    world.shift_regard(a, b, 0, -70).unwrap();
    assert!(world.people()[&a].relations.regard.is_empty());
    let raw = serde_json::to_value(&world).unwrap();
    assert!(raw["people"]["2"]["relations"].get("regard").is_none());
    // A forged score is refused.
    world.shift_regard(a, b, 0, 5).unwrap();
    let mut forged = serde_json::to_value(&world).unwrap();
    forged["people"]["2"]["relations"]["regard"]["3"]["hostility"] = serde_json::json!(101);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

/// Besides the main organization somebody may belong to others, openly or
/// in secret. Each carries a loyalty; a secret one is known to named
/// people; each observer has their own view of how loyal somebody is to
/// their main organization. The host says what moves any of it.
#[test]
fn a_person_belongs_to_further_organizations_openly_or_in_secret() {
    use fde_core::world::AffiliateInput;
    // A second organization with nobody in it.
    let mut raw = serde_json::to_value(fixture(false)).unwrap();
    let mut ring = raw["institutions"]["organizations"]["1"].clone();
    ring["id"] = serde_json::json!(2);
    ring["name"] = serde_json::json!("Ring");
    for list in [
        "members",
        "offices",
        "assets",
        "board_weights",
        "resources",
        "capacities",
        "contracts",
    ] {
        ring[list] = serde_json::json!([]);
    }
    ring["governance"] = serde_json::json!(
        serde_json::to_value(GovernancePolicy::Council {
            quorum: 1,
            majority: 1
        })
        .unwrap()
    );
    raw["institutions"]["organizations"]["2"] = ring;
    let mut world: World = serde_json::from_value(raw).expect("a world with two organizations");
    let (agent, pal, boss) = (PersonId(2), PersonId(3), PersonId(1));
    let main = world.people()[&agent].relations.membership;
    let other = *world
        .institutions()
        .organizations
        .keys()
        .find(|id| Some(**id) != main)
        .expect("a second organization");
    let join = |secret: bool, loyalty: u8| AffiliateInput {
        subject: agent,
        organization: other,
        secret,
        loyalty,
    };
    let tick = world.tick();
    world.affiliate(join(true, 70)).unwrap();
    let held = world
        .affiliation(agent, other)
        .expect("a further membership");
    assert_eq!((held.secret, held.loyalty, held.since), (true, 70, tick));
    assert!(held.ended.is_none() && held.known_to.is_empty());
    // The main membership is what it was, and so are the organization's rows.
    assert_eq!(world.people()[&agent].relations.membership, main);
    assert!(
        world.institutions().organizations[&other]
            .members
            .iter()
            .all(|row| row.person != agent)
    );
    // Not twice, not in the main one, not in one unknown, not over 100.
    let before = world.clone();
    assert!(world.affiliate(join(false, 10)).is_err());
    if let Some(main) = main {
        assert!(
            world
                .affiliate(AffiliateInput {
                    organization: main,
                    ..join(false, 10)
                })
                .is_err()
        );
    }
    assert!(
        world
            .affiliate(AffiliateInput {
                organization: OrganizationId(9_999),
                ..join(false, 10)
            })
            .is_err()
    );
    assert!(
        world
            .affiliate(AffiliateInput {
                subject: pal,
                ..join(true, 101)
            })
            .is_err()
    );
    assert_eq!(world, before);

    // Loyalty moves within 0 to 100, for a further membership and for the
    // main one, which is full unless something moved it.
    assert_eq!(world.shift_loyalty(agent, Some(other), 50).unwrap(), 100);
    assert_eq!(world.shift_loyalty(agent, Some(other), -30).unwrap(), 70);
    assert_eq!(world.loyalty(agent, None), 100);
    assert_eq!(world.shift_loyalty(agent, None, -40).unwrap(), 60);
    assert_eq!(world.loyalty(agent, None), 60);

    // A secret is known to whoever found it out, while they live.
    assert!(!world.knows_affiliation(pal, agent, other));
    world.learn_affiliation(pal, agent, other).unwrap();
    assert!(world.knows_affiliation(pal, agent, other));
    assert!(!world.knows_affiliation(boss, agent, other));
    assert!(world.learn_affiliation(agent, agent, other).is_err());

    // Each observer's own view of the agent's loyalty to the main
    // organization: ordinary until something lowers it for them.
    assert_eq!(world.seen_loyalty(pal, agent), 100);
    assert_eq!(world.shift_seen_loyalty(pal, agent, -35).unwrap(), 65);
    assert_eq!(world.seen_loyalty(boss, agent), 100);
    assert!(world.shift_seen_loyalty(agent, agent, -5).is_err());

    world.validate().unwrap();
    let decoded: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(decoded, world);

    // An organization whose office holders are more loyal to another one
    // they belong to is controlled by it from inside.
    let guard = OrganizationId(1);
    assert_eq!(world.controller_of(guard), None);
    world
        .affiliate(AffiliateInput {
            subject: boss,
            ..join(true, 70)
        })
        .unwrap();
    assert_eq!(world.controller_of(guard), None);
    world.shift_loyalty(boss, None, -40).unwrap();
    assert_eq!(world.controller_of(guard), Some(other));
    assert_eq!(world.controller_of(other), None);
    world.end_affiliation(boss, other).unwrap();
    assert_eq!(world.controller_of(guard), None);

    // Made open, it is known to all and nobody needs to be named.
    world.disclose_affiliation(agent, other).unwrap();
    assert!(!world.affiliation(agent, other).unwrap().secret);
    assert!(world.knows_affiliation(boss, agent, other));
    // Ended, it stays on record and a new one may begin.
    world.end_affiliation(agent, other).unwrap();
    assert!(world.affiliation(agent, other).is_none());
    let rows = &world.people()[&agent].relations.affiliations;
    assert_eq!((rows.len(), rows[0].ended), (1, Some(world.tick())));
    world.affiliate(join(false, 20)).unwrap();
    assert_eq!(world.people()[&agent].relations.affiliations.len(), 2);
    world.validate().unwrap();

    // Somebody with nothing of this writes nothing.
    let raw = serde_json::to_value(&world).unwrap();
    for key in ["affiliations", "loyalty", "seen"] {
        assert!(raw["people"]["3"]["relations"].get(key).is_none(), "{key}");
    }
    // A forged row is refused.
    let mut forged = raw.clone();
    forged["people"]["2"]["relations"]["affiliations"][1]["loyalty"] = serde_json::json!(101);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged = raw;
    forged["people"]["2"]["relations"]["affiliations"][1]["organization"] =
        serde_json::json!(9_999);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

/// People who belong nowhere found an organization of their own. The host
/// has already resolved who may; core creates it with them as members.
#[test]
fn people_who_belong_nowhere_found_an_organization() {
    use fde_core::world::FoundInput;
    let mut raw = serde_json::to_value(fixture(false)).unwrap();
    for id in ["2", "3"] {
        raw["people"][id]["relations"]["membership"] = serde_json::Value::Null;
    }
    raw["institutions"]["organizations"]["1"]["members"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["person"] == 1);
    let mut world: World = serde_json::from_value(raw).expect("two people who belong nowhere");
    let input = FoundInput {
        dynamic: false,
        input_id: "found:ring".into(),
        observed_at: world.tick(),
        source: "host".into(),
        proof: "rule".into(),
        name: "Ring".into(),
        founders: vec![PersonId(2), PersonId(3)],
        rivals: vec![],
        offices: vec![],
    };
    let receipt = world.found_organization(input.clone()).unwrap();
    assert_eq!(receipt.sequence, 1);
    let ring = &world.institutions().organizations[&receipt.organization];
    assert_eq!(ring.name, "Ring");
    assert_ne!(receipt.organization, OrganizationId(1));
    assert_eq!(
        ring.members
            .iter()
            .map(|row| row.person)
            .collect::<Vec<_>>(),
        vec![PersonId(2), PersonId(3)]
    );
    for id in [2, 3] {
        assert_eq!(
            world.people()[&PersonId(id)].relations.membership,
            Some(receipt.organization)
        );
    }
    world.validate().unwrap();
    // An exact retry is the same receipt; the same id for something else
    // is refused.
    assert_eq!(world.found_organization(input.clone()).unwrap(), receipt);
    assert!(
        world
            .found_organization(FoundInput {
                dynamic: false,
                name: "Other".into(),
                ..input.clone()
            })
            .is_err()
    );
    // Not by somebody who belongs somewhere, by one alone, by somebody
    // unknown or twice the same, or with no name.
    let before = world.clone();
    let other = |founders: Vec<PersonId>, name: &str| FoundInput {
        dynamic: false,
        input_id: "found:other".into(),
        founders,
        name: name.into(),
        ..input.clone()
    };
    for wrong in [
        other(vec![PersonId(1), PersonId(2)], "Other"),
        other(vec![PersonId(9)], "Other"),
        other(vec![PersonId(8), PersonId(9)], "Other"),
        other(vec![], "Other"),
    ] {
        assert!(world.found_organization(wrong).is_err());
        assert_eq!(world, before);
    }
    assert_eq!(world.foundings(), &[receipt]);
    let decoded: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(decoded, world);
}

/// Founders may declare whom their organization is against from the
/// start: existing organizations, each with how hostile it is to them.
#[test]
fn a_founded_organization_may_be_hostile_to_others_from_the_start() {
    use fde_core::world::FoundInput;
    let mut raw = serde_json::to_value(fixture(false)).unwrap();
    for id in ["2", "3"] {
        raw["people"][id]["relations"]["membership"] = serde_json::Value::Null;
    }
    raw["institutions"]["organizations"]["1"]["members"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["person"] == 1);
    let world: World = serde_json::from_value(raw).expect("two people who belong nowhere");
    let input = |rivals: Vec<(OrganizationId, u8)>| FoundInput {
        dynamic: false,
        input_id: "found:ring".into(),
        observed_at: world.tick(),
        source: "host".into(),
        proof: "rule".into(),
        name: "Ring".into(),
        founders: vec![PersonId(2), PersonId(3)],
        rivals,
        offices: vec![],
    };
    let mut founded = world.clone();
    let receipt = founded
        .found_organization(input(vec![(OrganizationId(1), 60)]))
        .unwrap();
    let ring = &founded.institutions().organizations[&receipt.organization];
    assert_eq!(ring.relations.len(), 1);
    assert_eq!(
        (
            ring.relations[0].target,
            ring.relations[0].hostility,
            ring.relations[0].trust
        ),
        (OrganizationId(1), 60, 0)
    );
    founded.validate().unwrap();
    let again: World = serde_json::from_str(&serde_json::to_string(&founded).unwrap()).unwrap();
    assert_eq!(again, founded);
    // Not against an organization that does not exist, twice the same,
    // out of order, with no hostility or more than there is.
    for wrong in [
        vec![(OrganizationId(9), 60)],
        vec![(OrganizationId(1), 60), (OrganizationId(1), 60)],
        vec![(OrganizationId(1), 0)],
        vec![(OrganizationId(1), 101)],
    ] {
        let mut refused = world.clone();
        assert!(refused.found_organization(input(wrong)).is_err());
        assert_eq!(refused, world);
    }
}

/// What others made of somebody's loyalty to an organization is nothing
/// once they are no longer of it: the views are forgotten together.
#[test]
fn what_others_think_of_somebody_s_loyalty_can_be_forgotten() {
    let mut world = fixture(false);
    world
        .shift_seen_loyalty(PersonId(1), PersonId(2), -40)
        .unwrap();
    world
        .shift_seen_loyalty(PersonId(3), PersonId(2), -10)
        .unwrap();
    world
        .shift_seen_loyalty(PersonId(1), PersonId(3), -5)
        .unwrap();
    assert_eq!(world.forget_seen_loyalty(PersonId(2)).unwrap(), 2);
    assert_eq!(world.seen_loyalty(PersonId(1), PersonId(2)), 100);
    assert_eq!(world.seen_loyalty(PersonId(3), PersonId(2)), 100);
    // Somebody else's is untouched; nothing to forget is nothing done.
    assert_eq!(world.seen_loyalty(PersonId(1), PersonId(3)), 95);
    assert_eq!(world.forget_seen_loyalty(PersonId(2)).unwrap(), 0);
    assert!(world.forget_seen_loyalty(PersonId(99)).is_err());
    world.validate().unwrap();
}

/// What one organization holds against another moves, within 0 to 100,
/// one way at a time; nothing kept where it is nothing.
#[test]
fn hostility_between_organizations_moves_one_way_within_bounds() {
    use fde_core::world::FoundInput;
    let mut raw = serde_json::to_value(fixture(false)).unwrap();
    for id in ["2", "3"] {
        raw["people"][id]["relations"]["membership"] = serde_json::Value::Null;
    }
    raw["institutions"]["organizations"]["1"]["members"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["person"] == 1);
    let mut world: World = serde_json::from_value(raw).expect("two people who belong nowhere");
    let ring = world
        .found_organization(FoundInput {
            dynamic: false,
            input_id: "found:ring".into(),
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
            name: "Ring".into(),
            founders: vec![PersonId(2), PersonId(3)],
            rivals: vec![],
            offices: vec![],
        })
        .unwrap()
        .organization;
    let firm = OrganizationId(1);
    let held = |world: &World, from: OrganizationId, toward: OrganizationId| {
        world.institutions().organizations[&from]
            .relations
            .iter()
            .find(|relation| relation.target == toward)
            .map(|relation| relation.hostility)
    };
    assert_eq!(world.shift_hostility(ring, firm, 30).unwrap(), 30);
    assert_eq!(held(&world, ring, firm), Some(30));
    // One way: the firm holds nothing against the ring for it.
    assert_eq!(held(&world, firm, ring).unwrap_or(0), 0);
    assert_eq!(world.shift_hostility(ring, firm, 90).unwrap(), 100);
    assert_eq!(world.shift_hostility(ring, firm, -40).unwrap(), 60);
    world.validate().unwrap();
    // Back to nothing: no relation is kept for it.
    assert_eq!(world.shift_hostility(ring, firm, -100).unwrap(), 0);
    assert_eq!(held(&world, ring, firm), None);
    world.validate().unwrap();
    // Not against itself, nor an organization unknown.
    assert!(world.shift_hostility(ring, ring, 10).is_err());
    assert!(world.shift_hostility(ring, OrganizationId(99), 10).is_err());
    assert!(world.shift_hostility(OrganizationId(99), ring, 10).is_err());
}

/// A saved founding is held to what a founding must be: a world whose
/// receipt names no founders, founders out of order, somebody unknown or
/// never a member, or a rival out of bounds does not load.
#[test]
fn a_saved_founding_is_held_to_what_a_founding_must_be() {
    use fde_core::world::FoundInput;
    let mut raw = serde_json::to_value(fixture(false)).unwrap();
    for id in ["2", "3"] {
        raw["people"][id]["relations"]["membership"] = serde_json::Value::Null;
    }
    raw["institutions"]["organizations"]["1"]["members"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["person"] == 1);
    let mut world: World = serde_json::from_value(raw).expect("two people who belong nowhere");
    world
        .found_organization(FoundInput {
            dynamic: false,
            input_id: "found:ring".into(),
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
            name: "Ring".into(),
            founders: vec![PersonId(2), PersonId(3)],
            rivals: vec![(OrganizationId(1), 60)],
            offices: vec![],
        })
        .unwrap();
    let saved = serde_json::to_value(&world).unwrap();
    assert!(serde_json::from_value::<World>(saved.clone()).is_ok());
    fn input(raw: &mut serde_json::Value) -> &mut serde_json::Value {
        &mut raw["founding_journal"]["receipts"][0]["input"]
    }
    type Edit = Box<dyn Fn(&mut serde_json::Value)>;
    let edits: Vec<(&str, Edit)> = vec![
        (
            "no founders",
            Box::new(|raw| input(raw)["founders"] = serde_json::json!([])),
        ),
        (
            "one founder",
            Box::new(|raw| input(raw)["founders"] = serde_json::json!([2])),
        ),
        (
            "out of order",
            Box::new(|raw| input(raw)["founders"] = serde_json::json!([3, 2])),
        ),
        (
            "unknown",
            Box::new(|raw| input(raw)["founders"] = serde_json::json!([2, 99])),
        ),
        (
            "never a member",
            Box::new(|raw| input(raw)["founders"] = serde_json::json!([1, 2])),
        ),
        (
            "no name of input",
            Box::new(|raw| input(raw)["input_id"] = serde_json::json!(" ")),
        ),
        (
            "no source",
            Box::new(|raw| input(raw)["source"] = serde_json::json!("")),
        ),
        (
            "rival out of bounds",
            Box::new(|raw| input(raw)["rivals"] = serde_json::json!([[1, 0]])),
        ),
        (
            "rival unknown",
            Box::new(|raw| input(raw)["rivals"] = serde_json::json!([[99, 60]])),
        ),
    ];
    for (name, edit) in edits {
        let mut raw = saved.clone();
        edit(&mut raw);
        assert!(
            serde_json::from_value::<World>(raw).is_err(),
            "{name} loads"
        );
    }
    // Founders who left or died since still stand.
    let mut later = world.clone();
    later
        .record_departure(fde_core::world::DepartureInput {
            input_id: "left:3".into(),
            subject: PersonId(3),
            organization: OrganizationId(2),
            observed_at: later.tick(),
            source: "host".into(),
            proof: "rule".into(),
        })
        .unwrap();
    assert!(serde_json::from_value::<World>(serde_json::to_value(&later).unwrap()).is_ok());
}

/// A founding begins a membership like a joining does: whoever left an
/// organization may found another, and a founder may leave what they
/// founded, whenever other people came and went before.
#[test]
fn a_founder_s_membership_is_on_record_like_any_other() {
    use fde_core::world::{DepartureInput, FoundInput, JoinInput};
    let mut world = fixture(false);
    let leaves = |world: &mut World, id: &str, person: u64, organization: u64| {
        world.record_departure(DepartureInput {
            input_id: id.into(),
            subject: PersonId(person),
            organization: OrganizationId(organization),
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
        })
    };
    world.set_tick(Tick::new(1)).unwrap();
    leaves(&mut world, "left:2", 2, 1).unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    leaves(&mut world, "left:3", 3, 1).unwrap();
    // Both left an organization before; they found one.
    world.set_tick(Tick::new(3)).unwrap();
    let ring = world
        .found_organization(FoundInput {
            dynamic: false,
            input_id: "found:ring".into(),
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
            name: "Ring".into(),
            founders: vec![PersonId(2), PersonId(3)],
            rivals: vec![],
            offices: vec![],
        })
        .expect("whoever left may found")
        .organization;
    assert_eq!(world.foundings()[0].departures_before, 2);
    // A founder leaves it, at the tick it was founded and later.
    let mut at_once = world.clone();
    leaves(&mut at_once, "left:ring:3:at-once", 3, ring.0).expect("a founder leaves at once");
    world.set_tick(Tick::new(4)).unwrap();
    leaves(&mut world, "left:ring:3", 3, ring.0).expect("a founder leaves");
    assert_eq!(world.people()[&PersonId(3)].relations.membership, None);
    // And comes back by joining.
    world.set_tick(Tick::new(5)).unwrap();
    world
        .record_joining(JoinInput {
            input_id: "joined:ring:3".into(),
            subject: PersonId(3),
            organization: ring,
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
            loyalty: None,
        })
        .expect("a founder joins again");
    for world in [&world, &at_once] {
        let saved = serde_json::to_value(world).unwrap();
        assert_eq!(&serde_json::from_value::<World>(saved).unwrap(), world);
    }
    // Where a founding sits among the departures is checked on loading.
    let mut raw = serde_json::to_value(&world).unwrap();
    raw["founding_journal"]["receipts"][0]["departures_before"] = serde_json::json!(9);
    assert!(serde_json::from_value::<World>(raw).is_err());
}

/// Who controls an organization from inside is read from those who
/// exercise its offices now: a suspended holder does not, whoever covers
/// for them does; and where two organizations both qualify, the one its
/// office holders are more loyal to, or neither.
#[test]
fn control_from_inside_goes_by_who_exercises_the_offices() {
    use fde_core::world::AffiliateInput;
    // Two further organizations with nobody in them.
    let mut raw = serde_json::to_value(fixture(false)).unwrap();
    for (id, name) in [(2, "Ring"), (3, "Crew")] {
        let mut other = raw["institutions"]["organizations"]["1"].clone();
        other["id"] = serde_json::json!(id);
        other["name"] = serde_json::json!(name);
        for list in [
            "members",
            "offices",
            "assets",
            "board_weights",
            "resources",
            "capacities",
            "contracts",
        ] {
            other[list] = serde_json::json!([]);
        }
        other["governance"] = serde_json::to_value(GovernancePolicy::Council {
            quorum: 1,
            majority: 1,
        })
        .unwrap();
        raw["institutions"]["organizations"][id.to_string()] = other;
    }
    let mut world: World = serde_json::from_value(raw).expect("a world with three organizations");
    let (guard, ring, crew) = (OrganizationId(1), OrganizationId(2), OrganizationId(3));
    let (boss, deputy) = (PersonId(1), PersonId(2));
    let serves = |world: &mut World, subject: PersonId, organization, loyalty| {
        world
            .affiliate(AffiliateInput {
                subject,
                organization,
                secret: true,
                loyalty,
            })
            .unwrap();
    };
    // The commander is the ring's more than the guard's.
    serves(&mut world, boss, ring, 90);
    world.shift_loyalty(boss, None, -50).unwrap();
    assert_eq!(world.controller_of(guard), Some(ring));
    // And the crew's too, less: the ring has it. Equally: neither.
    serves(&mut world, boss, crew, 80);
    assert_eq!(world.controller_of(guard), Some(ring));
    world.shift_loyalty(boss, Some(crew), 10).unwrap();
    assert_eq!(world.controller_of(guard), None);
    world.end_affiliation(boss, crew).unwrap();
    assert_eq!(world.controller_of(guard), Some(ring));
    // Detained, the commander is suspended and Person 2 covers: the
    // office is exercised by somebody who is only the guard's.
    world.set_tick(Tick::new(1)).unwrap();
    world
        .apply_status(input("arrest", 1, 1, LifeChange::Detained))
        .unwrap();
    let office = &world.institutions().organizations[&guard].offices[0];
    assert!(office.titular[0].suspended && office.acting[0].person == deputy);
    assert_eq!(world.controller_of(guard), None);
    // Whoever covers is the crew's: the crew has it now.
    serves(&mut world, deputy, crew, 90);
    world.shift_loyalty(deputy, None, -50).unwrap();
    assert_eq!(world.controller_of(guard), Some(crew));
    world.validate().unwrap();
}

/// What somebody feels for their main organization belongs to that
/// membership: ended, it stays on the row; nowhere, they are at the
/// ordinary full with nothing seen of them; a joining begins at what the
/// host passes (user, 2026-12-16: "Start fresh, keep the old on record").
#[test]
fn loyalty_belongs_to_a_membership() {
    use fde_core::world::{DepartureInput, FoundInput, JoinInput};
    let mut world = fixture(false);
    let (one, two, three) = (PersonId(1), PersonId(2), PersonId(3));
    let leaves = |world: &mut World, id: &str, person: PersonId, organization: OrganizationId| {
        world.record_departure(DepartureInput {
            input_id: id.into(),
            subject: person,
            organization,
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
        })
    };
    let joins = |world: &mut World, id: &str, person: PersonId, organization, loyalty| {
        world.record_joining(JoinInput {
            input_id: id.into(),
            subject: person,
            organization,
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
            loyalty,
        })
    };
    let felt = |world: &World, organization: OrganizationId, person: PersonId| -> Vec<Option<u8>> {
        world.institutions().organizations[&organization]
            .members
            .iter()
            .filter(|row| row.person == person)
            .map(|row| row.felt)
            .collect()
    };
    let first = OrganizationId(1);
    world.shift_loyalty(two, None, -70).unwrap();
    world.shift_seen_loyalty(one, two, -40).unwrap();
    world.shift_loyalty(three, None, -20).unwrap();
    assert_eq!(felt(&world, first, two), vec![None]);
    world.set_tick(Tick::new(1)).unwrap();
    leaves(&mut world, "left:2", two, first).unwrap();
    leaves(&mut world, "left:3", three, first).unwrap();
    // What was felt is on the ended rows, and they are back at full.
    assert_eq!(felt(&world, first, two), vec![Some(30)]);
    assert_eq!(felt(&world, first, three), vec![Some(80)]);
    assert_eq!(world.loyalty(two, None), 100);
    assert_eq!(world.seen_loyalty(one, two), 100);
    // Founders begin full.
    world.set_tick(Tick::new(2)).unwrap();
    let ring = world
        .found_organization(FoundInput {
            dynamic: false,
            input_id: "found:ring".into(),
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
            name: "Ring".into(),
            founders: vec![two, three],
            rivals: vec![],
            offices: vec![],
        })
        .unwrap()
        .organization;
    assert_eq!(world.loyalty(three, None), 100);
    world.shift_loyalty(three, None, -45).unwrap();
    world.shift_seen_loyalty(two, three, -10).unwrap();
    world.set_tick(Tick::new(3)).unwrap();
    leaves(&mut world, "left:ring:3", three, ring).unwrap();
    assert_eq!(felt(&world, ring, three), vec![Some(55)]);
    // A joining begins at what is passed, or full; never past 100.
    world.set_tick(Tick::new(4)).unwrap();
    let mut plain = world.clone();
    joins(&mut plain, "joined:3", three, first, None).unwrap();
    assert_eq!(plain.loyalty(three, None), 100);
    assert!(joins(&mut world.clone(), "joined:3", three, first, Some(101)).is_err());
    joins(&mut world, "joined:3", three, first, Some(40)).unwrap();
    assert_eq!(world.loyalty(three, None), 40);
    assert_eq!(world.seen_loyalty(two, three), 100);
    // The earlier membership keeps what was felt under it.
    assert_eq!(felt(&world, first, three), vec![Some(80), None]);
    world.validate().unwrap();
    let saved = serde_json::to_value(&world).unwrap();
    assert_eq!(serde_json::from_value::<World>(saved).unwrap(), world);
}

/// An organization that was founded may have seats held even in custody:
/// its founders take them at the founding, a further one is opened later,
/// and neither an appointment nor being taken in is barred by custody.
/// Every other office keeps the standing rule (user, 2026-12-16: "regarded
/// as leaders even under custody", "Founded ones only").
#[test]
fn a_founded_organization_opens_an_account_of_its_own() {
    use fde_core::{
        economy::{AccountOwner, StockLocation},
        world::{DepartureInput, FoundInput},
    };
    let mut world = fixture(false);
    let founders = vec![PersonId(2), PersonId(3)];
    world.set_tick(Tick::new(1)).unwrap();
    for person in &founders {
        world
            .record_departure(DepartureInput {
                input_id: format!("left:{}", person.0),
                subject: *person,
                organization: OrganizationId(1),
                observed_at: world.tick(),
                source: "host".into(),
                proof: "rule".into(),
            })
            .unwrap();
    }
    let ring = world
        .found_organization(FoundInput {
            dynamic: false,
            input_id: "found:ring".into(),
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
            name: "Ring".into(),
            founders,
            rivals: vec![],
            offices: vec![],
        })
        .unwrap()
        .organization;
    world.set_tick(Tick::new(2)).unwrap();
    let (here, there) = (StockLocation(1), StockLocation(2));
    let account = world.open_account(ring, here).unwrap();
    let row = world.economy().accounts[&account].clone();
    assert_eq!(row.owner, AccountOwner::Organization(ring));
    assert_eq!(row.location, Some(here));
    assert!(row.balances.is_empty());
    let event = &world.economy().ownership_history(account).unwrap()[0];
    assert_eq!((event.tick, event.previous_owner), (Tick::new(2), None));
    // One at a place; another at another. None for one that was not
    // founded, or that is not there; a refusal changes nothing.
    let before = world.clone();
    assert!(world.open_account(ring, here).is_err());
    assert!(world.open_account(OrganizationId(1), there).is_err());
    assert!(world.open_account(OrganizationId(99), there).is_err());
    assert_eq!(world, before);
    assert_ne!(world.open_account(ring, there).unwrap(), account);
    world.validate().unwrap();
    let saved = serde_json::to_value(&world).unwrap();
    assert_eq!(serde_json::from_value::<World>(saved).unwrap(), world);
}

#[test]
fn a_founded_organization_has_seats_held_even_in_custody() {
    use fde_core::world::{
        AppointInput, DepartureInput, DeposeInput, FoundInput, FoundOffice, OpenOfficeInput,
    };
    let mut world = fixture(false);
    let (two, three) = (PersonId(2), PersonId(3));
    world.set_tick(Tick::new(1)).unwrap();
    for person in [two, three] {
        world
            .record_departure(DepartureInput {
                input_id: format!("left:{}", person.0),
                subject: person,
                organization: OrganizationId(1),
                observed_at: world.tick(),
                source: "host".into(),
                proof: "rule".into(),
            })
            .unwrap();
        world
            .apply_status(input(
                &format!("held:{}", person.0),
                person.0,
                1,
                LifeChange::Detained,
            ))
            .unwrap();
    }
    world.set_tick(Tick::new(2)).unwrap();
    let founding = |holder: PersonId, held_in_custody: bool| FoundInput {
        dynamic: false,
        input_id: "found:ring".into(),
        observed_at: Tick::new(2),
        source: "host".into(),
        proof: "rule".into(),
        name: "Ring".into(),
        founders: vec![two, three],
        rivals: vec![],
        offices: vec![FoundOffice {
            name: "leader".into(),
            holder,
            held_in_custody,
        }],
    };
    // The holder is a founder; held, they sit only in a seat so marked.
    assert!(
        world
            .clone()
            .found_organization(founding(PersonId(1), true))
            .is_err()
    );
    assert!(
        world
            .clone()
            .found_organization(founding(two, false))
            .is_err()
    );
    let ring = world
        .found_organization(founding(two, true))
        .unwrap()
        .organization;
    let offices = |world: &World| world.institutions().organizations[&ring].offices.clone();
    let leader = offices(&world)[0].clone();
    assert!(leader.held_in_custody);
    assert_eq!(leader.name, "leader");
    assert_eq!(leader.titular.len(), 1);
    assert_eq!(leader.titular[0].person, two);
    assert!(!leader.titular[0].suspended);
    // A further seat, on an organization that was founded only.
    world.set_tick(Tick::new(3)).unwrap();
    let opening = |organization: OrganizationId| OpenOfficeInput {
        input_id: "seat:ring:2".into(),
        organization,
        name: "lieutenant".into(),
        held_in_custody: true,
        observed_at: Tick::new(3),
        source: "host".into(),
        proof: "rule".into(),
    };
    assert!(
        world
            .clone()
            .open_office(opening(OrganizationId(1)))
            .is_err()
    );
    let seat = world.open_office(opening(ring)).unwrap();
    assert_eq!(world.open_office(opening(ring)).unwrap(), seat);
    assert_ne!(seat.office, leader.id);
    world
        .record_appointment(AppointInput {
            input_id: "seated:3".into(),
            subject: three,
            organization: ring,
            office: seat.office,
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
        })
        .expect("somebody held takes a seat so marked");
    // Let go and taken in again: the seat is neither suspended nor covered.
    world.set_tick(Tick::new(4)).unwrap();
    world
        .apply_status(input("freed:2", 2, 4, LifeChange::Released))
        .unwrap();
    world.set_tick(Tick::new(5)).unwrap();
    world
        .apply_status(input("held:2:again", 2, 5, LifeChange::Detained))
        .unwrap();
    let leader = offices(&world)[0].clone();
    assert!(!leader.titular[0].suspended && leader.titular[0].end.is_none());
    assert!(leader.acting.is_empty());
    // Deposed by somebody who is held too.
    world.set_tick(Tick::new(6)).unwrap();
    world
        .record_deposition(DeposeInput {
            input_id: "deposed:2".into(),
            subject: two,
            organization: ring,
            office: leader.id,
            successor: Some(three),
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
        })
        .expect("a held lieutenant takes the leader's seat");
    let leader = offices(&world)[0].clone();
    assert!(
        leader
            .titular
            .iter()
            .any(|row| row.person == three && row.end.is_none())
    );
    world.validate().unwrap();
    let saved = serde_json::to_value(&world).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(saved.clone()).unwrap(),
        world
    );
    // Whoever sits in such a seat may leave or die, from either way of
    // making one, and the seat's whole service is accounted for.
    let leave = |world: &mut World, person: PersonId| {
        world.record_departure(DepartureInput {
            input_id: format!("left:ring:{}", person.0),
            subject: person,
            organization: ring,
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
        })
    };
    world.set_tick(Tick::new(7)).unwrap();
    let mut left = world.clone();
    let receipt = leave(&mut left, three).expect("whoever sits in two seats leaves both");
    assert_eq!(receipt.ended_service.len(), 2);
    let mut dead = world.clone();
    dead.apply_status(input("died:3", 3, 7, LifeChange::Dead))
        .unwrap();
    for world in [&left, &dead] {
        world.validate().unwrap();
        let saved = serde_json::to_value(world).unwrap();
        assert_eq!(&serde_json::from_value::<World>(saved).unwrap(), world);
    }
    // Service nothing accounts for is refused.
    let mut raw = serde_json::to_value(&left).unwrap();
    raw["institutions"]["organizations"][ring.0.to_string()]["offices"][0]["titular"][0]["start"] =
        serde_json::json!(3);
    assert!(serde_json::from_value::<World>(raw).is_err());
    // The mark is of a founded organization's office only.
    let mut raw = saved;
    raw["institutions"]["organizations"]["1"]["offices"][0]["held_in_custody"] =
        serde_json::json!(true);
    assert!(serde_json::from_value::<World>(raw).is_err());
}
