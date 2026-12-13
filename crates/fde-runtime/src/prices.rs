//! Stage 2 regional prices (pipeline v2, slice 8b). Runtime-owned: core only
//! validates each repricing as an audited rules revision.
//!
//! Every `period_ticks`, after the planner and before the actors decide, each
//! declared market compares its on-shelf stock with its declared burn and
//! picks a stepped scarcity band. When the band's multiplier differs from the
//! journal's, the market's buy price (and its wage, which follows the same
//! multiplier) is repriced. A price change moves no stock and creates no
//! credit.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{economy::AccountId, world::World};
use fde_types::{Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    Canonical, EventSpec, ReasonCode, RuntimeError, TRAVEL_PIPELINE_VERSION, emit,
    is_fatal_scheduled,
};

pub const PRICES_VERSION: u32 = 1;
pub const MAX_PRICE_PERIOD: u64 = 64;
pub const MAX_PRICE_MARKETS: usize = 64;
pub const MAX_PRICE_BANDS: usize = 8;
pub const MAX_BAND_PERIODS: u32 = 64;
pub const MAX_PRICE_MULTIPLIER: u32 = 1_000;
/// The multiplier of a market at or above its last band.
pub const BASE_MULTIPLIER: u32 = 100;
pub(crate) const PRICES_RULE: &str = "runtime.prices.v1";

/// Validated, versioned price policy and the declared markets.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriceConfig {
    pub version: u32,
    /// Repricing cadence and the period `burn_per_period` is declared over.
    pub period_ticks: u64,
    /// Sorted and unique by `id`.
    pub markets: Vec<Market>,
}

/// One site's market: the shelf whose cover sets the price, and the action
/// templates that carry the price and the wage.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Market {
    pub id: String,
    /// The account whose available stock is the shelf.
    pub stock: AccountId,
    pub resource: ResourceId,
    /// Declared consumption per period at this market.
    pub burn_per_period: Quantity,
    /// The action whose single cost is this market's price.
    pub buy_action: u64,
    pub base_price: Quantity,
    /// The action whose single payout is this market's wage, if it follows
    /// the price.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_action: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_wage: Option<Quantity>,
    /// Scarcity bands: cover strictly rising, multiplier strictly falling.
    pub bands: Vec<Band>,
    /// Extra cover, in periods, the shelf needs above the band in force
    /// before the price falls. Rising is never delayed. Omitted while zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hysteresis_periods: u32,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// Below `below_periods` of cover the price is `multiplier_percent` of base.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Band {
    pub below_periods: u32,
    pub multiplier_percent: u32,
}

/// Canonical price journal: each market's multiplier while it is not the
/// base. Omitted from saves and hashes while empty.
pub(crate) type PriceState = BTreeMap<String, u32>;

fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// `base × percent / 100`, rounded up to the resource's precision step.
fn priced(world: &World, resource: ResourceId, base: Quantity, percent: u32) -> Option<Quantity> {
    let precision = world.economy().catalogue.get(resource)?.precision;
    let step = 10i128.checked_pow(u32::from(3u8.checked_sub(precision)?))?;
    let unit = step.checked_mul(100)?;
    let scaled = i128::from(base.scaled()).checked_mul(i128::from(percent))?;
    let steps = scaled.checked_add(unit - 1)? / unit;
    Quantity::from_scaled(i64::try_from(steps.checked_mul(step)?).ok()?)
}

/// The resource and current amount of an action's single cost.
fn single_cost(world: &World, action: u64) -> Option<(ResourceId, Quantity)> {
    let template = world
        .action_config()
        .templates
        .iter()
        .find(|t| t.action_id == action)?;
    match template.costs.as_slice() {
        [cost] => Some((cost.resource, cost.amount)),
        _ => None,
    }
}

/// The resource and current amount of an action's single payout.
fn single_payout(world: &World, action: u64) -> Option<(ResourceId, Quantity)> {
    let template = world
        .action_config()
        .templates
        .iter()
        .find(|t| t.action_id == action)?;
    match template.payouts.as_slice() {
        [payout] => Some((payout.resource, payout.amount)),
        _ => None,
    }
}

impl Market {
    fn multipliers(&self) -> impl Iterator<Item = u32> + '_ {
        std::iter::once(BASE_MULTIPLIER).chain(self.bands.iter().map(|b| b.multiplier_percent))
    }

    /// The template amount is the base at one of this market's multipliers,
    /// which holds at construction (base) and after any repricing.
    fn carries(&self, world: &World, current: (ResourceId, Quantity), base: Quantity) -> bool {
        self.multipliers()
            .any(|percent| priced(world, current.0, base, percent) == Some(current.1))
    }

    /// The live templates carry this market's bases at one of its
    /// multipliers. A revision reprices instead of requiring this.
    fn carried(&self, world: &World) -> bool {
        single_cost(world, self.buy_action)
            .is_some_and(|current| self.carries(world, current, self.base_price))
            && match (self.work_action, self.base_wage) {
                (Some(action), Some(base)) => single_payout(world, action)
                    .is_some_and(|current| self.carries(world, current, base)),
                _ => true,
            }
    }

    fn is_valid(&self, world: &World) -> bool {
        let economy = world.economy();
        let wage = match (self.work_action, self.base_wage) {
            (None, None) => true,
            (Some(action), Some(base)) => {
                base > Quantity::ZERO && single_payout(world, action).is_some()
            }
            _ => false,
        };
        valid_id(&self.id)
            && economy
                .accounts
                .get(&self.stock)
                .is_some_and(|account| account.location.is_some())
            && economy.catalogue.get(self.resource).is_some()
            && self.burn_per_period > Quantity::ZERO
            && self.base_price > Quantity::ZERO
            && single_cost(world, self.buy_action).is_some()
            && wage
            && (1..=MAX_PRICE_BANDS).contains(&self.bands.len())
            && self.bands.iter().all(|band| {
                (1..=MAX_BAND_PERIODS).contains(&band.below_periods)
                    && (BASE_MULTIPLIER + 1..=MAX_PRICE_MULTIPLIER)
                        .contains(&band.multiplier_percent)
            })
            && self.hysteresis_periods <= MAX_BAND_PERIODS
            // A band's exit level stays below the next band, so every band
            // remains reachable while the shelf recovers.
            && self.bands.windows(2).all(|pair| {
                pair[0].below_periods + self.hysteresis_periods < pair[1].below_periods
                    && pair[0].multiplier_percent > pair[1].multiplier_percent
            })
    }
}

impl PriceConfig {
    /// Structurally valid and consistent with the live templates.
    pub(crate) fn is_valid(&self, world: &World) -> bool {
        self.shape_is_valid(world) && self.markets.iter().all(|market| market.carried(world))
    }

    fn shape_is_valid(&self, world: &World) -> bool {
        let mut actions = BTreeSet::new();
        self.version == PRICES_VERSION
            && (1..=MAX_PRICE_PERIOD).contains(&self.period_ticks)
            && (1..=MAX_PRICE_MARKETS).contains(&self.markets.len())
            && self.markets.windows(2).all(|pair| pair[0].id < pair[1].id)
            && self.markets.iter().all(|market| market.is_valid(world))
            && self
                .markets
                .iter()
                .flat_map(|market| std::iter::once(market.buy_action).chain(market.work_action))
                .all(|action| actions.insert(action))
    }
}

/// Validate an audited price revision and apply it to `world`: every market
/// keeps its identity, keeps its multiplier when the revised bands still
/// declare it (else returns to the base) and is repriced at the revised
/// bases. Returns the journal the revision leaves.
pub(crate) fn revise(
    c: &Canonical,
    world: &mut World,
    revised: &PriceConfig,
) -> Result<PriceState, RuntimeError> {
    // Declared prices imply pipeline v2, which a run cannot switch.
    let current = c
        .config
        .prices
        .as_ref()
        .ok_or(RuntimeError::InvalidCommand)?;
    let identity = |market: &Market| {
        (
            market.id.clone(),
            market.stock,
            market.resource,
            market.buy_action,
            market.work_action,
        )
    };
    if !revised.shape_is_valid(world)
        || !revised
            .markets
            .iter()
            .map(identity)
            .eq(current.markets.iter().map(identity))
    {
        return Err(RuntimeError::InvalidCommand);
    }
    let mut state = PriceState::new();
    for market in &revised.markets {
        let multiplier = c
            .prices
            .get(&market.id)
            .copied()
            .filter(|kept| market.multipliers().any(|declared| declared == *kept))
            .unwrap_or(BASE_MULTIPLIER);
        let (resource, _) =
            single_cost(world, market.buy_action).ok_or(RuntimeError::InvalidSnapshot)?;
        let price = priced(world, resource, market.base_price, multiplier)
            .ok_or(RuntimeError::InvalidCommand)?;
        world.reprice_action(market.buy_action, &[price], &[])?;
        if let (Some(action), Some(base)) = (market.work_action, market.base_wage) {
            let (resource, _) =
                single_payout(world, action).ok_or(RuntimeError::InvalidSnapshot)?;
            let wage =
                priced(world, resource, base, multiplier).ok_or(RuntimeError::InvalidCommand)?;
            world.reprice_action(action, &[], &[wage])?;
        }
        if multiplier != BASE_MULTIPLIER {
            state.insert(market.id.clone(), multiplier);
        }
    }
    Ok(state)
}

/// Run the price phase if this tick is due. Returns the markets examined.
pub(crate) fn run(c: &mut Canonical, tick: Tick) -> Result<u64, RuntimeError> {
    let Some(config) = c.config.prices.clone() else {
        return Ok(0);
    };
    if c.pipeline_version != TRAVEL_PIPELINE_VERSION {
        return Err(RuntimeError::InvalidSnapshot);
    }
    if tick.get() == 0 || !tick.get().is_multiple_of(config.period_ticks) {
        return Ok(0);
    }
    for market in &config.markets {
        // A market at a destroyed place trades no more.
        if crate::is_razed(c, market.stock) {
            continue;
        }
        let before = c.prices.get(&market.id).copied().unwrap_or(BASE_MULTIPLIER);
        let available = c
            .world
            .economy()
            .accounts
            .get(&market.stock)
            .ok_or(RuntimeError::InvalidSnapshot)?
            .balances
            .get(&market.resource)
            .map_or(Quantity::ZERO, |balance| balance.available);
        let mut inputs = json!({
            "market": market.id,
            "config_version": config.version,
            "available": available,
            "burn": market.burn_per_period,
            "multiplier_before": before,
        });
        if market.hysteresis_periods != 0 {
            inputs["hysteresis_periods"] = market.hysteresis_periods.into();
        }
        // The first band whose cover the shelf is strictly below. The band
        // in force holds until the shelf is the hysteresis margin above it.
        let shelf = i128::from(available.scaled());
        let burn = i128::from(market.burn_per_period.scaled());
        let mut band = Some(None);
        for candidate in &market.bands {
            let margin = if candidate.multiplier_percent == before {
                market.hysteresis_periods
            } else {
                0
            };
            let periods = i128::from(candidate.below_periods) + i128::from(margin);
            match burn.checked_mul(periods) {
                Some(level) if shelf < level => {
                    band = Some(Some(*candidate));
                    break;
                }
                Some(_) => {}
                None => {
                    band = None;
                    break;
                }
            }
        }
        let Some(band) = band else {
            blocked(c, &market.id, inputs, "arithmetic_overflow")?;
            continue;
        };
        let after = band.map_or(BASE_MULTIPLIER, |band| band.multiplier_percent);
        if after == before {
            continue;
        }
        inputs["below_periods"] = json!(band.map(|band| band.below_periods));
        inputs["multiplier_after"] = after.into();
        let (price_resource, price_before) =
            single_cost(&c.world, market.buy_action).ok_or(RuntimeError::InvalidSnapshot)?;
        let wage_before = match market.work_action {
            Some(action) => {
                Some(single_payout(&c.world, action).ok_or(RuntimeError::InvalidSnapshot)?)
            }
            None => None,
        };
        let price_after = priced(&c.world, price_resource, market.base_price, after);
        // `Some(None)` is a market without a wage; `None` is overflow.
        let wage_after = match (wage_before, market.base_wage) {
            (Some((resource, _)), Some(base)) => priced(&c.world, resource, base, after).map(Some),
            _ => Some(None),
        };
        let (Some(price_after), Some(wage_after)) = (price_after, wage_after) else {
            blocked(c, &market.id, inputs, "arithmetic_overflow")?;
            continue;
        };
        inputs["price_before"] = serde_json::to_value(price_before)?;
        inputs["price_after"] = serde_json::to_value(price_after)?;
        inputs["wage_before"] = serde_json::to_value(wage_before.map(|(_, amount)| amount))?;
        inputs["wage_after"] = serde_json::to_value(wage_after)?;
        // The price and the wage change together or not at all.
        let snapshot = c.world.clone();
        let repriced = c
            .world
            .reprice_action(market.buy_action, &[price_after], &[])
            .and_then(|_| match (market.work_action, wage_after) {
                (Some(action), Some(wage)) => c.world.reprice_action(action, &[], &[wage]),
                _ => Ok(false),
            });
        match repriced {
            Ok(_) => {
                if after == BASE_MULTIPLIER {
                    c.prices.remove(&market.id);
                } else {
                    c.prices.insert(market.id.clone(), after);
                }
                emit(
                    c,
                    EventSpec {
                        kind: "price_changed",
                        actor: None,
                        causes: vec![],
                        rule: PRICES_RULE,
                        inputs,
                        effects: vec![],
                        reason: ReasonCode::Applied,
                        message: format!(
                            "Market {} price multiplier {before}% to {after}%",
                            market.id
                        ),
                    },
                )?;
            }
            Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
            Err(error) => {
                c.world = snapshot;
                inputs["error"] = format!("{error:?}").into();
                blocked(c, &market.id, inputs, "refused")?;
            }
        }
    }
    Ok(config.markets.len() as u64)
}

fn blocked(
    c: &mut Canonical,
    market: &str,
    mut inputs: serde_json::Value,
    why: &'static str,
) -> Result<(), RuntimeError> {
    inputs["blocked"] = why.into();
    emit(
        c,
        EventSpec {
            kind: "price_blocked",
            actor: None,
            causes: vec![],
            rule: PRICES_RULE,
            inputs,
            effects: vec![],
            reason: if why == "arithmetic_overflow" {
                ReasonCode::ArithmeticOverflow
            } else {
                ReasonCode::DomainRejected
            },
            message: format!("Market {market} keeps its price: {why}"),
        },
    )?;
    Ok(())
}
