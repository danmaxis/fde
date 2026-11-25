//! The issuer of a resource.
//!
//! A world needs no issuer. Once an owner declares one of its accounts the
//! issuer of a resource, new units of that resource enter the world only
//! through that account's receipted `issue`, and the issuer may `retire` units
//! it holds. Each act is one ledger row claimed by exactly one receipt. Why
//! and how much is host policy: `channel` is recorded, never interpreted.

use std::collections::{BTreeMap, BTreeSet};

use fde_types::{Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::{ensure, max_ownership_sequence, well_formed};
use super::{World, WorldError};
use crate::economy::{AccountId, AccountOwner, LedgerId, LedgerMovement};

const ISSUE_CAUSE: &str = "issue";

/// The declared ground for an act of the issuer. A label for policy and audit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssuerChannel {
    Rule,
    Discretion,
    Reserve,
    Credit,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum IssuerCommand {
    /// `account` becomes the issuer of `resource`. At most once per resource.
    Declare {
        account: AccountId,
        resource: ResourceId,
    },
    /// Create `amount` on the issuer account.
    Issue {
        resource: ResourceId,
        amount: Quantity,
        channel: IssuerChannel,
    },
    /// Destroy `amount` held by the issuer account.
    Retire {
        resource: ResourceId,
        amount: Quantity,
        channel: IssuerChannel,
    },
}

impl IssuerCommand {
    fn resource(&self) -> ResourceId {
        match self {
            Self::Declare { resource, .. }
            | Self::Issue { resource, .. }
            | Self::Retire { resource, .. } => *resource,
        }
    }
}

/// `by` must own the issuer account.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssuerInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub by: AccountOwner,
    pub command: IssuerCommand,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssuerReceipt {
    pub sequence: u64,
    pub input: IssuerInput,
    pub tick: Tick,
    /// The issuer account the act concerns.
    pub account: AccountId,
    /// The one row of an issue or retirement; empty for a declaration.
    pub ledger_ids: Vec<LedgerId>,
    pub ledger_before: u64,
    pub ownership_sequence: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct IssuerStore {
    receipts: Vec<IssuerReceipt>,
}

impl IssuerStore {
    pub(super) fn is_empty(&self) -> bool {
        self.receipts.is_empty()
    }

    pub(super) fn ledger_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.receipts
            .iter()
            .flat_map(|receipt| receipt.ledger_ids.iter().map(|id| id.0))
    }
}

fn shape_ok(input: &IssuerInput) -> bool {
    [&input.input_id, &input.source, &input.proof]
        .into_iter()
        .all(|text| well_formed(text))
}

impl World {
    pub fn issuer_receipts(&self) -> &[IssuerReceipt] {
        &self.issuer_journal.receipts
    }

    /// The declared issuer account of `resource`, if any.
    pub fn issuer(&self, resource: ResourceId) -> Option<AccountId> {
        self.issuer_journal.receipts.iter().find_map(|receipt| {
            matches!(receipt.input.command, IssuerCommand::Declare { resource: declared, .. }
                if declared == resource)
            .then_some(receipt.account)
        })
    }

    /// Apply one issuer command. An identical resend returns the stored
    /// receipt; a different payload under the same `input_id` conflicts.
    pub fn apply_issuer(&mut self, input: IssuerInput) -> Result<IssuerReceipt, WorldError> {
        if let Some(previous) = self
            .issuer_journal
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
        self.transaction(|world| {
            ensure(
                shape_ok(&input) && input.observed_at == world.tick,
                WorldError::InvalidObservation,
            )?;
            let tick = world.tick;
            let ledger_before = world.economy.ledger.last().map_or(0, |entry| entry.id.0);
            let rows = world.economy.ledger.len();
            let declared = world.issuer(input.command.resource());
            let account = match &input.command {
                IssuerCommand::Declare { account, resource } => {
                    ensure(
                        declared.is_none()
                            && world
                                .economy
                                .catalogue
                                .get(*resource)
                                .is_some_and(|definition| definition.transferable),
                        WorldError::InvalidBinding,
                    )?;
                    *account
                }
                IssuerCommand::Issue { .. } | IssuerCommand::Retire { .. } => {
                    declared.ok_or(WorldError::InvalidReference)?
                }
            };
            let owner = world
                .economy
                .account(account)
                .map_err(WorldError::Economy)?
                .owner;
            ensure(
                owner == input.by
                    && matches!(owner, AccountOwner::Organization(id) if world
                        .institutions
                        .organizations
                        .get(&id)
                        .is_some_and(|organization| !organization.dissolved)),
                WorldError::InvalidBinding,
            )?;
            match &input.command {
                IssuerCommand::Declare { .. } => {}
                IssuerCommand::Issue {
                    resource, amount, ..
                } => {
                    ensure(*amount > Quantity::ZERO, WorldError::InvalidBinding)?;
                    world
                        .economy
                        .import_stock(account, *resource, *amount, tick, ISSUE_CAUSE)
                        .map_err(WorldError::Economy)?;
                }
                IssuerCommand::Retire {
                    resource, amount, ..
                } => {
                    ensure(*amount > Quantity::ZERO, WorldError::InvalidBinding)?;
                    world
                        .economy
                        .consume(account, *resource, *amount, tick)
                        .map_err(WorldError::Economy)?;
                }
            }
            let ledger_ids: Vec<_> = world.economy.ledger[rows..]
                .iter()
                .map(|entry| entry.id)
                .collect();
            ensure(
                ledger_ids.len()
                    == usize::from(!matches!(input.command, IssuerCommand::Declare { .. })),
                WorldError::InvalidReceipt,
            )?;
            let sequence = u64::try_from(world.issuer_journal.receipts.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let receipt = IssuerReceipt {
                sequence,
                input,
                tick,
                account,
                ledger_ids,
                ledger_before,
                ownership_sequence: max_ownership_sequence(&world.economy),
            };
            world.issuer_journal.receipts.push(receipt.clone());
            Ok(receipt)
        })
    }

    /// Every receipt matches its ledger row, and after a declaration every
    /// import of the resource is an issuer receipt's.
    pub(super) fn validate_issuer(&self) -> Result<(), WorldError> {
        let store = &self.issuer_journal;
        if store.is_empty() {
            return Ok(());
        }
        let invalid = WorldError::InvalidReceipt;
        let ledger = &self.economy.ledger;
        let tail = ledger.iter().map(|entry| entry.id.0).max().unwrap_or(0);
        let top_ownership = max_ownership_sequence(&self.economy);
        // Resource -> (issuer account, ledger boundary of the declaration).
        let mut issuers = BTreeMap::<ResourceId, (AccountId, u64)>::new();
        let mut inputs = BTreeSet::new();
        let mut claimed = BTreeSet::new();
        let (mut last_tick, mut last_ledger, mut last_ownership) = (Tick::ZERO, 0u64, 0u64);
        for (index, receipt) in store.receipts.iter().enumerate() {
            let sequence = u64::try_from(index).ok().and_then(|n| n.checked_add(1));
            ensure(
                sequence == Some(receipt.sequence)
                    && shape_ok(&receipt.input)
                    && inputs.insert(receipt.input.input_id.as_str())
                    && receipt.input.observed_at == receipt.tick
                    && (last_tick..=self.tick).contains(&receipt.tick)
                    && (last_ledger..=tail).contains(&receipt.ledger_before)
                    && (last_ownership..=top_ownership).contains(&receipt.ownership_sequence)
                    && self.owner_at_sequence(receipt.account, receipt.ownership_sequence)?
                        == receipt.input.by
                    && matches!(receipt.input.by, AccountOwner::Organization(_)),
                invalid.clone(),
            )?;
            let resource = receipt.input.command.resource();
            let (amount, movement, operation) = match &receipt.input.command {
                IssuerCommand::Declare { account, .. } => {
                    ensure(
                        *account == receipt.account
                            && receipt.ledger_ids.is_empty()
                            && issuers
                                .insert(resource, (*account, receipt.ledger_before))
                                .is_none(),
                        invalid.clone(),
                    )?;
                    last_tick = receipt.tick;
                    last_ledger = receipt.ledger_before;
                    last_ownership = receipt.ownership_sequence;
                    continue;
                }
                IssuerCommand::Issue { amount, .. } => (*amount, LedgerMovement::Source, "import"),
                IssuerCommand::Retire { amount, .. } => (*amount, LedgerMovement::Sink, "consume"),
            };
            let row = match receipt.ledger_ids.as_slice() {
                [id] => ledger.iter().find(|entry| entry.id == *id),
                _ => None,
            }
            .ok_or(invalid.clone())?;
            let holder = if movement == LedgerMovement::Source {
                row.to
            } else {
                row.from
            };
            ensure(
                issuers.get(&resource).map(|(account, _)| *account) == Some(receipt.account)
                    && row.id.0 > receipt.ledger_before
                    && claimed.insert(row.id.0)
                    && row.movement == movement
                    && row.operation == operation
                    && (movement == LedgerMovement::Sink || row.cause == ISSUE_CAUSE)
                    && row.tick == receipt.tick
                    && holder == Some(receipt.account)
                    && row.resource == resource
                    && row.quantity == amount
                    && amount > Quantity::ZERO,
                invalid.clone(),
            )?;
            last_tick = receipt.tick;
            last_ledger = row.id.0;
            last_ownership = receipt.ownership_sequence;
        }
        let first = issuers
            .values()
            .map(|(_, boundary)| *boundary)
            .min()
            .unwrap_or(tail);
        let start = ledger.partition_point(|entry| entry.id.0 <= first);
        let in_order = ledger.windows(2).all(|pair| pair[0].id < pair[1].id);
        ensure(
            ledger[if in_order { start } else { 0 }..]
                .iter()
                .all(|entry| {
                    entry.operation != "import"
                        || issuers
                            .get(&entry.resource)
                            .is_none_or(|(_, boundary)| entry.id.0 <= *boundary)
                        || claimed.contains(&entry.id.0)
                }),
            invalid,
        )
    }
}
