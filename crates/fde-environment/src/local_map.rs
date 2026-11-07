//! On-demand local tile maps for one laboratory region (data wave 3, D5a).
//!
//! A [`LocalMap`] is presentation-only: it is derived from the validated
//! [`LabWorld`] and never enters canonical state, the state hash, an event or a
//! replay document. The derivation is a pure function of the map seed, the
//! region id, the region terrain, its world neighbours and its declared
//! facilities, so the same inputs always produce the same grid.
//!
//! The traversal cost table is versioned with the local schema:
//! plain, rural and urban cost 1; forest 2; mountain 4; a ford or bridge 3;
//! river water is not walkable. These costs drive presentation routing only.

pub use fde_types::LocationId;
use serde::{Deserialize, Serialize};

use crate::laboratory::{FacilityPlacement, LabWorld, LabWorldError, Terrain};

/// Wire schema of a local map. Cost table version 1 is the table in the module
/// documentation; a future cost change must bump the schema, not rewrite it.
pub const LOCAL_MAP_SCHEMA_VERSION: u16 = 1;
/// Version of the accepted traversal cost table.
pub const COST_TABLE_VERSION: u16 = 1;
/// Largest local grid the addon derives, equal to the browser renderer's
/// 65536-tile view budget. A declared quadrant beyond it is unsupported, and it
/// is refused before anything is allocated.
pub const MAX_LOCAL_TILES: u64 = 65_536;
/// Largest total of authored local tiles one Tiled map may declare across every
/// `local:<region>` layer: sixteen full local grids. Checked while parsing,
/// before a layer is allocated, so a hostile document cannot exhaust memory
/// with many layers.
pub const MAX_AUTHORED_LOCAL_TILES: u64 = 1_048_576;

/// Fixed salt for a Tiled map (`seed: None`): the effective seed is
/// `mix64(TILED_SEED_SALT, region, 0)`, documented so a replay can be rebuilt.
pub const TILED_SEED_SALT: u64 = 0x7469_6c65_642d_7631;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum LocalMapSource {
    #[serde(rename = "generated-local.v1")]
    Generated,
    #[serde(rename = "uniform.v1")]
    Uniform,
}

/// Where the local grid's terrain came from. A generated grid comes from the
/// seeded derivation; an authored grid is the Tiled `local:<region>` layer used
/// verbatim. This is wire metadata only: neither source has canonical authority.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainSource {
    #[default]
    Generated,
    Authored,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LocalPlace {
    pub id: String,
    pub kind: String,
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LocalMap {
    pub schema_version: u16,
    pub region: LocationId,
    pub width: u32,
    pub height: u32,
    pub source: LocalMapSource,
    /// Whether `tiles` came from the seeded derivation or an authored Tiled
    /// layer. Older servers omit it; deserialization then reads `generated`.
    #[serde(default)]
    pub terrain_source: TerrainSource,
    /// Every accepted terrain, in a stable index order. `tiles` indexes it.
    pub legend: Vec<Terrain>,
    pub tiles: Vec<u8>,
    pub walkable: Vec<bool>,
    /// `0` is explicit "not applicable" and only appears when walkable is false.
    pub traversal_cost: Vec<u8>,
    /// The facilities declared in this region, sorted by id.
    pub places: Vec<LocalPlace>,
    /// The walkable tile nearest the integer centroid of `places`, or of the
    /// region centre when there are no places, ties broken by `(y, x)`. `None`
    /// only when the region has no walkable tile.
    #[serde(
        default,
        serialize_with = "serialize_gathering",
        deserialize_with = "deserialize_gathering"
    )]
    pub gathering: Option<(u32, u32)>,
    pub cost_table_version: u16,
}

/// Wire form of the gathering tile: `{"x":…,"y":…}` or `null`. The tuple keeps
/// the derivation integer-only; this keeps the documented object shape.
fn serialize_gathering<S>(gathering: &Option<(u32, u32)>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    match gathering {
        Some((x, y)) => {
            use serde::ser::SerializeStruct;
            let mut value = serializer.serialize_struct("gathering", 2)?;
            value.serialize_field("x", x)?;
            value.serialize_field("y", y)?;
            value.end()
        }
        None => serializer.serialize_none(),
    }
}

fn deserialize_gathering<'de, D>(deserializer: D) -> Result<Option<(u32, u32)>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    struct WireGathering {
        x: u32,
        y: u32,
    }
    let value = Option::<WireGathering>::deserialize(deserializer)?;
    Ok(value.map(|value| (value.x, value.y)))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LocalMapError {
    Unsupported,
    InvalidGeometry,
    InvalidRegion,
    InvalidPlacement,
    NotWalkable,
    Disconnected,
    NoCrossing,
    RiverDiscontinuous,
    EdgeMismatch,
    Overflow,
}

/// The accepted laboratory cost table. `crossing` marks a walkable river tile
/// (a ford or bridge). An impassable river tile has no traversal cost.
pub fn traversal_cost(terrain: Terrain, crossing: bool) -> Option<u8> {
    match (terrain, crossing) {
        (Terrain::River, false) => None,
        (Terrain::River, true) => Some(3),
        (Terrain::Plain | Terrain::Rural | Terrain::Urban, _) => Some(1),
        (Terrain::Forest, _) => Some(2),
        (Terrain::Mountain, _) => Some(4),
    }
}

/// The effective seed for one region. A generated map uses its own seed; a
/// Tiled map has none, so the documented salt and the region id derive one.
pub fn effective_seed(seed: Option<u64>, region: LocationId) -> u64 {
    match seed {
        Some(seed) => seed,
        None => mix64(TILED_SEED_SALT, region.0, 0),
    }
}

fn mix64(seed: u64, a: u64, b: u64) -> u64 {
    let mut value =
        seed ^ a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

/// Width of the band that blends toward a world neighbour. It grows with the
/// quadrant but stays bounded, so the region's own terrain still dominates.
fn blend_width(size: u32) -> u32 {
    (size / 8).clamp(1, 4)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// The nearest side, with a fixed tie-break order. Corners therefore belong to
/// the left or right edge before the top or bottom one.
fn nearest_side(x: u32, y: u32, width: u32, height: u32) -> Side {
    let (left, right) = (x, width - 1 - x);
    let (top, bottom) = (y, height - 1 - y);
    if left <= right && left <= top && left <= bottom {
        Side::Left
    } else if right <= top && right <= bottom {
        Side::Right
    } else if top <= bottom {
        Side::Top
    } else {
        Side::Bottom
    }
}

fn neighbour_terrain(world: &LabWorld, region: LocationId, side: Side) -> Option<Terrain> {
    let index = region.0.checked_sub(1)?;
    let x = index % u64::from(world.width);
    let y = index / u64::from(world.width);
    let (nx, ny) = match side {
        Side::Left => (x.checked_sub(1)?, y),
        Side::Right => (x.checked_add(1).filter(|x| *x < u64::from(world.width))?, y),
        Side::Top => (x, y.checked_sub(1)?),
        Side::Bottom => (
            x,
            y.checked_add(1).filter(|y| *y < u64::from(world.height))?,
        ),
    };
    let target = ny
        .checked_mul(u64::from(world.width))
        .and_then(|value| value.checked_add(nx))?;
    world.cells.get(usize::try_from(target).ok()?).copied()
}

/// A neighbouring river contributes its bank, never stray water: the only water
/// in a region is its own continuous band, so the band stays one component.
fn edge_terrain(terrain: Terrain) -> Terrain {
    if terrain == Terrain::River {
        Terrain::Plain
    } else {
        terrain
    }
}

fn tile_index(width: u32, x: u32, y: u32) -> usize {
    (y as usize)
        .wrapping_mul(width as usize)
        .wrapping_add(x as usize)
}

impl LocalMap {
    /// Derive the local map for `region` from the validated world.
    pub fn generate(world: &LabWorld, region: LocationId) -> Result<Self, LocalMapError> {
        world.validate()?;
        let width = world.quadrant_size;
        if width == 0 {
            return Err(LocalMapError::InvalidGeometry);
        }
        let height = width;
        let count = u64::from(width)
            .checked_mul(u64::from(height))
            .ok_or(LocalMapError::Overflow)?;
        if count > MAX_LOCAL_TILES {
            return Err(LocalMapError::Unsupported);
        }
        let index = region
            .0
            .checked_sub(1)
            .ok_or(LocalMapError::InvalidRegion)?;
        if index >= u64::from(world.width) * u64::from(world.height) {
            return Err(LocalMapError::InvalidRegion);
        }
        let own = world
            .cells
            .get(usize::try_from(index).map_err(|_| LocalMapError::Overflow)?)
            .copied()
            .ok_or(LocalMapError::InvalidRegion)?;
        let seed = effective_seed(world.seed, region);
        let legend = vec![
            Terrain::Plain,
            Terrain::Forest,
            Terrain::Mountain,
            Terrain::River,
            Terrain::Rural,
            Terrain::Urban,
        ];
        let tile_capacity = usize::try_from(count).map_err(|_| LocalMapError::Overflow)?;
        let authored = world.local_terrain.get(&region);
        // Authored terrain is explicit: no blend toward neighbours and no
        // invented river band. A generated region derives both from the world.
        let mut terrain = match authored {
            Some(layer) => {
                if layer.len() != tile_capacity {
                    return Err(LocalMapError::InvalidGeometry);
                }
                layer.clone()
            }
            None => {
                // A river region's local ground is its bank; the water is an
                // explicit band. Every other region is mostly its own terrain.
                let base = edge_terrain(own);
                let blend = blend_width(width);
                let mut terrain = vec![base; tile_capacity];
                for y in 0..height {
                    for x in 0..width {
                        let position = tile_index(width, x, y);
                        let distance = x.min(width - 1 - x).min(y).min(height - 1 - y);
                        let side = nearest_side(x, y, width, height);
                        let Some(neighbour) = neighbour_terrain(world, region, side) else {
                            continue;
                        };
                        let neighbour = edge_terrain(neighbour);
                        if distance == 0 {
                            terrain[position] = neighbour;
                        } else if distance < blend {
                            let strength = u64::from(blend - distance);
                            let roll = mix64(seed, region.0, position as u64) % u64::from(blend);
                            if roll < strength {
                                terrain[position] = neighbour;
                            }
                        }
                    }
                }
                terrain
            }
        };

        let mut crossing = vec![false; tile_capacity];
        if authored.is_none() && own == Terrain::River {
            let thickness = (height / 8).max(1);
            let start = if height > thickness + 4 {
                2 + (mix64(seed, region.0, 0x5eed) % u64::from(height - thickness - 3)) as u32
            } else {
                height.saturating_sub(thickness) / 2
            };
            let end = (start + thickness).min(height);
            for y in start..end {
                for x in 0..width {
                    terrain[tile_index(width, x, y)] = Terrain::River;
                }
            }
            let cross_x = if width > 2 {
                1 + (mix64(seed, region.0, 0xc0de) % u64::from(width - 2)) as u32
            } else {
                width / 2
            };
            for y in start..end {
                crossing[tile_index(width, cross_x, y)] = true;
            }
        }

        let mut places: Vec<LocalPlace> = world
            .facilities
            .iter()
            .filter(|facility| facility.region == region)
            .map(|facility| LocalPlace {
                id: facility.id.clone(),
                kind: facility.kind.clone(),
                x: facility.x,
                y: facility.y,
            })
            .collect();
        places.sort_by(|a, b| a.id.cmp(&b.id));
        let mut walkable: Vec<bool> = (0..tile_capacity)
            .map(|position| terrain[position] != Terrain::River || crossing[position])
            .collect();
        if authored.is_none() {
            for place in &places {
                let position = tile_index(width, place.x, place.y);
                walkable[position] = true;
                if terrain[position] == Terrain::River {
                    crossing[position] = true;
                }
            }
            // Connect the declared facilities over walkable tiles with a
            // deterministic horizontal-then-vertical corridor. The chain is ordered
            // by position and id, so the same facilities always carve the same path.
            let mut chain: Vec<&LocalPlace> = places.iter().collect();
            chain.sort_by(|a, b| (a.y, a.x, &a.id).cmp(&(b.y, b.x, &b.id)));
            for pair in chain.windows(2) {
                carve_corridor(
                    &mut walkable,
                    &mut crossing,
                    &terrain,
                    width,
                    pair[0],
                    pair[1],
                );
            }
        }

        let costs: Vec<u8> = (0..tile_capacity)
            .map(|position| {
                if !walkable[position] {
                    return 0;
                }
                let terrain = terrain[position];
                traversal_cost(terrain, terrain == Terrain::River).unwrap_or(1)
            })
            .collect();
        let gathering = gathering_tile(width, height, &walkable, &places);
        let tiles = terrain
            .iter()
            .map(|terrain| {
                u8::try_from(
                    legend
                        .iter()
                        .position(|entry| entry == terrain)
                        .unwrap_or(0),
                )
                .map_err(|_| LocalMapError::Overflow)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            schema_version: LOCAL_MAP_SCHEMA_VERSION,
            region,
            width,
            height,
            source: LocalMapSource::Generated,
            terrain_source: if authored.is_some() {
                TerrainSource::Authored
            } else {
                TerrainSource::Generated
            },
            legend,
            tiles,
            walkable,
            traversal_cost: costs,
            places,
            gathering,
            cost_table_version: COST_TABLE_VERSION,
        })
    }

    /// Check every documented invariant against the world it was derived from.
    pub fn validate(&self, world: &LabWorld) -> Result<(), LocalMapError> {
        world.validate()?;
        if self.schema_version != LOCAL_MAP_SCHEMA_VERSION
            || self.cost_table_version != COST_TABLE_VERSION
        {
            return Err(LocalMapError::Unsupported);
        }
        let count = u64::from(world.width)
            .checked_mul(u64::from(world.height))
            .ok_or(LocalMapError::Overflow)?;
        let index = self
            .region
            .0
            .checked_sub(1)
            .ok_or(LocalMapError::InvalidRegion)?;
        if index >= count {
            return Err(LocalMapError::InvalidRegion);
        }
        let region = self.region;
        if self.width != world.quadrant_size || self.height != world.quadrant_size {
            return Err(LocalMapError::InvalidGeometry);
        }
        let own = world
            .cells
            .get(usize::try_from(index).map_err(|_| LocalMapError::Overflow)?)
            .copied()
            .ok_or(LocalMapError::InvalidRegion)?;
        let tile_count = u64::from(self.width)
            .checked_mul(u64::from(self.height))
            .ok_or(LocalMapError::Overflow)?;
        let tile_count = usize::try_from(tile_count).map_err(|_| LocalMapError::Overflow)?;
        if self.legend.is_empty()
            || self
                .legend
                .iter()
                .enumerate()
                .any(|(i, terrain)| self.legend[..i].contains(terrain))
            || self.tiles.len() != tile_count
            || self.walkable.len() != tile_count
            || self.traversal_cost.len() != tile_count
        {
            return Err(LocalMapError::InvalidGeometry);
        }
        for position in 0..tile_count {
            let Some(terrain) = self.legend.get(self.tiles[position] as usize) else {
                return Err(LocalMapError::InvalidGeometry);
            };
            let cost = self.traversal_cost[position];
            if self.walkable[position] {
                if traversal_cost(*terrain, *terrain == Terrain::River) != Some(cost) {
                    return Err(LocalMapError::NotWalkable);
                }
            } else if cost != 0 {
                return Err(LocalMapError::NotWalkable);
            }
        }

        // An authored grid is the Tiled layer verbatim; a generated grid must be
        // the one the seeded derivation would build. Neither may claim the other.
        match (self.terrain_source, world.local_terrain.get(&region)) {
            (TerrainSource::Generated, None) => {}
            (TerrainSource::Authored, Some(layer)) => {
                if layer.len() != tile_count
                    || self
                        .tiles
                        .iter()
                        .enumerate()
                        .any(|(position, tile)| self.legend[*tile as usize] != layer[position])
                {
                    return Err(LocalMapError::InvalidGeometry);
                }
            }
            _ => return Err(LocalMapError::InvalidGeometry),
        }

        let mut expected: Vec<&FacilityPlacement> = world
            .facilities
            .iter()
            .filter(|facility| facility.region == region)
            .collect();
        expected.sort_by(|a, b| a.id.cmp(&b.id));
        if self.places.len() != expected.len() {
            return Err(LocalMapError::InvalidPlacement);
        }
        for (place, facility) in self.places.iter().zip(expected) {
            if place.id != facility.id
                || place.kind != facility.kind
                || place.x != facility.x
                || place.y != facility.y
                || place.x >= self.width
                || place.y >= self.height
            {
                return Err(LocalMapError::InvalidPlacement);
            }
            if !self.walkable[tile_index(self.width, place.x, place.y)] {
                return Err(LocalMapError::NotWalkable);
            }
        }
        if !places_connected(self) {
            return Err(LocalMapError::Disconnected);
        }
        // The gathering tile is a documented derivation, not free metadata: a
        // map whose tile is not the one its grid implies is refused.
        if gathering_tile(self.width, self.height, &self.walkable, &self.places) != self.gathering {
            return Err(LocalMapError::InvalidPlacement);
        }

        if own == Terrain::River && self.terrain_source == TerrainSource::Generated {
            let water: Vec<usize> = (0..tile_count)
                .filter(|position| self.legend[self.tiles[*position] as usize] == Terrain::River)
                .collect();
            if water.is_empty() {
                return Err(LocalMapError::NoCrossing);
            }
            if !water.iter().any(|position| self.walkable[*position]) {
                return Err(LocalMapError::NoCrossing);
            }
            if !one_component(self, &water) {
                return Err(LocalMapError::RiverDiscontinuous);
            }
        }

        if self.terrain_source == TerrainSource::Generated {
            for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
                let Some(neighbour) = neighbour_terrain(world, region, side) else {
                    continue;
                };
                let neighbour = edge_terrain(neighbour);
                for (x, y) in outer_line(self.width, self.height, side) {
                    let terrain = self.legend[self.tiles[tile_index(self.width, x, y)] as usize];
                    if terrain != neighbour && !(own == Terrain::River && terrain == Terrain::River)
                    {
                        return Err(LocalMapError::EdgeMismatch);
                    }
                }
            }
        }
        Ok(())
    }
}

/// The walkable tile nearest the integer centroid of `places` (or the grid
/// centre when there are none), ties broken by `(y, x)`. `None` only when no
/// tile is walkable.
fn gathering_tile(
    width: u32,
    height: u32,
    walkable: &[bool],
    places: &[LocalPlace],
) -> Option<(u32, u32)> {
    if width == 0 || height == 0 {
        return None;
    }
    let preferred = if places.is_empty() {
        (width / 2, height / 2)
    } else {
        let count = u128::try_from(places.len()).ok()?;
        let sum_x: u128 = places.iter().map(|place| u128::from(place.x)).sum();
        let sum_y: u128 = places.iter().map(|place| u128::from(place.y)).sum();
        (
            u32::try_from(sum_x / count).ok()?,
            u32::try_from(sum_y / count).ok()?,
        )
    };
    nearest_walkable_tile(width, height, walkable, preferred)
}

/// The nearest walkable tile, ties broken by `(y, x)`; a preferred tile that is
/// already walkable is returned unchanged.
fn nearest_walkable_tile(
    width: u32,
    height: u32,
    walkable: &[bool],
    preferred: (u32, u32),
) -> Option<(u32, u32)> {
    let index = |x: u32, y: u32| {
        (y as usize)
            .wrapping_mul(width as usize)
            .wrapping_add(x as usize)
    };
    let preferred = (preferred.0.min(width - 1), preferred.1.min(height - 1));
    if walkable.get(index(preferred.0, preferred.1)).copied() != Some(true) {
        let max = u64::from(width) + u64::from(height);
        for distance in 1..=max {
            let mut best: Option<(u32, u32)> = None;
            for y in 0..height {
                for x in 0..width {
                    let manhattan =
                        u64::from(x.abs_diff(preferred.0)) + u64::from(y.abs_diff(preferred.1));
                    if manhattan != distance || walkable.get(index(x, y)).copied() != Some(true) {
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
        return None;
    }
    Some(preferred)
}

fn carve_corridor(
    walkable: &mut [bool],
    crossing: &mut [bool],
    terrain: &[Terrain],
    width: u32,
    from: &LocalPlace,
    to: &LocalPlace,
) {
    let (first, last) = if from.x <= to.x {
        (from.x, to.x)
    } else {
        (to.x, from.x)
    };
    for x in first..=last {
        let position = tile_index(width, x, from.y);
        walkable[position] = true;
        if terrain[position] == Terrain::River {
            crossing[position] = true;
        }
    }
    let (first, last) = if from.y <= to.y {
        (from.y, to.y)
    } else {
        (to.y, from.y)
    };
    for y in first..=last {
        let position = tile_index(width, to.x, y);
        walkable[position] = true;
        if terrain[position] == Terrain::River {
            crossing[position] = true;
        }
    }
}

fn places_connected(map: &LocalMap) -> bool {
    let Some(first) = map.places.first() else {
        return true;
    };
    let mut seen = vec![false; map.tiles.len()];
    let mut queue = vec![(first.x, first.y)];
    seen[tile_index(map.width, first.x, first.y)] = true;
    while let Some((x, y)) = queue.pop() {
        for (dx, dy) in [(-1_i64, 0_i64), (1, 0), (0, -1), (0, 1)] {
            let (nx, ny) = (i64::from(x) + dx, i64::from(y) + dy);
            if nx < 0 || ny < 0 || nx >= i64::from(map.width) || ny >= i64::from(map.height) {
                continue;
            }
            let position = tile_index(map.width, nx as u32, ny as u32);
            if map.walkable[position] && !seen[position] {
                seen[position] = true;
                queue.push((nx as u32, ny as u32));
            }
        }
    }
    map.places
        .iter()
        .all(|place| seen[tile_index(map.width, place.x, place.y)])
}

fn one_component(map: &LocalMap, positions: &[usize]) -> bool {
    let Some(first) = positions.first().copied() else {
        return true;
    };
    let mut seen = vec![false; map.tiles.len()];
    let mut queue = vec![first];
    seen[first] = true;
    while let Some(position) = queue.pop() {
        let x = position % map.width as usize;
        let y = position / map.width as usize;
        for (dx, dy) in [(-1_i64, 0_i64), (1, 0), (0, -1), (0, 1)] {
            let (nx, ny) = (x as i64 + dx, y as i64 + dy);
            if nx < 0 || ny < 0 || nx >= i64::from(map.width) || ny >= i64::from(map.height) {
                continue;
            }
            let next = tile_index(map.width, nx as u32, ny as u32);
            if !seen[next] && map.legend[map.tiles[next] as usize] == Terrain::River {
                seen[next] = true;
                queue.push(next);
            }
        }
    }
    positions.iter().all(|position| seen[*position])
}

/// The outer line of one side without its two corners, which two sides share.
fn outer_line(width: u32, height: u32, side: Side) -> Vec<(u32, u32)> {
    match side {
        Side::Left => (1..height.saturating_sub(1)).map(|y| (0, y)).collect(),
        Side::Right => (1..height.saturating_sub(1))
            .map(|y| (width.saturating_sub(1), y))
            .collect(),
        Side::Top => (1..width.saturating_sub(1)).map(|x| (x, 0)).collect(),
        Side::Bottom => (1..width.saturating_sub(1))
            .map(|x| (x, height.saturating_sub(1)))
            .collect(),
    }
}

impl From<LabWorldError> for LocalMapError {
    fn from(_: LabWorldError) -> Self {
        LocalMapError::InvalidGeometry
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Terrain; 6] = [
        Terrain::Plain,
        Terrain::Forest,
        Terrain::Mountain,
        Terrain::River,
        Terrain::Rural,
        Terrain::Urban,
    ];

    fn world(
        seed: Option<u64>,
        width: u32,
        height: u32,
        quadrant_size: u32,
        cells: Vec<Terrain>,
        facilities: Vec<FacilityPlacement>,
    ) -> LabWorld {
        LabWorld {
            schema_version: 1,
            source: if seed.is_some() {
                "generated.v1".into()
            } else {
                "tiled-json.v1".into()
            },
            seed,
            width,
            height,
            quadrant_size,
            cells,
            facilities,
            spawns: vec![],
            local_terrain: Default::default(),
        }
    }

    fn place(id: &str, kind: &str, region: u64, x: u32, y: u32) -> FacilityPlacement {
        FacilityPlacement {
            id: id.into(),
            kind: kind.into(),
            region: LocationId(region),
            x,
            y,
        }
    }

    fn connected(map: &LocalMap) -> bool {
        let Some(first) = map.places.first() else {
            return true;
        };
        let mut seen = vec![false; map.tiles.len()];
        let mut queue = vec![(first.x, first.y)];
        seen[(first.y * map.width + first.x) as usize] = true;
        while let Some((x, y)) = queue.pop() {
            for (dx, dy) in [(-1_i64, 0_i64), (1, 0), (0, -1), (0, 1)] {
                let (nx, ny) = (i64::from(x) + dx, i64::from(y) + dy);
                if nx < 0 || ny < 0 || nx >= i64::from(map.width) || ny >= i64::from(map.height) {
                    continue;
                }
                let index = ny as usize * map.width as usize + nx as usize;
                if map.walkable[index] && !seen[index] {
                    seen[index] = true;
                    queue.push((nx as u32, ny as u32));
                }
            }
        }
        map.places
            .iter()
            .all(|place| seen[(place.y * map.width + place.x) as usize])
    }

    #[test]
    fn generation_is_deterministic_and_seed_sensitive() {
        let map = LabWorld::generate(42011, 6).unwrap();
        let first = LocalMap::generate(&map, LocationId(1)).unwrap();
        let second = LocalMap::generate(&map, LocationId(1)).unwrap();
        assert_eq!(first, second);
        first.validate(&map).unwrap();

        let other = LabWorld::generate(42012, 6).unwrap();
        let third = LocalMap::generate(&other, LocationId(1)).unwrap();
        assert_ne!(first, third);
        third.validate(&other).unwrap();
    }

    #[test]
    fn a_generated_map_matches_the_quadrant_and_keeps_facilities_walkable() {
        let map = LabWorld::generate_fde15(7, 30).unwrap();
        for region in [1_u64, 2, 3] {
            let local = LocalMap::generate(&map, LocationId(region)).unwrap();
            local.validate(&map).unwrap();
            assert_eq!(
                (local.width, local.height),
                (map.quadrant_size, map.quadrant_size)
            );
            assert_eq!(
                local.tiles.len(),
                usize::try_from(local.width * local.height).unwrap()
            );
            assert_eq!(local.schema_version, LOCAL_MAP_SCHEMA_VERSION);
            assert_eq!(local.cost_table_version, COST_TABLE_VERSION);
            assert_eq!(local.source, LocalMapSource::Generated);
            assert!(connected(&local), "region {region} places are disconnected");
            for facility in map
                .facilities
                .iter()
                .filter(|facility| facility.region == LocationId(region))
            {
                let place = local
                    .places
                    .iter()
                    .find(|place| place.id == facility.id)
                    .expect("every declared facility is a local place");
                let index = (place.y * local.width + place.x) as usize;
                assert!(local.walkable[index], "{} must be walkable", facility.id);
            }
            for (index, walkable) in local.walkable.iter().enumerate() {
                let cost = local.traversal_cost[index];
                if *walkable {
                    assert!((1..=4).contains(&cost), "walkable cost at {index}");
                } else {
                    assert_eq!(cost, 0, "impassable cost at {index}");
                }
            }
        }
    }

    #[test]
    fn a_river_region_has_a_continuous_band_with_a_crossing() {
        let map = world(
            Some(9),
            1,
            1,
            32,
            vec![Terrain::River],
            vec![place("ferry", "market", 1, 20, 20)],
        );
        let local = LocalMap::generate(&map, LocationId(1)).unwrap();
        local.validate(&map).unwrap();
        let river: Vec<usize> = local
            .tiles
            .iter()
            .enumerate()
            .filter(|(_, index)| local.legend[**index as usize] == Terrain::River)
            .map(|(index, _)| index)
            .collect();
        assert!(!river.is_empty(), "a river region records a water band");
        assert!(
            river.iter().any(|index| local.walkable[*index]),
            "a river region has at least one ford or bridge"
        );
        // Every recorded water tile is reachable from every other over water.
        let mut seen = vec![false; local.tiles.len()];
        let mut queue = vec![river[0]];
        seen[river[0]] = true;
        while let Some(index) = queue.pop() {
            let x = index % local.width as usize;
            let y = index / local.width as usize;
            for (dx, dy) in [(-1_i64, 0_i64), (1, 0), (0, -1), (0, 1)] {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx < 0 || ny < 0 || nx >= i64::from(local.width) || ny >= i64::from(local.height)
                {
                    continue;
                }
                let next = ny as usize * local.width as usize + nx as usize;
                if local.legend[local.tiles[next] as usize] == Terrain::River && !seen[next] {
                    seen[next] = true;
                    queue.push(next);
                }
            }
        }
        assert!(
            river.iter().all(|index| seen[*index]),
            "the water band is continuous"
        );
    }

    #[test]
    fn edge_tiles_blend_toward_the_recorded_neighbours() {
        let map = world(
            Some(3),
            2,
            2,
            8,
            vec![
                Terrain::Plain,
                Terrain::Forest,
                Terrain::Mountain,
                Terrain::River,
            ],
            vec![],
        );
        let local = LocalMap::generate(&map, LocationId(1)).unwrap();
        local.validate(&map).unwrap();
        for y in 1..local.height - 1 {
            let index = (y * local.width + local.width - 1) as usize;
            assert_eq!(
                local.legend[local.tiles[index] as usize],
                Terrain::Forest,
                "right edge y={y} takes the right neighbour"
            );
        }
        for x in 1..local.width - 1 {
            let index = ((local.height - 1) * local.width + x) as usize;
            assert_eq!(
                local.legend[local.tiles[index] as usize],
                Terrain::Mountain,
                "bottom edge x={x} takes the bottom neighbour"
            );
        }

        let river = LocalMap::generate(&map, LocationId(4)).unwrap();
        river.validate(&map).unwrap();
        for y in 1..river.height - 1 {
            let index = (y * river.width) as usize;
            let terrain = river.legend[river.tiles[index] as usize];
            assert!(
                terrain == Terrain::Mountain || terrain == Terrain::River,
                "left edge y={y} is the neighbour bank or the region's own band"
            );
        }
    }

    #[test]
    fn a_tiled_map_uses_the_documented_region_seed() {
        let tiled = world(None, 1, 1, 32, vec![Terrain::Plain], vec![]);
        let first = LocalMap::generate(&tiled, LocationId(1)).unwrap();
        let second = LocalMap::generate(&tiled, LocationId(1)).unwrap();
        assert_eq!(first, second);
        assert_eq!(
            effective_seed(None, LocationId(1)),
            effective_seed(None, LocationId(1))
        );
        assert_ne!(
            effective_seed(None, LocationId(1)),
            effective_seed(None, LocationId(2))
        );

        let mut generated = tiled.clone();
        generated.seed = Some(effective_seed(None, LocationId(1)));
        generated.source = "generated.v1".into();
        let rebuilt = LocalMap::generate(&generated, LocationId(1)).unwrap();
        assert_eq!(first, rebuilt);
    }

    #[test]
    fn an_oversized_quadrant_is_refused_before_allocating() {
        // A Tiled map may declare any `fde.quadrant_size`; a GET must never
        // allocate size² tiles beyond the renderer's 65536-tile budget.
        let map = world(None, 1, 1, 257, vec![Terrain::Plain], vec![]);
        assert_eq!(
            LocalMap::generate(&map, LocationId(1)),
            Err(LocalMapError::Unsupported)
        );
        let map = world(None, 1, 1, u32::MAX, vec![Terrain::Plain], vec![]);
        assert_eq!(
            LocalMap::generate(&map, LocationId(1)),
            Err(LocalMapError::Unsupported)
        );
        let map = world(None, 1, 1, 256, vec![Terrain::Plain], vec![]);
        assert!(LocalMap::generate(&map, LocationId(1)).is_ok());
    }

    #[test]
    fn an_unknown_region_is_refused() {
        let map = LabWorld::generate(1, 2).unwrap();
        assert_eq!(
            LocalMap::generate(&map, LocationId(0)),
            Err(LocalMapError::InvalidRegion)
        );
        assert_eq!(
            LocalMap::generate(&map, LocationId(u64::from(map.width * map.height) + 1)),
            Err(LocalMapError::InvalidRegion)
        );
    }

    #[test]
    fn the_cost_table_is_the_accepted_one() {
        assert_eq!(traversal_cost(Terrain::Plain, false), Some(1));
        assert_eq!(traversal_cost(Terrain::Rural, false), Some(1));
        assert_eq!(traversal_cost(Terrain::Urban, false), Some(1));
        assert_eq!(traversal_cost(Terrain::Forest, false), Some(2));
        assert_eq!(traversal_cost(Terrain::Mountain, false), Some(4));
        assert_eq!(traversal_cost(Terrain::River, false), None);
        assert_eq!(traversal_cost(Terrain::River, true), Some(3));
    }

    #[test]
    fn every_region_of_a_generated_world_validates() {
        let map = LabWorld::generate(42, 8).unwrap();
        let count = u64::from(map.width) * u64::from(map.height);
        for region in 1..=count {
            let local = LocalMap::generate(&map, LocationId(region))
                .unwrap_or_else(|error| panic!("region {region}: {error:?}"));
            local
                .validate(&map)
                .unwrap_or_else(|error| panic!("region {region}: {error:?}"));
        }
    }

    #[test]
    fn the_legend_covers_every_accepted_terrain() {
        let map = LabWorld::generate(5, 2).unwrap();
        let local = LocalMap::generate(&map, LocationId(1)).unwrap();
        for terrain in ALL {
            assert!(local.legend.contains(&terrain), "{terrain:?} in the legend");
        }
    }

    #[test]
    fn the_gathering_tile_is_nearest_the_integer_centroid_of_the_places() {
        let map = world(
            Some(11),
            1,
            1,
            8,
            vec![Terrain::Plain],
            vec![place("a", "market", 1, 0, 0), place("b", "court", 1, 4, 4)],
        );
        let local = LocalMap::generate(&map, LocationId(1)).unwrap();
        local.validate(&map).unwrap();
        assert_eq!(local.gathering, Some((2, 2)));
    }

    #[test]
    fn the_gathering_tile_falls_back_to_the_region_centre_without_places() {
        let map = world(Some(12), 1, 1, 8, vec![Terrain::Plain], vec![]);
        let local = LocalMap::generate(&map, LocationId(1)).unwrap();
        local.validate(&map).unwrap();
        assert_eq!(local.gathering, Some((4, 4)));
    }

    #[test]
    fn the_gathering_tile_is_the_nearest_walkable_tile_tied_by_y_then_x() {
        let map = LabWorld::generate(13, 4).unwrap();
        for region in 1..=16 {
            let local = LocalMap::generate(&map, LocationId(region)).unwrap();
            let Some((chosen_x, chosen_y)) = local.gathering else {
                panic!("region {region} has a walkable tile");
            };
            let index = (chosen_y * local.width + chosen_x) as usize;
            assert!(
                local.walkable[index],
                "region {region} gathering is walkable"
            );
            let preferred = match local.places.is_empty() {
                true => (local.width / 2, local.height / 2),
                false => {
                    let count = u64::try_from(local.places.len()).unwrap();
                    let sum_x: u64 = local.places.iter().map(|place| u64::from(place.x)).sum();
                    let sum_y: u64 = local.places.iter().map(|place| u64::from(place.y)).sum();
                    ((sum_x / count) as u32, (sum_y / count) as u32)
                }
            };
            let distance = |x: u32, y: u32| {
                u64::from(x.abs_diff(preferred.0)) + u64::from(y.abs_diff(preferred.1))
            };
            let best = u64::from(chosen_x.abs_diff(preferred.0))
                + u64::from(chosen_y.abs_diff(preferred.1));
            for y in 0..local.height {
                for x in 0..local.width {
                    if !local.walkable[(y * local.width + x) as usize] {
                        continue;
                    }
                    assert!(
                        distance(x, y) > best
                            || (distance(x, y) == best && (y, x) >= (chosen_y, chosen_x)),
                        "region {region}: ({x},{y}) beats the gathering tile"
                    );
                }
            }
        }
    }

    #[test]
    fn a_gathering_tile_needs_a_walkable_tile() {
        assert_eq!(gathering_tile(4, 4, &[false; 16], &[]), None);
        assert_eq!(gathering_tile(0, 0, &[], &[]), None);
    }

    #[test]
    fn validation_refuses_a_gathering_tile_that_is_not_the_derived_one() {
        let map = LabWorld::generate(14, 2).unwrap();
        let mut local = LocalMap::generate(&map, LocationId(1)).unwrap();
        local.gathering = Some((0, 0));
        assert!(local.validate(&map).is_err());
        let mut local = LocalMap::generate(&map, LocationId(1)).unwrap();
        local.gathering = None;
        assert!(
            local.validate(&map).is_err(),
            "None is only for no walkable tile"
        );
    }

    #[test]
    fn the_gathering_field_has_the_documented_wire_form() {
        let map = world(Some(15), 1, 1, 8, vec![Terrain::Plain], vec![]);
        let mut local = LocalMap::generate(&map, LocationId(1)).unwrap();
        let value = serde_json::to_value(&local).unwrap();
        assert_eq!(value["gathering"], serde_json::json!({"x": 4, "y": 4}));
        local.gathering = None;
        let value = serde_json::to_value(&local).unwrap();
        assert_eq!(value["gathering"], serde_json::Value::Null);
        let parsed: LocalMap = serde_json::from_value(value).unwrap();
        assert_eq!(parsed.gathering, None);
    }
}
