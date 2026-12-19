//! Read-only descriptor of the revisable Stage 2 configuration (travel
//! policy, organization planner, regional prices, regime table), so a client can build an
//! audited revision without hard-coding a range.
//!
//! Only revisable scalars are listed; identities (accounts, resources,
//! actions, ids, opening lanes, versions) are not. `min`/`max` are inclusive
//! and absolute: a value outside them is always rejected. Relations between
//! fields are stated in `rules` and decided by the runtime when the revision
//! applies. This is presentation, not canonical state.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    BASE_MULTIPLIER, MAX_BAND_PERIODS, MAX_DESTINATION_COOLDOWN, MAX_PLANNER_COOLDOWN,
    MAX_PLANNER_COVER_PERIODS, MAX_PLANNER_ORDERS, MAX_PLANNER_PERIOD, MAX_PRICE_MULTIPLIER,
    MAX_PRICE_PERIOD, MAX_REGIME_DUE_TICKS, MAX_REGIME_PERIOD, MAX_REGIME_POSITIONS, Runtime,
};

pub const CONFIGURATION_METADATA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigurationKind {
    Integer,
    /// A scaled integer quantity (1/1000 of a unit).
    Quantity,
    Boolean,
    Choice,
}

/// One revisable scalar. `pointer` is a JSON pointer into the section's
/// configuration; `default` is the value there in the opening scenario.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConfigurationParameter {
    pub pointer: String,
    pub group: String,
    #[serde(rename = "type")]
    pub kind: ConfigurationKind,
    pub unit: String,
    /// Negative only for a signed scalar, such as a bound on a trait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choices: Option<Vec<Value>>,
    pub value: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
}

/// One configuration and the host command that revises it. An undeclared
/// section has `declared: false` and no parameters; a run cannot adopt it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConfigurationSection {
    pub id: String,
    pub command: String,
    pub body: String,
    pub revision: u64,
    pub declared: bool,
    pub parameters: Vec<ConfigurationParameter>,
    pub rules: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConfigurationMetadata {
    pub schema_version: u32,
    pub sections: Vec<ConfigurationSection>,
}

struct Builder<'a> {
    live: &'a Value,
    opening: &'a Value,
    parameters: Vec<ConfigurationParameter>,
}

impl Builder<'_> {
    /// List the scalar at `pointer` if the live configuration has it.
    fn add(
        &mut self,
        pointer: &str,
        group: &str,
        kind: ConfigurationKind,
        unit: &str,
        bounds: (Option<i64>, Option<i64>),
    ) {
        let Some(value) = self.live.pointer(pointer).filter(|value| !value.is_null()) else {
            return;
        };
        self.parameters.push(ConfigurationParameter {
            pointer: pointer.to_owned(),
            group: group.to_owned(),
            kind,
            unit: unit.to_owned(),
            min: bounds.0,
            max: bounds.1,
            choices: None,
            value: value.clone(),
            default: self.opening.pointer(pointer).cloned(),
        });
    }

    fn integer(&mut self, pointer: &str, group: &str, unit: &str, min: u64, max: u64) {
        // Every listed ceiling is far below the signed range.
        let signed = |value: u64| i64::try_from(value).unwrap_or(i64::MAX);
        self.signed(pointer, group, unit, signed(min), signed(max));
    }

    /// An integer that may be negative: a bound on a trait.
    fn signed(&mut self, pointer: &str, group: &str, unit: &str, min: i64, max: i64) {
        self.add(
            pointer,
            group,
            ConfigurationKind::Integer,
            unit,
            (Some(min), Some(max)),
        );
    }

    fn quantity(&mut self, pointer: &str, group: &str, min: i64) {
        self.add(
            pointer,
            group,
            ConfigurationKind::Quantity,
            "scaled 1/1000",
            (Some(min), None),
        );
    }

    fn choice(&mut self, pointer: &str, group: &str, choices: &[&str]) {
        self.add(pointer, group, ConfigurationKind::Choice, "", (None, None));
        if let Some(added) = self.parameters.last_mut().filter(|p| p.pointer == pointer) {
            added.choices = Some(choices.iter().map(|choice| Value::from(*choice)).collect());
        }
    }

    fn len(&self, pointer: &str) -> usize {
        self.live
            .pointer(pointer)
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    }

    fn name(&self, pointer: &str) -> String {
        self.live
            .pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    }
}

fn travel(b: &mut Builder) {
    b.integer("/urgency_threshold", "thresholds", "need points", 2, 99);
    b.integer("/recovery_target", "thresholds", "need points", 3, 100);
    b.integer(
        "/destination_cooldown_ticks",
        "cooldown",
        "ticks",
        1,
        MAX_DESTINATION_COOLDOWN.into(),
    );
    b.integer("/emergency_threshold", "thresholds", "need points", 1, 98);
    b.add(
        "/emergency_override",
        "thresholds",
        ConfigurationKind::Boolean,
        "",
        (None, None),
    );
}

fn planner(b: &mut Builder) {
    let cover = MAX_PLANNER_COVER_PERIODS.into();
    b.integer("/period_ticks", "cadence", "ticks", 1, MAX_PLANNER_PERIOD);
    b.integer("/reorder_periods", "cover", "periods", 1, cover);
    b.integer("/target_periods", "cover", "periods", 1, cover);
    b.integer(
        "/blocked_cooldown_ticks",
        "cadence",
        "ticks",
        1,
        MAX_PLANNER_COOLDOWN,
    );
    let orders = MAX_PLANNER_ORDERS.into();
    b.integer("/max_orders_per_run", "orders", "orders", 1, orders);
    b.integer("/max_orders_per_org", "orders", "orders", 1, orders);
    for lane in 0..b.len("/lanes") {
        let at = format!("/lanes/{lane}");
        let group = format!("lane {}", b.name(&format!("{at}/id")));
        b.quantity(&format!("{at}/quantity_per_period"), &group, 1);
        b.quantity(&format!("{at}/price_per_period"), &group, 1);
        b.quantity(&format!("{at}/burn_per_period"), &group, 1);
        b.quantity(&format!("{at}/price_per_unit"), &group, 1);
        b.choice(
            &format!("{at}/tier"),
            &group,
            &["essentials", "obligations", "replenishment"],
        );
        b.quantity(&format!("{at}/funding/reserve"), &group, 0);
        b.quantity(&format!("{at}/remittance/keep"), &group, 0);
    }
}

fn prices(b: &mut Builder) {
    b.integer("/period_ticks", "cadence", "ticks", 1, MAX_PRICE_PERIOD);
    for market in 0..b.len("/markets") {
        let at = format!("/markets/{market}");
        let group = format!("market {}", b.name(&format!("{at}/id")));
        b.quantity(&format!("{at}/burn_per_period"), &group, 1);
        b.quantity(&format!("{at}/base_price"), &group, 1);
        b.quantity(&format!("{at}/base_wage"), &group, 1);
        b.integer(
            &format!("{at}/hysteresis_periods"),
            &group,
            "periods",
            0,
            MAX_BAND_PERIODS.into(),
        );
        for band in 0..b.len(&format!("{at}/bands")) {
            let at = format!("{at}/bands/{band}");
            b.integer(
                &format!("{at}/below_periods"),
                &group,
                "periods",
                1,
                MAX_BAND_PERIODS.into(),
            );
            b.integer(
                &format!("{at}/multiplier_percent"),
                &group,
                "percent",
                u64::from(BASE_MULTIPLIER) + 1,
                MAX_PRICE_MULTIPLIER.into(),
            );
        }
    }
}

/// Debt terms shared by a deferring measure and a deferring work bound.
fn debt_terms(b: &mut Builder, at: &str, group: &str) {
    b.quantity(&format!("{at}/max_owed"), group, 1);
    b.integer(
        &format!("{at}/due_after_ticks"),
        group,
        "ticks",
        0,
        MAX_REGIME_DUE_TICKS,
    );
    b.integer(
        &format!("{at}/interest/rate_ppm"),
        group,
        "parts per million",
        1,
        1_000_000,
    );
    b.add(
        &format!("{at}/interest/period_ticks"),
        group,
        ConfigurationKind::Integer,
        "ticks",
        (Some(1), None),
    );
}

fn regime(b: &mut Builder) {
    b.integer("/period_ticks", "cadence", "ticks", 1, MAX_REGIME_PERIOD);
    for employer in 0..b.len("/employers") {
        let at = format!("/employers/{employer}");
        let group = format!("employer {}", b.name(&format!("{at}/id")));
        b.quantity(&format!("{at}/payroll_per_period"), &group, 1);
        let bound = format!("{at}/work_bound");
        b.integer(
            &format!("{bound}/positions"),
            &group,
            "paid jobs per period",
            0,
            MAX_REGIME_POSITIONS.into(),
        );
        b.quantity(&format!("{bound}/reserve_draw_per_period"), &group, 0);
        b.quantity(&format!("{bound}/reserve_floor"), &group, 0);
        debt_terms(b, &format!("{bound}/over_limit"), &group);
        for measure in 0..b.len(&format!("{at}/measures")) {
            let at = format!("{at}/measures/{measure}");
            b.quantity(&format!("{at}/max_per_period"), &group, 1);
            b.quantity(&format!("{at}/max_total"), &group, 1);
            debt_terms(b, &at, &group);
        }
    }
    // Who flees a sentence, who is brought back, and how the people a
    // court holds behave, where a table declares any of it.
    for profile in 0..b.len("/recovery") {
        let at = format!("/recovery/{profile}");
        let group = format!("recovery {}", b.name(&format!("{at}/id")));
        let ticks = |b: &mut Builder, pointer: String, min: u64, max: u64| {
            b.integer(&pointer, &group, "ticks", min, max);
        };
        let gate = |b: &mut Builder, at: &str| {
            for bound in ["at_least", "at_most"] {
                b.signed(&format!("{at}/{bound}"), &group, "trait points", -100, 100);
            }
        };
        gate(b, &format!("{at}/flight"));
        ticks(
            b,
            format!("{at}/flight/after_ticks"),
            0,
            MAX_REGIME_DUE_TICKS,
        );
        ticks(
            b,
            format!("{at}/pursuit/after_ticks"),
            0,
            MAX_REGIME_DUE_TICKS,
        );
        ticks(b, format!("{at}/pursuit/custody_ticks"), 1, 1_000_000);
        let conduct = format!("{at}/conduct");
        gate(b, &format!("{conduct}/resistance/who"));
        ticks(
            b,
            format!("{conduct}/resistance/delay_ticks"),
            0,
            MAX_REGIME_DUE_TICKS,
        );
        ticks(b, format!("{conduct}/resistance/added_ticks"), 0, 1_000_000);
        gate(b, &format!("{conduct}/misconduct/who"));
        ticks(
            b,
            format!("{conduct}/misconduct/every_ticks"),
            1,
            MAX_REGIME_DUE_TICKS,
        );
        ticks(b, format!("{conduct}/misconduct/added_ticks"), 0, 1_000_000);
        b.integer(
            &format!("{conduct}/misconduct/at_most"),
            &group,
            "incidents per custody",
            1,
            1_000,
        );
        gate(b, &format!("{conduct}/escape/who"));
        ticks(
            b,
            format!("{conduct}/escape/after_ticks"),
            0,
            MAX_REGIME_DUE_TICKS,
        );
        ticks(b, format!("{conduct}/escape/added_ticks"), 0, 1_000_000);
        b.integer(
            &format!("{conduct}/escape/at_most"),
            &group,
            "escapes per sentence",
            1,
            1_000,
        );
        ticks(
            b,
            format!("{conduct}/escape/recaptured_after"),
            0,
            MAX_REGIME_DUE_TICKS,
        );
        ticks(b, format!("{conduct}/escape/tried"), 1, 1_000_000);
        gate(b, &format!("{conduct}/good/who"));
        b.integer(
            &format!("{conduct}/good/off_ppm"),
            &group,
            "parts per million",
            1,
            1_000_000,
        );
        let reckoning = format!("{conduct}/reckoning");
        b.integer(
            &format!("{reckoning}/per_guard"),
            &group,
            "held per guard for one step",
            1,
            1_000,
        );
        for (field, unit) in [
            ("base_chance", "percent"),
            ("chance_per_step", "percent per step"),
            ("dare_at", "percent"),
            ("per_punishment_tick", "percent per added tick"),
            ("caution", "percent at full risk aversion"),
        ] {
            b.integer(&format!("{reckoning}/{field}"), &group, unit, 0, 100);
        }
        b.integer(
            &format!("{reckoning}/breakout_at"),
            &group,
            "held per guard",
            1,
            100_000,
        );
    }
}

const TRAVEL_RULES: &[&str] = &[
    "0 < emergency_threshold < urgency_threshold < recovery_target <= 100.",
    "A run that declared no travel policy cannot adopt one.",
];
const PLANNER_RULES: &[&str] = &[
    "max_orders_per_org <= max_orders_per_run.",
    "When a lane has price_per_unit, quantity_per_period x price_per_unit must equal price_per_period.",
    "period_ticks cannot change while any planner contract is live.",
    "A lane keeps its remittance source and return route while a remittance of it is in transit.",
    "Lanes keep their ids in ascending order; a lane with a live contract keeps its accounts and resources; opening lanes cannot change.",
];
const PRICE_RULES: &[&str] = &[
    "Within a market, bands are ordered by strictly rising below_periods and strictly falling multiplier_percent.",
    "A band's below_periods plus the market's hysteresis_periods must stay below the next band's below_periods.",
    "A market keeps its id, stock account, resource and actions; markets cannot be added or removed.",
    "A revision reprices every market at once, at its current multiplier when the revised bands still declare it and at 100 % otherwise.",
];

const REGIME_RULES: &[&str] = &[
    "An employer keeps its id, account and resource; employers cannot be added or removed.",
    "Each period an employer commits to at most `positions` wages, totalling at most what people paid it in the previous period plus up to reserve_draw_per_period taken from what it holds above reserve_floor.",
    "A rescue's max_total is at least its max_per_period.",
    "A leader gate's at_least and at_most lie in -100..=100 with at_least <= at_most; being signed, they are not listed as parameters.",
    "A recovery profile's flight, pursuit and conduct are listed where the table declares them: a trait bound lies in -100..=100, and where both bounds are declared at_least <= at_most.",
    "An escape costs the flat added_ticks or a trial (tried), not both: with tried declared, added_ticks stays 0.",
    "An employer has one source of wage deferral: a deferring work bound or a deferral measure, not both.",
    "The kind of a measure and of a bound's over_limit, the issuer and the leader are not listed here; a revision may still change them.",
    "A revision governs from each employer's next turn; debts already owed keep their terms.",
];

/// Describe the revisable Stage 2 configuration of `runtime` as it is now.
pub fn describe_configuration(runtime: &Runtime) -> ConfigurationMetadata {
    let (live, opening) = (runtime.config(), &runtime.scenario().config);
    let value = |config: Result<Value, serde_json::Error>| config.unwrap_or(Value::Null);
    let section = |id: &str,
                   command: &str,
                   body: &str,
                   revision: u64,
                   (live, opening): (Value, Value),
                   fill: fn(&mut Builder),
                   rules: &[&str]| {
        let mut builder = Builder {
            live: &live,
            opening: &opening,
            parameters: Vec::new(),
        };
        if !live.is_null() {
            fill(&mut builder);
        }
        ConfigurationSection {
            id: id.to_owned(),
            command: command.to_owned(),
            body: body.to_owned(),
            revision,
            declared: !live.is_null(),
            parameters: builder.parameters,
            rules: rules.iter().map(|rule| (*rule).to_owned()).collect(),
        }
    };
    ConfigurationMetadata {
        schema_version: CONFIGURATION_METADATA_VERSION,
        sections: vec![
            section(
                "travel",
                "set_travel_policy",
                "policy",
                runtime.travel_revision(),
                (
                    value(serde_json::to_value(live.travel)),
                    value(serde_json::to_value(opening.travel)),
                ),
                travel,
                TRAVEL_RULES,
            ),
            section(
                "planner",
                "set_planner",
                "config",
                runtime.planner_revision(),
                (
                    value(serde_json::to_value(&live.planner)),
                    value(serde_json::to_value(&opening.planner)),
                ),
                planner,
                PLANNER_RULES,
            ),
            section(
                "prices",
                "set_prices",
                "config",
                runtime.prices_revision(),
                (
                    value(serde_json::to_value(&live.prices)),
                    value(serde_json::to_value(&opening.prices)),
                ),
                prices,
                PRICE_RULES,
            ),
            section(
                "regime",
                "set_regime",
                "config",
                runtime.regime_revision(),
                (
                    value(serde_json::to_value(&live.regime)),
                    value(serde_json::to_value(&opening.regime)),
                ),
                regime,
                REGIME_RULES,
            ),
        ],
    }
}
