//! Robbery: a person takes what is not theirs, with no debt and no order.
//! Core lets it happen, conserves what moves, and keeps the record: who took
//! what from whom. What answers it belongs to the justice of the scenario.
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::ensure;
use super::{CurrentPosition, World, WorldError};
use crate::economy::{AccountId, AccountOwner, LedgerId};
use crate::justice::Competency;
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    restitutions: Vec<RestitutionReceipt>,
}

/// The executor of a standing seizure order against the robber returns what
/// was robbed to the account it was taken from.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestitutionInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    /// The sequence of the robbery being made good.
    pub robbery: u64,
    pub executor: OrganizationId,
    pub order: u64,
    /// An account of the robber's.
    pub from: AccountId,
    /// At most this much; less if less is outstanding or held.
    pub amount: Quantity,
    /// What the account is left with at least.
    pub protected: Quantity,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestitutionReceipt {
    pub sequence: u64,
    pub input: RestitutionInput,
    pub tick: Tick,
    pub returned: Quantity,
    pub ledger_id: LedgerId,
    pub authority_sequence: u64,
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

    /// Every restitution, in order. Never folded.
    pub fn restitutions(&self) -> &[RestitutionReceipt] {
        &self.robbery_journal.restitutions
    }

    /// What of robbery `sequence` has not been returned; `None` if there is
    /// no such robbery.
    pub fn robbery_outstanding(&self, sequence: u64) -> Option<Quantity> {
        let robbery = self
            .robberies()
            .iter()
            .find(|receipt| receipt.sequence == sequence)?;
        let returned: i64 = self
            .restitutions()
            .iter()
            .filter(|receipt| receipt.input.robbery == sequence)
            .map(|receipt| receipt.returned.scaled())
            .sum();
        Quantity::from_scaled(robbery.taken.scaled().checked_sub(returned)?)
    }

    /// Under a standing seizure order against the robber, `executor` returns
    /// up to `amount` of what robbery `robbery` took, from an account of the
    /// robber's above its protected balance, to the account robbed. An exact
    /// retry returns the first receipt.
    pub fn restore_robbery(
        &mut self,
        input: RestitutionInput,
    ) -> Result<RestitutionReceipt, WorldError> {
        if let Some(receipt) = self
            .restitutions()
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
            let robbery = world
                .robberies()
                .iter()
                .find(|receipt| receipt.sequence == input.robbery)
                .cloned()
                .ok_or(WorldError::InvalidReference)?;
            let robber = AccountOwner::Person(robbery.input.robber);
            let standing = world
                .seizure_order_stands(input.order, robber, world.tick)
                .ok_or(WorldError::InvalidLegalOrder)?;
            ensure(
                world.has_current_operational_authority(
                    input.executor,
                    Competency::ExecuteOrder,
                    &standing.jurisdiction,
                ),
                WorldError::InvalidLegalOrder,
            )?;
            let accounts = &world.economy.accounts;
            ensure(
                input.amount > Quantity::ZERO
                    && input.protected >= Quantity::ZERO
                    && accounts
                        .get(&input.from)
                        .is_some_and(|account| account.owner == robber)
                    && accounts.contains_key(&robbery.input.from),
                WorldError::InvalidBinding,
            )?;
            let resource = robbery.input.resource;
            let outstanding = world
                .robbery_outstanding(input.robbery)
                .ok_or(WorldError::InvalidReceipt)?;
            let available = world
                .economy
                .try_available(input.from, resource)
                .map_err(WorldError::Economy)?;
            let free = available
                .scaled()
                .saturating_sub(input.protected.scaled())
                .max(0);
            let returned =
                Quantity::from_scaled(free.min(input.amount.scaled()).min(outstanding.scaled()))
                    .ok_or(WorldError::Overflow)?;
            ensure(returned > Quantity::ZERO, WorldError::InvalidReference)?;
            world
                .economy
                .transfer(
                    input.from,
                    robbery.input.from,
                    resource,
                    returned,
                    world.tick,
                )
                .map_err(WorldError::Economy)?;
            let ledger_id = world
                .economy
                .ledger
                .last()
                .ok_or(WorldError::InvalidReceipt)?
                .id;
            let sequence = u64::try_from(world.robbery_journal.restitutions.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let receipt = RestitutionReceipt {
                sequence,
                tick: world.tick,
                returned,
                ledger_id,
                authority_sequence: world.current_authority_sequence(),
                input,
            };
            world.robbery_journal.restitutions.push(receipt.clone());
            Ok(receipt)
        })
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
        let mut last = Tick::ZERO;
        let mut inputs = std::collections::BTreeSet::new();
        let mut returned = std::collections::BTreeMap::<u64, i64>::new();
        for (index, receipt) in self.robbery_journal.restitutions.iter().enumerate() {
            let robbery = self
                .robberies()
                .iter()
                .find(|robbery| robbery.sequence == receipt.input.robbery)
                .ok_or(invalid.clone())?;
            let total = returned.entry(robbery.sequence).or_default();
            *total = total
                .checked_add(receipt.returned.scaled())
                .ok_or(WorldError::Overflow)?;
            ensure(
                u64::try_from(index).ok().and_then(|n| n.checked_add(1)) == Some(receipt.sequence)
                    && (last..=self.tick).contains(&receipt.tick)
                    && robbery.tick <= receipt.tick
                    && receipt.input.observed_at == receipt.tick
                    && inputs.insert(receipt.input.input_id.as_str())
                    && receipt.returned > Quantity::ZERO
                    && receipt.returned <= receipt.input.amount
                    && *total <= robbery.taken.scaled()
                    && self
                        .authority_sequence_matches_tick(receipt.authority_sequence, receipt.tick),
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
                        && row.resource == robbery.input.resource
                        && row.quantity == receipt.returned
                        && row.from == Some(receipt.input.from)
                        && row.to == Some(robbery.input.from),
                    invalid.clone(),
                )?;
            }
        }
        Ok(())
    }
}
