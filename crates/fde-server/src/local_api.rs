//! Read-only on-demand local tile maps (D5a) and local positions (D5b).
//!
//! `GET /api/v1/lab/regions/{id}/local` derives one region's `LocalMap` from the
//! validated laboratory world map. `GET /api/v1/lab/regions/{id}/positions`
//! projects the anchors and presentation A* paths retained for one tick.
//!
//! Both grids and positions are presentation-only: they are never inlined into
//! the snapshot, never enter canonical state, the state hash, an event or a
//! replay document, and reading them applies no control.
//!
//! Unknown is not zero: an unknown region is `404 REGION_NOT_FOUND`, a backend
//! with no local geometry is `501 LOCAL_MAP_UNAVAILABLE`, a malformed id is
//! `400 INVALID_REGION_ID`, a bad tick is `400 INVALID_POSITION_QUERY`, and a
//! tick outside the retained ring answers `people: null` with the retained
//! range. Nothing is invented for any of them.

use crate::local_map_cache::LocalMapCache;
use crate::{BackendError, LabHandle, backend_error, error};
use axum::{
    Json,
    extract::{Path, RawQuery, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use fde_environment::laboratory::LabWorld;
use fde_environment::local_map::{LocalMap, LocationId};
use fde_environment::local_positions::{
    ActivityKind, AnchorOutcome, PersonId, PositionView, anchor_for_resident, astar,
    spread_anchors, transit_region,
};
use fde_runtime::{ActionKind, World};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

/// Protocol-wide safe-integer ceiling; a larger id is not representable in the
/// browser and is refused rather than truncated.
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// Constant retention of per-tick local anchor samples. About one minute at the
/// default pacing; the ring drops its oldest sample when full and never trims a
/// tick in place. Positions are non-canonical server state, like the metric ring.
pub const MAX_LOCAL_POSITION_TICKS: usize = 64;

/// Constant retention of the compact anchor history. It is the longer companion
/// of the 64-tick ring: every committed tick is sampled into both, and both are
/// cleared together. A compact sample keeps the final state, region and tile per
/// person plus an interned anchor name; it never stores a path.
pub const MAX_LOCAL_ANCHOR_TICKS: usize = 4096;

/// One person's projected local state for one retained tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TrackedState {
    At,
    Unknown,
    InTransitUnknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TrackedPerson {
    pub state: TrackedState,
    pub region: Option<u64>,
    pub x: Option<u32>,
    pub y: Option<u32>,
    pub anchor: Option<String>,
    pub path: Vec<(u32, u32)>,
}

/// One committed tick's local anchors. It is a presentation projection of the
/// World after the tick, never a clone of the World and never canonical state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct LocalPositionTick {
    pub(crate) tick: u64,
    pub(crate) people: BTreeMap<u64, TrackedPerson>,
}

/// One person listed in a region's positions answer.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct RegionPersonPosition {
    pub person: u64,
    pub x: u32,
    pub y: u32,
    pub anchor: String,
    pub path: Vec<(u32, u32)>,
}

/// How many people stand on one tile after deterministic spreading.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct TileOccupancy {
    pub x: u32,
    pub y: u32,
    pub count: u32,
}

/// One retained region view: the people physically in the region plus the
/// region-independent explicit unknown lists.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct RegionPositions {
    pub people: Vec<RegionPersonPosition>,
    pub occupancy: Vec<TileOccupancy>,
    pub unknown: Vec<u64>,
    pub in_transit_unknown: Vec<u64>,
}

/// Read-only view of the backend's derived local positions for one requested
/// tick. `positions` is `None` when that tick is outside the answerable range.
/// `source` names where an answer came from (`"ring"` or `"history"`); it is
/// `None` exactly when `reason` names why the tick was refused.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalPositionsExport {
    pub epoch: u64,
    pub tick: u64,
    /// First and newest answerable tick. The oldest history sample alone has no
    /// predecessor, but the ring still answers it while it is in the ring.
    pub retained: Option<(u64, u64)>,
    pub positions: Option<RegionPositions>,
    pub source: Option<&'static str>,
    pub reason: Option<&'static str>,
}

/// Bounded, oldest-first ring of committed per-tick local anchors. Reset and
/// import clear it: the next epoch starts a new window.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct LocalPositionRing {
    samples: VecDeque<LocalPositionTick>,
}

impl LocalPositionRing {
    pub fn clear(&mut self) {
        self.samples.clear();
    }

    pub fn last(&self) -> Option<&LocalPositionTick> {
        self.samples.back()
    }

    pub fn push(&mut self, sample: LocalPositionTick) {
        if self.samples.len() == MAX_LOCAL_POSITION_TICKS {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    /// Ring-local window. The transport's answerable range comes from the
    /// longer history; this stays as the ring's own invariant check.
    #[cfg(test)]
    pub fn retained(&self) -> Option<(u64, u64)> {
        Some((self.samples.front()?.tick, self.samples.back()?.tick))
    }

    pub fn sample(&self, tick: u64) -> Option<&LocalPositionTick> {
        self.samples.iter().find(|sample| sample.tick == tick)
    }
}

/// One compact person sample in the anchor history. It keeps the final state,
/// region, spread tile and interned anchor of the full ring sample and
/// deliberately drops its presentation path, which a history read recomputes
/// from the T−1 tile with the same A* rule.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct AnchorPerson {
    state: TrackedState,
    region: Option<u64>,
    x: Option<u32>,
    y: Option<u32>,
    anchor: Option<u32>,
}

/// One committed tick of the compact history. People stay sorted by id, which is
/// also the order `LocalPositionTick::people` iterates, so a history view and a
/// ring view list people identically.
#[derive(Clone, Debug, Eq, PartialEq)]
struct AnchorSample {
    tick: u64,
    people: Vec<(u64, AnchorPerson)>,
}

/// Bounded, oldest-first history of compact anchor samples. It is the longer
/// companion of [`LocalPositionRing`]: both are sampled from the same full
/// [`LocalPositionTick`] and cleared together on reset, import and authored
/// world replacement. Anchor names are interned once per history instead of
/// once per person per tick.
#[derive(Clone, Debug, Default)]
pub(crate) struct AnchorHistory {
    samples: VecDeque<AnchorSample>,
    anchors: Vec<Arc<str>>,
}

impl AnchorHistory {
    pub fn clear(&mut self) {
        self.samples.clear();
        self.anchors.clear();
    }

    /// Derive the compact sample from the full tick that was already computed
    /// for the ring. Nothing is re-read from the World and no path is kept.
    pub fn push(&mut self, tick: &LocalPositionTick) {
        let mut people = Vec::with_capacity(tick.people.len());
        for (person, entry) in &tick.people {
            let anchor = entry.anchor.as_deref().and_then(|label| self.intern(label));
            people.push((
                *person,
                AnchorPerson {
                    state: entry.state,
                    region: entry.region,
                    x: entry.x,
                    y: entry.y,
                    anchor,
                },
            ));
        }
        if self.samples.len() == MAX_LOCAL_ANCHOR_TICKS {
            self.samples.pop_front();
        }
        self.samples.push_back(AnchorSample {
            tick: tick.tick,
            people,
        });
    }

    /// The intern table holds the handful of anchor labels a local map can
    /// produce (`home`, `rest`, `place:<kind>`, …), so a linear scan is both
    /// deterministic and cheaper than a second allocation per lookup.
    fn intern(&mut self, label: &str) -> Option<u32> {
        if let Some(index) = self.anchors.iter().position(|anchor| &**anchor == label) {
            return u32::try_from(index).ok();
        }
        let index = u32::try_from(self.anchors.len()).ok()?;
        self.anchors.push(Arc::from(label));
        Some(index)
    }

    /// The whole answerable range. Every history tick but the oldest has its
    /// predecessor, and the ring always answers its newest 64 ticks, so the
    /// oldest sample is answerable while it is still in the ring and its
    /// successor is the first answerable tick once the history is longer.
    pub fn retained(&self) -> Option<(u64, u64)> {
        let front = self.samples.front()?.tick;
        let back = self.samples.back()?.tick;
        let first = if self.samples.len() <= MAX_LOCAL_POSITION_TICKS {
            front
        } else {
            front.checked_add(1)?
        };
        Some((first, back))
    }

    /// Build one region's page for an older tick from samples T and T−1. The
    /// tiles are already final (spreading happened when the tick was sampled);
    /// the path is A* between them under exactly the ring's rule. The oldest
    /// sample has no predecessor and is refused rather than invented.
    pub fn region_view(&self, tick: u64, region: u64, local: &LocalMap) -> Option<RegionPositions> {
        let index = self.samples.iter().position(|sample| sample.tick == tick)?;
        let sample = self.samples.get(index)?;
        let previous = self.samples.get(index.checked_sub(1)?)?;
        if previous.tick.checked_add(1) != Some(tick) {
            return None;
        }

        let mut people = Vec::new();
        let mut occupancy: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        let mut unknown = Vec::new();
        let mut in_transit_unknown = Vec::new();
        for (person, entry) in &sample.people {
            match entry.state {
                TrackedState::At if entry.region == Some(region) => {
                    let (Some(x), Some(y)) = (entry.x, entry.y) else {
                        continue;
                    };
                    let anchor = entry
                        .anchor
                        .and_then(|index| usize::try_from(index).ok())
                        .and_then(|index| self.anchors.get(index))
                        .map_or_else(|| "unknown".to_owned(), |anchor| anchor.to_string());
                    let path = previous
                        .people
                        .binary_search_by_key(person, |(id, _)| *id)
                        .ok()
                        .map(|index| previous.people[index].1)
                        .filter(|before| {
                            before.state == TrackedState::At && before.region == Some(region)
                        })
                        .and_then(|before| match (before.x, before.y) {
                            (Some(previous_x), Some(previous_y)) => {
                                astar(local, (previous_x, previous_y), (x, y))
                            }
                            _ => None,
                        })
                        .unwrap_or_default();
                    people.push(RegionPersonPosition {
                        person: *person,
                        x,
                        y,
                        anchor,
                        path,
                    });
                    *occupancy.entry((y, x)).or_default() += 1;
                }
                TrackedState::Unknown => unknown.push(*person),
                TrackedState::InTransitUnknown => in_transit_unknown.push(*person),
                TrackedState::At => {}
            }
        }
        Some(RegionPositions {
            people,
            occupancy: occupancy
                .into_iter()
                .map(|((y, x), count)| TileOccupancy { x, y, count })
                .collect(),
            unknown,
            in_transit_unknown,
        })
    }

    /// Exact accounting of the buffers this history owns: sample slots, people
    /// slots and the interned anchor table (one `Arc<str>` body per label).
    /// `BTreeMap`/`Vec` allocator metadata is not counted, so this is a lower
    /// bound on the resident size of the history.
    pub fn retained_bytes(&self) -> usize {
        let sample_slots = self
            .samples
            .capacity()
            .saturating_mul(std::mem::size_of::<AnchorSample>());
        let people_slots = self
            .samples
            .iter()
            .map(|sample| {
                sample
                    .people
                    .capacity()
                    .saturating_mul(std::mem::size_of::<(u64, AnchorPerson)>())
            })
            .fold(0usize, usize::saturating_add);
        let anchor_slots = self
            .anchors
            .capacity()
            .saturating_mul(std::mem::size_of::<Arc<str>>());
        let anchor_bytes = self
            .anchors
            .iter()
            .map(|anchor| anchor.len())
            .fold(0usize, usize::saturating_add);
        sample_slots
            .saturating_add(people_slots)
            .saturating_add(anchor_slots)
            .saturating_add(anchor_bytes)
    }
}

/// Preferred and final anchor tiles, grouped by region. A small alias keeps the
/// nesting readable without a second identity type.
type PreferredByRegion = BTreeMap<u64, Vec<(PersonId, (u32, u32))>>;
type SpreadByRegion = BTreeMap<u64, BTreeMap<PersonId, (u32, u32)>>;

impl LocalPositionTick {
    /// Derive one tick from the committed World and the validated world map.
    /// `previous` supplies the anchor at T−1 for the presentation path; the
    /// World itself is never copied. Region grids come from the backend's
    /// non-canonical cache, which is pure because generation is.
    pub(crate) fn from_world(
        world: &World,
        map: &LabWorld,
        local_maps: &mut LocalMapCache,
        previous: Option<&LocalPositionTick>,
    ) -> Self {
        let views: Vec<(PersonId, CanonicalView<'_>)> = world
            .people()
            .keys()
            .map(|person| (*person, canonical_view(world, *person)))
            .collect();

        // Generate only the region grids someone actually occupies this tick.
        let mut regions = BTreeSet::new();
        for (_, view) in &views {
            match *view {
                CanonicalView::Known(region) => {
                    regions.insert(region.0);
                }
                CanonicalView::Transit {
                    path,
                    duration,
                    remaining,
                } => {
                    if let Some(region) = transit_region(path, duration, remaining) {
                        regions.insert(region.0);
                    }
                }
                CanonicalView::InTransitUnknown | CanonicalView::Unknown => {}
            }
        }
        let mut maps: BTreeMap<u64, Arc<LocalMap>> = BTreeMap::new();
        for region in regions {
            if let Ok(local) = local_maps.get(region, |region| LocalMap::generate(map, region)) {
                maps.insert(region, local);
            }
        }

        struct Pending {
            person: PersonId,
            state: TrackedState,
            region: Option<u64>,
            tile: Option<(u32, u32)>,
            anchor: Option<String>,
            path: Vec<(u32, u32)>,
        }

        let mut pending: Vec<Pending> = Vec::new();
        for (person, view) in &views {
            let recorded = world.people().get(person);
            let activity = recorded
                .and_then(|person| person.activity.as_ref())
                .map(|activity| activity_kind(activity.kind));
            let residence = recorded.and_then(|person| person.relations.residence);
            let spawn = map.spawns.iter().find(|spawn| spawn.person == *person);
            let projected = match *view {
                CanonicalView::Unknown => Pending {
                    person: *person,
                    state: TrackedState::Unknown,
                    region: None,
                    tile: None,
                    anchor: None,
                    path: Vec::new(),
                },
                CanonicalView::InTransitUnknown => Pending {
                    person: *person,
                    state: TrackedState::InTransitUnknown,
                    region: None,
                    tile: None,
                    anchor: None,
                    path: Vec::new(),
                },
                CanonicalView::Known(region) => {
                    let Some(local) = maps.get(&region.0) else {
                        // The region's grid cannot be derived; the region route
                        // answers 501, so this person gets no invented marker.
                        continue;
                    };
                    match anchor_for_resident(
                        map,
                        local,
                        *person,
                        PositionView::KnownAt(region),
                        activity,
                        residence,
                        spawn,
                    ) {
                        AnchorOutcome::At(anchor) => Pending {
                            person: *person,
                            state: TrackedState::At,
                            region: Some(region.0),
                            tile: Some((anchor.x, anchor.y)),
                            anchor: Some(anchor.anchor.label()),
                            path: Vec::new(),
                        },
                        AnchorOutcome::InTransitUnknown => Pending {
                            person: *person,
                            state: TrackedState::InTransitUnknown,
                            region: None,
                            tile: None,
                            anchor: None,
                            path: Vec::new(),
                        },
                        AnchorOutcome::Unknown => Pending {
                            person: *person,
                            state: TrackedState::Unknown,
                            region: None,
                            tile: None,
                            anchor: None,
                            path: Vec::new(),
                        },
                    }
                }
                CanonicalView::Transit {
                    path,
                    duration,
                    remaining,
                } => {
                    let Some(region) = transit_region(path, duration, remaining) else {
                        pending.push(Pending {
                            person: *person,
                            state: TrackedState::InTransitUnknown,
                            region: None,
                            tile: None,
                            anchor: None,
                            path: Vec::new(),
                        });
                        continue;
                    };
                    let Some(local) = maps.get(&region.0) else {
                        continue;
                    };
                    match anchor_for_resident(
                        map,
                        local,
                        *person,
                        PositionView::InTransit {
                            path,
                            duration,
                            remaining,
                        },
                        activity,
                        residence,
                        spawn,
                    ) {
                        AnchorOutcome::At(anchor) => Pending {
                            person: *person,
                            state: TrackedState::At,
                            region: Some(region.0),
                            tile: Some((anchor.x, anchor.y)),
                            anchor: Some(anchor.anchor.label()),
                            path: Vec::new(),
                        },
                        AnchorOutcome::InTransitUnknown => Pending {
                            person: *person,
                            state: TrackedState::InTransitUnknown,
                            region: None,
                            tile: None,
                            anchor: None,
                            path: Vec::new(),
                        },
                        AnchorOutcome::Unknown => Pending {
                            person: *person,
                            state: TrackedState::Unknown,
                            region: None,
                            tile: None,
                            anchor: None,
                            path: Vec::new(),
                        },
                    }
                }
            };
            pending.push(projected);
        }

        // Spread every region's shared anchors in stable person-id order.
        let mut preferred: PreferredByRegion = BTreeMap::new();
        for person in &pending {
            if person.state != TrackedState::At {
                continue;
            }
            if let (Some(region), Some(tile)) = (person.region, person.tile) {
                preferred
                    .entry(region)
                    .or_default()
                    .push((person.person, tile));
            }
        }
        let mut spread: SpreadByRegion = BTreeMap::new();
        for (region, people) in &preferred {
            if let Some(local) = maps.get(region) {
                spread.insert(*region, spread_anchors(local, people));
            }
        }
        for person in &mut pending {
            if person.state != TrackedState::At {
                continue;
            }
            if let (Some(region), Some(_)) = (person.region, person.tile)
                && let Some(tile) = spread
                    .get(&region)
                    .and_then(|tiles| tiles.get(&person.person))
            {
                person.tile = Some(*tile);
            }
        }

        // The path at T is A* from the T−1 anchor to the T anchor, within the
        // same region. A region change gets no path; its end tile is the edge.
        for person in &mut pending {
            if person.state != TrackedState::At {
                continue;
            }
            let (Some(region), Some(tile)) = (person.region, person.tile) else {
                continue;
            };
            let Some(previous) = previous.and_then(|tick| tick.people.get(&person.person.0)) else {
                continue;
            };
            if previous.state != TrackedState::At || previous.region != Some(region) {
                continue;
            }
            let (Some(previous_x), Some(previous_y)) = (previous.x, previous.y) else {
                continue;
            };
            if let Some(local) = maps.get(&region)
                && let Some(path) = astar(local, (previous_x, previous_y), tile)
            {
                person.path = path;
            }
        }

        let mut people = BTreeMap::new();
        for person in pending {
            people.insert(
                person.person.0,
                TrackedPerson {
                    state: person.state,
                    region: person.region,
                    x: person.tile.map(|tile| tile.0),
                    y: person.tile.map(|tile| tile.1),
                    anchor: person.anchor,
                    path: person.path,
                },
            );
        }
        Self {
            tick: world.tick().get(),
            people,
        }
    }

    pub(crate) fn region_view(&self, region: u64) -> RegionPositions {
        let mut people = Vec::new();
        let mut occupancy: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        let mut unknown = Vec::new();
        let mut in_transit_unknown = Vec::new();
        for (person, entry) in &self.people {
            match entry.state {
                TrackedState::At if entry.region == Some(region) => {
                    let (Some(x), Some(y)) = (entry.x, entry.y) else {
                        continue;
                    };
                    people.push(RegionPersonPosition {
                        person: *person,
                        x,
                        y,
                        anchor: entry.anchor.clone().unwrap_or_else(|| "unknown".into()),
                        path: entry.path.clone(),
                    });
                    *occupancy.entry((y, x)).or_default() += 1;
                }
                TrackedState::Unknown => unknown.push(*person),
                TrackedState::InTransitUnknown => in_transit_unknown.push(*person),
                TrackedState::At => {}
            }
        }
        RegionPositions {
            people,
            occupancy: occupancy
                .into_iter()
                .map(|((y, x), count)| TileOccupancy { x, y, count })
                .collect(),
            unknown,
            in_transit_unknown,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum CanonicalView<'a> {
    Known(LocationId),
    Transit {
        path: &'a [LocationId],
        duration: u64,
        remaining: u64,
    },
    InTransitUnknown,
    Unknown,
}

/// Read the canonical position without naming the core crate's enum here. The
/// wire names are the protocol's own stable names.
fn canonical_view<'a>(world: &'a World, person: PersonId) -> CanonicalView<'a> {
    let Some(position) = world.current_position(person) else {
        return CanonicalView::Unknown;
    };
    let Ok(value) = serde_json::to_value(position) else {
        return CanonicalView::Unknown;
    };
    if value.as_str() == Some("unknown") {
        return CanonicalView::Unknown;
    }
    if let Some(region) = value.get("known_at").and_then(Value::as_u64) {
        return CanonicalView::Known(LocationId(region));
    }
    if let Some(journey_id) = value
        .get("in_transit")
        .and_then(|journey| journey.get("journey_id"))
        .and_then(Value::as_u64)
    {
        return match world.journeys().get(&journey_id) {
            Some(journey) => CanonicalView::Transit {
                path: &journey.path,
                duration: journey.duration,
                remaining: journey.remaining,
            },
            None => CanonicalView::InTransitUnknown,
        };
    }
    CanonicalView::Unknown
}

/// Every core action mapped onto the addon's own activity vocabulary. The
/// match is exhaustive, so a new core action fails to compile here instead of
/// silently falling back to home or rest.
fn activity_kind(kind: ActionKind) -> ActivityKind {
    match kind {
        ActionKind::Eat => ActivityKind::Eat,
        ActionKind::PurchaseFood => ActivityKind::PurchaseFood,
        ActionKind::Work => ActivityKind::Work,
        ActionKind::Rest => ActivityKind::Rest,
        ActionKind::SeekSafety => ActivityKind::SeekSafety,
        ActionKind::Socialize => ActivityKind::Socialize,
        ActionKind::ShareInformation => ActivityKind::ShareInformation,
        ActionKind::Comfort => ActivityKind::Comfort,
        ActionKind::Wellbeing => ActivityKind::Wellbeing,
    }
}

/// A well-formed region identity: a positive safe integer. Zero has no region,
/// and a non-numeric, negative, fractional or oversized path is malformed.
fn region_parameter(raw: &str) -> Option<u64> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u64>()
        .ok()
        .filter(|region| (1..=MAX_SAFE_INTEGER).contains(region))
}

/// `tick` is optional and defaults to the current tick. Only one exact,
/// nonnegative safe-integer `tick` is accepted; anything else is a typed 400,
/// never a silently clamped or ignored request.
fn tick_parameter(raw: Option<&str>) -> Result<Option<u64>, ()> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let mut tick = None;
    for pair in raw.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (name, value) = pair.split_once('=').ok_or(())?;
        if name != "tick" || tick.is_some() {
            return Err(());
        }
        if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(());
        }
        let parsed = value.parse::<u64>().map_err(|_| ())?;
        if parsed > MAX_SAFE_INTEGER {
            return Err(());
        }
        tick = Some(parsed);
    }
    Ok(tick)
}

fn unavailable() -> BackendError {
    BackendError::new(
        "LOCAL_MAP_UNAVAILABLE",
        "This backend exposes no local tile geometry for the laboratory map",
    )
}

/// A capability answer (501) and a missing region (404) are distinct from a
/// rejected request; every other backend error keeps its transport class.
fn backend_response(error: BackendError) -> Response {
    match error.code.as_str() {
        "LOCAL_MAP_UNAVAILABLE" => {
            crate::error(StatusCode::NOT_IMPLEMENTED, &error.code, &error.message)
        }
        "REGION_NOT_FOUND" => crate::error(StatusCode::NOT_FOUND, &error.code, &error.message),
        _ => backend_error(error),
    }
}

/// `GET /api/v1/lab/regions/{id}/local` — one region's derived local grid.
pub(crate) async fn local(State(handle): State<LabHandle>, Path(id): Path<String>) -> Response {
    let Some(region) = region_parameter(&id) else {
        return error(
            StatusCode::BAD_REQUEST,
            "INVALID_REGION_ID",
            "Region id must be a positive safe integer",
        );
    };
    match handle
        .blocking(move |owner| {
            owner.check()?;
            let export = owner.backend.local_map(region)?.ok_or_else(unavailable)?;
            Ok(json!({
                "schema_version": 1,
                "instance_id": owner.instance_id.clone(),
                "epoch": export.epoch,
                "region": region,
                "local_map": export.local_map,
            }))
        })
        .await
    {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => backend_response(error),
    }
}

/// `GET /api/v1/lab/regions/{id}/positions?tick=T` — one region's derived local
/// anchors and paths at one retained tick.
pub(crate) async fn positions(
    State(handle): State<LabHandle>,
    Path(id): Path<String>,
    RawQuery(raw): RawQuery,
) -> Response {
    let Some(region) = region_parameter(&id) else {
        return error(
            StatusCode::BAD_REQUEST,
            "INVALID_REGION_ID",
            "Region id must be a positive safe integer",
        );
    };
    let tick = match tick_parameter(raw.as_deref()) {
        Ok(tick) => tick,
        Err(()) => {
            return error(
                StatusCode::BAD_REQUEST,
                "INVALID_POSITION_QUERY",
                "Position tick must be one nonnegative safe integer",
            );
        }
    };
    match handle
        .blocking(move |owner| {
            owner.check()?;
            let export = owner
                .backend
                .local_positions(region, tick)?
                .ok_or_else(unavailable)?;
            let (people, occupancy, unknown, in_transit_unknown) = match export.positions {
                Some(view) => (
                    json!(view.people),
                    json!(view.occupancy),
                    json!(view.unknown),
                    json!(view.in_transit_unknown),
                ),
                None => (Value::Null, Value::Null, Value::Null, Value::Null),
            };
            Ok(json!({
                "schema_version": 1,
                "instance_id": owner.instance_id.clone(),
                "epoch": export.epoch,
                "region": region,
                "tick": export.tick,
                "retained": {
                    "from": export.retained.map(|range| range.0),
                    "to": export.retained.map(|range| range.1),
                },
                "source": export.source,
                "reason": export.reason,
                "people": people,
                "occupancy": occupancy,
                "unknown": unknown,
                "in_transit_unknown": in_transit_unknown,
            }))
        })
        .await
    {
        Ok(page) => (StatusCode::OK, Json(page)).into_response(),
        Err(error) => backend_response(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_parameters_are_strict() {
        assert_eq!(tick_parameter(None), Ok(None));
        assert_eq!(tick_parameter(Some("")), Ok(None));
        assert_eq!(tick_parameter(Some("tick=0")), Ok(Some(0)));
        assert_eq!(tick_parameter(Some("tick=12")), Ok(Some(12)));
        for bad in [
            "tick=-1",
            "tick=abc",
            "tick=1.5",
            "tick=",
            "tick=1&tick=2",
            "other=1",
            "tick",
        ] {
            assert!(tick_parameter(Some(bad)).is_err(), "{bad}");
        }
        assert!(tick_parameter(Some("tick=9007199254740992")).is_err());
    }

    #[test]
    fn the_ring_keeps_the_newest_window_only() {
        let mut ring = LocalPositionRing::default();
        assert_eq!(ring.retained(), None);
        for tick in 0..(MAX_LOCAL_POSITION_TICKS as u64 + 5) {
            ring.push(LocalPositionTick {
                tick,
                people: BTreeMap::new(),
            });
        }
        assert_eq!(
            ring.retained(),
            Some((5, MAX_LOCAL_POSITION_TICKS as u64 + 4))
        );
        assert!(ring.sample(4).is_none());
        assert!(ring.sample(5).is_some());
        ring.clear();
        assert_eq!(ring.retained(), None);
    }

    #[test]
    fn unknown_people_are_region_independent() {
        let mut people = BTreeMap::new();
        people.insert(
            1,
            TrackedPerson {
                state: TrackedState::At,
                region: Some(2),
                x: Some(3),
                y: Some(4),
                anchor: Some("rest".into()),
                path: vec![(3, 4)],
            },
        );
        people.insert(
            2,
            TrackedPerson {
                state: TrackedState::Unknown,
                region: None,
                x: None,
                y: None,
                anchor: None,
                path: Vec::new(),
            },
        );
        people.insert(
            3,
            TrackedPerson {
                state: TrackedState::InTransitUnknown,
                region: None,
                x: None,
                y: None,
                anchor: None,
                path: Vec::new(),
            },
        );
        let tick = LocalPositionTick { tick: 3, people };
        let view = tick.region_view(2);
        assert_eq!(view.people.len(), 1);
        assert_eq!(
            view.occupancy,
            vec![TileOccupancy {
                x: 3,
                y: 4,
                count: 1
            }]
        );
        assert_eq!(view.unknown, vec![2]);
        assert_eq!(view.in_transit_unknown, vec![3]);
        assert!(tick.region_view(1).people.is_empty());
        assert_eq!(tick.region_view(1).unknown, vec![2]);
    }
}
