//! Slice 17b: sealed event segments. A run that declares retention hands old
//! events to the host as digest-chained segments and keeps only a recent
//! window. Sealing changes no outcome: nothing is dropped, only moved.
use fde_runtime::{
    CausalEvent, LaboratoryKind, LaboratoryOptions, Retention, Runtime, RuntimeError, Scenario,
    SealedSegment, seal_digest,
};
use serde_json::Value;

fn scenario(retention: Option<Retention>) -> Scenario {
    let mut scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeRegional,
        1517,
        LaboratoryOptions {
            population: 8,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    scenario.config.retention = retention;
    scenario
}

const WINDOW: Retention = Retention {
    seal_every_ticks: 8,
    keep_ticks: 4,
    fold_world: false,
};

/// Step `ticks`, checking the published hash each tick, and collect what the
/// steps published and sealed.
fn run(runtime: &mut Runtime, ticks: u32) -> (Vec<CausalEvent>, Vec<SealedSegment>) {
    let (mut published, mut segments) = (Vec::new(), Vec::new());
    for _ in 0..ticks {
        let result = runtime.step().unwrap();
        assert_eq!(result.state_hash, runtime.state_hash().unwrap());
        published.extend(result.events);
        segments.extend(result.sealed);
    }
    (published, segments)
}

#[test]
fn sealing_moves_events_out_without_changing_any_outcome() {
    let mut plain = Runtime::new(scenario(None)).unwrap();
    let mut sealed = Runtime::new(scenario(Some(WINDOW))).unwrap();
    let (plain_published, none) = run(&mut plain, 40);
    let (published, segments) = run(&mut sealed, 40);
    assert!(none.is_empty());
    assert_eq!(sealed.world(), plain.world());
    assert_eq!(published, plain_published);

    // Sealed at ticks 8, 16, 24, 32 and 40, each time through `tick - 4`.
    assert_eq!(
        segments
            .iter()
            .map(|s| s.through_tick.get())
            .collect::<Vec<_>>(),
        [4, 12, 20, 28, 36]
    );
    // Archive plus window is the whole history, ids dense and in order.
    let mut all: Vec<CausalEvent> = Vec::new();
    for segment in &segments {
        assert_eq!(segment.first_event, all.len() as u64);
        all.extend(segment.events.iter().cloned());
    }
    let archived = all.len();
    all.extend(sealed.events().iter().cloned());
    assert_eq!(all, plain.events());
    assert!(sealed.events().iter().all(|event| event.tick.get() > 36));
    assert!(sealed.events().len() < plain.events().len() / 4);

    let mark = sealed.sealed().unwrap();
    assert_eq!(mark.events, archived as u64);
    assert_eq!(mark.through_tick.get(), 36);
    assert_eq!(mark.digest, segments.last().unwrap().digest);
    assert!(plain.sealed().is_none());
}

#[test]
fn each_segment_digest_chains_over_the_previous_one() {
    let mut runtime = Runtime::new(scenario(Some(WINDOW))).unwrap();
    let (_, segments) = run(&mut runtime, 24);
    assert_eq!(segments.len(), 3);
    let mut previous: Option<String> = None;
    for segment in &segments {
        let digest = seal_digest(previous.as_deref(), &segment.events).unwrap();
        assert_eq!(digest, segment.digest);
        assert_eq!(digest.len(), 64);
        previous = Some(digest);
    }
    // A changed archived event or a broken chain gives another digest.
    let mut forged = segments[1].events.clone();
    forged[0].message.push('!');
    assert_ne!(
        seal_digest(Some(&segments[0].digest), &forged).unwrap(),
        segments[1].digest
    );
    assert_ne!(
        seal_digest(None, &segments[1].events).unwrap(),
        segments[1].digest
    );
}

#[test]
fn a_sealed_save_holds_only_the_window_and_replays() {
    let mut runtime = Runtime::new(scenario(Some(WINDOW))).unwrap();
    run(&mut runtime, 20);
    let json = runtime.save_json().unwrap();
    let save: Value = serde_json::from_str(&json).unwrap();
    let canonical = &save["canonical"];
    assert_eq!(
        canonical["events"].as_array().unwrap().len(),
        runtime.events().len()
    );
    assert_eq!(canonical["sealed"]["through_tick"], 12);
    assert_eq!(
        canonical["events"][0]["id"].as_u64(),
        canonical["sealed"]["events"].as_u64()
    );
    let loaded = Runtime::load_json(&json).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    assert_eq!(loaded.sealed(), runtime.sealed());

    // The digest is canonical state: a save that misstates it is refused.
    let mut forged = save.clone();
    let digest = save["canonical"]["sealed"]["digest"].as_str().unwrap();
    forged["canonical"]["sealed"]["digest"] = format!("0{}", &digest[1..]).into();
    if forged == save {
        forged["canonical"]["sealed"]["digest"] = format!("1{}", &digest[1..]).into();
    }
    assert!(matches!(
        Runtime::load_json(&forged.to_string()),
        Err(RuntimeError::InvalidSnapshot)
    ));

    // The run continues identically after loading.
    let mut loaded = loaded;
    let (a, sa) = run(&mut runtime, 8);
    let (b, sb) = run(&mut loaded, 8);
    assert_eq!(a, b);
    assert_eq!(sa, sb);
    assert_eq!(sa.len(), 1);
}

#[test]
fn an_undeclared_retention_leaves_saves_and_results_untouched() {
    let mut runtime = Runtime::new(scenario(None)).unwrap();
    let result = runtime.step().unwrap();
    assert!(
        serde_json::to_value(&result)
            .unwrap()
            .get("sealed")
            .is_none()
    );
    runtime.step_n(9).unwrap();
    let save: Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert!(save["canonical"].get("sealed").is_none());
    assert!(save["canonical"]["config"].get("retention").is_none());
}

#[test]
fn an_unsound_retention_is_refused() {
    for (seal_every_ticks, keep_ticks) in [(0, 4), (8, 0), (10_001, 4), (8, 10_001)] {
        let retention = Retention {
            seal_every_ticks,
            keep_ticks,
            fold_world: false,
        };
        assert!(matches!(
            Runtime::new(scenario(Some(retention))),
            Err(RuntimeError::InvalidConfig)
        ));
    }
}

#[test]
fn causes_are_answered_from_the_window_and_name_what_is_archived() {
    let mut runtime = Runtime::new(scenario(Some(WINDOW))).unwrap();
    run(&mut runtime, 24);
    let first = runtime.sealed().unwrap().events;
    // Every live event still resolves; ancestors below the window are left
    // to the archive.
    for event in runtime.events() {
        let causes = runtime.causes(event.id).unwrap();
        assert!(causes.iter().all(|cause| cause.id >= first));
    }
    assert!(matches!(
        runtime.causes(first - 1),
        Err(RuntimeError::InvalidSnapshot)
    ));
}

/// Measurement, not a gate: what a window saves on the regional scenario.
#[test]
#[ignore = "explicit 240-tick sealing measurement"]
fn sealing_measurement_240_ticks() {
    for retention in [
        None,
        Some(Retention {
            seal_every_ticks: 8,
            keep_ticks: 16,
            fold_world: false,
        }),
    ] {
        let mut scenario = Scenario::laboratory_of_kind(
            LaboratoryKind::DailyLifeRegional,
            1517,
            LaboratoryOptions {
                population: 30,
                household_size: 0,
            },
            None,
        )
        .unwrap();
        scenario.config.retention = retention;
        let mut runtime = Runtime::new(scenario).unwrap();
        let start = std::time::Instant::now();
        let mut archived = 0;
        for _ in 0..240 {
            archived += runtime.step().unwrap().sealed.map_or(0, |s| s.events.len());
        }
        let stepping = start.elapsed();
        let start = std::time::Instant::now();
        let save = runtime.save_json().unwrap();
        println!(
            "retention {retention:?}: stepping {stepping:?}, retained events {}, archived {archived}, save {} bytes in {:?}",
            runtime.events().len(),
            save.len(),
            start.elapsed()
        );
    }
}
