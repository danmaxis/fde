use fde_profiler::{MAX_CAPACITY, Profiler, ProfilerConfig};

#[test]
fn disabled_default_collects_nothing_and_serializes_without_clocks() {
    let mut profiler = Profiler::new(ProfilerConfig::default()).unwrap();
    assert!(!profiler.is_enabled());
    assert_eq!(profiler.start(), None);
    profiler.finish("tick", 1, None, 10);
    profiler.sample_process();
    let snapshot = profiler.snapshot();
    assert_eq!(snapshot.capacity, 256);
    assert_eq!(snapshot.retained, 0);
    assert!(snapshot.process.is_none());
    let json = serde_json::to_string(&snapshot).unwrap();
    assert!(!json.contains("Instant"));
    assert!(!json.contains("NaN"));
    assert_eq!(snapshot, serde_json::from_str(&json).unwrap());
}

#[test]
fn capacities_are_validated_in_constructor_and_config_deserialization() {
    for capacity in [0, MAX_CAPACITY + 1, usize::MAX] {
        assert!(
            Profiler::new(ProfilerConfig {
                capacity,
                ..Default::default()
            })
            .is_err()
        );
        let json = format!(r#"{{"enabled":false,"capacity":{capacity},"process_metrics":false}}"#);
        assert!(serde_json::from_str::<ProfilerConfig>(&json).is_err());
    }
    assert!(serde_json::from_str::<ProfilerConfig>("null").is_err());
    assert!(
        Profiler::new(ProfilerConfig {
            capacity: MAX_CAPACITY,
            ..Default::default()
        })
        .is_ok()
    );
}

#[test]
fn toggles_and_reset_reject_previous_epoch_spans() {
    let mut profiler = Profiler::new(ProfilerConfig {
        enabled: true,
        ..Default::default()
    })
    .unwrap();
    let old = profiler.start();
    profiler.set_enabled(false);
    profiler.finish("tick", 1, old, 1);
    assert_eq!(profiler.snapshot().retained, 0);
    profiler.set_enabled(true);
    profiler.finish("tick", 2, old, 1);
    assert_eq!(profiler.snapshot().retained, 0);
    let old = profiler.start();
    profiler.reset();
    profiler.finish("tick", 3, old, 1);
    assert_eq!(profiler.snapshot().retained, 0);
    let current = profiler.start();
    profiler.finish("tick", 4, current, 7);
    assert_eq!(profiler.snapshot().retained, 1);
    profiler.reset();
    let snapshot = profiler.snapshot();
    assert!(snapshot.enabled);
    assert_eq!(snapshot.retained, 0);
    assert_eq!(snapshot.dropped, 0);
}

#[test]
fn real_process_sample_has_honest_availability_and_units() {
    use fde_profiler::Metric;
    let mut profiler = Profiler::new(ProfilerConfig {
        enabled: true,
        process_metrics: true,
        ..Default::default()
    })
    .unwrap();
    profiler.sample_process();
    let snapshot = profiler.snapshot();
    let process = snapshot.process.unwrap();
    #[cfg(target_os = "linux")]
    if let Metric::Available(bytes) = process.rss_bytes {
        assert!(bytes > 0);
    }
    #[cfg(not(target_os = "linux"))]
    assert_eq!(process.rss_bytes, Metric::Unsupported);
    for _ in 0..10 {
        profiler.sample_process();
    }
    assert!(profiler.snapshot().process.is_some());
    profiler.set_enabled(false);
    let previous = profiler.snapshot().process;
    profiler.sample_process();
    assert_eq!(profiler.snapshot().process, previous);
}

#[test]
#[ignore = "explicit overhead characterization; no timing threshold"]
fn overhead_characterization() {
    use std::hint::black_box;
    use std::time::Instant;
    for (enabled, process_metrics) in [(false, false), (true, false), (true, true)] {
        let mut profiler = Profiler::new(ProfilerConfig {
            enabled,
            process_metrics,
            ..Default::default()
        })
        .unwrap();
        let before = Instant::now();
        for tick in 0..10_000 {
            let start = profiler.start();
            black_box(tick);
            profiler.finish(black_box("tick"), tick, start, 1);
            profiler.sample_process();
        }
        eprintln!(
            "enabled={enabled} process_metrics={process_metrics} iterations=10000 elapsed_ns={} retained={}",
            before.elapsed().as_nanos(),
            profiler.snapshot().retained
        );
    }
}
