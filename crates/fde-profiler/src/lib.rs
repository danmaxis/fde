//! Optional noncanonical runtime diagnostics, independent of the domain core.
//!
//! `snapshot()` is a diagnostic export, NEVER a canonical save or hash input.
//! Phase durations are inclusive wall time: nesting `tick` around other phases
//! is supported, but adding those totals would double count. Aggregates use only
//! the retained FIFO window, with nearest-rank p50/p95 and integer-floor mean.
//! Process metrics are a separate latest reading, not phase attribution or a
//! window average. Disabled collection does not read clocks/OS or allocate.
//! Explicit snapshot exports may allocate even while collection is disabled.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::time::Instant;

pub const MAX_CAPACITY: usize = 10_000;
pub const MAX_PHASES: usize = 64;
pub const MAX_PHASE_NAME_BYTES: usize = 96;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ConfigInput")]
pub struct ProfilerConfig {
    pub enabled: bool,
    pub capacity: usize,
    pub process_metrics: bool,
}

impl Default for ProfilerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            capacity: 256,
            process_metrics: false,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigInput {
    enabled: bool,
    capacity: usize,
    process_metrics: bool,
}

impl TryFrom<ConfigInput> for ProfilerConfig {
    type Error = ProfilerError;
    fn try_from(input: ConfigInput) -> Result<Self, Self::Error> {
        let config = Self {
            enabled: input.enabled,
            capacity: input.capacity,
            process_metrics: input.process_metrics,
        };
        config.validate()?;
        Ok(config)
    }
}

impl ProfilerConfig {
    fn validate(&self) -> Result<(), ProfilerError> {
        if self.capacity == 0 || self.capacity > MAX_CAPACITY {
            Err(ProfilerError::InvalidCapacity {
                capacity: self.capacity,
            })
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfilerError {
    InvalidCapacity { capacity: usize },
}

impl fmt::Display for ProfilerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCapacity { capacity } => write!(
                f,
                "profiler capacity {capacity} must be in 1..={MAX_CAPACITY}"
            ),
        }
    }
}

impl std::error::Error for ProfilerError {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSample {
    pub phase: String,
    pub tick: u64,
    pub elapsed_ns: u64,
    pub work_items: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseWindowStats {
    pub calls: u64,
    pub work_items: u64,
    pub total_elapsed_ns: u64,
    pub mean_ns: u64,
    pub p50_ns: u64,
    pub p95_ns: u64,
    pub max_ns: u64,
    /// Totals saturate at u64::MAX; mean and quantiles remain exact.
    pub totals_saturated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileDiagnostics {
    pub evicted: u64,
    pub invalid_phase_names: u64,
    pub phase_limit: u64,
    pub stale_spans: u64,
    pub elapsed_clamped: u64,
    /// Failed individual process metrics, not simulation errors or dropped spans.
    pub process_failures: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MetricFailure {
    Io,
    Parse,
    Overflow,
    InputTooLarge,
}

/// An unavailable reading is not a known zero and not platform unsupported.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Metric<T> {
    Available(T),
    Unsupported,
    Unavailable(MetricFailure),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessSample {
    /// Cumulative process user + system CPU in OS clock ticks, NOT ns or percent.
    /// No assumed CLK_TCK conversion; excludes reaped children's CPU counters.
    pub cpu_ticks: Metric<u64>,
    /// Resident set bytes from Linux VmRSS (kernel kB * 1024).
    pub rss_bytes: Metric<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSnapshot {
    pub schema_version: u32,
    pub enabled: bool,
    pub capacity: usize,
    pub process_metrics: bool,
    pub retained: usize,
    /// Lifetime evictions/rejected spans since reset; excludes disabled no-ops.
    pub dropped: u64,
    pub diagnostics: ProfileDiagnostics,
    pub timings_inclusive: bool,
    /// All phase statistics describe exactly `samples`, not lifetime totals.
    pub phases: BTreeMap<String, PhaseWindowStats>,
    /// Oldest first, at most capacity records across ALL phases combined.
    pub samples: Vec<ProfileSample>,
    /// None means not yet requested/opted out; otherwise the latest explicit
    /// call's reading (retained but not refreshed when collection is disabled).
    pub process: Option<ProcessSample>,
}

pub struct Profiler {
    config: ProfilerConfig,
    samples: VecDeque<ProfileSample>,
    diagnostics: ProfileDiagnostics,
    process: Option<ProcessSample>,
    epoch_start: Option<Instant>,
}

impl Profiler {
    pub fn new(config: ProfilerConfig) -> Result<Self, ProfilerError> {
        config.validate()?;
        let epoch_start = config.enabled.then(Instant::now);
        Ok(Self {
            config,
            samples: VecDeque::new(),
            diagnostics: ProfileDiagnostics::default(),
            process: None,
            epoch_start,
        })
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if self.config.enabled != enabled {
            self.config.enabled = enabled;
            self.epoch_start = enabled.then(Instant::now);
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.config.enabled
    }

    /// Clear all readings/counters but retain configuration and enabled state.
    pub fn reset(&mut self) {
        self.samples.clear();
        self.process = None;
        self.diagnostics = ProfileDiagnostics::default();
        self.epoch_start = self.config.enabled.then(Instant::now);
    }

    pub fn start(&self) -> Option<Instant> {
        self.config.enabled.then(Instant::now)
    }

    /// Records only a currently enabled span from the current epoch. With the
    /// required Instant token API, timestamps at/before the reset/enable boundary
    /// are rejected conservatively (including equal coarse-clock timestamps).
    /// Tokens belong to this instance; they are not authenticated capabilities.
    pub fn finish(&mut self, phase: &str, tick: u64, started: Option<Instant>, work_items: u64) {
        let Some(elapsed_ns) = self.elapsed_since(started) else {
            return;
        };
        self.record_elapsed(phase, tick, elapsed_ns, work_items);
    }

    /// Adds a later span to the sample `finish` already recorded for the same
    /// phase and tick, never creating one: the retained window keeps exactly one
    /// sample per phase per tick. Used when work belonging to a phase runs after
    /// the phase was closed, where a second `finish` would double its calls.
    /// Elapsed and work items add with saturation. A span with no matching
    /// retained sample (evicted, or never recorded) is counted as a stale span
    /// and otherwise dropped, with the same stale-token rules as `finish`.
    pub fn extend(&mut self, phase: &str, tick: u64, started: Option<Instant>, work_items: u64) {
        let Some(elapsed_ns) = self.elapsed_since(started) else {
            return;
        };
        match self
            .samples
            .iter_mut()
            .rev()
            .find(|sample| sample.phase == phase && sample.tick == tick)
        {
            Some(sample) => {
                sample.elapsed_ns = sample.elapsed_ns.saturating_add(elapsed_ns);
                sample.work_items = sample.work_items.saturating_add(work_items);
            }
            None => {
                self.diagnostics.stale_spans = self.diagnostics.stale_spans.saturating_add(1);
            }
        }
    }

    /// Elapsed nanoseconds of a currently valid span token; stale or clock
    /// regressing spans are counted and yield `None`.
    fn elapsed_since(&mut self, started: Option<Instant>) -> Option<u64> {
        if !self.config.enabled {
            return None;
        }
        let started = started?;
        if self.epoch_start.is_none_or(|epoch| started <= epoch) {
            self.diagnostics.stale_spans = self.diagnostics.stale_spans.saturating_add(1);
            return None;
        }
        let Some(duration) = Instant::now().checked_duration_since(started) else {
            self.diagnostics.stale_spans = self.diagnostics.stale_spans.saturating_add(1);
            return None;
        };
        Some(u64::try_from(duration.as_nanos()).unwrap_or_else(|_| {
            self.diagnostics.elapsed_clamped = self.diagnostics.elapsed_clamped.saturating_add(1);
            u64::MAX
        }))
    }

    fn record_elapsed(&mut self, phase: &str, tick: u64, elapsed_ns: u64, work_items: u64) {
        if !self.config.enabled {
            return;
        }
        if phase.is_empty()
            || phase.len() > MAX_PHASE_NAME_BYTES
            || phase.chars().any(char::is_control)
        {
            self.diagnostics.invalid_phase_names =
                self.diagnostics.invalid_phase_names.saturating_add(1);
            return;
        }
        // Count only the prospective retained window: evicted phase names do
        // not occupy a permanent registry. No unbounded per-phase buffers/map.
        let skip = usize::from(self.samples.len() == self.config.capacity);
        if !self.samples.iter().skip(skip).any(|s| s.phase == phase) {
            let names: BTreeSet<&str> = self
                .samples
                .iter()
                .skip(skip)
                .map(|s| s.phase.as_str())
                .collect();
            if names.len() >= MAX_PHASES {
                self.diagnostics.phase_limit = self.diagnostics.phase_limit.saturating_add(1);
                return;
            }
        }
        if self.samples.len() == self.config.capacity {
            self.samples.pop_front();
            self.diagnostics.evicted = self.diagnostics.evicted.saturating_add(1);
        }
        self.samples.push_back(ProfileSample {
            phase: phase.to_owned(),
            tick,
            elapsed_ns,
            work_items,
        });
    }

    /// Explicit whole-process request; caller invokes once per tick, outside
    /// phase spans. Retains just one reading, even if called more frequently.
    pub fn sample_process(&mut self) {
        if !self.config.enabled || !self.config.process_metrics {
            return;
        }
        let process = collect_process();
        for metric in [&process.cpu_ticks, &process.rss_bytes] {
            if matches!(metric, Metric::Unavailable(_)) {
                self.diagnostics.process_failures =
                    self.diagnostics.process_failures.saturating_add(1);
            }
        }
        self.process = Some(process);
    }

    pub fn snapshot(&self) -> ProfileSnapshot {
        let mut grouped: BTreeMap<String, Vec<&ProfileSample>> = BTreeMap::new();
        for sample in &self.samples {
            grouped
                .entry(sample.phase.clone())
                .or_default()
                .push(sample);
        }
        let phases = grouped
            .into_iter()
            .map(|(phase, samples)| {
                let total_ns: u128 = samples.iter().map(|s| u128::from(s.elapsed_ns)).sum();
                let work: u128 = samples.iter().map(|s| u128::from(s.work_items)).sum();
                let calls = samples.len() as u64;
                let mut sorted: Vec<u64> = samples.iter().map(|s| s.elapsed_ns).collect();
                sorted.sort_unstable();
                let quantile = |percent: usize| sorted[(percent * sorted.len()).div_ceil(100) - 1];
                let stats = PhaseWindowStats {
                    calls,
                    work_items: u64::try_from(work).unwrap_or(u64::MAX),
                    total_elapsed_ns: u64::try_from(total_ns).unwrap_or(u64::MAX),
                    mean_ns: (total_ns / u128::from(calls)) as u64,
                    p50_ns: quantile(50),
                    p95_ns: quantile(95),
                    max_ns: sorted[sorted.len() - 1],
                    totals_saturated: work > u128::from(u64::MAX)
                        || total_ns > u128::from(u64::MAX),
                };
                (phase, stats)
            })
            .collect();
        let d = &self.diagnostics;
        ProfileSnapshot {
            schema_version: 1,
            enabled: self.config.enabled,
            capacity: self.config.capacity,
            process_metrics: self.config.process_metrics,
            retained: self.samples.len(),
            dropped: d
                .evicted
                .saturating_add(d.invalid_phase_names)
                .saturating_add(d.phase_limit)
                .saturating_add(d.stale_spans),
            diagnostics: d.clone(),
            timings_inclusive: true,
            phases,
            samples: self.samples.iter().cloned().collect(),
            process: self.process.clone(),
        }
    }
}

#[cfg(target_os = "linux")]
fn collect_process() -> ProcessSample {
    ProcessSample {
        cpu_ticks: read_proc("/proc/self/stat", parse_cpu_ticks),
        rss_bytes: read_proc("/proc/self/status", parse_rss_bytes),
    }
}

#[cfg(not(target_os = "linux"))]
fn collect_process() -> ProcessSample {
    ProcessSample {
        cpu_ticks: Metric::Unsupported,
        rss_bytes: Metric::Unsupported,
    }
}

#[cfg(target_os = "linux")]
fn read_proc(path: &str, parse: fn(&str) -> Metric<u64>) -> Metric<u64> {
    use std::io::Read;
    const MAX_PROC_BYTES: u64 = 65_536;
    let Ok(file) = std::fs::File::open(path) else {
        return Metric::Unavailable(MetricFailure::Io);
    };
    let mut text = String::new();
    if file
        .take(MAX_PROC_BYTES + 1)
        .read_to_string(&mut text)
        .is_err()
    {
        return Metric::Unavailable(MetricFailure::Io);
    }
    if text.len() as u64 > MAX_PROC_BYTES {
        return Metric::Unavailable(MetricFailure::InputTooLarge);
    }
    parse(&text)
}

#[cfg(any(target_os = "linux", test))]
fn parse_cpu_ticks(stat: &str) -> Metric<u64> {
    // comm may contain spaces and ')'; the final ')' ends field 2.
    let Some((_, rest)) = stat.rsplit_once(')') else {
        return Metric::Unavailable(MetricFailure::Parse);
    };
    let mut fields = rest.split_whitespace();
    let Some(user) = fields.nth(11).and_then(|s| s.parse::<u64>().ok()) else {
        return Metric::Unavailable(MetricFailure::Parse);
    };
    let Some(system) = fields.next().and_then(|s| s.parse::<u64>().ok()) else {
        return Metric::Unavailable(MetricFailure::Parse);
    };
    match user.checked_add(system) {
        Some(ticks) => Metric::Available(ticks),
        None => Metric::Unavailable(MetricFailure::Overflow),
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_rss_bytes(status: &str) -> Metric<u64> {
    let Some(line) = status.lines().find_map(|line| line.strip_prefix("VmRSS:")) else {
        return Metric::Unavailable(MetricFailure::Parse);
    };
    let mut fields = line.split_whitespace();
    let Some(kb) = fields.next().and_then(|s| s.parse::<u64>().ok()) else {
        return Metric::Unavailable(MetricFailure::Parse);
    };
    if fields.next() != Some("kB") || fields.next().is_some() {
        return Metric::Unavailable(MetricFailure::Parse);
    }
    match kb.checked_mul(1024) {
        Some(bytes) => Metric::Available(bytes),
        None => Metric::Unavailable(MetricFailure::Overflow),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn enabled(capacity: usize) -> Profiler {
        Profiler::new(ProfilerConfig {
            enabled: true,
            capacity,
            process_metrics: false,
        })
        .unwrap()
    }
    #[test]
    fn retained_window_totals_quantiles_and_eviction_are_consistent() {
        let mut profiler = enabled(4);
        for (tick, ns) in [1000, 10, 20, 30, 40].into_iter().enumerate() {
            profiler.record_elapsed("tick", tick as u64, ns, 2);
        }
        let snapshot = profiler.snapshot();
        assert_eq!(snapshot.retained, 4);
        assert_eq!(snapshot.dropped, 1);
        assert_eq!(snapshot.samples[0].tick, 1);
        let stats = &snapshot.phases["tick"];
        assert_eq!(stats.calls, 4);
        assert_eq!(stats.work_items, 8);
        assert_eq!(stats.total_elapsed_ns, 100);
        assert_eq!(stats.mean_ns, 25);
        assert_eq!(stats.p50_ns, 20);
        assert_eq!(stats.p95_ns, 40);
        assert_eq!(stats.max_ns, 40);
        assert!(snapshot.timings_inclusive);
    }
    #[test]
    fn name_and_cardinality_bounds_do_not_panic_or_grow() {
        let mut profiler = enabled(MAX_CAPACITY);
        for phase in [
            "".to_owned(),
            "a".repeat(MAX_PHASE_NAME_BYTES + 1),
            "bad\nname".to_owned(),
        ] {
            profiler.record_elapsed(&phase, 0, 1, 1);
        }
        for i in 0..MAX_PHASES + 1 {
            profiler.record_elapsed(&format!("phase{i}"), 0, 1, 1);
        }
        let snapshot = profiler.snapshot();
        assert_eq!(snapshot.retained, MAX_PHASES);
        assert_eq!(snapshot.diagnostics.invalid_phase_names, 3);
        assert_eq!(snapshot.diagnostics.phase_limit, 1);
        assert_eq!(snapshot.dropped, 4);
        let mut tiny = enabled(1);
        tiny.record_elapsed("old", 0, 1, 1);
        tiny.record_elapsed("new", 1, 2, 1);
        assert_eq!(tiny.snapshot().phases.len(), 1);
        assert!(tiny.snapshot().phases.contains_key("new"));
    }
    #[test]
    fn disabled_recording_and_opted_out_process_sampling_are_noops() {
        let mut profiler = Profiler::new(Default::default()).unwrap();
        profiler.record_elapsed("", 0, 1, 1);
        assert_eq!(profiler.snapshot().dropped, 0);
        profiler.set_enabled(true);
        profiler.sample_process();
        assert!(profiler.snapshot().process.is_none());
        profiler.record_elapsed("phase", 0, 0, 0);
        assert_eq!(profiler.snapshot().phases["phase"].mean_ns, 0);
        profiler.set_enabled(false);
        profiler.reset();
        assert!(!profiler.is_enabled());
        assert!(profiler.snapshot().samples.is_empty());
    }
    #[test]
    fn overflow_totals_are_explicit_not_wrapped() {
        let mut profiler = enabled(2);
        profiler.record_elapsed("phase", 0, u64::MAX, u64::MAX);
        profiler.record_elapsed("phase", 1, u64::MAX, 1);
        let snapshot = profiler.snapshot();
        let stats = &snapshot.phases["phase"];
        assert_eq!(stats.total_elapsed_ns, u64::MAX);
        assert_eq!(stats.work_items, u64::MAX);
        assert_eq!(stats.mean_ns, u64::MAX);
        assert!(stats.totals_saturated);
    }
    #[test]
    fn process_parsing_preserves_zero_unavailable_and_overflow() {
        let stat = "123 (a tricky ) process) R 1 2 3 4 5 6 7 8 9 10 0 0";
        assert_eq!(parse_cpu_ticks(stat), Metric::Available(0));
        assert_eq!(
            parse_cpu_ticks("broken"),
            Metric::Unavailable(MetricFailure::Parse)
        );
        let overflow = format!("123 (a) R 1 2 3 4 5 6 7 8 9 10 {} 1", u64::MAX);
        assert_eq!(
            parse_cpu_ticks(&overflow),
            Metric::Unavailable(MetricFailure::Overflow)
        );
        assert_eq!(
            parse_rss_bytes("Name: test\nVmRSS: 0 kB\n"),
            Metric::Available(0)
        );
        assert_eq!(parse_rss_bytes("VmRSS: 42 kB"), Metric::Available(43008));
        for input in ["", "VmRSS: -1 kB", "VmRSS: 1 MB", "VmRSS: 1 kB junk"] {
            assert_eq!(
                parse_rss_bytes(input),
                Metric::Unavailable(MetricFailure::Parse)
            );
        }
        assert_eq!(
            parse_rss_bytes(&format!("VmRSS: {} kB", u64::MAX)),
            Metric::Unavailable(MetricFailure::Overflow)
        );
        assert_ne!(
            Metric::<u64>::Unsupported,
            Metric::Unavailable(MetricFailure::Io)
        );
    }

    #[test]
    fn multiple_phases_share_one_window_and_nonempty_export_roundtrips() {
        let mut profiler = enabled(3);
        profiler.record_elapsed("tick", 1, 100, 8);
        profiler.record_elapsed("people", 1, 10, 3);
        profiler.record_elapsed("tick", 2, 200, 9);
        profiler.record_elapsed("people", 2, 30, 5);
        let snapshot = profiler.snapshot();
        assert_eq!(snapshot.retained, 3);
        assert_eq!(snapshot.phases["tick"].calls, 1);
        assert_eq!(snapshot.phases["tick"].total_elapsed_ns, 200);
        assert_eq!(snapshot.phases["people"].calls, 2);
        assert_eq!(snapshot.phases["people"].mean_ns, 20);
        assert_eq!(snapshot.phases["people"].work_items, 8);
        assert_eq!(
            snapshot.samples.iter().map(|s| s.work_items).sum::<u64>(),
            17
        );
        let json = serde_json::to_string(&snapshot).unwrap();
        assert_eq!(
            serde_json::from_str::<ProfileSnapshot>(&json).unwrap(),
            snapshot
        );
        for metric in [
            Metric::Available(0),
            Metric::Unsupported,
            Metric::Unavailable(MetricFailure::Parse),
        ] {
            let json = serde_json::to_string(&metric).unwrap();
            assert_eq!(serde_json::from_str::<Metric<u64>>(&json).unwrap(), metric);
            assert_ne!(json, "null");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn missing_proc_read_is_unavailable_not_zero_or_unsupported() {
        assert_eq!(
            read_proc("/proc/self/fde-profiler-no-such-counter", parse_cpu_ticks),
            Metric::Unavailable(MetricFailure::Io)
        );
    }

    /// A span timed after its phase was finished (scheduled justice work runs
    /// after the `scheduled_work` sample is closed) adds its time to that tick's
    /// sample. It must not add a sample, so the retained capacity of eight
    /// phases over 32 ticks is unchanged.
    #[test]
    fn extend_adds_elapsed_and_work_to_the_matching_sample_without_a_new_sample() {
        let mut profiler = enabled(8);
        std::thread::sleep(std::time::Duration::from_millis(2));
        let first = profiler.start();
        std::thread::sleep(std::time::Duration::from_millis(2));
        profiler.finish("scheduled_work", 1, first, 3);
        profiler.finish("scheduled_work", 2, profiler.start(), 5);
        let before = profiler.snapshot();
        let second = profiler.start();
        std::thread::sleep(std::time::Duration::from_millis(2));
        profiler.extend("scheduled_work", 1, second, 2);
        let after = profiler.snapshot();
        assert_eq!(after.retained, before.retained);
        assert_eq!(after.dropped, before.dropped);
        assert!(
            after.samples[0].elapsed_ns >= before.samples[0].elapsed_ns + 2_000_000,
            "{} vs {}",
            after.samples[0].elapsed_ns,
            before.samples[0].elapsed_ns
        );
        assert_eq!(after.samples[0].work_items, 5);
        // Only the matching tick changes.
        assert_eq!(after.samples[1], before.samples[1]);
    }

    #[test]
    fn extend_at_full_capacity_evicts_nothing() {
        let mut profiler = enabled(2);
        std::thread::sleep(std::time::Duration::from_millis(2));
        profiler.finish("a", 1, profiler.start(), 0);
        profiler.finish("b", 1, profiler.start(), 0);
        profiler.extend("a", 1, profiler.start(), 0);
        let snapshot = profiler.snapshot();
        assert_eq!(snapshot.retained, 2);
        assert_eq!(snapshot.dropped, 0);
        assert_eq!(snapshot.samples[0].phase, "a");
    }

    #[test]
    fn extend_without_a_matching_sample_or_with_a_stale_token_is_counted_not_recorded() {
        let mut profiler = enabled(4);
        std::thread::sleep(std::time::Duration::from_millis(2));
        let token = profiler.start();
        profiler.extend("scheduled_work", 1, token, 1);
        assert_eq!(profiler.snapshot().retained, 0);
        assert_eq!(profiler.snapshot().diagnostics.stale_spans, 1);
        profiler.finish("scheduled_work", 1, profiler.start(), 1);
        let stale = profiler.start();
        profiler.reset();
        profiler.finish("scheduled_work", 1, profiler.start(), 1);
        profiler.extend("scheduled_work", 1, stale, 1);
        assert_eq!(profiler.snapshot().diagnostics.stale_spans, 1);
        assert_eq!(profiler.snapshot().samples[0].work_items, 1);
    }

    #[test]
    fn extend_is_a_no_op_while_disabled() {
        let mut profiler = Profiler::new(ProfilerConfig::default()).unwrap();
        profiler.extend("scheduled_work", 1, profiler.start(), 1);
        let snapshot = profiler.snapshot();
        assert_eq!(snapshot.retained, 0);
        assert_eq!(snapshot.diagnostics, ProfileDiagnostics::default());
    }
}
