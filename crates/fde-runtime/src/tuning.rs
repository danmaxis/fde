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
//!
//! [`TuningMetadata::presets`] is a static, versioned catalogue of named edit
//! sets. Every preset is validated against the same advertised names and ranges
//! and is applied only by queueing the ordinary audited `SetNeeds` revision:
//! presets add no mutation path and never enter canonical state.

use fde_core::people::{ActivityKind, NEED_MAX, Need, NeedConfig};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::Runtime;

/// Independent version for the read-only tuning description. The live snapshot
/// carries it under `tuning.schema_version`.
pub const TUNING_SCHEMA_VERSION: u32 = 1;
/// Version of every shipped preset. A preset is additive metadata: changing its
/// meaning means publishing a new version, never rewriting it in place.
pub const TUNING_PRESET_VERSION: u32 = 1;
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

/// Provenance of a preset. A laboratory draft is an explicit, reviewable
/// experiment, not a validated scenario.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TuningPresetOrigin {
    BuiltIn,
    LaboratoryDraft,
}

/// One named edit set. `changes` is an ordered map from an advertised parameter
/// name to an integer value. It is static metadata: reading or applying a
/// revision never rewrites it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TuningPreset {
    pub id: String,
    pub version: u32,
    pub title: String,
    pub description: String,
    pub origin: TuningPresetOrigin,
    pub changes: BTreeMap<String, u64>,
}

/// Pure function of the live runtime state. The revision is the runtime's
/// audited `needs_revision`, so acceptance is visibly distinct from application.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TuningMetadata {
    pub schema_version: u32,
    pub revision: u64,
    pub parameters: Vec<TuningParameter>,
    /// Static, validated preset catalogue. Empty only for a backend that
    /// advertises no catalogue at all, never as "unknown equals zero".
    pub presets: Vec<TuningPreset>,
}

impl Default for TuningMetadata {
    fn default() -> Self {
        Self {
            schema_version: TUNING_SCHEMA_VERSION,
            revision: 0,
            parameters: Vec::new(),
            presets: Vec::new(),
        }
    }
}

/// Typed refusals for a named tuning change. Neither variant mutates the config.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TuningError {
    UnknownParameter,
    OutOfRange,
}

/// Typed refusals for a preset catalogue. Validation never mutates anything.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PresetError {
    EmptyId,
    DuplicateId,
    UnsupportedVersion,
    UnknownParameter,
    OutOfRange,
    InvalidConfig,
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
    let presets = built_in_presets();
    debug_assert_eq!(
        validate_presets(&presets),
        Ok(()),
        "shipped tuning presets must validate"
    );
    TuningMetadata {
        schema_version: TUNING_SCHEMA_VERSION,
        revision: runtime.needs_revision(),
        parameters,
        presets,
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

/// Validate a preset catalogue with the same rules the runtime uses for a named
/// change: unique versioned ids, only advertised parameter names, values inside
/// the advertised range, and a `NeedConfig` derived from the defaults that the
/// runtime itself still accepts. Invariants are unreachable because their names
/// never parse as tunable parameters.
pub fn validate_presets(presets: &[TuningPreset]) -> Result<(), PresetError> {
    let mut ids = BTreeSet::new();
    for preset in presets {
        if preset.id.trim().is_empty() {
            return Err(PresetError::EmptyId);
        }
        if preset.version == 0 {
            return Err(PresetError::UnsupportedVersion);
        }
        if !ids.insert(preset.id.as_str()) {
            return Err(PresetError::DuplicateId);
        }
        let mut config = NeedConfig::default();
        for (name, value) in &preset.changes {
            let value = i64::try_from(*value).map_err(|_| PresetError::OutOfRange)?;
            apply_change(&mut config, name, value).map_err(|error| match error {
                TuningError::UnknownParameter => PresetError::UnknownParameter,
                TuningError::OutOfRange => PresetError::OutOfRange,
            })?;
        }
        config.validate().map_err(|_| PresetError::InvalidConfig)?;
    }
    Ok(())
}

/// The static catalogue the live snapshot advertises. The `Defaults` preset is
/// derived from `NeedConfig::default` itself, so it can never drift from the
/// values the metadata records as defaults. The laboratory drafts are explicit
/// experiments for operator review; the runtime applies them only through the
/// same audited `SetNeeds` revision as a manual edit.
pub fn built_in_presets() -> Vec<TuningPreset> {
    vec![
        preset_entry(
            "defaults",
            "Defaults",
            "Every tunable value back to the runtime default.",
            TuningPresetOrigin::BuiltIn,
            defaults_changes(),
        ),
        preset_entry(
            "slow-needs",
            "Slow needs",
            "Removes passive base decay, so needs move only through recorded activity effects; useful to isolate activity from time. Laboratory draft.",
            TuningPresetOrigin::LaboratoryDraft,
            preset_changes(&[
                ("needs.base_decay.satiety", 0),
                ("needs.base_decay.energy", 0),
                ("needs.base_decay.safety", 0),
                ("needs.base_decay.sociability", 0),
                ("needs.base_decay.comfort", 0),
                ("needs.base_decay.wellbeing", 0),
            ]),
        ),
        preset_entry(
            "demanding-work",
            "Demanding work",
            "Working burns satiety and energy faster than the passive baseline, with a smaller cost to sociability and wellbeing. Laboratory draft.",
            TuningPresetOrigin::LaboratoryDraft,
            preset_changes(&[
                ("needs.activity_decay.working.satiety", 2),
                ("needs.activity_decay.working.energy", 2),
                ("needs.activity_decay.working.sociability", 1),
                ("needs.activity_decay.working.wellbeing", 1),
            ]),
        ),
        preset_entry(
            "fast-needs",
            "Fast needs",
            "Doubles passive base decay for every need so shortages surface within a simulated day. Laboratory draft.",
            TuningPresetOrigin::LaboratoryDraft,
            preset_changes(&[
                ("needs.base_decay.satiety", 2),
                ("needs.base_decay.energy", 2),
                ("needs.base_decay.safety", 2),
                ("needs.base_decay.sociability", 2),
                ("needs.base_decay.comfort", 2),
                ("needs.base_decay.wellbeing", 2),
            ]),
        ),
    ]
}

fn preset_entry(
    id: &str,
    title: &str,
    description: &str,
    origin: TuningPresetOrigin,
    changes: BTreeMap<String, u64>,
) -> TuningPreset {
    TuningPreset {
        id: id.into(),
        version: TUNING_PRESET_VERSION,
        title: title.into(),
        description: description.into(),
        origin,
        changes,
    }
}

fn preset_changes(values: &[(&str, u64)]) -> BTreeMap<String, u64> {
    values
        .iter()
        .map(|(name, value)| ((*name).to_string(), *value))
        .collect()
}

/// Every advertised parameter at its built-in default. This is a complete edit
/// set, so selecting `Defaults` reverts values a previous revision changed.
fn defaults_changes() -> BTreeMap<String, u64> {
    let defaults = NeedConfig::default();
    let mut changes = BTreeMap::new();
    for need in Need::ALL {
        changes.insert(
            ParameterId::BaseDecay(need).name(),
            u64::from(defaults.base_decay.get(&need).copied().unwrap_or(0)),
        );
    }
    for activity in ACTIVITY_KINDS {
        for need in Need::ALL {
            let value = defaults
                .activity_decay
                .get(&activity)
                .and_then(|needs| needs.get(&need))
                .copied()
                .unwrap_or(0);
            changes.insert(
                ParameterId::ActivityDecay(activity, need).name(),
                u64::from(value),
            );
        }
    }
    changes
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

    fn preset<'a>(presets: &'a [TuningPreset], id: &str) -> &'a TuningPreset {
        presets
            .iter()
            .find(|preset| preset.id == id)
            .unwrap_or_else(|| panic!("missing preset {id}"))
    }

    #[test]
    fn shipped_presets_are_valid_unique_and_versioned() {
        let presets = built_in_presets();
        assert_eq!(validate_presets(&presets), Ok(()));
        assert_eq!(presets.len(), 4);
        let mut ids = std::collections::BTreeSet::new();
        for preset in &presets {
            assert!(ids.insert(preset.id.as_str()), "duplicate {}", preset.id);
            assert!(preset.version >= 1, "{} is versioned", preset.id);
            assert!(!preset.title.trim().is_empty(), "{} has a title", preset.id);
            assert!(
                !preset.description.trim().is_empty(),
                "{} states its intent",
                preset.id
            );
        }
        assert_eq!(
            preset(&presets, "defaults").origin,
            TuningPresetOrigin::BuiltIn
        );
        let drafts: Vec<&TuningPreset> = presets
            .iter()
            .filter(|preset| preset.origin == TuningPresetOrigin::LaboratoryDraft)
            .collect();
        assert!(
            (2..=3).contains(&drafts.len()),
            "the plan ships two or three laboratory drafts"
        );
    }

    #[test]
    fn duplicate_and_empty_preset_ids_are_refused() {
        let mut presets = built_in_presets();
        presets[1].id = presets[0].id.clone();
        assert_eq!(validate_presets(&presets), Err(PresetError::DuplicateId));
        let mut presets = built_in_presets();
        presets[1].id = "  ".into();
        assert_eq!(validate_presets(&presets), Err(PresetError::EmptyId));
    }

    #[test]
    fn a_preset_without_a_version_is_refused() {
        let mut presets = built_in_presets();
        presets[0].version = 0;
        assert_eq!(
            validate_presets(&presets),
            Err(PresetError::UnsupportedVersion)
        );
    }

    #[test]
    fn presets_only_name_advertised_parameters_in_range() {
        // An invariant field such as `needs.version` can never be a named change.
        let mut presets = built_in_presets();
        presets[1].changes.insert("needs.version".into(), 2);
        assert_eq!(
            validate_presets(&presets),
            Err(PresetError::UnknownParameter)
        );
        let mut presets = built_in_presets();
        presets[1]
            .changes
            .insert("needs.base_decay.satiety".into(), 101);
        assert_eq!(validate_presets(&presets), Err(PresetError::OutOfRange));
        // Every shipped change stays inside the bounds the metadata advertises.
        let runtime = runtime();
        let metadata = describe(&runtime);
        for preset in &metadata.presets {
            for (name, value) in &preset.changes {
                let parameter = parameter(&metadata, name);
                assert!(
                    (parameter.min..=parameter.max).contains(value),
                    "{}={} outside {}..={}",
                    name,
                    value,
                    parameter.min,
                    parameter.max
                );
            }
        }
    }

    #[test]
    fn applying_a_preset_to_the_defaults_is_a_valid_need_config() {
        let defaults = NeedConfig::default();
        for preset in built_in_presets() {
            let mut config = defaults.clone();
            for (name, value) in &preset.changes {
                apply_change(&mut config, name, i64::try_from(*value).unwrap()).unwrap();
            }
            assert!(config.validate().is_ok(), "{}", preset.id);
        }
        // "Demanding work" really reaches a non-zero working activity decay.
        let draft = built_in_presets()
            .into_iter()
            .find(|preset| preset.id == "demanding-work")
            .unwrap();
        let mut config = defaults;
        for (name, value) in &draft.changes {
            apply_change(&mut config, name, i64::try_from(*value).unwrap()).unwrap();
        }
        assert!(
            config
                .activity_decay
                .get(&ActivityKind::Working)
                .and_then(|needs| needs.get(&Need::Satiety))
                .copied()
                .unwrap_or(0)
                > 0
        );
    }

    #[test]
    fn the_defaults_preset_covers_every_advertised_parameter_with_its_default() {
        let runtime = runtime();
        let metadata = describe(&runtime);
        let defaults = preset(&metadata.presets, "defaults");
        assert_eq!(defaults.changes.len(), metadata.parameters.len());
        for parameter in &metadata.parameters {
            assert_eq!(
                defaults.changes.get(&parameter.name),
                Some(&parameter.default),
                "{}",
                parameter.name
            );
        }
        for preset in metadata
            .presets
            .iter()
            .filter(|preset| preset.origin == TuningPresetOrigin::LaboratoryDraft)
        {
            assert!(!preset.changes.is_empty(), "{}", preset.id);
            assert!(
                preset
                    .changes
                    .iter()
                    .any(|(name, value)| parameter(&metadata, name).default != *value),
                "{} must differ from the defaults",
                preset.id
            );
        }
    }

    #[test]
    fn presets_are_read_only_metadata_that_never_perturbs_canonical_state() {
        let runtime = runtime();
        let hash = runtime.state_hash().unwrap();
        let first = describe(&runtime);
        let second = describe(&runtime);
        assert_eq!(first, second);
        assert_eq!(runtime.state_hash().unwrap(), hash);
        assert_eq!(runtime.needs_revision(), 0);
        assert_eq!(runtime.world().tick().get(), 0);

        let wire = serde_json::to_value(&first).unwrap();
        let presets = wire["presets"].as_array().expect("presets are advertised");
        assert_eq!(presets.len(), 4);
        let defaults = presets
            .iter()
            .find(|preset| preset["id"] == "defaults")
            .expect("defaults is built-in");
        assert_eq!(defaults["origin"], "built-in");
        assert!(defaults["changes"].is_object());
        let drafts: Vec<&serde_json::Value> = presets
            .iter()
            .filter(|preset| preset["origin"] == "laboratory-draft")
            .collect();
        assert!(!drafts.is_empty());
        for preset in drafts {
            for key in ["id", "version", "title", "description", "origin", "changes"] {
                assert!(!preset[key].is_null(), "{key} is recorded");
            }
            assert_eq!(preset["version"], 1);
        }
    }
}
