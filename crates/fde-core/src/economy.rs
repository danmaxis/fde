//! Deterministic, auditable economy state. All public mutations validate a
//! candidate before replacing live state; no provider or clock is consulted.
use crate::resources::{Catalogue, ProductionAuthority};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

macro_rules! id {
    ($n:ident) => {
        #[derive(
            Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $n(pub u64);
    };
}

#[cfg(test)]
mod ownership_counter_tests {
    use super::*;

    #[test]
    fn staged_action_movements_match_public_transactions() {
        let mut catalogue = Catalogue::new(1);
        let mut resource =
            crate::resources::ResourceDefinition::stock(ResourceId(1), "stock", "stock", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
        let mut checked = Economy::new(catalogue);
        let from = checked
            .create_account(AccountOwner::Person(PersonId(1)), None)
            .unwrap();
        let to = checked
            .create_account(AccountOwner::Person(PersonId(2)), None)
            .unwrap();
        let q = |n| Quantity::from_scaled(n).unwrap();
        checked
            .initialize(from, ResourceId(1), q(5_000), "opening")
            .unwrap();
        let mut staged = checked.clone();
        let hold = checked
            .reserve(from, ResourceId(1), q(1_000), "held", Tick::ZERO)
            .unwrap();
        let staged_hold = staged
            .stage_reservation(from, ResourceId(1), q(1_000), "held", Tick::ZERO)
            .unwrap();
        assert_eq!(hold, staged_hold);
        checked.release(hold, Tick::ZERO).unwrap();
        staged.stage_release(staged_hold, Tick::ZERO).unwrap();
        checked
            .transfer(from, to, ResourceId(1), q(500), Tick::ZERO)
            .unwrap();
        staged
            .stage_transfer(from, to, ResourceId(1), q(500), Tick::ZERO, "transfer")
            .unwrap();
        checked
            .consume(from, ResourceId(1), q(200), Tick::ZERO)
            .unwrap();
        staged
            .stage_consumption(from, ResourceId(1), q(200), Tick::ZERO)
            .unwrap();
        staged.validate().unwrap();
        assert_eq!(staged, checked);
    }

    #[test]
    fn ownership_sequence_overflow_does_not_commit_a_batch() {
        let mut economy = Economy::new(Catalogue::new(Catalogue::SCHEMA_VERSION));
        let prior = AccountOwner::Person(PersonId(1));
        let next = AccountOwner::Organization(OrganizationId(2));
        let account = economy.create_account(prior, None).unwrap();
        economy.next_ownership_event = u64::MAX;
        let before = economy.clone();
        assert_eq!(
            economy.remap_ownership_batch(
                &[OwnershipRemap {
                    account,
                    expected_owner: prior,
                    new_owner: next
                }],
                Tick::ZERO,
                "overflow_test"
            ),
            Err(EconomyError::Overflow)
        );
        assert_eq!(economy, before);
    }

    #[test]
    fn next_reservation_reports_the_id_the_allocator_will_hand_out() {
        let mut catalogue = Catalogue::new(Catalogue::SCHEMA_VERSION);
        let mut resource =
            crate::resources::ResourceDefinition::stock(ResourceId(1), "goods", "goods", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
        let mut economy = Economy::new(catalogue);
        let account = economy
            .create_account(AccountOwner::Person(PersonId(1)), None)
            .unwrap();
        economy
            .initialize(
                account,
                ResourceId(1),
                Quantity::from_scaled(10).unwrap(),
                "stock",
            )
            .unwrap();
        assert_eq!(economy.next_reservation(), ReservationId(1));
        assert_eq!(
            economy
                .reserve(
                    account,
                    ResourceId(1),
                    Quantity::from_scaled(2).unwrap(),
                    "held",
                    Tick::ZERO
                )
                .unwrap(),
            ReservationId(1)
        );
        assert_eq!(economy.next_reservation(), ReservationId(2));
        // Release does not rewind: the accessor is the live counter, not a bound
        // derived from surviving holds.
        economy.release(ReservationId(1), Tick::ZERO).unwrap();
        assert!(economy.reservations.is_empty());
        assert_eq!(economy.next_reservation(), ReservationId(2));
    }

    #[test]
    fn next_offer_reports_the_id_the_allocator_will_hand_out() {
        let mut catalogue = Catalogue::new(Catalogue::SCHEMA_VERSION);
        let mut resource =
            crate::resources::ResourceDefinition::stock(ResourceId(1), "goods", "goods", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
        let mut economy = Economy::new(catalogue);
        let seller = economy
            .create_account(AccountOwner::Person(PersonId(1)), None)
            .unwrap();
        let buyer = economy
            .create_account(AccountOwner::Person(PersonId(2)), None)
            .unwrap();
        economy
            .initialize(
                seller,
                ResourceId(1),
                Quantity::from_scaled(10).unwrap(),
                "stock",
            )
            .unwrap();
        assert_eq!(economy.next_offer(), OfferId(1));
        let offer = economy
            .make_offer(
                seller,
                buyer,
                ResourceId(1),
                Quantity::from_scaled(2).unwrap(),
                ResourceId(1),
                Quantity::from_scaled(1).unwrap(),
                Tick::new(10),
                Tick::ZERO,
            )
            .unwrap();
        assert_eq!(offer, OfferId(1));
        assert_eq!(economy.next_offer(), OfferId(2));
        // Cancelling does not rewind the allocator either.
        economy.cancel_offer(offer, Tick::ZERO).unwrap();
        assert!(economy.reservations.is_empty());
        assert_eq!(economy.next_offer(), OfferId(2));
    }
}
id!(AccountId);
id!(ContractId);
id!(ReservationId);
id!(ShipmentId);
id!(OfferId);
id!(LedgerId);
id!(RecipeId);
id!(ShipmentEventId);
id!(CapacityPoolId);

// Test-only work counter: how many keys of `account_totals` the
// reconciliation pass visits on this thread. Compiled out of non-test
// builds, and thread-local so parallel tests cannot perturb one another.
#[cfg(test)]
thread_local! {
    static ACCOUNT_TOTAL_KEYS_VISITED: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn note_account_total_key_visited() {
    ACCOUNT_TOTAL_KEYS_VISITED.with(|visited| visited.set(visited.get() + 1));
}

#[cfg(not(test))]
#[inline]
fn note_account_total_key_visited() {}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum AccountOwner {
    Person(PersonId),
    Organization(OrganizationId),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StockLocation(pub u64);
impl From<LocationId> for StockLocation {
    fn from(v: LocationId) -> Self {
        Self(v.0)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BalanceBucket {
    Available,
    Reserved,
    InTransit,
    Inaccessible,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    pub available: Quantity,
    pub reserved: Quantity,
    pub in_transit: Quantity,
    pub inaccessible: Quantity,
}
impl Default for Balance {
    fn default() -> Self {
        Self {
            available: Quantity::ZERO,
            reserved: Quantity::ZERO,
            in_transit: Quantity::ZERO,
            inaccessible: Quantity::ZERO,
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: AccountId,
    pub owner: AccountOwner,
    pub location: Option<StockLocation>,
    pub balances: BTreeMap<ResourceId, Balance>,
}

/// Unpublished bootstrap data; each stock still emits its real source row.
#[derive(Clone, Debug)]
pub struct OpeningAccount {
    pub owner: AccountOwner,
    pub location: Option<StockLocation>,
    pub stock: Vec<OpeningStock>,
}

#[derive(Clone, Debug)]
pub struct OpeningStock {
    pub resource: ResourceId,
    pub quantity: Quantity,
    pub cause: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub id: LedgerId,
    pub tick: Tick,
    pub resource: ResourceId,
    pub quantity: Quantity,
    pub from: Option<AccountId>,
    pub to: Option<AccountId>,
    pub cause: String,
    pub operation: String,
    pub movement: LedgerMovement,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct OwnershipEvent {
    pub sequence: u64,
    pub tick: Tick,
    pub ledger_boundary: LedgerId,
    pub previous_owner: Option<AccountOwner>,
    pub new_owner: AccountOwner,
    pub cause: String,
}
/// What one account held of one resource when the ledger was folded.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningBalance {
    /// Everything held, in any bucket.
    pub total: Quantity,
    /// The spendable part, as the folded rows moved it.
    pub available: Quantity,
}

/// ADR-0007: the checked summary that stands for the ledger rows folded out
/// of the Economy. Later validation starts from it instead of from row one.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LedgerOpening {
    /// Id of the last folded row.
    pub through: LedgerId,
    /// The tick the fold reached; no kept row is earlier.
    pub tick: Tick,
    /// Rows folded so far.
    pub rows: u64,
    /// Positions at the boundary; a holder of nothing has no entry.
    pub balances: BTreeMap<AccountId, BTreeMap<ResourceId, OpeningBalance>>,
}

/// Whether a ledger operation debits its `from` and credits its `to` in the
/// available bucket; `None` for an operation the ledger does not know.
pub(crate) fn available_effect(operation: &str) -> Option<(bool, bool)> {
    Some(match operation {
        "initialization" | "production" | "import" | "reserved_transfer" | "arrival" => {
            (false, true)
        }
        "consume" | "reserve" | "dispatch" | "access_block" | "cargo_depart" => (true, false),
        "release" | "shipment_cancel" | "access_restore" => (false, true),
        // A departed purse leaves `in_transit`; only the receiving
        // account's `available` changes.
        "cargo_arrival" | "cargo_recovery" | "cargo_reclaim" | "cargo_reclaim_local" => {
            (false, true)
        }
        "transfer" => (true, true),
        "settlement" | "loss" | "cargo_retain" => (false, false),
        _ => return None,
    })
}

/// One row's effect on `(total, available)` per holder and resource.
fn apply_position(
    positions: &mut BTreeMap<(AccountId, ResourceId), (i128, i128)>,
    entry: &LedgerEntry,
) -> Result<(), EconomyError> {
    let amount = i128::from(entry.quantity.scaled());
    let (leaves, arrives) = match entry.movement {
        LedgerMovement::Source => (false, true),
        LedgerMovement::Sink => (true, false),
        LedgerMovement::Transfer => (true, true),
        LedgerMovement::BucketMovement => (false, false),
    };
    let (debit, credit) = available_effect(&entry.operation).ok_or(EconomyError::InvalidLedger)?;
    for (holder, total, available) in [
        (entry.from, -i128::from(leaves), -i128::from(debit)),
        (entry.to, i128::from(arrives), i128::from(credit)),
    ] {
        let Some(holder) = holder else { continue };
        if total == 0 && available == 0 {
            continue;
        }
        let position = positions.entry((holder, entry.resource)).or_default();
        position.0 = position
            .0
            .checked_add(total * amount)
            .ok_or(EconomyError::Overflow)?;
        position.1 = position
            .1
            .checked_add(available * amount)
            .ok_or(EconomyError::Overflow)?;
    }
    Ok(())
}

/// The opening summary as `(total, available)` per holder and resource.
fn opening_positions(opening: &LedgerOpening) -> BTreeMap<(AccountId, ResourceId), (i128, i128)> {
    opening
        .balances
        .iter()
        .flat_map(|(account, held)| {
            held.iter().map(|(resource, balance)| {
                (
                    (*account, *resource),
                    (
                        i128::from(balance.total.scaled()),
                        i128::from(balance.available.scaled()),
                    ),
                )
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OwnershipRemap {
    pub account: AccountId,
    pub expected_owner: AccountOwner,
    pub new_owner: AccountOwner,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerMovement {
    Source,
    Sink,
    Transfer,
    BucketMovement,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Reservation {
    pub id: ReservationId,
    pub account: AccountId,
    pub resource: ResourceId,
    pub quantity: Quantity,
    pub purpose: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Shipment {
    pub id: ShipmentId,
    pub from: AccountId,
    pub to: AccountId,
    pub resource: ResourceId,
    pub quantity: Quantity,
    pub tariffs: Vec<TariffSettlement>,
    pub dispatched_at: Tick,
    pub arrival_at: Tick,
    pub route: Vec<StockLocation>,
    pub route_risk: u16,
    pub maximum_accepted_risk: u16,
    pub route_capacity: Quantity,
    #[serde(default)]
    pub capacity_claims: Vec<CapacityClaim>,
    #[serde(default)]
    pub contract: Option<ContractId>,
    #[serde(default)]
    pub contract_period: Option<u64>,
    #[serde(default)]
    pub contract_period_count: Option<u64>,
    #[serde(default)]
    pub escrow_reservation: Option<ReservationId>,
    pub status: ShipmentStatus,
}
/// A named bottleneck. `unit_profile` is a host-declared normalized measure
/// (for example "standard_truck_load"); economy core never converts units.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CapacityPool {
    pub id: CapacityPoolId,
    pub capacity: Quantity,
    pub unit_profile: String,
}
/// Claim already normalized into the referenced pool's declared profile.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CapacityClaim {
    pub pool: CapacityPoolId,
    pub normalized_quantity: Quantity,
    pub unit_profile: String,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShipmentEventKind {
    Dispatched,
    Blocked,
    Delayed,
    Diverted,
    Resumed,
    Arrived,
    Lost,
    Cancelled,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ShipmentEvent {
    pub id: ShipmentEventId,
    pub shipment: ShipmentId,
    pub tick: Tick,
    pub kind: ShipmentEventKind,
    pub cause: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
/// Capacity is scoped to this exact ordered route vector. Overlapping routes
/// share a bottleneck only when callers additionally attach a CapacityClaim.
pub struct RouteSummary {
    pub locations: Vec<StockLocation>,
    pub duration: u64,
    pub capacity: Quantity,
    pub risk: u16,
    pub maximum_accepted_risk: u16,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TariffSettlement {
    pub payer: AccountId,
    pub recipient: AccountId,
    pub resource: ResourceId,
    pub amount: Quantity,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProductionRecipe {
    pub id: RecipeId,
    pub source: String,
    pub output: ResourceId,
    pub output_capacity: Quantity,
    pub labor_capacity: Quantity,
    pub access_required: bool,
    pub maintained: bool,
    pub inputs: Vec<(ResourceId, Quantity)>,
    pub authority: ProductionAuthority,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShipmentStatus {
    InTransit,
    Blocked,
    Delivered,
    Lost,
    Diverted,
    Cancelled,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProductionPlan {
    pub account: AccountId,
    pub recipe: RecipeId,
    pub quantity: Quantity,
    pub labor: Quantity,
    pub access_granted: bool,
    pub maintenance_current: bool,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TradeOffer {
    pub id: OfferId,
    pub seller: AccountId,
    pub buyer: AccountId,
    pub good: ResourceId,
    pub amount: Quantity,
    pub payment: ResourceId,
    pub price: Quantity,
    pub expires: Tick,
    pub reservation: Option<ReservationId>,
    pub completed: bool,
    pub cancelled: bool,
    pub failed: bool,
    pub failure_cause: Option<String>,
    pub shipment: Option<ShipmentId>,
}
/// Which side of a supply contract fell short of a period.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortSide {
    Provider,
    Customer,
    Both,
}
/// Why periods of a supply contract went into arrears.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortCause {
    /// A side lacked the goods or the pay at settlement.
    Shortage,
    /// A side put the periods off.
    Deferral,
    /// The shipment carrying them was lost on the way.
    LostShipment,
}
/// Periods in arrears with the side that fell short of them on record.
/// Periods in the count with no such record have no known side.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shortfall {
    pub periods: u64,
    pub side: ShortSide,
    pub cause: ShortCause,
}
/// The terms the debts of a supply contract are born with when it ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LateTerms {
    /// Ticks after the contract ends before its debts fall due.
    pub due_after_ticks: u64,
    /// Interest per `interest_period_ticks` late, in parts per million of
    /// what is owed. Zero, with a zero period, for none.
    pub rate_ppm: u32,
    pub interest_period_ticks: u64,
    /// Ticks after the due tick before the fee is charged.
    pub grace_ticks: u64,
    /// Added once when the grace ends, in the resource the debt is owed in.
    pub late_fee: Quantity,
    /// Interest on the interest and fee already owed, not the principal alone.
    pub compound: bool,
    /// Local contracts: how many periods in a row may be missed for want of
    /// goods or pay before the contract fails. Until then a shortage puts
    /// the contract in arrears. Zero: a shortage fails it at once.
    #[serde(default, skip_serializing_if = "no_missed_limit")]
    pub missed_limit: u64,
    /// What the side at fault owes beside the goods or pay themselves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub penalties: Option<Penalties>,
}
/// A contract's declared penalties, in its pay. At the end of the contract
/// the side on record as short of a period owes the other side the sum for
/// the reason it was missed, for each such period; the side whose shortage
/// failed the contract owes `failure` once. Zero for none.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Penalties {
    /// Per period missed for want of goods or pay.
    pub shortage: Quantity,
    /// Per period a side put off.
    pub deferral: Quantity,
    /// Per period whose shipment was lost on the way.
    pub lost_shipment: Quantity,
    /// Once, when a shortage fails the contract.
    pub failure: Quantity,
    /// When the penalty for a period is owed.
    #[serde(default, skip_serializing_if = "PenaltyDue::is_end")]
    pub due: PenaltyDue,
}
/// When a contract's penalty for a missed period is owed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PenaltyDue {
    /// When the contract ends, for the periods never made good.
    #[default]
    AtEnd,
    /// At once, when the period is missed; catching up does not undo it.
    AtFault,
}
impl PenaltyDue {
    fn is_end(&self) -> bool {
        *self == Self::AtEnd
    }
}
impl Penalties {
    /// The penalty for one period missed for `cause`.
    pub fn per_period(&self, cause: ShortCause) -> Quantity {
        match cause {
            ShortCause::Shortage => self.shortage,
            ShortCause::Deferral => self.deferral,
            ShortCause::LostShipment => self.lost_shipment,
        }
    }
}
fn no_missed_limit(limit: &u64) -> bool {
    *limit == 0
}
impl LateTerms {
    /// Terms a debt can be made with.
    pub fn is_sound(&self) -> bool {
        const MAX_TICKS: u64 = 1_000_000;
        self.due_after_ticks <= MAX_TICKS
            && self.grace_ticks <= MAX_TICKS
            && self.interest_period_ticks <= MAX_TICKS
            && self.rate_ppm <= 1_000_000
            && (self.rate_ppm == 0) == (self.interest_period_ticks == 0)
            && (!self.compound || self.rate_ppm > 0)
            && self.late_fee >= Quantity::ZERO
            && self.missed_limit <= 1_000
            && self.penalties.is_none_or(|penalties| {
                [
                    penalties.shortage,
                    penalties.deferral,
                    penalties.lost_shipment,
                    penalties.failure,
                ]
                .iter()
                .all(|sum| *sum >= Quantity::ZERO)
            })
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SupplyContract {
    pub id: ContractId,
    pub customer: AccountId,
    pub provider: AccountId,
    pub resource: ResourceId,
    pub payment_resource: ResourceId,
    pub quantity_per_period: Quantity,
    pub wage_per_period: Quantity,
    pub period_ticks: u64,
    pub last_paid_period: Option<u64>,
    pub arrears: u64,
    pub goods_reservation: Option<ReservationId>,
    pub payment_reservation: Option<ReservationId>,
    pub next_period: u64,
    pub active: bool,
    pub suspended: bool,
    pub failed: bool,
    pub failure_cause: Option<String>,
    #[serde(default)]
    pub route: Option<RouteSummary>,
    #[serde(default)]
    pub payment_account: Option<AccountId>,
    #[serde(default)]
    pub pending_shipment: Option<ShipmentId>,
    #[serde(default)]
    pub capacity_claims: Vec<CapacityClaim>,
    /// Who fell short of the periods in `arrears`, as far as it is known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shortfalls: Vec<Shortfall>,
    /// The terms its debts are born with; plain debts due at once without.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub late: Option<LateTerms>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractEventKind {
    Created,
    Settled,
    Arrears,
    Cancelled,
    Failed,
    Suspended,
    Resumed,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ContractEvent {
    pub contract: ContractId,
    pub tick: Tick,
    pub period: u64,
    pub kind: ContractEventKind,
    pub cause: String,
}
/// One line of a personal travel purse.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CargoLine {
    pub resource: ResourceId,
    pub quantity: Quantity,
}

/// Where a departed travel purse physically is. Departed stock never returns
/// to the origin's `available` bucket.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CargoStatus {
    /// Carried on an active or paused journey: `in_transit` on the origin.
    InTransit,
    /// The journey was interrupted by a relocation: still `in_transit`.
    Stranded,
    /// The carrier was detained or died: `inaccessible` on the origin.
    Inaccessible,
    /// Confirmed arrival: `available` on the destination account.
    Credited,
    /// Recorded relocation evidence placed it at another actor-owned account.
    Recovered {
        account: AccountId,
        evidence: String,
    },
    /// Retained by custody, then reclaimed after a recorded release and a
    /// recorded relocation confirming the released carrier's site.
    Reclaimed {
        account: AccountId,
        release: String,
        relocation: String,
    },
}

/// A travel purse carried by one person on one journey. The World validates
/// every link to the journey; the Economy accounts for its buckets.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CarriedCargo {
    pub id: u64,
    pub actor: PersonId,
    pub journey: u64,
    pub origin: AccountId,
    pub destination: AccountId,
    pub lines: Vec<CargoLine>,
    pub departed_at: Tick,
    pub status: CargoStatus,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Economy {
    pub schema_version: u32,
    pub catalogue: Catalogue,
    pub accounts: BTreeMap<AccountId, Account>,
    pub reservations: BTreeMap<ReservationId, Reservation>,
    pub shipments: BTreeMap<ShipmentId, Shipment>,
    pub offers: BTreeMap<OfferId, TradeOffer>,
    pub contracts: BTreeMap<ContractId, SupplyContract>,
    pub recipes: BTreeMap<RecipeId, ProductionRecipe>,
    pub delivery_trust: Vec<DeliveryTrust>,
    pub risk_exposures: Vec<RiskExposure>,
    pub contract_events: Vec<ContractEvent>,
    pub shipment_events: Vec<ShipmentEvent>,
    pub capacity_pools: BTreeMap<CapacityPoolId, CapacityPool>,
    pub ledger: Vec<LedgerEntry>,
    pub ownership_history: BTreeMap<AccountId, Vec<OwnershipEvent>>,
    /// Personal travel purses. Omitted when empty so earlier saves keep their
    /// exact bytes; mutated only through `world::travel_cargo`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub travel_cargo: BTreeMap<u64, CarriedCargo>,
    /// Present once the ledger has been folded; omitted before, so an
    /// economy that never folded keeps its exact bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    opening: Option<LedgerOpening>,
    /// Not state: see [`AccountJournal`].
    #[serde(skip)]
    account_journal: AccountJournal,
    next_account: u64,
    next_reservation: u64,
    next_shipment: u64,
    next_ledger: u64,
    next_offer: u64,
    next_contract: u64,
    next_recipe: u64,
    next_shipment_event: u64,
    next_ownership_event: u64,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DeliveryTrust {
    pub provider: AccountId,
    pub customer: AccountId,
    pub successful: u64,
    pub failed: u64,
    pub score: u16,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RiskExposure {
    pub shipment: ShipmentId,
    pub affected_accounts: Vec<AccountId>,
    pub risk: u16,
    pub realized_loss: bool,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DependenceAssessment {
    pub dependent: AccountId,
    pub supplier: AccountId,
    pub resource: ResourceId,
    pub alternatives: u32,
    pub base_strength: u16,
    pub delivery_trust: Option<u16>,
    pub influence: u16,
    pub shared_risk_load: u64,
}
#[derive(Deserialize)]
struct EconomyWire {
    schema_version: u32,
    catalogue: Catalogue,
    accounts: BTreeMap<AccountId, Account>,
    reservations: BTreeMap<ReservationId, Reservation>,
    shipments: BTreeMap<ShipmentId, Shipment>,
    #[serde(default)]
    offers: BTreeMap<OfferId, TradeOffer>,
    #[serde(default)]
    contracts: BTreeMap<ContractId, SupplyContract>,
    recipes: BTreeMap<RecipeId, ProductionRecipe>,
    delivery_trust: Vec<DeliveryTrust>,
    risk_exposures: Vec<RiskExposure>,
    contract_events: Vec<ContractEvent>,
    shipment_events: Vec<ShipmentEvent>,
    #[serde(default)]
    capacity_pools: BTreeMap<CapacityPoolId, CapacityPool>,
    ledger: Vec<LedgerEntry>,
    ownership_history: BTreeMap<AccountId, Vec<OwnershipEvent>>,
    #[serde(default)]
    travel_cargo: BTreeMap<u64, CarriedCargo>,
    #[serde(default)]
    opening: Option<LedgerOpening>,
    next_account: u64,
    next_reservation: u64,
    next_shipment: u64,
    next_ledger: u64,
    #[serde(default = "one")]
    next_offer: u64,
    #[serde(default = "one")]
    next_contract: u64,
    #[serde(default = "one")]
    next_recipe: u64,
    #[serde(default = "one")]
    next_shipment_event: u64,
    next_ownership_event: u64,
}
fn one() -> u64 {
    1
}

/// Each account's value just before its first write since the journal began,
/// or `None` for an account created since. Active only while
/// `World::progress_actions` gathers one actor's before evidence, so that only
/// the accounts actually written are copied. It is not state: it is never
/// serialized, saved or hashed, it is excluded from equality, and it is empty
/// and inactive outside that gathering. Every write to an account goes through
/// `Economy::note_account_write`, and an attempt cloned from the economy
/// carries the journal with it, so a committed attempt keeps its notes and a
/// discarded one drops them with its writes.
#[derive(Clone, Debug, Default)]
struct AccountJournal(Option<BTreeMap<AccountId, Option<Account>>>);
impl PartialEq for AccountJournal {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for AccountJournal {}
impl<'de> Deserialize<'de> for Economy {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let w = EconomyWire::deserialize(d)?;
        let s = Self {
            schema_version: w.schema_version,
            catalogue: w.catalogue,
            accounts: w.accounts,
            reservations: w.reservations,
            shipments: w.shipments,
            offers: w.offers,
            contracts: w.contracts,
            recipes: w.recipes,
            delivery_trust: w.delivery_trust,
            risk_exposures: w.risk_exposures,
            contract_events: w.contract_events,
            shipment_events: w.shipment_events,
            capacity_pools: w.capacity_pools,
            ledger: w.ledger,
            ownership_history: w.ownership_history,
            travel_cargo: w.travel_cargo,
            opening: w.opening,
            account_journal: AccountJournal::default(),
            next_account: w.next_account,
            next_reservation: w.next_reservation,
            next_shipment: w.next_shipment,
            next_ledger: w.next_ledger,
            next_offer: w.next_offer,
            next_contract: w.next_contract,
            next_recipe: w.next_recipe,
            next_shipment_event: w.next_shipment_event,
            next_ownership_event: w.next_ownership_event,
        };
        s.validate().map_err(serde::de::Error::custom)?;
        Ok(s)
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EconomyError {
    SchemaVersion,
    InvalidCatalogue,
    UnknownAccount,
    UnknownResource,
    DuplicateId,
    SameAccount,
    InsufficientAvailable,
    Overflow,
    InvalidQuantity,
    InvalidReason,
    InvalidLocation,
    InvalidPlan,
    NativeAuthority,
    UnknownReservation,
    UnknownShipment,
    InvalidRoute,
    InvalidState,
    NotTransferable,
    InvalidRouteCapacity,
    ExcessiveRouteRisk,
    InvalidLedger,
    UnknownRecipe,
    ContractFailed,
    NoSupply,
    UnknownLedger,
    AccountNotYetCreated,
}
impl std::fmt::Display for EconomyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for EconomyError {}
fn validate_precision(q: Quantity, p: u8) -> Result<(), EconomyError> {
    if p > 3 || (p < 3 && q.scaled() % 10_i64.pow(u32::from(3 - p)) != 0) {
        Err(EconomyError::InvalidQuantity)
    } else {
        Ok(())
    }
}
fn multiply_quantity(q: Quantity, n: u64) -> Result<Quantity, EconomyError> {
    let v = (q.scaled() as i128)
        .checked_mul(n as i128)
        .ok_or(EconomyError::Overflow)?;
    Quantity::from_scaled(i64::try_from(v).map_err(|_| EconomyError::Overflow)?)
        .ok_or(EconomyError::Overflow)
}
impl Economy {
    pub const SCHEMA_VERSION: u32 = 1;
    pub fn new(catalogue: Catalogue) -> Self {
        Self {
            schema_version: 1,
            catalogue,
            accounts: BTreeMap::new(),
            reservations: BTreeMap::new(),
            shipments: BTreeMap::new(),
            offers: BTreeMap::new(),
            contracts: BTreeMap::new(),
            recipes: BTreeMap::new(),
            delivery_trust: vec![],
            risk_exposures: vec![],
            contract_events: vec![],
            shipment_events: vec![],
            capacity_pools: BTreeMap::new(),
            ledger: vec![],
            ownership_history: BTreeMap::new(),
            travel_cargo: BTreeMap::new(),
            opening: None,
            account_journal: AccountJournal::default(),
            next_account: 1,
            next_reservation: 1,
            next_shipment: 1,
            next_ledger: 1,
            next_offer: 1,
            next_contract: 1,
            next_recipe: 1,
            next_shipment_event: 1,
            next_ownership_event: 1,
        }
    }
    fn last_ownership_tick(&self) -> Tick {
        self.ownership_history
            .values()
            .filter_map(|history| history.last().map(|event| event.tick))
            .max()
            .unwrap_or(Tick::ZERO)
    }
    fn last_economy_tick(&self) -> Tick {
        self.last_ledger_tick().max(self.last_ownership_tick())
    }
    /// The folded ledger's opening summary, once a fold has happened.
    pub fn opening(&self) -> Option<&LedgerOpening> {
        self.opening.as_ref()
    }
    /// Id of the newest row written, kept or folded; zero before the first.
    pub fn last_ledger_id(&self) -> LedgerId {
        self.ledger.last().map_or_else(
            || self.opening.as_ref().map_or(LedgerId(0), |o| o.through),
            |entry| entry.id,
        )
    }
    /// The largest row id written, kept or folded; zero before the first.
    pub fn max_ledger_id(&self) -> LedgerId {
        let folded = self.opening.as_ref().map_or(0, |o| o.through.0);
        LedgerId(
            self.ledger
                .iter()
                .map(|e| e.id.0)
                .max()
                .unwrap_or(0)
                .max(folded),
        )
    }
    /// Tick of the newest row written, kept or folded.
    fn last_ledger_tick(&self) -> Tick {
        self.ledger.last().map_or_else(
            || self.opening.as_ref().map_or(Tick::ZERO, |o| o.tick),
            |entry| entry.tick,
        )
    }
    /// ADR-0007: fold every row at or before `through` into the opening
    /// summary and hand the rows back for the archive. Balances, reservations
    /// and allocators are untouched. A fold that reaches no row changes
    /// nothing; the boundary never moves back.
    pub fn fold_ledger(&mut self, through: Tick) -> Result<Vec<LedgerEntry>, EconomyError> {
        if self.opening.as_ref().is_some_and(|o| through < o.tick) {
            return Err(EconomyError::InvalidState);
        }
        let count = self.ledger.partition_point(|entry| entry.tick <= through);
        if count == 0 {
            return Ok(Vec::new());
        }
        // A shipment proves each tariff by its ledger row for as long as the
        // shipment is recorded, and a fold by tick must also be a fold by id.
        if self
            .shipments
            .values()
            .any(|s| s.tariffs.iter().any(|t| t.amount != Quantity::ZERO))
            || self.ledger.windows(2).any(|pair| pair[0].id >= pair[1].id)
        {
            return Err(EconomyError::InvalidState);
        }
        let mut candidate = self.clone();
        let rows: Vec<LedgerEntry> = candidate.ledger.drain(..count).collect();
        let mut opening = candidate.opening.take().unwrap_or(LedgerOpening {
            through: LedgerId(0),
            tick: Tick::ZERO,
            rows: 0,
            balances: BTreeMap::new(),
        });
        let mut positions = opening_positions(&opening);
        for entry in &rows {
            apply_position(&mut positions, entry)?;
        }
        opening.balances.clear();
        for ((account, resource), (total, available)) in positions {
            if total == 0 && available == 0 {
                continue;
            }
            let quantity = |value: i128| {
                i64::try_from(value)
                    .ok()
                    .and_then(Quantity::from_scaled)
                    .ok_or(EconomyError::InvalidLedger)
            };
            opening.balances.entry(account).or_default().insert(
                resource,
                OpeningBalance {
                    total: quantity(total)?,
                    available: quantity(available)?,
                },
            );
        }
        opening.through = rows.last().map_or(opening.through, |entry| entry.id);
        opening.tick = through;
        opening.rows = opening
            .rows
            .checked_add(count as u64)
            .ok_or(EconomyError::Overflow)?;
        candidate.opening = Some(opening);
        candidate.validate()?;
        *self = candidate;
        Ok(rows)
    }
    pub fn ownership_history(&self, account: AccountId) -> Result<&[OwnershipEvent], EconomyError> {
        self.ownership_history
            .get(&account)
            .map(Vec::as_slice)
            .ok_or(EconomyError::UnknownAccount)
    }
    pub fn owner_at_ledger(
        &self,
        account: AccountId,
        ledger: LedgerId,
    ) -> Result<AccountOwner, EconomyError> {
        let history = self
            .ownership_history
            .get(&account)
            .ok_or(EconomyError::UnknownAccount)?;
        // The ledger is appended in id order, so the row is found by search.
        // A hit is a real row whatever the order; only a miss falls back to
        // the scan, so an out-of-order ledger still answers as before.
        if self
            .ledger
            .binary_search_by_key(&ledger, |entry| entry.id)
            .is_err()
        {
            let in_order = self.ledger.windows(2).all(|pair| pair[0].id < pair[1].id);
            if in_order {
                return Err(EconomyError::UnknownLedger);
            }
            crate::cost::record_ledger_rows(self.ledger.len() as u64);
            if !self.ledger.iter().any(|entry| entry.id == ledger) {
                return Err(EconomyError::UnknownLedger);
            }
        }
        let initial = history.first().ok_or(EconomyError::InvalidState)?;
        if ledger.0 <= initial.ledger_boundary.0 {
            return Err(EconomyError::AccountNotYetCreated);
        }
        let mut owner = initial.new_owner;
        for event in history.iter().skip(1) {
            if ledger.0 > event.ledger_boundary.0 {
                owner = event.new_owner;
            } else {
                break;
            }
        }
        Ok(owner)
    }
    pub fn remap_ownership_batch(
        &mut self,
        remaps: &[OwnershipRemap],
        tick: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        if remaps.is_empty() || cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        if tick < self.last_economy_tick() {
            return Err(EconomyError::InvalidState);
        }
        let mut candidate = self.clone();
        let boundary = candidate.last_ledger_id();
        let mut seen = std::collections::BTreeSet::new();
        for remap in remaps {
            if !seen.insert(remap.account) {
                return Err(EconomyError::DuplicateId);
            }
            let account = candidate
                .accounts
                .get(&remap.account)
                .ok_or(EconomyError::UnknownAccount)?;
            if account.owner != remap.expected_owner || remap.expected_owner == remap.new_owner {
                return Err(EconomyError::InvalidState);
            }
        }
        for remap in remaps {
            candidate.note_account_write(remap.account);
            let account = candidate
                .accounts
                .get_mut(&remap.account)
                .ok_or(EconomyError::UnknownAccount)?;
            let sequence = candidate.next_ownership_event;
            candidate.next_ownership_event =
                sequence.checked_add(1).ok_or(EconomyError::Overflow)?;
            candidate
                .ownership_history
                .get_mut(&remap.account)
                .ok_or(EconomyError::InvalidState)?
                .push(OwnershipEvent {
                    sequence,
                    tick,
                    ledger_boundary: boundary,
                    previous_owner: Some(remap.expected_owner),
                    new_owner: remap.new_owner,
                    cause: cause.into(),
                });
            account.owner = remap.new_owner;
        }
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }
    /// Register a shared bottleneck pool. Claims use its declared unit profile;
    /// callers normalize heterogeneous segment units before claiming capacity.
    pub fn register_capacity_pool(
        &mut self,
        id: CapacityPoolId,
        capacity: Quantity,
        unit_profile: &str,
    ) -> Result<(), EconomyError> {
        if id.0 == 0
            || unit_profile.trim().is_empty()
            || capacity <= Quantity::ZERO
            || self.capacity_pools.contains_key(&id)
        {
            return Err(EconomyError::InvalidState);
        }
        let mut c = self.clone();
        c.capacity_pools.insert(
            id,
            CapacityPool {
                id,
                capacity,
                unit_profile: unit_profile.into(),
            },
        );
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn validate(&self) -> Result<(), EconomyError> {
        if self.schema_version != 1 {
            return Err(EconomyError::SchemaVersion);
        }
        self.catalogue
            .validate()
            .map_err(|_| EconomyError::InvalidCatalogue)?;
        let mut held = BTreeMap::<(AccountId, ResourceId), i64>::new();
        let mut cargo = BTreeMap::<(AccountId, ResourceId), i64>::new();
        let mut route_loads = BTreeMap::<(Vec<StockLocation>, ResourceId), (i64, Quantity)>::new();
        let mut pool_loads = BTreeMap::<CapacityPoolId, i64>::new();
        for (id, pool) in &self.capacity_pools {
            if *id != pool.id
                || pool.capacity <= Quantity::ZERO
                || pool.unit_profile.trim().is_empty()
            {
                return Err(EconomyError::InvalidState);
            }
        }
        let mut max_account = 0;
        let mut max_reservation = 0;
        let mut max_shipment = 0;
        let mut max_offer = 0;
        let mut max_contract = 0;
        let mut max_recipe = 0;
        let mut max_ledger = 0;
        let mut max_shipment_event = 0;
        let mut ownership_sequences = std::collections::BTreeSet::new();
        let mut ownership_order = BTreeMap::new();
        let folded_through = self.opening.as_ref().map_or(LedgerId(0), |o| o.through);
        if self
            .ledger
            .windows(2)
            .any(|pair| pair[0].tick > pair[1].tick)
        {
            return Err(EconomyError::InvalidLedger);
        }
        for (account_id, history) in &self.ownership_history {
            let account = self
                .accounts
                .get(account_id)
                .ok_or(EconomyError::InvalidState)?;
            if history.is_empty() {
                return Err(EconomyError::InvalidState);
            }
            let mut owner = None;
            let mut prior_tick = Tick::ZERO;
            let mut prior_boundary = LedgerId(0);
            let mut prior_sequence = 0;
            for (index, event) in history.iter().enumerate() {
                let boundary_tick = self
                    .ledger
                    .iter()
                    .find(|entry| entry.id == event.ledger_boundary)
                    .map(|entry| entry.tick);
                let next_tick = self
                    .ledger
                    .iter()
                    .filter(|entry| entry.id > event.ledger_boundary)
                    .min_by_key(|entry| entry.id)
                    .map(|entry| entry.tick);
                if event.sequence == 0
                    || !ownership_sequences.insert(event.sequence)
                    || event.sequence <= prior_sequence
                    || event.cause.trim().is_empty()
                    || (index > 0 && event.previous_owner == Some(event.new_owner))
                    || (index == 0) != event.previous_owner.is_none()
                    || event.previous_owner != owner
                    || (index > 0
                        && (event.tick < prior_tick || event.ledger_boundary < prior_boundary))
                    // A boundary row that was folded was proven when it left.
                    || (event.ledger_boundary > folded_through && boundary_tick.is_none())
                    || event.ledger_boundary.0 >= self.next_ledger
                    || boundary_tick.is_some_and(|ledger_tick| event.tick < ledger_tick)
                    || next_tick.is_some_and(|ledger_tick| event.tick > ledger_tick)
                {
                    return Err(EconomyError::InvalidState);
                }
                owner = Some(event.new_owner);
                prior_tick = event.tick;
                prior_boundary = event.ledger_boundary;
                prior_sequence = event.sequence;
                ownership_order.insert(event.sequence, (event.tick, event.ledger_boundary));
            }
            if self.ledger.iter().any(|entry| {
                entry.id <= history[0].ledger_boundary
                    && (entry.from == Some(*account_id) || entry.to == Some(*account_id))
            }) {
                return Err(EconomyError::InvalidState);
            }
            if owner != Some(account.owner) {
                return Err(EconomyError::InvalidState);
            }
        }
        let max_ownership_event = ownership_sequences.last().copied().unwrap_or(0);
        let ordered: Vec<_> = ownership_order.values().copied().collect();
        if ordered
            .windows(2)
            .any(|pair| pair[0].0 > pair[1].0 || pair[0].1 > pair[1].1)
        {
            return Err(EconomyError::InvalidState);
        }
        if self.ownership_history.len() != self.accounts.len()
            || ownership_sequences
                .iter()
                .any(|sequence| *sequence >= self.next_ownership_event)
            || ownership_sequences.len() as u64 != max_ownership_event
            || max_ownership_event.checked_add(1) != Some(self.next_ownership_event)
        {
            return Err(EconomyError::InvalidState);
        }
        for (id, a) in &self.accounts {
            max_account = max_account.max(id.0);
            if *id != a.id {
                return Err(EconomyError::InvalidState);
            }
            for (r, b) in &a.balances {
                let def = self
                    .catalogue
                    .get(*r)
                    .ok_or(EconomyError::UnknownResource)?;
                for q in [b.available, b.reserved, b.in_transit, b.inaccessible] {
                    validate_precision(q, def.precision)?;
                }
            }
        }
        for (id, r) in &self.reservations {
            max_reservation = max_reservation.max(id.0);
            if *id != r.id || !self.accounts.contains_key(&r.account) {
                return Err(EconomyError::InvalidState);
            }
            let def = self
                .catalogue
                .get(r.resource)
                .ok_or(EconomyError::UnknownResource)?;
            validate_precision(r.quantity, def.precision)?;
            let x = held.entry((r.account, r.resource)).or_default();
            *x = x
                .checked_add(r.quantity.scaled())
                .ok_or(EconomyError::Overflow)?;
        }
        for (id, s) in &self.shipments {
            max_shipment = max_shipment.max(id.0);
            if *id != s.id
                || !self.accounts.contains_key(&s.from)
                || !self.accounts.contains_key(&s.to)
            {
                return Err(EconomyError::InvalidState);
            }
            let def = self
                .catalogue
                .get(s.resource)
                .ok_or(EconomyError::UnknownResource)?;
            validate_precision(s.quantity, def.precision)?;
            self.catalogue
                .validate_transfer(s.resource, s.quantity)
                .map_err(|_| EconomyError::NotTransferable)?;
            if s.tariffs.is_empty() {
                return Err(EconomyError::InvalidState);
            }
            for (index, tariff) in s.tariffs.iter().enumerate() {
                self.check_transfer_resource(tariff.resource, tariff.amount)?;
                if !self.accounts.contains_key(&tariff.payer)
                    || !self.accounts.contains_key(&tariff.recipient)
                {
                    return Err(EconomyError::InvalidState);
                }
                if tariff.amount != Quantity::ZERO {
                    let cause = format!("shipment_tariff:{}:{index}", id.0);
                    let matches = self
                        .ledger
                        .iter()
                        .filter(|e| {
                            e.operation == "transfer"
                                && e.cause == cause
                                && e.resource == tariff.resource
                                && e.quantity == tariff.amount
                                && e.from == Some(tariff.payer)
                                && e.to == Some(tariff.recipient)
                        })
                        .count();
                    if matches != 1 {
                        return Err(EconomyError::InvalidLedger);
                    }
                }
            }
            match (
                s.contract,
                s.contract_period,
                s.contract_period_count,
                s.escrow_reservation,
            ) {
                (Some(contract), Some(start), Some(count), Some(reservation)) => {
                    let c = self
                        .contracts
                        .get(&contract)
                        .ok_or(EconomyError::InvalidState)?;
                    if count == 0 {
                        return Err(EconomyError::InvalidState);
                    }
                    if s.from != c.provider
                        || s.to != c.customer
                        || s.resource != c.resource
                        || s.quantity != multiply_quantity(c.quantity_per_period, count)?
                    {
                        return Err(EconomyError::InvalidState);
                    }
                    if matches!(
                        s.status,
                        ShipmentStatus::InTransit
                            | ShipmentStatus::Blocked
                            | ShipmentStatus::Diverted
                    ) {
                        let r = self
                            .reservations
                            .get(&reservation)
                            .ok_or(EconomyError::InvalidState)?;
                        let expected_claims = c
                            .capacity_claims
                            .iter()
                            .map(|claim| {
                                Ok(CapacityClaim {
                                    pool: claim.pool,
                                    normalized_quantity: multiply_quantity(
                                        claim.normalized_quantity,
                                        count,
                                    )?,
                                    unit_profile: claim.unit_profile.clone(),
                                })
                            })
                            .collect::<Result<Vec<_>, EconomyError>>()?;
                        if s.capacity_claims != expected_claims
                            || c.pending_shipment != Some(*id)
                            || c.payment_reservation != Some(reservation)
                            || r.account != c.payment_account.unwrap_or(c.customer)
                            || r.resource != c.payment_resource
                            || r.quantity != multiply_quantity(c.wage_per_period, count)?
                        {
                            return Err(EconomyError::InvalidState);
                        }
                    } else if s.status == ShipmentStatus::Delivered {
                        let delivered_next = s
                            .dispatched_at
                            .get()
                            .checked_div(c.period_ticks)
                            .and_then(|period| period.checked_add(1))
                            .ok_or(EconomyError::Overflow)?;
                        if c.pending_shipment == Some(*id)
                            || c.next_period < delivered_next
                            || self.reservations.contains_key(&reservation)
                        {
                            return Err(EconomyError::InvalidState);
                        }
                    } else if (s.status == ShipmentStatus::Lost
                        || s.status == ShipmentStatus::Cancelled)
                        && (c.pending_shipment == Some(*id)
                            || !self.contract_events.iter().any(|event| {
                                event.contract == contract
                                    && event.kind == ContractEventKind::Arrears
                                    && event.period == start
                                    && self
                                        .shipment_events
                                        .iter()
                                        .filter(|shipment_event| shipment_event.shipment == *id)
                                        .map(|shipment_event| shipment_event.tick)
                                        .max()
                                        .is_some_and(|failed_at| event.tick >= failed_at)
                            }))
                    {
                        return Err(EconomyError::InvalidState);
                    }
                }
                (None, None, None, None) => {}
                _ => return Err(EconomyError::InvalidState),
            }
            if s.route.len() < 2
                || s.arrival_at < s.dispatched_at
                || s.route_capacity < s.quantity
                || s.route_risk > s.maximum_accepted_risk
                || s.maximum_accepted_risk > 1000
            {
                return Err(EconomyError::InvalidState);
            }
            for claim in &s.capacity_claims {
                let pool = self
                    .capacity_pools
                    .get(&claim.pool)
                    .ok_or(EconomyError::InvalidState)?;
                if claim.unit_profile != pool.unit_profile
                    || claim.normalized_quantity <= Quantity::ZERO
                {
                    return Err(EconomyError::InvalidRouteCapacity);
                }
            }
            if matches!(
                s.status,
                ShipmentStatus::InTransit | ShipmentStatus::Blocked | ShipmentStatus::Diverted
            ) {
                let x = cargo.entry((s.from, s.resource)).or_default();
                *x = x
                    .checked_add(s.quantity.scaled())
                    .ok_or(EconomyError::Overflow)?;
                let route = route_loads
                    .entry((s.route.clone(), s.resource))
                    .or_insert((0, s.route_capacity));
                route.0 = route
                    .0
                    .checked_add(s.quantity.scaled())
                    .ok_or(EconomyError::Overflow)?;
                if route.1 != s.route_capacity || route.0 > route.1.scaled() {
                    return Err(EconomyError::InvalidRouteCapacity);
                }
                for claim in &s.capacity_claims {
                    let pool = self
                        .capacity_pools
                        .get(&claim.pool)
                        .ok_or(EconomyError::InvalidState)?;
                    if claim.unit_profile != pool.unit_profile
                        || claim.normalized_quantity <= Quantity::ZERO
                    {
                        return Err(EconomyError::InvalidRouteCapacity);
                    }
                    let load = pool_loads.entry(claim.pool).or_default();
                    *load = load
                        .checked_add(claim.normalized_quantity.scaled())
                        .ok_or(EconomyError::Overflow)?;
                    if *load > pool.capacity.scaled() {
                        return Err(EconomyError::InvalidRouteCapacity);
                    }
                }
            }
        }
        for (id, o) in &self.offers {
            max_offer = max_offer.max(id.0);
            if *id != o.id
                || o.seller == o.buyer
                || !self.accounts.contains_key(&o.seller)
                || !self.accounts.contains_key(&o.buyer)
            {
                return Err(EconomyError::InvalidState);
            }
            self.catalogue
                .validate_transfer(o.good, o.amount)
                .map_err(|_| EconomyError::NotTransferable)?;
            self.catalogue
                .validate_transfer(o.payment, o.price)
                .map_err(|_| EconomyError::NotTransferable)?;
            if !o.completed && !o.cancelled && !o.failed {
                if let Some(r) = o.reservation {
                    let v = self
                        .reservations
                        .get(&r)
                        .ok_or(EconomyError::InvalidState)?;
                    if v.account != o.seller || v.resource != o.good || v.quantity != o.amount {
                        return Err(EconomyError::InvalidState);
                    }
                } else {
                    return Err(EconomyError::InvalidState);
                }
            }
            if o.failed != o.failure_cause.is_some()
                || o.failure_cause
                    .as_ref()
                    .is_some_and(|x| x.trim().is_empty())
            {
                return Err(EconomyError::InvalidState);
            }
            if let Some(shipment) = o.shipment {
                let s = self
                    .shipments
                    .get(&shipment)
                    .ok_or(EconomyError::InvalidState)?;
                if !o.completed
                    || s.from != o.seller
                    || s.to != o.buyer
                    || s.resource != o.good
                    || s.quantity != o.amount
                {
                    return Err(EconomyError::InvalidState);
                }
            }
            let terminal = u8::from(o.completed) + u8::from(o.cancelled) + u8::from(o.failed);
            if terminal > 1 || (terminal == 1 && o.reservation.is_some()) {
                return Err(EconomyError::InvalidState);
            }
        }
        for (id, c) in &self.contracts {
            max_contract = max_contract.max(id.0);
            if *id != c.id
                || !self.accounts.contains_key(&c.customer)
                || !self.accounts.contains_key(&c.provider)
                || c.customer == c.provider
                || c.period_ticks == 0
                || c.late.is_some_and(|late| !late.is_sound())
                || c.shortfalls.iter().any(|row| row.periods == 0)
                || c.shortfalls
                    .iter()
                    .try_fold(0u64, |sum, row| sum.checked_add(row.periods))
                    .is_none_or(|sum| sum > c.arrears)
                || u8::from(c.active) + u8::from(c.suspended) + u8::from(c.failed) > 1
                || c.failed != c.failure_cause.is_some()
            {
                return Err(EconomyError::InvalidState);
            }
            self.check_transfer_resource(c.resource, c.quantity_per_period)?;
            self.check_transfer_resource(c.payment_resource, c.wage_per_period)?;
            let payment_due = if let Some(shipment) = c.pending_shipment {
                let count = self
                    .shipments
                    .get(&shipment)
                    .and_then(|s| s.contract_period_count)
                    .ok_or(EconomyError::InvalidState)?;
                multiply_quantity(c.wage_per_period, count)?
            } else {
                c.wage_per_period
            };
            for (r, a, resource, q) in [
                (
                    c.goods_reservation,
                    c.provider,
                    c.resource,
                    c.quantity_per_period,
                ),
                (
                    c.payment_reservation,
                    c.payment_account.unwrap_or(c.customer),
                    c.payment_resource,
                    payment_due,
                ),
            ] {
                if let Some(r) = r {
                    let v = self
                        .reservations
                        .get(&r)
                        .ok_or(EconomyError::InvalidState)?;
                    if v.account != a || v.resource != resource || v.quantity != q {
                        return Err(EconomyError::InvalidState);
                    }
                }
            }
            for claim in &c.capacity_claims {
                let pool = self
                    .capacity_pools
                    .get(&claim.pool)
                    .ok_or(EconomyError::InvalidState)?;
                if claim.unit_profile != pool.unit_profile
                    || claim.normalized_quantity <= Quantity::ZERO
                {
                    return Err(EconomyError::InvalidRouteCapacity);
                }
            }
            if let Some(route) = &c.route {
                let escrow = c.payment_account.ok_or(EconomyError::InvalidState)?;
                let origin = self
                    .accounts
                    .get(&c.provider)
                    .and_then(|a| a.location)
                    .ok_or(EconomyError::InvalidState)?;
                let destination = self
                    .accounts
                    .get(&c.customer)
                    .and_then(|a| a.location)
                    .ok_or(EconomyError::InvalidState)?;
                if route.locations.len() < 2
                    || route.locations[0] != origin
                    || route.locations.last() != Some(&destination)
                    || route.duration == 0
                    || route.risk > route.maximum_accepted_risk
                    || route.maximum_accepted_risk > 1000
                    || self.accounts.get(&escrow).and_then(|a| a.location) != Some(origin)
                    || self.accounts.get(&escrow).map(|a| a.owner)
                        != self.accounts.get(&c.customer).map(|a| a.owner)
                {
                    return Err(EconomyError::InvalidState);
                }
            } else if c.payment_account.is_some()
                || c.pending_shipment.is_some()
                || !c.capacity_claims.is_empty()
            {
                return Err(EconomyError::InvalidState);
            }
            if let Some(shipment) = c.pending_shipment {
                let s = self
                    .shipments
                    .get(&shipment)
                    .ok_or(EconomyError::InvalidState)?;
                if s.contract != Some(*id)
                    || s.contract_period.is_none()
                    || s.status == ShipmentStatus::Delivered
                    || s.status == ShipmentStatus::Lost
                    || s.status == ShipmentStatus::Cancelled
                {
                    return Err(EconomyError::InvalidState);
                }
            }
        }
        for (id, r) in &self.recipes {
            max_recipe = max_recipe.max(id.0);
            if *id != r.id
                || r.source.trim().is_empty()
                || r.output_capacity == Quantity::ZERO
                || r.labor_capacity == Quantity::ZERO
            {
                return Err(EconomyError::InvalidState);
            }
            self.check_internal_resource(r.output, r.output_capacity)?;
            for (resource, q) in &r.inputs {
                self.check_internal_resource(*resource, *q)?;
            }
        }
        let mut seen = BTreeMap::new();
        let mut ledger_totals = BTreeMap::<ResourceId, i128>::new();
        let mut account_totals = BTreeMap::<(AccountId, ResourceId), i128>::new();
        let mut previous_ledger_tick = Tick::ZERO;
        // What the folded rows left: the replay below starts from it.
        let mut positions = BTreeMap::<(AccountId, ResourceId), (i128, i128)>::new();
        if let Some(opening) = &self.opening {
            if opening.through.0 == 0
                || opening.rows == 0
                || opening.rows > opening.through.0
                || opening.through.0 >= self.next_ledger
                || opening.balances.values().any(BTreeMap::is_empty)
            {
                return Err(EconomyError::InvalidLedger);
            }
            for (account, held) in &opening.balances {
                if !self.accounts.contains_key(account) {
                    return Err(EconomyError::InvalidLedger);
                }
                for (resource, balance) in held {
                    let def = self
                        .catalogue
                        .get(*resource)
                        .ok_or(EconomyError::UnknownResource)?;
                    validate_precision(balance.total, def.precision)?;
                    validate_precision(balance.available, def.precision)?;
                    if balance.available > balance.total || balance.total == Quantity::ZERO {
                        return Err(EconomyError::InvalidLedger);
                    }
                    let total = i128::from(balance.total.scaled());
                    account_totals.insert((*account, *resource), total);
                    let sum = ledger_totals.entry(*resource).or_default();
                    *sum = sum.checked_add(total).ok_or(EconomyError::Overflow)?;
                }
            }
            positions = opening_positions(opening);
            previous_ledger_tick = opening.tick;
        }
        for e in &self.ledger {
            if seen.insert(e.id, true).is_some() || e.id <= folded_through {
                return Err(EconomyError::InvalidLedger);
            }
            if self.opening.is_some() {
                apply_position(&mut positions, e)?;
            }
            max_ledger = max_ledger.max(e.id.0);
            if e.tick < previous_ledger_tick {
                return Err(EconomyError::InvalidLedger);
            }
            previous_ledger_tick = e.tick;
            let def = self
                .catalogue
                .get(e.resource)
                .ok_or(EconomyError::UnknownResource)?;
            validate_precision(e.quantity, def.precision)?;
            if e.cause.trim().is_empty()
                || e.operation.trim().is_empty()
                || e.from.is_some_and(|a| !self.accounts.contains_key(&a))
                || e.to.is_some_and(|a| !self.accounts.contains_key(&a))
            {
                return Err(EconomyError::InvalidLedger);
            }
            match e.movement {
                LedgerMovement::Source if e.from.is_some() || e.to.is_none() => {
                    return Err(EconomyError::InvalidLedger);
                }
                LedgerMovement::Sink if e.from.is_none() || e.to.is_some() => {
                    return Err(EconomyError::InvalidLedger);
                }
                LedgerMovement::Transfer
                    if e.from.is_none() || e.to.is_none() || e.from == e.to =>
                {
                    return Err(EconomyError::InvalidLedger);
                }
                LedgerMovement::BucketMovement if e.from.is_none() || e.from != e.to => {
                    return Err(EconomyError::InvalidLedger);
                }
                _ => {}
            }
            let expected = match e.operation.as_str() {
                "initialization" | "production" | "import" => LedgerMovement::Source,
                "consume" | "settlement" | "loss" => LedgerMovement::Sink,
                "reserve"
                | "release"
                | "dispatch"
                | "shipment_cancel"
                | "access_block"
                | "access_restore"
                | "cargo_depart"
                | "cargo_retain"
                | "cargo_reclaim_local" => LedgerMovement::BucketMovement,
                "transfer" | "reserved_transfer" | "arrival" | "cargo_arrival"
                | "cargo_recovery" | "cargo_reclaim" => LedgerMovement::Transfer,
                _ => return Err(EconomyError::InvalidLedger),
            };
            if expected != e.movement {
                return Err(EconomyError::InvalidLedger);
            }
            let total = ledger_totals.entry(e.resource).or_default();
            match e.movement {
                LedgerMovement::Source => {
                    *total = total
                        .checked_add(i128::from(e.quantity.scaled()))
                        .ok_or(EconomyError::Overflow)?
                }
                LedgerMovement::Sink => {
                    *total = total
                        .checked_sub(i128::from(e.quantity.scaled()))
                        .ok_or(EconomyError::Overflow)?
                }
                _ => {}
            }
            match e.movement {
                LedgerMovement::Source => {
                    let v = account_totals
                        .entry((e.to.ok_or(EconomyError::InvalidLedger)?, e.resource))
                        .or_default();
                    *v = v
                        .checked_add(i128::from(e.quantity.scaled()))
                        .ok_or(EconomyError::Overflow)?
                }
                LedgerMovement::Sink => {
                    let v = account_totals
                        .entry((e.from.ok_or(EconomyError::InvalidLedger)?, e.resource))
                        .or_default();
                    *v = v
                        .checked_sub(i128::from(e.quantity.scaled()))
                        .ok_or(EconomyError::Overflow)?
                }
                LedgerMovement::Transfer => {
                    let from = account_totals
                        .entry((e.from.ok_or(EconomyError::InvalidLedger)?, e.resource))
                        .or_default();
                    *from = from
                        .checked_sub(i128::from(e.quantity.scaled()))
                        .ok_or(EconomyError::Overflow)?;
                    let to = account_totals
                        .entry((e.to.ok_or(EconomyError::InvalidLedger)?, e.resource))
                        .or_default();
                    *to = to
                        .checked_add(i128::from(e.quantity.scaled()))
                        .ok_or(EconomyError::Overflow)?
                }
                LedgerMovement::BucketMovement => {}
            }
        }
        let mut retained = BTreeMap::<(AccountId, ResourceId), i64>::new();
        for (id, carried) in &self.travel_cargo {
            if *id != carried.id
                || *id == 0
                || carried.origin == carried.destination
                || !self.accounts.contains_key(&carried.origin)
                || !self.accounts.contains_key(&carried.destination)
                || carried.lines.is_empty()
                || carried
                    .lines
                    .windows(2)
                    .any(|pair| pair[0].resource >= pair[1].resource)
                || carried
                    .lines
                    .iter()
                    .any(|line| line.quantity <= Quantity::ZERO)
            {
                return Err(EconomyError::InvalidState);
            }
            let bucket = match &carried.status {
                CargoStatus::InTransit | CargoStatus::Stranded => &mut cargo,
                CargoStatus::Inaccessible => &mut retained,
                CargoStatus::Recovered { account, evidence } => {
                    if !self.accounts.contains_key(account) || evidence.trim().is_empty() {
                        return Err(EconomyError::InvalidState);
                    }
                    continue;
                }
                CargoStatus::Reclaimed {
                    account,
                    release,
                    relocation,
                } => {
                    if !self.accounts.contains_key(account)
                        || release.trim().is_empty()
                        || relocation.trim().is_empty()
                    {
                        return Err(EconomyError::InvalidState);
                    }
                    continue;
                }
                CargoStatus::Credited => continue,
            };
            for line in &carried.lines {
                let x = bucket.entry((carried.origin, line.resource)).or_default();
                *x = x
                    .checked_add(line.quantity.scaled())
                    .ok_or(EconomyError::Overflow)?;
            }
        }
        for ((a, r), q) in &retained {
            if self.balance(*a, *r).inaccessible.scaled() < *q {
                return Err(EconomyError::InvalidState);
            }
        }
        for ((a, r), q) in &held {
            if self.balance(*a, *r).reserved.scaled() != *q {
                return Err(EconomyError::InvalidState);
            }
        }
        for ((a, r), b) in self
            .accounts
            .iter()
            .flat_map(|(a, x)| x.balances.iter().map(move |(r, b)| ((*a, *r), b)))
        {
            if b.reserved.scaled() != *held.get(&(a, r)).unwrap_or(&0)
                || b.in_transit.scaled() != *cargo.get(&(a, r)).unwrap_or(&0)
            {
                return Err(EconomyError::InvalidState);
            }
        }
        if [
            self.next_account,
            self.next_reservation,
            self.next_shipment,
            self.next_ledger,
            self.next_offer,
            self.next_contract,
            self.next_recipe,
            self.next_shipment_event,
            self.next_ownership_event,
        ]
        .contains(&0)
            || self.next_account <= max_account
            || self.next_reservation <= max_reservation
            || self.next_shipment <= max_shipment
            || self.next_ledger <= max_ledger
            || self.next_offer <= max_offer
            || self.next_contract <= max_contract
            || self.next_recipe <= max_recipe
            || self.next_shipment_event <= max_shipment_event
            || self.next_ownership_event <= max_ownership_event
        {
            return Err(EconomyError::InvalidState);
        }
        for x in &self.delivery_trust {
            if !self.accounts.contains_key(&x.provider)
                || !self.accounts.contains_key(&x.customer)
                || x.provider == x.customer
                || x.score > 1000
            {
                return Err(EconomyError::InvalidState);
            }
            let n = x
                .successful
                .checked_add(x.failed)
                .ok_or(EconomyError::Overflow)?;
            if n == 0 || u128::from(x.score) != u128::from(x.successful) * 1000 / u128::from(n) {
                return Err(EconomyError::InvalidState);
            }
        }
        let mut trust_pairs = BTreeMap::new();
        for x in &self.delivery_trust {
            if trust_pairs.insert((x.provider, x.customer), ()).is_some() {
                return Err(EconomyError::InvalidState);
            }
        }
        for x in &self.risk_exposures {
            if !self.shipments.contains_key(&x.shipment)
                || x.risk > 1000
                || x.affected_accounts
                    .iter()
                    .any(|a| !self.accounts.contains_key(a))
            {
                return Err(EconomyError::InvalidState);
            }
        }
        let mut contract_history = BTreeMap::<ContractId, Tick>::new();
        for x in &self.contract_events {
            if !self.contracts.contains_key(&x.contract) || x.cause.trim().is_empty() {
                return Err(EconomyError::InvalidState);
            }
            if contract_history
                .get(&x.contract)
                .is_some_and(|last| x.tick < *last)
            {
                return Err(EconomyError::InvalidState);
            }
            contract_history.insert(x.contract, x.tick);
        }
        let mut event_ids = BTreeMap::new();
        let mut shipment_history = BTreeMap::<ShipmentId, Vec<(Tick, ShipmentEventKind)>>::new();
        for e in &self.shipment_events {
            if event_ids.insert(e.id, true).is_some()
                || !self.shipments.contains_key(&e.shipment)
                || e.cause.trim().is_empty()
            {
                return Err(EconomyError::InvalidState);
            }
            let h = shipment_history.entry(e.shipment).or_default();
            let shipment = &self.shipments[&e.shipment];
            if (e.kind == ShipmentEventKind::Dispatched && e.tick != shipment.dispatched_at)
                || (e.kind == ShipmentEventKind::Arrived && e.tick < shipment.arrival_at)
            {
                return Err(EconomyError::InvalidState);
            }
            if h.last().is_some_and(|(t, _)| *t > e.tick)
                || h.is_empty() && e.kind != ShipmentEventKind::Dispatched
            {
                return Err(EconomyError::InvalidState);
            }
            h.push((e.tick, e.kind));
            max_shipment_event = max_shipment_event.max(e.id.0)
        }
        for (id, s) in &self.shipments {
            let last = shipment_history
                .get(id)
                .and_then(|x| x.last())
                .map(|x| x.1)
                .ok_or(EconomyError::InvalidState)?;
            let valid = match s.status {
                ShipmentStatus::InTransit => matches!(
                    last,
                    ShipmentEventKind::Dispatched
                        | ShipmentEventKind::Resumed
                        | ShipmentEventKind::Delayed
                ),
                ShipmentStatus::Blocked => last == ShipmentEventKind::Blocked,
                ShipmentStatus::Delivered => last == ShipmentEventKind::Arrived,
                ShipmentStatus::Lost => last == ShipmentEventKind::Lost,
                ShipmentStatus::Diverted => last == ShipmentEventKind::Diverted,
                ShipmentStatus::Cancelled => last == ShipmentEventKind::Cancelled,
            };
            if !valid {
                return Err(EconomyError::InvalidState);
            }
        }
        if self.next_shipment_event <= max_shipment_event {
            return Err(EconomyError::InvalidState);
        }
        let mut actual = BTreeMap::<ResourceId, i128>::new();
        for a in self.accounts.values() {
            for (r, b) in &a.balances {
                let sum = i128::from(b.available.scaled())
                    + i128::from(b.reserved.scaled())
                    + i128::from(b.in_transit.scaled())
                    + i128::from(b.inaccessible.scaled());
                let total = actual.entry(*r).or_default();
                *total = total.checked_add(sum).ok_or(EconomyError::Overflow)?;
            }
        }
        for r in actual.keys().chain(ledger_totals.keys()) {
            if actual.get(r).copied().unwrap_or(0) != ledger_totals.get(r).copied().unwrap_or(0) {
                return Err(EconomyError::InvalidLedger);
            }
        }
        for (account, a) in &self.accounts {
            // The map is ordered by (account, resource), so one account's
            // totals are the contiguous range spanning the whole ResourceId
            // domain (u64::MIN..=u64::MAX); no other account's keys are read.
            let totals = account_totals
                .range((*account, ResourceId(u64::MIN))..=(*account, ResourceId(u64::MAX)));
            for resource in a
                .balances
                .keys()
                .copied()
                .chain(totals.map(|((_, resource), _)| {
                    note_account_total_key_visited();
                    *resource
                }))
            {
                let actual_total = a
                    .balances
                    .get(&resource)
                    .map(|b| {
                        i128::from(b.available.scaled())
                            + i128::from(b.reserved.scaled())
                            + i128::from(b.in_transit.scaled())
                            + i128::from(b.inaccessible.scaled())
                    })
                    .unwrap_or(0);
                if actual_total
                    != account_totals
                        .get(&(*account, resource))
                        .copied()
                        .unwrap_or(0)
                {
                    return Err(EconomyError::InvalidLedger);
                }
            }
        }
        // The opening's spendable part cannot be re-derived from rows that
        // left, so it is held to the one fact that still can: carried through
        // the kept rows it must arrive at today's spendable balance.
        if self.opening.is_some() {
            for ((account, resource), (_, available)) in &positions {
                if i128::from(self.balance(*account, *resource).available.scaled()) != *available {
                    return Err(EconomyError::InvalidLedger);
                }
            }
            for (account, a) in &self.accounts {
                for (resource, balance) in &a.balances {
                    if balance.available != Quantity::ZERO
                        && !positions.contains_key(&(*account, *resource))
                    {
                        return Err(EconomyError::InvalidLedger);
                    }
                }
            }
        }
        Ok(())
    }
    /// Move a new purse from `available` into `in_transit` on its origin.
    /// Staged: the caller's World transaction validates the candidate.
    pub(crate) fn cargo_depart(
        &mut self,
        _witness: &crate::world::CargoWitness,
        carried: CarriedCargo,
        t: Tick,
    ) -> Result<(), EconomyError> {
        if carried.status != CargoStatus::InTransit || self.travel_cargo.contains_key(&carried.id) {
            return Err(EconomyError::DuplicateId);
        }
        let cause = format!("travel_cargo:{}", carried.id);
        for line in &carried.lines {
            self.check_resource(line.resource, line.quantity)?;
            let b = self.balance(carried.origin, line.resource);
            let available = b
                .available
                .checked_sub(line.quantity)
                .ok_or(EconomyError::InsufficientAvailable)?;
            let in_transit = b
                .in_transit
                .checked_add(line.quantity)
                .ok_or(EconomyError::Overflow)?;
            let b = self.balance_mut(carried.origin, line.resource)?;
            b.available = available;
            b.in_transit = in_transit;
            self.entry(
                t,
                line.resource,
                line.quantity,
                Some(carried.origin),
                Some(carried.origin),
                &cause,
                "cargo_depart",
            )?;
        }
        self.travel_cargo.insert(carried.id, carried);
        Ok(())
    }

    /// Apply one physical transition to a departed purse. Only
    /// `InTransit -> {Credited, Stranded, Inaccessible}` and
    /// `Stranded -> Recovered` exist; nothing returns stock to the origin.
    pub(crate) fn cargo_settle(
        &mut self,
        _witness: &crate::world::CargoWitness,
        id: u64,
        next: CargoStatus,
        t: Tick,
    ) -> Result<(), EconomyError> {
        let carried = self
            .travel_cargo
            .get(&id)
            .cloned()
            .ok_or(EconomyError::InvalidState)?;
        let cause = format!("travel_cargo:{id}");
        // `retained`: the purse sits in `inaccessible` rather than `in_transit`.
        let (retained, target, operation) = match (&carried.status, &next) {
            (CargoStatus::InTransit, CargoStatus::Stranded) => (false, None, None),
            (CargoStatus::InTransit, CargoStatus::Inaccessible) => {
                (false, None, Some("cargo_retain"))
            }
            (CargoStatus::InTransit, CargoStatus::Credited) => {
                (false, Some(carried.destination), Some("cargo_arrival"))
            }
            (CargoStatus::Stranded, CargoStatus::Recovered { account, .. }) => {
                (false, Some(*account), Some("cargo_recovery"))
            }
            (CargoStatus::Inaccessible, CargoStatus::Reclaimed { account, .. }) => (
                true,
                Some(*account),
                Some(if *account == carried.origin {
                    "cargo_reclaim_local"
                } else {
                    "cargo_reclaim"
                }),
            ),
            _ => return Err(EconomyError::InvalidState),
        };
        if let Some(operation) = operation {
            for line in &carried.lines {
                let origin = self.balance(carried.origin, line.resource);
                let source = if retained {
                    origin.inaccessible
                } else {
                    origin.in_transit
                }
                .checked_sub(line.quantity)
                .ok_or(EconomyError::InvalidState)?;
                let b = self.balance_mut(carried.origin, line.resource)?;
                if retained {
                    b.inaccessible = source;
                } else {
                    b.in_transit = source;
                }
                match target {
                    None => {
                        let b = self.balance_mut(carried.origin, line.resource)?;
                        b.inaccessible = b
                            .inaccessible
                            .checked_add(line.quantity)
                            .ok_or(EconomyError::Overflow)?;
                    }
                    Some(account) => {
                        let available = self
                            .balance(account, line.resource)
                            .available
                            .checked_add(line.quantity)
                            .ok_or(EconomyError::Overflow)?;
                        self.balance_mut(account, line.resource)?.available = available;
                    }
                }
                self.entry(
                    t,
                    line.resource,
                    line.quantity,
                    Some(carried.origin),
                    Some(target.unwrap_or(carried.origin)),
                    &cause,
                    operation,
                )?;
            }
        }
        self.travel_cargo
            .get_mut(&id)
            .ok_or(EconomyError::InvalidState)?
            .status = next;
        Ok(())
    }
    pub fn create_account(
        &mut self,
        owner: AccountOwner,
        location: Option<StockLocation>,
    ) -> Result<AccountId, EconomyError> {
        let tick = self.last_economy_tick();
        self.create_account_at(owner, location, tick, "account_created")
    }
    pub fn create_account_at(
        &mut self,
        owner: AccountOwner,
        location: Option<StockLocation>,
        tick: Tick,
        cause: &str,
    ) -> Result<AccountId, EconomyError> {
        let mut candidate = self.clone();
        let id = candidate.stage_account(owner, location, tick, cause)?;
        candidate.validate()?;
        *self = candidate;
        Ok(id)
    }

    /// Consumes an unpublished economy and validates the complete batch once.
    /// Ordering and provenance are identical to sequential account creation and
    /// initialization; no existing account/history can be overwritten.
    pub fn with_opening_accounts(
        mut self,
        openings: Vec<OpeningAccount>,
    ) -> Result<(Self, Vec<AccountId>), EconomyError> {
        if !self.accounts.is_empty()
            || !self.ledger.is_empty()
            || self.opening.is_some()
            || !self.ownership_history.is_empty()
        {
            return Err(EconomyError::InvalidState);
        }
        let mut ids = Vec::new();
        for opening in openings {
            let id = self.stage_account(
                opening.owner,
                opening.location,
                Tick::ZERO,
                "account_created",
            )?;
            for stock in opening.stock {
                self.stage_initialization(
                    id,
                    stock.resource,
                    stock.quantity,
                    Tick::ZERO,
                    &stock.cause,
                )?;
            }
            ids.push(id);
        }
        self.validate()?;
        Ok((self, ids))
    }

    fn stage_account(
        &mut self,
        owner: AccountOwner,
        location: Option<StockLocation>,
        tick: Tick,
        cause: &str,
    ) -> Result<AccountId, EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        if tick < self.last_economy_tick() {
            return Err(EconomyError::InvalidState);
        }
        let id = AccountId(self.next_account);
        self.next_account = self
            .next_account
            .checked_add(1)
            .ok_or(EconomyError::Overflow)?;
        self.note_account_write(id);
        self.accounts.insert(
            id,
            Account {
                id,
                owner,
                location,
                balances: BTreeMap::new(),
            },
        );
        let sequence = self.next_ownership_event;
        self.next_ownership_event = sequence.checked_add(1).ok_or(EconomyError::Overflow)?;
        self.ownership_history.insert(
            id,
            vec![OwnershipEvent {
                sequence,
                tick,
                ledger_boundary: self.last_ledger_id(),
                previous_owner: None,
                new_owner: owner,
                cause: cause.into(),
            }],
        );
        Ok(id)
    }
    fn check_internal_resource(&self, r: ResourceId, q: Quantity) -> Result<(), EconomyError> {
        self.catalogue
            .validate()
            .map_err(|_| EconomyError::InvalidCatalogue)?;
        let d = self.catalogue.get(r).ok_or(EconomyError::UnknownResource)?;
        if !matches!(
            d.kind,
            crate::resources::ResourceKind::Fungible | crate::resources::ResourceKind::Stock
        ) {
            return Err(EconomyError::InvalidQuantity);
        }
        validate_precision(q, d.precision)
    }
    fn check_transfer_resource(&self, r: ResourceId, q: Quantity) -> Result<(), EconomyError> {
        self.check_internal_resource(r, q)?;
        self.catalogue.validate_transfer(r, q).map_err(|e| {
            if e == crate::resources::ResourceError::NotTransferable {
                EconomyError::NotTransferable
            } else {
                EconomyError::InvalidQuantity
            }
        })
    }
    fn check_resource(&self, r: ResourceId, q: Quantity) -> Result<(), EconomyError> {
        self.check_transfer_resource(r, q)
    }
    pub fn try_available(&self, a: AccountId, r: ResourceId) -> Result<Quantity, EconomyError> {
        self.accounts.get(&a).ok_or(EconomyError::UnknownAccount)?;
        self.catalogue.get(r).ok_or(EconomyError::UnknownResource)?;
        Ok(self.available(a, r))
    }

    /// Read-only admission check over only the balances touched by an action.
    /// The owning World guarantees validated input state; the real transaction
    /// still checks and records every reservation and movement at commit.
    pub(crate) fn preflight_action(
        &self,
        holds: &[(AccountId, ResourceId, Quantity)],
        movements: &[(AccountId, Option<AccountId>, ResourceId, Quantity)],
        settles: bool,
        tick: Tick,
    ) -> Result<(), EconomyError> {
        let count = u64::try_from(holds.len()).map_err(|_| EconomyError::Overflow)?;
        self.next_reservation
            .checked_add(count)
            .ok_or(EconomyError::Overflow)?;
        let entries = if settles {
            count
                .checked_mul(2)
                .and_then(|n| n.checked_add(u64::try_from(movements.len()).ok()?))
                .ok_or(EconomyError::Overflow)?
        } else {
            count
        };
        self.next_ledger
            .checked_add(entries)
            .ok_or(EconomyError::Overflow)?;
        if entries > 0 && (tick < self.last_ledger_tick() || tick < self.last_ownership_tick()) {
            return Err(EconomyError::InvalidState);
        }
        let mut balances = BTreeMap::new();
        for &(account, resource, amount) in holds {
            self.check_internal_resource(resource, amount)?;
            let original = self.try_balance(account, resource)?;
            let balance = balances.entry((account, resource)).or_insert(original);
            balance.available = balance
                .available
                .checked_sub(amount)
                .ok_or(EconomyError::InsufficientAvailable)?;
            balance.reserved = balance
                .reserved
                .checked_add(amount)
                .ok_or(EconomyError::Overflow)?;
        }
        if settles {
            for &(account, resource, amount) in holds {
                let balance = balances
                    .get_mut(&(account, resource))
                    .ok_or(EconomyError::InvalidState)?;
                balance.reserved = balance
                    .reserved
                    .checked_sub(amount)
                    .ok_or(EconomyError::InvalidState)?;
                balance.available = balance
                    .available
                    .checked_add(amount)
                    .ok_or(EconomyError::Overflow)?;
            }
            for &(from, to, resource, amount) in movements {
                self.check_internal_resource(resource, amount)?;
                if let Some(to) = to {
                    self.check_transfer_resource(resource, amount)?;
                    if from == to {
                        return Err(EconomyError::SameAccount);
                    }
                    if self.account(from)?.location != self.account(to)?.location {
                        return Err(EconomyError::InvalidLocation);
                    }
                }
                let original = self.try_balance(from, resource)?;
                let source = balances.entry((from, resource)).or_insert(original);
                source.available = source
                    .available
                    .checked_sub(amount)
                    .ok_or(EconomyError::InsufficientAvailable)?;
                if let Some(to) = to {
                    let original = self.try_balance(to, resource)?;
                    let target = balances.entry((to, resource)).or_insert(original);
                    target.available = target
                        .available
                        .checked_add(amount)
                        .ok_or(EconomyError::Overflow)?;
                }
            }
        }
        Ok(())
    }
    pub fn try_balance(&self, a: AccountId, r: ResourceId) -> Result<Balance, EconomyError> {
        self.accounts.get(&a).ok_or(EconomyError::UnknownAccount)?;
        self.catalogue.get(r).ok_or(EconomyError::UnknownResource)?;
        Ok(self.balance(a, r))
    }
    pub fn account(&self, id: AccountId) -> Result<&Account, EconomyError> {
        self.accounts.get(&id).ok_or(EconomyError::UnknownAccount)
    }
    /// The id the next successful `reserve` will hand out. Read-only: World's
    /// receipt replay needs the real allocator anchor, because reservation ids
    /// are assigned from this counter and never re-used, so the n-th `reserve`
    /// ledger row is not the allocation of `ReservationId(n)` once a host has
    /// imported an economy whose counter is ahead of its own journal.
    pub(crate) fn next_reservation(&self) -> ReservationId {
        ReservationId(self.next_reservation)
    }
    /// The id the next successful `make_offer` will hand out. Read-only: the
    /// World offer journal derives its imported allocator position from this
    /// real counter, because Economy only requires it to exceed every surviving
    /// id, so a host may import an economy whose counter is ahead of its offers.
    pub(crate) fn next_offer(&self) -> OfferId {
        OfferId(self.next_offer)
    }
    /// Record `id` as it is now, before a write, if the journal is active and
    /// has not seen it yet.
    fn note_account_write(&mut self, id: AccountId) {
        if let Some(journal) = &mut self.account_journal.0
            && let std::collections::btree_map::Entry::Vacant(slot) = journal.entry(id)
        {
            let before = self.accounts.get(&id).cloned();
            if before.is_some() {
                crate::cost::record_progress_accounts(1);
            }
            slot.insert(before);
        }
    }
    /// Start an empty journal of first writes (see [`AccountJournal`]).
    pub(crate) fn begin_account_journal(&mut self) {
        self.account_journal.0 = Some(BTreeMap::new());
    }
    /// Stop the journal and return what it noted; `None` when no journal was
    /// active, which means the economy was replaced since it began.
    pub(crate) fn take_account_journal(&mut self) -> Option<BTreeMap<AccountId, Option<Account>>> {
        self.account_journal.0.take()
    }
    fn balance_mut(&mut self, a: AccountId, r: ResourceId) -> Result<&mut Balance, EconomyError> {
        self.note_account_write(a);
        let x = self
            .accounts
            .get_mut(&a)
            .ok_or(EconomyError::UnknownAccount)?;
        Ok(x.balances.entry(r).or_default())
    }
    #[allow(clippy::too_many_arguments)]
    fn entry(
        &mut self,
        t: Tick,
        r: ResourceId,
        q: Quantity,
        from: Option<AccountId>,
        to: Option<AccountId>,
        cause: &str,
        op: &str,
    ) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        if t < self.last_ledger_tick() || t < self.last_ownership_tick() {
            return Err(EconomyError::InvalidState);
        }
        let id = LedgerId(self.next_ledger);
        self.next_ledger = self
            .next_ledger
            .checked_add(1)
            .ok_or(EconomyError::Overflow)?;
        self.ledger.push(LedgerEntry {
            id,
            tick: t,
            resource: r,
            quantity: q,
            from,
            to,
            cause: cause.into(),
            operation: op.into(),
            movement: match op {
                "initialization" | "production" | "import" => LedgerMovement::Source,
                "consume" | "loss" | "settlement" => LedgerMovement::Sink,
                "reserve"
                | "release"
                | "dispatch"
                | "shipment_cancel"
                | "access_block"
                | "access_restore"
                | "cargo_depart"
                | "cargo_retain"
                | "cargo_reclaim_local" => LedgerMovement::BucketMovement,
                _ => LedgerMovement::Transfer,
            },
        });
        Ok(())
    }
    pub fn initialize(
        &mut self,
        a: AccountId,
        r: ResourceId,
        q: Quantity,
        cause: &str,
    ) -> Result<(), EconomyError> {
        let tick = self.last_economy_tick();
        self.initialize_at(a, r, q, tick, cause)
    }
    pub fn initialize_at(
        &mut self,
        a: AccountId,
        r: ResourceId,
        q: Quantity,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        let mut c = self.clone();
        c.stage_initialization(a, r, q, t, cause)?;
        c.validate()?;
        *self = c;
        Ok(())
    }

    fn stage_initialization(
        &mut self,
        a: AccountId,
        r: ResourceId,
        q: Quantity,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        self.check_internal_resource(r, q)?;
        self.balance_mut(a, r)?.available = self
            .balance_mut(a, r)?
            .available
            .checked_add(q)
            .ok_or(EconomyError::Overflow)?;
        self.entry(t, r, q, None, Some(a), cause, "initialization")
    }
    pub fn import_stock(
        &mut self,
        a: AccountId,
        r: ResourceId,
        q: Quantity,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        self.check_internal_resource(r, q)?;
        let mut c = self.clone();
        let z = c
            .balance(a, r)
            .available
            .checked_add(q)
            .ok_or(EconomyError::Overflow)?;
        c.balance_mut(a, r)?.available = z;
        c.entry(t, r, q, None, Some(a), cause, "import")?;
        c.validate()?;
        *self = c;
        Ok(())
    }
    fn available(&self, a: AccountId, r: ResourceId) -> Quantity {
        self.accounts
            .get(&a)
            .and_then(|x| x.balances.get(&r))
            .map_or(Quantity::ZERO, |b| b.available)
    }
    fn balance(&self, a: AccountId, r: ResourceId) -> Balance {
        self.accounts
            .get(&a)
            .and_then(|x| x.balances.get(&r))
            .cloned()
            .unwrap_or_default()
    }
    pub fn transfer(
        &mut self,
        from: AccountId,
        to: AccountId,
        r: ResourceId,
        q: Quantity,
        t: Tick,
    ) -> Result<(), EconomyError> {
        self.transfer_with_cause(from, to, r, q, t, "transfer")
    }
    fn transfer_with_cause(
        &mut self,
        from: AccountId,
        to: AccountId,
        r: ResourceId,
        q: Quantity,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        let mut candidate = self.clone();
        candidate.stage_transfer(from, to, r, q, t, cause)?;
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    // Only mutate unpublished candidates owned by a larger transaction.
    pub(crate) fn stage_transfer(
        &mut self,
        from: AccountId,
        to: AccountId,
        r: ResourceId,
        q: Quantity,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        if from == to {
            return Err(EconomyError::SameAccount);
        }
        self.check_transfer_resource(r, q)?;
        let f = self
            .accounts
            .get(&from)
            .ok_or(EconomyError::UnknownAccount)?;
        let d = self.accounts.get(&to).ok_or(EconomyError::UnknownAccount)?;
        if f.location != d.location {
            return Err(EconomyError::InvalidLocation);
        }
        let left = self
            .balance(from, r)
            .available
            .checked_sub(q)
            .ok_or(EconomyError::InsufficientAvailable)?;
        let right = self
            .balance(to, r)
            .available
            .checked_add(q)
            .ok_or(EconomyError::Overflow)?;
        self.balance_mut(from, r)?.available = left;
        self.balance_mut(to, r)?.available = right;
        self.entry(t, r, q, Some(from), Some(to), cause, "transfer")?;
        Ok(())
    }
    pub fn consume(
        &mut self,
        a: AccountId,
        r: ResourceId,
        q: Quantity,
        t: Tick,
    ) -> Result<(), EconomyError> {
        let mut candidate = self.clone();
        candidate.stage_consumption(a, r, q, t)?;
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    // Only mutate unpublished candidates owned by a larger transaction.
    pub(crate) fn stage_consumption(
        &mut self,
        a: AccountId,
        r: ResourceId,
        q: Quantity,
        t: Tick,
    ) -> Result<(), EconomyError> {
        self.check_internal_resource(r, q)?;
        let n = self
            .balance(a, r)
            .available
            .checked_sub(q)
            .ok_or(EconomyError::InsufficientAvailable)?;
        self.balance_mut(a, r)?.available = n;
        self.entry(t, r, q, Some(a), None, "consumption", "consume")?;
        Ok(())
    }
    pub fn set_inaccessible(
        &mut self,
        a: AccountId,
        r: ResourceId,
        q: Quantity,
        make_inaccessible: bool,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        self.check_internal_resource(r, q)?;
        let mut c = self.clone();
        let b = c.balance(a, r);
        let (src, dst) = if make_inaccessible {
            (b.available, b.inaccessible)
        } else {
            (b.inaccessible, b.available)
        };
        let src = src
            .checked_sub(q)
            .ok_or(EconomyError::InsufficientAvailable)?;
        let dst = dst.checked_add(q).ok_or(EconomyError::Overflow)?;
        let b = c.balance_mut(a, r)?;
        if make_inaccessible {
            b.available = src;
            b.inaccessible = dst
        } else {
            b.inaccessible = src;
            b.available = dst
        }
        c.entry(
            t,
            r,
            q,
            Some(a),
            Some(a),
            cause,
            if make_inaccessible {
                "access_block"
            } else {
                "access_restore"
            },
        )?;
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn execute_costs(
        &mut self,
        account: AccountId,
        costs: &[(ResourceId, Quantity)],
        tick: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        let mut c = self.clone();
        for (r, q) in costs {
            c.check_internal_resource(*r, *q)?;
            let balance = c.available(account, *r);
            if balance < *q {
                return Err(EconomyError::InsufficientAvailable);
            }
            let next = balance.checked_sub(*q).ok_or(EconomyError::InvalidState)?;
            c.balance_mut(account, *r)?.available = next;
            c.entry(tick, *r, *q, Some(account), None, cause, "consume")?;
        }
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn reserve(
        &mut self,
        a: AccountId,
        r: ResourceId,
        q: Quantity,
        purpose: &str,
        t: Tick,
    ) -> Result<ReservationId, EconomyError> {
        let mut candidate = self.clone();
        let result = candidate.stage_reservation(a, r, q, purpose, t)?;
        candidate.validate()?;
        *self = candidate;
        Ok(result)
    }

    // Only mutate unpublished candidates owned by a larger transaction.
    pub(crate) fn stage_reservation(
        &mut self,
        a: AccountId,
        r: ResourceId,
        q: Quantity,
        purpose: &str,
        t: Tick,
    ) -> Result<ReservationId, EconomyError> {
        self.check_internal_resource(r, q)?;
        if purpose.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        let id = ReservationId(self.next_reservation);
        self.next_reservation = self
            .next_reservation
            .checked_add(1)
            .ok_or(EconomyError::Overflow)?;
        let n = self
            .balance(a, r)
            .available
            .checked_sub(q)
            .ok_or(EconomyError::InsufficientAvailable)?;
        let z = self
            .balance(a, r)
            .reserved
            .checked_add(q)
            .ok_or(EconomyError::Overflow)?;
        self.balance_mut(a, r)?.available = n;
        self.balance_mut(a, r)?.reserved = z;
        self.reservations.insert(
            id,
            Reservation {
                id,
                account: a,
                resource: r,
                quantity: q,
                purpose: purpose.into(),
            },
        );
        self.entry(t, r, q, Some(a), Some(a), purpose, "reserve")?;
        Ok(id)
    }
    pub fn release(&mut self, id: ReservationId, t: Tick) -> Result<(), EconomyError> {
        let mut candidate = self.clone();
        candidate.stage_release(id, t)?;
        *self = candidate;
        Ok(())
    }

    // Only mutate unpublished candidates owned by a larger transaction.
    pub(crate) fn stage_release(&mut self, id: ReservationId, t: Tick) -> Result<(), EconomyError> {
        let x = self
            .reservations
            .remove(&id)
            .ok_or(EconomyError::UnknownReservation)?;
        let b = self.balance(x.account, x.resource);
        self.balance_mut(x.account, x.resource)?.reserved = b
            .reserved
            .checked_sub(x.quantity)
            .ok_or(EconomyError::InvalidState)?;
        self.balance_mut(x.account, x.resource)?.available = b
            .available
            .checked_add(x.quantity)
            .ok_or(EconomyError::Overflow)?;
        self.entry(
            t,
            x.resource,
            x.quantity,
            Some(x.account),
            Some(x.account),
            &x.purpose,
            "release",
        )?;
        Ok(())
    }
    pub fn settle_reservation(&mut self, id: ReservationId, t: Tick) -> Result<(), EconomyError> {
        let mut c = self.clone();
        let x = c
            .reservations
            .remove(&id)
            .ok_or(EconomyError::UnknownReservation)?;
        let b = c.balance(x.account, x.resource);
        c.balance_mut(x.account, x.resource)?.reserved = b
            .reserved
            .checked_sub(x.quantity)
            .ok_or(EconomyError::InvalidState)?;
        c.entry(
            t,
            x.resource,
            x.quantity,
            Some(x.account),
            None,
            &x.purpose,
            "settlement",
        )?;
        *self = c;
        Ok(())
    }
    fn transfer_reserved(
        &mut self,
        id: ReservationId,
        to: AccountId,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        let mut c = self.clone();
        let x = c
            .reservations
            .remove(&id)
            .ok_or(EconomyError::UnknownReservation)?;
        if x.account == to {
            return Err(EconomyError::SameAccount);
        }
        let from = c
            .accounts
            .get(&x.account)
            .ok_or(EconomyError::UnknownAccount)?;
        let dest = c.accounts.get(&to).ok_or(EconomyError::UnknownAccount)?;
        if from.location != dest.location {
            return Err(EconomyError::InvalidLocation);
        }
        let rb = c
            .balance(x.account, x.resource)
            .reserved
            .checked_sub(x.quantity)
            .ok_or(EconomyError::InvalidState)?;
        let da = c
            .balance(to, x.resource)
            .available
            .checked_add(x.quantity)
            .ok_or(EconomyError::Overflow)?;
        c.balance_mut(x.account, x.resource)?.reserved = rb;
        c.balance_mut(to, x.resource)?.available = da;
        c.entry(
            t,
            x.resource,
            x.quantity,
            Some(x.account),
            Some(to),
            cause,
            "reserved_transfer",
        )?;
        *self = c;
        Ok(())
    }
    pub fn register_recipe(
        &mut self,
        source: &str,
        output: ResourceId,
        output_capacity: Quantity,
        labor_capacity: Quantity,
        inputs: Vec<(ResourceId, Quantity)>,
        authority: ProductionAuthority,
    ) -> Result<RecipeId, EconomyError> {
        self.check_internal_resource(output, output_capacity)?;
        if source.trim().is_empty()
            || output_capacity == Quantity::ZERO
            || labor_capacity == Quantity::ZERO
        {
            return Err(EconomyError::InvalidPlan);
        }
        for (r, q) in &inputs {
            self.check_internal_resource(*r, *q)?;
        }
        let mut c = self.clone();
        let id = RecipeId(c.next_recipe);
        c.next_recipe = c.next_recipe.checked_add(1).ok_or(EconomyError::Overflow)?;
        c.recipes.insert(
            id,
            ProductionRecipe {
                id,
                source: source.into(),
                output,
                output_capacity,
                labor_capacity,
                access_required: true,
                maintained: true,
                inputs,
                authority,
            },
        );
        c.validate()?;
        *self = c;
        Ok(id)
    }
    pub fn produce(&mut self, p: &ProductionPlan, t: Tick) -> Result<(), EconomyError> {
        let recipe = self
            .recipes
            .get(&p.recipe)
            .cloned()
            .ok_or(EconomyError::UnknownRecipe)?;
        if recipe.authority != ProductionAuthority::Fde {
            return Err(EconomyError::NativeAuthority);
        }
        self.check_internal_resource(recipe.output, p.quantity)?;
        if recipe.access_required && !p.access_granted
            || recipe.maintained && !p.maintenance_current
            || p.quantity > recipe.output_capacity
            || p.labor > recipe.labor_capacity
            || p.labor < p.quantity
        {
            return Err(EconomyError::InvalidPlan);
        }
        let mut c = self.clone();
        for (r, input_capacity) in &recipe.inputs {
            let scaled = (input_capacity.scaled() as i128)
                .checked_mul(p.quantity.scaled() as i128)
                .ok_or(EconomyError::Overflow)?;
            let need = (scaled + recipe.output_capacity.scaled() as i128 - 1)
                / (recipe.output_capacity.scaled() as i128);
            let q = Quantity::from_scaled(i64::try_from(need).map_err(|_| EconomyError::Overflow)?)
                .ok_or(EconomyError::Overflow)?;
            c.consume(p.account, *r, q, t)?;
        }
        let z = c
            .balance(p.account, recipe.output)
            .available
            .checked_add(p.quantity)
            .ok_or(EconomyError::Overflow)?;
        c.balance_mut(p.account, recipe.output)?.available = z;
        c.entry(
            t,
            recipe.output,
            p.quantity,
            None,
            Some(p.account),
            &recipe.source,
            "production",
        )?;
        c.validate()?;
        *self = c;
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn make_offer(
        &mut self,
        seller: AccountId,
        buyer: AccountId,
        good: ResourceId,
        amount: Quantity,
        payment: ResourceId,
        price: Quantity,
        expires: Tick,
        t: Tick,
    ) -> Result<OfferId, EconomyError> {
        if seller == buyer {
            return Err(EconomyError::SameAccount);
        }
        self.check_resource(good, amount)?;
        self.check_resource(payment, price)?;
        if t > expires {
            return Err(EconomyError::InvalidState);
        }
        let mut c = self.clone();
        let reservation = c.reserve(seller, good, amount, "trade_goods", t)?;
        let id = OfferId(c.next_offer);
        c.next_offer = c.next_offer.checked_add(1).ok_or(EconomyError::Overflow)?;
        c.offers.insert(
            id,
            TradeOffer {
                id,
                seller,
                buyer,
                good,
                amount,
                payment,
                price,
                expires,
                reservation: Some(reservation),
                completed: false,
                cancelled: false,
                failed: false,
                failure_cause: None,
                shipment: None,
            },
        );
        c.validate()?;
        *self = c;
        Ok(id)
    }
    pub fn accept_offer(&mut self, id: OfferId, t: Tick) -> Result<(), EconomyError> {
        let mut c = self.clone();
        let o = c
            .offers
            .get(&id)
            .cloned()
            .ok_or(EconomyError::InvalidState)?;
        if o.completed || o.cancelled || o.failed || t > o.expires {
            return Err(EconomyError::InvalidState);
        }
        if c.accounts
            .get(&o.seller)
            .ok_or(EconomyError::UnknownAccount)?
            .location
            != c.accounts
                .get(&o.buyer)
                .ok_or(EconomyError::UnknownAccount)?
                .location
        {
            return Err(EconomyError::InvalidLocation);
        }
        let goods = o.reservation.ok_or(EconomyError::InvalidState)?;
        let pay = c.reserve(o.buyer, o.payment, o.price, "trade_payment", t)?;
        c.transfer_reserved(goods, o.buyer, t, "trade_goods")?;
        c.transfer_reserved(pay, o.seller, t, "trade_payment")?;
        let offer = c.offers.get_mut(&id).unwrap();
        offer.completed = true;
        offer.reservation = None;
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn accept_offer_shipped(
        &mut self,
        id: OfferId,
        payment_account: AccountId,
        route: RouteSummary,
        tariff: TariffSettlement,
        t: Tick,
    ) -> Result<ShipmentId, EconomyError> {
        let mut c = self.clone();
        let o = c
            .offers
            .get(&id)
            .cloned()
            .ok_or(EconomyError::InvalidState)?;
        if o.completed || o.cancelled || o.failed || t > o.expires {
            return Err(EconomyError::InvalidState);
        }
        let buyer = c
            .accounts
            .get(&o.buyer)
            .ok_or(EconomyError::UnknownAccount)?;
        let payer = c
            .accounts
            .get(&payment_account)
            .ok_or(EconomyError::UnknownAccount)?;
        let seller = c
            .accounts
            .get(&o.seller)
            .ok_or(EconomyError::UnknownAccount)?;
        if payer.owner != buyer.owner || payer.location != seller.location {
            return Err(EconomyError::InvalidLocation);
        }
        let goods = o.reservation.ok_or(EconomyError::InvalidState)?;
        c.release(goods, t)?;
        {
            let offer = c.offers.get_mut(&id).unwrap();
            offer.completed = true;
            offer.reservation = None;
        }
        let shipment = c.dispatch(o.seller, o.buyer, o.good, o.amount, route, tariff, t)?;
        let pay = c.reserve(payment_account, o.payment, o.price, "trade_payment", t)?;
        c.transfer_reserved(pay, o.seller, t, "trade_payment")?;
        c.offers.get_mut(&id).unwrap().shipment = Some(shipment);
        c.validate()?;
        *self = c;
        Ok(shipment)
    }
    pub fn cancel_offer(&mut self, id: OfferId, t: Tick) -> Result<(), EconomyError> {
        let mut c = self.clone();
        let o = c
            .offers
            .get(&id)
            .cloned()
            .ok_or(EconomyError::InvalidState)?;
        if o.completed || o.cancelled || o.failed {
            return Err(EconomyError::InvalidState);
        }
        if let Some(r) = o.reservation {
            c.release(r, t)?;
        }
        let offer = c.offers.get_mut(&id).unwrap();
        offer.cancelled = true;
        offer.reservation = None;
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn fail_offer(&mut self, id: OfferId, t: Tick, cause: &str) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        let mut c = self.clone();
        let o = c
            .offers
            .get(&id)
            .cloned()
            .ok_or(EconomyError::InvalidState)?;
        if o.completed || o.cancelled || o.failed {
            return Err(EconomyError::InvalidState);
        }
        if let Some(r) = o.reservation {
            c.release(r, t)?;
        }
        let offer = c.offers.get_mut(&id).unwrap();
        offer.failed = true;
        offer.failure_cause = Some(cause.into());
        offer.reservation = None;
        c.validate()?;
        *self = c;
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn create_contract(
        &mut self,
        customer: AccountId,
        provider: AccountId,
        resource: ResourceId,
        payment_resource: ResourceId,
        quantity_per_period: Quantity,
        wage_per_period: Quantity,
        period_ticks: u64,
        created_at: Tick,
    ) -> Result<ContractId, EconomyError> {
        if customer == provider || period_ticks == 0 {
            return Err(EconomyError::InvalidPlan);
        }
        self.accounts
            .get(&customer)
            .ok_or(EconomyError::UnknownAccount)?;
        self.accounts
            .get(&provider)
            .ok_or(EconomyError::UnknownAccount)?;
        if self.accounts[&customer].location != self.accounts[&provider].location {
            return Err(EconomyError::InvalidLocation);
        }
        self.check_transfer_resource(resource, quantity_per_period)?;
        self.check_transfer_resource(payment_resource, wage_per_period)?;
        let mut c = self.clone();
        let reservation_tick = created_at.max(c.last_economy_tick());
        let next_period = (created_at.get() / period_ticks)
            .checked_add(1)
            .ok_or(EconomyError::Overflow)?;
        let goods_reservation = if quantity_per_period == Quantity::ZERO {
            None
        } else {
            Some(c.reserve(
                provider,
                resource,
                quantity_per_period,
                "contract_supply",
                reservation_tick,
            )?)
        };
        let payment_reservation = if wage_per_period == Quantity::ZERO {
            None
        } else {
            Some(c.reserve(
                customer,
                payment_resource,
                wage_per_period,
                "contract_payment",
                reservation_tick,
            )?)
        };
        let id = ContractId(c.next_contract);
        c.next_contract = c
            .next_contract
            .checked_add(1)
            .ok_or(EconomyError::Overflow)?;
        c.contracts.insert(
            id,
            SupplyContract {
                id,
                customer,
                provider,
                resource,
                payment_resource,
                quantity_per_period,
                wage_per_period,
                period_ticks,
                last_paid_period: None,
                arrears: 0,
                shortfalls: vec![],
                late: None,
                goods_reservation,
                payment_reservation,
                next_period,
                active: true,
                suspended: false,
                failed: false,
                failure_cause: None,
                route: None,
                payment_account: None,
                pending_shipment: None,
                capacity_claims: vec![],
            },
        );
        c.contract_events.push(ContractEvent {
            contract: id,
            tick: created_at,
            period: next_period,
            kind: ContractEventKind::Created,
            cause: "contract_created".into(),
        });
        c.validate()?;
        *self = c;
        Ok(id)
    }
    pub fn cancel_contract(&mut self, id: ContractId, t: Tick) -> Result<(), EconomyError> {
        let mut c = self.clone();
        let mut x = c
            .contracts
            .get(&id)
            .cloned()
            .ok_or(EconomyError::InvalidState)?;
        if let Some(shipment) = x.pending_shipment {
            c.cancel_shipment(shipment, t, "contract_cancelled")?;
            x = c
                .contracts
                .get(&id)
                .cloned()
                .ok_or(EconomyError::InvalidState)?;
        }
        if !x.active && !x.suspended {
            return Err(EconomyError::InvalidState);
        }
        if let Some(r) = x.goods_reservation {
            c.release(r, t)?
        }
        if let Some(r) = x.payment_reservation {
            c.release(r, t)?
        }
        let k = c.contracts.get_mut(&id).unwrap();
        k.active = false;
        k.suspended = false;
        k.goods_reservation = None;
        k.payment_reservation = None;
        c.contract_events.push(ContractEvent {
            contract: id,
            tick: t,
            period: x.next_period,
            kind: ContractEventKind::Cancelled,
            cause: "contract_cancelled".into(),
        });
        c.validate()?;
        *self = c;
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn create_remote_contract(
        &mut self,
        customer: AccountId,
        provider: AccountId,
        payment_account: AccountId,
        resource: ResourceId,
        payment_resource: ResourceId,
        quantity_per_period: Quantity,
        wage_per_period: Quantity,
        period_ticks: u64,
        route: RouteSummary,
        created_at: Tick,
    ) -> Result<ContractId, EconomyError> {
        self.create_remote_contract_with_claims(
            customer,
            provider,
            payment_account,
            resource,
            payment_resource,
            quantity_per_period,
            wage_per_period,
            period_ticks,
            route,
            vec![],
            created_at,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn create_remote_contract_with_claims(
        &mut self,
        customer: AccountId,
        provider: AccountId,
        payment_account: AccountId,
        resource: ResourceId,
        payment_resource: ResourceId,
        quantity_per_period: Quantity,
        wage_per_period: Quantity,
        period_ticks: u64,
        route: RouteSummary,
        capacity_claims: Vec<CapacityClaim>,
        created_at: Tick,
    ) -> Result<ContractId, EconomyError> {
        if customer == provider
            || period_ticks == 0
            || quantity_per_period == Quantity::ZERO
            || wage_per_period == Quantity::ZERO
            || route.locations.len() < 2
            || route.duration == 0
            || route.capacity < quantity_per_period
            || route.risk > route.maximum_accepted_risk
            || route.maximum_accepted_risk > 1000
        {
            return Err(EconomyError::InvalidPlan);
        }
        self.check_transfer_resource(resource, quantity_per_period)?;
        self.check_transfer_resource(payment_resource, wage_per_period)?;
        let customer_account = self
            .accounts
            .get(&customer)
            .ok_or(EconomyError::UnknownAccount)?;
        let provider_account = self
            .accounts
            .get(&provider)
            .ok_or(EconomyError::UnknownAccount)?;
        let escrow = self
            .accounts
            .get(&payment_account)
            .ok_or(EconomyError::UnknownAccount)?;
        let origin = provider_account
            .location
            .ok_or(EconomyError::InvalidLocation)?;
        let destination = customer_account
            .location
            .ok_or(EconomyError::InvalidLocation)?;
        if route.locations[0] != origin
            || route.locations.last() != Some(&destination)
            || escrow.location != Some(origin)
            || escrow.owner != customer_account.owner
        {
            return Err(EconomyError::InvalidLocation);
        }
        for claim in &capacity_claims {
            let pool = self
                .capacity_pools
                .get(&claim.pool)
                .ok_or(EconomyError::InvalidState)?;
            if claim.unit_profile != pool.unit_profile
                || claim.normalized_quantity <= Quantity::ZERO
            {
                return Err(EconomyError::InvalidRouteCapacity);
            }
        }
        let mut c = self.clone();
        let next_period = (created_at.get() / period_ticks)
            .checked_add(1)
            .ok_or(EconomyError::Overflow)?;
        let goods = if quantity_per_period == Quantity::ZERO {
            None
        } else {
            Some(c.reserve(
                provider,
                resource,
                quantity_per_period,
                "remote_contract_goods",
                created_at,
            )?)
        };
        let payment = if wage_per_period == Quantity::ZERO {
            None
        } else {
            Some(c.reserve(
                payment_account,
                payment_resource,
                wage_per_period,
                "remote_contract_escrow",
                created_at,
            )?)
        };
        let id = ContractId(c.next_contract);
        c.next_contract = c
            .next_contract
            .checked_add(1)
            .ok_or(EconomyError::Overflow)?;
        c.contracts.insert(
            id,
            SupplyContract {
                id,
                customer,
                provider,
                resource,
                payment_resource,
                quantity_per_period,
                wage_per_period,
                period_ticks,
                last_paid_period: None,
                arrears: 0,
                shortfalls: vec![],
                late: None,
                goods_reservation: goods,
                payment_reservation: payment,
                next_period,
                active: true,
                suspended: false,
                failed: false,
                failure_cause: None,
                route: Some(route),
                payment_account: Some(payment_account),
                pending_shipment: None,
                capacity_claims,
            },
        );
        c.contract_events.push(ContractEvent {
            contract: id,
            tick: created_at,
            period: next_period,
            kind: ContractEventKind::Created,
            cause: "remote_contract_created".into(),
        });
        c.validate()?;
        *self = c;
        Ok(id)
    }
    pub fn dispatch_remote_contract_period(
        &mut self,
        id: ContractId,
        t: Tick,
    ) -> Result<ShipmentId, EconomyError> {
        let mut c = self.clone();
        let x = c
            .contracts
            .get(&id)
            .cloned()
            .ok_or(EconomyError::InvalidState)?;
        let route = x.route.clone().ok_or(EconomyError::InvalidState)?;
        if !x.active {
            return Err(EconomyError::InvalidState);
        }
        let current = t.get() / x.period_ticks;
        if current < x.next_period {
            return Err(EconomyError::InvalidState);
        }
        if c.contract_events
            .iter()
            .filter(|e| e.contract == id)
            .map(|e| e.tick)
            .max()
            .is_some_and(|last| t < last)
        {
            return Err(EconomyError::InvalidState);
        }
        if let Some(shipment) = x.pending_shipment {
            return Ok(shipment);
        }
        let count = current
            .checked_sub(x.next_period)
            .and_then(|n| n.checked_add(1))
            .and_then(|n| n.checked_add(x.arrears))
            .ok_or(EconomyError::Overflow)?;
        let goods = multiply_quantity(x.quantity_per_period, count)?;
        let pay = multiply_quantity(x.wage_per_period, count)?;
        {
            let contract = c.contracts.get_mut(&id).unwrap();
            contract.goods_reservation = None;
            contract.payment_reservation = None;
        }
        if let Some(r) = x.goods_reservation {
            c.release(r, t)?;
        }
        if let Some(r) = x.payment_reservation {
            c.release(r, t)?;
        }
        let goods_res = c.reserve(x.provider, x.resource, goods, "remote_contract_goods", t)?;
        c.release(goods_res, t)?;
        let escrow_res = c.reserve(
            x.payment_account.ok_or(EconomyError::InvalidState)?,
            x.payment_resource,
            pay,
            "remote_contract_escrow",
            t,
        )?;
        let tariff = TariffSettlement {
            payer: x.payment_account.unwrap(),
            recipient: x.payment_account.unwrap(),
            resource: x.payment_resource,
            amount: Quantity::ZERO,
        };
        let claims = x
            .capacity_claims
            .iter()
            .map(|claim| {
                Ok(CapacityClaim {
                    pool: claim.pool,
                    normalized_quantity: multiply_quantity(claim.normalized_quantity, count)?,
                    unit_profile: claim.unit_profile.clone(),
                })
            })
            .collect::<Result<Vec<_>, EconomyError>>()?;
        let shipment = c.dispatch_with_claims(
            x.provider, x.customer, x.resource, goods, route, tariff, claims, t,
        )?;
        c.shipments.get_mut(&shipment).unwrap().contract = Some(id);
        c.shipments.get_mut(&shipment).unwrap().contract_period = Some(x.next_period);
        c.shipments
            .get_mut(&shipment)
            .unwrap()
            .contract_period_count = Some(count);
        c.shipments.get_mut(&shipment).unwrap().escrow_reservation = Some(escrow_res);
        let contract = c.contracts.get_mut(&id).unwrap();
        contract.goods_reservation = None;
        contract.payment_reservation = Some(escrow_res);
        contract.pending_shipment = Some(shipment);
        c.validate()?;
        *self = c;
        Ok(shipment)
    }
    pub fn fail_contract(
        &mut self,
        id: ContractId,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        let mut c = self.clone();
        let mut x = c
            .contracts
            .get(&id)
            .cloned()
            .ok_or(EconomyError::InvalidState)?;
        if let Some(shipment) = x.pending_shipment {
            c.cancel_shipment(shipment, t, cause)?;
            x = c
                .contracts
                .get(&id)
                .cloned()
                .ok_or(EconomyError::InvalidState)?;
        }
        if !x.active && !x.suspended {
            return Err(EconomyError::InvalidState);
        }
        if let Some(r) = x.goods_reservation {
            c.release(r, t)?
        }
        if let Some(r) = x.payment_reservation {
            c.release(r, t)?
        }
        let k = c.contracts.get_mut(&id).unwrap();
        k.active = false;
        k.suspended = false;
        k.failed = true;
        k.goods_reservation = None;
        k.payment_reservation = None;
        k.failure_cause = Some(cause.into());
        c.contract_events.push(ContractEvent {
            contract: id,
            tick: t,
            period: x.next_period,
            kind: ContractEventKind::Failed,
            cause: cause.into(),
        });
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn settle_contract_period(
        &mut self,
        id: ContractId,
        t: Tick,
    ) -> Result<bool, EconomyError> {
        let mut c = self.clone();
        let x = c
            .contracts
            .get(&id)
            .cloned()
            .ok_or(EconomyError::InvalidState)?;
        if x.route.is_some() {
            return Err(EconomyError::InvalidState);
        }
        let period = t.get() / x.period_ticks;
        if c.contract_events
            .iter()
            .filter(|e| e.contract == id)
            .map(|e| e.tick)
            .max()
            .is_some_and(|last| t < last)
        {
            return Err(EconomyError::InvalidState);
        }
        if x.last_paid_period == Some(period) {
            return Ok(false);
        }
        if !x.active {
            return Err(EconomyError::InvalidState);
        }
        if period < x.next_period {
            return Ok(false);
        }
        let elapsed = period
            .checked_sub(x.next_period)
            .and_then(|n| n.checked_add(1))
            .ok_or(EconomyError::Overflow)?;
        let due = elapsed
            .checked_add(x.arrears)
            .ok_or(EconomyError::Overflow)?;
        let has_goods = x.goods_reservation.is_some();
        let has_payment = x.payment_reservation.is_some();
        let more_goods = due
            .checked_sub(u64::from(has_goods))
            .ok_or(EconomyError::InvalidState)?;
        let more_pay = due
            .checked_sub(u64::from(has_payment))
            .ok_or(EconomyError::InvalidState)?;
        let required_goods = if more_goods > 0 && x.quantity_per_period != Quantity::ZERO {
            multiply_quantity(x.quantity_per_period, more_goods)?
        } else {
            Quantity::ZERO
        };
        let required_pay = if more_pay > 0 && x.wage_per_period != Quantity::ZERO {
            multiply_quantity(x.wage_per_period, more_pay)?
        } else {
            Quantity::ZERO
        };
        let provider_short = c.available(x.provider, x.resource) < required_goods;
        let customer_short = c.available(x.customer, x.payment_resource) < required_pay;
        if provider_short || customer_short {
            let k = c.contracts.get_mut(&id).unwrap();
            k.shortfalls.push(Shortfall {
                periods: elapsed,
                side: match (provider_short, customer_short) {
                    (true, true) => ShortSide::Both,
                    (true, false) => ShortSide::Provider,
                    _ => ShortSide::Customer,
                },
                cause: ShortCause::Shortage,
            });
            k.arrears = k
                .arrears
                .checked_add(elapsed)
                .ok_or(EconomyError::Overflow)?;
            k.next_period = period.checked_add(1).ok_or(EconomyError::Overflow)?;
            let limit = x.late.map_or(0, |late| late.missed_limit);
            let at_limit = limit > 0 && k.arrears >= limit;
            if at_limit {
                k.active = false;
                k.failed = true;
                k.failure_cause = Some("missed_periods_limit".into());
                k.goods_reservation = None;
                k.payment_reservation = None;
            }
            c.contract_events.push(ContractEvent {
                contract: id,
                tick: t,
                period,
                kind: ContractEventKind::Arrears,
                cause: "insufficient_resources".into(),
            });
            if at_limit {
                // As many periods missed in a row as the contract allows.
                for r in [x.goods_reservation, x.payment_reservation]
                    .into_iter()
                    .flatten()
                {
                    c.release(r, t)?;
                }
                c.contract_events.push(ContractEvent {
                    contract: id,
                    tick: t,
                    period,
                    kind: ContractEventKind::Failed,
                    cause: "missed_periods_limit".into(),
                });
            }
            c.validate()?;
            *self = c;
            return Ok(false);
        }
        let mut attempt = c.clone();
        let extra_goods = if more_goods > 0 && x.quantity_per_period != Quantity::ZERO {
            Some(attempt.reserve(
                x.provider,
                x.resource,
                multiply_quantity(x.quantity_per_period, more_goods)?,
                "contract_catchup_supply",
                t,
            )?)
        } else {
            None
        };
        let extra_pay = if more_pay > 0 && x.wage_per_period != Quantity::ZERO {
            Some(attempt.reserve(
                x.customer,
                x.payment_resource,
                multiply_quantity(x.wage_per_period, more_pay)?,
                "contract_catchup_payment",
                t,
            )?)
        } else {
            None
        };
        for r in [x.goods_reservation, extra_goods].into_iter().flatten() {
            attempt.transfer_reserved(r, x.customer, t, "contract_supply_delivery")?
        }
        for r in [x.payment_reservation, extra_pay].into_iter().flatten() {
            attempt.transfer_reserved(r, x.provider, t, "contract_wage_payment")?
        }
        {
            let k = attempt.contracts.get_mut(&id).unwrap();
            k.last_paid_period = Some(period);
            k.next_period = period.checked_add(1).ok_or(EconomyError::Overflow)?;
            k.arrears = 0;
            k.shortfalls.clear();
            k.goods_reservation = None;
            k.payment_reservation = None;
        }
        attempt.contract_events.push(ContractEvent {
            contract: id,
            tick: t,
            period,
            kind: ContractEventKind::Settled,
            cause: "contract_period_settled".into(),
        });
        let mut next_goods = if x.quantity_per_period == Quantity::ZERO {
            None
        } else if attempt.available(x.provider, x.resource) >= x.quantity_per_period {
            Some(attempt.reserve(
                x.provider,
                x.resource,
                x.quantity_per_period,
                "contract_supply",
                t,
            )?)
        } else {
            None
        };
        let mut next_pay = if x.wage_per_period == Quantity::ZERO {
            None
        } else if attempt.available(x.customer, x.payment_resource) >= x.wage_per_period {
            Some(attempt.reserve(
                x.customer,
                x.payment_resource,
                x.wage_per_period,
                "contract_payment",
                t,
            )?)
        } else {
            None
        };
        let next_short = (x.quantity_per_period != Quantity::ZERO && next_goods.is_none())
            || (x.wage_per_period != Quantity::ZERO && next_pay.is_none());
        // A contract that declares a limit of missed periods goes on
        // without holds; the next period finds whoever is short.
        let next_failed = next_short && x.late.is_none_or(|late| late.missed_limit == 0);
        if next_short {
            if let Some(r) = next_goods.take() {
                attempt.release(r, t)?;
            }
            if let Some(r) = next_pay.take() {
                attempt.release(r, t)?;
            }
        }
        if next_failed {
            attempt.contract_events.push(ContractEvent {
                contract: id,
                tick: t,
                period: period.checked_add(1).ok_or(EconomyError::Overflow)?,
                kind: ContractEventKind::Failed,
                cause: "next_period_unfunded".into(),
            });
        }
        let k = attempt.contracts.get_mut(&id).unwrap();
        k.goods_reservation = next_goods;
        k.payment_reservation = next_pay;
        if next_failed {
            k.active = false;
            k.failed = true;
            k.failure_cause = Some("next_period_unfunded".into());
        }
        attempt.validate()?;
        *self = attempt;
        Ok(true)
    }
    pub fn suspend_contract(
        &mut self,
        id: ContractId,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        let mut c = self.clone();
        let mut x = c
            .contracts
            .get(&id)
            .cloned()
            .ok_or(EconomyError::InvalidState)?;
        if let Some(shipment) = x.pending_shipment {
            c.cancel_shipment(shipment, t, cause)?;
            x = c
                .contracts
                .get(&id)
                .cloned()
                .ok_or(EconomyError::InvalidState)?;
        }
        if !x.active {
            return Err(EconomyError::InvalidState);
        }
        if let Some(r) = x.goods_reservation {
            c.release(r, t)?
        }
        if let Some(r) = x.payment_reservation {
            c.release(r, t)?
        }
        let k = c.contracts.get_mut(&id).unwrap();
        k.active = false;
        k.suspended = true;
        k.goods_reservation = None;
        k.payment_reservation = None;
        c.contract_events.push(ContractEvent {
            contract: id,
            tick: t,
            period: x.next_period,
            kind: ContractEventKind::Suspended,
            cause: cause.into(),
        });
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn resume_contract(&mut self, id: ContractId, t: Tick) -> Result<(), EconomyError> {
        let mut c = self.clone();
        let x = c
            .contracts
            .get(&id)
            .cloned()
            .ok_or(EconomyError::InvalidState)?;
        if !x.suspended {
            return Err(EconomyError::InvalidState);
        }
        let next = (t.get() / x.period_ticks)
            .checked_add(1)
            .ok_or(EconomyError::Overflow)?
            .max(x.next_period);
        let goods = if x.quantity_per_period == Quantity::ZERO {
            None
        } else {
            Some(c.reserve(
                x.provider,
                x.resource,
                x.quantity_per_period,
                "contract_supply",
                t,
            )?)
        };
        let payment = if x.wage_per_period == Quantity::ZERO {
            None
        } else {
            Some(c.reserve(
                x.payment_account.unwrap_or(x.customer),
                x.payment_resource,
                x.wage_per_period,
                if x.route.is_some() {
                    "remote_contract_escrow"
                } else {
                    "contract_payment"
                },
                t,
            )?)
        };
        let k = c.contracts.get_mut(&id).unwrap();
        k.next_period = next;
        k.active = true;
        k.suspended = false;
        k.goods_reservation = goods;
        k.payment_reservation = payment;
        c.contract_events.push(ContractEvent {
            contract: id,
            tick: t,
            period: next,
            kind: ContractEventKind::Resumed,
            cause: "contract_resumed".into(),
        });
        c.validate()?;
        *self = c;
        Ok(())
    }
    /// Declare the terms the debts of contract `id` are born with.
    pub fn set_contract_late_terms(
        &mut self,
        id: ContractId,
        late: Option<LateTerms>,
    ) -> Result<(), EconomyError> {
        let contract = self
            .contracts
            .get_mut(&id)
            .ok_or(EconomyError::InvalidState)?;
        if !contract.active || late.is_some_and(|late| !late.is_sound()) {
            return Err(EconomyError::InvalidState);
        }
        contract.late = late;
        Ok(())
    }
    pub fn defer_contract_period(
        &mut self,
        id: ContractId,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        self.defer_contract_period_by(id, t, cause, None)
    }
    /// As `defer_contract_period`, recording `side` as the one that put the
    /// periods off. `None` where nobody did: the periods an ending sweeps up.
    pub fn defer_contract_period_by(
        &mut self,
        id: ContractId,
        t: Tick,
        cause: &str,
        side: Option<ShortSide>,
    ) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        let mut c = self.clone();
        let x = c
            .contracts
            .get(&id)
            .cloned()
            .ok_or(EconomyError::InvalidState)?;
        if !x.active {
            return Err(EconomyError::InvalidState);
        }
        let period = t.get() / x.period_ticks;
        if period < x.next_period {
            return Err(EconomyError::InvalidState);
        }
        if let Some(r) = x.goods_reservation {
            c.release(r, t)?
        }
        if let Some(r) = x.payment_reservation {
            c.release(r, t)?
        }
        let elapsed = period
            .checked_sub(x.next_period)
            .and_then(|n| n.checked_add(1))
            .ok_or(EconomyError::Overflow)?;
        let k = c.contracts.get_mut(&id).unwrap();
        k.arrears = k
            .arrears
            .checked_add(elapsed)
            .ok_or(EconomyError::Overflow)?;
        k.next_period = period.checked_add(1).ok_or(EconomyError::Overflow)?;
        k.goods_reservation = None;
        k.payment_reservation = None;
        if let Some(side) = side {
            k.shortfalls.push(Shortfall {
                periods: elapsed,
                side,
                cause: ShortCause::Deferral,
            });
        }
        c.contract_events.push(ContractEvent {
            contract: id,
            tick: t,
            period,
            kind: ContractEventKind::Arrears,
            cause: cause.into(),
        });
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn scarcity_price(
        base: Quantity,
        demand: Quantity,
        supply: Quantity,
    ) -> Result<Quantity, EconomyError> {
        if supply == Quantity::ZERO {
            return Err(EconomyError::NoSupply);
        }
        let n = (base.scaled() as i128)
            .checked_mul(demand.scaled() as i128)
            .ok_or(EconomyError::Overflow)?
            / (supply.scaled() as i128);
        Quantity::from_scaled(i64::try_from(n).map_err(|_| EconomyError::Overflow)?)
            .ok_or(EconomyError::Overflow)
    }
    pub fn dependence_strength(demand: Quantity, supply: Quantity, alternatives: u32) -> u16 {
        if demand == Quantity::ZERO || supply == Quantity::ZERO {
            return 0;
        }
        let raw = ((demand.scaled() as i128 * 1000) / (supply.scaled() as i128)).clamp(0, 1000);
        (raw / (alternatives as i128 + 1)) as u16
    }
    pub fn assess_dependence(
        &self,
        dependent: AccountId,
        supplier: AccountId,
        resource: ResourceId,
        demand: Quantity,
        supply: Quantity,
        alternatives: u32,
    ) -> Result<DependenceAssessment, EconomyError> {
        self.accounts
            .get(&dependent)
            .ok_or(EconomyError::UnknownAccount)?;
        self.accounts
            .get(&supplier)
            .ok_or(EconomyError::UnknownAccount)?;
        self.check_internal_resource(resource, demand)?;
        self.check_internal_resource(resource, supply)?;
        if dependent == supplier {
            return Err(EconomyError::SameAccount);
        }
        let base = Self::dependence_strength(demand, supply, alternatives);
        let trust = self.delivery_trust(supplier, dependent);
        let influence = trust.map_or(base, |v| ((u32::from(base) * u32::from(v)) / 1000) as u16);
        let mut risk = 0u64;
        for exposure in &self.risk_exposures {
            if exposure.affected_accounts.contains(&dependent) {
                risk = risk
                    .checked_add(u64::from(exposure.risk))
                    .ok_or(EconomyError::Overflow)?;
            }
        }
        Ok(DependenceAssessment {
            dependent,
            supplier,
            resource,
            alternatives,
            base_strength: base,
            delivery_trust: trust,
            influence,
            shared_risk_load: risk,
        })
    }
    pub fn operational_capacity(
        demands: &[(Quantity, Quantity)],
        people: u32,
        vehicles: u32,
        facilities: u32,
        schedule_slots: u32,
        access: bool,
        authorized: bool,
    ) -> u32 {
        if !access || !authorized {
            return 0;
        }
        let mut cap = u32::MAX;
        for (available, per_operation) in demands {
            if *per_operation == Quantity::ZERO {
                continue;
            }
            let n = available.scaled() / per_operation.scaled();
            cap = cap.min(n.min(i64::from(u32::MAX)) as u32)
        }
        cap.min(people)
            .min(vehicles)
            .min(facilities)
            .min(schedule_slots)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn dispatch(
        &mut self,
        from: AccountId,
        to: AccountId,
        r: ResourceId,
        q: Quantity,
        route: RouteSummary,
        tariff: TariffSettlement,
        t: Tick,
    ) -> Result<ShipmentId, EconomyError> {
        self.dispatch_with_claims(from, to, r, q, route, tariff, vec![], t)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn dispatch_with_claims(
        &mut self,
        from: AccountId,
        to: AccountId,
        r: ResourceId,
        q: Quantity,
        route: RouteSummary,
        tariff: TariffSettlement,
        capacity_claims: Vec<CapacityClaim>,
        t: Tick,
    ) -> Result<ShipmentId, EconomyError> {
        if from == to {
            return Err(EconomyError::SameAccount);
        }
        self.check_resource(r, q)?;
        self.check_transfer_resource(tariff.resource, tariff.amount)?;
        self.accounts
            .get(&tariff.payer)
            .ok_or(EconomyError::UnknownAccount)?;
        self.accounts
            .get(&tariff.recipient)
            .ok_or(EconomyError::UnknownAccount)?;
        if route.locations.len() < 2 || route.duration == 0 {
            return Err(EconomyError::InvalidRoute);
        }
        if route.capacity < q {
            return Err(EconomyError::InvalidRouteCapacity);
        }
        let active_load = self
            .shipments
            .values()
            .filter(|s| {
                matches!(
                    s.status,
                    ShipmentStatus::InTransit | ShipmentStatus::Blocked | ShipmentStatus::Diverted
                ) && s.route == route.locations
                    && s.resource == r
            })
            .try_fold(0i64, |sum, s| {
                sum.checked_add(s.quantity.scaled())
                    .ok_or(EconomyError::Overflow)
            })?;
        if active_load
            .checked_add(q.scaled())
            .ok_or(EconomyError::Overflow)?
            > route.capacity.scaled()
        {
            return Err(EconomyError::InvalidRouteCapacity);
        }
        if route.risk > route.maximum_accepted_risk
            || route.risk > 1000
            || route.maximum_accepted_risk > 1000
        {
            return Err(EconomyError::ExcessiveRouteRisk);
        }
        for claim in &capacity_claims {
            let pool = self
                .capacity_pools
                .get(&claim.pool)
                .ok_or(EconomyError::InvalidState)?;
            if claim.unit_profile != pool.unit_profile
                || claim.normalized_quantity <= Quantity::ZERO
            {
                return Err(EconomyError::InvalidRouteCapacity);
            }
            let claimed = self
                .shipments
                .values()
                .filter(|s| {
                    matches!(
                        s.status,
                        ShipmentStatus::InTransit
                            | ShipmentStatus::Blocked
                            | ShipmentStatus::Diverted
                    )
                })
                .flat_map(|s| s.capacity_claims.iter())
                .filter(|c| c.pool == claim.pool)
                .try_fold(0i64, |sum, c| {
                    sum.checked_add(c.normalized_quantity.scaled())
                        .ok_or(EconomyError::Overflow)
                })?;
            if claimed
                .checked_add(claim.normalized_quantity.scaled())
                .ok_or(EconomyError::Overflow)?
                > pool.capacity.scaled()
            {
                return Err(EconomyError::InvalidRouteCapacity);
            }
        }
        let mut c = self.clone();
        let end = t
            .checked_add(route.duration)
            .ok_or(EconomyError::Overflow)?;
        let src = c.accounts.get(&from).ok_or(EconomyError::UnknownAccount)?;
        let dest = c.accounts.get(&to).ok_or(EconomyError::UnknownAccount)?;
        if src.location != Some(route.locations[0])
            || dest.location != Some(*route.locations.last().unwrap())
        {
            return Err(EconomyError::InvalidRoute);
        }
        let id = ShipmentId(c.next_shipment);
        c.next_shipment = c
            .next_shipment
            .checked_add(1)
            .ok_or(EconomyError::Overflow)?;
        if tariff.amount != Quantity::ZERO {
            c.transfer_with_cause(
                tariff.payer,
                tariff.recipient,
                tariff.resource,
                tariff.amount,
                t,
                &format!("shipment_tariff:{}:0", id.0),
            )?;
        } else {
            c.accounts
                .get(&tariff.payer)
                .ok_or(EconomyError::UnknownAccount)?;
            c.accounts
                .get(&tariff.recipient)
                .ok_or(EconomyError::UnknownAccount)?;
        }
        let n = c
            .balance(from, r)
            .available
            .checked_sub(q)
            .ok_or(EconomyError::InsufficientAvailable)?;
        c.balance_mut(from, r)?.available = n;
        let z = c
            .balance(from, r)
            .in_transit
            .checked_add(q)
            .ok_or(EconomyError::Overflow)?;
        c.balance_mut(from, r)?.in_transit = z;
        c.shipments.insert(
            id,
            Shipment {
                id,
                from,
                to,
                resource: r,
                quantity: q,
                tariffs: vec![tariff],
                dispatched_at: t,
                arrival_at: end,
                route: route.locations.clone(),
                route_risk: route.risk,
                maximum_accepted_risk: route.maximum_accepted_risk,
                route_capacity: route.capacity,
                capacity_claims,
                contract: None,
                contract_period: None,
                contract_period_count: None,
                escrow_reservation: None,
                status: ShipmentStatus::InTransit,
            },
        );
        let affected_accounts = c
            .accounts
            .values()
            .filter(|a| a.location.is_some_and(|l| route.locations.contains(&l)))
            .map(|a| a.id)
            .collect();
        c.risk_exposures.push(RiskExposure {
            shipment: id,
            affected_accounts,
            risk: route.risk,
            realized_loss: false,
        });
        c.entry(
            t,
            r,
            q,
            Some(from),
            Some(from),
            "shipment_dispatch",
            "dispatch",
        )?;
        c.record_shipment_event(id, t, ShipmentEventKind::Dispatched, "shipment_dispatched")?;
        c.validate()?;
        *self = c;
        Ok(id)
    }
    pub fn arrive(&mut self, id: ShipmentId, t: Tick) -> Result<(), EconomyError> {
        let mut c = self.clone();
        let s = c
            .shipments
            .get(&id)
            .cloned()
            .ok_or(EconomyError::UnknownShipment)?;
        if s.status == ShipmentStatus::Delivered {
            if c.last_shipment_tick(id).is_some_and(|last| t < last) {
                return Err(EconomyError::InvalidState);
            }
            return Ok(());
        }
        if s.status != ShipmentStatus::InTransit
            || t < s.arrival_at
            || c.last_shipment_tick(id).is_some_and(|last| t < last)
        {
            return Err(EconomyError::InvalidState);
        }
        let z = c
            .balance(s.to, s.resource)
            .available
            .checked_add(s.quantity)
            .ok_or(EconomyError::Overflow)?;
        let b = c
            .balance(s.from, s.resource)
            .in_transit
            .checked_sub(s.quantity)
            .ok_or(EconomyError::InvalidState)?;
        c.balance_mut(s.from, s.resource)?.in_transit = b;
        c.balance_mut(s.to, s.resource)?.available = z;
        c.shipments.get_mut(&id).unwrap().status = ShipmentStatus::Delivered;
        c.record_delivery(s.from, s.to, true)?;
        c.record_shipment_event(id, t, ShipmentEventKind::Arrived, "shipment_arrived")?;
        c.entry(
            t,
            s.resource,
            s.quantity,
            Some(s.from),
            Some(s.to),
            "shipment_arrival",
            "arrival",
        )?;
        if let (Some(contract_id), Some(_), Some(_), Some(escrow)) = (
            s.contract,
            s.contract_period,
            s.contract_period_count,
            s.escrow_reservation,
        ) {
            c.transfer_reserved(escrow, s.from, t, "remote_contract_payment")?;
            let contract = c
                .contracts
                .get_mut(&contract_id)
                .ok_or(EconomyError::InvalidState)?;
            let next = s
                .dispatched_at
                .get()
                .checked_div(contract.period_ticks)
                .and_then(|period| period.checked_add(1))
                .ok_or(EconomyError::Overflow)?;
            contract.pending_shipment = None;
            contract.payment_reservation = None;
            contract.next_period = next;
            contract.arrears = 0;
            contract.shortfalls.clear();
            contract.last_paid_period = Some(next - 1);
            c.contract_events.push(ContractEvent {
                contract: contract_id,
                tick: t,
                period: next - 1,
                kind: ContractEventKind::Settled,
                cause: "remote_delivery_settled".into(),
            });
        }
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn block_shipment(
        &mut self,
        id: ShipmentId,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        let mut c = self.clone();
        let last_tick = c.last_shipment_tick(id);
        let s = c
            .shipments
            .get_mut(&id)
            .ok_or(EconomyError::UnknownShipment)?;
        if s.status != ShipmentStatus::InTransit || last_tick.is_some_and(|last| t < last) {
            return Err(EconomyError::InvalidState);
        }
        s.status = ShipmentStatus::Blocked;
        c.record_shipment_event(id, t, ShipmentEventKind::Blocked, cause)?;
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn delay_shipment(
        &mut self,
        id: ShipmentId,
        new_arrival: Tick,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        let mut c = self.clone();
        let last_tick = c.last_shipment_tick(id);
        let s = c
            .shipments
            .get_mut(&id)
            .ok_or(EconomyError::UnknownShipment)?;
        if !matches!(
            s.status,
            ShipmentStatus::InTransit | ShipmentStatus::Blocked
        ) || new_arrival <= s.arrival_at
            || new_arrival <= t
            || t < s.dispatched_at
            || last_tick.is_some_and(|last| t < last)
        {
            return Err(EconomyError::InvalidState);
        }
        s.arrival_at = new_arrival;
        s.status = ShipmentStatus::InTransit;
        c.record_shipment_event(id, t, ShipmentEventKind::Delayed, cause)?;
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn divert_shipment(
        &mut self,
        id: ShipmentId,
        to: AccountId,
        route: RouteSummary,
        tariff: TariffSettlement,
        tick: Tick,
    ) -> Result<(), EconomyError> {
        self.divert_shipment_with_claims(id, to, route, tariff, vec![], tick)
    }
    pub fn divert_shipment_with_claims(
        &mut self,
        id: ShipmentId,
        to: AccountId,
        route: RouteSummary,
        tariff: TariffSettlement,
        capacity_claims: Vec<CapacityClaim>,
        tick: Tick,
    ) -> Result<(), EconomyError> {
        let mut c = self.clone();
        let old = c
            .shipments
            .get(&id)
            .cloned()
            .ok_or(EconomyError::UnknownShipment)?;
        if old.contract.is_some() {
            return Err(EconomyError::InvalidState);
        }
        if !matches!(
            old.status,
            ShipmentStatus::InTransit | ShipmentStatus::Blocked
        ) || route.locations.len() < 2
            || route.duration == 0
            || tick < old.dispatched_at
            || !old.route.contains(&route.locations[0])
            || c.last_shipment_tick(id).is_some_and(|last| tick < last)
        {
            return Err(EconomyError::InvalidRoute);
        }
        let dest = c.accounts.get(&to).ok_or(EconomyError::UnknownAccount)?;
        if dest.location != route.locations.last().copied() {
            return Err(EconomyError::InvalidRoute);
        }
        if route.capacity < old.quantity {
            return Err(EconomyError::InvalidRouteCapacity);
        }
        if route.risk > route.maximum_accepted_risk
            || route.risk > 1000
            || route.maximum_accepted_risk > 1000
        {
            return Err(EconomyError::ExcessiveRouteRisk);
        }
        c.check_transfer_resource(tariff.resource, tariff.amount)?;
        c.accounts
            .get(&tariff.payer)
            .ok_or(EconomyError::UnknownAccount)?;
        c.accounts
            .get(&tariff.recipient)
            .ok_or(EconomyError::UnknownAccount)?;
        if tariff.amount != Quantity::ZERO {
            c.transfer_with_cause(
                tariff.payer,
                tariff.recipient,
                tariff.resource,
                tariff.amount,
                tick,
                &format!("shipment_tariff:{}:{}", id.0, old.tariffs.len()),
            )?;
        }
        let new_arrival = tick
            .checked_add(route.duration)
            .ok_or(EconomyError::Overflow)?;
        let s = c.shipments.get_mut(&id).unwrap();
        s.to = to;
        s.route = route.locations.clone();
        s.arrival_at = new_arrival;
        s.route_capacity = route.capacity;
        s.route_risk = route.risk;
        s.maximum_accepted_risk = route.maximum_accepted_risk;
        s.capacity_claims = capacity_claims;
        s.tariffs.push(tariff);
        s.status = ShipmentStatus::Diverted;
        let affected_accounts = c
            .accounts
            .values()
            .filter(|a| a.location.is_some_and(|l| route.locations.contains(&l)))
            .map(|a| a.id)
            .collect();
        c.risk_exposures.push(RiskExposure {
            shipment: id,
            affected_accounts,
            risk: route.risk,
            realized_loss: false,
        });
        c.record_shipment_event(id, tick, ShipmentEventKind::Diverted, "shipment_diverted")?;
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn resume_diverted(
        &mut self,
        id: ShipmentId,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        let mut c = self.clone();
        let last_tick = c.last_shipment_tick(id);
        let s = c
            .shipments
            .get_mut(&id)
            .ok_or(EconomyError::UnknownShipment)?;
        if s.status != ShipmentStatus::Diverted || last_tick.is_some_and(|last| t < last) {
            return Err(EconomyError::InvalidState);
        }
        s.status = ShipmentStatus::InTransit;
        c.record_shipment_event(id, t, ShipmentEventKind::Resumed, cause)?;
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn cancel_shipment(
        &mut self,
        id: ShipmentId,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        let mut c = self.clone();
        let s = c
            .shipments
            .get(&id)
            .cloned()
            .ok_or(EconomyError::UnknownShipment)?;
        if !matches!(
            s.status,
            ShipmentStatus::InTransit | ShipmentStatus::Blocked | ShipmentStatus::Diverted
        ) || t < s.dispatched_at
            || c.last_shipment_tick(id).is_some_and(|last| t < last)
        {
            return Err(EconomyError::InvalidState);
        }
        let transit = c
            .balance(s.from, s.resource)
            .in_transit
            .checked_sub(s.quantity)
            .ok_or(EconomyError::InvalidState)?;
        let available = c
            .balance(s.from, s.resource)
            .available
            .checked_add(s.quantity)
            .ok_or(EconomyError::Overflow)?;
        c.balance_mut(s.from, s.resource)?.in_transit = transit;
        c.balance_mut(s.from, s.resource)?.available = available;
        c.shipments.get_mut(&id).unwrap().status = ShipmentStatus::Cancelled;
        c.entry(
            t,
            s.resource,
            s.quantity,
            Some(s.from),
            Some(s.from),
            cause,
            "shipment_cancel",
        )?;
        c.record_shipment_event(id, t, ShipmentEventKind::Cancelled, cause)?;
        c.record_remote_failure(&s, t, cause, false)?;
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn lose_shipment(
        &mut self,
        id: ShipmentId,
        t: Tick,
        cause: &str,
    ) -> Result<(), EconomyError> {
        let mut c = self.clone();
        let s = c
            .shipments
            .get(&id)
            .cloned()
            .ok_or(EconomyError::UnknownShipment)?;
        if !matches!(
            s.status,
            ShipmentStatus::InTransit | ShipmentStatus::Blocked | ShipmentStatus::Diverted
        ) || t < s.dispatched_at
            || c.last_shipment_tick(id).is_some_and(|last| t < last)
        {
            return Err(EconomyError::InvalidState);
        }
        let left = c
            .balance(s.from, s.resource)
            .in_transit
            .checked_sub(s.quantity)
            .ok_or(EconomyError::InvalidState)?;
        c.balance_mut(s.from, s.resource)?.in_transit = left;
        c.shipments.get_mut(&id).unwrap().status = ShipmentStatus::Lost;
        c.record_delivery(s.from, s.to, false)?;
        for exposure in c.risk_exposures.iter_mut().filter(|x| x.shipment == id) {
            exposure.realized_loss = true;
        }
        c.entry(t, s.resource, s.quantity, Some(s.from), None, cause, "loss")?;
        c.record_shipment_event(id, t, ShipmentEventKind::Lost, cause)?;
        c.record_remote_failure(&s, t, cause, true)?;
        c.validate()?;
        *self = c;
        Ok(())
    }
    fn record_delivery(
        &mut self,
        provider: AccountId,
        customer: AccountId,
        success: bool,
    ) -> Result<(), EconomyError> {
        let i = if let Some(i) = self
            .delivery_trust
            .iter()
            .position(|x| x.provider == provider && x.customer == customer)
        {
            i
        } else {
            self.delivery_trust.push(DeliveryTrust {
                provider,
                customer,
                successful: 0,
                failed: 0,
                score: 500,
            });
            self.delivery_trust.len() - 1
        };
        let x = &mut self.delivery_trust[i];
        if success {
            x.successful = x.successful.checked_add(1).ok_or(EconomyError::Overflow)?
        } else {
            x.failed = x.failed.checked_add(1).ok_or(EconomyError::Overflow)?
        }
        let total = x
            .successful
            .checked_add(x.failed)
            .ok_or(EconomyError::Overflow)?;
        x.score = ((x.successful as u128 * 1000) / total as u128) as u16;
        Ok(())
    }
    fn record_shipment_event(
        &mut self,
        shipment: ShipmentId,
        tick: Tick,
        kind: ShipmentEventKind,
        cause: &str,
    ) -> Result<(), EconomyError> {
        if cause.trim().is_empty() {
            return Err(EconomyError::InvalidReason);
        }
        let id = ShipmentEventId(self.next_shipment_event);
        self.next_shipment_event = self
            .next_shipment_event
            .checked_add(1)
            .ok_or(EconomyError::Overflow)?;
        self.shipment_events.push(ShipmentEvent {
            id,
            shipment,
            tick,
            kind,
            cause: cause.into(),
        });
        Ok(())
    }
    fn last_shipment_tick(&self, id: ShipmentId) -> Option<Tick> {
        self.shipment_events
            .iter()
            .filter(|e| e.shipment == id)
            .map(|e| e.tick)
            .max()
    }
    fn record_remote_failure(
        &mut self,
        s: &Shipment,
        t: Tick,
        cause: &str,
        lost: bool,
    ) -> Result<(), EconomyError> {
        let (Some(contract_id), Some(start), Some(count), Some(escrow)) = (
            s.contract,
            s.contract_period,
            s.contract_period_count,
            s.escrow_reservation,
        ) else {
            return Ok(());
        };
        self.release(escrow, t)?;
        let contract = self
            .contracts
            .get_mut(&contract_id)
            .ok_or(EconomyError::InvalidState)?;
        contract.pending_shipment = None;
        contract.payment_reservation = None;
        contract.next_period = s
            .dispatched_at
            .get()
            .checked_div(contract.period_ticks)
            .and_then(|period| period.checked_add(1))
            .ok_or(EconomyError::Overflow)?;
        contract.arrears = count;
        // A lost shipment carried every period it covered: the provider
        // failed to deliver them all. A recalled one leaves the record as
        // it was.
        if lost {
            contract.shortfalls = vec![Shortfall {
                periods: count,
                side: ShortSide::Provider,
                cause: ShortCause::LostShipment,
            }];
        }
        self.contract_events.push(ContractEvent {
            contract: contract_id,
            tick: t,
            period: start,
            kind: ContractEventKind::Arrears,
            cause: cause.into(),
        });
        Ok(())
    }
    pub fn delivery_trust(&self, provider: AccountId, customer: AccountId) -> Option<u16> {
        self.delivery_trust
            .iter()
            .find(|x| x.provider == provider && x.customer == customer)
            .map(|x| x.score)
    }
}

#[cfg(test)]
mod ledger_reconcile_work_tests {
    use super::*;

    #[test]
    fn reconciliation_visits_each_account_total_key_once() {
        let mut catalogue = Catalogue::new(Catalogue::SCHEMA_VERSION);
        for resource in 1..=4 {
            let mut definition = crate::resources::ResourceDefinition::stock(
                ResourceId(resource),
                format!("r{resource}"),
                "test",
                "unit",
            );
            definition.transferable = true;
            catalogue.insert(definition).unwrap();
        }
        let mut economy = Economy::new(catalogue);
        let account_count = 8usize;
        let resource_count = 4usize;
        for n in 0..account_count {
            let account = economy
                .create_account(AccountOwner::Person(PersonId(n as u64 + 1)), None)
                .unwrap();
            for resource in 1..=resource_count as u64 {
                economy
                    .initialize(
                        account,
                        ResourceId(resource),
                        Quantity::from_scaled(1_000).unwrap(),
                        "seed",
                    )
                    .unwrap();
            }
        }
        let total_keys = account_count * resource_count;
        ACCOUNT_TOTAL_KEYS_VISITED.with(|visited| visited.set(0));
        economy.validate().unwrap();
        let visited = ACCOUNT_TOTAL_KEYS_VISITED.with(std::cell::Cell::get);
        assert_eq!(
            visited, total_keys,
            "reconciling {account_count} accounts over {total_keys} total keys \
             must visit each total key once, not once per account"
        );
    }
}
