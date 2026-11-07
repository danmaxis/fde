//! Synthetic tile geometry and Tiled conversion belong to this addon, not core.
//! Features and facility labels never credit stocks or manufacture capacities.
use std::collections::{BTreeMap, BTreeSet};

use fde_environment_api::{
    Availability, EnvironmentSnapshot, Facility, OBSERVATION_SCHEMA_VERSION, Opportunity,
    Provenance,
};
use fde_types::{LocationId, PersonId, Quantity, Tick};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::local_map::{LocalMap, MAX_AUTHORED_LOCAL_TILES, MAX_LOCAL_TILES};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LabWorldError {
    InvalidGeometry,
    InvalidPlacement,
    InvalidTile,
    InvalidProperties,
    Unsupported,
    Overflow,
    Capacity,
    InvalidJson,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Terrain {
    Plain,
    Forest,
    Mountain,
    River,
    Rural,
    Urban,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Spawn {
    pub person: PersonId,
    pub region: LocationId,
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FacilityPlacement {
    pub id: String,
    pub kind: String,
    pub region: LocationId,
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "WorldWire")]
pub struct LabWorld {
    pub schema_version: u16,
    pub source: String,
    pub seed: Option<u64>,
    pub width: u32,
    pub height: u32,
    pub quadrant_size: u32,
    pub cells: Vec<Terrain>,
    pub facilities: Vec<FacilityPlacement>,
    pub spawns: Vec<Spawn>,
    /// Authored `local:<region>` Tiled layers, one `quadrant_size`² grid each.
    /// Empty for every generated map and for Tiled maps without local layers,
    /// so their wire form is byte-identical to the earlier documents.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub local_terrain: BTreeMap<LocationId, Vec<Terrain>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorldWire {
    schema_version: u16,
    source: String,
    seed: Option<u64>,
    width: u32,
    height: u32,
    quadrant_size: u32,
    cells: Vec<Terrain>,
    facilities: Vec<FacilityPlacement>,
    spawns: Vec<Spawn>,
    #[serde(default)]
    local_terrain: BTreeMap<LocationId, Vec<Terrain>>,
}

impl TryFrom<WorldWire> for LabWorld {
    type Error = String;
    fn try_from(wire: WorldWire) -> Result<Self, Self::Error> {
        let map = Self {
            schema_version: wire.schema_version,
            source: wire.source,
            seed: wire.seed,
            width: wire.width,
            height: wire.height,
            quadrant_size: wire.quadrant_size,
            cells: wire.cells,
            facilities: wire.facilities,
            spawns: wire.spawns,
            local_terrain: wire.local_terrain,
        };
        map.validate().map_err(|error| format!("{error:?}"))?;
        Ok(map)
    }
}

impl LabWorld {
    pub fn validate(&self) -> Result<(), LabWorldError> {
        if self.schema_version != 1 {
            return Err(LabWorldError::Unsupported);
        }
        let count = u64::from(self.width)
            .checked_mul(u64::from(self.height))
            .ok_or(LabWorldError::Overflow)?;
        if count == 0
            || self.quadrant_size == 0
            || usize::try_from(count).ok() != Some(self.cells.len())
        {
            return Err(LabWorldError::InvalidGeometry);
        }
        if !matches!(self.source.as_str(), "generated.v1" | "tiled-json.v1") {
            return Err(LabWorldError::Unsupported);
        }
        self.validate_authored_limits(count)?;
        let valid = |region: LocationId, x, y| {
            region.0 > 0 && region.0 <= count && x < self.quadrant_size && y < self.quadrant_size
        };
        let mut actors = BTreeSet::new();
        for spawn in &self.spawns {
            if spawn.person.0 == 0
                || !actors.insert(spawn.person)
                || !valid(spawn.region, spawn.x, spawn.y)
            {
                return Err(LabWorldError::InvalidPlacement);
            }
        }
        let mut facilities = BTreeSet::new();
        for facility in &self.facilities {
            if facility.id.trim().is_empty()
                || facility.kind.trim().is_empty()
                || !facilities.insert(&facility.id)
                || !valid(facility.region, facility.x, facility.y)
            {
                return Err(LabWorldError::InvalidPlacement);
            }
        }
        Ok(())
    }

    /// Authored local layers obey the same limits as a generated grid: every
    /// layer is `quadrant_size`², a layer may not exceed `MAX_LOCAL_TILES`, the
    /// total may not exceed `MAX_AUTHORED_LOCAL_TILES`, and a region is within
    /// the world map. All checks run before any derivation allocates a grid.
    fn validate_authored_limits(&self, regions: u64) -> Result<(), LabWorldError> {
        if self.local_terrain.is_empty() {
            return Ok(());
        }
        let tiles = u64::from(self.quadrant_size)
            .checked_mul(u64::from(self.quadrant_size))
            .ok_or(LabWorldError::Overflow)?;
        if tiles > MAX_LOCAL_TILES {
            return Err(LabWorldError::Unsupported);
        }
        let tiles = usize::try_from(tiles).map_err(|_| LabWorldError::Overflow)?;
        let mut total = 0_u64;
        for (region, terrain) in &self.local_terrain {
            if region.0 == 0 || region.0 > regions {
                return Err(LabWorldError::InvalidPlacement);
            }
            if terrain.len() != tiles {
                return Err(LabWorldError::InvalidGeometry);
            }
            total = total
                .checked_add(u64::try_from(terrain.len()).map_err(|_| LabWorldError::Overflow)?)
                .ok_or(LabWorldError::Overflow)?;
            if total > MAX_AUTHORED_LOCAL_TILES {
                return Err(LabWorldError::Capacity);
            }
        }
        Ok(())
    }

    /// Version-one laboratory fixture: tile geometry has no economic authority.
    pub fn generate(seed: u64, population: usize) -> Result<Self, LabWorldError> {
        let terrains = [
            Terrain::Plain,
            Terrain::Forest,
            Terrain::Mountain,
            Terrain::River,
            Terrain::Rural,
            Terrain::Urban,
        ];
        let mut cells = Vec::new();
        for index in 0..24_u64 * 24 {
            let mut value = seed.wrapping_add(index).wrapping_add(0x9e3779b97f4a7c15);
            value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
            value ^= value >> 31;
            cells.push(terrains[(value % 6) as usize]);
        }
        cells[0] = Terrain::Urban;
        let mut spawns = Vec::new();
        spawns
            .try_reserve_exact(population)
            .map_err(|_| LabWorldError::Capacity)?;
        for index in 0..population {
            let index = u64::try_from(index).map_err(|_| LabWorldError::Overflow)?;
            spawns.push(Spawn {
                person: PersonId(index.checked_add(1).ok_or(LabWorldError::Overflow)?),
                region: LocationId(1),
                x: (index % 32) as u32,
                y: ((index / 32) % 32) as u32,
            });
        }
        let map = Self {
            schema_version: 1,
            source: "generated.v1".into(),
            seed: Some(seed),
            width: 24,
            height: 24,
            quadrant_size: 32,
            cells,
            spawns,
            local_terrain: BTreeMap::new(),
            facilities: vec![FacilityPlacement {
                id: "market".into(),
                kind: "market".into(),
                region: LocationId(1),
                x: 16,
                y: 16,
            }],
        };
        map.validate()?;
        Ok(map)
    }

    /// Connected FDE-15 geometry. Logical region IDs are stable fixture
    /// identities: generator 1, market 2, court 3. These labels and coordinates
    /// project existing runtime entities; they do not create stocks or routes.
    pub fn generate_fde15(seed: u64, population: usize) -> Result<Self, LabWorldError> {
        let mut map = Self::generate(seed, population)?;
        map.cells[0] = Terrain::Urban;
        map.cells[1] = Terrain::Urban;
        map.cells[2] = Terrain::Urban;
        for spawn in &mut map.spawns {
            spawn.region = match spawn.person.0 {
                1 | 2 => LocationId(1),
                4 => LocationId(3),
                _ => LocationId(2),
            };
            spawn.x = 4 + ((spawn.person.0 - 1) % 24) as u32;
            spawn.y = 4 + (((spawn.person.0 - 1) / 24) % 24) as u32;
        }
        map.facilities = vec![
            FacilityPlacement {
                id: "generator-directorate".into(),
                kind: "generator".into(),
                region: LocationId(1),
                x: 8,
                y: 8,
            },
            FacilityPlacement {
                id: "market-cooperative".into(),
                kind: "market".into(),
                region: LocationId(2),
                x: 16,
                y: 16,
            },
            FacilityPlacement {
                id: "district-court".into(),
                kind: "court".into(),
                region: LocationId(3),
                x: 24,
                y: 24,
            },
        ];
        map.validate()?;
        Ok(map)
    }

    /// Convert finite orthogonal, embedded-tileset Tiled JSON. Missing semantic
    /// properties are errors; terrain is never inferred from a color or image.
    /// The map as the polled state snapshot carries it. Authored local tiles
    /// are read per region from the local-map route, so the snapshot names the
    /// authored regions instead of inlining up to `MAX_AUTHORED_LOCAL_TILES`
    /// tiles. A map without authored layers serializes exactly as before.
    pub fn snapshot_view(&self) -> Value {
        let mut view = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Value::Object(fields) = &mut view {
            fields.remove("local_terrain");
            if !self.local_terrain.is_empty() {
                let regions: Vec<u64> = self.local_terrain.keys().map(|region| region.0).collect();
                fields.insert("authored_local_regions".into(), Value::from(regions));
            }
        }
        view
    }

    pub fn from_tiled_json(json: &str) -> Result<Self, LabWorldError> {
        let value: Value = serde_json::from_str(json).map_err(|_| LabWorldError::InvalidJson)?;
        if value["type"] != "map"
            || value["orientation"] != "orthogonal"
            || value["infinite"] != false
        {
            return Err(LabWorldError::Unsupported);
        }
        let width = positive(&value["width"])?;
        let height = positive(&value["height"])?;
        let tile_width = positive(&value["tilewidth"])?;
        let tile_height = positive(&value["tileheight"])?;
        let map_properties = properties(&value)?;
        let quadrant_size = positive(
            map_properties
                .get("fde.quadrant_size")
                .copied()
                .ok_or(LabWorldError::InvalidProperties)?,
        )?;
        let mut terrains = BTreeMap::new();
        for tileset in value["tilesets"]
            .as_array()
            .ok_or(LabWorldError::InvalidTile)?
        {
            if tileset.get("source").is_some() {
                return Err(LabWorldError::Unsupported);
            }
            let first = positive(&tileset["firstgid"])?;
            for tile in tileset["tiles"]
                .as_array()
                .ok_or(LabWorldError::InvalidTile)?
            {
                let id = u32::try_from(tile["id"].as_u64().ok_or(LabWorldError::InvalidTile)?)
                    .map_err(|_| LabWorldError::Overflow)?;
                let gid = first
                    .checked_add(id)
                    .filter(|gid| *gid < 0x1000_0000)
                    .ok_or(LabWorldError::Overflow)?;
                let tile_properties = properties(tile)?;
                let terrain: Terrain = serde_json::from_value(
                    (*tile_properties
                        .get("fde.terrain")
                        .ok_or(LabWorldError::InvalidProperties)?)
                    .clone(),
                )
                .map_err(|_| LabWorldError::InvalidTile)?;
                if terrains.insert(gid, terrain).is_some() {
                    return Err(LabWorldError::InvalidTile);
                }
            }
        }
        let mut map = Self {
            schema_version: 1,
            source: "tiled-json.v1".into(),
            seed: None,
            width,
            height,
            quadrant_size,
            cells: vec![],
            facilities: vec![],
            spawns: vec![],
            local_terrain: BTreeMap::new(),
        };
        let region_count = u64::from(width)
            .checked_mul(u64::from(height))
            .ok_or(LabWorldError::Overflow)?;
        let authored_tiles = u64::from(quadrant_size)
            .checked_mul(u64::from(quadrant_size))
            .ok_or(LabWorldError::Overflow)?;
        let mut authored_total = 0_u64;
        let mut saw_terrain = false;
        for layer in value["layers"]
            .as_array()
            .ok_or(LabWorldError::InvalidGeometry)?
        {
            for offset in ["x", "y", "offsetx", "offsety"] {
                if layer
                    .get(offset)
                    .is_some_and(|value| value.as_f64() != Some(0.0))
                {
                    return Err(LabWorldError::Unsupported);
                }
            }
            if layer["type"] == "tilelayer" {
                let name = layer["name"].as_str().unwrap_or("");
                if name == "terrain" {
                    if saw_terrain || layer["width"] != width || layer["height"] != height {
                        return Err(LabWorldError::InvalidGeometry);
                    }
                    saw_terrain = true;
                    for gid in layer["data"].as_array().ok_or(LabWorldError::Unsupported)? {
                        let gid = gid
                            .as_u64()
                            .filter(|gid| *gid < 0x1000_0000)
                            .ok_or(LabWorldError::Unsupported)?;
                        let gid = u32::try_from(gid).map_err(|_| LabWorldError::Overflow)?;
                        map.cells
                            .push(*terrains.get(&gid).ok_or(LabWorldError::InvalidTile)?);
                    }
                } else if let Some(region) = name.strip_prefix("local:") {
                    // Limits are checked from the declared size before the
                    // layer's terrain vector is allocated.
                    if authored_tiles > MAX_LOCAL_TILES {
                        return Err(LabWorldError::Unsupported);
                    }
                    let region = region
                        .parse::<u64>()
                        .ok()
                        .filter(|region| *region > 0 && *region <= region_count)
                        .ok_or(LabWorldError::InvalidPlacement)?;
                    if layer["width"] != quadrant_size || layer["height"] != quadrant_size {
                        return Err(LabWorldError::InvalidGeometry);
                    }
                    if map.local_terrain.contains_key(&LocationId(region)) {
                        return Err(LabWorldError::InvalidGeometry);
                    }
                    authored_total = authored_total
                        .checked_add(authored_tiles)
                        .ok_or(LabWorldError::Overflow)?;
                    if authored_total > MAX_AUTHORED_LOCAL_TILES {
                        return Err(LabWorldError::Capacity);
                    }
                    let data = layer["data"].as_array().ok_or(LabWorldError::Unsupported)?;
                    let count =
                        usize::try_from(authored_tiles).map_err(|_| LabWorldError::Overflow)?;
                    if data.len() != count {
                        return Err(LabWorldError::InvalidGeometry);
                    }
                    let mut layer_terrain = Vec::new();
                    layer_terrain
                        .try_reserve_exact(count)
                        .map_err(|_| LabWorldError::Capacity)?;
                    for gid in data {
                        let gid = gid
                            .as_u64()
                            .filter(|gid| *gid < 0x1000_0000)
                            .ok_or(LabWorldError::Unsupported)?;
                        let gid = u32::try_from(gid).map_err(|_| LabWorldError::Overflow)?;
                        layer_terrain.push(*terrains.get(&gid).ok_or(LabWorldError::InvalidTile)?);
                    }
                    map.local_terrain.insert(LocationId(region), layer_terrain);
                }
            } else if layer["type"] == "objectgroup" {
                for object in layer["objects"]
                    .as_array()
                    .ok_or(LabWorldError::InvalidPlacement)?
                {
                    let class = object
                        .get("class")
                        .or_else(|| object.get("type"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if !matches!(class, "spawn" | "facility") {
                        continue;
                    }
                    let props = properties(object)?;
                    let x = coordinate(&object["x"])?;
                    let y = coordinate(&object["y"])?;
                    if x % u64::from(tile_width) != 0 || y % u64::from(tile_height) != 0 {
                        return Err(LabWorldError::InvalidPlacement);
                    }
                    let region_x = x / u64::from(tile_width);
                    let region_y = y / u64::from(tile_height);
                    if region_x >= u64::from(width) || region_y >= u64::from(height) {
                        return Err(LabWorldError::InvalidPlacement);
                    }
                    let region = LocationId(
                        region_y
                            .checked_mul(u64::from(width))
                            .and_then(|v| v.checked_add(region_x))
                            .and_then(|v| v.checked_add(1))
                            .ok_or(LabWorldError::Overflow)?,
                    );
                    let local = |name| {
                        props
                            .get(name)
                            .and_then(|value| value.as_u64())
                            .and_then(|value| u32::try_from(value).ok())
                            .ok_or(LabWorldError::InvalidPlacement)
                    };
                    let (x, y) = (local("fde.local_x")?, local("fde.local_y")?);
                    if class == "spawn" {
                        let id = props
                            .get("fde.person_id")
                            .and_then(|value| value.as_u64())
                            .ok_or(LabWorldError::InvalidPlacement)?;
                        map.spawns.push(Spawn {
                            person: PersonId(id),
                            region,
                            x,
                            y,
                        });
                    } else {
                        let id = object["name"]
                            .as_str()
                            .ok_or(LabWorldError::InvalidPlacement)?
                            .to_owned();
                        let kind = props
                            .get("fde.kind")
                            .and_then(|value| value.as_str())
                            .ok_or(LabWorldError::InvalidPlacement)?
                            .to_owned();
                        map.facilities.push(FacilityPlacement {
                            id,
                            kind,
                            region,
                            x,
                            y,
                        });
                    }
                }
            } else if layer["type"] == "group" {
                return Err(LabWorldError::Unsupported);
            }
        }
        map.validate()?;
        validate_authored_local(&map)?;
        Ok(map)
    }

    pub fn snapshot(
        &self,
        tick: Tick,
        lifetime: u64,
    ) -> Result<EnvironmentSnapshot, LabWorldError> {
        self.validate()?;
        let expires_at = tick.checked_add(lifetime).ok_or(LabWorldError::Overflow)?;
        let provenance = Provenance {
            source_id: format!("laboratory:{}", self.source),
            source_game: "synthetic-laboratory".into(),
            observed_at: tick,
            expires_at,
            scope: "laboratory-map".into(),
            confidence: 1000,
            schema_version: OBSERVATION_SCHEMA_VERSION,
        };
        let known = |value| Availability::Known {
            value,
            provenance: provenance.clone(),
        };
        let locations = self
            .spawns
            .iter()
            .map(|spawn| (spawn.person, known(spawn.region)))
            .collect();
        let mut opportunities = BTreeMap::new();
        let mut facilities = BTreeMap::new();
        let mut travel_costs = BTreeMap::new();
        for (index, terrain) in self.cells.iter().enumerate() {
            let id = LocationId(u64::try_from(index).map_err(|_| LabWorldError::Overflow)? + 1);
            let potential = match terrain {
                Terrain::River => Some("potential.raw_water"),
                Terrain::Forest => Some("potential.wood"),
                Terrain::Mountain => Some("potential.ore"),
                Terrain::Rural => Some("potential.food"),
                _ => None,
            };
            opportunities.insert(
                id,
                Availability::Known {
                    value: potential
                        .into_iter()
                        .map(|descriptor| Opportunity {
                            descriptor: descriptor.into(),
                            quantity: None,
                        })
                        .collect(),
                    provenance: provenance.clone(),
                },
            );
            facilities.insert(
                id,
                Availability::Known {
                    value: self
                        .facilities
                        .iter()
                        .filter(|facility| facility.region == id)
                        .map(|facility| Facility {
                            descriptor: format!("{}:{}", facility.kind, facility.id),
                            capacity: None,
                        })
                        .collect(),
                    provenance: provenance.clone(),
                },
            );
            let x = index % self.width as usize;
            let y = index / self.width as usize;
            let mut edges = BTreeMap::new();
            if *terrain != Terrain::River {
                for (dx, dy) in [(-1_i64, 0_i64), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if nx < 0
                        || ny < 0
                        || nx >= i64::from(self.width)
                        || ny >= i64::from(self.height)
                    {
                        continue;
                    }
                    let target = ny as usize * self.width as usize + nx as usize;
                    let cost = match self.cells[target] {
                        Terrain::River => continue,
                        Terrain::Forest => 2_000,
                        Terrain::Mountain => 5_000,
                        _ => 1_000,
                    };
                    edges.insert(
                        LocationId(target as u64 + 1),
                        Availability::Known {
                            value: Quantity::from_scaled(cost).ok_or(LabWorldError::Overflow)?,
                            provenance: provenance.clone(),
                        },
                    );
                }
            }
            travel_costs.insert(id, edges);
        }
        let snapshot = EnvironmentSnapshot {
            locations: Some(locations),
            travel_costs: Some(travel_costs),
            opportunities: Some(opportunities),
            facilities: Some(facilities),
            ..EnvironmentSnapshot::default()
        };
        snapshot
            .validate()
            .map_err(|_| LabWorldError::InvalidGeometry)?;
        Ok(snapshot)
    }
}

/// Authored local layers are checked against the facilities they declare at
/// import: a facility on authored water or disconnected places is refused here,
/// never moved during generation. The check reuses the derivation's own rules,
/// so generation and import can never disagree about walkability or connection.
fn validate_authored_local(map: &LabWorld) -> Result<(), LabWorldError> {
    let regions: Vec<LocationId> = map.local_terrain.keys().copied().collect();
    for region in regions {
        let local = LocalMap::generate(map, region).map_err(|error| match error {
            crate::local_map::LocalMapError::Overflow => LabWorldError::Overflow,
            _ => LabWorldError::InvalidGeometry,
        })?;
        local.validate(map).map_err(|error| match error {
            crate::local_map::LocalMapError::Overflow => LabWorldError::Overflow,
            crate::local_map::LocalMapError::NotWalkable
            | crate::local_map::LocalMapError::Disconnected
            | crate::local_map::LocalMapError::InvalidPlacement => LabWorldError::InvalidPlacement,
            _ => LabWorldError::InvalidGeometry,
        })?;
    }
    Ok(())
}

fn positive(value: &Value) -> Result<u32, LabWorldError> {
    value
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0)
        .ok_or(LabWorldError::InvalidGeometry)
}

/// Tiled may spell grid-aligned pixels as 32.0. Convert only exact, safe
/// integral values; floating point never enters the canonical map state.
fn coordinate(value: &Value) -> Result<u64, LabWorldError> {
    if let Some(value) = value.as_u64() {
        return Ok(value);
    }
    value
        .as_f64()
        .filter(|value| {
            value.is_finite()
                && *value >= 0.0
                && *value <= 9_007_199_254_740_991.0
                && value.fract() == 0.0
        })
        .map(|value| value as u64)
        .ok_or(LabWorldError::InvalidPlacement)
}

fn properties(value: &Value) -> Result<BTreeMap<String, &Value>, LabWorldError> {
    let mut result = BTreeMap::new();
    if let Some(properties) = value.get("properties") {
        for property in properties
            .as_array()
            .ok_or(LabWorldError::InvalidProperties)?
        {
            let name = property["name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .ok_or(LabWorldError::InvalidProperties)?;
            if result
                .insert(
                    name.to_owned(),
                    property
                        .get("value")
                        .ok_or(LabWorldError::InvalidProperties)?,
                )
                .is_some()
            {
                return Err(LabWorldError::InvalidProperties);
            }
        }
    }
    Ok(result)
}
