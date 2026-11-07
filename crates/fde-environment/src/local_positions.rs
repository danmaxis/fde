//! Visible local positions for one laboratory region (data wave 3, D5b).
//!
//! An anchor is a presentation projection of a person's canonical identity at
//! one tick: their canonical region, the region's validated [`LocalMap`], their
//! current activity and their declared spawn. It is a pure function of those
//! inputs, so it never enters canonical state, the state hash, a save, an event
//! or the input log, and the same inputs always produce the same tile.
//!
//! Unknown is its own outcome. A canonical `Unknown` position yields no marker,
//! and an in-transit person whose journey is not recorded yields the explicit
//! "in transit, local position unknown" outcome rather than a guessed tile.
//!
//! A* over the walkable tiles uses the accepted traversal cost table and is
//! presentation-only: canonical trip durations keep coming from the runtime's
//! route inputs and never depend on how often a local map is observed.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

pub use fde_types::{LocationId, PersonId};

use crate::laboratory::{LabWorld, Spawn};
use crate::local_map::LocalMap;

/// Version of the anchor rule and the presentation A* contract. A future rule
/// change must bump this version instead of silently rewriting an answer.
pub const LOCAL_POSITIONS_SCHEMA_VERSION: u16 = 1;

/// The canonical activity, mirrored here so the environment addon stays free of
/// a dependency on the canonical core crate. The server maps the core wire
/// names (`work`, `purchase_food`, …) onto this enum, and an unknown future name
/// is treated as no activity (home or rest), never as a guessed place.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActivityKind {
    Eat,
    PurchaseFood,
    Work,
    Rest,
    SeekSafety,
    Socialize,
    ShareInformation,
    Comfort,
    Wellbeing,
}

/// The part of a canonical position that the anchor rule needs. A journey is
/// carried as its recorded path and integer progress so this addon never has to
/// name or copy canonical state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PositionView<'a> {
    KnownAt(LocationId),
    InTransit {
        path: &'a [LocationId],
        duration: u64,
        remaining: u64,
    },
    Unknown,
}

/// Why a marker stands where it does. `Place` carries the declared place kind,
/// so the wire label is `place:market`, `place:generator`, and so on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Anchor {
    Place(String),
    Home,
    Rest,
    Gathering,
    Edge,
    Spawn,
}

impl Anchor {
    pub fn label(&self) -> String {
        match self {
            Self::Place(kind) => format!("place:{kind}"),
            Self::Home => "home".into(),
            Self::Rest => "rest".into(),
            Self::Gathering => "gathering".into(),
            Self::Edge => "edge".into(),
            Self::Spawn => "spawn".into(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalAnchor {
    pub region: LocationId,
    pub x: u32,
    pub y: u32,
    pub anchor: Anchor,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnchorOutcome {
    At(LocalAnchor),
    InTransitUnknown,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// Salt for the stable rest tile. A different salt keeps the home tile and the
/// rest tile of the same person from collapsing onto one tile by design.
const HOME_SALT: u64 = 0x686f_6d65_2d74_696c;
const REST_SALT: u64 = 0x7265_7374_2d74_696c;
const EDGE_SALT: u64 = 0x6564_6765_2d74_696c;

fn mix64(seed: u64, a: u64, b: u64) -> u64 {
    let mut value =
        seed ^ a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn tile_index(local: &LocalMap, x: u32, y: u32) -> Option<usize> {
    if x >= local.width || y >= local.height {
        return None;
    }
    usize::try_from(y)
        .ok()?
        .checked_mul(usize::try_from(local.width).ok()?)?
        .checked_add(usize::try_from(x).ok()?)
}

fn walkable(local: &LocalMap, x: u32, y: u32) -> bool {
    tile_index(local, x, y).is_some_and(|index| local.walkable[index])
}

/// The index of the region a journey occupies at integer progress
/// `(duration - remaining) * (path.len() - 1) / duration`. A zero duration is
/// already at the destination; a remaining longer than the duration is the
/// departure. `u128` keeps the multiplication exact.
pub fn transit_index(path: &[LocationId], duration: u64, remaining: u64) -> Option<usize> {
    let last = path.len().checked_sub(1)?;
    if last == 0 {
        return Some(0);
    }
    let elapsed = duration.saturating_sub(remaining.min(duration));
    let index = if duration == 0 {
        last
    } else {
        usize::try_from(u128::from(elapsed) * u128::from(last as u64) / u128::from(duration))
            .ok()?
    };
    Some(index.min(last))
}

pub fn transit_region(path: &[LocationId], duration: u64, remaining: u64) -> Option<LocationId> {
    path.get(transit_index(path, duration, remaining)?).copied()
}

/// The nearest walkable tile, ties broken by `(y, x)`. A preferred tile that is
/// already walkable is returned unchanged.
fn nearest_walkable(local: &LocalMap, preferred: (u32, u32)) -> Option<(u32, u32)> {
    if local.width == 0 || local.height == 0 {
        return None;
    }
    let preferred = (
        preferred.0.min(local.width - 1),
        preferred.1.min(local.height - 1),
    );
    if walkable(local, preferred.0, preferred.1) {
        return Some(preferred);
    }
    let max = u64::from(local.width) + u64::from(local.height);
    for distance in 1..=max {
        let mut best: Option<(u32, u32)> = None;
        for y in 0..local.height {
            for x in 0..local.width {
                let manhattan =
                    u64::from(x.abs_diff(preferred.0)) + u64::from(y.abs_diff(preferred.1));
                if manhattan != distance || !walkable(local, x, y) {
                    continue;
                }
                let replace = match best {
                    None => true,
                    Some((best_x, best_y)) => (y, x) < (best_y, best_x),
                };
                if replace {
                    best = Some((x, y));
                }
            }
        }
        if best.is_some() {
            return best;
        }
    }
    None
}

/// A stable tile hashed from the person id over the region's walkable tiles, in
/// row-major order.
fn stable_walkable(local: &LocalMap, person: PersonId, salt: u64) -> Option<(u32, u32)> {
    let walkable: Vec<usize> = (0..local.tiles.len())
        .filter(|index| local.walkable[*index])
        .collect();
    if walkable.is_empty() {
        return None;
    }
    let count = u64::try_from(walkable.len()).ok()?;
    let pick = usize::try_from(mix64(salt, person.0, local.region.0) % count).ok()?;
    let index = *walkable.get(pick)?;
    let width = usize::try_from(local.width).ok()?;
    Some(((index % width) as u32, (index / width) as u32))
}

fn first_place(local: &LocalMap) -> Option<&crate::local_map::LocalPlace> {
    local.places.iter().min_by(|a, b| a.id.cmp(&b.id))
}

fn first_place_of_kind<'a>(
    local: &'a LocalMap,
    kind: &str,
) -> Option<&'a crate::local_map::LocalPlace> {
    local
        .places
        .iter()
        .filter(|place| place.kind == kind)
        .min_by(|a, b| a.id.cmp(&b.id))
}

fn home_or_rest(
    local: &LocalMap,
    person: PersonId,
    residence: Option<LocationId>,
    spawn: Option<&Spawn>,
) -> Option<((u32, u32), Anchor)> {
    let spawn_in_region =
        spawn.filter(|spawn| spawn.person == person && spawn.region == local.region);
    match residence {
        // A resident of this region is home, on their spawn tile when it is
        // recorded here, otherwise on a stable home tile hashed from their id.
        Some(residence) if residence == local.region => match spawn_in_region {
            Some(spawn) => {
                nearest_walkable(local, (spawn.x, spawn.y)).map(|tile| (tile, Anchor::Home))
            }
            None => stable_walkable(local, person, HOME_SALT).map(|tile| (tile, Anchor::Home)),
        },
        // A recorded residence elsewhere makes this region a visit: rest, not
        // the visitor's home, even when they still have a spawn here.
        Some(_) => stable_walkable(local, person, REST_SALT).map(|tile| (tile, Anchor::Rest)),
        // No residence record: the previous rule, where the spawn region is home.
        None => match spawn_in_region {
            Some(spawn) => {
                nearest_walkable(local, (spawn.x, spawn.y)).map(|tile| (tile, Anchor::Home))
            }
            None => stable_walkable(local, person, REST_SALT).map(|tile| (tile, Anchor::Rest)),
        },
    }
}

fn preferred_anchor(
    local: &LocalMap,
    person: PersonId,
    activity: Option<ActivityKind>,
    residence: Option<LocationId>,
    spawn: Option<&Spawn>,
) -> Option<((u32, u32), Anchor)> {
    let declared = match activity {
        // Work stands at the region's first declared facility by id.
        Some(ActivityKind::Work) => {
            first_place(local).map(|place| ((place.x, place.y), Anchor::Place(place.kind.clone())))
        }
        // Eating and buying food use a declared market.
        Some(ActivityKind::Eat | ActivityKind::PurchaseFood) => {
            first_place_of_kind(local, "market")
                .map(|place| ((place.x, place.y), Anchor::Place(place.kind.clone())))
        }
        // Social activities share the region's declared gathering spot; the
        // stable BFS below spreads the people who share it.
        Some(ActivityKind::Socialize | ActivityKind::ShareInformation) => {
            local.gathering.map(|tile| (tile, Anchor::Gathering))
        }
        // Rest, comfort, wellbeing, safety and idle use home or the rest tile.
        Some(
            ActivityKind::Rest
            | ActivityKind::Comfort
            | ActivityKind::Wellbeing
            | ActivityKind::SeekSafety,
        )
        | None => home_or_rest(local, person, residence, spawn),
    };
    match declared {
        Some((tile, anchor)) => nearest_walkable(local, tile).map(|tile| (tile, anchor)),
        None => home_or_rest(local, person, residence, spawn),
    }
}

fn region_cell(world: &LabWorld, region: LocationId) -> Option<(i64, i64)> {
    let index = region.0.checked_sub(1)?;
    if index >= u64::from(world.width) * u64::from(world.height) {
        return None;
    }
    let x = i64::try_from(index % u64::from(world.width)).ok()?;
    let y = i64::try_from(index / u64::from(world.width)).ok()?;
    Some((x, y))
}

/// The side of `from` that faces `to`, from the two regions' cells in the world
/// grid. A diagonal neighbour takes the dominant axis; an equal diagonal takes
/// the horizontal one. This is a documented, deterministic tie-break.
fn side_of(world: &LabWorld, from: LocationId, to: LocationId) -> Option<Side> {
    let (from_x, from_y) = region_cell(world, from)?;
    let (to_x, to_y) = region_cell(world, to)?;
    let dx = to_x - from_x;
    let dy = to_y - from_y;
    if dx == 0 && dy == 0 {
        return None;
    }
    if dx.abs() >= dy.abs() {
        Some(if dx > 0 { Side::Right } else { Side::Left })
    } else {
        Some(if dy > 0 { Side::Bottom } else { Side::Top })
    }
}

fn edge_line(local: &LocalMap, side: Side) -> Vec<(u32, u32)> {
    match side {
        Side::Left => (0..local.height).map(|y| (0, y)).collect(),
        Side::Right => (0..local.height)
            .map(|y| (local.width.saturating_sub(1), y))
            .collect(),
        Side::Top => (0..local.width).map(|x| (x, 0)).collect(),
        Side::Bottom => (0..local.width)
            .map(|x| (x, local.height.saturating_sub(1)))
            .collect(),
    }
}

fn edge_tile(
    world: &LabWorld,
    local: &LocalMap,
    person: PersonId,
    path: &[LocationId],
    index: usize,
) -> Option<(u32, u32)> {
    let neighbour = if index + 1 < path.len() {
        Some(path[index + 1])
    } else if index > 0 {
        Some(path[index - 1])
    } else {
        None
    };
    let region = *path.get(index)?;
    let side = neighbour.and_then(|neighbour| side_of(world, region, neighbour));
    let Some(side) = side else {
        // A one-region journey has no facing edge; its stable edge anchor is the
        // nearest walkable tile to the region centre.
        return nearest_walkable(local, (local.width / 2, local.height / 2));
    };
    let candidates: Vec<(u32, u32)> = edge_line(local, side)
        .into_iter()
        .filter(|(x, y)| walkable(local, *x, *y))
        .collect();
    if candidates.is_empty() {
        let (mid_x, mid_y) = match side {
            Side::Left => (0, local.height / 2),
            Side::Right => (local.width.saturating_sub(1), local.height / 2),
            Side::Top => (local.width / 2, 0),
            Side::Bottom => (local.width / 2, local.height.saturating_sub(1)),
        };
        return nearest_walkable(local, (mid_x, mid_y));
    }
    let pick = usize::try_from(
        mix64(EDGE_SALT ^ u64::from(side as u8), person.0, local.region.0)
            % u64::try_from(candidates.len()).ok()?,
    )
    .ok()?;
    candidates.get(pick).copied()
}

/// The anchor of one person at one tick, including the canonical residence
/// record the caller passes in. The addon never reads canonical state itself.
///
/// Residence decides between `home` and `rest` for rest-like activity: a
/// resident of this region is home (on their recorded spawn tile when it is
/// here, otherwise on a stable tile hashed from their id), while a person whose
/// recorded residence is another region rests instead of claiming a home here.
/// A person with no residence record keeps the previous rule, where the spawn
/// region is home.
pub fn anchor_for_resident(
    world: &LabWorld,
    local: &LocalMap,
    person: PersonId,
    position: PositionView<'_>,
    activity: Option<ActivityKind>,
    residence: Option<LocationId>,
    spawn: Option<&Spawn>,
) -> AnchorOutcome {
    match position {
        PositionView::Unknown => AnchorOutcome::Unknown,
        PositionView::KnownAt(region) => {
            if region != local.region {
                return AnchorOutcome::Unknown;
            }
            match preferred_anchor(local, person, activity, residence, spawn) {
                Some((tile, anchor)) => AnchorOutcome::At(LocalAnchor {
                    region,
                    x: tile.0,
                    y: tile.1,
                    anchor,
                }),
                None => AnchorOutcome::Unknown,
            }
        }
        PositionView::InTransit {
            path,
            duration,
            remaining,
        } => {
            let Some(index) = transit_index(path, duration, remaining) else {
                return AnchorOutcome::InTransitUnknown;
            };
            let Some(region) = path.get(index).copied() else {
                return AnchorOutcome::InTransitUnknown;
            };
            if region != local.region {
                return AnchorOutcome::InTransitUnknown;
            }
            match edge_tile(world, local, person, path, index) {
                Some((x, y)) => AnchorOutcome::At(LocalAnchor {
                    region,
                    x,
                    y,
                    anchor: Anchor::Edge,
                }),
                None => AnchorOutcome::InTransitUnknown,
            }
        }
    }
}

/// The previous entry point, for a caller that has no residence record: the
/// same rule with `residence: None` (spawn region means home).
pub fn anchor_for(
    world: &LabWorld,
    local: &LocalMap,
    person: PersonId,
    position: PositionView<'_>,
    activity: Option<ActivityKind>,
    spawn: Option<&Spawn>,
) -> AnchorOutcome {
    anchor_for_resident(world, local, person, position, activity, None, spawn)
}

/// A presentation A* over walkable, 4-connected tiles, weighted by the accepted
/// `traversal_cost`. The heap order `(f, g, y, x)` makes every tie deterministic.
/// The returned path includes both endpoints. Water is never entered.
pub fn astar(local: &LocalMap, from: (u32, u32), to: (u32, u32)) -> Option<Vec<(u32, u32)>> {
    let width = usize::try_from(local.width).ok()?;
    let height = usize::try_from(local.height).ok()?;
    let count = width.checked_mul(height)?;
    let start = tile_index(local, from.0, from.1)?;
    let goal = tile_index(local, to.0, to.1)?;
    if count == 0 || !local.walkable[start] || !local.walkable[goal] {
        return None;
    }
    if start == goal {
        return Some(vec![from]);
    }
    let heuristic = |x: u32, y: u32| -> u32 { x.abs_diff(to.0) + y.abs_diff(to.1) };
    let mut best = vec![u32::MAX; count];
    let mut came_from = vec![usize::MAX; count];
    best[start] = 0;
    let mut queue = BinaryHeap::new();
    queue.push(Reverse((heuristic(from.0, from.1), 0_u32, from.1, from.0)));
    while let Some(Reverse((_, cost, y, x))) = queue.pop() {
        let index = y as usize * width + x as usize;
        if cost != best[index] {
            continue;
        }
        if index == goal {
            let mut path = vec![(x, y)];
            let mut current = index;
            while current != start {
                current = came_from[current];
                if current == usize::MAX {
                    return None;
                }
                path.push(((current % width) as u32, (current / width) as u32));
            }
            path.reverse();
            return Some(path);
        }
        for (dx, dy) in [(-1_i64, 0_i64), (1, 0), (0, -1), (0, 1)] {
            let nx = i64::from(x) + dx;
            let ny = i64::from(y) + dy;
            if nx < 0 || ny < 0 || nx >= i64::from(local.width) || ny >= i64::from(local.height) {
                continue;
            }
            let (nx, ny) = (nx as u32, ny as u32);
            let next = ny as usize * width + nx as usize;
            if !local.walkable[next] {
                continue;
            }
            let step = u32::from(local.traversal_cost[next]);
            if step == 0 {
                continue;
            }
            let next_cost = match cost.checked_add(step) {
                Some(next_cost) => next_cost,
                None => continue,
            };
            if next_cost < best[next] {
                best[next] = next_cost;
                came_from[next] = index;
                queue.push(Reverse((
                    next_cost.saturating_add(heuristic(nx, ny)),
                    next_cost,
                    ny,
                    nx,
                )));
            }
        }
    }
    None
}

/// The total traversal cost of a path, or `None` when it is not a contiguous
/// walkable route. The first tile is the origin and has no entry cost.
pub fn path_cost(local: &LocalMap, path: &[(u32, u32)]) -> Option<u32> {
    let mut total = 0_u32;
    for pair in path.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let dx = from.0.abs_diff(to.0);
        let dy = from.1.abs_diff(to.1);
        if dx + dy != 1 {
            return None;
        }
        let index = tile_index(local, to.0, to.1)?;
        if !local.walkable[index] {
            return None;
        }
        total = total.checked_add(u32::from(local.traversal_cost[index]))?;
    }
    Some(total)
}

fn nearest_free(
    local: &LocalMap,
    preferred: (u32, u32),
    used: &BTreeSet<(u32, u32)>,
) -> Option<(u32, u32)> {
    let max = u64::from(local.width) + u64::from(local.height);
    for distance in 1..=max {
        let mut best: Option<(u32, u32)> = None;
        for y in 0..local.height {
            for x in 0..local.width {
                let manhattan =
                    u64::from(x.abs_diff(preferred.0)) + u64::from(y.abs_diff(preferred.1));
                if manhattan != distance || !walkable(local, x, y) || used.contains(&(x, y)) {
                    continue;
                }
                let replace = match best {
                    None => true,
                    Some((best_x, best_y)) => (y, x) < (best_y, best_x),
                };
                if replace {
                    best = Some((x, y));
                }
            }
        }
        if best.is_some() {
            return best;
        }
    }
    None
}

/// Spread people over the nearest free walkable tiles in stable person-id order.
/// Ties inside one BFS ring are broken by `(y, x)`. The input order never
/// matters, and each person gets a distinct tile when one is reachable.
pub fn spread_anchors(
    local: &LocalMap,
    preferred: &[(PersonId, (u32, u32))],
) -> BTreeMap<PersonId, (u32, u32)> {
    let mut ordered: Vec<(PersonId, (u32, u32))> = preferred.to_vec();
    ordered.sort_by_key(|(person, _)| person.0);
    let mut used = BTreeSet::new();
    let mut result = BTreeMap::new();
    for (person, tile) in ordered {
        let Some(tile) = nearest_walkable(local, tile) else {
            continue;
        };
        let chosen = if used.contains(&tile) {
            nearest_free(local, tile, &used).unwrap_or(tile)
        } else {
            tile
        };
        used.insert(chosen);
        result.insert(person, chosen);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::laboratory::Terrain;
    use crate::local_map::{
        COST_TABLE_VERSION, LOCAL_MAP_SCHEMA_VERSION, LocalMapSource, TerrainSource,
    };

    /// A fully walkable grid so an anchor test never depends on the generator's
    /// terrain: only the residence record and the spawn decide the tile.
    fn local(region: u64) -> LocalMap {
        let width = 6;
        let height = 6;
        let count = usize::try_from(width * height).unwrap();
        LocalMap {
            schema_version: LOCAL_MAP_SCHEMA_VERSION,
            region: LocationId(region),
            width,
            height,
            source: LocalMapSource::Generated,
            terrain_source: TerrainSource::Generated,
            legend: vec![Terrain::Plain],
            tiles: vec![0; count],
            walkable: vec![true; count],
            traversal_cost: vec![1; count],
            places: vec![],
            gathering: Some((2, 2)),
            cost_table_version: COST_TABLE_VERSION,
        }
    }

    fn world() -> LabWorld {
        LabWorld::generate_fde15(7, 30).unwrap()
    }

    fn spawn(person: u64, region: u64, x: u32, y: u32) -> Spawn {
        Spawn {
            person: PersonId(person),
            region: LocationId(region),
            x,
            y,
        }
    }

    fn at(outcome: AnchorOutcome) -> LocalAnchor {
        match outcome {
            AnchorOutcome::At(anchor) => anchor,
            other => panic!("expected a local anchor, got {other:?}"),
        }
    }

    fn rest_like() -> impl Iterator<Item = Option<ActivityKind>> {
        [
            Some(ActivityKind::Rest),
            Some(ActivityKind::Comfort),
            Some(ActivityKind::Wellbeing),
            Some(ActivityKind::SeekSafety),
            None,
        ]
        .into_iter()
    }

    #[test]
    fn a_resident_rests_at_home_on_their_spawn_tile() {
        let world = world();
        let local = local(1);
        let declared = spawn(3, 1, 1, 4);
        for activity in rest_like() {
            let anchor = at(anchor_for_resident(
                &world,
                &local,
                PersonId(3),
                PositionView::KnownAt(LocationId(1)),
                activity,
                Some(LocationId(1)),
                Some(&declared),
            ));
            assert_eq!(anchor.anchor, Anchor::Home, "{activity:?}");
            assert_eq!((anchor.x, anchor.y), (1, 4), "{activity:?}");
        }
    }

    #[test]
    fn a_resident_without_a_spawn_record_gets_a_stable_hashed_home() {
        let world = world();
        let local = local(1);
        let first = at(anchor_for_resident(
            &world,
            &local,
            PersonId(3),
            PositionView::KnownAt(LocationId(1)),
            Some(ActivityKind::Rest),
            Some(LocationId(1)),
            None,
        ));
        let second = at(anchor_for_resident(
            &world,
            &local,
            PersonId(3),
            PositionView::KnownAt(LocationId(1)),
            Some(ActivityKind::Rest),
            Some(LocationId(1)),
            None,
        ));
        assert_eq!(first, second, "the home tile is stable for one person");
        assert_eq!(first.anchor, Anchor::Home);
    }

    #[test]
    fn a_resident_of_another_region_rests_on_a_hashed_rest_tile() {
        let world = world();
        let local = local(1);
        // The person still has a spawn in region 1, but they live in region 2:
        // visiting someone else's region does not make it home.
        let declared = spawn(3, 1, 1, 4);
        for activity in rest_like() {
            let anchor = at(anchor_for_resident(
                &world,
                &local,
                PersonId(3),
                PositionView::KnownAt(LocationId(1)),
                activity,
                Some(LocationId(2)),
                Some(&declared),
            ));
            assert_eq!(anchor.anchor, Anchor::Rest, "{activity:?}");
            assert_ne!((anchor.x, anchor.y), (1, 4), "{activity:?} uses no spawn");
        }
    }

    #[test]
    fn without_a_residence_record_the_previous_rule_is_unchanged() {
        let world = world();
        let local = local(1);
        let declared = spawn(3, 1, 1, 4);
        let home = at(anchor_for_resident(
            &world,
            &local,
            PersonId(3),
            PositionView::KnownAt(LocationId(1)),
            Some(ActivityKind::Rest),
            None,
            Some(&declared),
        ));
        assert_eq!(home.anchor, Anchor::Home);
        assert_eq!((home.x, home.y), (1, 4));

        let rest = at(anchor_for_resident(
            &world,
            &local,
            PersonId(3),
            PositionView::KnownAt(LocationId(1)),
            Some(ActivityKind::Rest),
            None,
            None,
        ));
        assert_eq!(rest.anchor, Anchor::Rest);
    }

    #[test]
    fn social_activity_anchors_on_the_map_gathering_spot() {
        let world = world();
        let local = local(1);
        for activity in [ActivityKind::Socialize, ActivityKind::ShareInformation] {
            for residence in [Some(LocationId(1)), Some(LocationId(2)), None] {
                let anchor = at(anchor_for_resident(
                    &world,
                    &local,
                    PersonId(3),
                    PositionView::KnownAt(LocationId(1)),
                    Some(activity),
                    residence,
                    None,
                ));
                assert_eq!(anchor.anchor, Anchor::Gathering, "{activity:?}");
                assert_eq!((anchor.x, anchor.y), (2, 2), "{activity:?}");
            }
        }
    }
}
