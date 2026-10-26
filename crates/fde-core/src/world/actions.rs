//! Real, atomic resource settlement for configured individual actions.
use std::collections::{BTreeMap, BTreeSet};

use fde_types::{LocationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};
use crate::{
    economy::{AccountId, AccountOwner, LedgerId, LedgerMovement, ReservationId},
    people::{
        ActionCapability, ActionKind, ActionTemplate, Activity, ActivityProgress, CostedIntent,
        DecisionContext, IntentId, LifeState, PaymentProof,
    },
    resources::ResourceKind,
};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ActorBinding {
    pub person: PersonId,
    pub account: AccountId,
    pub capabilities: Vec<ActionCapability>,
    pub skills: BTreeMap<String, u16>,
    pub location: Option<LocationId>,
}

/// Costs correspond positionally to the configured template. `None` consumes
/// actor inventory; `Some` transfers payment to a real counterparty account.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ActionBinding {
    pub actor: PersonId,
    pub action_id: u64,
    pub cost_destinations: Vec<Option<AccountId>>,
    pub provisions: Vec<Provision>,
    pub payout_accounts: Vec<AccountId>,
}

/// Purchased provisions transfer to the actor and are consumed before relief.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Provision {
    pub from: AccountId,
    pub resource: ResourceId,
    pub amount: Quantity,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SettlementReceipt {
    pub transaction_id: u64,
    pub intent: CostedIntent,
    /// Exact actor-owned wallet used at settlement; never rewritten by travel.
    pub account: AccountId,
    pub rules_revision: u64,
    pub settled_at: Tick,
    pub ledger_ids: Vec<LedgerId>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ActionOutcome {
    pub intent_id: IntentId,
    pub completed: bool,
    pub transaction_id: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct PendingAction {
    intent: CostedIntent,
    account: AccountId,
    rules_revision: u64,
    remaining: u32,
    progressed_at: Tick,
    reservations: Vec<ReservationId>,
    #[serde(default)]
    suspended: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Movement {
    from: AccountId,
    to: Option<AccountId>,
    resource: ResourceId,
    amount: Quantity,
}

impl World {
    fn configuration_open(&self) -> Result<(), WorldError> {
        if !self.receipts.is_empty() || !self.pending.is_empty() {
            Err(WorldError::ConfigurationLocked)
        } else {
            Ok(())
        }
    }

    /// Bootstrap bindings are locked once an action begins. Runtime tuning and
    /// historical rules migrations are a separate, versioned G07 operation.
    pub fn bind_actor(&mut self, binding: ActorBinding) -> Result<(), WorldError> {
        self.configuration_open()?;
        self.transaction(|candidate| {
            if candidate.actors.contains_key(&binding.person) {
                return Err(WorldError::InvalidBinding);
            }
            candidate.actors.insert(binding.person, binding);
            candidate.rules_revision = candidate
                .rules_revision
                .checked_add(1)
                .ok_or(WorldError::Overflow)?;
            candidate.capture_rules_snapshot()?;
            Ok(())
        })
    }

    pub fn bind_action(&mut self, binding: ActionBinding) -> Result<(), WorldError> {
        self.configuration_open()?;
        self.transaction(|candidate| {
            if candidate
                .bindings
                .iter()
                .any(|old| (old.actor, old.action_id) == (binding.actor, binding.action_id))
            {
                return Err(WorldError::InvalidBinding);
            }
            candidate.bindings.push(binding);
            candidate
                .bindings
                .sort_by_key(|binding| (binding.actor, binding.action_id));
            candidate.rules_revision = candidate
                .rules_revision
                .checked_add(1)
                .ok_or(WorldError::Overflow)?;
            candidate.capture_rules_snapshot()?;
            Ok(())
        })
    }

    pub fn receipts(&self) -> &[SettlementReceipt] {
        &self.receipts
    }

    fn template(&self, id: u64) -> Result<&ActionTemplate, WorldError> {
        self.actions
            .templates
            .iter()
            .find(|template| template.action_id == id)
            .ok_or(WorldError::InvalidBinding)
    }

    fn binding(&self, actor: PersonId, action: u64) -> Result<&ActionBinding, WorldError> {
        self.bindings
            .iter()
            .find(|binding| binding.actor == actor && binding.action_id == action)
            .ok_or(WorldError::InvalidBinding)
    }

    fn actor_binding(&self, actor: PersonId) -> Result<&ActorBinding, WorldError> {
        self.actors.get(&actor).ok_or(WorldError::InvalidBinding)
    }

    fn check_binding(&self, binding: &ActionBinding) -> Result<(), WorldError> {
        let actor = self.actor_binding(binding.actor)?;
        let template = self.template(binding.action_id)?;
        self.economy
            .account(actor.account)
            .map_err(WorldError::Economy)?;
        if binding.cost_destinations.len() != template.costs.len()
            || binding.payout_accounts.len() != template.payouts.len()
            || (template.kind == ActionKind::PurchaseFood && binding.provisions.is_empty())
            || (template.kind != ActionKind::PurchaseFood && !binding.provisions.is_empty())
            || (template.kind == ActionKind::Eat
                && binding.cost_destinations.iter().any(Option::is_some))
        {
            return Err(WorldError::InvalidBinding);
        }
        for (cost, destination) in template.costs.iter().zip(&binding.cost_destinations) {
            let resource = self
                .economy
                .catalogue
                .get(cost.resource)
                .ok_or(WorldError::InvalidBinding)?;
            if !matches!(resource.kind, ResourceKind::Stock | ResourceKind::Fungible)
                || cost.amount == Quantity::ZERO
                || cost.amount.scaled() % 10i64.pow(u32::from(3 - resource.precision)) != 0
            {
                return Err(WorldError::InvalidBinding);
            }
            if let Some(to) = destination {
                self.economy.account(*to).map_err(WorldError::Economy)?;
                if *to == actor.account {
                    return Err(WorldError::InvalidBinding);
                }
                self.economy
                    .catalogue
                    .validate_transfer(cost.resource, cost.amount)
                    .map_err(|_| WorldError::InvalidBinding)?;
            }
        }
        for provision in &binding.provisions {
            self.economy
                .account(provision.from)
                .map_err(WorldError::Economy)?;
            if provision.amount == Quantity::ZERO
                || provision.from == actor.account
                || !binding.cost_destinations.contains(&Some(provision.from))
            {
                return Err(WorldError::InvalidBinding);
            }
            self.economy
                .catalogue
                .validate_transfer(provision.resource, provision.amount)
                .map_err(|_| WorldError::InvalidBinding)?;
        }
        for (payout, payer) in template.payouts.iter().zip(&binding.payout_accounts) {
            let source = self.economy.account(*payer).map_err(WorldError::Economy)?;
            if source.owner != AccountOwner::Organization(payout.payer)
                || payout.amount == Quantity::ZERO
            {
                return Err(WorldError::InvalidBinding);
            }
            self.economy
                .catalogue
                .validate_transfer(payout.resource, payout.amount)
                .map_err(|_| WorldError::InvalidBinding)?;
        }
        Ok(())
    }

    fn binding_available_at(
        &self,
        binding: &ActionBinding,
        actor_account: AccountId,
    ) -> Result<(), WorldError> {
        let location = self
            .economy
            .account(actor_account)
            .map_err(WorldError::Economy)?
            .location;
        for account in binding
            .cost_destinations
            .iter()
            .flatten()
            .copied()
            .chain(binding.provisions.iter().map(|provision| provision.from))
            .chain(binding.payout_accounts.iter().copied())
        {
            if self
                .economy
                .account(account)
                .map_err(WorldError::Economy)?
                .location
                != location
                || account == actor_account
            {
                return Err(WorldError::InvalidBinding);
            }
        }
        Ok(())
    }

    fn intent_matches_template(
        &self,
        intent: &CostedIntent,
        revision: u64,
    ) -> Result<(), WorldError> {
        let snapshot = self.rule_snapshot(revision)?;
        if intent.intent_id.tick < snapshot.captured_at {
            return Err(WorldError::InvalidReceipt);
        }
        let template = snapshot
            .actions
            .templates
            .iter()
            .find(|template| template.action_id == intent.action_id)
            .ok_or(WorldError::InvalidBinding)?;
        if intent.actor != intent.intent_id.actor
            || intent.action_id != intent.intent_id.action_id
            || intent.intent_id.tick > self.tick
            || intent.kind != template.kind
            || intent.costs != template.costs
            || intent.payouts != template.payouts
            || intent.relief != template.relief
            || intent.duration != template.duration
            || intent.requires_freedom != template.requires_freedom
            || intent
                .intent_id
                .tick
                .checked_add(u64::from(intent.duration - 1))
                .is_none()
        {
            return Err(WorldError::InvalidReceipt);
        }
        Ok(())
    }

    fn holds(
        &self,
        intent: &CostedIntent,
        account: AccountId,
        revision: u64,
    ) -> Result<Vec<Movement>, WorldError> {
        let snapshot = self.rule_snapshot(revision)?;
        let binding = snapshot
            .bindings
            .iter()
            .find(|binding| binding.actor == intent.actor && binding.action_id == intent.action_id)
            .ok_or(WorldError::InvalidBinding)?;
        let mut holds = Vec::new();
        for cost in &intent.costs {
            holds.push(Movement {
                from: account,
                to: None,
                resource: cost.resource,
                amount: cost.amount,
            });
        }
        for provision in &binding.provisions {
            holds.push(Movement {
                from: provision.from,
                to: None,
                resource: provision.resource,
                amount: provision.amount,
            });
        }
        for (payout, account) in intent.payouts.iter().zip(&binding.payout_accounts) {
            holds.push(Movement {
                from: *account,
                to: None,
                resource: payout.resource,
                amount: payout.amount,
            });
        }
        Ok(holds)
    }

    fn movements(
        &self,
        intent: &CostedIntent,
        account: AccountId,
        revision: u64,
    ) -> Result<Vec<Movement>, WorldError> {
        let snapshot = self.rule_snapshot(revision)?;
        let binding = snapshot
            .bindings
            .iter()
            .find(|binding| binding.actor == intent.actor && binding.action_id == intent.action_id)
            .ok_or(WorldError::InvalidBinding)?;
        let mut moves = Vec::new();
        for (cost, destination) in intent.costs.iter().zip(&binding.cost_destinations) {
            moves.push(Movement {
                from: account,
                to: *destination,
                resource: cost.resource,
                amount: cost.amount,
            });
        }
        for provision in &binding.provisions {
            moves.push(Movement {
                from: provision.from,
                to: Some(account),
                resource: provision.resource,
                amount: provision.amount,
            });
            moves.push(Movement {
                from: account,
                to: None,
                resource: provision.resource,
                amount: provision.amount,
            });
        }
        for (payout, payer) in intent.payouts.iter().zip(&binding.payout_accounts) {
            moves.push(Movement {
                from: *payer,
                to: Some(account),
                resource: payout.resource,
                amount: payout.amount,
            });
        }
        Ok(moves)
    }

    fn reservation_purpose(id: IntentId) -> String {
        format!("world:{}:{}:{}", id.actor.0, id.tick.get(), id.action_id)
    }

    pub(super) fn validate_actions(&self) -> Result<(), WorldError> {
        for (id, binding) in &self.actors {
            let account = self
                .economy
                .account(binding.account)
                .map_err(WorldError::Economy)?;
            if *id != binding.person
                || !self.people.contains_key(id)
                || account.owner != AccountOwner::Person(*id)
                || binding.skills.keys().any(|skill| skill.trim().is_empty())
                || binding.capabilities.iter().collect::<BTreeSet<_>>().len()
                    != binding.capabilities.len()
            {
                return Err(WorldError::InvalidBinding);
            }
        }
        if self
            .bindings
            .windows(2)
            .any(|pair| (pair[0].actor, pair[0].action_id) >= (pair[1].actor, pair[1].action_id))
        {
            return Err(WorldError::InvalidBinding);
        }
        for binding in &self.bindings {
            self.check_binding(binding)?;
        }
        let mut used_reservations = BTreeSet::new();
        for (actor, pending) in &self.pending {
            self.intent_matches_template(&pending.intent, pending.rules_revision)?;
            let person = self
                .people
                .get(actor)
                .ok_or(WorldError::MissingPerson(*actor))?;
            let expected = self.holds(&pending.intent, pending.account, pending.rules_revision)?;
            let account = self
                .economy
                .account(pending.account)
                .map_err(WorldError::Economy)?;
            if account.owner != AccountOwner::Person(*actor) {
                return Err(WorldError::InvalidReservation);
            }
            if *actor != pending.intent.actor
                || pending.rules_revision == 0
                || pending.remaining == 0
                || pending.remaining >= pending.intent.duration
                || pending.progressed_at < pending.intent.intent_id.tick
                || pending.progressed_at > self.tick
                || person.life != LifeState::Alive
                || person
                    .committed_intents
                    .iter()
                    .any(|committed| committed.id == pending.intent.intent_id)
            {
                return Err(WorldError::InvalidReservation);
            }
            let activity = if pending.suspended {
                if !pending.reservations.is_empty() || !pending.intent.requires_freedom {
                    return Err(WorldError::InvalidReservation);
                }
                person
                    .suspended_activity
                    .as_ref()
                    .map(|suspended| &suspended.activity)
                    .ok_or(WorldError::InvalidReservation)?
            } else {
                person
                    .activity
                    .as_ref()
                    .ok_or(WorldError::InvalidReservation)?
            };
            if activity.kind != pending.intent.kind
                || activity.started != pending.intent.intent_id.tick
                || activity.remaining != pending.remaining
                || activity.physical != pending.intent.requires_freedom
                || (pending.suspended && person.activity.is_some())
                || (!pending.suspended && person.suspended_activity.is_some())
                || pending.reservations.len() != if pending.suspended { 0 } else { expected.len() }
            {
                return Err(WorldError::InvalidReservation);
            }
            for (id, expected) in pending.reservations.iter().zip(expected) {
                let reservation = self
                    .economy
                    .reservations
                    .get(id)
                    .ok_or(WorldError::InvalidReservation)?;
                if !used_reservations.insert(*id)
                    || reservation.account != expected.from
                    || reservation.resource != expected.resource
                    || reservation.quantity != expected.amount
                    || reservation.purpose != Self::reservation_purpose(pending.intent.intent_id)
                {
                    return Err(WorldError::InvalidReservation);
                }
            }
        }
        let mut used_ledger = BTreeSet::new();
        let mut committed = BTreeSet::new();
        let mut previous = 0;
        for receipt in &self.receipts {
            self.intent_matches_template(&receipt.intent, receipt.rules_revision)?;
            let earliest = receipt
                .intent
                .intent_id
                .tick
                .checked_add(u64::from(receipt.intent.duration - 1))
                .ok_or(WorldError::InvalidReceipt)?;
            if receipt.transaction_id <= previous
                || receipt.transaction_id >= self.next_transaction
                || receipt.rules_revision == 0
                || receipt.settled_at < earliest
                || receipt.settled_at > self.tick
                || !committed.insert((
                    receipt.intent.actor,
                    receipt.intent.intent_id,
                    receipt.transaction_id,
                ))
            {
                return Err(WorldError::InvalidReceipt);
            }
            previous = receipt.transaction_id;
            let expected =
                self.movements(&receipt.intent, receipt.account, receipt.rules_revision)?;
            let snapshot = self.rule_snapshot(receipt.rules_revision)?;
            let account_owner = if let Some(id) = receipt.ledger_ids.first() {
                self.economy
                    .owner_at_ledger(receipt.account, *id)
                    .map_err(WorldError::Economy)?
            } else {
                self.owner_at_sequence(receipt.account, snapshot.ownership_sequence)?
            };
            if account_owner != AccountOwner::Person(receipt.intent.actor) {
                return Err(WorldError::InvalidReceipt);
            }
            if receipt.ledger_ids.len() != expected.len() {
                return Err(WorldError::InvalidReceipt);
            }
            for (id, expected) in receipt.ledger_ids.iter().zip(expected) {
                let entry = self
                    .economy
                    .ledger
                    .iter()
                    .find(|entry| entry.id == *id)
                    .ok_or(WorldError::InvalidReceipt)?;
                if !used_ledger.insert(*id)
                    || entry.tick != receipt.settled_at
                    || entry.from != Some(expected.from)
                    || entry.to != expected.to
                    || entry.resource != expected.resource
                    || entry.quantity != expected.amount
                    || entry.movement
                        != if expected.to.is_some() {
                            LedgerMovement::Transfer
                        } else {
                            LedgerMovement::Sink
                        }
                    || entry.operation
                        != if expected.to.is_some() {
                            "transfer"
                        } else {
                            "consume"
                        }
                {
                    return Err(WorldError::InvalidReceipt);
                }
                let agreed_owner =
                    self.owner_at_sequence(expected.from, snapshot.ownership_sequence)?;
                let actual_owner = self
                    .economy
                    .owner_at_ledger(expected.from, *id)
                    .map_err(WorldError::Economy)?;
                if actual_owner != agreed_owner
                    && !self.lifecycle_novation_allows(
                        expected.from,
                        agreed_owner,
                        actual_owner,
                        *id,
                    )
                {
                    return Err(WorldError::InvalidReceipt);
                }
            }
        }
        if self.next_transaction == 0 {
            return Err(WorldError::InvalidReceipt);
        }
        let mut actual = BTreeSet::new();
        for (actor, person) in &self.people {
            for entry in &person.committed_intents {
                actual.insert((*actor, entry.id, entry.transaction_id));
            }
        }
        if actual != committed {
            return Err(WorldError::InvalidReceipt);
        }
        if self.economy.reservations.values().any(|reservation| {
            reservation.purpose.starts_with("world:")
                && !used_reservations.contains(&reservation.id)
        }) {
            return Err(WorldError::InvalidReservation);
        }
        Ok(())
    }

    /// Select a configured action, never a caller-authored intent or proof.
    pub fn start_action(
        &mut self,
        actor: PersonId,
        action: u64,
    ) -> Result<ActionOutcome, WorldError> {
        let account = self.actor_binding(actor)?.account;
        self.start_action_at(actor, action, account)
    }

    /// Execute using a specific actor-owned wallet. The selected account is
    /// frozen into the pending action and its receipt, unlike ActorBinding's
    /// bootstrap/default account.
    pub fn start_action_at(
        &mut self,
        actor: PersonId,
        action: u64,
        account: AccountId,
    ) -> Result<ActionOutcome, WorldError> {
        self.transaction(|candidate| candidate.start_action_inner(actor, action, account))
    }

    fn start_action_inner(
        &mut self,
        actor: PersonId,
        action: u64,
        account: AccountId,
    ) -> Result<ActionOutcome, WorldError> {
        if self.pending.contains_key(&actor)
            || self.is_operating(actor)
            || self.has_native_travel_request(actor)
            || self
                .receipts
                .iter()
                .any(|receipt| receipt.intent.actor == actor && receipt.settled_at == self.tick)
        {
            return Err(WorldError::Busy);
        }
        let profile = self.actor_binding(actor)?.clone();
        let selected_account = self.economy.account(account).map_err(WorldError::Economy)?;
        if selected_account.owner != AccountOwner::Person(actor) {
            return Err(WorldError::InvalidBinding);
        }
        match self.current_position(actor) {
            Some(super::CurrentPosition::KnownAt(location))
                if selected_account.location != Some(crate::economy::StockLocation(location.0)) =>
            {
                return Err(WorldError::InvalidMovement);
            }
            Some(super::CurrentPosition::InTransit { .. }) => {
                return Err(WorldError::InvalidMovement);
            }
            Some(super::CurrentPosition::Unknown) if selected_account.location.is_some() => {
                return Err(WorldError::InvalidMovement);
            }
            None => return Err(WorldError::MissingPerson(actor)),
            _ => {}
        }
        let binding = self.binding(actor, action)?.clone();
        self.binding_available_at(&binding, account)?;
        let template = self.template(action)?.clone();
        let mut context = DecisionContext {
            capabilities: profile.capabilities.clone(),
            skills: profile.skills.clone(),
            location: match self.current_position(actor) {
                Some(super::CurrentPosition::KnownAt(location)) => Some(location),
                _ => None,
            },
            ..DecisionContext::default()
        };
        for cost in &template.costs {
            context.available_by_resource.insert(
                cost.resource,
                self.economy
                    .try_available(account, cost.resource)
                    .map_err(WorldError::Economy)?,
            );
        }
        for (payout, account) in template.payouts.iter().zip(&binding.payout_accounts) {
            let available = self
                .economy
                .try_available(*account, payout.resource)
                .map_err(WorldError::Economy)?;
            let row = context.payout_available.entry(payout.payer).or_default();
            // Repeated claims against the same payer must not inflate its funds.
            row.entry(payout.resource)
                .and_modify(|old| *old = (*old).min(available))
                .or_insert(available);
        }
        let decision = self
            .people
            .get(&actor)
            .ok_or(WorldError::MissingPerson(actor))?
            .decide_from_templates(self.tick, &[template], &context, &self.decisions)
            .map_err(WorldError::People)?;
        let intent = decision.selected.ok_or(WorldError::InfeasibleAction)?;
        intent
            .intent_id
            .tick
            .checked_add(u64::from(intent.duration - 1))
            .ok_or(WorldError::Overflow)?;
        let mut reservations = Vec::new();
        for hold in self.holds(&intent, account, self.rules_revision)? {
            reservations.push(
                self.economy
                    .reserve(
                        hold.from,
                        hold.resource,
                        hold.amount,
                        &Self::reservation_purpose(intent.intent_id),
                        self.tick,
                    )
                    .map_err(WorldError::Economy)?,
            );
        }
        let mut pending = PendingAction {
            intent: intent.clone(),
            account,
            rules_revision: self.rules_revision,
            remaining: intent.duration,
            progressed_at: self.tick,
            reservations,
            suspended: false,
        };
        if intent.duration > 1 {
            let person = self
                .people
                .get_mut(&actor)
                .ok_or(WorldError::MissingPerson(actor))?;
            person
                .start_activity(Activity {
                    kind: intent.kind,
                    physical: intent.requires_freedom,
                    started: self.tick,
                    remaining: intent.duration,
                    reservation: None,
                })
                .map_err(WorldError::People)?;
            person
                .progress_activity(self.tick, 1)
                .map_err(WorldError::People)?;
            pending.remaining -= 1;
        }
        self.pending.insert(actor, pending);
        if intent.duration == 1 {
            self.complete_action(actor)
        } else {
            Ok(ActionOutcome {
                intent_id: intent.intent_id,
                completed: false,
                transaction_id: None,
            })
        }
    }

    pub fn progress_action(&mut self, actor: PersonId) -> Result<ActionOutcome, WorldError> {
        self.transaction(|candidate| {
            let pending = candidate
                .pending
                .get(&actor)
                .ok_or(WorldError::MissingPendingAction)?
                .clone();
            if pending.suspended {
                return Err(WorldError::Busy);
            }
            let account = candidate
                .economy
                .account(pending.account)
                .map_err(WorldError::Economy)?;
            match candidate.current_position(actor) {
                Some(super::CurrentPosition::KnownAt(location))
                    if account.location != Some(crate::economy::StockLocation(location.0)) =>
                {
                    return Err(WorldError::InvalidMovement);
                }
                Some(super::CurrentPosition::InTransit { .. }) => {
                    return Err(WorldError::InvalidMovement);
                }
                Some(super::CurrentPosition::Unknown) if account.location.is_some() => {
                    return Err(WorldError::InvalidMovement);
                }
                None => return Err(WorldError::MissingPerson(actor)),
                _ => {}
            }
            let elapsed = candidate
                .tick
                .get()
                .checked_sub(pending.progressed_at.get())
                .ok_or(WorldError::RetrogradeTick)?;
            if elapsed == 0 {
                return Err(WorldError::Busy);
            }
            let ticks = elapsed.min(u64::from(pending.remaining)) as u32;
            let progress = candidate
                .people
                .get_mut(&actor)
                .ok_or(WorldError::MissingPerson(actor))?
                .progress_activity(candidate.tick, ticks)
                .map_err(WorldError::People)?;
            if matches!(progress, ActivityProgress::Completed { .. }) {
                candidate.complete_action(actor)
            } else {
                let state = candidate
                    .pending
                    .get_mut(&actor)
                    .ok_or(WorldError::MissingPendingAction)?;
                state.remaining -= ticks;
                state.progressed_at = candidate.tick;
                Ok(ActionOutcome {
                    intent_id: pending.intent.intent_id,
                    completed: false,
                    transaction_id: None,
                })
            }
        })
    }

    /// Reconcile a status transition already applied to the person in this
    /// candidate World transaction. Physical activities release their complete
    /// World-owned reservation set while retaining the exact pending intent.
    /// Nonphysical activities continue under custody with their holds intact.
    pub(super) fn interrupt_action_after_status(
        &mut self,
        actor: PersonId,
        terminal: bool,
    ) -> Result<(), WorldError> {
        let Some(mut pending) = self.pending.get(&actor).cloned() else {
            return Ok(());
        };
        let person = self
            .people
            .get(&actor)
            .ok_or(WorldError::MissingPerson(actor))?;
        if terminal {
            if person.activity.is_some() || person.suspended_activity.is_some() {
                return Err(WorldError::InvalidReservation);
            }
            for reservation in &pending.reservations {
                self.economy
                    .release(*reservation, self.tick)
                    .map_err(WorldError::Economy)?;
            }
            self.pending.remove(&actor);
            return Ok(());
        }
        if !pending.intent.requires_freedom {
            let activity = person
                .activity
                .as_ref()
                .ok_or(WorldError::InvalidReservation)?;
            if activity.kind != pending.intent.kind
                || activity.started != pending.intent.intent_id.tick
                || activity.remaining != pending.remaining
                || activity.physical
            {
                return Err(WorldError::InvalidReservation);
            }
            return Ok(());
        }
        let suspended = person
            .suspended_activity
            .as_ref()
            .ok_or(WorldError::InvalidReservation)?;
        if person.activity.is_some()
            || suspended.activity.kind != pending.intent.kind
            || suspended.activity.started != pending.intent.intent_id.tick
            || suspended.activity.remaining != pending.remaining
            || !suspended.activity.physical
        {
            return Err(WorldError::InvalidReservation);
        }
        if pending.suspended {
            if !pending.reservations.is_empty() {
                return Err(WorldError::InvalidReservation);
            }
            return Ok(());
        }
        for reservation in &pending.reservations {
            self.economy
                .release(*reservation, self.tick)
                .map_err(WorldError::Economy)?;
        }
        pending.reservations.clear();
        pending.progressed_at = self.tick;
        pending.suspended = true;
        self.pending.insert(actor, pending);
        Ok(())
    }

    /// Resume the exact suspended World action after status release. Every
    /// agreed input is reserved anew before the People activity resumes; the
    /// candidate transaction rolls all reservations back if any one fails.
    pub fn resume_action(&mut self, actor: PersonId) -> Result<ActionOutcome, WorldError> {
        self.transaction(|candidate| {
            let mut pending = candidate
                .pending
                .get(&actor)
                .ok_or(WorldError::MissingPendingAction)?
                .clone();
            if !pending.suspended || candidate.is_operating(actor) {
                return Err(WorldError::Busy);
            }
            let person = candidate
                .people
                .get(&actor)
                .ok_or(WorldError::MissingPerson(actor))?;
            if person.life != LifeState::Alive
                || matches!(
                    person.legal_status,
                    crate::people::LegalStatus::Detained { .. }
                )
                || person.activity.is_some()
            {
                return Err(WorldError::Busy);
            }
            let suspended = person
                .suspended_activity
                .as_ref()
                .ok_or(WorldError::InvalidReservation)?;
            if suspended.activity.kind != pending.intent.kind
                || suspended.activity.started != pending.intent.intent_id.tick
                || suspended.activity.remaining != pending.remaining
                || !suspended.activity.physical
                || !pending.intent.requires_freedom
                || suspended.renewed_reservation.is_some()
            {
                return Err(WorldError::InvalidReservation);
            }
            let holds =
                candidate.holds(&pending.intent, pending.account, pending.rules_revision)?;
            let mut reservations = Vec::with_capacity(holds.len());
            for hold in holds {
                reservations.push(
                    candidate
                        .economy
                        .reserve(
                            hold.from,
                            hold.resource,
                            hold.amount,
                            &Self::reservation_purpose(pending.intent.intent_id),
                            candidate.tick,
                        )
                        .map_err(WorldError::Economy)?,
                );
            }
            candidate
                .people
                .get_mut(&actor)
                .ok_or(WorldError::MissingPerson(actor))?
                .resume_activity(candidate.tick, None)
                .map_err(WorldError::People)?;
            pending.reservations = reservations;
            pending.progressed_at = candidate.tick;
            pending.suspended = false;
            candidate.pending.insert(actor, pending.clone());
            Ok(ActionOutcome {
                intent_id: pending.intent.intent_id,
                completed: false,
                transaction_id: None,
            })
        })
    }

    fn complete_action(&mut self, actor: PersonId) -> Result<ActionOutcome, WorldError> {
        let pending = self
            .pending
            .remove(&actor)
            .ok_or(WorldError::MissingPendingAction)?;
        let intent = &pending.intent;
        let movements = self.movements(intent, pending.account, pending.rules_revision)?;
        for reservation in pending.reservations {
            self.economy
                .release(reservation, self.tick)
                .map_err(WorldError::Economy)?;
        }
        let first = self.economy.ledger.len();
        for movement in movements {
            match movement.to {
                Some(to) => self.economy.transfer(
                    movement.from,
                    to,
                    movement.resource,
                    movement.amount,
                    self.tick,
                ),
                None => self.economy.consume(
                    movement.from,
                    movement.resource,
                    movement.amount,
                    self.tick,
                ),
            }
            .map_err(WorldError::Economy)?;
        }
        let transaction_id = self.next_transaction;
        self.next_transaction = transaction_id.checked_add(1).ok_or(WorldError::Overflow)?;
        let proof = PaymentProof::Paid {
            intent_id: intent.intent_id,
            transaction_id,
            costs: intent.costs.clone(),
            payouts: intent.payouts.clone(),
        };
        self.people
            .get_mut(&actor)
            .ok_or(WorldError::MissingPerson(actor))?
            .apply_effect_at(intent, proof, self.tick)
            .map_err(WorldError::People)?;
        self.receipts.push(SettlementReceipt {
            transaction_id,
            intent: intent.clone(),
            account: pending.account,
            rules_revision: pending.rules_revision,
            settled_at: self.tick,
            ledger_ids: self.economy.ledger[first..]
                .iter()
                .map(|entry| entry.id)
                .collect(),
        });
        Ok(ActionOutcome {
            intent_id: intent.intent_id,
            completed: true,
            transaction_id: Some(transaction_id),
        })
    }
}
