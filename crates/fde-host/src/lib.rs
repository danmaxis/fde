//! Deterministic host-side authority arbitration and validated scenario tuning.
//! This crate records decisions; it never calls a live game or claims an effect was applied.
pub mod adapter;
pub mod naming;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct SaveIdentity {
    pub save_id: String,
    pub epoch: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationKind {
    State,
    Death,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    pub schema_version: u32,
    pub message_id: String,
    pub source: String,
    pub source_sequence: u64,
    pub save: SaveIdentity,
    pub tick: u64,
    pub subject: String,
    pub property: String,
    pub kind: ObservationKind,
    pub value: Value,
    pub provenance: String,
    pub expires_at_tick: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ObservationKey {
    pub subject: String,
    pub property: String,
}

impl From<ObservationKey> for String {
    fn from(key: ObservationKey) -> Self {
        // A JSON tuple encoded as a string is an unambiguous JSON object key.
        serde_json::to_string(&(key.subject, key.property)).expect("strings always serialize")
    }
}

impl TryFrom<String> for ObservationKey {
    type Error = serde_json::Error;

    fn try_from(encoded: String) -> Result<Self, Self::Error> {
        let (subject, property) = serde_json::from_str(&encoded)?;
        Ok(Self { subject, property })
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ResolvedObservation {
    pub observation: Observation,
    pub reason: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResolveError {
    Schema(u32),
    WrongSave,
    Stale,
    ConflictingMessageId(String),
    SequenceRegression(String),
    Invalid(String),
}

/// Lower numeric priority wins; ties use stable source, sequence, then message ID order.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorldPolicy {
    pub source_priority: BTreeMap<String, u32>,
    pub protected_subjects: BTreeSet<String>,
    /// Sources permitted to assert a terminal death for each canonical subject/property.
    pub death_authority: BTreeMap<ObservationKey, BTreeSet<String>>,
    /// Optional property-specific rank overrides, lower values being more authoritative.
    pub property_priority: BTreeMap<ObservationKey, BTreeMap<String, u32>>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct ObservationResolver {
    pub save: Option<SaveIdentity>,
    messages: BTreeMap<String, Observation>,
    source_sequences: BTreeMap<String, u64>,
    current: BTreeMap<String, Observation>,
    terminal_deaths: BTreeMap<String, Observation>,
}

impl ObservationResolver {
    pub fn from_json(
        json: &str,
        expected_save: SaveIdentity,
        now: u64,
        policy: &WorldPolicy,
    ) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Snapshot {
            save: Option<SaveIdentity>,
            messages: BTreeMap<String, Observation>,
            source_sequences: BTreeMap<String, u64>,
            current: BTreeMap<String, Observation>,
            terminal_deaths: BTreeMap<String, Observation>,
        }
        let snap: Snapshot = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if snap.save.as_ref() != Some(&expected_save) {
            return Err("snapshot save/epoch mismatch".into());
        }
        for (id, m) in &snap.messages {
            if id != &m.message_id || m.save != expected_save || m.tick > now {
                return Err("invalid snapshot message identity/save/tick".into());
            }
        }
        let mut by_source: BTreeMap<String, Vec<&Observation>> = BTreeMap::new();
        for m in snap.messages.values() {
            by_source.entry(m.source.clone()).or_default().push(m);
        }
        let mut expected_sequences = BTreeMap::new();
        for (source, items) in &mut by_source {
            items.sort_by_key(|m| m.source_sequence);
            if items
                .windows(2)
                .any(|w| w[0].source_sequence >= w[1].source_sequence)
            {
                return Err("invalid or duplicate source sequence".into());
            }
            if let Some(last) = items.last() {
                expected_sequences.insert(source.clone(), last.source_sequence);
            }
        }
        if snap.source_sequences != expected_sequences {
            return Err("source sequence index does not match messages".into());
        }
        let mut replay = Self::for_save(expected_save);
        let mut all: Vec<Observation> = snap.messages.values().cloned().collect();
        all.sort_by(|a, b| {
            (a.tick, &a.source, a.source_sequence, &a.message_id).cmp(&(
                b.tick,
                &b.source,
                b.source_sequence,
                &b.message_id,
            ))
        });
        for m in all {
            replay
                .resolve(std::slice::from_ref(&m), m.tick, policy)
                .map_err(|e| format!("snapshot replay rejected: {e:?}"))?;
        }
        replay
            .resolve(&[], now, policy)
            .map_err(|e| format!("snapshot expiry failed: {e:?}"))?;
        if replay.current != snap.current || replay.terminal_deaths != snap.terminal_deaths {
            return Err("snapshot winner/death indexes do not match validated replay".into());
        }
        Ok(replay)
    }

    pub fn for_save(save: SaveIdentity) -> Self {
        Self {
            save: Some(save),
            ..Self::default()
        }
    }

    /// Batch validation and ingestion are atomic: any invalid message leaves the resolver unchanged.
    pub fn resolve(
        &mut self,
        batch: &[Observation],
        now: u64,
        policy: &WorldPolicy,
    ) -> Result<Vec<ResolvedObservation>, ResolveError> {
        let mut messages = self.messages.clone();
        let mut sequences = self.source_sequences.clone();
        let mut fresh = Vec::new();
        let mut ordered = batch.to_vec();
        ordered.sort_by(|a, b| {
            (&a.source, a.source_sequence, &a.message_id).cmp(&(
                &b.source,
                b.source_sequence,
                &b.message_id,
            ))
        });
        for m in &ordered {
            if m.schema_version != 1 {
                return Err(ResolveError::Schema(m.schema_version));
            }
            if self.save.as_ref() != Some(&m.save) {
                return Err(ResolveError::WrongSave);
            }
            if m.message_id.is_empty()
                || m.source.is_empty()
                || m.subject.is_empty()
                || m.property.is_empty()
            {
                return Err(ResolveError::Invalid("identifiers must be nonempty".into()));
            }
            if m.tick > now || m.expires_at_tick.is_some_and(|expiry| expiry < m.tick) {
                return Err(ResolveError::Invalid(
                    "future observation or expiry before observation".into(),
                ));
            }
            if m.expires_at_tick.is_some_and(|expiry| now > expiry) {
                return Err(ResolveError::Stale);
            }
            if let Some(old) = messages.get(&m.message_id) {
                if old != m {
                    return Err(ResolveError::ConflictingMessageId(m.message_id.clone()));
                }
                continue;
            }
            if sequences
                .get(&m.source)
                .is_some_and(|seq| m.source_sequence <= *seq)
            {
                return Err(ResolveError::SequenceRegression(m.source.clone()));
            }
            sequences.insert(m.source.clone(), m.source_sequence);
            messages.insert(m.message_id.clone(), m.clone());
            fresh.push(m.clone());
        }
        if fresh.is_empty() {
            let retained: BTreeMap<String, Observation> = self
                .current
                .iter()
                .filter(|(_, o)| o.expires_at_tick.is_none_or(|expiry| now <= expiry))
                .map(|(k, o)| (k.clone(), o.clone()))
                .collect();
            self.current = retained;
            return Ok(Vec::new());
        }
        let mut winners: BTreeMap<ObservationKey, Observation> = self
            .current
            .iter()
            .filter_map(|(encoded, o)| {
                serde_json::from_str::<ObservationKey>(encoded)
                    .ok()
                    .map(|k| (k, o.clone()))
            })
            .collect();
        winners.retain(|_, o| o.expires_at_tick.is_none_or(|expiry| now <= expiry));
        let mut deaths: BTreeMap<ObservationKey, Observation> = self
            .terminal_deaths
            .iter()
            .filter_map(|(encoded, o)| {
                serde_json::from_str::<ObservationKey>(encoded)
                    .ok()
                    .map(|k| (k, o.clone()))
            })
            .collect();
        for m in fresh {
            let key = ObservationKey {
                subject: m.subject.clone(),
                property: m.property.clone(),
            };
            if let Some(dead) = deaths.get(&key) {
                winners.insert(key, dead.clone());
                continue;
            }
            let keep_death = m.kind == ObservationKind::Death
                && m.property == "alive"
                && m.value == Value::Bool(false)
                && policy
                    .death_authority
                    .get(&key)
                    .is_some_and(|sources| sources.contains(&m.source));
            if m.kind == ObservationKind::Death && !keep_death {
                continue;
            }
            if keep_death {
                deaths.insert(key.clone(), m.clone());
                winners.insert(key, m);
                continue;
            }
            match winners.get(&key) {
                None => {
                    winners.insert(key, m);
                }
                Some(old) if keep_death && old.kind != ObservationKind::Death => {
                    winners.insert(key, m);
                }
                Some(old) if old.kind == ObservationKind::Death => {}
                Some(old) => {
                    let rank = |o: &Observation| {
                        (
                            policy
                                .property_priority
                                .get(&ObservationKey {
                                    subject: o.subject.clone(),
                                    property: o.property.clone(),
                                })
                                .and_then(|p| p.get(&o.source))
                                .or_else(|| policy.source_priority.get(&o.source))
                                .copied()
                                .unwrap_or(u32::MAX),
                            o.source.clone(),
                            std::cmp::Reverse(o.source_sequence),
                            o.message_id.clone(),
                        )
                    };
                    if rank(&m) < rank(old) {
                        winners.insert(key, m);
                    }
                }
            }
        }
        self.messages = messages;
        self.source_sequences = sequences;
        self.current = winners
            .iter()
            .map(|(k, o)| {
                (
                    serde_json::to_string(k).expect("key serialization is infallible"),
                    o.clone(),
                )
            })
            .collect();
        self.terminal_deaths = deaths
            .iter()
            .map(|(k, o)| {
                (
                    serde_json::to_string(k).expect("key serialization is infallible"),
                    o.clone(),
                )
            })
            .collect();
        Ok(winners
            .into_values()
            .map(|observation| ResolvedObservation {
                reason: if observation.kind == ObservationKind::Death {
                    "authoritative death retained".into()
                } else {
                    "highest policy priority; deterministic tie-break".into()
                },
                observation,
            })
            .collect())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Capability {
    Supported,
    Limited { reason: String },
    ReadOnly,
    Unknown,
    Unsupported,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CapabilityReport {
    pub adapter_id: String,
    pub api_version: u32,
    pub capabilities: BTreeMap<String, Capability>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectDisposition {
    Allow,
    Reject,
    Virtual,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct EffectRequest {
    pub id: String,
    pub target: String,
    pub effect: String,
    pub native: bool,
    pub requires_manual_balance: bool,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct EffectDecision {
    pub request_id: String,
    pub disposition: EffectDisposition,
    pub reason: String,
}
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct EffectPolicy {
    pub protected_subjects: BTreeSet<String>,
    pub manual_balance_enabled: bool,
    pub virtual_only_effects: BTreeSet<String>,
}
impl EffectPolicy {
    pub fn gate(&self, request: &EffectRequest) -> EffectDecision {
        let (disposition, reason) =
            if self.protected_subjects.contains(&request.target) && request.native {
                (
                    EffectDisposition::Reject,
                    "protected native entity; no native mutation requested",
                )
            } else if request.requires_manual_balance && !self.manual_balance_enabled {
                (EffectDisposition::Reject, "manual balance policy disabled")
            } else if self.virtual_only_effects.contains(&request.effect) {
                (
                    EffectDisposition::Virtual,
                    "virtual FDE-only effect; no native effect claimed",
                )
            } else if request.native {
                (
                    EffectDisposition::Allow,
                    "request allowed for adapter planning only; application is unconfirmed",
                )
            } else {
                (
                    EffectDisposition::Virtual,
                    "non-native effect remains virtual",
                )
            };
        EffectDecision {
            request_id: request.id.clone(),
            disposition,
            reason: reason.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Parameter {
    Number {
        /// Values are fixed-point integers with one unit equal to 1/1000.
        scale: i64,
        min: i64,
        max: i64,
        step: i64,
        default: i64,
        value: i64,
    },
    Enum {
        options: Vec<String>,
        default: String,
        value: String,
    },
    Button {
        hint: String,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigChange {
    pub version: u64,
    pub tick: u64,
    pub action: String,
    pub values: BTreeMap<String, Value>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigRegistry {
    pub version: u64,
    pub parameters: BTreeMap<String, Parameter>,
    pub history: Vec<ConfigChange>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum ConfigError {
    UnknownParameter(String),
    InvalidValue(String),
    UnknownPreset(String),
}
impl ConfigRegistry {
    pub fn from_json(json: &str) -> Result<Self, String> {
        let config: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        config.validate()?;
        Ok(config)
    }
    pub fn validate(&self) -> Result<(), String> {
        for (name, p) in &self.parameters {
            match p {
                Parameter::Number {
                    scale,
                    min,
                    max,
                    step,
                    default,
                    value,
                } if *scale <= 0
                    || *step <= 0
                    || min > max
                    || default < min
                    || default > max
                    || value < min
                    || value > max
                    || (i128::from(*default) - i128::from(*min)) % i128::from(*step) != 0
                    || (i128::from(*value) - i128::from(*min)) % i128::from(*step) != 0 =>
                {
                    return Err(format!("invalid numeric definition: {name}"));
                }
                Parameter::Enum {
                    options,
                    default,
                    value,
                } if options.is_empty()
                    || !options.contains(default)
                    || !options.contains(value) =>
                {
                    return Err(format!("invalid enum definition: {name}"));
                }
                _ => {}
            }
        }
        Ok(())
    }
    pub fn reference() -> Self {
        let mut parameters = BTreeMap::new();
        for name in ["tax_rate", "need_decay", "sentence_days"] {
            let (max, step, def) = match name {
                "tax_rate" => (1000, 10, 100),
                "need_decay" => (100000, 10, 1000),
                _ => (100000, 1000, 10000),
            };
            parameters.insert(
                name.into(),
                Parameter::Number {
                    scale: 1000,
                    min: 0,
                    max,
                    step,
                    default: def,
                    value: def,
                },
            );
        }
        parameters.insert(
            "difficulty".into(),
            Parameter::Enum {
                options: vec!["safe".into(), "balanced".into(), "harsh".into()],
                default: "balanced".into(),
                value: "balanced".into(),
            },
        );
        parameters.insert(
            "reset_scenario".into(),
            Parameter::Button {
                hint: "Reset scenario using its immutable defaults".into(),
            },
        );
        Self {
            version: 1,
            parameters,
            history: Vec::new(),
        }
    }
    pub fn apply(
        &mut self,
        tick: u64,
        changes: BTreeMap<String, Value>,
    ) -> Result<(), ConfigError> {
        let mut candidate = self.parameters.clone();
        let next_version = self
            .version
            .checked_add(1)
            .ok_or_else(|| ConfigError::InvalidValue("version overflow".into()))?;
        for (key, value) in &changes {
            let p = candidate
                .get_mut(key)
                .ok_or_else(|| ConfigError::UnknownParameter(key.clone()))?;
            match p {
                Parameter::Number {
                    scale,
                    min,
                    max,
                    step,
                    default,
                    value: current,
                    ..
                } => {
                    if *scale <= 0
                        || *step <= 0
                        || *min > *max
                        || *default < *min
                        || *default > *max
                    {
                        return Err(ConfigError::InvalidValue(format!(
                            "malformed numeric definition: {key}"
                        )));
                    }
                    let n = value
                        .as_i64()
                        .ok_or_else(|| ConfigError::InvalidValue(key.clone()))?;
                    if n < *min
                        || n > *max
                        || (i128::from(n) - i128::from(*min)) % i128::from(*step) != 0
                    {
                        return Err(ConfigError::InvalidValue(key.clone()));
                    }
                    *current = n;
                }
                Parameter::Enum {
                    options,
                    value: current,
                    ..
                } => {
                    let s = value
                        .as_str()
                        .ok_or_else(|| ConfigError::InvalidValue(key.clone()))?;
                    if !options.iter().any(|o| o == s) {
                        return Err(ConfigError::InvalidValue(key.clone()));
                    }
                    *current = s.into();
                }
                Parameter::Button { .. } => return Err(ConfigError::InvalidValue(key.clone())),
            }
        }
        self.version = next_version;
        self.parameters = candidate;
        self.history.push(ConfigChange {
            version: self.version,
            tick,
            action: "parameters".into(),
            values: changes,
        });
        Ok(())
    }
    pub fn preset(&mut self, tick: u64, name: &str) -> Result<(), ConfigError> {
        let (tax, decay, days) = match name {
            "safe" => (50, 500, 5000),
            "balanced" => (100, 1000, 10000),
            "harsh" => (200, 1500, 20000),
            _ => return Err(ConfigError::UnknownPreset(name.into())),
        };
        let values = BTreeMap::from([
            ("tax_rate".into(), Value::from(tax)),
            ("need_decay".into(), Value::from(decay)),
            ("sentence_days".into(), Value::from(days)),
            ("difficulty".into(), Value::from(name)),
        ]);
        self.apply(tick, values.clone())?;
        if let Some(last) = self.history.last_mut() {
            last.action = format!("preset:{name}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn msg(id: &str, source: &str, seq: u64, property: &str, value: i32) -> Observation {
        Observation {
            schema_version: 1,
            message_id: id.into(),
            source: source.into(),
            source_sequence: seq,
            save: SaveIdentity {
                save_id: "s".into(),
                epoch: "e".into(),
            },
            tick: 4,
            subject: "npc".into(),
            property: property.into(),
            kind: ObservationKind::State,
            value: Value::from(value),
            provenance: "adapter:test".into(),
            expires_at_tick: Some(10),
        }
    }
    fn policy() -> WorldPolicy {
        WorldPolicy {
            source_priority: BTreeMap::from([("game".into(), 0), ("mod".into(), 1)]),
            protected_subjects: BTreeSet::from(["npc".into()]),
            ..WorldPolicy::default()
        }
    }
    #[test]
    fn source_priority_ties_and_input_order_are_deterministic() {
        let a = msg("a", "mod", 1, "health", 2);
        let b = msg("b", "game", 1, "health", 1);
        let mut x = ObservationResolver::for_save(a.save.clone());
        let mut y = x.clone();
        let mut p = policy();
        p.source_priority.insert("game".into(), 1);
        p.source_priority.insert("mod".into(), 1);
        let left = x.resolve(&[a.clone(), b.clone()], 4, &p).unwrap();
        let right = y.resolve(&[b, a], 4, &p).unwrap();
        assert_eq!(left, right);
        assert_eq!(left[0].observation.source, "game");
    }
    #[test]
    fn duplicate_deduplicates_and_reused_id_conflict_is_atomic() {
        let a = msg("a", "game", 1, "health", 2);
        let mut r = ObservationResolver::for_save(a.save.clone());
        assert_eq!(
            r.resolve(std::slice::from_ref(&a), 4, &policy())
                .unwrap()
                .len(),
            1
        );
        assert!(
            r.resolve(std::slice::from_ref(&a), 4, &policy())
                .unwrap()
                .is_empty()
        );
        let mut bad = a.clone();
        bad.value = Value::from(3);
        assert!(matches!(
            r.resolve(&[bad], 4, &policy()),
            Err(ResolveError::ConflictingMessageId(_))
        ));
    }
    #[test]
    fn expiry_save_and_schema_errors_do_not_mutate() {
        let a = msg("a", "game", 1, "health", 2);
        let mut r = ObservationResolver::for_save(a.save.clone());
        assert_eq!(
            r.resolve(std::slice::from_ref(&a), 11, &policy()),
            Err(ResolveError::Stale)
        );
        let mut bad = a.clone();
        bad.schema_version = 2;
        assert_eq!(
            r.resolve(&[bad], 0, &policy()),
            Err(ResolveError::Schema(2))
        );
        let mut wrong = a.clone();
        wrong.save.epoch = "old".into();
        assert_eq!(
            r.resolve(&[wrong], 4, &policy()),
            Err(ResolveError::WrongSave)
        );
        assert!(r.resolve(&[a], 4, &policy()).is_ok());
    }
    #[test]
    fn protected_effect_is_denied_but_authoritative_death_survives() {
        let mut policy = policy();
        policy.death_authority.insert(
            ObservationKey {
                subject: "npc".into(),
                property: "alive".into(),
            },
            BTreeSet::from(["game".into()]),
        );
        let request = EffectRequest {
            id: "x".into(),
            target: "npc".into(),
            effect: "kill".into(),
            native: true,
            requires_manual_balance: false,
        };
        assert_eq!(
            EffectPolicy {
                protected_subjects: policy.protected_subjects.clone(),
                ..Default::default()
            }
            .gate(&request)
            .disposition,
            EffectDisposition::Reject
        );
        let mut death = msg("d", "game", 1, "alive", 0);
        death.kind = ObservationKind::Death;
        death.value = Value::Bool(false);
        let mut state = ObservationResolver::for_save(death.save.clone());
        assert_eq!(
            state.resolve(&[death], 4, &policy).unwrap()[0]
                .observation
                .kind,
            ObservationKind::Death
        );
    }
    #[test]
    fn invalid_slider_and_preset_are_atomic_and_history_roundtrips() {
        let mut c = ConfigRegistry::reference();
        let before = c.clone();
        assert!(
            c.apply(1, BTreeMap::from([("tax_rate".into(), Value::from(9000))]))
                .is_err()
        );
        assert_eq!(c, before);
        assert!(c.preset(1, "unknown").is_err());
        assert_eq!(c, before);
        c.preset(7, "harsh").unwrap();
        assert_eq!(c.history[0].version, 2);
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(ConfigRegistry::from_json(&json).unwrap(), c);
        let mut malformed = serde_json::to_value(&c).unwrap();
        malformed["parameters"]["tax_rate"]["step"] = Value::from(0);
        assert!(ConfigRegistry::from_json(&malformed.to_string()).is_err());
    }

    #[test]
    fn integer_config_is_validated_and_overflow_does_not_mutate() {
        let mut c = ConfigRegistry::reference();
        assert_eq!(
            c.parameters["tax_rate"],
            Parameter::Number {
                scale: 1000,
                min: 0,
                max: 1000,
                step: 10,
                default: 100,
                value: 100
            }
        );
        let before = c.clone();
        assert!(
            c.apply(1, BTreeMap::from([("unknown".into(), Value::from(1))]))
                .is_err()
        );
        assert_eq!(c, before);
        c.version = u64::MAX;
        let overflow = c.clone();
        assert!(
            c.apply(1, BTreeMap::from([("tax_rate".into(), Value::from(200))]))
                .is_err()
        );
        assert_eq!(c, overflow);
    }

    #[test]
    fn death_requires_source_authorization_and_alive_false() {
        let mut p = policy();
        p.death_authority.insert(
            ObservationKey {
                subject: "npc".into(),
                property: "alive".into(),
            },
            BTreeSet::from(["game".into()]),
        );
        let mut r = ObservationResolver::for_save(SaveIdentity {
            save_id: "s".into(),
            epoch: "e".into(),
        });
        let mut death = msg("d", "mod", 1, "alive", 0);
        death.kind = ObservationKind::Death;
        death.value = Value::Bool(false);
        assert!(r.resolve(&[death], 4, &p).unwrap().is_empty());
    }

    #[test]
    fn winner_persists_across_batches_and_death_is_terminal() {
        let p = policy();
        let mut r = ObservationResolver::for_save(SaveIdentity {
            save_id: "s".into(),
            epoch: "e".into(),
        });
        let strong = msg("g1", "game", 1, "health", 10);
        r.resolve(&[strong], 4, &p).unwrap();
        let weak = msg("m1", "mod", 1, "health", 1);
        assert_eq!(
            r.resolve(&[weak], 4, &p).unwrap()[0].observation.source,
            "game"
        );
        let mut death = msg("g2", "game", 2, "alive", 0);
        death.kind = ObservationKind::Death;
        death.value = Value::Bool(false);
        let mut p = p;
        p.death_authority.insert(
            ObservationKey {
                subject: "npc".into(),
                property: "alive".into(),
            },
            BTreeSet::from(["game".into()]),
        );
        r.resolve(&[death], 4, &p).unwrap();
        let alive = msg("g3", "game", 3, "alive", 1);
        assert_eq!(
            r.resolve(&[alive], 4, &p).unwrap()[0].observation.kind,
            ObservationKind::Death
        );
        let snapshot = serde_json::to_string(&r).unwrap();
        let restored =
            ObservationResolver::from_json(&snapshot, r.save.clone().unwrap(), 4, &p).unwrap();
        assert_eq!(restored, r);
    }

    #[test]
    fn snapshot_ingress_rejects_forged_death_and_invalid_state() {
        let p = policy();
        let save = SaveIdentity {
            save_id: "s".into(),
            epoch: "e".into(),
        };
        let resolver = ObservationResolver::for_save(save.clone());
        let mut forged = serde_json::to_value(&resolver).unwrap();
        forged["terminal_deaths"] = serde_json::json!({"{\"subject\":\"npc\",\"property\":\"alive\"}": msg("x","mod",1,"alive",0)});
        assert!(ObservationResolver::from_json(&forged.to_string(), save.clone(), 4, &p).is_err());
        let mut wrong = serde_json::to_value(&resolver).unwrap();
        wrong["save"]["epoch"] = Value::from("other");
        assert!(ObservationResolver::from_json(&wrong.to_string(), save.clone(), 4, &p).is_err());
        let mut future = msg("f", "game", 1, "health", 3);
        future.tick = 5;
        let mut invalid = serde_json::to_value(&resolver).unwrap();
        invalid["messages"] = serde_json::json!({"f":future});
        assert!(ObservationResolver::from_json(&invalid.to_string(), save.clone(), 4, &p).is_err());
        let mut sequences = serde_json::to_value(&resolver).unwrap();
        sequences["source_sequences"] = serde_json::json!({"game":0});
        assert!(ObservationResolver::from_json(&sequences.to_string(), save, 4, &p).is_err());
    }
}
