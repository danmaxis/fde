//! Host archive of sealed event segments.
//!
//! The runtime hands every sealed segment to its host and forgets the events.
//! This archive keeps them outside canonical state, bounded by a byte budget:
//!
//! - **Memory** keeps the segments themselves. A reset discards them.
//! - **Disk** appends each segment as one JSON line (the line format the CLI
//!   writes) to part files in a host directory and keeps only an index in
//!   memory. Every part file starts with a header line that states the first
//!   event it holds and the digest it chains from, so a part verifies on its
//!   own. A reset starts a new epoch in new files; nothing is appended to or
//!   written over a file that already exists.
//!
//! When the held bytes pass the budget the oldest are dropped first: files of
//! earlier epochs, then the oldest parts of the current one. The archive then
//! records what it dropped (event count, tick and chain digest), so "sealed but
//! no longer held" stays distinct from "never recorded" and the remaining
//! chain can still be checked against the stated digest.
//!
//! Nothing here is canonical: no hash, save or replay reads it.

use crate::BackendError;
use fde_runtime::{CausalEvent, SealedSegment};
use serde::Serialize;
use std::{
    collections::VecDeque,
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

/// Default byte budget of the archive (1 GiB of segment lines).
pub const DEFAULT_ARCHIVE_BYTES: u64 = 1 << 30;
/// A part file is closed once it holds this much, whatever the budget.
const MAX_PART_BYTES: u64 = 64 * 1024 * 1024;
/// A budget is split into at least this many parts, so dropping the oldest
/// part never drops most of what is held.
const PARTS_PER_BUDGET: u64 = 8;
/// Segments a reader keeps loaded while it answers one request.
const READER_CACHE: usize = 4;

/// Where and how much the host archive keeps.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArchiveConfig {
    /// `None` keeps segments in memory.
    pub directory: Option<PathBuf>,
    pub max_bytes: u64,
}

impl Default for ArchiveConfig {
    fn default() -> Self {
        Self {
            directory: None,
            max_bytes: DEFAULT_ARCHIVE_BYTES,
        }
    }
}

/// What the archive sealed and no longer holds for the current epoch: every
/// event with an id below `events`. `digest` is the chain digest of the last
/// dropped segment, which the first held segment chains from.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Dropped {
    pub events: u64,
    pub through_tick: u64,
    pub digest: String,
}

/// Index entry of one held segment.
#[derive(Clone, Debug)]
pub struct SegmentInfo {
    pub first_event: u64,
    pub count: u64,
    /// Tick of the first and last event; meaningless while `count` is zero.
    pub first_tick: u64,
    pub last_tick: u64,
    through_tick: u64,
    digest: String,
    bytes: u64,
    body: Body,
}

#[derive(Clone, Debug)]
enum Body {
    Memory(Arc<SealedSegment>),
    Disk { part: u64, offset: u64 },
}

#[derive(Debug)]
struct Part {
    number: u64,
    path: PathBuf,
    bytes: u64,
}

#[derive(Debug)]
struct Disk {
    directory: PathBuf,
    epoch: u64,
    /// Files of earlier epochs and earlier server runs, oldest first.
    older: VecDeque<(PathBuf, u64)>,
    /// Part files of the current epoch, oldest first.
    parts: VecDeque<Part>,
    /// The part being written; the last of `parts` when present.
    open: Option<File>,
    part_limit: u64,
    next_part: u64,
}

#[derive(Debug)]
pub struct EventArchive {
    max_bytes: u64,
    disk: Option<Disk>,
    segments: VecDeque<SegmentInfo>,
    dropped: Option<Dropped>,
    /// Bytes of segments held in memory (all of them without a directory;
    /// with one, only those a failed write left here).
    memory_bytes: u64,
    degraded: bool,
}

fn archive_error(message: &str) -> BackendError {
    BackendError::new("EVENT_ARCHIVE_ERROR", message)
}

fn part_name(epoch: u64, part: u64) -> String {
    format!("epoch-{epoch:06}-part-{part:06}.jsonl")
}

/// `epoch-<n>-part-<n>.jsonl` → `(epoch, part)`; anything else is not ours.
fn parse_part_name(name: &str) -> Option<(u64, u64)> {
    let rest = name.strip_prefix("epoch-")?.strip_suffix(".jsonl")?;
    let (epoch, part) = rest.split_once("-part-")?;
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if !digits(epoch) || !digits(part) {
        return None;
    }
    Some((epoch.parse().ok()?, part.parse().ok()?))
}

impl EventArchive {
    /// An in-memory archive with the given budget.
    pub fn memory(max_bytes: u64) -> Self {
        Self {
            max_bytes,
            disk: None,
            segments: VecDeque::new(),
            dropped: None,
            memory_bytes: 0,
            degraded: false,
        }
    }

    /// Opens the configured archive. A directory is created when missing; part
    /// files already in it are counted against the budget and never written.
    pub fn open(config: ArchiveConfig) -> Result<Self, BackendError> {
        if config.max_bytes == 0 {
            return Err(archive_error("The archive budget must be positive"));
        }
        let mut archive = Self::memory(config.max_bytes);
        let Some(directory) = config.directory else {
            return Ok(archive);
        };
        std::fs::create_dir_all(&directory)
            .map_err(|_| archive_error("Cannot create the archive directory"))?;
        let mut existing = Vec::new();
        for entry in std::fs::read_dir(&directory)
            .map_err(|_| archive_error("Cannot read the archive directory"))?
        {
            let entry = entry.map_err(|_| archive_error("Cannot read the archive directory"))?;
            let Some(key) = entry.file_name().to_str().and_then(parse_part_name) else {
                continue;
            };
            let bytes = entry
                .metadata()
                .map_err(|_| archive_error("Cannot read an archive part"))?
                .len();
            existing.push((key, entry.path(), bytes));
        }
        existing.sort();
        let epoch = existing
            .last()
            .map_or(Some(1), |((epoch, _), _, _)| epoch.checked_add(1))
            .ok_or_else(|| archive_error("The archive epoch counter is exhausted"))?;
        archive.disk = Some(Disk {
            directory,
            epoch,
            older: existing
                .into_iter()
                .map(|(_, path, bytes)| (path, bytes))
                .collect(),
            parts: VecDeque::new(),
            open: None,
            part_limit: (config.max_bytes / PARTS_PER_BUDGET).clamp(1, MAX_PART_BYTES),
            next_part: 1,
        });
        archive.evict();
        Ok(archive)
    }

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

    /// Bytes the budget counts: every part file in the directory (earlier
    /// epochs included) plus segments held in memory.
    pub fn held_bytes(&self) -> u64 {
        let disk = self.disk.as_ref().map_or(0, |disk| {
            disk.older.iter().map(|(_, bytes)| bytes).sum::<u64>()
                + disk.parts.iter().map(|part| part.bytes).sum::<u64>()
        });
        disk + self.memory_bytes
    }

    /// Held segments of the current epoch, oldest first.
    pub fn segments(&self) -> impl ExactSizeIterator<Item = &SegmentInfo> {
        self.segments.iter()
    }

    /// Segments of the current epoch whose events are in this process's
    /// memory rather than in a part file.
    pub fn segments_in_memory(&self) -> usize {
        self.segments
            .iter()
            .filter(|info| matches!(info.body, Body::Memory(_)))
            .count()
    }

    /// Events held for the current epoch.
    pub fn held_events(&self) -> u64 {
        self.segments.iter().map(|info| info.count).sum()
    }

    /// Id of the first event still held, or the next id to be sealed when
    /// nothing is held.
    pub fn held_from(&self) -> u64 {
        self.segments
            .front()
            .map(|info| info.first_event)
            .or_else(|| self.dropped.as_ref().map(|dropped| dropped.events))
            .unwrap_or(0)
    }

    /// One past the last sealed event id of the current epoch.
    pub fn sealed_events(&self) -> u64 {
        self.segments
            .back()
            .map(|info| info.first_event + info.count)
            .or_else(|| self.dropped.as_ref().map(|dropped| dropped.events))
            .unwrap_or(0)
    }

    pub fn dropped(&self) -> Option<&Dropped> {
        self.dropped.as_ref()
    }

    /// True once a write or a removal failed. Segments a failed write could
    /// not store stay in memory, so nothing sealed is lost to the failure.
    pub fn degraded(&self) -> bool {
        self.degraded
    }

    /// The epoch number new part files carry, when a directory is configured.
    pub fn epoch(&self) -> Option<u64> {
        self.disk.as_ref().map(|disk| disk.epoch)
    }

    /// Takes a newly sealed segment. This never fails: a segment the disk
    /// refuses is kept in memory and the archive is marked degraded.
    pub fn append(&mut self, segment: SealedSegment) {
        let previous = self
            .segments
            .back()
            .map(|info| info.digest.clone())
            .or_else(|| self.dropped.as_ref().map(|dropped| dropped.digest.clone()));
        let mut info = SegmentInfo {
            first_event: segment.first_event,
            count: segment.events.len() as u64,
            first_tick: segment.events.first().map_or(0, |e| e.tick.get()),
            last_tick: segment.events.last().map_or(0, |e| e.tick.get()),
            through_tick: segment.through_tick.get(),
            digest: segment.digest.clone(),
            bytes: 0,
            body: Body::Disk { part: 0, offset: 0 },
        };
        let line = serde_json::to_vec(&segment).ok().map(|mut line| {
            line.push(b'\n');
            line
        });
        info.bytes = line.as_ref().map_or(0, |line| line.len() as u64);
        let stored = match (self.disk.as_mut(), line.as_ref()) {
            (Some(disk), Some(line)) => {
                match disk.write(line, info.first_event, previous.as_deref()) {
                    Ok(body) => Some(body),
                    Err(()) => {
                        self.degraded = true;
                        None
                    }
                }
            }
            (Some(_), None) => {
                self.degraded = true;
                None
            }
            (None, _) => None,
        };
        info.body = stored.unwrap_or_else(|| {
            self.memory_bytes += info.bytes;
            Body::Memory(Arc::new(segment))
        });
        self.segments.push_back(info);
        self.evict();
    }

    /// Starts a new epoch. Part files of the finished epoch stay on disk and
    /// keep counting against the budget; segments held in memory are dropped.
    pub fn rotate(&mut self) -> Result<(), BackendError> {
        self.segments.clear();
        self.dropped = None;
        self.memory_bytes = 0;
        if let Some(disk) = self.disk.as_mut() {
            disk.open = None;
            if !disk.parts.is_empty() {
                disk.older
                    .extend(disk.parts.drain(..).map(|part| (part.path, part.bytes)));
                disk.epoch = disk
                    .epoch
                    .checked_add(1)
                    .ok_or_else(|| archive_error("The archive epoch counter is exhausted"))?;
            }
            disk.next_part = 1;
        }
        Ok(())
    }

    fn remove(&mut self, path: &Path) {
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => self.degraded = true,
        }
    }

    /// Drops the oldest held data until the budget is met. The newest segment
    /// and the part being written are never dropped.
    fn evict(&mut self) {
        while self.held_bytes() > self.max_bytes {
            if let Some((path, _)) = self.disk.as_mut().and_then(|disk| disk.older.pop_front()) {
                self.remove(&path);
                continue;
            }
            if self.segments.len() <= 1 {
                break;
            }
            let Some(front) = self.segments.front() else {
                break;
            };
            let last = match front.body {
                Body::Memory(_) => {
                    let Some(info) = self.segments.pop_front() else {
                        break;
                    };
                    self.memory_bytes -= info.bytes;
                    info
                }
                Body::Disk { part, .. } => {
                    let Some(disk) = self.disk.as_mut() else {
                        break;
                    };
                    // The part being written is the last one; it stays.
                    if disk.parts.len() <= 1 || disk.parts.front().map(|p| p.number) != Some(part) {
                        break;
                    }
                    let Some(removed) = disk.parts.pop_front() else {
                        break;
                    };
                    let mut last = None;
                    while self.segments.front().is_some_and(
                        |info| matches!(info.body, Body::Disk { part: held, .. } if held == part),
                    ) {
                        last = self.segments.pop_front();
                    }
                    self.remove(&removed.path);
                    let Some(last) = last else {
                        break;
                    };
                    last
                }
            };
            self.dropped = Some(Dropped {
                events: last.first_event + last.count,
                through_tick: last.through_tick,
                digest: last.digest,
            });
        }
    }

    fn load(&self, info: &SegmentInfo) -> Result<Arc<SealedSegment>, BackendError> {
        let unreadable = || archive_error("A held archive segment could not be read back");
        let (part, offset) = match &info.body {
            Body::Memory(segment) => return Ok(Arc::clone(segment)),
            Body::Disk { part, offset } => (*part, *offset),
        };
        let path = self
            .disk
            .as_ref()
            .and_then(|disk| disk.parts.iter().find(|held| held.number == part))
            .map(|held| &held.path)
            .ok_or_else(unreadable)?;
        let mut file = File::open(path).map_err(|_| unreadable())?;
        file.seek(SeekFrom::Start(offset))
            .map_err(|_| unreadable())?;
        let length = usize::try_from(info.bytes.saturating_sub(1)).map_err(|_| unreadable())?;
        let mut line = vec![0; length];
        file.read_exact(&mut line).map_err(|_| unreadable())?;
        let segment: SealedSegment = serde_json::from_slice(&line).map_err(|_| unreadable())?;
        if segment.first_event != info.first_event
            || segment.events.len() as u64 != info.count
            || segment.digest != info.digest
        {
            return Err(unreadable());
        }
        Ok(Arc::new(segment))
    }

    pub fn reader(&self) -> ArchiveReader<'_> {
        ArchiveReader {
            archive: self,
            cache: VecDeque::new(),
        }
    }
}

impl Disk {
    /// Appends one segment line, opening a new part first when the current one
    /// is full. A failure abandons the current part so a torn line is never
    /// followed by more data.
    fn write(&mut self, line: &[u8], first_event: u64, previous: Option<&str>) -> Result<Body, ()> {
        let full = self
            .parts
            .back()
            .is_some_and(|part| part.bytes + line.len() as u64 > self.part_limit);
        if self.open.is_none() || full {
            self.open = None;
            let number = self.next_part;
            // A number is used once, so a refused part is not retried.
            self.next_part = number.checked_add(1).ok_or(())?;
            let path = self.directory.join(part_name(self.epoch, number));
            let mut header = serde_json::to_vec(&serde_json::json!({
                "archive_part": {
                    "schema_version": 1,
                    "epoch": self.epoch,
                    "part": number,
                    "first_event": first_event,
                    "previous_digest": previous,
                }
            }))
            .map_err(|_| ())?;
            header.push(b'\n');
            // `create_new`: an existing file is never appended to or replaced.
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|_| ())?;
            let written = file.write_all(&header);
            self.parts.push_back(Part {
                number,
                path,
                bytes: if written.is_ok() {
                    header.len() as u64
                } else {
                    0
                },
            });
            written.map_err(|_| ())?;
            self.open = Some(file);
        }
        let (Some(file), Some(part)) = (self.open.as_mut(), self.parts.back_mut()) else {
            return Err(());
        };
        if file.write_all(line).is_err() {
            // The tail may be torn: count what the file really holds and
            // never write to this part again.
            if let Ok(metadata) = file.metadata() {
                part.bytes = metadata.len();
            }
            self.open = None;
            return Err(());
        }
        let body = Body::Disk {
            part: part.number,
            offset: part.bytes,
        };
        part.bytes += line.len() as u64;
        Ok(body)
    }
}

/// Reads held segments for one request, keeping the last few loaded.
pub struct ArchiveReader<'a> {
    archive: &'a EventArchive,
    cache: VecDeque<(u64, Arc<SealedSegment>)>,
}

impl ArchiveReader<'_> {
    pub fn load(&mut self, info: &SegmentInfo) -> Result<Arc<SealedSegment>, BackendError> {
        if let Some((_, segment)) = self
            .cache
            .iter()
            .find(|(first, _)| *first == info.first_event)
        {
            return Ok(Arc::clone(segment));
        }
        let segment = self.archive.load(info)?;
        if self.cache.len() == READER_CACHE {
            self.cache.pop_front();
        }
        self.cache
            .push_back((info.first_event, Arc::clone(&segment)));
        Ok(segment)
    }

    /// The held event with this id, if the archive holds it.
    pub fn get(&mut self, id: u64) -> Result<Option<CausalEvent>, BackendError> {
        let segments = &self.archive.segments;
        let index = segments.partition_point(|info| info.first_event + info.count <= id);
        let Some(info) = segments.get(index).filter(|info| info.first_event <= id) else {
            return Ok(None);
        };
        let segment = self.load(info)?;
        Ok(usize::try_from(id - info.first_event)
            .ok()
            .and_then(|offset| segment.events.get(offset))
            .filter(|event| event.id == id)
            .cloned())
    }
}
