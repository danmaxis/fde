//! Scheduled maintenance as real, receipted resource work.
//!
//! A maintenance job is due at `first_tick + k * every`, before production in
//! the same `scheduled_work` phase. Each run consumes the declared resource
//! from the maintenance account through the core's composed, transactional
//! `World::consume_resource`: the stock is destroyed by a canonical sink ledger
//! entry, and a shortage aborts the whole core call (no effects) and becomes an
//! audited `maintenance_blocked` with a typed reason.
//!
//! Production of a covered schedule consumes availability the runtime derived
//! from the latest job of the current period: granted when that job completed,
//! denied once it was blocked or missed, never unknown after the first job.
//! Uncovered schedules keep their host-declared availability, so unknown,
//! unsupported, temporarily unavailable and denied stay distinct.
use fde_core::{
    economy::{AccountId, AccountOwner, EconomyError},
    world::{ProductionAvailability, World, WorldError},
};
use fde_types::{Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use crate::{
    Canonical, EventSpec, ProductionSchedule, ReasonCode, RuntimeError, changes, command_reason,
    emit, same_tick_command_causes,
};

/// One recurring maintenance job, due at `first_tick + k * every`. It consumes
/// `quantity` of `resource` from `account` for every production schedule it
/// covers. `by` must own `account`; it is provenance, not authentication.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaintenanceSchedule {
    pub id: String,
    pub by: AccountOwner,
    pub account: AccountId,
    /// Covered production schedule ids, sorted and unique.
    pub covers: Vec<String>,
    pub resource: ResourceId,
    pub quantity: Quantity,
    pub first_tick: u64,
    pub every: u64,
}

impl MaintenanceSchedule {
    pub(crate) fn due_at(&self, tick: u64) -> bool {
        tick >= self.first_tick && (tick - self.first_tick).is_multiple_of(self.every)
    }

    pub(crate) fn validate(&self, world: &World, production: &[ProductionSchedule]) -> bool {
        let economy = world.economy();
        !self.id.trim().is_empty()
            && self.id.trim() == self.id
            && self.first_tick > 0
            && self.every > 0
            && self.quantity > Quantity::ZERO
            && !self.covers.is_empty()
            && self.covers.windows(2).all(|pair| pair[0] < pair[1])
            && self
                .covers
                .iter()
                .all(|id| production.iter().any(|schedule| &schedule.id == id))
            && economy
                .accounts
                .get(&self.account)
                .is_some_and(|account| account.owner == self.by)
            && economy.catalogue.get(self.resource).is_some()
    }
}

/// Canonical result of the latest job of one maintenance schedule. It is the
/// only derived state the scheduler keeps; events retain the audited history.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MaintenanceJob {
    pub tick: Tick,
    pub completed: bool,
    /// The maintenance event, cited by production it enabled or blocked.
    pub event: u64,
}

/// Typed outcome fact of a blocked job. A known stock shortfall is not an
/// unknown account, a resource-policy refusal or an overflow.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum MaintenanceBlockReason {
    InsufficientStock {
        resource: ResourceId,
        needed: Quantity,
        available: Quantity,
    },
    UnknownAccount,
    UnknownResource,
    NotTransferable,
    LocationMismatch,
    InvalidQuantity,
}

/// Availability one covered production schedule consumes at `tick`, plus the
/// maintenance event that explains it (the latest job of the current period).
pub(crate) fn availability(
    c: &Canonical,
    schedule: &ProductionSchedule,
    tick: Tick,
) -> (ProductionAvailability, Vec<u64>) {
    let Some(job_schedule) = c
        .config
        .maintenance
        .iter()
        .find(|maintenance| maintenance.covers.iter().any(|id| id == &schedule.id))
    else {
        return (schedule.maintenance, Vec::new());
    };
    // Before the first job the host-declared availability still applies: the
    // runtime has not derived anything for this schedule yet.
    if tick.get() < job_schedule.first_tick {
        return (schedule.maintenance, Vec::new());
    }
    let Some(period_start) = period_start(job_schedule, tick.get()) else {
        return (ProductionAvailability::Denied, Vec::new());
    };
    match c.maintenance_jobs.get(&job_schedule.id) {
        Some(job) if job.tick.get() >= period_start => (
            if job.completed {
                ProductionAvailability::Granted
            } else {
                ProductionAvailability::Denied
            },
            vec![job.event],
        ),
        // A current period whose job never ran is a missed job: a known denial.
        _ => (ProductionAvailability::Denied, Vec::new()),
    }
}

/// First tick of the maintenance period that contains `now`.
fn period_start(schedule: &MaintenanceSchedule, now: u64) -> Option<u64> {
    let elapsed = now.checked_sub(schedule.first_tick)?;
    let period = elapsed.checked_div(schedule.every)?;
    period
        .checked_mul(schedule.every)?
        .checked_add(schedule.first_tick)
}

/// Run every due job in schedule ID order, before production.
pub(crate) fn run_due(c: &mut Canonical, tick: Tick) -> Result<(), RuntimeError> {
    let due: Vec<_> = c
        .config
        .maintenance
        .iter()
        .filter(|schedule| schedule.due_at(tick.get()))
        .filter(|schedule| !crate::is_razed(c, schedule.account))
        .cloned()
        .collect();
    for schedule in due {
        run_job(c, &schedule, tick)?;
    }
    Ok(())
}

fn run_job(
    c: &mut Canonical,
    schedule: &MaintenanceSchedule,
    tick: Tick,
) -> Result<(), RuntimeError> {
    let input_id = format!("maintenance:{}:{}", schedule.id, tick.get());
    let before = serde_json::to_value(&c.world)?;
    let (kind, reason, effects, result, completed) =
        match c
            .world
            .consume_resource(schedule.account, schedule.resource, schedule.quantity)
        {
            Ok(ledger_ids) => {
                let effects = changes("", &before, &serde_json::to_value(&c.world)?);
                (
                    "maintenance_completed",
                    ReasonCode::Applied,
                    effects,
                    serde_json::json!({
                        "outcome": "completed",
                        "ledger_ids": ledger_ids.iter().map(|id| id.0).collect::<Vec<_>>(),
                    }),
                    true,
                )
            }
            Err(error) => {
                // Only known domain refusals are audited. Arithmetic or invariant
                // failure is not a refusal: the whole candidate tick is discarded,
                // exactly like production.
                let Some(reason) = block_reason(&c.world, schedule, &error)? else {
                    return Err(RuntimeError::World(error));
                };
                let error = RuntimeError::World(error);
                let result = serde_json::json!({
                    "outcome": "blocked",
                    "reason": reason,
                });
                (
                    "maintenance_blocked",
                    command_reason(&error),
                    Vec::new(),
                    result,
                    false,
                )
            }
        };
    let causes = same_tick_command_causes(c, tick);
    let id = emit(
        c,
        EventSpec {
            kind,
            actor: None,
            causes,
            rule: "world.production.v1",
            inputs: serde_json::json!({
                "schedule_id": schedule.id,
                "input_id": input_id,
                "source": "runtime.production.v1",
                "covers": schedule.covers,
                "account": schedule.account,
                "resource": schedule.resource,
                "quantity": schedule.quantity,
                "result": result,
            }),
            effects,
            reason,
            message: format!("Scheduled maintenance {}", schedule.id),
        },
    )?;
    c.maintenance_jobs.insert(
        schedule.id.clone(),
        MaintenanceJob {
            tick,
            completed,
            event: id,
        },
    );
    Ok(())
}

/// Typed reason for a refused job, or `None` when the failure is not a domain
/// refusal. The core call already rolled back, so the reported availability is
/// the pre-job balance.
fn block_reason(
    world: &World,
    schedule: &MaintenanceSchedule,
    error: &WorldError,
) -> Result<Option<serde_json::Value>, RuntimeError> {
    let WorldError::Economy(error) = error else {
        return Ok(None);
    };
    let reason = match error {
        EconomyError::InsufficientAvailable | EconomyError::NoSupply => {
            let available = world
                .economy()
                .try_available(schedule.account, schedule.resource)
                .map_err(|_| RuntimeError::InvalidSnapshot)?;
            MaintenanceBlockReason::InsufficientStock {
                resource: schedule.resource,
                needed: schedule.quantity,
                available,
            }
        }
        EconomyError::UnknownAccount => MaintenanceBlockReason::UnknownAccount,
        EconomyError::UnknownResource => MaintenanceBlockReason::UnknownResource,
        EconomyError::NotTransferable => MaintenanceBlockReason::NotTransferable,
        EconomyError::InvalidLocation => MaintenanceBlockReason::LocationMismatch,
        EconomyError::InvalidQuantity => MaintenanceBlockReason::InvalidQuantity,
        _ => return Ok(None),
    };
    Ok(Some(serde_json::to_value(reason)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Arithmetic and invariant failures are never audited as a blocked job:
    /// `run_job` propagates them and the whole candidate tick is discarded.
    #[test]
    fn only_known_domain_refusals_become_blocked_jobs() {
        let scenario = crate::Scenario::laboratory_with_options(
            1,
            crate::LaboratoryOptions {
                population: 1,
                household_size: 0,
            },
        )
        .unwrap();
        let world = scenario.world;
        let schedule = MaintenanceSchedule {
            id: "overhaul".into(),
            by: AccountOwner::Organization(fde_types::OrganizationId(1)),
            account: AccountId(1),
            covers: vec!["generator".into()],
            resource: ResourceId(1),
            quantity: Quantity::from_scaled(1_000).unwrap(),
            first_tick: 1,
            every: 1,
        };
        for fatal in [
            WorldError::Overflow,
            WorldError::Economy(EconomyError::Overflow),
            WorldError::Economy(EconomyError::InvalidLedger),
            WorldError::InvalidEconomy,
        ] {
            assert_eq!(block_reason(&world, &schedule, &fatal).unwrap(), None);
        }
        let refusal = WorldError::Economy(EconomyError::NotTransferable);
        assert!(block_reason(&world, &schedule, &refusal).unwrap().is_some());
    }
}
