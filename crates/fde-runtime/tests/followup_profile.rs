//! Scheduled justice wall time belongs to the `scheduled_work` phase's own
//! per-tick sample. It adds time to that sample without adding one, so the
//! retained window keeps its eight phases over 32 ticks, and profiling stays
//! out of canonical state, events, saves and hashes.
use fde_core::justice::{CaseStage, LegalCase};
use fde_runtime::{
    Command, CommandPayload, JusticeCommand, JusticeInput, LaboratoryOptions, Runtime, Scenario,
};
use fde_types::{PersonId, Tick};

const ITEMS: usize = 100;
const DUE: u64 = 5;

/// 100 cases scheduled at tick 1 to be enqueued together at tick 5. Each fires
/// as its own core call (clone, validate, diff), so that tick's justice work is
/// far larger than any idle tick's scheduled work.
fn runtime(profiling: bool) -> Runtime {
    let scenario = Scenario::laboratory_with_options(
        5,
        LaboratoryOptions {
            population: 3,
            household_size: 0,
        },
    )
    .unwrap();
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.set_profiler_enabled(profiling);
    for item in 0..ITEMS {
        let id = format!("case-{item:03}");
        let command = Command::new(
            &id,
            &runtime,
            CommandPayload::Justice {
                input: JusticeInput {
                    input_id: id.clone(),
                    observed_at: Tick::new(1),
                    source: "host".into(),
                    proof: format!("proof-{id}"),
                    due: Some(Tick::new(DUE)),
                    command: JusticeCommand::EnqueueCase {
                        case: LegalCase::new(
                            &id,
                            PersonId(1),
                            "district",
                            CaseStage::Observed,
                            Tick::new(1),
                        ),
                    },
                },
            },
        );
        runtime.enqueue(command).unwrap();
    }
    runtime
}

#[test]
fn scheduled_justice_time_lands_in_the_one_scheduled_work_sample_of_its_tick() {
    let mut runtime = runtime(true);
    for _ in 0..8 {
        runtime.step().unwrap();
    }
    assert_eq!(runtime.world().justice().cases.len(), ITEMS);
    let snapshot = runtime.profile_snapshot();
    let scheduled: Vec<_> = snapshot
        .samples
        .iter()
        .filter(|sample| sample.phase == "scheduled_work")
        .collect();
    // Exactly one sample per tick; justice did not add a second one.
    assert_eq!(
        scheduled.iter().map(|s| s.tick).collect::<Vec<_>>(),
        (1..=8).collect::<Vec<_>>()
    );
    assert_eq!(snapshot.phases.len(), 8);
    assert_eq!(snapshot.diagnostics.stale_spans, 0);
    let fired = scheduled.iter().find(|s| s.tick == DUE).unwrap();
    assert_eq!(fired.work_items, ITEMS as u64);
    let mut idle: Vec<u64> = scheduled
        .iter()
        .filter(|s| s.tick != DUE)
        .map(|s| s.elapsed_ns)
        .collect();
    idle.sort_unstable();
    let median = idle[idle.len() / 2];
    assert!(
        fired.elapsed_ns > median.saturating_mul(10),
        "scheduled_work at the justice tick ({} ns) must include the justice time, \
         idle median {} ns",
        fired.elapsed_ns,
        median
    );
}

#[test]
fn the_retained_window_keeps_eight_phases_over_thirty_two_ticks() {
    let mut runtime = runtime(true);
    for _ in 0..40 {
        runtime.step().unwrap();
    }
    let snapshot = runtime.profile_snapshot();
    assert_eq!(snapshot.capacity, 256);
    assert_eq!(snapshot.retained, 256);
    assert_eq!(snapshot.phases.len(), 8);
    for stats in snapshot.phases.values() {
        assert_eq!(stats.calls, 32);
    }
}

#[test]
fn profiling_justice_does_not_change_canonical_state_events_saves_or_hashes() {
    let mut plain = runtime(false);
    let mut profiled = runtime(true);
    for _ in 0..8 {
        assert_eq!(plain.step().unwrap(), profiled.step().unwrap());
    }
    assert_eq!(plain.events(), profiled.events());
    assert_eq!(plain.state_hash().unwrap(), profiled.state_hash().unwrap());
    assert_eq!(plain.save_json().unwrap(), profiled.save_json().unwrap());
    assert!(!profiled.save_json().unwrap().contains("elapsed_ns"));
}
