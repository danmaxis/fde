//! Appointment to a vacant office (arrears plan, A11): the host chooses who,
//! core checks that the office has room and that the person may hold it, and
//! keeps a receipt. Core fills an office by its own succession when a holder
//! dies or leaves; this is the one other way a titular seat begins.

use std::collections::BTreeMap;

use fde_core::{
    economy::Economy,
    institutions::{GovernancePolicy, Institutions, Office, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::Catalogue,
    world::{AppointInput, DepartureInput, JoinInput, World, WorldError},
};
use fde_types::{OfficeId, OrganizationId, PersonId, Tick};

const FIRM: OrganizationId = OrganizationId(1);
const OTHER: OrganizationId = OrganizationId(2);
const COMMAND: OfficeId = OfficeId(1);
const STORES: OfficeId = OfficeId(2);

/// The firm has Persons 1 to 3: Person 1 commands, nobody keeps the stores.
/// Person 4 is of another organization and Person 5 of none.
fn fixture() -> World {
    let mut firm = Organization::new(
        FIRM,
        "firm",
        GovernancePolicy::Hierarchical { office: COMMAND },
    )
    .unwrap();
    for id in 1..=3 {
        firm.add_member(PersonId(id), Tick::ZERO).unwrap();
    }
    firm.define_office(Office::new(COMMAND, "Commander", 1, vec![]))
        .unwrap();
    firm.define_office(Office::new(STORES, "Quartermaster", 1, vec![]))
        .unwrap();
    let mut other = Organization::new(
        OTHER,
        "other",
        GovernancePolicy::Decentralized { local_limit: 1 },
    )
    .unwrap();
    other.add_member(PersonId(4), Tick::ZERO).unwrap();
    let people = (1..=5).map(|id| {
        let mut person = Individual::new(PersonId(id), format!("Person {id}"));
        person.relations.membership = match id {
            1..=3 => Some(FIRM),
            4 => Some(OTHER),
            _ => None,
        };
        (PersonId(id), person)
    });
    let mut world = World::new(
        Tick::ZERO,
        BTreeMap::from_iter(people),
        Economy::new(Catalogue::new(1)),
        Institutions::new([firm, other]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world
        .record_appointment(appoint("seed", 1, COMMAND))
        .unwrap();
    world
}

fn appoint(id: &str, person: u64, office: OfficeId) -> AppointInput {
    AppointInput {
        input_id: id.into(),
        subject: PersonId(person),
        organization: FIRM,
        office,
        observed_at: Tick::ZERO,
        source: "host".into(),
        proof: "rule".into(),
    }
}

fn holders(world: &World, office: OfficeId) -> Vec<u64> {
    world.institutions().organizations[&FIRM]
        .offices
        .iter()
        .find(|row| row.id == office)
        .unwrap()
        .titular
        .iter()
        .filter(|row| row.end.is_none())
        .map(|row| row.person.0)
        .collect()
}

#[test]
fn a_member_is_appointed_to_a_vacant_office_and_it_is_on_record() {
    let mut world = fixture();
    assert_eq!(holders(&world, COMMAND), vec![1]);
    assert_eq!(holders(&world, STORES), Vec::<u64>::new());
    let receipt = world
        .record_appointment(appoint("stores", 2, STORES))
        .unwrap();
    assert_eq!(receipt.sequence, 2);
    assert_eq!(receipt.input, appoint("stores", 2, STORES));
    assert_eq!(holders(&world, STORES), vec![2]);
    let seat = &world.institutions().organizations[&FIRM].offices[1].titular[0];
    assert_eq!(
        (seat.start, seat.temporary, seat.suspended),
        (Tick::ZERO, false, false)
    );
    assert_eq!(world.appointment_receipts().len(), 2);
    // The same input again is the same receipt, and nothing more.
    let again = world
        .record_appointment(appoint("stores", 2, STORES))
        .unwrap();
    assert_eq!(again, receipt);
    assert_eq!(world.appointment_receipts().len(), 2);
    // The same name for something else is refused.
    assert_eq!(
        world.record_appointment(appoint("stores", 3, STORES)),
        Err(WorldError::ConflictingInput)
    );
    // It survives saving, and the saved world is the same world.
    let saved = serde_json::to_string(&world).unwrap();
    let loaded: World = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded, world);
    assert_eq!(holders(&loaded, STORES), vec![2]);
}

#[test]
fn an_appointment_core_cannot_stand_behind_is_refused_and_changes_nothing() {
    let mut world = fixture();
    world
        .record_appointment(appoint("stores", 2, STORES))
        .unwrap();
    let before = world.clone();
    let wrong = [
        // The office is full.
        appoint("a", 3, STORES),
        appoint("b", 3, COMMAND),
        // Not of the organization, or of none.
        appoint("c", 4, STORES),
        appoint("d", 5, STORES),
        // Nobody, and no such office.
        appoint("e", 99, STORES),
        appoint("f", 3, OfficeId(9)),
        // Another tick, and nothing said of where it comes from.
        AppointInput {
            observed_at: Tick::new(3),
            ..appoint("g", 3, STORES)
        },
        AppointInput {
            proof: " ".into(),
            ..appoint("h", 3, STORES)
        },
        AppointInput {
            source: String::new(),
            ..appoint("i", 3, STORES)
        },
        appoint(" ", 3, STORES),
        // No such organization.
        AppointInput {
            organization: OrganizationId(9),
            ..appoint("j", 3, STORES)
        },
    ];
    for input in wrong {
        assert!(
            world.record_appointment(input.clone()).is_err(),
            "{input:?}"
        );
        assert_eq!(world, before, "{input:?}");
    }
}

#[test]
fn a_seat_that_ended_keeps_its_receipt_and_a_receipt_with_no_seat_is_refused() {
    let mut world = fixture();
    world
        .record_appointment(appoint("stores", 2, STORES))
        .unwrap();
    // Person 2 leaves: the seat ends, and what is on record still loads.
    world
        .record_departure(DepartureInput {
            input_id: "left".into(),
            subject: PersonId(2),
            organization: FIRM,
            observed_at: Tick::ZERO,
            source: "host".into(),
            proof: "rule".into(),
        })
        .unwrap();
    assert!(!holders(&world, STORES).contains(&2));
    let saved = serde_json::to_value(&world).unwrap();
    assert!(serde_json::from_value::<World>(saved.clone()).is_ok());
    // A receipt naming somebody who never had the seat is refused on load.
    let mut forged = saved.clone();
    forged["appointment_journal"]["receipts"][1]["input"]["subject"] = serde_json::json!(3);
    assert!(serde_json::from_value::<World>(forged).is_err());
    // So is one out of order, and one named twice.
    let mut reordered = saved.clone();
    reordered["appointment_journal"]["receipts"][1]["sequence"] = serde_json::json!(5);
    assert!(serde_json::from_value::<World>(reordered).is_err());
    let mut twice = saved;
    twice["appointment_journal"]["receipts"][1]["input"]["input_id"] = serde_json::json!("seed");
    assert!(serde_json::from_value::<World>(twice).is_err());
}

/// Offices are replayed from where the world began through every recorded
/// cause. An appointment is one of them, whenever it falls.
#[test]
fn appointments_are_replayed_with_departures_and_joinings_in_order() {
    let leave = |world: &mut World, id: &str, who: u64, tick: u64| {
        world.record_departure(DepartureInput {
            input_id: id.into(),
            subject: PersonId(who),
            organization: FIRM,
            observed_at: Tick::new(tick),
            source: "host".into(),
            proof: "rule".into(),
        })
    };
    let at = |tick: u64, input: AppointInput| AppointInput {
        observed_at: Tick::new(tick),
        ..input
    };
    let same_after_loading = |world: &World| {
        let loaded: World = serde_json::from_value(serde_json::to_value(world).unwrap()).unwrap();
        assert_eq!(&loaded, world);
    };
    // The commander, appointed when the world began, leaves at tick 2:
    // Person 2 succeeds, as with any holder.
    let mut world = fixture();
    world.set_tick(Tick::new(2)).unwrap();
    leave(&mut world, "commander", 1, 2).unwrap();
    assert_eq!(holders(&world, COMMAND), vec![2]);
    same_after_loading(&world);
    // Somebody leaves; then one is appointed; then that one leaves.
    let mut world = fixture();
    leave(&mut world, "first", 3, 0).unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    world
        .record_appointment(at(2, appoint("stores", 2, STORES)))
        .unwrap();
    same_after_loading(&world);
    world.set_tick(Tick::new(4)).unwrap();
    leave(&mut world, "second", 2, 4).unwrap();
    assert!(!holders(&world, STORES).contains(&2));
    same_after_loading(&world);
    // Somebody who joined later is appointed, and leaves.
    let mut world = fixture();
    world.set_tick(Tick::new(2)).unwrap();
    world
        .record_joining(JoinInput {
            input_id: "joined".into(),
            subject: PersonId(5),
            organization: FIRM,
            observed_at: Tick::new(2),
            source: "host".into(),
            proof: "rule".into(),
            loyalty: None,
        })
        .unwrap();
    world
        .record_appointment(at(2, appoint("stores", 5, STORES)))
        .unwrap();
    assert_eq!(holders(&world, STORES), vec![5]);
    same_after_loading(&world);
    world.set_tick(Tick::new(4)).unwrap();
    leave(&mut world, "third", 5, 4).unwrap();
    same_after_loading(&world);
}
