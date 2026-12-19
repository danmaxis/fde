use fde_core::people::Need;
use fde_core::world::{AssetRole, ServiceAvailability, ServiceUnavailableReason};
use fde_runtime::{
    CausalEvent, LaboratoryKind, LaboratoryOptions, LaboratorySpace, Runtime, Scenario,
};
use fde_types::{LocationId, PersonId};
use std::collections::{BTreeMap, BTreeSet};

const POPULATION: usize = 30;

fn daily_life_space(missing_person: Option<u64>) -> LaboratorySpace {
    let locations = (1..=u64::try_from(POPULATION).unwrap())
        .filter(|id| Some(*id) != missing_person)
        .map(|id| {
            let site = match id {
                1 | 2 => 1,
                4 => 3,
                _ => 2,
            };
            (PersonId(id), LocationId(site))
        })
        .collect::<BTreeMap<_, _>>();
    LaboratorySpace {
        source: "daily-life-acceptance.v1".into(),
        market: Some(LocationId(2)),
        locations,
    }
}

fn daily_life() -> Scenario {
    Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLife,
        29_102,
        LaboratoryOptions {
            population: POPULATION,
            household_size: 0,
        },
        Some(daily_life_space(None)),
    )
    .unwrap()
}

#[test]
fn daily_life_without_host_space_gets_canonical_local_services() {
    let scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLife,
        29_102,
        LaboratoryOptions {
            population: POPULATION,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    let space = scenario
        .laboratory_space
        .as_ref()
        .expect("headless DailyLife gets a deterministic logical space");
    assert_eq!(space.source, "scenario.daily_life.v1");
    assert_eq!(space.market, Some(LocationId(2)));
    assert_eq!(space.locations[&PersonId(1)], LocationId(1));
    assert_eq!(space.locations[&PersonId(2)], LocationId(1));
    assert_eq!(space.locations[&PersonId(4)], LocationId(3));
    let runtime = Runtime::new(scenario).unwrap();
    for actor in (1..=POPULATION).map(|id| PersonId(u64::try_from(id).unwrap())) {
        for action_id in 6..=8 {
            assert!(
                runtime
                    .world()
                    .assess_service(actor, action_id)
                    .unwrap()
                    .is_available()
            );
        }
    }
    for need in Need::ALL {
        assert!(
            runtime
                .world()
                .action_config()
                .templates
                .iter()
                .any(|template| match need {
                    Need::Satiety => template.relief.satiety,
                    Need::Energy => template.relief.energy,
                    Need::Safety => template.relief.safety,
                    Need::Sociability => template.relief.sociability,
                    Need::Comfort => template.relief.comfort,
                    Need::Wellbeing => template.relief.wellbeing,
                } > 0),
            "DailyLife must have a real action for {need:?}"
        );
    }
}

#[test]
fn services_are_available_at_each_site_and_refuse_an_actor_without_a_local_binding() {
    let runtime = Runtime::new(daily_life()).unwrap();
    for actor in (1..=POPULATION).map(|id| PersonId(u64::try_from(id).unwrap())) {
        for action_id in 6..=8 {
            let assessment = runtime.world().assess_service(actor, action_id).unwrap();
            assert_eq!(assessment.availability, ServiceAvailability::Available);
            assert!(assessment.service_id.is_some());
        }
    }
    let state = serde_json::to_value(runtime.world()).unwrap();
    let definitions = state["service_store"]["definitions"].as_array().unwrap();
    assert_eq!(
        definitions.len(),
        9,
        "three real service declarations per site"
    );
    for definition in definitions {
        assert_eq!(definition["capacity"]["concurrent"], POPULATION);
        assert_eq!(definition["capacity"]["per_tick"], POPULATION);
        assert_eq!(definition["staffing"]["minimum"], 0);
        assert_eq!(
            definition["staffing"]["eligible_staff"],
            serde_json::json!([])
        );
    }
    let facility_roles = &runtime.world().operational_config().asset_roles;
    assert_eq!(facility_roles.len(), 3);
    for (_, role, capacity) in facility_roles {
        assert_eq!(*role, AssetRole::Facility);
        assert_eq!(*capacity, u32::try_from(POPULATION).unwrap() * 3);
    }

    let no_location = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLife,
        29_102,
        LaboratoryOptions {
            population: POPULATION,
            household_size: 0,
        },
        Some(daily_life_space(Some(30))),
    )
    .unwrap();
    let no_location = Runtime::new(no_location).unwrap();
    for action_id in 6..=8 {
        let refused = no_location
            .world()
            .assess_service(PersonId(30), action_id)
            .unwrap();
        assert_eq!(
            refused.availability,
            ServiceAvailability::Unavailable(ServiceUnavailableReason::MissingBinding)
        );
        assert_eq!(refused.service_id, None);
    }
    let decision = no_location
        .world()
        .evaluate_bound_actions(PersonId(30))
        .unwrap();
    assert!(
        decision
            .selected
            .as_ref()
            .is_none_or(|intent| !(6..=8).contains(&intent.action_id))
    );
}

fn settled_actors(events: &[CausalEvent]) -> BTreeSet<PersonId> {
    events
        .iter()
        .filter(|event| event.kind == "action_settled")
        .filter_map(|event| event.actor)
        .collect()
}

fn selected_action_ids(events: &[CausalEvent]) -> BTreeSet<u64> {
    events
        .iter()
        .filter(|event| event.kind == "decision")
        .filter_map(|event| event.inputs["selected"]["action_id"].as_u64())
        .collect()
}

#[test]
fn daily_life_has_finite_240_tick_generator_and_maintenance_openings() {
    let scenario = daily_life();
    let generator = &scenario.world.economy().accounts[&scenario.accounts[0]];
    assert_eq!(
        generator.balances[&fde_types::ResourceId(3)]
            .available
            .scaled(),
        60_000
    );
    assert_eq!(
        generator.balances[&fde_types::ResourceId(4)]
            .available
            .scaled(),
        120_000
    );
    assert_eq!(scenario.config.production.len(), 1);
    assert_eq!(scenario.config.production[0].first_tick, 1);
    assert_eq!(scenario.config.production[0].every, 4);
    assert_eq!(scenario.config.maintenance.len(), 1);
    assert_eq!(scenario.config.maintenance[0].first_tick, 4);
    assert_eq!(scenario.config.maintenance[0].every, 4);
    assert!(scenario.world.economy().contracts.is_empty());
}

fn settled_actions_by_actor(events: &[CausalEvent]) -> BTreeMap<PersonId, BTreeSet<u64>> {
    events
        .iter()
        .filter(|event| event.kind == "action_settled")
        .filter_map(|event| {
            Some((
                event.actor?,
                event.inputs["outcome"]["intent_id"]["action_id"].as_u64()?,
            ))
        })
        .fold(BTreeMap::new(), |mut result, (actor, action)| {
            result.entry(actor).or_default().insert(action);
            result
        })
}

#[test]
fn daily_life_supports_every_actor_and_keeps_all_needs_above_zero_for_240_ticks() {
    let mut runtime = Runtime::new(daily_life()).unwrap();
    for tick in 1..=240 {
        runtime.step().unwrap();
        let state = serde_json::to_value(runtime.world()).unwrap();
        let people = state["people"].as_object().unwrap();
        for (id, person) in people {
            assert_eq!(person["life"], "alive", "person {id} at tick {tick}");
            for need in [
                "satiety",
                "energy",
                "safety",
                "sociability",
                "comfort",
                "wellbeing",
            ] {
                let value = person["needs"][need].as_u64().unwrap_or(0);
                assert!(
                    value > 0,
                    "person {id} structurally starved on {need} at tick {tick}"
                );
            }
        }
    }
    assert_eq!(runtime.world().tick().get(), 240);
    let generator = &runtime.world().economy().accounts[&runtime.scenario().accounts[0]];
    assert_eq!(
        generator.balances[&fde_types::ResourceId(3)]
            .available
            .scaled(),
        0,
        "the declared 60 generator runs consume the finite fuel opening"
    );
    assert_eq!(
        generator.balances[&fde_types::ResourceId(4)]
            .available
            .scaled(),
        0,
        "the declared 60 overhauls consume the finite spare-parts opening"
    );

    let settled = settled_actors(runtime.events());
    assert_eq!(
        settled.len(),
        POPULATION,
        "every actor needs completed work/food actions"
    );
    let selected = selected_action_ids(runtime.events());
    for action_id in 6..=8 {
        assert!(
            selected.contains(&action_id),
            "restorative action {action_id} must be selected when its need is urgent"
        );
    }
    let settled_actions = settled_actions_by_actor(runtime.events());
    for actor in (1..=POPULATION).map(|id| PersonId(u64::try_from(id).unwrap())) {
        let actions = settled_actions
            .get(&actor)
            .unwrap_or_else(|| panic!("site actor {actor:?} settled no actions"));
        assert!(
            actions.contains(&3),
            "actor {actor:?} needs at least one paid Work settlement"
        );
        assert!(
            actions.contains(&1) || actions.contains(&2),
            "actor {actor:?} needs at least one local food settlement"
        );
    }
}

#[test]
fn every_daily_life_actor_settles_paid_work_within_24_ticks() {
    let mut runtime = Runtime::new(daily_life()).unwrap();
    runtime.step_n(24).unwrap();
    let settled_actions = settled_actions_by_actor(runtime.events());
    for actor in (1..=POPULATION).map(|id| PersonId(u64::try_from(id).unwrap())) {
        assert!(
            settled_actions
                .get(&actor)
                .is_some_and(|actions| actions.contains(&3)),
            "actor {actor:?} has no paid Work settlement within 24 ticks"
        );
    }
}

#[test]
fn daily_life_profiling_does_not_change_replay_state_or_hashes() {
    let scenario = daily_life();
    let mut plain = Runtime::new(scenario.clone()).unwrap();
    let mut profiled = Runtime::new(scenario).unwrap();
    profiled.set_profiler_enabled(true);
    for _ in 0..8 {
        assert_eq!(plain.step().unwrap(), profiled.step().unwrap());
    }
    assert_eq!(plain.events(), profiled.events());
    assert_eq!(plain.state_hash().unwrap(), profiled.state_hash().unwrap());
    assert_eq!(plain.save_json().unwrap(), profiled.save_json().unwrap());
    assert!(profiled.profile_snapshot().retained > 0);
    let saved = plain.save_json().unwrap();
    assert!(!saved.contains("elapsed_ns"));
    let mut loaded = Runtime::load_json(&saved).unwrap();
    assert_eq!(loaded.save_json().unwrap(), saved);
    for _ in 0..4 {
        assert_eq!(plain.step().unwrap(), loaded.step().unwrap());
    }
    assert_eq!(plain.state_hash().unwrap(), loaded.state_hash().unwrap());
}
