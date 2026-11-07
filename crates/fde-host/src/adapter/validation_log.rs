//! Deterministic, bounded, in-memory validation-failure log.
//!
//! PT-12 requires a validated error *and* a log. This log is deliberately plain
//! data: no tracing subscriber, no environment configuration, no wall time and no
//! filesystem. Records are appended in call order with a monotonic sequence and a
//! typed code, and the oldest record is dropped once the capacity is reached.
use serde::{Deserialize, Serialize};

/// Maximum number of retained validation records.
pub const VALIDATION_LOG_CAPACITY: usize = 32;

/// Typed reason a host-side contract validation failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationErrorCodeV1 {
    UnsupportedSchema,
    UnsupportedApiVersion,
    UnsupportedProtocolVersion,
    SaveMismatch,
    EpochMismatch,
    FutureDeclaration,
    UnknownAdapter,
    ConflictingRedeclaration,
    InvalidProtocolData,
    /// Observation ingress was refused by the resolver.
    InvalidObservation,
    /// Environment ingress was refused by availability validation.
    InvalidEnvironment,
    /// A host-published requirement availability was refused.
    InvalidAvailability,
    /// A journal document was refused at ingress.
    InvalidJournalEntry,
    /// A persisted pipeline document was refused at restore.
    InvalidPersistedState,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidationRecordV1 {
    /// Monotonic record number; it keeps counting across evictions.
    pub sequence: u64,
    pub code: ValidationErrorCodeV1,
    pub subject: Option<String>,
    pub detail: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidationLogV1 {
    capacity: usize,
    next_sequence: u64,
    records: Vec<ValidationRecordV1>,
}

impl Default for ValidationLogV1 {
    fn default() -> Self {
        Self {
            capacity: VALIDATION_LOG_CAPACITY,
            next_sequence: 1,
            records: Vec::new(),
        }
    }
}

impl ValidationLogV1 {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            next_sequence: 1,
            records: Vec::new(),
        }
    }

    pub fn record(
        &mut self,
        code: ValidationErrorCodeV1,
        subject: Option<String>,
        detail: impl Into<String>,
    ) {
        if self.records.len() >= self.capacity {
            self.records.remove(0);
        }
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.saturating_add(1);
        self.records.push(ValidationRecordV1 {
            sequence,
            code,
            subject,
            detail: detail.into(),
        });
    }

    pub fn records(&self) -> &[ValidationRecordV1] {
        &self.records
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_are_ordered_typed_and_bounded() {
        let mut log = ValidationLogV1::with_capacity(2);
        log.record(ValidationErrorCodeV1::UnknownAdapter, None, "first");
        log.record(
            ValidationErrorCodeV1::UnsupportedSchema,
            Some("lab".into()),
            "second",
        );
        log.record(
            ValidationErrorCodeV1::UnsupportedProtocolVersion,
            Some("lab".into()),
            "third",
        );
        assert_eq!(log.capacity(), 2);
        assert_eq!(log.len(), 2);
        assert_eq!(
            log.records()
                .iter()
                .map(|record| (record.sequence, record.code))
                .collect::<Vec<_>>(),
            vec![
                (2, ValidationErrorCodeV1::UnsupportedSchema),
                (3, ValidationErrorCodeV1::UnsupportedProtocolVersion),
            ],
            "the oldest record is dropped and sequence numbers keep counting"
        );
        assert_eq!(log.records()[0].subject.as_deref(), Some("lab"));
    }
}
