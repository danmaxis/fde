//! Slice 17c (ADR-0007): a run that declares `fold_world` on its retention
//! checkpoints the World at the sealing cadence. Folding changes no outcome:
//! the run publishes the same events and changes as one that keeps every row,
//! and the folded rows leave as digest-chained segments for the host.
use fde_runtime::{
    CausalEvent, FoldedSegment, LaboratoryKind, LaboratoryOptions, Retention, Runtime, Scenario,
    StateChange, fold_digest,
};
use serde_json::Value;

mod history_support;
use history_support::{drop_summaries, prepend_segment};

fn scenario(kind: LaboratoryKind, retention: Retention) -> Scenario {
    scenario_of(kind, retention, 8)
}

fn scenario_of(kind: LaboratoryKind, retention: Retention, population: usize) -> Scenario {
    let mut scenario = Scenario::laboratory_of_kind(
        kind,
        1517,
        LaboratoryOptions {
            population,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    scenario.config.retention = Some(retention);
    scenario
}

fn window(seal_every_ticks: u64, keep_ticks: u64, fold_world: bool) -> Retention {
    Retention {
        seal_every_ticks,
        keep_ticks,
        fold_world,
    }
}

struct Published {
    events: Vec<CausalEvent>,
    changes: Vec<Vec<StateChange>>,
    folded: Vec<FoldedSegment>,
}

fn run(runtime: &mut Runtime, ticks: u32) -> Published {
    let mut published = Published {
        events: Vec::new(),
        changes: Vec::new(),
        folded: Vec::new(),
    };
    for _ in 0..ticks {
        let result = runtime.step().unwrap();
        assert_eq!(result.state_hash, runtime.state_hash().unwrap());
        published.events.extend(result.events);
        published.changes.push(result.changes);
        published.folded.extend(result.folded);
    }
    published
}

/// The folding run's World with every segment put back.
fn unfolded(runtime: &Runtime, segments: &[FoldedSegment]) -> Value {
    let mut world = serde_json::to_value(runtime.world()).unwrap();
    for folded in segments.iter().rev() {
        prepend_segment(&mut world, &folded.segment);
    }
    if !segments.is_empty() {
        drop_summaries(&mut world);
    }
    world
}

/// Both runs seal events alike; only one folds its World.
fn same_outcome(
    kind: LaboratoryKind,
    seal_every: u64,
    keep: u64,
    ticks: u32,
) -> Vec<FoldedSegment> {
    same_outcome_of(kind, seal_every, keep, ticks, 8)
}

fn same_outcome_of(
    kind: LaboratoryKind,
    seal_every: u64,
    keep: u64,
    ticks: u32,
    population: usize,
) -> Vec<FoldedSegment> {
    let of = |fold| scenario_of(kind, window(seal_every, keep, fold), population);
    let mut plain = Runtime::new(of(false)).unwrap();
    let mut folding = Runtime::new(of(true)).unwrap();
    let kept = run(&mut plain, ticks);
    let folded = run(&mut folding, ticks);
    assert!(kept.folded.is_empty());
    assert!(plain.folded().is_none());
    assert_eq!(folded.events, kept.events, "{kind:?}: events");
    for (tick, (a, b)) in folded.changes.iter().zip(&kept.changes).enumerate() {
        assert_eq!(a, b, "{kind:?}: changes of tick {}", tick + 1);
    }
    assert_eq!(folding.events(), plain.events());
    assert_eq!(folding.sealed(), plain.sealed());
    assert_eq!(
        unfolded(&folding, &folded.folded),
        serde_json::to_value(plain.world()).unwrap(),
        "{kind:?}: the folded World plus its segments"
    );
    folded.folded
}

#[test]
fn a_run_that_never_asks_keeps_its_wire_form() {
    let plain = serde_json::to_value(window(8, 4, false)).unwrap();
    assert_eq!(
        plain,
        serde_json::json!({"seal_every_ticks": 8, "keep_ticks": 4})
    );
    let read: Retention = serde_json::from_value(plain).unwrap();
    assert!(!read.fold_world);
}

#[test]
fn folding_the_world_changes_no_outcome() {
    let segments = same_outcome(LaboratoryKind::DailyLifeRegional, 8, 4, 40);
    // Folded at ticks 8, 16, 24, 32 and 40, each time through `tick - 4`.
    assert_eq!(
        segments
            .iter()
            .map(|folded| folded.segment.through_tick.get())
            .collect::<Vec<_>>(),
        [4, 12, 20, 28, 36]
    );
    assert!(
        segments
            .iter()
            .all(|folded| !folded.segment.ledger.is_empty())
    );
}

#[test]
fn folding_keeps_the_rows_and_the_run_small() {
    let retention = window(8, 4, true);
    let mut folding = Runtime::new(scenario(LaboratoryKind::DailyLifeRegional, retention)).unwrap();
    let mut plain = Runtime::new(scenario(
        LaboratoryKind::DailyLifeRegional,
        window(8, 4, false),
    ))
    .unwrap();
    run(&mut folding, 40);
    run(&mut plain, 40);
    let rows = |runtime: &Runtime| {
        (
            runtime.world().economy().ledger.len(),
            runtime.world().receipts().len(),
        )
    };
    let (ledger, receipts) = rows(&folding);
    let (all_ledger, all_receipts) = rows(&plain);
    assert!(ledger > 0 && ledger < all_ledger / 4);
    assert!(receipts > 0 && receipts < all_receipts / 4);
    assert!(
        folding
            .world()
            .economy()
            .ledger
            .iter()
            .all(|row| row.tick.get() > 36)
    );
    assert_ne!(folding.state_hash().unwrap(), plain.state_hash().unwrap());
}

/// The worlds that owe wages and issue money, with a window shorter than the
/// regime's period: an employer's revenue is counted from ledger rows a
/// careless fold would already have taken.
#[test]
fn folding_changes_no_outcome_under_a_regime() {
    for kind in [
        LaboratoryKind::DailyLifeCirculationFlexible,
        LaboratoryKind::DailyLifeCirculationResolute,
    ] {
        let segments = same_outcome(kind, 1, 1, 40);
        assert!(
            segments.len() > 8,
            "{kind:?} folded {} times",
            segments.len()
        );
    }
}

/// Every built-in world runs the same with folding declared, whether or not
/// it can fold yet.
#[test]
fn every_laboratory_kind_runs_the_same_with_folding_declared() {
    for kind in [
        LaboratoryKind::Standard,
        LaboratoryKind::FuelShortage,
        LaboratoryKind::Fde15,
        LaboratoryKind::DailyLife,
        LaboratoryKind::DailyLifePlanner,
        LaboratoryKind::DailyLifeRegionalFlexible,
        LaboratoryKind::DailyLifeRegionalResolute,
    ] {
        same_outcome(kind, 4, 2, 24);
    }
}

#[test]
fn each_folded_segment_digest_chains_over_the_previous_one() {
    let mut runtime = Runtime::new(scenario(
        LaboratoryKind::DailyLifeRegional,
        window(8, 4, true),
    ))
    .unwrap();
    let segments = run(&mut runtime, 24).folded;
    assert_eq!(segments.len(), 3);
    let mut previous: Option<String> = None;
    for (index, folded) in segments.iter().enumerate() {
        assert_eq!(folded.segment.sequence, index as u64 + 1);
        let digest = fold_digest(previous.as_deref(), &folded.segment).unwrap();
        assert_eq!(digest, folded.digest);
        assert_eq!(digest.len(), 64);
        previous = Some(digest);
    }
    let mark = runtime.folded().unwrap();
    assert_eq!(mark.segments, 3);
    assert_eq!(mark.through_tick.get(), 20);
    assert_eq!(mark.digest, segments[2].digest);
    // A changed archived row or a broken chain gives another digest.
    let mut forged = segments[1].segment.clone();
    forged.ledger[0].cause.push('!');
    assert_ne!(
        fold_digest(Some(&segments[0].digest), &forged).unwrap(),
        segments[1].digest
    );
    assert_ne!(
        fold_digest(None, &segments[1].segment).unwrap(),
        segments[1].digest
    );
}

#[test]
fn a_folded_save_holds_only_the_kept_rows_and_replays() {
    let retention = window(8, 4, true);
    let mut runtime = Runtime::new(scenario(LaboratoryKind::DailyLifeRegional, retention)).unwrap();
    run(&mut runtime, 20);
    let json = runtime.save_json().unwrap();
    let save: Value = serde_json::from_str(&json).unwrap();
    let canonical = &save["canonical"];
    assert_eq!(canonical["folded"]["through_tick"], 12);
    assert_eq!(canonical["folded"]["segments"], 2);
    assert_eq!(canonical["world"]["schema_version"], 13);
    assert_eq!(canonical["world"]["checkpoint"]["through_tick"], 12);
    assert_eq!(
        canonical["world"]["economy"]["ledger"]
            .as_array()
            .unwrap()
            .len(),
        runtime.world().economy().ledger.len()
    );
    let mut loaded = Runtime::load_json(&json).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    assert_eq!(loaded.folded(), runtime.folded());
    // The loaded run goes on as the original.
    let (a, b) = (run(&mut loaded, 8), run(&mut runtime, 8));
    assert_eq!(a.events, b.events);
    assert_eq!(a.folded, b.folded);
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());

    // The digest is canonical state: a save that misstates it is refused.
    let mut forged = save.clone();
    let digest = save["canonical"]["folded"]["digest"].as_str().unwrap();
    forged["canonical"]["folded"]["digest"] = format!("0{}", &digest[1..]).into();
    if forged != save {
        assert!(Runtime::load_json(&forged.to_string()).is_err());
    }
    let mut forged = save.clone();
    forged["canonical"]["folded"]["segments"] = 3.into();
    assert!(Runtime::load_json(&forged.to_string()).is_err());
}

/// Slice 17d: the regional planner signs its contracts and ships late in a
/// run. Folding goes on through them and changes nothing. Long, so it is run
/// explicitly in release with the population that reaches them;
/// `FDE_FOLD_TICKS` (default 560) sets the horizon.
#[test]
#[ignore = "long run: contracts and cargo under folding"]
fn folding_changes_no_outcome_once_contracts_and_cargo_exist() {
    let ticks: u32 = std::env::var("FDE_FOLD_TICKS")
        .ok()
        .and_then(|ticks| ticks.parse().ok())
        .unwrap_or(560);
    let segments = same_outcome_of(LaboratoryKind::DailyLifeRegional, 8, 16, ticks, 30);
    let contracts: usize = segments
        .iter()
        .map(|folded| folded.segment.contract_receipts.len())
        .sum();
    assert!(contracts > 0, "the run reached its contracts");
    let last = segments.last().unwrap().segment.through_tick.get();
    assert!(
        last + 24 >= u64::from(ticks),
        "folding went on to the end: last boundary {last}"
    );
    println!(
        "{} segments, {contracts} contract receipts folded, last boundary {last}",
        segments.len()
    );
}

/// Measurement, not a gate: what folding the World saves. `FDE_FOLD_TICKS`
/// (default 240) and `FDE_FOLD_KIND=circulation` choose the run.
#[test]
#[ignore = "explicit world folding measurement"]
fn folding_measurement() {
    let ticks: u32 = std::env::var("FDE_FOLD_TICKS")
        .ok()
        .and_then(|ticks| ticks.parse().ok())
        .unwrap_or(240);
    let kind = match std::env::var("FDE_FOLD_KIND").as_deref() {
        Ok("circulation") => LaboratoryKind::DailyLifeCirculationResolute,
        _ => LaboratoryKind::DailyLifeRegional,
    };
    let only_folding = std::env::var("FDE_FOLD_ONLY").is_ok();
    for fold_world in [false, true] {
        if only_folding && !fold_world {
            continue;
        }
        let mut scenario = Scenario::laboratory_of_kind(
            kind,
            1517,
            LaboratoryOptions {
                population: 30,
                household_size: 0,
            },
            None,
        )
        .unwrap();
        scenario.config.retention = Some(window(8, 16, fold_world));
        let mut runtime = Runtime::new(scenario).unwrap();
        let start = std::time::Instant::now();
        let (mut segments, mut last_ticks) = (0, std::time::Duration::ZERO);
        for tick in 0..ticks {
            let step = std::time::Instant::now();
            segments += usize::from(runtime.step().unwrap().folded.is_some());
            if tick + 16 >= ticks {
                last_ticks += step.elapsed();
            }
        }
        let stepping = start.elapsed();
        let world = serde_json::to_vec(runtime.world()).unwrap().len();
        let save = runtime.save_json().unwrap().len();
        println!(
            "{kind:?} fold_world {fold_world}: {ticks} ticks in {stepping:?}, last 16 ticks mean {:?}, segments {segments}, ledger rows {}, world {world} bytes, save {save} bytes",
            last_ticks / 16,
            runtime.world().economy().ledger.len(),
        );
    }
}
