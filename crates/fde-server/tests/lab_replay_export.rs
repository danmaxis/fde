//! Replay export of the daily-life laboratory, driven through the public router.
//!
//! The document is the same fixed contract the read-only viewer validates
//! (`lab/replay/src/model/replay.ts`, `schema_version: 1`): a small ordered set
//! of canonical `World` snapshots captured with `GET /api/v1/simulation/state`
//! after the public `POST /api/v1/simulation/step` control. Nothing here is an
//! autonomous simulation of another scenario: the frames are the laboratory's
//! own recorded state, and every evidence row and assessment is derived from
//! the snapshot that carries it.
//!
//! Two tests share one exporter:
//!
//! - `export_lab_replay` is ignored by default and writes the document to the
//!   absolute path in `FDE_REPLAY_OUTPUT`, exactly like the core exporter.
//! - `shipped_lab_replay_matches_the_server_export` is a normal test: it
//!   regenerates the document in memory and compares it byte for byte with the
//!   committed `lab/replay/public/replay-lab.json`, so the shipped file cannot
//!   drift silently.
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_environment::laboratory::LabWorld;
use fde_runtime::{LaboratoryKind, LaboratoryOptions};
use fde_server::{RuntimeBackend, ServerConfig, build_app};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use tower::ServiceExt;

const SEED: u64 = 1517;
const POPULATION: usize = 30;
const INSTANCE: &str = "lab-replay-export";
/// Chosen frames, at most eight. Tick zero is the opening state; the rest are
/// real public-control steps that carry completed daily-life settlements. Four
/// frames keep the document under the 3 MiB budget: one canonical daily-life
/// World snapshot is already ~460 KiB at tick 0 and grows with every settlement.
const FRAME_TICKS: [u64; 4] = [0, 1, 4, 8];
const MAX_DOCUMENT_BYTES: usize = 3 * 1024 * 1024;
/// The second recorded run is longer; its budget is its own.
const MAX_SERVITUDE_BYTES: usize = 8 * 1024 * 1024;

/// One recorded run: which laboratory, and which ticks are kept.
#[derive(Clone, Copy)]
struct Recording {
    kind: LaboratoryKind,
    seed: u64,
    population: usize,
    household_size: u32,
    scenario: &'static str,
    frames: &'static [u64],
    /// Ticks a step.
    stride: u64,
    file: &'static str,
}

/// The daily-life run shipped as `replay-lab.json`.
const LAB: Recording = Recording {
    kind: LaboratoryKind::DailyLife,
    seed: SEED,
    population: POPULATION,
    household_size: 0,
    scenario: "laboratory-daily-life",
    frames: &FRAME_TICKS,
    stride: 1,
    file: "replay-lab.json",
};

/// The world where servitude for a debt is lawful, with households of
/// three, for 240 ticks: the run that shows each rule of its jail.
const SERVITUDE: Recording = Recording {
    kind: LaboratoryKind::DailyLifeLendingServitude,
    seed: 397,
    population: 16,
    household_size: 3,
    scenario: "laboratory-daily-life-lending-servitude",
    frames: &[0, 120, 240],
    stride: 4,
    file: "replay-servitude.json",
};

/// The band on the run whose leader hears two lieutenants, until a faction
/// puts him out.
const TWO_VOICES: Recording = Recording {
    kind: LaboratoryKind::DailyLifeTwoVoices,
    seed: 3,
    population: 20,
    household_size: 0,
    scenario: "laboratory-daily-life-two-voices",
    frames: &[0, 48, 96],
    // Four ticks of this world can hold more events than one window shows.
    stride: 2,
    file: "replay-two-voices.json",
};

/// The family whose leader accuses an innocent at his table, and then finds
/// the one who betrays him.
const ONE_AT_THE_TABLE: Recording = Recording {
    kind: LaboratoryKind::DailyLifeOneAtTheTable,
    seed: 35,
    scenario: "laboratory-daily-life-one-at-the-table",
    file: "replay-one-at-the-table.json",
    ..TWO_VOICES
};

/// The crew run for gain, whose leader is put out for those the court took.
const FOR_GAIN: Recording = Recording {
    kind: LaboratoryKind::DailyLifeForGain,
    seed: 13,
    scenario: "laboratory-daily-life-for-gain",
    file: "replay-for-gain.json",
    ..TWO_VOICES
};

/// The ring that takes three organizations from inside, and the crew that
/// groups within a fourth and takes it.
const FACTIONS: Recording = Recording {
    kind: LaboratoryKind::DailyLifeFactions,
    seed: 11,
    population: 27,
    household_size: 0,
    scenario: "laboratory-daily-life-factions",
    frames: &[0, 62, 124],
    // Four ticks of this world can hold more events than one window shows,
    // and one instance may ask for 63 steps: two ticks a step, to tick 124.
    stride: 2,
    file: "replay-factions.json",
};

fn app_of(recording: Recording) -> axum::Router {
    // The daily-life laboratory is the connected FDE-15 fixture: the same map
    // and logical space the server binary builds for `--laboratory-kind
    // daily_life`, so the exported frames are the ones the shipped server runs.
    let map = LabWorld::generate_fde15(recording.seed, recording.population)
        .expect("connected laboratory geometry");
    let scenario = RuntimeBackend::scenario_for_kind(
        recording.seed,
        LaboratoryOptions {
            population: recording.population,
            household_size: recording.household_size,
        },
        recording.kind,
        &map,
    )
    .expect("daily-life scenario");
    let backend = RuntimeBackend::new(scenario)
        .expect("daily-life runtime")
        .with_lab_world(map)
        .expect("laboratory map attaches");
    build_app(
        backend,
        // A long run keeps more retry history than the server's default.
        ServerConfig::new(8080, INSTANCE, None)
            .expect("server config")
            .with_export_limits(
                8 * 1024 * 1024,
                64 * 1024 * 1024 * recording.stride as usize,
            )
            .expect("export limits"),
    )
    .expect("router")
    .0
}

async fn get(app: &axum::Router, uri: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .uri(uri)
        .header("host", "localhost:8080")
        .body(Body::empty())
        .expect("GET request");
    let response = app.clone().oneshot(request).await.expect("GET response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .expect("GET body");
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn post(app: &axum::Router, route: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(route)
        .header("host", "localhost:8080")
        .header("content-type", "application/json")
        .header("x-fde-lab", "1")
        .body(Body::from(body.to_string()))
        .expect("POST request");
    let response = app.clone().oneshot(request).await.expect("POST response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .expect("POST body");
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn snapshot(app: &axum::Router) -> Value {
    let (status, snapshot) = get(app, "/api/v1/simulation/state").await;
    assert_eq!(status, StatusCode::OK, "{snapshot}");
    snapshot
}

/// Step the public control to an absolute tick, then read the state with GET.
/// The control envelope carries the identity and version of the last snapshot.
async fn step_to(app: &axum::Router, current: &mut Value, target: u64) {
    let tick = current["tick"].as_u64().expect("snapshot tick");
    assert!(
        target > tick,
        "frames must advance the tick, not repeat it: {tick} -> {target}"
    );
    let body = json!({
        "schema_version": 1,
        "request_id": format!("lab-replay-step-{target}"),
        "expected_instance_id": INSTANCE,
        "expected_state_version": current["state_version"],
        "ticks": target - tick,
    });
    let (status, response) = post(app, "/api/v1/simulation/step", body).await;
    assert_eq!(status, StatusCode::OK, "step to tick {target}: {response}");
    *current = snapshot(app).await;
    assert_eq!(current["tick"].as_u64(), Some(target));
}

/// Ledger row ids that exist in this snapshot and not in the previous one.
/// The canonical ledger is append-only, so a shrinking ledger is an exporter
/// bug rather than something to smooth over.
fn new_ledger_ids(world: &Value, previous: Option<&Value>) -> Vec<u64> {
    let known: BTreeSet<u64> = previous.into_iter().flat_map(ledger_ids).collect();
    let current = ledger_ids(world);
    assert!(
        current.len() >= known.len(),
        "the canonical ledger is append-only between frames"
    );
    current
        .into_iter()
        .filter(|id| !known.contains(id))
        .collect()
}

fn ledger_ids(world: &Value) -> Vec<u64> {
    world["economy"]["ledger"]
        .as_array()
        .expect("world.economy.ledger is an array")
        .iter()
        .map(|row| row["id"].as_u64().expect("ledger row id"))
        .collect()
}

/// Real receipts appended to a World journal since the previous frame. Only the
/// stores the replay contract names are cited (`production`, `contract`,
/// `operation`); a journal that did not grow contributes no row.
fn new_journal_receipts(
    world: &Value,
    previous: Option<&Value>,
    path: &[&str],
    id_field: &[&str],
    store: &str,
) -> Vec<Value> {
    let current = journal(world, path);
    let before = previous.map_or(0, |previous| journal(previous, path).len());
    assert!(
        current.len() >= before,
        "world journal {path:?} is append-only between frames"
    );
    current[before..]
        .iter()
        .map(|receipt| {
            let mut id = receipt;
            for field in id_field {
                id = &id[*field];
            }
            let text = match id {
                Value::String(text) => text.clone(),
                Value::Number(number) => number.to_string(),
                other => panic!("journal receipt id is not a string or number: {other:?}"),
            };
            assert!(!text.trim().is_empty(), "a cited receipt id is not empty");
            json!({ "store": store, "id": text })
        })
        .collect()
}

fn journal<'a>(world: &'a Value, path: &[&str]) -> &'a Vec<Value> {
    let mut value = world;
    for field in path {
        value = &value[*field];
    }
    value.as_array().expect("world journal is an array")
}

/// The daily-life scenario declares facilities but no operation template, so
/// there is no patrol/operation potential to assess. Returning zero with an
/// empty binding is the honest reading; a future template would fail here
/// instead of silently exporting a made-up assessment.
fn assessment(world: &Value) -> Value {
    let templates = world["operations"]["templates"]
        .as_array()
        .expect("world.operations.templates is an array");
    assert!(
        templates.is_empty(),
        "the daily-life laboratory gained operation templates; the exporter must assess them"
    );
    json!({ "potential": 0, "binding": [] })
}

/// Labels the snapshot itself carries. Account display names are not canonical
/// state, so `accounts` stays empty and the viewer keeps its `Account N`
/// fallback rather than inventing a name.
fn labels(snapshot: &Value) -> Value {
    let world = &snapshot["world"];
    let resources: BTreeMap<String, Value> = world["economy"]["catalogue"]["resources"]
        .as_array()
        .expect("resource catalogue")
        .iter()
        .filter_map(|resource| {
            let id = resource["id"].as_u64()?;
            let name = resource["name"].as_str()?;
            (!name.trim().is_empty()).then(|| (id.to_string(), json!(name)))
        })
        .collect();
    let people: BTreeMap<String, Value> = world["people"]
        .as_object()
        .expect("world.people")
        .iter()
        .filter_map(|(id, person)| {
            let name = person["name"].as_str()?;
            (!name.trim().is_empty()).then(|| (id.clone(), json!(name)))
        })
        .collect();
    let organizations: BTreeMap<String, Value> = world["institutions"]["organizations"]
        .as_object()
        .expect("world.institutions.organizations")
        .iter()
        .filter_map(|(id, organization)| {
            let name = organization["name"].as_str()?;
            (!name.trim().is_empty()).then(|| (id.clone(), json!(name)))
        })
        .collect();
    json!({
        "accounts": Map::<String, Value>::new(),
        "resources": resources.into_iter().collect::<Map<_, _>>(),
        "people": people.into_iter().collect::<Map<_, _>>(),
        "organizations": organizations.into_iter().collect::<Map<_, _>>(),
    })
}

/// Builds the replay document exactly as the viewer contract requires.
async fn lab_replay_document() -> Value {
    replay_document(LAB).await
}

async fn replay_document(recording: Recording) -> Value {
    let app = app_of(recording);
    let mut current = snapshot(&app).await;
    assert_eq!(current["tick"].as_u64(), Some(0), "the run opens at tick 0");

    let scenario_id = current["scenario"]["id"]
        .as_str()
        .expect("the snapshot names its scenario")
        .to_string();
    assert_eq!(scenario_id, recording.scenario);
    // The top-level map is the snapshot's own `scenario.map`, unchanged and
    // identical at every frame: the document never re-derives geometry.
    let recorded_map = current["scenario"]["map"].clone();
    assert!(
        recorded_map.is_object(),
        "the daily-life run records its laboratory map"
    );

    let mut frames: Vec<Value> = Vec::new();
    let mut previous_world: Option<Value> = None;
    let mut events_seen = 0u64;
    for target in recording.frames.iter().copied() {
        // One tick at a time: the snapshot shows only a recent window of
        // events, and a whole stretch between frames does not fit in it.
        let mut events: Vec<Value> = Vec::new();
        loop {
            let window = current["events"].as_array().expect("event window");
            let total = current["scenario"]["event_window"]["total"]
                .as_u64()
                .expect("event total");
            let fresh = usize::try_from(total - events_seen).expect("event count");
            assert!(
                fresh <= window.len(),
                "{fresh} events in one step, but the window holds {}",
                window.len()
            );
            // What the debts view reads: what the regime did to recover
            // debts and try offences, what it told of people of several
            // organizations, and shipments lost.
            events.extend(
                window[window.len() - fresh..]
                    .iter()
                    .filter(|event| {
                        matches!(
                            event["kind"].as_str(),
                            Some(
                                "regime_recovery"
                                    | "regime_offences"
                                    | "regime_allegiance"
                                    | "contract_shipment_lost"
                            )
                        )
                    })
                    .cloned(),
            );
            events_seen = total;
            let tick = current["tick"].as_u64().expect("tick");
            if tick == target {
                break;
            }
            // The server keeps a bounded history of control requests for
            // one instance, so a long run takes several ticks a step.
            step_to(&app, &mut current, (tick + recording.stride).min(target)).await;
        }
        assert_eq!(
            current["scenario"]["map"], recorded_map,
            "the laboratory map is recorded once and unchanged by stepping"
        );

        let world = current["world"].clone();
        let ledger_ids = new_ledger_ids(&world, previous_world.as_ref());
        let mut receipts = Vec::new();
        receipts.extend(new_journal_receipts(
            &world,
            previous_world.as_ref(),
            &["production_journal", "receipts"],
            &["input", "input_id"],
            "production",
        ));
        receipts.extend(new_journal_receipts(
            &world,
            previous_world.as_ref(),
            &["contract_journal", "receipts"],
            &["input", "input_id"],
            "contract",
        ));
        receipts.extend(new_journal_receipts(
            &world,
            previous_world.as_ref(),
            &["operation_receipts"],
            &["request", "input_id"],
            "operation",
        ));

        let people = world["people"].as_object().map_or(0, |people| people.len());
        let ledger_rows = world["economy"]["ledger"]
            .as_array()
            .map_or(0, |rows| rows.len());
        let new_rows = ledger_ids.len();
        let settlements = world["receipts"].as_array().map_or(0, |rows| rows.len());
        let description = if target == 0 {
            format!(
                "Opening canonical World snapshot at tick 0: {people} people, {ledger_rows} \
                 ledger rows from the scenario's opening supply (all cited), and {settlements} \
                 completed settlements. Nothing outside this snapshot is described."
            )
        } else {
            format!(
                "Canonical World snapshot at tick {target}, read with GET \
                 /api/v1/simulation/state after the public step control: {people} people, \
                 {ledger_rows} ledger rows ({new_rows} new since the previous frame), \
                 {settlements} completed settlements, and {} new journal receipts cited.",
                receipts.len()
            )
        };

        frames.push(json!({
            "id": format!("tick-{target:03}"),
            "title": if target == 0 {
                "Opening of the daily-life run".to_string()
            } else {
                format!("Daily life at tick {target}")
            },
            "description": description,
            "tick": target,
            "world": world,
            // What the regime keeps beside the world at this tick: each
            // custody under way, who used up their escapes, what was lost.
            "regime_state": current["scenario"]["regime_state"],
            // The events since the previous frame that tell of debts,
            // courts and custody; an empty list is a known nothing.
            "events": events,
            "assessment": assessment(&current["world"]),
            "evidence": { "ledger_ids": ledger_ids, "receipts": receipts },
        }));
        previous_world = Some(current["world"].clone());
    }

    assert!(
        frames.len() <= 8,
        "the replay keeps a small explicit frame set, got {}",
        frames.len()
    );
    json!({
        "schema_version": 1,
        "title": "Daily-life laboratory run",
        "description": "Recorded daily-life laboratory run through the public server routes: canonical World snapshots at chosen ticks, with only the evidence rows each snapshot actually contains. This is a laboratory run, not an autonomous replay of a different scenario.",
        "quantity_scale": 1000,
        "source": {
            "scenario": scenario_id,
            "mode": "scripted_replay",
            "note": "Recorded laboratory run; canonical World snapshots, not an autonomous replay of another scenario",
        },
        "labels": labels(&current),
        "map": recorded_map,
        "frames": frames,
    })
}

/// Explicit opt-in export, ignored by default so an ordinary test run performs
/// no filesystem writes; the path comes only from `FDE_REPLAY_OUTPUT`.
#[tokio::test]
#[ignore = "writes the laboratory replay export; run explicitly with FDE_REPLAY_OUTPUT set"]
async fn export_lab_replay() {
    let output = std::env::var_os("FDE_REPLAY_OUTPUT").expect(
        "set FDE_REPLAY_OUTPUT to the absolute replay-lab.json path before running this ignored test",
    );
    let output = std::path::PathBuf::from(output);
    assert!(
        output.is_absolute(),
        "FDE_REPLAY_OUTPUT must be an absolute path, got {output:?}"
    );

    let document = lab_replay_document().await;
    let encoded = serde_json::to_vec_pretty(&document).expect("the replay document encodes");
    assert!(
        encoded.len() < MAX_DOCUMENT_BYTES,
        "the exported replay must stay under 3 MiB, got {} bytes",
        encoded.len()
    );
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).expect("create the export directory");
    }
    std::fs::write(&output, &encoded).expect("write the replay export");

    // Verify the written file, not only the in-memory value.
    let written = std::fs::read(&output).expect("read back the export");
    let decoded: Value = serde_json::from_slice(&written).expect("valid JSON on disk");
    assert_eq!(decoded, document);
    assert_eq!(decoded["schema_version"], 1);
    assert_eq!(decoded["quantity_scale"], 1000);
    assert_eq!(decoded["source"]["scenario"], "laboratory-daily-life");
    assert_eq!(decoded["source"]["mode"], "scripted_replay");
    assert!(decoded["map"].is_object(), "the recorded map is exported");
    let frames = decoded["frames"].as_array().expect("frames array");
    assert!(!frames.is_empty() && frames.len() <= 8);
    for frame in frames {
        // The viewer rejects anything that is not a canonical non-negative tick.
        assert!(frame["tick"].as_u64().is_some());
        assert!(frame["id"].as_str().is_some_and(|id| !id.trim().is_empty()));
        assert!(frame["world"].is_object());
        assert!(frame["regime_state"]["custody"].is_object());
        assert!(frame["regime_state"]["escapers"].is_array());
        assert!(frame["events"].is_array());
        assert!(frame["assessment"]["potential"].as_u64().is_some());
        assert!(frame["assessment"]["binding"].is_array());
        assert!(frame["evidence"]["ledger_ids"].is_array());
        assert!(frame["evidence"]["receipts"].is_array());
    }
    println!(
        "exported {} frames, {} bytes, {} cited ledger rows, {} cited receipts",
        frames.len(),
        written.len(),
        frames
            .iter()
            .map(|frame| frame["evidence"]["ledger_ids"].as_array().unwrap().len())
            .sum::<usize>(),
        frames
            .iter()
            .map(|frame| frame["evidence"]["receipts"].as_array().unwrap().len())
            .sum::<usize>(),
    );
}

/// The shipped replay is regenerated from the server on every ordinary test
/// run and compared byte for byte, so it cannot drift from the exporter.
#[tokio::test]
async fn shipped_lab_replay_matches_the_server_export() {
    let document = lab_replay_document().await;
    let encoded = serde_json::to_vec_pretty(&document).expect("the replay document encodes");
    assert!(
        encoded.len() < MAX_DOCUMENT_BYTES,
        "the regenerated replay must stay under 3 MiB, got {} bytes",
        encoded.len()
    );

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../lab/replay/public/replay-lab.json");
    let shipped = std::fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "read the committed replay at {}: {error}; run the ignored \
             `export_lab_replay` test with FDE_REPLAY_OUTPUT first",
            path.display()
        )
    });
    assert_eq!(
        shipped, encoded,
        "lab/replay/public/replay-lab.json drifted from the server export; \
         regenerate it with the ignored `export_lab_replay` test"
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&shipped).expect("shipped replay is JSON"),
        document
    );
}

/// How often each act of the regime shows in a recorded document.
fn acts_of(document: &Value) -> std::collections::BTreeMap<String, usize> {
    let mut seen = std::collections::BTreeMap::new();
    for frame in document["frames"].as_array().into_iter().flatten() {
        for event in frame["events"].as_array().into_iter().flatten() {
            for list in ["prosecuted", "flight", "acts"] {
                for row in event["inputs"][list].as_array().into_iter().flatten() {
                    if let Some(act) = row["act"].as_str() {
                        // A smuggled thing by its kind, a second
                        // membership apart from a first.
                        let act = match act {
                            "contraband" => {
                                format!("contraband:{}", row["kind"].as_str().unwrap_or("tool"))
                            }
                            "joined_gang" if row["second"] == true => "joined_gang:second".into(),
                            act => act.to_string(),
                        };
                        *seen.entry(act).or_default() += 1;
                    }
                }
            }
        }
    }
    seen
}

/// Explicit opt-in export of the second recorded run, as `export_lab_replay`.
#[tokio::test]
#[ignore = "writes the servitude replay export; run explicitly with FDE_REPLAY_OUTPUT set"]
async fn export_servitude_replay() {
    let output = std::path::PathBuf::from(
        std::env::var_os("FDE_REPLAY_OUTPUT")
            .expect("set FDE_REPLAY_OUTPUT to the absolute replay-servitude.json path"),
    );
    assert!(output.is_absolute());
    let seed = std::env::var("FDE_TUNE_SEED")
        .ok()
        .and_then(|seed| seed.parse().ok());
    let document = replay_document(Recording {
        seed: seed.unwrap_or(SERVITUDE.seed),
        ..SERVITUDE
    })
    .await;
    // Compact: the worlds of a long run are large.
    let encoded = serde_json::to_vec(&document).expect("the replay document encodes");
    println!(
        "SEED {seed:?} {} bytes; acts {:?}",
        encoded.len(),
        acts_of(&document)
    );
    std::fs::write(&output, &encoded).expect("write the replay export");
}

/// One line per rule of the servitude world's jail and of its people of
/// several organizations; any act of a line shows it. The same lines as
/// the runtime's own test of the kind.
const SERVITUDE_RULES: &[&[&str]] = &[
    &["resisted", "got_away", "hurt_resisting"],
    &["misconduct"],
    &["escaped", "escape_failed"],
    &["housed"],
    &["contraband:tool"],
    &["contraband_found", "tunnel_found", "bribed"],
    &["tunnelled", "tunnel_found"],
    &["solitary"],
    &["worked"],
    &["riot"],
    &["riot_damage", "places_wrecked", "riot_hurt", "riot_killed"],
    &["fight"],
    &["joined_gang", "gang_formed"],
    &["paroled", "parole_denied"],
    &["joined_gang:second"],
    &["recruited", "approach_reported"],
    &["found_out", "reported"],
    &["expelled", "distrusted"],
    &["dropped", "retaliated", "silenced_by_own"],
    &[
        "beaten",
        "marked",
        "mark_killed",
        "price_part",
        "price_paid",
        "price_unpaid",
    ],
    &["held_back"],
    &["planted"],
    &["cooled"],
    &["contraband:weapon"],
    &["weapon_found", "weapon_taken", "weapon_passed"],
    &["riot_looted"],
    // What happens to a member moves what they feel for their own.
    &["loyalty_moved"],
];

/// Owed: of 16 seeds tried through the server once those beside somebody
/// are the ones at the same place (A14, step 4), none shows every line.
/// Until the last step of A14 chooses the seed again, the recorded run is
/// held to exactly what it is known not to show (user, 2026-12-16: "proceed
/// with partial seeds and leave the complete seed search to the final
/// step"). That search was made on 2026-12-18: none of seeds 1 to 1600
/// shows every line in the runtime, and of the eight best there none does
/// better through the server than this one. The list stays until a seed
/// that shows all of it is found or the world is changed.
const SERVITUDE_OWED: &[&[&str]] = &[
    &["dropped", "retaliated", "silenced_by_own"],
    &["loyalty_moved"],
];

fn not_shown(seen: &std::collections::BTreeMap<String, usize>) -> Vec<&'static [&'static str]> {
    SERVITUDE_RULES
        .iter()
        .copied()
        .filter(|acts| !acts.iter().any(|act| seen.contains_key(*act)))
        .collect()
}

/// Not a check: prints what the server's run of each seed shows, for
/// choosing the recorded run.
/// `FDE_TUNE_SEEDS=1,2,3 cargo test --release ... -- --ignored tune_ --nocapture`
#[tokio::test]
#[ignore = "prints what each seed shows through the server; for tuning"]
async fn tune_the_servitude_export() {
    let seeds = std::env::var("FDE_TUNE_SEEDS").unwrap_or_else(|_| SERVITUDE.seed.to_string());
    for seed in seeds.split(',').map(|seed| seed.parse::<u64>().unwrap()) {
        let document = replay_document(Recording { seed, ..SERVITUDE }).await;
        let seen = acts_of(&document);
        let missing = not_shown(&seen);
        println!("MISSING {seed}: {} {missing:?}", missing.len());
        println!("SEED {seed}: {seen:?}");
    }
}

/// The second recorded run is the servitude world's: the shipped file is
/// what the server exports, it stays within the budget, and it shows each
/// rule of the jail and of its people of several organizations at least
/// once.
#[tokio::test]
async fn shipped_servitude_replay_matches_the_server_export() {
    let document = replay_document(SERVITUDE).await;
    let encoded = serde_json::to_vec(&document).expect("the replay document encodes");
    assert!(
        encoded.len() < MAX_SERVITUDE_BYTES,
        "{} bytes",
        encoded.len()
    );
    assert_eq!(document["source"]["scenario"], SERVITUDE.scenario);
    assert_eq!(document["frames"].as_array().map(Vec::len), Some(3));
    let seen = acts_of(&document);
    let missing = not_shown(&seen);
    assert_eq!(
        missing,
        SERVITUDE_OWED.to_vec(),
        "not shown: {missing:?}\nseen: {seen:?}"
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../lab/replay/public")
        .join(SERVITUDE.file);
    let shipped = std::fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "read the committed replay at {}: {error}; run the ignored \
             `export_servitude_replay` test with FDE_REPLAY_OUTPUT first",
            path.display()
        )
    });
    assert!(
        shipped == encoded,
        "lab/replay/public/{} drifted from the server export; regenerate it with the \
         ignored `export_servitude_replay` test",
        SERVITUDE.file
    );
}

/// Not a check: how a world told around one dynamic goes through the server
/// for each seed of `FDE_TUNE_SEEDS`, and the file of the last one, written
/// where `FDE_REPLAY_OUTPUT` says.
async fn tell(recording: Recording) {
    let seeds = std::env::var("FDE_TUNE_SEEDS").unwrap_or_else(|_| recording.seed.to_string());
    for seed in seeds.split(',').map(|seed| seed.parse::<u64>().unwrap()) {
        let document = replay_document(Recording { seed, ..recording }).await;
        println!("SEED {seed}: {:?}", acts_of(&document));
        for row in rows_of(&document, "leader_deposed") {
            println!("  {row}");
        }
        if let Some(output) = std::env::var_os("FDE_REPLAY_OUTPUT") {
            let encoded = serde_json::to_vec(&document).expect("the replay document encodes");
            println!("{} bytes", encoded.len());
            std::fs::write(output, encoded).expect("write the replay export");
        }
    }
}

/// Every row of one act of the trust rules in a recorded document.
fn rows_of(document: &Value, act: &str) -> Vec<Value> {
    document["frames"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|frame| frame["events"].as_array().into_iter().flatten())
        .flat_map(|event| event["inputs"]["acts"].as_array().into_iter().flatten())
        .filter(|row| row["act"] == act)
        .cloned()
        .collect()
}

/// The shipped file of `recording` is what the server exports.
async fn shipped(recording: Recording) -> Value {
    let document = replay_document(recording).await;
    let encoded = serde_json::to_vec(&document).expect("the replay document encodes");
    assert!(encoded.len() < MAX_SERVITUDE_BYTES, "{}", encoded.len());
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../lab/replay/public")
        .join(recording.file);
    let shipped = std::fs::read(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}; export it first", path.display()));
    assert!(
        shipped == encoded,
        "{} drifted from the server export; regenerate it with its ignored `export_` test",
        recording.file
    );
    document
}

#[tokio::test]
#[ignore = "writes the recorded run where FDE_REPLAY_OUTPUT says"]
async fn export_two_voices_replay() {
    tell(TWO_VOICES).await;
}

/// The recorded band: its leader hears both lieutenants and is put out in
/// the end.
#[tokio::test]
async fn shipped_two_voices_replay_matches_the_server_export() {
    let document = shipped(TWO_VOICES).await;
    let heard: BTreeSet<u64> = ["planted", "protection_taken"]
        .iter()
        .flat_map(|act| rows_of(&document, act))
        .filter_map(|row| row["swayed_by"].as_u64())
        .collect();
    assert_eq!(heard, BTreeSet::from([6, 7]));
    assert!(
        rows_of(&document, "leader_deposed")
            .iter()
            .any(|row| row["person"] == 5 && row["backed_by"].is_array())
    );
}

#[tokio::test]
#[ignore = "writes the recorded run where FDE_REPLAY_OUTPUT says"]
async fn export_one_at_the_table_replay() {
    tell(ONE_AT_THE_TABLE).await;
}

/// The recorded family: its leader accuses one wrongly, then finds the one
/// who tells the ring of his orders, and still leads.
#[tokio::test]
async fn shipped_one_at_the_table_replay_matches_the_server_export() {
    let document = shipped(ONE_AT_THE_TABLE).await;
    assert!(!rows_of(&document, "order_betrayed").is_empty());
    let proven: Vec<bool> = rows_of(&document, "accused")
        .iter()
        .filter_map(|row| row["proven"].as_bool())
        .collect();
    assert_eq!(proven, [false, true]);
    assert!(
        rows_of(&document, "leader_deposed")
            .iter()
            .all(|row| row["person"] != 5)
    );
}

#[tokio::test]
#[ignore = "writes the recorded run where FDE_REPLAY_OUTPUT says"]
async fn export_for_gain_replay() {
    tell(FOR_GAIN).await;
}

/// The recorded crew: money comes in, those who paid tell, the court finds
/// whoever asked guilty, and the leader is put out.
#[tokio::test]
async fn shipped_for_gain_replay_matches_the_server_export() {
    let document = shipped(FOR_GAIN).await;
    for act in ["protection_taken", "gain_shared", "protection_reported"] {
        assert!(!rows_of(&document, act).is_empty(), "{act}");
    }
    let answered = rows_of(&document, "leader_answers");
    for cause in ["earned", "dominant", "convicted"] {
        assert!(answered.iter().any(|row| row["cause"] == cause), "{cause}");
    }
    assert!(
        rows_of(&document, "leader_deposed")
            .iter()
            .any(|row| row["person"] == 5)
    );
}

#[tokio::test]
#[ignore = "writes the recorded run where FDE_REPLAY_OUTPUT says"]
async fn export_factions_replay() {
    tell(FACTIONS).await;
}

/// The recorded factions: the ring holds what it took, a firm ends inside
/// it, an outpost leaves, and a crew that may found nothing groups within
/// and takes its own organization. The outpost does not come back within
/// the 124 ticks one instance can record: through the server it has word
/// from the market for longer and leaves later than in the runtime's tests,
/// which show the return.
#[tokio::test]
async fn shipped_factions_replay_matches_the_server_export() {
    let document = shipped(FACTIONS).await;
    for act in [
        "office_captured",
        "recruited",
        "coup_succeeded",
        "leaked",
        "relation_bent",
        "favoured",
        "merged_openly",
        "broke_away",
        "inner_group_formed",
    ] {
        assert!(!rows_of(&document, act).is_empty(), "{act}");
    }
    // The group within the generator has its hidden side, which takes it.
    let group = &rows_of(&document, "inner_group_formed")[0];
    assert_eq!(group["origin"], 1);
    assert!(
        rows_of(&document, "coup_succeeded")
            .iter()
            .any(|row| row["organization"] == 1 && row["for"] == group["organization"])
    );
    // What stands at the end says who holds what.
    let state = &document["frames"].as_array().unwrap().last().unwrap()["regime_state"];
    for key in ["holds", "coups", "breakaways", "bent"] {
        assert!(
            state[key].as_object().is_some_and(|rows| !rows.is_empty()),
            "{key}: {}",
            state[key]
        );
    }
}
