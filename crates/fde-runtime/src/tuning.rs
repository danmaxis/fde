//! Read-only, validated tuning metadata for the live laboratory.
//!
//! The runtime is the authority for what is tunable and for its bounds. This
//! module derives the description from the live [`Runtime`] state and exposes a
//! named-change helper used by the audited tuning route. Invariants and
//! implementation ceilings are never listed as tunable.
//!
//! `NeedConfig::validate` is the runtime's own admission check: every base map
//! must hold the six needs and no decay may exceed [`fde_core::people::NEED_MAX`].
//! The metadata uses that same constant and the tests compare the advertised
//! bounds against `validate`, so the browser never hard-codes a range.

use fde_core::people::{ActivityKind, NEED_MAX, Need, NeedConfig};
use serde::{Deserialize, Serialize};

use crate::Runtime;

/// Independent version for the read-only tuning description. The live snapshot
/// carries it under `tuning.schema_version`.
pub const TUNING_SCHEMA_VERSION: u32 = 1;
pub const BASE_DECAY_GROUP: &str = "needs.base_decay";
pub const ACTIVITY_DECAY_GROUP: &str = "needs.activity_decay";
pub const NEED_DECAY_UNIT: &str = "need points per tick";

/// Every `ActivityKind` a named change may address. The runtime applies an
/// absent activity map as zero decay, so every combination is tunable.
const ACTIVITY_KINDS: [ActivityKind; 6] = [
    ActivityKind::Idle,
    ActivityKind::Working,
    ActivityKind::Sleeping,
    ActivityKind::Traveling,
    ActivityKind::Socializing,
    ActivityKind::Sheltered,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TuningKind {
    Integer,
}

/// One tunable scalar. `min`/`max` are inclusive; `value` is the current live
/// value and `default` the built-in `NeedConfig` value.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TuningParameter {
    pub name: String,
    pub group: String,
    #[serde(rename = "type")]
    pub kind: TuningKind,
    pub unit: String,
    pub min: u64,
    pub max: u64,
    pub value: u64,
    pub default: u64,
}

/// Pure function of the live runtime state. The revision is the runtime's
/// audited `needs_revision`, so acceptance is visibly distinct from application.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TuningMetadata {
    pub schema_version: u32,
    pub revision: u64,
    pub parameters: Vec<TuningParameter>,
}

impl Default for TuningMetadata {
    fn default() -> Self {
        Self {
            schema_version: TUNING_SCHEMA_VERSION,
            revision: 0,
            parameters: Vec::new(),
        }
    }
}

/// Typed refusals for a named tuning change. Neither variant mutates the config.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TuningError {
    UnknownParameter,
    OutOfRange,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ParameterId {
    BaseDecay(Need),
    ActivityDecay(ActivityKind, Need),
}

impl ParameterId {
    fn name(self) -> String {
        match self {
            Self::BaseDecay(need) => format!("{BASE_DECAY_GROUP}.{}", need_name(need)),
            Self::ActivityDecay(activity, need) => format!(
                "{ACTIVITY_DECAY_GROUP}.{}.{}",
                activity_name(activity),
                need_name(need)
            ),
        }
    }

    fn group(self) -> &'static str {
        match self {
            Self::BaseDecay(_) => BASE_DECAY_GROUP,
            Self::ActivityDecay(_, _) => ACTIVITY_DECAY_GROUP,
        }
    }

    /// Exact inverse of [`Self::name`]; any other shape is unknown, including
    /// every invariant field such as `needs.version` or `max_events`.
    fn parse(name: &str) -> Option<Self> {
        let mut parts = name.split('.');
        if parts.next()? != "needs" {
            return None;
        }
        match parts.next()? {
            "base_decay" => {
                let need = parse_need(parts.next()?)?;
                parts.next().is_none().then_some(Self::BaseDecay(need))
            }
            "activity_decay" => {
                let activity = parse_activity(parts.next()?)?;
                let need = parse_need(parts.next()?)?;
                parts
                    .next()
                    .is_none()
                    .then_some(Self::ActivityDecay(activity, need))
            }
            _ => None,
        }
    }
}

/// Describe every tunable value from the current audited configuration.
pub fn describe(runtime: &Runtime) -> TuningMetadata {
    let needs = &runtime.config().needs;
    let defaults = NeedConfig::default();
    let mut parameters =
        Vec::with_capacity(Need::ALL.len() + ACTIVITY_KINDS.len() * Need::ALL.len());
    for need in Need::ALL {
        parameters.push(parameter(
            ParameterId::BaseDecay(need),
            needs.base_decay.get(&need).copied().unwrap_or(0),
            defaults.base_decay.get(&need).copied().unwrap_or(0),
        ));
    }
    for activity in ACTIVITY_KINDS {
        for need in Need::ALL {
            parameters.push(parameter(
                ParameterId::ActivityDecay(activity, need),
                needs
                    .activity_decay
                    .get(&activity)
                    .and_then(|map| map.get(&need))
                    .copied()
                    .unwrap_or(0),
                defaults
                    .activity_decay
                    .get(&activity)
                    .and_then(|map| map.get(&need))
                    .copied()
                    .unwrap_or(0),
            ));
        }
    }
    TuningMetadata {
        schema_version: TUNING_SCHEMA_VERSION,
        revision: runtime.needs_revision(),
        parameters,
    }
}

/// Apply one named change to a candidate `NeedConfig`. The caller still runs the
/// runtime's own `NeedConfig::validate` before enqueueing the audited command.
/// A refusal leaves `config` untouched.
pub fn apply_change(config: &mut NeedConfig, name: &str, value: i64) -> Result<(), TuningError> {
    let id = ParameterId::parse(name).ok_or(TuningError::UnknownParameter)?;
    let value = u16::try_from(value).map_err(|_| TuningError::OutOfRange)?;
    if value > NEED_MAX {
        return Err(TuningError::OutOfRange);
    }
    match id {
        ParameterId::BaseDecay(need) => {
            config.base_decay.insert(need, value);
        }
        ParameterId::ActivityDecay(activity, need) => {
            config
                .activity_decay
                .entry(activity)
                .or_default()
                .insert(need, value);
        }
    }
    Ok(())
}

fn parameter(id: ParameterId, value: u16, default: u16) -> TuningParameter {
    TuningParameter {
        name: id.name(),
        group: id.group().into(),
        kind: TuningKind::Integer,
        unit: NEED_DECAY_UNIT.into(),
        min: 0,
        max: u64::from(NEED_MAX),
        value: u64::from(value),
        default: u64::from(default),
    }
}

fn need_name(need: Need) -> &'static str {
    match need {
        Need::Satiety => "satiety",
        Need::Energy => "energy",
        Need::Safety => "safety",
        Need::Sociability => "sociability",
        Need::Comfort => "comfort",
        Need::Wellbeing => "wellbeing",
    }
}

fn parse_need(name: &str) -> Option<Need> {
    Need::ALL.into_iter().find(|need| need_name(*need) == name)
}

fn activity_name(activity: ActivityKind) -> &'static str {
    match activity {
        ActivityKind::Idle => "idle",
        ActivityKind::Working => "working",
        ActivityKind::Sleeping => "sleeping",
        ActivityKind::Traveling => "traveling",
        ActivityKind::Socializing => "socializing",
        ActivityKind::Sheltered => "sheltered",
    }
}

fn parse_activity(name: &str) -> Option<ActivityKind> {
    ACTIVITY_KINDS
        .into_iter()
        .find(|activity| activity_name(*activity) == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, CommandPayload, Runtime, Scenario};
    use fde_core::people::{ActivityKind, Need, NeedConfig};

    fn runtime() -> Runtime {
        Runtime::new(Scenario::laboratory(1517).unwrap()).unwrap()
    }

    fn parameter<'a>(metadata: &'a TuningMetadata, name: &str) -> &'a TuningParameter {
        metadata
            .parameters
            .iter()
            .find(|parameter| parameter.name == name)
            .unwrap_or_else(|| panic!("missing parameter {name}"))
    }

    #[test]
    fn metadata_lists_only_tunable_decay_parameters() {
        let runtime = runtime();
        let metadata = describe(&runtime);
        assert_eq!(metadata.schema_version, TUNING_SCHEMA_VERSION);
        assert_eq!(metadata.revision, 0);
        assert_eq!(
            metadata.parameters.len(),
            Need::ALL.len() + ACTIVITY_KINDS.len() * Need::ALL.len()
        );
        for parameter in &metadata.parameters {
            assert!(
                parameter.name.starts_with("needs.base_decay.")
                    || parameter.name.starts_with("needs.activity_decay."),
                "{}",
                parameter.name
            );
            assert_eq!(parameter.kind, TuningKind::Integer);
            assert_eq!(parameter.min, 0);
            assert_eq!(parameter.max, u64::from(fde_core::people::NEED_MAX));
            assert!((parameter.min..=parameter.max).contains(&parameter.value));
            assert!((parameter.min..=parameter.max).contains(&parameter.default));
            assert!(!parameter.unit.trim().is_empty());
            assert!(!parameter.group.trim().is_empty());
        }
        // The base map is required to hold exactly the six needs.
        for need in Need::ALL {
            let name = format!("needs.base_decay.{need:?}");
            let lower = name.to_lowercase();
            assert!(
                metadata
                    .parameters
                    .iter()
                    .any(|parameter| parameter.name == lower),
                "{lower}"
            );
        }
        // RuntimeConfig invariants, generation options and implementation
        // ceilings must never be advertised as tunable.
        for invariant in [
            "needs.version",
            "version",
            "max_events",
            "max_commands",
            "max_pending",
            "max_step_n",
            "max_ticks",
            "population",
            "seed",
            "actors",
            "activity_mapping",
            "production",
            "maintenance",
            "epoch",
        ] {
            assert!(
                metadata
                    .parameters
                    .iter()
                    .all(|parameter| parameter.name != invariant),
                "{invariant} must not be tunable"
            );
        }
    }

    #[test]
    fn advertised_bounds_match_need_config_validation() {
        let runtime = runtime();
        let metadata = describe(&runtime);
        for parameter in &metadata.parameters {
            let mut at_min = runtime.config().needs.clone();
            apply_change(
                &mut at_min,
                &parameter.name,
                i64::try_from(parameter.min).unwrap(),
            )
            .unwrap();
            assert!(at_min.validate().is_ok(), "{} at min", parameter.name);
            let mut at_max = runtime.config().needs.clone();
            apply_change(
                &mut at_max,
                &parameter.name,
                i64::try_from(parameter.max).unwrap(),
            )
            .unwrap();
            assert!(at_max.validate().is_ok(), "{} at max", parameter.name);
            assert_eq!(
                apply_change(
                    &mut at_max,
                    &parameter.name,
                    i64::try_from(parameter.max + 1).unwrap()
                ),
                Err(TuningError::OutOfRange),
                "{} past max",
                parameter.name
            );
            assert_eq!(
                apply_change(&mut at_max, &parameter.name, -1),
                Err(TuningError::OutOfRange),
                "{} below min",
                parameter.name
            );
        }
        // One past the advertised maximum is also refused by the runtime's own
        // NeedConfig validation, so the metadata is not the only guard.
        let mut past = NeedConfig::default();
        past.base_decay
            .insert(Need::Satiety, fde_core::people::NEED_MAX + 1);
        assert!(past.validate().is_err());
        let mut past = NeedConfig::default();
        past.activity_decay
            .entry(ActivityKind::Working)
            .or_default()
            .insert(Need::Satiety, fde_core::people::NEED_MAX + 1);
        assert!(past.validate().is_err());
    }

    #[test]
    fn an_applied_named_change_updates_metadata_and_replays() {
        let mut runtime = runtime();
        let before = describe(&runtime);
        assert_eq!(parameter(&before, "needs.base_decay.satiety").value, 1);
        let mut needs = runtime.config().needs.clone();
        apply_change(&mut needs, "needs.base_decay.satiety", 7).unwrap();
        runtime
            .enqueue(Command::new(
                "tune-1",
                &runtime,
                CommandPayload::SetNeeds {
                    revision: 1,
                    config: needs,
                },
            ))
            .unwrap();
        assert_eq!(
            describe(&runtime).revision,
            0,
            "acceptance is not application"
        );
        let result = runtime.step().unwrap();
        assert!(
            result
                .events
                .iter()
                .any(|event| event.kind == "command_applied")
        );
        let after = describe(&runtime);
        assert_eq!(after.revision, 1);
        assert_eq!(parameter(&after, "needs.base_decay.satiety").value, 7);
        let restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(
            runtime.state_hash().unwrap(),
            restored.state_hash().unwrap()
        );
        assert_eq!(describe(&restored), after);
    }

    #[test]
    fn unknown_and_out_of_range_names_are_typed_and_mutate_nothing() {
        let mut needs = NeedConfig::default();
        assert_eq!(
            apply_change(&mut needs, "needs.version", 1),
            Err(TuningError::UnknownParameter)
        );
        assert_eq!(
            apply_change(&mut needs, "needs.base_decay.nope", 1),
            Err(TuningError::UnknownParameter)
        );
        assert_eq!(
            apply_change(&mut needs, "needs.base_decay.satiety", -1),
            Err(TuningError::OutOfRange)
        );
        assert_eq!(
            apply_change(&mut needs, "needs.base_decay.satiety", 101),
            Err(TuningError::OutOfRange)
        );
        assert_eq!(needs, NeedConfig::default());
    }

    #[test]
    fn the_runtime_rejects_an_out_of_range_set_needs_at_apply_without_mutation() {
        let mut runtime = runtime();
        let before_needs = runtime.config().needs.clone();
        let before_metadata = describe(&runtime);
        let mut needs = runtime.config().needs.clone();
        needs
            .base_decay
            .insert(Need::Satiety, fde_core::people::NEED_MAX + 1);
        runtime
            .enqueue(Command::new(
                "bad-tune",
                &runtime,
                CommandPayload::SetNeeds {
                    revision: 1,
                    config: needs,
                },
            ))
            .unwrap();
        let result = runtime.step().unwrap();
        let rejected = result
            .events
            .iter()
            .find(|event| event.kind == "command_rejected")
            .expect("the runtime rejects the invalid config at apply");
        assert_eq!(rejected.reason_code, crate::ReasonCode::InvalidInput);
        assert_eq!(runtime.config().needs, before_needs);
        assert_eq!(runtime.needs_revision(), 0);
        assert_eq!(describe(&runtime), before_metadata);
    }

    #[test]
    fn every_advertised_name_is_writable() {
        let runtime = runtime();
        let metadata = describe(&runtime);
        for parameter in &metadata.parameters {
            let mut needs = runtime.config().needs.clone();
            apply_change(&mut needs, &parameter.name, 3).unwrap();
            assert!(needs.validate().is_ok(), "{}", parameter.name);
        }
    }
}
