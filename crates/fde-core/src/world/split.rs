//! World-composed organizational split: a negotiated, core-only subdivision of
//! a Dynamic source into a NEW organization. Selected real members, Economy
//! accounts (owner change only) and offices move; the source keeps identity,
//! governance, unselected offices and all legal authority.
//!
//! Assets and contract labels move only when named in `SplitHoldings`. This
//! slice deliberately excludes formation from
//! scratch and accounts that other stores bind. Plain internal-group members
//! may leave their group with the split (receipted as `group_departures`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

use super::{
    InternalGroupFormationRequest, InternalGroupReceipt, LifecycleJournalEntry, World, WorldError,
};
use crate::{
    assets::AssetId,
    economy::{AccountId, AccountOwner, LedgerMovement, OwnershipRemap},
    institutions::{
        Authorization, AuthorizationRequest, GovernancePolicy, LifecycleMode, Organization,
        Selection, SplitRequest,
    },
    people::LifeState,
};

const SPLIT_CAUSE: &str = "world_split";
const GROUP_RECEIPT_PREFIX: &str = "world_internal_group_created:";
#[cfg(test)]
mod available_history_tests;
mod history;
pub(in crate::world) use history::AvailableSweep;
mod validation;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct OrganizationSplitRequest {
    pub source: OrganizationId,
    /// New, globally unused organization id.
    pub target: OrganizationId,
    pub name: String,
    pub target_governance: GovernancePolicy,
    /// Some iff `target_governance` is Hierarchical (core split rule).
    pub target_office_id: Option<OfficeId>,
    /// Must be contained in `members`.
    pub leader: PersonId,
    /// Strictly ascending, at least two; the source keeps at least one.
    pub members: Vec<PersonId>,
    /// Strictly ascending, nonempty, all owned by the source organization.
    pub accounts: Vec<AccountId>,
    /// Strictly ascending; may be empty.
    pub offices: Vec<OfficeId>,
    /// Source governance approval, exactly as for L4a groups.
    pub authorization: AuthorizationRequest,
    /// Must equal the World tick (and `authorization.tick`).
    pub tick: Tick,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitDenial {
    InternalOnly,
    /// The source is Fixed (recorded only by `attempt_split`).
    FixedMode,
    /// Derived leader support is below the policy minimum (recorded only by
    /// `attempt_split`).
    InsufficientSupport,
    /// The source's operating capacity, or the requested move, violates the
    /// policy minimum (recorded only by `attempt_split`).
    InsufficientCapacity,
    /// Available balances of the selected accounts fail the policy's
    /// `required_available` (recorded only by `attempt_split`).
    InsufficientResources,
}

/// Internal group created in place of a refused InternalOnly split.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DowngradeGroup {
    pub id: u64,
    pub name: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitOutcome {
    Split,
    Denied(SplitDenial),
    /// The split was refused for `cause` and an L4a internal group (same id)
    /// was created instead; nothing else moved.
    Downgraded {
        cause: SplitDenial,
        group_id: u64,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(from = "SplitReceiptWire")]
pub struct SplitReceipt {
    /// 1-based and contiguous in `World::split_receipts()`.
    pub sequence: u64,
    pub outcome: SplitOutcome,
    pub request: OrganizationSplitRequest,
    /// Actual result of the source's governance.
    pub authorization: Authorization,
    /// Derived from the canonical leader (neutral reputation yields 50).
    pub support: u32,
    /// `lifecycle_policy.minimum_support` at the time.
    pub minimum_support: u32,
    /// Economy ledger watermark at the operation.
    pub ledger_boundary: u64,
    /// Lifecycle journal length at the operation. Splits do not write the
    /// journal, so this places the split among merges/dissolutions.
    pub lifecycle_sequence: u64,
    /// Empty when denied.
    pub old_owners: Vec<(AccountId, AccountOwner)>,
    /// Totals of the moved accounts across all four buckets; empty when denied.
    pub moved_resources: Vec<(ResourceId, Quantity)>,
    /// Source board weights of the moved members (removed from the source by
    /// the split), so board ballots remain verifiable; empty when denied.
    pub moved_board_weights: Vec<(PersonId, u64)>,
    /// Rules revision in force; splitting does not bump it.
    pub rules_revision: u64,
    /// Always true: no native confirmation API exists in this slice.
    pub native_projection_pending: bool,
    /// Operating capacity moved from the source to the target; 0 when denied
    /// or when the split tracks no capacity (legacy receipts load as 0).
    #[serde(default)]
    pub moved_capacity: u64,
    /// The `operating_capacity` the caller asked to move. Always serialized.
    /// A receipt whose JSON lacks the field is legacy and derives it on load
    /// (Split -> `moved_capacity`, Denied/Downgraded -> 0).
    pub requested_capacity: u64,
    /// Source operating capacity just before the split when
    /// `moved_capacity > 0` or the denial is `InsufficientCapacity`; 0
    /// otherwise (legacy semantics).
    #[serde(default)]
    pub source_capacity_before: u64,
    /// Assets re-owned from the source to the target, ascending; empty when
    /// denied (legacy receipts load as empty).
    #[serde(default)]
    pub moved_assets: Vec<AssetId>,
    /// Source-namespace asset labels that moved with `moved_assets`, ascending.
    #[serde(default)]
    pub moved_asset_labels: Vec<String>,
    /// Source-namespace contract labels moved to the target, ascending.
    #[serde(default)]
    pub moved_contract_labels: Vec<String>,
    /// Plain internal-group members who left their group because they moved,
    /// as `(group id, ascending people)` ascending by group id; empty when
    /// denied or when no group member moved (legacy receipts load as empty).
    #[serde(default)]
    pub group_departures: Vec<(u64, Vec<PersonId>)>,
    /// Present iff this split formed a governed organization (L4b-8); legacy
    /// receipts load as None.
    #[serde(default)]
    pub formation: Option<FormationEvidence>,
}

/// Ingress shape of `SplitReceipt`: field presence of `requested_capacity` is
/// kept so only a genuinely absent field is treated as legacy (an explicit
/// null or wrong type is a decoding error).
#[derive(Deserialize)]
struct SplitReceiptWire {
    sequence: u64,
    outcome: SplitOutcome,
    request: OrganizationSplitRequest,
    authorization: Authorization,
    support: u32,
    minimum_support: u32,
    ledger_boundary: u64,
    lifecycle_sequence: u64,
    old_owners: Vec<(AccountId, AccountOwner)>,
    moved_resources: Vec<(ResourceId, Quantity)>,
    moved_board_weights: Vec<(PersonId, u64)>,
    rules_revision: u64,
    native_projection_pending: bool,
    #[serde(default)]
    moved_capacity: u64,
    #[serde(default, deserialize_with = "explicit_requested_capacity")]
    requested_capacity: Option<u64>,
    #[serde(default)]
    source_capacity_before: u64,
    #[serde(default)]
    moved_assets: Vec<AssetId>,
    #[serde(default)]
    moved_asset_labels: Vec<String>,
    #[serde(default)]
    moved_contract_labels: Vec<String>,
    #[serde(default)]
    group_departures: Vec<(u64, Vec<PersonId>)>,
    #[serde(default)]
    formation: Option<FormationEvidence>,
}

fn explicit_requested_capacity<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<u64>, D::Error> {
    u64::deserialize(deserializer).map(Some)
}

impl From<SplitReceiptWire> for SplitReceipt {
    fn from(wire: SplitReceiptWire) -> Self {
        let requested_capacity = wire.requested_capacity.unwrap_or(match wire.outcome {
            SplitOutcome::Split => wire.moved_capacity,
            SplitOutcome::Denied(_) | SplitOutcome::Downgraded { .. } => 0,
        });
        Self {
            sequence: wire.sequence,
            outcome: wire.outcome,
            request: wire.request,
            authorization: wire.authorization,
            support: wire.support,
            minimum_support: wire.minimum_support,
            ledger_boundary: wire.ledger_boundary,
            lifecycle_sequence: wire.lifecycle_sequence,
            old_owners: wire.old_owners,
            moved_resources: wire.moved_resources,
            moved_board_weights: wire.moved_board_weights,
            rules_revision: wire.rules_revision,
            native_projection_pending: wire.native_projection_pending,
            moved_capacity: wire.moved_capacity,
            requested_capacity,
            source_capacity_before: wire.source_capacity_before,
            moved_assets: wire.moved_assets,
            moved_asset_labels: wire.moved_asset_labels,
            moved_contract_labels: wire.moved_contract_labels,
            group_departures: wire.group_departures,
            formation: wire.formation,
        }
    }
}

/// Evidence of a governed formation, derived by the World and re-derived on
/// ingress; never caller-supplied support.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FormationEvidence {
    /// Nonempty, trimmed, no control characters.
    pub charter: String,
    /// Equals the receipt's `moved_resources`.
    pub resource_support: Vec<(ResourceId, Quantity)>,
}

/// What a split moves besides members, accounts and offices.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SplitHoldings {
    /// Same meaning as `split_organization_with_capacity`'s moved capacity.
    pub operating_capacity: u64,
    /// Strictly ascending; each owned by the source.
    pub assets: Vec<AssetId>,
    /// Strictly ascending; labels of the source contract-label namespace.
    pub contract_labels: Vec<String>,
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.trim() == name && !name.chars().any(char::is_control)
}

fn strictly_ascending<T: Ord>(items: &[T]) -> bool {
    items.windows(2).all(|pair| pair[0] < pair[1])
}

fn request_shape_is_valid(request: &OrganizationSplitRequest) -> bool {
    valid_name(&request.name)
        && request.target != request.source
        && request.members.len() >= 2
        && strictly_ascending(&request.members)
        && request.members.contains(&request.leader)
        && !request.accounts.is_empty()
        && strictly_ascending(&request.accounts)
        && strictly_ascending(&request.offices)
}

fn check(condition: bool) -> Result<(), WorldError> {
    if condition {
        Ok(())
    } else {
        Err(WorldError::InvalidReference)
    }
}

/// Sum all four buckets per resource with checked arithmetic. Zero totals are
/// omitted, matching the organization resource summary.
fn bucket_totals<'a>(
    balances: impl Iterator<Item = (&'a ResourceId, &'a crate::economy::Balance)>,
) -> Result<Vec<(ResourceId, Quantity)>, WorldError> {
    let mut totals = BTreeMap::<ResourceId, Quantity>::new();
    for (resource, balance) in balances {
        for amount in [
            balance.available,
            balance.reserved,
            balance.in_transit,
            balance.inaccessible,
        ] {
            let total = totals.entry(*resource).or_insert(Quantity::ZERO);
            *total = total.checked_add(amount).ok_or(WorldError::Overflow)?;
        }
    }
    Ok(totals
        .into_iter()
        .filter(|(_, amount)| *amount != Quantity::ZERO)
        .collect())
}

enum Hop<'a> {
    Journal(&'a LifecycleJournalEntry),
    Split(&'a SplitReceipt),
}

type MembershipEnding = (OrganizationId, PersonId, Tick, Tick);
pub(super) type BoardStanding = BTreeMap<OrganizationId, BTreeMap<PersonId, u64>>;

struct MembershipReplay {
    matches: bool,
    endings: Vec<((u64, usize), MembershipEnding)>,
    ambiguous_endings: bool,
}

impl World {
    pub fn split_receipts(&self) -> &[SplitReceipt] {
        &self.split_receipts
    }

    /// Negotiated split of a Dynamic organization into a new one. Atomic:
    /// any error leaves the World unchanged. An InternalOnly source records a
    /// denied receipt (after World-level prechecks) and changes nothing else.
    pub fn split_organization(
        &mut self,
        request: OrganizationSplitRequest,
    ) -> Result<SplitReceipt, WorldError> {
        self.split_organization_with_capacity(request, 0)
    }

    /// Like `split_organization`, additionally moving `moved_capacity` of the
    /// source's operating capacity to the target (conserved, never minted).
    /// Both the moved amount and the source remainder must reach the lifecycle
    /// policy minimum. A denied (InternalOnly) split always records 0.
    pub fn split_organization_with_capacity(
        &mut self,
        request: OrganizationSplitRequest,
        moved_capacity: u64,
    ) -> Result<SplitReceipt, WorldError> {
        self.split_organization_with_holdings(
            request,
            SplitHoldings {
                operating_capacity: moved_capacity,
                ..SplitHoldings::default()
            },
        )
    }

    /// Like `split_organization_with_capacity`, additionally moving the named
    /// assets (with their source labels) and contract labels to the target.
    /// A denied (InternalOnly) split records no holdings.
    pub fn split_organization_with_holdings(
        &mut self,
        request: OrganizationSplitRequest,
        holdings: SplitHoldings,
    ) -> Result<SplitReceipt, WorldError> {
        self.split_or_form(request, holdings, None, None)
    }

    /// Opt-in split attempt: Fixed source, InternalOnly source and
    /// insufficient leader support are recorded as `Denied` (or `Downgraded`
    /// into `downgrade`'s internal group for an InternalOnly source) instead
    /// of returning an error. Hard errors remain errors; a refused attempt
    /// moves nothing. Otherwise identical to
    /// `split_organization_with_holdings`.
    pub fn attempt_split(
        &mut self,
        request: OrganizationSplitRequest,
        holdings: SplitHoldings,
        downgrade: Option<DowngradeGroup>,
    ) -> Result<SplitReceipt, WorldError> {
        self.split_or_form(request, holdings, None, Some(downgrade))
    }

    /// Governed formation of a new organization from a Dynamic source: the
    /// split flow plus formation viability on actual state. Nothing is minted;
    /// every attribute comes from the split, the charter from the request.
    /// An InternalOnly source records a denied receipt without formation.
    pub fn form_organization(
        &mut self,
        request: OrganizationSplitRequest,
        holdings: SplitHoldings,
        charter: String,
    ) -> Result<SplitReceipt, WorldError> {
        if !valid_name(&charter) {
            return Err(WorldError::InvalidReference);
        }
        self.split_or_form(request, holdings, Some(charter), None)
    }

    fn split_or_form(
        &mut self,
        request: OrganizationSplitRequest,
        holdings: SplitHoldings,
        charter: Option<String>,
        attempt: Option<Option<DowngradeGroup>>,
    ) -> Result<SplitReceipt, WorldError> {
        let moved_capacity = holdings.operating_capacity;
        self.transaction(|world| {
            if request.tick != world.tick || request.authorization.tick != world.tick {
                return Err(WorldError::RetrogradeTick);
            }
            if !request.authorization.local_scope || request.authorization.amount != 0 {
                return Err(WorldError::InvalidConfiguration);
            }
            if !request_shape_is_valid(&request) {
                return Err(WorldError::InvalidReference);
            }
            let source = world
                .institutions
                .organizations
                .get(&request.source)
                .ok_or(WorldError::MissingOrganization(request.source))?
                .clone();
            if source.dissolved
                || (attempt.is_none() && source.lifecycle_mode == LifecycleMode::Fixed)
            {
                return Err(WorldError::InvalidConfiguration);
            }
            if world
                .institutions
                .organizations
                .contains_key(&request.target)
            {
                return Err(WorldError::InvalidReference);
            }

            let eligibility = world.eligibility();
            let lookup = |id: PersonId| eligibility.iter().find(|candidate| candidate.person == id);
            let active_members = source
                .members
                .iter()
                .filter(|member| member.left.is_none())
                .count();
            for member in &request.members {
                let person = world
                    .people
                    .get(member)
                    .ok_or(WorldError::MissingPerson(*member))?;
                let summary = lookup(*member).ok_or(WorldError::MissingPerson(*member))?;
                if person.life != LifeState::Alive
                    || !source
                        .members
                        .iter()
                        .any(|row| row.person == *member && row.left.is_none())
                    || person.relations.membership != Some(request.source)
                    || !summary.member_of.contains(&request.source)
                {
                    return Err(WorldError::InvalidReference);
                }
            }
            // The source must keep at least one active member.
            if request.members.len() >= active_members {
                return Err(WorldError::InvalidReference);
            }
            let leader = lookup(request.leader)
                .ok_or(WorldError::MissingPerson(request.leader))?
                .clone();
            if !leader.can_hold(request.source, &[]) {
                return Err(WorldError::InvalidReference);
            }
            let support =
                u32::try_from(leader.support).map_err(|_| WorldError::InvalidReference)?;
            if support > 100 {
                return Err(WorldError::InvalidReference);
            }
            let minimum_support = world.lifecycle_policy.minimum_support;
            if support < minimum_support && attempt.is_none() {
                return Err(WorldError::InvalidConfiguration);
            }

            // The leader, authorizer and voters of a World-authored
            // internal-group receipt of the source cannot depart: the receipt
            // is re-derived from them. Plain members may. (An attempt checks
            // this only once it is known to move people.)
            let pinned_departure = |world: &World| -> Result<bool, WorldError> {
                Ok(world
                    .group_receipt_people(request.source)?
                    .iter()
                    .any(|person| request.members.contains(person)))
            };
            if attempt.is_none() && pinned_departure(world)? {
                return Err(WorldError::InvalidReference);
            }

            for account in &request.accounts {
                let owned = world
                    .economy
                    .accounts
                    .get(account)
                    .is_some_and(|candidate| {
                        candidate.owner == AccountOwner::Organization(request.source)
                    });
                if !owned {
                    return Err(WorldError::InvalidReference);
                }
            }

            let authorization = source
                .clone()
                .authorize(request.authorization.clone(), &eligibility)
                .map_err(WorldError::Institution)?;
            if !authorization.allowed {
                return Err(WorldError::Institution(
                    "split not authorized by source governance".into(),
                ));
            }

            let ledger_boundary = world.economy.ledger.last().map_or(0, |entry| entry.id.0);
            let sequence = u64::try_from(world.split_receipts.len())
                .map_err(|_| WorldError::Overflow)?
                .checked_add(1)
                .ok_or(WorldError::Overflow)?;
            let mut receipt = SplitReceipt {
                sequence,
                outcome: SplitOutcome::Denied(SplitDenial::InternalOnly),
                request: request.clone(),
                authorization,
                support,
                minimum_support,
                ledger_boundary,
                lifecycle_sequence: world.current_authority_sequence(),
                old_owners: Vec::new(),
                moved_resources: Vec::new(),
                moved_board_weights: Vec::new(),
                rules_revision: world.rules_revision,
                native_projection_pending: true,
                moved_capacity: 0,
                requested_capacity: moved_capacity,
                source_capacity_before: 0,
                moved_assets: Vec::new(),
                moved_asset_labels: Vec::new(),
                moved_contract_labels: Vec::new(),
                group_departures: Vec::new(),
                formation: None,
            };
            if let Some(downgrade) = &attempt {
                let cause = if source.lifecycle_mode == LifecycleMode::Fixed {
                    Some(SplitDenial::FixedMode)
                } else if source.lifecycle_mode == LifecycleMode::InternalOnly {
                    Some(SplitDenial::InternalOnly)
                } else if support < minimum_support {
                    Some(SplitDenial::InsufficientSupport)
                } else {
                    None
                };
                if let Some(cause) = cause {
                    receipt.outcome = SplitOutcome::Denied(cause);
                    if cause == SplitDenial::InternalOnly
                        && let Some(group) = downgrade
                    {
                        world.create_internal_group_in(InternalGroupFormationRequest {
                            parent: request.source,
                            id: group.id,
                            name: group.name.clone(),
                            leader: request.leader,
                            members: request.members.clone(),
                            authorization: request.authorization.clone(),
                            tick: request.tick,
                        })?;
                        receipt.outcome = SplitOutcome::Downgraded {
                            cause,
                            group_id: group.id,
                        };
                    }
                    world.push_split_receipt_with_phase(receipt.clone());
                    return Ok(receipt);
                }
                if pinned_departure(world)? {
                    return Err(WorldError::InvalidReference);
                }
            } else if source.lifecycle_mode == LifecycleMode::InternalOnly {
                world.push_split_receipt_with_phase(receipt.clone());
                return Ok(receipt);
            }

            check(
                strictly_ascending(&holdings.assets)
                    && strictly_ascending(&holdings.contract_labels),
            )?;

            // Plain members of the source's internal groups leave them; a
            // group is never emptied.
            let mut group_departures = Vec::new();
            for (id, group) in &world.institutions.internal_groups {
                if group.parent != request.source {
                    continue;
                }
                let departed: Vec<PersonId> = group
                    .members
                    .iter()
                    .filter(|person| request.members.contains(person))
                    .copied()
                    .collect();
                if departed.is_empty() {
                    continue;
                }
                check(departed.len() < group.members.len())?;
                group_departures.push((*id, departed));
            }

            // Dynamic source: offices.
            for office_id in &request.offices {
                let office = source
                    .offices
                    .iter()
                    .find(|office| office.id == *office_id)
                    .ok_or(WorldError::InvalidReference)?;
                if office
                    .titular
                    .iter()
                    .chain(&office.acting)
                    .any(|assignment| {
                        assignment.end.is_none() && !request.members.contains(&assignment.person)
                    })
                {
                    return Err(WorldError::InvalidReference);
                }
            }

            // Accounts bound by other stores cannot change owner here.
            let mut referenced = world.legal_account_references();
            for snapshot in &world.rules_history {
                for binding in &snapshot.bindings {
                    referenced.extend(binding.payout_accounts.iter().copied());
                    referenced.extend(binding.cost_destinations.iter().flatten().copied());
                    referenced.extend(binding.provisions.iter().map(|provision| provision.from));
                }
            }
            referenced.extend(world.actors.values().map(|actor| actor.account));
            if request
                .accounts
                .iter()
                .any(|account| referenced.contains(account))
            {
                return Err(WorldError::InvalidReference);
            }

            let mut moved_resources = Vec::new();
            {
                let mut totals = BTreeMap::<ResourceId, Quantity>::new();
                for account in &request.accounts {
                    let account = &world.economy.accounts[account];
                    for (resource, amount) in bucket_totals(account.balances.iter())? {
                        let total = totals.entry(resource).or_insert(Quantity::ZERO);
                        *total = total.checked_add(amount).ok_or(WorldError::Overflow)?;
                    }
                }
                moved_resources.extend(totals);
            }
            if moved_resources.is_empty() {
                return Err(WorldError::InvalidReference);
            }

            let capacity = source
                .capacities
                .iter()
                .filter(|(key, _)| key == "operating")
                .try_fold(0u64, |sum, (_, value)| sum.checked_add(*value))
                .ok_or(WorldError::Overflow)?;
            let minimum_capacity = world.lifecycle_policy.minimum_operating_capacity;
            let capacity_short = capacity < minimum_capacity
                || (moved_capacity > 0
                    && capacity
                        .checked_sub(moved_capacity)
                        .is_none_or(|remainder| {
                            moved_capacity < minimum_capacity || remainder < minimum_capacity
                        }));
            if capacity_short {
                if attempt.is_none() {
                    return Err(WorldError::InvalidConfiguration);
                }
                receipt.outcome = SplitOutcome::Denied(SplitDenial::InsufficientCapacity);
                receipt.source_capacity_before = capacity;
                world.push_split_receipt_with_phase(receipt.clone());
                return Ok(receipt);
            }

            if !world.has_required_available(
                &request.accounts,
                ledger_boundary,
                &world.lifecycle_policy,
            )? {
                if attempt.is_none() {
                    return Err(WorldError::InvalidConfiguration);
                }
                receipt.outcome = SplitOutcome::Denied(SplitDenial::InsufficientResources);
                world.push_split_receipt_with_phase(receipt.clone());
                return Ok(receipt);
            }
            if charter.is_some() {
                // Formation additionally requires operating infrastructure in
                // the target. Maintenance stock is required for every split.
                if moved_capacity == 0 || moved_capacity < minimum_capacity {
                    return Err(WorldError::InvalidConfiguration);
                }
            }

            let old_owners: Vec<_> = request
                .accounts
                .iter()
                .map(|account| (*account, AccountOwner::Organization(request.source)))
                .collect();
            let remaps: Vec<_> = old_owners
                .iter()
                .map(|(account, owner)| OwnershipRemap {
                    account: *account,
                    expected_owner: *owner,
                    new_owner: AccountOwner::Organization(request.target),
                })
                .collect();
            let economy_before = world.economy.clone();
            world
                .economy
                .remap_ownership_batch(&remaps, world.tick, SPLIT_CAUSE)
                .map_err(WorldError::Economy)?;
            // Contract/asset bindings require organization-owned parties; a
            // binding that depended on a moved account is rejected unless
            // every such binding moves in this split.
            let mut known: BTreeSet<_> = world.institutions.organizations.keys().copied().collect();
            known.insert(request.target);
            let moved_asset_labels = world
                .assets
                .split_move(
                    request.source,
                    request.target,
                    &holdings.assets,
                    &holdings.contract_labels,
                    world.tick,
                    SPLIT_CAUSE,
                    ledger_boundary,
                    &economy_before,
                    &world.economy,
                    &known,
                )
                .map_err(|_| WorldError::InvalidReference)?;
            world.suspend_services_for_moved_facilities(&holdings.assets)?;

            world
                .institutions
                .split_with_capacity(
                    SplitRequest {
                        source: request.source,
                        target: request.target,
                        name: request.name.clone(),
                        target_governance: request.target_governance.clone(),
                        target_office_id: request.target_office_id,
                        selection: Selection {
                            people: request.members.clone(),
                            assets: moved_asset_labels.clone(),
                            contracts: holdings.contract_labels.clone(),
                            offices: request.offices.clone(),
                            resources: moved_resources.clone(),
                        },
                        leader,
                        support,
                        minimum_support,
                        capacity,
                        minimum_capacity,
                        tick: world.tick,
                    },
                    moved_capacity,
                )
                .map_err(WorldError::Institution)?;
            for member in &request.members {
                world
                    .people
                    .get_mut(member)
                    .ok_or(WorldError::MissingPerson(*member))?
                    .relations
                    .membership = Some(request.target);
            }
            if let Some(charter) = &charter {
                let formed = world
                    .institutions
                    .organizations
                    .get_mut(&request.target)
                    .ok_or(WorldError::InvalidReference)?;
                formed.charter = vec![charter.clone()];
                formed.history.push(format!(
                    "formed_from:{}:{}",
                    request.source.0,
                    world.tick.get()
                ));
                receipt.formation = Some(FormationEvidence {
                    charter: charter.clone(),
                    resource_support: moved_resources.clone(),
                });
            }

            receipt.outcome = SplitOutcome::Split;
            if moved_capacity > 0 {
                receipt.moved_capacity = moved_capacity;
                receipt.source_capacity_before = capacity;
            }
            receipt.moved_assets = holdings.assets;
            receipt.moved_asset_labels = moved_asset_labels;
            receipt.moved_contract_labels = holdings.contract_labels;
            receipt.group_departures = group_departures;
            receipt.old_owners = old_owners;
            receipt.moved_resources = moved_resources;
            receipt.moved_board_weights = source
                .board_weights
                .iter()
                .filter(|(person, _)| request.members.contains(person))
                .copied()
                .collect();
            world.push_split_receipt_with_phase(receipt.clone());
            world.interrupt_operations_after_split(&receipt);
            Ok(receipt)
        })
    }

    /// People pinned by World-authored internal-group receipts whose parent is
    /// (or currently resolves to) `organization`: leader, authorizer and
    /// voters. Plain members are not pinned.
    fn group_receipt_people(
        &self,
        organization: OrganizationId,
    ) -> Result<BTreeSet<PersonId>, WorldError> {
        let mut people = BTreeSet::new();
        for marker in self
            .institutions
            .history
            .iter()
            .filter_map(|entry| entry.strip_prefix(GROUP_RECEIPT_PREFIX))
        {
            let receipt: InternalGroupReceipt =
                serde_json::from_str(marker).map_err(|_| WorldError::InvalidReference)?;
            let current_parent = self
                .institutions
                .internal_groups
                .get(&receipt.id)
                .map(|group| group.parent);
            if receipt.parent == organization || current_parent == Some(organization) {
                people.insert(receipt.leader);
                people.insert(receipt.authorization_request.actor);
                people.extend(
                    receipt
                        .authorization_request
                        .votes
                        .iter()
                        .map(|(person, _, _)| *person),
                );
            }
        }
        Ok(people)
    }
}
