use fde_core::world::CurrentPosition;
use fde_runtime::{ExecutionLimits, LaboratoryOptions, LaboratorySpace, Runtime, Scenario};
use fde_types::{LocationId, PersonId};
use std::collections::BTreeMap;

#[test]
fn relocation_is_audited_idempotent_and_replayed_without_geometry() {
    use fde_core::world::RelocationObservation;
    use fde_runtime::{Command, CommandPayload, CommandStatus};
    use fde_types::Tick;
    let mut scenario = Scenario::laboratory_with_space(
        42,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
        space(),
    )
    .unwrap();
    scenario.config.actors.clear();
    let mut runtime = Runtime::new(scenario).unwrap();
    let command = Command::new(
        "move:1",
        &runtime,
        CommandPayload::Relocation {
            observation: RelocationObservation {
                input_id: "host:move:1".into(),
                subject: PersonId(1),
                observed_at: Tick::new(1),
                position: CurrentPosition::KnownAt(LocationId(2)),
                source: "synthetic-host.v1".into(),
                proof: "confirmed:1".into(),
            },
        },
    );
    runtime.enqueue(command.clone()).unwrap();
    let result = runtime.step().unwrap();
    assert_eq!(
        runtime.world().current_position(PersonId(1)),
        Some(CurrentPosition::KnownAt(LocationId(2)))
    );
    assert_eq!(
        runtime.world().current_position(PersonId(2)),
        Some(CurrentPosition::KnownAt(LocationId(1)))
    );
    assert_eq!(
        runtime.enqueue(command).unwrap().status,
        CommandStatus::Applied
    );
    let event = result
        .events
        .iter()
        .find(|event| event.kind == "command_applied")
        .unwrap();
    assert_eq!(event.actor, Some(PersonId(1)));
    assert!(!event.effects.is_empty());
    assert!(!runtime.causes(event.id).unwrap().is_empty());
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

#[test]
fn relocation_with_the_wrong_tick_is_rejected_without_position_mutation() {
    use fde_core::world::RelocationObservation;
    use fde_runtime::{Command, CommandPayload, CommandStatus};
    use fde_types::Tick;
    let mut runtime = Runtime::new(
        Scenario::laboratory_with_space(
            42,
            LaboratoryOptions {
                population: 2,
                household_size: 0,
            },
            space(),
        )
        .unwrap(),
    )
    .unwrap();
    let command = Command::new(
        "move:stale",
        &runtime,
        CommandPayload::Relocation {
            observation: RelocationObservation {
                input_id: "host:stale".into(),
                subject: PersonId(1),
                observed_at: Tick::ZERO,
                position: CurrentPosition::KnownAt(LocationId(2)),
                source: "synthetic-host.v1".into(),
                proof: "stale".into(),
            },
        },
    );
    runtime.enqueue(command.clone()).unwrap();
    runtime.step().unwrap();
    assert_eq!(
        runtime.enqueue(command).unwrap().status,
        CommandStatus::Rejected
    );
    assert_eq!(
        runtime.world().current_position(PersonId(1)),
        Some(CurrentPosition::KnownAt(LocationId(1)))
    );
}

fn space() -> LaboratorySpace {
    LaboratorySpace {
        source: "generated.v1".into(),
        market: Some(LocationId(1)),
        locations: BTreeMap::from([(PersonId(1), LocationId(1)), (PersonId(2), LocationId(1))]),
    }
}

fn travelling_runtime() -> Runtime {
    use fde_core::world::{RouteAvailability, RouteObservation};
    use fde_runtime::{Command, CommandPayload};
    use fde_types::Tick;
    let mut scenario = Scenario::laboratory_with_space(
        42,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
        space(),
    )
    .unwrap();
    scenario.config.actors.clear();
    let mut runtime = Runtime::new(scenario).unwrap();
    let route = RouteObservation {
        input_id: "route:1".into(),
        route_id: "road".into(),
        from: LocationId(1),
        to: LocationId(2),
        path: vec![LocationId(1), LocationId(2)],
        duration: 2,
        costs: vec![],
        fees: vec![],
        status: RouteAvailability::Open,
        schema_version: 1,
        observed_at: Tick::new(1),
        expires_at: Tick::new(20),
        source: "synthetic.v1".into(),
        proof: "road:1".into(),
    };
    runtime
        .enqueue(Command::new(
            "route",
            &runtime,
            CommandPayload::Route { observation: route },
        ))
        .unwrap();
    runtime
        .enqueue(Command::new(
            "travel",
            &runtime,
            CommandPayload::StartTravel {
                actor: PersonId(1),
                route_id: "road".into(),
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    runtime
}

#[test]
fn a_logical_journey_uses_travel_need_costs_without_automated_actors() {
    use fde_core::people::{ActivityKind, Need};
    use fde_runtime::{Command, CommandPayload};
    use fde_types::Tick;
    let mut runtime = travelling_runtime();
    let mut config = runtime.config().needs.clone();
    config
        .activity_decay
        .insert(ActivityKind::Traveling, BTreeMap::from([(Need::Energy, 9)]));
    let command = Command::new(
        "travel-needs",
        &runtime,
        CommandPayload::SetNeeds {
            revision: 1,
            config: config.clone(),
        },
    );
    runtime.enqueue(command.clone()).unwrap();
    let mut expected = runtime.world().people()[&PersonId(1)].clone();
    expected
        .advance_needs(ActivityKind::Traveling, Tick::new(2), &config)
        .unwrap();
    let mut idle = runtime.world().people()[&PersonId(2)].clone();
    idle.advance_needs(ActivityKind::Idle, Tick::new(2), &config)
        .unwrap();
    let result = runtime.step().unwrap();
    assert_eq!(
        runtime.enqueue(command).unwrap().status,
        fde_runtime::CommandStatus::Applied
    );
    assert_eq!(runtime.world().people()[&PersonId(1)].needs, expected.needs);
    assert_eq!(runtime.world().people()[&PersonId(2)].needs, idle.needs);
    let event = result
        .events
        .iter()
        .find(|event| event.kind == "needs_advanced" && event.actor == Some(PersonId(1)))
        .unwrap();
    assert_eq!(event.inputs["activity"], "traveling");
    assert!(
        runtime
            .causes(event.id)
            .unwrap()
            .iter()
            .any(|cause| cause.kind == "command_applied" && cause.actor == Some(PersonId(1)))
    );
    let mut loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.step().unwrap(), runtime.step().unwrap());
    let settled = runtime.step().unwrap();
    let idle_event = settled
        .events
        .iter()
        .find(|event| event.kind == "needs_advanced" && event.actor == Some(PersonId(1)))
        .unwrap();
    assert_eq!(idle_event.inputs["activity"], "idle");
}

#[test]
fn blocked_routes_pause_progress_and_reopening_does_not_skip_a_tick() {
    use fde_core::world::{RouteAvailability, RouteObservation};
    use fde_runtime::{Command, CommandPayload};
    use fde_types::Tick;
    let mut runtime = travelling_runtime();
    for (tick, status) in [
        (2, RouteAvailability::Blocked),
        (3, RouteAvailability::Open),
    ] {
        let observation = RouteObservation {
            input_id: format!("road:{tick}"),
            route_id: "road".into(),
            from: LocationId(1),
            to: LocationId(2),
            path: vec![LocationId(1), LocationId(2)],
            duration: 2,
            costs: vec![],
            fees: vec![],
            status,
            schema_version: 1,
            observed_at: Tick::new(tick),
            expires_at: Tick::new(20),
            source: "synthetic.v1".into(),
            proof: format!("confirmed:{tick}"),
        };
        runtime
            .enqueue(Command::new(
                &format!("route:{tick}"),
                &runtime,
                CommandPayload::Route { observation },
            ))
            .unwrap();
        runtime.step().unwrap();
        assert_eq!(runtime.world().journeys()[&1].remaining, 2);
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    }
    runtime.step().unwrap();
    assert_eq!(runtime.world().journeys()[&1].remaining, 1);
    runtime.step().unwrap();
    assert_eq!(
        runtime.world().current_position(PersonId(1)),
        Some(CurrentPosition::KnownAt(LocationId(2)))
    );
}

#[test]
fn confirmed_relocation_interrupts_a_journey_before_scheduled_progress() {
    use fde_core::world::{JourneyStatus, RelocationObservation};
    use fde_runtime::{Command, CommandPayload};
    use fde_types::Tick;
    let mut runtime = travelling_runtime();
    let admission = runtime
        .events()
        .iter()
        .find(|event| event.kind == "command_applied" && event.actor == Some(PersonId(1)))
        .unwrap()
        .id;
    runtime
        .enqueue(Command::new(
            "interrupt",
            &runtime,
            CommandPayload::Relocation {
                observation: RelocationObservation {
                    input_id: "host:interrupt".into(),
                    subject: PersonId(1),
                    observed_at: Tick::new(2),
                    position: CurrentPosition::KnownAt(LocationId(3)),
                    source: "synthetic.v1".into(),
                    proof: "confirmed:3".into(),
                },
            },
        ))
        .unwrap();
    let result = runtime.step().unwrap();
    assert_eq!(
        runtime.world().journeys()[&1].status,
        JourneyStatus::Interrupted
    );
    assert_eq!(
        runtime.world().current_position(PersonId(1)),
        Some(CurrentPosition::KnownAt(LocationId(3)))
    );
    assert!(
        !result
            .events
            .iter()
            .any(|event| event.rule_id == "world.travel.v1")
    );
    let interruption = result
        .events
        .iter()
        .find(|event| event.kind == "command_applied")
        .unwrap();
    assert!(
        runtime
            .causes(interruption.id)
            .unwrap()
            .iter()
            .any(|event| event.id == admission)
    );
    assert_eq!(
        Runtime::load_json(&runtime.save_json().unwrap())
            .unwrap()
            .state_hash()
            .unwrap(),
        runtime.state_hash().unwrap()
    );
}

#[test]
fn a_journey_advances_without_ui_and_arrives_once_with_a_causal_chain() {
    use fde_core::world::{RouteAvailability, RouteObservation};
    use fde_runtime::{Command, CommandPayload};
    use fde_types::Tick;
    let mut scenario = Scenario::laboratory_with_space(
        42,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
        space(),
    )
    .unwrap();
    scenario.config.actors.clear();
    let mut runtime = Runtime::new(scenario).unwrap();
    let route = RouteObservation {
        input_id: "route:1".into(),
        route_id: "road".into(),
        from: LocationId(1),
        to: LocationId(2),
        path: vec![LocationId(1), LocationId(2)],
        duration: 2,
        costs: vec![],
        fees: vec![],
        status: RouteAvailability::Open,
        schema_version: 1,
        observed_at: Tick::new(1),
        expires_at: Tick::new(20),
        source: "synthetic.v1".into(),
        proof: "road:1".into(),
    };
    runtime
        .enqueue(Command::new(
            "route",
            &runtime,
            CommandPayload::Route { observation: route },
        ))
        .unwrap();
    runtime
        .enqueue(Command::new(
            "travel",
            &runtime,
            CommandPayload::StartTravel {
                actor: PersonId(1),
                route_id: "road".into(),
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    assert_eq!(
        runtime.world().current_position(PersonId(1)),
        Some(CurrentPosition::InTransit { journey_id: 1 })
    );
    assert_eq!(runtime.world().journeys()[&1].remaining, 2);
    runtime.step().unwrap();
    assert_eq!(runtime.world().journeys()[&1].remaining, 1);
    let mut loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    let arrival = runtime.step().unwrap();
    assert_eq!(loaded.step().unwrap(), arrival);
    assert_eq!(
        runtime.world().current_position(PersonId(1)),
        Some(CurrentPosition::KnownAt(LocationId(2)))
    );
    let event = arrival
        .events
        .iter()
        .find(|event| event.kind == "journey_arrived")
        .unwrap();
    let ancestors = runtime.causes(event.id).unwrap();
    assert!(
        ancestors
            .iter()
            .any(|event| event.kind == "journey_progressed")
    );
    assert!(
        ancestors
            .iter()
            .any(|event| event.kind == "command_applied")
    );
    runtime.step().unwrap();
    assert_eq!(
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "journey_arrived")
            .count(),
        1
    );
}

#[test]
fn canonical_initial_positions_support_actions_save_and_seed_reset_without_tiles() {
    let scenario = Scenario::laboratory_with_space(
        42,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
        space(),
    )
    .unwrap();
    for actor in [PersonId(1), PersonId(2)] {
        assert_eq!(
            scenario.world.current_position(actor),
            Some(CurrentPosition::KnownAt(LocationId(1)))
        );
        assert!(
            scenario
                .world
                .evaluate_bound_actions(actor)
                .unwrap()
                .selected
                .is_some()
        );
    }
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(2).unwrap();
    let mut loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    loaded.reset(77).unwrap();
    assert_eq!(
        loaded.world().current_position(PersonId(2)),
        Some(CurrentPosition::KnownAt(LocationId(1)))
    );
    let expanded = LaboratorySpace {
        locations: BTreeMap::from([
            (PersonId(1), LocationId(1)),
            (PersonId(2), LocationId(1)),
            (PersonId(3), LocationId(1)),
        ]),
        ..space()
    };
    loaded.reset_laboratory_with_space(78, 3, expanded).unwrap();
    assert_eq!(
        loaded.world().current_position(PersonId(3)),
        Some(CurrentPosition::KnownAt(LocationId(1)))
    );
}

#[test]
fn partial_space_preserves_unknown_locations_and_invalid_references_fail() {
    let mut partial = space();
    partial.locations.remove(&PersonId(2));
    let scenario = Scenario::laboratory_with_space(
        42,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
        partial,
    )
    .unwrap();
    assert_eq!(
        scenario.world.current_position(PersonId(2)),
        Some(CurrentPosition::Unknown)
    );
    let mut invalid = space();
    invalid.locations.insert(PersonId(3), LocationId(1));
    assert!(
        Scenario::laboratory_with_space(
            42,
            LaboratoryOptions {
                population: 2,
                household_size: 0
            },
            invalid
        )
        .is_err()
    );
    let runtime = Runtime::spatial_laboratory(
        42,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
        ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(
        runtime.world().current_position(PersonId(2)),
        Some(CurrentPosition::KnownAt(LocationId(1)))
    );
}

/// Like an in-progress activity, an authored journey has no admission/start
/// event for cause cursors to reference. It must be rejected at construction,
/// never accepted and then fail (or invent a cause) on the first tick.
#[test]
fn scenarios_with_a_journey_already_in_progress_are_rejected_up_front() {
    use fde_core::world::{RouteAvailability, RouteObservation};
    use fde_runtime::RuntimeError;
    use fde_types::Tick;
    let mut laboratory = Scenario::laboratory_with_space(
        42,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
        space(),
    )
    .unwrap();
    laboratory.config.actors.clear();
    laboratory
        .world
        .apply_route_observation(RouteObservation {
            input_id: "route:0".into(),
            route_id: "road".into(),
            from: LocationId(1),
            to: LocationId(2),
            path: vec![LocationId(1), LocationId(2)],
            duration: 2,
            costs: vec![],
            fees: vec![],
            status: RouteAvailability::Open,
            schema_version: 1,
            observed_at: Tick::new(0),
            expires_at: Tick::new(20),
            source: "synthetic.v1".into(),
            proof: "road:0".into(),
        })
        .unwrap();
    let mut idle_custom = laboratory.clone();
    idle_custom.laboratory = false;
    idle_custom.laboratory_options = None;
    idle_custom.laboratory_space = None;
    // The custom form itself is acceptable while nobody is travelling.
    Runtime::new(idle_custom.clone()).unwrap();

    laboratory.world.start_travel(PersonId(1), "road").unwrap();
    let mut custom = idle_custom;
    custom.world.start_travel(PersonId(1), "road").unwrap();
    for scenario in [laboratory, custom] {
        assert!(matches!(
            Runtime::new(scenario),
            Err(RuntimeError::InvalidScenario)
        ));
    }
}
