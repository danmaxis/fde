//! Concrete adapter over the validated synchronous runtime, not a UI model.

use crate::{BackendError, BackendSnapshot, Control, LabBackend};
use fde_environment::laboratory::LabWorld;
use fde_profiler::ProfilerConfig;
use fde_runtime::{
    ExecutionLimits, LaboratoryOptions, LaboratorySpace, Runtime, RuntimeError, Scenario,
};
use serde_json::json;

/// Presentation window only. Older events and causal ancestors remain intact
/// in the runtime; the snapshot window is NOT a complete causal-history export.
pub const MAX_RECENT_EVENTS: usize = 256;

pub struct RuntimeBackend {
    runtime: Runtime,
    laboratory_map: Option<LabWorld>,
    imported_map: bool,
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
        runtime
            .configure_profiler(ProfilerConfig {
                enabled: false,
                process_metrics: true,
                ..ProfilerConfig::default()
            })
            .map_err(runtime_error)?;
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
        })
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
                "id":if runtime.scenario().laboratory_space.is_some() { "laboratory-spatial" } else { "laboratory" }, "title":"FDE Simulation Lab",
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
            Control::Reset { seed, population } => {
                let count = population.unwrap_or(self.runtime.scenario().world.people().len());
                if self.runtime.scenario().laboratory {
                    self.runtime
                        .validate_laboratory_population(count)
                        .map_err(runtime_error)?;
                } else if population.is_some() {
                    return Err(runtime_error(RuntimeError::InvalidScenario));
                }
                // Prepare the addon before reset: failure cannot half-apply a control.
                let map = if self.imported_map {
                    let last_id =
                        u64::try_from(count).map_err(|_| runtime_error(RuntimeError::Overflow))?;
                    if self.runtime.scenario().laboratory
                        && self.laboratory_map.as_ref().is_some_and(|map| {
                            map.spawns.iter().any(|spawn| spawn.person.0 > last_id)
                        })
                    {
                        return Err(BackendError::new(
                            "LAB_MAP_UNKNOWN_PERSON",
                            "Reset population would remove an authored map person",
                        ));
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
            Control::Profiler { enabled } => self.runtime.set_profiler_enabled(enabled),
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
