use fde_runtime::{ExecutionLimits, LaboratoryOptions, Runtime, RuntimeError, Scenario};
use fde_types::{PersonId, ResourceId};

#[test]
fn every_same_kind_reset_preserves_applied_tuning_as_the_new_epoch_baseline() {
    use fde_core::people::Need;
    use fde_runtime::{Command, CommandPayload, LaboratoryKind, LaboratorySpace};
    use fde_types::LocationId;
    use std::collections::BTreeMap;

    let scenario = Scenario::laboratory_with_options(
        42,
        LaboratoryOptions {
            population: 1,
            household_size: 0,
        },
    )
    .unwrap();
    let mut runtime = Runtime::new(scenario).unwrap();
    let mut tuned = runtime.config().needs.clone();
    tuned.base_decay.insert(Need::Energy, 9);
    runtime
        .enqueue(Command::new(
            "tune-before-reset",
            &runtime,
            CommandPayload::SetNeeds {
                revision: 1,
                config: tuned.clone(),
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    assert_eq!(runtime.config().needs, tuned);
    let save = runtime.save_json().unwrap();
    let space = LaboratorySpace {
        source: "reset-test.v1".into(),
        market: Some(LocationId(2)),
        locations: BTreeMap::from([(PersonId(1), LocationId(1))]),
    };
    for method in 0..5 {
        let mut loaded = Runtime::load_json(&save).unwrap();
        assert_eq!(loaded.config().needs, tuned, "loaded tuning before reset");
        match method {
            0 => loaded.reset(77),
            1 => loaded.reset_laboratory(77, 2),
            2 => loaded.reset_laboratory_with_space(77, 2, space.clone()),
            3 => loaded.reset_laboratory_kind(LaboratoryKind::Standard, 77, 2, None),
            _ => loaded.reset_laboratory_kind(LaboratoryKind::Standard, 77, 2, Some(space.clone())),
        }
        .unwrap();
        assert_eq!(loaded.config().needs, tuned, "reset method {method}");
        assert_eq!(loaded.scenario().config.needs, tuned);
        assert_eq!(loaded.epoch(), runtime.epoch() + 1);
        assert_eq!(loaded.needs_revision(), 0);
        assert!(loaded.input_log().is_empty());
        loaded.step().unwrap();
        let restored = Runtime::load_json(&loaded.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), restored.state_hash().unwrap());
        assert_eq!(restored.config().needs, tuned);
    }
}

#[test]
fn configurable_population_crosses_the_former_limit_and_scales_finite_supply() {
    let scenario = Scenario::laboratory_with_options(
        42,
        LaboratoryOptions {
            population: 101,
            household_size: 0,
        },
    )
    .unwrap();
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
    let larger = Scenario::laboratory_with_options(
        42,
        LaboratoryOptions {
            population: 31,
            household_size: 0,
        },
    )
    .unwrap();
    for id in 1..=30 {
        assert_eq!(
            default.world.people()[&PersonId(id)],
            larger.world.people()[&PersonId(id)]
        );
    }
}

#[test]
fn reset_and_save_keep_population_and_original_tuning() {
    let mut scenario = Scenario::laboratory_with_options(
        42,
        LaboratoryOptions {
            population: 1,
            household_size: 0,
        },
    )
    .unwrap();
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
        Some(LaboratoryOptions {
            population: 1,
            household_size: 0
        })
    );
    loaded.world().validate().unwrap();
}

#[test]
fn zero_and_overflowing_population_are_rejected_before_generation() {
    for population in [0, usize::MAX] {
        assert_eq!(
            Scenario::laboratory_with_options(
                42,
                LaboratoryOptions {
                    population,
                    household_size: 0
                }
            ),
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
    let scenario = Scenario::laboratory_with_options(
        42,
        LaboratoryOptions {
            population: 1,
            household_size: 0,
        },
    )
    .unwrap();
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
                population: usize::MAX,
                household_size: 0
            },
            limits
        ),
        Err(RuntimeError::LimitExceeded)
    ));
}

#[test]
fn reset_preserves_explicit_actor_selection_instead_of_enrolling_everyone() {
    let mut scenario = Scenario::laboratory_with_options(
        42,
        LaboratoryOptions {
            population: 3,
            household_size: 0,
        },
    )
    .unwrap();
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
    let mut scenario = Scenario::laboratory_with_options(
        42,
        LaboratoryOptions {
            population: 3,
            household_size: 0,
        },
    )
    .unwrap();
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
        LaboratoryOptions {
            population: 3_000,
            household_size: 0,
        },
        ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(runtime.world().people().len(), 3_000);
    assert_eq!(runtime.config().actors.len(), 3_000);
    assert!(runtime.config().max_events >= 3_000 * 240 * 8);
}
