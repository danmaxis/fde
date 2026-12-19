//! `Runtime::events_iter` reads the retained history in place: the same
//! events, in the same order, as `Runtime::events`, without the contiguous
//! copy that `events` builds.
use fde_runtime::{LaboratoryKind, LaboratoryOptions, Retention, Runtime, Scenario, cost};

#[test]
fn events_read_in_place_are_the_retained_events_without_a_copy() {
    for retention in [
        None,
        Some(Retention {
            seal_every_ticks: 4,
            keep_ticks: 2,
            fold_world: false,
        }),
    ] {
        let mut scenario = Scenario::laboratory_of_kind(
            LaboratoryKind::DailyLife,
            3,
            LaboratoryOptions {
                population: 10,
                household_size: 0,
            },
            None,
        )
        .unwrap();
        scenario.config.retention = retention;
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n_atomic(9).unwrap();
        cost::reset();
        let in_place: Vec<_> = runtime.events_iter().cloned().collect();
        assert_eq!(cost::snapshot().history_events_copied, 0);
        if retention.is_none() {
            assert!(in_place.len() > 128, "more than one archived chunk");
        }
        assert_eq!(in_place, runtime.events());
        let reversed: Vec<_> = runtime.events_iter().rev().cloned().collect();
        assert!(reversed.iter().rev().eq(in_place.iter()));
    }
}
