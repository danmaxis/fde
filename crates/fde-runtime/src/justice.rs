//! Host-resolved justice inputs and their scheduled application (plan step 8).
//!
//! Core makes no justice work time-driven by itself: custody, death, release,
//! suspension, cover, guilt and innocence all resolve synchronously inside the
//! core call that carries the fact, case deadlines cannot be set through
//! `World`, and order expiry only gates a later execution. The one thing the
//! runtime can schedule without inventing policy is therefore a justice input
//! the host has already resolved (who is accused, the evidence, the verdict and
//! the authority) and declared due at a later tick. The runtime fires each such
//! item exactly once, as the same core call an immediate command would make.
use fde_core::{
    institutions::RestorationConflictPolicy,
    justice::{CaseStage, Evidence, Finding, LegalCase, OrderAction},
    world::{
        AssignInvestigator, CurrentPosition, OrderExecutionInput, World, WorldConfirmation,
        WorldError,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    Canonical, CommandPayload, CommandStatus, EventSpec, ReasonCode, RuntimeError, changes,
    command_reason, emit, is_fatal_scheduled, same_tick_command_causes,
};

/// Input IDs the scheduler derives (`justice:<kind>:<id>:<tick>`). They share
/// the core order-input journal with host inputs, so a host input may not claim
/// them and pre-empt scheduled work.
pub(crate) const RESERVED_PREFIX: &str = "justice:";

/// One host-resolved justice fact or decision. Authority, accusation, evidence
/// and verdict are world policy, resolved by the host before it gets here; the
/// core still validates every call against its own domain invariants.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JusticeInput {
    pub input_id: String,
    /// The tick the input applies at, or the tick it was scheduled at.
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    /// Apply later: the item fires exactly once at this tick. It must be after
    /// `observed_at`. Omitted, the input applies now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<Tick>,
    pub command: JusticeCommand,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JusticeCommand {
    EnqueueCase {
        case: LegalCase,
    },
    AddEvidence {
        case_id: String,
        evidence: Evidence,
    },
    AssociateOffices {
        case_id: String,
        organization: OrganizationId,
        offices: Vec<OfficeId>,
    },
    Transition {
        case_id: String,
        to: CaseStage,
        authority: OrganizationId,
    },
    /// Put one person of the authority on one case.
    AssignInvestigator {
        input: AssignInvestigator,
    },
    RecordFinding {
        case_id: String,
        authority: OrganizationId,
        finding: Finding,
    },
    RestoreAfterAppeal {
        case_id: String,
        conflict_policy: RestorationConflictPolicy,
    },
    IssueOrder {
        issuer: OrganizationId,
        target: PersonId,
        action: OrderAction,
        jurisdiction: String,
        expiry: Option<Tick>,
    },
    /// The input ID, tick, source and proof come from the enclosing input.
    ExecuteOrder {
        order_id: u64,
        target: PersonId,
        action: OrderAction,
        executor: OrganizationId,
        confirmation: WorldConfirmation,
    },
}

impl JusticeCommand {
    fn slug(&self) -> &'static str {
        match self {
            Self::EnqueueCase { .. } => "enqueue_case",
            Self::AddEvidence { .. } => "add_evidence",
            Self::AssociateOffices { .. } => "associate_offices",
            Self::Transition { .. } => "transition",
            Self::AssignInvestigator { .. } => "assign_investigator",
            Self::RecordFinding { .. } => "record_finding",
            Self::RestoreAfterAppeal { .. } => "restore_after_appeal",
            Self::IssueOrder { .. } => "issue_order",
            Self::ExecuteOrder { .. } => "execute_order",
        }
    }

    /// The person whose custody state an executed order may change. Such a
    /// change must maintain that person's activity cause cursor.
    pub(crate) fn custody_target(&self) -> Option<PersonId> {
        match self {
            Self::ExecuteOrder { target, .. } => Some(*target),
            _ => None,
        }
    }

    fn apply(
        &self,
        world: &mut World,
        input_id: &str,
        tick: Tick,
        source: &str,
        proof: &str,
    ) -> Result<Value, WorldError> {
        Ok(match self {
            Self::EnqueueCase { case } => {
                world.enqueue_case(case.clone())?;
                Value::Bool(true)
            }
            Self::AddEvidence { case_id, evidence } => {
                world.add_case_evidence(case_id, evidence.clone())?;
                Value::Bool(true)
            }
            Self::AssociateOffices {
                case_id,
                organization,
                offices,
            } => {
                world.associate_case_offices(case_id, *organization, offices)?;
                Value::Bool(true)
            }
            Self::Transition {
                case_id,
                to,
                authority,
            } => {
                world.transition_case(case_id, *to, *authority)?;
                Value::Bool(true)
            }
            Self::AssignInvestigator { input } => {
                world.assign_investigator(input.clone())?;
                Value::Bool(true)
            }
            Self::RecordFinding {
                case_id,
                authority,
                finding,
            } => {
                world.record_case_finding(case_id, *authority, *finding)?;
                Value::Bool(true)
            }
            Self::RestoreAfterAppeal {
                case_id,
                conflict_policy,
            } => {
                world.restore_case_after_appeal(case_id, *conflict_policy)?;
                Value::Bool(true)
            }
            Self::IssueOrder {
                issuer,
                target,
                action,
                jurisdiction,
                expiry,
            } => {
                let order =
                    world.issue_legal_order(*issuer, *target, *action, jurisdiction, *expiry)?;
                serde_json::json!({ "order_id": order })
            }
            Self::ExecuteOrder {
                order_id,
                target,
                action,
                executor,
                confirmation,
            } => {
                let executed = world.execute_legal_order(
                    OrderExecutionInput {
                        input_id: input_id.into(),
                        order_id: *order_id,
                        target: *target,
                        action: *action,
                        observed_at: tick,
                        confirmation: *confirmation,
                        source: source.into(),
                        proof: proof.into(),
                    },
                    *executor,
                )?;
                serde_json::json!({ "executed": executed })
            }
        })
    }
}

/// A scheduled item and the event that created the obligation. The cause is the
/// canonical cursor: it is replay-checked and leaves state when the item fires.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct PendingJustice {
    pub due: Tick,
    pub cause: u64,
    pub input: JusticeInput,
}

/// Failures that mean the candidate state itself is invalid or arithmetic
/// failed, as opposed to a domain refusal of one input. They discard the whole
/// tick; the classification is shared with the other scheduled work.
fn is_fatal(error: &RuntimeError) -> bool {
    match error {
        RuntimeError::World(error) => is_fatal_scheduled(error),
        RuntimeError::Serialization(_) | RuntimeError::Overflow => true,
        _ => false,
    }
}

/// Apply (or schedule) one host command on a candidate `world`. Returns the
/// receipt and, when the input was newly scheduled, its due tick. An exact
/// retry of an already applied input is a no-op; a different input under the
/// same ID is a conflict. Nothing is mutated on error.
pub(crate) fn apply_host(
    world: &mut World,
    c: &Canonical,
    index: usize,
    input: &JusticeInput,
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
            CommandPayload::Justice { input: earlier }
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
        if due <= world.tick() || due.get() > c.config.max_ticks {
            return Err(RuntimeError::InvalidCommand);
        }
        if c.justice_pending.len() >= c.config.max_pending {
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
    if let CommandPayload::Justice { input } = payload {
        c.justice_pending.insert(
            input.input_id.clone(),
            PendingJustice {
                due,
                cause,
                input: input.clone(),
            },
        );
    }
}

/// Items firing at `tick`, for the existing `scheduled_work` profiler phase.
pub(crate) fn due_count(c: &Canonical, tick: Tick) -> u64 {
    c.justice_pending
        .values()
        .filter(|pending| pending.due <= tick)
        .count() as u64
}

/// Fire every item due at `tick`, in stable ID order, each exactly once. A
/// domain refusal is an audited rejection without effects.
pub(crate) fn run_due(c: &mut Canonical, tick: Tick) -> Result<(), RuntimeError> {
    let due: Vec<String> = c
        .justice_pending
        .iter()
        .filter(|(_, pending)| pending.due <= tick)
        .map(|(id, _)| id.clone())
        .collect();
    for id in due {
        let pending = c
            .justice_pending
            .remove(&id)
            .ok_or(RuntimeError::InvalidSnapshot)?;
        fire(c, &id, &pending, tick)?;
    }
    Ok(())
}

fn fire(
    c: &mut Canonical,
    id: &str,
    pending: &PendingJustice,
    tick: Tick,
) -> Result<(), RuntimeError> {
    let command = &pending.input.command;
    let (source, proof) = (&pending.input.source, &pending.input.proof);
    apply_now(
        c,
        id,
        command.slug(),
        command.custody_target(),
        &|world, input_id| command.apply(world, input_id, tick, source, proof),
        (Some(pending.cause), pending.due),
        tick,
    )
    .map(|_| ())
}

/// The regime's own justice act (a step of a prosecution it declared),
/// applied now through the same audited path as a scheduled host input.
/// Returns whether core accepted it.
pub(crate) fn apply_for_regime(
    c: &mut Canonical,
    id: &str,
    command: &JusticeCommand,
    tick: Tick,
) -> Result<bool, RuntimeError> {
    // Where the world bars it about somebody, the order stands and nobody
    // is taken to have carried it out.
    if let JusticeCommand::ExecuteOrder { target, action, .. } = command
        && crate::regime::allegiance::stops_order(c, *target, *action)
    {
        return Ok(false);
    }
    apply_now(
        c,
        id,
        command.slug(),
        command.custody_target(),
        &|world, input_id| {
            command.apply(world, input_id, tick, "runtime.regime", "runtime.regime.v1")
        },
        (None, tick),
        tick,
    )
}

/// The regime releases a person it had detained for a declared term.
pub(crate) fn release_for_regime(
    c: &mut Canonical,
    id: &str,
    person: PersonId,
    tick: Tick,
) -> Result<bool, RuntimeError> {
    leave_custody(c, id, "release", person, tick)
}

/// A person the regime holds gets out on their own. Core knows only that
/// they are no longer held; that it was an escape is the regime's record.
pub(crate) fn escape_for_regime(
    c: &mut Canonical,
    id: &str,
    person: PersonId,
    tick: Tick,
) -> Result<bool, RuntimeError> {
    leave_custody(c, id, "escape", person, tick)
}

fn leave_custody(
    c: &mut Canonical,
    id: &str,
    slug: &str,
    person: PersonId,
    tick: Tick,
) -> Result<bool, RuntimeError> {
    apply_now(
        c,
        id,
        slug,
        Some(person),
        &|world, input_id| {
            world
                .apply_status(fde_core::world::StatusObservation {
                    input_id: input_id.into(),
                    subject: person,
                    observed_at: tick,
                    change: fde_core::world::LifeChange::Released,
                    source: "runtime.regime".into(),
                    proof: "runtime.regime.v1".into(),
                })
                .and_then(|receipt| {
                    serde_json::to_value(receipt).map_err(|_| WorldError::InvalidObservation)
                })
        },
        (None, tick),
        tick,
    )
}

/// Apply one justice act at `tick` and emit its audited event. `target` is
/// the person whose custody state it may change.
fn apply_now(
    c: &mut Canonical,
    id: &str,
    slug: &str,
    target: Option<PersonId>,
    apply: &dyn Fn(&mut World, &str) -> Result<Value, WorldError>,
    (cause, due): (Option<u64>, Tick),
    tick: Tick,
) -> Result<bool, RuntimeError> {
    let input_id = format!("{RESERVED_PREFIX}{slug}:{id}:{}", tick.get());
    // Like a host status, executed custody that changes an admitted activity
    // cites that activity's cause and becomes its new cause.
    let prior = target.and_then(|person| {
        Some((
            person,
            c.action_causes.get(&person).copied()?,
            person_state(&c.world, person)?,
        ))
    });
    // Custody also interrupts a journey in transit: like a host command, the
    // change of position cites the journey's latest cause.
    let prior_travel = target.and_then(|person| {
        Some((
            c.world.current_position(person)?,
            c.travel_causes.get(&person).copied(),
        ))
    });
    let before = serde_json::to_value(&c.world)?;
    let mut world = c.world.clone();
    let result = apply(&mut world, &input_id)
        .map_err(RuntimeError::World)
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
        Err(error) if is_fatal(&error) => return Err(error),
        Err(error) => (
            "rejected",
            command_reason(&error),
            vec![],
            serde_json::json!({ "error": format!("{error:?}") }),
        ),
    };
    let transition = prior.as_ref().and_then(|(person, cause, state)| {
        (outcome == "applied" && person_state(&c.world, *person).as_ref() != Some(state))
            .then_some(*cause)
    });
    let mut causes = same_tick_command_causes(c, tick);
    causes.extend(cause);
    causes.extend(transition);
    if outcome == "applied"
        && let Some((position, cause)) = prior_travel
        && matches!(position, CurrentPosition::InTransit { .. })
        && target.is_some_and(|person| c.world.current_position(person) != Some(position))
    {
        causes.extend(cause);
    }
    causes.sort_unstable();
    causes.dedup();
    let kind = format!("justice_{slug}_{outcome}");
    let event = emit(
        c,
        EventSpec {
            kind: &kind,
            actor: None,
            causes,
            rule: "world.justice.v1",
            inputs: serde_json::json!({
                "schedule_id": id,
                "input_id": input_id,
                "due": due,
                "result": detail,
            }),
            effects,
            reason,
            message: format!("Scheduled justice {slug} {id}"),
        },
    )?;
    if let Some(person) = target {
        // Only an applied order can end the journey; a person still in transit
        // keeps the cursor, exactly like the immediate path.
        if outcome == "applied"
            && !matches!(
                c.world.current_position(person),
                Some(CurrentPosition::InTransit { .. })
            )
        {
            c.travel_causes.remove(&person);
        }
        let idle = c
            .world
            .people()
            .get(&person)
            .is_none_or(|p| p.activity.is_none() && p.suspended_activity.is_none());
        if idle {
            c.action_causes.remove(&person);
        } else if transition.is_some() {
            c.action_causes.insert(person, event);
        }
    }
    Ok(outcome == "applied")
}

/// The custody-relevant state of one person, compared before and after a
/// scheduled order to detect an activity transition.
fn person_state(world: &World, person: PersonId) -> Option<Value> {
    let p = world.people().get(&person)?;
    serde_json::to_value((&p.life, &p.legal_status, &p.activity, &p.suspended_activity)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fde_core::{economy::EconomyError, people::PeopleError};

    /// Core arithmetic failures arrive wrapped in `WorldError`; a scheduled
    /// item hitting one must discard the tick, not be consumed as rejected.
    #[test]
    fn wrapped_arithmetic_and_integrity_failures_are_fatal_for_scheduled_items() {
        for fatal in [
            WorldError::Overflow,
            WorldError::Economy(EconomyError::Overflow),
            WorldError::People(PeopleError::ArithmeticOverflow),
            WorldError::InvalidJustice,
        ] {
            assert!(is_fatal(&RuntimeError::World(fatal)));
        }
        assert!(is_fatal(&RuntimeError::Overflow));
        for refusal in [WorldError::InvalidCase, WorldError::InvalidLegalOrder] {
            assert!(!is_fatal(&RuntimeError::World(refusal)));
        }
    }
}
