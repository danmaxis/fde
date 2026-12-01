//! Receipted FDE production from declared abstract-producer recipes.
//!
//! Doc 05 §4 permits a farm to yield five units per day without simulating each
//! plant, and §2/§4 permit NPC labour to be aggregated per shift. This module
//! therefore records an *abstract producer* selected by the plan's account: the
//! host declares access, maintenance and an aggregate labour capacity, and the
//! core validates already ordered canonical inputs.
//!
//! Declared limitation (not a hidden claim): per-recipe, per-tick `labor` is an
//! aggregate capacity number with no worker identities. Core enforces the
//! cumulative cap inside one recipe and one tick; it cannot detect the same
//! host crew being declared to two recipes, a patrol and a contract in the same
//! tick. Labor is capacity, never stock, and never a named-worker occupancy
//! guarantee. Likewise `source`/`proof` are consistency provenance, not
//! authentication, and no physical asset or installation is required.
//!
//! Only the world's canonical ledger creates the output `Source` row. A recipe
//! whose authority is native (`Game`) may be registered so the host can observe
//! it, but a native output is never minted by FDE.

use std::collections::{BTreeMap, BTreeSet};

use fde_types::{Quantity, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::{ensure, max_ownership_sequence, well_formed};
use super::split::AvailableSweep;
use super::{World, WorldError};
use crate::economy::{
    AccountId, AccountOwner, Economy, EconomyError, LedgerId, LedgerMovement, ProductionPlan,
    ProductionRecipe, RecipeId,
};
use crate::people::LifeState;
use crate::resources::{ProductionAuthority, ResourceKind};

pub(super) const PRODUCTION_PHASE_PREFIX: &str = "world_production_phase:";

/// Cause namespaces already claimed by other World stores. A recipe source is
/// the cause of its `production` ledger row, so reusing one of these would make
/// that row look like a shipment, a remote-contract settlement or an operation
/// payment and break the existing all-store ledger closure.
const RESERVED_CAUSES: [&str; 3] = ["shipment_", "remote_contract_", "operation:"];

pub(super) fn production_phase_marker(r: &ProductionReceipt) -> Result<String, WorldError> {
    serde_json::to_string(r)
        .map(|json| format!("{PRODUCTION_PHASE_PREFIX}{json}"))
        .map_err(|_| WorldError::InvalidReceipt)
}

/// Distinct from `Denied`: unknown, unsupported and temporarily unavailable are
/// not a known-zero refusal and must stay typed in the receipt.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProductionAvailability {
    Granted,
    Denied,
    Unknown,
    Unsupported,
    TemporarilyUnavailable,
}

/// Canonical host-side summary for the plan's account at the input tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionEvidence {
    pub access: ProductionAvailability,
    pub maintenance: ProductionAvailability,
    pub expires_at: Tick,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProductionCommand {
    RegisterRecipe {
        source: String,
        output: fde_types::ResourceId,
        output_capacity: Quantity,
        labor_capacity: Quantity,
        inputs: Vec<(fde_types::ResourceId, Quantity)>,
        authority: ProductionAuthority,
    },
    /// `plan.account` plus `plan.recipe` identify the abstract producer; `by`
    /// asserts control of that account and is not authentication.
    Produce {
        by: AccountOwner,
        #[serde(deserialize_with = "strict_plan")]
        plan: ProductionPlan,
        evidence: ProductionEvidence,
    },
}

/// `ProductionPlan` and `ProductionRecipe` are Economy value types that predate
/// this module and deliberately stay permissive there. Production embeds them
/// in its own receipts, so it decodes them through strict local mirrors: an
/// unknown key must fail *before* canonicalization, because a silently dropped
/// key leaves the derived phase marker byte-identical to the genuine one.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanWire {
    account: AccountId,
    recipe: RecipeId,
    quantity: Quantity,
    labor: Quantity,
    access_granted: bool,
    maintenance_current: bool,
}

impl From<PlanWire> for ProductionPlan {
    fn from(w: PlanWire) -> Self {
        Self {
            account: w.account,
            recipe: w.recipe,
            quantity: w.quantity,
            labor: w.labor,
            access_granted: w.access_granted,
            maintenance_current: w.maintenance_current,
        }
    }
}

fn strict_plan<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ProductionPlan, D::Error> {
    PlanWire::deserialize(d).map(ProductionPlan::from)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecipeWire {
    id: RecipeId,
    source: String,
    output: fde_types::ResourceId,
    output_capacity: Quantity,
    labor_capacity: Quantity,
    access_required: bool,
    maintained: bool,
    inputs: Vec<(fde_types::ResourceId, Quantity)>,
    authority: ProductionAuthority,
}

impl From<RecipeWire> for ProductionRecipe {
    fn from(w: RecipeWire) -> Self {
        Self {
            id: w.id,
            source: w.source,
            output: w.output,
            output_capacity: w.output_capacity,
            labor_capacity: w.labor_capacity,
            access_required: w.access_required,
            maintained: w.maintained,
            inputs: w.inputs,
            authority: w.authority,
        }
    }
}

fn strict_recipe<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ProductionRecipe, D::Error> {
    RecipeWire::deserialize(d).map(ProductionRecipe::from)
}

/// The bootstrap recipe map is a second embedding point, so its values use the
/// same strict mirror as a frozen receipt snapshot.
fn strict_recipes<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<RecipeId, ProductionRecipe>, D::Error> {
    BTreeMap::<RecipeId, RecipeWire>::deserialize(d)
        .map(|map| map.into_iter().map(|(id, w)| (id, w.into())).collect())
}

/// `Economy` keeps its recipe allocator private to its own module, but replay
/// must use that exact allocator instead of a `max(id)+1` guess: a genuine
/// imported save may hold `next_recipe` well above the highest surviving id.
/// Read it from Economy's own complete public serialization, which changes no
/// schema and never rewrites the imported counter.
///
/// Shared-hook note: a `pub(crate)` allocator accessor on `Economy` would avoid
/// this reserialization; it lives outside this module's ownership and is
/// reported to the coordinator rather than added here.
fn economy_recipe_allocator(economy: &Economy) -> Result<u64, WorldError> {
    serde_json::to_value(economy)
        .ok()
        .and_then(|value| value.get("next_recipe").and_then(serde_json::Value::as_u64))
        .ok_or(WorldError::InvalidReceipt)
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub command: ProductionCommand,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ProductionBottleneck {
    InputShortage {
        resource: fde_types::ResourceId,
        needed: Quantity,
        available: Quantity,
    },
    /// Cumulative remaining output capacity for this recipe and tick.
    OutputExhausted {
        remaining: Quantity,
    },
    /// Cumulative remaining declared labor capacity for this recipe and tick.
    LaborExhausted {
        remaining: Quantity,
    },
    Access(ProductionAvailability),
    Maintenance(ProductionAvailability),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ProductionOutcome {
    Registered(RecipeId),
    Completed,
    Blocked(Vec<ProductionBottleneck>),
}

/// The plan itself lives in `input`, so it is never copied twice.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionReceipt {
    pub sequence: u64,
    pub input: ProductionInput,
    pub tick: Tick,
    pub rules_revision: u64,
    pub ownership_sequence: u64,
    pub ledger_before: u64,
    pub phase_history_index: usize,
    pub outcome: ProductionOutcome,
    /// The exact recipe the branch used; frozen at registration.
    #[serde(deserialize_with = "strict_recipe")]
    pub recipe_snapshot: ProductionRecipe,
    pub owner: Option<AccountOwner>,
    pub ledger_ids: Vec<LedgerId>,
    pub output_used_before: Quantity,
    pub labor_used_before: Quantity,
}

/// Imported baseline is trusted state, not authenticated historical evidence.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProductionBootstrap {
    pub(super) tick: Tick,
    pub(super) rules_revision: u64,
    pub(super) ledger_boundary: u64,
    pub(super) ownership_sequence: u64,
    #[serde(deserialize_with = "strict_recipes")]
    pub(super) recipes: BTreeMap<RecipeId, ProductionRecipe>,
}

/// ADR-0007: where the receipt replay resumes once the oldest receipts have
/// been folded out. The imported bootstrap itself is never rewritten.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProductionOpening {
    /// Receipts folded so far; the next sequence is one more.
    receipts: u64,
    /// The last folded receipt's position in every replayed order.
    tick: Tick,
    rules_revision: u64,
    ledger: u64,
    ownership_sequence: u64,
    last_phase: usize,
    /// Every recipe known at the boundary: imported or registered since.
    #[serde(deserialize_with = "strict_recipes")]
    recipes: BTreeMap<RecipeId, ProductionRecipe>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProductionStore {
    pub(super) bootstrap: ProductionBootstrap,
    pub(super) receipts: Vec<ProductionReceipt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opening: Option<ProductionOpening>,
}

impl ProductionStore {
    pub(super) fn is_folded(&self) -> bool {
        self.opening.is_some()
    }

    pub(super) fn folded(&self) -> u64 {
        self.opening.as_ref().map_or(0, |opening| opening.receipts)
    }

    /// Receipts ever written, kept or folded.
    fn written(&self) -> Option<u64> {
        u64::try_from(self.receipts.len())
            .ok()?
            .checked_add(self.opening.as_ref().map_or(0, |opening| opening.receipts))
    }

    pub(super) fn bootstrap(economy: &Economy, tick: Tick, rules_revision: u64) -> Self {
        Self {
            bootstrap: ProductionBootstrap {
                tick,
                rules_revision,
                ledger_boundary: economy.max_ledger_id().0,
                ownership_sequence: max_ownership_sequence(economy),
                recipes: economy.recipes.clone(),
            },
            receipts: Vec::new(),
            opening: None,
        }
    }
}

/// One exact expected ledger row for a completed production call.
struct Row {
    resource: fde_types::ResourceId,
    quantity: Quantity,
    from: Option<AccountId>,
    to: Option<AccountId>,
    cause: String,
    operation: &'static str,
    movement: LedgerMovement,
}

impl Row {
    fn matches(&self, entry: &crate::economy::LedgerEntry, tick: Tick) -> bool {
        entry.tick == tick
            && entry.resource == self.resource
            && entry.quantity == self.quantity
            && entry.from == self.from
            && entry.to == self.to
            && entry.cause == self.cause
            && entry.operation == self.operation
            && entry.movement == self.movement
    }
}

/// `ceil(input_capacity * quantity / output_capacity)`, computed in i128 so a
/// tiny valid output still costs a positive input and nothing is rounded down.
fn input_need(
    input_capacity: Quantity,
    quantity: Quantity,
    output_capacity: Quantity,
) -> Result<Quantity, WorldError> {
    let scaled = i128::from(input_capacity.scaled())
        .checked_mul(i128::from(quantity.scaled()))
        .ok_or(WorldError::Overflow)?;
    let numerator = scaled
        .checked_add(i128::from(output_capacity.scaled()))
        .and_then(|sum| sum.checked_sub(1))
        .ok_or(WorldError::Overflow)?;
    let need = numerator / i128::from(output_capacity.scaled());
    i64::try_from(need)
        .ok()
        .and_then(Quantity::from_scaled)
        .ok_or(WorldError::Overflow)
}

/// Exact consume rows in recipe order, then the single output `Source` row.
fn completed_rows(
    recipe: &ProductionRecipe,
    plan: &ProductionPlan,
) -> Result<Vec<Row>, WorldError> {
    let mut rows = Vec::new();
    for (resource, capacity) in &recipe.inputs {
        rows.push(Row {
            resource: *resource,
            quantity: input_need(*capacity, plan.quantity, recipe.output_capacity)?,
            from: Some(plan.account),
            to: None,
            cause: "consumption".into(),
            operation: "consume",
            movement: LedgerMovement::Sink,
        });
    }
    rows.push(Row {
        resource: recipe.output,
        quantity: plan.quantity,
        from: None,
        to: Some(plan.account),
        cause: recipe.source.clone(),
        operation: "production",
        movement: LedgerMovement::Source,
    });
    Ok(rows)
}

/// Aggregate each resource's *per-row rounded* requirement in first-appearance
/// order. Economy debits every declared row independently (and keeps a zero row
/// for a zero capacity), so availability must be compared against the SUM of
/// those exact rows: comparing each row alone would let two rows of the same
/// resource each pass while their combined debit fails.
fn aggregated_input_needs(
    recipe: &ProductionRecipe,
    plan: &ProductionPlan,
) -> Result<Vec<(fde_types::ResourceId, Quantity)>, WorldError> {
    let mut totals: Vec<(fde_types::ResourceId, Quantity)> = Vec::new();
    for (resource, capacity) in &recipe.inputs {
        let need = input_need(*capacity, plan.quantity, recipe.output_capacity)?;
        match totals.iter_mut().find(|(id, _)| id == resource) {
            Some((_, total)) => *total = total.checked_add(need).ok_or(WorldError::Overflow)?,
            None => totals.push((*resource, need)),
        }
    }
    Ok(totals)
}

/// Input shortages against the declared available buckets, one entry per
/// underfunded resource carrying the combined need.
fn input_shortages(
    recipe: &ProductionRecipe,
    plan: &ProductionPlan,
    available: &[(fde_types::ResourceId, Quantity)],
) -> Result<Vec<ProductionBottleneck>, WorldError> {
    let mut bottlenecks = Vec::new();
    for (resource, needed) in aggregated_input_needs(recipe, plan)? {
        let held = available
            .iter()
            .find(|(candidate, _)| *candidate == resource)
            .map_or(Quantity::ZERO, |(_, amount)| *amount);
        if needed > held {
            bottlenecks.push(ProductionBottleneck::InputShortage {
                resource,
                needed,
                available: held,
            });
        }
    }
    Ok(bottlenecks)
}

/// Availability exactly as declared: an unknown or unsupported observation is
/// not a denial, and a denial is not a known-zero stock.
fn access_blocked(evidence: &ProductionEvidence) -> bool {
    evidence.access != ProductionAvailability::Granted
}
fn maintenance_blocked(evidence: &ProductionEvidence) -> bool {
    evidence.maintenance != ProductionAvailability::Granted
}

/// An imported recipe may declare that it needs no access or no maintenance.
/// The declared requirement decides whether non-granted evidence is a
/// bottleneck; the flag is read, never rewritten, and a disabled requirement is
/// never retroactively imposed on legacy history.
fn requirement_bottlenecks(
    recipe: &ProductionRecipe,
    evidence: &ProductionEvidence,
) -> Vec<ProductionBottleneck> {
    let mut bottlenecks = Vec::new();
    if recipe.access_required && access_blocked(evidence) {
        bottlenecks.push(ProductionBottleneck::Access(evidence.access));
    }
    if recipe.maintained && maintenance_blocked(evidence) {
        bottlenecks.push(ProductionBottleneck::Maintenance(evidence.maintenance));
    }
    bottlenecks
}

/// Plan booleans must state exactly what the typed evidence says.
fn evidence_is_coherent(plan: &ProductionPlan, evidence: &ProductionEvidence) -> bool {
    plan.access_granted == (evidence.access == ProductionAvailability::Granted)
        && plan.maintenance_current == (evidence.maintenance == ProductionAvailability::Granted)
}

/// The receipt's ownership position must fall in the same ownership window as
/// its tick and ledger span: the owner in force was installed at or before the
/// receipt's tick/ledger boundary and the next remap is not earlier than them.
/// Without this an arbitrary sequence numbers picks an owner from a later
/// epoch, so a pre-remap owner could sign a post-remap receipt.
fn ownership_fits(
    world: &World,
    account: AccountId,
    sequence: u64,
    tick: Tick,
    before: u64,
    after: u64,
) -> Result<bool, WorldError> {
    let history = world
        .economy
        .ownership_history(account)
        .map_err(WorldError::Economy)?;
    let split = history.partition_point(|event| event.sequence <= sequence);
    let earlier = split.checked_sub(1).and_then(|index| history.get(index));
    Ok(
        earlier.is_none_or(|event| event.tick <= tick && event.ledger_boundary.0 <= before)
            && history
                .get(split)
                .is_none_or(|event| event.tick >= tick && event.ledger_boundary.0 >= after),
    )
}

fn owner_is_alive_at(world: &World, owner: AccountOwner, tick: Tick) -> bool {
    match owner {
        AccountOwner::Person(id) => world
            .people
            .get(&id)
            .is_some_and(|person| match person.life {
                LifeState::Alive => true,
                LifeState::Dead { at } => at > tick,
            }),
        AccountOwner::Organization(id) => world
            .institutions
            .organizations
            .get(&id)
            .is_some_and(|organization| !organization.dissolved),
    }
}

/// Replay-only liveness. Same-tick person deaths require the shared status
/// phase witness, not an inclusive tick comparison. The offer-named helper
/// compares positions in the same history used by production markers.
/// An organization's `dissolved` flag is only current state:
/// demanding it undissolved would retroactively invalidate receipts made while
/// the organization was operating, so replay checks existence only.
fn owner_existed_at(
    world: &World,
    owner: AccountOwner,
    tick: Tick,
    receipt_phase: usize,
) -> Result<bool, WorldError> {
    match owner {
        AccountOwner::Person(id) => world.person_alive_at_offer(id, receipt_phase, tick),
        AccountOwner::Organization(id) => Ok(world.institutions.organizations.contains_key(&id)),
    }
}

/// Outputs must be stock-like; services and attributes are not produced into
/// an inventory and would be a second truth for a capability.
fn output_is_stock(economy: &Economy, output: fde_types::ResourceId) -> bool {
    economy.catalogue.get(output).is_some_and(|definition| {
        matches!(
            definition.kind,
            ResourceKind::Fungible | ResourceKind::Stock
        )
    })
}

fn recipe_source_ok(source: &str) -> bool {
    well_formed(source)
        && !RESERVED_CAUSES
            .iter()
            .any(|prefix| source.starts_with(prefix))
}

/// Ledger ids already owned by another World store. Production input rows are
/// ordinary `consume`/`consumption` rows, so without this guard a forged
/// receipt could borrow a case-cost or paid-action row that looks identical.
fn foreign_ledger_ids(world: &World) -> BTreeSet<u64> {
    let mut ids = BTreeSet::new();
    for receipt in &world.receipts {
        ids.extend(receipt.ledger_ids.iter().map(|id| id.0));
    }
    for receipt in world.travel_receipts() {
        ids.extend(receipt.ledger_ids.iter().map(|id| id.0));
    }
    for receipt in world.operation_receipts() {
        ids.extend(receipt.ledger_ids.iter().map(|id| id.0));
    }
    for receipt in world.funding_receipts() {
        if let super::FundingOutcome::Settled { ledger_ids } = &receipt.outcome {
            ids.extend(ledger_ids.iter().map(|id| id.0));
        }
    }
    for commitment in world.budget_commitments() {
        ids.insert(commitment.reserve_ledger.0);
    }
    for settlement in world.budget_settlements() {
        ids.insert(settlement.release_ledger.0);
        ids.insert(settlement.transfer_ledger.0);
    }
    for cancellation in world.budget_cancellations() {
        ids.insert(cancellation.released_ledger.0);
    }
    for receipt in world.case_cost_receipts() {
        ids.insert(receipt.ledger_id.0);
    }
    for receipt in world.logistics_receipts() {
        ids.extend(receipt.ledger_ids.iter().map(|id| id.0));
    }
    for receipt in world.contract_receipts() {
        ids.extend(receipt.ledger_ids.iter().map(|id| id.0));
    }
    ids.extend(world.obligation_journal.ledger_ids());
    ids.extend(world.issuer_journal.ledger_ids());
    ids
}

impl World {
    pub fn production_receipts(&self) -> &[ProductionReceipt] {
        &self.production_journal.receipts
    }

    /// Cumulative output and declared labor consumed by *completed* calls for
    /// one recipe at one tick. Derived from receipts, never stored separately.
    pub fn production_usage(&self, recipe: RecipeId, tick: Tick) -> (Quantity, Quantity) {
        let mut output = Quantity::ZERO;
        let mut labor = Quantity::ZERO;
        for receipt in &self.production_journal.receipts {
            if receipt.tick != tick || receipt.recipe_snapshot.id != recipe {
                continue;
            }
            let ProductionCommand::Produce { plan, .. } = &receipt.input.command else {
                continue;
            };
            if receipt.outcome != ProductionOutcome::Completed {
                continue;
            }
            output = output
                .checked_add(plan.quantity)
                .expect("receipt quantities are validated");
            labor = labor
                .checked_add(plan.labor)
                .expect("receipt quantities are validated");
        }
        (output, labor)
    }

    pub fn apply_production(
        &mut self,
        input: ProductionInput,
    ) -> Result<ProductionReceipt, WorldError> {
        if let Some(old) = self
            .production_journal
            .receipts
            .iter()
            .find(|receipt| receipt.input.input_id == input.input_id)
        {
            return if old.input == input {
                Ok(old.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        // ADR-0007: a resend from before the checkpoint boundary can no
        // longer be answered from its receipt, so it is refused, never redone.
        if self
            .checkpoint
            .as_ref()
            .is_some_and(|record| input.observed_at <= record.through_tick)
        {
            return Err(WorldError::ConflictingInput);
        }
        self.transaction(|world| world.apply_production_inner(input))
    }

    fn apply_production_inner(
        &mut self,
        input: ProductionInput,
    ) -> Result<ProductionReceipt, WorldError> {
        ensure(
            [&input.input_id, &input.source, &input.proof]
                .into_iter()
                .all(|text| well_formed(text))
                && input.observed_at == self.tick,
            WorldError::InvalidObservation,
        )?;
        let tick = self.tick;
        let sequence = self
            .production_journal
            .written()
            .and_then(|written| written.checked_add(1))
            .ok_or(WorldError::Overflow)?;
        let ledger_before = self.economy.max_ledger_id().0;
        let ownership_sequence = max_ownership_sequence(&self.economy);
        let ledger_len = self.economy.ledger.len();
        let (outcome, recipe, owner, ledger_ids, usage_before) =
            match input.command.clone() {
                ProductionCommand::RegisterRecipe {
                    source,
                    output,
                    output_capacity,
                    labor_capacity,
                    inputs,
                    authority,
                } => {
                    ensure(
                        recipe_source_ok(&source)
                            && output_is_stock(&self.economy, output)
                            && self.economy.recipes.values().all(|existing| {
                                existing.source != source || existing.output != output
                            }),
                        WorldError::InvalidObservation,
                    )?;
                    let id = self
                        .economy
                        .register_recipe(
                            &source,
                            output,
                            output_capacity,
                            labor_capacity,
                            inputs,
                            authority,
                        )
                        .map_err(WorldError::Economy)?;
                    let recipe = self
                        .economy
                        .recipes
                        .get(&id)
                        .cloned()
                        .ok_or(WorldError::InvalidReference)?;
                    (
                        ProductionOutcome::Registered(id),
                        recipe,
                        None,
                        Vec::new(),
                        (Quantity::ZERO, Quantity::ZERO),
                    )
                }
                ProductionCommand::Produce { by, plan, evidence } => {
                    let recipe = self
                        .economy
                        .recipes
                        .get(&plan.recipe)
                        .cloned()
                        .ok_or(WorldError::Economy(EconomyError::UnknownRecipe))?;
                    ensure(
                        recipe.authority == ProductionAuthority::Fde,
                        WorldError::Economy(EconomyError::NativeAuthority),
                    )?;
                    ensure(
                        evidence_is_coherent(&plan, &evidence) && evidence.expires_at >= tick,
                        WorldError::InvalidObservation,
                    )?;
                    ensure(
                        plan.quantity > Quantity::ZERO
                            && plan.labor >= plan.quantity
                            && plan.quantity <= recipe.output_capacity
                            && plan.labor <= recipe.labor_capacity,
                        WorldError::InvalidObservation,
                    )?;
                    let account = self
                        .economy
                        .account(plan.account)
                        .map_err(WorldError::Economy)?;
                    ensure(
                        account.owner == by && owner_is_alive_at(self, by, tick),
                        WorldError::InvalidReference,
                    )?;
                    ensure(
                        self.owner_at_sequence(plan.account, ownership_sequence)? == by,
                        WorldError::InvalidReference,
                    )?;
                    let (output_before, labor_before) = self.production_usage(plan.recipe, tick);
                    let mut bottlenecks = requirement_bottlenecks(&recipe, &evidence);
                    let available = self.ledger_available_at(&[plan.account], ledger_before)?;
                    bottlenecks.extend(input_shortages(&recipe, &plan, &available)?);
                    let remaining_output = recipe
                        .output_capacity
                        .checked_sub(output_before)
                        .ok_or(WorldError::Overflow)?;
                    if plan.quantity > remaining_output {
                        bottlenecks.push(ProductionBottleneck::OutputExhausted {
                            remaining: remaining_output,
                        });
                    }
                    let remaining_labor = recipe
                        .labor_capacity
                        .checked_sub(labor_before)
                        .ok_or(WorldError::Overflow)?;
                    if plan.labor > remaining_labor {
                        bottlenecks.push(ProductionBottleneck::LaborExhausted {
                            remaining: remaining_labor,
                        });
                    }
                    // Ledger ids are contiguous, so the exact post-call boundary
                    // is known before the debit: one consume row per declared
                    // recipe row plus the single output row.
                    let completed_rows_count = u64::try_from(recipe.inputs.len())
                        .ok()
                        .and_then(|rows| rows.checked_add(1))
                        .ok_or(WorldError::Overflow)?;
                    let after = if bottlenecks.is_empty() {
                        ledger_before
                            .checked_add(completed_rows_count)
                            .ok_or(WorldError::Overflow)?
                    } else {
                        ledger_before
                    };
                    ensure(
                        ownership_fits(
                            self,
                            plan.account,
                            ownership_sequence,
                            tick,
                            ledger_before,
                            after,
                        )?,
                        WorldError::InvalidReference,
                    )?;
                    if !bottlenecks.is_empty() {
                        (
                            ProductionOutcome::Blocked(bottlenecks),
                            recipe,
                            Some(by),
                            Vec::new(),
                            (output_before, labor_before),
                        )
                    } else {
                        self.economy
                            .produce(&plan, tick)
                            .map_err(WorldError::Economy)?;
                        let added = &self.economy.ledger[ledger_len..];
                        let rows = completed_rows(&recipe, &plan)?;
                        ensure(
                            added.len() == rows.len()
                                && added
                                    .iter()
                                    .zip(&rows)
                                    .all(|(entry, row)| row.matches(entry, tick)),
                            WorldError::InvalidReceipt,
                        )?;
                        (
                            ProductionOutcome::Completed,
                            recipe,
                            Some(by),
                            added.iter().map(|entry| entry.id).collect(),
                            (output_before, labor_before),
                        )
                    }
                }
            };
        let (output_used_before, labor_used_before) = usage_before;
        let receipt = ProductionReceipt {
            sequence,
            input,
            tick,
            rules_revision: self.rules_revision,
            ownership_sequence,
            ledger_before,
            phase_history_index: self.institutions.history.len(),
            outcome,
            recipe_snapshot: recipe,
            owner,
            ledger_ids,
            output_used_before,
            labor_used_before,
        };
        self.institutions
            .history
            .push(production_phase_marker(&receipt)?);
        self.production_journal.receipts.push(receipt.clone());
        Ok(receipt)
    }

    /// ADR-0007: move every receipt at or before `through` out of the journal
    /// and record where the replay resumes.
    pub(super) fn fold_production_receipts(
        &mut self,
        through: Tick,
    ) -> Result<Vec<ProductionReceipt>, WorldError> {
        let journal = &mut self.production_journal;
        let count = journal
            .receipts
            .partition_point(|receipt| receipt.tick <= through);
        let receipts: Vec<ProductionReceipt> = journal.receipts.drain(..count).collect();
        let Some(last) = receipts.last() else {
            return Ok(receipts);
        };
        let (folded, mut recipes) = match journal.opening.take() {
            Some(opening) => (opening.receipts, opening.recipes),
            None => (0, journal.bootstrap.recipes.clone()),
        };
        for receipt in &receipts {
            if let ProductionOutcome::Registered(id) = receipt.outcome {
                recipes.insert(id, receipt.recipe_snapshot.clone());
            }
        }
        journal.opening = Some(ProductionOpening {
            receipts: u64::try_from(count)
                .ok()
                .and_then(|count| folded.checked_add(count))
                .ok_or(WorldError::Overflow)?,
            tick: last.tick,
            rules_revision: last.rules_revision,
            ledger: last.ledger_ids.last().map_or(last.ledger_before, |id| id.0),
            ownership_sequence: last.ownership_sequence,
            last_phase: last.phase_history_index,
            recipes,
        });
        Ok(receipts)
    }

    pub(super) fn validate_production(&self) -> Result<(), WorldError> {
        self.validate_production_bootstrap()?;
        let mut replay = ProductionReplay::new(self)?;
        for (index, receipt) in self.production_journal.receipts.iter().enumerate() {
            replay.receipt(index, receipt)?;
        }
        replay.finish()
    }

    fn validate_production_bootstrap(&self) -> Result<(), WorldError> {
        let boot = &self.production_journal.bootstrap;
        let economy = &self.economy;
        let tail = economy.max_ledger_id().0;
        ensure(
            boot.tick <= self.tick
                && (1..=self.rules_revision).contains(&boot.rules_revision)
                && self
                    .rule_snapshot(boot.rules_revision)
                    .is_ok_and(|snapshot| snapshot.captured_at <= boot.tick)
                && boot.ledger_boundary <= tail
                && economy
                    .ledger
                    .iter()
                    .filter(|entry| entry.id.0 <= boot.ledger_boundary)
                    .all(|entry| entry.tick <= boot.tick)
                && boot.ownership_sequence <= max_ownership_sequence(economy)
                && boot.recipes.iter().all(|(id, recipe)| {
                    *id == recipe.id && id.0 != 0 && recipe_source_ok(&recipe.source)
                })
                // Frozen import: a bootstrap recipe cannot be edited later.
                && boot
                    .recipes
                    .values()
                    .all(|recipe| economy.recipes.get(&recipe.id) == Some(recipe)),
            WorldError::InvalidConfiguration,
        )
    }
}

/// Re-derives every branch from the canonical ledger and receipts, never from a
/// stored outcome. Historical input availability comes from the ledger
/// boundary, so a coherently re-sealed shortage or usage claim still fails.
struct ProductionReplay<'a> {
    world: &'a World,
    recipes: BTreeMap<RecipeId, ProductionRecipe>,
    usage: BTreeMap<(RecipeId, Tick), (Quantity, Quantity)>,
    claimed: BTreeSet<u64>,
    foreign: BTreeSet<u64>,
    /// Input stock at each receipt's ledger boundary, read in one pass.
    available: AvailableSweep,
    phases: BTreeSet<usize>,
    /// Retry keys must be journal-unique, or a retry cannot be resolved.
    input_ids: BTreeSet<String>,
    /// The imported allocator position, then every registration replayed. Only
    /// resolved when the journal actually registers a recipe.
    next_recipe: Option<u64>,
    last_phase: Option<usize>,
    last_tick: Tick,
    last_ledger: u64,
    last_ownership: u64,
    last_rules: u64,
    ledger_tail: u64,
}

impl<'a> ProductionReplay<'a> {
    fn new(world: &'a World) -> Result<Self, WorldError> {
        let boot = &world.production_journal.bootstrap;
        // After a checkpoint the replay resumes at the last folded receipt.
        let opening = world.production_journal.opening.as_ref();
        if let Some(opening) = opening {
            let record = world
                .checkpoint
                .as_ref()
                .ok_or(WorldError::InvalidReceipt)?;
            ensure(
                opening.receipts > 0
                    && (boot.tick..=record.through_tick).contains(&opening.tick)
                    && (boot.rules_revision..=world.rules_revision)
                        .contains(&opening.rules_revision)
                    && (boot.ledger_boundary..=world.economy.max_ledger_id().0)
                        .contains(&opening.ledger)
                    && (boot.ownership_sequence..=max_ownership_sequence(&world.economy))
                        .contains(&opening.ownership_sequence)
                    && world
                        .institutions
                        .history
                        .get(opening.last_phase)
                        .is_some_and(|entry| entry.starts_with(PRODUCTION_PHASE_PREFIX))
                    && boot
                        .recipes
                        .iter()
                        .all(|(id, recipe)| opening.recipes.get(id) == Some(recipe))
                    && world
                        .production_journal
                        .receipts
                        .first()
                        .is_none_or(|receipt| receipt.tick > record.through_tick),
                WorldError::InvalidReceipt,
            )?;
        }
        Ok(Self {
            world,
            recipes: opening.map_or_else(|| boot.recipes.clone(), |o| o.recipes.clone()),
            usage: BTreeMap::new(),
            claimed: BTreeSet::new(),
            foreign: foreign_ledger_ids(world),
            available: AvailableSweep::new(world),
            phases: BTreeSet::new(),
            input_ids: BTreeSet::new(),
            next_recipe: None,
            last_phase: opening.map(|o| o.last_phase),
            last_tick: opening.map_or(boot.tick, |o| o.tick),
            last_ledger: opening.map_or(boot.ledger_boundary, |o| o.ledger),
            last_ownership: opening.map_or(boot.ownership_sequence, |o| o.ownership_sequence),
            last_rules: opening.map_or(boot.rules_revision, |o| o.rules_revision),
            ledger_tail: world.economy.max_ledger_id().0,
        })
    }

    /// Economy's allocator advances once per registration and nothing else in
    /// the World can register a recipe, so the imported position is the current
    /// allocator minus the journal's registrations — never `max(id)+1`, which a
    /// legal imported gap invalidates. It must still exceed every imported id,
    /// exactly as Economy required at import.
    fn allocator_start(&self) -> Result<u64, WorldError> {
        let registrations = self
            .world
            .production_journal
            .receipts
            .iter()
            .filter(|receipt| {
                matches!(
                    receipt.input.command,
                    ProductionCommand::RegisterRecipe { .. }
                )
            })
            .count();
        // The recipes the replay starts from: imported, or known at the
        // checkpoint boundary.
        let journal = &self.world.production_journal;
        let known = journal
            .opening
            .as_ref()
            .map_or(&journal.bootstrap.recipes, |opening| &opening.recipes);
        let start = u64::try_from(registrations)
            .ok()
            .and_then(|count| {
                economy_recipe_allocator(&self.world.economy)
                    .ok()?
                    .checked_sub(count)
            })
            .ok_or(WorldError::InvalidReceipt)?;
        ensure(
            start >= 1 && known.keys().next_back().is_none_or(|id| start > id.0),
            WorldError::InvalidReceipt,
        )?;
        Ok(start)
    }

    fn shape_ok(input: &ProductionInput) -> bool {
        [&input.input_id, &input.source, &input.proof]
            .into_iter()
            .all(|text| well_formed(text))
            && match &input.command {
                ProductionCommand::RegisterRecipe { source, .. } => recipe_source_ok(source),
                ProductionCommand::Produce { .. } => true,
            }
    }

    fn receipt(&mut self, index: usize, r: &'a ProductionReceipt) -> Result<(), WorldError> {
        let world = self.world;
        let boot = &world.production_journal.bootstrap;
        let snapshot = world
            .rule_snapshot(r.rules_revision)
            .map_err(|_| WorldError::InvalidReceipt)?;
        let next_capture = r
            .rules_revision
            .checked_add(1)
            .and_then(|next| world.rule_snapshot(next).ok())
            .map(|next| next.captured_at);
        let folded = world
            .production_journal
            .opening
            .as_ref()
            .map_or(0, |opening| opening.receipts);
        let sequence = u64::try_from(index)
            .ok()
            .and_then(|n| n.checked_add(1))
            .and_then(|n| n.checked_add(folded));
        // A retry is resolved by `input_id`, so the journal must hold each one
        // at most once; two canonical-marker-coherent receipts sharing an id
        // would make that retry ambiguous.
        ensure(
            self.input_ids.insert(r.input.input_id.clone()),
            WorldError::InvalidReceipt,
        )?;
        ensure(
            sequence == Some(r.sequence)
                && Self::shape_ok(&r.input)
                && r.input.observed_at == r.tick
                && (self.last_tick..=world.tick).contains(&r.tick)
                && (self.last_rules.max(boot.rules_revision)..=world.rules_revision)
                    .contains(&r.rules_revision)
                && snapshot.captured_at <= r.tick
                && next_capture.is_none_or(|at| r.tick <= at)
                && (self.last_ownership.max(boot.ownership_sequence)
                    ..=max_ownership_sequence(&world.economy))
                    .contains(&r.ownership_sequence)
                && (self.last_ledger.max(boot.ledger_boundary)..=self.ledger_tail)
                    .contains(&r.ledger_before)
                && self.last_phase.is_none_or(|at| r.phase_history_index > at)
                && world.institutions.history.get(r.phase_history_index)
                    == Some(&production_phase_marker(r)?),
            WorldError::InvalidReceipt,
        )?;
        match &r.input.command {
            ProductionCommand::RegisterRecipe {
                source,
                output,
                output_capacity,
                labor_capacity,
                inputs,
                authority,
            } => self.register(
                r,
                source,
                *output,
                *output_capacity,
                *labor_capacity,
                inputs,
                *authority,
            )?,
            ProductionCommand::Produce { by, plan, evidence } => {
                self.produce(r, *by, plan, evidence)?
            }
        }
        self.last_phase = Some(r.phase_history_index);
        self.last_tick = r.tick;
        self.last_ledger = r.ledger_ids.last().map_or(r.ledger_before, |id| id.0);
        self.last_ownership = r.ownership_sequence;
        self.last_rules = r.rules_revision;
        self.phases.insert(r.phase_history_index);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn register(
        &mut self,
        r: &ProductionReceipt,
        source: &str,
        output: fde_types::ResourceId,
        output_capacity: Quantity,
        labor_capacity: Quantity,
        inputs: &[(fde_types::ResourceId, Quantity)],
        authority: ProductionAuthority,
    ) -> Result<(), WorldError> {
        // Identity comes from Economy's own allocator, re-derived per receipt:
        // the imported counter plus every registration replayed so far. A
        // legal imported gap therefore registers at the allocator's id, while
        // `max(existing)+1` would reject the genuine save and accept forged
        // ids that skip or repeat the allocator.
        let next_recipe = match self.next_recipe {
            Some(position) => position,
            None => self.allocator_start()?,
        };
        let id = RecipeId(next_recipe);
        let next_recipe = next_recipe.checked_add(1).ok_or(WorldError::Overflow)?;
        let expected = ProductionRecipe {
            id,
            source: source.into(),
            output,
            output_capacity,
            labor_capacity,
            access_required: true,
            maintained: true,
            inputs: inputs.to_vec(),
            authority,
        };
        ensure(
            output_is_stock(&self.world.economy, output)
                && output_capacity > Quantity::ZERO
                && labor_capacity > Quantity::ZERO
                && inputs.iter().all(|(resource, quantity)| {
                    *quantity > Quantity::ZERO && output_is_stock(&self.world.economy, *resource)
                })
                && self
                    .recipes
                    .values()
                    .all(|existing| existing.source != source || existing.output != output)
                && !self.recipes.contains_key(&id)
                && r.outcome == ProductionOutcome::Registered(id)
                && r.recipe_snapshot == expected
                && r.owner.is_none()
                && r.ledger_ids.is_empty()
                && r.output_used_before == Quantity::ZERO
                && r.labor_used_before == Quantity::ZERO,
            WorldError::InvalidReceipt,
        )?;
        self.recipes.insert(id, expected);
        self.next_recipe = Some(next_recipe);
        Ok(())
    }

    fn produce(
        &mut self,
        r: &ProductionReceipt,
        by: AccountOwner,
        plan: &ProductionPlan,
        evidence: &ProductionEvidence,
    ) -> Result<(), WorldError> {
        let recipe = self
            .recipes
            .get(&plan.recipe)
            .cloned()
            .ok_or(WorldError::InvalidReceipt)?;
        let tick = r.tick;
        let account_owner = self
            .world
            .owner_at_sequence(plan.account, r.ownership_sequence)
            .map_err(|_| WorldError::InvalidReceipt)?;
        let ledger_after = r.ledger_ids.last().map_or(r.ledger_before, |id| id.0);
        ensure(
            recipe.authority == ProductionAuthority::Fde
                && recipe.id == plan.recipe
                && r.recipe_snapshot == recipe
                && account_owner == by
                && ownership_fits(
                    self.world,
                    plan.account,
                    r.ownership_sequence,
                    tick,
                    r.ledger_before,
                    ledger_after,
                )
                .unwrap_or(false)
                && r.owner == Some(by)
                && owner_existed_at(self.world, by, tick, r.phase_history_index)?
                && evidence_is_coherent(plan, evidence)
                && evidence.expires_at >= tick
                && plan.quantity > Quantity::ZERO
                && plan.labor >= plan.quantity
                && plan.quantity <= recipe.output_capacity
                && plan.labor <= recipe.labor_capacity,
            WorldError::InvalidReceipt,
        )?;
        let (output_before, labor_before) = self
            .usage
            .get(&(plan.recipe, tick))
            .copied()
            .unwrap_or((Quantity::ZERO, Quantity::ZERO));
        ensure(
            (r.output_used_before, r.labor_used_before) == (output_before, labor_before),
            WorldError::InvalidReceipt,
        )?;
        let mut bottlenecks = requirement_bottlenecks(&recipe, evidence);
        let available = self
            .available
            .available_at(self.world, plan.account, r.ledger_before)?;
        bottlenecks.extend(
            input_shortages(&recipe, plan, &available).map_err(|_| WorldError::InvalidReceipt)?,
        );
        let remaining_output = recipe
            .output_capacity
            .checked_sub(output_before)
            .ok_or(WorldError::InvalidReceipt)?;
        if plan.quantity > remaining_output {
            bottlenecks.push(ProductionBottleneck::OutputExhausted {
                remaining: remaining_output,
            });
        }
        let remaining_labor = recipe
            .labor_capacity
            .checked_sub(labor_before)
            .ok_or(WorldError::InvalidReceipt)?;
        if plan.labor > remaining_labor {
            bottlenecks.push(ProductionBottleneck::LaborExhausted {
                remaining: remaining_labor,
            });
        }
        if !bottlenecks.is_empty() {
            ensure(
                r.outcome == ProductionOutcome::Blocked(bottlenecks) && r.ledger_ids.is_empty(),
                WorldError::InvalidReceipt,
            )?;
            return Ok(());
        }
        ensure(
            r.outcome == ProductionOutcome::Completed,
            WorldError::InvalidReceipt,
        )?;
        let rows = completed_rows(&recipe, plan)?;
        let claimed: Vec<u64> = r.ledger_ids.iter().map(|id| id.0).collect();
        let after = claimed.last().copied().unwrap_or(r.ledger_before);
        let entries: Vec<_> = self
            .world
            .economy
            .ledger
            .iter()
            .filter(|entry| entry.id.0 > r.ledger_before && entry.id.0 <= after)
            .collect();
        ensure(
            claimed.len() == rows.len()
                && claimed.iter().all(|id| *id > r.ledger_before)
                && claimed.windows(2).all(|pair| pair[0] < pair[1])
                && entries.len() == rows.len()
                && entries
                    .iter()
                    .zip(&rows)
                    .all(|(entry, row)| row.matches(entry, tick))
                && claimed
                    .iter()
                    .all(|id| !self.claimed.contains(id) && !self.foreign.contains(id)),
            WorldError::InvalidReceipt,
        )?;
        for id in claimed {
            self.claimed.insert(id);
        }
        self.usage.insert(
            (plan.recipe, tick),
            (
                output_before
                    .checked_add(plan.quantity)
                    .ok_or(WorldError::Overflow)?,
                labor_before
                    .checked_add(plan.labor)
                    .ok_or(WorldError::Overflow)?,
            ),
        );
        Ok(())
    }

    fn finish(self) -> Result<(), WorldError> {
        let boot = &self.world.production_journal.bootstrap;
        // With registrations, replay must have walked the allocator to exactly
        // Economy's position: too few leaves it short, too many overshoots, and
        // both mean an unreceipted or forged id. With none, no identity is
        // claimed and the bootstrap/budget invariants already hold, so Economy
        // is not reserialized on that path.
        let allocator_ok = match self.next_recipe {
            Some(position) => economy_recipe_allocator(&self.world.economy)? == position,
            None => true,
        };
        ensure(
            // Every runtime recipe is receipted and every bootstrap recipe is
            // still exactly the imported definition.
            self.recipes == self.world.economy.recipes
                && allocator_ok
                // Every post-bootstrap output Source row is claimed exactly once.
                && self.world.economy.ledger.iter().all(|entry| {
                    entry.operation != "production"
                        || entry.id.0 <= boot.ledger_boundary
                        || self.claimed.contains(&entry.id.0)
                })
                && self.claimed.is_disjoint(&self.foreign)
                // Orphan phase markers are rejected even with no receipts.
                && self
                    .world
                    .institutions
                    .history
                    .iter()
                    .enumerate()
                    .all(|(index, entry)| {
                        !entry.starts_with(PRODUCTION_PHASE_PREFIX)
                            || self.phases.contains(&index)
                            // Markers of folded receipts were matched when
                            // those receipts left.
                            || self
                                .world
                                .production_journal
                                .opening
                                .as_ref()
                                .is_some_and(|opening| index <= opening.last_phase)
                    }),
            WorldError::InvalidReceipt,
        )
    }
}
