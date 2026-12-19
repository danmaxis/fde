//! Residence records of the laboratory fixtures (gap round after data wave 3).
//!
//! The laboratory scenario builders now record each person's start region as
//! `relations.residence` when a host space exists, and leave it `None` without
//! a space. Residence is canonical and auditable, but no core rule reads it, so
//! two otherwise identical runs must behave the same whether or not it is
//! recorded.
use fde_core::world::World;
use fde_runtime::{LaboratoryKind, LaboratoryOptions, LaboratorySpace, Runtime, Scenario};
use fde_types::{LocationId, PersonId};
use serde_json::Value;

const POPULATION: usize = 6;
const SEED: u64 = 7;

fn options() -> LaboratoryOptions {
    LaboratoryOptions {
        population: POPULATION,
        household_size: 0,
    }
}

/// A host space whose declared start regions are the FDE-15 logical sites
/// (1..=3), so the same fixture serves every laboratory kind. The market is the
/// FDE-15 market site.
fn space() -> LaboratorySpace {
    LaboratorySpace {
        source: "host".into(),
        market: Some(LocationId(2)),
        locations: (1..=POPULATION as u64)
            .map(|id| {
                let region = match id {
                    1 | 2 => 1,
                    3 => 2,
                    _ => 3,
                };
                (PersonId(id), LocationId(region))
            })
            .collect(),
    }
}

const ALL_KINDS: [LaboratoryKind; 4] = [
    LaboratoryKind::Standard,
    LaboratoryKind::FuelShortage,
    LaboratoryKind::Fde15,
    LaboratoryKind::DailyLife,
];

#[test]
fn both_laboratory_families_record_the_start_region_as_residence() {
    for kind in ALL_KINDS {
        let declared = space();
        let scenario =
            Scenario::laboratory_of_kind(kind, SEED, options(), Some(declared.clone())).unwrap();
        assert_eq!(
            scenario.world.people().len(),
            POPULATION,
            "{kind:?} builds the declared population"
        );
        for (actor, region) in &declared.locations {
            let person = &scenario.world.people()[actor];
            assert_eq!(
                person.relations.residence,
                Some(*region),
                "{kind:?} records {actor:?}'s start region as residence"
            );
        }
    }
}

#[test]
fn a_scenario_without_a_space_records_no_residence() {
    // Daily life declares its own logical space even when the host supplies
    // none, so only the kinds that accept "no space" can keep residence unknown.
    for kind in [
        LaboratoryKind::Standard,
        LaboratoryKind::FuelShortage,
        LaboratoryKind::Fde15,
    ] {
        let scenario = Scenario::laboratory_of_kind(kind, SEED, options(), None).unwrap();
        assert!(scenario.laboratory_space.is_none(), "{kind:?} has no space");
        for person in scenario.world.people().values() {
            assert_eq!(
                person.relations.residence, None,
                "{kind:?} without a space keeps residence unknown"
            );
        }
    }
}

#[test]
fn daily_life_records_the_space_it_declares_when_the_host_supplies_none() {
    let scenario =
        Scenario::laboratory_of_kind(LaboratoryKind::DailyLife, SEED, options(), None).unwrap();
    let space = scenario
        .laboratory_space
        .as_ref()
        .expect("daily life always declares a logical space");
    for person in scenario.world.people().keys() {
        assert_eq!(
            scenario.world.people()[person].relations.residence,
            space.locations.get(person).copied(),
            "daily life records its declared start region as residence"
        );
    }
}

/// Serialize a world and blank every residence, so two worlds can be compared
/// on everything a rule can observe without residence.
fn observable(world: &World) -> Value {
    let mut value = serde_json::to_value(world).unwrap();
    for person in value["people"].as_object_mut().unwrap().values_mut() {
        person["relations"]["residence"] = Value::Null;
    }
    value
}

#[test]
fn recording_residence_changes_no_rule_outcome() {
    let scenario =
        Scenario::laboratory_of_kind(LaboratoryKind::Fde15, SEED, options(), Some(space()))
            .unwrap();
    let recorded = scenario.clone();

    // Rebuild the same scenario with every residence cleared. Driving both
    // runtimes must produce the same observable world and the same events.
    let mut stripped: Value = serde_json::to_value(&scenario).unwrap();
    for person in stripped["world"]["people"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        person["relations"]["residence"] = Value::Null;
    }
    let stripped: Scenario = serde_json::from_value(stripped).unwrap();

    let mut with_residence = Runtime::new(recorded).unwrap();
    let mut without_residence = Runtime::new(stripped).unwrap();
    for _ in 0..8 {
        with_residence.step().unwrap();
        without_residence.step().unwrap();
    }
    assert_eq!(
        observable(with_residence.world()),
        observable(without_residence.world()),
        "no rule reads the residence record"
    );
    assert_eq!(
        serde_json::to_value(with_residence.events()).unwrap(),
        serde_json::to_value(without_residence.events()).unwrap(),
        "no event depends on the residence record"
    );
}
