//! O4: an atomic batch whose caller keeps only the archives (the CLI and the
//! laboratory server) holds one tick's result at a time instead of every
//! tick's events and changes until the batch returns. What it hands back, and
//! what it leaves in the runtime, is exactly what the full-result batch gives.
use fde_runtime::{
    BatchArchives, FoldedSegment, LaboratoryKind, LaboratoryOptions, Retention, Runtime,
    RuntimeError, Scenario, SealedSegment, World, cost,
};

fn scenario(retention: Option<Retention>, population: usize) -> Scenario {
    let mut scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeRegional,
        1517,
        LaboratoryOptions {
            population,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    scenario.config.retention = retention;
    scenario
}

const FOLDING: Retention = Retention {
    seal_every_ticks: 8,
    keep_ticks: 4,
    fold_world: true,
};

/// A small read-only sample, as the server takes one per tick.
fn sample(world: &World) -> (u64, usize) {
    (world.tick().get(), world.people().len())
}

/// What the callers keep: sealed and folded segments and the samples.
type Kept = (Vec<SealedSegment>, Vec<FoldedSegment>, Vec<(u64, usize)>);

/// What the full-result batch publishes, reduced to what the callers keep.
fn full(runtime: &mut Runtime, ticks: u32) -> Result<Kept, RuntimeError> {
    let (results, samples) = runtime.step_n_atomic_sampled(ticks, sample)?;
    let mut sealed = Vec::new();
    let mut folded = Vec::new();
    for result in results {
        sealed.extend(result.sealed);
        folded.extend(result.folded);
    }
    Ok((sealed, folded, samples))
}

fn archived(runtime: &mut Runtime, ticks: u32) -> Result<Kept, RuntimeError> {
    let (BatchArchives { sealed, folded }, samples) =
        runtime.step_n_atomic_archived(ticks, sample)?;
    Ok((sealed, folded, samples))
}

#[test]
fn an_archived_batch_holds_one_step_result_at_a_time() {
    let mut runtime = Runtime::new(scenario(None, 8)).unwrap();
    cost::reset();
    runtime.step_n_atomic_archived(24, |_| ()).unwrap();
    assert_eq!(
        cost::snapshot().step_results_held_peak,
        1,
        "each tick's events and changes are dropped before the next tick"
    );
}

#[test]
fn the_full_result_batch_still_holds_every_tick() {
    // The counter is honest: the public full-result batch keeps them all.
    let mut runtime = Runtime::new(scenario(None, 8)).unwrap();
    cost::reset();
    let results = runtime.step_n_atomic(24).unwrap();
    assert_eq!(results.len(), 24);
    assert_eq!(cost::snapshot().step_results_held_peak, 24);
}

#[test]
fn an_archived_batch_hands_back_what_the_full_batch_gives() {
    let mut by_full = Runtime::new(scenario(Some(FOLDING), 8)).unwrap();
    let mut by_archive = Runtime::new(scenario(Some(FOLDING), 8)).unwrap();
    let expected = full(&mut by_full, 40).unwrap();
    let got = archived(&mut by_archive, 40).unwrap();
    assert!(!expected.0.is_empty(), "the window sealed events");
    assert!(!expected.1.is_empty(), "the world folded rows");
    assert_eq!(expected.2.len(), 40);
    assert_eq!(got, expected);
    assert_eq!(
        by_archive.state_hash().unwrap(),
        by_full.state_hash().unwrap()
    );
    assert_eq!(
        by_archive.save_json().unwrap(),
        by_full.save_json().unwrap()
    );
    assert_eq!(by_archive.events(), by_full.events());

    // A second batch continues the same chains.
    let expected = full(&mut by_full, 17).unwrap();
    let got = archived(&mut by_archive, 17).unwrap();
    assert_eq!(got, expected);
    assert_eq!(
        by_archive.save_json().unwrap(),
        by_full.save_json().unwrap()
    );
}

#[test]
fn a_late_failure_rolls_back_and_hands_back_nothing() {
    let mut limited = scenario(Some(FOLDING), 8);
    limited.config.max_ticks = 20;
    let mut by_full = Runtime::new(limited.clone()).unwrap();
    let mut by_archive = Runtime::new(limited).unwrap();
    let before = by_archive.save_json().unwrap();
    let hash = by_archive.state_hash().unwrap();

    // Tick 21 is refused after twenty ticks sealed and folded.
    assert_eq!(
        archived(&mut by_archive, 21).unwrap_err(),
        full(&mut by_full, 21).unwrap_err()
    );
    assert_eq!(by_archive.save_json().unwrap(), before);
    assert_eq!(by_archive.state_hash().unwrap(), hash);

    // Rolled back, the same batch then runs exactly as the full one.
    let expected = full(&mut by_full, 20).unwrap();
    let got = archived(&mut by_archive, 20).unwrap();
    assert!(!got.0.is_empty() && !got.1.is_empty());
    assert_eq!(got, expected);
    assert_eq!(
        by_archive.save_json().unwrap(),
        by_full.save_json().unwrap()
    );
}

#[test]
fn an_archived_batch_keeps_the_batch_limits() {
    let mut runtime = Runtime::new(scenario(None, 8)).unwrap();
    let before = runtime.save_json().unwrap();
    assert!(matches!(
        runtime.step_n_atomic_archived(0, |_| ()),
        Err(RuntimeError::LimitExceeded)
    ));
    assert_eq!(runtime.save_json().unwrap(), before);
}
