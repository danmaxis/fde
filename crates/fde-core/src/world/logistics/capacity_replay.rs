//! Pool declarations interleaved with cargo and contract phases.

use super::*;
use crate::world::capacity::{CapacityReceipt, capacity_input_shape_ok, capacity_phase_marker};

impl<'a> Replay<'a> {
    pub(super) fn capacity_receipt(
        &mut self,
        index: usize,
        r: &'a CapacityReceipt,
    ) -> Result<(), WorldError> {
        let world = self.world;
        let boot = &world.contract_journal.bootstrap;
        let floor = self.floor;
        let snapshot = world
            .rule_snapshot(r.rules_revision)
            .map_err(|_| WorldError::InvalidReceipt)?;
        let next_capture = r
            .rules_revision
            .checked_add(1)
            .and_then(|next| world.rule_snapshot(next).ok())
            .map(|next| next.captured_at);
        let sequence = u64::try_from(index).ok().and_then(|n| n.checked_add(1));
        require(
            sequence == Some(r.sequence)
                && capacity_input_shape_ok(&r.input)
                && self.capacity_ids.insert(r.input.input_id.as_str())
                && r.input.observed_at == r.tick
                && (floor.tick.max(boot.tick)..=world.tick).contains(&r.tick)
                && (floor.revision.max(boot.rules_revision)..=world.rules_revision)
                    .contains(&r.rules_revision)
                && snapshot.captured_at <= r.tick
                && next_capture.is_none_or(|at| r.tick <= at)
                && (floor.ownership.max(boot.ownership_sequence)
                    ..=max_ownership_sequence(&world.economy))
                    .contains(&r.ownership_sequence)
                && (floor.ledger.max(boot.ledger_boundary)..=self.ledger_tail)
                    .contains(&r.ledger_before)
                && self.phase_last.is_none_or(|at| r.phase_history_index > at)
                && world.institutions.history.get(r.phase_history_index)
                    == Some(&capacity_phase_marker(r)?)
                && self.ownership_fits(
                    r.ownership_sequence,
                    r.tick,
                    r.ledger_before,
                    r.ledger_before,
                )
                && !self.pools.contains_key(&r.input.pool),
        )?;
        self.pools.insert(
            r.input.pool,
            CapacityPool {
                id: r.input.pool,
                capacity: r.input.capacity,
                unit_profile: r.input.unit_profile.clone(),
            },
        );
        self.floor = Floor {
            tick: r.tick,
            ownership: r.ownership_sequence,
            ledger: r.ledger_before,
            event: floor.event,
            revision: r.rules_revision,
        };
        self.phase_last = Some(r.phase_history_index);
        self.capacity_phases.insert(r.phase_history_index);
        Ok(())
    }
}
