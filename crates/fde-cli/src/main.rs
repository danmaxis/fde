//! Headless entry point for deterministic simulation and diagnostic profiling.
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use fde_profiler::ProfilerConfig;
use fde_runtime::{
    ExecutionLimits, FoldedSegment, InputRecord, LaboratoryKind, LaboratoryOptions,
    LaboratorySpace, Retention, Runtime, Scenario, SealedSegment, fold_digest, seal_digest,
};
use fde_types::{LocationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

const MAX_INPUT_BYTES: u64 = 128 * 1024 * 1024;
const MAX_TICKS: u32 = 240;
const HELP: &str = "fde-cli — deterministic headless simulation

Usage:
  fde-cli run [--seed <u32>] [--ticks <0..240>] [OPTIONS]
  fde-cli resume --snapshot <path> [--ticks <0..240>] [OPTIONS]
  fde-cli replay --input-log <path> [OPTIONS]
  fde-cli verify-archive [--archive <path>] [--world-archive <path>] [--snapshot <path>]
  fde-cli --help

Defaults: seed 42011; ticks 1. Each run/resume batch is at most 240 ticks.
Replay targets obey the scenario's validated runtime tick limit (at most 10000).
Options:
  --population <N>          Positive laboratory population (run only; default 30)
  --spatial                 Host-declared initial logical locations (run only)
  --laboratory-kind <KIND>  standard|fuel_shortage|fde15|daily_life|daily_life_planner|
                            daily_life_regional|daily_life_regional_flexible|
                            daily_life_regional_resolute|daily_life_circulation_flexible|
                            daily_life_circulation_resolute|daily_life_lending_bank|
                            daily_life_lending_shark|daily_life_lending_servitude|
                            daily_life_two_voices|daily_life_one_at_the_table|
                            daily_life_for_gain|daily_life_factions
                            (run only; default standard; supports --spatial; the
                            daily-life kinds imply it)
  --max-people <N>          Optional host population ceiling; no default ceiling
  --max-actors <N>          Optional host automated-actor ceiling
  --seal-every <N>          Sealing interval in ticks (run only; 1..=10000; requires --keep-ticks)
  --keep-ticks <M>          Retention window in ticks (run only; 1..=10000; requires --seal-every)
  --archive <path>          Export sealed segments to a new file (run) or verify them
                            (verify-archive). A server part file verifies too: from
                            event 0, or from the anchor its header states (the answer
                            reports first_event and anchor)
  --world-archive <path>    Fold the World behind the retention window and export the
                            folded rows to a new file (run; requires retention; an
                            input older than the window can then no longer be
                            resent), or verify such a file (verify-archive)
  --snapshot <path>         Resume snapshot or optional verify-archive comparison
  --profile                 Export noncanonical runtime diagnostics on stdout
  --process-metrics         Opt-in OS metrics; requires --profile
  --save <path>             Export a validated canonical snapshot
  --export-input-log <path> Export versioned scenario, epoch, actual inputs,
                            target tick and SHA256 (not an explanatory event log)
  --help                    Show this help (alone or after a command)

Input files are bounded to 128 MiB before parsing. Output files are created
exclusively and never overwritten. Multiple file exports are not filesystem-
atomic: if a later write fails, earlier files may remain; no success is printed.
Profiling is disabled by default and never enters saves, input logs or hashes.
Resume/replay validation is unprofiled; replay diagnostics have no tick samples.
No production, dispatch or other scheduling policy is added by this wrapper.
";

#[derive(Debug)]
enum CliError {
    Usage(String),
    Input(String),
    InputTooLarge,
    Validation(String),
    Runtime(String),
    Output(String),
}
impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Usage(s) => write!(f, "usage: {s}\n{HELP}"),
            Self::Input(s) => write!(f, "input: {s}"),
            Self::InputTooLarge => write!(f, "input_too_large: maximum input is 128 MiB"),
            Self::Validation(s) => write!(f, "validation: {s}"),
            Self::Runtime(s) => write!(f, "runtime: {s}"),
            Self::Output(s) => write!(f, "output: {s}"),
        }
    }
}

enum Source {
    Run(u32),
    Resume(PathBuf),
    Replay(PathBuf),
    VerifyArchive {
        archive: Option<PathBuf>,
        world_archive: Option<PathBuf>,
        snapshot: Option<PathBuf>,
    },
}
struct Options {
    source: Source,
    population: usize,
    spatial: bool,
    kind: LaboratoryKind,
    limits: ExecutionLimits,
    ticks: u32,
    retention: Option<Retention>,
    archive: Option<PathBuf>,
    world_archive: Option<PathBuf>,
    profile: bool,
    process_metrics: bool,
    save: Option<PathBuf>,
    export: Option<PathBuf>,
}

/// Versioned replay input, deliberately separate from both snapshots and events.
/// Scenario carries its versioned configuration and seed; schema v1 selects
/// the current runtime pipeline/seed-strategy contract.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplayLog {
    schema_version: u32,
    scenario: Scenario,
    epoch: u64,
    inputs: Vec<InputRecord>,
    tick: u64,
    state_hash: String,
}

fn usage(message: &str) -> CliError {
    CliError::Usage(message.into())
}
fn number(value: &OsString, name: &str) -> Result<u32, CliError> {
    let text = value
        .to_str()
        .ok_or_else(|| usage("numeric arguments must be UTF-8"))?;
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(usage(&format!("{name} must be an unsigned integer")));
    }
    text.parse()
        .map_err(|_| usage(&format!("{name} exceeds u32")))
}
fn parse(args: Vec<OsString>) -> Result<Option<Options>, CliError> {
    if args == [OsString::from("--help")] {
        return Ok(None);
    }
    let command = args
        .first()
        .and_then(|v| v.to_str())
        .ok_or_else(|| usage("expected a command"))?;
    if !matches!(command, "run" | "resume" | "replay" | "verify-archive") {
        return Err(usage("unknown command"));
    }
    if args.len() == 2 && args[1] == "--help" {
        return Ok(None);
    }
    let mut flags = BTreeMap::new();
    let mut iter = args[1..].iter();
    while let Some(flag) = iter.next() {
        let flag = flag.to_str().ok_or_else(|| usage("flags must be UTF-8"))?;
        let takes_value = match flag {
            "--spatial" if command == "run" => false,
            "--laboratory-kind" if command == "run" => true,
            "--profile" | "--process-metrics" if command != "verify-archive" => false,
            "--save" | "--export-input-log" if command != "verify-archive" => true,
            "--max-people" | "--max-actors" if command != "verify-archive" => true,
            "--seed" if command == "run" => true,
            "--population" if command == "run" => true,
            "--seal-every" | "--keep-ticks" if command == "run" => true,
            "--archive" | "--world-archive" if matches!(command, "run" | "verify-archive") => true,
            "--ticks" if matches!(command, "run" | "resume") => true,
            "--snapshot" if matches!(command, "resume" | "verify-archive") => true,
            "--input-log" if command == "replay" => true,
            _ => return Err(usage(&format!("unknown or inapplicable flag: {flag}"))),
        };
        if flags.contains_key(flag) {
            return Err(usage(&format!("duplicate flag: {flag}")));
        }
        let value = if takes_value {
            let value = iter
                .next()
                .ok_or_else(|| usage(&format!("missing value: {flag}")))?;
            if value.is_empty() || value.to_string_lossy().starts_with("--") {
                return Err(usage(&format!("missing value: {flag}")));
            }
            value.clone()
        } else {
            OsString::new()
        };
        flags.insert(flag.to_owned(), value);
    }
    if command == "verify-archive" {
        let archive = flags.get("--archive").map(PathBuf::from);
        let world_archive = flags.get("--world-archive").map(PathBuf::from);
        if archive.is_none() && world_archive.is_none() {
            return Err(usage("required flag: --archive or --world-archive"));
        }
        let snapshot = flags.get("--snapshot").map(PathBuf::from);
        return Ok(Some(Options {
            source: Source::VerifyArchive {
                archive,
                world_archive,
                snapshot,
            },
            population: 30,
            spatial: false,
            kind: LaboratoryKind::Standard,
            limits: ExecutionLimits::default(),
            ticks: 0,
            retention: None,
            archive: None,
            world_archive: None,
            profile: false,
            process_metrics: false,
            save: None,
            export: None,
        }));
    }
    let profile = flags.contains_key("--profile");
    let process_metrics = flags.contains_key("--process-metrics");
    if process_metrics && !profile {
        return Err(usage("--process-metrics requires --profile"));
    }
    let ticks = flags
        .get("--ticks")
        .map(|v| number(v, "ticks"))
        .transpose()?
        .unwrap_or(1);
    if ticks > MAX_TICKS {
        return Err(usage("ticks must be in 0..240"));
    }
    let required_path = |flag: &str| {
        flags
            .get(flag)
            .map(PathBuf::from)
            .ok_or_else(|| usage(&format!("required flag: {flag}")))
    };
    let source = match command {
        "run" => Source::Run(
            flags
                .get("--seed")
                .map(|v| number(v, "seed"))
                .transpose()?
                .unwrap_or(42011),
        ),
        "resume" => Source::Resume(required_path("--snapshot")?),
        "replay" => Source::Replay(required_path("--input-log")?),
        _ => return Err(usage("unknown command")),
    };
    let population = flags
        .get("--population")
        .map(|value| {
            let text = value
                .to_str()
                .ok_or_else(|| usage("population must be UTF-8"))?;
            if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
                return Err(usage("population must be a positive integer"));
            }
            text.parse::<usize>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| usage("population must be a positive integer fitting usize"))
        })
        .transpose()?
        .unwrap_or(30);
    let kind = match flags
        .get("--laboratory-kind")
        .map(|value| value.to_str())
        .unwrap_or(Some("standard"))
    {
        Some("standard") => LaboratoryKind::Standard,
        Some("fuel_shortage") => LaboratoryKind::FuelShortage,
        Some("fde15") => LaboratoryKind::Fde15,
        Some("daily_life") => LaboratoryKind::DailyLife,
        Some("daily_life_planner") => LaboratoryKind::DailyLifePlanner,
        Some("daily_life_regional") => LaboratoryKind::DailyLifeRegional,
        Some("daily_life_regional_flexible") => LaboratoryKind::DailyLifeRegionalFlexible,
        Some("daily_life_regional_resolute") => LaboratoryKind::DailyLifeRegionalResolute,
        Some("daily_life_circulation_flexible") => LaboratoryKind::DailyLifeCirculationFlexible,
        Some("daily_life_circulation_resolute") => LaboratoryKind::DailyLifeCirculationResolute,
        Some("daily_life_lending_bank") => LaboratoryKind::DailyLifeLendingBank,
        Some("daily_life_lending_shark") => LaboratoryKind::DailyLifeLendingShark,
        Some("daily_life_lending_servitude") => LaboratoryKind::DailyLifeLendingServitude,
        Some("daily_life_two_voices") => LaboratoryKind::DailyLifeTwoVoices,
        Some("daily_life_one_at_the_table") => LaboratoryKind::DailyLifeOneAtTheTable,
        Some("daily_life_for_gain") => LaboratoryKind::DailyLifeForGain,
        Some("daily_life_factions") => LaboratoryKind::DailyLifeFactions,
        _ => {
            return Err(usage(
                "--laboratory-kind must be standard, fuel_shortage, fde15, daily_life, \
                 daily_life_planner, daily_life_regional, daily_life_regional_flexible, \
                 daily_life_regional_resolute, daily_life_circulation_flexible, \
                 daily_life_circulation_resolute, daily_life_lending_bank, \
                 daily_life_lending_shark, daily_life_lending_servitude, \
                 daily_life_two_voices, daily_life_one_at_the_table, \
                 daily_life_for_gain or daily_life_factions",
            ));
        }
    };
    let save = flags.get("--save").map(PathBuf::from);
    let ceiling = |flag: &str| {
        flags
            .get(flag)
            .map(|value| {
                value
                    .to_str()
                    .filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
                    .and_then(|text| text.parse::<usize>().ok())
                    .filter(|n| *n > 0)
                    .ok_or_else(|| {
                        usage(&format!("{flag} must be a positive integer fitting usize"))
                    })
            })
            .transpose()
    };
    let limits = ExecutionLimits {
        max_people: ceiling("--max-people")?,
        max_automated_actors: ceiling("--max-actors")?,
    };
    let seal_every = flags
        .get("--seal-every")
        .map(|v| number(v, "seal-every"))
        .transpose()?;
    let keep_ticks = flags
        .get("--keep-ticks")
        .map(|v| number(v, "keep-ticks"))
        .transpose()?;
    let world_archive = flags.get("--world-archive").map(PathBuf::from);
    let retention = match (seal_every, keep_ticks) {
        (Some(s), Some(k)) => {
            if !(1..=10000).contains(&s) {
                return Err(usage("seal-every must be an integer in 1..=10000"));
            }
            if !(1..=10000).contains(&k) {
                return Err(usage("keep-ticks must be an integer in 1..=10000"));
            }
            Some(Retention {
                seal_every_ticks: u64::from(s),
                keep_ticks: u64::from(k),
                // Folding is declared by naming where the folded rows go.
                fold_world: world_archive.is_some(),
            })
        }
        (None, None) => None,
        (Some(_), None) => return Err(usage("--seal-every requires --keep-ticks")),
        (None, Some(_)) => return Err(usage("--keep-ticks requires --seal-every")),
    };
    let archive = flags.get("--archive").map(PathBuf::from);
    if archive.is_some() && retention.is_none() {
        return Err(usage(
            "--archive requires retention (--seal-every and --keep-ticks)",
        ));
    }
    if world_archive.is_some() && retention.is_none() {
        return Err(usage(
            "--world-archive requires retention (--seal-every and --keep-ticks)",
        ));
    }
    let export = flags.get("--export-input-log").map(PathBuf::from);
    if save.is_some() && save == export {
        return Err(usage("output paths must be distinct"));
    }
    if archive.is_some() && (archive == save || archive == export) {
        return Err(usage("output paths must be distinct"));
    }
    if world_archive.is_some()
        && (world_archive == save || world_archive == export || world_archive == archive)
    {
        return Err(usage("output paths must be distinct"));
    }
    Ok(Some(Options {
        source,
        population,
        spatial: flags.contains_key("--spatial"),
        kind,
        limits,
        ticks,
        retention,
        archive,
        world_archive,
        profile,
        process_metrics,
        save,
        export,
    }))
}

fn read_bounded(path: &Path) -> Result<String, CliError> {
    let file = File::open(path).map_err(|e| CliError::Input(format!("{}: {e}", path.display())))?;
    if file
        .metadata()
        .map_err(|e| CliError::Input(e.to_string()))?
        .len()
        > MAX_INPUT_BYTES
    {
        return Err(CliError::InputTooLarge);
    }
    let mut bytes = Vec::new();
    file.take(MAX_INPUT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| CliError::Input(e.to_string()))?;
    if bytes.len() as u64 > MAX_INPUT_BYTES {
        return Err(CliError::InputTooLarge);
    }
    String::from_utf8(bytes).map_err(|e| CliError::Validation(e.to_string()))
}
fn create_output(path: &Path, bytes: &[u8]) -> Result<(), CliError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| {
            CliError::Output(format!(
                "{} (existing files are never overwritten): {e}",
                path.display()
            ))
        })?;
    file.write_all(bytes)
        .and_then(|()| file.flush())
        .map_err(|e| CliError::Output(format!("{}: {e}", path.display())))
}

fn spatial_space(kind: LaboratoryKind, population: usize) -> Result<LaboratorySpace, CliError> {
    let count = u64::try_from(population)
        .map_err(|_| CliError::Validation("population does not fit a location map".into()))?;
    let locations = (1..=count)
        .map(|id| {
            let location = if kind.is_fde15_family() {
                match id {
                    1 | 2 => 1,
                    4 => 3,
                    _ => 2,
                }
            } else {
                1
            };
            (PersonId(id), LocationId(location))
        })
        .collect();
    Ok(LaboratorySpace {
        source: "generated.v1".into(),
        market: Some(LocationId(if kind.is_fde15_family() { 2 } else { 1 })),
        locations,
    })
}

/// The header line a server part file starts with.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchivePartLine {
    archive_part: ArchivePart,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchivePart {
    schema_version: u32,
    #[allow(dead_code)]
    epoch: u64,
    #[allow(dead_code)]
    part: u64,
    first_event: u64,
    previous_digest: Option<String>,
}

/// Verify a file of folded World segments: sequences dense from one, each
/// digest chained over the one before, and the end of the chain equal to the
/// snapshot's when one is given.
fn verify_world_archive(
    archive_path: &Path,
    snapshot_path: Option<&Path>,
) -> Result<serde_json::Value, CliError> {
    let text = read_bounded(archive_path)?;
    let mut previous: Option<String> = None;
    let (mut segments, mut through_tick) = (0u64, None);
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let folded: FoldedSegment = serde_json::from_str(line).map_err(|e| {
            CliError::Validation(format!("invalid folded segment at line {}: {e}", index + 1))
        })?;
        let tick = folded.segment.through_tick;
        if folded.segment.sequence != segments + 1 || through_tick.is_some_and(|last| tick <= last)
        {
            return Err(CliError::Validation(format!(
                "folded segment at line {} does not continue the one before it",
                index + 1
            )));
        }
        let digest = fold_digest(previous.as_deref(), &folded.segment)
            .map_err(|e| CliError::Validation(e.to_string()))?;
        if digest != folded.digest {
            return Err(CliError::Validation(format!(
                "digest mismatch for folded segment at line {}: computed {digest}, found {}",
                index + 1,
                folded.digest
            )));
        }
        previous = Some(digest);
        segments += 1;
        through_tick = Some(tick);
    }
    if let Some(snapshot_path) = snapshot_path {
        let save: serde_json::Value = serde_json::from_str(&read_bounded(snapshot_path)?)
            .map_err(|e| CliError::Validation(e.to_string()))?;
        let folded = &save["canonical"]["folded"];
        let stated = (
            folded["segments"].as_u64().unwrap_or(0),
            folded["digest"].as_str().map(str::to_owned),
        );
        if stated != (segments, previous.clone()) {
            return Err(CliError::Validation(format!(
                "world archive ends at segment {segments} with digest {previous:?}, the snapshot at segment {} with digest {:?}",
                stated.0, stated.1
            )));
        }
    }
    Ok(serde_json::json!({
        "segments": segments,
        "through_tick": through_tick,
        "digest": previous,
    }))
}

fn verify_archive(
    archive_path: &Path,
    snapshot_path: Option<&Path>,
) -> Result<serde_json::Value, CliError> {
    let archive_text = read_bounded(archive_path)?;
    let mut expected_next_id: u64 = 0;
    let mut previous_digest: Option<String> = None;
    let mut segment_count = 0;
    // Where the verified chain starts. A plain archive and a first part start
    // at event 0; a later server part starts at the anchor its header states.
    let mut first_event: u64 = 0;
    let mut anchor: Option<String> = None;
    let mut started = false;

    for (line_idx, line) in archive_text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("{\"archive_part\":") {
            let header: ArchivePartLine = serde_json::from_str(trimmed).map_err(|e| {
                CliError::Validation(format!("invalid part header at line {}: {e}", line_idx + 1))
            })?;
            let header = header.archive_part;
            if header.schema_version != 1 {
                return Err(CliError::Validation(format!(
                    "unsupported part header version at line {}",
                    line_idx + 1
                )));
            }
            if !started {
                // The file's first line: the chain is verified from here.
                if (header.first_event == 0) != header.previous_digest.is_none() {
                    return Err(CliError::Validation(format!(
                        "part header at line {} must state a previous digest exactly when it starts after event 0",
                        line_idx + 1
                    )));
                }
                expected_next_id = header.first_event;
                previous_digest = header.previous_digest.clone();
                first_event = header.first_event;
                anchor = header.previous_digest;
                started = true;
            } else if header.first_event != expected_next_id
                || header.previous_digest != previous_digest
            {
                return Err(CliError::Validation(format!(
                    "part header at line {} does not continue the chain before it",
                    line_idx + 1
                )));
            }
            continue;
        }
        started = true;
        let segment: SealedSegment = serde_json::from_str(trimmed).map_err(|e| {
            CliError::Validation(format!(
                "invalid segment JSON at line {}: {e}",
                line_idx + 1
            ))
        })?;

        if segment.first_event != expected_next_id {
            return Err(CliError::Validation(format!(
                "segment at line {} has first_event {}, expected {}",
                line_idx + 1,
                segment.first_event,
                expected_next_id
            )));
        }

        for event in &segment.events {
            if event.id != expected_next_id {
                return Err(CliError::Validation(format!(
                    "event id {} is not dense from expected {}",
                    event.id, expected_next_id
                )));
            }
            expected_next_id += 1;
        }

        let computed_digest = seal_digest(previous_digest.as_deref(), &segment.events)
            .map_err(|e| CliError::Validation(e.to_string()))?;
        if computed_digest != segment.digest {
            return Err(CliError::Validation(format!(
                "digest mismatch for segment at line {}: computed {}, found {}",
                line_idx + 1,
                computed_digest,
                segment.digest
            )));
        }
        previous_digest = Some(segment.digest);
        segment_count += 1;
    }

    if let Some(snapshot_path) = snapshot_path {
        let snapshot_text = read_bounded(snapshot_path)?;
        let save: serde_json::Value = serde_json::from_str(&snapshot_text)
            .map_err(|e| CliError::Validation(e.to_string()))?;
        let canonical = &save["canonical"];
        let sealed_val = &canonical["sealed"];

        if sealed_val.is_null() || !sealed_val.is_object() {
            if expected_next_id != 0 || previous_digest.is_some() {
                return Err(CliError::Validation(
                    "archive contains sealed events but snapshot has no sealed history".into(),
                ));
            }
        } else {
            let snap_events = sealed_val["events"].as_u64().ok_or_else(|| {
                CliError::Validation("invalid snapshot canonical.sealed.events".into())
            })?;
            let snap_digest = sealed_val["digest"].as_str().ok_or_else(|| {
                CliError::Validation("invalid snapshot canonical.sealed.digest".into())
            })?;
            if expected_next_id != snap_events {
                return Err(CliError::Validation(format!(
                    "archive event count {expected_next_id} does not match snapshot sealed events {snap_events}"
                )));
            }
            if previous_digest.as_deref() != Some(snap_digest) {
                return Err(CliError::Validation(format!(
                    "archive final digest {:?} does not match snapshot sealed digest {snap_digest}",
                    previous_digest
                )));
            }
        }
    }

    Ok(serde_json::json!({
        "schema_version": 1,
        "verified": true,
        "segments": segment_count,
        "first_event": first_event,
        "anchor": anchor,
        "events": expected_next_id,
        "digest": previous_digest,
    }))
}

fn execute(options: Options) -> Result<(), CliError> {
    if let Source::VerifyArchive {
        archive,
        world_archive,
        snapshot,
    } = options.source
    {
        let mut answer = match &archive {
            Some(archive) => verify_archive(archive, snapshot.as_deref())?,
            None => serde_json::json!({"schema_version": 1, "verified": true}),
        };
        if let Some(world_archive) = &world_archive {
            answer["world"] = verify_world_archive(world_archive, snapshot.as_deref())?;
        }
        let output = serde_json::to_vec(&answer).map_err(|e| CliError::Output(e.to_string()))?;
        let mut stdout = std::io::stdout().lock();
        return stdout
            .write_all(&output)
            .and_then(|()| stdout.write_all(b"\n"))
            .and_then(|()| stdout.flush())
            .map_err(|e| CliError::Output(e.to_string()));
    }
    let resume = matches!(&options.source, Source::Resume(_));
    let replay = matches!(&options.source, Source::Replay(_));
    let mut runtime = match options.source {
        Source::Run(seed) => {
            let laboratory = LaboratoryOptions {
                population: options.population,
                household_size: 0,
            };
            let seed = u64::from(seed);
            let mut scenario = if options.kind != LaboratoryKind::Standard {
                let daily_life = matches!(
                    options.kind,
                    LaboratoryKind::DailyLife | LaboratoryKind::DailyLifePlanner
                ) || options.kind.is_regional();
                if options.spatial || daily_life {
                    Scenario::laboratory_of_kind(
                        options.kind,
                        seed,
                        laboratory,
                        Some(spatial_space(options.kind, options.population)?),
                    )
                } else {
                    match options.kind {
                        LaboratoryKind::FuelShortage => {
                            Scenario::fuel_shortage_laboratory(seed, laboratory)
                        }
                        _ => Scenario::fde15_laboratory(seed, laboratory),
                    }
                }
            } else if options.spatial {
                Scenario::laboratory_of_kind(
                    LaboratoryKind::Standard,
                    seed,
                    laboratory,
                    Some(spatial_space(LaboratoryKind::Standard, options.population)?),
                )
            } else {
                Scenario::laboratory_with_options(seed, laboratory)
            }
            .map_err(|e| CliError::Runtime(e.to_string()))?;
            scenario.config.retention = options.retention;
            Runtime::new_with_limits(scenario, options.limits)
                .map_err(|e| CliError::Runtime(e.to_string()))?
        }
        Source::Resume(path) => Runtime::load_json(&read_bounded(&path)?)
            .map_err(|e| CliError::Validation(e.to_string()))?,
        Source::Replay(path) => {
            let log: ReplayLog = serde_json::from_str(&read_bounded(&path)?)
                .map_err(|e| CliError::Validation(e.to_string()))?;
            if log.schema_version != 1
                || log.state_hash.len() != 64
                || !log
                    .state_hash
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            {
                return Err(CliError::Validation(
                    "unsupported replay version, target tick or SHA256".into(),
                ));
            }
            let runtime =
                Runtime::replay(log.scenario, log.epoch, &log.inputs, Tick::new(log.tick))
                    .map_err(|e| CliError::Validation(e.to_string()))?;
            if runtime.input_log() != log.inputs
                || runtime
                    .state_hash()
                    .map_err(|e| CliError::Validation(e.to_string()))?
                    != log.state_hash
            {
                return Err(CliError::Validation(
                    "replayed input records or final SHA256 differ".into(),
                ));
            }
            runtime
        }
        Source::VerifyArchive { .. } => unreachable!(),
    };
    runtime
        .configure_execution_limits(options.limits)
        .map_err(|e| CliError::Runtime(e.to_string()))?;
    runtime
        .configure_profiler(ProfilerConfig {
            enabled: options.profile,
            process_metrics: options.process_metrics,
            ..ProfilerConfig::default()
        })
        .map_err(|e| CliError::Runtime(e.to_string()))?;
    // A resume has no archive to continue, and folded rows exist nowhere else.
    if resume
        && options.ticks > 0
        && runtime
            .scenario()
            .config
            .retention
            .is_some_and(|retention| retention.fold_world)
    {
        return Err(CliError::Validation(
            "this snapshot folds its World and a resume cannot archive the folded rows".into(),
        ));
    }
    let mut sealed_segments = Vec::new();
    let mut folded_segments = Vec::new();
    if !replay && options.ticks > 0 {
        // Only the archives are kept: each tick's events and changes are
        // dropped inside the batch, which still commits or rolls back whole.
        let (archives, _) = runtime
            .step_n_atomic_archived(options.ticks, |_| ())
            .map_err(|e| CliError::Runtime(e.to_string()))?;
        for tick in archives.ticks {
            sealed_segments.extend(tick.sealed);
            folded_segments.extend(tick.folded);
        }
    }
    let state_hash = runtime
        .state_hash()
        .map_err(|e| CliError::Runtime(e.to_string()))?;
    let save = options
        .save
        .as_ref()
        .map(|_| runtime.save_json())
        .transpose()
        .map_err(|e| CliError::Runtime(e.to_string()))?;
    let log = options
        .export
        .as_ref()
        .map(|_| {
            serde_json::to_vec(&ReplayLog {
                schema_version: 1,
                scenario: runtime.scenario().clone(),
                epoch: runtime.epoch(),
                inputs: runtime.input_log().to_vec(),
                tick: runtime.world().tick().get(),
                state_hash: state_hash.clone(),
            })
        })
        .transpose()
        .map_err(|e| CliError::Output(e.to_string()))?;
    let output = run_output(&runtime, &state_hash, options.profile)
        .map_err(|e| CliError::Output(e.to_string()))?;
    if let (Some(path), Some(save)) = (options.save, save) {
        create_output(&path, save.as_bytes())?;
    }
    if let (Some(path), Some(log)) = (options.export, log) {
        create_output(&path, &log)?;
    }
    if let Some(archive_path) = options.archive {
        // One JSON line per sealed segment. A chain starts at event 0, so
        // an existing file is never appended to.
        let mut lines = Vec::new();
        for segment in sealed_segments {
            serde_json::to_writer(&mut lines, &segment)
                .map_err(|e| CliError::Output(e.to_string()))?;
            lines.push(b'\n');
        }
        create_output(&archive_path, &lines)?;
    }
    if let Some(path) = options.world_archive {
        // One JSON line per folded segment, a fresh chain from segment 1.
        let mut lines = Vec::new();
        for folded in folded_segments {
            serde_json::to_writer(&mut lines, &folded)
                .map_err(|e| CliError::Output(e.to_string()))?;
            lines.push(b'\n');
        }
        create_output(&path, &lines)?;
    }
    let mut stdout = std::io::stdout().lock();
    stdout
        .write_all(&output)
        .and_then(|()| stdout.write_all(b"\n"))
        .and_then(|()| stdout.flush())
        .map_err(|e| CliError::Output(e.to_string()))
}
/// The run document written to stdout: byte for byte what `serde_json::to_vec`
/// gives for a `json!` object of these fields (keys in the object's order,
/// every value in its `Value` form), but the events are written one at a time
/// from the retained history. Neither a contiguous copy of the history nor a
/// JSON tree of all its events is built; only one event's tree at a time.
fn run_output(runtime: &Runtime, state_hash: &str, profile: bool) -> serde_json::Result<Vec<u8>> {
    // The events are a placeholder here, so the object orders the keys
    // exactly as the whole document would.
    let fields = serde_json::json!({
        "schema_version": 1, "tick": runtime.world().tick(), "state_version": runtime.state_version(),
        "state_hash": state_hash, "events": serde_json::Value::Null, "input_log": runtime.input_log(),
        "profiler": profile.then(|| runtime.profile_snapshot()),
    });
    let serde_json::Value::Object(fields) = fields else {
        unreachable!("a json! object")
    };
    let mut out = vec![b'{'];
    for (index, (key, value)) in fields.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        serde_json::to_writer(&mut out, key)?;
        out.push(b':');
        if key == "events" {
            out.push(b'[');
            for (index, event) in runtime.events_iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                serde_json::to_writer(&mut out, &serde_json::to_value(event)?)?;
            }
            out.push(b']');
        } else {
            serde_json::to_writer(&mut out, value)?;
        }
    }
    out.push(b'}');
    Ok(out)
}
fn main() -> ExitCode {
    let result = parse(std::env::args_os().skip(1).collect()).and_then(|options| match options {
        Some(options) => execute(options),
        None => std::io::stdout()
            .lock()
            .write_all(HELP.as_bytes())
            .map_err(|e| CliError::Output(e.to_string())),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let code = if matches!(error, CliError::Usage(_)) {
                2
            } else {
                1
            };
            let _ = writeln!(std::io::stderr().lock(), "{error}");
            ExitCode::from(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::run_output;
    use fde_runtime::{LaboratoryKind, LaboratoryOptions, Retention, Runtime, Scenario, cost};

    fn stepped(kind: LaboratoryKind, retention: Option<Retention>, profile: bool) -> Runtime {
        let mut scenario = Scenario::laboratory_of_kind(
            kind,
            7,
            LaboratoryOptions {
                population: 12,
                household_size: 0,
            },
            None,
        )
        .unwrap();
        scenario.config.retention = retention;
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime
            .configure_profiler(fde_profiler::ProfilerConfig {
                enabled: profile,
                ..fde_profiler::ProfilerConfig::default()
            })
            .unwrap();
        runtime.step_n_atomic_archived(10, |_| ()).unwrap();
        runtime
    }

    /// The document as the CLI wrote it before: a `json!` tree of the whole
    /// run, events read through the contiguous history view.
    fn whole_tree(runtime: &Runtime, state_hash: &str, profile: bool) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "schema_version": 1, "tick": runtime.world().tick(), "state_version": runtime.state_version(),
            "state_hash": state_hash, "events": runtime.events(), "input_log": runtime.input_log(),
            "profiler": profile.then(|| runtime.profile_snapshot()),
        }))
        .unwrap()
    }

    #[test]
    fn the_run_document_copies_no_history() {
        let runtime = stepped(LaboratoryKind::Standard, None, false);
        let hash = runtime.state_hash().unwrap();
        assert!(runtime.state_version() > 0);
        cost::reset();
        run_output(&runtime, &hash, false).unwrap();
        assert_eq!(
            cost::snapshot().history_events_copied,
            0,
            "the events are written from the retained chunks in place"
        );
    }

    #[test]
    fn the_run_document_is_byte_for_byte_the_whole_tree() {
        let window = Retention {
            seal_every_ticks: 4,
            keep_ticks: 2,
            fold_world: false,
        };
        for (kind, retention, profile) in [
            (LaboratoryKind::Standard, None, false),
            (LaboratoryKind::Standard, None, true),
            (LaboratoryKind::DailyLife, None, false),
            (LaboratoryKind::DailyLifeRegional, Some(window), true),
        ] {
            let runtime = stepped(kind, retention, profile);
            let hash = runtime.state_hash().unwrap();
            let streamed = run_output(&runtime, &hash, profile).unwrap();
            assert_eq!(streamed, whole_tree(&runtime, &hash, profile), "{kind:?}");
        }
    }
}
