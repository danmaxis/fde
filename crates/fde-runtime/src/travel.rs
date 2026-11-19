//! Stage 2 travel policy: validated, versioned runtime configuration.
//!
//! The runtime owns destination policy; core only validates the decisions it
//! emits. Declaring a policy selects pipeline v2 for the whole run. Its numbers
//! are tunable within the bounds below; the bounds themselves are invariants.

use serde::{Deserialize, Serialize};

/// Version of the [`TravelPolicy`] wire form.
pub const TRAVEL_POLICY_VERSION: u32 = 1;
/// Upper bound on the voluntary destination-change cooldown, in ticks.
pub const MAX_DESTINATION_COOLDOWN: u16 = 64;

/// Need values are 0 (unmet) to 100 (fully met). A need at or below
/// `urgency_threshold` selects travel; reaching `recovery_target` ends it. A
/// need at or below `emergency_threshold` ignores the cooldown, and only the
/// cooldown, when `emergency_override` is on.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TravelPolicy {
    pub version: u32,
    pub urgency_threshold: u16,
    pub recovery_target: u16,
    pub destination_cooldown_ticks: u16,
    pub emergency_threshold: u16,
    pub emergency_override: bool,
}

impl Default for TravelPolicy {
    /// The approved profile defaults: urgency 30, recovery 60, cooldown 4 and
    /// emergency 10 (approved by the user on 2026-11-19).
    fn default() -> Self {
        Self {
            version: TRAVEL_POLICY_VERSION,
            urgency_threshold: 30,
            recovery_target: 60,
            destination_cooldown_ticks: 4,
            emergency_threshold: 10,
            emergency_override: true,
        }
    }
}

impl TravelPolicy {
    pub fn is_valid(&self) -> bool {
        self.version == TRAVEL_POLICY_VERSION
            && 0 < self.emergency_threshold
            && self.emergency_threshold < self.urgency_threshold
            && self.urgency_threshold < self.recovery_target
            && self.recovery_target <= 100
            && (1..=MAX_DESTINATION_COOLDOWN).contains(&self.destination_cooldown_ticks)
    }
}
