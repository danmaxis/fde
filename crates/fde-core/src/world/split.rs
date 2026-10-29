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
mod available_history_tests {
    use super::*;
    use crate::{
        economy::{Economy, ProductionPlan, RouteSummary, StockLocation, TariffSettlement},
        institutions::Institutions,
        justice::{Justice, LegalProfile},
        people::{ActionTemplateConfig, DecisionConfig},
        resources::{Catalogue, ProductionAuthority, ResourceDefinition},
    };

    #[test]
    fn available_history_matches_real_balances_at_each_ledger_boundary() {
        let q = |amount| Quantity::from_scaled(amount).unwrap();
        let resource = ResourceId(1);
        let owner = OrganizationId(1);
        let mut catalogue = Catalogue::new(1);
        let mut definition = ResourceDefinition::stock(resource, "provisions", "food", "unit");
        definition.transferable = true;
        catalogue.insert(definition).unwrap();
        let mut economy = Economy::new(catalogue);
        let a = economy
            .create_account(AccountOwner::Organization(owner), Some(StockLocation(1)))
            .unwrap();
        let b = economy
            .create_account(AccountOwner::Organization(owner), Some(StockLocation(1)))
            .unwrap();
        let c = economy
            .create_account(AccountOwner::Organization(owner), Some(StockLocation(2)))
            .unwrap();
        let mut checkpoints = Vec::new();
        macro_rules! record {
            ($operation:expr) => {{
                let result = $operation.unwrap();
                economy.validate().unwrap();
                checkpoints.push((
                    economy.ledger.last().unwrap().id.0,
                    [a, b, c].map(|account| economy.try_available(account, resource).unwrap()),
                ));
                result
            }};
        }
        record!(economy.initialize(a, resource, q(100), "seed"));
        record!(economy.initialize(b, resource, q(100), "seed"));
        let held = record!(economy.reserve(a, resource, q(10), "held", Tick::ZERO));
        record!(economy.settle_reservation(held, Tick::ZERO));
        let held = record!(economy.reserve(a, resource, q(5), "held", Tick::ZERO));
        record!(economy.release(held, Tick::ZERO));
        record!(economy.set_inaccessible(a, resource, q(7), true, Tick::ZERO, "blocked"));
        record!(economy.set_inaccessible(a, resource, q(7), false, Tick::ZERO, "restored"));
        record!(economy.consume(a, resource, q(1), Tick::ZERO));
        record!(economy.transfer(a, b, resource, q(2), Tick::ZERO));
        record!(economy.import_stock(a, resource, q(2), Tick::ZERO, "import"));
        let recipe = economy
            .register_recipe(
                "source",
                resource,
                q(2),
                q(2),
                vec![],
                ProductionAuthority::Fde,
            )
            .unwrap();
        record!(economy.produce(
            &ProductionPlan {
                account: a,
                recipe,
                quantity: q(2),
                labor: q(2),
                access_granted: true,
                maintenance_current: true
            },
            Tick::ZERO
        ));
        let offer = record!(economy.make_offer(
            a,
            b,
            resource,
            q(2),
            resource,
            q(3),
            Tick::new(10),
            Tick::ZERO
        ));
        record!(economy.accept_offer(offer, Tick::ZERO));
        let route = RouteSummary {
            locations: vec![StockLocation(1), StockLocation(2)],
            duration: 1,
            capacity: q(100),
            risk: 0,
            maximum_accepted_risk: 0,
        };
        let tariff = TariffSettlement {
            payer: a,
            recipient: b,
            resource,
            amount: q(0),
        };
        let delivered =
            record!(economy.dispatch(a, c, resource, q(10), route.clone(), tariff, Tick::ZERO));
        record!(economy.arrive(delivered, Tick::new(1)));
        let cancelled =
            record!(economy.dispatch(a, c, resource, q(5), route.clone(), tariff, Tick::new(1)));
        record!(economy.cancel_shipment(cancelled, Tick::new(1), "cancel"));
        let lost = record!(economy.dispatch(a, c, resource, q(5), route, tariff, Tick::new(1)));
        record!(economy.lose_shipment(lost, Tick::new(1), "loss"));
        let world = World::new(
            Tick::new(1),
            BTreeMap::new(),
            economy,
            Institutions::new([Organization::new(
                owner,
                "Owner",
                GovernancePolicy::Decentralized { local_limit: 1 },
            )
            .unwrap()])
            .unwrap(),
            Justice::new(LegalProfile::default()).unwrap(),
            ActionTemplateConfig {
                version: 1,
                templates: vec![],
            },
            DecisionConfig::default(),
        )
        .unwrap();
        for (boundary, balances) in checkpoints {
            for (account, balance) in [a, b, c].into_iter().zip(balances) {
                let expected = if balance == Quantity::ZERO {
                    vec![]
                } else {
                    vec![(resource, balance)]
                };
                assert_eq!(
                    world.ledger_available_at(&[account], boundary).unwrap(),
                    expected,
                    "account {account:?}, boundary {boundary}"
                );
            }
            let expected = balances
                .into_iter()
                .try_fold(Quantity::ZERO, Quantity::checked_add)
                .unwrap();
            assert_eq!(
                world.ledger_available_at(&[a, b, c], boundary).unwrap(),
                vec![(resource, expected)]
            );
        }
    }
}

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

    /// Ordered journal entries and applied splits. A split with journal
    /// length `k` sits after entry `k` and before entry `k + 1`.
    fn lifecycle_timeline(&self) -> Vec<((u64, usize), Hop<'_>)> {
        let mut hops: Vec<_> = self
            .lifecycle_journal
            .iter()
            .map(|entry| ((entry.sequence, 0), Hop::Journal(entry)))
            .collect();
        hops.extend(
            self.split_receipts
                .iter()
                .enumerate()
                .filter(|(_, receipt)| receipt.outcome == SplitOutcome::Split)
                .map(|(index, receipt)| {
                    (
                        (receipt.lifecycle_sequence, index.saturating_add(1)),
                        Hop::Split(receipt),
                    )
                }),
        );
        hops.sort_by_key(|(key, _)| *key);
        hops
    }

    /// Membership immediately before an operation: journal entries through
    /// `lifecycle_sequence` and split receipts before `split_floor` have run.
    /// Replay each possible bootstrap tenure against the actual membership rows;
    /// zero-length rows alone cannot tell a split from a same-tick merge-back.
    pub(super) fn member_at_transformation_phase(
        &self,
        organization: OrganizationId,
        person: PersonId,
        tick: Tick,
        lifecycle_sequence: u64,
        split_floor: usize,
    ) -> bool {
        let departure_floor = self
            .departure_receipts()
            .iter()
            .take_while(|r| {
                (r.lifecycle_entries_before as u64, r.split_receipts_before)
                    <= (lifecycle_sequence, split_floor)
            })
            .count();
        self.member_at_departure_phase(
            organization,
            person,
            tick,
            lifecycle_sequence,
            split_floor,
            departure_floor,
        )
    }

    pub(super) fn member_at_departure_phase(
        &self,
        organization: OrganizationId,
        person: PersonId,
        tick: Tick,
        lifecycle_sequence: u64,
        split_floor: usize,
        departure_floor: usize,
    ) -> bool {
        self.membership_replay_at_phase(
            organization,
            person,
            tick,
            lifecycle_sequence,
            split_floor,
            departure_floor,
        )
        .is_some_and(|replay| replay.matches)
    }

    /// Each emitted row is owned by one L/S hop in the same exact per-person
    /// chain used by historical authorization. Identical tuples are retained
    /// as separate occurrences, with distinct journal/split positions.
    pub(super) fn transformation_membership_endings_after(
        &self,
        lifecycle_floor: usize,
        split_floor: usize,
        bootstrap: &[MembershipEnding],
    ) -> Result<Vec<MembershipEnding>, WorldError> {
        let mut endings = Vec::new();
        for person in self.people.keys() {
            let mut imported: Vec<_> = bootstrap
                .iter()
                .filter(|row| row.1 == *person)
                .copied()
                .collect();
            let mut relevant = self
                .departure_receipts()
                .iter()
                .any(|r| r.input.subject == *person)
                || self.split_receipts.iter().skip(split_floor).any(|r| {
                    r.outcome == SplitOutcome::Split && r.request.members.contains(person)
                });
            for org in self.institutions.organizations.values() {
                for row in org.members.iter().filter(|m| m.person == *person) {
                    if let Some(left) = row.left {
                        let ending = (org.id, *person, row.joined, left);
                        if let Some(index) = imported.iter().position(|r| *r == ending) {
                            imported.remove(index);
                        } else {
                            relevant = true;
                        }
                    }
                }
            }
            let Some(owner) = self
                .institutions
                .organizations
                .values()
                .find(|org| org.members.iter().any(|m| m.person == *person))
                .map(|org| org.id)
            else {
                if relevant {
                    return Err(WorldError::InvalidReceipt);
                }
                continue;
            };
            let Some(replay) = self.membership_replay_at_phase(
                owner,
                *person,
                self.tick,
                self.current_authority_sequence(),
                self.split_receipts.len(),
                self.departure_receipts().len(),
            ) else {
                if relevant {
                    return Err(WorldError::InvalidReceipt);
                }
                continue;
            };
            endings.extend(replay.endings.into_iter().filter_map(|(key, row)| {
                let imported = if key.1 == 0 {
                    key.0 <= lifecycle_floor as u64
                } else {
                    key.1 <= split_floor
                };
                (!imported).then_some(row)
            }));
        }
        Ok(endings)
    }

    fn membership_replay_at_phase(
        &self,
        organization: OrganizationId,
        person: PersonId,
        tick: Tick,
        lifecycle_sequence: u64,
        split_floor: usize,
        departure_floor: usize,
    ) -> Option<MembershipReplay> {
        // Departure is a terminal membership hop, not an office relocation.
        // At equal L/S positions its journal sequence orders the terminal hop.
        let mut timeline: Vec<_> = self
            .lifecycle_timeline()
            .into_iter()
            .map(|(key, hop)| ((key.0, key.1, 0), Some(hop), None))
            .collect();
        timeline.extend(
            self.departure_receipts()
                .iter()
                .enumerate()
                .map(|(index, r)| {
                    (
                        (
                            r.lifecycle_entries_before as u64,
                            r.split_receipts_before,
                            index + 1,
                        ),
                        None,
                        Some(r),
                    )
                }),
        );
        timeline.sort_by_key(|(key, _, _)| *key);
        let Some((_, first, departure)) = timeline.first() else {
            let matches = self
                .institutions
                .organizations
                .get(&organization)
                .is_some_and(|org| {
                    org.members.iter().any(|row| {
                        row.person == person
                            && row.joined <= tick
                            && row.left.is_none_or(|left| left >= tick)
                    })
                });
            return Some(MembershipReplay {
                matches,
                endings: vec![],
                ambiguous_endings: false,
            });
        };
        let first_tick = match first {
            Some(Hop::Journal(entry)) => entry.tick,
            Some(Hop::Split(receipt)) => receipt.request.tick,
            None => departure.expect("departure hop").input.observed_at,
        };
        let rows: Vec<_> = self
            .institutions
            .organizations
            .iter()
            .flat_map(|(id, org)| {
                org.members
                    .iter()
                    .filter(move |row| row.person == person)
                    .map(move |row| (*id, row.joined, row.left))
            })
            .collect();
        let phase = (lifecycle_sequence, split_floor, departure_floor);
        let mut best: Option<(usize, MembershipReplay)> = None;
        for &(initial, joined, left) in &rows {
            if joined > first_tick || left.is_some_and(|left| left < first_tick) {
                continue;
            }
            let mut remaining = rows.clone();
            let mut current = Some(initial);
            let mut start = joined;
            let mut at_phase = (joined <= tick).then_some(initial);
            let mut consumed = 0usize;
            let mut endings = Vec::new();
            let mut valid = true;
            for (key, hop, departure) in &timeline {
                if let Some(departure) = departure {
                    if departure.input.subject != person {
                        continue;
                    }
                    if current != Some(departure.input.organization) || start != departure.joined_at
                    {
                        valid = false;
                        break;
                    }
                    let Some(index) = remaining.iter().position(|row| {
                        *row == (
                            departure.input.organization,
                            start,
                            Some(departure.input.observed_at),
                        )
                    }) else {
                        valid = false;
                        break;
                    };
                    remaining.remove(index);
                    consumed += 1;
                    current = None;
                    if *key <= phase && departure.input.observed_at <= tick {
                        at_phase = None;
                    }
                    continue;
                }
                let hop = hop.as_ref().expect("transformation hop");
                let (source, target, at, selected) = match hop {
                    Hop::Journal(entry) => (entry.source, entry.successor, entry.tick, false),
                    Hop::Split(receipt) => (
                        receipt.request.source,
                        receipt.request.target,
                        receipt.request.tick,
                        receipt.request.members.contains(&person),
                    ),
                };
                if selected && current != Some(source) {
                    valid = false;
                    break;
                }
                if current == Some(source) && (selected || matches!(hop, Hop::Journal(_))) {
                    let Some(index) = remaining
                        .iter()
                        .position(|row| *row == (source, start, Some(at)))
                    else {
                        valid = false;
                        break;
                    };
                    remaining.remove(index);
                    consumed += 1;
                    endings.push(((key.0, key.1), (source, person, start, at)));
                    current = Some(target);
                    start = at;
                }
                if *key <= phase && at <= tick {
                    at_phase = current;
                }
            }
            if !valid
                || self
                    .people
                    .get(&person)
                    .and_then(|p| p.relations.membership)
                    != current
            {
                continue;
            }
            if let Some(current) = current {
                let Some(index) = remaining
                    .iter()
                    .position(|row| *row == (current, start, None))
                else {
                    continue;
                };
                remaining.remove(index);
                consumed += 1;
            }
            if remaining
                .iter()
                .any(|(_, _, left)| left.is_none_or(|left| left > first_tick))
            {
                continue;
            }
            let matches = at_phase == Some(organization);
            match &mut best {
                Some((score, replay)) if *score == consumed => {
                    replay.matches &= matches;
                    replay.ambiguous_endings |= replay.endings != endings;
                }
                Some((score, _)) if *score > consumed => {}
                _ => {
                    best = Some((
                        consumed,
                        MembershipReplay {
                            matches,
                            endings,
                            ambiguous_endings: false,
                        },
                    ))
                }
            }
        }
        best.and_then(|(_, replay)| (!replay.ambiguous_endings).then_some(replay))
    }

    /// Where an office ends up after the lifecycle position `after`, following
    /// merge/dissolution remaps and split moves in order. `after` is
    /// `(journal sequence, 0)` for a journal entry.
    pub(super) fn office_location_after(
        &self,
        mut organization: OrganizationId,
        mut office: OfficeId,
        after: (u64, usize),
    ) -> (OrganizationId, OfficeId) {
        for (key, hop) in self.lifecycle_timeline() {
            if key <= after {
                continue;
            }
            match hop {
                Hop::Journal(entry) if entry.source == organization => {
                    if let Some((_, mapped)) =
                        entry.office_remaps.iter().find(|(old, _)| *old == office)
                    {
                        organization = entry.successor;
                        office = *mapped;
                    }
                }
                Hop::Split(receipt)
                    if receipt.request.source == organization
                        && receipt.request.offices.contains(&office) =>
                {
                    organization = receipt.request.target;
                }
                _ => {}
            }
        }
        (organization, office)
    }

    /// Bounded view of the same office-only remap chain. Departure does not
    /// relocate an office; its bootstrap projection follows only these hops.
    pub(super) fn office_location_between(
        &self,
        mut organization: OrganizationId,
        mut office: OfficeId,
        after: (u64, usize),
        through: (u64, usize),
    ) -> (OrganizationId, OfficeId) {
        for (key, hop) in self.lifecycle_timeline() {
            if key <= after || key > through {
                continue;
            }
            match hop {
                Hop::Journal(entry) if entry.source == organization => {
                    if let Some((_, mapped)) =
                        entry.office_remaps.iter().find(|(old, _)| *old == office)
                    {
                        organization = entry.successor;
                        office = *mapped;
                    }
                }
                Hop::Split(receipt)
                    if receipt.request.source == organization
                        && receipt.request.offices.contains(&office) =>
                {
                    organization = receipt.request.target;
                }
                _ => {}
            }
        }
        (organization, office)
    }

    /// Undo, on an office-id map, every applied split positioned after the
    /// journal entry `sequence` that has not yet been undone. Used while
    /// replaying the journal backward.
    pub(super) fn unwind_splits_after(
        &self,
        offices: &mut BTreeMap<OrganizationId, BTreeSet<OfficeId>>,
        remaining: &mut Vec<&SplitReceipt>,
        sequence: u64,
    ) -> Result<(), WorldError> {
        while remaining
            .last()
            .is_some_and(|receipt| receipt.lifecycle_sequence >= sequence)
        {
            let receipt = remaining.pop().expect("checked above");
            let request = &receipt.request;
            let target = offices
                .get_mut(&request.target)
                .ok_or(WorldError::InvalidReference)?;
            if let Some(clone) = request.target_office_id
                && !target.remove(&clone)
            {
                return Err(WorldError::InvalidReference);
            }
            for office in &request.offices {
                if !target.remove(office) {
                    return Err(WorldError::InvalidReference);
                }
            }
            offices
                .get_mut(&request.source)
                .ok_or(WorldError::InvalidReference)?
                .extend(request.offices.iter().copied());
        }
        Ok(())
    }

    /// Applied splits, newest last.
    pub(super) fn applied_splits(&self) -> Vec<&SplitReceipt> {
        self.split_receipts
            .iter()
            .filter(|receipt| receipt.outcome == SplitOutcome::Split)
            .collect()
    }

    /// Cross-check every receipt against the actual state it claims to have
    /// produced, and every split artifact against a receipt.
    pub(super) fn validate_splits(&self) -> Result<(), WorldError> {
        let last_ledger = self.economy.ledger.last().map_or(0, |entry| entry.id.0);
        // Status observations record how many splits preceded them; the
        // witness must agree with the receipts' ticks and never decrease.
        let mut prior_witness = 0usize;
        for (observed_at, witness) in self.status_split_witnesses() {
            let count = witness.unwrap_or(0);
            check(
                count >= prior_witness
                    && count <= self.split_receipts.len()
                    && count
                        .checked_sub(1)
                        .is_none_or(|last| self.split_receipts[last].request.tick <= observed_at)
                    && self
                        .split_receipts
                        .get(count)
                        .is_none_or(|next| next.request.tick >= observed_at),
            )?;
            prior_witness = count;
        }
        let mut targets = BTreeSet::new();
        let mut downgraded_groups = BTreeSet::new();
        // Operating capacity tracked per organization touched by a receipt
        // that moved capacity.
        let mut tracked_capacity = BTreeMap::<OrganizationId, u64>::new();
        let mut corroborated_events = BTreeSet::<(AccountId, u64)>::new();
        let mut previous: Option<&SplitReceipt> = None;
        let mut next_entry = 0usize;
        for (index, receipt) in self.split_receipts.iter().enumerate() {
            let request = &receipt.request;
            // Journal entries at or before this receipt's lifecycle position
            // happened first; replay their capacity moves.
            while let Some(entry) = self.lifecycle_journal.get(next_entry)
                && entry.sequence <= receipt.lifecycle_sequence
            {
                self.replay_capacity_entry(entry, &mut tracked_capacity)?;
                next_entry = next_entry.saturating_add(1);
            }
            check(
                u64::try_from(index).ok().and_then(|i| i.checked_add(1)) == Some(receipt.sequence),
            )?;
            check(
                request_shape_is_valid(request)
                    && request.tick <= self.tick
                    && request.authorization.tick == request.tick
                    && request.authorization.local_scope
                    && request.authorization.amount == 0
                    && receipt.native_projection_pending
                    && receipt.support <= 100
                    && self
                        .reputation_at_split(index, request.leader, request.source)
                        .and_then(|score| u32::try_from((i32::from(score) + 100) / 2).ok())
                        == Some(receipt.support)
                    && receipt.authorization.allowed
                    && request
                        .members
                        .iter()
                        .all(|person| self.people.contains_key(person))
                    && self.people.contains_key(&request.authorization.actor),
            )?;
            if let Some(prior) = previous {
                check(
                    prior.request.tick <= request.tick
                        && prior.ledger_boundary <= receipt.ledger_boundary
                        && prior.lifecycle_sequence <= receipt.lifecycle_sequence
                        && prior.rules_revision <= receipt.rules_revision,
                )?;
            }
            previous = Some(receipt);

            // Rules, ledger and lifecycle position in force at the time.
            let snapshot = self
                .rule_snapshot(receipt.rules_revision)
                .map_err(|_| WorldError::InvalidReference)?;
            let next_snapshot = receipt.rules_revision.checked_add(1).and_then(|revision| {
                self.rules_history
                    .iter()
                    .find(|candidate| candidate.revision == revision)
            });
            check(
                snapshot.captured_at <= request.tick
                    && next_snapshot.is_none_or(|next| request.tick <= next.captured_at)
                    && snapshot.lifecycle_policy.minimum_support == receipt.minimum_support
                    && receipt.ledger_boundary >= snapshot.ledger_boundary
                    && receipt.ledger_boundary
                        <= next_snapshot.map_or(last_ledger, |next| next.ledger_boundary)
                    && (receipt.ledger_boundary == 0
                        || self
                            .economy
                            .ledger
                            .iter()
                            .any(|entry| entry.id.0 == receipt.ledger_boundary))
                    && self
                        .authority_sequence_matches_tick(receipt.lifecycle_sequence, request.tick)
                    && self.lifecycle_journal.iter().all(|entry| {
                        if entry.sequence <= receipt.lifecycle_sequence {
                            entry.rules_revision_after <= receipt.rules_revision
                        } else {
                            entry.rules_revision_before >= receipt.rules_revision
                        }
                    }),
            )?;

            let source = self
                .institutions
                .organizations
                .get(&request.source)
                .ok_or(WorldError::InvalidReference)?;
            check(request.members.iter().all(|person| {
                self.member_at_transformation_phase(
                    request.source,
                    *person,
                    request.tick,
                    receipt.lifecycle_sequence,
                    index,
                ) && self
                    .split_person_availability(*person, index, request.tick)
                    .is_some_and(|(alive, detained)| {
                        alive && (*person != request.leader || !detained)
                    })
            }))?;
            check(self.authorization_is_consistent(index, receipt, source))?;

            let refusal_cause = match &receipt.outcome {
                SplitOutcome::Denied(cause) | SplitOutcome::Downgraded { cause, .. } => {
                    Some(*cause)
                }
                SplitOutcome::Split => None,
            };
            if let Some(cause) = refusal_cause {
                // Each cause is re-derived from the source's immutable mode and
                // the support/minimum recorded under the rules snapshot.
                check(match cause {
                    SplitDenial::FixedMode => {
                        source.lifecycle_mode == LifecycleMode::Fixed
                            && matches!(receipt.outcome, SplitOutcome::Denied(_))
                    }
                    SplitDenial::InternalOnly => {
                        source.lifecycle_mode == LifecycleMode::InternalOnly
                    }
                    SplitDenial::InsufficientSupport => {
                        source.lifecycle_mode == LifecycleMode::Dynamic
                            && matches!(receipt.outcome, SplitOutcome::Denied(_))
                            && receipt.minimum_support > receipt.support
                    }
                    SplitDenial::InsufficientCapacity => {
                        let minimum = snapshot.lifecycle_policy.minimum_operating_capacity;
                        let before = receipt.source_capacity_before;
                        let requested = receipt.requested_capacity;
                        source.lifecycle_mode == LifecycleMode::Dynamic
                            && matches!(receipt.outcome, SplitOutcome::Denied(_))
                            && receipt.minimum_support <= receipt.support
                            && (before < minimum
                                || (requested > 0
                                    && before.checked_sub(requested).is_none_or(|remainder| {
                                        requested < minimum || remainder < minimum
                                    })))
                            && self.capacity_before_receipt(
                                request.source,
                                receipt.lifecycle_sequence,
                                index,
                            )? == Some(before)
                    }
                    SplitDenial::InsufficientResources => {
                        let minimum = snapshot.lifecycle_policy.minimum_operating_capacity;
                        let requested = receipt.requested_capacity;
                        source.lifecycle_mode == LifecycleMode::Dynamic
                            && matches!(receipt.outcome, SplitOutcome::Denied(_))
                            && receipt.minimum_support <= receipt.support
                            && receipt.source_capacity_before == 0
                            && !self.has_required_available(
                                &request.accounts,
                                receipt.ledger_boundary,
                                &snapshot.lifecycle_policy,
                            )?
                            && self
                                .capacity_before_receipt(
                                    request.source,
                                    receipt.lifecycle_sequence,
                                    index,
                                )?
                                .is_some_and(|actual| {
                                    actual >= minimum
                                        && (requested == 0
                                            || (requested >= minimum
                                                && actual
                                                    .checked_sub(requested)
                                                    .is_some_and(|remainder| remainder >= minimum)))
                                })
                    }
                })?;
                if let SplitOutcome::Downgraded { cause, group_id } = &receipt.outcome {
                    check(
                        *cause == SplitDenial::InternalOnly
                            && downgraded_groups.insert(*group_id)
                            && self.group_creation_receipt(*group_id).is_some_and(|group| {
                                group.created_at == request.tick
                                    && group.parent == request.source
                                    && group.leader == request.leader
                                    && group.members == request.members
                                    && group.authorization_request == request.authorization
                                    && group.authorization == receipt.authorization
                                    && group.lifecycle_sequence == receipt.lifecycle_sequence
                                    && group.rules_revision == receipt.rules_revision
                                    && usize::try_from(group.existing_split_receipts) == Ok(index)
                            }),
                    )?;
                }
                // Every named account existed and belonged to the source at
                // this receipt's position (later remaps undone, fail closed).
                for account in &request.accounts {
                    check(
                        self.owner_before_receipt(*account, receipt.lifecycle_sequence, index)?
                            == Some(AccountOwner::Organization(request.source)),
                    )?;
                }
                check(
                    receipt.moved_capacity == 0
                        && (receipt.source_capacity_before == 0
                            || receipt.outcome
                                == SplitOutcome::Denied(SplitDenial::InsufficientCapacity))
                        && receipt.moved_assets.is_empty()
                        && receipt.moved_asset_labels.is_empty()
                        && receipt.moved_contract_labels.is_empty()
                        && receipt.old_owners.is_empty()
                        && receipt.moved_resources.is_empty()
                        && receipt.moved_board_weights.is_empty()
                        && receipt.group_departures.is_empty()
                        && receipt.formation.is_none(),
                )?;
            } else {
                {
                    check(
                        source.lifecycle_mode == LifecycleMode::Dynamic
                            && receipt.minimum_support <= receipt.support
                            && targets.insert(request.target),
                    )?;
                    check(
                        strictly_ascending(&receipt.moved_assets)
                            && strictly_ascending(&receipt.moved_asset_labels)
                            && strictly_ascending(&receipt.moved_contract_labels),
                    )?;
                    check(receipt.requested_capacity == receipt.moved_capacity)?;
                    if receipt.moved_capacity == 0 {
                        check(receipt.source_capacity_before == 0)?;
                    } else {
                        let minimum = snapshot.lifecycle_policy.minimum_operating_capacity;
                        let remainder = receipt
                            .source_capacity_before
                            .checked_sub(receipt.moved_capacity)
                            .ok_or(WorldError::InvalidReference)?;
                        check(
                            receipt.moved_capacity >= minimum
                                && remainder >= minimum
                                && tracked_capacity.get(&request.source).is_none_or(|tracked| {
                                    *tracked == receipt.source_capacity_before
                                })
                                && !tracked_capacity.contains_key(&request.target),
                        )?;
                        tracked_capacity.insert(request.source, remainder);
                        tracked_capacity.insert(request.target, receipt.moved_capacity);
                    }
                    let policy = &snapshot.lifecycle_policy;
                    check(self.has_required_available(
                        &request.accounts,
                        receipt.ledger_boundary,
                        policy,
                    )?)?;
                    if let Some(formation) = &receipt.formation {
                        check(
                            valid_name(&formation.charter)
                                && formation.resource_support == receipt.moved_resources
                                && receipt.moved_capacity > 0
                                && receipt.moved_capacity >= policy.minimum_operating_capacity
                                && self
                                    .institutions
                                    .organizations
                                    .get(&request.target)
                                    .is_some_and(|target| {
                                        target.charter == [formation.charter.clone()]
                                    }),
                        )?;
                    }
                    self.validate_applied_split(
                        index,
                        receipt,
                        source,
                        snapshot.ownership_sequence,
                        next_snapshot.map(|next| next.ownership_sequence),
                        &mut corroborated_events,
                    )?;
                }
            }
        }

        for entry in &self.lifecycle_journal[next_entry.min(self.lifecycle_journal.len())..] {
            self.replay_capacity_entry(entry, &mut tracked_capacity)?;
        }
        for (organization, expected) in &tracked_capacity {
            let organization = self
                .institutions
                .organizations
                .get(organization)
                .ok_or(WorldError::InvalidReference)?;
            let actual = organization
                .capacities
                .iter()
                .filter(|(key, _)| key == "operating")
                .try_fold(0u64, |sum, (_, value)| sum.checked_add(*value))
                .ok_or(WorldError::Overflow)?;
            check(actual == *expected)?;
        }

        // No split artifact may exist without its receipt.
        for (account, events) in &self.economy.ownership_history {
            for event in events.iter().filter(|event| event.cause == SPLIT_CAUSE) {
                check(corroborated_events.contains(&(*account, event.sequence)))?;
            }
        }
        for organization in self.institutions.organizations.values() {
            for entry in &organization.history {
                let marker = |prefix: &str| -> Option<(OrganizationId, Tick)> {
                    let (other, tick) = entry.strip_prefix(prefix)?.split_once(':')?;
                    Some((
                        OrganizationId(other.parse().ok()?),
                        Tick::new(tick.parse().ok()?),
                    ))
                };
                let applied = |source: OrganizationId, target: OrganizationId, tick: Tick| {
                    self.split_receipts.iter().any(|receipt| {
                        receipt.outcome == SplitOutcome::Split
                            && receipt.request.source == source
                            && receipt.request.target == target
                            && receipt.request.tick == tick
                    })
                };
                if entry.starts_with("formed_from:") {
                    let (source, tick) =
                        marker("formed_from:").ok_or(WorldError::InvalidReference)?;
                    check(self.split_receipts.iter().any(|receipt| {
                        receipt.formation.is_some()
                            && receipt.outcome == SplitOutcome::Split
                            && receipt.request.source == source
                            && receipt.request.target == organization.id
                            && receipt.request.tick == tick
                    }))?;
                } else if entry.starts_with("split_from:") {
                    let (source, tick) =
                        marker("split_from:").ok_or(WorldError::InvalidReference)?;
                    check(applied(source, organization.id, tick))?;
                } else if entry.starts_with("split_to:") {
                    let (target, tick) = marker("split_to:").ok_or(WorldError::InvalidReference)?;
                    check(applied(organization.id, target, tick))?;
                }
            }
        }
        Ok(())
    }

    /// Replay one merge/dissolve on the tracked operating-capacity chain. The
    /// source's capacity must equal the recorded move, the dissolved source
    /// ends at zero and the successor gains exactly the moved amount. A legacy
    /// entry (nothing moved while the source still holds capacity) leaves the
    /// source untracked, as dissolved organizations were before L4b-7.
    fn replay_capacity_entry(
        &self,
        entry: &LifecycleJournalEntry,
        tracked: &mut BTreeMap<OrganizationId, u64>,
    ) -> Result<(), WorldError> {
        let moved = entry.moved_capacity;
        // Legacy: nothing moved and no successor witness was recorded.
        if moved == 0 && entry.successor_capacity_before.is_none() {
            tracked.remove(&entry.source);
            return Ok(());
        }
        // A recorded move always carries the successor witness.
        check(entry.successor_capacity_before.is_some())?;
        check(
            tracked
                .get(&entry.source)
                .is_none_or(|value| *value == moved),
        )?;
        let base = match (
            tracked.get(&entry.successor).copied(),
            entry.successor_capacity_before,
        ) {
            (Some(known), Some(before)) => {
                check(known == before)?;
                Some(known)
            }
            (known, before) => known.or(before),
        };
        tracked.insert(entry.source, 0);
        if let Some(base) = base {
            tracked.insert(
                entry.successor,
                base.checked_add(moved).ok_or(WorldError::Overflow)?,
            );
        }
        Ok(())
    }

    fn validate_applied_split(
        &self,
        index: usize,
        receipt: &SplitReceipt,
        source: &Organization,
        snapshot_sequence: u64,
        next_sequence: Option<u64>,
        corroborated_events: &mut BTreeSet<(AccountId, u64)>,
    ) -> Result<(), WorldError> {
        let request = &receipt.request;
        let tick = request.tick;
        let target = self
            .institutions
            .organizations
            .get(&request.target)
            .ok_or(WorldError::InvalidReference)?;
        let count = |organization: &Organization, marker: String| {
            organization
                .history
                .iter()
                .filter(|entry| **entry == marker)
                .count()
        };
        let formed_marker = format!("formed_from:{}:{}", request.source.0, tick.get());
        check(count(target, formed_marker) == usize::from(receipt.formation.is_some()))?;
        check(
            target.name == request.name
                && target.governance == request.target_governance
                && target.lifecycle_mode == LifecycleMode::Dynamic
                && count(
                    target,
                    format!("split_from:{}:{}", request.source.0, tick.get()),
                ) == 1
                && count(
                    source,
                    format!("split_to:{}:{}", request.target.0, tick.get()),
                ) == 1,
        )?;
        // Membership rows: left the source, joined the target, at the tick.
        for person in &request.members {
            check(
                source.members.iter().any(|row| {
                    row.person == *person && row.joined <= tick && row.left == Some(tick)
                }) && target
                    .members
                    .iter()
                    .any(|row| row.person == *person && row.joined == tick),
            )?;
        }
        // Offices keep their ids and are still reachable from the target.
        for office in &request.offices {
            check(
                !source
                    .offices
                    .iter()
                    .any(|candidate| candidate.id == *office),
            )?;
            let (organization, resolved) = self.office_location_after(
                request.target,
                *office,
                (receipt.lifecycle_sequence, index.saturating_add(1)),
            );
            check(
                self.institutions
                    .organizations
                    .get(&organization)
                    .is_some_and(|holder| {
                        holder
                            .offices
                            .iter()
                            .any(|candidate| candidate.id == resolved)
                    }),
            )?;
        }
        // Exactly one ownership event per moved account, in the right window.
        let expected_owners: Vec<_> = request
            .accounts
            .iter()
            .map(|account| (*account, AccountOwner::Organization(request.source)))
            .collect();
        check(receipt.old_owners == expected_owners)?;
        for account in &request.accounts {
            let history = self
                .economy
                .ownership_history(*account)
                .map_err(WorldError::Economy)?;
            let mut matching = history.iter().filter(|event| {
                event.cause == SPLIT_CAUSE
                    && event.tick == tick
                    && event.ledger_boundary.0 == receipt.ledger_boundary
                    && event.previous_owner == Some(AccountOwner::Organization(request.source))
                    && event.new_owner == AccountOwner::Organization(request.target)
            });
            let event = matching.next().ok_or(WorldError::InvalidReference)?;
            check(
                matching.next().is_none()
                    && event.sequence > snapshot_sequence
                    && next_sequence.is_none_or(|next| event.sequence <= next)
                    && corroborated_events.insert((*account, event.sequence)),
            )?;
        }
        let weights = self.board_weights_at_transformation_phase(
            request.source,
            receipt.lifecycle_sequence,
            index,
        )?;
        check(
            strictly_ascending(
                &receipt
                    .moved_board_weights
                    .iter()
                    .map(|(p, _)| *p)
                    .collect::<Vec<_>>(),
            ) && weights
                .into_iter()
                .filter(|(person, _)| request.members.contains(person))
                .eq(receipt.moved_board_weights.iter().copied()),
        )?;
        check(
            receipt.moved_resources
                == self.ledger_totals_at(&request.accounts, receipt.ledger_boundary)?,
        )
    }

    /// Owner of `account` just before the receipt at `index`: the current owner
    /// with every later remap (merge/dissolve/applied split) undone. `None`
    /// when the account does not exist.
    fn owner_before_receipt(
        &self,
        account: AccountId,
        lifecycle_sequence: u64,
        index: usize,
    ) -> Result<Option<AccountOwner>, WorldError> {
        let Some(current) = self.economy.accounts.get(&account) else {
            return Ok(None);
        };
        let mut owner = current.owner;
        let floor = (lifecycle_sequence, index.saturating_add(1));
        for (key, hop) in self.lifecycle_timeline().into_iter().rev() {
            if key <= floor {
                break;
            }
            let old_owners = match hop {
                Hop::Journal(entry) => &entry.old_owners,
                Hop::Split(receipt) => &receipt.old_owners,
            };
            if let Some((_, previous)) = old_owners.iter().find(|(id, _)| *id == account) {
                owner = *previous;
            }
        }
        Ok(Some(owner))
    }

    /// The source's total operating capacity just before the receipt at
    /// `index`, re-derived by undoing every later capacity-moving hop from the
    /// current state. `None` when a later legacy journal entry hides it.
    fn capacity_before_receipt(
        &self,
        organization: OrganizationId,
        lifecycle_sequence: u64,
        index: usize,
    ) -> Result<Option<u64>, WorldError> {
        let mut capacity = self
            .institutions
            .organizations
            .get(&organization)
            .ok_or(WorldError::InvalidReference)?
            .capacities
            .iter()
            .filter(|(key, _)| key == "operating")
            .try_fold(0u64, |sum, (_, value)| sum.checked_add(*value))
            .ok_or(WorldError::Overflow)?;
        let floor = (lifecycle_sequence, index.saturating_add(1));
        for (key, hop) in self.lifecycle_timeline().into_iter().rev() {
            if key <= floor {
                break;
            }
            match hop {
                Hop::Journal(entry) => {
                    if entry.source == organization {
                        if entry.moved_capacity == 0 && entry.successor_capacity_before.is_none() {
                            return Ok(None);
                        }
                        capacity = entry.moved_capacity;
                    } else if entry.successor == organization {
                        capacity = capacity
                            .checked_sub(entry.moved_capacity)
                            .ok_or(WorldError::InvalidReference)?;
                    }
                }
                Hop::Split(receipt) => {
                    if receipt.request.source == organization {
                        capacity = capacity
                            .checked_add(receipt.moved_capacity)
                            .ok_or(WorldError::Overflow)?;
                    } else if receipt.request.target == organization {
                        capacity = capacity
                            .checked_sub(receipt.moved_capacity)
                            .ok_or(WorldError::InvalidReference)?;
                    }
                }
            }
        }
        Ok(Some(capacity))
    }

    fn has_required_available(
        &self,
        accounts: &[AccountId],
        boundary: u64,
        policy: &super::LifecyclePolicy,
    ) -> Result<bool, WorldError> {
        if policy.required_available.is_empty() {
            return Ok(true);
        }
        let available = self.ledger_available_at(accounts, boundary)?;
        Ok(policy.required_available.iter().all(|(resource, need)| {
            available
                .iter()
                .find(|(held, _)| held == resource)
                .is_some_and(|(_, amount)| amount >= need)
        }))
    }

    /// Undo later weight transfers, including the current split when validating
    /// its pre-operation state. Mergers retain source weights as history but
    /// copy them to the successor; splits remove them from the source.
    fn board_weights_at_transformation_phase(
        &self,
        organization: OrganizationId,
        lifecycle_sequence: u64,
        split_floor: usize,
    ) -> Result<BTreeMap<PersonId, u64>, WorldError> {
        let departures = self
            .departure_receipts()
            .iter()
            .take_while(|r| {
                (r.lifecycle_entries_before as u64, r.split_receipts_before)
                    <= (lifecycle_sequence, split_floor)
            })
            .count();
        self.board_weights_at_departure_phase(
            organization,
            lifecycle_sequence,
            split_floor,
            departures,
        )
    }

    pub(super) fn board_weights_at_departure_phase(
        &self,
        organization: OrganizationId,
        lifecycle_sequence: u64,
        split_floor: usize,
        departure_floor: usize,
    ) -> Result<BTreeMap<PersonId, u64>, WorldError> {
        self.board_standing_at_phase(lifecycle_sequence, split_floor, departure_floor)?
            .remove(&organization)
            .ok_or(WorldError::InvalidReference)
    }

    /// L/S keys already bind to shared-history markers; the departure floor is
    /// obtained from that same log. Undo each actual standing ending at its
    /// position, before undoing the preceding copy/removal transformations.
    pub(super) fn board_standing_at_phase(
        &self,
        lifecycle_sequence: u64,
        split_floor: usize,
        departure_floor: usize,
    ) -> Result<BoardStanding, WorldError> {
        let mut weights: BoardStanding = self
            .institutions
            .organizations
            .iter()
            .map(|(id, org)| (*id, org.board_weights.iter().copied().collect()))
            .collect();
        let mut timeline: Vec<_> = self
            .lifecycle_timeline()
            .into_iter()
            .map(|(key, hop)| ((key.0, key.1, 0), Some(hop), None))
            .collect();
        timeline.extend(
            self.departure_receipts()
                .iter()
                .enumerate()
                .map(|(index, receipt)| {
                    (
                        (
                            receipt.lifecycle_entries_before as u64,
                            receipt.split_receipts_before,
                            index + 1,
                        ),
                        None,
                        Some(receipt),
                    )
                }),
        );
        timeline.sort_by_key(|(key, _, _)| *key);
        for (key, hop, departure) in timeline.into_iter().rev() {
            if key <= (lifecycle_sequence, split_floor, departure_floor) {
                break;
            }
            if let Some(receipt) = departure {
                if let Some(weight) = receipt.ended_board_weight {
                    check(
                        weight > 0
                            && weights
                                .get_mut(&receipt.input.organization)
                                .ok_or(WorldError::InvalidReference)?
                                .insert(receipt.input.subject, weight)
                                .is_none(),
                    )?;
                }
                continue;
            }
            match hop.expect("board transformation hop") {
                Hop::Journal(entry) => {
                    let moved = weights
                        .get(&entry.source)
                        .ok_or(WorldError::InvalidReference)?
                        .clone();
                    let successor = weights
                        .get_mut(&entry.successor)
                        .ok_or(WorldError::InvalidReference)?;
                    for (person, weight) in moved {
                        check(successor.remove(&person) == Some(weight))?;
                    }
                }
                Hop::Split(receipt) => {
                    let target = weights
                        .get_mut(&receipt.request.target)
                        .ok_or(WorldError::InvalidReference)?;
                    check(
                        target
                            .iter()
                            .map(|(p, w)| (*p, *w))
                            .eq(receipt.moved_board_weights.iter().copied()),
                    )?;
                    target.clear();
                    let source = weights
                        .get_mut(&receipt.request.source)
                        .ok_or(WorldError::InvalidReference)?;
                    for (person, weight) in &receipt.moved_board_weights {
                        check(
                            *weight > 0
                                && receipt.request.members.contains(person)
                                && source.insert(*person, *weight).is_none(),
                        )?;
                    }
                }
            }
        }
        Ok(weights)
    }

    /// Only spendable stock at the exact operation boundary. Reservation
    /// settlement and shipment loss do not debit available stock a second time.
    pub(super) fn ledger_available_at(
        &self,
        accounts: &[AccountId],
        boundary: u64,
    ) -> Result<Vec<(ResourceId, Quantity)>, WorldError> {
        let mut totals = BTreeMap::<ResourceId, i128>::new();
        for entry in self
            .economy
            .ledger
            .iter()
            .filter(|entry| entry.id.0 <= boundary)
        {
            let (debit, credit) = match entry.operation.as_str() {
                "initialization" | "production" | "import" | "reserved_transfer" | "arrival" => {
                    (false, true)
                }
                "consume" | "reserve" | "dispatch" | "access_block" => (true, false),
                "release" | "shipment_cancel" | "access_restore" => (false, true),
                "transfer" => (true, true),
                "settlement" | "loss" => (false, false),
                _ => return Err(WorldError::InvalidReference),
            };
            let selected = |account: Option<AccountId>| {
                account.is_some_and(|account| accounts.binary_search(&account).is_ok())
            };
            let sign = i128::from(credit && selected(entry.to))
                - i128::from(debit && selected(entry.from));
            let total = totals.entry(entry.resource).or_default();
            *total = total
                .checked_add(sign * i128::from(entry.quantity.scaled()))
                .ok_or(WorldError::Overflow)?;
        }
        totals
            .into_iter()
            .filter(|(_, amount)| *amount != 0)
            .map(|(resource, amount)| {
                let amount = i64::try_from(amount).map_err(|_| WorldError::Overflow)?;
                let quantity = Quantity::from_scaled(amount).ok_or(WorldError::InvalidReference)?;
                Ok((resource, quantity))
            })
            .collect()
    }

    /// Per-resource totals of `accounts` at a ledger watermark, re-derived from
    /// the canonical ledger rather than from current balances.
    fn ledger_totals_at(
        &self,
        accounts: &[AccountId],
        boundary: u64,
    ) -> Result<Vec<(ResourceId, Quantity)>, WorldError> {
        let mut totals = BTreeMap::<ResourceId, i128>::new();
        let mut apply = |resource: ResourceId, quantity: Quantity, sign: i128| {
            let total = totals.entry(resource).or_insert(0);
            *total = total
                .checked_add(sign * i128::from(quantity.scaled()))
                .ok_or(WorldError::Overflow)?;
            Ok::<(), WorldError>(())
        };
        for entry in self
            .economy
            .ledger
            .iter()
            .filter(|entry| entry.id.0 <= boundary)
        {
            let tracked =
                |account: Option<AccountId>| account.is_some_and(|id| accounts.contains(&id));
            match entry.movement {
                LedgerMovement::Source if tracked(entry.to) => {
                    apply(entry.resource, entry.quantity, 1)?
                }
                LedgerMovement::Sink if tracked(entry.from) => {
                    apply(entry.resource, entry.quantity, -1)?
                }
                LedgerMovement::Transfer => {
                    if tracked(entry.to) {
                        apply(entry.resource, entry.quantity, 1)?;
                    }
                    if tracked(entry.from) {
                        apply(entry.resource, entry.quantity, -1)?;
                    }
                }
                _ => {}
            }
        }
        totals
            .into_iter()
            .filter(|(_, total)| *total != 0)
            .map(|(resource, total)| {
                let scaled = i64::try_from(total).map_err(|_| WorldError::Overflow)?;
                Ok((
                    resource,
                    Quantity::from_scaled(scaled).ok_or(WorldError::Overflow)?,
                ))
            })
            .collect()
    }

    /// Re-derive the governance verdict at the split phase: membership rows,
    /// historical availability from status witnesses, governing-office
    /// tenure, ballot eligibility and registered board weights.
    fn authorization_is_consistent(
        &self,
        index: usize,
        receipt: &SplitReceipt,
        source: &Organization,
    ) -> bool {
        let request = &receipt.request.authorization;
        let tick = receipt.request.tick;
        let available_then = |person: PersonId| {
            self.split_person_availability(person, index, tick)
                .is_some_and(|(alive, detained)| alive && !detained)
        };
        let member_then = |person: PersonId| {
            available_then(person)
                && self.member_at_transformation_phase(
                    source.id,
                    person,
                    tick,
                    receipt.lifecycle_sequence,
                    index,
                )
        };
        let actor_ok = member_then(request.actor);
        let voters: BTreeSet<_> = request.votes.iter().map(|(person, _, _)| *person).collect();
        if voters.len() != request.votes.len()
            || !request
                .votes
                .iter()
                .all(|(person, _, _)| member_then(*person))
        {
            return false;
        }
        let tally = |weight_of: &dyn Fn(PersonId, u64) -> Option<u64>| {
            request
                .votes
                .iter()
                .try_fold((0u64, 0u64), |(yes, total), (person, vote, weight)| {
                    let weight = weight_of(*person, *weight)?;
                    Some((
                        if *vote { yes.checked_add(weight)? } else { yes },
                        total.checked_add(weight)?,
                    ))
                })
        };
        let unit = |_: PersonId, weight: u64| (weight == 1).then_some(1);
        let historical_weights = self
            .board_weights_at_transformation_phase(source.id, receipt.lifecycle_sequence, index)
            .ok();
        let registered = |person: PersonId, weight: u64| {
            let expected = *historical_weights.as_ref()?.get(&person)?;
            (expected > 0 && expected == weight).then_some(weight)
        };
        let (reason, yes, total, allowed) = match source.governance {
            GovernancePolicy::Hierarchical { office } => {
                let (holder, office) = self.office_location_after(
                    source.id,
                    office,
                    (receipt.lifecycle_sequence, index.saturating_add(1)),
                );
                let holds = self
                    .institutions
                    .organizations
                    .get(&holder)
                    .and_then(|organization| {
                        organization
                            .offices
                            .iter()
                            .find(|candidate| candidate.id == office)
                    })
                    .is_some_and(|office| {
                        office
                            .titular
                            .iter()
                            .chain(&office.acting)
                            .any(|assignment| {
                                assignment.person == request.actor
                                    && assignment.start <= tick
                                    && assignment.end.is_none_or(|end| end >= tick)
                            })
                    });
                ("hierarchical authority", 1, 1, actor_ok && holds)
            }
            GovernancePolicy::Council { quorum, majority } => {
                let Some((yes, total)) = tally(&unit) else {
                    return false;
                };
                (
                    "quorum/majority",
                    yes,
                    total,
                    actor_ok
                        && total >= u64::from(quorum)
                        && yes >= u64::from(majority)
                        && yes > total - yes,
                )
            }
            GovernancePolicy::Democracy {
                quorum,
                majority,
                period,
            } => {
                let Some((yes, total)) = tally(&unit) else {
                    return false;
                };
                (
                    "quorum/majority",
                    yes,
                    total,
                    actor_ok
                        && tick.get().is_multiple_of(period)
                        && total >= u64::from(quorum)
                        && yes >= u64::from(majority)
                        && yes > total - yes,
                )
            }
            GovernancePolicy::Board {
                quorum_weight,
                majority_weight,
            } => {
                let Some((yes, total)) = tally(&registered) else {
                    return false;
                };
                (
                    "weighted board vote",
                    yes,
                    total,
                    actor_ok
                        && total >= quorum_weight
                        && yes >= majority_weight
                        && yes > total - yes,
                )
            }
            GovernancePolicy::Charismatic {
                leader,
                minimum_support,
            } => (
                "eligible charismatic leader",
                1,
                1,
                actor_ok
                    && request.actor == leader
                    && self.people.get(&leader).is_some_and(|person| {
                        self.reputation_at_split(index, person.id, source.id)
                            .is_some_and(|score| (i32::from(score) + 100) / 2 >= minimum_support)
                    }),
            ),
            GovernancePolicy::Decentralized { local_limit } => (
                "bounded local authorization",
                1,
                1,
                actor_ok && request.local_scope && request.amount <= local_limit,
            ),
        };
        allowed
            && receipt.authorization
                == (Authorization {
                    allowed,
                    reason: reason.into(),
                    yes_weight: yes,
                    total_weight: total,
                })
    }
}
