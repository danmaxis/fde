//! Host-side native authority: which quantities the game already reports, and
//! which deltas FDE is allowed to credit.
//!
//! Native production is never added twice: a resource the world reports in its
//! stock observations is authoritative, so FDE production against it is refused
//! instead of being silently summed. Confirmed native effects are credited by
//! stable `effect_id`, so a redelivered confirmation cannot double-count either.
//!
//! # Baseline semantics
//!
//! A pre-effect baseline is the authoritative quantity at the last moment before
//! the effect may have mutated the game. A fresh `Known` report and an expired
//! `Stale { last }` report both carry that quantity; only states with no quantity
//! at all (`Absent`, `Unknown`, `Unsupported`, `TemporarilyUnavailable`) cannot
//! serve as a baseline, and a native intent against such a source is refused
//! before application rather than applied and reconciled later.
//!
//! A baseline is evidence of where the effect started, not evidence that the game
//! still holds it: a `Stale` baseline is an observation the host already knows is
//! out of date. Confirmation therefore credits only against a fresh `Known`
//! quantity (see [`NativeAuthorityV1::credit_confirmed_effect`]).
//!
//! # Credit retirement
//!
//! A credit stands in for FDE production the game has not re-reported yet. It is
//! retired — never re-added — as soon as a later authoritative report is evidence
//! that the game's own snapshot already contains it. Two rules apply, both in
//! [`NativeAuthorityV1::observe`]:
//!
//! 1. **Equality.** A `Known` report equal to the held quantity plus the
//!    outstanding credits, and a `Stale { last }` report whose `last` equals it,
//!    retire every credit on the source: the game reported exactly what the host
//!    believed, so the credits are already inside.
//! 2. **Freshness.** A `Known` report observed strictly after a credit was
//!    confirmed retires that credit. The game's economy may advance while the host
//!    is not looking (doc 14 §8), so a report taken after the effect necessarily
//!    includes whatever the game produced — including the credited delta. Ticks
//!    are evidence in this one direction only: a snapshot observed at or before
//!    `confirmed_at` is not proof of absorption, so a re-accepted pre-effect
//!    snapshot keeps the credit standing.
//!
//! # Deferral baseline trade-off (N-08)
//!
//! The baseline is captured once, at the first dispatch attempt, and is not
//! refreshed on later attempts. A failed attempt that did **not** mutate the game
//! therefore locks the baseline to the failed attempt: if the game reports an
//! unrelated change before the retry applies, the retry can absorb a delta the
//! game never received, so the reported total under-counts until the next
//! authoritative report. Refreshing the baseline on every attempt is the worse
//! error: when the failed attempt *did* mutate the game, the refreshed baseline
//! already contains the delta and crediting it again would double count
//! permanently. The one-shot baseline is the conservative choice: an over-count is
//! never acceptable, a brief under-count that the next report corrects is.
//!
//! Both N-08 orders are pinned by tests. With the growth reported *before* the
//! retry the confirmation sees `held == baseline + delta`, absorbs the delta and
//! never credits it. With the growth reported *after* the retry the confirmation
//! credits the delta and the next authoritative report (observed strictly after
//! `confirmed_at`) retires it. Neither order leaves a permanent over-count.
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

/// A delta the host credited for a confirmed native effect.
///
/// `confirmed_at` is the tick at which the confirmation was journaled. It is
/// audit metadata cross-checked against the journal at ingress, and it is also
/// evidence for retirement in **one** direction: a `Known` report observed strictly
/// after `confirmed_at` proves the game's snapshot was taken after the effect, so
/// the credit is retired. The converse does not hold — a report observed at or
/// before `confirmed_at` cannot prove whether the snapshot contains the delta, so
/// it never retires a credit by tick alone.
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
    /// A native intent needs an authoritative pre-effect quantity and the host has
    /// never observed one (or observed a state that carries no quantity). The host
    /// must observe the stock before the effect may be applied.
    NativeBaselineUnknown,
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
    /// A credit is retired (never counted twice) as soon as a later authoritative
    /// report proves the game's snapshot already contains it:
    ///
    /// - **Equality.** A `Known` report equal to what the authority currently
    ///   reports for the source — its held quantity plus every outstanding credit —
    ///   retires every credit. The same rule applies to a `Stale { last }` report
    ///   whose `last` equals that total, which is the state a runtime reaches after
    ///   a stale refresh and the only one ingress may see.
    /// - **Freshness.** A `Known` report *observed* at a tick strictly after a
    ///   credit's `confirmed_at` retires that credit: the snapshot was taken after
    ///   the effect, so the game's own economy (which may advance unseen, doc 14
    ///   §8) already had the chance to produce whatever the credit stood in for.
    ///   Ticks are evidence in this direction only. A report observed at or before
    ///   `confirmed_at` is not proof of absorption, so a re-accepted pre-effect
    ///   snapshot keeps the credit standing; equality alone cannot cover a stock
    ///   that moved between observations, and freshness cannot prove the converse.
    ///
    /// The observation tick comes from the report's `provenance`, never from its
    /// expiry: expiry only says when the host stopped trusting the value.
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
                let previous_total = match entry.state {
                    NativeSourceStateV1::Known { quantity } => entry
                        .confirmed
                        .values()
                        .try_fold(quantity.scaled(), |total, credit| {
                            total.checked_add(credit.delta)
                        }),
                    // A stale source keeps its last authoritative quantity, so the
                    // same consistency check still applies when the game reports a
                    // Known value again after an expiry gap.
                    NativeSourceStateV1::Stale { last } => entry
                        .confirmed
                        .values()
                        .try_fold(last.scaled(), |total, credit| {
                            total.checked_add(credit.delta)
                        }),
                    _ => None,
                };
                entry.state = state;
                match availability {
                    Availability::Known { value, provenance } => {
                        if previous_total == Some(value.scaled()) {
                            entry.confirmed.clear();
                        } else {
                            // A report observed after the confirmation is itself
                            // evidence that the effect is already inside.
                            let observed_at = provenance.observed_at;
                            entry
                                .confirmed
                                .retain(|_, credit| credit.confirmed_at >= observed_at);
                        }
                    }
                    // A stale report proves nothing about ticks, but it can still be
                    // the exact total the host believes; absorbing it there means the
                    // runtime never persists a pair that ingress would refuse.
                    Availability::Stale { last, .. } if previous_total == Some(last.scaled()) => {
                        entry.confirmed.clear();
                    }
                    _ => {}
                }
            }
        }
    }

    /// Quantity usable as a pre-effect baseline. A fresh `Known` report and an
    /// expired `Stale { last }` report both carry the last authoritative quantity,
    /// exactly as [`Self::observe`] treats `Stale.last` as the reported quantity.
    /// States that carry no quantity at all return `None`; `None` is not zero and a
    /// native intent against it must be refused before application.
    pub fn baseline_quantity(
        &self,
        organization: OrganizationId,
        resource: ResourceId,
    ) -> Option<i64> {
        match self.state(organization, resource) {
            NativeSourceStateV1::Known { quantity } => Some(quantity.scaled()),
            NativeSourceStateV1::Stale { last } => Some(last.scaled()),
            _ => None,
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

    /// Cumulative delta already credited for a source, or `None` if the credited
    /// deltas cannot be summed. A persisted credit list is untrusted input, so this
    /// accessor is checked exactly like [`Self::total`] and never wraps or panics.
    pub fn confirmed_delta(
        &self,
        organization: OrganizationId,
        resource: ResourceId,
    ) -> Option<i64> {
        let source = self.sources.get(&key(organization, resource))?;
        source
            .confirmed
            .values()
            .try_fold(0_i64, |total, credit| total.checked_add(credit.delta))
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
    /// confirmation tick so a later authoritative observation can retire it.
    ///
    /// Only a fresh `Known` source is creditable. A `Stale { last }` source is
    /// usable as a *baseline* — the effect did start from that quantity — but it is
    /// also the host's admission that the pre-effect stock is unknown, so a credit
    /// against it would be an unverifiable guess layered on a game that may have
    /// moved. Confirming while stale therefore stores no credit at all
    /// ([`NativeAuthorityError::NativeSourceAuthority`]); the next fresh report is
    /// authoritative and self-corrects either way. Under-counting briefly is
    /// acceptable, over-counting permanently is not.
    ///
    /// States with no quantity cannot be credited at all.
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
        let quantity = match source.state {
            NativeSourceStateV1::Known { quantity } => quantity.scaled(),
            // A stale quantity is the evidence that the pre-effect stock is
            // unknown: crediting it would stand in for a delta the game might
            // already report.
            NativeSourceStateV1::Stale { .. } => {
                return Err(NativeAuthorityError::NativeSourceAuthority);
            }
            NativeSourceStateV1::Unsupported => {
                return Err(NativeAuthorityError::UnsupportedSource);
            }
            NativeSourceStateV1::TemporarilyUnavailable => {
                return Err(NativeAuthorityError::TemporarilyUnavailable);
            }
            _ => return Err(NativeAuthorityError::UnknownSource),
        };
        let mut scaled = quantity;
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

    /// Whether [`Self::credit_confirmed_effect`] would grant a credit for this
    /// source right now. The pipeline asks before confirming so a stale source is
    /// journaled as confirmed but never credited, instead of failing after the
    /// game was already mutated.
    pub fn can_credit_now(&self, organization: OrganizationId, resource: ResourceId) -> bool {
        matches!(
            self.state(organization, resource),
            NativeSourceStateV1::Known { .. }
        )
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
            // The credited deltas are untrusted persisted input. The runtime can
            // never produce a sum it cannot represent, so a document that cannot be
            // summed is refused here instead of wrapping (or panicking) on read.
            source
                .confirmed
                .values()
                .try_fold(0_i64, |total, credit| total.checked_add(credit.delta))
                .ok_or(NativeAuthorityError::Overflow)?;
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

    /// PG1/PG2: the runtime never lets per-source credits overflow, but a
    /// persisted document can carry any pair. Reading it must not panic.
    fn overflowing_authority() -> NativeAuthorityV1 {
        NativeAuthorityV1 {
            sources: BTreeMap::from([(
                "1:7".into(),
                NativeSourceV1 {
                    state: NativeSourceStateV1::Known {
                        quantity: Quantity::ZERO,
                    },
                    confirmed: BTreeMap::from([
                        (
                            "a".into(),
                            NativeCreditV1 {
                                delta: 1 << 62,
                                confirmed_at: Tick::ZERO,
                            },
                        ),
                        (
                            "b".into(),
                            NativeCreditV1 {
                                delta: 1 << 62,
                                confirmed_at: Tick::ZERO,
                            },
                        ),
                    ]),
                },
            )]),
            synthetic: BTreeMap::new(),
        }
    }

    #[test]
    fn confirmed_delta_reports_an_overflow_instead_of_wrapping() {
        let authority = overflowing_authority();
        assert_eq!(
            authority.confirmed_delta(OrganizationId(1), ResourceId(7)),
            None,
            "confirmed_delta must report the overflow instead of panicking"
        );
        assert_eq!(
            authority.total(OrganizationId(1), ResourceId(7)),
            None,
            "the reported total is unavailable, never a wrapped value"
        );
        assert_eq!(
            authority.validate(),
            Err(NativeAuthorityError::Overflow),
            "an unrepresentable credit sum is refused at ingress"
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
