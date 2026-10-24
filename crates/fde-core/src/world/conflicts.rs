//! G08-O2: strategic conflicts composed from real operations.
//!
//! A party's power is the count of an operation it really executes through
//! the O1b path (revalidated eligibility, occupancy, schedule, authority,
//! environment capabilities) and pays for from its own accounts. Both
//! commitments and the Justice resolution happen in one World transaction.
//! Losing transfers no assets or authority: the outcome is strategic and
//! aggregate only.

use std::collections::BTreeSet;

use fde_types::{OrganizationId, Tick};
use serde::{Deserialize, Serialize};

use super::{OperationRequest, World, WorldError};
use crate::justice::{
    Competency, ConflictOutcome, ConflictType, OpenConflictRequest, StrategicConflict,
};

/// A party's committed force: one operation it executes, or nothing.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConflictCommitment {
    pub operation: Option<OperationRequest>,
}

impl ConflictCommitment {
    fn power(&self) -> u32 {
        self.operation.as_ref().map_or(0, |op| op.count)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ResolveStrategicConflict {
    pub conflict: String,
    pub actor: OrganizationId,
    pub tick: Tick,
    pub first: ConflictCommitment,
    pub second: ConflictCommitment,
}

/// WORLD-authored record of a resolved strategic conflict.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConflictReceipt {
    pub sequence: u64,
    pub request: ResolveStrategicConflict,
    pub kind: ConflictType,
    pub first_power: u32,
    pub second_power: u32,
    pub first_operation: Option<u64>,
    pub second_operation: Option<u64>,
    pub outcome: ConflictOutcome,
}

fn outcome_of(first: u32, second: u32) -> ConflictOutcome {
    match first.cmp(&second) {
        std::cmp::Ordering::Greater => ConflictOutcome::FirstPrevails,
        std::cmp::Ordering::Less => ConflictOutcome::SecondPrevails,
        std::cmp::Ordering::Equal => ConflictOutcome::Stalemate,
    }
}

fn check(condition: bool) -> Result<(), WorldError> {
    if condition {
        Ok(())
    } else {
        Err(WorldError::InvalidReceipt)
    }
}

impl World {
    pub fn conflict_receipts(&self) -> &[ConflictReceipt] {
        &self.conflict_receipts
    }

    fn party_is_live(&self, id: OrganizationId) -> bool {
        self.institutions
            .organizations
            .get(&id)
            .is_some_and(|org| !org.dissolved)
    }

    /// Open a strategic conflict at the current tick. The actor must be a
    /// party holding current authority to resolve conflicts in the
    /// jurisdiction. Any error leaves the World unchanged.
    pub fn open_strategic_conflict(
        &mut self,
        request: OpenConflictRequest,
    ) -> Result<(), WorldError> {
        self.transaction(|world| {
            if request.tick != world.tick {
                return Err(WorldError::InvalidObservation);
            }
            if !world.party_is_live(request.first) || !world.party_is_live(request.second) {
                return Err(WorldError::InvalidReference);
            }
            if request.actor != request.first && request.actor != request.second {
                return Err(WorldError::InvalidReference);
            }
            if !world.has_current_operational_authority(
                request.actor,
                Competency::ResolveConflict,
                &request.jurisdiction,
            ) {
                return Err(WorldError::InvalidReference);
            }
            world
                .justice
                .open_conflict(request)
                .map_err(|_| WorldError::InvalidJustice)
        })
    }

    /// Execute both commitments for real and resolve the conflict by the
    /// committed counts. Identical replay of a resolved request returns the
    /// stored receipt; anything else for a resolved conflict is an error.
    pub fn resolve_strategic_conflict(
        &mut self,
        request: ResolveStrategicConflict,
    ) -> Result<ConflictReceipt, WorldError> {
        if let Some(old) = self
            .conflict_receipts
            .iter()
            .find(|receipt| receipt.request.conflict == request.conflict)
        {
            return if old.request == request {
                Ok(old.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| world.apply_conflict(request))
    }

    fn apply_conflict(
        &mut self,
        request: ResolveStrategicConflict,
    ) -> Result<ConflictReceipt, WorldError> {
        let conflict = self
            .justice
            .conflicts
            .get(&request.conflict)
            .cloned()
            .ok_or(WorldError::InvalidReference)?;
        if conflict.resolved_at.is_some()
            || request.tick != self.tick
            || conflict.opened > request.tick
            || (request.actor != conflict.first && request.actor != conflict.second)
            || !self.party_is_live(conflict.first)
            || !self.party_is_live(conflict.second)
            || !self.has_current_operational_authority(
                request.actor,
                Competency::ResolveConflict,
                &conflict.jurisdiction,
            )
        {
            return Err(WorldError::InvalidReference);
        }
        let mut ids = BTreeSet::new();
        for (commitment, party) in [
            (&request.first, conflict.first),
            (&request.second, conflict.second),
        ] {
            let Some(op) = &commitment.operation else {
                continue;
            };
            let template = self
                .operations
                .templates
                .iter()
                .find(|template| template.id == op.template)
                .ok_or(WorldError::InvalidReference)?;
            if op.organization != party
                || template.jurisdiction != conflict.jurisdiction
                || op.tick != self.tick
                || op.count == 0
                || (conflict.kind == ConflictType::Armed
                    && template.required_capabilities.is_empty())
                || !ids.insert(op.input_id)
                || self
                    .operation_receipts
                    .iter()
                    .any(|receipt| receipt.request.input_id == op.input_id)
            {
                return Err(WorldError::InfeasibleAction);
            }
        }
        let mut sequences = [None, None];
        for (slot, commitment) in [&request.first, &request.second].into_iter().enumerate() {
            if let Some(op) = &commitment.operation {
                sequences[slot] = Some(self.apply_operation(op.clone())?.sequence);
            }
        }
        let (first_power, second_power) = (request.first.power(), request.second.power());
        let resolution = self
            .justice
            .resolve_conflict(
                &request.conflict,
                request.actor,
                u64::from(first_power),
                u64::from(second_power),
                request.tick,
            )
            .map_err(|_| WorldError::InvalidJustice)?;
        let sequence = u64::try_from(self.conflict_receipts.len())
            .ok()
            .and_then(|len| len.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        let receipt = ConflictReceipt {
            sequence,
            request,
            kind: conflict.kind,
            first_power,
            second_power,
            first_operation: sequences[0],
            second_operation: sequences[1],
            outcome: resolution.outcome,
        };
        self.conflict_receipts.push(receipt.clone());
        Ok(receipt)
    }

    /// Ingress and invariant check. Receipts are dense, reference distinct
    /// real operation receipts that match the commitments, and agree with the
    /// Justice conflict. Conflicts resolved without a receipt are legacy or
    /// initial Justice state and trusted as such.
    pub(super) fn validate_conflict_receipts(&self) -> Result<(), WorldError> {
        let mut conflicts = BTreeSet::new();
        let mut used = BTreeSet::new();
        let mut previous = Tick::ZERO;
        for (index, receipt) in self.conflict_receipts.iter().enumerate() {
            let request = &receipt.request;
            check(
                u64::try_from(index).ok().and_then(|i| i.checked_add(1)) == Some(receipt.sequence)
                    && conflicts.insert(request.conflict.as_str())
                    && request.tick <= self.tick
                    && request.tick >= previous,
            )?;
            previous = request.tick;
            let conflict: &StrategicConflict = self
                .justice
                .conflicts
                .get(&request.conflict)
                .ok_or(WorldError::InvalidReceipt)?;
            check(
                (request.actor == conflict.first || request.actor == conflict.second)
                    && receipt.kind == conflict.kind
                    && conflict.opened <= request.tick
                    && conflict.resolved_at == Some(request.tick)
                    && conflict.outcome == Some(receipt.outcome)
                    && receipt.outcome == outcome_of(receipt.first_power, receipt.second_power),
            )?;
            let mut last_sequence = 0;
            for (commitment, party, power, sequence) in [
                (
                    &request.first,
                    conflict.first,
                    receipt.first_power,
                    receipt.first_operation,
                ),
                (
                    &request.second,
                    conflict.second,
                    receipt.second_power,
                    receipt.second_operation,
                ),
            ] {
                check(power == commitment.power())?;
                match (&commitment.operation, sequence) {
                    (None, None) => {}
                    (Some(op), Some(sequence)) => {
                        let operation = usize::try_from(sequence)
                            .ok()
                            .and_then(|s| s.checked_sub(1))
                            .and_then(|i| self.operation_receipts.get(i))
                            .ok_or(WorldError::InvalidReceipt)?;
                        check(
                            sequence > last_sequence
                                && used.insert(sequence)
                                && operation.request == *op
                                && op.tick == request.tick
                                && op.organization == party
                                && op.count == power
                                && operation.template.jurisdiction == conflict.jurisdiction
                                && (conflict.kind != ConflictType::Armed
                                    || !operation.template.required_capabilities.is_empty()),
                        )?;
                        last_sequence = sequence;
                    }
                    _ => return Err(WorldError::InvalidReceipt),
                }
            }
        }
        Ok(())
    }
}
