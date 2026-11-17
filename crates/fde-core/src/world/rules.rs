//! Immutable, validated snapshots of the rules and actor bindings under which
//! actions were agreed.
use serde::{Deserialize, Serialize};

use super::{
    ActionBinding, ActorBinding, LifecyclePolicy, OperationalConfig, ServiceBinding,
    ServiceDefinition, World, WorldError,
};
use crate::{
    economy::AccountOwner,
    people::{ActionTemplateConfig, DecisionConfig},
};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RulesSnapshot {
    pub revision: u64,
    pub captured_at: fde_types::Tick,
    pub ledger_boundary: u64,
    pub ownership_sequence: u64,
    pub actions: ActionTemplateConfig,
    pub decisions: DecisionConfig,
    pub actors: std::collections::BTreeMap<fde_types::PersonId, ActorBinding>,
    pub bindings: Vec<ActionBinding>,
    pub lifecycle_policy: LifecyclePolicy,
    /// Group identities already present when this rules revision was captured.
    #[serde(default)]
    pub existing_internal_group_ids: std::collections::BTreeSet<u64>,
    #[serde(default)]
    pub operations: OperationalConfig,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub service_definitions: Vec<ServiceDefinition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub service_bindings: Vec<ServiceBinding>,
}

// A typed wire preserves JSON's numeric-ID map-key decoding; flattening an
// arbitrary snapshot through Serde content loses that decoding for actor IDs.
#[derive(Deserialize)]
struct RulesSnapshotWire {
    revision: u64,
    captured_at: fde_types::Tick,
    ledger_boundary: u64,
    ownership_sequence: u64,
    actions: ActionTemplateConfig,
    decisions: DecisionConfig,
    actors: std::collections::BTreeMap<fde_types::PersonId, ActorBinding>,
    bindings: Vec<ActionBinding>,
    lifecycle_policy: LifecyclePolicy,
    #[serde(default, deserialize_with = "super::wire::explicit")]
    existing_internal_group_ids: Option<std::collections::BTreeSet<u64>>,
    #[serde(default)]
    operations: OperationalConfig,
    #[serde(default)]
    service_definitions: Vec<ServiceDefinition>,
    #[serde(default)]
    service_bindings: Vec<ServiceBinding>,
}

pub(super) fn deserialize_rules_history<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<super::wire::GroupWitnessWire<RulesSnapshot>>, D::Error> {
    let records = Vec::<RulesSnapshotWire>::deserialize(deserializer)?;
    Ok(records
        .into_iter()
        .map(|record| super::wire::GroupWitnessWire {
            existing_internal_group_ids: record.existing_internal_group_ids,
            state: RulesSnapshot {
                revision: record.revision,
                captured_at: record.captured_at,
                ledger_boundary: record.ledger_boundary,
                ownership_sequence: record.ownership_sequence,
                actions: record.actions,
                decisions: record.decisions,
                actors: record.actors,
                bindings: record.bindings,
                lifecycle_policy: record.lifecycle_policy,
                existing_internal_group_ids: std::collections::BTreeSet::new(),
                operations: record.operations,
                service_definitions: record.service_definitions,
                service_bindings: record.service_bindings,
            },
        })
        .collect())
}

impl World {
    pub(super) fn capture_rules_snapshot(&mut self) -> Result<(), WorldError> {
        let ledger_boundary = self.economy.ledger.last().map_or(0, |entry| entry.id.0);
        let ownership_sequence = self
            .economy
            .ownership_history
            .values()
            .flat_map(|events| events.iter().map(|event| event.sequence))
            .max()
            .unwrap_or(0);
        let snapshot = RulesSnapshot {
            revision: self.rules_revision,
            captured_at: self.tick,
            ledger_boundary,
            ownership_sequence,
            actions: self.actions.clone(),
            decisions: self.decisions.clone(),
            actors: self.actors.clone(),
            bindings: self.bindings.clone(),
            lifecycle_policy: self.lifecycle_policy.clone(),
            existing_internal_group_ids: self
                .institutions
                .internal_groups
                .keys()
                .copied()
                .collect(),
            operations: self.operations.clone(),
            service_definitions: self.service_store.definitions.clone(),
            service_bindings: self.service_store.bindings.clone(),
        };
        if let Some(last) = self.rules_history.last()
            && snapshot.revision <= last.revision
        {
            return Err(WorldError::InvalidConfiguration);
        }
        self.rules_history.push(snapshot);
        Ok(())
    }

    pub(super) fn rule_snapshot(&self, revision: u64) -> Result<&RulesSnapshot, WorldError> {
        self.rules_history
            .binary_search_by_key(&revision, |snapshot| snapshot.revision)
            .ok()
            .map(|index| &self.rules_history[index])
            .ok_or(WorldError::InvalidConfiguration)
    }

    pub(super) fn internal_group_id_matches_rules_revision(&self, id: u64, revision: u64) -> bool {
        let Some(index) = self
            .rules_history
            .iter()
            .position(|snapshot| snapshot.revision == revision)
        else {
            return false;
        };
        let existed_at_capture = self.rules_history[index]
            .existing_internal_group_ids
            .contains(&id);
        let existed_before_next = self.rules_history.get(index + 1).map_or_else(
            || self.institutions.internal_groups.contains_key(&id),
            |snapshot| snapshot.existing_internal_group_ids.contains(&id),
        );
        !existed_at_capture && existed_before_next
    }

    pub(super) fn validate_rules_history(&self) -> Result<(), WorldError> {
        if self.rules_history.is_empty()
            || self
                .rules_history
                .first()
                .is_none_or(|first| first.revision != 1)
            || self
                .rules_history
                .windows(2)
                .any(|pair| pair[0].revision.checked_add(1) != Some(pair[1].revision))
            || self.rules_history.windows(2).any(|pair| {
                pair[0].captured_at > pair[1].captured_at
                    || pair[0].ledger_boundary > pair[1].ledger_boundary
                    || pair[0].ownership_sequence > pair[1].ownership_sequence
                    || !pair[0]
                        .existing_internal_group_ids
                        .is_subset(&pair[1].existing_internal_group_ids)
            })
            || self.rules_history.last().is_none_or(|last| {
                last.revision != self.rules_revision
                    || last.actions != self.actions
                    || last.decisions != self.decisions
                    || last.actors != self.actors
                    || last.bindings != self.bindings
                    || last.lifecycle_policy != self.lifecycle_policy
                    || last.operations != self.operations
                    || last.service_definitions != self.service_store.definitions
                    || last.service_bindings != self.service_store.bindings
            })
        {
            return Err(WorldError::InvalidConfiguration);
        }
        for (snapshot_index, snapshot) in self.rules_history.iter().enumerate() {
            snapshot
                .actions
                .validate()
                .map_err(|_| WorldError::InvalidConfiguration)?;
            snapshot
                .decisions
                .validate()
                .map_err(|_| WorldError::InvalidConfiguration)?;
            snapshot.lifecycle_policy.validate()?;
            snapshot.operations.validate_structure()?;
            let previous = snapshot_index
                .checked_sub(1)
                .map(|index| &self.rules_history[index]);
            if snapshot
                .service_definitions
                .windows(2)
                .any(|w| w[0].id >= w[1].id)
                || snapshot
                    .service_bindings
                    .windows(2)
                    .any(|w| (w[0].actor, w[0].action_id) >= (w[1].actor, w[1].action_id))
                || previous.is_some_and(|old| {
                    !old.service_definitions.is_empty()
                        && (old.service_definitions != snapshot.service_definitions
                            || old.service_bindings != snapshot.service_bindings)
                })
            {
                return Err(WorldError::InvalidConfiguration);
            }
            for service in &snapshot.service_definitions {
                let Some(asset) = self.assets.asset(&service.facility) else {
                    return Err(WorldError::InvalidReference);
                };
                if service.version != 1
                    || service.id.0 == 0
                    || service.capacity.concurrent == 0
                    || service.capacity.per_tick == 0
                    || service.allowed_action_ids.is_empty()
                    || service.allowed_action_ids.windows(2).any(|w| w[0] >= w[1])
                    || service.allowed_action_kinds.is_empty()
                    || service
                        .allowed_action_kinds
                        .windows(2)
                        .any(|w| w[0] >= w[1])
                    || service
                        .staffing
                        .eligible_staff
                        .windows(2)
                        .any(|w| w[0] >= w[1])
                    || usize::from(service.staffing.minimum) > service.staffing.eligible_staff.len()
                    || !self.institutions.organizations.contains_key(&service.owner)
                    || asset.description().type_name != "facility"
                    || asset
                        .description()
                        .metadata
                        .get("facility_kind")
                        .and_then(serde_json::Value::as_str)
                        .is_none_or(|kind| kind.trim().is_empty())
                    || !asset.history().iter().any(|ownership| {
                        ownership.owner == service.owner && ownership.tick <= snapshot.captured_at
                    })
                    || !snapshot
                        .operations
                        .asset_roles
                        .iter()
                        .any(|(id, role, capacity)| {
                            id == &service.facility
                                && *role == super::AssetRole::Facility
                                && *capacity > 0
                        })
                {
                    return Err(WorldError::InvalidConfiguration);
                }
                for action_id in &service.allowed_action_ids {
                    let template = snapshot
                        .actions
                        .templates
                        .iter()
                        .find(|template| template.action_id == *action_id)
                        .ok_or(WorldError::InvalidBinding)?;
                    if !service.allowed_action_kinds.contains(&template.kind)
                        || !template.requires_freedom
                    {
                        return Err(WorldError::InvalidConfiguration);
                    }
                }
            }
            for binding in &snapshot.service_bindings {
                let Some(service) = snapshot
                    .service_definitions
                    .iter()
                    .find(|service| service.id == binding.service_id)
                else {
                    return Err(WorldError::InvalidBinding);
                };
                if binding.version != 1
                    || !snapshot.actors.contains_key(&binding.actor)
                    || !service.allowed_action_ids.contains(&binding.action_id)
                    || !snapshot.bindings.iter().any(|action| {
                        action.actor == binding.actor && action.action_id == binding.action_id
                    })
                {
                    return Err(WorldError::InvalidBinding);
                }
            }
            if previous.is_none_or(|old| old.service_definitions.is_empty())
                && !snapshot.service_definitions.is_empty()
            {
                let mut claimed_capacity =
                    std::collections::BTreeMap::<&crate::assets::AssetId, u32>::new();
                for service in &snapshot.service_definitions {
                    let total = claimed_capacity.entry(&service.facility).or_default();
                    *total = total
                        .checked_add(service.capacity.concurrent)
                        .ok_or(WorldError::Overflow)?;
                }
                for (facility, required) in claimed_capacity {
                    let declared = snapshot
                        .operations
                        .asset_roles
                        .iter()
                        .find(|(id, role, _)| id == facility && *role == super::AssetRole::Facility)
                        .map(|(_, _, capacity)| *capacity)
                        .ok_or(WorldError::InvalidReference)?;
                    if required > declared {
                        return Err(WorldError::InvalidConfiguration);
                    }
                }
            }
            if snapshot.captured_at > self.tick
                || snapshot
                    .existing_internal_group_ids
                    .iter()
                    .any(|id| !self.institutions.internal_groups.contains_key(id))
                || snapshot.ledger_boundary
                    > self.economy.ledger.last().map_or(0, |entry| entry.id.0)
                || snapshot.ownership_sequence
                    > self
                        .economy
                        .ownership_history
                        .values()
                        .flat_map(|events| events.iter().map(|event| event.sequence))
                        .max()
                        .unwrap_or(0)
            {
                return Err(WorldError::InvalidConfiguration);
            }
            if snapshot.bindings.windows(2).any(|pair| {
                (pair[0].actor, pair[0].action_id) >= (pair[1].actor, pair[1].action_id)
            }) {
                return Err(WorldError::InvalidBinding);
            }
            for (person, actor) in &snapshot.actors {
                self.economy
                    .account(actor.account)
                    .map_err(WorldError::Economy)?;
                if *person != actor.person
                    || !self.people.contains_key(person)
                    || self.owner_at_sequence(actor.account, snapshot.ownership_sequence)?
                        != AccountOwner::Person(*person)
                    || actor
                        .capabilities
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != actor.capabilities.len()
                    || actor.skills.keys().any(|skill| skill.trim().is_empty())
                {
                    return Err(WorldError::InvalidBinding);
                }
            }
            for binding in &snapshot.bindings {
                let actor = snapshot
                    .actors
                    .get(&binding.actor)
                    .ok_or(WorldError::InvalidBinding)?;
                let account = self
                    .economy
                    .account(actor.account)
                    .map_err(WorldError::Economy)?;
                if self.owner_at_sequence(actor.account, snapshot.ownership_sequence)?
                    != AccountOwner::Person(binding.actor)
                    || account.id != actor.account
                {
                    return Err(WorldError::InvalidBinding);
                }
                let template = snapshot
                    .actions
                    .templates
                    .iter()
                    .find(|template| template.action_id == binding.action_id)
                    .ok_or(WorldError::InvalidBinding)?;
                if binding.cost_destinations.len() != template.costs.len()
                    || binding.payout_accounts.len() != template.payouts.len()
                {
                    return Err(WorldError::InvalidBinding);
                }
                for (payout, account) in template.payouts.iter().zip(&binding.payout_accounts) {
                    if self.owner_at_sequence(*account, snapshot.ownership_sequence)?
                        != AccountOwner::Organization(payout.payer)
                    {
                        return Err(WorldError::InvalidBinding);
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn owner_at_sequence(
        &self,
        account: crate::economy::AccountId,
        sequence: u64,
    ) -> Result<AccountOwner, WorldError> {
        self.economy
            .ownership_history(account)
            .map_err(WorldError::Economy)?
            .iter()
            .rfind(|event| event.sequence <= sequence)
            .map(|event| event.new_owner)
            .ok_or(WorldError::InvalidBinding)
    }

    pub fn rules_history(&self) -> &[RulesSnapshot] {
        &self.rules_history
    }
}
