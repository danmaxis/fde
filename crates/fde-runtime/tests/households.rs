//! Generated worlds assign their people to households from the seed.

use std::collections::BTreeSet;

use fde_runtime::{LaboratoryKind, LaboratoryOptions, Runtime, RuntimeError, Scenario};
use fde_types::PersonId;

fn generated(seed: u64, household_size: u32) -> Result<Scenario, RuntimeError> {
    Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeRegional,
        seed,
        LaboratoryOptions {
            population: 8,
            household_size,
        },
        None,
    )
}

fn households(scenario: &Scenario) -> Vec<Vec<PersonId>> {
    scenario
        .world
        .households()
        .iter()
        .map(|household| household.members.clone())
        .collect()
}

#[test]
fn a_generated_world_assigns_everyone_to_a_household_from_the_seed() {
    let scenario = generated(1517, 3).unwrap();
    let all = households(&scenario);
    let people: BTreeSet<_> = scenario.world.people().keys().copied().collect();
    let housed: Vec<_> = all.iter().flatten().copied().collect();
    assert_eq!(housed.len(), people.len());
    assert_eq!(housed.iter().copied().collect::<BTreeSet<_>>(), people);
    assert!(all.iter().all(|members| (1..=3).contains(&members.len())));
    assert!(all.iter().filter(|members| members.len() == 3).count() >= 2);
    scenario.world.validate().unwrap();
    // The same seed gives the same households; another seed may not.
    assert_eq!(households(&generated(1517, 3).unwrap()), all);
    assert_ne!(households(&generated(1518, 3).unwrap()), all);
    // It runs, and a reset to another seed keeps the rule.
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(4).unwrap();
    assert_eq!(runtime.world().households().len(), all.len());
    runtime.reset(1518).unwrap();
    assert_eq!(
        runtime
            .world()
            .households()
            .iter()
            .map(|household| household.members.clone())
            .collect::<Vec<_>>(),
        households(&generated(1518, 3).unwrap())
    );
}

#[test]
fn no_households_unless_asked_and_a_size_must_be_feasible() {
    let scenario = generated(1517, 0).unwrap();
    assert!(scenario.world.households().is_empty());
    let json = serde_json::to_value(&scenario).unwrap();
    assert!(json["world"].get("household_store").is_none());
    assert!(json["laboratory_options"].get("household_size").is_none());
    // Options written before households existed still load.
    let options: LaboratoryOptions = serde_json::from_str(r#"{"population":8}"#).unwrap();
    assert_eq!(options.household_size, 0);
    for size in [1, 9, 1_000] {
        assert!(matches!(
            generated(1517, size),
            Err(RuntimeError::InvalidScenario)
        ));
    }
}
