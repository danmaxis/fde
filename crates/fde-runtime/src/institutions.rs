//! Host-resolved governance, succession and institutional lifecycle inputs and
//! their scheduled application (plan §3.B step 8).
//!
//! Core makes no institutional change time-driven by itself: formation, split,
//! merge, dissolution and a member's departure (which runs office succession,
//! co-holder or temporary cover, and vacancy) all resolve synchronously inside
//! the core call that carries them. Who is authorized, which votes were cast,
//! who leads and whether the change should happen at all is world policy, so
//! the runtime schedules only what the host has already resolved and declared
//! due. Each item fires exactly once in step 8, after due justice work and in
//! stable input-ID order, as the same core call an immediate command would
//! make. Internal groups and strategic conflicts use their existing composed
//! World APIs; request and nested commitment ticks remain explicit host input.
//! `Organization::succession*` is not exposed by `World`; office
//! succession is reached through `World::record_departure`, the one succession
//! path that is not already driven by a status observation.
use fde_core::justice::OpenConflictRequest;
use fde_core::world::{
    DepartureInput, DowngradeGroup, InternalGroupFormationRequest, JoinInput, LifecycleRequest,
    OrganizationSplitRequest, ResolveStrategicConflict, SplitHoldings, World, WorldError,
};
use fde_types::{OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    Canonical, CommandPayload, CommandStatus, EventSpec, ReasonCode, RuntimeError, changes,
    command_reason, emit, is_fatal_runtime, same_tick_command_causes,
};

/// Event and departure input IDs the scheduler derives
/// (`institution:<kind>:<id>:<tick>`). A scheduled departure shares the core
/// departure journal with host inputs, so a host input may not claim them and
/// pre-empt scheduled work.
pub(crate) const RESERVED_PREFIX: &str = "institution:";

/// One host-resolved institutional change. Authority, authorization, votes and
/// leadership are world policy, resolved by the host; the core still validates
/// every call against its own domain invariants.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstitutionInput {
    pub input_id: String,
    /// The tick the input applies at, or the tick it was scheduled at.
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    /// Apply later: the item fires exactly once at this tick. It must be after
    /// `observed_at`, and every tick embedded in the command (requests and
    /// their authorizations) must equal it. Omitted, the input applies now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<Tick>,
    pub command: InstitutionCommand,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InstitutionCommand {
    Merge {
        request: LifecycleRequest,
    },
    Dissolve {
        request: LifecycleRequest,
    },
    Split {
        request: OrganizationSplitRequest,
        holdings: SplitHoldings,
    },
    /// Opt-in split attempt: an InternalOnly/Fixed source or insufficient
    /// support records a denied (or downgraded) receipt instead of failing.
    AttemptSplit {
        request: OrganizationSplitRequest,
        holdings: SplitHoldings,
        downgrade: Option<DowngradeGroup>,
    },
    Form {
        request: OrganizationSplitRequest,
        holdings: SplitHoldings,
        charter: String,
    },
    CreateInternalGroup {
        request: InternalGroupFormationRequest,
    },
    OpenStrategicConflict {
        request: OpenConflictRequest,
    },
    ResolveStrategicConflict {
        request: ResolveStrategicConflict,
    },
    /// A member leaves an organization; held offices go through succession,
    /// co-holder or temporary cover, or become vacant. The departure input ID,
    /// tick, source and proof come from the enclosing input.
    Depart {
        subject: PersonId,
        organization: OrganizationId,
    },
    /// A living person with no organization joins one. Who may join what is
    /// resolved by the host. The joining input ID, tick, source and proof
    /// come from the enclosing input.
    Join {
        subject: PersonId,
        organization: OrganizationId,
    },
}

impl InstitutionCommand {
    fn slug(&self) -> &'static str {
        match self {
            Self::Merge { .. } => "merge",
            Self::Dissolve { .. } => "dissolve",
            Self::Split { .. } => "split",
            Self::AttemptSplit { .. } => "attempt_split",
            Self::Form { .. } => "form",
            Self::CreateInternalGroup { .. } => "create_internal_group",
            Self::OpenStrategicConflict { .. } => "open_strategic_conflict",
            Self::ResolveStrategicConflict { .. } => "resolve_strategic_conflict",
            Self::Depart { .. } => "depart",
            Self::Join { .. } => "join",
        }
    }

    /// Ticks the command carries itself; a scheduled item needs them equal to
    /// its due tick, since core requires them to equal the World tick.
    fn embedded_ticks(&self) -> Vec<Tick> {
        match self {
            Self::Merge { request } | Self::Dissolve { request } => vec![
                request.tick,
                request.source_authorization.tick,
                request.successor_authorization.tick,
            ],
            Self::Split { request, .. }
            | Self::AttemptSplit { request, .. }
            | Self::Form { request, .. } => vec![request.tick, request.authorization.tick],
            Self::CreateInternalGroup { request } => {
                vec![request.tick, request.authorization.tick]
            }
            Self::OpenStrategicConflict { request } => vec![request.tick],
            Self::ResolveStrategicConflict { request } => {
                let mut ticks = vec![request.tick];
                for commitment in [&request.first, &request.second] {
                    if let Some(operation) = &commitment.operation {
                        ticks.push(operation.tick);
                    }
                }
                ticks
            }
            Self::Depart { .. } | Self::Join { .. } => vec![],
        }
    }

    fn apply(
        &self,
        world: &mut World,
        input_id: &str,
        tick: Tick,
        source: &str,
        proof: &str,
    ) -> Result<Value, RuntimeError> {
        Ok(match self {
            Self::Merge { request } => {
                world.merge_organizations(request.clone())?;
                Value::Bool(true)
            }
            Self::Dissolve { request } => {
                world.dissolve_organization(request.clone())?;
                Value::Bool(true)
            }
            Self::Split { request, holdings } => serde_json::to_value(
                world.split_organization_with_holdings(request.clone(), holdings.clone())?,
            )?,
            Self::AttemptSplit {
                request,
                holdings,
                downgrade,
            } => serde_json::to_value(world.attempt_split(
                request.clone(),
                holdings.clone(),
                downgrade.clone(),
            )?)?,
            Self::Form {
                request,
                holdings,
                charter,
            } => serde_json::to_value(world.form_organization(
                request.clone(),
                holdings.clone(),
                charter.clone(),
            )?)?,
            Self::CreateInternalGroup { request } => {
                serde_json::to_value(world.create_internal_group(request.clone())?)?
            }
            Self::OpenStrategicConflict { request } => {
                world.open_strategic_conflict(request.clone())?;
                Value::Bool(true)
            }
            Self::ResolveStrategicConflict { request } => {
                serde_json::to_value(world.resolve_strategic_conflict(request.clone())?)?
            }
            Self::Depart {
                subject,
                organization,
            } => serde_json::to_value(world.record_departure(DepartureInput {
                input_id: input_id.into(),
                subject: *subject,
                organization: *organization,
                observed_at: tick,
                source: source.into(),
                proof: proof.into(),
            })?)?,
            Self::Join {
                subject,
                organization,
            } => serde_json::to_value(world.record_joining(JoinInput {
                input_id: input_id.into(),
                subject: *subject,
                organization: *organization,
                observed_at: tick,
                source: source.into(),
                proof: proof.into(),
                loyalty: None,
            })?)?,
        })
    }
}

/// A scheduled item and the event that created the obligation. The cause is the
/// canonical cursor: it is replay-checked and leaves state when the item fires.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct PendingInstitution {
    pub due: Tick,
    pub cause: u64,
    pub input: InstitutionInput,
}

/// Apply (or schedule) one host command on a candidate `world`. Returns the
/// receipt and, when the input was newly scheduled, its due tick. An exact
/// retry of an already applied input is a no-op; a different input under the
/// same ID is a conflict. Nothing is mutated on error.
pub(crate) fn apply_host(
    world: &mut World,
    c: &Canonical,
    index: usize,
    input: &InstitutionInput,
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
            CommandPayload::Institution { input: earlier }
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
        if c.institution_pending.len() >= c.config.max_pending {
            return Err(RuntimeError::LimitExceeded);
        }
        return Ok((serde_json::json!({ "scheduled_for": due }), Some(due)));
    }
    let tick = world.tick();
    let result = input
        .command
        .apply(world, &input.input_id, tick, &input.source, &input.proof)?;
    Ok((result, None))
}

/// Record a newly applied scheduling input with its creating event as cause.
pub(crate) fn track(c: &mut Canonical, payload: &CommandPayload, due: Tick, cause: u64) {
    if let CommandPayload::Institution { input } = payload {
        c.institution_pending.insert(
            input.input_id.clone(),
            PendingInstitution {
                due,
                cause,
                input: input.clone(),
            },
        );
    }
}

/// Items firing at `tick`, for the existing `scheduled_work` profiler phase.
pub(crate) fn due_count(c: &Canonical, tick: Tick) -> u64 {
    c.institution_pending
        .values()
        .filter(|pending| pending.due <= tick)
        .count() as u64
}

/// Fire every item due at `tick`, in stable input-ID order, each exactly once.
/// A domain refusal is an audited rejection without effects.
pub(crate) fn run_due(c: &mut Canonical, tick: Tick) -> Result<(), RuntimeError> {
    let due: Vec<String> = c
        .institution_pending
        .iter()
        .filter(|(_, pending)| pending.due <= tick)
        .map(|(id, _)| id.clone())
        .collect();
    for id in due {
        let pending = c
            .institution_pending
            .remove(&id)
            .ok_or(RuntimeError::InvalidSnapshot)?;
        fire(c, &id, &pending, tick)?;
    }
    Ok(())
}

fn fire(
    c: &mut Canonical,
    id: &str,
    pending: &PendingInstitution,
    tick: Tick,
) -> Result<(), RuntimeError> {
    let slug = pending.input.command.slug();
    let input_id = format!("{RESERVED_PREFIX}{slug}:{id}:{}", tick.get());
    let before = serde_json::to_value(&c.world)?;
    let mut world = c.world.clone();
    let result = pending
        .input
        .command
        .apply(
            &mut world,
            &input_id,
            tick,
            &pending.input.source,
            &pending.input.proof,
        )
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
    let kind = format!("institution_{slug}_{outcome}");
    emit(
        c,
        EventSpec {
            kind: &kind,
            actor: None,
            causes,
            rule: "world.institution.v1",
            inputs: serde_json::json!({
                "schedule_id": id,
                "input_id": input_id,
                "due": pending.due,
                "result": detail,
            }),
            effects,
            reason,
            message: format!("Scheduled institution {slug} {id}"),
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fde_core::{economy::EconomyError, people::PeopleError};

    /// Core arithmetic and integrity failures arrive wrapped in `WorldError`;
    /// a scheduled institutional change hitting one must discard the tick, not
    /// be consumed as a rejection.
    #[test]
    fn wrapped_arithmetic_and_integrity_failures_are_fatal_for_scheduled_institutions() {
        for fatal in [
            WorldError::Overflow,
            WorldError::Economy(EconomyError::Overflow),
            WorldError::People(PeopleError::ArithmeticOverflow),
            WorldError::InvalidInstitutions,
            WorldError::InvalidJustice,
        ] {
            assert!(is_fatal_runtime(&RuntimeError::World(fatal)));
        }
        assert!(is_fatal_runtime(&RuntimeError::Overflow));
        for refusal in [
            WorldError::InvalidReference,
            WorldError::ConflictingInput,
            WorldError::Institution("refused".into()),
        ] {
            assert!(!is_fatal_runtime(&RuntimeError::World(refusal)));
        }
    }
}
