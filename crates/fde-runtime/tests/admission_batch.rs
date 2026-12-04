use fde_runtime::{LaboratoryOptions, Runtime, Scenario};
use fde_types::PersonId;

#[test]
fn admission_batch_preserves_the_measured_pre_refactor_twelve_tick_hash() {
    let mut runtime = Runtime::new(Scenario::laboratory(42011).unwrap()).unwrap();
    runtime.step_n(12).unwrap();
    assert_eq!(runtime.events().len(), 1080);
    assert_eq!(
        runtime.state_hash().unwrap(),
        "d885ba8d778894a96f7250a6742cd3665413970ee1550af977d8b52a66685647"
    );
}

#[test]
fn a_busy_later_actor_rolls_back_earlier_staged_admissions() {
    let mut world = Scenario::laboratory_with_options(
        42,
        LaboratoryOptions {
            population: 3,
            household_size: 0,
        },
    )
    .unwrap()
    .world;
    let action = world
        .evaluate_bound_actions(PersonId(2))
        .unwrap()
        .selected
        .unwrap()
        .action_id;
    world.start_action(PersonId(2), action).unwrap();
    let before = world.clone();
    assert_eq!(
        world.admit_bound_actions(&[PersonId(1), PersonId(2), PersonId(3)]),
        Err(fde_core::world::WorldError::Busy)
    );
    assert_eq!(world, before);
}

#[test]
fn reconstructed_settlement_index_preserves_busy_behavior_and_wire_state() {
    let mut world = Scenario::laboratory_with_options(
        42,
        LaboratoryOptions {
            population: 1,
            household_size: 0,
        },
    )
    .unwrap()
    .world;
    world.start_action(PersonId(1), 4).unwrap();
    let encoded = serde_json::to_string(&world).unwrap();
    assert!(!encoded.contains("last_action_settlement"));
    let mut loaded: fde_core::world::World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(serde_json::to_string(&loaded).unwrap(), encoded);
    assert_eq!(
        loaded.evaluate_bound_actions(PersonId(1)),
        Err(fde_core::world::WorldError::Busy)
    );
    assert_eq!(
        loaded.start_action(PersonId(1), 4),
        Err(fde_core::world::WorldError::Busy)
    );
    assert_eq!(serde_json::to_string(&loaded).unwrap(), encoded);
}

#[test]
fn composed_admissions_preserve_sequential_choices_and_full_world_state() {
    let scenario = Scenario::laboratory_with_options(
        42,
        LaboratoryOptions {
            population: 3,
            household_size: 0,
        },
    )
    .unwrap();
    let mut sequential = scenario.world.clone();
    let mut expected = Vec::new();
    for &actor in &scenario.config.actors {
        let decision = sequential.evaluate_bound_actions(actor).unwrap();
        let outcome = decision
            .selected
            .as_ref()
            .map(|intent| sequential.start_action(actor, intent.action_id).unwrap());
        expected.push((actor, decision, outcome));
    }
    let mut batch = scenario.world.clone();
    let actual = batch.admit_bound_actions(&scenario.config.actors).unwrap();
    assert_eq!(batch, sequential);
    for (record, (actor, decision, outcome)) in actual.iter().zip(expected) {
        assert_eq!(record.actor, actor);
        assert_eq!(record.decision, decision);
        assert_eq!(
            record
                .transition
                .as_ref()
                .map(|transition| transition.outcome.clone()),
            outcome
        );
    }
    let mut invalid = scenario.world;
    let before = invalid.clone();
    assert!(
        invalid
            .admit_bound_actions(&[PersonId(1), PersonId(99)])
            .is_err()
    );
    assert_eq!(invalid, before);
    assert!(
        invalid
            .admit_bound_actions(&[PersonId(1), PersonId(1)])
            .is_err()
    );
    assert_eq!(invalid, before);
}
