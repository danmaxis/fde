//! ADR-0007: history checkpoints.
//!
//! A checkpoint folds every row at or before one past tick out of the World,
//! at the same boundary for every store that reads the ledger, and hands the
//! rows back for the host's archive. Each folded store keeps a summary of
//! exactly what its validator needs from before the boundary; validation then
//! starts from the summary instead of from the first row ever written.
//!
//! Nothing is discarded and nothing else changes: the rows of a segment put
//! back in front of the kept ones give the World that never folded.

use std::collections::BTreeMap;

use fde_types::{PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::{
    ContractBootstrap, ContractReceipt, IssuerOpening, IssuerReceipt, LogisticsBootstrap,
    LogisticsReceipt, ObligationOpening, ObligationReceipt, ProductionReceipt, SettlementReceipt,
    World, WorldError,
    services::{ServiceClaim, ServiceEvent},
};
use crate::{
    economy::LedgerEntry,
    people::{ActivityEvent, CommittedIntent},
};

/// What the folded action receipts leave behind.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionOpening {
    /// Receipts folded so far. Transaction ids are dense from one, so this is
    /// also the id of the last folded transaction.
    pub receipts: u64,
    pub through_transaction: u64,
    /// Each actor's newest folded settlement.
    pub last_settlement: BTreeMap<PersonId, Tick>,
}

/// Rows folded out of one person's histories.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonOpening {
    pub intents: u64,
    pub activity: u64,
}

/// What the folded service events leave behind: the stays in progress.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceOpening {
    pub events: u64,
    pub open: BTreeMap<PersonId, ServiceClaim>,
}

/// The World's record of its checkpoints. Present from the first one on, and
/// only then is the World schema 13.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryCheckpoint {
    /// Checkpoints taken.
    pub sequence: u64,
    /// No kept row of a folded store is at or before this tick.
    pub through_tick: Tick,
    pub actions: ActionOpening,
    pub people: BTreeMap<PersonId, PersonOpening>,
    pub services: ServiceOpening,
    #[serde(default, skip_serializing_if = "ObligationOpening::is_empty")]
    pub obligations: ObligationOpening,
    #[serde(default, skip_serializing_if = "IssuerOpening::is_empty")]
    pub issuers: IssuerOpening,
}

/// The rows one checkpoint folded, for the archive.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistorySegment {
    pub sequence: u64,
    pub through_tick: Tick,
    pub ledger: Vec<LedgerEntry>,
    pub receipts: Vec<SettlementReceipt>,
    pub committed_intents: BTreeMap<PersonId, Vec<CommittedIntent>>,
    pub activity_history: BTreeMap<PersonId, Vec<ActivityEvent>>,
    pub service_events: Vec<ServiceEvent>,
    pub production_receipts: Vec<ProductionReceipt>,
    pub obligation_receipts: Vec<ObligationReceipt>,
    pub issuer_receipts: Vec<IssuerReceipt>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contract_receipts: Vec<ContractReceipt>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub logistics_receipts: Vec<LogisticsReceipt>,
    /// The baselines the folded contract and logistics receipts were replayed
    /// from, when this checkpoint moved them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract_bootstrap: Option<ContractBootstrap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logistics_bootstrap: Option<LogisticsBootstrap>,
}

/// How many rows each folded store has given up so far: the position its
/// first kept row has in the whole history.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HistoryBases {
    pub ledger: u64,
    pub receipts: u64,
    pub service_events: u64,
    pub production_receipts: u64,
    pub obligation_receipts: u64,
    pub issuer_receipts: u64,
    pub contract_receipts: u64,
    pub logistics_receipts: u64,
}

impl World {
    /// `None` until the first checkpoint.
    pub fn history_bases(&self) -> Option<HistoryBases> {
        let record = self.checkpoint.as_ref()?;
        Some(HistoryBases {
            ledger: self.economy.opening().map_or(0, |opening| opening.rows),
            receipts: record.actions.receipts,
            service_events: record.services.events,
            production_receipts: self.production_journal.folded(),
            obligation_receipts: record.obligations.receipts,
            issuer_receipts: record.issuers.receipts,
            contract_receipts: self.contract_journal.folded,
            logistics_receipts: self.logistics_folded(),
        })
    }

    /// World schema once a checkpoint has been taken.
    pub const CHECKPOINT_SCHEMA_VERSION: u32 = 13;

    pub fn history_checkpoint(&self) -> Option<&HistoryCheckpoint> {
        self.checkpoint.as_ref()
    }

    /// Whether ledger row `id` and everything before it has been folded. What
    /// those rows proved was checked when they left and is not re-derived.
    pub(super) fn ledger_folded_through(&self, id: u64) -> bool {
        self.economy
            .opening()
            .is_some_and(|opening| opening.through.0 >= id)
    }

    /// Fold every row at or before `through` into the summaries and return
    /// the rows. `through` is a past tick, later than the previous boundary.
    /// Refused as `ConfigurationLocked` while a store whose replay has no
    /// summary yet holds history: the checkpoint is never half done.
    pub fn checkpoint(&mut self, through: Tick) -> Result<HistorySegment, WorldError> {
        if through >= self.tick {
            return Err(WorldError::InvalidObservation);
        }
        if self
            .checkpoint
            .as_ref()
            .is_some_and(|taken| through <= taken.through_tick)
        {
            return Err(WorldError::RetrogradeTick);
        }
        if !self.checkpoint_supported() {
            return Err(WorldError::ConfigurationLocked);
        }
        self.transaction(|world| world.checkpoint_inner(through))
    }

    /// Every store that proves its receipts against ledger rows either has a
    /// summary (actions, services, production, obligations, issuers), moves
    /// its baseline (contracts, logistics) or holds no history.
    fn checkpoint_supported(&self) -> bool {
        let no_ledger_rows = |ids: &[crate::economy::LedgerId]| ids.is_empty();
        self.offer_receipts().is_empty()
            && self.capacity_receipts().is_empty()
            && self.funding_receipts().is_empty()
            && self.budget_commitments().is_empty()
            && self.budget_settlements().is_empty()
            && self.budget_cancellations().is_empty()
            && self.case_cost_receipts().is_empty()
            && self.split_receipts().is_empty()
            && self.lifecycle_journal.is_empty()
            && self
                .operation_receipts()
                .iter()
                .all(|receipt| no_ledger_rows(&receipt.ledger_ids))
            && self
                .travel_receipts()
                .iter()
                .all(|receipt| no_ledger_rows(&receipt.ledger_ids))
    }

    fn checkpoint_inner(&mut self, through: Tick) -> Result<HistorySegment, WorldError> {
        // The previous summary stays in place while the stores fold: their
        // replays still read it (who the declared issuer is, for one).
        let mut record = self.checkpoint.clone().unwrap_or(HistoryCheckpoint {
            sequence: 0,
            through_tick: Tick::ZERO,
            actions: ActionOpening::default(),
            people: BTreeMap::new(),
            services: ServiceOpening::default(),
            obligations: ObligationOpening::default(),
            issuers: IssuerOpening::default(),
        });
        // The contract and logistics replay reads the ledger rows and events
        // of the receipts it folds, so it runs before anything leaves.
        let logistics = self.fold_logistics(through)?;
        // The obligation replay reads payment rows and the allowances read
        // action receipts, so both are taken before those leave.
        let obligation_receipts =
            self.fold_obligation_receipts(through, &mut record.obligations)?;
        let issuer_receipts = self.fold_issuer_receipts(through, &mut record.issuers)?;
        let allowance_use = self.wage_allowance_marks()?;
        // The ledger refuses while a shipment's tariff is proven by one of
        // its rows: one more store without a summary.
        let ledger = self
            .economy
            .fold_ledger(through)
            .map_err(|_| WorldError::ConfigurationLocked)?;

        // Action receipts, with the per-person histories they explain.
        let count = self
            .receipts
            .partition_point(|receipt| receipt.settled_at <= through);
        let receipts: Vec<SettlementReceipt> = self.receipts.drain(..count).collect();
        for receipt in &receipts {
            record
                .actions
                .last_settlement
                .entry(receipt.intent.actor)
                .and_modify(|tick| *tick = (*tick).max(receipt.settled_at))
                .or_insert(receipt.settled_at);
        }
        if let Some(last) = receipts.last() {
            record.actions.through_transaction = last.transaction_id;
        }
        record.actions.receipts = add(record.actions.receipts, receipts.len())?;
        let boundary = record.actions.through_transaction;
        let mut committed_intents = BTreeMap::new();
        let mut activity_history = BTreeMap::new();
        for (id, person) in &mut self.people {
            // Intents are kept in start order, which is settlement order for
            // one person; anything else has no single boundary.
            let intents = person
                .committed_intents
                .partition_point(|intent| intent.transaction_id <= boundary);
            if person.committed_intents[intents..]
                .iter()
                .any(|intent| intent.transaction_id <= boundary)
            {
                return Err(WorldError::InvalidReceipt);
            }
            // The start of an activity still in progress stays with it.
            let running = person
                .activity
                .iter()
                .map(|activity| activity.started)
                .chain(
                    person
                        .suspended_activity
                        .iter()
                        .map(|suspended| suspended.activity.started),
                )
                .min();
            let activity = person.activity_history.partition_point(|event| {
                event.tick <= through && running.is_none_or(|started| event.tick < started)
            });
            if intents == 0 && activity == 0 {
                continue;
            }
            let opening = record.people.entry(*id).or_default();
            opening.intents = add(opening.intents, intents)?;
            opening.activity = add(opening.activity, activity)?;
            if intents > 0 {
                committed_intents.insert(*id, person.committed_intents.drain(..intents).collect());
            }
            if activity > 0 {
                activity_history.insert(*id, person.activity_history.drain(..activity).collect());
            }
        }

        self.fold_wage_allowance_use(allowance_use, &mut record.obligations)?;
        let service_events = self.fold_service_events(through, &mut record.services)?;
        let production_receipts = self.fold_production_receipts(through)?;

        record.sequence = record.sequence.checked_add(1).ok_or(WorldError::Overflow)?;
        record.through_tick = through;
        let segment = HistorySegment {
            sequence: record.sequence,
            through_tick: through,
            ledger,
            receipts,
            committed_intents,
            activity_history,
            service_events,
            production_receipts,
            obligation_receipts,
            issuer_receipts,
            contract_receipts: logistics.contract_receipts,
            logistics_receipts: logistics.logistics_receipts,
            contract_bootstrap: logistics.contract_bootstrap,
            logistics_bootstrap: logistics.logistics_bootstrap,
        };
        self.checkpoint = Some(record);
        self.schema_version = Self::CHECKPOINT_SCHEMA_VERSION;
        Ok(segment)
    }

    /// The summary agrees with itself and with the stores it stands for. What
    /// each store's replay needs from it is checked by that store's validator.
    pub(super) fn validate_checkpoint(&self) -> Result<(), WorldError> {
        let invalid = Err(WorldError::InvalidConfiguration);
        let Some(record) = &self.checkpoint else {
            // Only a checkpoint folds a store.
            return if self.schema_version == Self::SCHEMA_VERSION
                && self.economy.opening().is_none()
                && !self.production_journal.is_folded()
            {
                Ok(())
            } else {
                invalid
            };
        };
        let actions = &record.actions;
        if self.schema_version != Self::CHECKPOINT_SCHEMA_VERSION
            || record.sequence == 0
            || record.through_tick >= self.tick
            || self
                .economy
                .opening()
                .is_some_and(|opening| opening.tick > record.through_tick)
            || actions.receipts != actions.through_transaction
            || actions.through_transaction >= self.next_transaction
            || actions.last_settlement.iter().any(|(person, tick)| {
                !self.people.contains_key(person) || *tick > record.through_tick
            })
            || (actions.receipts == 0) != actions.last_settlement.is_empty()
            || record.people.iter().any(|(person, opening)| {
                !self.people.contains_key(person) || *opening == PersonOpening::default()
            })
            || record
                .people
                .values()
                .try_fold(0u64, |sum, opening| sum.checked_add(opening.intents))
                != Some(actions.receipts)
        {
            return invalid;
        }
        Ok(())
    }
}

fn add(total: u64, rows: usize) -> Result<u64, WorldError> {
    u64::try_from(rows)
        .ok()
        .and_then(|rows| total.checked_add(rows))
        .ok_or(WorldError::Overflow)
}
