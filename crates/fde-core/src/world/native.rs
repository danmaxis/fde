//! Receipted host confirmation of the native projection of organizations
//! created by applied World splits. The core only records the host's
//! declaration; it never infers native existence. Only a `Confirmed` input
//! flips `native_confirmed`; `Pending` and `Rejected` are history only.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use fde_types::{OrganizationId, Tick};

use super::{SplitOutcome, World, WorldConfirmation, WorldError};
use crate::institutions::LifecycleMode;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct NativeConfirmationInput {
    /// Nonempty, trimmed, no control characters; disjoint from legal order
    /// execution input ids.
    pub input_id: String,
    /// Target of an applied split.
    pub organization: OrganizationId,
    /// `SplitReceipt.sequence` of that split.
    pub split_sequence: u64,
    /// Must equal the World tick.
    pub observed_at: Tick,
    pub confirmation: WorldConfirmation,
    /// Host-declared capability; nonempty, trimmed, no control characters.
    pub capability: String,
    pub source: String,
    pub proof: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct NativeConfirmationReceipt {
    /// 1-based and contiguous in `World::native_confirmations()`.
    pub sequence: u64,
    pub input: NativeConfirmationInput,
    /// True iff the confirmation is `Confirmed` (it flipped `native_confirmed`).
    pub applied: bool,
    /// Lifecycle journal length at recording (same-tick witness).
    pub lifecycle_sequence: u64,
    /// Split receipt count at recording (same-tick witness).
    pub split_receipts: u64,
    /// Rules revision in force.
    pub rules_revision: u64,
}

fn well_formed(text: &str) -> bool {
    !text.is_empty() && text.trim() == text && !text.chars().any(char::is_control)
}

fn input_is_well_formed(input: &NativeConfirmationInput) -> bool {
    [
        &input.input_id,
        &input.capability,
        &input.source,
        &input.proof,
    ]
    .into_iter()
    .all(|text| well_formed(text))
}

fn check(condition: bool) -> Result<(), WorldError> {
    if condition {
        Ok(())
    } else {
        Err(WorldError::InvalidReference)
    }
}

impl World {
    pub fn native_confirmations(&self) -> &[NativeConfirmationReceipt] {
        &self.native_confirmations
    }

    /// Record a host declaration about a split target's native projection.
    /// Atomic. An identical resend of a recorded input returns the stored
    /// receipt; the same id with a different payload conflicts.
    pub fn record_native_confirmation(
        &mut self,
        input: NativeConfirmationInput,
    ) -> Result<NativeConfirmationReceipt, WorldError> {
        if let Some(old) = self
            .native_confirmations
            .iter()
            .find(|receipt| receipt.input.input_id == input.input_id)
        {
            return if old.input == input {
                Ok(old.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| {
            if !input_is_well_formed(&input) || input.observed_at != world.tick {
                return Err(WorldError::InvalidObservation);
            }
            if world.legal_order_input_ids().contains(&input.input_id) {
                return Err(WorldError::ConflictingInput);
            }
            let split = input
                .split_sequence
                .checked_sub(1)
                .and_then(|index| usize::try_from(index).ok())
                .and_then(|index| world.split_receipts.get(index))
                .ok_or(WorldError::InvalidReference)?;
            check(
                split.outcome == SplitOutcome::Split
                    && split.sequence == input.split_sequence
                    && split.request.target == input.organization,
            )?;
            let lifecycle_sequence =
                u64::try_from(world.lifecycle_journal.len()).map_err(|_| WorldError::Overflow)?;
            let split_receipts =
                u64::try_from(world.split_receipts.len()).map_err(|_| WorldError::Overflow)?;
            let sequence = u64::try_from(world.native_confirmations.len())
                .ok()
                .and_then(|len| len.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let applied = input.confirmation == WorldConfirmation::Confirmed;
            let rules_revision = world.rules_revision;
            let organization = world
                .institutions
                .organizations
                .get_mut(&input.organization)
                .ok_or(WorldError::InvalidReference)?;
            check(
                !organization.dissolved
                    && organization.lifecycle_mode == LifecycleMode::Dynamic
                    && !organization.native_confirmed,
            )?;
            if applied {
                organization
                    .confirm_native_projection(true)
                    .map_err(|_| WorldError::InvalidReference)?;
            }
            let receipt = NativeConfirmationReceipt {
                sequence,
                input,
                applied,
                lifecycle_sequence,
                split_receipts,
                rules_revision,
            };
            world.native_confirmations.push(receipt.clone());
            Ok(receipt)
        })
    }

    pub(super) fn validate_native_confirmations(&self) -> Result<(), WorldError> {
        let legal_ids = self.legal_order_input_ids();
        let mut ids = BTreeSet::new();
        let mut applied_orgs = BTreeSet::new();
        let mut previous: Option<&NativeConfirmationReceipt> = None;
        for (index, receipt) in self.native_confirmations.iter().enumerate() {
            let input = &receipt.input;
            check(
                u64::try_from(index).ok().and_then(|i| i.checked_add(1)) == Some(receipt.sequence)
                    && input_is_well_formed(input)
                    && ids.insert(input.input_id.as_str())
                    && !legal_ids.contains(&input.input_id)
                    && receipt.applied == (input.confirmation == WorldConfirmation::Confirmed)
                    // No receipt of any kind follows an applied one.
                    && !applied_orgs.contains(&input.organization)
                    && input.observed_at <= self.tick,
            )?;
            if receipt.applied {
                applied_orgs.insert(input.organization);
            }

            let split = input
                .split_sequence
                .checked_sub(1)
                .and_then(|i| usize::try_from(i).ok())
                .and_then(|i| self.split_receipts.get(i))
                .ok_or(WorldError::InvalidReference)?;
            let witness = usize::try_from(receipt.split_receipts)
                .map_err(|_| WorldError::InvalidReference)?;
            check(
                split.outcome == SplitOutcome::Split
                    && split.sequence == input.split_sequence
                    && split.request.target == input.organization
                    && input.split_sequence <= receipt.split_receipts
                    && witness <= self.split_receipts.len()
                    && split.request.tick <= input.observed_at
                    && self.split_receipts[witness - 1].request.tick <= input.observed_at
                    && self
                        .split_receipts
                        .get(witness)
                        .is_none_or(|next| next.request.tick >= input.observed_at)
                    && receipt.lifecycle_sequence >= split.lifecycle_sequence
                    && receipt.rules_revision >= split.rules_revision
                    && receipt.rules_revision <= self.rules_revision
                    && self.authority_sequence_matches_tick(
                        receipt.lifecycle_sequence,
                        input.observed_at,
                    ),
            )?;
            if let Some(prior) = previous {
                check(
                    prior.input.observed_at <= input.observed_at
                        && prior.lifecycle_sequence <= receipt.lifecycle_sequence
                        && prior.split_receipts <= receipt.split_receipts
                        && prior.rules_revision <= receipt.rules_revision,
                )?;
            }
            previous = Some(receipt);

            let snapshot = self
                .rule_snapshot(receipt.rules_revision)
                .map_err(|_| WorldError::InvalidReference)?;
            let next_snapshot = receipt.rules_revision.checked_add(1).and_then(|revision| {
                self.rules_history
                    .iter()
                    .find(|candidate| candidate.revision == revision)
            });
            check(
                snapshot.captured_at <= input.observed_at
                    && next_snapshot.is_none_or(|next| input.observed_at <= next.captured_at)
                    && self.lifecycle_journal.iter().all(|entry| {
                        if entry.sequence <= receipt.lifecycle_sequence {
                            entry.rules_revision_after <= receipt.rules_revision
                        } else {
                            entry.rules_revision_before >= receipt.rules_revision
                        }
                    })
                    // The target must not have been dissolved when recorded.
                    && !self.lifecycle_journal.iter().any(|entry| {
                        entry.sequence <= receipt.lifecycle_sequence
                            && entry.source == input.organization
                    }),
            )?;
        }

        // native_confirmed <=> an applied receipt, for every split target.
        for receipt in &self.split_receipts {
            if receipt.outcome != SplitOutcome::Split {
                continue;
            }
            let organization = self
                .institutions
                .organizations
                .get(&receipt.request.target)
                .ok_or(WorldError::InvalidReference)?;
            check(organization.native_confirmed == applied_orgs.contains(&receipt.request.target))?;
        }
        Ok(())
    }
}
