//! Immutable, validated snapshots of the rules and actor bindings under which
//! actions were agreed.
use serde::{Deserialize, Serialize};

use super::{ActionBinding, ActorBinding, LifecyclePolicy, OperationalConfig, World, WorldError};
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
    #[serde(default, deserialize_with = "super::explicit_group_ids")]
    existing_internal_group_ids: Option<std::collections::BTreeSet<u64>>,
    #[serde(default)]
    operations: OperationalConfig,
}

pub(super) fn deserialize_rules_history<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<super::GroupWitnessWire<RulesSnapshot>>, D::Error> {
    let records = Vec::<RulesSnapshotWire>::deserialize(deserializer)?;
    Ok(records
        .into_iter()
        .map(|record| super::GroupWitnessWire {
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
            })
        {
            return Err(WorldError::InvalidConfiguration);
        }
        for snapshot in &self.rules_history {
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
