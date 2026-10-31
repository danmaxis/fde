//! Host-side native authority: which quantities the game already reports, and
//! which deltas FDE is allowed to credit.
//!
//! Native production is never added twice: a resource the world reports in its
//! stock observations is authoritative, so FDE production against it is refused
//! instead of being silently summed. Confirmed native effects are credited by
//! stable `effect_id`, so a redelivered confirmation cannot double-count either.
use fde_environment_api::{Availability, EnvironmentSnapshot};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NativeSourceStateV1 {
    Absent,
    Known { quantity: Quantity },
    Stale { last: Quantity },
    Unknown,
    Unsupported,
    TemporarilyUnavailable,
}

/// A delta the host credited for a confirmed native effect, with the tick at
/// which it was confirmed. A fresh authoritative observation at or after that
/// tick already includes the delta, so the credit must not be added again.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeCreditV1 {
    pub delta: i64,
    pub confirmed_at: Tick,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeSourceV1 {
    pub state: NativeSourceStateV1,
    /// Deltas already credited, keyed by the stable effect id that confirmed them.
    pub confirmed: BTreeMap<String, NativeCreditV1>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeAuthorityV1 {
    sources: BTreeMap<String, NativeSourceV1>,
    synthetic: BTreeMap<String, i64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NativeAuthorityError {
    /// The game already reports this stock; adding FDE production would double-count it.
    NativeSourceAuthority,
    UnknownSource,
    UnsupportedSource,
    TemporarilyUnavailable,
    StaleSource,
    ConflictingCredit,
    Overflow,
}

fn key(organization: OrganizationId, resource: ResourceId) -> String {
    format!("{}:{}", organization.0, resource.0)
}

impl NativeAuthorityV1 {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sources(&self) -> &BTreeMap<String, NativeSourceV1> {
        &self.sources
    }

    /// Absorbs the latest validated stock observations. Repeated identical
    /// observations replace state rather than accumulating production.
    ///
    /// A `Known` observation taken at or after the tick that confirmed a credit
    /// already contains that delta, so the credit is retired instead of being
    /// added a second time. An older observation cannot prove absorption and
    /// leaves the credit in place.
    pub fn observe(&mut self, snapshot: &EnvironmentSnapshot) {
        let Some(stocks) = &snapshot.stock_observations else {
            return;
        };
        for (organization, resources) in stocks {
            for (resource, availability) in resources {
                let state = match availability {
                    Availability::Known { value, .. } => {
                        NativeSourceStateV1::Known { quantity: *value }
                    }
                    Availability::Stale { last, .. } => NativeSourceStateV1::Stale { last: *last },
                    Availability::Unknown => NativeSourceStateV1::Unknown,
                    Availability::Unsupported => NativeSourceStateV1::Unsupported,
                    Availability::TemporarilyUnavailable => {
                        NativeSourceStateV1::TemporarilyUnavailable
                    }
                };
                let entry = self
                    .sources
                    .entry(key(*organization, *resource))
                    .or_insert_with(|| NativeSourceV1 {
                        state,
                        confirmed: BTreeMap::new(),
                    });
                entry.state = state;
                if let Availability::Known { provenance, .. } = availability {
                    let observed_at = provenance.observed_at;
                    entry
                        .confirmed
                        .retain(|_, credit| credit.confirmed_at > observed_at);
                }
            }
        }
    }

    pub fn state(&self, organization: OrganizationId, resource: ResourceId) -> NativeSourceStateV1 {
        self.sources
            .get(&key(organization, resource))
            .map(|source| source.state)
            .unwrap_or(NativeSourceStateV1::Absent)
    }

    /// Native total, available only for a known state. `None` is not zero.
    pub fn total(&self, organization: OrganizationId, resource: ResourceId) -> Option<Quantity> {
        let source = self.sources.get(&key(organization, resource))?;
        let NativeSourceStateV1::Known { quantity } = source.state else {
            return None;
        };
        let mut scaled = quantity.scaled();
        for credit in source.confirmed.values() {
            scaled = scaled.checked_add(credit.delta)?;
        }
        Quantity::from_scaled(scaled)
    }

    pub fn confirmed_delta(&self, organization: OrganizationId, resource: ResourceId) -> i64 {
        self.sources
            .get(&key(organization, resource))
            .map(|source| source.confirmed.values().map(|credit| credit.delta).sum())
            .unwrap_or(0)
    }

    /// Credits FDE-only production. A native-authoritative source is refused so
    /// the same production cannot be counted once by the game and once by FDE.
    pub fn credit_fde_production(
        &mut self,
        organization: OrganizationId,
        resource: ResourceId,
        quantity: Quantity,
    ) -> Result<Quantity, NativeAuthorityError> {
        match self.state(organization, resource) {
            NativeSourceStateV1::Known { .. } | NativeSourceStateV1::Stale { .. } => {
                Err(NativeAuthorityError::NativeSourceAuthority)
            }
            NativeSourceStateV1::Unknown => Err(NativeAuthorityError::UnknownSource),
            NativeSourceStateV1::Unsupported => Err(NativeAuthorityError::UnsupportedSource),
            NativeSourceStateV1::TemporarilyUnavailable => {
                Err(NativeAuthorityError::TemporarilyUnavailable)
            }
            NativeSourceStateV1::Absent => {
                let synthetic = self
                    .synthetic
                    .entry(key(organization, resource))
                    .or_insert(0);
                let scaled = synthetic
                    .checked_add(quantity.scaled())
                    .ok_or(NativeAuthorityError::Overflow)?;
                if scaled < 0 {
                    return Err(NativeAuthorityError::Overflow);
                }
                *synthetic = scaled;
                Quantity::from_scaled(scaled).ok_or(NativeAuthorityError::Overflow)
            }
        }
    }

    pub fn synthetic(
        &self,
        organization: OrganizationId,
        resource: ResourceId,
    ) -> Option<Quantity> {
        self.synthetic
            .get(&key(organization, resource))
            .and_then(|scaled| Quantity::from_scaled(*scaled))
    }

    /// Credits a verified native delta exactly once per effect id, recording the
    /// confirmation tick so a later authoritative observation can absorb it.
    pub fn credit_confirmed_effect(
        &mut self,
        effect_id: &str,
        organization: OrganizationId,
        resource: ResourceId,
        delta_scaled: i64,
        confirmed_at: Tick,
    ) -> Result<i64, NativeAuthorityError> {
        let source = self
            .sources
            .get_mut(&key(organization, resource))
            .ok_or(NativeAuthorityError::UnknownSource)?;
        if let Some(existing) = source.confirmed.get(effect_id) {
            if existing.delta == delta_scaled {
                return Ok(existing.delta);
            }
            return Err(NativeAuthorityError::ConflictingCredit);
        }
        let NativeSourceStateV1::Known { quantity } = source.state else {
            return Err(match source.state {
                NativeSourceStateV1::Stale { .. } => NativeAuthorityError::StaleSource,
                NativeSourceStateV1::Unsupported => NativeAuthorityError::UnsupportedSource,
                NativeSourceStateV1::TemporarilyUnavailable => {
                    NativeAuthorityError::TemporarilyUnavailable
                }
                _ => NativeAuthorityError::UnknownSource,
            });
        };
        let mut scaled = quantity.scaled();
        for credit in source.confirmed.values() {
            scaled = scaled
                .checked_add(credit.delta)
                .ok_or(NativeAuthorityError::Overflow)?;
        }
        let next = scaled
            .checked_add(delta_scaled)
            .ok_or(NativeAuthorityError::Overflow)?;
        if next < 0 {
            return Err(NativeAuthorityError::Overflow);
        }
        source.confirmed.insert(
            effect_id.into(),
            NativeCreditV1 {
                delta: delta_scaled,
                confirmed_at,
            },
        );
        Ok(delta_scaled)
    }

    pub fn validate(&self) -> Result<(), NativeAuthorityError> {
        for (key, source) in &self.sources {
            let (organization, resource) = key
                .split_once(':')
                .ok_or(NativeAuthorityError::UnknownSource)?;
            organization
                .parse::<u64>()
                .map_err(|_| NativeAuthorityError::UnknownSource)?;
            resource
                .parse::<u64>()
                .map_err(|_| NativeAuthorityError::UnknownSource)?;
            if source.confirmed.keys().any(|id| id.trim().is_empty()) {
                return Err(NativeAuthorityError::ConflictingCredit);
            }
            if matches!(source.state, NativeSourceStateV1::Known { quantity } if quantity.scaled() < 0)
            {
                return Err(NativeAuthorityError::Overflow);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fde_environment_api::provenance;
    use fde_types::Tick;

    #[test]
    fn native_state_replaces_instead_of_accumulating() {
        let mut authority = NativeAuthorityV1::new();
        let snapshot = EnvironmentSnapshot {
            stock_observations: Some(BTreeMap::from([(
                OrganizationId(1),
                BTreeMap::from([(
                    ResourceId(7),
                    Availability::Known {
                        value: Quantity::from_scaled(10_000).unwrap(),
                        provenance: provenance(0, 9),
                    },
                )]),
            )])),
            ..EnvironmentSnapshot::default()
        };
        authority.observe(&snapshot);
        authority.observe(&snapshot);
        assert_eq!(
            authority.total(OrganizationId(1), ResourceId(7)),
            Some(Quantity::from_scaled(10_000).unwrap())
        );
        assert_eq!(
            authority.credit_fde_production(
                OrganizationId(1),
                ResourceId(7),
                Quantity::from_scaled(10_000).unwrap()
            ),
            Err(NativeAuthorityError::NativeSourceAuthority)
        );
    }

    #[test]
    fn stale_native_stock_is_never_used_as_current() {
        let mut authority = NativeAuthorityV1::new();
        let snapshot = EnvironmentSnapshot {
            stock_observations: Some(BTreeMap::from([(
                OrganizationId(1),
                BTreeMap::from([(
                    ResourceId(1),
                    Availability::Stale {
                        last: Quantity::ZERO,
                        provenance: provenance(0, 1),
                    },
                )]),
            )])),
            ..EnvironmentSnapshot::default()
        };
        authority.observe(&snapshot);
        assert_eq!(
            authority.state(OrganizationId(1), ResourceId(1)),
            NativeSourceStateV1::Stale {
                last: Quantity::ZERO
            }
        );
        assert_eq!(authority.total(OrganizationId(1), ResourceId(1)), None);
        let _ = Tick::ZERO;
    }
}
