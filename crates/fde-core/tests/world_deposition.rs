//! Deposition (arrears plan, A11): a holder is put out of an office by
//! force, and somebody named may take the seat. The host decides that it
//! happens and to whom; core checks the seat and the successor, keeps a
//! receipt and replays it with every other cause of an office changing.

use std::collections::BTreeMap;

use fde_core::{
    economy::Economy,
    institutions::{
        AssignmentEndReason, GovernancePolicy, Institutions, LifecycleMode, Office, Organization,
    },
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::Catalogue,
    world::{AppointInput, DepartureInput, DeposeInput, LifecycleRequest, World, WorldError},
};
use fde_types::{OfficeId, OrganizationId, PersonId, Tick};

const FIRM: OrganizationId = OrganizationId(1);
const OTHER: OrganizationId = OrganizationId(2);
const COMMAND: OfficeId = OfficeId(1);

/// The firm has Persons 1 to 3 and Person 1 commands. Person 4 is of another
/// organization.
fn fixture() -> World {
    fixture_of(false)
}

/// As `fixture`; with `mergeable`, both may be merged and the firm operates.
fn fixture_of(mergeable: bool) -> World {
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
    let mut other = Organization::new(
        OTHER,
        "other",
        GovernancePolicy::Decentralized { local_limit: 1 },
    )
    .unwrap();
    other.add_member(PersonId(4), Tick::ZERO).unwrap();
    if mergeable {
        firm.lifecycle_mode = LifecycleMode::Dynamic;
        other.lifecycle_mode = LifecycleMode::Dynamic;
        firm.capacities = vec![("operating".into(), 1)];
    }
    let people = (1..=4).map(|id| {
        let mut person = Individual::new(PersonId(id), format!("Person {id}"));
        person.relations.membership = Some(if id == 4 { OTHER } else { FIRM });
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
        .record_appointment(AppointInput {
            input_id: "seed".into(),
            subject: PersonId(1),
            organization: FIRM,
            office: COMMAND,
            observed_at: Tick::ZERO,
            source: "host".into(),
            proof: "rule".into(),
        })
        .unwrap();
    world.set_tick(Tick::new(2)).unwrap();
    world
}

fn depose(id: &str, person: u64, successor: Option<u64>) -> DeposeInput {
    DeposeInput {
        input_id: id.into(),
        subject: PersonId(person),
        organization: FIRM,
        office: COMMAND,
        successor: successor.map(PersonId),
        observed_at: Tick::new(2),
        source: "host".into(),
        proof: "rule".into(),
    }
}

fn holders(world: &World) -> Vec<u64> {
    world.institutions().organizations[&FIRM].offices[0]
        .titular
        .iter()
        .filter(|row| row.end.is_none())
        .map(|row| row.person.0)
        .collect()
}

fn same_after_loading(world: &World) {
    let loaded: World = serde_json::from_value(serde_json::to_value(world).unwrap()).unwrap();
    assert_eq!(&loaded, world);
}

#[test]
fn a_holder_is_deposed_and_the_one_named_takes_the_seat() {
    let mut world = fixture();
    let receipt = world.record_deposition(depose("coup", 1, Some(3))).unwrap();
    assert_eq!(receipt.sequence, 1);
    assert_eq!(receipt.input, depose("coup", 1, Some(3)));
    // Not Person 2, whom succession would have taken: the one named.
    assert_eq!(holders(&world), vec![3]);
    let office = &world.institutions().organizations[&FIRM].offices[0];
    let ended: Vec<_> = office
        .history
        .iter()
        .map(|row| (row.person.0, row.end, row.end_reason))
        .collect();
    assert_eq!(
        ended,
        vec![(1, Some(Tick::new(2)), Some(AssignmentEndReason::Deposed))]
    );
    // The deposed stays a member; nothing else of theirs changes.
    assert_eq!(
        world.people()[&PersonId(1)].relations.membership,
        Some(FIRM)
    );
    assert_eq!(world.deposition_receipts().len(), 1);
    // The same input again is the same receipt; the same name for
    // something else is refused.
    assert_eq!(
        world.record_deposition(depose("coup", 1, Some(3))).unwrap(),
        receipt
    );
    assert_eq!(
        world.record_deposition(depose("coup", 3, None)),
        Err(WorldError::ConflictingInput)
    );
    same_after_loading(&world);
    // The one seated leaves later, and the deposed may be seated again.
    world.set_tick(Tick::new(4)).unwrap();
    world
        .record_departure(DepartureInput {
            input_id: "left".into(),
            subject: PersonId(3),
            organization: FIRM,
            observed_at: Tick::new(4),
            source: "host".into(),
            proof: "rule".into(),
        })
        .unwrap();
    same_after_loading(&world);
}

#[test]
fn with_nobody_named_the_seat_is_left_vacant() {
    let mut world = fixture();
    world.record_deposition(depose("out", 1, None)).unwrap();
    assert_eq!(holders(&world), Vec::<u64>::new());
    same_after_loading(&world);
    // And may be filled by appointment afterwards.
    world
        .record_appointment(AppointInput {
            input_id: "after".into(),
            subject: PersonId(2),
            organization: FIRM,
            office: COMMAND,
            observed_at: Tick::new(2),
            source: "host".into(),
            proof: "rule".into(),
        })
        .unwrap();
    assert_eq!(holders(&world), vec![2]);
    same_after_loading(&world);
}

#[test]
fn a_deposition_core_cannot_stand_behind_is_refused_and_changes_nothing() {
    let mut world = fixture();
    let before = world.clone();
    let wrong = [
        // Not a holder, and nobody.
        depose("a", 2, Some(3)),
        depose("b", 99, None),
        // The successor is the deposed, is of another organization, or is nobody.
        depose("c", 1, Some(1)),
        depose("d", 1, Some(4)),
        depose("e", 1, Some(99)),
        // Another tick, no such office or organization, nothing said of its source.
        DeposeInput {
            observed_at: Tick::new(3),
            ..depose("f", 1, Some(3))
        },
        DeposeInput {
            office: OfficeId(9),
            ..depose("g", 1, Some(3))
        },
        DeposeInput {
            organization: OrganizationId(9),
            ..depose("h", 1, Some(3))
        },
        DeposeInput {
            proof: " ".into(),
            ..depose("i", 1, Some(3))
        },
        depose(" ", 1, Some(3)),
    ];
    for input in wrong {
        assert!(world.record_deposition(input.clone()).is_err(), "{input:?}");
        assert_eq!(world, before, "{input:?}");
    }
    // A receipt with no such ending is refused on load.
    world.record_deposition(depose("coup", 1, Some(3))).unwrap();
    let saved = serde_json::to_value(&world).unwrap();
    let mut forged = saved.clone();
    forged["deposition_journal"]["receipts"][0]["input"]["subject"] = serde_json::json!(2);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged = saved;
    forged["deposition_journal"]["receipts"][0]["input"]["successor"] = serde_json::json!(2);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

/// The organization is merged into another and its office goes with it:
/// what was recorded of the seat before stays valid where the office is
/// now, and the seat goes on changing there.
#[test]
fn what_is_on_record_follows_the_office_into_a_merger() {
    let mut world = fixture_of(true);
    world.record_deposition(depose("coup", 1, Some(3))).unwrap();
    let mut request = LifecycleRequest::merge(FIRM, OTHER, PersonId(4), Tick::new(2));
    request.source_authorization.actor = PersonId(3);
    world.merge_organizations(request).unwrap();
    assert!(world.institutions().organizations[&FIRM].dissolved);
    let moved = &world.institutions().organizations[&OTHER].offices;
    assert_eq!(moved.len(), 1);
    assert_eq!(
        moved[0]
            .titular
            .iter()
            .filter(|row| row.end.is_none())
            .map(|row| row.person.0)
            .collect::<Vec<_>>(),
        vec![3]
    );
    world.validate().unwrap();
    same_after_loading(&world);
    // The one seated leaves the successor later.
    world.set_tick(Tick::new(4)).unwrap();
    world
        .record_departure(DepartureInput {
            input_id: "left".into(),
            subject: PersonId(3),
            organization: OTHER,
            observed_at: Tick::new(4),
            source: "host".into(),
            proof: "rule".into(),
        })
        .unwrap();
    world.validate().unwrap();
    same_after_loading(&world);
}
