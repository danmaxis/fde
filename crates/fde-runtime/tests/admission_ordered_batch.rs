//! simul-tick S1: core admits a batch in the order it is given, for the
//! drawn order of `shuffled`. Each actor still decides against the earlier
//! actors' writes; only the requirement of ascending ids is lifted. The
//! ascending path is untouched.
use fde_core::world::{World, WorldError};
use fde_runtime::{LaboratoryOptions, Scenario};
use fde_types::PersonId;

fn world(population: usize) -> (World, Vec<PersonId>) {
    let scenario = Scenario::laboratory_with_options(
        42,
        LaboratoryOptions {
            population,
            household_size: 0,
        },
    )
    .unwrap();
    (scenario.world, scenario.config.actors)
}

/// One by one, in `order`, each seeing what the ones before wrote.
fn one_by_one(mut world: World, order: &[PersonId]) -> (World, Vec<(PersonId, Option<u64>)>) {
    let mut chosen = Vec::new();
    for &actor in order {
        let decision = world.evaluate_bound_actions(actor).unwrap();
        let action = decision.selected.as_ref().map(|intent| intent.action_id);
        if let Some(action) = action {
            world.start_action(actor, action).unwrap();
        }
        chosen.push((actor, action));
    }
    (world, chosen)
}

#[test]
fn a_batch_in_a_given_order_equals_admitting_one_by_one_in_that_order() {
    let (start, actors) = world(30);
    let mut reversed = actors.clone();
    reversed.reverse();
    // A fixed order that is neither ascending nor descending.
    let mut mixed = actors.clone();
    mixed.rotate_left(7);
    mixed.swap(0, 19);
    mixed.swap(3, 11);
    for order in [actors.clone(), reversed, mixed] {
        let (expected, chosen) = one_by_one(start.clone(), &order);
        let mut batch = start.clone();
        let results = batch.admit_bound_actions_in_order(&order).unwrap();
        assert_eq!(batch, expected);
        assert_eq!(
            results
                .iter()
                .map(|record| (
                    record.actor,
                    record
                        .decision
                        .selected
                        .as_ref()
                        .map(|intent| intent.action_id)
                ))
                .collect::<Vec<_>>(),
            chosen,
            "results follow the order given"
        );
    }
}

#[test]
fn an_ascending_order_gives_what_the_ascending_path_gives() {
    let (start, actors) = world(30);
    let mut ascending = start.clone();
    let expected = ascending.admit_bound_actions(&actors).unwrap();
    let mut ordered = start;
    let actual = ordered.admit_bound_actions_in_order(&actors).unwrap();
    assert_eq!(ordered, ascending);
    assert_eq!(actual, expected);
}

#[test]
fn the_order_decides_who_is_served_when_the_stock_runs_short() {
    // In the plain laboratory the shop's stock is finite: find two orders of
    // the same people that end in different worlds, so the order is real.
    let (start, actors) = world(30);
    let mut world = start.clone();
    // Run ticks' worth of admissions until the two orders part.
    let mut parted = false;
    for _ in 0..40 {
        let mut a = world.clone();
        let mut b = world.clone();
        let free: Vec<_> = actors
            .iter()
            .copied()
            .filter(|actor| a.evaluate_bound_actions(*actor).is_ok())
            .collect();
        let mut back = free.clone();
        back.reverse();
        a.admit_bound_actions_in_order(&free).unwrap();
        b.admit_bound_actions_in_order(&back).unwrap();
        if a != b {
            parted = true;
            break;
        }
        world = a;
        for &actor in &actors {
            let _ = world.progress_action(actor);
        }
    }
    assert!(
        parted,
        "no shortage was reached; the fixture proves nothing"
    );
}

#[test]
fn a_repeat_or_a_stranger_is_refused_and_nothing_is_written() {
    let (start, _) = world(3);
    for bad in [
        vec![PersonId(2), PersonId(1), PersonId(2)],
        vec![PersonId(3), PersonId(99)],
    ] {
        let mut world = start.clone();
        assert!(world.admit_bound_actions_in_order(&bad).is_err());
        assert_eq!(world, start);
    }
    let mut world = start.clone();
    assert_eq!(
        world.admit_bound_actions_in_order(&[PersonId(2), PersonId(2)]),
        Err(WorldError::InvalidConfiguration)
    );
    // The ascending path still refuses an order that is not ascending.
    assert_eq!(
        world.admit_bound_actions(&[PersonId(2), PersonId(1)]),
        Err(WorldError::InvalidConfiguration)
    );
    assert_eq!(world, start);
}
