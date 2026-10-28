use fde_runtime::{ExecutionLimits, LaboratoryOptions, Runtime, RuntimeError, Scenario};
use fde_types::{PersonId, ResourceId};

#[test]
fn configurable_population_crosses_the_former_limit_and_scales_finite_supply() {
    let scenario =
        Scenario::laboratory_with_options(42, LaboratoryOptions { population: 101 }).unwrap();
    assert_eq!(scenario.world.people().len(), 101);
    assert_eq!(scenario.config.actors.len(), 101);
    assert_eq!(scenario.accounts.len(), 102);
    let shop = &scenario.world.economy().accounts[&scenario.accounts[0]];
    assert_eq!(shop.balances[&ResourceId(1)].available.scaled(), 10_100_000);
    assert_eq!(shop.balances[&ResourceId(2)].available.scaled(), 10_100_000);
    Runtime::new(scenario).unwrap();
}

#[test]
fn default_population_preserves_the_existing_fixture_and_prefix_needs() {
    let default = Scenario::laboratory(42).unwrap();
    let explicit = Scenario::laboratory_with_options(42, LaboratoryOptions::default()).unwrap();
    assert_eq!(default, explicit);
    let larger =
        Scenario::laboratory_with_options(42, LaboratoryOptions { population: 31 }).unwrap();
    for id in 1..=30 {
        assert_eq!(
            default.world.people()[&PersonId(id)],
            larger.world.people()[&PersonId(id)]
        );
    }
}

#[test]
fn reset_and_save_keep_population_and_original_tuning() {
    let mut scenario =
        Scenario::laboratory_with_options(42, LaboratoryOptions { population: 1 }).unwrap();
    scenario.config.max_ticks = 7;
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step().unwrap();
    let mut loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    loaded.reset(77).unwrap();
    assert_eq!(loaded.world().people().len(), 1);
    assert_eq!(loaded.config().actors, vec![PersonId(1)]);
    assert_eq!(loaded.config().max_ticks, 7);
    assert_eq!(
        loaded.scenario().laboratory_options,
        Some(LaboratoryOptions { population: 1 })
    );
    loaded.world().validate().unwrap();
}

#[test]
fn zero_and_overflowing_population_are_rejected_before_generation() {
    for population in [0, usize::MAX] {
        assert_eq!(
            Scenario::laboratory_with_options(42, LaboratoryOptions { population }),
            Err(RuntimeError::InvalidScenario)
        );
    }
}

#[test]
fn declared_population_must_match_actual_entities() {
    let scenario = Scenario::laboratory(42).unwrap();
    let mut wire = serde_json::to_value(scenario).unwrap();
    wire["laboratory_options"]["population"] = 101.into();
    let forged: Scenario = serde_json::from_value(wire).unwrap();
    assert!(matches!(
        Runtime::new(forged),
        Err(RuntimeError::InvalidScenario)
    ));
}

#[test]
fn provisional_old_save_schema_is_rejected_before_population_fields_are_decoded() {
    let runtime = Runtime::new(Scenario::laboratory(42).unwrap()).unwrap();
    let mut old: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    old["canonical"]["schema_version"] = 1.into();
    old["scenario"]
        .as_object_mut()
        .unwrap()
        .remove("laboratory_options");
    assert!(matches!(
        Runtime::load_json(&old.to_string()),
        Err(RuntimeError::InvalidSnapshot)
    ));
}

#[test]
fn host_population_limits_are_optional_noncanonical_and_survive_reset() {
    let scenario =
        Scenario::laboratory_with_options(42, LaboratoryOptions { population: 1 }).unwrap();
    let limits = ExecutionLimits {
        max_people: Some(1),
        max_automated_actors: Some(1),
    };
    let mut bounded = Runtime::new_with_limits(scenario.clone(), limits).unwrap();
    let unbounded = Runtime::new(scenario).unwrap();
    assert_eq!(bounded.save_json().unwrap(), unbounded.save_json().unwrap());
    let before = bounded.save_json().unwrap();
    assert_eq!(
        bounded.reset_laboratory(77, 2),
        Err(RuntimeError::LimitExceeded)
    );
    assert_eq!(bounded.save_json().unwrap(), before);
    bounded.reset(77).unwrap();
    assert_eq!(
        bounded.reset_laboratory(78, 2),
        Err(RuntimeError::LimitExceeded)
    );
    assert!(matches!(
        Runtime::laboratory(
            42,
            LaboratoryOptions {
                population: usize::MAX
            },
            limits
        ),
        Err(RuntimeError::LimitExceeded)
    ));
}

#[test]
fn reset_preserves_explicit_actor_selection_instead_of_enrolling_everyone() {
    let mut scenario =
        Scenario::laboratory_with_options(42, LaboratoryOptions { population: 3 }).unwrap();
    scenario.config.actors = vec![PersonId(2)];
    let mut runtime = Runtime::new_with_limits(
        scenario,
        ExecutionLimits {
            max_people: None,
            max_automated_actors: Some(1),
        },
    )
    .unwrap();
    runtime.reset_laboratory(77, 4).unwrap();
    assert_eq!(runtime.config().actors, vec![PersonId(2)]);
    runtime.step().unwrap();
    assert!(
        runtime
            .world()
            .people()
            .values()
            .all(|person| person.last_need_update == Some(fde_types::Tick::new(1)))
    );
    runtime.reset_laboratory(78, 1).unwrap();
    assert!(runtime.config().actors.is_empty());
}

#[test]
fn explicit_selection_stays_explicit_after_shrinking_to_that_same_population() {
    let mut scenario =
        Scenario::laboratory_with_options(42, LaboratoryOptions { population: 3 }).unwrap();
    scenario.config.actors = vec![PersonId(1)];
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.reset_laboratory(77, 1).unwrap();
    runtime = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    runtime.reset_laboratory(78, 4).unwrap();
    assert_eq!(runtime.config().actors, vec![PersonId(1)]);
}

#[test]
fn construction_supports_three_thousand_people_without_a_replacement_ceiling() {
    let runtime = Runtime::laboratory(
        42,
        LaboratoryOptions { population: 3_000 },
        ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(runtime.world().people().len(), 3_000);
    assert_eq!(runtime.config().actors.len(), 3_000);
    assert!(runtime.config().max_events >= 3_000 * 240 * 8);
}
