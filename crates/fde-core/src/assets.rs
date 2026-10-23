//! Canonical institutional asset identities and explicit economy-contract bindings.
//!
//! This registry records references only; it never changes economy balances or contracts.
use crate::economy::{AccountOwner, ContractId, Economy};
use fde_types::{LocationId, OrganizationId, Tick};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct AssetId(String);

impl<'de> Deserialize<'de> for AssetId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

impl AssetId {
    pub fn new(value: impl Into<String>) -> Result<Self, AssetError> {
        let value = value.into();
        if !valid_token(&value, 128) {
            return Err(AssetError::Malformed("asset id"));
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AssetDescription {
    pub type_name: String,
    pub metadata: serde_json::Value,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct OwnershipRecord {
    pub sequence: u64,
    pub owner: OrganizationId,
    pub tick: Tick,
    pub cause: String,
    pub operation_boundary: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    id: AssetId,
    owner: OrganizationId,
    location: Option<LocationId>,
    description: AssetDescription,
    history: Vec<OwnershipRecord>,
}
impl Asset {
    pub fn id(&self) -> &AssetId {
        &self.id
    }
    pub fn owner(&self) -> OrganizationId {
        self.owner
    }
    pub fn location(&self) -> Option<LocationId> {
        self.location
    }
    pub fn description(&self) -> &AssetDescription {
        &self.description
    }
    pub fn history(&self) -> &[OwnershipRecord] {
        &self.history
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct BindingKey {
    pub organization: OrganizationId,
    pub label: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Binding {
    organization: OrganizationId,
    label: String,
    asset: AssetId,
    contract: ContractId,
}
impl Binding {
    pub fn new(
        organization: OrganizationId,
        label: impl Into<String>,
        asset: AssetId,
        contract: ContractId,
    ) -> Self {
        Self {
            organization,
            label: label.into(),
            asset,
            contract,
        }
    }
    pub fn organization(&self) -> OrganizationId {
        self.organization
    }
    pub fn label(&self) -> &str {
        &self.label
    }
    pub fn asset(&self) -> &AssetId {
        &self.asset
    }
    pub fn contract(&self) -> ContractId {
        self.contract
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OwnershipChange {
    pub asset: AssetId,
    pub expected_owner: OrganizationId,
    pub new_owner: OrganizationId,
    pub tick: Tick,
    pub cause: String,
    pub operation_boundary: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct AssetRegistry {
    version: u32,
    next_sequence: u64,
    assets: BTreeMap<AssetId, Asset>,
    bindings: Vec<Binding>,
}

#[derive(Deserialize)]
struct AssetRegistryWire {
    version: u32,
    next_sequence: u64,
    assets: BTreeMap<AssetId, Asset>,
    bindings: Vec<Binding>,
}

impl<'de> Deserialize<'de> for AssetRegistry {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let wire = AssetRegistryWire::deserialize(deserializer)?;
        let registry = Self {
            version: wire.version,
            next_sequence: wire.next_sequence,
            assets: wire.assets,
            bindings: wire.bindings,
        };
        registry
            .validate_intrinsic()
            .map_err(serde::de::Error::custom)?;
        Ok(registry)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AssetError {
    Malformed(&'static str),
    UnknownOrganization,
    UnknownAsset,
    UnknownContract,
    ContractNotOwned,
    Duplicate,
    InvalidState,
    Overflow,
    Json(String),
}
impl std::fmt::Display for AssetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for AssetError {}

fn valid_token(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && s.trim() == s && !s.chars().any(char::is_control)
}
fn validate_binding(
    binding: &Binding,
    assets: &BTreeMap<AssetId, Asset>,
    known: &BTreeSet<OrganizationId>,
    economy: &Economy,
) -> Result<(), AssetError> {
    if !known.contains(&binding.organization) {
        return Err(AssetError::UnknownOrganization);
    }
    if !valid_token(&binding.label, 128) {
        return Err(AssetError::Malformed("binding label"));
    }
    let asset = assets.get(&binding.asset).ok_or(AssetError::UnknownAsset)?;
    if asset.owner != binding.organization {
        return Err(AssetError::InvalidState);
    }
    let contract = economy
        .contracts
        .get(&binding.contract)
        .ok_or(AssetError::UnknownContract)?;
    let party = |account| {
        economy
            .accounts
            .get(&account)
            .is_some_and(|a| a.owner == AccountOwner::Organization(binding.organization))
    };
    if !party(contract.customer) && !party(contract.provider) {
        return Err(AssetError::ContractNotOwned);
    }
    Ok(())
}

impl AssetRegistry {
    pub fn new() -> Self {
        Self {
            version: SCHEMA_VERSION,
            next_sequence: 1,
            assets: BTreeMap::new(),
            bindings: Vec::new(),
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn declare_asset(
        &mut self,
        id: AssetId,
        owner: OrganizationId,
        location: Option<LocationId>,
        description: AssetDescription,
        tick: Tick,
        cause: impl Into<String>,
        operation_boundary: u64,
    ) -> Result<(), AssetError> {
        let cause = cause.into();
        if self.version != SCHEMA_VERSION
            || !valid_token(&description.type_name, 128)
            || !valid_token(&cause, 256)
        {
            return Err(AssetError::Malformed("asset declaration"));
        }
        if self.assets.contains_key(&id) {
            return Err(AssetError::Duplicate);
        }
        let seq = self.next_sequence;
        self.next_sequence = seq.checked_add(1).ok_or(AssetError::Overflow)?;
        let record = OwnershipRecord {
            sequence: seq,
            owner,
            tick,
            cause,
            operation_boundary,
        };
        self.assets.insert(
            id.clone(),
            Asset {
                id,
                owner,
                location,
                description,
                history: vec![record],
            },
        );
        Ok(())
    }
    pub fn asset(&self, id: &AssetId) -> Option<&Asset> {
        self.assets.get(id)
    }
    pub fn binding(&self, organization: OrganizationId, label: &str) -> Option<&Binding> {
        self.bindings
            .iter()
            .find(|b| b.organization == organization && b.label == label)
    }
    pub fn history(&self, id: &AssetId) -> Option<&[OwnershipRecord]> {
        self.assets.get(id).map(|a| a.history.as_slice())
    }
    pub fn bind(
        &mut self,
        binding: Binding,
        known: &BTreeSet<OrganizationId>,
        economy: &Economy,
    ) -> Result<(), AssetError> {
        validate_binding(&binding, &self.assets, known, economy)?;
        let key = BindingKey {
            organization: binding.organization,
            label: binding.label.clone(),
        };
        if let Some(old) = self
            .bindings
            .iter()
            .find(|b| b.organization == key.organization && b.label == key.label)
        {
            if old == &binding {
                return Ok(());
            }
            return Err(AssetError::Duplicate);
        }
        self.bindings.push(binding);
        self.bindings
            .sort_by(|a, b| (a.organization, &a.label).cmp(&(b.organization, &b.label)));
        Ok(())
    }
    pub fn remap_batch(
        &mut self,
        changes: &[OwnershipChange],
        bindings: &[Binding],
        before: &Economy,
        after: &Economy,
        known: &BTreeSet<OrganizationId>,
    ) -> Result<(), AssetError> {
        let mut next = self.clone();
        for binding in &self.bindings {
            validate_binding(binding, &self.assets, known, before)?;
        }
        let mut seen = BTreeSet::new();
        let mut transfers = BTreeMap::new();
        for change in changes {
            if !seen.insert(change.asset.clone())
                || !known.contains(&change.expected_owner)
                || !known.contains(&change.new_owner)
            {
                return Err(AssetError::UnknownOrganization);
            }
            if !valid_token(&change.cause, 256) {
                return Err(AssetError::Malformed("ownership cause"));
            }
            let asset = next
                .assets
                .get_mut(&change.asset)
                .ok_or(AssetError::UnknownAsset)?;
            if asset.owner != change.expected_owner
                || asset.history.last().is_some_and(|h| {
                    (change.tick, change.operation_boundary) < (h.tick, h.operation_boundary)
                })
            {
                return Err(AssetError::InvalidState);
            }
            let sequence = next.next_sequence;
            next.next_sequence = sequence.checked_add(1).ok_or(AssetError::Overflow)?;
            transfers.insert(
                change.asset.clone(),
                (change.expected_owner, change.new_owner),
            );
            asset.owner = change.new_owner;
            asset.history.push(OwnershipRecord {
                sequence,
                owner: change.new_owner,
                tick: change.tick,
                cause: change.cause.clone(),
                operation_boundary: change.operation_boundary,
            });
        }

        // Carry unchanged local labels to the new owner unless the caller supplies
        // an explicit replacement binding for that asset and successor.
        let explicit: BTreeSet<_> = bindings
            .iter()
            .map(|b| (b.organization, b.asset.clone()))
            .collect();
        let mut carried = Vec::new();
        next.bindings.retain(|binding| {
            let Some((old_owner, new_owner)) = transfers.get(&binding.asset) else {
                return true;
            };
            if binding.organization != *old_owner {
                return true;
            }
            if !explicit.contains(&(*new_owner, binding.asset.clone())) {
                let mut moved = binding.clone();
                moved.organization = *new_owner;
                carried.push(moved);
            }
            false
        });
        next.bindings.extend(carried);

        for binding in bindings {
            validate_binding(binding, &next.assets, known, after)?;
        }
        for binding in bindings {
            let key = BindingKey {
                organization: binding.organization,
                label: binding.label.clone(),
            };
            if let Some(old) = next
                .bindings
                .iter()
                .find(|b| b.organization == key.organization && b.label == key.label)
            {
                if old != binding {
                    return Err(AssetError::Duplicate);
                }
            } else {
                next.bindings.push(binding.clone());
            }
        }
        next.bindings
            .sort_by(|a, b| (a.organization, &a.label).cmp(&(b.organization, &b.label)));
        next.validate_intrinsic()?;
        for binding in &next.bindings {
            validate_binding(binding, &next.assets, known, after)?;
        }
        *self = next;
        Ok(())
    }
    pub fn from_json_with_context(
        json: &str,
        known: &BTreeSet<OrganizationId>,
        economy: &Economy,
    ) -> Result<Self, AssetError> {
        let registry: Self =
            serde_json::from_str(json).map_err(|e| AssetError::Json(e.to_string()))?;
        registry.validate(known, economy)?;
        Ok(registry)
    }
    pub fn validate(
        &self,
        known: &BTreeSet<OrganizationId>,
        economy: &Economy,
    ) -> Result<(), AssetError> {
        self.validate_intrinsic()?;
        if self
            .assets
            .values()
            .flat_map(|asset| &asset.history)
            .any(|event| !known.contains(&event.owner))
        {
            return Err(AssetError::UnknownOrganization);
        }
        for binding in &self.bindings {
            validate_binding(binding, &self.assets, known, economy)?;
        }
        Ok(())
    }

    fn validate_intrinsic(&self) -> Result<(), AssetError> {
        if self.version != SCHEMA_VERSION || self.next_sequence == 0 {
            return Err(AssetError::InvalidState);
        }
        let mut max_seq = 0;
        let mut sequences = BTreeSet::new();
        for (id, asset) in &self.assets {
            if id != &asset.id
                || !valid_token(id.as_str(), 128)
                || !valid_token(&asset.description.type_name, 128)
                || asset.history.is_empty()
                || asset.owner != asset.history.last().unwrap().owner
            {
                return Err(AssetError::InvalidState);
            }
            let mut prev = 0;
            let mut prior_time = None;
            for event in &asset.history {
                if event.sequence <= prev
                    || event.sequence >= self.next_sequence
                    || !sequences.insert(event.sequence)
                    || !valid_token(&event.cause, 256)
                    || prior_time.is_some_and(|time| (event.tick, event.operation_boundary) < time)
                {
                    return Err(AssetError::InvalidState);
                }
                prev = event.sequence;
                max_seq = max_seq.max(prev);
                prior_time = Some((event.tick, event.operation_boundary));
            }
        }
        let expected_next = u64::try_from(sequences.len())
            .ok()
            .and_then(|count| count.checked_add(1))
            .ok_or(AssetError::Overflow)?;
        if max_seq >= self.next_sequence || self.next_sequence != expected_next {
            return Err(AssetError::InvalidState);
        }
        let mut binding_keys = BTreeSet::new();
        for binding in &self.bindings {
            if !binding_keys.insert((binding.organization, binding.label.clone())) {
                return Err(AssetError::Duplicate);
            }
            if !valid_token(&binding.label, 128) {
                return Err(AssetError::Malformed("binding label"));
            }
            let asset = self
                .assets
                .get(&binding.asset)
                .ok_or(AssetError::UnknownAsset)?;
            if asset.owner != binding.organization {
                return Err(AssetError::InvalidState);
            }
        }
        Ok(())
    }
}
impl Default for AssetRegistry {
    fn default() -> Self {
        Self::new()
    }
}
