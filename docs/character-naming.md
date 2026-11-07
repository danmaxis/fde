# Character and faction naming and synchronization

## Scope and ownership

Names are labels, not identities or social facts. A person is referenced by
`PersonId`, an organization by `OrganizationId`, scoped to a host save/epoch.
Two entities may share a name; a rename must not change either ID, contracts,
offices, membership, reputation, history, or account ownership.

`fde-host::naming` implements opt-in name resolution for **characters and
factions**. It is synchronous, deterministic and has no filesystem, clock,
network, game API, dependency on `fde-core`, or global random state. Naming
styles belong to the consuming scenario/adapter, consistent with FDE-11 and
FDE-15, not to universal domain rules.

Implemented here:

- Explicit native-name input, preserved exactly with source/reference.
- Configurable, versioned packs of weighted fragments and weighted forms.
- Separate character/faction kinds; no automatic setting or culture selection.
- Stable per-entity generation, save/epoch scoping and verifiable result DTOs.
- Six character and four faction example packs and a runnable sampler.
- A host-owned manifest example for the laboratory's 15 people and two factions.

**Not implemented:** an adapter transport, rename command, persistent name
registry, alias history, localization service, UI control, or synchronization
pipeline. Existing saved worlds are not renamed automatically. The laboratory
can opt into generated names at fixture creation when exporting a fresh replay.
The synchronization rules below are a consumer contract/design, not a claim
that a game was read or updated.

## Resolution and authority

`NameRequest` supplies the seed, namespace, typed subject, optional pack and
optional `NativeName`. The host chooses the source before calling the resolver:

1. A supplied native name wins over generation, even if no pack is supplied or
   the supplied pack is unavailable. It is not split, trimmed, transliterated,
   title-cased, translated, appended to, or silently replaced.
2. Supplied-but-invalid native text/provenance returns an error. Blank text,
   control characters, excessive length, or missing source/reference are not
   permission to generate an alternative.
3. Without native input, generation requires an explicit existing pack of the
   correct kind. A wrong-kind/unknown/missing pack is an error, not a fallback.

Native names may contain non-Latin scripts, diacritics, punctuation, mononyms,
multiple family names or significant spaces. Native display text is limited
to 1,024 Unicode scalar values; generated names to 256. These are bounded API
limits, not universal linguistic claims. Display text is **not HTML**: render
it as text and handle bidirectional text appropriately. No escaping, security
authentication or universal offensive-word detection is provided by generation.

`native: None` means **intentional generation selected by the host**, not
"the game failed to return a name." The caller must distinguish absent,
unknown, stale, unsupported and temporarily unavailable observations before
constructing this request. During an outage, retain the last confirmed label
and its freshness/provenance; do not manufacture a replacement.

The resolver trusts the source selected by its caller. A `source` string is
provenance, not proof that the caller is authorized by the game.

## Settings and coherent combinations

The built-in catalog is an authored starting point, not a census or a claim to
represent whole cultures:

| Pack | Kind | Style |
|---|---|---|
| `modern_anglophone` | Character | Small English-language given/family lists |
| `modern_lusophone` | Character | Portuguese-language examples; simplified given/family form |
| `modern_japanese_romanized` | Character | Simplified romanization, consistently family-first; no kanji/long-vowel model |
| `grounded_fictional` | Character | Restrained invented given names and landscape surnames |
| `high_fantasy` | Character | Lyrical invented names and evocative surnames |
| `wasteland` | Character | Ordinary names, with a quoted-alias form weighted 1 against 4 ordinary forms |
| `modern_factions` | Faction | Contemporary civic/institutional labels |
| `grounded_factions` | Faction | Low-fantasy craft/civic and emblematic labels |
| `fantasy_factions` | Faction | High-fantasy institutions and emblems |
| `wasteland_factions` | Faction | Salvage-era communities and emblems |

A world can preserve all native NPC names, use one generated character pack
for new settlers and another for newcomers, and select an independent faction
pack. The scenario must supply that mapping explicitly. A naming tradition
must not be inferred from faction membership, morality, gender, rank, species
or geography. Faction names containing "Council", "Guild" or a place name
do not establish governance, actual territory, facilities or capabilities.

Each lexicon entry has a positive integer weight; each form also has a
positive integer weight. Parts are literal text or references to lexicons.
For example, a fictional given name can join a curated consonant-ending
start with a vowel-leading ending, while a family-first name reverses the
explicit form order. No trained model, online service or scraped name corpus
is needed. Weights are designer choices, **not population statistics**.

Use custom packs for mononyms, multiple surnames, other scripts, regional
forms and titles. Model genealogy explicitly if required: this implementation
does not infer family relationships or surname inheritance. Repeated lexicon
references are independent draws, not reusable template variables. Keep
grammatically incompatible categories in separate forms rather than relying
on arbitrary token combinations to agree.

Authored packs avoid deliberate offensive vocabulary, but cannot guarantee
that every combination is harmless in every language or unique across real
people, fiction and trademarks. Review samples with the target audience.
Extend narrow lists when simulating large populations; never use a display
name as a unique key. A UI can disambiguate duplicates with an ID separately
without changing the stored name or inventing numeric surname suffixes.

## Determinism, persistence and versioning

Algorithm version 1 uses canonical typed JSON input, FNV-1a byte hashing,
SplitMix64 and integer weighted draws with rejection sampling. It does not
use `DefaultHasher`, system entropy, floats, clock time or request order.
The key includes algorithm version, world seed, namespace, typed subject,
selected pack ID and a content checksum of that pack. Generating another
entity first or changing an unrelated pack does not alter this entity's name.

Preserve **the exact config artifact, request and `ResolvedName`** in the
host save. The result records its namespace, typed subject, display and origin.
Generated origin also records algorithm/config/pack revisions, pack checksum,
seed and chosen form index. Reproduce and compare using `verify` on ingress.

`NamingConfig`, `NameRequest` and `ResolvedName` are serialization DTOs:
deserializing alone does not validate their semantic relationships. Construct
the generator with `new`/`from_json` and verify saved results against their
saved requests. Do not deserialize a result and call it trusted history.

Pack checksum is a consistency checksum, **not authentication**. Coherent
replacement of the config, request and result cannot be detected as an attack
by this module. Revisions must be changed deliberately when content changes;
the checksum still distinguishes changed pack content with an unchanged
revision. Description, weights, forms and entry order are pack content.

Do not regenerate existing entities with the latest bundled pack on every
load. An update can change names even when entity IDs and seeds stay fixed.
Pin the old artifact for old saves, or perform an explicit audited rename
migration. Future changes to hashing, serialization/key encoding or sampling
require a new algorithm version and an explicit compatibility plan.

## Proposed synchronization lifecycle

| Input/change | Consumer behavior |
|---|---|
| Native entity first observed | Map the native stable reference to its canonical ID; preserve confirmed native label |
| New host-created entity | Resolve once under explicit scenario policy; save request/config/result |
| Game confirms a native rename | Update the label for the same ID; record old/new label, source, sequence and tick |
| Repeated rename observation | Deduplicate using the observation/command ID, not the display text |
| Stale or out-of-order rename | Apply the adapter's established authority/sequence policy; never last-arrival-wins implicitly |
| Native name temporarily unavailable | Retain last confirmed name, flag freshness; do not call generation as fallback |
| Host proposes changing a native name | Treat as a projection request; update confirmed state only after native acknowledgement |
| Generated entity gains native representation | Explicitly link identities and reconcile authority; never match entities by name |
| Native reference reused after save reset | Scope by save/epoch so the old entity is not silently rebound |
| Alias/title acquired or removed | Store separately with its own scope/history; do not overwrite identity or infer social facts |

The optional quoted alias in `wasteland` is a **static naming style only**,
not an implemented alias lifecycle or evidence of deeds/reputation. Rename
history and authority decisions belong in the existing host/adapter contract,
not in a second social simulator hidden inside a name generator.

## Other named systems

Locations/facilities may eventually use thematic generation. Offices/ranks
should normally use scenario-supplied titles. Resources, goods, capabilities
and recipes require explicit catalog labels; contracts, cases and events
need summaries derived from their actual content, not randomly invented facts.
Scenarios and presets retain author-supplied names.

A future shared label model can separate stable ID, display label, aliases,
localization and provenance for those systems. This change deliberately adds
no new canonical fields or migrations to their core records.

## Running and integrating

Run the sampler with `cargo run -p fde-host --example names`; it prints five
names per pack and one unchanged imported name. Run checks with
`cargo test -p fde-host`.

```rust
use fde_host::naming::{NameGenerator, NameRequest, NameSubject};
use fde_types::PersonId;

let generator = NameGenerator::built_in().unwrap();
let request = NameRequest {
    world_seed: 42011,
    namespace: "my-save/epoch-1".into(),
    subject: NameSubject::Character(PersonId(42)),
    pack: Some("grounded_fictional".into()),
    native: None, // intentional host-generated identity, not a failed game read
};
let label = generator.resolve(&request).unwrap();
generator.verify(&request, &label).unwrap();
// Save generator.config(), request and label together.
// Apply label.display to scenario creation explicitly; this resolver mutates no World.
```

For factions use `NameSubject::Faction(OrganizationId(...))` and a faction
pack. For native names supply `NativeName { display, source, reference }`;
no generated pack is required.

### Laboratory replay integration

`cargo run -p fde-host --example lab_names` emits a JSON manifest containing
the exact configuration and 17 verified requests/results, plus explicit
scenario role labels. Its role-specific faction packs produce watch and
fuelworks labels; these words do not establish new domain facts. Characters
use the grounded fictional pack. Seed is 42011 and namespace is
`fde-lab-production-wages/epoch-1`.

The opt-in scenario exporter accepts `FDE_REPLAY_NAMES` as an absolute path
to this manifest. Naming is applied before creating World/receipts, not
painted over already-recorded canonical snapshots. The complete manifest is
retained in replay metadata. The viewer's labels combine name and scenario
role; raw World names contain only the name. Default headless scenario tests
keep their original fixtures and perform no naming-file I/O.

The core test harness consumes this artifact as **trusted fixture labels**;
it validates scenario/identity/coverage and label structure, not host naming
provenance. Host generation and receipt verification remain in `fde-host`.
There is no new core dependency on host code or a naming algorithm.

```sh
cargo run -p fde-host --example lab_names > /tmp/opencode/fde-lab-names.json
FDE_REPLAY_NAMES=/tmp/opencode/fde-lab-names.json \
FDE_REPLAY_OUTPUT="$PWD/lab/replay/public/replay.json" \
  cargo test -p fde-core --test world_production_wages_scenario \
  export_scripted_replay -- --ignored --exact
npm --prefix lab/replay run build
```

Run these from the repository root. A deliberate naming-pack update requires
an explicit new export, not silent renaming during browser navigation.

## Online orientation and design choices

Sources consulted for orientation, not copied corpora or empirical calibration:

- [W3C: Personal names around the world](https://www.w3.org/International/questions/qa-personal-names)
  explains mononyms, name ordering, multiple family names, patronymics and
  variation in inheritance. It motivates preserving complete native display
  names and avoiding a universal first/last parser; these packs are not a
  complete implementation of the described cultures.
- [Red Blob Games: Phoneme modification for procedural name generation](https://www.redblobgames.com/x/1645-phoneme-namegen/)
  explores pronunciation-based generation and the limitations of uncontrolled
  learned output. Its conclusion favors designer control when generation is
  the goal. Here the implementation uses small explicit grammars and curated
  fragments instead of a neural model.
- [Red Blob Games: Procedurally modifying spelling](https://www.redblobgames.com/x/1822-modifying-spelling/)
  illustrates why spelling substitution and pronunciation are not equivalent.
  Our fragments impose simple orthographic join constraints, not a phonological
  model or a guarantee of pronounceability for every reader.

The pack data is authored for this implementation. No external dataset,
dictionary, pretrained model or runtime API is included.
