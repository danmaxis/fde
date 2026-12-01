//! Host archive of folded World segments (ADR-0007).
//!
//! A run that declares `fold_world` hands the rows it folds out of the World
//! to its host and forgets them. This archive is where they go: one file per
//! segment when a directory is configured, memory otherwise. Nothing reads
//! them back while the run goes on; they are the record a full audit joins to
//! the World again, and `fde-cli verify-archive --world-archive` checks their
//! chain.
//!
//! The byte budget drops the oldest segments first and records what it
//! dropped (segment count, tick and chain digest), so "folded but no longer
//! held" stays distinct from "never folded". The newest segment is always
//! kept. Files already in the directory are never written or removed: each
//! start, and each reset, numbers a new epoch after them.
use std::{collections::VecDeque, io::Write, path::PathBuf, sync::Arc};

use fde_runtime::FoldedSegment;

use crate::BackendError;

/// Default byte budget of the world archive.
pub const DEFAULT_WORLD_ARCHIVE_BYTES: u64 = 1024 * 1024 * 1024;

/// Where and how much the world archive keeps.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldArchiveConfig {
    /// `None` keeps segments in memory.
    pub directory: Option<PathBuf>,
    pub max_bytes: u64,
}

impl Default for WorldArchiveConfig {
    fn default() -> Self {
        Self {
            directory: None,
            max_bytes: DEFAULT_WORLD_ARCHIVE_BYTES,
        }
    }
}

/// The end of a run of folded segments: how many, through which tick, and the
/// chain digest of the last.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FoldedMark {
    pub segments: u64,
    pub through_tick: u64,
    pub digest: String,
}

enum Body {
    File(PathBuf),
    Memory(Arc<FoldedSegment>),
}

struct Held {
    mark: FoldedMark,
    bytes: u64,
    body: Body,
}

struct Disk {
    directory: PathBuf,
    epoch: u64,
    /// Whether this epoch has written a file yet.
    used: bool,
}

pub struct WorldArchive {
    max_bytes: u64,
    disk: Option<Disk>,
    held: VecDeque<Held>,
    held_bytes: u64,
    last: Option<FoldedMark>,
    dropped: Option<FoldedMark>,
    degraded: bool,
}

fn archive_error(message: &str) -> BackendError {
    BackendError::new("WORLD_ARCHIVE_ERROR", message)
}

fn file_name(epoch: u64, sequence: u64) -> String {
    format!("world-{epoch:06}-{sequence:08}.json")
}

fn parse_epoch(name: &str) -> Option<u64> {
    let (epoch, sequence) = name
        .strip_prefix("world-")?
        .strip_suffix(".json")?
        .split_once('-')?;
    sequence.parse::<u64>().ok()?;
    epoch.parse().ok()
}

impl WorldArchive {
    /// An in-memory archive with the given budget.
    pub fn memory(max_bytes: u64) -> Self {
        Self {
            max_bytes,
            disk: None,
            held: VecDeque::new(),
            held_bytes: 0,
            last: None,
            dropped: None,
            degraded: false,
        }
    }

    /// Opens the configured archive. A directory is created when missing;
    /// files already in it are left alone and the epoch continues after them.
    pub fn open(config: WorldArchiveConfig) -> Result<Self, BackendError> {
        if config.max_bytes == 0 {
            return Err(archive_error("The world archive budget must be positive"));
        }
        let mut archive = Self::memory(config.max_bytes);
        let Some(directory) = config.directory else {
            return Ok(archive);
        };
        std::fs::create_dir_all(&directory)
            .map_err(|_| archive_error("Cannot create the world archive directory"))?;
        let mut newest = 0;
        for entry in std::fs::read_dir(&directory)
            .map_err(|_| archive_error("Cannot read the world archive directory"))?
        {
            let entry =
                entry.map_err(|_| archive_error("Cannot read the world archive directory"))?;
            if let Some(epoch) = entry.file_name().to_str().and_then(parse_epoch) {
                newest = newest.max(epoch);
            }
        }
        let epoch = newest
            .checked_add(1)
            .ok_or_else(|| archive_error("The world archive epoch counter is exhausted"))?;
        archive.disk = Some(Disk {
            directory,
            epoch,
            used: false,
        });
        Ok(archive)
    }

    /// `"disk"` or `"memory"`.
    pub fn storage(&self) -> &'static str {
        if self.disk.is_some() {
            "disk"
        } else {
            "memory"
        }
    }

    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    /// Bytes of the current epoch's held segments.
    pub fn held_bytes(&self) -> u64 {
        self.held_bytes
    }

    /// Segments of the current epoch still held.
    pub fn held_segments(&self) -> usize {
        self.held.len()
    }

    /// The held segments that are in memory, oldest first: all of them
    /// without a directory, otherwise only those a write could not store.
    pub fn memory_segments(&self) -> impl Iterator<Item = &FoldedSegment> {
        self.held.iter().filter_map(|held| match &held.body {
            Body::Memory(folded) => Some(folded.as_ref()),
            Body::File(_) => None,
        })
    }

    /// The newest folded segment of the current epoch, held or not.
    pub fn last(&self) -> Option<&FoldedMark> {
        self.last.as_ref()
    }

    /// What the budget dropped in the current epoch: every segment up to and
    /// including `segments`. The first held segment chains from its digest.
    pub fn dropped(&self) -> Option<&FoldedMark> {
        self.dropped.as_ref()
    }

    /// True once a write or a removal failed. A segment a failed write could
    /// not store stays in memory, so nothing folded is lost to the failure.
    pub fn degraded(&self) -> bool {
        self.degraded
    }

    /// The epoch number new files carry, when a directory is configured.
    pub fn epoch(&self) -> Option<u64> {
        self.disk.as_ref().map(|disk| disk.epoch)
    }

    /// Takes a newly folded segment. This never fails: a segment the disk
    /// refuses is kept in memory and the archive is marked degraded.
    pub fn append(&mut self, folded: FoldedSegment) {
        let mark = FoldedMark {
            segments: folded.segment.sequence,
            through_tick: folded.segment.through_tick.get(),
            digest: folded.digest.clone(),
        };
        let bytes = serde_json::to_vec(&folded).ok();
        let stored = match (self.disk.as_mut(), bytes.as_ref()) {
            (Some(disk), Some(bytes)) => {
                let path = disk
                    .directory
                    .join(file_name(disk.epoch, folded.segment.sequence));
                // `create_new`: a file that is already there is never written.
                let written = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)
                    .and_then(|mut file| file.write_all(bytes).and_then(|()| file.flush()));
                match written {
                    Ok(()) => {
                        disk.used = true;
                        Some(Body::File(path))
                    }
                    Err(_) => None,
                }
            }
            _ => None,
        };
        if stored.is_none() && self.disk.is_some() {
            self.degraded = true;
        }
        let bytes = bytes.map_or(0, |bytes| bytes.len() as u64);
        self.held_bytes += bytes;
        self.held.push_back(Held {
            mark: mark.clone(),
            bytes,
            body: stored.unwrap_or_else(|| Body::Memory(Arc::new(folded))),
        });
        self.last = Some(mark);
        // Oldest first; the newest segment always stays.
        while self.held_bytes > self.max_bytes && self.held.len() > 1 {
            let Some(oldest) = self.held.pop_front() else {
                break;
            };
            if let Body::File(path) = &oldest.body
                && std::fs::remove_file(path).is_err()
            {
                self.degraded = true;
            }
            self.held_bytes -= oldest.bytes;
            self.dropped = Some(oldest.mark);
        }
    }

    /// Starts a new epoch. Files of the finished epoch stay on disk and are
    /// no longer counted or removed; segments held in memory are dropped.
    pub fn rotate(&mut self) -> Result<(), BackendError> {
        self.held.clear();
        self.held_bytes = 0;
        self.last = None;
        self.dropped = None;
        if let Some(disk) = self.disk.as_mut()
            && disk.used
        {
            disk.epoch = disk
                .epoch
                .checked_add(1)
                .ok_or_else(|| archive_error("The world archive epoch counter is exhausted"))?;
            disk.used = false;
        }
        Ok(())
    }
}
