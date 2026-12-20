//! Versioned per-tick budget estimator (plan §2, review F5).
//!
//! A pure, deterministic upper bound on the events and work one tick can
//! produce, computed from a validated scenario's declared jobs and the eight
//! pipeline phases. It is never canonical state: it is derived from the world
//! and config, so it adds nothing to saves or hashes. Three limits stay
//! separate: per-tick work (this estimate), retained history
//! (`RuntimeConfig::max_events`, which must hold at least one tick) and
//! transport size (the host's, not core's). Changing any formula below
//! requires bumping `BUDGET_ESTIMATOR_VERSION`.
use fde_core::world::World;

use crate::{RuntimeConfig, RuntimeError};

/// Version of the formulas in `TickBudget::from_inputs`.
pub const BUDGET_ESTIMATOR_VERSION: u32 = 2;

/// The v1 default retention heuristic of the built-in laboratories: 240 ticks
/// of 8 events per person plus slack. It is serialized in the scenario config,
/// so it stays as the declared default value; the estimator is only the
/// validation floor under it.
pub(crate) fn laboratory_default_events(population: usize) -> Result<usize, RuntimeError> {
    population
        .checked_mul(240)
        .and_then(|n| n.checked_mul(8))
        .and_then(|n| n.checked_add(100_000))
        .ok_or(RuntimeError::InvalidScenario)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BudgetError {
    Overflow,
}

impl From<BudgetError> for RuntimeError {
    fn from(error: BudgetError) -> Self {
        match error {
            BudgetError::Overflow => Self::Overflow,
        }
    }
}

/// Declared counts the estimate depends on. All bounds are upper bounds: a
/// tick may create contracts and shipments through at most `max_pending`
/// commands, and scheduled justice items can only come from accepted commands,
/// so at most `max_commands` can ever be pending.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BudgetInputs {
    pub people: usize,
    pub actors: usize,
    pub shipments: usize,
    pub contracts: usize,
    pub production: usize,
    pub maintenance: usize,
    pub max_pending: usize,
    pub max_commands: usize,
    /// Automated actors the pipeline v2 travel phase may record (zero in v1).
    pub travel_actors: usize,
    /// Supply lanes the pipeline v2 planner examines (zero without a planner).
    pub planner_lanes: usize,
    /// Planner lanes that declare a remittance (zero without one).
    pub planner_remittances: usize,
    /// Markets the pipeline v2 price phase examines (zero without prices).
    pub price_markets: usize,
    /// Employers the pipeline v2 regime phase examines (zero without one).
    pub regime_employers: usize,
    /// Whether decisions are proposed and arbitrated (`simul`): a proposal,
    /// an arbitration and an admission an actor, where the sequential tick
    /// has a decision and an admission.
    pub simul: bool,
}

impl BudgetInputs {
    pub fn from_scenario(world: &World, config: &RuntimeConfig) -> Self {
        let economy = world.economy();
        Self {
            people: world.people().len(),
            actors: config.actors.len(),
            shipments: economy.shipments.len(),
            contracts: economy.contracts.len(),
            production: config.production.len(),
            maintenance: config.maintenance.len(),
            max_pending: config.max_pending,
            max_commands: config.max_commands,
            travel_actors: if config.travel.is_some() {
                config.actors.len()
            } else {
                0
            },
            planner_lanes: config.planner.as_ref().map_or(0, |p| p.lanes.len()),
            planner_remittances: config.planner.as_ref().map_or(0, |p| {
                p.lanes.iter().filter(|l| l.remittance.is_some()).count()
            }),
            price_markets: config.prices.as_ref().map_or(0, |p| p.markets.len()),
            regime_employers: config.regime.as_ref().map_or(0, |r| r.employers.len()),
            simul: config.pipeline == crate::Pipeline::Simul,
        }
    }
}

/// Upper bound for one pipeline phase: events it can emit and items it visits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PhaseBound {
    pub phase: &'static str,
    pub events: u64,
    pub work: u64,
}

/// Per-tick upper bound, with the phase breakdown that sums to it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TickBudget {
    pub version: u32,
    pub phases: Vec<PhaseBound>,
    pub events: u64,
    pub work: u64,
}

impl TickBudget {
    /// Formulas (events; work visits the same items, plus the scans noted):
    ///
    /// - commands: `max_pending`, one applied/rejected event each;
    /// - scheduled_work: arrivals `(shipments + max_pending)`, maintenance,
    ///   production and contract periods `2 * (contracts + max_pending)`
    ///   (a settlement and at most one failure consequence);
    /// - needs: `people`; decisions: `2 * actors` (decision + admission);
    /// - prior_activities: `actors`; prior_journeys: `people`;
    /// - justice: `max_commands`;
    /// - operation_scheduler and institution_scheduler: each scans at most
    ///   `max_pending` cursor entries; operation_institution_due processes at
    ///   most `min(2 * max_pending, max_commands)` retained due commands.
    ///   The global command limit is shared across both cursors, so a due
    ///   burst emits at most one audit event per retained command;
    /// - validation_hash_diff: no events, visits `people`.
    pub fn from_inputs(i: &BudgetInputs) -> Result<Self, BudgetError> {
        let n = |value: usize| u64::try_from(value).map_err(|_| BudgetError::Overflow);
        let add = |a: u64, b: u64| a.checked_add(b).ok_or(BudgetError::Overflow);
        let mul = |a: u64, b: u64| a.checked_mul(b).ok_or(BudgetError::Overflow);
        let (people, actors, pending) = (n(i.people)?, n(i.actors)?, n(i.max_pending)?);
        let commands = n(i.max_commands)?;
        let arrivals = add(n(i.shipments)?, pending)?;
        let contracts = mul(2, add(n(i.contracts)?, pending)?)?;
        let combined_pending = mul(2, pending)?;
        let operation_institution_due = combined_pending.min(commands);
        let scheduled = add(
            add(arrivals, contracts)?,
            add(n(i.maintenance)?, n(i.production)?)?,
        )?;
        let phase = |phase, events, work| PhaseBound {
            phase,
            events,
            work,
        };
        let phases = vec![
            phase("commands", pending, pending),
            phase("scheduled_work", scheduled, scheduled),
            phase("needs", people, people),
            phase(
                "decisions_and_admissions",
                mul(if i.simul { 3 } else { 2 }, actors)?,
                actors,
            ),
            phase("prior_activities", actors, actors),
            phase("prior_journeys", people, people),
            phase("justice", commands, commands),
            phase("operation_scheduler", 0, pending),
            phase("institution_scheduler", 0, pending),
            phase(
                "operation_institution_due",
                operation_institution_due,
                operation_institution_due,
            ),
            phase("validation_hash_diff", 0, people),
        ];
        // Pipeline v2 only, in pipeline order: after decisions and admissions,
        // before prior activities. A v1 budget keeps its exact phase list.
        let mut phases = phases;
        // Events: one destination record plus one arrival rebind per actor.
        if i.travel_actors > 0 {
            let travel = n(i.travel_actors)?;
            phases.insert(4, phase("travel_policy", mul(2, travel)?, travel));
        }
        // Pipeline v2 planner, after scheduled work: one run plus one decision
        // per lane. Inserted after travel so the travel index stays fixed.
        if i.planner_lanes > 0 {
            let lanes = n(i.planner_lanes)?;
            // A remitting lane may also land one remittance and send the next.
            let events = add(add(lanes, 1)?, mul(2, n(i.planner_remittances)?)?)?;
            phases.insert(2, phase("planner", events, lanes));
        }
        // Pipeline v2 prices, after the planner: at most one event per market.
        if i.price_markets > 0 {
            let markets = n(i.price_markets)?;
            let at = if i.planner_lanes > 0 { 3 } else { 2 };
            phases.insert(at, phase("prices", markets, markets));
        }
        // Pipeline v2 regime, after prices: per employer at most one allowance,
        // one deferral change and one of rescue, repayment or blocked.
        if i.regime_employers > 0 {
            let employers = n(i.regime_employers)?;
            let at = 2 + usize::from(i.planner_lanes > 0) + usize::from(i.price_markets > 0);
            phases.insert(at, phase("regime", mul(3, employers)?, employers));
        }
        let sum = |pick: fn(&PhaseBound) -> u64| {
            phases.iter().try_fold(0_u64, |acc, p| add(acc, pick(p)))
        };
        Ok(Self {
            version: BUDGET_ESTIMATOR_VERSION,
            events: sum(|p| p.events)?,
            work: sum(|p| p.work)?,
            phases,
        })
    }
}

/// Estimate the one-tick bound of an already-built world and config.
pub fn estimate_tick_budget(
    world: &World,
    config: &RuntimeConfig,
) -> Result<TickBudget, BudgetError> {
    TickBudget::from_inputs(&BudgetInputs::from_scenario(world, config))
}

/// Refuse a retention budget that cannot hold one declared tick. The request
/// is never enlarged; the typed error carries the required and requested sizes.
pub(crate) fn check_retention(world: &World, config: &RuntimeConfig) -> Result<(), RuntimeError> {
    let required = estimate_tick_budget(world, config)?.events;
    let available = u64::try_from(config.max_events).map_err(|_| RuntimeError::Overflow)?;
    if available < required {
        return Err(RuntimeError::BudgetTooSmall {
            required: usize::try_from(required).map_err(|_| RuntimeError::Overflow)?,
            available: config.max_events,
        });
    }
    Ok(())
}
