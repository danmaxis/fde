//! Opt-in, deterministic labels for host-created characters and factions.
//! Native labels take precedence; labels never create or identify domain entities.

use std::collections::{BTreeMap, BTreeSet};

use fde_types::{OrganizationId, PersonId};
use serde::{Deserialize, Serialize};

pub const ALGORITHM_VERSION: u32 = 1;
const MAX_NAME_CHARS: usize = 256;
const MAX_CONFIG_BYTES: usize = 1_048_576;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameKind {
    Character,
    Faction,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameSubject {
    Character(PersonId),
    Faction(OrganizationId),
}

impl NameSubject {
    fn kind(self) -> NameKind {
        match self {
            Self::Character(_) => NameKind::Character,
            Self::Faction(_) => NameKind::Faction,
        }
    }
}

/// Configuration DTO. Validate using `NameGenerator::new` before use.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamingConfig {
    pub schema_version: u32,
    pub revision: String,
    pub packs: BTreeMap<String, NamePack>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamePack {
    pub kind: NameKind,
    pub revision: u32,
    pub description: String,
    pub lexicons: BTreeMap<String, Vec<WeightedText>>,
    pub forms: Vec<NameForm>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeightedText {
    pub text: String,
    pub weight: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NameForm {
    pub weight: u32,
    pub parts: Vec<NamePart>,
}

/// Explicit fragments, not a first/last-name parser or an unrestricted template language.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NamePart {
    Literal { text: String },
    Choice { lexicon: String },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeName {
    pub display: String,
    pub source: String,
    pub reference: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NameRequest {
    pub world_seed: u64,
    /// Stable host-selected save/epoch scope, never a display name.
    pub namespace: String,
    pub subject: NameSubject,
    /// No default setting or culture is silently inferred.
    pub pack: Option<String>,
    /// `None` means the caller explicitly requests generation, not a failed read.
    pub native: Option<NativeName>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NameOrigin {
    Native {
        source: String,
        reference: String,
    },
    Generated {
        algorithm_version: u32,
        config_revision: String,
        pack: String,
        pack_revision: u32,
        /// Stable content checksum, not an authentication signature.
        pack_fingerprint: String,
        world_seed: u64,
        form_index: usize,
    },
}

/// Persistence DTO; use `verify` against the saved request and configuration on ingress.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedName {
    pub namespace: String,
    pub subject: NameSubject,
    pub display: String,
    pub origin: NameOrigin,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NamingError {
    InvalidConfig(String),
    InvalidRequest(String),
    UnknownPack(String),
    WrongKind,
    ReceiptMismatch,
}

/// Immutable after validation, with no global RNG, I/O, environment or clock.
#[derive(Clone, Debug)]
pub struct NameGenerator {
    config: NamingConfig,
    fingerprints: BTreeMap<String, u64>,
}

impl NameGenerator {
    /// Small, authored examples; adapters may supply their own complete packs.
    pub fn built_in() -> Result<Self, NamingError> {
        Self::from_json(include_str!("naming_presets.json"))
    }

    /// Save this exact artifact alongside requests/results for reproducibility.
    pub fn config(&self) -> &NamingConfig {
        &self.config
    }

    pub fn from_json(json: &str) -> Result<Self, NamingError> {
        if json.len() > MAX_CONFIG_BYTES {
            return Err(NamingError::InvalidConfig(
                "configuration exceeds 1 MiB".into(),
            ));
        }
        let config = serde_json::from_str(json)
            .map_err(|error| NamingError::InvalidConfig(error.to_string()))?;
        Self::new(config)
    }

    pub fn new(config: NamingConfig) -> Result<Self, NamingError> {
        if config.schema_version != 1 || !plain(&config.revision, 128) {
            return invalid("unsupported schema or invalid configuration revision");
        }
        if config.packs.is_empty() || config.packs.len() > 64 {
            return invalid("expected 1..=64 naming packs");
        }
        let mut fingerprints = BTreeMap::new();
        for (id, pack) in &config.packs {
            if !plain(id, 128) || pack.revision == 0 || !plain(&pack.description, 1024) {
                return invalid("invalid pack identity, revision or description");
            }
            validate_pack(pack)?;
            // BTreeMap order, enum tags and integer encoding are part of v1.
            let bytes = serde_json::to_vec(pack)
                .map_err(|error| NamingError::InvalidConfig(error.to_string()))?;
            fingerprints.insert(id.clone(), checksum(&bytes));
        }
        Ok(Self {
            config,
            fingerprints,
        })
    }

    pub fn resolve(&self, request: &NameRequest) -> Result<ResolvedName, NamingError> {
        if !plain(&request.namespace, 256) {
            return Err(NamingError::InvalidRequest(
                "invalid save/epoch namespace".into(),
            ));
        }
        if let Some(native) = &request.native {
            // Validate without trimming, transliterating or splitting the name.
            // A supplied-but-invalid label is not permission to invent a new one.
            if !safe(&native.display, 1024)
                || native.display.trim().is_empty()
                || !plain(&native.source, 128)
                || !plain(&native.reference, 256)
            {
                return Err(NamingError::InvalidRequest(
                    "invalid native name or provenance".into(),
                ));
            }
            return Ok(ResolvedName {
                namespace: request.namespace.clone(),
                subject: request.subject,
                display: native.display.clone(),
                origin: NameOrigin::Native {
                    source: native.source.clone(),
                    reference: native.reference.clone(),
                },
            });
        }
        let id = request.pack.as_ref().ok_or_else(|| {
            NamingError::InvalidRequest("generation requires an explicit naming pack".into())
        })?;
        let pack = self
            .config
            .packs
            .get(id)
            .ok_or_else(|| NamingError::UnknownPack(id.clone()))?;
        if pack.kind != request.subject.kind() {
            return Err(NamingError::WrongKind);
        }
        let fingerprint = self.fingerprints[id];
        let key = serde_json::to_vec(&(
            "fde-naming",
            ALGORITHM_VERSION,
            request.world_seed,
            &request.namespace,
            request.subject,
            id,
            fingerprint,
        ))
        .map_err(|error| NamingError::InvalidRequest(error.to_string()))?;
        let mut rng = Stream(checksum(&key));
        let form_index = choose(&mut rng, pack.forms.iter().map(|form| form.weight));
        let mut display = String::new();
        for part in &pack.forms[form_index].parts {
            match part {
                NamePart::Literal { text } => display.push_str(text),
                NamePart::Choice { lexicon } => {
                    let entries = &pack.lexicons[lexicon];
                    let index = choose(&mut rng, entries.iter().map(|entry| entry.weight));
                    display.push_str(&entries[index].text);
                }
            }
        }
        Ok(ResolvedName {
            namespace: request.namespace.clone(),
            subject: request.subject,
            display,
            origin: NameOrigin::Generated {
                algorithm_version: ALGORITHM_VERSION,
                config_revision: self.config.revision.clone(),
                pack: id.clone(),
                pack_revision: pack.revision,
                pack_fingerprint: format!("{fingerprint:016x}"),
                world_seed: request.world_seed,
                form_index,
            },
        })
    }

    pub fn verify(&self, request: &NameRequest, saved: &ResolvedName) -> Result<(), NamingError> {
        if self.resolve(request)? != *saved {
            return Err(NamingError::ReceiptMismatch);
        }
        Ok(())
    }
}

fn invalid<T>(message: &str) -> Result<T, NamingError> {
    Err(NamingError::InvalidConfig(message.into()))
}

fn safe(text: &str, max: usize) -> bool {
    !text.is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control)
}

fn plain(text: &str, max: usize) -> bool {
    safe(text, max) && text.trim() == text && !text.trim().is_empty()
}

fn validate_pack(pack: &NamePack) -> Result<(), NamingError> {
    if pack.forms.is_empty() || pack.forms.len() > 64 || pack.lexicons.len() > 64 {
        return invalid("invalid form or lexicon count");
    }
    for (id, entries) in &pack.lexicons {
        if !plain(id, 128) || entries.is_empty() || entries.len() > 4096 {
            return invalid("invalid lexicon identity or size");
        }
        let mut seen = BTreeSet::new();
        for entry in entries {
            if entry.weight == 0 || !plain(&entry.text, 64) || !seen.insert(&entry.text) {
                return invalid("invalid, zero-weight or duplicate lexicon entry");
            }
        }
    }
    let mut used = BTreeSet::new();
    for form in &pack.forms {
        if form.weight == 0 || form.parts.is_empty() || form.parts.len() > 16 {
            return invalid("invalid form weight or part count");
        }
        let mut max_chars = 0;
        for (index, part) in form.parts.iter().enumerate() {
            let length = match part {
                NamePart::Literal { text } => {
                    if !safe(text, 64)
                        || (index == 0 && text.trim_start() != text)
                        || (index + 1 == form.parts.len() && text.trim_end() != text)
                    {
                        return invalid("invalid literal or whitespace at name boundary");
                    }
                    text.chars().count()
                }
                NamePart::Choice { lexicon } => {
                    let entries = pack.lexicons.get(lexicon).ok_or_else(|| {
                        NamingError::InvalidConfig(format!("unknown lexicon {lexicon}"))
                    })?;
                    used.insert(lexicon);
                    entries
                        .iter()
                        .map(|entry| entry.text.chars().count())
                        .max()
                        .unwrap_or(0)
                }
            };
            max_chars += length;
        }
        if max_chars > MAX_NAME_CHARS {
            return invalid("a generated name could exceed 256 characters");
        }
    }
    if used.len() != pack.lexicons.len() {
        return invalid("unused lexicon (possible template typo)");
    }
    Ok(())
}

// FNV-1a defines stable byte hashing; never use Rust's unspecified DefaultHasher
// or a platform-sized seed. This checksum is consistency evidence, not security.
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}

// SplitMix64's fixed constants and wrapping arithmetic are part of algorithm v1.
struct Stream(u64);

impl Stream {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
        value ^ (value >> 31)
    }
}

fn choose(rng: &mut Stream, weights: impl Iterator<Item = u32> + Clone) -> usize {
    // Validated list sizes and u32 weights bound the sum below 2^44.
    let total: u64 = weights.clone().map(u64::from).sum();
    let threshold = total.wrapping_neg() % total;
    let mut draw = rng.next();
    while draw < threshold {
        draw = rng.next();
    }
    let mut target = draw % total;
    for (index, weight) in weights.enumerate() {
        if target < u64::from(weight) {
            return index;
        }
        target -= u64::from(weight);
    }
    unreachable!("validated nonempty positive weighted list")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_one_hash_and_stream_have_fixed_reference_vectors() {
        assert_eq!(checksum(b"hello"), 0xa430d84680aabd0b);
        let mut stream = Stream(0);
        assert_eq!(stream.next(), 0xe220a8397b1dcdaf);
        assert_eq!(stream.next(), 0x6e789e6aa1b965f4);
        assert_eq!(stream.next(), 0x06c45d188009454f);
    }
}
