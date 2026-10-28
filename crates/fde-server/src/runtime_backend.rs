//! Concrete adapter over the validated synchronous runtime, not a UI model.

use crate::{BackendError, BackendSnapshot, Control, LabBackend};
use fde_environment::laboratory::LabWorld;
use fde_profiler::ProfilerConfig;
use fde_runtime::{
    Command, ExecutionLimits, LaboratoryKind, LaboratoryOptions, LaboratorySpace, Runtime,
    RuntimeError, Scenario,
};
use serde_json::json;

/// Presentation window only. Older events and causal ancestors remain intact
/// in the runtime; the snapshot window is NOT a complete causal-history export.
pub const MAX_RECENT_EVENTS: usize = 256;

pub struct RuntimeBackend {
    runtime: Runtime,
    laboratory_map: Option<LabWorld>,
    imported_map: bool,
    /// Needed to rebuild a runtime when a reset switches laboratory kind; the
    /// runtime's own reset keeps the kind it was created with.
    limits: ExecutionLimits,
    profiler_enabled: bool,
}

/// Stable public scenario identity. The standard identities are unchanged.
fn scenario_id(kind: LaboratoryKind, spatial: bool) -> &'static str {
    match (kind, spatial) {
        (LaboratoryKind::Standard, true) => "laboratory-spatial",
        (LaboratoryKind::Standard, false) => "laboratory",
        (LaboratoryKind::FuelShortage, _) => "laboratory-fuel-shortage",
        (LaboratoryKind::Fde15, _) => "laboratory-fde15",
    }
}

impl RuntimeBackend {
    /// Laboratory-specific selection belongs to this host, never the core:
    /// use the first declared market in stable facility-ID order.
    fn space_for_map(map: &LabWorld) -> LaboratorySpace {
        let market = map
            .facilities
            .iter()
            .filter(|facility| facility.kind == "market")
            .min_by(|a, b| a.id.cmp(&b.id))
            .map(|facility| facility.region);
        LaboratorySpace {
            source: map.source.clone(),
            market,
            locations: map
                .spawns
                .iter()
                .map(|spawn| (spawn.person, spawn.region))
                .collect(),
        }
    }

    pub fn scenario_for_map(
        seed: u64,
        options: LaboratoryOptions,
        map: &LabWorld,
    ) -> Result<Scenario, BackendError> {
        map.validate()
            .map_err(|_| BackendError::new("LAB_MAP_ERROR", "Invalid laboratory map"))?;
        Scenario::laboratory_with_space(seed, options, Self::space_for_map(map))
            .map_err(runtime_error)
    }
    /// Builds a paused real runtime from an immutable validated scenario. The
    /// profiler remains disabled until explicitly enabled, with whole-process
    /// readings opted in so toggling collection can produce CPU/RSS metrics.
    pub fn new(scenario: Scenario) -> Result<Self, BackendError> {
        Self::new_with_limits(scenario, ExecutionLimits::default())
    }

    pub fn new_with_limits(
        scenario: Scenario,
        limits: ExecutionLimits,
    ) -> Result<Self, BackendError> {
        let mut runtime = Runtime::new_with_limits(scenario, limits).map_err(runtime_error)?;
        Self::configure_profiler(&mut runtime, false)?;
        let laboratory_map = if runtime.scenario().laboratory
            && runtime
                .scenario()
                .laboratory_space
                .as_ref()
                .is_none_or(|space| space.source == "generated.v1")
        {
            Some(
                LabWorld::generate(runtime.scenario().seed, runtime.world().people().len())
                    .map_err(|_| {
                        BackendError::new(
                            "LAB_MAP_ERROR",
                            "Laboratory geometry could not be constructed",
                        )
                    })?,
            )
        } else {
            None
        };
        Ok(Self {
            runtime,
            laboratory_map,
            imported_map: false,
            limits,
            profiler_enabled: false,
        })
    }

    fn configure_profiler(runtime: &mut Runtime, enabled: bool) -> Result<(), BackendError> {
        runtime
            .configure_profiler(ProfilerConfig {
                enabled,
                process_metrics: true,
                ..ProfilerConfig::default()
            })
            .map_err(runtime_error)
    }

    /// The fixture of `kind` at the current population, with host limits and
    /// the profiler switch preserved. Built completely before the live runtime
    /// is replaced, so any rejection leaves the backend untouched. A kind switch
    /// takes the new fixture's declared tuning, not the old one's.
    fn rebuilt_runtime(
        &self,
        seed: u64,
        count: usize,
        kind: LaboratoryKind,
    ) -> Result<Runtime, BackendError> {
        // No space-capable constructor exists for the scarcity kinds, and FDE-15
        // refuses a space outright; never drop host geometry silently.
        if self.runtime.scenario().laboratory_space.is_some() {
            return Err(runtime_error(RuntimeError::InvalidScenario));
        }
        let options = LaboratoryOptions { population: count };
        let scenario = match kind {
            LaboratoryKind::Standard => Scenario::laboratory_with_options(seed, options),
            LaboratoryKind::FuelShortage => Scenario::fuel_shortage_laboratory(seed, options),
            LaboratoryKind::Fde15 => Scenario::fde15_laboratory(seed, options),
        }
        .map_err(runtime_error)?;
        let mut runtime = Runtime::new_with_limits(scenario, self.limits).map_err(runtime_error)?;
        Self::configure_profiler(&mut runtime, self.profiler_enabled)?;
        Ok(runtime)
    }

    /// A reset must not remove a person an authored map still places.
    fn check_authored_people(&self, count: usize) -> Result<(), BackendError> {
        if !self.imported_map {
            return Ok(());
        }
        let last_id = u64::try_from(count).map_err(|_| runtime_error(RuntimeError::Overflow))?;
        if self
            .laboratory_map
            .as_ref()
            .is_some_and(|map| map.spawns.iter().any(|spawn| spawn.person.0 > last_id))
        {
            return Err(BackendError::new(
                "LAB_MAP_UNKNOWN_PERSON",
                "Reset population would remove an authored map person",
            ));
        }
        Ok(())
    }

    /// Attach authored geometry without treating its spawns as observations.
    pub fn with_lab_world(mut self, map: LabWorld) -> Result<Self, BackendError> {
        map.validate()
            .map_err(|_| BackendError::new("LAB_MAP_ERROR", "Invalid laboratory map"))?;
        if map
            .spawns
            .iter()
            .any(|spawn| !self.runtime.world().people().contains_key(&spawn.person))
        {
            return Err(BackendError::new(
                "LAB_MAP_UNKNOWN_PERSON",
                "Map spawn refers to an unknown World person",
            ));
        }
        self.imported_map = map.source == "tiled-json.v1";
        self.laboratory_map = Some(map);
        Ok(self)
    }
}

impl LabBackend for RuntimeBackend {
    fn snapshot(&self) -> Result<BackendSnapshot, BackendError> {
        let runtime = &self.runtime;
        let events = runtime.events();
        let omitted = events.len().saturating_sub(MAX_RECENT_EVENTS);
        let events = events[omitted..]
            .iter()
            .map(serde_json::to_value)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| serialization_error())?;
        Ok(BackendSnapshot {
            tick: runtime.world().tick().get(),
            state_hash: runtime.state_hash().map_err(runtime_error)?,
            seed: runtime.scenario().seed,
            running: runtime.is_running(),
            speed_ticks_per_second: runtime.speed(),
            scenario: json!({
                "id":scenario_id(runtime.scenario().laboratory_kind, runtime.scenario().laboratory_space.is_some()), "title":"FDE Simulation Lab",
                "assumptions":runtime.scenario().assumptions,
                "population":runtime.world().people().len(),
                "map":self.laboratory_map,
                "map_authority":if runtime.scenario().laboratory_space.is_some() { "synthetic-logical-locations" } else { "geometry-only" },
                "event_window":{"limit":MAX_RECENT_EVENTS,"total":runtime.events().len(),"omitted":omitted,"complete_causal_history":false}
            }),
            world: serde_json::to_value(runtime.world()).map_err(|_| serialization_error())?,
            events,
            profiler: runtime.profile_snapshot(),
        })
    }
    fn apply_control(&mut self, control: Control) -> Result<(), BackendError> {
        match control {
            Control::Start => self.runtime.resume(),
            Control::Pause => self.runtime.pause(),
            Control::Step { ticks } => {
                if !(1..=100).contains(&ticks) {
                    return Err(BackendError::new(
                        "INVALID_STEP",
                        "Step count must be an integer in 1..=100",
                    ));
                }
                if self.runtime.is_running() {
                    return Err(BackendError::new(
                        "SIMULATION_RUNNING",
                        "Pause before stepping",
                    ));
                }
                self.runtime.step_n_atomic(ticks).map_err(runtime_error)?;
            }
            Control::Command {
                command_id,
                payload,
            } => {
                // Accepted now, applied and audited by the runtime at the next
                // step. Enqueue is atomic: a rejection mutates nothing.
                let command = Command::new(&command_id, &self.runtime, *payload);
                self.runtime.enqueue(command).map_err(runtime_error)?;
            }
            Control::Reset {
                seed,
                population,
                kind,
            } => {
                let count = population.unwrap_or(self.runtime.scenario().world.people().len());
                let switch = kind.filter(|kind| *kind != self.runtime.scenario().laboratory_kind);
                if let Some(kind) = switch {
                    if !self.runtime.scenario().laboratory {
                        return Err(runtime_error(RuntimeError::InvalidScenario));
                    }
                    self.runtime
                        .validate_laboratory_population(count)
                        .map_err(runtime_error)?;
                    self.check_authored_people(count)?;
                    let runtime = self.rebuilt_runtime(u64::from(seed), count, kind)?;
                    let map = if self.imported_map {
                        self.laboratory_map.clone()
                    } else {
                        Some(LabWorld::generate(u64::from(seed), count).map_err(|_| {
                            BackendError::new(
                                "LAB_MAP_ERROR",
                                "Laboratory geometry could not be constructed",
                            )
                        })?)
                    };
                    self.runtime = runtime;
                    self.laboratory_map = map;
                    return Ok(());
                }
                if self.runtime.scenario().laboratory {
                    self.runtime
                        .validate_laboratory_population(count)
                        .map_err(runtime_error)?;
                } else if population.is_some() {
                    return Err(runtime_error(RuntimeError::InvalidScenario));
                }
                // Prepare the addon before reset: failure cannot half-apply a control.
                let map = if self.imported_map {
                    if self.runtime.scenario().laboratory {
                        self.check_authored_people(count)?;
                    }
                    self.laboratory_map.clone()
                } else if self.runtime.scenario().laboratory {
                    Some(LabWorld::generate(u64::from(seed), count).map_err(|_| {
                        BackendError::new(
                            "LAB_MAP_ERROR",
                            "Laboratory geometry could not be constructed",
                        )
                    })?)
                } else {
                    None
                };
                if self.runtime.scenario().laboratory_space.is_some() {
                    let space = map.as_ref().map(Self::space_for_map).ok_or_else(|| {
                        BackendError::new(
                            "LAB_MAP_ERROR",
                            "Spatial laboratory needs its declared map",
                        )
                    })?;
                    self.runtime
                        .reset_laboratory_with_space(u64::from(seed), count, space)
                        .map_err(runtime_error)?;
                } else {
                    match population {
                        Some(population) => {
                            self.runtime.reset_laboratory(u64::from(seed), population)
                        }
                        None => self.runtime.reset(u64::from(seed)),
                    }
                    .map_err(runtime_error)?;
                }
                self.laboratory_map = map;
            }
            Control::Speed { ticks_per_second } => {
                if !(1..=20).contains(&ticks_per_second) {
                    return Err(BackendError::new(
                        "INVALID_SPEED",
                        "Speed must be an integer in 1..=20",
                    ));
                }
                self.runtime
                    .set_speed(ticks_per_second)
                    .map_err(runtime_error)?;
            }
            Control::Profiler { enabled } => {
                self.runtime.set_profiler_enabled(enabled);
                self.profiler_enabled = enabled;
            }
            Control::ProfilerReset => self.runtime.reset_profiler(),
        }
        Ok(())
    }
    fn pump(&mut self) -> Result<bool, BackendError> {
        self.runtime
            .pump_tick()
            .map(|result| result.is_some())
            .map_err(runtime_error)
    }
}

fn serialization_error() -> BackendError {
    BackendError::new(
        "RUNTIME_SERIALIZATION",
        "Runtime export could not be serialized",
    )
}
fn runtime_error(error: RuntimeError) -> BackendError {
    // Public classes only. In particular do not expose Debug/Display strings
    // from nested World errors or serialization diagnostics over HTTP.
    let (code, message) = match error {
        RuntimeError::InvalidConfig => (
            "RUNTIME_INVALID_CONFIG",
            "Runtime configuration was rejected",
        ),
        RuntimeError::InvalidScenario => {
            ("RUNTIME_INVALID_SCENARIO", "Runtime scenario was rejected")
        }
        RuntimeError::InvalidCommand => ("RUNTIME_INVALID_COMMAND", "Runtime command was rejected"),
        RuntimeError::VersionConflict => ("RUNTIME_VERSION_CONFLICT", "Runtime version changed"),
        RuntimeError::CommandIdConflict => (
            "RUNTIME_COMMAND_ID_CONFLICT",
            "Runtime command identity conflicts",
        ),
        RuntimeError::LimitExceeded => (
            "RUNTIME_LIMIT_EXCEEDED",
            "A configured runtime retention or execution limit was reached",
        ),
        RuntimeError::Overflow => (
            "RUNTIME_OVERFLOW",
            "Runtime checked arithmetic limit was reached",
        ),
        RuntimeError::InvalidSnapshot => {
            ("RUNTIME_INVALID_SNAPSHOT", "Runtime snapshot was rejected")
        }
        RuntimeError::Serialization(_) => return serialization_error(),
        RuntimeError::World(_) => (
            "RUNTIME_DOMAIN_REJECTED",
            "Runtime rejected a domain operation",
        ),
    };
    BackendError::new(code, message)
}
