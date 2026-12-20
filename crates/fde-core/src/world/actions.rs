//! Real, atomic resource settlement for configured individual actions.
use std::collections::{BTreeMap, BTreeSet};

use fde_types::{LocationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};
use crate::{
    arbitration::{Bundle, Claim, Pool, Thing},
    economy::{
        Account, AccountId, AccountOwner, LedgerEntry, LedgerId, LedgerMovement, ReservationId,
    },
    people::{
        ActionCapability, ActionKind, ActionTemplate, Activity, ActivityProgress, CandidateScore,
        CostedIntent, Decision, DecisionContext, DecisionWeights, Individual, IntentId, LifeState,
        PaymentProof, RejectedCandidate, RejectionReason,
    },
    resources::ResourceKind,
};

#[cfg(test)]
thread_local! {
    static BINDING_LOOKUP_PROBES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[inline]
fn probe_binding_lookup() {
    #[cfg(test)]
    BINDING_LOOKUP_PROBES.with(|probes| probes.set(probes.get() + 1));
}

/// A historical snapshot's bindings are strictly ordered by
/// `(actor, action_id)` (enforced in `rules.rs`), so a key lookup must not
/// scan the whole binding list.
fn binding_in_snapshot(
    snapshot: &super::RulesSnapshot,
    actor: PersonId,
    action_id: u64,
) -> Result<&ActionBinding, WorldError> {
    snapshot
        .bindings
        .binary_search_by_key(&(actor, action_id), |binding| {
            probe_binding_lookup();
            (binding.actor, binding.action_id)
        })
        .ok()
        .map(|index| &snapshot.bindings[index])
        .ok_or(WorldError::InvalidBinding)
}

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
    /// Payouts left unpaid under a declared wage deferral, each now owed as an
    /// obligation. Absent when everything was paid in cash.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deferred: Vec<DeferredPayout>,
}

/// One payout of an action that the payer could not fund when the work
/// started and that its declared wage deferral covers.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeferredPayout {
    /// Position in the action's payouts.
    pub payout: usize,
    /// Sequence of the wage-deferral record relied on.
    pub policy: u64,
    /// The debt created at settlement; `None` while the work is in progress.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obligation: Option<super::ObligationId>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ActionOutcome {
    pub intent_id: IntentId,
    pub completed: bool,
    pub transaction_id: Option<u64>,
}

/// Exact touched-state evidence from a composed action transaction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActionTransition {
    pub outcome: ActionOutcome,
    /// What it pays is owed rather than paid, in whole or in part.
    pub deferred: bool,
    pub person_before: Individual,
    pub person_after: Individual,
    pub accounts_before: BTreeMap<AccountId, Account>,
    pub accounts_after: BTreeMap<AccountId, Account>,
    pub ledger: Vec<LedgerEntry>,
}

/// One action an actor could start, whole, with the score that ranks it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RankedAlternative {
    pub intent: CostedIntent,
    pub score: i64,
}

/// What [`World::rank_bound_actions`] gives: every open action best first,
/// the actions refused with their reasons in action-ID order, and the
/// weights the scores were made with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RankedAlternatives {
    pub alternatives: Vec<RankedAlternative>,
    pub rejected: Vec<RejectedCandidate>,
    pub weights: DecisionWeights,
}

/// One form of one action an actor could start, with all it would take. An
/// action whose payer declared a wage deferral has two forms: the one that
/// would start now, and behind it the one where every such payout is owed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProposedAlternative {
    pub intent: CostedIntent,
    pub score: i64,
    /// The payouts this form leaves owed under a declared deferral.
    pub deferred: Vec<DeferredPayout>,
    /// What starting this form takes (contract K2).
    pub bundle: Bundle,
}

/// What [`World::propose_bound_actions`] gives: the actor's ranked
/// alternatives with their claims, read from the present state alone.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActionProposal {
    pub actor: PersonId,
    pub alternatives: Vec<ProposedAlternative>,
    pub rejected: Vec<RejectedCandidate>,
    pub weights: DecisionWeights,
}

/// What a plan is bound to within core: the tick and the revision of the
/// rules it was made for. The host binds the rest (the hash of the state
/// read, the inputs, the configuration).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Frame {
    pub tick: Tick,
    pub rules_revision: u64,
}

/// One action arbitration admitted: the intent, the form it starts in, and
/// for a service action who serves. [`World::admit_planned_actions`] applies
/// it as it is and chooses nothing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlannedAction {
    pub intent: CostedIntent,
    /// The payouts left owed under a declared deferral.
    pub deferred: Vec<DeferredPayout>,
    /// The staff who serve, for a service action; empty otherwise.
    pub staff: Vec<PersonId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoundActionResult {
    pub actor: PersonId,
    pub decision: Decision,
    pub transition: Option<ActionTransition>,
}

/// Exact touched-state evidence from one progressed pending action. Only the
/// accounts named by that action's own ledger entries are carried, so callers
/// never serialize the whole economy to diff one actor's settlement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProgressedAction {
    pub actor: PersonId,
    pub outcome: ActionOutcome,
    pub person_before: Individual,
    pub person_after: Individual,
    pub accounts_before: BTreeMap<AccountId, Account>,
    pub accounts_after: BTreeMap<AccountId, Account>,
    pub ledger: Vec<LedgerEntry>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct PendingAction {
    pub(super) intent: CostedIntent,
    account: AccountId,
    pub(super) rules_revision: u64,
    pub(super) remaining: u32,
    pub(super) progressed_at: Tick,
    pub(super) reservations: Vec<ReservationId>,
    #[serde(default)]
    pub(super) suspended: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) deferred: Vec<DeferredPayout>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Movement {
    from: AccountId,
    to: Option<AccountId>,
    resource: ResourceId,
    amount: Quantity,
}

impl World {
    /// Explicitly abandon a suspended action after its interruption. The
    /// candidate transaction preserves the original intent in activity and
    /// service audit history while granting no action effects.
    pub fn cancel_suspended_action(&mut self, actor: PersonId) -> Result<bool, WorldError> {
        if !self.people.contains_key(&actor) {
            return Err(WorldError::MissingPerson(actor));
        }
        let Some(pending) = self.pending.get(&actor) else {
            return Ok(false);
        };
        if !pending.suspended {
            return Err(WorldError::Busy);
        }
        self.transaction(|candidate| {
            let pending = candidate
                .pending
                .get(&actor)
                .cloned()
                .ok_or(WorldError::MissingPendingAction)?;
            if !pending.suspended {
                return Err(WorldError::Busy);
            }
            if !pending.reservations.is_empty() {
                return Err(WorldError::InvalidReservation);
            }
            candidate
                .people
                .get_mut(&actor)
                .ok_or(WorldError::MissingPerson(actor))?
                .cancel_suspended_activity(candidate.tick)
                .map_err(WorldError::People)?;
            candidate.pending.remove(&actor);
            candidate.finish_service(actor, false)?;
            Ok(true)
        })
    }

    /// Sequential v1 semantics, but one World transaction/validation for the
    /// ordered worklist. Actor B still decides against actor A's actual writes.
    pub fn admit_bound_actions(
        &mut self,
        actors: &[PersonId],
    ) -> Result<Vec<BoundActionResult>, WorldError> {
        if actors.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(WorldError::InvalidConfiguration);
        }
        self.admit_batch(actors)
    }

    /// The same admission for a worklist in the order the caller gives, which
    /// need not be ascending: each actor decides against the writes of those
    /// before it in that order. No actor may appear twice. The caller owns
    /// the order and how it was drawn; core only applies it.
    pub fn admit_bound_actions_in_order(
        &mut self,
        actors: &[PersonId],
    ) -> Result<Vec<BoundActionResult>, WorldError> {
        if actors.iter().collect::<BTreeSet<_>>().len() != actors.len() {
            return Err(WorldError::InvalidConfiguration);
        }
        self.admit_batch(actors)
    }

    fn admit_batch(&mut self, actors: &[PersonId]) -> Result<Vec<BoundActionResult>, WorldError> {
        self.transaction(|candidate| {
            let mut results = Vec::new();
            for &actor in actors {
                let decision = candidate.evaluate_bound_actions(actor)?;
                let transition = match &decision.selected {
                    Some(intent) => Some(candidate.recorded(intent, |world, account| {
                        world.start_action_inner(actor, intent.action_id, account)
                    })?),
                    None => None,
                };
                results.push(BoundActionResult {
                    actor,
                    decision,
                    transition,
                });
            }
            Ok(results)
        })
    }

    /// Start `intent` with `start` and tell what it touched: the person and
    /// the accounts of its movements before and after, and the ledger rows.
    fn recorded(
        &mut self,
        intent: &CostedIntent,
        start: impl FnOnce(&mut Self, AccountId) -> Result<ActionOutcome, WorldError>,
    ) -> Result<ActionTransition, WorldError> {
        let actor = intent.actor;
        let account = self.actor_binding(actor)?.account;
        let mut touched = BTreeSet::from([account]);
        for movement in self.movements(intent, account, self.rules_revision, &[])? {
            touched.insert(movement.from);
            touched.extend(movement.to);
        }
        let accounts_of = |world: &Self| {
            touched
                .iter()
                .map(|id| {
                    world
                        .economy
                        .account(*id)
                        .cloned()
                        .map(|account| (*id, account))
                        .map_err(WorldError::Economy)
                })
                .collect::<Result<BTreeMap<_, _>, _>>()
        };
        let accounts_before = accounts_of(self)?;
        let person_before = self.people[&actor].clone();
        let ledger_start = self.economy.ledger.len();
        let outcome = start(self, account)?;
        let accounts_after = accounts_of(self)?;
        // Under way it is pending; done at once, it is the last receipt.
        let deferred = if outcome.completed {
            self.receipts
                .last()
                .is_some_and(|receipt| !receipt.deferred.is_empty())
        } else {
            self.pending
                .get(&actor)
                .is_some_and(|pending| !pending.deferred.is_empty())
        };
        Ok(ActionTransition {
            outcome,
            deferred,
            person_before,
            person_after: self.people[&actor].clone(),
            accounts_before,
            accounts_after,
            ledger: self.economy.ledger[ledger_start..].to_vec(),
        })
    }

    /// Configure a newly constructed World as a single audited revision.
    /// Consuming the unpublished candidate avoids a clone/validation/history
    /// snapshot per binding. Existing runtime configuration is never replaced.
    pub fn with_bootstrap_bindings(
        mut self,
        actors: Vec<ActorBinding>,
        mut bindings: Vec<ActionBinding>,
    ) -> Result<Self, WorldError> {
        if self.tick != fde_types::Tick::ZERO
            || self.rules_revision != 1
            || !self.actors.is_empty()
            || !self.bindings.is_empty()
        {
            return Err(WorldError::ConfigurationLocked);
        }
        self.configuration_open()?;
        for actor in actors {
            if self.actors.insert(actor.person, actor).is_some() {
                return Err(WorldError::InvalidBinding);
            }
        }
        bindings.sort_by_key(|binding| (binding.actor, binding.action_id));
        if bindings
            .windows(2)
            .any(|pair| (pair[0].actor, pair[0].action_id) == (pair[1].actor, pair[1].action_id))
        {
            return Err(WorldError::InvalidBinding);
        }
        self.bindings = bindings;
        self.rules_revision = 2;
        self.capture_rules_snapshot()?;
        self.validate()?;
        Ok(self)
    }

    fn configuration_open(&self) -> Result<(), WorldError> {
        // Folded receipts are history too.
        if !self.receipts.is_empty() || !self.pending.is_empty() || self.checkpoint.is_some() {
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

    /// Explicit post-travel wallet selection (Stage 2 travel slice 3). Unlike
    /// `bind_actor` it is open after receipts exist, but only for a wallet the
    /// actor owns at the site where the actor is known to be, while no action
    /// is pending and no movement engages the actor. Only
    /// `ActorBinding.account` changes: no stock moves and no wallet relocates.
    /// The rebind is an audited rules revision, so the previous binding stays
    /// in `rules_history` and earlier receipts keep validating against it.
    /// Rebinding to the wallet already bound is a no-op.
    pub fn rebind_actor_account(
        &mut self,
        actor: PersonId,
        account: AccountId,
    ) -> Result<ActorBinding, WorldError> {
        let current = self.actor_binding(actor)?;
        if current.account == account {
            return Ok(current.clone());
        }
        let wallet = self
            .economy
            .account(account)
            .map_err(|_| WorldError::InvalidBinding)?;
        // Every bound wallet is owned by its own actor (`validate_actions`),
        // so ownership alone keeps two actors from sharing a wallet.
        if wallet.owner != AccountOwner::Person(actor) {
            return Err(WorldError::InvalidBinding);
        }
        if self.pending.contains_key(&actor) {
            return Err(WorldError::Busy);
        }
        let super::CurrentPosition::KnownAt(site) = self.movement_position(actor) else {
            return Err(WorldError::InvalidMovement);
        };
        if self.movement_engages(actor)
            || wallet.location != Some(crate::economy::StockLocation(site.0))
        {
            return Err(WorldError::InvalidMovement);
        }
        self.transaction(|candidate| {
            let binding = candidate
                .actors
                .get_mut(&actor)
                .ok_or(WorldError::InvalidBinding)?;
            binding.account = account;
            let binding = binding.clone();
            candidate.rules_revision = candidate
                .rules_revision
                .checked_add(1)
                .ok_or(WorldError::Overflow)?;
            candidate.capture_rules_snapshot()?;
            Ok(binding)
        })
    }

    /// Audited repricing of one action template (Stage 2 slice 8a). Only the
    /// cost and payout amounts change, positionally; resources, payers and
    /// every binding stay as they are. Like `rebind_actor_account` it is open
    /// after receipts exist, and also while actions are pending: the change
    /// is a rules revision, so a pending action and every earlier receipt
    /// keep validating against the snapshot they were agreed under. Why a
    /// price moves is the caller's policy. Equal amounts are a no-op
    /// returning `false`.
    pub fn reprice_action(
        &mut self,
        action_id: u64,
        costs: &[Quantity],
        payouts: &[Quantity],
    ) -> Result<bool, WorldError> {
        let template = self
            .template(action_id)
            .map_err(|_| WorldError::InvalidBinding)?;
        if template.costs.len() != costs.len()
            || template.payouts.len() != payouts.len()
            || costs.iter().chain(payouts).any(|q| *q == Quantity::ZERO)
        {
            return Err(WorldError::InvalidBinding);
        }
        if template.costs.iter().map(|cost| &cost.amount).eq(costs)
            && template.payouts.iter().map(|pay| &pay.amount).eq(payouts)
        {
            return Ok(false);
        }
        self.transaction(|candidate| {
            let template = candidate
                .actions
                .templates
                .iter_mut()
                .find(|template| template.action_id == action_id)
                .ok_or(WorldError::InvalidBinding)?;
            for (cost, amount) in template.costs.iter_mut().zip(costs) {
                cost.amount = *amount;
            }
            for (payout, amount) in template.payouts.iter_mut().zip(payouts) {
                payout.amount = *amount;
            }
            candidate
                .actions
                .validate()
                .map_err(|_| WorldError::InvalidBinding)?;
            candidate.rules_revision = candidate
                .rules_revision
                .checked_add(1)
                .ok_or(WorldError::Overflow)?;
            candidate.capture_rules_snapshot()?;
            Ok(true)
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

    pub(super) fn template(&self, id: u64) -> Result<&ActionTemplate, WorldError> {
        // Templates are a small validated configuration set with unique
        // action IDs; the row counter keeps that boundedness observable.
        let mut examined = 0;
        for template in &self.actions.templates {
            examined += 1;
            if template.action_id == id {
                crate::cost::record_template_rows(examined);
                return Ok(template);
            }
        }
        crate::cost::record_template_rows(examined);
        Err(WorldError::InvalidBinding)
    }

    fn binding(&self, actor: PersonId, action: u64) -> Result<&ActionBinding, WorldError> {
        self.bindings
            .binary_search_by_key(&(actor, action), |binding| {
                (binding.actor, binding.action_id)
            })
            .ok()
            .map(|index| &self.bindings[index])
            .ok_or(WorldError::InvalidBinding)
    }

    fn actor_binding(&self, actor: PersonId) -> Result<&ActorBinding, WorldError> {
        self.actors.get(&actor).ok_or(WorldError::InvalidBinding)
    }

    /// Derived range view over [`World::bindings`]. `validate_actions` requires
    /// those bindings to be strictly ordered by `(actor, action_id)`, so one
    /// actor's configured actions are contiguous and never need a full scan.
    fn bindings_for(&self, actor: PersonId) -> &[ActionBinding] {
        let start = self.bindings.partition_point(|b| b.actor < actor);
        let end = self.bindings.partition_point(|b| b.actor <= actor);
        crate::cost::record_binding_rows((end - start) as u64);
        &self.bindings[start..end]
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

    /// Which payouts of `intent` would be left unpaid if it started now: the
    /// payer account has a declared wage deferral and cannot cover the payout
    /// after the payouts before it.
    /// Cash wages `account` committed to in `resource` for work started at
    /// or after `since`, as `(amount, payouts)`. Derived from the pending
    /// actions and the settlement receipts.
    pub(super) fn cash_wages_since(
        &self,
        account: AccountId,
        resource: ResourceId,
        since: Tick,
    ) -> Result<(Quantity, u32), WorldError> {
        let mut used = (Quantity::ZERO, 0u32);
        let started = self
            .pending
            .values()
            .map(|pending| (&pending.intent, pending.rules_revision, &pending.deferred))
            .chain(
                self.receipts
                    .iter()
                    .rev()
                    .take_while(|receipt| receipt.settled_at >= since)
                    .map(|receipt| (&receipt.intent, receipt.rules_revision, &receipt.deferred)),
            );
        for (intent, revision, deferred) in started {
            if intent.intent_id.tick < since || intent.payouts.is_empty() {
                continue;
            }
            let snapshot = self.rule_snapshot(revision)?;
            let binding = binding_in_snapshot(snapshot, intent.actor, intent.action_id)?;
            for (index, (payout, payer)) in intent
                .payouts
                .iter()
                .zip(&binding.payout_accounts)
                .enumerate()
            {
                if *payer == account
                    && payout.resource == resource
                    && deferred.iter().all(|entry| entry.payout != index)
                {
                    used = (
                        used.0
                            .checked_add(payout.amount)
                            .ok_or(WorldError::Overflow)?,
                        used.1.checked_add(1).ok_or(WorldError::Overflow)?,
                    );
                }
            }
        }
        Ok(used)
    }

    fn deferred_now(&self, intent: &CostedIntent) -> Result<Vec<DeferredPayout>, WorldError> {
        let binding = self.binding(intent.actor, intent.action_id)?;
        let mut left = BTreeMap::<(AccountId, ResourceId), Quantity>::new();
        let mut room = BTreeMap::<(AccountId, ResourceId), Option<(Quantity, u32)>>::new();
        let mut deferred = Vec::new();
        for (index, (payout, payer)) in intent
            .payouts
            .iter()
            .zip(&binding.payout_accounts)
            .enumerate()
        {
            let available = match left.get(&(*payer, payout.resource)) {
                Some(available) => *available,
                None => self
                    .economy
                    .try_available(*payer, payout.resource)
                    .map_err(WorldError::Economy)?,
            };
            // A declared wage allowance must also have room for the payout.
            let allowance = room
                .entry((*payer, payout.resource))
                .or_insert_with(|| self.wage_allowance_room(*payer, payout.resource));
            let allowed = match allowance {
                None => true,
                Some((amount, payouts)) => *payouts > 0 && *amount >= payout.amount,
            };
            match (
                available.checked_sub(payout.amount),
                self.active_wage_deferral(*payer),
            ) {
                (Some(rest), _) if rest >= Quantity::ZERO && allowed => {
                    left.insert((*payer, payout.resource), rest);
                    if let Some((amount, payouts)) = allowance {
                        *amount = amount
                            .checked_sub(payout.amount)
                            .ok_or(WorldError::Overflow)?;
                        *payouts -= 1;
                    }
                }
                (_, Some((policy, _))) => deferred.push(DeferredPayout {
                    payout: index,
                    policy,
                    obligation: None,
                }),
                // Beyond the allowance and nothing declared to defer under.
                _ if !allowed => return Err(WorldError::InfeasibleAction),
                _ => {}
            }
        }
        Ok(deferred)
    }

    fn holds(
        &self,
        intent: &CostedIntent,
        account: AccountId,
        revision: u64,
        deferred: &[DeferredPayout],
    ) -> Result<Vec<Movement>, WorldError> {
        let snapshot = self.rule_snapshot(revision)?;
        let binding = binding_in_snapshot(snapshot, intent.actor, intent.action_id)?;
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
        for (index, (payout, account)) in intent
            .payouts
            .iter()
            .zip(&binding.payout_accounts)
            .enumerate()
        {
            if deferred.iter().any(|entry| entry.payout == index) {
                continue;
            }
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
        deferred: &[DeferredPayout],
    ) -> Result<Vec<Movement>, WorldError> {
        let snapshot = self.rule_snapshot(revision)?;
        let binding = binding_in_snapshot(snapshot, intent.actor, intent.action_id)?;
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
        for (index, (payout, payer)) in intent
            .payouts
            .iter()
            .zip(&binding.payout_accounts)
            .enumerate()
        {
            if deferred.iter().any(|entry| entry.payout == index) {
                continue;
            }
            moves.push(Movement {
                from: *payer,
                to: Some(account),
                resource: payout.resource,
                amount: payout.amount,
            });
        }
        Ok(moves)
    }

    /// The unpaid wage a deferred payout stands for, if the entry names a
    /// payout of the intent and a deferral that was declared for its payer when
    /// the work started.
    fn deferred_wage(
        &self,
        intent: &CostedIntent,
        wallet: AccountId,
        revision: u64,
        entry: &DeferredPayout,
    ) -> Option<super::obligations::DeferredWage> {
        let snapshot = self.rule_snapshot(revision).ok()?;
        let binding = binding_in_snapshot(snapshot, intent.actor, intent.action_id).ok()?;
        let payout = intent.payouts.get(entry.payout)?;
        let payer = *binding.payout_accounts.get(entry.payout)?;
        let deferral = self.wage_deferral_in_force(entry.policy, payer, intent.intent_id.tick)?;
        Some(super::obligations::DeferredWage {
            intent: intent.intent_id,
            payout: entry.payout,
            deferral,
            payer,
            wallet,
            resource: payout.resource,
            amount: payout.amount,
        })
    }

    /// Deferred payouts are in payout order, each under a deferral in force,
    /// and carry their debt exactly when the action has settled.
    fn deferred_payouts_valid(
        &self,
        intent: &CostedIntent,
        wallet: AccountId,
        revision: u64,
        deferred: &[DeferredPayout],
        settled_at: Option<Tick>,
    ) -> Result<(), WorldError> {
        if deferred
            .windows(2)
            .any(|pair| pair[0].payout >= pair[1].payout)
        {
            return Err(WorldError::InvalidReceipt);
        }
        for entry in deferred {
            let wage = self
                .deferred_wage(intent, wallet, revision, entry)
                .ok_or(WorldError::InvalidReceipt)?;
            let linked = match (settled_at, entry.obligation) {
                (None, None) => true,
                (Some(tick), Some(obligation)) => {
                    self.deferred_wage_matches(obligation, wage, tick)
                }
                _ => false,
            };
            if !linked {
                return Err(WorldError::InvalidReceipt);
            }
        }
        Ok(())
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
            self.deferred_payouts_valid(
                &pending.intent,
                pending.account,
                pending.rules_revision,
                &pending.deferred,
                None,
            )?;
            let expected = self.holds(
                &pending.intent,
                pending.account,
                pending.rules_revision,
                &pending.deferred,
            )?;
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
        let ledger_by_id: BTreeMap<_, _> = self
            .economy
            .ledger
            .iter()
            .map(|entry| (entry.id, entry))
            .collect();
        let mut committed = BTreeSet::new();
        let mut deferred_wages = BTreeSet::new();
        // Folded receipts are answered by the checkpoint: the replay resumes
        // at its last transaction, after its boundary tick.
        let folded = self.checkpoint.as_ref().map(|record| {
            (
                record.through_tick,
                record.actions.through_transaction,
                &record.actions.last_settlement,
            )
        });
        let mut last_settlement = folded.map_or_else(BTreeMap::new, |(_, _, last)| last.clone());
        let mut previous = folded.map_or(0, |(_, transaction, _)| transaction);
        crate::cost::record_receipt_rows(self.receipts.len() as u64);
        for receipt in &self.receipts {
            if folded.is_some_and(|(through, _, _)| receipt.settled_at <= through) {
                return Err(WorldError::InvalidReceipt);
            }
            last_settlement
                .entry(receipt.intent.actor)
                .and_modify(|tick: &mut fde_types::Tick| *tick = (*tick).max(receipt.settled_at))
                .or_insert(receipt.settled_at);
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
            self.deferred_payouts_valid(
                &receipt.intent,
                receipt.account,
                receipt.rules_revision,
                &receipt.deferred,
                Some(receipt.settled_at),
            )?;
            for entry in &receipt.deferred {
                if !deferred_wages.insert(entry.obligation) {
                    return Err(WorldError::InvalidReceipt);
                }
            }
            let expected = self.movements(
                &receipt.intent,
                receipt.account,
                receipt.rules_revision,
                &receipt.deferred,
            )?;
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
                let entry = ledger_by_id
                    .get(id)
                    .copied()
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
        if self.next_transaction == 0
            || last_settlement != self.last_action_settlement
            || deferred_wages.len() != self.deferred_wage_count()
        {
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

    fn check_action_actor(&self, actor: PersonId, account: AccountId) -> Result<(), WorldError> {
        if self.pending.contains_key(&actor)
            || self.is_operating(actor)
            || self.has_native_travel_request(actor)
            || self.last_action_settlement.get(&actor) == Some(&self.tick)
            || self.is_claimed_service_staff(actor)
        {
            return Err(WorldError::Busy);
        }
        self.actor_binding(actor)?;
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
        Ok(())
    }

    /// Build the same live account/capability/location context for evaluation
    /// and execution. Each binding has its own payer and resource budgets.
    fn bound_action_decision(
        &self,
        actor: PersonId,
        action: u64,
        account: AccountId,
    ) -> Result<Decision, WorldError> {
        if self.is_service_bound(actor, action) {
            self.service_assessment_for_action(actor, action)?;
        }
        if let Err(error) = self.check_action_actor(actor, account) {
            if self.is_service_bound(actor, action) && matches!(error, WorldError::InvalidMovement)
            {
                return Err(WorldError::InfeasibleAction);
            }
            return Err(error);
        }
        let binding = self.binding(actor, action)?.clone();
        self.binding_available_at(&binding, account)?;
        let template = self.template(action)?.clone();
        if self.work_is_barred(actor, &binding, &template) {
            return Err(WorldError::InfeasibleAction);
        }
        let context = self.decision_context(actor, account, &binding, &template)?;
        self.people
            .get(&actor)
            .ok_or(WorldError::MissingPerson(actor))?
            .decide_from_templates(self.tick, &[template], &context, &self.decisions)
            .map_err(WorldError::People)
    }

    /// What the decision is told about `actor` and one action: capabilities,
    /// skills, place, and what is available for its costs and its payouts.
    fn decision_context(
        &self,
        actor: PersonId,
        account: AccountId,
        binding: &ActionBinding,
        template: &ActionTemplate,
    ) -> Result<DecisionContext, WorldError> {
        let profile = self.actor_binding(actor)?;
        let mut context = DecisionContext {
            capabilities: profile.capabilities.clone(),
            skills: profile.skills.clone(),
            location: match self.current_position(actor) {
                Some(super::CurrentPosition::KnownAt(location)) => Some(location),
                _ => None,
            },
            debt_late_ticks: self.debt_late_ticks(actor),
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
            // A declared wage allowance bounds what the payer commits to.
            let needed_here = template
                .payouts
                .iter()
                .zip(&binding.payout_accounts)
                .filter(|(other, payer)| *payer == account && other.resource == payout.resource)
                .count();
            let available = match self.wage_allowance_room(*account, payout.resource) {
                Some((_, payouts)) if (payouts as usize) < needed_here => Quantity::ZERO,
                Some((amount, _)) => available.min(amount),
                None => available,
            };
            // A payer with a declared wage deferral can always take the work
            // on: what it cannot fund it will owe.
            let available = if self.active_wage_deferral(*account).is_some() {
                template
                    .payouts
                    .iter()
                    .filter(|other| {
                        other.payer == payout.payer && other.resource == payout.resource
                    })
                    .try_fold(Quantity::ZERO, |sum, other| sum.checked_add(other.amount))
                    .map_or(available, |needed| available.max(needed))
            } else {
                available
            };
            let row = context.payout_available.entry(payout.payer).or_default();
            // Repeated claims against the same payer must not inflate its funds.
            row.entry(payout.resource)
                .and_modify(|old| *old = (*old).min(available))
                .or_insert(available);
        }
        Ok(context)
    }

    /// Validate an admission without cloning or mutating World/history.
    /// Like every World read API, this relies on World's private stores and
    /// validated constructors, deserialization and transactional mutations.
    pub fn plan_action(&self, actor: PersonId, action: u64) -> Result<CostedIntent, WorldError> {
        let account = self.actor_binding(actor)?.account;
        let decision = self.bound_action_decision(actor, action, account)?;
        let intent = decision.selected.ok_or(WorldError::InfeasibleAction)?;
        self.preflight_intent(&intent, account)?;
        Ok(intent)
    }

    fn preflight_intent(
        &self,
        intent: &CostedIntent,
        account: AccountId,
    ) -> Result<(), WorldError> {
        intent
            .intent_id
            .tick
            .checked_add(u64::from(intent.duration - 1))
            .ok_or(WorldError::Overflow)?;
        let deferred = self.deferred_now(intent)?;
        self.preflight_form(intent, account, &deferred)
    }

    /// The preflight of one form of an intent: the payouts in `deferred` are
    /// owed and hold nothing.
    fn preflight_form(
        &self,
        intent: &CostedIntent,
        account: AccountId,
        deferred: &[DeferredPayout],
    ) -> Result<(), WorldError> {
        let holds: Vec<_> = self
            .holds(intent, account, self.rules_revision, deferred)?
            .into_iter()
            .map(|hold| (hold.from, hold.resource, hold.amount))
            .collect();
        let movements: Vec<_> = if intent.duration == 1 {
            self.movements(intent, account, self.rules_revision, deferred)?
                .into_iter()
                .map(|movement| {
                    (
                        movement.from,
                        movement.to,
                        movement.resource,
                        movement.amount,
                    )
                })
                .collect()
        } else {
            vec![]
        };
        self.economy
            .preflight_action(&holds, &movements, intent.duration == 1, self.tick)
            .map_err(WorldError::Economy)?;
        let mut person = self
            .people
            .get(&intent.actor)
            .ok_or(WorldError::MissingPerson(intent.actor))?
            .clone();
        if intent.duration == 1 {
            self.next_transaction
                .checked_add(1)
                .ok_or(WorldError::Overflow)?;
            person
                .apply_effect_at(
                    intent,
                    PaymentProof::Paid {
                        intent_id: intent.intent_id,
                        transaction_id: self.next_transaction,
                        costs: intent.costs.clone(),
                        payouts: intent.payouts.clone(),
                    },
                    self.tick,
                )
                .map_err(WorldError::People)?;
        } else {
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
        }
        person.validate().map_err(WorldError::People)
    }

    /// Explain every configured binding in stable action-ID order. Admission
    /// checks only touched balances and the actor, without speculative writes.
    ///
    /// A person whose bound wallet is at another physical site is a valid
    /// post-travel state, not a broken world: evaluation reports every bound
    /// action as known-unavailable instead of aborting the whole autonomy
    /// batch. `start_action` and `progress_action` keep their strict location
    /// guard, so the wallet never moves and no stock is teleported.
    pub fn evaluate_bound_actions(&self, actor: PersonId) -> Result<Decision, WorldError> {
        let RankedAlternatives {
            alternatives,
            rejected,
            weights,
        } = self.rank_bound_actions(actor)?;
        // The scores in action-ID order, as each binding's decision gave them.
        let mut scores: Vec<CandidateScore> = alternatives
            .iter()
            .map(|alternative| CandidateScore {
                action_id: alternative.intent.action_id,
                score: alternative.score,
            })
            .collect();
        scores.sort_by_key(|score| score.action_id);
        Ok(Decision {
            selected: alternatives
                .into_iter()
                .next()
                .map(|alternative| alternative.intent),
            scores,
            rejected,
            weights,
        })
    }

    /// Every bound action the actor could start now, best first: the higher
    /// score, and between equal scores the lower action ID. The first is what
    /// [`World::evaluate_bound_actions`] selects; the rest are what the actor
    /// would take if that one were not to be had. Read-only, and the same
    /// refusals and errors as the evaluation.
    pub fn rank_bound_actions(&self, actor: PersonId) -> Result<RankedAlternatives, WorldError> {
        let account = self.actor_binding(actor)?.account;
        if let Err(error) = self.check_action_actor(actor, account) {
            if matches!(error, WorldError::InvalidMovement)
                && self.bound_wallet_is_elsewhere(actor, account)
            {
                let decision = self.unavailable_decision(actor)?;
                return Ok(RankedAlternatives {
                    alternatives: Vec::new(),
                    rejected: decision.rejected,
                    weights: decision.weights,
                });
            }
            return Err(error);
        }
        let person = self
            .people
            .get(&actor)
            .ok_or(WorldError::MissingPerson(actor))?;
        // The empty decision carries the configured weights and any error of
        // the person or the configuration.
        let mut result = person
            .decide_from_templates(self.tick, &[], &DecisionContext::default(), &self.decisions)
            .map_err(WorldError::People)?;
        let mut alternatives = Vec::new();
        for binding in self.bindings_for(actor) {
            let decision = match self.bound_action_decision(actor, binding.action_id, account) {
                Ok(decision) => decision,
                // World validation already checked structural bindings; this
                // failure denotes a counterparty unavailable at this location.
                Err(WorldError::InvalidBinding) => {
                    result.rejected.push(RejectedCandidate {
                        action_id: binding.action_id,
                        reason: RejectionReason::KnownUnavailable,
                    });
                    continue;
                }
                Err(WorldError::InfeasibleAction) => {
                    result.rejected.push(RejectedCandidate {
                        action_id: binding.action_id,
                        reason: RejectionReason::KnownUnavailable,
                    });
                    continue;
                }
                Err(error) => return Err(error),
            };
            result.rejected.extend(decision.rejected);
            if let Some(intent) = decision.selected {
                if let Err(error) = self.preflight_intent(&intent, account) {
                    let reason = match error {
                        WorldError::Economy(
                            crate::economy::EconomyError::InsufficientAvailable,
                        ) => {
                            // People checked individual costs/payer funds;
                            // real provisions or aggregate holds are missing.
                            RejectionReason::KnownUnavailable
                        }
                        WorldError::Overflow => RejectionReason::InvalidCandidate,
                        // An unexplained invariant failure must not be hidden
                        // as ordinary scarcity by the autonomy boundary.
                        error => return Err(error),
                    };
                    result.rejected.push(RejectedCandidate {
                        action_id: binding.action_id,
                        reason,
                    });
                    continue;
                }
                let score = decision.scores[0].score;
                alternatives.push(RankedAlternative { intent, score });
            }
        }
        alternatives.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.intent.action_id.cmp(&b.intent.action_id))
        });
        result.rejected.sort_by_key(|rejected| rejected.action_id);
        Ok(RankedAlternatives {
            alternatives,
            rejected: result.rejected,
            weights: result.weights,
        })
    }

    /// The actor's proposal for a simultaneous tick: the ranking of
    /// [`World::rank_bound_actions`], each alternative with what starting it
    /// would take, read from the present state alone. Where a payer declared
    /// a wage deferral, the form in which its payouts are owed stands right
    /// behind the form that would start now, with the same score; it takes
    /// nothing of that payer. Somebody whose action was cancelled in this
    /// tick is busy: they could start nothing. Read-only.
    pub fn propose_bound_actions(&self, actor: PersonId) -> Result<ActionProposal, WorldError> {
        if self.cancelled_this_tick(actor) {
            return Err(WorldError::Busy);
        }
        let RankedAlternatives {
            alternatives: ranked,
            rejected,
            weights,
        } = self.rank_bound_actions(actor)?;
        let account = self.actor_binding(actor)?.account;
        let mut alternatives = Vec::new();
        for RankedAlternative { intent, score } in ranked {
            for deferred in self.forms_of(&intent, account)? {
                let bundle = self.bundle_of(&intent, account, &deferred)?;
                alternatives.push(ProposedAlternative {
                    intent: intent.clone(),
                    score,
                    deferred,
                    bundle,
                });
            }
        }
        Ok(ActionProposal {
            actor,
            alternatives,
            rejected,
            weights,
        })
    }

    /// What starting one form of `intent` takes: every hold on a balance, a
    /// declared wage allowance for each payout paid now, the actor's time and
    /// their one action of the tick, and for a service action its use, its
    /// places and a pool of the staff who are free.
    fn bundle_of(
        &self,
        intent: &CostedIntent,
        account: AccountId,
        deferred: &[DeferredPayout],
    ) -> Result<Bundle, WorldError> {
        fn add(
            claims: &mut BTreeMap<Thing, u64>,
            thing: Thing,
            amount: u64,
        ) -> Result<(), WorldError> {
            if amount > 0 {
                let total = claims.entry(thing).or_default();
                *total = total.checked_add(amount).ok_or(WorldError::Overflow)?;
            }
            Ok(())
        }
        fn units(amount: Quantity) -> Result<u64, WorldError> {
            u64::try_from(amount.scaled()).map_err(|_| WorldError::Overflow)
        }
        let actor = intent.actor;
        let mut claims = BTreeMap::new();
        for hold in self.holds(intent, account, self.rules_revision, deferred)? {
            add(
                &mut claims,
                Thing::Balance {
                    account: hold.from,
                    resource: hold.resource,
                },
                units(hold.amount)?,
            )?;
        }
        let payers = &self.binding(actor, intent.action_id)?.payout_accounts;
        for (index, (payout, payer)) in intent.payouts.iter().zip(payers).enumerate() {
            if deferred.iter().any(|entry| entry.payout == index)
                || self.wage_allowance_room(*payer, payout.resource).is_none()
            {
                continue;
            }
            add(
                &mut claims,
                Thing::WageAmount {
                    payer: *payer,
                    resource: payout.resource,
                },
                units(payout.amount)?,
            )?;
            add(
                &mut claims,
                Thing::WagePayouts {
                    payer: *payer,
                    resource: payout.resource,
                },
                1,
            )?;
        }
        add(&mut claims, Thing::PersonTime { person: actor }, 1)?;
        add(&mut claims, Thing::PersonalAction { person: actor }, 1)?;
        let mut pools = Vec::new();
        if let Some((service, facility, free, minimum)) =
            self.service_claim_parts(actor, intent.action_id)?
        {
            add(&mut claims, Thing::ServiceUse { service }, 1)?;
            add(&mut claims, Thing::ServiceConcurrent { service }, 1)?;
            add(&mut claims, Thing::FacilityPlace { facility }, 1)?;
            if minimum > 0 {
                pools.push(Pool {
                    candidates: free
                        .into_iter()
                        .map(|person| Thing::PersonTime { person })
                        .collect(),
                    count: u32::from(minimum),
                });
            }
        }
        Ok(Bundle {
            claims: claims
                .into_iter()
                .map(|(thing, amount)| Claim { thing, amount })
                .collect(),
            pools,
            requires: vec![actor],
        })
    }

    /// True only for the specific, legitimate case: the actor has a known
    /// physical position and the bound wallet has a known different site.
    /// In-transit, unknown and unlocated-wallet states keep their strict
    /// `InvalidMovement` classification.
    fn bound_wallet_is_elsewhere(&self, actor: PersonId, account: AccountId) -> bool {
        let Some(super::CurrentPosition::KnownAt(position)) = self.current_position(actor) else {
            return false;
        };
        self.economy
            .account(account)
            .ok()
            .and_then(|account| account.location)
            .is_some_and(|site| site != crate::economy::StockLocation(position.0))
    }

    fn unavailable_decision(&self, actor: PersonId) -> Result<Decision, WorldError> {
        // Reuse the ordinary empty-candidate path so configured decision
        // weights and any people/config error keep their normal semantics.
        let person = self
            .people
            .get(&actor)
            .ok_or(WorldError::MissingPerson(actor))?;
        let mut decision = person
            .decide_from_templates(self.tick, &[], &DecisionContext::default(), &self.decisions)
            .map_err(WorldError::People)?;
        decision.selected = None;
        decision.scores.clear();
        decision.rejected = self
            .bindings_for(actor)
            .iter()
            .map(|binding| RejectedCandidate {
                action_id: binding.action_id,
                reason: RejectionReason::KnownUnavailable,
            })
            .collect();
        Ok(decision)
    }

    fn start_action_inner(
        &mut self,
        actor: PersonId,
        action: u64,
        account: AccountId,
    ) -> Result<ActionOutcome, WorldError> {
        if self.people.get(&actor).is_some_and(|person| {
            person.activity_history.iter().any(|event| {
                event.tick == self.tick && event.kind == crate::people::ActivityEventKind::Cancelled
            })
        }) {
            return Err(WorldError::Busy);
        }
        let decision = self.bound_action_decision(actor, action, account)?;
        let intent = decision.selected.ok_or(WorldError::InfeasibleAction)?;
        self.service_assessment_for_action(actor, action)?;
        intent
            .intent_id
            .tick
            .checked_add(u64::from(intent.duration - 1))
            .ok_or(WorldError::Overflow)?;
        let deferred = self.deferred_now(&intent)?;
        self.begin_intent(actor, account, intent, deferred, None)
    }

    /// The frame a plan made now is bound to.
    pub const fn frame(&self) -> Frame {
        Frame {
            tick: self.tick,
            rules_revision: self.rules_revision,
        }
    }

    /// Apply the actions arbitration admitted, in the order given, in one
    /// transaction. Nothing is scored and nothing is chosen: each plan is
    /// checked against the present state and started as it is. A plan of
    /// another frame, or one that does not fit, refuses them all.
    pub fn admit_planned_actions(
        &mut self,
        frame: Frame,
        plans: &[PlannedAction],
    ) -> Result<Vec<ActionOutcome>, WorldError> {
        Ok(self
            .admit_planned_actions_recorded(frame, plans)?
            .into_iter()
            .map(|transition| transition.outcome)
            .collect())
    }

    /// [`World::admit_planned_actions`], telling what each plan touched.
    pub fn admit_planned_actions_recorded(
        &mut self,
        frame: Frame,
        plans: &[PlannedAction],
    ) -> Result<Vec<ActionTransition>, WorldError> {
        if frame != self.frame() {
            return Err(WorldError::StaleFrame);
        }
        if plans.iter().any(|plan| {
            plan.intent.intent_id.tick != frame.tick
                || plan.intent.actor != plan.intent.intent_id.actor
        }) {
            return Err(WorldError::StaleFrame);
        }
        // All of them against the state read, counted together, before any
        // is applied.
        let mut left = BTreeMap::new();
        for plan in plans {
            self.check_plan(plan, &mut left)?;
        }
        self.transaction(|candidate| {
            plans
                .iter()
                .map(|plan| candidate.recorded(&plan.intent, |world, _| world.start_planned(plan)))
                .collect()
        })
    }

    /// Whether the bound-labour rule bars `actor` from this work: the bound
    /// work for the employer they are bound to and nobody else, and a hostage
    /// works for nobody unless the holder put them to work.
    fn work_is_barred(
        &self,
        actor: PersonId,
        binding: &ActionBinding,
        template: &ActionTemplate,
    ) -> bool {
        template.kind == crate::people::ActionKind::Work
            && match self.bound_employer(actor) {
                Some(employer) => binding
                    .payout_accounts
                    .iter()
                    .any(|payer| *payer != employer),
                None => self.hostage_of(actor).is_some(),
            }
    }

    /// Whether an action of `actor` was cancelled in this tick: they cannot
    /// start another in it.
    fn cancelled_this_tick(&self, actor: PersonId) -> bool {
        self.people.get(&actor).is_some_and(|person| {
            person.activity_history.iter().any(|event| {
                event.tick == self.tick && event.kind == crate::people::ActivityEventKind::Cancelled
            })
        })
    }

    /// How much of `thing` is free in the present state: what the claims of a
    /// tick are counted against (contract K1, the budget of the tick).
    pub fn free_of(&self, thing: &Thing) -> Result<u64, WorldError> {
        Ok(match thing {
            Thing::Balance { account, resource } => u64::try_from(
                self.economy
                    .try_available(*account, *resource)
                    .map_err(WorldError::Economy)?
                    .scaled(),
            )
            .unwrap_or(0),
            Thing::WageAmount { payer, resource } => {
                match self.wage_allowance_room(*payer, *resource) {
                    Some((amount, _)) => u64::try_from(amount.scaled()).unwrap_or(0),
                    None => u64::MAX,
                }
            }
            Thing::WagePayouts { payer, resource } => {
                match self.wage_allowance_room(*payer, *resource) {
                    Some((_, payouts)) => u64::from(payouts),
                    None => u64::MAX,
                }
            }
            // Free to act or to serve: not at something already, on the
            // way somewhere, or at an activity.
            Thing::PersonTime { person } => u64::from(self.people.get(person).is_some_and(|who| {
                who.activity.is_none()
                    && !(self.pending.contains_key(person)
                        || self.is_operating(*person)
                        || self.has_native_travel_request(*person)
                        || self.movement_engages(*person)
                        || self.is_claimed_service_staff(*person))
            })),
            // One action started in a tick, and none after one was settled
            // or cancelled in it.
            Thing::PersonalAction { person } => u64::from(
                self.people.contains_key(person)
                    && !(self.pending.contains_key(person)
                        || self.last_action_settlement.get(person) == Some(&self.tick)
                        || self.cancelled_this_tick(*person)),
            ),
            Thing::ServiceUse { service } => self.service_free(*service)?.0,
            Thing::ServiceConcurrent { service } => self.service_free(*service)?.1,
            Thing::FacilityPlace { facility } => self.facility_free(facility)?,
        })
    }

    /// The forms `intent` may start in, read from the present state: the one
    /// that would start now and, where it differs and can start, the one in
    /// which every payout of a payer with a declared deferral is owed. That
    /// second form defers a payer that could pay, too: it is what remains
    /// when the cash went to somebody else, and it takes nothing.
    fn forms_of(
        &self,
        intent: &CostedIntent,
        account: AccountId,
    ) -> Result<Vec<Vec<DeferredPayout>>, WorldError> {
        let now = self.deferred_now(intent)?;
        let payers = &self
            .binding(intent.actor, intent.action_id)?
            .payout_accounts;
        let owed: Vec<DeferredPayout> = payers
            .iter()
            .enumerate()
            .filter_map(|(payout, payer)| {
                self.active_wage_deferral(*payer)
                    .map(|(policy, _)| DeferredPayout {
                        payout,
                        policy,
                        obligation: None,
                    })
            })
            .collect();
        if owed == now {
            return Ok(vec![now]);
        }
        match self.preflight_form(intent, account, &owed) {
            Ok(()) => Ok(vec![now, owed]),
            // What it would hold is not there: this form is not open. Any
            // other failure is not scarcity and is not hidden.
            Err(WorldError::Economy(crate::economy::EconomyError::InsufficientAvailable)) => {
                Ok(vec![now])
            }
            Err(error) => Err(error),
        }
    }

    /// One plan against the state the tick read, before anything is applied:
    /// every admission check of [`World::start_action`] that is not the
    /// choice itself, the form and the staff the plan names, and what it
    /// takes, counted in `left` together with the plans before it. So what a
    /// plan pays, frees or finishes during the commit is not there for a
    /// later plan of the same tick.
    fn check_plan(
        &self,
        plan: &PlannedAction,
        left: &mut BTreeMap<Thing, u64>,
    ) -> Result<(), WorldError> {
        let intent = &plan.intent;
        let (actor, action) = (intent.actor, intent.action_id);
        // Cancelled in this tick, or already given an action by a plan
        // before this one.
        if self.cancelled_this_tick(actor)
            || left.get(&Thing::PersonalAction { person: actor }) == Some(&0)
        {
            return Err(WorldError::Busy);
        }
        let account = self.actor_binding(actor)?.account;
        if let Err(error) = self.check_action_actor(actor, account) {
            if self.is_service_bound(actor, action) && matches!(error, WorldError::InvalidMovement)
            {
                return Err(WorldError::InfeasibleAction);
            }
            return Err(error);
        }
        self.intent_matches_template(intent, self.rules_revision)?;
        let binding = self.binding(actor, action)?.clone();
        self.binding_available_at(&binding, account)?;
        let template = self.template(action)?.clone();
        if self.work_is_barred(actor, &binding, &template) {
            return Err(WorldError::InfeasibleAction);
        }
        // The service of the action stands open in the state read: its
        // facility, its site, its capacity and its staff.
        self.service_assessment_for_action(actor, action)?;
        // The refusals of the decision that are not a score: whether the
        // person may do this at all, and its budget.
        let context = self.decision_context(actor, account, &binding, &template)?;
        let generation = self
            .people
            .get(&actor)
            .ok_or(WorldError::MissingPerson(actor))?
            .generate_candidates(self.tick, &[template], &context)
            .map_err(WorldError::People)?;
        match generation.candidates.as_slice() {
            [candidate] if generation.rejected.is_empty() && candidate.within_budget() => {}
            _ => return Err(WorldError::InfeasibleAction),
        }
        if !self.forms_of(intent, account)?.contains(&plan.deferred) {
            return Err(WorldError::InfeasibleAction);
        }
        let bundle = self.bundle_of(intent, account, &plan.deferred)?;
        // The staff named: as many as the pool asks, from it, in its order.
        let named: Vec<Thing> = plan
            .staff
            .iter()
            .map(|person| Thing::PersonTime { person: *person })
            .collect();
        match bundle.pools.as_slice() {
            [] if named.is_empty() => {}
            [] => return Err(WorldError::InvalidBinding),
            [pool] => {
                let chosen: Vec<&Thing> = pool
                    .candidates
                    .iter()
                    .filter(|candidate| named.contains(candidate))
                    .collect();
                if named.len() != pool.count as usize
                    || chosen.len() != named.len()
                    || chosen.iter().zip(&named).any(|(a, b)| *a != b)
                {
                    return Err(WorldError::InfeasibleAction);
                }
            }
            _ => return Err(WorldError::InvalidBinding),
        }
        let taken = bundle
            .claims
            .into_iter()
            .map(|claim| (claim.thing, claim.amount))
            .chain(named.into_iter().map(|thing| (thing, 1)));
        for (thing, amount) in taken {
            let free = match left.get(&thing) {
                Some(free) => *free,
                None => self.free_of(&thing)?,
            };
            left.insert(
                thing,
                free.checked_sub(amount)
                    .ok_or(WorldError::InfeasibleAction)?,
            );
        }
        Ok(())
    }

    /// Start a plan [`World::check_plan`] accepted.
    fn start_planned(&mut self, plan: &PlannedAction) -> Result<ActionOutcome, WorldError> {
        let intent = &plan.intent;
        let (actor, action) = (intent.actor, intent.action_id);
        let account = self.actor_binding(actor)?.account;
        if let Err(error) = self.check_action_actor(actor, account) {
            if self.is_service_bound(actor, action) && matches!(error, WorldError::InvalidMovement)
            {
                return Err(WorldError::InfeasibleAction);
            }
            return Err(error);
        }
        self.begin_intent(
            actor,
            account,
            intent.clone(),
            plan.deferred.clone(),
            Some(&plan.staff),
        )
    }

    /// Start `intent` in the form given: hold what it takes, admit it to its
    /// service, count the wages paid now against the allowance, and settle it
    /// at once when it lasts one tick. `staff` names who serves; without it
    /// the service takes the first who stand free.
    fn begin_intent(
        &mut self,
        actor: PersonId,
        account: AccountId,
        intent: CostedIntent,
        deferred: Vec<DeferredPayout>,
        staff: Option<&[PersonId]>,
    ) -> Result<ActionOutcome, WorldError> {
        let action = intent.action_id;
        let mut reservations = Vec::new();
        for hold in self.holds(&intent, account, self.rules_revision, &deferred)? {
            reservations.push(
                self.economy
                    .stage_reservation(
                        hold.from,
                        hold.resource,
                        hold.amount,
                        &Self::reservation_purpose(intent.intent_id),
                        self.tick,
                    )
                    .map_err(WorldError::Economy)?,
            );
        }
        self.admit_service(actor, &intent, self.rules_revision, staff)?;
        let payers = self.binding(actor, action)?.payout_accounts.clone();
        for (index, (payout, payer)) in intent.payouts.iter().zip(&payers).enumerate() {
            if deferred.iter().all(|entry| entry.payout != index) {
                self.use_wage_allowance(*payer, payout.resource, payout.amount)?;
            }
        }
        let mut pending = PendingAction {
            intent: intent.clone(),
            account,
            rules_revision: self.rules_revision,
            remaining: intent.duration,
            progressed_at: self.tick,
            reservations,
            suspended: false,
            deferred,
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
        self.transaction(|candidate| candidate.progress_action_inner(actor))
    }

    /// Progress an ordered worklist of pending actions in one transaction.
    ///
    /// Each actor still observes the writes of the previous actor, exactly like
    /// repeated [`World::progress_action`] calls, but the batch shares one
    /// candidate World and one closing validation. The runtime worklist is
    /// frozen before decisions, so its actors never interact through selection;
    /// batching therefore preserves both settlement order and rollback.
    pub fn progress_actions(
        &mut self,
        actors: &[PersonId],
    ) -> Result<Vec<ProgressedAction>, WorldError> {
        if actors.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(WorldError::InvalidConfiguration);
        }
        self.transaction(|candidate| {
            let mut results = Vec::with_capacity(actors.len());
            for &actor in actors {
                let person_before = candidate.people.get(&actor).cloned();
                let ledger_start = candidate.economy.ledger.len();
                // Only the accounts this actor writes are copied, each just
                // before its first write, instead of every account in the
                // World for each actor.
                candidate.economy.begin_account_journal();
                let outcome = candidate.progress_action_inner(actor);
                let first_writes = candidate.economy.take_account_journal();
                let outcome = outcome?;
                let person_before = person_before.ok_or(WorldError::MissingPerson(actor))?;
                // A journal lost to a replaced economy cannot vouch for the
                // accounts it did not note: fail rather than guess.
                let mut first_writes = first_writes.ok_or(WorldError::InvalidEconomy)?;
                let ledger = candidate.economy.ledger[ledger_start..].to_vec();
                // Every account mutation during progress is a ledger movement;
                // the entries name the exact accounts the caller must diff.
                let touched: BTreeSet<AccountId> = ledger
                    .iter()
                    .flat_map(|entry| entry.from.into_iter().chain(entry.to))
                    .collect();
                // An account the journal did not note was not written, so its
                // value now is its value before this actor; one it noted as
                // absent was created by this actor.
                let accounts_before = touched
                    .iter()
                    .filter_map(|id| match first_writes.remove(id) {
                        Some(before) => before.map(|account| (*id, account)),
                        None => candidate.economy.accounts.get(id).cloned().map(|account| {
                            crate::cost::record_progress_accounts(1);
                            (*id, account)
                        }),
                    })
                    .collect();
                let accounts_after = touched
                    .iter()
                    .map(|id| {
                        candidate
                            .economy
                            .account(*id)
                            .cloned()
                            .map(|account| (*id, account))
                            .map_err(WorldError::Economy)
                    })
                    .collect::<Result<BTreeMap<_, _>, _>>()?;
                results.push(ProgressedAction {
                    actor,
                    outcome,
                    person_before,
                    person_after: candidate
                        .people
                        .get(&actor)
                        .cloned()
                        .ok_or(WorldError::MissingPerson(actor))?,
                    accounts_before,
                    accounts_after,
                    ledger,
                });
            }
            Ok(results)
        })
    }

    fn progress_action_inner(&mut self, actor: PersonId) -> Result<ActionOutcome, WorldError> {
        let pending = self
            .pending
            .get(&actor)
            .ok_or(WorldError::MissingPendingAction)?
            .clone();
        if pending.suspended {
            return Err(WorldError::Busy);
        }
        let account = self
            .economy
            .account(pending.account)
            .map_err(WorldError::Economy)?;
        match self.current_position(actor) {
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
        let elapsed = self
            .tick
            .get()
            .checked_sub(pending.progressed_at.get())
            .ok_or(WorldError::RetrogradeTick)?;
        if elapsed == 0 {
            return Err(WorldError::Busy);
        }
        let ticks = elapsed.min(u64::from(pending.remaining)) as u32;
        let progress = self
            .people
            .get_mut(&actor)
            .ok_or(WorldError::MissingPerson(actor))?
            .progress_activity(self.tick, ticks)
            .map_err(WorldError::People)?;
        if matches!(progress, ActivityProgress::Completed { .. }) {
            self.complete_action(actor)
        } else {
            let state = self
                .pending
                .get_mut(&actor)
                .ok_or(WorldError::MissingPendingAction)?;
            state.remaining -= ticks;
            state.progressed_at = self.tick;
            Ok(ActionOutcome {
                intent_id: pending.intent.intent_id,
                completed: false,
                transaction_id: None,
            })
        }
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
                    .stage_release(*reservation, self.tick)
                    .map_err(WorldError::Economy)?;
            }
            // The wages of this work are never paid: they go back to the
            // allowance they were counted against when it started.
            let snapshot = self.rule_snapshot(pending.rules_revision)?;
            let payers = binding_in_snapshot(snapshot, actor, pending.intent.action_id)?
                .payout_accounts
                .clone();
            let started = pending.intent.intent_id.tick;
            for (index, (payout, payer)) in pending.intent.payouts.iter().zip(&payers).enumerate() {
                if pending.deferred.iter().all(|entry| entry.payout != index) {
                    self.return_wage_allowance(*payer, payout.resource, payout.amount, started)?;
                }
            }
            self.pending.remove(&actor);
            self.finish_service(actor, false)?;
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
                .stage_release(*reservation, self.tick)
                .map_err(WorldError::Economy)?;
        }
        pending.reservations.clear();
        pending.progressed_at = self.tick;
        pending.suspended = true;
        self.pending.insert(actor, pending);
        self.suspend_service(actor)?;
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
            let holds = candidate.holds(
                &pending.intent,
                pending.account,
                pending.rules_revision,
                &pending.deferred,
            )?;
            let mut reservations = Vec::with_capacity(holds.len());
            for hold in holds {
                reservations.push(
                    candidate
                        .economy
                        .stage_reservation(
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
            candidate.resume_service(actor)?;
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
        self.finish_service(actor, true)?;
        let intent = &pending.intent;
        let movements = self.movements(
            intent,
            pending.account,
            pending.rules_revision,
            &pending.deferred,
        )?;
        for reservation in pending.reservations {
            self.economy
                .stage_release(reservation, self.tick)
                .map_err(WorldError::Economy)?;
        }
        let first = self.economy.ledger.len();
        for movement in movements {
            match movement.to {
                Some(to) => self.economy.stage_transfer(
                    movement.from,
                    to,
                    movement.resource,
                    movement.amount,
                    self.tick,
                    "transfer",
                ),
                None => self.economy.stage_consumption(
                    movement.from,
                    movement.resource,
                    movement.amount,
                    self.tick,
                ),
            }
            .map_err(WorldError::Economy)?;
        }
        let ledger_ids: Vec<_> = self.economy.ledger[first..]
            .iter()
            .map(|entry| entry.id)
            .collect();
        // A deferred payout moves nothing: the payer now owes it.
        let mut deferred = pending.deferred.clone();
        for entry in &mut deferred {
            let wage = self
                .deferred_wage(intent, pending.account, pending.rules_revision, entry)
                .ok_or(WorldError::InvalidReceipt)?;
            entry.obligation = Some(self.create_deferred_wage(wage)?);
        }
        let transaction_id = self.next_transaction;
        self.next_transaction = transaction_id.checked_add(1).ok_or(WorldError::Overflow)?;
        // The proof records that the payout was settled, in cash or as a debt.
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
            ledger_ids,
            deferred,
        });
        self.last_action_settlement.insert(actor, self.tick);
        Ok(ActionOutcome {
            intent_id: intent.intent_id,
            completed: true,
            transaction_id: Some(transaction_id),
        })
    }
}

#[cfg(test)]
mod binding_lookup_tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use crate::people::{ActionTemplateConfig, DecisionConfig};
    use crate::world::{LifecyclePolicy, OperationalConfig, RulesSnapshot};

    fn binding(actor: u64, action_id: u64) -> ActionBinding {
        ActionBinding {
            actor: PersonId(actor),
            action_id,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: vec![],
        }
    }

    fn snapshot_with(bindings: Vec<ActionBinding>) -> RulesSnapshot {
        RulesSnapshot {
            revision: 1,
            captured_at: Tick::ZERO,
            ledger_boundary: 0,
            ownership_sequence: 0,
            actions: ActionTemplateConfig {
                version: 1,
                templates: vec![],
            },
            decisions: DecisionConfig::default(),
            actors: BTreeMap::new(),
            bindings,
            lifecycle_policy: LifecyclePolicy::default(),
            existing_internal_group_ids: BTreeSet::new(),
            operations: OperationalConfig::default(),
            service_definitions: vec![],
            service_bindings: vec![],
        }
    }

    fn reset_probes() {
        BINDING_LOOKUP_PROBES.with(|probes| probes.set(0));
    }

    fn probes() -> u64 {
        BINDING_LOOKUP_PROBES.with(std::cell::Cell::get)
    }

    #[test]
    fn snapshot_lookup_matches_the_linear_search() {
        let mut keys = Vec::new();
        for actor in [1u64, 2, 3, 5, 8] {
            for action_id in [1u64, 2, 4, 7, 11] {
                if (actor + action_id) % 3 != 0 {
                    keys.push((actor, action_id));
                }
            }
        }
        keys.sort_unstable();
        keys.dedup();
        let snapshot = snapshot_with(
            keys.iter()
                .map(|&(actor, action_id)| binding(actor, action_id))
                .collect(),
        );

        let mut candidates = keys.clone();
        for actor in [0u64, 1, 3, 4, 6, 8, 9, 999] {
            for action_id in [0u64, 1, 3, 5, 11, 12, 999] {
                candidates.push((actor, action_id));
            }
        }
        for (actor, action_id) in candidates {
            let actor = PersonId(actor);
            let linear = snapshot
                .bindings
                .iter()
                .find(|binding| binding.actor == actor && binding.action_id == action_id);
            let mut expected = Ok(());
            let actual = binding_in_snapshot(&snapshot, actor, action_id);
            if linear.is_none() {
                expected = Err(WorldError::InvalidBinding);
            }
            match (linear, actual) {
                (Some(linear), Ok(actual)) => assert_eq!(actual, linear),
                (None, Err(error)) => assert_eq!(error, expected.unwrap_err()),
                (linear, actual) => panic!(
                    "lookup ({} , {}) disagreed: linear={linear:?} lookup={actual:?}",
                    actor.0, action_id
                ),
            }
        }
    }

    #[test]
    fn snapshot_lookup_probes_are_logarithmic() {
        let count = 1024usize;
        let bindings = (0..count)
            .map(|index| {
                let actor = (index / 4 + 1) as u64;
                let action_id = (index % 4 + 1) as u64;
                binding(actor, action_id)
            })
            .collect::<Vec<_>>();
        let snapshot = snapshot_with(bindings);
        assert!(snapshot.bindings.windows(2).all(|pair| {
            (pair[0].actor, pair[0].action_id) < (pair[1].actor, pair[1].action_id)
        }));

        let bound = (count as f64).log2().ceil() as u64 + 2;
        let lookups = [(1u64, 1u64), (128, 2), (256, 4), (0, 0), (100, 5), (257, 1)];
        for (actor, action_id) in lookups {
            reset_probes();
            let result = binding_in_snapshot(&snapshot, PersonId(actor), action_id);
            let seen = probes();
            if (1..=256).contains(&actor) && (1..=4).contains(&action_id) {
                assert!(result.is_ok());
            } else {
                assert_eq!(result, Err(WorldError::InvalidBinding));
            }
            assert!(
                seen >= 1 && seen <= bound,
                "lookup ({actor}, {action_id}) in {count} bindings took {seen} probes, bound {bound}"
            );
        }
    }
}
