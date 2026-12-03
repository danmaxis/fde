//! Atomic World-level organizational mergers and dissolution into a successor.
use std::collections::{BTreeMap, BTreeSet};

use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};
use crate::{
    assets::{AssetId, AssetLabelBinding, ContractLabelBinding},
    economy::{AccountOwner, OwnershipRemap},
    institutions::{AuthorizationRequest, FormationConditions, LifecycleMode},
    justice::{AuthorityScope, Competency},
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
    /// Exact legal competency/jurisdiction pairs to transfer. Empty by default;
    /// organization and account succession never imply legal authority.
    #[serde(default)]
    pub authority_successions: Vec<AuthorityScope>,
    pub dissolve: bool,
    /// A court's dissolution order against `source`, carried out by
    /// `executor`. It replaces `source_authorization`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warrant: Option<DissolutionWarrant>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DissolutionWarrant {
    pub order: u64,
    pub executor: OrganizationId,
}

/// The warrant a dissolution was carried out under, with the authority
/// sequence it was checked at.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutedWarrant {
    pub order: u64,
    pub executor: OrganizationId,
    pub authority_sequence: u64,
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
            authority_successions: Vec::new(),
            dissolve: false,
            warrant: None,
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

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
pub struct LifecycleJournalEntry {
    /// The court order a forced dissolution was carried out under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warrant: Option<ExecutedWarrant>,
    pub sequence: u64,
    pub operation: LifecycleOperation,
    pub source: OrganizationId,
    pub successor: OrganizationId,
    pub tick: Tick,
    pub ledger_boundary: u64,
    pub old_owners: Vec<(crate::economy::AccountId, AccountOwner)>,
    #[serde(default)]
    pub transferred_asset_ids: Vec<AssetId>,
    #[serde(default)]
    pub transferred_asset_labels: Vec<AssetLabelBinding>,
    #[serde(default)]
    pub transferred_contract_labels: Vec<ContractLabelBinding>,
    pub new_owner: AccountOwner,
    /// The source's total "operating" capacity immediately before the
    /// transform; moved to the successor. Legacy entries load as 0 and keep
    /// the legacy behavior (no capacity moved).
    #[serde(default)]
    pub moved_capacity: u64,
    /// The successor's total "operating" capacity immediately before the
    /// transform. `None` only for legacy entries (unknown).
    #[serde(default)]
    pub successor_capacity_before: Option<u64>,
    pub office_remaps: Vec<(fde_types::OfficeId, fde_types::OfficeId)>,
    /// The exact selected legal scope; never expanded as a competency ×
    /// jurisdiction product beyond these individual pairs.
    #[serde(default)]
    pub authority_successions: Vec<AuthorityScope>,
    /// Immutable pre-transform operation watermarks. These disambiguate
    /// same-tick legal operations without changing domain timestamps.
    #[serde(default)]
    pub max_issued_order_id: u64,
    #[serde(default)]
    pub case_filing_lengths: BTreeMap<String, usize>,
    #[serde(default)]
    pub justice_effect_length: usize,
    #[serde(default)]
    pub existing_order_input_ids: BTreeSet<String>,
    /// Group identities present before this transformation, including bootstrap groups.
    #[serde(default)]
    pub existing_internal_group_ids: BTreeSet<u64>,
    /// Canonical (authority, stage code, resource, account) keys already
    /// bound before this transformation.
    #[serde(default)]
    pub existing_legal_bindings: Vec<(
        OrganizationId,
        u8,
        fde_types::ResourceId,
        crate::economy::AccountId,
    )>,
    pub rules_revision_before: u64,
    pub rules_revision_after: u64,
    pub explanation: String,
}

impl Serialize for LifecycleJournalEntry {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut state = serializer.serialize_map(None)?;
        macro_rules! fields {
            ($($field:ident),+ $(,)?) => {$(
                state.serialize_entry(stringify!($field), &self.$field)?;
            )+};
        }
        fields!(
            sequence,
            operation,
            source,
            successor,
            tick,
            ledger_boundary,
            old_owners,
            transferred_asset_ids,
            transferred_asset_labels,
            transferred_contract_labels,
            new_owner,
        );
        // A migrated legacy entry must remain absent/absent on the wire. An
        // explicit 0/null must not become its indistinguishable serialized form.
        if self.moved_capacity != 0 || self.successor_capacity_before.is_some() {
            fields!(moved_capacity, successor_capacity_before);
        }
        fields!(
            office_remaps,
            authority_successions,
            max_issued_order_id,
            case_filing_lengths,
            justice_effect_length,
            existing_order_input_ids,
            existing_internal_group_ids,
            existing_legal_bindings,
            rules_revision_before,
            rules_revision_after,
            explanation,
        );
        // Present only for a court-ordered dissolution.
        if self.warrant.is_some() {
            fields!(warrant);
        }
        state.end()
    }
}

impl World {
    pub(super) fn current_authority_sequence(&self) -> u64 {
        self.lifecycle_journal
            .last()
            .map_or(0, |entry| entry.sequence)
    }

    pub(super) fn authority_sequence_matches_tick(&self, sequence: u64, tick: Tick) -> bool {
        let Ok(index) = usize::try_from(sequence) else {
            return false;
        };
        if index > self.lifecycle_journal.len() {
            return false;
        }
        (index == 0 || self.lifecycle_journal[index - 1].tick <= tick)
            && (index == self.lifecycle_journal.len() || tick <= self.lifecycle_journal[index].tick)
    }

    fn authority_phase_bounds(&self, sequence: u64) -> Option<(Option<usize>, Option<usize>)> {
        let index = usize::try_from(sequence).ok()?;
        if index > self.lifecycle_journal.len() {
            return None;
        }
        Some((
            index.checked_sub(1),
            (index < self.lifecycle_journal.len()).then_some(index),
        ))
    }

    pub(super) fn order_id_matches_authority_sequence(&self, sequence: u64, order_id: u64) -> bool {
        let Some((prior, next)) = self.authority_phase_bounds(sequence) else {
            return false;
        };
        let lower = prior.map_or(0, |index| self.lifecycle_journal[index].max_issued_order_id);
        let upper = next.map_or_else(
            || {
                self.justice
                    .orders
                    .iter()
                    .map(|order| order.id)
                    .max()
                    .unwrap_or(0)
            },
            |index| self.lifecycle_journal[index].max_issued_order_id,
        );
        order_id > lower && order_id <= upper
    }

    pub(super) fn filing_index_matches_authority_sequence(
        &self,
        sequence: u64,
        case_id: &str,
        filing_index: usize,
    ) -> bool {
        let Some((prior, next)) = self.authority_phase_bounds(sequence) else {
            return false;
        };
        let lower = prior.map_or(0, |index| {
            self.lifecycle_journal[index]
                .case_filing_lengths
                .get(case_id)
                .copied()
                .unwrap_or(0)
        });
        let upper = next.map_or_else(
            || {
                self.justice
                    .cases
                    .get(case_id)
                    .map_or(0, |case| case.filings.len())
            },
            |index| {
                self.lifecycle_journal[index]
                    .case_filing_lengths
                    .get(case_id)
                    .copied()
                    .unwrap_or(0)
            },
        );
        filing_index >= lower && filing_index < upper
    }

    pub(super) fn effect_index_matches_authority_sequence(
        &self,
        sequence: u64,
        effect_index: usize,
    ) -> bool {
        let Some((prior, next)) = self.authority_phase_bounds(sequence) else {
            return false;
        };
        let lower = prior.map_or(0, |index| {
            self.lifecycle_journal[index].justice_effect_length
        });
        let upper = next.map_or(self.justice.effects.len(), |index| {
            self.lifecycle_journal[index].justice_effect_length
        });
        effect_index >= lower && effect_index < upper
    }

    pub(super) fn input_id_matches_authority_sequence(
        &self,
        sequence: u64,
        input_id: &str,
    ) -> bool {
        let Some((prior, next)) = self.authority_phase_bounds(sequence) else {
            return false;
        };
        let existed_before = prior.is_some_and(|index| {
            self.lifecycle_journal[index]
                .existing_order_input_ids
                .contains(input_id)
        });
        let existed_before_next = next.map_or_else(
            || self.legal_order_input_ids().contains(input_id),
            |index| {
                self.lifecycle_journal[index]
                    .existing_order_input_ids
                    .contains(input_id)
            },
        );
        !existed_before && existed_before_next
    }

    pub(super) fn internal_group_id_matches_lifecycle_sequence(
        &self,
        id: u64,
        sequence: u64,
    ) -> bool {
        let Some((prior, next)) = self.authority_phase_bounds(sequence) else {
            return false;
        };
        let existed_before = prior.is_some_and(|index| {
            self.lifecycle_journal[index]
                .existing_internal_group_ids
                .contains(&id)
        });
        let existed_before_next = next.map_or_else(
            || self.institutions.internal_groups.contains_key(&id),
            |index| {
                self.lifecycle_journal[index]
                    .existing_internal_group_ids
                    .contains(&id)
            },
        );
        !existed_before && existed_before_next
    }

    pub(super) fn binding_matches_authority_sequence(
        &self,
        sequence: u64,
        binding: (
            OrganizationId,
            u8,
            fde_types::ResourceId,
            crate::economy::AccountId,
        ),
    ) -> bool {
        let Some((prior, next)) = self.authority_phase_bounds(sequence) else {
            return false;
        };
        let exists_before = prior.is_some_and(|index| {
            self.lifecycle_journal[index]
                .existing_legal_bindings
                .binary_search(&binding)
                .is_ok()
        });
        let exists_before_next = next.map_or_else(
            || {
                self.legal_binding_witnesses()
                    .binary_search(&binding)
                    .is_ok()
            },
            |index| {
                self.lifecycle_journal[index]
                    .existing_legal_bindings
                    .binary_search(&binding)
                    .is_ok()
            },
        );
        !exists_before && exists_before_next
    }

    /// Replay original grants and the ordered explicit succession selections
    /// through `sequence`. Dissolving a source removes all of its operational
    /// scope, while historical Justice grants remain intact.
    pub(super) fn authority_scopes_at(
        &self,
        sequence: u64,
    ) -> Result<BTreeSet<AuthorityScope>, WorldError> {
        if sequence > self.lifecycle_journal.len() as u64 {
            return Err(WorldError::InvalidLegalOrder);
        }
        let mut scopes = BTreeSet::new();
        for grant in &self.justice.authorities {
            for competency in &grant.competencies {
                for jurisdiction in &grant.jurisdictions {
                    scopes.insert(AuthorityScope {
                        organization: grant.organization,
                        competency: *competency,
                        jurisdiction: jurisdiction.clone(),
                    });
                }
            }
        }
        for entry in self
            .lifecycle_journal
            .iter()
            .take(usize::try_from(sequence).map_err(|_| WorldError::Overflow)?)
        {
            let mut selected = BTreeSet::new();
            if entry
                .authority_successions
                .windows(2)
                .any(|pair| pair[0] >= pair[1])
                || entry.authority_successions.iter().any(|scope| {
                    scope.organization != entry.successor
                        || scope.jurisdiction.trim().is_empty()
                        || !scopes.contains(&AuthorityScope {
                            organization: entry.source,
                            competency: scope.competency,
                            jurisdiction: scope.jurisdiction.clone(),
                        })
                        || !selected.insert((scope.competency, scope.jurisdiction.clone()))
                })
            {
                return Err(WorldError::InvalidLegalOrder);
            }
            scopes.retain(|scope| scope.organization != entry.source);
            scopes.extend(entry.authority_successions.iter().cloned());
        }
        Ok(scopes)
    }

    pub(super) fn has_operational_authority_at(
        &self,
        organization: OrganizationId,
        competency: Competency,
        jurisdiction: &str,
        sequence: u64,
    ) -> bool {
        let dissolved_after_sequence = self
            .lifecycle_journal
            .iter()
            .any(|entry| entry.sequence > sequence && entry.source == organization);
        let bootstrap_dissolved = self
            .institutions
            .organizations
            .get(&organization)
            .is_none_or(|org| org.dissolved)
            && !dissolved_after_sequence;
        !bootstrap_dissolved
            && self.authority_scopes_at(sequence).is_ok_and(|scopes| {
                scopes.contains(&AuthorityScope {
                    organization,
                    competency,
                    jurisdiction: jurisdiction.to_owned(),
                })
            })
    }

    pub(super) fn has_current_operational_authority(
        &self,
        organization: OrganizationId,
        competency: Competency,
        jurisdiction: &str,
    ) -> bool {
        self.institutions
            .organizations
            .get(&organization)
            .is_some_and(|org| !org.dissolved)
            && self.has_operational_authority_at(
                organization,
                competency,
                jurisdiction,
                self.current_authority_sequence(),
            )
    }

    pub(super) fn has_current_competency_authority(
        &self,
        organization: OrganizationId,
        competency: Competency,
    ) -> bool {
        self.institutions
            .organizations
            .get(&organization)
            .is_some_and(|org| !org.dissolved)
            && self
                .authority_scopes_at(self.current_authority_sequence())
                .is_ok_and(|scopes| {
                    scopes.iter().any(|scope| {
                        scope.organization == organization && scope.competency == competency
                    })
                })
    }

    pub(super) fn validate_authority_successions(&self) -> Result<(), WorldError> {
        let mut all_derived = BTreeSet::new();
        for entry in &self.lifecycle_journal {
            for scope in &entry.authority_successions {
                all_derived.insert(scope.clone());
            }
        }
        // Original grants are preserved in Justice.authorities. Only transfer
        // scopes not already represented by an original grant belong in the
        // dedicated scoped-authority store.
        let original: BTreeSet<_> = self
            .justice
            .authorities
            .iter()
            .flat_map(|grant| {
                grant.competencies.iter().flat_map(move |competency| {
                    grant
                        .jurisdictions
                        .iter()
                        .map(move |jurisdiction| AuthorityScope {
                            organization: grant.organization,
                            competency: *competency,
                            jurisdiction: jurisdiction.clone(),
                        })
                })
            })
            .collect();
        all_derived.retain(|scope| !original.contains(scope));
        if self
            .justice
            .authority_scopes
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>()
            != all_derived
            || self
                .justice
                .authority_scopes
                .windows(2)
                .any(|pair| pair[0] >= pair[1])
        {
            return Err(WorldError::InvalidLegalOrder);
        }
        self.authority_scopes_at(self.current_authority_sequence())?;
        Ok(())
    }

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
            if request.authority_successions.windows(2).any(|pair| pair[0] >= pair[1])
                || request.authority_successions.iter().any(|scope| {
                    scope.organization != request.successor
                        || scope.jurisdiction.trim().is_empty()
                        || !w.has_operational_authority_at(
                            request.source,
                            scope.competency,
                            &scope.jurisdiction,
                            w.current_authority_sequence(),
                        )
                })
            {
                return Err(WorldError::InvalidLegalOrder);
            }
            let warrant = match request.warrant {
                Some(warrant) => {
                    let authority_sequence = w.current_authority_sequence();
                    let executed = ExecutedWarrant { order: warrant.order, executor: warrant.executor, authority_sequence };
                    if operation != LifecycleOperation::Dissolve || !w.dissolution_warrant_stands(&executed, request.source, w.tick) {
                        return Err(WorldError::InvalidLegalOrder);
                    }
                    Some(executed)
                }
                None => None,
            };
            let source = w.institutions.organizations.get(&request.source).ok_or(WorldError::MissingOrganization(request.source))?.clone();
            let successor = w.institutions.organizations.get(&request.successor).ok_or(WorldError::MissingOrganization(request.successor))?.clone();
            if source.dissolved || successor.dissolved || source.lifecycle_mode != LifecycleMode::Dynamic {
                return Err(WorldError::Institution("source/successor is not lifecycle eligible".into()));
            }
            let eligibility = w.eligibility();
            let actor_eligibility = eligibility.iter().find(|e| e.person == request.actor).ok_or(WorldError::MissingPerson(request.actor))?;
            if !actor_eligibility.alive || actor_eligibility.in_custody || !actor_eligibility.member_of.contains(&request.successor)
                || actor_eligibility.support < w.lifecycle_policy.minimum_support as i32 {
                return Err(WorldError::Institution("lifecycle actor must be alive, free and an active successor member".into()));
            }
            // A standing court order stands in for the source's own consent.
            let source_allowed = warrant.is_some()
                || w.institutions.organizations.get_mut(&request.source).unwrap().authorize(request.source_authorization.clone(), &eligibility).map_err(WorldError::Institution)?.allowed;
            let target_auth = w.institutions.organizations.get_mut(&request.successor).unwrap().authorize(request.successor_authorization.clone(), &eligibility).map_err(WorldError::Institution)?;
            if !source_allowed || !target_auth.allowed { return Err(WorldError::Institution("source and successor governance authorization required".into())); }
            let mut available = BTreeMap::<ResourceId, Quantity>::new();
            for account in w.economy.accounts.values().filter(|a| a.owner == AccountOwner::Organization(request.source) || a.owner == AccountOwner::Organization(request.successor)) {
                for (rid, balance) in &account.balances { let value = available.entry(*rid).or_insert(Quantity::ZERO); *value = value.checked_add(balance.available).ok_or(WorldError::Overflow)?; }
            }
            for (rid, need) in &w.lifecycle_policy.required_available {
                if available.get(rid).copied().unwrap_or(Quantity::ZERO) < *need { return Err(WorldError::Institution(format!("insufficient available resource {}", rid.0))); }
            }
            let capacity = source.capacities.iter().chain(&successor.capacities).filter(|(key, _)| key == "operating").try_fold(0u64, |sum, (_, value)| sum.checked_add(*value)).ok_or(WorldError::Overflow)?;
            if capacity < w.lifecycle_policy.minimum_operating_capacity { return Err(WorldError::Institution("insufficient configured operating capacity".into())); }
            let operating_sum = |org: &crate::institutions::Organization| org.capacities.iter().filter(|(key, _)| key == "operating").try_fold(0u64, |sum, (_, value)| sum.checked_add(*value)).ok_or(WorldError::Overflow);
            let moved_capacity = operating_sum(&source)?;
            let successor_capacity_before = operating_sum(&successor)?;
            let successor_capacity_after = successor_capacity_before.checked_add(moved_capacity).ok_or(WorldError::Overflow)?;
            // Authorized asset novation suspends any service physically using
            // the source's facility before ownership changes. This occurs on
            // the transaction candidate, so later lifecycle failure rolls it
            // back together with the ownership transfer.
            w.suspend_services_for_owner_change(request.source)?;
            let max_issued_order_id = w.justice.orders.iter().map(|order| order.id).max().unwrap_or(0);
            let case_filing_lengths = w
                .justice
                .cases
                .iter()
                .map(|(case_id, case)| (case_id.clone(), case.filings.len()))
                .collect();
            let justice_effect_length = w.justice.effects.len();
            let existing_order_input_ids = w.legal_order_input_ids();
            let existing_internal_group_ids = w.institutions.internal_groups.keys().copied().collect();
            let existing_legal_bindings = w.legal_binding_witnesses();
            let source_accounts: Vec<_> = w.economy.accounts.values().filter(|a| a.owner == AccountOwner::Organization(request.source)).map(|a| (a.id, a.owner)).collect();
            let (transferred_asset_ids, transferred_asset_labels, transferred_contract_labels) = w.capture_asset_transfer_evidence(request.source);
            let remaps: Vec<_> = source_accounts.iter().map(|(account, owner)| OwnershipRemap { account: *account, expected_owner: *owner, new_owner: AccountOwner::Organization(request.successor) }).collect();
            let ledger_boundary = w.economy.last_ledger_id().0;
            let economy_before = w.economy.clone();
            if !remaps.is_empty() { w.economy.remap_ownership_batch(&remaps, w.tick, if operation == LifecycleOperation::Merge { "world_merge" } else { "world_dissolve" }).map_err(WorldError::Economy)?; }
            let known: std::collections::BTreeSet<_> = w.institutions.organizations.keys().copied().collect();
            w.assets.remap_organization(
                request.source,
                request.successor,
                w.tick,
                if operation == LifecycleOperation::Merge { "world_merge" } else { "world_dissolve" },
                ledger_boundary,
                &economy_before,
                &w.economy,
                &known,
            ).map_err(|_| WorldError::InvalidBinding)?;
            let result = if operation == LifecycleOperation::Merge {
                w.institutions.merge(request.source, request.successor, &FormationConditions { leader: actor_eligibility.clone(), support: 100, minimum_support: 0, operating_capacity: capacity, minimum_capacity: 1, resource_support: 1, minimum_resource_support: 1 }, w.tick)
            } else {
                w.institutions.dissolve(request.source, request.successor, &FormationConditions { leader: actor_eligibility.clone(), support: 100, minimum_support: 0, operating_capacity: capacity, minimum_capacity: 1, resource_support: 1, minimum_resource_support: 1 }, w.tick)
            }.map_err(WorldError::Institution)?;
            let office_remaps = result.office_remaps;
            // Operating capacity follows the transform: the dissolved source
            // keeps none and the successor receives exactly what it held.
            w.institutions.organizations.get_mut(&request.source).unwrap().capacities.retain(|(key, _)| key != "operating");
            if moved_capacity > 0 {
                let successor_org = w.institutions.organizations.get_mut(&request.successor).unwrap();
                successor_org.capacities.retain(|(key, _)| key != "operating");
                successor_org.capacities.push(("operating".into(), successor_capacity_after));
                successor_org.capacities.sort_by(|a, b| a.0.cmp(&b.0));
            }
            for scope in &request.authority_successions {
                if !w.justice.authority_scopes.contains(scope)
                    && !w.justice.authorities.iter().any(|grant| {
                        grant.organization == scope.organization
                            && grant.competencies.contains(&scope.competency)
                            && grant.jurisdictions.contains(&scope.jurisdiction)
                    })
                {
                    w.justice
                        .register_authority_scope(scope.clone())
                        .map_err(|_| WorldError::InvalidLegalOrder)?;
                }
            }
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
            w.lifecycle_journal.push(LifecycleJournalEntry { warrant, sequence: seq, operation, source: request.source, successor: request.successor, tick: w.tick, ledger_boundary, old_owners: source_accounts, transferred_asset_ids, transferred_asset_labels, transferred_contract_labels, new_owner: AccountOwner::Organization(request.successor), moved_capacity, successor_capacity_before: Some(successor_capacity_before), office_remaps, authority_successions: request.authority_successions, max_issued_order_id, case_filing_lengths, justice_effect_length, existing_order_input_ids, existing_internal_group_ids, existing_legal_bindings, rules_revision_before, rules_revision_after: w.rules_revision, explanation: "Both organizations authorized; canonical resources and capacity checked from World state".into() });
            w.interrupt_operations_after_transform(request.source, request.successor, seq);
            w.capture_rules_snapshot()?;
            Ok(())
        })
    }

    /// The warrant names a dissolution order against `source` that stood at
    /// `tick`, and an executor with the authority to carry it out.
    fn dissolution_warrant_stands(
        &self,
        warrant: &ExecutedWarrant,
        source: OrganizationId,
        tick: Tick,
    ) -> bool {
        self.justice
            .orders
            .iter()
            .find(|order| order.id == warrant.order)
            .is_some_and(|order| {
                order.action == crate::justice::OrderAction::Dissolution
                    && order.against == Some(source)
                    && order.issued <= tick
                    && order.expiry.is_none_or(|expiry| tick <= expiry)
                    && self.authority_sequence_matches_tick(warrant.authority_sequence, tick)
                    && self.has_operational_authority_at(
                        warrant.executor,
                        Competency::ExecuteOrder,
                        &order.jurisdiction,
                        warrant.authority_sequence,
                    )
            })
    }

    pub(super) fn validate_lifecycle(&self) -> Result<(), WorldError> {
        self.lifecycle_policy.validate()?;
        self.validate_authority_successions()?;
        for entry in &self.lifecycle_journal {
            if let Some(warrant) = &entry.warrant
                && (entry.operation != LifecycleOperation::Dissolve
                    || warrant.authority_sequence.checked_add(1) != Some(entry.sequence)
                    || !self.dissolution_warrant_stands(warrant, entry.source, entry.tick))
            {
                return Err(WorldError::InvalidLegalOrder);
            }
        }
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
        let final_order_boundary = self
            .justice
            .orders
            .iter()
            .map(|order| order.id)
            .max()
            .unwrap_or(0);
        let final_bindings = self.legal_binding_witnesses();
        let final_input_ids = self.legal_order_input_ids();
        let final_group_ids: BTreeSet<_> =
            self.institutions.internal_groups.keys().copied().collect();
        let mut prior_order_boundary = 0;
        let mut prior_case_lengths = BTreeMap::<String, usize>::new();
        let mut prior_effect_length = 0;
        let mut prior_input_ids = BTreeSet::new();
        let mut prior_group_ids = BTreeSet::new();
        let mut prior_bindings = BTreeSet::new();
        for entry in &self.lifecycle_journal {
            if entry.max_issued_order_id < prior_order_boundary
                || entry.max_issued_order_id > final_order_boundary
                || entry.justice_effect_length < prior_effect_length
                || entry.justice_effect_length > self.justice.effects.len()
                || entry
                    .existing_order_input_ids
                    .iter()
                    .any(|id| !final_input_ids.contains(id))
                || !prior_input_ids.is_subset(&entry.existing_order_input_ids)
                || !entry
                    .existing_internal_group_ids
                    .is_subset(&final_group_ids)
                || !prior_group_ids.is_subset(&entry.existing_internal_group_ids)
                || entry
                    .existing_legal_bindings
                    .windows(2)
                    .any(|pair| pair[0] >= pair[1])
                || entry
                    .existing_legal_bindings
                    .iter()
                    .any(|binding| final_bindings.binary_search(binding).is_err())
            {
                return Err(WorldError::InvalidReference);
            }
            for (case_id, length) in &entry.case_filing_lengths {
                if *length
                    > self
                        .justice
                        .cases
                        .get(case_id)
                        .ok_or(WorldError::InvalidReference)?
                        .filings
                        .len()
                    || prior_case_lengths
                        .get(case_id)
                        .is_some_and(|prior| length < prior)
                {
                    return Err(WorldError::InvalidReference);
                }
            }
            for (case_id, prior_length) in &prior_case_lengths {
                if entry.case_filing_lengths.get(case_id).copied().unwrap_or(0) < *prior_length {
                    return Err(WorldError::InvalidReference);
                }
            }
            if !prior_bindings.is_subset(&entry.existing_legal_bindings.iter().cloned().collect()) {
                return Err(WorldError::InvalidReference);
            }
            prior_order_boundary = entry.max_issued_order_id;
            prior_case_lengths = entry.case_filing_lengths.clone();
            prior_effect_length = entry.justice_effect_length;
            prior_input_ids = entry.existing_order_input_ids.clone();
            prior_group_ids = entry.existing_internal_group_ids.clone();
            prior_bindings = entry.existing_legal_bindings.iter().cloned().collect();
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
        let mut later_splits = self.applied_splits();
        for entry in self.lifecycle_journal.iter().rev() {
            // Splits only move offices between organizations; undo those that
            // happened after this entry so the replay sees the state it saw.
            self.unwind_splits_after(&mut office_ids, &mut later_splits, entry.sequence)?;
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
                    // Later merges remap the office; later splits move it unchanged.
                    let (final_org, final_office) =
                        self.office_location_after(entry.successor, *new, (entry.sequence, 0));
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
        self.validate_retained_capacity_anchors()
    }

    /// Legacy merges left capacity with their dissolved source. They must not
    /// erase capacity already established by an earlier split or modern merge.
    /// Replay only known anchors; genuinely unanchored bootstrap seeds remain
    /// trusted, as in the original snapshot contract.
    fn validate_retained_capacity_anchors(&self) -> Result<(), WorldError> {
        let mut tracked = BTreeMap::<OrganizationId, u64>::new();
        let mut splits = self.applied_splits().into_iter().peekable();
        let apply_split = |split: &super::SplitReceipt,
                           tracked: &mut BTreeMap<OrganizationId, u64>|
         -> Result<(), WorldError> {
            if split.moved_capacity == 0 {
                return Ok(());
            }
            if tracked
                .get(&split.request.source)
                .is_some_and(|capacity| *capacity != split.source_capacity_before)
                || tracked.contains_key(&split.request.target)
            {
                return Err(WorldError::InvalidReference);
            }
            let remainder = split
                .source_capacity_before
                .checked_sub(split.moved_capacity)
                .ok_or(WorldError::InvalidReference)?;
            tracked.insert(split.request.source, remainder);
            tracked.insert(split.request.target, split.moved_capacity);
            Ok(())
        };
        for entry in &self.lifecycle_journal {
            while let Some(split) =
                splits.next_if(|split| split.lifecycle_sequence < entry.sequence)
            {
                apply_split(split, &mut tracked)?;
            }
            if entry.moved_capacity == 0 && entry.successor_capacity_before.is_none() {
                // Nothing moved: retain both pre-existing anchors unchanged.
                continue;
            }
            let before = entry
                .successor_capacity_before
                .ok_or(WorldError::InvalidReference)?;
            if tracked
                .get(&entry.source)
                .is_some_and(|capacity| *capacity != entry.moved_capacity)
                || tracked
                    .get(&entry.successor)
                    .is_some_and(|capacity| *capacity != before)
            {
                return Err(WorldError::InvalidReference);
            }
            tracked.insert(entry.source, 0);
            tracked.insert(
                entry.successor,
                before
                    .checked_add(entry.moved_capacity)
                    .ok_or(WorldError::Overflow)?,
            );
        }
        for split in splits {
            apply_split(split, &mut tracked)?;
        }
        for (organization, expected) in tracked {
            let actual = self
                .institutions
                .organizations
                .get(&organization)
                .ok_or(WorldError::InvalidReference)?
                .capacities
                .iter()
                .filter(|(kind, _)| kind == "operating")
                .try_fold(0u64, |sum, (_, amount)| sum.checked_add(*amount))
                .ok_or(WorldError::Overflow)?;
            if actual != expected {
                return Err(WorldError::InvalidReference);
            }
        }
        Ok(())
    }
}
