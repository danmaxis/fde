//! The host archive of folded World segments (ADR-0007): one file per segment,
//! a byte budget that drops the oldest first and says so, and one set of files
//! per epoch. A run that folds its World always has somewhere to put the rows.
use fde_runtime::{FoldedSegment, Retention, Scenario, fold_digest};
use fde_server::{Control, LabBackend, RuntimeBackend, WorldArchiveConfig};
use std::path::{Path, PathBuf};

const FOLDING: Retention = Retention {
    seal_every_ticks: 8,
    keep_ticks: 4,
    fold_world: true,
};

/// A fresh directory under the build's own temp directory.
fn directory(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("world-archive-{name}"));
    if path.exists() {
        std::fs::remove_dir_all(&path).unwrap();
    }
    path
}

fn stepped(config: Option<WorldArchiveConfig>, ticks: u32) -> RuntimeBackend {
    let mut scenario = Scenario::laboratory(42011).unwrap();
    scenario.config.retention = Some(FOLDING);
    let mut backend = RuntimeBackend::new(scenario).unwrap();
    if let Some(config) = config {
        backend = backend.with_world_archive(config).unwrap();
    }
    backend.apply_control(Control::Step { ticks }).unwrap();
    backend
}

fn files(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn read(directory: &Path, name: &str) -> FoldedSegment {
    serde_json::from_slice(&std::fs::read(directory.join(name)).unwrap()).unwrap()
}

#[test]
fn folded_segments_are_written_one_file_each_and_chain() {
    let dir = directory("disk");
    let backend = stepped(
        Some(WorldArchiveConfig {
            directory: Some(dir.clone()),
            max_bytes: 64 * 1024 * 1024,
        }),
        40,
    );
    let names = files(&dir);
    assert_eq!(
        names,
        (1..=5)
            .map(|sequence| format!("world-000001-{sequence:08}.json"))
            .collect::<Vec<_>>()
    );
    let mut previous: Option<String> = None;
    for (index, name) in names.iter().enumerate() {
        let folded = read(&dir, name);
        assert_eq!(folded.segment.sequence, index as u64 + 1);
        assert!(!folded.segment.ledger.is_empty());
        assert_eq!(
            fold_digest(previous.as_deref(), &folded.segment).unwrap(),
            folded.digest
        );
        previous = Some(folded.digest);
    }
    let archive = backend.world_archive();
    assert_eq!(archive.storage(), "disk");
    assert_eq!(archive.epoch(), Some(1));
    assert_eq!(archive.held_segments(), 5);
    assert_eq!(
        archive.held_bytes(),
        names
            .iter()
            .map(|name| std::fs::metadata(dir.join(name)).unwrap().len())
            .sum::<u64>()
    );
    assert!(archive.dropped().is_none());
    assert!(!archive.degraded());
    let last = archive.last().expect("five segments folded");
    assert_eq!((last.segments, last.through_tick), (5, 36));
    assert_eq!(Some(&last.digest), previous.as_ref());
}

#[test]
fn a_folding_run_without_a_directory_keeps_the_segments_in_memory() {
    let backend = stepped(None, 40);
    let archive = backend.world_archive();
    assert_eq!(archive.storage(), "memory");
    assert_eq!(archive.epoch(), None);
    assert_eq!(archive.held_segments(), 5);
    assert!(archive.held_bytes() > 0);
    assert_eq!(archive.last().unwrap().segments, 5);
    let mut previous: Option<String> = None;
    for folded in archive.memory_segments() {
        assert_eq!(
            fold_digest(previous.as_deref(), &folded.segment).unwrap(),
            folded.digest
        );
        previous = Some(folded.digest.clone());
    }
    assert_eq!(previous.as_ref(), Some(&archive.last().unwrap().digest));
    // A run that does not fold archives nothing.
    let mut scenario = Scenario::laboratory(42011).unwrap();
    scenario.config.retention = Some(Retention {
        fold_world: false,
        ..FOLDING
    });
    let mut plain = RuntimeBackend::new(scenario).unwrap();
    plain.apply_control(Control::Step { ticks: 40 }).unwrap();
    assert_eq!(plain.world_archive().held_segments(), 0);
    assert!(plain.world_archive().last().is_none());
}

#[test]
fn over_the_budget_the_oldest_segments_are_dropped_and_recorded() {
    let dir = directory("budget");
    let whole = stepped(
        Some(WorldArchiveConfig {
            directory: Some(directory("budget-whole")),
            max_bytes: 64 * 1024 * 1024,
        }),
        40,
    );
    let all = whole.world_archive().held_bytes();
    // Room for about the newest two of five.
    let max_bytes = all / 2;
    let backend = stepped(
        Some(WorldArchiveConfig {
            directory: Some(dir.clone()),
            max_bytes,
        }),
        40,
    );
    let archive = backend.world_archive();
    let names = files(&dir);
    assert!(!names.is_empty() && names.len() < 5, "{names:?}");
    assert_eq!(archive.held_segments(), names.len());
    assert!(archive.held_bytes() <= max_bytes);
    assert_eq!(names.last().unwrap(), "world-000001-00000005.json");
    // What left is stated: how many, through which tick, and the digest the
    // first held segment chains from.
    let dropped = archive.dropped().expect("something was dropped");
    assert_eq!(dropped.segments as usize, 5 - names.len());
    let first = read(&dir, &names[0]);
    assert_eq!(first.segment.sequence, dropped.segments + 1);
    assert!(dropped.through_tick < first.segment.through_tick.get());
    assert_eq!(
        fold_digest(Some(&dropped.digest), &first.segment).unwrap(),
        first.digest
    );
    // The newest segment is kept even when it alone is over the budget.
    let tiny = stepped(
        Some(WorldArchiveConfig {
            directory: Some(directory("budget-tiny")),
            max_bytes: 1,
        }),
        40,
    );
    assert_eq!(tiny.world_archive().held_segments(), 1);
    assert_eq!(tiny.world_archive().dropped().unwrap().segments, 4);
}

#[test]
fn a_reset_starts_a_new_epoch_and_existing_files_are_never_written() {
    let dir = directory("epochs");
    let config = WorldArchiveConfig {
        directory: Some(dir.clone()),
        max_bytes: 64 * 1024 * 1024,
    };
    let mut backend = stepped(Some(config.clone()), 16);
    let first = files(&dir);
    assert_eq!(first.len(), 2);
    let kept: Vec<Vec<u8>> = first
        .iter()
        .map(|name| std::fs::read(dir.join(name)).unwrap())
        .collect();
    backend
        .apply_control(Control::Reset {
            seed: 7,
            population: None,
            kind: None,
        })
        .unwrap();
    assert_eq!(files(&dir), first);
    assert_eq!(backend.world_archive().held_segments(), 0);
    assert!(backend.world_archive().last().is_none());
    assert_eq!(backend.world_archive().epoch(), Some(2));
    backend.apply_control(Control::Step { ticks: 8 }).unwrap();
    let second = files(&dir);
    assert_eq!(second.len(), 3);
    assert_eq!(second[2], "world-000002-00000001.json");
    assert_eq!(read(&dir, &second[2]).segment.sequence, 1);
    drop(backend);

    // Another start in the same directory continues after what is there.
    let again = stepped(Some(config), 8);
    assert_eq!(again.world_archive().epoch(), Some(3));
    let third = files(&dir);
    assert_eq!(third.len(), 4);
    assert_eq!(third[3], "world-000003-00000001.json");
    for (name, bytes) in first.iter().zip(&kept) {
        assert_eq!(&std::fs::read(dir.join(name)).unwrap(), bytes);
    }

    // Configured before anything is folded, with a real budget.
    assert!(
        again
            .with_world_archive(WorldArchiveConfig {
                directory: None,
                max_bytes: 1024,
            })
            .is_err()
    );
    let unfolded = RuntimeBackend::new(Scenario::laboratory(42011).unwrap()).unwrap();
    assert!(
        unfolded
            .with_world_archive(WorldArchiveConfig {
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
    assert!(help.contains("--world-archive-dir"), "{help}");
    assert!(help.contains("--max-world-archive-bytes"), "{help}");
    let dir = directory("flags");
    let dir = dir.to_str().unwrap();
    // An occupied port: a start these checks failed to refuse ends with a bind
    // error instead of serving forever.
    let occupied = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = occupied.local_addr().unwrap().port().to_string();
    let retention = ["--port", &port, "--seal-every", "8", "--keep-ticks", "4"];
    let folding = [&retention[..], &["--world-archive-dir", dir]].concat();
    for args in [
        // Folding happens behind the retention window.
        vec!["--port", &port, "--world-archive-dir", dir],
        // The budget belongs to a declared directory.
        [&retention[..], &["--max-world-archive-bytes", "1048576"]].concat(),
        [&folding[..], &["--max-world-archive-bytes", "0"]].concat(),
        [&folding[..], &["--max-world-archive-bytes", "1048575"]].concat(),
        [&folding[..], &["--max-world-archive-bytes", "lots"]].concat(),
        [&retention[..], &["--world-archive-dir", ""]].concat(),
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
    // The accepted form gets as far as the occupied port.
    let output = std::process::Command::new(binary)
        .args([&folding[..], &["--max-world-archive-bytes", "1048576"]].concat())
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!output.status.success());
    assert!(!stderr.contains("INVALID_ARGUMENT"), "{stderr}");
}
