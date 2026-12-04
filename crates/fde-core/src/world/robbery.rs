//! Robbery: a person takes what is not theirs, with no debt and no order.
//! Core lets it happen, conserves what moves, and keeps the record: who took
//! what from whom. What answers it belongs to the justice of the scenario.
use fde_types::{PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::ensure;
use super::{CurrentPosition, World, WorldError};
use crate::economy::{AccountId, AccountOwner, LedgerId};
use crate::people::{LegalStatus, LifeState};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RobberyInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub robber: PersonId,
    /// The account robbed: not the robber's.
    pub from: AccountId,
    /// An account of the robber's at the same place.
    pub to: AccountId,
    pub resource: ResourceId,
    /// At most this much; what is there if there is less.
    pub amount: Quantity,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RobberyReceipt {
    pub sequence: u64,
    pub input: RobberyInput,
    pub tick: Tick,
    pub victim: AccountOwner,
    pub taken: Quantity,
    pub ledger_id: LedgerId,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RobberyStore {
    receipts: Vec<RobberyReceipt>,
}

impl RobberyStore {
    pub(super) fn is_empty(&self) -> bool {
        self.receipts.is_empty()
    }
}

impl World {
    /// Every robbery, in order. Never folded.
    pub fn robberies(&self) -> &[RobberyReceipt] {
        &self.robbery_journal.receipts
    }

    /// The living, free `robber` takes up to `amount` from an account that is
    /// not theirs into one that is. An exact retry returns the first receipt.
    pub fn rob(&mut self, input: RobberyInput) -> Result<RobberyReceipt, WorldError> {
        if let Some(receipt) = self
            .robberies()
            .iter()
            .find(|receipt| receipt.input.input_id == input.input_id)
        {
            return if receipt.input == input {
                Ok(receipt.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| {
            if input.observed_at != world.tick
                || input.input_id.trim().is_empty()
                || input.source.trim().is_empty()
                || input.proof.trim().is_empty()
            {
                return Err(WorldError::InvalidObservation);
            }
            let robber = AccountOwner::Person(input.robber);
            let able = world.people.get(&input.robber).is_some_and(|person| {
                person.life == LifeState::Alive
                    && !matches!(person.legal_status, LegalStatus::Detained { .. })
            });
            let accounts = &world.economy.accounts;
            let (Some(from), Some(to)) = (accounts.get(&input.from), accounts.get(&input.to))
            else {
                return Err(WorldError::InvalidBinding);
            };
            // The robber is where the money is.
            let present = match from.location {
                Some(place) => matches!(
                    world.current_position(input.robber),
                    Some(CurrentPosition::KnownAt(location))
                        if crate::economy::StockLocation(location.0) == place
                ),
                None => true,
            };
            ensure(
                able && present
                    && input.amount > Quantity::ZERO
                    && from.owner != robber
                    && to.owner == robber
                    && from.location == to.location,
                WorldError::InvalidBinding,
            )?;
            let victim = from.owner;
            let available = world
                .economy
                .try_available(input.from, input.resource)
                .map_err(WorldError::Economy)?;
            let taken = available.min(input.amount);
            ensure(taken > Quantity::ZERO, WorldError::InvalidReference)?;
            world
                .economy
                .transfer(input.from, input.to, input.resource, taken, world.tick)
                .map_err(WorldError::Economy)?;
            let ledger_id = world
                .economy
                .ledger
                .last()
                .ok_or(WorldError::InvalidReceipt)?
                .id;
            let sequence = u64::try_from(world.robbery_journal.receipts.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let receipt = RobberyReceipt {
                sequence,
                tick: world.tick,
                victim,
                taken,
                ledger_id,
                input,
            };
            world.robbery_journal.receipts.push(receipt.clone());
            Ok(receipt)
        })
    }

    /// Each record is in order, names a known robber, and matches its ledger
    /// row while the ledger still holds it.
    pub(super) fn validate_robberies(&self) -> Result<(), WorldError> {
        let invalid = WorldError::InvalidReceipt;
        let mut last = Tick::ZERO;
        let mut inputs = std::collections::BTreeSet::new();
        for (index, receipt) in self.robbery_journal.receipts.iter().enumerate() {
            ensure(
                u64::try_from(index).ok().and_then(|n| n.checked_add(1)) == Some(receipt.sequence)
                    && (last..=self.tick).contains(&receipt.tick)
                    && receipt.input.observed_at == receipt.tick
                    && inputs.insert(receipt.input.input_id.as_str())
                    && receipt.taken > Quantity::ZERO
                    && receipt.taken <= receipt.input.amount
                    && self.people.contains_key(&receipt.input.robber)
                    && receipt.victim != AccountOwner::Person(receipt.input.robber),
                invalid.clone(),
            )?;
            last = receipt.tick;
            if let Some(row) = self
                .economy
                .ledger
                .iter()
                .find(|row| row.id == receipt.ledger_id)
            {
                ensure(
                    row.tick == receipt.tick
                        && row.resource == receipt.input.resource
                        && row.quantity == receipt.taken
                        && row.from == Some(receipt.input.from)
                        && row.to == Some(receipt.input.to),
                    invalid.clone(),
                )?;
            }
        }
        Ok(())
    }
}
