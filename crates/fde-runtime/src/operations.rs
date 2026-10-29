//! Host-resolved aggregate operation inputs and their scheduled application
//! (plan §3.B step 7).
//!
//! Core makes no operation time-driven by itself: `World::execute_operation`
//! pays costs and occupies people and assets at the tick it is called, and
//! `World::cancel_operation` interrupts a receipt at the tick it is called.
//! Which template, who staffs it, which accounts pay and whether it should run
//! at all is world policy, so the runtime schedules only what the host has
//! already resolved and declared due. Each item fires exactly once, after
//! activities and journeys progress and before step-8 justice, as the same core
//! call an immediate command would make.
use fde_core::world::{OperationRequest, World, WorldError};
use fde_types::Tick;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    Canonical, CommandPayload, CommandStatus, EventSpec, ReasonCode, RuntimeError, changes,
    command_reason, emit, is_fatal_runtime, same_tick_command_causes,
};

/// Event input IDs the scheduler derives (`operation:<kind>:<id>:<tick>`). A
/// host input may not claim them, so scheduled work cannot be pre-empted or
/// confused with a host input in the audit trail.
pub(crate) const RESERVED_PREFIX: &str = "operation:";

/// One host-resolved operation request or cancellation. The core still
/// validates every call against its own domain invariants (authority,
/// capability, occupancy, funds, schedule slots).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationInput {
    pub input_id: String,
    /// The tick the input applies at, or the tick it was scheduled at.
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    /// Apply later: the item fires exactly once at this tick. It must be after
    /// `observed_at`, and any tick embedded in the command must equal it.
    /// Omitted, the input applies now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<Tick>,
    pub command: OperationCommand,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OperationCommand {
    /// Execute `request.count` operations of a template. `request.input_id` is
    /// the core idempotency key and `request.tick` the tick it executes at.
    Execute { request: OperationRequest },
    /// Interrupt the receipt with this 1-based sequence at the firing tick.
    Cancel { sequence: u64 },
}

impl OperationCommand {
    fn slug(&self) -> &'static str {
        match self {
            Self::Execute { .. } => "execute",
            Self::Cancel { .. } => "cancel",
        }
    }

    /// Ticks the command carries itself; a scheduled item needs them equal to
    /// its due tick, since core requires them to equal the World tick.
    fn embedded_ticks(&self) -> Vec<Tick> {
        match self {
            Self::Execute { request } => vec![request.tick],
            Self::Cancel { .. } => vec![],
        }
    }

    fn apply(&self, world: &mut World, tick: Tick) -> Result<Value, RuntimeError> {
        Ok(match self {
            Self::Execute { request } => {
                serde_json::to_value(world.execute_operation(request.clone())?)?
            }
            Self::Cancel { sequence } => {
                serde_json::to_value(world.cancel_operation(*sequence, tick)?)?
            }
        })
    }
}

/// A scheduled item and the event that created the obligation. The cause is the
/// canonical cursor: it is replay-checked and leaves state when the item fires.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct PendingOperation {
    pub due: Tick,
    pub cause: u64,
    pub input: OperationInput,
}

/// Apply (or schedule) one host command on a candidate `world`. Returns the
/// receipt and, when the input was newly scheduled, its due tick. An exact
/// retry of an already applied input is a no-op; a different input under the
/// same ID is a conflict. Nothing is mutated on error.
pub(crate) fn apply_host(
    world: &mut World,
    c: &Canonical,
    index: usize,
    input: &OperationInput,
) -> Result<(Value, Option<Tick>), RuntimeError> {
    if input.input_id.trim().is_empty()
        || input.input_id.len() > 128
        || input.input_id.starts_with(RESERVED_PREFIX)
        || input.source.trim().is_empty()
        || input.proof.trim().is_empty()
    {
        return Err(RuntimeError::InvalidCommand);
    }
    let previous = c.inputs[..index]
        .iter()
        .find_map(|record| match &record.command.payload {
            CommandPayload::Operation { input: earlier }
                if record.outcome.status == CommandStatus::Applied
                    && earlier.input_id == input.input_id =>
            {
                Some(earlier)
            }
            _ => None,
        });
    if let Some(earlier) = previous {
        return if earlier == input {
            Ok((serde_json::json!({ "replayed": true }), None))
        } else {
            Err(RuntimeError::World(WorldError::ConflictingInput))
        };
    }
    if input.observed_at != world.tick() {
        return Err(RuntimeError::InvalidCommand);
    }
    if let Some(due) = input.due {
        if due <= world.tick()
            || due.get() > c.config.max_ticks
            || input
                .command
                .embedded_ticks()
                .iter()
                .any(|tick| *tick != due)
        {
            return Err(RuntimeError::InvalidCommand);
        }
        if c.operation_pending.len() >= c.config.max_pending {
            return Err(RuntimeError::LimitExceeded);
        }
        return Ok((serde_json::json!({ "scheduled_for": due }), Some(due)));
    }
    let tick = world.tick();
    let result = input.command.apply(world, tick)?;
    Ok((result, None))
}

/// Record a newly applied scheduling input with its creating event as cause.
pub(crate) fn track(c: &mut Canonical, payload: &CommandPayload, due: Tick, cause: u64) {
    if let CommandPayload::Operation { input } = payload {
        c.operation_pending.insert(
            input.input_id.clone(),
            PendingOperation {
                due,
                cause,
                input: input.clone(),
            },
        );
    }
}

/// Items firing at `tick`, for the existing `scheduled_work` profiler phase.
pub(crate) fn due_count(c: &Canonical, tick: Tick) -> u64 {
    c.operation_pending
        .values()
        .filter(|pending| pending.due <= tick)
        .count() as u64
}

/// Fire every item due at `tick`, in stable input-ID order, each exactly once.
/// A domain refusal is an audited rejection without effects.
pub(crate) fn run_due(c: &mut Canonical, tick: Tick) -> Result<(), RuntimeError> {
    let due: Vec<String> = c
        .operation_pending
        .iter()
        .filter(|(_, pending)| pending.due <= tick)
        .map(|(id, _)| id.clone())
        .collect();
    for id in due {
        let pending = c
            .operation_pending
            .remove(&id)
            .ok_or(RuntimeError::InvalidSnapshot)?;
        fire(c, &id, &pending, tick)?;
    }
    Ok(())
}

fn fire(
    c: &mut Canonical,
    id: &str,
    pending: &PendingOperation,
    tick: Tick,
) -> Result<(), RuntimeError> {
    let slug = pending.input.command.slug();
    let input_id = format!("{RESERVED_PREFIX}{slug}:{id}:{}", tick.get());
    let before = serde_json::to_value(&c.world)?;
    let mut world = c.world.clone();
    let result = pending
        .input
        .command
        .apply(&mut world, tick)
        .and_then(|value| {
            world.validate()?;
            Ok(value)
        });
    let (outcome, reason, effects, detail) = match result {
        Ok(value) => {
            let effects = changes("", &before, &serde_json::to_value(&world)?);
            c.world = world;
            ("applied", ReasonCode::Applied, effects, value)
        }
        Err(error) if is_fatal_runtime(&error) => return Err(error),
        Err(error) => (
            "rejected",
            command_reason(&error),
            vec![],
            serde_json::json!({ "error": format!("{error:?}") }),
        ),
    };
    let mut causes = same_tick_command_causes(c, tick);
    causes.push(pending.cause);
    let kind = format!("operation_{slug}_{outcome}");
    emit(
        c,
        EventSpec {
            kind: &kind,
            actor: None,
            causes,
            rule: "world.operation.v1",
            inputs: serde_json::json!({
                "schedule_id": id,
                "input_id": input_id,
                "due": pending.due,
                "result": detail,
            }),
            effects,
            reason,
            message: format!("Scheduled operation {slug} {id}"),
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fde_core::{economy::EconomyError, people::PeopleError};

    /// Core arithmetic failures arrive wrapped in `WorldError`; a scheduled
    /// operation hitting one must discard the tick, not be consumed as a
    /// rejection.
    #[test]
    fn wrapped_arithmetic_and_integrity_failures_are_fatal_for_scheduled_operations() {
        for fatal in [
            WorldError::Overflow,
            WorldError::Economy(EconomyError::Overflow),
            WorldError::People(PeopleError::ArithmeticOverflow),
            WorldError::InvalidReceipt,
            WorldError::InvalidReservation,
        ] {
            assert!(is_fatal_runtime(&RuntimeError::World(fatal)));
        }
        assert!(is_fatal_runtime(&RuntimeError::Overflow));
        for refusal in [
            WorldError::InfeasibleAction,
            WorldError::Busy,
            WorldError::InvalidReference,
            WorldError::ConflictingInput,
        ] {
            assert!(!is_fatal_runtime(&RuntimeError::World(refusal)));
        }
    }

    /// A serialization failure while auditing cannot be a domain refusal.
    #[test]
    fn serialization_failures_are_fatal() {
        assert!(is_fatal_runtime(&RuntimeError::Serialization("eof".into())));
    }
}
