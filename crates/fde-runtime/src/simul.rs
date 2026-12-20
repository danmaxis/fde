//! The decisions of people under `simul` (contract K1 and K3 of
//! `docs/simul-tick-contract.md`): everybody proposes on the frame of the
//! tick, core arbitrates in one pass in the order of the tick, and one writer
//! starts what was admitted.
//!
//! The frame is `c.world` as it stands when [`decide`] is called. Nothing
//! writes to it between the first proposal and the commit: the proposals and
//! the arbitration read it through a shared reference, and the plans handed
//! to core are built here from that arbitration and from nothing else. So a
//! plan is bound to the state it was made for by construction; core checks
//! the tick and the revision of the rules again, and counts what the plans
//! take together against that same state.
//!
//! Not here yet: share groups, a rank given by the host, floors, and the
//! rules of the regime, the planner, prices and travel (a world that
//! declares one of them is refused under `simul`).
use crate::{Canonical, EventSpec, ReasonCode, RuntimeError, changes, emit};
use fde_core::arbitration::{
    Alternative, ArbitrationError, Body, Entry, Limits, Mode, Outcome, Thing, Unit, UnitKey,
    resolve,
};
use fde_core::people::{LegalStatus, LifeState};
use fde_core::world::{ActionProposal, PlannedAction, WorldError};
use fde_types::{PersonId, Tick};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The phase of the decisions of people in the order of the tick.
const PHASE: u16 = 10;
/// The bound are asked before anybody else, as in the sequential tick.
const BOUND: u16 = 0;
const FREE: u16 = 1;
/// The rule that makes these units: an action of a person.
const RULE: u32 = 1;

/// The order in which the decisions phase asks people for their proposals.
/// Diagnosis only, off by default, never canonical: only the order of asking
/// changes; the arbitration, the order of the tick, the events and the commit
/// stay as they are.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EvaluationOrder {
    /// The configured actors in their canonical order.
    #[default]
    Normal,
    /// The configured actors in reverse order.
    Reversed,
    /// The configured actors drawn by the number given (and the tick).
    Shuffled(u64),
}

fn asking_order(
    actors: &[PersonId],
    next: Tick,
    order: EvaluationOrder,
) -> Result<Vec<PersonId>, RuntimeError> {
    match order {
        EvaluationOrder::Normal => Ok(actors.to_vec()),
        EvaluationOrder::Reversed => Ok(actors.iter().rev().copied().collect()),
        EvaluationOrder::Shuffled(number) => {
            let entities: Vec<u64> = actors.iter().map(|actor| actor.0).collect();
            let drawn = fde_core::draw::drawn_order(
                number,
                next.get(),
                fde_core::draw::domain::ORDER,
                0,
                &entities,
            )
            .map_err(|_| RuntimeError::InvalidSnapshot)?;
            Ok(drawn.into_iter().map(PersonId).collect())
        }
    }
}
/// How the units of the tick are ordered: the default, by kind of resource.
/// With no rank from the host and no share group, the draw orders them.
const MODE: Mode = Mode::ByKindOfResource;

fn arbitration_error(error: ArbitrationError) -> RuntimeError {
    match error {
        ArbitrationError::Overflow => RuntimeError::Overflow,
        ArbitrationError::OverLimit { .. } => RuntimeError::LimitExceeded,
        // Everything else is a unit this module built wrongly.
        _ => RuntimeError::InvalidSnapshot,
    }
}

/// One person's proposal with its event.
struct Proposed {
    actor: PersonId,
    /// `None` for somebody who cannot start anything in this tick.
    proposal: Option<ActionProposal>,
    event: u64,
}

fn proposal_inputs(
    c: &Canonical,
    proposal: Option<&ActionProposal>,
) -> Result<Value, RuntimeError> {
    let frame = c.world.frame();
    let mut inputs = json!({
        "frame": {"tick": frame.tick, "rules_revision": frame.rules_revision},
        "alternatives": [],
    });
    if let Some(proposal) = proposal {
        let mut alternatives = Vec::new();
        for alternative in &proposal.alternatives {
            alternatives.push(json!({
                "intent": alternative.intent,
                "score": alternative.score,
                "deferred": alternative.deferred,
                "bundle": alternative.bundle,
            }));
        }
        inputs["alternatives"] = Value::Array(alternatives);
        inputs["rejected"] = serde_json::to_value(&proposal.rejected)?;
        inputs["weights"] = serde_json::to_value(&proposal.weights)?;
    }
    Ok(inputs)
}

/// The decision phase of one tick. Gives how many people proposed.
pub(crate) fn decide(
    c: &mut Canonical,
    next: Tick,
    actors: &[PersonId],
    busy: &BTreeSet<PersonId>,
    evaluation_order: EvaluationOrder,
) -> Result<u64, RuntimeError> {
    let frame = c.world.frame();
    // 1. Everybody proposes, from the frame alone, in the order the diagnosis
    // setting asks for. Nothing is recorded yet: the events keep the canonical
    // order of the configured actors whatever the order of asking.
    enum Asked {
        Skipped(ReasonCode),
        Proposed(Option<ActionProposal>),
    }
    let mut asked = BTreeMap::new();
    for actor in asking_order(actors, next, evaluation_order)? {
        let person = &c.world.people()[&actor];
        if person.life != LifeState::Alive
            || matches!(person.legal_status, LegalStatus::Detained { .. })
            || busy.contains(&actor)
        {
            asked.insert(
                actor,
                Asked::Skipped(if busy.contains(&actor) {
                    ReasonCode::Busy
                } else {
                    ReasonCode::Ineligible
                }),
            );
            continue;
        }
        let proposal = match c.world.propose_bound_actions(actor) {
            Ok(proposal) => Some(proposal),
            // An action of theirs was cancelled in this tick.
            Err(WorldError::Busy) => None,
            Err(error) => return Err(error.into()),
        };
        asked.insert(actor, Asked::Proposed(proposal));
    }
    let mut proposed = Vec::new();
    for &actor in actors {
        match asked.remove(&actor).ok_or(RuntimeError::InvalidSnapshot)? {
            Asked::Skipped(reason) => {
                emit(
                    c,
                    EventSpec {
                        kind: "decision_skipped",
                        actor: Some(actor),
                        causes: vec![],
                        rule: "runtime.eligibility.v1",
                        inputs: Value::Null,
                        effects: vec![],
                        reason,
                        message: "Actor unavailable or already engaged this tick".into(),
                    },
                )?;
            }
            Asked::Proposed(proposal) => {
                let event = emit(
                    c,
                    EventSpec {
                        kind: "proposal",
                        actor: Some(actor),
                        causes: vec![],
                        rule: "people.proposal.v1",
                        inputs: proposal_inputs(c, proposal.as_ref())?,
                        effects: vec![],
                        reason: if proposal
                            .as_ref()
                            .is_some_and(|proposal| !proposal.alternatives.is_empty())
                        {
                            ReasonCode::Selected
                        } else {
                            ReasonCode::NoCandidate
                        },
                        message: "Core ranked the bound candidates on the frame of the tick".into(),
                    },
                )?;
                proposed.push(Proposed {
                    actor,
                    proposal,
                    event,
                });
            }
        }
    }

    // 2. Arbitration: one pass in the order of the tick, against what is
    // free on the frame.
    fn alternatives_of(
        proposed: &Proposed,
    ) -> impl Iterator<Item = &fde_core::world::ProposedAlternative> {
        proposed
            .proposal
            .iter()
            .flat_map(|proposal| &proposal.alternatives)
    }
    let mut start = BTreeMap::<Thing, u64>::new();
    let mut entries = Vec::new();
    for one in &proposed {
        let mut alternatives = Vec::new();
        for alternative in alternatives_of(one) {
            let bundle = &alternative.bundle;
            let things = bundle
                .claims
                .iter()
                .map(|claim| &claim.thing)
                .chain(bundle.pools.iter().flat_map(|pool| &pool.candidates));
            for thing in things {
                if !start.contains_key(thing) {
                    start.insert(thing.clone(), c.world.free_of(thing)?);
                }
            }
            alternatives.push(Alternative {
                bundle: bundle.clone(),
                floored: vec![],
                forbids: vec![],
            });
        }
        entries.push(Entry {
            unit: Unit {
                phase: PHASE,
                subphase: if c.world.bound_employer(one.actor).is_some() {
                    BOUND
                } else {
                    FREE
                },
                follow_up: false,
                priority: vec![],
                host_rank: None,
                key: UnitKey {
                    rule: RULE,
                    origin: 0,
                    subjects: vec![one.actor.0],
                    occurrence: 0,
                },
            },
            body: Body::Proposal(alternatives),
        });
    }
    let resolution = resolve(
        MODE,
        c.seed,
        next.get(),
        &start,
        &BTreeMap::new(),
        &BTreeSet::new(),
        Limits::default(),
        &entries,
    )
    .map_err(arbitration_error)?;

    // 3. What arbitration decided, told in the order of the tick; and the
    // plans, in that order.
    let mut plans = Vec::new();
    let mut planned = Vec::new();
    for (place, &index) in resolution.order.iter().enumerate() {
        let (one, entry, outcome) = (
            &proposed[index],
            &entries[index],
            &resolution.outcomes[index],
        );
        let admitted = match outcome {
            Outcome::Admitted {
                alternative, pools, ..
            } => Some((*alternative, pools)),
            _ => None,
        };
        let event = emit(
            c,
            EventSpec {
                kind: "arbitration",
                actor: Some(one.actor),
                causes: vec![one.event],
                rule: "world.arbitration.v1",
                inputs: json!({
                    "place": place,
                    "mode": MODE,
                    "unit": entry.unit,
                    "outcome": outcome,
                }),
                effects: vec![],
                reason: if admitted.is_some() {
                    ReasonCode::Selected
                } else {
                    ReasonCode::NoCandidate
                },
                message: "Core arbitrated the proposals of the tick in one pass".into(),
            },
        )?;
        if let Some((alternative, pools)) = admitted {
            let chosen = alternatives_of(one)
                .nth(alternative)
                .ok_or(RuntimeError::InvalidSnapshot)?;
            let staff = match pools.as_slice() {
                [] => vec![],
                [pool] => pool
                    .iter()
                    .map(|thing| match thing {
                        Thing::PersonTime { person } => Ok(*person),
                        _ => Err(RuntimeError::InvalidSnapshot),
                    })
                    .collect::<Result<_, _>>()?,
                _ => return Err(RuntimeError::InvalidSnapshot),
            };
            plans.push(PlannedAction {
                intent: chosen.intent.clone(),
                deferred: chosen.deferred.clone(),
                staff,
            });
            planned.push((one.actor, one.event, event));
        }
    }

    // 4. One writer starts what was admitted, as it was admitted.
    let transitions = c.world.admit_planned_actions_recorded(frame, &plans)?;
    for ((actor, proposal, arbitration), transition) in planned.into_iter().zip(transitions) {
        let outcome = &transition.outcome;
        let mut effects = changes(
            &format!("/people/{}", actor.0),
            &serde_json::to_value(&transition.person_before)?,
            &serde_json::to_value(&transition.person_after)?,
        );
        effects.extend(changes(
            "/economy/accounts",
            &serde_json::to_value(&transition.accounts_before)?,
            &serde_json::to_value(&transition.accounts_after)?,
        ));
        let admission = emit(
            c,
            EventSpec {
                kind: if outcome.completed {
                    "action_settled"
                } else {
                    "action_started"
                },
                actor: Some(actor),
                causes: vec![proposal, arbitration],
                rule: "world.action.v1",
                inputs: json!({"outcome": outcome, "ledger": transition.ledger}),
                effects,
                reason: ReasonCode::Applied,
                message: "Actual World admission/settlement result; receipts identify real ledger movements".into(),
            },
        )?;
        if !outcome.completed {
            c.action_causes.insert(actor, admission);
        }
    }
    Ok(proposed.len() as u64)
}
