//! Thin, local-only HTTP transport. No listener or task is started by this crate.
//!
//! Integration: implement [`LabBackend`], construct [`ServerConfig`], call
//! [`build_app`], and explicitly wire the returned router and [`LabHandle`].
//! Bind only loopback and, if configured, the exact Tailnet address. Host checks
//! are not a substitute for a safe listener binding. Backend errors must contain
//! public-safe diagnostics, not filesystem paths, credentials or raw internals.
//!
//! Retry history retains exact successful responses across resets; exhaustion
//! rejects new IDs, never evicts old ones. Limits: 64 KiB request, 4 MiB snapshot,
//! 4,096 successful controls / 64 MiB history, 32 queued SSE invalidations.
//! Restart requires a NEW instance ID. GET/SSE never submit domain inputs.
//! `transport_profiler` is a separate bounded transport diagnostic: disabled by
//! default, no process sampling, and it attributes only its own snapshot
//! creation/encoding (serialized bytes), never engine phases or canonical state.
//! A successful reset changes the live instance ID (including in GET/SSE) so
//! clients may accept a backwards tick. Revision and retry history persist:
//! new controls must use the reset response identity, but exact old retries
//! still return their original snapshots before any instance/version checks.
//! Static assets are opt-in, read-only, at most 8 MiB/file; current descriptor
//! confinement requires Linux `/proc/self/fd`. API-only mode is portable.

mod calendar;
mod events_api;
mod local_api;
mod local_map_cache;
mod metrics;
mod runtime_backend;
mod security;
mod static_files;
pub use fde_runtime::{CommandPayload, LaboratoryKind};
pub use local_api::{
    LocalPositionsExport, MAX_LOCAL_POSITION_TICKS, RegionPersonPosition, RegionPositions,
    TileOccupancy,
};
pub use metrics::{MAX_METRIC_SAMPLES, MetricRing, MetricSample};
pub use runtime_backend::{MAX_RECENT_EVENTS, RuntimeBackend};

use axum::{
    Json, Router,
    body::to_bytes,
    extract::{Request, State},
    http::{StatusCode, header},
    response::{
        IntoResponse, Response, Sse,
        sse::{Event, KeepAlive},
    },
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    convert::Infallible,
    net::Ipv4Addr,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::broadcast;

pub const MAX_BODY_BYTES: usize = 64 * 1024;
pub const MAX_CONTROL_HISTORY: usize = 4096;
const MAX_SNAPSHOT_BYTES: usize = 4 * 1024 * 1024;
const MAX_HISTORY_BYTES: usize = 64 * 1024 * 1024;
const BROADCAST_CAPACITY: usize = 32;
/// Transport-side diagnostic phase. Deliberately outside engine phase names and
/// outside canonical state/hash/events: it times snapshot creation plus JSON
/// encoding, with serialized bytes as the work count.
const TRANSPORT_PHASE: &str = "transport.snapshot_encode";

#[derive(Clone, Debug)]
pub struct BackendError {
    pub code: String,
    pub message: String,
}
impl BackendError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}
impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for BackendError {}

#[derive(Clone, Debug, Serialize)]
pub struct BackendSnapshot {
    pub tick: u64,
    pub state_hash: String,
    pub seed: u64,
    pub running: bool,
    pub speed_ticks_per_second: u32,
    pub scenario: Value,
    pub world: Value,
    pub events: Vec<Value>,
    pub profiler: fde_profiler::ProfileSnapshot,
    /// Read-only, versioned tuning description. Additive to the live snapshot;
    /// the runtime derives it from the same validation it uses for `SetNeeds`.
    pub tuning: fde_runtime::tuning::TuningMetadata,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    Start,
    Pause,
    Step {
        ticks: u32,
    },
    /// `kind` selects the built-in laboratory fixture to rebuild; absent keeps
    /// the current kind. A combination the runtime cannot build is a typed
    /// rejection, never a partial reset.
    Reset {
        seed: u32,
        population: Option<usize>,
        kind: Option<LaboratoryKind>,
    },
    /// One audited host command, enqueued exactly like any other runtime input
    /// and applied at the next step. The transport decides no domain outcome;
    /// the request ID is the runtime command ID.
    Command {
        command_id: String,
        payload: Box<CommandPayload>,
    },
    /// One audited tuning revision. `changes` maps a runtime-advertised
    /// parameter name to a value; the backend validates it against the same
    /// `NeedConfig` rules and enqueues the runtime's own `SetNeeds`. The
    /// transport decides no domain outcome.
    Tuning {
        command_id: String,
        revision: u64,
        changes: BTreeMap<String, i64>,
    },
    Speed {
        ticks_per_second: u32,
    },
    Profiler {
        enabled: bool,
    },
    ProfilerReset,
}

/// Read-only view of the backend's retained causal log, oldest first. It is a
/// transport-neutral export: the events are the runtime's own records (including
/// sealed segments retained in the server archive), and the tick is the current
/// simulation tick, never derived from the events.
#[derive(Clone, Copy, Debug)]
pub struct EventLog<'a> {
    pub tick: u64,
    pub archive: &'a [fde_runtime::SealedSegment],
    pub window: &'a [fde_runtime::CausalEvent],
}

impl<'a> EventLog<'a> {
    pub fn get(&self, id: u64) -> Option<&'a fde_runtime::CausalEvent> {
        if self.archive.is_empty() {
            return usize::try_from(id)
                .ok()
                .and_then(|index| self.window.get(index))
                .filter(|event| event.id == id);
        }
        let window_first_id = match self.window.first() {
            Some(first) => first.id,
            None => {
                if let Some(last_seg) = self.archive.last() {
                    last_seg.first_event + last_seg.events.len() as u64
                } else {
                    0
                }
            }
        };
        if id >= window_first_id {
            let offset = usize::try_from(id - window_first_id).ok()?;
            return self.window.get(offset).filter(|event| event.id == id);
        }
        let seg_idx = match self
            .archive
            .binary_search_by_key(&id, |seg| seg.first_event)
        {
            Ok(idx) => idx,
            Err(idx) => idx.checked_sub(1)?,
        };
        let seg = self.archive.get(seg_idx)?;
        let offset = usize::try_from(id.checked_sub(seg.first_event)?).ok()?;
        seg.events.get(offset).filter(|event| event.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &'a fde_runtime::CausalEvent> {
        self.archive
            .iter()
            .flat_map(|seg| seg.events.iter())
            .chain(self.window.iter())
    }

    pub fn len(&self) -> usize {
        self.archive
            .iter()
            .map(|seg| seg.events.len())
            .sum::<usize>()
            + self.window.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Read-only view of the backend's bounded per-tick metric ring, oldest first.
/// It is a transport-neutral export like [`EventLog`]: the samples are integer
/// aggregates computed from the committed World after each tick, and `tick` is
/// the current simulation tick. An empty ring means no tick is retained, never
/// that every aggregate is zero.
#[derive(Clone, Copy, Debug)]
pub struct MetricLog<'a> {
    pub tick: u64,
    pub samples: &'a std::collections::VecDeque<MetricSample>,
}

/// Read-only view of the backend's derived local map for one region. It is a
/// transport-neutral export like [`EventLog`]: the grid is a pure function of
/// the backend's validated world map and epoch, never canonical state.
#[derive(Clone, Debug)]
pub struct LocalMapExport {
    /// Runtime epoch the map was derived for. It advances once per reset and is
    /// not part of the state hash.
    pub epoch: u64,
    pub local_map: fde_environment::local_map::LocalMap,
}

/// Single owner, called only on blocking threads while holding the owner lock.
/// Controls and each individual pump must be atomic on error. `pump` advances
/// exactly one tick iff running and returns whether it advanced. Snapshot must
/// remain available after success; failure/invalid export faults the transport
/// closed rather than allowing ambiguous retries to mutate again.
pub trait LabBackend: Send {
    fn snapshot(&self) -> Result<BackendSnapshot, BackendError>;
    fn apply_control(&mut self, control: Control) -> Result<(), BackendError>;
    fn pump(&mut self) -> Result<bool, BackendError>;
    /// Read-only historical export for `GET /events`. The default reports that
    /// no queryable log exists, so the history routes answer "unavailable"
    /// instead of inventing records for a backend that keeps none.
    fn event_log(&self) -> Option<EventLog<'_>> {
        None
    }
    /// Read-only per-tick metric export for `GET /metrics`. The default reports
    /// that the backend retains no series, so the route answers "unavailable"
    /// instead of inventing samples for a backend that samples nothing.
    fn metric_log(&self) -> Option<MetricLog<'_>> {
        None
    }
    /// Read-only derived local map for one region (D5a). The default reports
    /// that the backend has no local geometry, so the route answers `501`
    /// instead of inventing a uniform grid. A backend that has a map answers
    /// `None` only when that capability is absent; an unknown region is its own
    /// typed error so the route can answer `404`.
    fn local_map(&self, region: u64) -> Result<Option<LocalMapExport>, BackendError> {
        let _ = region;
        Ok(None)
    }
    /// Read-only derived local anchors and presentation paths for one region
    /// (D5b). The default reports that the backend has no local geometry, so the
    /// route answers `501` instead of inventing positions. A tick the backend no
    /// longer retains is `Some` with `positions: None`, never an empty list.
    fn local_positions(
        &self,
        region: u64,
        tick: Option<u64>,
    ) -> Result<Option<LocalPositionsExport>, BackendError> {
        let _ = (region, tick);
        Ok(None)
    }
}

#[derive(Clone, Debug)]
pub struct ServerConfig {
    instance_id: String,
    authorities: Vec<String>,
    origins: Vec<String>,
    static_root: Option<PathBuf>,
    max_snapshot_bytes: usize,
    max_history_bytes: usize,
}
impl ServerConfig {
    /// Only HTTP, explicit nonzero port, loopback plus an optional exact
    /// 100.64.0.0/10 IPv4 address. No wildcard, LAN, arbitrary origin or CORS.
    pub fn new(
        port: u16,
        instance_id: impl Into<String>,
        tailnet: Option<Ipv4Addr>,
    ) -> Result<Self, BackendError> {
        let instance_id = instance_id.into();
        if port == 0
            || instance_id.is_empty()
            || instance_id.len() > 128
            || !instance_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return Err(BackendError::new(
                "INVALID_CONFIG",
                "Explicit port and nonempty opaque ASCII instance ID required",
            ));
        }
        let mut authorities = vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")];
        if let Some(ip) = tailnet {
            let octets = ip.octets();
            if octets[0] != 100 || !(64..=127).contains(&octets[1]) {
                return Err(BackendError::new(
                    "INVALID_CONFIG",
                    "Only an explicit Tailnet IPv4 address is allowed",
                ));
            }
            authorities.push(format!("{ip}:{port}"));
        }
        let origins = authorities
            .iter()
            .map(|host| format!("http://{host}"))
            .collect();
        Ok(Self {
            instance_id,
            authorities,
            origins,
            static_root: None,
            max_snapshot_bytes: MAX_SNAPSHOT_BYTES,
            max_history_bytes: MAX_HISTORY_BYTES,
        })
    }
    /// Host transport ceilings, independent of canonical population and state.
    pub fn with_export_limits(
        mut self,
        snapshot_bytes: usize,
        history_bytes: usize,
    ) -> Result<Self, BackendError> {
        if snapshot_bytes == 0 || history_bytes < snapshot_bytes {
            return Err(BackendError::new(
                "INVALID_CONFIG",
                "Positive snapshot budget and retry budget at least as large are required",
            ));
        }
        self.max_snapshot_bytes = snapshot_bytes;
        self.max_history_bytes = history_bytes;
        Ok(self)
    }
    /// Opt-in root only; never defaults to the repository or working directory.
    pub fn with_static_root(mut self, root: PathBuf) -> Result<Self, BackendError> {
        if !cfg!(target_os = "linux") {
            return Err(BackendError::new(
                "UNSUPPORTED_STATIC_PLATFORM",
                "Static confinement currently requires Linux descriptor verification",
            ));
        }
        let root = root
            .canonicalize()
            .map_err(|_| BackendError::new("INVALID_CONFIG", "Static root is unavailable"))?;
        if !root.is_dir() {
            return Err(BackendError::new(
                "INVALID_CONFIG",
                "Static root must be a directory",
            ));
        }
        self.static_root = Some(root);
        Ok(self)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Snapshot {
    pub schema_version: u32,
    pub instance_id: String,
    pub state_version: u64,
    #[serde(flatten)]
    pub backend: BackendSnapshot,
    /// Separate transport diagnostic with the same profiler schema. It is a
    /// noncanonical export: never part of canonical world/hash/events, and never
    /// mixed into the engine `profiler` window.
    pub transport_profiler: fde_profiler::ProfileSnapshot,
}
#[derive(Clone, Debug, Serialize)]
struct Notification {
    schema_version: u32,
    instance_id: String,
    state_version: u64,
}
struct Cached {
    route: String,
    body: Vec<u8>,
    response: Vec<u8>,
}
struct Owner {
    backend: Box<dyn LabBackend>,
    initial_instance_id: String,
    instance_id: String,
    revision: u64,
    /// Revision set by the last applied control (or reset). Autonomous pump
    /// ticks advance `revision` without moving this marker, which is the only
    /// reason a pause may accept a version below the current revision.
    last_control_revision: u64,
    history: BTreeMap<String, Cached>,
    history_bytes: usize,
    max_snapshot_bytes: usize,
    max_history_bytes: usize,
    notifications: broadcast::Sender<Notification>,
    faulted: bool,
    /// Bounded transport-only collector. Disabled by default, no process
    /// sampling, owned by the transport so backend Fake/real adapters stay
    /// unchanged and canonical exports are unaffected.
    transport_profiler: fde_profiler::Profiler,
}

/// Transport-local profiler effect of a control, applied only after the backend
/// accepted the same control so a rejected control cannot desynchronize them.
#[derive(Clone, Copy, Debug)]
enum TransportProfilerControl {
    Enable(bool),
    Reset,
    None,
}
#[derive(Clone)]
pub struct LabHandle {
    owner: Arc<Mutex<Owner>>,
    config: Arc<ServerConfig>,
}

fn error(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({"error":{"code":code,"message":message}})),
    )
        .into_response()
}
fn backend_error(e: BackendError) -> Response {
    error(StatusCode::UNPROCESSABLE_ENTITY, &e.code, &e.message)
}

fn transport_control_of(control: &Control) -> TransportProfilerControl {
    match control {
        Control::Profiler { enabled } => TransportProfilerControl::Enable(*enabled),
        Control::ProfilerReset => TransportProfilerControl::Reset,
        Control::Start
        | Control::Pause
        | Control::Step { .. }
        | Control::Reset { .. }
        | Control::Command { .. }
        | Control::Tuning { .. }
        | Control::Speed { .. } => TransportProfilerControl::None,
    }
}
fn json_bytes(bytes: Vec<u8>) -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        bytes,
    )
        .into_response()
}

impl Owner {
    fn check(&self) -> Result<(), BackendError> {
        if self.faulted {
            Err(BackendError::new(
                "BACKEND_UNAVAILABLE",
                "Transport stopped after an inconsistent backend export; restart with a new instance ID",
            ))
        } else {
            Ok(())
        }
    }
    fn notification(&self) -> Notification {
        Notification {
            schema_version: 1,
            instance_id: self.instance_id.clone(),
            state_version: self.revision,
        }
    }
    fn snapshot(&self) -> Result<Snapshot, BackendError> {
        self.check()?;
        let backend = self.backend.snapshot()?;
        if backend.tick > 9_007_199_254_740_991
            || backend.seed > 9_007_199_254_740_991
            || !(1..=20).contains(&backend.speed_ticks_per_second)
        {
            return Err(BackendError::new(
                "INVALID_BACKEND_SNAPSHOT",
                "Snapshot counters or pacing are not supported by the live protocol",
            ));
        }
        Ok(Snapshot {
            schema_version: 1,
            instance_id: self.instance_id.clone(),
            state_version: self.revision,
            transport_profiler: self.transport_profiler.snapshot(),
            backend,
        })
    }
    /// Encodes one response. The embedded transport window is captured BEFORE
    /// its own encoding, and the completed span is recorded only AFTER the bytes
    /// exist, so no response can claim to have measured itself. Disabled
    /// collection makes both steps no-ops; a failed export records nothing.
    fn export(&mut self) -> Result<Vec<u8>, BackendError> {
        let started = self.transport_profiler.start();
        let snapshot = self.snapshot()?;
        let tick = snapshot.backend.tick;
        let bytes = serde_json::to_vec(&snapshot)
            .map_err(|_| BackendError::new("SNAPSHOT_ERROR", "Snapshot serialization failed"))?;
        if bytes.len() > self.max_snapshot_bytes {
            return Err(BackendError::new(
                "SNAPSHOT_TOO_LARGE",
                "Snapshot exceeds transport export limit",
            ));
        }
        let work_items = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        self.transport_profiler
            .finish(TRANSPORT_PHASE, tick, started, work_items);
        Ok(bytes)
    }
    fn next_revision(&self) -> Result<u64, BackendError> {
        self.revision
            .checked_add(1)
            .filter(|v| *v <= 9_007_199_254_740_991)
            .ok_or_else(|| {
                BackendError::new("REVISION_EXHAUSTED", "Restart with a new instance ID")
            })
    }
    fn reset_identity(&self, next_revision: u64) -> Result<String, BackendError> {
        // Stable startup prefix plus a globally increasing transport revision:
        // deterministic, bounded and never reused by a later reset.
        let prefix: String = self.initial_instance_id.chars().take(96).collect();
        let mut identity = format!("{prefix}-reset-{next_revision}");
        // A caller-supplied long startup ID can itself look like our derived
        // ID. Disambiguate that one collision without colliding with ordinary
        // reset IDs (which always end in the decimal revision).
        if identity == self.initial_instance_id {
            identity.push_str("-epoch");
        }
        if identity.is_empty()
            || identity.len() > 128
            || identity == self.initial_instance_id
            || identity == self.instance_id
            || !identity
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return Err(BackendError::new(
                "INVALID_RESET_IDENTITY",
                "Cannot derive a fresh bounded reset identity",
            ));
        }
        Ok(identity)
    }
    fn publish(&self) {
        let _ = self.notifications.send(self.notification());
    }
    /// Collection toggles and reset the transport window only. They never touch
    /// canonical state, hashes, events or the engine profiler window.
    fn apply_transport_profiler_control(&mut self, control: TransportProfilerControl) {
        match control {
            TransportProfilerControl::Enable(enabled) => {
                self.transport_profiler.set_enabled(enabled)
            }
            TransportProfilerControl::Reset => self.transport_profiler.reset(),
            TransportProfilerControl::None => {}
        }
    }
    fn apply(
        &mut self,
        route: String,
        body: Vec<u8>,
        request: ControlRequest,
        control: Control,
    ) -> Response {
        if let Some(cached) = self.history.get(&request.request_id) {
            return if cached.route == route && cached.body == body {
                json_bytes(cached.response.clone())
            } else {
                error(
                    StatusCode::CONFLICT,
                    "REQUEST_ID_CONFLICT",
                    "Request ID was already used with different route or content",
                )
            };
        }
        if let Err(e) = self.check() {
            return backend_error(e);
        }
        if self.history.len() >= MAX_CONTROL_HISTORY
            || self
                .history_bytes
                .checked_add(body.len())
                .and_then(|size| size.checked_add(self.max_snapshot_bytes))
                .is_none_or(|size| size > self.max_history_bytes)
        {
            return error(
                StatusCode::CONFLICT,
                "CONTROL_HISTORY_FULL",
                "Control retry history is full; restart with a new instance ID",
            );
        }
        if request.expected_instance_id != self.instance_id {
            return error(
                StatusCode::CONFLICT,
                "INSTANCE_CONFLICT",
                "Server instance changed; fetch a fresh snapshot",
            );
        }
        if request.expected_state_version != self.revision
            && !(matches!(&control, Control::Pause)
                && request.expected_state_version >= self.last_control_revision
                && request.expected_state_version <= self.revision)
        {
            return error(
                StatusCode::CONFLICT,
                "STATE_VERSION_CONFLICT",
                "State changed; fetch a fresh snapshot",
            );
        }
        let next = match self.next_revision() {
            Ok(v) => v,
            Err(e) => return backend_error(e),
        };
        // Prepare and validate before touching the backend. A failed backend
        // reset leaves both the live identity and revision unchanged.
        let reset_identity = if matches!(control, Control::Reset { .. }) {
            match self.reset_identity(next) {
                Ok(identity) => Some(identity),
                Err(e) => return backend_error(e),
            }
        } else {
            None
        };
        if matches!(control, Control::Step { .. }) {
            match self.backend.snapshot() {
                Ok(s) if s.running => {
                    return error(
                        StatusCode::CONFLICT,
                        "SIMULATION_RUNNING",
                        "Pause before stepping",
                    );
                }
                Err(e) => return backend_error(e),
                _ => {}
            }
        }
        let transport_control = transport_control_of(&control);
        if let Err(e) = self.backend.apply_control(control) {
            return backend_error(e);
        }
        self.apply_transport_profiler_control(transport_control);
        if let Some(identity) = reset_identity {
            self.instance_id = identity;
        }
        self.revision = next;
        self.last_control_revision = next;
        let response = match self.export() {
            Ok(bytes) => bytes,
            Err(e) => {
                self.faulted = true;
                return backend_error(e);
            }
        };
        self.history_bytes += body.len() + response.len();
        self.history.insert(
            request.request_id,
            Cached {
                route,
                body,
                response: response.clone(),
            },
        );
        self.publish();
        json_bytes(response)
    }
}

impl LabHandle {
    async fn blocking<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&mut Owner) -> Result<T, BackendError> + Send + 'static,
    ) -> Result<T, BackendError> {
        let owner = self.owner.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = owner.lock().map_err(|_| {
                BackendError::new("BACKEND_UNAVAILABLE", "Single-writer lock is unavailable")
            })?;
            operation(&mut guard)
        })
        .await
        .map_err(|_| {
            BackendError::new("BACKEND_UNAVAILABLE", "Blocking backend operation failed")
        })?
    }
    pub async fn snapshot(&self) -> Result<Snapshot, BackendError> {
        self.blocking(|owner| owner.snapshot()).await
    }
    /// Explicit one-tick pump, not a timer. Caller owns pacing. Errors are
    /// surfaced, never silently retried or converted into domain pause policy.
    pub async fn pump_once(&self) -> Result<bool, BackendError> {
        self.blocking(|owner| {
            owner.check()?;
            if !owner.backend.snapshot()?.running {
                return Ok(false);
            }
            let next = owner.next_revision()?;
            let advanced = owner.backend.pump()?;
            if advanced {
                owner.revision = next;
                if let Err(e) = owner.export() {
                    owner.faulted = true;
                    return Err(e);
                }
                owner.publish();
            }
            Ok(advanced)
        })
        .await
    }
    /// Opt-in cadence. Each sleep starts after the previous operation finishes:
    /// no catch-up burst, no dropped domain input, no canonical wall-clock data.
    /// The caller can cancel by dropping the future (or select with shutdown).
    /// On error this returns; the caller must report it and decide shutdown.
    pub async fn run_cadence(&self) -> Result<(), BackendError> {
        loop {
            let snapshot = self.snapshot().await?;
            let delay = Duration::from_nanos(
                1_000_000_000 / u64::from(snapshot.backend.speed_ticks_per_second),
            );
            tokio::time::sleep(delay).await;
            self.pump_once().await?;
        }
    }
}

/// Builds only an in-memory router and owner handle. Initial backend validation
/// happens here; call from blocking initialization if construction is expensive.
pub fn build_app(
    backend: impl LabBackend + 'static,
    config: ServerConfig,
) -> Result<(Router, LabHandle), BackendError> {
    let (notifications, _) = broadcast::channel(BROADCAST_CAPACITY);
    // Bounded, disabled by default, and never process-sampling: the transport
    // window attributes only its own snapshot encode, not CPU/RSS.
    let transport_profiler = fde_profiler::Profiler::new(fde_profiler::ProfilerConfig::default())
        .map_err(|_| {
        BackendError::new(
            "INVALID_CONFIG",
            "Transport profiler configuration was rejected",
        )
    })?;
    let mut owner = Owner {
        backend: Box::new(backend),
        initial_instance_id: config.instance_id.clone(),
        instance_id: config.instance_id.clone(),
        revision: 0,
        last_control_revision: 0,
        history: BTreeMap::new(),
        history_bytes: 0,
        max_snapshot_bytes: config.max_snapshot_bytes,
        max_history_bytes: config.max_history_bytes,
        notifications,
        faulted: false,
        transport_profiler,
    };
    owner.export()?;
    let handle = LabHandle {
        owner: Arc::new(Mutex::new(owner)),
        config: Arc::new(config),
    };
    let router = Router::new()
        .route("/api/v1/simulation/state", get(state))
        .route("/api/v1/events", get(events_api::events))
        .route("/api/v1/events/{id}/causes", get(events_api::causes))
        .route("/api/v1/metrics", get(metrics::metrics))
        .route("/api/v1/lab/regions/{id}/local", get(local_api::local))
        .route(
            "/api/v1/lab/regions/{id}/positions",
            get(local_api::positions),
        )
        .route("/api/v1/stream", get(stream))
        .fallback(dispatch)
        .layer(axum::middleware::from_fn_with_state(
            handle.clone(),
            security::guard,
        ))
        .with_state(handle.clone());
    Ok((router, handle))
}

async fn state(State(handle): State<LabHandle>) -> Response {
    match handle.blocking(|owner| owner.export()).await {
        Ok(bytes) => json_bytes(bytes),
        Err(e) => backend_error(e),
    }
}

// Explicit optional deserializer rejects null, unlike serde's ordinary Option.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ControlRequest {
    schema_version: u32,
    request_id: String,
    expected_instance_id: String,
    expected_state_version: u64,
    #[serde(default, deserialize_with = "present")]
    ticks: Option<u32>,
    #[serde(default, deserialize_with = "present")]
    seed: Option<u32>,
    #[serde(default, deserialize_with = "present")]
    population: Option<usize>,
    #[serde(default, deserialize_with = "present")]
    ticks_per_second: Option<u32>,
    #[serde(default, deserialize_with = "present")]
    enabled: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    kind: Option<LaboratoryKind>,
    /// Kept raw so the explicit subset and unknown fields are checked before any
    /// typed conversion; see [`host_payload`].
    #[serde(default, deserialize_with = "present")]
    payload: Option<Value>,
    /// Tuning route only. `present` refuses an explicit null like the other
    /// optional members.
    #[serde(default, deserialize_with = "present")]
    revision: Option<u64>,
    #[serde(default, deserialize_with = "present")]
    changes: Option<BTreeMap<String, i64>>,
}

/// Removes null-valued object members so an omitted optional and an explicit
/// null compare equal in [`host_payload`].
fn without_nulls(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k.clone(), without_nulls(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_nulls).collect()),
        other => other.clone(),
    }
}

/// The small, explicit subset of runtime commands the laboratory host may issue
/// over HTTP: resupply, status/justice, host route and planner-lane
/// observations, trip starts, and remote supply contract creation/dispatch.
/// Audited travel-policy and planner revisions are admitted; the runtime checks
/// the revision and the configuration when it applies them. Needs revisions use
/// the tuning route. Geometry and authority are
/// resolved by the host before enqueue. Anything else, including scheduler-owned
/// shipment arrival/local settlement, is refused before it reaches the runtime.
fn host_payload(value: &Value) -> Option<CommandPayload> {
    let kind = value.as_object()?.get("kind")?.as_str()?;
    if ![
        "inject",
        "status",
        "justice",
        "route",
        "observe_lane",
        "set_travel_policy",
        "set_planner",
        "set_prices",
        "set_regime",
        "start_travel",
        "contract",
    ]
    .contains(&kind)
    {
        return None;
    }
    let payload: CommandPayload = serde_json::from_value(value.clone()).ok()?;
    let admitted = match &payload {
        CommandPayload::Inject { .. }
        | CommandPayload::Status { .. }
        | CommandPayload::Justice { .. }
        | CommandPayload::Route { .. }
        | CommandPayload::ObserveLane { .. }
        | CommandPayload::SetTravelPolicy { .. }
        | CommandPayload::SetPlanner { .. }
        | CommandPayload::SetPrices { .. }
        | CommandPayload::SetRegime { .. }
        | CommandPayload::StartTravel { .. } => true,
        CommandPayload::Contract { input } => serde_json::to_value(&input.command)
            .ok()
            .and_then(|command| {
                command
                    .get("kind")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .is_some_and(|kind| matches!(kind.as_str(), "create_remote" | "dispatch_period")),
        _ => false,
    };
    if !admitted {
        return None;
    }
    let echoed = serde_json::to_value(&payload).ok()?;
    if without_nulls(&echoed) != without_nulls(value) {
        return None;
    }
    // Normalizing nulls also hides unknown keys whose value is null. A null key
    // the echo omits is accepted only when the typed payload knows it: replaced
    // by a value no typed member accepts, a known member fails to parse, while
    // an unknown one is still silently ignored.
    let mut omitted = Vec::new();
    omitted_nulls(value, &echoed, &mut Vec::new(), &mut omitted);
    for path in omitted {
        let mut probe = value.clone();
        *probe.pointer_mut(&pointer(&path))? = json!({ "\u{0}unknown_field_probe": [] });
        if serde_json::from_value::<CommandPayload>(probe).is_ok() {
            return None;
        }
    }
    Some(payload)
}

/// Paths of null-valued object members in `value` that `echoed` omits.
fn omitted_nulls(
    value: &Value,
    echoed: &Value,
    path: &mut Vec<String>,
    out: &mut Vec<Vec<String>>,
) {
    match (value, echoed) {
        (Value::Object(map), Value::Object(typed)) => {
            for (key, member) in map {
                path.push(key.clone());
                match typed.get(key) {
                    None if member.is_null() => out.push(path.clone()),
                    Some(typed_member) => omitted_nulls(member, typed_member, path, out),
                    None => {}
                }
                path.pop();
            }
        }
        (Value::Array(items), Value::Array(typed)) => {
            for (index, (item, typed_item)) in items.iter().zip(typed).enumerate() {
                path.push(index.to_string());
                omitted_nulls(item, typed_item, path, out);
                path.pop();
            }
        }
        _ => {}
    }
}

/// RFC 6901 JSON pointer for `path`.
fn pointer(path: &[String]) -> String {
    path.iter()
        .map(|segment| format!("/{}", segment.replace('~', "~0").replace('/', "~1")))
        .collect()
}
impl ControlRequest {
    fn control(&self, route: &str) -> Option<Control> {
        if self.population.is_some_and(|population| population == 0)
            || (self.population.is_some() && route != "reset")
            || (self.kind.is_some() && route != "reset")
            || (self.payload.is_some() && route != "command")
            || (self.revision.is_some() && route != "tuning")
            || (self.changes.is_some() && route != "tuning")
        {
            return None;
        }
        if self.schema_version != 1
            || self.request_id.is_empty()
            || self.request_id.len() > 128
            || !self.request_id.bytes().all(|b| b.is_ascii_graphic())
            || self.expected_instance_id.len() > 128
        {
            return None;
        }
        let has = (
            self.ticks.is_some(),
            self.seed.is_some(),
            self.ticks_per_second.is_some(),
            self.enabled.is_some(),
        );
        match (route, has) {
            ("command", (false, false, false, false)) => Some(Control::Command {
                command_id: self.request_id.clone(),
                payload: Box::new(host_payload(self.payload.as_ref()?)?),
            }),
            ("tuning", (false, false, false, false)) => {
                let changes = self.changes.as_ref()?;
                if changes.is_empty()
                    || changes.len() > 64
                    || changes
                        .keys()
                        .any(|name| name.is_empty() || name.len() > 128)
                {
                    return None;
                }
                Some(Control::Tuning {
                    command_id: self.request_id.clone(),
                    revision: self.revision?,
                    changes: changes.clone(),
                })
            }
            ("start", (false, false, false, false)) => Some(Control::Start),
            ("pause", (false, false, false, false)) => Some(Control::Pause),
            ("profiler/reset", (false, false, false, false)) => Some(Control::ProfilerReset),
            ("step", (true, false, false, false)) => self
                .ticks
                .filter(|v| (1..=100).contains(v))
                .map(|ticks| Control::Step { ticks }),
            ("reset", (false, true, false, false)) => self.seed.map(|seed| Control::Reset {
                seed,
                population: self.population,
                kind: self.kind,
            }),
            ("speed", (false, false, true, false)) => self
                .ticks_per_second
                .filter(|v| (1..=20).contains(v))
                .map(|ticks_per_second| Control::Speed { ticks_per_second }),
            ("profiler", (false, false, false, true)) => {
                self.enabled.map(|enabled| Control::Profiler { enabled })
            }
            _ => None,
        }
    }
}
async fn dispatch(State(handle): State<LabHandle>, request: Request) -> Response {
    let path = request.uri().path().to_owned();
    if let Some(route) = path.strip_prefix("/api/v1/simulation/")
        && [
            "start",
            "pause",
            "step",
            "reset",
            "command",
            "tuning",
            "speed",
            "profiler",
            "profiler/reset",
        ]
        .contains(&route)
    {
        if request.method() != axum::http::Method::POST {
            return error(
                StatusCode::METHOD_NOT_ALLOWED,
                "METHOD_NOT_ALLOWED",
                "POST required",
            );
        }
        let bytes = match to_bytes(request.into_body(), MAX_BODY_BYTES).await {
            Ok(b) => b.to_vec(),
            Err(_) => {
                return error(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "BODY_TOO_LARGE",
                    "Request body exceeds 64 KiB or cannot be read",
                );
            }
        };
        let parsed: ControlRequest = match serde_json::from_slice(&bytes) {
            Ok(r) => r,
            Err(_) => {
                return error(
                    StatusCode::BAD_REQUEST,
                    "INVALID_JSON",
                    "Malformed JSON or unsupported fields/types",
                );
            }
        };
        let control = match parsed.control(route) {
            Some(c) => c,
            None => {
                return error(
                    StatusCode::BAD_REQUEST,
                    "INVALID_CONTROL",
                    "Unsupported schema, fields or control bounds",
                );
            }
        };
        return match handle
            .blocking(move |owner| Ok(owner.apply(path, bytes, parsed, control)))
            .await
        {
            Ok(response) => response,
            Err(e) => backend_error(e),
        };
    }
    if path == "/api" || path.starts_with("/api/") {
        return error(StatusCode::NOT_FOUND, "NOT_FOUND", "Unknown API route");
    }
    static_files::serve(handle.config.static_root.clone(), request).await
}

async fn stream(State(handle): State<LabHandle>) -> Response {
    let (receiver, initial) = match handle
        .blocking(|owner| {
            owner.check()?;
            Ok((owner.notifications.subscribe(), owner.notification()))
        })
        .await
    {
        Ok(v) => v,
        Err(e) => return backend_error(e),
    };
    let events = futures_util::stream::unfold(
        (receiver, Some(initial), None, handle),
        |(mut receiver, mut initial, mut last, handle)| async move {
            loop {
                let (notification, resync) = if let Some(first) = initial.take() {
                    (first, true)
                } else {
                    match receiver.recv().await {
                        Ok(notification) => (notification, false),
                        Err(broadcast::error::RecvError::Lagged(_)) => match handle
                            .blocking(|owner| {
                                owner.check()?;
                                Ok(owner.notification())
                            })
                            .await
                        {
                            Ok(n) => (n, true),
                            Err(_) => return None,
                        },
                        Err(broadcast::error::RecvError::Closed) => return None,
                    }
                };
                if last.is_some_and(|revision| notification.state_version <= revision) {
                    continue;
                }
                last = Some(notification.state_version);
                let mut data = serde_json::to_value(&notification).ok()?;
                if resync {
                    data["resync"] = json!(true);
                }
                let event = Event::default()
                    .event("state")
                    .id(notification.state_version.to_string())
                    .data(data.to_string());
                return Some((
                    Ok::<_, Infallible>(event),
                    (receiver, initial, last, handle),
                ));
            }
        },
    );
    let mut response = Sse::new(events)
        .keep_alive(KeepAlive::default())
        .into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}
