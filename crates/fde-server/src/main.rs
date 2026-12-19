//! Opt-in local server executable. Nothing here is run by library construction.

use fde_environment::laboratory::LabWorld;
use fde_runtime::{ExecutionLimits, LaboratoryKind, LaboratoryOptions, Retention};
use fde_server::{
    ArchiveConfig, BackendError, DEFAULT_ARCHIVE_BYTES, DEFAULT_WORLD_ARCHIVE_BYTES,
    RuntimeBackend, ServerConfig, WorldArchiveConfig, build_app,
};
use std::{
    collections::BTreeSet,
    net::{Ipv4Addr, SocketAddrV4},
    path::PathBuf,
    process::ExitCode,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{net::TcpListener, sync::watch, task::JoinSet};

const HELP: &str = "FDE local simulation laboratory (real synchronous runtime)

Usage: fde-server [--port PORT] [--seed SEED] [--population N] [--max-people N]
                  [--max-snapshot-bytes N] [--max-history-bytes N] [--tailnet IPV4]
                  [--static-root DIRECTORY] [--tiled-map FILE]
                  [--seal-every N] [--keep-ticks N]
                  [--archive-dir DIRECTORY] [--max-archive-bytes N]
                  [--laboratory-kind standard|fuel_shortage|fde15|daily_life|daily_life_planner|
                                     daily_life_regional|daily_life_regional_flexible|
                                     daily_life_regional_resolute|
                                     daily_life_circulation_flexible|
                                     daily_life_circulation_resolute]
  --port                  Unprivileged port 1024..65535 (default 4173)
  --seed                  Integer 0..4294967295 (default 42011)
  --population            Positive laboratory population (default 30)
  --max-people            Optional host population ceiling (none by default)
  --max-snapshot-bytes    Snapshot export budget (default 4194304)
  --max-history-bytes     Retry export retention budget (default 67108864)
  --tailnet               Optional exact 100.64.0.0/10 IPv4 listener; never a wildcard
  --static-root           Explicit built UI/replay asset directory (Linux only)
  --tiled-map             Optional authored map geometry (16 MiB input budget)
  --seal-every            Retention sealing interval in ticks (1..=10000; requires --keep-ticks)
  --keep-ticks            Retention window in ticks (1..=10000; requires --seal-every)
  --archive-dir           Keep sealed events in part files in this directory instead of
                          memory (requires retention). Existing files are never written;
                          a reset starts a new epoch in new files
  --max-archive-bytes     Byte budget of the sealed-event archive, 1048576 or more
                          (default 1073741824; requires retention). Over it the oldest
                          are dropped first: earlier epochs, then the oldest parts
  --world-archive-dir     Fold the World behind the retention window and keep the
                          folded rows in this directory, one file per segment
                          (requires retention). An input older than the window can
                          then no longer be resent. Existing files are never written;
                          a reset starts a new epoch in new files
  --max-world-archive-bytes
                          Byte budget of the folded rows of one epoch, 1048576 or more
                          (default 1073741824; requires --world-archive-dir). Over it
                          the oldest segments are dropped first
  --laboratory-kind       standard|fuel_shortage|fde15|daily_life|daily_life_planner|
                          daily_life_regional|daily_life_regional_flexible|
                          daily_life_regional_resolute|daily_life_circulation_flexible|
                          daily_life_circulation_resolute
                          (default standard).
                          fde15 and both daily-life kinds need population >= 5 and use three
                          connected faction sites; authored maps must match them
  --help                  Show this help without creating a runtime or opening a socket

Default: API-only, bound ONLY to 127.0.0.1, initially paused.
An optional Tailnet listener shares the same owner and cadence. No authentication
is provided; enable it only on a trusted Tailnet. No CORS wildcard or repo-root
static exposure. The runtime schedules needs, actions, maintenance/production,
local contract periods, shipment arrivals, travel, operations and institutions.
Remote dispatch stays a host input. POST /api/v1/simulation/command accepts
inject, status, justice, route, observe_lane, set_travel_policy, set_planner,
set_prices, set_regime, start_travel, rob, collector_stance, lose_records, lose_court_records, plant_agent, destroy_location, leave_servitude, flee_servitude and contract
create_remote or dispatch_period: accepted inputs are applied or rejected with runtime audit at
the next step. Revisioned needs tuning uses /api/v1/simulation/tuning; travel
policy, planner, price and regime revisions are commands built from the snapshot's
scenario.configuration (current settings and revision counters).
Daily life offers local needs services; fde15 keeps deliberate finite fuel/parts
shortages. Neither kind autonomously dispatches or constructs buildings yet;
daily_life_planner adds the organization planner, which orders and dispatches
its one declared supply lane from host-observed lane evidence;
daily_life_regional adds per-site food prices and wages that step between
declared scarcity bands computed from each site's shelf stock;
daily_life_regional_flexible and daily_life_regional_resolute add a regime table
for an employer that cannot meet its payroll: the first defers unpaid wages as
debts with interest, the second first rescues the market through a court issuer;
daily_life_circulation_flexible and daily_life_circulation_resolute add
wealth-sensitive decisions to those two: paid work pulls less as a wallet fills.
Events in live snapshots are a recent window. With retention, GET /api/v1/events
also reads the sealed events the archive still holds; one it has dropped under
its budget answers 410 EVENT_NO_LONGER_HELD (never 404), and each answer's
`archive` member states what is held and what was dropped. Part files verify
with `fde-cli verify-archive`.
Ctrl-C / SIGTERM: graceful shutdown, then force-close after 5 seconds if SSE
clients remain. Runtime cadence errors stop the server and exit unsuccessfully.
";

struct Args {
    port: u16,
    seed: u32,
    population: usize,
    max_people: Option<usize>,
    max_snapshot_bytes: usize,
    max_history_bytes: usize,
    tailnet: Option<Ipv4Addr>,
    static_root: Option<PathBuf>,
    tiled_map: Option<PathBuf>,
    laboratory_kind: LaboratoryKind,
    retention: Option<Retention>,
    archive_dir: Option<PathBuf>,
    max_archive_bytes: Option<u64>,
    world_archive_dir: Option<PathBuf>,
    max_world_archive_bytes: Option<u64>,
}
/// The smallest archive budget the flag accepts.
const MIN_ARCHIVE_BYTES: u64 = 1024 * 1024;
fn failure(code: &str, message: &str) -> BackendError {
    BackendError::new(code, message)
}
fn parse_args() -> Result<Option<Args>, BackendError> {
    let mut args = std::env::args_os().skip(1);
    let mut parsed = Args {
        port: 4173,
        seed: 42011,
        population: 30,
        max_people: None,
        max_snapshot_bytes: 4 * 1024 * 1024,
        max_history_bytes: 64 * 1024 * 1024,
        tailnet: None,
        static_root: None,
        tiled_map: None,
        laboratory_kind: LaboratoryKind::Standard,
        retention: None,
        archive_dir: None,
        max_archive_bytes: None,
        world_archive_dir: None,
        max_world_archive_bytes: None,
    };
    let mut seen = BTreeSet::new();
    let mut seal_every = None;
    let mut keep_ticks = None;
    while let Some(name) = args.next() {
        let name = name
            .to_str()
            .ok_or_else(|| failure("INVALID_ARGUMENT", "Option names must be UTF-8"))?;
        if name == "--help" {
            if !seen.is_empty() || args.next().is_some() {
                return Err(failure("INVALID_ARGUMENT", "Use --help by itself"));
            }
            return Ok(None);
        }
        if ![
            "--port",
            "--seed",
            "--population",
            "--max-people",
            "--max-snapshot-bytes",
            "--max-history-bytes",
            "--tailnet",
            "--static-root",
            "--tiled-map",
            "--laboratory-kind",
            "--seal-every",
            "--keep-ticks",
            "--archive-dir",
            "--world-archive-dir",
            "--max-world-archive-bytes",
            "--max-archive-bytes",
        ]
        .contains(&name)
            || !seen.insert(name.to_owned())
        {
            return Err(failure(
                "INVALID_ARGUMENT",
                "Unknown or duplicate option; see --help",
            ));
        }
        let value = args
            .next()
            .ok_or_else(|| failure("INVALID_ARGUMENT", "Option requires a value; see --help"))?;
        if name == "--archive-dir" || name == "--world-archive-dir" {
            if value.is_empty() {
                return Err(failure(
                    "INVALID_ARGUMENT",
                    "--archive-dir and --world-archive-dir must name a directory",
                ));
            }
            if name == "--archive-dir" {
                parsed.archive_dir = Some(PathBuf::from(value));
            } else {
                parsed.world_archive_dir = Some(PathBuf::from(value));
            }
            continue;
        }
        if name == "--static-root" || name == "--tiled-map" {
            if name == "--static-root" {
                parsed.static_root = Some(PathBuf::from(value));
            } else {
                parsed.tiled_map = Some(PathBuf::from(value));
            }
            continue;
        }
        let value = value
            .to_str()
            .ok_or_else(|| failure("INVALID_ARGUMENT", "Numeric/address option must be UTF-8"))?;
        match name {
            "--max-people" | "--max-snapshot-bytes" | "--max-history-bytes" => {
                let limit = value
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| {
                        failure(
                            "INVALID_ARGUMENT",
                            "Resource limits must be positive integers fitting usize",
                        )
                    })?;
                match name {
                    "--max-people" => parsed.max_people = Some(limit),
                    "--max-snapshot-bytes" => parsed.max_snapshot_bytes = limit,
                    _ => parsed.max_history_bytes = limit,
                }
            }
            "--population" => {
                parsed.population =
                    value
                        .parse::<usize>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or_else(|| {
                            failure(
                                "INVALID_ARGUMENT",
                                "Population must be a positive integer fitting usize",
                            )
                        })?;
            }
            "--max-world-archive-bytes" => {
                parsed.max_world_archive_bytes = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|bytes| *bytes >= MIN_ARCHIVE_BYTES)
                        .ok_or_else(|| {
                            failure(
                                "INVALID_ARGUMENT",
                                "--max-world-archive-bytes must be an integer of 1048576 or more",
                            )
                        })?,
                );
            }
            "--max-archive-bytes" => {
                parsed.max_archive_bytes = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|bytes| *bytes >= MIN_ARCHIVE_BYTES)
                        .ok_or_else(|| {
                            failure(
                                "INVALID_ARGUMENT",
                                "--max-archive-bytes must be an integer of 1048576 or more",
                            )
                        })?,
                );
            }
            "--seal-every" => {
                let ticks = value
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (1..=fde_runtime::MAX_RETENTION_TICKS).contains(n))
                    .ok_or_else(|| {
                        failure(
                            "INVALID_ARGUMENT",
                            "--seal-every must be an integer in 1..=10000",
                        )
                    })?;
                seal_every = Some(ticks);
            }
            "--keep-ticks" => {
                let ticks = value
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (1..=fde_runtime::MAX_RETENTION_TICKS).contains(n))
                    .ok_or_else(|| {
                        failure(
                            "INVALID_ARGUMENT",
                            "--keep-ticks must be an integer in 1..=10000",
                        )
                    })?;
                keep_ticks = Some(ticks);
            }
            "--port" => {
                parsed.port = value.parse().map_err(|_| {
                    failure("INVALID_ARGUMENT", "Port must be an integer in 1024..65535")
                })?;
                if parsed.port < 1024 {
                    return Err(failure("INVALID_ARGUMENT", "Port must be in 1024..65535"));
                }
            }
            "--seed" => {
                parsed.seed = value.parse().map_err(|_| {
                    failure(
                        "INVALID_ARGUMENT",
                        "Seed must be an integer in 0..4294967295",
                    )
                })?
            }
            "--laboratory-kind" => {
                parsed.laboratory_kind = match value {
                    "standard" => LaboratoryKind::Standard,
                    "fuel_shortage" => LaboratoryKind::FuelShortage,
                    "fde15" => LaboratoryKind::Fde15,
                    "daily_life" => LaboratoryKind::DailyLife,
                    "daily_life_planner" => LaboratoryKind::DailyLifePlanner,
                    "daily_life_regional" => LaboratoryKind::DailyLifeRegional,
                    "daily_life_regional_flexible" => LaboratoryKind::DailyLifeRegionalFlexible,
                    "daily_life_regional_resolute" => LaboratoryKind::DailyLifeRegionalResolute,
                    "daily_life_circulation_flexible" => {
                        LaboratoryKind::DailyLifeCirculationFlexible
                    }
                    "daily_life_circulation_resolute" => {
                        LaboratoryKind::DailyLifeCirculationResolute
                    }
                    "daily_life_lending_bank" => LaboratoryKind::DailyLifeLendingBank,
                    "daily_life_lending_shark" => LaboratoryKind::DailyLifeLendingShark,
                    "daily_life_lending_servitude" => LaboratoryKind::DailyLifeLendingServitude,
                    "daily_life_two_voices" => LaboratoryKind::DailyLifeTwoVoices,
                    "daily_life_one_at_the_table" => LaboratoryKind::DailyLifeOneAtTheTable,
                    "daily_life_for_gain" => LaboratoryKind::DailyLifeForGain,
                    "daily_life_factions" => LaboratoryKind::DailyLifeFactions,
                    _ => {
                        return Err(failure(
                            "INVALID_ARGUMENT",
                            "Laboratory kind must be standard, fuel_shortage, fde15, daily_life, \
                             daily_life_planner, daily_life_regional, \
                             daily_life_regional_flexible, daily_life_regional_resolute, \
                             daily_life_circulation_flexible, daily_life_circulation_resolute, \
                             daily_life_lending_bank, daily_life_lending_shark, \
                             daily_life_lending_servitude, daily_life_two_voices, \
                             daily_life_one_at_the_table, daily_life_for_gain or \
                             daily_life_factions",
                        ));
                    }
                }
            }
            "--tailnet" => {
                parsed.tailnet = Some(value.parse().map_err(|_| {
                    failure(
                        "INVALID_ARGUMENT",
                        "Tailnet address must be an explicit IPv4 address",
                    )
                })?)
            }
            _ => return Err(failure("INVALID_ARGUMENT", "Unsupported option")),
        }
    }
    parsed.retention = match (seal_every, keep_ticks) {
        (Some(seal_every), Some(keep_ticks)) => Some(Retention {
            seal_every_ticks: seal_every,
            keep_ticks,
            // Folding is declared by naming where the folded rows go.
            fold_world: parsed.world_archive_dir.is_some(),
        }),
        (None, None) => None,
        (Some(_), None) | (None, Some(_)) => {
            return Err(failure(
                "INVALID_ARGUMENT",
                "--seal-every and --keep-ticks must be provided together",
            ));
        }
    };
    if parsed.retention.is_none()
        && (parsed.archive_dir.is_some() || parsed.max_archive_bytes.is_some())
    {
        return Err(failure(
            "INVALID_ARGUMENT",
            "--archive-dir and --max-archive-bytes require retention (--seal-every and --keep-ticks)",
        ));
    }
    if parsed.world_archive_dir.is_some() && parsed.retention.is_none() {
        return Err(failure(
            "INVALID_ARGUMENT",
            "--world-archive-dir requires retention (--seal-every and --keep-ticks)",
        ));
    }
    if parsed.max_world_archive_bytes.is_some() && parsed.world_archive_dir.is_none() {
        return Err(failure(
            "INVALID_ARGUMENT",
            "--max-world-archive-bytes requires --world-archive-dir",
        ));
    }
    // Validate the exact address policy before runtime construction or binding.
    ServerConfig::new(parsed.port, "argument-validation", parsed.tailnet)?
        .with_export_limits(parsed.max_snapshot_bytes, parsed.max_history_bytes)?;
    if parsed
        .max_people
        .is_some_and(|limit| parsed.population > limit)
    {
        return Err(failure(
            "INVALID_ARGUMENT",
            "Population exceeds the explicit host ceiling",
        ));
    }
    Ok(Some(parsed))
}

#[cfg(unix)]
async fn shutdown_signal() -> Result<(), BackendError> {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|_| failure("SIGNAL_ERROR", "Cannot register SIGTERM handling"))?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => result.map_err(|_|failure("SIGNAL_ERROR","Cannot receive Ctrl-C")),
        signal = term.recv() => if signal.is_some() {Ok(())} else {Err(failure("SIGNAL_ERROR","SIGTERM stream closed"))},
    }
}
#[cfg(not(unix))]
async fn shutdown_signal() -> Result<(), BackendError> {
    tokio::signal::ctrl_c()
        .await
        .map_err(|_| failure("SIGNAL_ERROR", "Cannot receive Ctrl-C"))
}

async fn run(args: Args) -> Result<(), BackendError> {
    // Startup identity is diagnostic host data, never a seed, runtime input or
    // canonical hash component. Reset epochs derive from this startup identity.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| failure("CLOCK_ERROR", "Cannot create startup identity"))?
        .as_nanos();
    let instance_id = format!("lab-{}-{nanos}", std::process::id());
    let mut config = ServerConfig::new(args.port, instance_id, args.tailnet)?
        .with_export_limits(args.max_snapshot_bytes, args.max_history_bytes)?;
    if let Some(root) = args.static_root {
        config = config.with_static_root(root)?;
    }
    let (router, handle) = tokio::task::spawn_blocking(move || {
        let tiled_map = args
            .tiled_map
            .map(|path| {
                use std::io::Read;
                let mut bytes = Vec::new();
                std::fs::File::open(path)
                    .and_then(|file| file.take(16 * 1024 * 1024 + 1).read_to_end(&mut bytes))
                    .map_err(|_| failure("LAB_MAP_ERROR", "Cannot read the declared Tiled map"))?;
                if bytes.len() > 16 * 1024 * 1024 {
                    return Err(failure(
                        "LAB_MAP_ERROR",
                        "Tiled map exceeds the 16 MiB host input budget",
                    ));
                }
                let text = std::str::from_utf8(&bytes)
                    .map_err(|_| failure("LAB_MAP_ERROR", "Tiled map must be UTF-8"))?;
                LabWorld::from_tiled_json(text).map_err(|_| {
                    failure(
                        "LAB_MAP_ERROR",
                        "Tiled geometry or semantic properties are unsupported or invalid",
                    )
                })
            })
            .transpose()?;
        let map = match tiled_map {
            Some(map) => map,
            None if args.laboratory_kind.is_fde15_family() => RuntimeBackend::map_for_kind(
                args.laboratory_kind,
                u64::from(args.seed),
                args.population,
            )
            .map_err(|_| failure("LAB_MAP_ERROR", "Cannot generate connected FDE-15 geometry"))?,
            None => LabWorld::generate(u64::from(args.seed), args.population)
                .map_err(|_| failure("LAB_MAP_ERROR", "Cannot generate laboratory geometry"))?,
        };
        let mut scenario = RuntimeBackend::scenario_for_kind(
            u64::from(args.seed),
            LaboratoryOptions {
                population: args.population,
                household_size: 0,
            },
            args.laboratory_kind,
            &map,
        )?;
        scenario.config.retention = args.retention;
        let mut backend = RuntimeBackend::new_with_limits(
            scenario,
            ExecutionLimits {
                max_people: args.max_people,
                max_automated_actors: None,
            },
        )?;
        backend = backend.with_lab_world(map)?;
        if args.retention.is_some() {
            backend = backend.with_event_archive(ArchiveConfig {
                directory: args.archive_dir,
                max_bytes: args.max_archive_bytes.unwrap_or(DEFAULT_ARCHIVE_BYTES),
            })?;
        }
        if args.world_archive_dir.is_some() {
            backend = backend.with_world_archive(WorldArchiveConfig {
                directory: args.world_archive_dir,
                max_bytes: args
                    .max_world_archive_bytes
                    .unwrap_or(DEFAULT_WORLD_ARCHIVE_BYTES),
            })?;
        }
        build_app(backend, config)
    })
    .await
    .map_err(|_| failure("INITIALIZATION_ERROR", "Runtime initialization task failed"))??;

    let mut addresses = vec![SocketAddrV4::new(Ipv4Addr::LOCALHOST, args.port)];
    if let Some(ip) = args.tailnet {
        addresses.push(SocketAddrV4::new(ip, args.port));
    }
    // All-or-nothing acquisition: no serving/cadence task exists until every
    // explicitly selected address has been bound successfully.
    let mut listeners = Vec::new();
    for address in &addresses {
        listeners.push(TcpListener::bind(address).await.map_err(|_| {
            failure(
                "BIND_ERROR",
                "Cannot bind every requested local/Tailnet address; no server started",
            )
        })?);
    }
    let (shutdown, _) = watch::channel(false);
    let mut servers = JoinSet::new();
    for listener in listeners {
        let router = router.clone();
        let mut shutdown = shutdown.subscribe();
        servers.spawn(async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    // Sender drop also means shutdown; this is not a backend error.
                    let _ = shutdown.changed().await;
                })
                .await
        });
    }
    let mut cadence = tokio::spawn(async move { handle.run_cadence().await });
    for address in addresses {
        eprintln!("fde-server: listening on http://{address} (initially paused)");
    }
    let mut cadence_completed = false;
    let mut outcome = tokio::select! {
        signal = shutdown_signal() => signal,
        result = &mut cadence => {
            cadence_completed = true;
            match result {
                Ok(Err(error)) => Err(error),
                Ok(Ok(())) => Err(failure("CADENCE_STOPPED","Runtime cadence stopped unexpectedly")),
                Err(_) => Err(failure("CADENCE_FAILED","Runtime cadence task failed")),
            }
        }
        result = servers.join_next() => {
            match result {
                Some(Ok(Err(_))) => Err(failure("SERVER_ERROR","HTTP listener failed")),
                _ => Err(failure("SERVER_STOPPED","HTTP listener task stopped unexpectedly")),
            }
        }
    };
    eprintln!("fde-server: stopping listeners and cadence; graceful deadline 5 seconds");
    if !cadence_completed {
        cadence.abort();
        match cadence.await {
            Err(error) if error.is_cancelled() => {}
            Ok(Err(error)) => {
                eprintln!("fde-server: cadence shutdown error: {error}");
                outcome = Err(error);
            }
            Err(_) => {
                eprintln!("fde-server: cadence failed during shutdown");
                outcome = Err(failure(
                    "CADENCE_FAILED",
                    "Runtime cadence task failed during shutdown",
                ));
            }
            Ok(Ok(())) => {}
        }
    }
    // A blocking tick already in flight cannot be forcibly interrupted. It is
    // atomic and finite; cancellation never pretends that its inputs vanished.
    let _ = shutdown.send(true);
    let drain = async {
        while let Some(result) = servers.join_next().await {
            match result {
                Ok(Ok(())) => {}
                _ => eprintln!("fde-server: HTTP task failed while draining"),
            }
        }
    };
    if tokio::time::timeout(Duration::from_secs(5), drain)
        .await
        .is_err()
    {
        eprintln!(
            "fde-server: graceful deadline exceeded (possibly open SSE); force-closing remaining HTTP tasks at process shutdown"
        );
        servers.abort_all();
        while let Some(result) = servers.join_next().await {
            match result {
                Err(error) if error.is_cancelled() => {}
                Ok(Ok(())) => {}
                _ => eprintln!("fde-server: HTTP task failed during force-close"),
            }
        }
    }
    outcome
}

fn main() -> ExitCode {
    let result = match parse_args() {
        Ok(None) => {
            print!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Ok(Some(args)) => match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => {
                let result = runtime.block_on(run(args));
                // Do not let abandoned HTTP blocking work or an in-flight tick
                // extend process shutdown forever. Such work cannot be safely
                // interrupted in place; no persistent save is claimed here.
                eprintln!(
                    "fde-server: runtime shutdown deadline 1 second; any unfinished work is discarded at process exit"
                );
                runtime.shutdown_timeout(Duration::from_secs(1));
                result
            }
            Err(_) => Err(failure(
                "RUNTIME_START_ERROR",
                "Cannot initialize async transport runtime",
            )),
        },
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fde-server: {error}");
            ExitCode::FAILURE
        }
    }
}
