//! Save/epoch-bound adapter capability registry.
//!
//! A declaration is only valid for the save identity and content epoch it was
//! published for. Re-declaring different capabilities inside the same epoch is
//! refused: silently widening or narrowing a live adapter would make replay and
//! manual balancing unauditable.
use super::protocol::{AdapterFaultV1, CapabilityDeclarationV1};
use crate::SaveIdentity;
use fde_types::Tick;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const ADAPTER_REGISTRY_SCHEMA_VERSION: u16 = 1;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterRegistrationV1 {
    pub declaration: CapabilityDeclarationV1,
    pub registered_at: Tick,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterRegistryV1 {
    pub schema_version: u16,
    pub save: SaveIdentity,
    registrations: BTreeMap<String, AdapterRegistrationV1>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RegistrationError {
    UnsupportedSchema(u16),
    Invalid(String),
    Protocol(AdapterFaultV1),
    SaveMismatch,
    EpochMismatch,
    FutureDeclaration,
    UnknownAdapter(String),
    ConflictingRedeclaration(String),
}

impl AdapterRegistryV1 {
    pub fn new(save: SaveIdentity) -> Self {
        Self {
            schema_version: ADAPTER_REGISTRY_SCHEMA_VERSION,
            save,
            registrations: BTreeMap::new(),
        }
    }

    pub fn save(&self) -> &SaveIdentity {
        &self.save
    }

    pub fn len(&self) -> usize {
        self.registrations.len()
    }

    pub fn is_empty(&self) -> bool {
        self.registrations.is_empty()
    }

    pub fn get(&self, adapter_id: &str) -> Option<&AdapterRegistrationV1> {
        self.registrations.get(adapter_id)
    }

    pub fn declarations(&self) -> impl Iterator<Item = &CapabilityDeclarationV1> {
        self.registrations
            .values()
            .map(|registration| &registration.declaration)
    }

    pub fn register(
        &mut self,
        declaration: CapabilityDeclarationV1,
        now: Tick,
    ) -> Result<(), RegistrationError> {
        if self.schema_version != ADAPTER_REGISTRY_SCHEMA_VERSION {
            return Err(RegistrationError::UnsupportedSchema(self.schema_version));
        }
        declaration
            .validate()
            .map_err(RegistrationError::Protocol)?;
        let binding = &declaration.identity.save;
        if binding.save_id != self.save.save_id {
            return Err(RegistrationError::SaveMismatch);
        }
        if binding.epoch != self.save.epoch {
            return Err(RegistrationError::EpochMismatch);
        }
        if declaration.declared_at > now {
            return Err(RegistrationError::FutureDeclaration);
        }
        let adapter_id = declaration.identity.adapter_id.clone();
        match self.registrations.get(&adapter_id) {
            Some(existing) if existing.declaration == declaration => return Ok(()),
            Some(_) => {
                return Err(RegistrationError::ConflictingRedeclaration(adapter_id));
            }
            None => {}
        }
        self.registrations.insert(
            adapter_id,
            AdapterRegistrationV1 {
                declaration,
                registered_at: now,
            },
        );
        Ok(())
    }

    /// Re-validates the binding at use time, not only at registration time.
    pub fn require(
        &self,
        adapter_id: &str,
        save: &SaveIdentity,
    ) -> Result<&AdapterRegistrationV1, RegistrationError> {
        if &self.save != save {
            return Err(RegistrationError::SaveMismatch);
        }
        let registration = self
            .registrations
            .get(adapter_id)
            .ok_or_else(|| RegistrationError::UnknownAdapter(adapter_id.into()))?;
        if !registration.declaration.identity.save.matches(save) {
            return Err(RegistrationError::EpochMismatch);
        }
        Ok(registration)
    }

    pub fn to_json(&self) -> Result<String, RegistrationError> {
        serde_json::to_string(self).map_err(|error| RegistrationError::Invalid(error.to_string()))
    }

    /// Validates the whole registry against the expected save before returning it.
    pub fn from_json(
        json: &str,
        expected_save: SaveIdentity,
        now: Tick,
    ) -> Result<Self, RegistrationError> {
        let registry: Self = serde_json::from_str(json)
            .map_err(|error| RegistrationError::Invalid(error.to_string()))?;
        if registry.schema_version != ADAPTER_REGISTRY_SCHEMA_VERSION {
            return Err(RegistrationError::UnsupportedSchema(
                registry.schema_version,
            ));
        }
        if registry.save != expected_save {
            return Err(RegistrationError::SaveMismatch);
        }
        let mut validated = Self::new(expected_save.clone());
        for (adapter_id, registration) in &registry.registrations {
            if &registration.declaration.identity.adapter_id != adapter_id {
                return Err(RegistrationError::Invalid(
                    "registration key does not match identity".into(),
                ));
            }
            if registration.registered_at > now {
                return Err(RegistrationError::FutureDeclaration);
            }
            validated.register(registration.declaration.clone(), registration.registered_at)?;
        }
        Ok(validated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Capability;
    use crate::adapter::protocol::{
        ADAPTER_API_VERSION, ADAPTER_PROTOCOL_SCHEMA_VERSION, ADAPTER_PROTOCOL_VERSION,
        AdapterIdentityV1, AdapterSaveBindingV1,
    };

    fn save(epoch: &str) -> SaveIdentity {
        SaveIdentity {
            save_id: "save-03".into(),
            epoch: epoch.into(),
        }
    }

    fn declaration(epoch: &str) -> CapabilityDeclarationV1 {
        CapabilityDeclarationV1 {
            schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
            identity: AdapterIdentityV1 {
                schema_version: ADAPTER_PROTOCOL_SCHEMA_VERSION,
                adapter_id: "lab".into(),
                api_version: ADAPTER_API_VERSION,
                protocol_version: ADAPTER_PROTOCOL_VERSION,
                content_version: 1,
                save: AdapterSaveBindingV1 {
                    save_id: "save-03".into(),
                    epoch: epoch.into(),
                },
            },
            declared_at: Tick::new(1),
            capabilities: BTreeMap::from([("adjust_budget".into(), Capability::Supported)]),
            native_authoritative: Default::default(),
        }
    }

    #[test]
    fn registry_rejects_foreign_epoch_and_conflicting_redeclaration() {
        let mut registry = AdapterRegistryV1::new(save("epoch-01"));
        registry
            .register(declaration("epoch-01"), Tick::new(2))
            .unwrap();
        registry
            .register(declaration("epoch-01"), Tick::new(2))
            .unwrap();
        assert_eq!(registry.len(), 1);
        assert_eq!(
            registry.register(declaration("epoch-00"), Tick::new(2)),
            Err(RegistrationError::EpochMismatch)
        );
        let mut changed = declaration("epoch-01");
        changed.identity.content_version = 2;
        assert_eq!(
            registry.register(changed, Tick::new(2)),
            Err(RegistrationError::ConflictingRedeclaration("lab".into()))
        );
    }

    #[test]
    fn registry_ingress_revalidates_every_registration() {
        let mut registry = AdapterRegistryV1::new(save("epoch-01"));
        registry
            .register(declaration("epoch-01"), Tick::new(2))
            .unwrap();
        let json = registry.to_json().unwrap();
        assert_eq!(
            AdapterRegistryV1::from_json(&json, save("epoch-00"), Tick::new(2)),
            Err(RegistrationError::SaveMismatch)
        );
        let mut wire: serde_json::Value = serde_json::from_str(&json).unwrap();
        wire["registrations"]["lab"]["declaration"]["identity"]["save"]["epoch"] =
            serde_json::Value::from("epoch-09");
        assert!(
            AdapterRegistryV1::from_json(&wire.to_string(), save("epoch-01"), Tick::new(2))
                .is_err()
        );
        assert!(AdapterRegistryV1::from_json(&json, save("epoch-01"), Tick::new(2)).is_ok());
    }
}
