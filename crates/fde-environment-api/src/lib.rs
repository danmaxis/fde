//! Optional, deterministic environment observation contracts. No provider is required.
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const OBSERVATION_SCHEMA_VERSION: u16 = 1;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    pub source_id: String,
    pub source_game: String,
    pub observed_at: Tick,
    pub expires_at: Tick,
    pub scope: String,
    /// Confidence in thousandths, in [0, 1000].
    pub confidence: u16,
    pub schema_version: u16,
}

impl Provenance {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.source_id.trim().is_empty()
            || self.source_game.trim().is_empty()
            || self.scope.trim().is_empty()
        {
            return Err(ValidationError::EmptyProvenanceField);
        }
        if self.confidence > 1000 {
            return Err(ValidationError::ConfidenceOutOfRange);
        }
        if self.expires_at < self.observed_at {
            return Err(ValidationError::ExpiryBeforeObservation);
        }
        if self.schema_version != OBSERVATION_SCHEMA_VERSION {
            return Err(ValidationError::UnsupportedSchema(self.schema_version));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ValidationError {
    EmptyProvenanceField,
    ConfidenceOutOfRange,
    ExpiryBeforeObservation,
    UnsupportedSchema(u16),
    FutureObservation,
    InvalidJson(String),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Availability<T> {
    Known { value: T, provenance: Provenance },
    Unknown,
    Unsupported,
    TemporarilyUnavailable,
    Stale { last: T, provenance: Provenance },
}

impl<T> Availability<T> {
    pub fn known(value: T, provenance: Provenance) -> Result<Self, ValidationError> {
        provenance.validate()?;
        Ok(Self::Known { value, provenance })
    }
    pub fn from_observation(
        value: T,
        provenance: Provenance,
        schema_version: u16,
    ) -> Result<Self, ValidationError> {
        if schema_version != OBSERVATION_SCHEMA_VERSION {
            return Err(ValidationError::UnsupportedSchema(schema_version));
        }
        Self::known(value, provenance)
    }
    pub fn at(self, now: Tick) -> Self {
        match self {
            Self::Known { value, provenance } if now > provenance.expires_at => Self::Stale {
                last: value,
                provenance,
            },
            other => other,
        }
    }

    /// Validate the provenance of an observation and normalize expiry at `now`.
    ///
    /// This is the same contract `EnvironmentSnapshot::validated_at` applies:
    /// invalid provenance and an observation from the future are refused; an
    /// expired `Known` value becomes `Stale`, never `Unknown` and never zero.
    pub fn validated_at(self, now: Tick) -> Result<Self, ValidationError> {
        match self {
            Self::Known { value, provenance } => {
                provenance.validate()?;
                if now < provenance.observed_at {
                    return Err(ValidationError::FutureObservation);
                }
                Ok(Self::Known { value, provenance }.at(now))
            }
            Self::Stale { last, provenance } => {
                provenance.validate()?;
                if now < provenance.observed_at {
                    return Err(ValidationError::FutureObservation);
                }
                // An explicitly stale value stays stale even if the provenance
                // expiry has not passed for this tick.
                Ok(Self::Stale { last, provenance })
            }
            other => Ok(other),
        }
    }
}

pub fn provenance(observed: u64, expires: u64) -> Provenance {
    Provenance {
        source_id: "source".into(),
        source_game: "game".into(),
        observed_at: Tick::new(observed),
        expires_at: Tick::new(expires),
        scope: "world".into(),
        confidence: 1000,
        schema_version: OBSERVATION_SCHEMA_VERSION,
    }
}

/// Every field is optional to represent a partial provider; Some(empty) means supported and empty.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct EnvironmentSnapshot {
    pub locations: Option<BTreeMap<PersonId, Availability<LocationId>>>,
    pub travel_costs: Option<BTreeMap<LocationId, BTreeMap<LocationId, Availability<Quantity>>>>,
    pub opportunities: Option<BTreeMap<LocationId, Availability<Vec<Opportunity>>>>,
    pub facilities: Option<BTreeMap<LocationId, Availability<Vec<Facility>>>>,
    pub service_capacities:
        Option<BTreeMap<OrganizationId, BTreeMap<String, Availability<Quantity>>>>,
    pub stock_observations:
        Option<BTreeMap<OrganizationId, BTreeMap<ResourceId, Availability<Quantity>>>>,
}

/// Serde wire representation. Deserializing the public snapshot always passes through
/// intrinsic validation; tick-relative future/expiry checks remain in `validated_at`.
#[derive(Deserialize)]
struct EnvironmentSnapshotWire {
    locations: Option<BTreeMap<PersonId, Availability<LocationId>>>,
    travel_costs: Option<BTreeMap<LocationId, BTreeMap<LocationId, Availability<Quantity>>>>,
    opportunities: Option<BTreeMap<LocationId, Availability<Vec<Opportunity>>>>,
    facilities: Option<BTreeMap<LocationId, Availability<Vec<Facility>>>>,
    service_capacities: Option<BTreeMap<OrganizationId, BTreeMap<String, Availability<Quantity>>>>,
    stock_observations:
        Option<BTreeMap<OrganizationId, BTreeMap<ResourceId, Availability<Quantity>>>>,
}

impl<'de> Deserialize<'de> for EnvironmentSnapshot {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let wire = EnvironmentSnapshotWire::deserialize(deserializer)?;
        let snapshot = Self {
            locations: wire.locations,
            travel_costs: wire.travel_costs,
            opportunities: wire.opportunities,
            facilities: wire.facilities,
            service_capacities: wire.service_capacities,
            stock_observations: wire.stock_observations,
        };
        snapshot
            .validate()
            .map_err(|error| serde::de::Error::custom(format!("{error:?}")))?;
        Ok(snapshot)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Opportunity {
    pub descriptor: String,
    pub quantity: Option<Quantity>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Facility {
    pub descriptor: String,
    pub capacity: Option<Quantity>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Locations,
    TravelCosts,
    Opportunities,
    Facilities,
    ServiceCapacities,
    StockObservations,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fallback {
    Disable,
    Degraded,
    Error,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubsystemRequirement {
    pub name: String,
    pub required: Vec<Capability>,
    pub fallback: Fallback,
}
impl SubsystemRequirement {
    pub fn new(name: impl Into<String>, required: Vec<Capability>, fallback: Fallback) -> Self {
        Self {
            name: name.into(),
            required,
            fallback,
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SubsystemStatus {
    Enabled,
    Disabled { missing: Vec<Capability> },
    Degraded { missing: Vec<Capability> },
    Error { missing: Vec<Capability> },
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreflightResult {
    pub subsystem: String,
    pub status: SubsystemStatus,
}

pub fn preflight(
    requirements: &[SubsystemRequirement],
    snapshot: &EnvironmentSnapshot,
) -> Vec<PreflightResult> {
    requirements
        .iter()
        .map(|r| {
            let missing: Vec<_> = r
                .required
                .iter()
                .copied()
                .filter(|c| !snapshot.supports(*c))
                .collect();
            let status = if missing.is_empty() {
                SubsystemStatus::Enabled
            } else {
                match r.fallback {
                    Fallback::Disable => SubsystemStatus::Disabled { missing },
                    Fallback::Degraded => SubsystemStatus::Degraded { missing },
                    Fallback::Error => SubsystemStatus::Error { missing },
                }
            };
            PreflightResult {
                subsystem: r.name.clone(),
                status,
            }
        })
        .collect()
}
impl EnvironmentSnapshot {
    /// Parse an imported snapshot, validate every observation and normalize expiry at `now`.
    pub fn from_json(json: &str, now: Tick) -> Result<Self, ValidationError> {
        let wire: EnvironmentSnapshotWire =
            serde_json::from_str(json).map_err(|e| ValidationError::InvalidJson(e.to_string()))?;
        let snapshot = Self {
            locations: wire.locations,
            travel_costs: wire.travel_costs,
            opportunities: wire.opportunities,
            facilities: wire.facilities,
            service_capacities: wire.service_capacities,
            stock_observations: wire.stock_observations,
        };
        snapshot.validate()?;
        snapshot.validated_at(now)
    }

    /// Validate provenance and return a copy with expired Known values marked Stale.
    /// This tick-relative check is required after any deserialization: serde validates
    /// intrinsic provenance fields, but cannot know whether an observation is future or expired.
    pub fn validated_at(mut self, now: Tick) -> Result<Self, ValidationError> {
        fn normalize<T>(a: &mut Availability<T>, now: Tick) -> Result<(), ValidationError> {
            *a = std::mem::replace(a, Availability::Unknown).validated_at(now)?;
            Ok(())
        }
        if let Some(rows) = &mut self.locations {
            for a in rows.values_mut() {
                normalize(a, now)?;
            }
        }
        if let Some(rows) = &mut self.travel_costs {
            for inner in rows.values_mut() {
                for a in inner.values_mut() {
                    normalize(a, now)?;
                }
            }
        }
        if let Some(rows) = &mut self.opportunities {
            for a in rows.values_mut() {
                normalize(a, now)?;
            }
        }
        if let Some(rows) = &mut self.facilities {
            for a in rows.values_mut() {
                normalize(a, now)?;
            }
        }
        if let Some(rows) = &mut self.service_capacities {
            for inner in rows.values_mut() {
                for a in inner.values_mut() {
                    normalize(a, now)?;
                }
            }
        }
        if let Some(rows) = &mut self.stock_observations {
            for inner in rows.values_mut() {
                for a in inner.values_mut() {
                    normalize(a, now)?;
                }
            }
        }
        Ok(self)
    }

    pub fn validate(&self) -> Result<(), ValidationError> {
        fn check<T>(a: &Availability<T>) -> Result<(), ValidationError> {
            match a {
                Availability::Known { provenance, .. } | Availability::Stale { provenance, .. } => {
                    provenance.validate()
                }
                _ => Ok(()),
            }
        }
        if let Some(rows) = &self.locations {
            for a in rows.values() {
                check(a)?;
            }
        }
        if let Some(rows) = &self.travel_costs {
            for inner in rows.values() {
                for a in inner.values() {
                    check(a)?;
                }
            }
        }
        if let Some(rows) = &self.opportunities {
            for a in rows.values() {
                check(a)?;
            }
        }
        if let Some(rows) = &self.facilities {
            for a in rows.values() {
                check(a)?;
            }
        }
        if let Some(rows) = &self.service_capacities {
            for inner in rows.values() {
                for a in inner.values() {
                    check(a)?;
                }
            }
        }
        if let Some(rows) = &self.stock_observations {
            for inner in rows.values() {
                for a in inner.values() {
                    check(a)?;
                }
            }
        }
        Ok(())
    }
    fn supports(&self, c: Capability) -> bool {
        match c {
            Capability::Locations => self.locations.is_some(),
            Capability::TravelCosts => self.travel_costs.is_some(),
            Capability::Opportunities => self.opportunities.is_some(),
            Capability::Facilities => self.facilities.is_some(),
            Capability::ServiceCapacities => self.service_capacities.is_some(),
            Capability::StockObservations => self.stock_observations.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn availability_states_and_expiry_are_distinct() {
        let now = Tick::new(5);
        let known = Availability::known(7, provenance(5, 5)).unwrap();
        assert!(matches!(
            known.clone().at(now),
            Availability::Known { value: 7, .. }
        ));
        assert!(matches!(
            known.at(Tick::new(6)),
            Availability::Stale { last: 7, .. }
        ));
        assert!(matches!(Availability::<u8>::Unknown, Availability::Unknown));
        assert!(matches!(
            Availability::<u8>::Unsupported,
            Availability::Unsupported
        ));
        assert!(matches!(
            Availability::<u8>::TemporarilyUnavailable,
            Availability::TemporarilyUnavailable
        ));
    }

    #[test]
    fn rejects_invalid_provenance_and_schema() {
        let mut p = provenance(1, 2);
        p.confidence = 1001;
        assert!(Availability::known(1, p).is_err());
        let p = provenance(2, 1);
        assert!(Availability::known(1, p).is_err());
        assert!(Availability::<u8>::from_observation(1, provenance(1, 2), 99).is_err());
    }

    #[test]
    fn partial_capabilities_and_no_implicit_stock_generation() {
        let snapshot = EnvironmentSnapshot {
            locations: Some(BTreeMap::new()),
            ..EnvironmentSnapshot::default()
        };
        let report = preflight(
            &[SubsystemRequirement::new(
                "migration",
                vec![Capability::Locations],
                Fallback::Disable,
            )],
            &snapshot,
        );
        assert!(matches!(report[0].status, SubsystemStatus::Enabled));
        assert!(snapshot.stock_observations.is_none());
        let report = preflight(
            &[SubsystemRequirement::new(
                "gathering",
                vec![Capability::Opportunities],
                Fallback::Degraded,
            )],
            &snapshot,
        );
        assert!(matches!(report[0].status, SubsystemStatus::Degraded { .. }));
        let requirements =
            [Fallback::Disable, Fallback::Degraded, Fallback::Error].map(|fallback| {
                SubsystemRequirement::new("missing", vec![Capability::Opportunities], fallback)
            });
        let report = preflight(&requirements, &snapshot);
        assert!(matches!(report[0].status, SubsystemStatus::Disabled { .. }));
        assert!(matches!(report[1].status, SubsystemStatus::Degraded { .. }));
        assert!(matches!(report[2].status, SubsystemStatus::Error { .. }));
    }

    #[test]
    fn zero_unknown_unsupported_temporary_and_stale_are_distinct() {
        let now = Tick::new(3);
        let zero = Availability::Known {
            value: Quantity::ZERO,
            provenance: provenance(0, 3),
        }
        .at(now);
        let stale = Availability::Known {
            value: Quantity::ZERO,
            provenance: provenance(0, 2),
        }
        .at(now);
        let states = [
            zero,
            Availability::<Quantity>::Unknown,
            Availability::Unsupported,
            Availability::TemporarilyUnavailable,
            stale,
        ];
        assert!(matches!(states[0], Availability::Known { value, .. } if value == Quantity::ZERO));
        assert!(matches!(states[1], Availability::Unknown));
        assert!(matches!(states[2], Availability::Unsupported));
        assert!(matches!(states[3], Availability::TemporarilyUnavailable));
        assert!(matches!(states[4], Availability::Stale { last, .. } if last == Quantity::ZERO));
    }

    #[test]
    fn validated_ingress_normalizes_all_nested_expired_observations() {
        let json = full_snapshot_json();
        let snapshot = EnvironmentSnapshot::from_json(&json, Tick::new(10)).unwrap();
        fn stale<T>(a: &Availability<T>) -> bool {
            matches!(a, Availability::Stale { .. })
        }
        assert!(stale(&snapshot.locations.as_ref().unwrap()[&PersonId(1)]));
        assert!(stale(
            &snapshot.travel_costs.as_ref().unwrap()[&LocationId(1)][&LocationId(2)]
        ));
        assert!(stale(
            &snapshot.opportunities.as_ref().unwrap()[&LocationId(1)]
        ));
        assert!(matches!(
            snapshot.facilities.as_ref().unwrap()[&LocationId(1)],
            Availability::Stale { .. }
        ));
        assert!(stale(
            &snapshot.service_capacities.as_ref().unwrap()[&OrganizationId(1)]["service"]
        ));
        assert!(stale(
            &snapshot.stock_observations.as_ref().unwrap()[&OrganizationId(1)][&ResourceId(1)]
        ));
        assert_eq!(
            EnvironmentSnapshot::from_json(
                &serde_json::to_string(&snapshot).unwrap(),
                Tick::new(10)
            )
            .unwrap(),
            snapshot
        );
    }

    #[test]
    fn ingress_rejects_future_observations_and_invalid_snapshot_provenance() {
        let json = full_snapshot_json()
            .replace("\"observed_at\":0", "\"observed_at\":11")
            .replace("\"expires_at\":5", "\"expires_at\":11");
        assert_eq!(
            EnvironmentSnapshot::from_json(&json, Tick::new(10)).unwrap_err(),
            ValidationError::FutureObservation
        );
        let json = full_snapshot_json().replace("\"confidence\":1000", "\"confidence\":1001");
        assert_eq!(
            EnvironmentSnapshot::from_json(&json, Tick::new(10)).unwrap_err(),
            ValidationError::ConfidenceOutOfRange
        );
        let json = full_snapshot_json().replace("\"schema_version\":1", "\"schema_version\":8");
        assert!(matches!(
            EnvironmentSnapshot::from_json(&json, Tick::new(10)),
            Err(ValidationError::UnsupportedSchema(8))
        ));
    }

    #[test]
    fn direct_deserialization_rejects_intrinsically_invalid_provenance() {
        for bad in [
            full_snapshot_json().replace("\"confidence\":1000", "\"confidence\":1001"),
            full_snapshot_json().replace("\"schema_version\":1", "\"schema_version\":8"),
            full_snapshot_json().replace("\"expires_at\":5", "\"expires_at\":-1"),
        ] {
            assert!(serde_json::from_str::<EnvironmentSnapshot>(&bad).is_err());
        }
    }

    fn full_snapshot_json() -> String {
        let q = Quantity::ZERO;
        let a = Availability::Known {
            value: q,
            provenance: provenance(0, 5),
        };
        let s = EnvironmentSnapshot {
            locations: Some(BTreeMap::from([(
                PersonId(1),
                Availability::Known {
                    value: LocationId(2),
                    provenance: provenance(0, 5),
                },
            )])),
            travel_costs: Some(BTreeMap::from([(
                LocationId(1),
                BTreeMap::from([(LocationId(2), a.clone())]),
            )])),
            opportunities: Some(BTreeMap::from([(
                LocationId(1),
                Availability::Known {
                    value: vec![Opportunity {
                        descriptor: "potential".into(),
                        quantity: None,
                    }],
                    provenance: provenance(0, 5),
                },
            )])),
            facilities: Some(BTreeMap::from([(
                LocationId(1),
                Availability::Known {
                    value: vec![Facility {
                        descriptor: "facility".into(),
                        capacity: None,
                    }],
                    provenance: provenance(0, 5),
                },
            )])),
            service_capacities: Some(BTreeMap::from([(
                OrganizationId(1),
                BTreeMap::from([("service".into(), a.clone())]),
            )])),
            stock_observations: Some(BTreeMap::from([(
                OrganizationId(1),
                BTreeMap::from([(ResourceId(1), a)]),
            )])),
        };
        serde_json::to_string(&s).unwrap()
    }
}
