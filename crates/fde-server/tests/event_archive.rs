//! The host archive of sealed event segments: disk storage with an in-memory
//! index, a byte budget that drops the oldest first and says so, and one set
//! of files per epoch.
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_runtime::{Retention, Scenario};
use fde_server::{ArchiveConfig, Control, LabBackend, RuntimeBackend, ServerConfig, build_app};
use serde_json::Value;
use std::path::{Path, PathBuf};
use tower::ServiceExt;

const RETENTION: Retention = Retention {
    seal_every_ticks: 8,
    keep_ticks: 4,
    fold_world: false,
};

/// A fresh directory under the build's own temp directory.
fn directory(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("event-archive-{name}"));
    if path.exists() {
        std::fs::remove_dir_all(&path).unwrap();
    }
    path
}

fn backend(config: Option<ArchiveConfig>) -> RuntimeBackend {
    let mut scenario = Scenario::laboratory(42011).unwrap();
    scenario.config.retention = Some(RETENTION);
    let backend = RuntimeBackend::new(scenario).unwrap();
    match config {
        Some(config) => backend.with_event_archive(config).unwrap(),
        None => backend,
    }
}

/// The same run without retention: every event stays in the runtime, so its
/// answers do not pass through the archive at all.
fn unsealed(ticks: u64) -> RuntimeBackend {
    let mut backend = RuntimeBackend::new(Scenario::laboratory(42011).unwrap()).unwrap();
    backend
        .apply_control(Control::Step {
            ticks: u32::try_from(ticks).unwrap(),
        })
        .unwrap();
    backend
}

fn stepped(config: Option<ArchiveConfig>, ticks: u64) -> RuntimeBackend {
    let mut backend = backend(config);
    let mut done = 0;
    while done < ticks {
        let batch = (ticks - done).min(64);
        backend
            .apply_control(Control::Step {
                ticks: u32::try_from(batch).unwrap(),
            })
            .unwrap();
        done += batch;
    }
    backend
}

fn parts(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn disk_bytes(directory: &Path) -> u64 {
    std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().metadata().unwrap().len())
        .sum()
}

async fn get(app: &axum::Router, uri: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .uri(uri)
        .header("host", "localhost:8080")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn app(backend: RuntimeBackend) -> axum::Router {
    build_app(
        backend,
        ServerConfig::new(8080, "archive-test", None).unwrap(),
    )
    .unwrap()
    .0
}

/// Every event the route holds, oldest first, read page by page.
async fn all_events(app: &axum::Router) -> Vec<Value> {
    let mut events: Vec<Value> = Vec::new();
    let mut after: Option<u64> = None;
    loop {
        let uri = match after {
            Some(after) => format!("/api/v1/events?limit=256&after={after}"),
            None => "/api/v1/events?limit=256".to_owned(),
        };
        let (status, page) = get(app, &uri).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        events.extend(page["events"].as_array().unwrap().iter().cloned());
        match page["next_after"].as_u64() {
            Some(next) => after = Some(next),
            None => return events,
        }
    }
}

#[tokio::test]
async fn a_disk_archive_answers_what_a_memory_archive_answers() {
    let dir = directory("same-answers");
    let memory = stepped(None, 60);
    let disk = stepped(
        Some(ArchiveConfig {
            directory: Some(dir.clone()),
            max_bytes: 1 << 30,
        }),
        60,
    );
    let segments = memory.event_archive().segments().len();
    assert!(segments >= 6, "{segments}");
    assert_eq!(disk.event_archive().segments().len(), segments);
    // The index is in memory; the events are not.
    assert_eq!(disk.event_archive().segments_in_memory(), 0);
    assert_eq!(memory.event_archive().segments_in_memory(), segments);
    assert_eq!(disk.event_archive().storage(), "disk");
    assert_eq!(memory.event_archive().storage(), "memory");
    assert_eq!(parts(&dir), vec!["epoch-000001-part-000001.jsonl"]);
    assert_eq!(disk.event_archive().held_bytes(), disk_bytes(&dir));

    let (plain, memory, disk) = (app(unsealed(60)), app(memory), app(disk));
    let expected = all_events(&plain).await;
    assert_eq!(all_events(&memory).await, expected);
    assert_eq!(all_events(&disk).await, expected);
    for query in [
        "limit=7",
        "before=200&limit=9",
        "after=37&before=180&limit=50",
        "from_tick=9&to_tick=30&limit=256",
        "actor=1&limit=256",
        "rule=people.needs.v1&limit=20",
        "from_tick=17&to_tick=17",
        // A bounded page still reports that newer events exist beyond it.
        "after=10&before=40&limit=256",
        "before=40&limit=5",
    ] {
        let (_, mut left) = get(&plain, &format!("/api/v1/events?{query}")).await;
        left.as_object_mut().unwrap().remove("archive");
        assert!(left["total_matching"].as_u64().unwrap() > 0, "{query}");
        for other in [&memory, &disk] {
            let (_, mut right) = get(other, &format!("/api/v1/events?{query}")).await;
            right.as_object_mut().unwrap().remove("archive");
            assert_eq!(left, right, "{query}");
        }
    }
    let (_, bounded) = get(&disk, "/api/v1/events?after=10&before=40&limit=256").await;
    assert_eq!(bounded["next_after"], 39);
    let last = expected.last().unwrap()["id"].as_u64().unwrap();
    for id in [0, 3, 100, last / 2, last] {
        let (left_status, mut left) = get(&plain, &format!("/api/v1/events/{id}/causes")).await;
        assert_eq!(left_status, StatusCode::OK, "{id}: {left}");
        left.as_object_mut().unwrap().remove("archive");
        for other in [&memory, &disk] {
            let (right_status, mut right) =
                get(other, &format!("/api/v1/events/{id}/causes")).await;
            assert_eq!(right_status, StatusCode::OK, "{id}: {right}");
            right.as_object_mut().unwrap().remove("archive");
            assert_eq!(left, right, "{id}");
        }
    }
    let (_, page) = get(&disk, "/api/v1/events?limit=1").await;
    assert_eq!(page["archive"]["storage"], "disk");
    assert_eq!(page["archive"]["max_bytes"], 1u64 << 30);
    assert_eq!(page["archive"]["held_from"], 0);
    assert_eq!(page["archive"]["no_longer_held"], Value::Null);
    assert_eq!(page["archive"]["degraded"], false);
}

#[tokio::test]
async fn a_budget_drops_the_oldest_first_and_says_what_it_dropped() {
    let unbounded = stepped(None, 96);
    let everything = unbounded.event_archive().held_bytes();
    let sealed = unbounded.event_archive().sealed_events();
    let full = all_events(&app(unbounded)).await;
    for dir in [None, Some(directory("budget"))] {
        let budget = everything / 2;
        let bounded = stepped(
            Some(ArchiveConfig {
                directory: dir.clone(),
                max_bytes: budget,
            }),
            96,
        );
        let archive = bounded.event_archive();
        assert!(archive.held_bytes() <= budget, "{dir:?}");
        if let Some(dir) = &dir {
            assert!(disk_bytes(dir) <= budget);
            assert_eq!(archive.segments_in_memory(), 0);
        }
        let dropped = archive.dropped().expect("something was dropped").clone();
        assert!(dropped.events > 0 && dropped.events < sealed, "{dir:?}");
        assert_eq!(archive.held_from(), dropped.events);
        assert_eq!(archive.sealed_events(), sealed);
        let app = app(bounded);
        // What is still held is exactly the tail of the full log.
        let held = all_events(&app).await;
        assert_eq!(
            held,
            full[usize::try_from(dropped.events).unwrap()..],
            "{dir:?}"
        );
        let (_, page) = get(&app, "/api/v1/events?limit=1").await;
        assert_eq!(page["archive"]["held_from"], dropped.events);
        assert_eq!(page["archive"]["no_longer_held"]["events"], dropped.events);
        assert_eq!(
            page["archive"]["no_longer_held"]["digest"],
            dropped.digest.as_str()
        );
        assert_eq!(
            page["archive"]["no_longer_held"]["through_tick"],
            dropped.through_tick
        );
        // Sealed and dropped is not the same answer as never recorded.
        let (status, body) = get(&app, "/api/v1/events/0/causes").await;
        assert_eq!(status, StatusCode::GONE, "{body}");
        assert_eq!(body["error"]["code"], "EVENT_NO_LONGER_HELD");
        let (status, body) = get(
            &app,
            &format!("/api/v1/events/{}/causes", dropped.events - 1),
        )
        .await;
        assert_eq!(status, StatusCode::GONE, "{body}");
        let (status, body) = get(&app, "/api/v1/events/9000000/causes").await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
        assert_eq!(body["error"]["code"], "EVENT_NOT_FOUND");
        // A walk that reaches a dropped cause is marked truncated.
        let reaches_back = held
            .iter()
            .find(|event| {
                event["caused_by"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|cause| cause.as_u64().unwrap() < dropped.events)
            })
            .expect("a held event cites a dropped one");
        let (status, chain) = get(
            &app,
            &format!("/api/v1/events/{}/causes", reaches_back["id"]),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{chain}");
        assert_eq!(chain["truncated"], true);
        assert_eq!(chain["archive"]["no_longer_held"]["events"], dropped.events);
    }
}

#[test]
fn a_part_file_states_where_it_starts_and_what_it_chains_from() {
    let dir = directory("headers");
    let unbounded = stepped(None, 96);
    let budget = unbounded.event_archive().held_bytes() / 2;
    let bounded = stepped(
        Some(ArchiveConfig {
            directory: Some(dir.clone()),
            max_bytes: budget,
        }),
        96,
    );
    let names = parts(&dir);
    assert!(names.len() >= 2, "{names:?}");
    let dropped = bounded.event_archive().dropped().unwrap().clone();
    let mut previous: Option<String> = Some(dropped.digest);
    let mut next = dropped.events;
    for name in &names {
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        let mut lines = text.lines();
        let header: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
        let header = &header["archive_part"];
        assert_eq!(header["schema_version"], 1);
        assert_eq!(header["epoch"], 1);
        assert_eq!(header["first_event"], next, "{name}");
        assert_eq!(header["previous_digest"].as_str(), previous.as_deref());
        for line in lines {
            let segment: fde_runtime::SealedSegment = serde_json::from_str(line).unwrap();
            assert_eq!(segment.first_event, next);
            assert_eq!(
                fde_runtime::seal_digest(previous.as_deref(), &segment.events).unwrap(),
                segment.digest
            );
            next += segment.events.len() as u64;
            previous = Some(segment.digest);
        }
    }
    assert_eq!(next, bounded.event_archive().sealed_events());
}

#[tokio::test]
async fn a_reset_starts_a_new_epoch_in_new_files() {
    let dir = directory("epochs");
    let mut backend = stepped(
        Some(ArchiveConfig {
            directory: Some(dir.clone()),
            max_bytes: 1 << 30,
        }),
        40,
    );
    let first = parts(&dir);
    assert_eq!(first, vec!["epoch-000001-part-000001.jsonl"]);
    let kept = std::fs::read(dir.join(&first[0])).unwrap();
    backend
        .apply_control(Control::Reset {
            seed: 7,
            population: None,
            kind: None,
        })
        .unwrap();
    // The finished epoch stays on disk; the route answers the new one only.
    assert_eq!(parts(&dir), first);
    assert_eq!(backend.event_archive().segments().len(), 0);
    assert_eq!(backend.event_archive().held_from(), 0);
    assert!(backend.event_archive().dropped().is_none());
    assert_eq!(backend.event_archive().held_bytes(), kept.len() as u64);
    backend.apply_control(Control::Step { ticks: 24 }).unwrap();
    assert_eq!(
        parts(&dir),
        vec![
            "epoch-000001-part-000001.jsonl",
            "epoch-000002-part-000001.jsonl"
        ]
    );
    assert_eq!(std::fs::read(dir.join(&first[0])).unwrap(), kept);
    assert_eq!(backend.event_archive().segments().len(), 3);
    let app = app(backend);
    let events = all_events(&app).await;
    assert_eq!(events[0]["id"], 0);
    let (status, chain) = get(&app, "/api/v1/events/0/causes").await;
    assert_eq!(status, StatusCode::OK, "{chain}");
}

#[test]
fn the_budget_reaches_earlier_epochs_before_the_current_one() {
    let dir = directory("old-epochs-first");
    let unbounded = stepped(None, 80);
    let one_run = unbounded.event_archive().held_bytes();
    let config = ArchiveConfig {
        directory: Some(dir.clone()),
        max_bytes: one_run + one_run / 2,
    };
    let mut backend = stepped(Some(config), 80);
    let before = parts(&dir);
    backend
        .apply_control(Control::Reset {
            seed: 42011,
            population: None,
            kind: None,
        })
        .unwrap();
    backend.apply_control(Control::Step { ticks: 64 }).unwrap();
    backend.apply_control(Control::Step { ticks: 16 }).unwrap();
    let after = parts(&dir);
    let old_parts = |names: &[String]| {
        names
            .iter()
            .filter(|name| name.starts_with("epoch-000001"))
            .count()
    };
    assert!(
        old_parts(&after) < old_parts(&before),
        "{before:?} -> {after:?}"
    );
    // Nothing of the current epoch was dropped to make room.
    assert!(backend.event_archive().dropped().is_none());
    assert_eq!(backend.event_archive().held_from(), 0);
    assert!(disk_bytes(&dir) <= one_run + one_run / 2);
}

#[test]
fn a_directory_that_already_holds_an_archive_is_continued_not_overwritten() {
    let dir = directory("restart");
    let config = ArchiveConfig {
        directory: Some(dir.clone()),
        max_bytes: 1 << 30,
    };
    drop(stepped(Some(config.clone()), 24));
    let first = parts(&dir);
    assert_eq!(first, vec!["epoch-000001-part-000001.jsonl"]);
    let kept = std::fs::read(dir.join(&first[0])).unwrap();
    // A file that is not an archive part is left alone and not counted.
    std::fs::write(dir.join("notes.txt"), b"mine").unwrap();
    let second = stepped(Some(config), 24);
    assert_eq!(second.event_archive().epoch(), Some(2));
    assert_eq!(
        parts(&dir),
        vec![
            "epoch-000001-part-000001.jsonl",
            "epoch-000002-part-000001.jsonl",
            "notes.txt"
        ]
    );
    assert_eq!(std::fs::read(dir.join(&first[0])).unwrap(), kept);
    assert_eq!(std::fs::read(dir.join("notes.txt")).unwrap(), b"mine");
    assert_eq!(
        second.event_archive().held_bytes(),
        disk_bytes(&dir) - 4,
        "both epochs count, the foreign file does not"
    );
}

#[tokio::test]
async fn a_segment_the_disk_refuses_is_kept_in_memory_and_reported() {
    let dir = directory("refused");
    let memory = stepped(None, 40);
    let expected = all_events(&app(memory)).await;
    let mut backend = backend(Some(ArchiveConfig {
        directory: Some(dir.clone()),
        max_bytes: 1 << 30,
    }));
    // A plain file where the next part must go: creating it fails.
    std::fs::write(dir.join("epoch-000001-part-000001.jsonl"), b"").unwrap();
    backend.apply_control(Control::Step { ticks: 40 }).unwrap();
    let archive = backend.event_archive();
    assert!(archive.degraded());
    assert!(archive.segments_in_memory() >= 1);
    assert_eq!(
        std::fs::read(dir.join("epoch-000001-part-000001.jsonl")).unwrap(),
        b""
    );
    let app = app(backend);
    assert_eq!(all_events(&app).await, expected);
    let (_, page) = get(&app, "/api/v1/events?limit=1").await;
    assert_eq!(page["archive"]["degraded"], true);
}

#[test]
fn the_archive_is_configured_before_anything_is_sealed() {
    let dir = directory("late");
    let backend = stepped(None, 24);
    assert!(
        backend
            .with_event_archive(ArchiveConfig {
                directory: Some(dir),
                max_bytes: 1 << 30,
            })
            .is_err()
    );
    let mut scenario = Scenario::laboratory(42011).unwrap();
    scenario.config.retention = Some(RETENTION);
    assert!(
        RuntimeBackend::new(scenario)
            .unwrap()
            .with_event_archive(ArchiveConfig {
                directory: None,
                max_bytes: 0,
            })
            .is_err()
    );
}

#[test]
fn the_server_flags_are_validated_and_documented() {
    let binary = env!("CARGO_BIN_EXE_fde-server");
    let help = std::process::Command::new(binary)
        .arg("--help")
        .output()
        .unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    assert!(help.contains("--archive-dir"), "{help}");
    assert!(help.contains("--max-archive-bytes"), "{help}");
    assert!(help.contains("EVENT_NO_LONGER_HELD"), "{help}");
    let dir = directory("flags");
    let dir = dir.to_str().unwrap();
    // An occupied port: a start these checks failed to refuse ends with a bind
    // error instead of serving forever.
    let occupied = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = occupied.local_addr().unwrap().port().to_string();
    let retention = ["--port", &port, "--seal-every", "8", "--keep-ticks", "4"];
    for args in [
        // Both need retention: without it nothing is ever sealed.
        vec!["--port", &port, "--archive-dir", dir],
        vec!["--port", &port, "--max-archive-bytes", "1048576"],
        [&retention[..], &["--max-archive-bytes", "0"]].concat(),
        [&retention[..], &["--max-archive-bytes", "1048575"]].concat(),
        [&retention[..], &["--max-archive-bytes", "lots"]].concat(),
        [&retention[..], &["--archive-dir", ""]].concat(),
    ] {
        let output = std::process::Command::new(binary)
            .args(&args)
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(!output.status.success(), "{args:?}");
        assert!(stderr.contains("INVALID_ARGUMENT"), "{args:?}: {stderr}");
    }
    // A refused start creates nothing.
    assert!(!Path::new(dir).exists());
}
