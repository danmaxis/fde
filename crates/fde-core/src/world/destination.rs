//! Stage 2 travel slice 4: the runtime's destination decision as an ordered,
//! proven input.
//!
//! The runtime owns destination policy: it scores, chooses, applies its
//! cooldown and decides when an emergency applies. Core receives the explicit
//! result (site, route and paying purse) and validates invariants only: the
//! actor is alive, not detained and idle, the actor's own latest route record
//! is current and positive, the route is open from the actor's site to the
//! decided site, and the purse can fund the leg. The journey starts in the same
//! transaction, so an accepted decision cannot go stale before departure.
//! `reason` is recorded, never interpreted: an emergency waives nothing here.

use fde_types::{LocationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::{
    OpportunityKind, OpportunityRecord, RecordedAvailability, TravelCargoRequest, TravelOutcome,
    World, WorldError,
};
use crate::economy::AccountId;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DestinationReason {
    Urgency,
    Emergency,
    /// The leg home once the need that started the trip has recovered.
    Return,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DestinationDecision {
    pub schema_version: u32,
    pub input_id: String,
    pub actor: PersonId,
    pub site: LocationId,
    pub route_id: String,
    /// Pays the leg. When `cargo` is present its purse must be this account.
    pub purse: AccountId,
    pub cargo: Option<TravelCargoRequest>,
    pub chosen_at: Tick,
    pub reason: DestinationReason,
    pub source: String,
    pub proof: String,
}

/// An accepted decision and what it started.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DestinationReceipt {
    pub decision: DestinationDecision,
    /// `Started`, or `PendingNativeConfirmation` for a native-observed actor.
    pub outcome: TravelOutcome,
    pub cargo_id: Option<u64>,
    /// `input_id` of the actor's route record the decision relied on.
    pub route_record: String,
    /// Opportunity records that existed when the decision was accepted. A
    /// later record, even in the same tick, never rewrites the decision.
    pub knowledge_before: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct DestinationStore {
    receipts: Vec<DestinationReceipt>,
}

impl DestinationStore {
    pub(super) fn is_empty(&self) -> bool {
        self.receipts.is_empty()
    }
}

impl World {
    pub const DESTINATION_DECISION_SCHEMA_VERSION: u32 = 1;

    pub fn destination_decisions(&self) -> &[DestinationReceipt] {
        &self.destination_decisions.receipts
    }

    /// Validate the runtime's decision and start its journey atomically. An
    /// identical resend returns the stored receipt and changes nothing; a
    /// different payload under the same `input_id` is `ConflictingInput`.
    pub fn apply_destination_decision(
        &mut self,
        decision: DestinationDecision,
    ) -> Result<DestinationReceipt, WorldError> {
        if let Some(previous) = self
            .destination_decisions
            .receipts
            .iter()
            .find(|previous| previous.decision.input_id == decision.input_id)
        {
            return if previous.decision == decision {
                Ok(previous.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|candidate| {
            if decision.chosen_at != candidate.tick || !candidate.decision_is_well_formed(&decision)
            {
                return Err(WorldError::InvalidObservation);
            }
            let knowledge_before = candidate.knowledge.len();
            let route_record = candidate
                .route_knowledge(&decision, knowledge_before)
                .ok_or(WorldError::InvalidRoute)?
                .input_id
                .clone();
            if candidate.movement_route_target(&decision.route_id) != Some(decision.site) {
                return Err(WorldError::InvalidRoute);
            }
            let (outcome, cargo_id) = match &decision.cargo {
                None => (
                    candidate.start_travel_inner(
                        decision.actor,
                        &decision.route_id,
                        Some(decision.purse),
                    )?,
                    None,
                ),
                Some(cargo) => {
                    if cargo.purse != decision.purse {
                        return Err(WorldError::InvalidMovement);
                    }
                    let (outcome, id) = candidate.start_travel_with_cargo_inner(
                        decision.actor,
                        &decision.route_id,
                        cargo.clone(),
                    )?;
                    (outcome, Some(id))
                }
            };
            let receipt = DestinationReceipt {
                decision,
                outcome,
                cargo_id,
                route_record,
                knowledge_before,
            };
            candidate
                .destination_decisions
                .receipts
                .push(receipt.clone());
            Ok(receipt)
        })
    }

    fn decision_is_well_formed(&self, decision: &DestinationDecision) -> bool {
        decision.schema_version == Self::DESTINATION_DECISION_SCHEMA_VERSION
            && !decision.input_id.trim().is_empty()
            && !decision.route_id.trim().is_empty()
            && !decision.source.trim().is_empty()
            && !decision.proof.trim().is_empty()
            && self.people.contains_key(&decision.actor)
    }

    /// The actor's latest route record for the decided site and route among
    /// the first `knowledge_before` records, if it is current at the decision
    /// tick and positive.
    fn route_knowledge(
        &self,
        decision: &DestinationDecision,
        knowledge_before: usize,
    ) -> Option<&OpportunityRecord> {
        self.knowledge
            .latest_before(
                knowledge_before,
                decision.actor,
                decision.site,
                OpportunityKind::Route,
                &decision.route_id,
            )
            .filter(|record| {
                decision.chosen_at <= record.expires_at
                    && matches!(record.availability, RecordedAvailability::Known { capacity } if capacity > 0)
            })
    }

    pub(super) fn validate_destination_decisions(&self) -> Result<(), WorldError> {
        let mut seen = std::collections::BTreeSet::new();
        let mut journeys = std::collections::BTreeSet::new();
        let mut previous = Tick::ZERO;
        let mut previous_knowledge = 0;
        for receipt in &self.destination_decisions.receipts {
            let decision = &receipt.decision;
            let at = decision.chosen_at;
            if !self.decision_is_well_formed(decision)
                || !seen.insert(decision.input_id.as_str())
                || at > self.tick
                || at < previous
                || receipt.knowledge_before < previous_knowledge
                || receipt.knowledge_before > self.knowledge.len()
                || self
                    .route_knowledge(decision, receipt.knowledge_before)
                    .is_none_or(|record| record.input_id != receipt.route_record)
                || decision
                    .cargo
                    .as_ref()
                    .is_some_and(|cargo| cargo.purse != decision.purse)
            {
                return Err(WorldError::InvalidObservation);
            }
            previous = at;
            previous_knowledge = receipt.knowledge_before;
            match &receipt.outcome {
                TravelOutcome::Started { journey_id, .. } => {
                    let journey = self.movement.journey(*journey_id)?;
                    let paid_by = self
                        .travel_receipts()
                        .iter()
                        .find(|travel| travel.journey_id == *journey_id)
                        .map(|travel| travel.account);
                    if !journeys.insert(*journey_id)
                        || journey.actor != decision.actor
                        || journey.route_id != decision.route_id
                        || journey.to != decision.site
                        || journey.started_at != at
                        || paid_by != Some(decision.purse)
                    {
                        return Err(WorldError::InvalidObservation);
                    }
                    let carried = receipt
                        .cargo_id
                        .map(|id| self.economy.travel_cargo.get(&id));
                    match (&decision.cargo, carried) {
                        (None, None) => {}
                        (Some(cargo), Some(Some(record)))
                            if record.journey == *journey_id
                                && record.origin == cargo.purse
                                && record.destination == cargo.destination_account
                                && record.lines == cargo.lines => {}
                        _ => return Err(WorldError::InvalidObservation),
                    }
                }
                TravelOutcome::PendingNativeConfirmation { route_id }
                    if *route_id == decision.route_id
                        && decision.cargo.is_none()
                        && receipt.cargo_id.is_none() => {}
                _ => return Err(WorldError::InvalidObservation),
            }
        }
        Ok(())
    }
}
