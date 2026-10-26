//! Append-only declared bottlenecks, not stock. Host provenance is checked for
//! consistency, not authenticated; registration creates no ledger movement.

use std::collections::BTreeMap;

use fde_types::{Quantity, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::{ensure, max_ownership_sequence, well_formed};
use super::{World, WorldError};
use crate::economy::{CapacityPool, CapacityPoolId, Economy};

pub(super) const CAPACITY_PHASE_PREFIX: &str = "world_capacity_phase:";

pub(super) fn capacity_phase_marker(r: &CapacityReceipt) -> Result<String, WorldError> {
    serde_json::to_string(r)
        .map(|json| format!("{CAPACITY_PHASE_PREFIX}{json}"))
        .map_err(|_| WorldError::InvalidReceipt)
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapacityPoolInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub pool: CapacityPoolId,
    pub capacity: Quantity,
    pub unit_profile: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapacityReceipt {
    pub sequence: u64,
    pub input: CapacityPoolInput,
    pub tick: Tick,
    pub ownership_sequence: u64,
    pub rules_revision: u64,
    pub ledger_before: u64,
    pub phase_history_index: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CapacityStore {
    pub(super) bootstrap_pools: BTreeMap<CapacityPoolId, CapacityPool>,
    pub(super) receipts: Vec<CapacityReceipt>,
}

impl CapacityStore {
    pub(super) fn bootstrap(economy: &Economy) -> Self {
        Self {
            bootstrap_pools: economy.capacity_pools.clone(),
            receipts: Vec::new(),
        }
    }
}

pub(super) fn capacity_input_shape_ok(input: &CapacityPoolInput) -> bool {
    [
        &input.input_id,
        &input.source,
        &input.proof,
        &input.unit_profile,
    ]
    .into_iter()
    .all(|text| well_formed(text))
        && input.pool.0 != 0
        && input.capacity > Quantity::ZERO
}

impl World {
    pub fn capacity_receipts(&self) -> &[CapacityReceipt] {
        &self.capacity_journal.receipts
    }

    pub fn register_capacity_pool(
        &mut self,
        input: CapacityPoolInput,
    ) -> Result<CapacityReceipt, WorldError> {
        if let Some(old) = self
            .capacity_journal
            .receipts
            .iter()
            .find(|r| r.input.input_id == input.input_id)
        {
            return if old.input == input {
                Ok(old.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| world.register_capacity_pool_inner(input))
    }

    fn register_capacity_pool_inner(
        &mut self,
        input: CapacityPoolInput,
    ) -> Result<CapacityReceipt, WorldError> {
        ensure(
            capacity_input_shape_ok(&input) && input.observed_at == self.tick,
            WorldError::InvalidObservation,
        )?;
        let sequence = u64::try_from(self.capacity_journal.receipts.len())
            .ok()
            .and_then(|len| len.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        let ledger_before = self
            .economy
            .ledger
            .iter()
            .map(|e| e.id.0)
            .max()
            .unwrap_or(0);
        self.economy
            .register_capacity_pool(input.pool, input.capacity, &input.unit_profile)
            .map_err(WorldError::Economy)?;
        let receipt = CapacityReceipt {
            sequence,
            input,
            tick: self.tick,
            ownership_sequence: max_ownership_sequence(&self.economy),
            rules_revision: self.rules_revision,
            ledger_before,
            phase_history_index: self.institutions.history.len(),
        };
        self.institutions
            .history
            .push(capacity_phase_marker(&receipt)?);
        self.capacity_journal.receipts.push(receipt.clone());
        Ok(receipt)
    }

    pub(super) fn validate_capacity_bootstrap(&self) -> Result<(), WorldError> {
        ensure(
            self.capacity_journal
                .bootstrap_pools
                .iter()
                .all(|(id, pool)| {
                    *id == pool.id
                        && id.0 != 0
                        && pool.capacity > Quantity::ZERO
                        && !pool.unit_profile.trim().is_empty()
                }),
            WorldError::InvalidConfiguration,
        )
    }
}
