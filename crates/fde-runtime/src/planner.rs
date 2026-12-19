//! Stage 2 organization planner (pipeline v2, slice 6a). Runtime-owned: core
//! validates every contract input it emits and never sees this policy.
//!
//! Every `period_ticks`, after scheduled work and before needs, each declared
//! supply lane compares its customer's cover with the two-period-plus-lead
//! reorder rule and drives one real remote supply contract: create, dispatch
//! the due period with host-observed lane evidence, suspend at the target
//! cover, resume on the next shortfall. The planner never synthesizes lane
//! evidence, never injects stock and never counts reserved stock as cover.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    economy::{
        AccountId, AccountOwner, ContractId, LateTerms, ReservationId, ShipmentId, ShipmentStatus,
        SupplyContract, TariffSettlement,
    },
    world::{
        ContractCommand, ContractInput, LogisticsCommand, LogisticsInput, ObligationCommand,
        ObligationInput, ObligationKind, ObligationStatus, RouteAvailability, RouteEvidence, World,
        WorldError,
    },
};
use fde_types::{Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    Canonical, EventSpec, ReasonCode, RuntimeError, TRAVEL_PIPELINE_VERSION, changes, emit,
    is_fatal_scheduled, regime::allegiance::favours,
};

pub const PLANNER_VERSION: u32 = 1;
pub const MAX_PLANNER_PERIOD: u64 = 64;
pub const MAX_PLANNER_COOLDOWN: u64 = 256;
pub const MAX_PLANNER_ORDERS: u32 = 256;
/// `reorder_periods` and `target_periods` share this ceiling.
pub const MAX_PLANNER_COVER_PERIODS: u32 = 64;
pub(crate) const PLANNER_RULE: &str = "runtime.planner.v1";
/// Reserved for planner contract inputs; host inputs may not use it.
pub(crate) const PLANNER_INPUT_PREFIX: &str = "planner:";
/// The suspension cause at the target cover; any other names a block.
const COVER_REACHED: &str = "planner:cover_reached";

/// Validated, versioned planner policy and the declared supply lanes.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannerConfig {
    pub version: u32,
    /// Planning cadence and the supply contracts' period.
    pub period_ticks: u64,
    /// Reorder below this many periods of burn plus the lane's lead time.
    pub reorder_periods: u32,
    /// Suspend at reorder plus this many periods of cover.
    pub target_periods: u32,
    /// A blocked lane is not retried before `blocked_at + this`.
    #[serde(default = "default_cooldown")]
    pub blocked_cooldown_ticks: u64,
    /// New commitments (create or resume) accepted per run, over all
    /// organizations. Due deliveries are obligations and are never capped.
    #[serde(default = "default_orders")]
    pub max_orders_per_run: u32,
    /// New commitments accepted per customer owner per run.
    #[serde(default = "default_orders")]
    pub max_orders_per_org: u32,
    /// Sorted and unique by `id`.
    pub lanes: Vec<SupplyLane>,
    /// Lane observations the scenario declares at tick zero, exactly like a
    /// host `ObserveLane`. Sorted and unique by `lane_id`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opening_lanes: Vec<OpeningLane>,
}

/// A scenario-declared lane observation at tick zero.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningLane {
    pub lane_id: String,
    pub input_id: String,
    pub evidence: RouteEvidence,
}

fn default_cooldown() -> u64 {
    4
}

fn default_orders() -> u32 {
    MAX_PLANNER_ORDERS
}

impl Default for PlannerConfig {
    fn default() -> Self {
        Self {
            version: PLANNER_VERSION,
            period_ticks: 4,
            reorder_periods: 2,
            target_periods: 2,
            blocked_cooldown_ticks: default_cooldown(),
            max_orders_per_run: default_orders(),
            max_orders_per_org: default_orders(),
            lanes: Vec::new(),
            opening_lanes: Vec::new(),
        }
    }
}

/// One declared supplier offer for one customer stock. The terms are the
/// supplier's: the planner decides only when to order, dispatch or pause.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupplyLane {
    pub id: String,
    pub customer: AccountId,
    pub provider: AccountId,
    /// Customer-owned payment account at the provider's site.
    pub escrow: AccountId,
    pub resource: ResourceId,
    pub payment_resource: ResourceId,
    pub quantity_per_period: Quantity,
    /// Goods price per period (not payroll).
    pub price_per_period: Quantity,
    /// Declared consumption per period at the customer.
    pub burn_per_period: Quantity,
    /// Opt-in computed sizing: the price of one unit. `quantity_per_period`
    /// is then the supplier's ceiling and `price_per_period` its price.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_per_unit: Option<Quantity>,
    /// Priority of a new order on this lane.
    #[serde(default)]
    pub tier: LaneTier,
    /// Where an escrow shortfall is drawn from, if anywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub funding: Option<LaneFunding>,
    /// Where the funder is replenished from when it runs short.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remittance: Option<LaneRemittance>,
    /// What a side owes for falling short, on every contract the planner
    /// makes for the lane. Each period the planner also pays what has
    /// fallen due between the lane's two ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub late: Option<LateTerms>,
    /// An account of the provider's owner at the customer's site. Where one
    /// is declared, goods the provider still owes the customer after a
    /// contract ended are shipped there and the debt is delivered from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landing: Option<AccountId>,
}

impl SupplyLane {
    /// Every account the lane moves goods or money through.
    pub(crate) fn accounts(&self) -> impl Iterator<Item = AccountId> + '_ {
        [self.customer, self.provider, self.escrow]
            .into_iter()
            .chain(self.funding.as_ref().map(|funding| funding.account))
            .chain(self.remittance.as_ref().map(|remittance| remittance.source))
            .chain(self.landing)
    }
}

/// Credits ride the corridor: when the lane's funder cannot front one period
/// above its reserve, the planner ships payment resource to it from `source`,
/// an account of the same owner at the customer's site, never taking it
/// below `keep`. `lane_id` names the host-observed return route.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaneRemittance {
    pub source: AccountId,
    pub keep: Quantity,
    pub lane_id: String,
}

/// Planning tiers, examined in this order each run. A lane with a running
/// contract is an obligation; otherwise it plans at its declared tier.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneTier {
    Essentials,
    Obligations,
    #[default]
    Replenishment,
}

/// A customer-owned purse at the provider's site that tops up the escrow by
/// a same-site, same-owner transfer. `reserve` is the declared payroll
/// reserve the transfer may never cut into.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaneFunding {
    pub account: AccountId,
    pub reserve: Quantity,
}

/// The latest host lane observation, as received.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct LaneObservation {
    pub input_id: String,
    pub observed_at: Tick,
    pub evidence: RouteEvidence,
}

/// Canonical planner journal. Omitted from saves and hashes while empty.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlannerState {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lanes: BTreeMap<String, LaneObservation>,
    /// The one live supply contract per lane.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub commitments: BTreeMap<String, ContractId>,
    /// The tick each lane was last blocked, while its cooldown runs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cooldowns: BTreeMap<String, Tick>,
    /// The customer owner of the last accepted new commitment; the next run
    /// starts each tier after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_cursor: Option<AccountOwner>,
    /// The one remittance in transit per supply lane.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub remittances: BTreeMap<String, ShipmentId>,
}

impl PlannerState {
    /// The journal at construction: the scenario's opening lane observations
    /// as if a host had observed them at tick zero.
    pub fn opening(config: Option<&PlannerConfig>) -> Self {
        let lanes = config
            .into_iter()
            .flat_map(|config| &config.opening_lanes)
            .map(|opening| {
                (
                    opening.lane_id.clone(),
                    LaneObservation {
                        input_id: opening.input_id.clone(),
                        observed_at: Tick::ZERO,
                        evidence: opening.evidence.clone(),
                    },
                )
            })
            .collect();
        Self {
            lanes,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lanes.is_empty()
            && self.commitments.is_empty()
            && self.cooldowns.is_empty()
            && self.rotation_cursor.is_none()
            && self.remittances.is_empty()
    }
}

fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

impl PlannerConfig {
    pub(crate) fn is_valid(&self, world: &World) -> bool {
        let economy = world.economy();
        let site = |account: AccountId| {
            economy
                .accounts
                .get(&account)
                .map(|a| (a.owner, a.location))
        };
        self.version == PLANNER_VERSION
            && (1..=MAX_PLANNER_PERIOD).contains(&self.period_ticks)
            && (1..=MAX_PLANNER_COVER_PERIODS).contains(&self.reorder_periods)
            && (1..=MAX_PLANNER_COVER_PERIODS).contains(&self.target_periods)
            && (1..=MAX_PLANNER_COOLDOWN).contains(&self.blocked_cooldown_ticks)
            && (1..=MAX_PLANNER_ORDERS).contains(&self.max_orders_per_run)
            && (1..=self.max_orders_per_run).contains(&self.max_orders_per_org)
            && self.lanes.windows(2).all(|pair| pair[0].id < pair[1].id)
            && self
                .opening_lanes
                .windows(2)
                .all(|pair| pair[0].lane_id < pair[1].lane_id)
            && self.opening_lanes.iter().all(|opening| {
                !opening.input_id.is_empty()
                    && !opening.input_id.starts_with(PLANNER_INPUT_PREFIX)
                    && self.fits(world, &opening.lane_id, &opening.evidence)
            })
            && {
                // Lane ids and return-route ids share one namespace.
                let mut ids = BTreeSet::new();
                self.lanes
                    .iter()
                    .flat_map(|lane| {
                        std::iter::once(lane.id.as_str())
                            .chain(lane.remittance.as_ref().map(|r| r.lane_id.as_str()))
                    })
                    .all(|id| ids.insert(id))
            }
            && self.lanes.iter().all(|lane| {
                let (Some(customer), Some(provider), Some(escrow)) =
                    (site(lane.customer), site(lane.provider), site(lane.escrow))
                else {
                    return false;
                };
                valid_id(&lane.id)
                    && customer.1.is_some()
                    && provider.1.is_some()
                    && customer.1 != provider.1
                    && lane.escrow != lane.provider
                    && escrow.0 == customer.0
                    && escrow.1 == provider.1
                    && economy.catalogue.get(lane.resource).is_some()
                    && economy.catalogue.get(lane.payment_resource).is_some()
                    && lane.quantity_per_period > Quantity::ZERO
                    && lane.price_per_period > Quantity::ZERO
                    && lane.burn_per_period > Quantity::ZERO
                    // The offer must cost its declared period price at the
                    // unit price; a positive period price rules out a zero unit.
                    && lane.price_per_unit.is_none_or(|unit| {
                        price_of(lane.quantity_per_period, unit) == Some(lane.price_per_period)
                    })
                    && lane.funding.as_ref().is_none_or(|funding| {
                        funding.account != lane.escrow && site(funding.account) == Some(escrow)
                    })
                    && lane.remittance.as_ref().is_none_or(|remittance| {
                        valid_id(&remittance.lane_id)
                            && lane.funding.as_ref().is_some_and(|funding| {
                                remittance.source != funding.account
                                    && remittance.source != lane.escrow
                                    && site(remittance.source) == Some((escrow.0, customer.1))
                            })
                    })
                    && lane.late.is_none_or(|late| late.is_sound())
                    && lane.landing.is_none_or(|landing| {
                        landing != lane.customer && site(landing) == Some((provider.0, customer.1))
                    })
            })
    }

    /// `evidence` runs along the declared supply lane or return route `id`.
    fn fits(&self, world: &World, id: &str, evidence: &RouteEvidence) -> bool {
        self.lanes.iter().any(|lane| {
            if lane.id == id {
                route_fits(world, lane, evidence)
            } else {
                lane.remittance
                    .as_ref()
                    .is_some_and(|r| r.lane_id == id && return_fits(world, lane, r, evidence))
            }
        })
    }
}

/// The evidence's route runs from the remittance source's site to the funder's.
fn return_fits(
    world: &World,
    lane: &SupplyLane,
    remittance: &LaneRemittance,
    evidence: &RouteEvidence,
) -> bool {
    let location = |account: AccountId| world.economy().accounts.get(&account)?.location;
    let locations = &evidence.route.locations;
    locations.len() >= 2
        && locations.first().copied() == location(remittance.source)
        && lane
            .funding
            .as_ref()
            .is_some_and(|funding| locations.last().copied() == location(funding.account))
}

/// The evidence's route runs from the provider's site to the customer's.
fn route_fits(world: &World, lane: &SupplyLane, evidence: &RouteEvidence) -> bool {
    let location = |account: AccountId| world.economy().accounts.get(&account)?.location;
    let locations = &evidence.route.locations;
    locations.len() >= 2
        && locations.first().copied() == location(lane.provider)
        && locations.last().copied() == location(lane.customer)
}

/// Validate an audited planner revision and return the journal it leaves:
/// observations that still fit their (re)declared lane, and commitments and
/// cooldowns of lanes still declared. Opening lanes are tick-zero history; a
/// lane with a live contract keeps the contract's identity, and the period
/// stays fixed while any contract is live.
pub(crate) fn revise(
    c: &Canonical,
    world: &World,
    revised: &PlannerConfig,
) -> Result<PlannerState, RuntimeError> {
    // A declared planner implies pipeline v2, which a run cannot switch.
    let current = c
        .config
        .planner
        .as_ref()
        .ok_or(RuntimeError::InvalidCommand)?;
    if !revised.is_valid(world) || revised.opening_lanes != current.opening_lanes {
        return Err(RuntimeError::InvalidCommand);
    }
    let declared = |id: &str| revised.lanes.iter().find(|lane| lane.id == id);
    let identity = |lane: &SupplyLane| {
        (
            lane.customer,
            lane.provider,
            lane.escrow,
            lane.resource,
            lane.payment_resource,
        )
    };
    for (id, contract) in &c.planner.commitments {
        if !world.economy().contracts.get(contract).is_some_and(live) {
            continue;
        }
        let before = current
            .lanes
            .iter()
            .find(|lane| &lane.id == id)
            .ok_or(RuntimeError::InvalidSnapshot)?;
        if revised.period_ticks != current.period_ticks
            || declared(id).is_none_or(|after| identity(after) != identity(before))
        {
            return Err(RuntimeError::InvalidCommand);
        }
    }
    // A remittance in transit keeps its declaration: source, funder, route.
    let route = |lane: &SupplyLane| {
        (
            lane.funding.as_ref().map(|funding| funding.account),
            lane.remittance
                .as_ref()
                .map(|r| (r.source, r.lane_id.clone())),
        )
    };
    for id in c.planner.remittances.keys() {
        let before = current
            .lanes
            .iter()
            .find(|lane| &lane.id == id)
            .ok_or(RuntimeError::InvalidSnapshot)?;
        if declared(id).is_none_or(|after| {
            after.remittance.is_none()
                || route(after) != route(before)
                || after.payment_resource != before.payment_resource
        }) {
            return Err(RuntimeError::InvalidCommand);
        }
    }
    let state = &c.planner;
    Ok(PlannerState {
        remittances: state.remittances.clone(),
        lanes: state
            .lanes
            .iter()
            .filter(|(id, observed)| revised.fits(world, id, &observed.evidence))
            .map(|(id, observed)| (id.clone(), observed.clone()))
            .collect(),
        commitments: state
            .commitments
            .iter()
            .filter(|(id, _)| declared(id).is_some())
            .map(|(id, contract)| (id.clone(), *contract))
            .collect(),
        cooldowns: state
            .cooldowns
            .iter()
            .filter(|(id, _)| declared(id).is_some())
            .map(|(id, tick)| (id.clone(), *tick))
            .collect(),
        rotation_cursor: state.rotation_cursor,
    })
}

/// The journal with every map present, so audit effects name single lanes.
pub(crate) fn journal_value(state: &PlannerState) -> Result<Value, RuntimeError> {
    Ok(json!({
        "lanes": state.lanes,
        "commitments": state.commitments,
        "cooldowns": state.cooldowns,
        "rotation_cursor": state.rotation_cursor,
        "remittances": state.remittances,
    }))
}

/// Validate a host lane observation against the declared lane.
pub(crate) fn observation(
    c: &Canonical,
    world: &World,
    input_id: &str,
    lane_id: &str,
    evidence: &RouteEvidence,
) -> Result<LaneObservation, RuntimeError> {
    if !c
        .config
        .planner
        .as_ref()
        .filter(|_| c.pipeline_version >= TRAVEL_PIPELINE_VERSION)
        .is_some_and(|planner| planner.fits(world, lane_id, evidence))
    {
        return Err(RuntimeError::InvalidCommand);
    }
    Ok(LaneObservation {
        input_id: input_id.into(),
        observed_at: world.tick(),
        evidence: evidence.clone(),
    })
}

fn available(world: &World, account: AccountId, resource: ResourceId) -> Quantity {
    world
        .economy()
        .accounts
        .get(&account)
        .and_then(|a| a.balances.get(&resource))
        .map_or(Quantity::ZERO, |b| b.available)
}

/// Why the lane's evidence cannot carry this period's quantity, if it cannot.
fn lane_block(
    observation: Option<&LaneObservation>,
    quantity: Quantity,
    tick: Tick,
) -> Option<&'static str> {
    let Some(evidence) = observation.map(|o| &o.evidence) else {
        return Some("lane_unknown");
    };
    match evidence.availability {
        RouteAvailability::Unknown => return Some("lane_unknown"),
        RouteAvailability::Unsupported => return Some("lane_unsupported"),
        RouteAvailability::Blocked | RouteAvailability::TemporarilyUnavailable => {
            return Some("lane_temporarily_unavailable");
        }
        RouteAvailability::Stale => return Some("lane_stale"),
        RouteAvailability::Open => {}
    }
    if evidence.expires_at < tick {
        Some("lane_stale")
    } else if evidence.route.capacity < quantity {
        Some("lane_capacity_exhausted")
    } else {
        None
    }
}

/// Cover thresholds by checked cross multiplication: `usable * P` against
/// `burn * (periods * P + L)`. `None` is arithmetic overflow.
struct Cover {
    usable: i128,
    inbound: i128,
    period: i128,
    reorder: i128,
    covered: i128,
}

impl Cover {
    fn reorder(&self) -> Option<bool> {
        Some(self.usable.checked_mul(self.period)? < self.reorder)
    }

    fn covered(&self) -> Option<bool> {
        Some(self.usable.checked_mul(self.period)? >= self.covered)
    }

    /// The smallest usable quantity at or above a threshold.
    fn ceil_level(&self, threshold: i128) -> Option<Quantity> {
        threshold
            .checked_add(self.period - 1)
            .map(|n| n / self.period)
            .and_then(|n| i64::try_from(n).ok())
            .and_then(Quantity::from_scaled)
    }

    /// `ceil_level` for the audit.
    fn level(&self, threshold: i128) -> Value {
        serde_json::to_value(self.ceil_level(threshold)).unwrap_or(Value::Null)
    }
}

fn cover(world: &World, config: &PlannerConfig, lane: &SupplyLane, lead: u64) -> Option<Cover> {
    let economy = world.economy();
    let held = i128::from(available(world, lane.customer, lane.resource).scaled());
    // Shipments are keyed by id, so each one is counted once.
    let inbound = economy
        .shipments
        .values()
        .filter(|s| {
            s.to == lane.customer
                && s.resource == lane.resource
                && s.status == ShipmentStatus::InTransit
        })
        .try_fold(0i128, |sum, s| {
            sum.checked_add(i128::from(s.quantity.scaled()))
        })?;
    let period = i128::from(config.period_ticks);
    let burn = i128::from(lane.burn_per_period.scaled());
    let horizon = |periods: u32| {
        i128::from(periods)
            .checked_mul(period)?
            .checked_add(i128::from(lead))?
            .checked_mul(burn)
    };
    Some(Cover {
        usable: held.checked_add(inbound)?,
        inbound,
        period,
        reorder: horizon(config.reorder_periods)?,
        covered: horizon(config.reorder_periods.checked_add(config.target_periods)?)?,
    })
}

enum Decision {
    /// A contract verb, after topping the escrow up by `fund` if any; a
    /// computed create carries `(quantity, price, target)` for the audit.
    Act(
        &'static str,
        Box<ContractCommand>,
        Option<Quantity>,
        Option<(Quantity, Quantity, Quantity)>,
    ),
    Blocked(&'static str),
    Skipped(&'static str),
}

/// The escrow top-up an order needs: `need` against what the escrow already
/// covers. Without a declared funder a shortfall is `escrow_unfunded`; the
/// funder must hold the shortfall and keep its declared reserve after it.
fn funding(
    world: &World,
    lane: &SupplyLane,
    need: Quantity,
    covered: Quantity,
) -> Result<Option<Quantity>, &'static str> {
    if covered >= need {
        return Ok(None);
    }
    let shortfall = need.checked_sub(covered).ok_or("arithmetic_overflow")?;
    let Some(funder) = &lane.funding else {
        return Err("escrow_unfunded");
    };
    let held = available(world, funder.account, lane.payment_resource);
    // Quantities are non-negative: a short funder has no remainder.
    let left = held
        .checked_sub(shortfall)
        .ok_or("customer_funds_unavailable")?;
    if left < funder.reserve {
        return Err("wage_reserve_protected");
    }
    Ok(Some(shortfall))
}

/// `quantity × unit`, rounded up to the next scaled unit.
fn price_of(quantity: Quantity, unit: Quantity) -> Option<Quantity> {
    let scaled = i128::from(quantity.scaled()).checked_mul(i128::from(unit.scaled()))?;
    let scale = i128::from(Quantity::SCALE);
    let price = scaled.checked_add(scale - 1)? / scale;
    Quantity::from_scaled(i64::try_from(price).ok()?)
}

/// The most a budget buys at `unit`, rounded down.
fn affordable(budget: Quantity, unit: Quantity) -> Option<Quantity> {
    let scaled = i128::from(budget.scaled()).checked_mul(i128::from(Quantity::SCALE))?;
    Quantity::from_scaled(i64::try_from(scaled / i128::from(unit.scaled())).ok()?)
}

/// A unit-priced lane's order: the deficit to the target cover, capped by
/// the supplier's ceiling, the lane capacity and what the escrow plus the
/// funder above its reserve can pay. `Err` is a block reason.
fn sized_order(
    world: &World,
    lane: &SupplyLane,
    unit: Quantity,
    cover: &Cover,
    capacity: Quantity,
) -> Result<(Quantity, Quantity, Quantity), &'static str> {
    let overflow = "arithmetic_overflow";
    let target = cover.ceil_level(cover.covered).ok_or(overflow)?;
    let usable = i64::try_from(cover.usable)
        .ok()
        .and_then(Quantity::from_scaled)
        .ok_or(overflow)?;
    let deficit = target.checked_sub(usable).ok_or(overflow)?;
    let escrow = available(world, lane.escrow, lane.payment_resource);
    let spare = lane.funding.as_ref().map_or(Quantity::ZERO, |funder| {
        available(world, funder.account, lane.payment_resource)
            .checked_sub(funder.reserve)
            .unwrap_or(Quantity::ZERO)
    });
    let budget = escrow.checked_add(spare).ok_or(overflow)?;
    let quantity = deficit
        .min(lane.quantity_per_period)
        .min(capacity)
        .min(affordable(budget, unit).ok_or(overflow)?);
    if quantity == Quantity::ZERO {
        // Nothing affordable: report why one unit's price cannot be met.
        let one = price_of(Quantity::from_scaled(1).ok_or(overflow)?, unit).ok_or(overflow)?;
        funding(world, lane, one, escrow)?;
        return Err("escrow_unfunded");
    }
    Ok((quantity, price_of(quantity, unit).ok_or(overflow)?, target))
}

fn decide(
    c: &Canonical,
    lane: &SupplyLane,
    cover: &Cover,
    tick: Tick,
) -> Result<Decision, RuntimeError> {
    let world = &c.world;
    let economy = world.economy();
    let owner = |account: AccountId| {
        economy
            .accounts
            .get(&account)
            .map(|a| a.owner)
            .ok_or(RuntimeError::InvalidSnapshot)
    };
    let observed = c.planner.lanes.get(&lane.id);
    let (Some(reorder), Some(covered)) = (cover.reorder(), cover.covered()) else {
        return Ok(Decision::Blocked("arithmetic_overflow"));
    };
    // Create and resume both reserve one period's goods and price.
    let one_period = |quantity: Quantity, price: Quantity| {
        if available(world, lane.provider, lane.resource) < quantity {
            return Err("provider_stock_unavailable");
        }
        let escrow = available(world, lane.escrow, lane.payment_resource);
        funding(world, lane, price, escrow)
    };
    let live = c
        .planner
        .commitments
        .get(&lane.id)
        .and_then(|id| economy.contracts.get(id))
        .filter(|contract| live(contract));
    let Some(contract) = live else {
        if !reorder {
            return Ok(Decision::Skipped("above_reorder"));
        }
        // A unit-priced lane needs room for any quantity; a fixed offer
        // needs room for the whole offer.
        let room = match lane.price_per_unit {
            Some(_) => Quantity::from_scaled(1).ok_or(RuntimeError::InvalidSnapshot)?,
            None => lane.quantity_per_period,
        };
        if let Some(why) = lane_block(observed, room, tick) {
            return Ok(Decision::Blocked(why));
        }
        let evidence = observed
            .ok_or(RuntimeError::InvalidSnapshot)?
            .evidence
            .clone();
        let sized: Option<(Quantity, Quantity, Quantity)> = match lane.price_per_unit {
            Some(unit) => match sized_order(world, lane, unit, cover, evidence.route.capacity) {
                Ok(sized) => Some(sized),
                Err(why) => return Ok(Decision::Blocked(why)),
            },
            None => None,
        };
        let (quantity, price) = sized.map_or(
            (lane.quantity_per_period, lane.price_per_period),
            |(q, p, _)| (q, p),
        );
        let fund = match one_period(quantity, price) {
            Ok(fund) => fund,
            Err(why) => return Ok(Decision::Blocked(why)),
        };
        let command = ContractCommand::CreateRemote {
            customer_by: owner(lane.customer)?,
            provider_by: owner(lane.provider)?,
            customer: lane.customer,
            provider: lane.provider,
            escrow: lane.escrow,
            resource: lane.resource,
            payment_resource: lane.payment_resource,
            quantity_per_period: quantity,
            wage_per_period: price,
            period_ticks: contract_period(c)?,
            evidence,
            late: lane.late,
        };
        return Ok(match sized {
            Some(sized) => Decision::Act("create", Box::new(command), fund, Some(sized)),
            None => Decision::Act("create", Box::new(command), fund, None),
        });
    };
    // Pause and resume are the provider's verbs in core; the declared lane is
    // the standing agreement under which the planner exercises them.
    let by = owner(lane.provider)?;
    if contract.suspended {
        if !reorder {
            return Ok(Decision::Skipped("suspended"));
        }
        // The first dispatch after resuming also carries the arrears, so a
        // resume that cannot stock and pay them would only reserve a period
        // it cannot ship. Core itself reserves one period.
        let owed = contract.arrears.checked_add(1);
        let (Some(goods), Some(pay)) = (
            owed.and_then(|n| periods(contract.quantity_per_period, n)),
            owed.and_then(|n| periods(contract.wage_per_period, n)),
        ) else {
            return Ok(Decision::Blocked("arithmetic_overflow"));
        };
        if let Err(why) = one_period(goods, pay) {
            return Ok(Decision::Blocked(why));
        }
        let fund = match one_period(contract.quantity_per_period, contract.wage_per_period) {
            Ok(fund) => fund,
            Err(why) => return Ok(Decision::Blocked(why)),
        };
        return Ok(Decision::Act(
            "resume",
            Box::new(ContractCommand::Resume {
                by,
                contract: contract.id,
            }),
            fund,
            None,
        ));
    }
    if contract.pending_shipment.is_some() {
        return Ok(Decision::Skipped("in_transit"));
    }
    if covered {
        return Ok(Decision::Act(
            "suspend",
            Box::new(ContractCommand::Suspend {
                by,
                contract: contract.id,
                cause: COVER_REACHED.into(),
            }),
            None,
            None,
        ));
    }
    if tick.get() / contract.period_ticks < contract.next_period {
        return Ok(Decision::Skipped("not_due"));
    }
    if let Some(why) = lane_block(observed, contract.quantity_per_period, tick) {
        return Ok(Decision::Blocked(why));
    }
    // Dispatch releases the period's holds and reserves every due period
    // plus arrears, as core computes it.
    let due = (tick.get() / contract.period_ticks)
        .checked_sub(contract.next_period)
        .and_then(|n| n.checked_add(1))
        .and_then(|n| n.checked_add(contract.arrears));
    let hold = |id: Option<ReservationId>| {
        id.and_then(|id| economy.reservations.get(&id))
            .map_or(Quantity::ZERO, |r| r.quantity)
    };
    let goods = due.and_then(|n| periods(contract.quantity_per_period, n));
    let stocked = available(world, lane.provider, lane.resource)
        .checked_add(hold(contract.goods_reservation));
    let need = due.and_then(|n| periods(contract.wage_per_period, n));
    let covered = available(world, lane.escrow, lane.payment_resource)
        .checked_add(hold(contract.payment_reservation));
    let (Some(goods), Some(stocked), Some(need), Some(covered)) = (goods, stocked, need, covered)
    else {
        return Ok(Decision::Blocked("arithmetic_overflow"));
    };
    // A due period that cannot be stocked or paid is suspended with that
    // reason: core keeps it as arrears and releases the standing holds, which
    // would otherwise stay reserved while the debt grows each period.
    let unpayable = if stocked < goods {
        Err("provider_stock_unavailable")
    } else {
        funding(world, lane, need, covered)
    };
    let fund = match unpayable {
        Ok(fund) => fund,
        Err(why) => {
            return Ok(Decision::Act(
                "suspend",
                Box::new(ContractCommand::Suspend {
                    by,
                    contract: contract.id,
                    cause: format!("{PLANNER_INPUT_PREFIX}{why}"),
                }),
                None,
                None,
            ));
        }
    };
    let evidence = observed
        .ok_or(RuntimeError::InvalidSnapshot)?
        .evidence
        .clone();
    Ok(Decision::Act(
        "dispatch",
        Box::new(ContractCommand::DispatchPeriod {
            contract: contract.id,
            evidence,
        }),
        fund,
        None,
    ))
}

/// `quantity` over `count` periods.
fn periods(quantity: Quantity, count: u64) -> Option<Quantity> {
    Quantity::from_scaled(quantity.scaled().checked_mul(i64::try_from(count).ok()?)?)
}

/// Active or suspended, and not failed: the lane's commitment still holds.
/// Core marks a suspended contract `active: false, suspended: true`.
fn live(contract: &SupplyContract) -> bool {
    (contract.active || contract.suspended) && !contract.failed
}

fn contract_period(c: &Canonical) -> Result<u64, RuntimeError> {
    c.config
        .planner
        .as_ref()
        .map(|p| p.period_ticks)
        .ok_or(RuntimeError::InvalidSnapshot)
}

fn blocked_reason(why: &str) -> ReasonCode {
    match why {
        "escrow_unfunded"
        | "provider_stock_unavailable"
        | "unfunded_period"
        | "customer_funds_unavailable"
        | "wage_reserve_protected" => ReasonCode::InsufficientResources,
        "lane_unknown" => ReasonCode::UnknownReference,
        "arithmetic_overflow" => ReasonCode::ArithmeticOverflow,
        _ => ReasonCode::DomainRejected,
    }
}

/// Run the planner if this tick is due. Returns the lanes examined.
pub(crate) fn run(c: &mut Canonical, tick: Tick) -> Result<u64, RuntimeError> {
    let Some(config) = c.config.planner.clone() else {
        return Ok(0);
    };
    if c.pipeline_version < TRAVEL_PIPELINE_VERSION {
        return Err(RuntimeError::InvalidSnapshot);
    }
    // A lane with an end at a destroyed place is closed.
    let mut config = config;
    config
        .lanes
        .retain(|lane| !lane.accounts().any(|account| crate::is_razed(c, account)));
    let due = tick.get() != 0 && tick.get().is_multiple_of(config.period_ticks);
    land_remittances(c, tick, due)?;
    land_goods(c, &config, tick)?;
    if !due {
        return Ok(0);
    }
    let mut acting = Vec::new();
    let remitted = remit(c, &config, tick, &mut acting)?;
    settle(c, &config, tick, &mut acting)?;
    make_good(c, &config, tick, &mut acting)?;
    let mut decisions = Vec::new();
    let mut run_orders = 0u32;
    let mut org_orders: BTreeMap<AccountOwner, u32> = BTreeMap::new();
    let favoured = favours::lanes(c, &config.lanes);
    let mut passed_over = Vec::new();
    for (tier, owner, lane) in &agenda(c, &config, &favoured)? {
        let (tier, owner) = (*tier, *owner);
        let observed = c.planner.lanes.get(&lane.id);
        let lead = observed.map_or(0, |o| o.evidence.route.duration);
        let commitment = c.planner.commitments.get(&lane.id).copied();
        let mut entry = json!({
            "lane": lane.id,
            "burn": lane.burn_per_period,
            "config_version": config.version,
            "lead": observed.map(|o| o.evidence.route.duration),
            "commitment": commitment,
            "category": tier,
        });
        let Some(cover) = cover(&c.world, &config, lane, lead) else {
            entry["outcome"] = "blocked".into();
            entry["blocked"] = "arithmetic_overflow".into();
            acting.push(blocked_event(c, entry.clone(), "arithmetic_overflow")?);
            decisions.push(entry);
            continue;
        };
        if let Some(&blocked_at) = c.planner.cooldowns.get(&lane.id) {
            let retry_at = blocked_at
                .get()
                .saturating_add(config.blocked_cooldown_ticks);
            if tick.get() < retry_at {
                entry["outcome"] = "skipped".into();
                entry["skipped"] = "cooldown".into();
                entry["retry_at"] = retry_at.into();
                decisions.push(entry);
                continue;
            }
            c.planner.cooldowns.remove(&lane.id);
        }
        entry["usable"] = scaled(cover.usable);
        entry["inbound"] = scaled(cover.inbound);
        entry["reorder_below"] = cover.level(cover.reorder);
        entry["covered_at"] = cover.level(cover.covered);
        let decided = decide(c, lane, &cover, tick)?;
        if let Decision::Act(_, _, _, Some((quantity, price, target))) = &decided {
            entry["quantity"] = serde_json::to_value(quantity)?;
            entry["price"] = serde_json::to_value(price)?;
            entry["target"] = serde_json::to_value(target)?;
        }
        if let Decision::Act("suspend", command, ..) = &decided
            && let ContractCommand::Suspend { cause, .. } = &**command
            && cause != COVER_REACHED
        {
            entry["cause"] = cause.clone().into();
        }
        match decided {
            Decision::Skipped(why) => {
                entry["outcome"] = "skipped".into();
                entry["skipped"] = why.into();
            }
            Decision::Blocked(why) => {
                entry["outcome"] = "blocked".into();
                entry["blocked"] = why.into();
                c.planner.cooldowns.insert(lane.id.clone(), tick);
                acting.push(blocked_event(c, entry.clone(), why)?);
            }
            // While its controller supplies it, nobody else is asked for more.
            Decision::Act(verb, ..)
                if new_commitment(verb)
                    && let Some(favour) = favoured
                        .iter()
                        .find(|favour| favour.over(lane) && supplies(c, &favour.lane)) =>
            {
                entry["outcome"] = "skipped".into();
                entry["skipped"] = "passed_over".into();
                passed_over.push((favour.clone(), lane.clone()));
            }
            Decision::Act(verb, ..)
                if new_commitment(verb)
                    && org_orders.get(&owner).copied().unwrap_or(0)
                        >= config.max_orders_per_org =>
            {
                entry["outcome"] = "skipped".into();
                entry["skipped"] = "org_cap".into();
            }
            Decision::Act(verb, ..)
                if new_commitment(verb) && run_orders >= config.max_orders_per_run =>
            {
                entry["outcome"] = "skipped".into();
                entry["skipped"] = "run_cap".into();
            }
            Decision::Act(verb, command, fund, _) => {
                let id_for =
                    |verb: &str| format!("{PLANNER_INPUT_PREFIX}{}:{}:{verb}", lane.id, tick.get());
                let input_id = id_for(verb);
                entry["verb"] = verb.into();
                entry["input_id"] = input_id.clone().into();
                let before = serde_json::to_value(&c.world)?;
                // Funding and the order commit together or not at all.
                let snapshot = c.world.clone();
                let funded = match (fund, &lane.funding) {
                    (Some(amount), Some(funder)) => {
                        entry["funded"] = serde_json::to_value(amount)?;
                        entry["funding_input_id"] = id_for("fund").into();
                        c.world
                            .transfer_resource(
                                funder.account,
                                lane.escrow,
                                lane.payment_resource,
                                amount,
                            )
                            .map(|_| ())
                    }
                    (Some(_), None) => return Err(RuntimeError::InvalidSnapshot),
                    (None, _) => Ok(()),
                };
                let input = ContractInput {
                    input_id,
                    observed_at: tick,
                    source: PLANNER_RULE.into(),
                    proof: format!("pipeline.v{TRAVEL_PIPELINE_VERSION}"),
                    command: *command,
                };
                match funded.and_then(|()| c.world.apply_contract(input)) {
                    Ok(receipt) => {
                        entry["outcome"] = "ordered".into();
                        if new_commitment(verb) {
                            run_orders += 1;
                            *org_orders.entry(owner).or_default() += 1;
                            c.planner.rotation_cursor = Some(owner);
                        }
                        if let Some(contract) = receipt.contract {
                            entry["contract"] = json!(contract);
                            c.planner.commitments.insert(lane.id.clone(), contract);
                        }
                        let effects = changes("", &before, &serde_json::to_value(&c.world)?);
                        let id = emit(
                            c,
                            EventSpec {
                                kind: "planner_order",
                                actor: None,
                                causes: vec![],
                                rule: PLANNER_RULE,
                                inputs: entry.clone(),
                                effects,
                                reason: ReasonCode::Applied,
                                message: format!("Planner {verb} on supply lane {}", lane.id),
                            },
                        )?;
                        if let Some(shipment) = receipt.shipment.filter(|_| verb == "dispatch") {
                            c.shipment_causes.entry(shipment).or_insert(id);
                        }
                        acting.push(id);
                    }
                    Err(error) if is_fatal_scheduled(&error) => {
                        return Err(RuntimeError::World(error));
                    }
                    Err(error) => {
                        c.world = snapshot;
                        if let Some(fields) = entry.as_object_mut() {
                            fields.remove("funded");
                            fields.remove("funding_input_id");
                        }
                        c.planner.cooldowns.insert(lane.id.clone(), tick);
                        let why = match error {
                            WorldError::Economy(_) => "unfunded_period",
                            _ => "refused",
                        };
                        entry["outcome"] = "blocked".into();
                        entry["blocked"] = why.into();
                        entry["error"] = format!("{error:?}").into();
                        acting.push(blocked_event(c, entry.clone(), why)?);
                    }
                }
            }
        }
        decisions.push(entry);
    }
    favours::tell(c, tick, &passed_over)?;
    // A commitment whose contract ended (failed or cancelled) frees its lane.
    let contracts = &c.world.economy().contracts;
    c.planner
        .commitments
        .retain(|_, id| contracts.get(id).is_some_and(live));
    let examined = decisions.len() as u64;
    let mut inputs = json!({"config_version": config.version, "decisions": decisions});
    if !remitted.is_empty() {
        inputs["remittances"] = remitted.into();
    }
    emit(
        c,
        EventSpec {
            kind: "planner_run",
            actor: None,
            causes: acting,
            rule: PLANNER_RULE,
            inputs,
            effects: vec![],
            reason: ReasonCode::Applied,
            message: format!("Planner run over {examined} supply lanes"),
        },
    )?;
    Ok(examined)
}

/// Deliver every journal remittance whose shipment is due. A shipment that
/// is no longer travelling leaves the journal. A refusal is audited only on
/// a planner period, so a standing refusal does not emit every tick.
fn land_remittances(c: &mut Canonical, tick: Tick, audit: bool) -> Result<(), RuntimeError> {
    for (lane, shipment) in c.planner.remittances.clone() {
        let Some(travelling) = c
            .world
            .economy()
            .shipments
            .get(&shipment)
            .filter(|s| s.status == ShipmentStatus::InTransit)
        else {
            c.planner.remittances.remove(&lane);
            c.shipment_causes.remove(&shipment);
            continue;
        };
        if travelling.arrival_at > tick {
            continue;
        }
        let input_id = format!("{PLANNER_INPUT_PREFIX}{lane}:{}:remit-arrive", tick.get());
        let entry = json!({"lane": lane, "shipment": shipment, "input_id": input_id});
        let before = serde_json::to_value(&c.world)?;
        let input = LogisticsInput {
            input_id,
            observed_at: tick,
            source: PLANNER_RULE.into(),
            proof: format!("pipeline.v{TRAVEL_PIPELINE_VERSION}"),
            command: LogisticsCommand::Arrive { shipment },
        };
        match c.world.apply_logistics(input) {
            Ok(_) => {
                let effects = changes("", &before, &serde_json::to_value(&c.world)?);
                let causes = c.shipment_causes.remove(&shipment).into_iter().collect();
                c.planner.remittances.remove(&lane);
                emit(
                    c,
                    EventSpec {
                        kind: "planner_remittance_arrived",
                        actor: None,
                        causes,
                        rule: PLANNER_RULE,
                        inputs: entry,
                        effects,
                        reason: ReasonCode::Applied,
                        message: format!("Planner remittance arrived for supply lane {lane}"),
                    },
                )?;
            }
            Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
            Err(error) => {
                if audit {
                    let mut entry = entry;
                    entry["blocked"] = "remit_arrival_refused".into();
                    entry["error"] = format!("{error:?}").into();
                    blocked_event(c, entry, "remit_arrival_refused")?;
                }
            }
        }
    }
    Ok(())
}

/// The remittance pass of one planner period, in lane id order: top a short
/// funder up to `reserve + price_per_period` from the lane's declared source,
/// over the observed return route. Returns the audited decisions.
fn remit(
    c: &mut Canonical,
    config: &PlannerConfig,
    tick: Tick,
    acting: &mut Vec<u64>,
) -> Result<Vec<Value>, RuntimeError> {
    let mut decisions = Vec::new();
    for lane in &config.lanes {
        let (Some(funding), Some(remittance)) = (&lane.funding, &lane.remittance) else {
            continue;
        };
        let held = available(&c.world, funding.account, lane.payment_resource);
        let Some(level) = funding.reserve.checked_add(lane.price_per_period) else {
            continue;
        };
        if held >= level {
            continue;
        }
        let mut entry = json!({
            "lane": lane.id,
            "return_lane": remittance.lane_id,
            "source": remittance.source,
            "funder": funding.account,
            "keep": remittance.keep,
            "funder_balance": held,
            "level": level,
        });
        let skip = |entry: &mut Value, outcome: &str, why: &str| {
            entry["outcome"] = outcome.into();
            entry[outcome] = why.into();
        };
        if c.planner.remittances.contains_key(&lane.id) {
            skip(&mut entry, "skipped", "in_transit");
            decisions.push(entry);
            continue;
        }
        let spare = available(&c.world, remittance.source, lane.payment_resource)
            .checked_sub(remittance.keep)
            .unwrap_or(Quantity::ZERO);
        let amount = spare.min(level.checked_sub(held).unwrap_or(Quantity::ZERO));
        if amount == Quantity::ZERO {
            skip(&mut entry, "skipped", "source_at_keep");
            decisions.push(entry);
            continue;
        }
        entry["amount"] = serde_json::to_value(amount)?;
        let observed = c.planner.lanes.get(&remittance.lane_id);
        if let Some(why) = lane_block(observed, amount, tick) {
            let why = match why {
                "lane_unknown" => "remit_lane_unknown",
                "lane_unsupported" => "remit_lane_unsupported",
                "lane_temporarily_unavailable" => "remit_lane_temporarily_unavailable",
                "lane_stale" => "remit_lane_stale",
                _ => "remit_lane_capacity_exhausted",
            };
            skip(&mut entry, "blocked", why);
            decisions.push(entry);
            continue;
        }
        let evidence = observed
            .ok_or(RuntimeError::InvalidSnapshot)?
            .evidence
            .clone();
        let by = c
            .world
            .economy()
            .accounts
            .get(&remittance.source)
            .map(|account| account.owner)
            .ok_or(RuntimeError::InvalidSnapshot)?;
        let input_id = format!("{PLANNER_INPUT_PREFIX}{}:{}:remit", lane.id, tick.get());
        entry["input_id"] = input_id.clone().into();
        let before = serde_json::to_value(&c.world)?;
        let input = LogisticsInput {
            input_id,
            observed_at: tick,
            source: PLANNER_RULE.into(),
            proof: format!("pipeline.v{TRAVEL_PIPELINE_VERSION}"),
            command: LogisticsCommand::Dispatch {
                by,
                from: remittance.source,
                to: funding.account,
                resource: lane.payment_resource,
                quantity: amount,
                evidence,
                // No tariff: a zero settlement from the source to itself.
                tariff: TariffSettlement {
                    payer: remittance.source,
                    recipient: remittance.source,
                    resource: lane.payment_resource,
                    amount: Quantity::ZERO,
                },
            },
        };
        match c.world.apply_logistics(input) {
            Ok(receipt) => {
                entry["outcome"] = "remitted".into();
                entry["shipment"] = json!(receipt.shipment);
                let effects = changes("", &before, &serde_json::to_value(&c.world)?);
                let id = emit(
                    c,
                    EventSpec {
                        kind: "planner_remittance",
                        actor: None,
                        causes: vec![],
                        rule: PLANNER_RULE,
                        inputs: entry.clone(),
                        effects,
                        reason: ReasonCode::Applied,
                        message: format!("Planner remittance for supply lane {}", lane.id),
                    },
                )?;
                c.planner
                    .remittances
                    .insert(lane.id.clone(), receipt.shipment);
                c.shipment_causes.insert(receipt.shipment, id);
                acting.push(id);
            }
            Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
            Err(error) => {
                skip(&mut entry, "blocked", "remit_refused");
                entry["error"] = format!("{error:?}").into();
            }
        }
        decisions.push(entry);
    }
    Ok(decisions)
}

/// The debts pass of one planner period, in lane id order: where a lane
/// declares what a side owes for falling short, whatever money has fallen
/// due between the provider and the customer's escrow is paid, oldest
/// first, from what the debtor holds.
fn settle(
    c: &mut Canonical,
    config: &PlannerConfig,
    tick: Tick,
    acting: &mut Vec<u64>,
) -> Result<(), RuntimeError> {
    for lane in &config.lanes {
        if lane.late.is_none() {
            continue;
        }
        // A remote contract's money is the customer's escrow at the
        // provider's site.
        let ends = [lane.provider, lane.escrow];
        let due: Vec<_> = c
            .world
            .obligations()
            .iter()
            .filter(|debt| {
                debt.terms.kind == ObligationKind::Supply
                    && matches!(
                        debt.status,
                        ObligationStatus::Open | ObligationStatus::Defaulted
                    )
                    && debt.terms.due_at <= tick
                    && debt.terms.resource == lane.payment_resource
                    && debt.terms.debtor != debt.terms.creditor
                    && ends.contains(&debt.terms.debtor)
                    && ends.contains(&debt.terms.creditor)
            })
            .map(|debt| (debt.id, debt.terms.debtor, debt.terms.creditor))
            .collect();
        for (id, debtor, creditor) in due {
            let held = available(&c.world, debtor, lane.payment_resource);
            if held <= Quantity::ZERO {
                continue;
            }
            let owed = c.world.obligation_owed(id, tick)?;
            let owed = owed
                .principal
                .checked_add(owed.interest)
                .ok_or(RuntimeError::Overflow)?;
            let amount = owed.min(held);
            if amount <= Quantity::ZERO {
                continue;
            }
            let by = c
                .world
                .economy()
                .accounts
                .get(&debtor)
                .map(|account| account.owner)
                .ok_or(RuntimeError::InvalidSnapshot)?;
            let input_id = format!(
                "{PLANNER_INPUT_PREFIX}{}:{}:pay:{}",
                lane.id,
                tick.get(),
                id.0
            );
            let before = serde_json::to_value(&c.world)?;
            let receipt = c.world.apply_obligation(ObligationInput {
                input_id: input_id.clone(),
                observed_at: tick,
                source: PLANNER_RULE.into(),
                proof: format!("pipeline.v{TRAVEL_PIPELINE_VERSION}"),
                command: ObligationCommand::Pay {
                    by,
                    obligation: id,
                    amount,
                },
            });
            match receipt {
                Ok(_) => {
                    let effects = changes("", &before, &serde_json::to_value(&c.world)?);
                    acting.push(emit(
                        c,
                        EventSpec {
                            kind: "planner_debt_paid",
                            actor: None,
                            causes: vec![],
                            rule: PLANNER_RULE,
                            inputs: json!({
                                "lane": lane.id,
                                "obligation": id.0,
                                "debtor": debtor,
                                "creditor": creditor,
                                "owed": owed,
                                "amount": amount,
                                "input_id": input_id,
                            }),
                            effects,
                            reason: ReasonCode::Applied,
                            message: format!("Planner paid a debt of supply lane {}", lane.id),
                        },
                    )?);
                }
                Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
                // A refused payment leaves the debt as it stood.
                Err(_) => {}
            }
        }
    }
    Ok(())
}

/// The shipments of owed goods under way on `lane`: from its provider to
/// its landing account.
fn goods_under_way(world: &World, lane: &SupplyLane) -> Vec<(ShipmentId, Tick, Quantity)> {
    let Some(landing) = lane.landing else {
        return Vec::new();
    };
    world
        .economy()
        .shipments
        .values()
        .filter(|shipment| {
            shipment.status == ShipmentStatus::InTransit
                && shipment.contract.is_none()
                && shipment.from == lane.provider
                && shipment.to == landing
                && shipment.resource == lane.resource
        })
        .map(|shipment| (shipment.id, shipment.arrival_at, shipment.quantity))
        .collect()
}

/// Land, or lose on a road declared to lose shipments, every shipment of
/// owed goods that is due.
fn land_goods(c: &mut Canonical, config: &PlannerConfig, tick: Tick) -> Result<(), RuntimeError> {
    for lane in &config.lanes {
        for (shipment, arrival_at, quantity) in goods_under_way(&c.world, lane) {
            if arrival_at > tick {
                continue;
            }
            let lost = crate::route_loss(c, shipment);
            let (verb, kind, command) = match lost {
                Some(_) => (
                    "goods-lose",
                    "planner_goods_lost",
                    LogisticsCommand::Lose {
                        shipment,
                        cause: "lost_on_route".into(),
                    },
                ),
                None => (
                    "goods-arrive",
                    "planner_goods_arrived",
                    LogisticsCommand::Arrive { shipment },
                ),
            };
            let input_id = format!(
                "{PLANNER_INPUT_PREFIX}{}:{}:{verb}:{}",
                lane.id,
                tick.get(),
                shipment.0
            );
            let mut inputs = json!({
                "lane": lane.id,
                "shipment": shipment,
                "quantity": quantity,
                "input_id": input_id,
            });
            if let Some((loss_ppm, draw)) = lost {
                inputs["loss_ppm"] = loss_ppm.into();
                inputs["draw"] = draw.into();
            }
            let before = serde_json::to_value(&c.world)?;
            let applied = c.world.apply_logistics(LogisticsInput {
                input_id,
                observed_at: tick,
                source: PLANNER_RULE.into(),
                proof: format!("pipeline.v{TRAVEL_PIPELINE_VERSION}"),
                command,
            });
            match applied {
                Ok(_) => {
                    let effects = changes("", &before, &serde_json::to_value(&c.world)?);
                    let causes = c.shipment_causes.remove(&shipment).into_iter().collect();
                    emit(
                        c,
                        EventSpec {
                            kind,
                            actor: None,
                            causes,
                            rule: PLANNER_RULE,
                            inputs,
                            effects,
                            reason: ReasonCode::Applied,
                            message: format!("Owed goods of supply lane {}", lane.id),
                        },
                    )?;
                }
                Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
                // Refused: the shipment stays due.
                Err(_) => {}
            }
        }
    }
    Ok(())
}

/// The goods pass of one planner period, in lane id order, for each lane
/// with a landing account: the provider delivers what it owes the customer
/// from what has landed, oldest debt first, and ships what is still owed
/// and not yet under way, as far as it has the stock and the lane's observed
/// road can carry it.
fn make_good(
    c: &mut Canonical,
    config: &PlannerConfig,
    tick: Tick,
    acting: &mut Vec<u64>,
) -> Result<(), RuntimeError> {
    for lane in &config.lanes {
        let Some(landing) = lane.landing else {
            continue;
        };
        let due: Vec<_> = c
            .world
            .obligations()
            .iter()
            .filter(|debt| {
                debt.terms.kind == ObligationKind::Supply
                    && matches!(
                        debt.status,
                        ObligationStatus::Open | ObligationStatus::Defaulted
                    )
                    && debt.terms.due_at <= tick
                    && debt.terms.resource == lane.resource
                    && debt.terms.debtor == lane.provider
                    && debt.terms.creditor == lane.customer
            })
            .map(|debt| debt.id)
            .collect();
        if due.is_empty() {
            continue;
        }
        let by = c
            .world
            .economy()
            .accounts
            .get(&lane.provider)
            .map(|account| account.owner)
            .ok_or(RuntimeError::InvalidSnapshot)?;
        let mut still_owed = Quantity::ZERO;
        for id in due {
            let owed = c.world.obligation_owed(id, tick)?;
            let owed = owed
                .principal
                .checked_add(owed.interest)
                .ok_or(RuntimeError::Overflow)?;
            let amount = owed.min(available(&c.world, landing, lane.resource));
            let mut left = owed;
            if amount > Quantity::ZERO {
                let input_id = format!(
                    "{PLANNER_INPUT_PREFIX}{}:{}:deliver:{}",
                    lane.id,
                    tick.get(),
                    id.0
                );
                let before = serde_json::to_value(&c.world)?;
                let receipt = c.world.apply_obligation(ObligationInput {
                    input_id: input_id.clone(),
                    observed_at: tick,
                    source: PLANNER_RULE.into(),
                    proof: format!("pipeline.v{TRAVEL_PIPELINE_VERSION}"),
                    command: ObligationCommand::Deliver {
                        by,
                        from: landing,
                        obligation: id,
                        amount,
                    },
                });
                match receipt {
                    Ok(_) => {
                        left = owed.checked_sub(amount).ok_or(RuntimeError::Overflow)?;
                        let effects = changes("", &before, &serde_json::to_value(&c.world)?);
                        acting.push(emit(
                            c,
                            EventSpec {
                                kind: "planner_debt_paid",
                                actor: None,
                                causes: vec![],
                                rule: PLANNER_RULE,
                                inputs: json!({
                                    "lane": lane.id,
                                    "obligation": id.0,
                                    "debtor": lane.provider,
                                    "creditor": lane.customer,
                                    "from": landing,
                                    "owed": owed,
                                    "amount": amount,
                                    "input_id": input_id,
                                }),
                                effects,
                                reason: ReasonCode::Applied,
                                message: format!(
                                    "Planner delivered goods owed on supply lane {}",
                                    lane.id
                                ),
                            },
                        )?);
                    }
                    Err(error) if is_fatal_scheduled(&error) => {
                        return Err(RuntimeError::World(error));
                    }
                    Err(_) => {}
                }
            }
            still_owed = still_owed.checked_add(left).ok_or(RuntimeError::Overflow)?;
        }
        // What is under way or landed already counts against what is owed.
        let mut covered = available(&c.world, landing, lane.resource);
        for (_, _, quantity) in goods_under_way(&c.world, lane) {
            covered = covered
                .checked_add(quantity)
                .ok_or(RuntimeError::Overflow)?;
        }
        let Some(mut quantity) = still_owed
            .checked_sub(covered)
            .filter(|short| *short > Quantity::ZERO)
        else {
            continue;
        };
        quantity = quantity.min(available(&c.world, lane.provider, lane.resource));
        let observed = c.planner.lanes.get(&lane.id);
        if let Some(observed) = observed {
            quantity = quantity.min(observed.evidence.route.capacity);
        }
        if quantity <= Quantity::ZERO || lane_block(observed, quantity, tick).is_some() {
            continue;
        }
        let evidence = observed
            .ok_or(RuntimeError::InvalidSnapshot)?
            .evidence
            .clone();
        let input_id = format!("{PLANNER_INPUT_PREFIX}{}:{}:goods", lane.id, tick.get());
        let before = serde_json::to_value(&c.world)?;
        let applied = c.world.apply_logistics(LogisticsInput {
            input_id: input_id.clone(),
            observed_at: tick,
            source: PLANNER_RULE.into(),
            proof: format!("pipeline.v{TRAVEL_PIPELINE_VERSION}"),
            command: LogisticsCommand::Dispatch {
                by,
                from: lane.provider,
                to: landing,
                resource: lane.resource,
                quantity,
                evidence,
                // No tariff: a zero settlement from the provider to itself.
                tariff: TariffSettlement {
                    payer: lane.provider,
                    recipient: lane.provider,
                    resource: lane.payment_resource,
                    amount: Quantity::ZERO,
                },
            },
        });
        match applied {
            Ok(receipt) => {
                let effects = changes("", &before, &serde_json::to_value(&c.world)?);
                let id = emit(
                    c,
                    EventSpec {
                        kind: "planner_goods_sent",
                        actor: None,
                        causes: vec![],
                        rule: PLANNER_RULE,
                        inputs: json!({
                            "lane": lane.id,
                            "shipment": receipt.shipment,
                            "landing": landing,
                            "owed": still_owed,
                            "quantity": quantity,
                            "input_id": input_id,
                        }),
                        effects,
                        reason: ReasonCode::Applied,
                        message: format!("Planner shipped goods owed on supply lane {}", lane.id),
                    },
                )?;
                c.shipment_causes.insert(receipt.shipment, id);
                acting.push(id);
            }
            Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
            Err(_) => {}
        }
    }
    Ok(())
}

fn new_commitment(verb: &str) -> bool {
    matches!(verb, "create" | "resume")
}

/// Whether the lane's contract is running.
fn supplies(c: &Canonical, lane: &SupplyLane) -> bool {
    c.planner
        .commitments
        .get(&lane.id)
        .and_then(|id| c.world.economy().contracts.get(id))
        .is_some_and(|contract| contract.active && !contract.failed)
}

/// This run's lanes in evaluation order, frozen at the start of the run:
/// tier (a lane with a running contract is an obligation), then customer
/// owners ascending from the successor of the rotation cursor (wrapping),
/// then offers their customer favours, then lane id.
fn agenda(
    c: &Canonical,
    config: &PlannerConfig,
    favoured: &[favours::Favoured],
) -> Result<Vec<(LaneTier, AccountOwner, SupplyLane)>, RuntimeError> {
    let economy = c.world.economy();
    let cursor = c.planner.rotation_cursor;
    let mut agenda = config
        .lanes
        .iter()
        .map(|lane| {
            let owner = economy
                .accounts
                .get(&lane.customer)
                .ok_or(RuntimeError::InvalidSnapshot)?
                .owner;
            let running = supplies(c, lane);
            let tier = if running {
                LaneTier::Obligations
            } else {
                lane.tier
            };
            Ok((tier, owner, lane.clone()))
        })
        .collect::<Result<Vec<_>, RuntimeError>>()?;
    // Owners at or before the cursor wait for the wrap.
    agenda.sort_by_key(|(tier, owner, lane)| {
        (
            *tier,
            cursor.is_some_and(|cursor| *owner <= cursor),
            *owner,
            favoured.iter().all(|favour| favour.lane.id != lane.id),
            lane.id.clone(),
        )
    });
    Ok(agenda)
}

fn scaled(value: i128) -> Value {
    i64::try_from(value)
        .ok()
        .and_then(Quantity::from_scaled)
        .and_then(|q| serde_json::to_value(q).ok())
        .unwrap_or(Value::Null)
}

fn blocked_event(c: &mut Canonical, entry: Value, why: &'static str) -> Result<u64, RuntimeError> {
    let lane = entry["lane"].as_str().unwrap_or_default().to_owned();
    emit(
        c,
        EventSpec {
            kind: "planner_blocked",
            actor: None,
            causes: vec![],
            rule: PLANNER_RULE,
            inputs: entry,
            effects: vec![],
            reason: blocked_reason(why),
            message: format!("Planner blocked on supply lane {lane}: {why}"),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Runtime, Scenario};

    /// The journal is canonical: changing only it changes the state hash, and
    /// an empty journal leaves the hash input untouched.
    #[test]
    fn the_planner_journal_is_part_of_the_state_hash() {
        let mut scenario = Scenario::laboratory(42).unwrap();
        scenario.config.planner = Some(PlannerConfig::default());
        let mut runtime = Runtime::new(scenario).unwrap();
        let empty = runtime.state_hash().unwrap();
        runtime
            .canonical
            .planner
            .commitments
            .insert("lane".into(), ContractId(1));
        assert_ne!(runtime.state_hash().unwrap(), empty);
        runtime.canonical.planner = PlannerState::default();
        assert_eq!(runtime.state_hash().unwrap(), empty);
        runtime
            .canonical
            .planner
            .cooldowns
            .insert("lane".into(), Tick::new(4));
        assert_ne!(runtime.state_hash().unwrap(), empty);
        runtime.canonical.planner = PlannerState {
            rotation_cursor: Some(AccountOwner::Organization(fde_types::OrganizationId(3))),
            ..PlannerState::default()
        };
        assert_ne!(runtime.state_hash().unwrap(), empty);
    }
}
