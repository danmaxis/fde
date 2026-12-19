//! Narrow synchronous composition hooks for the external simulation runtime.
use fde_types::{PersonId, Quantity, ResourceId};

use super::{World, WorldError};
use crate::{
    economy::{AccountId, LedgerId},
    people::{ActivityKind, NeedConfig},
};

impl World {
    /// One composed transaction for an already ordered needs worklist.
    /// A failed person update rolls back every preceding update in the batch.
    pub fn advance_needs_batch(
        &mut self,
        updates: &[(PersonId, ActivityKind)],
        config: &NeedConfig,
    ) -> Result<(), WorldError> {
        if updates.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err(WorldError::InvalidConfiguration);
        }
        self.transaction(|candidate| {
            for &(actor, activity) in updates {
                candidate
                    .people
                    .get_mut(&actor)
                    .ok_or(WorldError::MissingPerson(actor))?
                    .advance_needs(activity, candidate.tick, config)
                    .map_err(WorldError::People)?;
            }
            Ok(())
        })
    }

    /// Advance only People-managed needs at the current canonical tick. Native,
    /// aggregate and unsupported needs retain People's existing authority rules.
    pub fn advance_person_needs(
        &mut self,
        actor: PersonId,
        activity: ActivityKind,
        config: &NeedConfig,
    ) -> Result<(), WorldError> {
        self.transaction(|candidate| {
            candidate
                .people
                .get_mut(&actor)
                .ok_or(WorldError::MissingPerson(actor))?
                .advance_needs(activity, candidate.tick, config)
                .map_err(WorldError::People)
        })
    }

    /// Explicit, non-idempotent import, not production or a native observation.
    /// Runtime callers must journal command identity, external provenance and
    /// causality and deduplicate before invoking this composed primitive.
    pub fn inject_resource(
        &mut self,
        account: AccountId,
        resource: ResourceId,
        amount: Quantity,
        cause: &str,
    ) -> Result<Vec<LedgerId>, WorldError> {
        self.transaction(|candidate| {
            candidate
                .economy
                .account(account)
                .map_err(WorldError::Economy)?;
            let first = candidate.economy.ledger.len();
            candidate
                .economy
                .import_stock(account, resource, amount, candidate.tick, cause)
                .map_err(WorldError::Economy)?;
            Ok(candidate.economy.ledger[first..]
                .iter()
                .map(|entry| entry.id)
                .collect())
        })
    }

    /// Non-idempotent composed consumption at the current tick: the stock leaves
    /// the account through a real sink ledger entry. Runtime wrappers must
    /// retain the canonical command journal and causal event linkage.
    pub fn consume_resource(
        &mut self,
        account: AccountId,
        resource: ResourceId,
        amount: Quantity,
    ) -> Result<Vec<LedgerId>, WorldError> {
        self.transaction(|candidate| {
            candidate
                .economy
                .account(account)
                .map_err(WorldError::Economy)?;
            let first = candidate.economy.ledger.len();
            candidate
                .economy
                .stage_consumption(account, resource, amount, candidate.tick)
                .map_err(WorldError::Economy)?;
            Ok(candidate.economy.ledger[first..]
                .iter()
                .map(|entry| entry.id)
                .collect())
        })
    }

    /// Non-idempotent destruction at the current tick: what is available
    /// leaves the account through a sink ledger entry that names the cause.
    /// Runtime wrappers must retain the canonical command journal and
    /// causal event linkage.
    pub fn destroy_stock(
        &mut self,
        account: AccountId,
        resource: ResourceId,
        amount: Quantity,
        cause: &str,
    ) -> Result<Vec<LedgerId>, WorldError> {
        self.transaction(|candidate| {
            let first = candidate.economy.ledger.len();
            candidate
                .economy
                .execute_costs(account, &[(resource, amount)], candidate.tick, cause)
                .map_err(WorldError::Economy)?;
            Ok(candidate.economy.ledger[first..]
                .iter()
                .map(|entry| entry.id)
                .collect())
        })
    }

    /// Non-idempotent composed transfer at the current tick. Runtime wrappers
    /// must retain the canonical command journal and causal event linkage.
    pub fn transfer_resource(
        &mut self,
        from: AccountId,
        to: AccountId,
        resource: ResourceId,
        amount: Quantity,
    ) -> Result<Vec<LedgerId>, WorldError> {
        self.transaction(|candidate| {
            let first = candidate.economy.ledger.len();
            candidate
                .economy
                .transfer(from, to, resource, amount, candidate.tick)
                .map_err(WorldError::Economy)?;
            Ok(candidate.economy.ledger[first..]
                .iter()
                .map(|entry| entry.id)
                .collect())
        })
    }
}
