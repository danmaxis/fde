//! Stage 2 travel slice 2: recorded opportunity knowledge.
//!
//! What a person knows about a site is declared by the host as an ordered,
//! proven observation. Core never derives a record from world state: absence
//! is `NotRecorded`, never a known zero, and staleness is decided at read time
//! against the canonical clock. One observer's records never answer another's.

use fde_types::{LocationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};

/// Declaration order is the canonical listing rank.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpportunityKind {
    Service,
    Job,
    Route,
    Market,
}

/// What the observer recorded. `Known { capacity: 0 }` is a known zero, which
/// is distinct from every other state and from having no record at all.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RecordedAvailability {
    Known { capacity: u64 },
    Unknown,
    Unsupported,
    TemporarilyUnavailable,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct OpportunityRecord {
    pub schema_version: u32,
    pub input_id: String,
    pub observer: PersonId,
    pub site: LocationId,
    pub kind: OpportunityKind,
    /// The service, job, route or market the record is about.
    pub subject: String,
    pub availability: RecordedAvailability,
    pub observed_at: Tick,
    /// Inclusive: the record is current through this tick.
    pub expires_at: Tick,
    pub source: String,
    pub proof: String,
}

/// An observer's knowledge of one opportunity at the current tick.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OpportunityKnowledge {
    NotRecorded,
    Current(OpportunityRecord),
    Stale(OpportunityRecord),
}

/// Records in input order; a later record for the same
/// `(observer, site, kind, subject)` supersedes an earlier one.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct KnowledgeStore {
    records: Vec<OpportunityRecord>,
}

impl KnowledgeStore {
    pub(super) fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub(super) fn len(&self) -> usize {
        self.records.len()
    }

    /// The latest matching record among the first `count` records.
    pub(super) fn latest_before(
        &self,
        count: usize,
        observer: PersonId,
        site: LocationId,
        kind: OpportunityKind,
        subject: &str,
    ) -> Option<&OpportunityRecord> {
        self.records.get(..count)?.iter().rev().find(|record| {
            record.observer == observer
                && record.site == site
                && record.kind == kind
                && record.subject == subject
        })
    }

    fn latest(
        &self,
        observer: PersonId,
        site: LocationId,
        kind: OpportunityKind,
        subject: &str,
    ) -> Option<&OpportunityRecord> {
        self.latest_before(self.records.len(), observer, site, kind, subject)
    }
}

impl World {
    pub const OPPORTUNITY_SCHEMA_VERSION: u32 = 1;

    /// Record a host observation stamped with the current tick. An identical
    /// resend is a no-op (`Ok(false)`); a different payload under the same
    /// `input_id` is `ConflictingInput`.
    pub fn apply_opportunity_record(
        &mut self,
        record: OpportunityRecord,
    ) -> Result<bool, WorldError> {
        if let Some(previous) = self
            .knowledge
            .records
            .iter()
            .find(|previous| previous.input_id == record.input_id)
        {
            return if *previous == record {
                Ok(false)
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|candidate| {
            if record.observed_at != candidate.tick || !candidate.record_is_well_formed(&record) {
                return Err(WorldError::InvalidObservation);
            }
            candidate.knowledge.records.push(record);
            Ok(true)
        })
    }

    pub fn opportunity_knowledge(
        &self,
        observer: PersonId,
        site: LocationId,
        kind: OpportunityKind,
        subject: &str,
    ) -> OpportunityKnowledge {
        match self.knowledge.latest(observer, site, kind, subject) {
            None => OpportunityKnowledge::NotRecorded,
            Some(record) if self.tick <= record.expires_at => {
                OpportunityKnowledge::Current(record.clone())
            }
            Some(record) => OpportunityKnowledge::Stale(record.clone()),
        }
    }

    /// The observer's current (unexpired, unsuperseded) records for a site,
    /// ordered by `(kind, input_id)`.
    pub fn known_opportunities(
        &self,
        observer: PersonId,
        site: LocationId,
    ) -> Vec<&OpportunityRecord> {
        let mut current: Vec<_> = self
            .knowledge
            .records
            .iter()
            .filter(|record| record.observer == observer && record.site == site)
            .filter(|record| {
                self.knowledge
                    .latest(observer, site, record.kind, &record.subject)
                    .is_some_and(|latest| std::ptr::eq(latest, *record))
            })
            .filter(|record| self.tick <= record.expires_at)
            .collect();
        current.sort_by(|a, b| (a.kind, &a.input_id).cmp(&(b.kind, &b.input_id)));
        current
    }

    fn record_is_well_formed(&self, record: &OpportunityRecord) -> bool {
        record.schema_version == Self::OPPORTUNITY_SCHEMA_VERSION
            && !record.input_id.trim().is_empty()
            && !record.subject.trim().is_empty()
            && !record.source.trim().is_empty()
            && !record.proof.trim().is_empty()
            && record.expires_at >= record.observed_at
            && self.people.contains_key(&record.observer)
    }

    pub(super) fn validate_knowledge(&self) -> Result<(), WorldError> {
        let mut seen = std::collections::BTreeSet::new();
        let mut previous = Tick::ZERO;
        for record in &self.knowledge.records {
            if !self.record_is_well_formed(record)
                || !seen.insert(record.input_id.as_str())
                || record.observed_at > self.tick
                || record.observed_at < previous
            {
                return Err(WorldError::InvalidObservation);
            }
            previous = record.observed_at;
        }
        Ok(())
    }
}
