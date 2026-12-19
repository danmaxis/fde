//! Concrete adapter over the validated synchronous runtime, not a UI model.

use crate::local_api::{AnchorHistory, LocalPositionRing, LocalPositionTick};
use crate::local_map_cache::LocalMapCache;
use crate::{
    BackendError, BackendSnapshot, Control, LabBackend, LocalMapExport, LocalPositionsExport,
    MetricRing, MetricSample,
};
use fde_environment::laboratory::LabWorld;
use fde_environment::local_map::{LocalMap, LocalMapError};
use fde_profiler::ProfilerConfig;
use fde_runtime::{
    Command, CommandPayload, ExecutionLimits, LaboratoryKind, LaboratoryOptions, LaboratorySpace,
    Runtime, RuntimeError, Scenario, tuning,
};
use serde_json::json;
use std::sync::Mutex;

/// Presentation window only. Older events and causal ancestors remain intact
/// in the runtime; the snapshot window is NOT a complete causal-history export.
pub const MAX_RECENT_EVENTS: usize = 256;

pub struct RuntimeBackend {
    runtime: Runtime,
    laboratory_map: Option<LabWorld>,
    imported_map: bool,
    /// Bounded, non-canonical ring of per-tick aggregates (D3). It is sampled
    /// after every committed tick only; a reset clears it.
    metrics: MetricRing,
    /// Bounded, non-canonical ring of per-tick local anchors (D5b). It is
    /// sampled after every committed tick only; reset and import clear it.
    positions: LocalPositionRing,
    /// Longer, compact companion of the position ring. It keeps a tick's state,
    /// region, final tile and interned anchor but no path, so a tick older than
    /// the ring can still be answered. Sampled and cleared with the ring.
    history: AnchorHistory,
    /// Non-canonical cache of derived region grids. It is pure because
    /// generation is, and it is cleared wherever the rings are cleared.
    local_maps: Mutex<LocalMapCache>,
    /// Host archive of sealed event segments received from the runtime. A
    /// reset, reseed or resize starts a new epoch in it.
    archive: crate::EventArchive,
    /// Host archive of the rows a `fold_world` run folds out of its World.
    /// A reset, reseed or resize starts a new epoch in it.
    world_archive: crate::WorldArchive,
}

/// Stable public scenario identity. The standard identities are unchanged.
fn scenario_id(kind: LaboratoryKind, spatial: bool) -> &'static str {
    match (kind, spatial) {
        (LaboratoryKind::Standard, true) => "laboratory-spatial",
        (LaboratoryKind::Standard, false) => "laboratory",
        (LaboratoryKind::FuelShortage, _) => "laboratory-fuel-shortage",
        (LaboratoryKind::Fde15, _) => "laboratory-fde15",
        (LaboratoryKind::DailyLife, _) => "laboratory-daily-life",
        (LaboratoryKind::DailyLifePlanner, _) => "laboratory-daily-life-planner",
        (LaboratoryKind::DailyLifeRegional, _) => "laboratory-daily-life-regional",
        (LaboratoryKind::DailyLifeRegionalFlexible, _) => "laboratory-daily-life-regional-flexible",
        (LaboratoryKind::DailyLifeRegionalResolute, _) => "laboratory-daily-life-regional-resolute",
        (LaboratoryKind::DailyLifeCirculationFlexible, _) => {
            "laboratory-daily-life-circulation-flexible"
        }
        (LaboratoryKind::DailyLifeCirculationResolute, _) => {
            "laboratory-daily-life-circulation-resolute"
        }
        (LaboratoryKind::DailyLifeLendingBank, _) => "laboratory-daily-life-lending-bank",
        (LaboratoryKind::DailyLifeLendingShark, _) => "laboratory-daily-life-lending-shark",
        (LaboratoryKind::DailyLifeLendingServitude, _) => "laboratory-daily-life-lending-servitude",
        (LaboratoryKind::DailyLifeTwoVoices, _) => "laboratory-daily-life-two-voices",
        (LaboratoryKind::DailyLifeOneAtTheTable, _) => "laboratory-daily-life-one-at-the-table",
        (LaboratoryKind::DailyLifeForGain, _) => "laboratory-daily-life-for-gain",
        (LaboratoryKind::DailyLifeFactions, _) => "laboratory-daily-life-factions",
    }
}

impl RuntimeBackend {
    /// Laboratory-specific selection belongs to this host, never the core:
    /// use the first declared market in stable facility-ID order.
    pub fn space_for_map(map: &LabWorld) -> LaboratorySpace {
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

    /// The map this host draws for a kind: its generated geometry, with each
    /// of the cast placed where the kind says they live.
    pub fn map_for_kind(
        kind: LaboratoryKind,
        seed: u64,
        population: usize,
    ) -> Result<LabWorld, BackendError> {
        generate_map(kind, seed, population).map_err(|_| {
            BackendError::new(
                "LAB_MAP_ERROR",
                "Laboratory geometry could not be constructed",
            )
        })
    }

    pub fn scenario_for_map(
        seed: u64,
        options: LaboratoryOptions,
        map: &LabWorld,
    ) -> Result<Scenario, BackendError> {
        Self::scenario_for_kind(seed, options, LaboratoryKind::Standard, map)
    }

    pub fn scenario_for_kind(
        seed: u64,
        options: LaboratoryOptions,
        kind: LaboratoryKind,
        map: &LabWorld,
    ) -> Result<Scenario, BackendError> {
        map.validate()
            .map_err(|_| BackendError::new("LAB_MAP_ERROR", "Invalid laboratory map"))?;
        if kind.is_fde15_family() && !is_connected_fde15_map(kind, map) {
            return Err(BackendError::new(
                "LAB_MAP_MISMATCH",
                "FDE-15 map must declare its generator, market and court at the fixture places",
            ));
        }
        Scenario::laboratory_of_kind(kind, seed, options, Some(Self::space_for_map(map)))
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
            && (!runtime.scenario().laboratory_kind.is_fde15_family()
                || runtime.scenario().laboratory_space.is_some())
            && runtime
                .scenario()
                .laboratory_space
                .as_ref()
                .is_none_or(|space| space.source == "generated.v1")
        {
            Some(
                generate_map(
                    runtime.scenario().laboratory_kind,
                    runtime.scenario().seed,
                    runtime.world().people().len(),
                )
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
            metrics: MetricRing::default(),
            positions: LocalPositionRing::default(),
            history: AnchorHistory::default(),
            local_maps: Mutex::new(LocalMapCache::new()),
            archive: crate::EventArchive::memory(crate::DEFAULT_ARCHIVE_BYTES),
            world_archive: crate::WorldArchive::memory(crate::DEFAULT_WORLD_ARCHIVE_BYTES),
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

    /// Public classification of a typed runtime refusal for host startup paths
    /// that build a scenario before a backend exists. Same classes the control
    /// routes return, so a startup refusal and a reset refusal agree.
    pub fn scenario_error(error: RuntimeError) -> BackendError {
        runtime_error(error)
    }

    /// A poisoned cache lock means the transport faulted; it is never a domain
    /// outcome and never invents a grid.
    fn cache_error() -> BackendError {
        BackendError::new("LOCAL_MAP_ERROR", "The local map cache is unavailable")
    }

    /// Reset and import start a new epoch: the non-canonical series and the
    /// grids derived from the previous geometry are dropped together.
    fn clear_derived_state(&mut self) -> Result<(), BackendError> {
        self.archive.rotate()?;
        self.world_archive.rotate()?;
        self.metrics.clear();
        self.positions.clear();
        self.history.clear();
        self.local_maps
            .get_mut()
            .map_err(|_| Self::cache_error())?
            .clear();
        Ok(())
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
        if self.runtime.scenario().laboratory_kind.is_fde15_family()
            && (!is_connected_fde15_map(self.runtime.scenario().laboratory_kind, &map)
                || self.runtime.scenario().laboratory_space.as_ref()
                    != Some(&Self::space_for_map(&map)))
        {
            return Err(BackendError::new(
                "LAB_MAP_MISMATCH",
                "FDE-15 map does not match its runtime logical places and facility identities",
            ));
        }
        self.imported_map = map.source == "tiled-json.v1";
        self.laboratory_map = Some(map);
        // An authored map can change every derived tile: the previous epoch's
        // anchors, history and cached grids are not valid for the new geometry.
        self.positions.clear();
        self.history.clear();
        self.local_maps
            .get_mut()
            .map_err(|_| Self::cache_error())?
            .clear();
        Ok(self)
    }
}

fn generate_map(
    kind: LaboratoryKind,
    seed: u64,
    population: usize,
) -> Result<LabWorld, fde_environment::laboratory::LabWorldError> {
    if kind.is_fde15_family() {
        let mut map = LabWorld::generate_fde15(seed, population)?;
        // Where each lives is the world's to say, not the map's.
        for spawn in &mut map.spawns {
            if let Some(site) = kind.home_site(spawn.person) {
                spawn.region = site;
            }
        }
        map.validate()?;
        Ok(map)
    } else {
        LabWorld::generate(seed, population)
    }
}

fn is_connected_fde15_map(kind: LaboratoryKind, map: &LabWorld) -> bool {
    map.width == 24
        && map.height == 24
        && map.quadrant_size == 32
        && map.facilities.len() == 3
        && map.facilities.iter().any(|facility| {
            facility.id == "generator-directorate"
                && facility.kind == "generator"
                && facility.region.0 == 1
                && (facility.x, facility.y) == (8, 8)
        })
        && map.facilities.iter().any(|facility| {
            facility.id == "market-cooperative"
                && facility.kind == "market"
                && facility.region.0 == 2
                && (facility.x, facility.y) == (16, 16)
        })
        && map.facilities.iter().any(|facility| {
            facility.id == "district-court"
                && facility.kind == "court"
                && facility.region.0 == 3
                && (facility.x, facility.y) == (24, 24)
        })
        && map
            .spawns
            .iter()
            .all(|spawn| Some(spawn.region) == kind.home_site(spawn.person))
}

impl LabBackend for RuntimeBackend {
    fn snapshot(&self) -> Result<BackendSnapshot, BackendError> {
        let runtime = &self.runtime;
        // Presentation-only calendar: validated once here, derived from the
        // canonical tick. It is never stored in canonical state and never
        // enters the state hash, the event log or a replay document.
        let calendar = crate::calendar::LabCalendar::default();
        calendar.validate().map_err(|_| {
            BackendError::new(
                "INVALID_CALENDAR",
                "Laboratory calendar configuration was rejected",
            )
        })?;
        let clock = calendar.clock(runtime.world().tick().get()).map_err(|_| {
            BackendError::new(
                "INVALID_CALENDAR",
                "The current tick cannot be expressed by the laboratory calendar",
            )
        })?;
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
                // Reset/save identity. It advances once per accepted reset,
                // including a kind switch, and is not part of the state hash.
                "epoch":runtime.epoch(),
                // Validated, versioned presentation calendar and the clock for
                // this tick. Excluded from canonical state and the state hash.
                "calendar":calendar,
                "clock":clock,
                "assumptions":runtime.scenario().assumptions,
                // Read-only Stage 2 configuration and revision counters, so a
                // client can build the next audited `set_travel_policy`,
                // `set_planner` or `set_prices` revision. `null` means not
                // declared. `multipliers` lists only markets off their base.
                "configuration":{
                    "pipeline_version":runtime.pipeline_version(),
                    "travel":{"revision":runtime.travel_revision(),"policy":runtime.config().travel},
                    "planner":{"revision":runtime.planner_revision(),"config":runtime.config().planner},
                    "prices":{"revision":runtime.prices_revision(),"config":runtime.config().prices,"multipliers":runtime.price_multipliers()},
                    "regime":{"revision":runtime.regime_revision(),"config":runtime.config().regime},
                    // Revisable scalars with their bounds and the command
                    // that revises each section; derived by the runtime.
                    "metadata":fde_runtime::describe_configuration(runtime),
                },
                // What the regime keeps beside the world: each custody
                // under way by case, the courts that lost their records,
                // who used up their escapes and the places destroyed.
                // And what loyalty has done: foundings and their denials,
                // coups plotted, organizations held from inside and the
                // cases a controller bent.
                "regime_state":{"bent":runtime.bent(),"breakaway_denials":runtime.breakaway_denials(),"breakaways":runtime.breakaways(),"captives":runtime.captives(),"coups":runtime.coups(),"custody":runtime.custody(),"court_records_lost":runtime.court_records_lost(),"death_marks":runtime.death_marks(),"escapers":runtime.escapers(),"expelled":runtime.expelled(),"feuds":runtime.feuds(),"holds":runtime.holds(),"jails":runtime.jails(),"loyalty_tests":runtime.loyalty_tests(),"paroles":runtime.paroles(),"razed":runtime.razed()},
                "population":runtime.world().people().len(),
                "map":self.laboratory_map.as_ref().map(LabWorld::snapshot_view),
                "map_authority":if runtime.scenario().laboratory_space.is_some() { "synthetic-logical-locations" } else { "geometry-only" },
                "event_window":{"limit":MAX_RECENT_EVENTS,"total":runtime.events().len(),"omitted":omitted,"complete_causal_history":false}
            }),
            world: serde_json::to_value(runtime.world()).map_err(|_| serialization_error())?,
            events,
            profiler: runtime.profile_snapshot(),
            tuning: tuning::describe(runtime),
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
                // One sample per committed tick carries both the metric ring's
                // aggregates and the local anchor ring's positions; the World is
                // never cloned. Nothing is committed to either ring until the
                // whole batch succeeds.
                let Self {
                    runtime,
                    metrics,
                    positions,
                    history,
                    laboratory_map,
                    local_maps,
                    archive,
                    world_archive,
                    ..
                } = self;
                let cache = local_maps.get_mut().map_err(|_| Self::cache_error())?;
                let mut previous = positions.last().cloned();
                // Only the archives and samples are kept: each tick's events
                // and changes are dropped inside the batch.
                let (batch, samples) = runtime
                    .step_n_atomic_archived(ticks, |world| {
                        let metric = MetricSample::from_world(world);
                        let position = laboratory_map.as_ref().map(|map| {
                            LocalPositionTick::from_world(world, map, cache, previous.as_ref())
                        });
                        previous = position.clone();
                        (metric, position)
                    })
                    .map_err(runtime_error)?;
                // Tick by tick, sealed events and then folded rows, the
                // order the full tick results were written in.
                for tick in batch.ticks {
                    if let Some(sealed) = tick.sealed {
                        archive.append(sealed);
                    }
                    if let Some(folded) = tick.folded {
                        world_archive.append(folded);
                    }
                }
                for (metric, position) in samples {
                    metrics.push(metric);
                    if let Some(position) = position {
                        // The compact sample is derived from the full tick that
                        // the ring keeps, never re-read from the World.
                        history.push(&position);
                        positions.push(position);
                    }
                }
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
            Control::Tuning {
                command_id,
                revision,
                changes,
            } => {
                // The transport carries no tuning policy. The next revision is
                // checked optimistically here and again by the runtime when the
                // command is applied. Named changes are resolved by the runtime
                // module, then the exact `NeedConfig::validate` the runtime
                // uses admits or refuses the candidate before anything is
                // enqueued.
                let expected = self
                    .runtime
                    .needs_revision()
                    .checked_add(1)
                    .ok_or_else(|| runtime_error(RuntimeError::Overflow))?;
                if revision != expected {
                    return Err(BackendError::new(
                        "TUNING_REVISION_CONFLICT",
                        "Tuning revision changed; fetch a fresh snapshot",
                    ));
                }
                let mut needs = self.runtime.config().needs.clone();
                for (name, value) in &changes {
                    tuning::apply_change(&mut needs, name, *value).map_err(tuning_error)?;
                }
                needs.validate().map_err(|_| {
                    BackendError::new(
                        "RUNTIME_INVALID_CONFIG",
                        "Runtime configuration was rejected",
                    )
                })?;
                let command = Command::new(
                    &command_id,
                    &self.runtime,
                    CommandPayload::SetNeeds {
                        revision,
                        config: needs,
                    },
                );
                self.runtime.enqueue(command).map_err(runtime_error)?;
            }
            Control::Reset {
                seed,
                population,
                kind,
            } => {
                let count = population.unwrap_or(self.runtime.scenario().world.people().len());
                if !self.runtime.scenario().laboratory {
                    // A custom scenario is never replaced by a built-in fixture.
                    if population.is_some()
                        || kind.is_some_and(|kind| kind != self.runtime.scenario().laboratory_kind)
                    {
                        return Err(runtime_error(RuntimeError::InvalidScenario));
                    }
                    self.runtime.reset(u64::from(seed)).map_err(runtime_error)?;
                    self.laboratory_map = if self.imported_map {
                        self.laboratory_map.clone()
                    } else {
                        None
                    };
                    // A reset starts a new epoch: the series it recorded for the
                    // previous one is cleared, never carried across. The anchor
                    // ring and the cached grids are cleared with it.
                    self.clear_derived_state()?;
                    return Ok(());
                }
                self.runtime
                    .validate_laboratory_population(count)
                    .map_err(runtime_error)?;
                self.check_authored_people(count)?;
                let target = kind.unwrap_or(self.runtime.scenario().laboratory_kind);
                // Prepare the addon before the reset: failure cannot half-apply a
                // control.
                let map = if self.imported_map {
                    self.laboratory_map.clone()
                } else {
                    Some(generate_map(target, u64::from(seed), count).map_err(|_| {
                        BackendError::new(
                            "LAB_MAP_ERROR",
                            "Laboratory geometry could not be constructed",
                        )
                    })?)
                };
                // The connected FDE-15 form is only meaningful when its map
                // declares the three faction facilities at the fixture's
                // logical places; refuse a mismatched map before any reset.
                if target.is_fde15_family() {
                    let map = map.as_ref().ok_or_else(|| {
                        BackendError::new(
                            "LAB_MAP_MISMATCH",
                            "Connected FDE-15 needs its declared map",
                        )
                    })?;
                    if !is_connected_fde15_map(target, map) {
                        return Err(BackendError::new(
                            "LAB_MAP_MISMATCH",
                            "FDE-15 map must declare its generator, market and court at the fixture places",
                        ));
                    }
                }
                // A spatial laboratory keeps its host space and a logical-only
                // one stays logical-only, except that the connected FDE-15 kind
                // is spatial by definition: switching to it always derives the
                // space from the same map that will be displayed. The runtime,
                // not this host, validates the selected kind's own place rules,
                // and it owns the epoch, the profiler window and the limits.
                let space = if target.is_fde15_family()
                    || self.runtime.scenario().laboratory_space.is_some()
                {
                    Some(Self::space_for_map(map.as_ref().ok_or_else(|| {
                        BackendError::new(
                            "LAB_MAP_ERROR",
                            "Spatial laboratory needs its declared map",
                        )
                    })?))
                } else {
                    None
                };
                if target == self.runtime.scenario().laboratory_kind {
                    // A same-kind reset keeps its exact previous behaviour.
                    match (population, space) {
                        (Some(population), Some(space)) => self
                            .runtime
                            .reset_laboratory_with_space(u64::from(seed), population, space),
                        (Some(population), None) => {
                            self.runtime.reset_laboratory(u64::from(seed), population)
                        }
                        (None, Some(space)) => {
                            self.runtime
                                .reset_laboratory_with_space(u64::from(seed), count, space)
                        }
                        (None, None) => self.runtime.reset(u64::from(seed)),
                    }
                    .map_err(runtime_error)?;
                } else {
                    // The runtime owns the kind swap so the epoch continues
                    // instead of restarting in a fresh Runtime.
                    self.runtime
                        .reset_laboratory_kind(target, u64::from(seed), count, space)
                        .map_err(runtime_error)?;
                }
                self.laboratory_map = map;
                // Same elapsed time, new epoch: the retained series restarts.
                self.clear_derived_state()?;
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
            }
            Control::ProfilerReset => self.runtime.reset_profiler(),
        }
        Ok(())
    }
    fn pump(&mut self) -> Result<bool, BackendError> {
        let Self {
            runtime,
            metrics,
            positions,
            history,
            laboratory_map,
            local_maps,
            archive,
            world_archive,
            ..
        } = self;
        let cache = local_maps.get_mut().map_err(|_| Self::cache_error())?;
        let mut previous = positions.last().cloned();
        let step_result = runtime
            .pump_tick_observed(&mut |world| {
                metrics.push(MetricSample::from_world(world));
                if let Some(map) = laboratory_map.as_ref() {
                    let sample =
                        LocalPositionTick::from_world(world, map, cache, previous.as_ref());
                    previous = Some(sample.clone());
                    history.push(&sample);
                    positions.push(sample);
                }
            })
            .map_err(runtime_error)?;
        if let Some(step) = step_result {
            if let Some(sealed) = step.sealed {
                archive.append(sealed);
            }
            if let Some(folded) = step.folded {
                world_archive.append(folded);
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }
    /// Read-only export of the causal log (D1): the runtime's own events, and
    /// with retention the sealed segments the host archive still holds before
    /// them. The snapshot window is only the newest 256.
    fn event_log(&self) -> Option<crate::EventLog<'_>> {
        Some(crate::EventLog {
            tick: self.runtime.world().tick().get(),
            archive: Some(&self.archive),
            window: self.runtime.events(),
        })
    }
    /// Read-only export of the bounded per-tick aggregate ring (D3).
    fn metric_log(&self) -> Option<crate::MetricLog<'_>> {
        Some(crate::MetricLog {
            tick: self.runtime.world().tick().get(),
            samples: self.metrics.samples(),
        })
    }
    /// Read-only derived local grid (D5a). The world map is the authority: a
    /// backend with no laboratory geometry answers `None` (501), and a region
    /// outside that map is a typed `REGION_NOT_FOUND` (404). Derivation is pure
    /// and validation runs before the grid leaves the backend.
    fn local_map(&self, region: u64) -> Result<Option<LocalMapExport>, BackendError> {
        let Some(map) = self.laboratory_map.as_ref() else {
            return Ok(None);
        };
        let count = u64::from(map.width) * u64::from(map.height);
        if region == 0 || region > count {
            return Err(BackendError::new(
                "REGION_NOT_FOUND",
                "The laboratory map records no such region",
            ));
        }
        let local = {
            let mut cache = self.local_maps.lock().map_err(|_| Self::cache_error())?;
            cache.get(region, |region| LocalMap::generate(map, region))
        }
        .map_err(|error| match error {
            // A declared quadrant beyond the local tile budget is a capability
            // this backend lacks (501), not a malformed request.
            LocalMapError::Unsupported => BackendError::new(
                "LOCAL_MAP_UNAVAILABLE",
                "The declared quadrant exceeds the local tile budget",
            ),
            _ => BackendError::new(
                "LOCAL_MAP_ERROR",
                "Local tile geometry could not be derived from the laboratory map",
            ),
        })?;
        local.validate(map).map_err(|_| {
            BackendError::new(
                "LOCAL_MAP_ERROR",
                "Derived local tile geometry failed validation",
            )
        })?;
        Ok(Some(LocalMapExport {
            epoch: self.runtime.epoch(),
            local_map: (*local).clone(),
        }))
    }
    /// Read-only derived local anchors and presentation paths (D5b). The world
    /// map is the authority: no laboratory geometry answers `None` (501), a
    /// region outside that map is `404`, and a declared quadrant beyond the
    /// local tile budget is `501`. A tick outside the answerable range is `Some`
    /// with `positions: None` and a `reason`, never an invented empty list.
    fn local_positions(
        &self,
        region: u64,
        tick: Option<u64>,
    ) -> Result<Option<LocalPositionsExport>, BackendError> {
        self.local_positions_inner(region, tick, false)
    }
}

impl RuntimeBackend {
    /// Chooses where the host archive keeps sealed segments and how much. It
    /// is a startup choice: it is refused once anything has been sealed.
    pub fn with_event_archive(
        mut self,
        config: crate::ArchiveConfig,
    ) -> Result<Self, BackendError> {
        if self.archive.sealed_events() != 0 {
            return Err(BackendError::new(
                "EVENT_ARCHIVE_ERROR",
                "The archive is configured before anything is sealed",
            ));
        }
        self.archive = crate::EventArchive::open(config)?;
        Ok(self)
    }

    /// Chooses where the host keeps the rows folded out of the World and how
    /// much. A startup choice: it is refused once anything has been folded.
    pub fn with_world_archive(
        mut self,
        config: crate::WorldArchiveConfig,
    ) -> Result<Self, BackendError> {
        if self.world_archive.last().is_some() {
            return Err(BackendError::new(
                "WORLD_ARCHIVE_ERROR",
                "The world archive is configured before anything is folded",
            ));
        }
        self.world_archive = crate::WorldArchive::open(config)?;
        Ok(self)
    }

    /// The host archive of folded World segments.
    pub fn world_archive(&self) -> &crate::WorldArchive {
        &self.world_archive
    }

    /// The host archive of sealed event segments.
    pub fn event_archive(&self) -> &crate::EventArchive {
        &self.archive
    }

    /// Test-only hook: answer a tick through the anchor history even when the
    /// 64-tick ring also holds it. The oracle compares both derivations for the
    /// same tick; it is hidden from the documented transport and never used by
    /// the live route.
    #[doc(hidden)]
    pub fn local_positions_from_history(
        &self,
        region: u64,
        tick: u64,
    ) -> Result<Option<LocalPositionsExport>, BackendError> {
        self.local_positions_inner(region, Some(tick), true)
    }

    /// Test-only hook: bytes the compact anchor history currently retains. It
    /// counts the history's own buffers, never the World or the ring.
    #[doc(hidden)]
    pub fn local_position_history_bytes(&self) -> Option<usize> {
        self.laboratory_map.as_ref()?;
        Some(self.history.retained_bytes())
    }

    fn local_positions_inner(
        &self,
        region: u64,
        tick: Option<u64>,
        force_history: bool,
    ) -> Result<Option<LocalPositionsExport>, BackendError> {
        let Some(map) = self.laboratory_map.as_ref() else {
            return Ok(None);
        };
        let count = u64::from(map.width) * u64::from(map.height);
        if region == 0 || region > count {
            return Err(BackendError::new(
                "REGION_NOT_FOUND",
                "The laboratory map records no such region",
            ));
        }
        // Validate that this region's grid is derivable for the same reason the
        // D5a route does: an unsupported quadrant is a missing capability (501).
        // A cached grid is reused; a hit is identical to a regeneration. The
        // grid itself is needed only by a history read, which derives its paths.
        let local = {
            let mut cache = self.local_maps.lock().map_err(|_| Self::cache_error())?;
            cache
                .get(region, |region| LocalMap::generate(map, region))
                .map_err(|error| match error {
                    LocalMapError::Unsupported => BackendError::new(
                        "LOCAL_MAP_UNAVAILABLE",
                        "The declared quadrant exceeds the local tile budget",
                    ),
                    _ => BackendError::new(
                        "LOCAL_POSITION_ERROR",
                        "Local positions could not be derived from the laboratory map",
                    ),
                })?
        };
        let tick = tick.unwrap_or(self.runtime.world().tick().get());
        let retained = self.history.retained();
        let mut source = None;
        let mut reason = None;
        let positions = if !force_history && let Some(sample) = self.positions.sample(tick) {
            // A tick in the ring is served from it exactly as before, with the
            // path that was derived when it was committed.
            source = Some("ring");
            Some(sample.region_view(region))
        } else if let Some(view) = self.history.region_view(tick, region, &local) {
            source = Some("history");
            Some(view)
        } else {
            reason = Some(if retained.is_some_and(|(_, newest)| tick > newest) {
                "future_tick"
            } else {
                "not_retained"
            });
            None
        };
        Ok(Some(LocalPositionsExport {
            epoch: self.runtime.epoch(),
            tick,
            retained,
            positions,
            source,
            reason,
        }))
    }
}

fn serialization_error() -> BackendError {
    BackendError::new(
        "RUNTIME_SERIALIZATION",
        "Runtime export could not be serialized",
    )
}
fn tuning_error(error: tuning::TuningError) -> BackendError {
    let (code, message) = match error {
        tuning::TuningError::UnknownParameter => {
            ("TUNING_UNKNOWN_PARAMETER", "Unknown tuning parameter")
        }
        tuning::TuningError::OutOfRange => (
            "TUNING_OUT_OF_RANGE",
            "Tuning value is outside its advertised range",
        ),
    };
    BackendError::new(code, message)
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
        RuntimeError::BudgetTooSmall { .. } => (
            "RUNTIME_BUDGET_TOO_SMALL",
            "The requested event budget cannot hold one tick of this scenario",
        ),
        RuntimeError::Overflow => (
            "RUNTIME_OVERFLOW",
            "Runtime checked arithmetic limit was reached",
        ),
        RuntimeError::InvalidSnapshot => {
            ("RUNTIME_INVALID_SNAPSHOT", "Runtime snapshot was rejected")
        }
        RuntimeError::UnsupportedPipeline(_) => (
            "RUNTIME_UNSUPPORTED_PIPELINE",
            "The requested tick mode is not available in this build",
        ),
        RuntimeError::Serialization(_) => return serialization_error(),
        RuntimeError::World(_) => (
            "RUNTIME_DOMAIN_REJECTED",
            "Runtime rejected a domain operation",
        ),
    };
    BackendError::new(code, message)
}
