//! Atomic World-level organizational mergers and dissolution into a successor.
use std::collections::{BTreeMap, BTreeSet};

use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};
use crate::{
    economy::{AccountOwner, OwnershipRemap},
    institutions::{AuthorizationRequest, FormationConditions, LifecycleMode},
};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LifecyclePolicy {
    pub version: u32,
    pub minimum_support: u32,
    pub minimum_operating_capacity: u64,
    /// Minimum combined AVAILABLE holdings. Values are resource-specific and
    /// are never added across unlike units.
    pub required_available: Vec<(ResourceId, Quantity)>,
}

impl Default for LifecyclePolicy {
    fn default() -> Self {
        Self {
            version: 1,
            minimum_support: 0,
            minimum_operating_capacity: 1,
            required_available: Vec::new(),
        }
    }
}

impl LifecyclePolicy {
    pub fn validate(&self) -> Result<(), WorldError> {
        if self.version != 1
            || self.minimum_support > 100
            || self.minimum_operating_capacity == 0
            || self
                .required_available
                .iter()
                .any(|(_, q)| *q <= Quantity::ZERO)
            || self.required_available.windows(2).any(|w| w[0].0 >= w[1].0)
        {
            return Err(WorldError::InvalidConfiguration);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LifecycleRequest {
    pub source: OrganizationId,
    pub successor: OrganizationId,
    pub actor: PersonId,
    pub tick: Tick,
    pub source_authorization: AuthorizationRequest,
    pub successor_authorization: AuthorizationRequest,
    pub dissolve: bool,
}

impl LifecycleRequest {
    pub fn merge(
        source: OrganizationId,
        successor: OrganizationId,
        actor: PersonId,
        tick: Tick,
    ) -> Self {
        let authorization = |actor| AuthorizationRequest {
            actor,
            local_scope: true,
            amount: 0,
            tick,
            votes: Vec::new(),
        };
        Self {
            source,
            successor,
            actor,
            tick,
            source_authorization: authorization(actor),
            successor_authorization: authorization(actor),
            dissolve: false,
        }
    }
    pub fn dissolve(
        source: OrganizationId,
        successor: OrganizationId,
        actor: PersonId,
        tick: Tick,
    ) -> Self {
        let mut request = Self::merge(source, successor, actor, tick);
        request.dissolve = true;
        request
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleOperation {
    Merge,
    Dissolve,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LifecycleJournalEntry {
    pub sequence: u64,
    pub operation: LifecycleOperation,
    pub source: OrganizationId,
    pub successor: OrganizationId,
    pub tick: Tick,
    pub ledger_boundary: u64,
    pub old_owners: Vec<(crate::economy::AccountId, AccountOwner)>,
    pub new_owner: AccountOwner,
    pub office_remaps: Vec<(fde_types::OfficeId, fde_types::OfficeId)>,
    pub rules_revision_before: u64,
    pub rules_revision_after: u64,
    pub explanation: String,
}

impl World {
    pub(super) fn lifecycle_novation_allows(
        &self,
        account: crate::economy::AccountId,
        old: AccountOwner,
        actual: AccountOwner,
        ledger_id: crate::economy::LedgerId,
    ) -> bool {
        let mut owner = old;
        for entry in &self.lifecycle_journal {
            // A remap at the payment's ledger boundary is not authority for
            // that payment. Ignore it and every later journal operation.
            if entry.ledger_boundary >= ledger_id.0 {
                break;
            }
            if owner == AccountOwner::Organization(entry.source)
                && entry.new_owner == AccountOwner::Organization(entry.successor)
                && entry.old_owners.contains(&(account, owner))
            {
                owner = entry.new_owner;
                if owner == actual {
                    return true;
                }
            }
        }
        false
    }

    pub fn configure_lifecycle(&mut self, policy: LifecyclePolicy) -> Result<(), WorldError> {
        self.transaction(|w| {
            policy.validate()?;
            w.lifecycle_policy = policy;
            w.rules_revision = w
                .rules_revision
                .checked_add(1)
                .ok_or(WorldError::Overflow)?;
            w.capture_rules_snapshot()?;
            Ok(())
        })
    }

    pub fn merge_organizations(&mut self, request: LifecycleRequest) -> Result<(), WorldError> {
        self.apply_lifecycle(request, LifecycleOperation::Merge)
    }

    pub fn dissolve_organization(&mut self, request: LifecycleRequest) -> Result<(), WorldError> {
        self.apply_lifecycle(request, LifecycleOperation::Dissolve)
    }

    fn apply_lifecycle(
        &mut self,
        request: LifecycleRequest,
        operation: LifecycleOperation,
    ) -> Result<(), WorldError> {
        self.transaction(|w| {
            w.lifecycle_policy.validate()?;
            if request.tick != w.tick
                || request.source_authorization.tick != w.tick
                || request.successor_authorization.tick != w.tick
                || request.source == request.successor
                || request.dissolve != (operation == LifecycleOperation::Dissolve) {
                return Err(WorldError::InvalidReference);
            }
            let source = w.institutions.organizations.get(&request.source).ok_or(WorldError::MissingOrganization(request.source))?.clone();
            let successor = w.institutions.organizations.get(&request.successor).ok_or(WorldError::MissingOrganization(request.successor))?.clone();
            if source.dissolved || successor.dissolved || source.lifecycle_mode != LifecycleMode::Dynamic {
                return Err(WorldError::Institution("source/successor is not lifecycle eligible".into()));
            }
            // Source-side arbitrary labels have no canonical asset type in the
            // current domain model. Refuse rather than silently erase them.
            if !source.assets.is_empty() || !source.contracts.is_empty() {
                return Err(WorldError::InvalidBinding);
            }
            let eligibility = w.eligibility();
            let actor_eligibility = eligibility.iter().find(|e| e.person == request.actor).ok_or(WorldError::MissingPerson(request.actor))?;
            if !actor_eligibility.alive || actor_eligibility.in_custody || !actor_eligibility.member_of.contains(&request.successor)
                || actor_eligibility.support < w.lifecycle_policy.minimum_support as i32 {
                return Err(WorldError::Institution("lifecycle actor must be alive, free and an active successor member".into()));
            }
            let source_auth = w.institutions.organizations.get_mut(&request.source).unwrap().authorize(request.source_authorization.clone(), &eligibility).map_err(WorldError::Institution)?;
            let target_auth = w.institutions.organizations.get_mut(&request.successor).unwrap().authorize(request.successor_authorization.clone(), &eligibility).map_err(WorldError::Institution)?;
            if !source_auth.allowed || !target_auth.allowed { return Err(WorldError::Institution("source and successor governance authorization required".into())); }
            let mut available = BTreeMap::<ResourceId, Quantity>::new();
            for account in w.economy.accounts.values().filter(|a| a.owner == AccountOwner::Organization(request.source) || a.owner == AccountOwner::Organization(request.successor)) {
                for (rid, balance) in &account.balances { let value = available.entry(*rid).or_insert(Quantity::ZERO); *value = value.checked_add(balance.available).ok_or(WorldError::Overflow)?; }
            }
            for (rid, need) in &w.lifecycle_policy.required_available {
                if available.get(rid).copied().unwrap_or(Quantity::ZERO) < *need { return Err(WorldError::Institution(format!("insufficient available resource {}", rid.0))); }
            }
            let capacity = source.capacities.iter().chain(&successor.capacities).filter(|(key, _)| key == "operating").try_fold(0u64, |sum, (_, value)| sum.checked_add(*value)).ok_or(WorldError::Overflow)?;
            if capacity < w.lifecycle_policy.minimum_operating_capacity { return Err(WorldError::Institution("insufficient configured operating capacity".into())); }
            let source_accounts: Vec<_> = w.economy.accounts.values().filter(|a| a.owner == AccountOwner::Organization(request.source)).map(|a| (a.id, a.owner)).collect();
            let remaps: Vec<_> = source_accounts.iter().map(|(account, owner)| OwnershipRemap { account: *account, expected_owner: *owner, new_owner: AccountOwner::Organization(request.successor) }).collect();
            let ledger_boundary = w.economy.ledger.last().map_or(0, |entry| entry.id.0);
            if !remaps.is_empty() { w.economy.remap_ownership_batch(&remaps, w.tick, if operation == LifecycleOperation::Merge { "world_merge" } else { "world_dissolve" }).map_err(WorldError::Economy)?; }
            let result = if operation == LifecycleOperation::Merge {
                w.institutions.merge(request.source, request.successor, &FormationConditions { leader: actor_eligibility.clone(), support: 100, minimum_support: 0, operating_capacity: capacity, minimum_capacity: 1, resource_support: 1, minimum_resource_support: 1 }, w.tick)
            } else {
                w.institutions.dissolve(request.source, request.successor, &FormationConditions { leader: actor_eligibility.clone(), support: 100, minimum_support: 0, operating_capacity: capacity, minimum_capacity: 1, resource_support: 1, minimum_resource_support: 1 }, w.tick)
            }.map_err(WorldError::Institution)?;
            let office_remaps = result.office_remaps;
            // Keep receipt-side provenance as well as the source's existing
            // office_transferred marker. This lets ingress validate remaps even
            // when no legal case happens to refer to the transferred office.
            for (old, new) in &office_remaps {
                w.institutions.organizations.get_mut(&request.successor).unwrap().history.push(
                    format!("office_received_from:{}:{}:{}:{}", request.source.0, old.0, new.0, w.tick.get()),
                );
            }
            let moved: Vec<_> = result.moved.people;
            for person_id in &moved {
                let person = w.people.get_mut(person_id).ok_or(WorldError::MissingPerson(*person_id))?;
                person.relations.membership = Some(request.successor);
            }
            for person in w.people.values_mut() {
                if person.relations.employment == Some(request.source) { person.relations.employment = Some(request.successor); }
                if person.relations.protection == Some(request.source) { person.relations.protection = Some(request.successor); }
                for supplier in &mut person.relations.supplied_by { if *supplier == request.source { *supplier = request.successor; } }
                person.relations.supplied_by.sort();
                person.relations.supplied_by.dedup();
            }
            // Current payout rules novate to the successor. Prior snapshots and
            // pending actions retain the original agreement terms.
            for template in &mut w.actions.templates {
                for payout in &mut template.payouts {
                    if payout.payer == request.source { payout.payer = request.successor; }
                }
            }
            let rules_revision_before = w.rules_revision;
            w.rules_revision = w.rules_revision.checked_add(1).ok_or(WorldError::Overflow)?;
            let seq = u64::try_from(w.lifecycle_journal.len()).map_err(|_| WorldError::Overflow)?.checked_add(1).ok_or(WorldError::Overflow)?;
            w.lifecycle_journal.push(LifecycleJournalEntry { sequence: seq, operation, source: request.source, successor: request.successor, tick: w.tick, ledger_boundary, old_owners: source_accounts, new_owner: AccountOwner::Organization(request.successor), office_remaps, rules_revision_before, rules_revision_after: w.rules_revision, explanation: "Both organizations authorized; canonical resources and capacity checked from World state".into() });
            w.capture_rules_snapshot()?;
            Ok(())
        })
    }

    pub(super) fn validate_lifecycle(&self) -> Result<(), WorldError> {
        self.lifecycle_policy.validate()?;
        if self
            .lifecycle_journal
            .windows(2)
            .any(|pair| pair[0].sequence.checked_add(1) != Some(pair[1].sequence))
            || self
                .lifecycle_journal
                .first()
                .is_some_and(|entry| entry.sequence != 1)
        {
            return Err(WorldError::InvalidReference);
        }
        // Reconstruct office ownership before each transformation. The
        // institutional merge allocates remapped IDs as max(pre-state IDs)+1
        // in source-office order; replaying backward proves the journal rows
        // against actual office state rather than trusting matching strings.
        let mut office_ids: BTreeMap<OrganizationId, BTreeSet<fde_types::OfficeId>> = self
            .institutions
            .organizations
            .iter()
            .map(|(id, organization)| {
                (
                    *id,
                    organization
                        .offices
                        .iter()
                        .map(|office| office.id)
                        .collect(),
                )
            })
            .collect();
        for entry in self.lifecycle_journal.iter().rev() {
            let source_ids = office_ids
                .get(&entry.source)
                .ok_or(WorldError::InvalidReference)?;
            if !source_ids.is_empty() {
                return Err(WorldError::InvalidReference);
            }
            let mut rows = entry.office_remaps.clone();
            rows.sort_by_key(|(old, _)| *old);
            {
                let successor_ids = office_ids
                    .get_mut(&entry.successor)
                    .ok_or(WorldError::InvalidReference)?;
                for (_, new) in &rows {
                    if !successor_ids.remove(new) {
                        return Err(WorldError::InvalidReference);
                    }
                }
            }
            let pre_max = office_ids
                .values()
                .flat_map(|ids| ids.iter().map(|id| id.0))
                .chain(rows.iter().map(|(old, _)| old.0))
                .max()
                .unwrap_or(0);
            let mut next_id = pre_max;
            for (old, new) in rows {
                next_id = next_id.checked_add(1).ok_or(WorldError::InvalidReference)?;
                if new.0 != next_id {
                    return Err(WorldError::InvalidReference);
                }
                if office_ids.values().any(|ids| ids.contains(&old)) {
                    return Err(WorldError::InvalidReference);
                }
                office_ids.get_mut(&entry.source).unwrap().insert(old);
            }
        }
        let mut transformed_sources = std::collections::BTreeSet::new();
        let mut previous_tick = None;
        let mut previous_revision = 0;
        let mut previous_ledger_boundary = 0;
        for entry in &self.lifecycle_journal {
            if entry.sequence == 0
                || entry.tick > self.tick
                || entry.explanation.is_empty()
                || !transformed_sources.insert(entry.source)
                || !self.institutions.organizations.contains_key(&entry.source)
                || !self
                    .institutions
                    .organizations
                    .contains_key(&entry.successor)
            {
                return Err(WorldError::InvalidReference);
            }
            if previous_tick.is_some_and(|tick| tick > entry.tick)
                || entry.rules_revision_before < previous_revision
                || entry.ledger_boundary < previous_ledger_boundary
            {
                return Err(WorldError::InvalidReference);
            }
            previous_tick = Some(entry.tick);
            previous_revision = entry.rules_revision_after;
            previous_ledger_boundary = entry.ledger_boundary;
            let before_snapshot = self
                .rules_history
                .iter()
                .find(|snapshot| snapshot.revision == entry.rules_revision_before)
                .ok_or(WorldError::InvalidReference)?;
            let after_snapshot = self
                .rules_history
                .iter()
                .find(|snapshot| snapshot.revision == entry.rules_revision_after)
                .ok_or(WorldError::InvalidReference)?;
            if before_snapshot.revision.checked_add(1) != Some(after_snapshot.revision)
                || after_snapshot.captured_at != entry.tick
                || after_snapshot.ledger_boundary != entry.ledger_boundary
            {
                return Err(WorldError::InvalidReference);
            }
            let source_org = &self.institutions.organizations[&entry.source];
            let successor_org = &self.institutions.organizations[&entry.successor];
            let transfer_prefix = "office_transferred:";
            let transferred: Vec<(u64, u64)> = source_org
                .history
                .iter()
                .filter_map(|event| {
                    let rest = event.strip_prefix(transfer_prefix)?;
                    let (office, tick) = rest.split_once(':')?;
                    (tick.parse::<u64>().ok()? == entry.tick.get())
                        .then(|| Some((office.parse::<u64>().ok()?, tick.parse::<u64>().ok()?)))?
                })
                .map(|(office, _)| (office, entry.tick.get()))
                .collect();
            let mut expected_sources: Vec<_> =
                transferred.iter().map(|(office, _)| *office).collect();
            expected_sources.sort_unstable();
            let mut remap_sources: Vec<_> =
                entry.office_remaps.iter().map(|(old, _)| old.0).collect();
            remap_sources.sort_unstable();
            let mut remap_targets: Vec<_> =
                entry.office_remaps.iter().map(|(_, new)| new.0).collect();
            remap_targets.sort_unstable();
            if expected_sources != remap_sources
                || remap_sources.windows(2).any(|pair| pair[0] == pair[1])
                || remap_targets.windows(2).any(|pair| pair[0] == pair[1])
                || entry.office_remaps.iter().any(|(old, new)| {
                    let mut final_org = entry.successor;
                    let mut final_office = *new;
                    for later in self
                        .lifecycle_journal
                        .iter()
                        .filter(|later| later.sequence > entry.sequence)
                    {
                        if later.source == final_org
                            && let Some((_, mapped)) = later
                                .office_remaps
                                .iter()
                                .find(|(from, _)| *from == final_office)
                        {
                            final_org = later.successor;
                            final_office = *mapped;
                        }
                    }
                    old == new
                        || !self.institutions.organizations.get(&final_org).is_some_and(
                            |organization| {
                                organization
                                    .offices
                                    .iter()
                                    .any(|office| office.id == final_office)
                            },
                        )
                        || successor_org
                            .history
                            .iter()
                            .filter(|event| {
                                event
                                    == &&format!(
                                        "office_received_from:{}:{}:{}:{}",
                                        entry.source.0,
                                        old.0,
                                        new.0,
                                        entry.tick.get()
                                    )
                            })
                            .count()
                            != 1
                })
            {
                return Err(WorldError::InvalidReference);
            }
            if entry.rules_revision_after
                != entry
                    .rules_revision_before
                    .checked_add(1)
                    .ok_or(WorldError::InvalidReference)?
            {
                return Err(WorldError::InvalidReference);
            }
            for (account, old) in &entry.old_owners {
                let history = self
                    .economy
                    .ownership_history(*account)
                    .map_err(WorldError::Economy)?;
                let cause = match entry.operation {
                    LifecycleOperation::Merge => "world_merge",
                    LifecycleOperation::Dissolve => "world_dissolve",
                };
                if entry.source == entry.successor
                    || *old != AccountOwner::Organization(entry.source)
                    || entry.new_owner != AccountOwner::Organization(entry.successor)
                    || !history.iter().any(|event| {
                        event.tick == entry.tick
                            && event.ledger_boundary.0 == entry.ledger_boundary
                            && event.previous_owner == Some(*old)
                            && event.new_owner == entry.new_owner
                            && event.cause == cause
                    })
                {
                    return Err(WorldError::InvalidReference);
                }
            }
        }
        // World-authored receipt markers must never outlive or precede their
        // journal entry. Plain institutional `office_transferred` history is
        // intentionally excluded: it can predate World construction.
        for (organization, institution) in &self.institutions.organizations {
            for marker in institution
                .history
                .iter()
                .filter(|event| event.starts_with("office_received_from:"))
            {
                let mut fields = marker.split(':');
                let valid_prefix = fields.next() == Some("office_received_from");
                let parsed = (
                    fields.next().and_then(|value| value.parse::<u64>().ok()),
                    fields.next().and_then(|value| value.parse::<u64>().ok()),
                    fields.next().and_then(|value| value.parse::<u64>().ok()),
                    fields.next().and_then(|value| value.parse::<u64>().ok()),
                    fields.next().is_none(),
                );
                let (Some(source), Some(old), Some(new), Some(tick), true) = parsed else {
                    return Err(WorldError::InvalidReference);
                };
                if !valid_prefix
                    || self
                        .lifecycle_journal
                        .iter()
                        .filter(|entry| {
                            entry.source.0 == source
                                && entry.successor == *organization
                                && entry.tick.get() == tick
                                && entry
                                    .office_remaps
                                    .contains(&(fde_types::OfficeId(old), fde_types::OfficeId(new)))
                        })
                        .count()
                        != 1
                {
                    return Err(WorldError::InvalidReference);
                }
            }
        }
        Ok(())
    }
}
