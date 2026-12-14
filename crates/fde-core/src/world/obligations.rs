//! The obligations ledger: a receipted record of who owes whom.
//!
//! Recording, defaulting or forgiving a debt authorizes nothing and moves no
//! balance; only a payment does, as a real ledger transfer claimed by exactly
//! one receipt. Core treats every kind of obligation alike and validates
//! invariants only: who may bind, pay, declare default or forgive is decided
//! here by account ownership, while when and why belong to the host. Stored
//! figures are never trusted: validation re-derives them from terms and
//! receipts.

use std::collections::{BTreeMap, BTreeSet};

use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::{ensure, max_ownership_sequence, well_formed};
use super::split::AvailableSweep;
use super::{World, WorldError};
use crate::economy::{
    AccountId, AccountOwner, ContractId, LateTerms, LedgerId, LedgerMovement, PenaltyDue,
    ShortCause, ShortSide, Shortfall,
};
use crate::justice::{Competency, OrderAction};
use crate::people::{IntentId, LegalStatus, LifeState};

const PPM: i128 = 1_000_000;
/// Source of an obligation created by a deferred wage. Reserved to core.
const ACTION_SOURCE: &str = "core.action";
const ACTION_PREFIX: &str = "action:";
/// The debts an ended supply contract leaves, made by core itself.
const CONTRACT_SOURCE: &str = "core.contract";
const CONTRACT_PREFIX: &str = "contract-arrears:";

/// A source or input id only core may use.
fn reserved(source: &str, input_id: &str) -> bool {
    source == ACTION_SOURCE
        || source == CONTRACT_SOURCE
        || input_id.starts_with(ACTION_PREFIX)
        || input_id.starts_with(CONTRACT_PREFIX)
}
const DEFERRED_WAGE_CAUSE: &str = "deferred_wage";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ObligationId(pub u64);

/// A label for policy and reporting. Core treats every kind identically.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationKind {
    Wage,
    Loan,
    Tax,
    Supply,
    Other,
}

/// Simple late interest: `rate_ppm` of the outstanding principal for each whole
/// `period_ticks` elapsed after the due tick, never compounded, rounded down to
/// the resource's precision.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterestRule {
    pub rate_ppm: u32,
    pub period_ticks: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationTerms {
    pub kind: ObligationKind,
    pub debtor: AccountId,
    pub creditor: AccountId,
    pub resource: ResourceId,
    pub principal: Quantity,
    pub due_at: Tick,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interest: Option<InterestRule>,
    /// The account whose published price level the debt follows. Prices raise
    /// what is owed and never shrink it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<AccountId>,
    /// What being late costs beyond the interest rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrears: Option<ArrearsTerms>,
    pub cause: String,
}

/// A debt's own terms for being late, fixed when it is made.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArrearsTerms {
    /// Ticks after the due tick before the late fee is charged and default
    /// can be declared. Interest runs from the due tick regardless.
    #[serde(default, skip_serializing_if = "is_zero_ticks")]
    pub grace_ticks: u64,
    /// Added once to the interest owed when the grace ends.
    #[serde(default, skip_serializing_if = "is_zero_quantity")]
    pub late_fee: Quantity,
    /// Each period's interest is charged on the principal and the interest
    /// and fee already owed, not on the principal alone.
    #[serde(default, skip_serializing_if = "is_false")]
    pub compound: bool,
}

fn is_zero_ticks(value: &u64) -> bool {
    *value == 0
}

fn is_zero_count(value: &u32) -> bool {
    *value == 0
}

fn is_zero_quantity(value: &Quantity) -> bool {
    *value == Quantity::ZERO
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// The highest price level an account may publish, in percent.
pub const MAX_PRICE_LEVEL: u32 = 1_000_000;

/// The owner of `account` publishes its price level for `resource`, in
/// percent of a base of its own choosing. It is in force from the next tick.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriceLevelInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub by: AccountOwner,
    pub account: AccountId,
    pub resource: ResourceId,
    pub percent: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriceLevelRecord {
    pub sequence: u64,
    pub input: PriceLevelInput,
    pub tick: Tick,
    pub ownership_sequence: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationStatus {
    Open,
    /// Declared late by the creditor. Still owed, still accruing, still payable.
    Defaulted,
    Settled,
    WrittenOff,
}

impl ObligationStatus {
    fn closed(self) -> bool {
        matches!(self, Self::Settled | Self::WrittenOff)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Obligation {
    pub id: ObligationId,
    pub terms: ObligationTerms,
    /// Owners when the debt was created. The debt follows its accounts.
    pub debtor_owner: AccountOwner,
    pub creditor_owner: AccountOwner,
    pub created_at: Tick,
    pub status: ObligationStatus,
    pub principal_outstanding: Quantity,
    pub interest_outstanding: Quantity,
    /// Whole interest periods already added to `interest_outstanding`.
    pub periods_accrued: u64,
    /// The level in force when an indexed debt was created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_base: Option<u32>,
    /// The late fee has been added to `interest_outstanding`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub fee_charged: bool,
    /// The servitude the debtor is in for this debt. While it stands the
    /// debt does not grow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub servitude: Option<Servitude>,
    /// Relatives of the debtor the creditor holds over this debt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hostages: Vec<Hostage>,
    /// Ticks of servitude already left behind, never charged as late.
    #[serde(default, skip_serializing_if = "is_zero_ticks")]
    pub frozen_ticks: u64,
    /// Terms of servitude served for this debt that left it owed.
    #[serde(default, skip_serializing_if = "is_zero_count")]
    pub terms_served: u32,
    /// The missed contract periods this debt stands for. Paid in full, it
    /// revives the exchange: the other side then owes its half of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract: Option<ContractShortfall>,
}

/// One recorded shortfall of an ended supply contract, by its position.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ContractShortfall {
    pub contract: ContractId,
    pub index: u32,
}

/// What comes back when a contract debt is made good is named after it.
const RETURN_SUFFIX: &str = ":return";
/// The penalty for a recorded shortfall is named after it, and the penalty
/// for failing the contract after the contract. Neither stands for goods or
/// pay, so paying one brings nothing back.
const PENALTY_SUFFIX: &str = ":penalty";
const FAILURE_SUFFIX: &str = ":failure";
/// A penalty charged at the moment of the fault names the contract command
/// that recorded it and the row.
const FAULT_INFIX: &str = ":fault:";

/// The shortfall a debt made by a contract's ending stands for.
fn contract_origin(input: &ObligationInput) -> Option<ContractShortfall> {
    if input.source != CONTRACT_SOURCE {
        return None;
    }
    let (contract, index) = input
        .input_id
        .strip_prefix(CONTRACT_PREFIX)?
        .split_once(':')?;
    Some(ContractShortfall {
        contract: ContractId(contract.parse().ok()?),
        index: index.parse().ok()?,
    })
}

/// What is owed at a tick, including interest not yet added to the record
/// and, for an indexed debt, the principal at the level in force.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ObligationOwed {
    pub principal: Quantity,
    pub interest: Quantity,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ObligationCommand {
    /// The debtor binds itself. `by` must own the debtor account.
    Create {
        by: AccountOwner,
        terms: ObligationTerms,
    },
    /// The authority binds the debtor to a tax. `by` must own the creditor
    /// account and the declared issuer account of the resource: the creditor
    /// is the issuer itself or another account of the same owner, because
    /// only accounts at one site can pay each other.
    Impose {
        by: AccountOwner,
        terms: ObligationTerms,
    },
    /// Pays `min(amount, owed)`, interest first. `by` must own the debtor account.
    Pay {
        by: AccountOwner,
        obligation: ObligationId,
        amount: Quantity,
    },
    /// The executor of a standing seizure order against the debtor pays
    /// `min(amount, owed)` of a debt past its grace from the debtor's account,
    /// as far as it holds more than `protected`. The debtor does not consent.
    Garnish {
        executor: OrganizationId,
        order: u64,
        obligation: ObligationId,
        amount: Quantity,
        protected: Quantity,
    },
    /// Under the same kind of order, the executor moves `min(amount, held)`
    /// of the debtor's `good` from `from` into its own `custody` account. The
    /// debt itself is paid only by money.
    Seize {
        executor: OrganizationId,
        order: u64,
        obligation: ObligationId,
        from: AccountId,
        custody: AccountId,
        good: ResourceId,
        amount: Quantity,
    },
    /// The executor pays `min(amount, owed, held)` of the debt from its
    /// `custody` account: what the sale of seized goods brought.
    Remit {
        executor: OrganizationId,
        order: u64,
        obligation: ObligationId,
        custody: AccountId,
        amount: Quantity,
    },
    /// Force without legal authority: the creditor's owner takes
    /// `min(amount, owed, available - protected)` of a late debt from the
    /// debtor's account, with no order. What is taken pays the debt, and the
    /// taking is recorded as an offence. `hand` is the person who does it:
    /// the creditor in person, or a living, free member of the creditor
    /// organization.
    /// With `from`, the money comes from that account instead: one owned by
    /// a living member of the debtor's household, who is then the victim.
    Take {
        taker: AccountOwner,
        hand: PersonId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<AccountId>,
        obligation: ObligationId,
        amount: Quantity,
        protected: Quantity,
    },
    /// Violence without legal authority: the creditor's `hand` injures the
    /// debtor of a late debt. Nothing is paid and nothing moves; the debtor
    /// is injured at `severity` (1..=100) for `heal_ticks`, and the act is
    /// recorded as an offence.
    /// With `victim`, a living member of the debtor's household is injured
    /// in the debtor's place.
    Harm {
        taker: AccountOwner,
        hand: PersonId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        victim: Option<PersonId>,
        obligation: ObligationId,
        severity: u16,
        heal_ticks: u64,
    },
    /// A killing without legal authority: the creditor's `hand` kills the
    /// debtor of a late debt, or with `victim` a living member of the
    /// debtor's household. Nothing moves and the debt is untouched. Recorded
    /// as an offence.
    Slay {
        taker: AccountOwner,
        hand: PersonId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        victim: Option<PersonId>,
        obligation: ObligationId,
    },
    /// Debt bondage without legal authority: the creditor's `hand` binds the
    /// debtor of a late debt to work for the organization that owns the
    /// `employer` account. Nothing moves. While the debt is open the bound
    /// person takes no other paid work and cannot travel. Recorded as an
    /// offence.
    Bind {
        taker: AccountOwner,
        hand: PersonId,
        obligation: ObligationId,
        employer: AccountId,
    },
    /// A hostage, without legal authority: the creditor's `hand` takes a
    /// living member of the household of the debtor of a late debt and holds
    /// them. Nothing moves and the debt is untouched. The hostage does not
    /// work or travel, and is free once the debt is closed, the creditor is
    /// gone, or a court frees them. Recorded as an offence.
    Abduct {
        taker: AccountOwner,
        hand: PersonId,
        victim: PersonId,
        obligation: ObligationId,
    },
    /// A hostage is freed under a protection order naming them, by an
    /// `executor` with the authority to execute orders. The debt stands.
    Free {
        executor: OrganizationId,
        order: u64,
        obligation: ObligationId,
        victim: PersonId,
    },
    /// The holder puts a hostage held over the debt to work for the
    /// organization that owns the `employer` account, with no order: the
    /// bondage of the hostage, a second offence. The debt keeps growing.
    Press {
        taker: AccountOwner,
        hand: PersonId,
        victim: PersonId,
        obligation: ObligationId,
        employer: AccountId,
    },
    /// Forced servitude of a hostage for the relative's debt, under a
    /// court's servitude order naming the hostage, carried out by an
    /// `executor` with the authority to execute orders.
    SentenceKin {
        executor: OrganizationId,
        order: u64,
        obligation: ObligationId,
        servant: PersonId,
        employer: AccountId,
        term_ticks: u64,
        /// While it lasts the debt is owed at the price level it was
        /// entered at.
        #[serde(default, skip_serializing_if = "is_false")]
        index_frozen: bool,
    },
    /// Under the servitude order a hostage serves by, the executor takes
    /// what an account of the servant holds above `protected`.
    GarnishServant {
        executor: OrganizationId,
        order: u64,
        obligation: ObligationId,
        from: AccountId,
        amount: Quantity,
        protected: Quantity,
    },
    /// A hostage held over the debt offers to work it off for the
    /// organization that owns the `employer` account, on the `terms` they
    /// are given. Their own act and no offence. While they serve they are
    /// not merely held; the debtor owes them nothing for it.
    Offer {
        by: AccountOwner,
        obligation: ObligationId,
        employer: AccountId,
        terms: OfferTerms,
        /// While it lasts the debt is owed at the price level it was
        /// entered at.
        #[serde(default, skip_serializing_if = "is_false")]
        index_frozen: bool,
    },
    /// The debtor pays `min(amount, owed)` from another account of its own:
    /// goods or money it brought to the creditor's site, since only accounts
    /// at one site can pay each other. `by` must own both the debtor
    /// account and `from`.
    Deliver {
        by: AccountOwner,
        from: AccountId,
        obligation: ObligationId,
        amount: Quantity,
    },
    /// Whoever serves in the debtor's place pays the debt from an account
    /// of their own.
    Contribute {
        by: AccountOwner,
        from: AccountId,
        obligation: ObligationId,
        amount: Quantity,
    },
    /// Voluntary servitude: the debtor binds themself to work for the
    /// organization that owns the `employer` account, for `term_ticks`. No
    /// offence. While it stands the debt does not grow, and the debtor takes
    /// no other paid work and does not travel.
    Indenture {
        by: AccountOwner,
        obligation: ObligationId,
        employer: AccountId,
        term_ticks: u64,
        /// While it lasts the debt is owed at the price level it was
        /// entered at.
        #[serde(default, skip_serializing_if = "is_false")]
        index_frozen: bool,
    },
    /// The debtor walks out of a voluntary servitude. The debt grows again
    /// from here; the time served is never charged.
    Leave {
        by: AccountOwner,
        obligation: ObligationId,
    },
    /// Forced servitude under a court's servitude order naming the debtor of
    /// a late debt, carried out by an `executor` with the authority to
    /// execute orders. The servant cannot leave; the same order lets the
    /// executor garnish what the servant holds.
    Sentence {
        executor: OrganizationId,
        order: u64,
        obligation: ObligationId,
        employer: AccountId,
        term_ticks: u64,
        /// While it lasts the debt is owed at the price level it was
        /// entered at.
        #[serde(default, skip_serializing_if = "is_false")]
        index_frozen: bool,
    },
    /// Whoever serves under a court's order walks out. They are out of the
    /// order's reach, the debt grows again and the term stops running
    /// until they are brought back.
    Flee {
        by: AccountOwner,
        obligation: ObligationId,
    },
    /// An executor brings a fugitive back under the servitude order they
    /// fled, to serve what was left of the term.
    Recapture {
        executor: OrganizationId,
        order: u64,
        obligation: ObligationId,
    },
    /// The term of a servitude is served: what is left of the debt is
    /// written off. Anybody may ask.
    Discharge { obligation: ObligationId },
    /// The term of a servitude is served and the creditor writes nothing
    /// off: the servant goes, still owing.
    Expire {
        by: AccountOwner,
        obligation: ObligationId,
    },
    /// The creditor declares a late debt in default.
    Default {
        by: AccountOwner,
        obligation: ObligationId,
    },
    /// The creditor forgives what is owed.
    WriteOff {
        by: AccountOwner,
        obligation: ObligationId,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub command: ObligationCommand,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ObligationOutcome {
    Created,
    /// The debtor was injured; nothing was paid.
    Harmed,
    /// The debtor was bound to an employer; nothing was paid.
    Bound,
    /// The debtor or a relative was killed; nothing was paid.
    Slain,
    /// A relative of the debtor was taken hostage; nothing was paid.
    Abducted,
    /// A hostage was freed under an order.
    Freed,
    /// A hostage began to work off the debt they are held over.
    Offered,
    /// A hostage was put to work by the holder; nothing was paid.
    Pressed,
    /// The debtor entered servitude by their own act.
    Indentured,
    /// The debtor left a voluntary servitude.
    Left,
    Fled,
    Recaptured,
    /// A court's servitude order was carried out.
    Sentenced,
    Paid {
        principal: Quantity,
        interest: Quantity,
    },
    /// The debtor could not cover the payment; nothing moved.
    Short {
        available: Quantity,
    },
    /// Goods moved into custody; the debt is unchanged.
    Seized {
        amount: Quantity,
    },
    Defaulted,
    /// A served term ended with the debt still owed.
    Expired,
    WrittenOff {
        principal: Quantity,
        interest: Quantity,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationReceipt {
    pub sequence: u64,
    pub input: ObligationInput,
    pub tick: Tick,
    pub obligation: ObligationId,
    pub outcome: ObligationOutcome,
    /// The one transfer row of a payment or seizure; empty otherwise.
    pub ledger_ids: Vec<LedgerId>,
    pub ledger_before: u64,
    pub ownership_sequence: u64,
    /// The authority history position a garnishment was authorized at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authority_sequence: Option<u64>,
}

/// Terms on which an employer account may leave a wage unpaid: the wage
/// becomes a `wage` obligation due `due_after_ticks` after the work settles.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WageDeferral {
    pub due_after_ticks: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interest: Option<InterestRule>,
}

/// Declares (`terms`) or withdraws (`None`) wage deferral for one payer
/// account. `by` must own the account.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WageDeferralInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub by: AccountOwner,
    pub account: AccountId,
    pub terms: Option<WageDeferral>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WageDeferralRecord {
    pub sequence: u64,
    pub input: WageDeferralInput,
    pub tick: Tick,
    pub ownership_sequence: u64,
}

/// How much paid work a payer account will still commit to: at most
/// `payouts` wages totalling at most `amount`, counted over work started at or
/// after the tick of the declaration. How it is computed is host policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WageAllowance {
    pub amount: Quantity,
    pub payouts: u32,
}

/// Declares (`terms`) or lifts (`None`) the wage allowance of one payer
/// account in one resource. A new declaration replaces the previous one.
/// `by` must own the account.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WageAllowanceInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub by: AccountOwner,
    pub account: AccountId,
    pub resource: ResourceId,
    pub terms: Option<WageAllowance>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WageAllowanceRecord {
    pub sequence: u64,
    pub input: WageAllowanceInput,
    pub tick: Tick,
    pub ownership_sequence: u64,
    /// Wages paid in cash for work started since `tick`, while this record
    /// was the one in force.
    pub used_amount: Quantity,
    pub used_payouts: u32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ObligationStore {
    obligations: Vec<Obligation>,
    receipts: Vec<ObligationReceipt>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    deferrals: Vec<WageDeferralRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    allowances: Vec<WageAllowanceRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    levels: Vec<PriceLevelRecord>,
    /// Takings without legal authority. Never folded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    offences: Vec<OffenceRecord>,
}

/// A taking without legal authority: who took what from whom, for which
/// debt, and the receipt that moved it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OffenceRecord {
    pub sequence: u64,
    /// The obligation receipt of the taking.
    pub receipt: u64,
    pub tick: Tick,
    pub offender: AccountOwner,
    /// The person who did it.
    pub hand: PersonId,
    pub victim: AccountOwner,
    pub obligation: ObligationId,
    pub resource: ResourceId,
    pub taken: Quantity,
    /// The injury done, where the offence was violence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub injury: Option<Injury>,
    /// The employer account the victim was bound to, where the offence was
    /// bondage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_to: Option<AccountId>,
    /// Whether the offence was a killing.
    #[serde(default, skip_serializing_if = "is_false")]
    pub killed: bool,
    /// Whether the offence was the taking of a hostage.
    #[serde(default, skip_serializing_if = "is_false")]
    pub held: bool,
}

/// A debt bond in force: the debt it stands for, the employer account the
/// person is bound to, and since when.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bond {
    pub obligation: ObligationId,
    pub employer: AccountId,
    pub since: Tick,
}

/// A person held over a debt of a relative: who holds them and since when.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hostage {
    pub obligation: ObligationId,
    pub person: PersonId,
    /// Who took them.
    pub hand: PersonId,
    pub since: Tick,
}

/// Servitude for a debt, lawful where it stands: voluntary, by the debtor's
/// own act, or forced under the court order it names. The servant works for
/// the organization that owns `employer` until the debt is closed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Servitude {
    pub obligation: ObligationId,
    pub forced: bool,
    pub employer: AccountId,
    pub since: Tick,
    /// From this tick what is left of the debt can be discharged.
    pub until: Tick,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<u64>,
    /// Who serves in the debtor's place: a hostage held over the debt who
    /// offered themself. `None` when the debtor serves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub servant: Option<PersonId>,
    /// No terms: the debt keeps growing and no term ends it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub unending: bool,
    /// While it lasts the debt is owed at the price level in force when
    /// it began, not at later ones.
    #[serde(default, skip_serializing_if = "is_false")]
    pub index_frozen: bool,
    /// Since when the servant is a fugitive from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fled_at: Option<Tick>,
}

/// The terms a hostage who offers to work off the debt is given.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OfferTerms {
    /// A volunteer's: the debt stands still, the term ends it, and the
    /// servant may leave, to be held again.
    Free { term_ticks: u64 },
    /// The debt stands still and the term ends it, but there is no leaving.
    Bound { term_ticks: u64 },
    /// None: work until the debt, which keeps growing, is paid.
    Unending,
}

/// An injury and the tick it heals at.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Injury {
    pub severity: u16,
    pub heals_at: Tick,
}

/// What each wage allowance in force has used, by record sequence.
pub(super) type AllowanceMarks = Vec<(u64, (Quantity, u32))>;

/// Cash wages an allowance in force paid whose receipts were folded.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllowanceUse {
    pub amount: Quantity,
    pub payouts: u32,
}

/// ADR-0007: what the folded obligation receipts leave behind.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationOpening {
    /// Receipts folded so far; the next sequence is one more.
    pub receipts: u64,
    /// Obligations created by the boundary.
    pub obligations: u64,
    /// The last folded receipt's position in every replayed order.
    pub tick: Tick,
    pub ledger: u64,
    pub ownership_sequence: u64,
    /// Every debt still owed at the boundary, as it stood there.
    pub open: BTreeMap<ObligationId, Obligation>,
    /// By allowance record sequence.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub allowance_use: BTreeMap<u64, AllowanceUse>,
}

impl ObligationOpening {
    pub(super) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl ObligationStore {
    pub(super) fn is_empty(&self) -> bool {
        self.obligations.is_empty()
            && self.receipts.is_empty()
            && self.deferrals.is_empty()
            && self.allowances.is_empty()
            && self.levels.is_empty()
            && self.offences.is_empty()
    }

    pub(super) fn ledger_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.receipts
            .iter()
            .flat_map(|receipt| receipt.ledger_ids.iter().map(|id| id.0))
    }
}

fn quantity(scaled: i128) -> Result<Quantity, WorldError> {
    i64::try_from(scaled)
        .ok()
        .and_then(Quantity::from_scaled)
        .ok_or(WorldError::Overflow)
}

/// The level `account` published for `resource` in force at `tick`: the last
/// one published before it.
fn level_at(
    levels: &[PriceLevelRecord],
    account: AccountId,
    resource: ResourceId,
    tick: Tick,
) -> Option<u32> {
    levels
        .iter()
        .rfind(|record| {
            record.tick < tick
                && record.input.account == account
                && record.input.resource == resource
        })
        .map(|record| record.input.percent)
}

/// The level an indexed debt is owed at, over its base: never below one.
fn factor(record: &Obligation, levels: &[PriceLevelRecord], tick: Tick) -> (i128, i128) {
    match (record.terms.index, record.index_base) {
        (Some(account), Some(base)) => {
            // A servitude that fixes the level holds it where it began.
            let tick = record
                .servitude
                .filter(|served| served.index_frozen && served.fled_at.is_none())
                .map_or(tick, |served| tick.min(served.since));
            let level = level_at(levels, account, record.terms.resource, tick).unwrap_or(base);
            (i128::from(level.max(base)), i128::from(base))
        }
        _ => (1, 1),
    }
}

/// A servitude that fixed the level has ended at `tick`: what prices rose
/// while it was served stays forgiven, so the base moves up by that rise
/// (rounded up, in the debtor's favour) and only later rises count.
fn forgive(
    record: &mut Obligation,
    served: Servitude,
    tick: Tick,
    levels: &[PriceLevelRecord],
) -> Result<(), WorldError> {
    let (Some(account), Some(base)) = (record.terms.index, record.index_base) else {
        return Ok(());
    };
    if !served.index_frozen || served.fled_at.is_some() {
        return Ok(());
    }
    let at = |tick| {
        u64::from(
            level_at(levels, account, record.terms.resource, tick)
                .unwrap_or(base)
                .max(base),
        )
    };
    let (held, now) = (at(tick.min(served.since)), at(tick));
    if now > held {
        let raised = (u64::from(base) * now).div_ceil(held);
        record.index_base = Some(u32::try_from(raised).map_err(|_| WorldError::Overflow)?);
    }
    Ok(())
}

/// `principal` at the level `factor`, rounded down to the resource's step.
fn indexed(principal: Quantity, factor: (i128, i128), step: i128) -> Result<i128, WorldError> {
    Ok(i128::from(principal.scaled())
        .checked_mul(factor.0)
        .ok_or(WorldError::Overflow)?
        / factor.1
        / step
        * step)
}

/// Interest and fees stop growing here, far below what a quantity can hold.
const MAX_INTEREST: i128 = (i64::MAX / 4) as i128;

fn add_interest(record: &mut Obligation, added: i128, step: i128) -> Result<(), WorldError> {
    let total = i128::from(record.interest_outstanding.scaled())
        .checked_add(added)
        .ok_or(WorldError::Overflow)?
        .min(MAX_INTEREST / step * step);
    record.interest_outstanding = quantity(total)?;
    Ok(())
}

/// Adds the late fee once the grace has ended and the interest of every
/// whole period elapsed up to `tick`, in the order they fall due. Each period
/// of an indexed debt is charged at the level in force when it ended.
fn accrue(
    record: &mut Obligation,
    tick: Tick,
    step: i128,
    levels: &[PriceLevelRecord],
) -> Result<(), WorldError> {
    if record.status.closed() {
        return Ok(());
    }
    // Time in servitude is not time late: the debt stands still.
    let serving = record
        .servitude
        .filter(|served| !served.unending)
        .map_or(0, |served| {
            // A fugitive's time away is time late again.
            served
                .fled_at
                .map_or(tick, |fled| fled.min(tick))
                .get()
                .saturating_sub(served.since.get())
        });
    let tick = Tick::new(
        tick.get()
            .saturating_sub(record.frozen_ticks.saturating_add(serving)),
    );
    let arrears = record.terms.arrears.unwrap_or_default();
    let due = record.terms.due_at.get();
    let grace_ends = due.saturating_add(arrears.grace_ticks);
    let charge_fee = |record: &mut Obligation| {
        if record.fee_charged || arrears.late_fee == Quantity::ZERO {
            return Ok(());
        }
        record.fee_charged = true;
        add_interest(record, i128::from(arrears.late_fee.scaled()), step)
    };
    if let Some(rule) = record.terms.interest {
        let periods = tick.get().saturating_sub(due) / rule.period_ticks;
        let mut next = record.periods_accrued + 1;
        while next <= periods {
            let ends = next
                .checked_mul(rule.period_ticks)
                .and_then(|ticks| ticks.checked_add(due))
                .ok_or(WorldError::Overflow)?;
            if ends > grace_ends {
                charge_fee(record)?;
            }
            // The periods up to the next published level share this one;
            // compound interest is charged one period at a time.
            let last = match record.terms.index {
                _ if arrears.compound => next,
                Some(account) => levels
                    .iter()
                    .find(|level| {
                        level.tick.get() >= ends
                            && level.input.account == account
                            && level.input.resource == record.terms.resource
                    })
                    .map_or(periods, |level| {
                        ((level.tick.get() - due) / rule.period_ticks).min(periods)
                    }),
                None => periods,
            };
            let level = factor(record, levels, Tick::new(ends));
            let mut base = indexed(record.principal_outstanding, level, step)?;
            if arrears.compound {
                base += i128::from(record.interest_outstanding.scaled());
            }
            let per_period = base
                .checked_mul(i128::from(rule.rate_ppm))
                .ok_or(WorldError::Overflow)?
                / PPM
                / step
                * step;
            let added = per_period
                .checked_mul(i128::from(last - next + 1))
                .ok_or(WorldError::Overflow)?;
            add_interest(record, added, step)?;
            next = last + 1;
        }
        record.periods_accrued = record.periods_accrued.max(periods);
    }
    if tick.get() > grace_ends {
        charge_fee(record)?;
    }
    Ok(())
}

/// The debt is past its due tick and its grace.
fn past_grace(record: &Obligation, tick: Tick) -> bool {
    let grace = record.terms.arrears.map_or(0, |terms| terms.grace_ticks);
    tick.get() > record.terms.due_at.get().saturating_add(grace)
}

/// What a command moves when it succeeds: from, to and the resource.
fn movement(
    command: &ObligationCommand,
    terms: &ObligationTerms,
) -> (AccountId, AccountId, ResourceId) {
    match command {
        ObligationCommand::Seize {
            from,
            custody,
            good,
            ..
        } => (*from, *custody, *good),
        ObligationCommand::Remit { custody, .. } => (*custody, terms.creditor, terms.resource),
        ObligationCommand::Take {
            from: Some(from), ..
        }
        | ObligationCommand::Contribute { from, .. }
        | ObligationCommand::Deliver { from, .. }
        | ObligationCommand::GarnishServant { from, .. } => (*from, terms.creditor, terms.resource),
        _ => (terms.debtor, terms.creditor, terms.resource),
    }
}

/// The executor, order and accounts a forced command names.
fn forced(
    command: &ObligationCommand,
) -> Option<(OrganizationId, u64, Option<AccountId>, Option<AccountId>)> {
    match command {
        ObligationCommand::Garnish {
            executor, order, ..
        } => Some((*executor, *order, None, None)),
        ObligationCommand::Seize {
            executor,
            order,
            from,
            custody,
            ..
        } => Some((*executor, *order, Some(*from), Some(*custody))),
        ObligationCommand::Remit {
            executor,
            order,
            custody,
            ..
        } => Some((*executor, *order, None, Some(*custody))),
        ObligationCommand::Sentence {
            executor, order, ..
        }
        | ObligationCommand::Free {
            executor, order, ..
        }
        | ObligationCommand::SentenceKin {
            executor, order, ..
        }
        | ObligationCommand::GarnishServant {
            executor, order, ..
        }
        | ObligationCommand::Recapture {
            executor, order, ..
        } => Some((*executor, *order, None, None)),
        _ => None,
    }
}

/// The one transition both the live command and validation replay run.
/// `available` is what the debtor account holds of the resource.
fn transition(
    record: &mut Obligation,
    command: &ObligationCommand,
    tick: Tick,
    step: i128,
    available: Quantity,
    levels: &[PriceLevelRecord],
) -> Result<ObligationOutcome, WorldError> {
    ensure(!record.status.closed(), WorldError::InvalidReference)?;
    accrue(record, tick, step, levels)?;
    let level = factor(record, levels, tick);
    let nominal = i128::from(record.principal_outstanding.scaled());
    let principal = indexed(record.principal_outstanding, level, step)?;
    let interest = record.interest_outstanding;
    match command {
        ObligationCommand::Create { .. } | ObligationCommand::Impose { .. } => {
            Err(WorldError::InvalidReceipt)
        }
        ObligationCommand::Seize { amount, .. } => {
            ensure(
                *amount > Quantity::ZERO && past_grace(record, tick),
                if *amount > Quantity::ZERO {
                    WorldError::InvalidReference
                } else {
                    WorldError::InvalidBinding
                },
            )?;
            let taken = (*amount).min(available);
            if taken == Quantity::ZERO {
                return Ok(ObligationOutcome::Short { available });
            }
            Ok(ObligationOutcome::Seized { amount: taken })
        }
        ObligationCommand::Pay { amount, .. }
        | ObligationCommand::Contribute { amount, .. }
        | ObligationCommand::Deliver { amount, .. }
        | ObligationCommand::GarnishServant { amount, .. }
        | ObligationCommand::Garnish { amount, .. }
        | ObligationCommand::Take { amount, .. }
        | ObligationCommand::Remit { amount, .. } => {
            ensure(
                *amount > Quantity::ZERO && i128::from(amount.scaled()) % step == 0,
                WorldError::InvalidBinding,
            )?;
            let owed = principal + i128::from(interest.scaled());
            let mut paying = i128::from(amount.scaled()).min(owed);
            if !matches!(
                command,
                ObligationCommand::Pay { .. }
                    | ObligationCommand::Contribute { .. }
                    | ObligationCommand::Deliver { .. }
            ) {
                ensure(past_grace(record, tick), WorldError::InvalidReference)?;
                // A forced payment takes what there is: above the protected
                // balance of a debtor, or all a custody account holds.
                let protected = match command {
                    ObligationCommand::Garnish { protected, .. }
                    | ObligationCommand::GarnishServant { protected, .. }
                    | ObligationCommand::Take { protected, .. } => protected.scaled(),
                    _ => 0,
                };
                let free =
                    (i128::from(available.scaled()) - i128::from(protected)).max(0) / step * step;
                paying = paying.min(free);
                if paying == 0 {
                    return Ok(ObligationOutcome::Short { available });
                }
            }
            if i128::from(available.scaled()) < paying {
                return Ok(ObligationOutcome::Short { available });
            }
            let to_interest = paying.min(i128::from(interest.scaled()));
            let to_principal = paying - to_interest;
            // What is paid at a higher level retires less of the nominal debt.
            let retired = if to_principal == principal {
                nominal
            } else {
                to_principal
                    .checked_mul(level.1)
                    .ok_or(WorldError::Overflow)?
                    / level.0
                    / step
                    * step
            };
            record.interest_outstanding = quantity(i128::from(interest.scaled()) - to_interest)?;
            record.principal_outstanding = quantity(nominal - retired)?;
            if paying == owed {
                record.status = ObligationStatus::Settled;
            }
            Ok(ObligationOutcome::Paid {
                principal: quantity(to_principal)?,
                interest: quantity(to_interest)?,
            })
        }
        ObligationCommand::Harm { .. } => {
            ensure(past_grace(record, tick), WorldError::InvalidReference)?;
            Ok(ObligationOutcome::Harmed)
        }
        ObligationCommand::Bind { .. } => {
            ensure(past_grace(record, tick), WorldError::InvalidReference)?;
            Ok(ObligationOutcome::Bound)
        }
        ObligationCommand::Slay { .. } => {
            ensure(past_grace(record, tick), WorldError::InvalidReference)?;
            Ok(ObligationOutcome::Slain)
        }
        ObligationCommand::Indenture {
            obligation,
            employer,
            term_ticks,
            index_frozen,
            ..
        }
        | ObligationCommand::Sentence {
            obligation,
            employer,
            term_ticks,
            index_frozen,
            ..
        } => {
            let order = match command {
                ObligationCommand::Sentence { order, .. } => Some(*order),
                _ => None,
            };
            ensure(
                record.servitude.is_none() && (order.is_none() || past_grace(record, tick)),
                WorldError::InvalidReference,
            )?;
            ensure(*term_ticks > 0, WorldError::InvalidBinding)?;
            record.servitude = Some(Servitude {
                obligation: *obligation,
                forced: order.is_some(),
                employer: *employer,
                since: tick,
                until: tick
                    .get()
                    .checked_add(*term_ticks)
                    .map(Tick::new)
                    .ok_or(WorldError::Overflow)?,
                order,
                servant: None,
                unending: false,
                index_frozen: *index_frozen,
                fled_at: None,
            });
            Ok(if order.is_some() {
                ObligationOutcome::Sentenced
            } else {
                ObligationOutcome::Indentured
            })
        }
        ObligationCommand::Abduct {
            hand,
            victim,
            obligation,
            ..
        } => {
            ensure(past_grace(record, tick), WorldError::InvalidReference)?;
            ensure(
                record.hostages.iter().all(|held| held.person != *victim),
                WorldError::InvalidBinding,
            )?;
            record.hostages.push(Hostage {
                obligation: *obligation,
                person: *victim,
                hand: *hand,
                since: tick,
            });
            Ok(ObligationOutcome::Abducted)
        }
        ObligationCommand::Free { victim, .. } => {
            let before = record.hostages.len();
            record.hostages.retain(|held| held.person != *victim);
            ensure(record.hostages.len() < before, WorldError::InvalidBinding)?;
            // Freed, they no longer work the debt off either.
            if let Some(served) = record
                .servitude
                .filter(|served| served.servant == Some(*victim))
            {
                if !served.unending {
                    record.frozen_ticks = record
                        .frozen_ticks
                        .checked_add(tick.get().saturating_sub(served.since.get()))
                        .ok_or(WorldError::Overflow)?;
                }
                forgive(record, served, tick, levels)?;
                record.servitude = None;
            }
            Ok(ObligationOutcome::Freed)
        }
        ObligationCommand::Press { victim, .. } => {
            ensure(past_grace(record, tick), WorldError::InvalidReference)?;
            ensure(
                record.hostages.iter().any(|held| held.person == *victim),
                WorldError::InvalidBinding,
            )?;
            Ok(ObligationOutcome::Pressed)
        }
        ObligationCommand::SentenceKin {
            order,
            obligation,
            servant,
            employer,
            term_ticks,
            index_frozen,
            ..
        } => {
            ensure(
                record.servitude.is_none() && past_grace(record, tick),
                WorldError::InvalidReference,
            )?;
            ensure(
                *term_ticks > 0 && record.hostages.iter().any(|held| held.person == *servant),
                WorldError::InvalidBinding,
            )?;
            record.servitude = Some(Servitude {
                obligation: *obligation,
                forced: true,
                employer: *employer,
                since: tick,
                until: tick
                    .get()
                    .checked_add(*term_ticks)
                    .map(Tick::new)
                    .ok_or(WorldError::Overflow)?,
                order: Some(*order),
                servant: Some(*servant),
                unending: false,
                index_frozen: *index_frozen,
                fled_at: None,
            });
            Ok(ObligationOutcome::Sentenced)
        }
        ObligationCommand::Offer {
            by,
            obligation,
            employer,
            terms,
            index_frozen,
        } => {
            ensure(record.servitude.is_none(), WorldError::InvalidReference)?;
            // With no terms the debt keeps growing, prices included.
            ensure(
                !(*index_frozen && matches!(terms, OfferTerms::Unending)),
                WorldError::InvalidBinding,
            )?;
            let servant = match by {
                AccountOwner::Person(person)
                    if record.hostages.iter().any(|held| held.person == *person) =>
                {
                    *person
                }
                _ => return Err(WorldError::InvalidBinding),
            };
            let term = match terms {
                OfferTerms::Free { term_ticks } | OfferTerms::Bound { term_ticks } => {
                    ensure(*term_ticks > 0, WorldError::InvalidBinding)?;
                    *term_ticks
                }
                OfferTerms::Unending => 0,
            };
            record.servitude = Some(Servitude {
                obligation: *obligation,
                forced: !matches!(terms, OfferTerms::Free { .. }),
                employer: *employer,
                since: tick,
                until: tick
                    .get()
                    .checked_add(term)
                    .map(Tick::new)
                    .ok_or(WorldError::Overflow)?,
                order: None,
                servant: Some(servant),
                unending: matches!(terms, OfferTerms::Unending),
                index_frozen: *index_frozen,
                fled_at: None,
            });
            Ok(ObligationOutcome::Offered)
        }
        ObligationCommand::Leave { .. } => {
            let served = record.servitude.ok_or(WorldError::InvalidReference)?;
            ensure(!served.forced, WorldError::InvalidBinding)?;
            record.frozen_ticks = record
                .frozen_ticks
                .checked_add(tick.get().saturating_sub(served.since.get()))
                .ok_or(WorldError::Overflow)?;
            forgive(record, served, tick, levels)?;
            record.servitude = None;
            Ok(ObligationOutcome::Left)
        }
        ObligationCommand::Flee { .. } => {
            let served = record
                .servitude
                .as_mut()
                .ok_or(WorldError::InvalidReference)?;
            ensure(
                served.forced && served.order.is_some(),
                WorldError::InvalidBinding,
            )?;
            ensure(served.fled_at.is_none(), WorldError::InvalidReference)?;
            let held = *served;
            served.fled_at = Some(tick);
            // What was served under the fixed level stays fixed.
            forgive(record, held, tick, levels)?;
            Ok(ObligationOutcome::Fled)
        }
        ObligationCommand::Recapture { .. } => {
            let mut served = record.servitude.ok_or(WorldError::InvalidReference)?;
            let fled = served.fled_at.ok_or(WorldError::InvalidReference)?;
            // What was served stays served; the rest of the term starts now.
            record.frozen_ticks = record
                .frozen_ticks
                .checked_add(fled.get().saturating_sub(served.since.get()))
                .ok_or(WorldError::Overflow)?;
            served.until = tick
                .get()
                .checked_add(served.until.get().saturating_sub(fled.get()))
                .map(Tick::new)
                .ok_or(WorldError::Overflow)?;
            served.since = tick;
            served.fled_at = None;
            record.servitude = Some(served);
            Ok(ObligationOutcome::Recaptured)
        }
        ObligationCommand::Default { .. } => {
            let grace = record.terms.arrears.map_or(0, |terms| terms.grace_ticks);
            ensure(
                record.status == ObligationStatus::Open
                    && tick.get() > record.terms.due_at.get().saturating_add(grace),
                WorldError::InvalidReference,
            )?;
            record.status = ObligationStatus::Defaulted;
            Ok(ObligationOutcome::Defaulted)
        }
        ObligationCommand::Expire { .. } => {
            let served = record.servitude.ok_or(WorldError::InvalidReference)?;
            ensure(
                !served.unending && served.fled_at.is_none() && tick >= served.until,
                WorldError::InvalidReference,
            )?;
            // What was served under the fixed level stays fixed.
            forgive(record, served, tick, levels)?;
            // The time served is never charged as late.
            record.frozen_ticks = record
                .frozen_ticks
                .checked_add(tick.get().saturating_sub(served.since.get()))
                .ok_or(WorldError::Overflow)?;
            record.servitude = None;
            record.terms_served = record
                .terms_served
                .checked_add(1)
                .ok_or(WorldError::Overflow)?;
            Ok(ObligationOutcome::Expired)
        }
        ObligationCommand::WriteOff { .. } | ObligationCommand::Discharge { .. } => {
            if matches!(command, ObligationCommand::Discharge { .. }) {
                ensure(
                    record.servitude.is_some_and(|served| {
                        !served.unending && served.fled_at.is_none() && tick >= served.until
                    }),
                    WorldError::InvalidReference,
                )?;
            }
            record.principal_outstanding = Quantity::ZERO;
            record.interest_outstanding = Quantity::ZERO;
            record.status = ObligationStatus::WrittenOff;
            Ok(ObligationOutcome::WrittenOff {
                principal: quantity(principal)?,
                interest,
            })
        }
    }
}

fn level_shape_ok(input: &PriceLevelInput) -> bool {
    [&input.input_id, &input.source, &input.proof]
        .into_iter()
        .all(|text| well_formed(text))
        && !reserved(&input.source, &input.input_id)
        && (1..=MAX_PRICE_LEVEL).contains(&input.percent)
}

fn input_shape_ok(input: &ObligationInput) -> bool {
    [&input.input_id, &input.source, &input.proof]
        .into_iter()
        .all(|text| well_formed(text))
}

fn interest_ok(rule: Option<InterestRule>) -> bool {
    rule.is_none_or(|rule| (1..=1_000_000).contains(&rule.rate_ppm) && rule.period_ticks > 0)
}

impl World {
    /// The standing seizure order `order` names the person `debtor` and was
    /// in force at `tick`.
    pub(super) fn seizure_order_stands(
        &self,
        order: u64,
        debtor: AccountOwner,
        tick: Tick,
    ) -> Option<&crate::justice::LegalOrder> {
        self.order_stands(order, OrderAction::Seizure, debtor, tick)
    }

    /// The order a forced command acts under: a servitude order for a
    /// sentence and for garnishing a servant sentenced under it, otherwise
    /// a seizure order.
    fn forced_order_stands(
        &self,
        command: &ObligationCommand,
        record: &Obligation,
        order: u64,
        debtor: AccountOwner,
        tick: Tick,
    ) -> Option<&crate::justice::LegalOrder> {
        if let ObligationCommand::Free { victim, .. } = command {
            return self.order_stands(
                order,
                OrderAction::Protection,
                AccountOwner::Person(*victim),
                tick,
            );
        }
        // A hostage is sentenced, and then garnished, under an order that
        // names the hostage.
        if let ObligationCommand::Recapture { .. } = command {
            let served = record
                .servitude
                .filter(|served| served.order == Some(order))?;
            let named = served.servant.map_or(debtor, AccountOwner::Person);
            return self.order_stands(order, OrderAction::Servitude, named, tick);
        }
        // A fugitive is out of the order's reach.
        let named = match command {
            ObligationCommand::SentenceKin { servant, .. } => Some(Some(*servant)),
            ObligationCommand::GarnishServant { .. } => Some(
                record
                    .servitude
                    .filter(|served| served.order == Some(order) && served.fled_at.is_none())
                    .and_then(|served| served.servant),
            ),
            _ => None,
        };
        if let Some(servant) = named {
            return self.order_stands(
                order,
                OrderAction::Servitude,
                AccountOwner::Person(servant?),
                tick,
            );
        }
        let servitude = match command {
            ObligationCommand::Sentence { .. } => true,
            ObligationCommand::Garnish { .. } => record
                .servitude
                .is_some_and(|served| served.order == Some(order) && served.fled_at.is_none()),
            _ => false,
        };
        if servitude {
            self.order_stands(order, OrderAction::Servitude, debtor, tick)
        } else {
            self.seizure_order_stands(order, debtor, tick)
        }
    }

    fn order_stands(
        &self,
        order: u64,
        action: OrderAction,
        debtor: AccountOwner,
        tick: Tick,
    ) -> Option<&crate::justice::LegalOrder> {
        self.justice.orders.iter().find(|candidate| {
            candidate.id == order
                && candidate.action == action
                && match candidate.against {
                    Some(organization) => AccountOwner::Organization(organization) == debtor,
                    None => AccountOwner::Person(candidate.target) == debtor,
                }
                && candidate.issued <= tick
                && candidate.expiry.is_none_or(|expiry| tick <= expiry)
        })
    }

    /// The debt's own arrears terms are sound: a fee the resource can
    /// express, and compounding only of an interest rule.
    fn arrears_ok(&self, terms: &ObligationTerms) -> bool {
        terms.arrears.is_none_or(|arrears| {
            (!arrears.compound || terms.interest.is_some())
                && (arrears.late_fee == Quantity::ZERO
                    || self
                        .economy
                        .catalogue
                        .validate_transfer(terms.resource, arrears.late_fee)
                        .is_ok())
        })
    }
}

fn deferral_shape_ok(input: &WageDeferralInput) -> bool {
    [&input.input_id, &input.source, &input.proof]
        .into_iter()
        .all(|text| well_formed(text))
        && !reserved(&input.source, &input.input_id)
        && input.terms.is_none_or(|terms| interest_ok(terms.interest))
}

fn allowance_shape_ok(input: &WageAllowanceInput) -> bool {
    [&input.input_id, &input.source, &input.proof]
        .into_iter()
        .all(|text| well_formed(text))
        && !reserved(&input.source, &input.input_id)
        && input
            .terms
            .is_none_or(|terms| terms.amount >= Quantity::ZERO)
}

fn action_input_id(intent: IntentId, payout: usize) -> String {
    format!(
        "{ACTION_PREFIX}{}:{}:{}:{payout}",
        intent.actor.0,
        intent.tick.get(),
        intent.action_id
    )
}

/// One payout an action leaves unpaid under a wage deferral.
#[derive(Clone, Copy)]
pub(super) struct DeferredWage {
    pub(super) intent: IntentId,
    pub(super) payout: usize,
    pub(super) deferral: WageDeferral,
    pub(super) payer: AccountId,
    pub(super) wallet: AccountId,
    pub(super) resource: ResourceId,
    pub(super) amount: Quantity,
}

impl DeferredWage {
    /// The obligation this payout becomes when its work settles at `tick`.
    fn terms(&self, tick: Tick) -> Result<ObligationTerms, WorldError> {
        Ok(ObligationTerms {
            kind: ObligationKind::Wage,
            debtor: self.payer,
            creditor: self.wallet,
            resource: self.resource,
            principal: self.amount,
            due_at: tick
                .checked_add(self.deferral.due_after_ticks)
                .ok_or(WorldError::Overflow)?,
            interest: self.deferral.interest,
            index: None,
            arrears: None,
            cause: DEFERRED_WAGE_CAUSE.into(),
        })
    }
}

impl World {
    pub fn obligations(&self) -> &[Obligation] {
        &self.obligation_journal.obligations
    }

    pub fn obligation_receipts(&self) -> &[ObligationReceipt] {
        &self.obligation_journal.receipts
    }

    /// Principal and interest owed at `tick`, without changing the record.
    pub fn obligation_owed(
        &self,
        id: ObligationId,
        tick: Tick,
    ) -> Result<ObligationOwed, WorldError> {
        let mut record = self.obligation(id)?.clone();
        let step = self.obligation_step(record.terms.resource)?;
        let levels = &self.obligation_journal.levels;
        accrue(&mut record, tick, step, levels)?;
        let level = factor(&record, levels, tick);
        Ok(ObligationOwed {
            principal: quantity(indexed(record.principal_outstanding, level, step)?)?,
            interest: record.interest_outstanding,
        })
    }

    fn obligation(&self, id: ObligationId) -> Result<&Obligation, WorldError> {
        id.0.checked_sub(1)
            .and_then(|index| usize::try_from(index).ok())
            .and_then(|index| self.obligation_journal.obligations.get(index))
            .ok_or(WorldError::InvalidReference)
    }

    /// The smallest amount the resource can express, in scaled units.
    fn obligation_step(&self, resource: ResourceId) -> Result<i128, WorldError> {
        let precision = self
            .economy
            .catalogue
            .get(resource)
            .ok_or(WorldError::InvalidBinding)?
            .precision;
        3u32.checked_sub(u32::from(precision))
            .and_then(|exponent| 10i128.checked_pow(exponent))
            .ok_or(WorldError::InvalidBinding)
    }

    fn obligation_party_present(&self, owner: AccountOwner) -> bool {
        match owner {
            AccountOwner::Person(id) => self
                .people
                .get(&id)
                .is_some_and(|person| person.life == LifeState::Alive),
            AccountOwner::Organization(id) => self
                .institutions
                .organizations
                .get(&id)
                .is_some_and(|organization| !organization.dissolved),
        }
    }

    /// `hand` is alive and free, and is the taker or one of its members.
    fn can_take_for(&self, taker: AccountOwner, hand: PersonId) -> bool {
        let free = self.people.get(&hand).is_some_and(|person| {
            person.life == LifeState::Alive
                && !matches!(person.legal_status, LegalStatus::Detained { .. })
        });
        free && match taker {
            AccountOwner::Person(id) => id == hand,
            AccountOwner::Organization(id) => {
                self.institutions
                    .organizations
                    .get(&id)
                    .is_some_and(|organization| {
                        organization
                            .members
                            .iter()
                            .any(|member| member.person == hand && member.left.is_none())
                    })
            }
        }
    }

    fn obligation_terms_ok(&self, terms: &ObligationTerms) -> Result<(), WorldError> {
        ensure(
            well_formed(&terms.cause)
                && terms.debtor != terms.creditor
                && terms.principal > Quantity::ZERO
                && terms.due_at >= self.tick
                && interest_ok(terms.interest)
                && self.arrears_ok(terms),
            WorldError::InvalidBinding,
        )?;
        self.economy
            .catalogue
            .validate_transfer(terms.resource, terms.principal)
            .map_err(|_| WorldError::InvalidBinding)
    }

    /// Apply one obligation command. An identical resend returns the stored
    /// receipt and changes nothing; a different payload under the same
    /// `input_id` is `ConflictingInput`.
    pub fn apply_obligation(
        &mut self,
        input: ObligationInput,
    ) -> Result<ObligationReceipt, WorldError> {
        if let Some(previous) = self
            .obligation_journal
            .receipts
            .iter()
            .find(|previous| previous.input.input_id == input.input_id)
        {
            return if previous.input == input {
                Ok(previous.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        // ADR-0007: a resend from before the checkpoint boundary can no
        // longer be answered from its receipt, so it is refused, never redone.
        ensure(
            self.checkpoint
                .as_ref()
                .is_none_or(|record| input.observed_at > record.through_tick),
            WorldError::ConflictingInput,
        )?;
        ensure(
            !reserved(&input.source, &input.input_id)
                && !self.obligation_input_used(&input.input_id),
            WorldError::ConflictingInput,
        )?;
        self.transaction(|world| world.apply_obligation_inner(input))
    }

    fn obligation_input_used(&self, input_id: &str) -> bool {
        let store = &self.obligation_journal;
        store.receipts.iter().any(|r| r.input.input_id == input_id)
            || store.deferrals.iter().any(|r| r.input.input_id == input_id)
            || store
                .allowances
                .iter()
                .any(|r| r.input.input_id == input_id)
            || store.levels.iter().any(|r| r.input.input_id == input_id)
    }

    pub fn price_levels(&self) -> &[PriceLevelRecord] {
        &self.obligation_journal.levels
    }

    /// The debt bond `person` is under: the latest bondage on record whose
    /// debt is still open.
    pub fn bond_of(&self, person: PersonId) -> Option<Bond> {
        self.obligation_journal
            .offences
            .iter()
            .rev()
            .filter(|offence| offence.victim == AccountOwner::Person(person))
            .find_map(|offence| {
                let employer = offence.bound_to?;
                let open = self.obligation_journal.obligations.iter().any(|debt| {
                    debt.id == offence.obligation
                            && !debt.status.closed()
                            // A hostage put to work is bound while held.
                            && (debt.debtor_owner == offence.victim
                                || debt.hostages.iter().any(|held| held.person == person))
                });
                open.then_some(Bond {
                    obligation: offence.obligation,
                    employer,
                    since: offence.tick,
                })
            })
    }

    /// The servitude `person` is in: that of an open debt of theirs.
    pub fn servitude_of(&self, person: PersonId) -> Option<Servitude> {
        self.obligation_journal
            .obligations
            .iter()
            .filter(|debt| !debt.status.closed())
            .find_map(|debt| {
                let served = debt.servitude?;
                match served.servant {
                    Some(servant) => servant == person,
                    None => self
                        .economy
                        .accounts
                        .get(&debt.terms.debtor)
                        .is_some_and(|account| account.owner == AccountOwner::Person(person)),
                }
                .then_some(served)
            })
    }

    /// The debt `person` is held hostage over: an open one whose creditor
    /// is still there.
    pub fn hostage_of(&self, person: PersonId) -> Option<Hostage> {
        self.obligation_journal
            .obligations
            .iter()
            .filter(|debt| {
                !debt.status.closed()
                    && self
                        .economy
                        .accounts
                        .get(&debt.terms.creditor)
                        .is_some_and(|account| self.obligation_party_present(account.owner))
            })
            // Whoever works the debt off is not merely held.
            .filter(|debt| {
                debt.servitude
                    .is_none_or(|served| served.servant != Some(person))
            })
            .find_map(|debt| debt.hostages.iter().find(|held| held.person == person))
            .copied()
    }

    /// The employer account `person` must work for and stay with: a
    /// servitude or a debt bond in force.
    pub fn bound_employer(&self, person: PersonId) -> Option<AccountId> {
        self.servitude_of(person)
            .filter(|served| served.fled_at.is_none())
            .map(|served| served.employer)
            .or_else(|| self.bond_of(person).map(|bond| bond.employer))
    }

    /// `employer` is an account of a present organization and `person` is
    /// alive and bound to nobody.
    fn can_employ(&self, person: PersonId, employer: AccountId) -> bool {
        self.economy.accounts.get(&employer).is_some_and(|account| {
            matches!(account.owner, AccountOwner::Organization(_))
                && self.obligation_party_present(account.owner)
        }) && self.obligation_party_present(AccountOwner::Person(person))
            && self.bound_employer(person).is_none()
    }

    /// `employer` is an account of a present organization and the debtor of
    /// `terms` is a living person serving for no other debt.
    fn can_serve(&self, terms: &ObligationTerms, id: ObligationId, employer: AccountId) -> bool {
        let employs = self.economy.accounts.get(&employer).is_some_and(|account| {
            matches!(account.owner, AccountOwner::Organization(_))
                && self.obligation_party_present(account.owner)
        });
        let free = self
            .economy
            .accounts
            .get(&terms.debtor)
            .is_some_and(|account| match account.owner {
                AccountOwner::Person(person) => {
                    self.obligation_party_present(account.owner)
                        && self.bond_of(person).is_none()
                        && self
                            .servitude_of(person)
                            .is_none_or(|served| served.obligation == id)
                }
                AccountOwner::Organization(_) => false,
            });
        employs && free
    }

    /// How many ticks past its due tick and grace the latest open debt of
    /// `person` is; zero while nothing is late.
    pub fn debt_late_ticks(&self, person: PersonId) -> u64 {
        self.obligation_journal
            .obligations
            .iter()
            .filter(|debt| {
                !debt.status.closed()
                    && self
                        .economy
                        .accounts
                        .get(&debt.terms.debtor)
                        .is_some_and(|account| account.owner == AccountOwner::Person(person))
            })
            .map(|debt| {
                let grace = debt.terms.arrears.map_or(0, |terms| terms.grace_ticks);
                self.tick
                    .get()
                    .saturating_sub(debt.terms.due_at.get().saturating_add(grace))
            })
            .max()
            .unwrap_or(0)
    }

    /// Every taking without legal authority, in order.
    pub fn offences(&self) -> &[OffenceRecord] {
        &self.obligation_journal.offences
    }

    /// The offence a receipt amounts to: a taking by force that moved
    /// something. Its sequence continues the stored record.
    fn offence_of(&self, receipt: &ObligationReceipt) -> Result<Option<OffenceRecord>, WorldError> {
        let mut source = None;
        let mut bound_to = None;
        let mut relative = None;
        let mut killed = false;
        let mut held = false;
        let (offender, hand, taken, injury) = match (&receipt.input.command, &receipt.outcome) {
            (
                ObligationCommand::Press {
                    taker,
                    hand,
                    victim,
                    employer,
                    ..
                },
                ObligationOutcome::Pressed,
            ) => {
                relative = Some(*victim);
                bound_to = Some(*employer);
                (*taker, *hand, Quantity::ZERO, None)
            }
            (
                ObligationCommand::Abduct {
                    taker,
                    hand,
                    victim,
                    ..
                },
                ObligationOutcome::Abducted,
            ) => {
                relative = Some(*victim);
                held = true;
                (*taker, *hand, Quantity::ZERO, None)
            }
            (
                ObligationCommand::Slay {
                    taker,
                    hand,
                    victim,
                    ..
                },
                ObligationOutcome::Slain,
            ) => {
                relative = *victim;
                killed = true;
                (*taker, *hand, Quantity::ZERO, None)
            }
            (
                ObligationCommand::Bind {
                    taker,
                    hand,
                    employer,
                    ..
                },
                ObligationOutcome::Bound,
            ) => {
                bound_to = Some(*employer);
                (*taker, *hand, Quantity::ZERO, None)
            }
            (
                ObligationCommand::Take {
                    taker, hand, from, ..
                },
                ObligationOutcome::Paid {
                    principal,
                    interest,
                },
            ) => (
                {
                    source = *from;
                    *taker
                },
                *hand,
                quantity(i128::from(principal.scaled()) + i128::from(interest.scaled()))?,
                None,
            ),
            (
                ObligationCommand::Harm {
                    taker,
                    hand,
                    victim,
                    severity,
                    heal_ticks,
                    ..
                },
                ObligationOutcome::Harmed,
            ) => (
                {
                    relative = *victim;
                    *taker
                },
                *hand,
                Quantity::ZERO,
                Some(Injury {
                    severity: *severity,
                    heals_at: receipt
                        .tick
                        .get()
                        .checked_add(*heal_ticks)
                        .map(Tick::new)
                        .ok_or(WorldError::Overflow)?,
                }),
            ),
            _ => return Ok(None),
        };
        let terms = &self.obligation(receipt.obligation)?.terms;
        let sequence = u64::try_from(self.obligation_journal.offences.len())
            .ok()
            .and_then(|count| count.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        Ok(Some(OffenceRecord {
            sequence,
            receipt: receipt.sequence,
            tick: receipt.tick,
            offender,
            hand,
            victim: match relative {
                Some(person) => AccountOwner::Person(person),
                None => self.owner_at_sequence(
                    source.unwrap_or(terms.debtor),
                    receipt.ownership_sequence,
                )?,
            },
            obligation: receipt.obligation,
            resource: terms.resource,
            taken,
            injury,
            bound_to,
            killed,
            held,
        }))
    }

    /// Each stored offence is the offence of its receipt, and every taking
    /// still in the journal has one. An offence whose receipt was folded
    /// stands as recorded.
    fn validate_offences(&self) -> Result<(), WorldError> {
        let store = &self.obligation_journal;
        let invalid = WorldError::InvalidReceipt;
        let folded = self
            .checkpoint
            .as_ref()
            .map_or(0, |record| record.obligations.receipts);
        let mut last = (0u64, Tick::ZERO);
        for (index, offence) in store.offences.iter().enumerate() {
            ensure(
                u64::try_from(index).ok().and_then(|n| n.checked_add(1)) == Some(offence.sequence)
                    && offence.receipt > last.0
                    && (last.1..=self.tick).contains(&offence.tick)
                    && [
                        offence.taken > Quantity::ZERO,
                        offence.injury.is_some(),
                        offence.bound_to.is_some(),
                        offence.killed,
                        offence.held,
                    ]
                    .into_iter()
                    .filter(|kind| *kind)
                    .count()
                        == 1,
                invalid.clone(),
            )?;
            last = (offence.receipt, offence.tick);
        }
        let mut kept = store
            .offences
            .iter()
            .filter(|offence| offence.receipt > folded);
        for receipt in &store.receipts {
            let Some(mut expected) = self.offence_of(receipt)? else {
                continue;
            };
            let stored = kept.next().ok_or(invalid.clone())?;
            expected.sequence = stored.sequence;
            ensure(*stored == expected, invalid.clone())?;
        }
        ensure(kept.next().is_none(), invalid)
    }

    /// Publish the price level of an account for a resource. Indexed debts
    /// naming the account follow it from the next tick.
    pub fn publish_price_level(
        &mut self,
        input: PriceLevelInput,
    ) -> Result<PriceLevelRecord, WorldError> {
        if let Some(previous) = self
            .obligation_journal
            .levels
            .iter()
            .find(|previous| previous.input.input_id == input.input_id)
        {
            return if previous.input == input {
                Ok(previous.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        ensure(
            !self.obligation_input_used(&input.input_id),
            WorldError::ConflictingInput,
        )?;
        self.transaction(|world| {
            ensure(
                input.observed_at == world.tick,
                WorldError::InvalidObservation,
            )?;
            let owner = world
                .economy
                .account(input.account)
                .map_err(WorldError::Economy)?
                .owner;
            ensure(
                level_shape_ok(&input)
                    && owner == input.by
                    && world.obligation_party_present(owner)
                    && world.economy.catalogue.get(input.resource).is_some(),
                WorldError::InvalidBinding,
            )?;
            let sequence = u64::try_from(world.obligation_journal.levels.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let record = PriceLevelRecord {
                sequence,
                input,
                tick: world.tick,
                ownership_sequence: max_ownership_sequence(&world.economy),
            };
            world.obligation_journal.levels.push(record.clone());
            Ok(record)
        })
    }

    pub fn wage_allowances(&self) -> &[WageAllowanceRecord] {
        &self.obligation_journal.allowances
    }

    /// Declare, replace or lift the wage allowance of a payer account. Work
    /// already started at this tick counts against the new allowance.
    pub fn set_wage_allowance(
        &mut self,
        input: WageAllowanceInput,
    ) -> Result<WageAllowanceRecord, WorldError> {
        if let Some(previous) = self
            .obligation_journal
            .allowances
            .iter()
            .find(|previous| previous.input.input_id == input.input_id)
        {
            return if previous.input == input {
                Ok(previous.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        ensure(
            !self.obligation_input_used(&input.input_id),
            WorldError::ConflictingInput,
        )?;
        self.transaction(|world| {
            ensure(
                allowance_shape_ok(&input) && input.observed_at == world.tick,
                WorldError::InvalidObservation,
            )?;
            let owner = world
                .economy
                .account(input.account)
                .map_err(WorldError::Economy)?
                .owner;
            ensure(
                owner == input.by
                    && world.obligation_party_present(owner)
                    && world.economy.catalogue.get(input.resource).is_some()
                    && input.terms.is_none_or(|terms| {
                        terms.amount == Quantity::ZERO
                            || world
                                .economy
                                .catalogue
                                .validate_transfer(input.resource, terms.amount)
                                .is_ok()
                    }),
                WorldError::InvalidBinding,
            )?;
            let sequence = u64::try_from(world.obligation_journal.allowances.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let (used_amount, used_payouts) = if input.terms.is_some() {
                world.cash_wages_since(input.account, input.resource, world.tick)?
            } else {
                (Quantity::ZERO, 0)
            };
            let record = WageAllowanceRecord {
                sequence,
                tick: world.tick,
                ownership_sequence: max_ownership_sequence(&world.economy),
                used_amount,
                used_payouts,
                input,
            };
            // The record this one replaces is no longer checked against its
            // use, so the use a checkpoint folded for it has no reader left.
            if let Some(taken) = world.checkpoint.as_mut() {
                let allowances = &world.obligation_journal.allowances;
                taken.obligations.allowance_use.retain(|sequence, _| {
                    sequence
                        .checked_sub(1)
                        .and_then(|at| usize::try_from(at).ok())
                        .and_then(|at| allowances.get(at))
                        .is_some_and(|earlier| {
                            earlier.input.account != record.input.account
                                || earlier.input.resource != record.input.resource
                        })
                });
            }
            world.obligation_journal.allowances.push(record.clone());
            Ok(record)
        })
    }

    fn active_wage_allowance_index(
        &self,
        account: AccountId,
        resource: ResourceId,
    ) -> Option<usize> {
        let index = self
            .obligation_journal
            .allowances
            .iter()
            .rposition(|record| {
                record.input.account == account && record.input.resource == resource
            })?;
        self.obligation_journal.allowances[index]
            .input
            .terms
            .map(|_| index)
    }

    /// What `account` may still commit to in cash wages of `resource`:
    /// `None` without a declared allowance.
    pub(super) fn wage_allowance_room(
        &self,
        account: AccountId,
        resource: ResourceId,
    ) -> Option<(Quantity, u32)> {
        let record = &self.obligation_journal.allowances
            [self.active_wage_allowance_index(account, resource)?];
        let terms = record.input.terms?;
        Some((
            terms
                .amount
                .checked_sub(record.used_amount)
                .filter(|left| *left > Quantity::ZERO)
                .unwrap_or(Quantity::ZERO),
            terms.payouts.saturating_sub(record.used_payouts),
        ))
    }

    /// Count one cash wage of started work against the account's allowance.
    pub(super) fn use_wage_allowance(
        &mut self,
        account: AccountId,
        resource: ResourceId,
        amount: Quantity,
    ) -> Result<(), WorldError> {
        let Some(index) = self.active_wage_allowance_index(account, resource) else {
            return Ok(());
        };
        let record = &mut self.obligation_journal.allowances[index];
        record.used_amount = record
            .used_amount
            .checked_add(amount)
            .ok_or(WorldError::Overflow)?;
        record.used_payouts = record
            .used_payouts
            .checked_add(1)
            .ok_or(WorldError::Overflow)?;
        Ok(())
    }

    /// Give back one cash wage of work started at `started` that will never
    /// be paid. Only the allowance in force counts it, and only for work
    /// started since it was declared.
    pub(super) fn return_wage_allowance(
        &mut self,
        account: AccountId,
        resource: ResourceId,
        amount: Quantity,
        started: Tick,
    ) -> Result<(), WorldError> {
        let Some(index) = self.active_wage_allowance_index(account, resource) else {
            return Ok(());
        };
        let record = &mut self.obligation_journal.allowances[index];
        if started < record.tick {
            return Ok(());
        }
        record.used_amount = record
            .used_amount
            .checked_sub(amount)
            .ok_or(WorldError::InvalidReceipt)?;
        record.used_payouts = record
            .used_payouts
            .checked_sub(1)
            .ok_or(WorldError::InvalidReceipt)?;
        Ok(())
    }

    pub fn wage_deferrals(&self) -> &[WageDeferralRecord] {
        &self.obligation_journal.deferrals
    }

    /// Declare or withdraw wage deferral for a payer account. Work already
    /// started keeps the terms it started under.
    pub fn set_wage_deferral(
        &mut self,
        input: WageDeferralInput,
    ) -> Result<WageDeferralRecord, WorldError> {
        if let Some(previous) = self
            .obligation_journal
            .deferrals
            .iter()
            .find(|previous| previous.input.input_id == input.input_id)
        {
            return if previous.input == input {
                Ok(previous.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        ensure(
            !self.obligation_input_used(&input.input_id),
            WorldError::ConflictingInput,
        )?;
        self.transaction(|world| {
            ensure(
                deferral_shape_ok(&input) && input.observed_at == world.tick,
                WorldError::InvalidObservation,
            )?;
            let owner = world
                .economy
                .account(input.account)
                .map_err(WorldError::Economy)?
                .owner;
            ensure(
                owner == input.by && world.obligation_party_present(owner),
                WorldError::InvalidBinding,
            )?;
            let sequence = u64::try_from(world.obligation_journal.deferrals.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let record = WageDeferralRecord {
                sequence,
                input,
                tick: world.tick,
                ownership_sequence: max_ownership_sequence(&world.economy),
            };
            world.obligation_journal.deferrals.push(record.clone());
            Ok(record)
        })
    }

    fn wage_deferral_record(&self, sequence: u64) -> Option<&WageDeferralRecord> {
        sequence
            .checked_sub(1)
            .and_then(|index| usize::try_from(index).ok())
            .and_then(|index| self.obligation_journal.deferrals.get(index))
    }

    /// The deferral now declared for `account`: its record and terms.
    pub(super) fn active_wage_deferral(&self, account: AccountId) -> Option<(u64, WageDeferral)> {
        let record = self
            .obligation_journal
            .deferrals
            .iter()
            .rfind(|record| record.input.account == account)?;
        record.input.terms.map(|terms| (record.sequence, terms))
    }

    /// The terms of deferral record `policy`, if it was the one declared for
    /// `account` when work started at `started`: no later record for the
    /// account precedes that tick.
    pub(super) fn wage_deferral_in_force(
        &self,
        policy: u64,
        account: AccountId,
        started: Tick,
    ) -> Option<WageDeferral> {
        let record = self.wage_deferral_record(policy)?;
        let superseded = self.obligation_journal.deferrals.iter().any(|later| {
            later.sequence > policy && later.input.account == account && later.tick < started
        });
        (record.input.account == account && record.tick <= started && !superseded)
            .then_some(record.input.terms)
            .flatten()
    }

    /// The debts the recorded shortfalls of the ended `contract` make at
    /// `tick`, by shortfall: the provider owes the customer the goods of the
    /// periods it missed, the customer owes the provider their pay. Periods
    /// both missed, and sides that owed nothing a period, make none.
    fn contract_debt_inputs(
        &self,
        contract: ContractId,
        tick: Tick,
    ) -> Result<Vec<ObligationInput>, WorldError> {
        let bound = self
            .economy
            .contracts
            .get(&contract)
            .ok_or(WorldError::InvalidReference)?;
        let late = bound.late;
        let penalties = late.and_then(|late| late.penalties);
        // Money is owed where the contract's money is: a remote contract's
        // customer pays and is paid at its account at the provider's site.
        let purse = bound.payment_account.unwrap_or(bound.customer);
        let mut inputs = Vec::new();
        for (index, row) in bound.shortfalls.iter().enumerate() {
            let (debtor, creditor, resource, each) = match row.side {
                ShortSide::Provider => (
                    bound.provider,
                    bound.customer,
                    bound.resource,
                    bound.quantity_per_period,
                ),
                ShortSide::Customer => (
                    purse,
                    bound.provider,
                    bound.payment_resource,
                    bound.wage_per_period,
                ),
                ShortSide::Both => continue,
            };
            if each > Quantity::ZERO {
                let input_id = format!("{CONTRACT_PREFIX}{}:{index}", contract.0);
                let owed = (debtor, creditor, resource, each);
                inputs.push(self.contract_debt_input(
                    (late, row.periods, tick),
                    input_id,
                    owed,
                    "contract_arrears",
                )?);
            }
            // The declared penalty for the reason the periods were missed,
            // unless it was charged when they were.
            let penalty = penalties
                .filter(|sums| sums.due == PenaltyDue::AtEnd)
                .map_or(Quantity::ZERO, |sums| sums.per_period(row.cause));
            if penalty > Quantity::ZERO {
                let input_id = format!("{CONTRACT_PREFIX}{}:{index}{PENALTY_SUFFIX}", contract.0);
                // The penalty is money, whatever the side owes besides.
                let (debtor, creditor) = match row.side {
                    ShortSide::Provider => (debtor, purse),
                    _ => (debtor, creditor),
                };
                inputs.push(self.contract_debt_input(
                    (late, row.periods, tick),
                    input_id,
                    (debtor, creditor, bound.payment_resource, penalty),
                    "contract_penalty",
                )?);
            }
        }
        // The side whose shortage failed the contract owes the failure
        // penalty once.
        let failure = penalties.map_or(Quantity::ZERO, |sums| sums.failure);
        if bound.failed
            && failure > Quantity::ZERO
            && let Some(last) = bound.shortfalls.last()
            && last.cause == ShortCause::Shortage
        {
            let parties = match last.side {
                ShortSide::Provider => Some((bound.provider, purse)),
                ShortSide::Customer => Some((purse, bound.provider)),
                ShortSide::Both => None,
            };
            if let Some((debtor, creditor)) = parties {
                inputs.push(self.contract_debt_input(
                    (late, 1, tick),
                    format!("{CONTRACT_PREFIX}{}{FAILURE_SUFFIX}", contract.0),
                    (debtor, creditor, bound.payment_resource, failure),
                    "contract_failure_penalty",
                )?);
            }
        }
        Ok(inputs)
    }

    /// The debt for `periods` periods of `each`, on the contract's late
    /// terms, counted from `tick`.
    fn contract_debt_input(
        &self,
        (late, periods, tick): (Option<LateTerms>, u64, Tick),
        input_id: String,
        (debtor, creditor, resource, each): (AccountId, AccountId, ResourceId, Quantity),
        cause: &str,
    ) -> Result<ObligationInput, WorldError> {
        let principal = i64::try_from(periods)
            .ok()
            .and_then(|periods| each.scaled().checked_mul(periods))
            .and_then(Quantity::from_scaled)
            .ok_or(WorldError::Overflow)?;
        Ok(ObligationInput {
            proof: input_id.clone(),
            input_id,
            observed_at: tick,
            source: CONTRACT_SOURCE.into(),
            command: ObligationCommand::Create {
                by: self
                    .economy
                    .account(debtor)
                    .map_err(WorldError::Economy)?
                    .owner,
                terms: ObligationTerms {
                    kind: ObligationKind::Supply,
                    debtor,
                    creditor,
                    resource,
                    principal,
                    due_at: tick
                        .get()
                        .checked_add(late.map_or(0, |late| late.due_after_ticks))
                        .map(Tick::new)
                        .ok_or(WorldError::Overflow)?,
                    interest: late
                        .filter(|late| late.rate_ppm > 0)
                        .map(|late| InterestRule {
                            rate_ppm: late.rate_ppm,
                            period_ticks: late.interest_period_ticks,
                        }),
                    index: None,
                    arrears: late
                        .map(|late| ArrearsTerms {
                            grace_ticks: late.grace_ticks,
                            late_fee: late.late_fee,
                            compound: late.compound,
                        })
                        .filter(|terms| *terms != ArrearsTerms::default()),
                    cause: cause.into(),
                },
            },
        })
    }

    /// The other half of the exchange for a shortfall made good at `tick`:
    /// the customer owes the pay of the periods whose goods the provider has
    /// now handed over, the provider owes the goods of the periods the
    /// customer has now paid. Nothing where that half was nothing.
    fn contract_return_input(
        &self,
        origin: ContractShortfall,
        tick: Tick,
    ) -> Result<Option<ObligationInput>, WorldError> {
        let bound = self
            .economy
            .contracts
            .get(&origin.contract)
            .ok_or(WorldError::InvalidReference)?;
        let row = usize::try_from(origin.index)
            .ok()
            .and_then(|index| bound.shortfalls.get(index));
        let owed = match row.map(|row| row.side) {
            // Pay is owed where the contract's money is.
            Some(ShortSide::Provider) => (
                bound.payment_account.unwrap_or(bound.customer),
                bound.provider,
                bound.payment_resource,
                bound.wage_per_period,
            ),
            Some(ShortSide::Customer) => (
                bound.provider,
                bound.customer,
                bound.resource,
                bound.quantity_per_period,
            ),
            Some(ShortSide::Both) | None => return Ok(None),
        };
        let Some(row) = row.filter(|_| owed.3 > Quantity::ZERO) else {
            return Ok(None);
        };
        let input_id = format!(
            "{CONTRACT_PREFIX}{}:{}{RETURN_SUFFIX}",
            origin.contract.0, origin.index
        );
        self.contract_debt_input(
            (bound.late, row.periods, tick),
            input_id,
            owed,
            "contract_catch_up",
        )
        .map(Some)
    }

    /// A contract debt was just paid in full: the other side now owes its
    /// half of those periods. Runs inside the payment's own transaction. A
    /// side that is gone, or that would owe itself, owes nothing.
    fn revive_exchange(&mut self, paid: ObligationId) -> Result<(), WorldError> {
        let record = self.obligation(paid)?;
        let (Some(origin), ObligationStatus::Settled) = (record.contract, record.status) else {
            return Ok(());
        };
        let Some(input) = self.contract_return_input(origin, self.tick)? else {
            return Ok(());
        };
        let ObligationCommand::Create { by, terms } = &input.command else {
            return Ok(());
        };
        let creditor = self
            .economy
            .account(terms.creditor)
            .map_err(WorldError::Economy)?
            .owner;
        if creditor == *by
            || !self.obligation_party_present(*by)
            || self.obligation_input_used(&input.input_id)
        {
            return Ok(());
        }
        self.apply_obligation_inner(input)?;
        Ok(())
    }

    /// The penalty owed at once for `row`, recorded by the contract command
    /// with receipt `sequence`. The input is named after the receipt and
    /// the row, so it can be made again from its name.
    fn fault_penalty_input(
        &self,
        contract: ContractId,
        sequence: u64,
        row: Shortfall,
        tick: Tick,
    ) -> Result<Option<ObligationInput>, WorldError> {
        let bound = self
            .economy
            .contracts
            .get(&contract)
            .ok_or(WorldError::InvalidReference)?;
        let Some(sums) = bound
            .late
            .and_then(|late| late.penalties)
            .filter(|sums| sums.due == PenaltyDue::AtFault)
        else {
            return Ok(None);
        };
        // Money is owed where the contract's money is: a remote contract's
        // customer pays and is paid at its account at the provider's site.
        let purse = bound.payment_account.unwrap_or(bound.customer);
        let (debtor, creditor, side) = match row.side {
            ShortSide::Provider => (bound.provider, purse, 'p'),
            ShortSide::Customer => (purse, bound.provider, 'c'),
            ShortSide::Both => return Ok(None),
        };
        let penalty = sums.per_period(row.cause);
        if penalty <= Quantity::ZERO {
            return Ok(None);
        }
        let cause = match row.cause {
            ShortCause::Shortage => 's',
            ShortCause::Deferral => 'd',
            ShortCause::LostShipment => 'l',
        };
        let input_id = format!(
            "{CONTRACT_PREFIX}{}{FAULT_INFIX}{sequence}:{side}:{cause}:{}",
            contract.0, row.periods
        );
        self.contract_debt_input(
            (bound.late, row.periods, tick),
            input_id,
            (debtor, creditor, bound.payment_resource, penalty),
            "contract_penalty",
        )
        .map(Some)
    }

    /// A contract command with receipt `sequence` just changed the recorded
    /// shortfalls of `contract` from `before`: where the contract charges
    /// its penalties at once, the row it recorded makes its debt now.
    pub(super) fn create_fault_penalty(
        &mut self,
        contract: ContractId,
        before: &[Shortfall],
        sequence: u64,
    ) -> Result<(), WorldError> {
        let Some(bound) = self.economy.contracts.get(&contract) else {
            return Ok(());
        };
        let after = &bound.shortfalls;
        let recorded = after.as_slice() != before
            && (after.len() > before.len() || after.last() != before.last());
        let Some(row) = after.last().copied().filter(|_| recorded) else {
            return Ok(());
        };
        let Some(input) = self.fault_penalty_input(contract, sequence, row, self.tick)? else {
            return Ok(());
        };
        let ObligationCommand::Create { by, terms } = &input.command else {
            return Ok(());
        };
        let creditor = self
            .economy
            .account(terms.creditor)
            .map_err(WorldError::Economy)?
            .owner;
        if creditor == *by || !self.obligation_party_present(*by) {
            return Ok(());
        }
        ensure(
            !self.obligation_input_used(&input.input_id),
            WorldError::ConflictingInput,
        )?;
        self.apply_obligation_inner(input)?;
        Ok(())
    }

    /// Whether `receipt` is the penalty its name says a contract command
    /// charged at once: that command is on the journal at that tick for
    /// that contract, and the name gives exactly this debt.
    fn fault_penalty_valid(&self, receipt: &ObligationReceipt) -> Result<bool, WorldError> {
        let parsed = (|| {
            let (contract, rest) = receipt
                .input
                .input_id
                .strip_prefix(CONTRACT_PREFIX)?
                .split_once(FAULT_INFIX)?;
            let mut parts = rest.split(':');
            let sequence: u64 = parts.next()?.parse().ok()?;
            let side = match parts.next()? {
                "p" => ShortSide::Provider,
                "c" => ShortSide::Customer,
                _ => return None,
            };
            let cause = match parts.next()? {
                "s" => ShortCause::Shortage,
                "d" => ShortCause::Deferral,
                "l" => ShortCause::LostShipment,
                _ => return None,
            };
            let periods: u64 = parts.next()?.parse().ok()?;
            parts.next().is_none().then_some((
                ContractId(contract.parse().ok()?),
                sequence,
                Shortfall {
                    periods,
                    side,
                    cause,
                },
            ))
        })();
        let Some((contract, sequence, row)) = parsed else {
            return Ok(false);
        };
        let journal = &self.contract_journal;
        let commanded = sequence <= journal.folded
            || journal.receipts.iter().any(|command| {
                command.sequence == sequence
                    && command.contract == Some(contract)
                    && command.tick == receipt.tick
            });
        Ok(row.periods > 0
            && commanded
            && self
                .fault_penalty_input(contract, sequence, row, receipt.tick)?
                .as_ref()
                == Some(&receipt.input))
    }

    /// Turn the recorded shortfalls of a contract that just ended into debts.
    /// Runs inside the contract command's own transaction. A side that is
    /// gone, or that would owe itself, owes nothing.
    pub(super) fn create_contract_debts(&mut self, contract: ContractId) -> Result<(), WorldError> {
        for input in self.contract_debt_inputs(contract, self.tick)? {
            let ObligationCommand::Create { by, terms } = &input.command else {
                continue;
            };
            let creditor = self
                .economy
                .account(terms.creditor)
                .map_err(WorldError::Economy)?
                .owner;
            if creditor == *by || !self.obligation_party_present(*by) {
                continue;
            }
            ensure(
                !self.obligation_input_used(&input.input_id),
                WorldError::ConflictingInput,
            )?;
            self.apply_obligation_inner(input)?;
        }
        Ok(())
    }

    /// Every debt made in the name of a supply contract is one that
    /// contract's ending made: the contract ended at that tick and its
    /// recorded shortfalls give exactly that debt.
    pub(super) fn validate_contract_debts(&self) -> Result<(), WorldError> {
        let receipts = &self.obligation_journal.receipts;
        for (at, receipt) in receipts.iter().enumerate() {
            if receipt.input.source != CONTRACT_SOURCE {
                continue;
            }
            // What came back for a debt made good: that debt is settled, by
            // the receipt just before, and this is exactly its other half.
            if let Some(made_good) = receipt.input.input_id.strip_suffix(RETURN_SUFFIX) {
                let origin = contract_origin(&ObligationInput {
                    input_id: made_good.into(),
                    ..receipt.input.clone()
                })
                .ok_or(WorldError::InvalidReceipt)?;
                let before = at.checked_sub(1).and_then(|at| receipts.get(at));
                let settled = self.obligation_journal.obligations.iter().any(|debt| {
                    debt.contract == Some(origin)
                        && debt.status == ObligationStatus::Settled
                        && before.is_some_and(|before| {
                            before.obligation == debt.id && before.tick == receipt.tick
                        })
                });
                ensure(
                    settled
                        && self.contract_return_input(origin, receipt.tick)?.as_ref()
                            == Some(&receipt.input),
                    WorldError::InvalidReceipt,
                )?;
                continue;
            }
            if receipt.input.input_id.contains(FAULT_INFIX) {
                ensure(
                    self.fault_penalty_valid(receipt)?,
                    WorldError::InvalidReceipt,
                )?;
                continue;
            }
            let contract = receipt
                .input
                .input_id
                .strip_prefix(CONTRACT_PREFIX)
                .and_then(|rest| rest.split_once(':'))
                .and_then(|(contract, _)| contract.parse().ok())
                .map(ContractId)
                .ok_or(WorldError::InvalidReceipt)?;
            ensure(
                self.contract_ended_at(contract) == Some(receipt.tick)
                    && self
                        .contract_debt_inputs(contract, receipt.tick)?
                        .contains(&receipt.input),
                WorldError::InvalidReceipt,
            )?;
        }
        Ok(())
    }

    /// Record the wage a settled action left unpaid. Runs inside the action's
    /// own transaction.
    pub(super) fn create_deferred_wage(
        &mut self,
        wage: DeferredWage,
    ) -> Result<ObligationId, WorldError> {
        let by = self
            .economy
            .account(wage.payer)
            .map_err(WorldError::Economy)?
            .owner;
        let terms = wage.terms(self.tick)?;
        let input_id = action_input_id(wage.intent, wage.payout);
        ensure(
            !self.obligation_input_used(&input_id),
            WorldError::ConflictingInput,
        )?;
        self.apply_obligation_inner(ObligationInput {
            proof: input_id.clone(),
            input_id,
            observed_at: self.tick,
            source: ACTION_SOURCE.into(),
            command: ObligationCommand::Create { by, terms },
        })
        .map(|receipt| receipt.obligation)
    }

    /// Whether `obligation` is exactly the debt `wage` must have created when
    /// its action settled at `settled_at`.
    pub(super) fn deferred_wage_matches(
        &self,
        obligation: ObligationId,
        wage: DeferredWage,
        settled_at: Tick,
    ) -> bool {
        let Ok(expected) = wage.terms(settled_at) else {
            return false;
        };
        let input_id = action_input_id(wage.intent, wage.payout);
        self.obligation_journal.receipts.iter().any(|receipt| {
            receipt.obligation == obligation
                && receipt.tick == settled_at
                && receipt.input.input_id == input_id
                && receipt.input.source == ACTION_SOURCE
                && matches!(&receipt.input.command,
                    ObligationCommand::Create { terms, .. } if *terms == expected)
        })
    }

    /// Obligations created by deferred wages.
    pub(super) fn deferred_wage_count(&self) -> usize {
        self.obligation_journal
            .receipts
            .iter()
            .filter(|receipt| receipt.input.source == ACTION_SOURCE)
            .count()
    }

    fn apply_obligation_inner(
        &mut self,
        input: ObligationInput,
    ) -> Result<ObligationReceipt, WorldError> {
        ensure(
            input_shape_ok(&input) && input.observed_at == self.tick,
            WorldError::InvalidObservation,
        )?;
        let tick = self.tick;
        let ledger_before = self.economy.last_ledger_id().0;
        let mut ledger_ids = Vec::new();
        let mut authority_sequence = None;
        let (id, outcome) = match &input.command {
            command @ (ObligationCommand::Create { by, terms }
            | ObligationCommand::Impose { by, terms }) => {
                self.obligation_terms_ok(terms)?;
                let debtor = self
                    .economy
                    .account(terms.debtor)
                    .map_err(WorldError::Economy)?
                    .owner;
                let creditor = self
                    .economy
                    .account(terms.creditor)
                    .map_err(WorldError::Economy)?
                    .owner;
                // A debtor binds itself; only the declared issuer binds
                // another, and only to a tax.
                let bound = if matches!(command, ObligationCommand::Impose { .. }) {
                    creditor == *by
                        && terms.kind == ObligationKind::Tax
                        && self
                            .issuer(terms.resource)
                            .and_then(|issuer| self.economy.account(issuer).ok())
                            .is_some_and(|issuer| issuer.owner == *by)
                        && self.obligation_party_present(creditor)
                } else {
                    debtor == *by
                };
                ensure(
                    bound && debtor != creditor && self.obligation_party_present(debtor),
                    WorldError::InvalidBinding,
                )?;
                // An indexed debt needs a level already in force.
                let index_base = match terms.index {
                    Some(account) => Some(
                        level_at(
                            &self.obligation_journal.levels,
                            account,
                            terms.resource,
                            tick,
                        )
                        .ok_or(WorldError::InvalidBinding)?,
                    ),
                    None => None,
                };
                let id = u64::try_from(self.obligation_journal.obligations.len())
                    .ok()
                    .and_then(|count| count.checked_add(1))
                    .map(ObligationId)
                    .ok_or(WorldError::Overflow)?;
                self.obligation_journal.obligations.push(Obligation {
                    id,
                    terms: terms.clone(),
                    debtor_owner: debtor,
                    creditor_owner: creditor,
                    created_at: tick,
                    status: ObligationStatus::Open,
                    principal_outstanding: terms.principal,
                    interest_outstanding: Quantity::ZERO,
                    periods_accrued: 0,
                    index_base,
                    fee_charged: false,
                    servitude: None,
                    hostages: Vec::new(),
                    frozen_ticks: 0,
                    terms_served: 0,
                    contract: contract_origin(&input),
                });
                (id, ObligationOutcome::Created)
            }
            ObligationCommand::Pay { obligation, .. }
            | ObligationCommand::Garnish { obligation, .. }
            | ObligationCommand::Take { obligation, .. }
            | ObligationCommand::Harm { obligation, .. }
            | ObligationCommand::Slay { obligation, .. }
            | ObligationCommand::Abduct { obligation, .. }
            | ObligationCommand::Press { obligation, .. }
            | ObligationCommand::SentenceKin { obligation, .. }
            | ObligationCommand::GarnishServant { obligation, .. }
            | ObligationCommand::Offer { obligation, .. }
            | ObligationCommand::Contribute { obligation, .. }
            | ObligationCommand::Deliver { obligation, .. }
            | ObligationCommand::Free { obligation, .. }
            | ObligationCommand::Bind { obligation, .. }
            | ObligationCommand::Seize { obligation, .. }
            | ObligationCommand::Remit { obligation, .. }
            | ObligationCommand::Indenture { obligation, .. }
            | ObligationCommand::Leave { obligation, .. }
            | ObligationCommand::Flee { obligation, .. }
            | ObligationCommand::Recapture { obligation, .. }
            | ObligationCommand::Sentence { obligation, .. }
            | ObligationCommand::Discharge { obligation }
            | ObligationCommand::Expire { obligation, .. }
            | ObligationCommand::Default { obligation, .. }
            | ObligationCommand::WriteOff { obligation, .. } => {
                let mut record = self.obligation(*obligation)?.clone();
                let terms = record.terms.clone();
                let owner_of = |account| {
                    self.economy
                        .account(account)
                        .map(|account| account.owner)
                        .map_err(WorldError::Economy)
                };
                match &input.command {
                    command @ (ObligationCommand::Garnish { .. }
                    | ObligationCommand::Seize { .. }
                    | ObligationCommand::Remit { .. }
                    | ObligationCommand::Sentence { .. }
                    | ObligationCommand::SentenceKin { .. }
                    | ObligationCommand::GarnishServant { .. }
                    | ObligationCommand::Recapture { .. }
                    | ObligationCommand::Free { .. }) => {
                        let (executor, order, from, custody) =
                            forced(command).ok_or(WorldError::InvalidReceipt)?;
                        let debtor = owner_of(terms.debtor)?;
                        let standing = self
                            .forced_order_stands(command, &record, order, debtor, tick)
                            .ok_or(WorldError::InvalidLegalOrder)?;
                        ensure(
                            self.has_current_operational_authority(
                                executor,
                                Competency::ExecuteOrder,
                                &standing.jurisdiction,
                            ),
                            WorldError::InvalidLegalOrder,
                        )?;
                        // Goods leave an account of the debtor for an account
                        // of the executor; money is garnished, not seized.
                        let mut sound = true;
                        if let Some(from) = from {
                            sound &= owner_of(from)? == debtor;
                        }
                        if let Some(custody) = custody {
                            sound &= owner_of(custody)? == AccountOwner::Organization(executor);
                        }
                        if let ObligationCommand::Seize { good, .. } = command {
                            sound &= *good != terms.resource
                                && self.economy.catalogue.get(*good).is_some();
                        }
                        if let ObligationCommand::Sentence { employer, .. } = command {
                            sound &= self.can_serve(&terms, record.id, *employer);
                        }
                        if let ObligationCommand::SentenceKin {
                            servant, employer, ..
                        } = command
                        {
                            sound &= self.can_employ(*servant, *employer);
                        }
                        if let ObligationCommand::GarnishServant { from, .. } = command {
                            sound &= record
                                .servitude
                                .and_then(|served| served.servant)
                                .is_some_and(|servant| {
                                    owner_of(*from) == Ok(AccountOwner::Person(servant))
                                });
                        }
                        ensure(sound, WorldError::InvalidBinding)?;
                        authority_sequence = Some(self.current_authority_sequence());
                    }
                    ObligationCommand::Take { taker, hand, .. }
                    | ObligationCommand::Harm { taker, hand, .. }
                    | ObligationCommand::Slay { taker, hand, .. }
                    | ObligationCommand::Abduct { taker, hand, .. }
                    | ObligationCommand::Press { taker, hand, .. }
                    | ObligationCommand::Bind { taker, hand, .. } => {
                        if let ObligationCommand::Slay { victim, .. } = &input.command {
                            // A living person: the debtor, or a named member
                            // of the debtor's household. Never the hand.
                            let target = match (owner_of(terms.debtor)?, victim) {
                                (AccountOwner::Person(debtor), None) => Some(debtor),
                                // Nobody is killed for the debt of the dead.
                                (AccountOwner::Person(debtor), Some(kin)) => (self
                                    .are_kin(debtor, *kin)
                                    && self
                                        .people
                                        .get(&debtor)
                                        .is_some_and(|person| person.life == LifeState::Alive))
                                .then_some(*kin),
                                _ => None,
                            };
                            ensure(
                                target.is_some_and(|person| {
                                    person != *hand
                                        && self
                                            .people
                                            .get(&person)
                                            .is_some_and(|person| person.life == LifeState::Alive)
                                }),
                                WorldError::InvalidBinding,
                            )?;
                        }
                        if let ObligationCommand::Press {
                            victim, employer, ..
                        } = &input.command
                        {
                            ensure(
                                victim != hand && self.can_employ(*victim, *employer),
                                WorldError::InvalidBinding,
                            )?;
                        }
                        if let ObligationCommand::Abduct { victim, .. } = &input.command {
                            // A living member of the household of a living
                            // debtor, held by nobody, and never the hand.
                            let kin = match owner_of(terms.debtor)? {
                                AccountOwner::Person(debtor) => {
                                    debtor != *victim
                                        && self.are_kin(debtor, *victim)
                                        && self
                                            .obligation_party_present(AccountOwner::Person(debtor))
                                }
                                AccountOwner::Organization(_) => false,
                            };
                            ensure(
                                kin && victim != hand
                                    && self.obligation_party_present(AccountOwner::Person(*victim))
                                    && self.hostage_of(*victim).is_none(),
                                WorldError::InvalidBinding,
                            )?;
                        }
                        // No order and no authority: only that the taker is
                        // the creditor, and that its hand can act for it.
                        ensure(
                            owner_of(terms.creditor)? == *taker
                                && self.obligation_party_present(*taker)
                                && self.can_take_for(*taker, *hand),
                            WorldError::InvalidBinding,
                        )?;
                        if let ObligationCommand::Take {
                            from: Some(from), ..
                        } = &input.command
                        {
                            // Kin liability: a living relative's account.
                            let kin = match (owner_of(terms.debtor)?, owner_of(*from)?) {
                                (AccountOwner::Person(debtor), AccountOwner::Person(kin)) => {
                                    self.are_kin(debtor, kin)
                                        && self.obligation_party_present(AccountOwner::Person(kin))
                                }
                                _ => false,
                            };
                            ensure(kin, WorldError::InvalidBinding)?;
                        }
                        if let ObligationCommand::Bind { employer, .. } = &input.command {
                            // A living person not yet bound, and an account
                            // of an organization that can employ.
                            let free = match owner_of(terms.debtor)? {
                                AccountOwner::Person(victim) => {
                                    victim != *hand
                                        && self
                                            .obligation_party_present(AccountOwner::Person(victim))
                                        && self.bound_employer(victim).is_none()
                                }
                                AccountOwner::Organization(_) => false,
                            };
                            let employs =
                                self.economy.accounts.get(employer).is_some_and(|account| {
                                    matches!(account.owner, AccountOwner::Organization(_))
                                        && self.obligation_party_present(account.owner)
                                });
                            ensure(free && employs, WorldError::InvalidBinding)?;
                        }
                        if let ObligationCommand::Harm {
                            severity,
                            heal_ticks,
                            victim,
                            ..
                        } = &input.command
                        {
                            // A real injury to a living person: the debtor,
                            // or a named member of the debtor's household.
                            let target = match (owner_of(terms.debtor)?, victim) {
                                (AccountOwner::Person(debtor), None) => Some(debtor),
                                (AccountOwner::Person(debtor), Some(kin)) => {
                                    self.are_kin(debtor, *kin).then_some(*kin)
                                }
                                _ => None,
                            };
                            ensure(
                                (1..=100).contains(severity)
                                    && *heal_ticks > 0
                                    && target.is_some_and(|person| {
                                        person != *hand
                                            && self.obligation_party_present(AccountOwner::Person(
                                                person,
                                            ))
                                    }),
                                WorldError::InvalidBinding,
                            )?;
                        }
                    }
                    ObligationCommand::Discharge { .. } => {}
                    ObligationCommand::Offer { by, employer, .. } => {
                        // A living hostage bound to nobody, and an account
                        // of an organization that can employ. That they are
                        // held over this debt the transition checks.
                        let free = match by {
                            AccountOwner::Person(person) => {
                                self.obligation_party_present(*by)
                                    && self.bound_employer(*person).is_none()
                            }
                            AccountOwner::Organization(_) => false,
                        };
                        let employs = self.economy.accounts.get(employer).is_some_and(|account| {
                            matches!(account.owner, AccountOwner::Organization(_))
                                && self.obligation_party_present(account.owner)
                        });
                        ensure(free && employs, WorldError::InvalidBinding)?;
                    }
                    ObligationCommand::Deliver { by, from, .. } => {
                        ensure(
                            owner_of(terms.debtor)? == *by
                                && owner_of(*from)? == *by
                                && self.obligation_party_present(*by),
                            WorldError::InvalidBinding,
                        )?;
                    }
                    ObligationCommand::Contribute { by, from, .. } => {
                        let serves = record
                            .servitude
                            .and_then(|served| served.servant)
                            .is_some_and(|servant| AccountOwner::Person(servant) == *by);
                        ensure(
                            serves && owner_of(*from)? == *by && self.obligation_party_present(*by),
                            WorldError::InvalidBinding,
                        )?;
                    }
                    ObligationCommand::Pay { by, .. }
                    | ObligationCommand::Indenture { by, .. }
                    | ObligationCommand::Leave { by, .. }
                    | ObligationCommand::Flee { by, .. }
                    | ObligationCommand::Default { by, .. }
                    | ObligationCommand::Expire { by, .. }
                    | ObligationCommand::WriteOff { by, .. } => {
                        if let ObligationCommand::Indenture { employer, .. } = &input.command {
                            ensure(
                                self.can_serve(&terms, record.id, *employer),
                                WorldError::InvalidBinding,
                            )?;
                        }
                        let acting = match input.command {
                            ObligationCommand::Pay { .. }
                            | ObligationCommand::Indenture { .. }
                            | ObligationCommand::Leave { .. }
                            | ObligationCommand::Flee { .. } => terms.debtor,
                            _ => terms.creditor,
                        };
                        // Whoever serves in the debtor's place leaves for
                        // themself.
                        let owner = match (&input.command, record.servitude) {
                            (
                                ObligationCommand::Leave { .. } | ObligationCommand::Flee { .. },
                                Some(Servitude {
                                    servant: Some(servant),
                                    ..
                                }),
                            ) => AccountOwner::Person(servant),
                            _ => owner_of(acting)?,
                        };
                        ensure(
                            owner == *by && self.obligation_party_present(owner),
                            WorldError::InvalidBinding,
                        )?;
                    }
                    ObligationCommand::Create { .. } | ObligationCommand::Impose { .. } => {
                        return Err(WorldError::InvalidReceipt);
                    }
                }
                let step = self.obligation_step(terms.resource)?;
                let (from, to, resource) = movement(&input.command, &terms);
                let available = self
                    .economy
                    .try_available(from, resource)
                    .map_err(WorldError::Economy)?;
                let outcome = transition(
                    &mut record,
                    &input.command,
                    tick,
                    step,
                    available,
                    &self.obligation_journal.levels,
                )?;
                let moved = match outcome {
                    ObligationOutcome::Paid {
                        principal,
                        interest,
                    } => Some(quantity(
                        i128::from(principal.scaled()) + i128::from(interest.scaled()),
                    )?),
                    ObligationOutcome::Seized { amount } => Some(amount),
                    _ => None,
                };
                if let Some(amount) = moved {
                    let rows = self.economy.ledger.len();
                    self.economy
                        .transfer(from, to, resource, amount, tick)
                        .map_err(WorldError::Economy)?;
                    ensure(
                        rows.checked_add(1) == Some(self.economy.ledger.len()),
                        WorldError::InvalidReceipt,
                    )?;
                    ledger_ids.push(
                        self.economy
                            .ledger
                            .last()
                            .ok_or(WorldError::InvalidReceipt)?
                            .id,
                    );
                }
                if let (
                    ObligationCommand::Harm {
                        severity,
                        heal_ticks,
                        victim: named,
                        ..
                    },
                    AccountOwner::Person(debtor),
                ) = (
                    &input.command,
                    self.economy
                        .accounts
                        .get(&terms.debtor)
                        .ok_or(WorldError::InvalidBinding)?
                        .owner,
                ) {
                    let until = tick
                        .get()
                        .checked_add(*heal_ticks)
                        .map(Tick::new)
                        .ok_or(WorldError::Overflow)?;
                    let victim = named.unwrap_or(debtor);
                    self.people
                        .get_mut(&victim)
                        .ok_or(WorldError::InvalidBinding)?
                        .injure(*severity, until)
                        .map_err(WorldError::People)?;
                }
                if let (
                    ObligationCommand::Slay { victim: named, .. },
                    AccountOwner::Person(debtor),
                ) = (
                    &input.command,
                    self.economy
                        .accounts
                        .get(&terms.debtor)
                        .ok_or(WorldError::InvalidBinding)?
                        .owner,
                ) {
                    self.apply_status_inner(super::StatusObservation {
                        input_id: format!("slay:{}", input.input_id),
                        subject: named.unwrap_or(debtor),
                        observed_at: tick,
                        change: super::LifeChange::Dead,
                        source: input.source.clone(),
                        proof: input.proof.clone(),
                    })?;
                }
                let index = usize::try_from(obligation.0 - 1).map_err(|_| WorldError::Overflow)?;
                self.obligation_journal.obligations[index] = record;
                (*obligation, outcome)
            }
        };
        let folded = self
            .checkpoint
            .as_ref()
            .map_or(0, |record| record.obligations.receipts);
        let sequence = u64::try_from(self.obligation_journal.receipts.len())
            .ok()
            .and_then(|count| count.checked_add(1))
            .and_then(|count| count.checked_add(folded))
            .ok_or(WorldError::Overflow)?;
        let receipt = ObligationReceipt {
            sequence,
            input,
            tick,
            obligation: id,
            outcome,
            ledger_ids,
            ledger_before,
            ownership_sequence: max_ownership_sequence(&self.economy),
            authority_sequence,
        };
        if let Some(offence) = self.offence_of(&receipt)? {
            self.obligation_journal.offences.push(offence);
        }
        self.obligation_journal.receipts.push(receipt.clone());
        if !matches!(receipt.outcome, ObligationOutcome::Created) {
            self.revive_exchange(id)?;
        }
        Ok(receipt)
    }

    /// Replays every receipt from the terms: the stored records, each outcome
    /// and each payment row must be exactly what the commands produce.
    pub(super) fn validate_obligations(&self) -> Result<(), WorldError> {
        let store = &self.obligation_journal;
        let opening = self.checkpoint.as_ref().map(|record| &record.obligations);
        let invalid = WorldError::InvalidReceipt;
        if store.is_empty() {
            return ensure(opening.is_none_or(ObligationOpening::is_empty), invalid);
        }
        let mut allowance_tick = Tick::ZERO;
        let mut allowance_ownership = 0u64;
        let mut allowance_inputs = BTreeSet::new();
        for (index, record) in store.allowances.iter().enumerate() {
            let sequence = u64::try_from(index).ok().and_then(|n| n.checked_add(1));
            ensure(
                sequence == Some(record.sequence)
                    && allowance_shape_ok(&record.input)
                    && allowance_inputs.insert(record.input.input_id.as_str())
                    && record.input.observed_at == record.tick
                    && (allowance_tick..=self.tick).contains(&record.tick)
                    && (allowance_ownership..=max_ownership_sequence(&self.economy))
                        .contains(&record.ownership_sequence)
                    && self.owner_at_sequence(record.input.account, record.ownership_sequence)?
                        == record.input.by
                    && self.economy.catalogue.get(record.input.resource).is_some()
                    && (record.input.terms.is_some()
                        || (record.used_amount == Quantity::ZERO && record.used_payouts == 0)),
                invalid.clone(),
            )?;
            allowance_tick = record.tick;
            allowance_ownership = record.ownership_sequence;
            // The record in force must state exactly what it has used.
            if self.active_wage_allowance_index(record.input.account, record.input.resource)
                == Some(index)
            {
                // Wages whose receipts a checkpoint folded are in its summary.
                let folded = opening
                    .and_then(|opening| opening.allowance_use.get(&record.sequence))
                    .map_or((Quantity::ZERO, 0), |used| (used.amount, used.payouts));
                let (amount, payouts) = self.cash_wages_since(
                    record.input.account,
                    record.input.resource,
                    record.tick,
                )?;
                ensure(
                    amount.checked_add(folded.0) == Some(record.used_amount)
                        && payouts.checked_add(folded.1) == Some(record.used_payouts),
                    invalid.clone(),
                )?;
            }
        }
        let mut deferral_tick = Tick::ZERO;
        let mut deferral_ownership = 0u64;
        let mut deferral_inputs = BTreeSet::new();
        for (index, record) in store.deferrals.iter().enumerate() {
            let sequence = u64::try_from(index).ok().and_then(|n| n.checked_add(1));
            ensure(
                sequence == Some(record.sequence)
                    && deferral_shape_ok(&record.input)
                    && deferral_inputs.insert(record.input.input_id.as_str())
                    && !allowance_inputs.contains(record.input.input_id.as_str())
                    && record.input.observed_at == record.tick
                    && (deferral_tick..=self.tick).contains(&record.tick)
                    && (deferral_ownership..=max_ownership_sequence(&self.economy))
                        .contains(&record.ownership_sequence)
                    && self.owner_at_sequence(record.input.account, record.ownership_sequence)?
                        == record.input.by,
                invalid.clone(),
            )?;
            deferral_tick = record.tick;
            deferral_ownership = record.ownership_sequence;
        }
        let mut level_tick = Tick::ZERO;
        let mut level_ownership = 0u64;
        let mut level_inputs = BTreeSet::new();
        for (index, record) in store.levels.iter().enumerate() {
            let sequence = u64::try_from(index).ok().and_then(|n| n.checked_add(1));
            ensure(
                sequence == Some(record.sequence)
                    && level_shape_ok(&record.input)
                    && level_inputs.insert(record.input.input_id.as_str())
                    && !allowance_inputs.contains(record.input.input_id.as_str())
                    && !deferral_inputs.contains(record.input.input_id.as_str())
                    && record.input.observed_at == record.tick
                    && (level_tick..=self.tick).contains(&record.tick)
                    && (level_ownership..=max_ownership_sequence(&self.economy))
                        .contains(&record.ownership_sequence)
                    && self.owner_at_sequence(record.input.account, record.ownership_sequence)?
                        == record.input.by
                    && self.economy.catalogue.get(record.input.resource).is_some(),
                invalid.clone(),
            )?;
            level_tick = record.tick;
            level_ownership = record.ownership_sequence;
        }
        if let Some(record) = &self.checkpoint {
            let through = record.through_tick;
            ensure(
                record.obligations.tick <= through
                    && store
                        .receipts
                        .first()
                        .is_none_or(|receipt| receipt.tick > through)
                    // Folded use belongs to an allowance still in force that
                    // was declared by the boundary.
                    && record.obligations.allowance_use.iter().all(|(sequence, used)| {
                        used.payouts > 0
                            && sequence
                                .checked_sub(1)
                                .and_then(|at| usize::try_from(at).ok())
                                .and_then(|at| Some((at, store.allowances.get(at)?)))
                                .is_some_and(|(at, allowance)| {
                                    allowance.tick <= through
                                        && self.active_wage_allowance_index(
                                            allowance.input.account,
                                            allowance.input.resource,
                                        ) == Some(at)
                                })
                    }),
                invalid.clone(),
            )?;
        }
        let records = self.replay_obligations(opening, &store.receipts)?;
        ensure(records == store.obligations, invalid)?;
        self.validate_offences()
    }

    /// The obligation records `receipts` produce, starting from `opening`:
    /// each outcome and each payment row must be exactly what the commands
    /// produce.
    fn replay_obligations(
        &self,
        opening: Option<&ObligationOpening>,
        receipts: &[ObligationReceipt],
    ) -> Result<Vec<Obligation>, WorldError> {
        let store = &self.obligation_journal;
        let invalid = WorldError::InvalidReceipt;
        let deferral_inputs: BTreeSet<&str> = store
            .deferrals
            .iter()
            .map(|record| record.input.input_id.as_str())
            .collect();
        let allowance_inputs: BTreeSet<&str> = store
            .allowances
            .iter()
            .map(|record| record.input.input_id.as_str())
            .collect();
        let level_inputs: BTreeSet<&str> = store
            .levels
            .iter()
            .map(|record| record.input.input_id.as_str())
            .collect();
        let ledger = &self.economy.ledger;
        let tail = self.economy.max_ledger_id().0;
        let top_ownership = max_ownership_sequence(&self.economy);
        let mut records: Vec<Obligation> = Vec::new();
        let (mut last_tick, mut last_ledger, mut last_ownership) = (Tick::ZERO, 0u64, 0u64);
        let mut folded = 0u64;
        // ADR-0007: after a checkpoint the replay resumes from the debts as
        // they stood at the boundary. A debt closed by then never changes
        // again, so its stored record is its record at the boundary.
        if let Some(opening) = opening {
            ensure(
                (opening.receipts > 0
                    || (opening.obligations == 0
                        && opening.tick == Tick::ZERO
                        && opening.ledger == 0
                        && opening.ownership_sequence == 0))
                    && opening.obligations <= opening.receipts
                    && opening.ledger <= tail
                    && opening.ownership_sequence <= top_ownership
                    && opening
                        .open
                        .keys()
                        .all(|id| (1..=opening.obligations).contains(&id.0)),
                invalid.clone(),
            )?;
            for number in 1..=opening.obligations {
                let id = ObligationId(number);
                let carried = opening.open.get(&id);
                let record = match carried {
                    Some(record) => record,
                    None => self.obligation(id).map_err(|_| invalid.clone())?,
                };
                ensure(
                    record.id == id
                        && record.created_at <= opening.tick
                        && record.status.closed() == carried.is_none(),
                    invalid.clone(),
                )?;
                records.push(record.clone());
            }
            folded = opening.receipts;
            last_tick = opening.tick;
            last_ledger = opening.ledger;
            last_ownership = opening.ownership_sequence;
        }
        let mut sweep = AvailableSweep::new(self);
        let mut inputs = BTreeSet::new();
        let mut claimed = BTreeSet::new();
        let mut steps = BTreeMap::new();
        for (index, receipt) in receipts.iter().enumerate() {
            let sequence = u64::try_from(index)
                .ok()
                .and_then(|n| n.checked_add(1))
                .and_then(|n| n.checked_add(folded));
            ensure(
                sequence == Some(receipt.sequence)
                    && input_shape_ok(&receipt.input)
                    && inputs.insert(receipt.input.input_id.as_str())
                    && !deferral_inputs.contains(receipt.input.input_id.as_str())
                    && !allowance_inputs.contains(receipt.input.input_id.as_str())
                    && !level_inputs.contains(receipt.input.input_id.as_str())
                    && (receipt.input.source == ACTION_SOURCE)
                        == receipt.input.input_id.starts_with(ACTION_PREFIX)
                    && (receipt.input.source == CONTRACT_SOURCE)
                        == receipt.input.input_id.starts_with(CONTRACT_PREFIX)
                    && (!reserved(&receipt.input.source, "")
                        || matches!(receipt.input.command, ObligationCommand::Create { .. }))
                    && receipt.input.observed_at == receipt.tick
                    && (last_tick..=self.tick).contains(&receipt.tick)
                    && (last_ledger..=tail).contains(&receipt.ledger_before)
                    && (last_ownership..=top_ownership).contains(&receipt.ownership_sequence),
                invalid.clone(),
            )?;
            let owner_then = |account| self.owner_at_sequence(account, receipt.ownership_sequence);
            let outcome = match &receipt.input.command {
                command @ (ObligationCommand::Create { by, terms }
                | ObligationCommand::Impose { by, terms }) => {
                    let bound = if matches!(command, ObligationCommand::Impose { .. }) {
                        // The creditor's owner held the declared issuer by then.
                        let issuer = self
                            .issuer_since(terms.resource)
                            .filter(|(_, tick)| *tick <= receipt.tick)
                            .ok_or(invalid.clone())?
                            .0;
                        owner_then(terms.creditor)? == *by
                            && terms.kind == ObligationKind::Tax
                            && owner_then(issuer)? == *by
                    } else {
                        owner_then(terms.debtor)? == *by
                    };
                    let id = u64::try_from(records.len())
                        .ok()
                        .and_then(|count| count.checked_add(1))
                        .map(ObligationId);
                    let (debtor, creditor) =
                        (owner_then(terms.debtor)?, owner_then(terms.creditor)?);
                    ensure(
                        id == Some(receipt.obligation)
                            && bound
                            && debtor != creditor
                            && well_formed(&terms.cause)
                            && terms.debtor != terms.creditor
                            && terms.principal > Quantity::ZERO
                            && terms.due_at >= receipt.tick
                            && interest_ok(terms.interest)
                            && self.arrears_ok(terms)
                            && self
                                .economy
                                .catalogue
                                .validate_transfer(terms.resource, terms.principal)
                                .is_ok(),
                        invalid.clone(),
                    )?;
                    let index_base = match terms.index {
                        Some(account) => Some(
                            level_at(&store.levels, account, terms.resource, receipt.tick)
                                .ok_or(invalid.clone())?,
                        ),
                        None => None,
                    };
                    records.push(Obligation {
                        id: receipt.obligation,
                        terms: terms.clone(),
                        debtor_owner: debtor,
                        creditor_owner: creditor,
                        created_at: receipt.tick,
                        status: ObligationStatus::Open,
                        principal_outstanding: terms.principal,
                        interest_outstanding: Quantity::ZERO,
                        periods_accrued: 0,
                        index_base,
                        fee_charged: false,
                        servitude: None,
                        hostages: Vec::new(),
                        frozen_ticks: 0,
                        terms_served: 0,
                        contract: contract_origin(&receipt.input),
                    });
                    ObligationOutcome::Created
                }
                command @ (ObligationCommand::Pay { obligation, .. }
                | ObligationCommand::Garnish { obligation, .. }
                | ObligationCommand::Take { obligation, .. }
                | ObligationCommand::Harm { obligation, .. }
                | ObligationCommand::Slay { obligation, .. }
                | ObligationCommand::Abduct { obligation, .. }
                | ObligationCommand::Press { obligation, .. }
                | ObligationCommand::SentenceKin { obligation, .. }
                | ObligationCommand::GarnishServant { obligation, .. }
                | ObligationCommand::Offer { obligation, .. }
                | ObligationCommand::Contribute { obligation, .. }
                | ObligationCommand::Deliver { obligation, .. }
                | ObligationCommand::Free { obligation, .. }
                | ObligationCommand::Bind { obligation, .. }
                | ObligationCommand::Seize { obligation, .. }
                | ObligationCommand::Remit { obligation, .. }
                | ObligationCommand::Indenture { obligation, .. }
                | ObligationCommand::Leave { obligation, .. }
                | ObligationCommand::Flee { obligation, .. }
                | ObligationCommand::Recapture { obligation, .. }
                | ObligationCommand::Sentence { obligation, .. }
                | ObligationCommand::Discharge { obligation }
                | ObligationCommand::Expire { obligation, .. }
                | ObligationCommand::Default { obligation, .. }
                | ObligationCommand::WriteOff { obligation, .. }) => {
                    let record = obligation
                        .0
                        .checked_sub(1)
                        .and_then(|at| usize::try_from(at).ok())
                        .and_then(|at| records.get_mut(at))
                        .ok_or(invalid.clone())?;
                    let terms = record.terms.clone();
                    let authorized = match command {
                        ObligationCommand::Garnish { .. }
                        | ObligationCommand::Seize { .. }
                        | ObligationCommand::Remit { .. }
                        | ObligationCommand::Sentence { .. }
                        | ObligationCommand::SentenceKin { .. }
                        | ObligationCommand::GarnishServant { .. }
                        | ObligationCommand::Recapture { .. }
                        | ObligationCommand::Free { .. } => {
                            let (executor, order, from, custody) =
                                forced(command).ok_or(invalid.clone())?;
                            let debtor = owner_then(terms.debtor)?;
                            let mut sound = true;
                            if let Some(from) = from {
                                sound &= owner_then(from)? == debtor;
                            }
                            if let Some(custody) = custody {
                                sound &=
                                    owner_then(custody)? == AccountOwner::Organization(executor);
                            }
                            if let ObligationCommand::Seize { good, .. } = command {
                                sound &= *good != terms.resource
                                    && self.economy.catalogue.get(*good).is_some();
                            }
                            if let ObligationCommand::GarnishServant { from, .. } = command {
                                let servant = record.servitude.and_then(|served| served.servant);
                                sound &= servant.is_some_and(|servant| {
                                    owner_then(*from) == Ok(AccountOwner::Person(servant))
                                });
                            }
                            sound
                                && receipt.authority_sequence.is_some_and(|sequence| {
                                    self.authority_sequence_matches_tick(sequence, receipt.tick)
                                        && self
                                            .forced_order_stands(
                                                command,
                                                record,
                                                order,
                                                debtor,
                                                receipt.tick,
                                            )
                                            .is_some_and(|standing| {
                                                self.has_operational_authority_at(
                                                    executor,
                                                    Competency::ExecuteOrder,
                                                    &standing.jurisdiction,
                                                    sequence,
                                                )
                                            })
                                })
                        }
                        ObligationCommand::Take { taker, .. }
                        | ObligationCommand::Harm { taker, .. }
                        | ObligationCommand::Slay { taker, .. }
                        | ObligationCommand::Abduct { taker, .. }
                        | ObligationCommand::Press { taker, .. }
                        | ObligationCommand::Bind { taker, .. } => {
                            owner_then(terms.creditor)? == *taker
                        }
                        ObligationCommand::Leave { by, .. }
                        | ObligationCommand::Flee { by, .. } => {
                            match record.servitude.and_then(|served| served.servant) {
                                Some(servant) => AccountOwner::Person(servant) == *by,
                                None => owner_then(terms.debtor)? == *by,
                            }
                        }
                        ObligationCommand::Offer { by, .. } => {
                            matches!(by, AccountOwner::Person(_))
                        }
                        ObligationCommand::Deliver { by, from, .. } => {
                            owner_then(*from)? == *by && owner_then(terms.debtor)? == *by
                        }
                        ObligationCommand::Contribute { by, from, .. } => {
                            owner_then(*from)? == *by
                                && record
                                    .servitude
                                    .and_then(|served| served.servant)
                                    .is_some_and(|servant| AccountOwner::Person(servant) == *by)
                        }
                        ObligationCommand::Pay { by, .. }
                        | ObligationCommand::Indenture { by, .. } => {
                            owner_then(terms.debtor)? == *by
                        }
                        ObligationCommand::Discharge { .. } => true,
                        ObligationCommand::Default { by, .. }
                        | ObligationCommand::Expire { by, .. }
                        | ObligationCommand::WriteOff { by, .. } => {
                            owner_then(terms.creditor)? == *by
                        }
                        ObligationCommand::Create { .. } | ObligationCommand::Impose { .. } => {
                            false
                        }
                    };
                    ensure(
                        *obligation == receipt.obligation
                            && authorized
                            && receipt.authority_sequence.is_some() == forced(command).is_some(),
                        invalid.clone(),
                    )?;
                    let step = match steps.get(&terms.resource) {
                        Some(step) => *step,
                        None => {
                            let step = self.obligation_step(terms.resource)?;
                            steps.insert(terms.resource, step);
                            step
                        }
                    };
                    let (from, to, moving) = movement(command, &terms);
                    let available = sweep
                        .available_at(self, from, receipt.ledger_before)?
                        .into_iter()
                        .find(|(resource, _)| *resource == moving)
                        .map_or(Quantity::ZERO, |(_, amount)| amount);
                    let outcome = transition(
                        record,
                        command,
                        receipt.tick,
                        step,
                        available,
                        &store.levels,
                    )
                    .map_err(|_| invalid.clone())?;
                    let moved = match outcome {
                        ObligationOutcome::Paid {
                            principal,
                            interest,
                        } => Some(quantity(
                            i128::from(principal.scaled()) + i128::from(interest.scaled()),
                        )?),
                        ObligationOutcome::Seized { amount } => Some(amount),
                        _ => None,
                    };
                    if let Some(amount) = moved {
                        let row = match receipt.ledger_ids.as_slice() {
                            [id] => ledger
                                .binary_search_by_key(id, |entry| entry.id)
                                .ok()
                                .map(|at| &ledger[at])
                                .or_else(|| ledger.iter().find(|entry| entry.id == *id)),
                            _ => None,
                        }
                        .ok_or(invalid.clone())?;
                        ensure(
                            row.id.0 > receipt.ledger_before
                                && claimed.insert(row.id)
                                && row.movement == LedgerMovement::Transfer
                                && row.operation == "transfer"
                                && row.tick == receipt.tick
                                && row.from == Some(from)
                                && row.to == Some(to)
                                && row.resource == moving
                                && row.quantity == amount,
                            invalid.clone(),
                        )?;
                    }
                    outcome
                }
            };
            ensure(
                outcome == receipt.outcome
                    && receipt.authority_sequence.is_some()
                        == forced(&receipt.input.command).is_some()
                    && (matches!(
                        outcome,
                        ObligationOutcome::Paid { .. } | ObligationOutcome::Seized { .. }
                    ) || receipt.ledger_ids.is_empty()),
                invalid.clone(),
            )?;
            last_tick = receipt.tick;
            last_ledger = receipt
                .ledger_ids
                .last()
                .map_or(receipt.ledger_before, |id| id.0);
            last_ownership = receipt.ownership_sequence;
        }
        Ok(records)
    }

    /// ADR-0007: move every receipt at or before `through` out of the journal
    /// and record the debts as they stood after the last of them. Runs while
    /// the ledger rows those receipts claim are still present.
    pub(super) fn fold_obligation_receipts(
        &mut self,
        through: Tick,
        opening: &mut ObligationOpening,
    ) -> Result<Vec<ObligationReceipt>, WorldError> {
        let count = self
            .obligation_journal
            .receipts
            .partition_point(|receipt| receipt.tick <= through);
        if count == 0 {
            return Ok(Vec::new());
        }
        let records =
            self.replay_obligations(Some(opening), &self.obligation_journal.receipts[..count])?;
        let receipts: Vec<ObligationReceipt> =
            self.obligation_journal.receipts.drain(..count).collect();
        let last = receipts.last().ok_or(WorldError::InvalidReceipt)?;
        opening.receipts = u64::try_from(count)
            .ok()
            .and_then(|count| opening.receipts.checked_add(count))
            .ok_or(WorldError::Overflow)?;
        opening.obligations = u64::try_from(records.len()).map_err(|_| WorldError::Overflow)?;
        opening.tick = last.tick;
        opening.ledger = last.ledger_ids.last().map_or(last.ledger_before, |id| id.0);
        opening.ownership_sequence = last.ownership_sequence;
        opening.open = records
            .into_iter()
            .filter(|record| !record.status.closed())
            .map(|record| (record.id, record))
            .collect();
        Ok(receipts)
    }

    /// What each wage allowance in force has used, by record sequence.
    pub(super) fn wage_allowance_marks(&self) -> Result<AllowanceMarks, WorldError> {
        let mut marks = Vec::new();
        for (index, record) in self.obligation_journal.allowances.iter().enumerate() {
            let (account, resource) = (record.input.account, record.input.resource);
            if self.active_wage_allowance_index(account, resource) == Some(index) {
                marks.push((
                    record.sequence,
                    self.cash_wages_since(account, resource, record.tick)?,
                ));
            }
        }
        Ok(marks)
    }

    /// ADR-0007: `before` is `wage_allowance_marks` taken before the action
    /// receipts were folded; what they no longer show is carried by the
    /// summary.
    pub(super) fn fold_wage_allowance_use(
        &self,
        before: AllowanceMarks,
        opening: &mut ObligationOpening,
    ) -> Result<(), WorldError> {
        let after = self.wage_allowance_marks()?;
        for ((sequence, was), (_, now)) in before.into_iter().zip(after) {
            let payouts = was.1.checked_sub(now.1).ok_or(WorldError::InvalidReceipt)?;
            if payouts == 0 {
                continue;
            }
            let amount = was.0.checked_sub(now.0).ok_or(WorldError::InvalidReceipt)?;
            let used = opening
                .allowance_use
                .entry(sequence)
                .or_insert(AllowanceUse {
                    amount: Quantity::ZERO,
                    payouts: 0,
                });
            used.amount = used
                .amount
                .checked_add(amount)
                .ok_or(WorldError::Overflow)?;
            used.payouts = used
                .payouts
                .checked_add(payouts)
                .ok_or(WorldError::Overflow)?;
        }
        Ok(())
    }
}
