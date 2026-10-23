use std::collections::{BTreeMap, BTreeSet};

use fde_environment_api::{
    Availability, EnvironmentSnapshot, OBSERVATION_SCHEMA_VERSION, Provenance, ValidationError,
};
use fde_types::{LocationId, Quantity, Tick};
use serde::{Deserialize, Serialize};

const MANIFEST_SCHEMA_VERSION: u16 = 1;
const OBSERVATION_LIFETIME: u64 = 100;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LocationMapping {
    ids: BTreeMap<String, LocationId>,
    next_id: u64,
}

impl Default for LocationMapping {
    fn default() -> Self {
        Self {
            ids: BTreeMap::new(),
            next_id: 1,
        }
    }
}

impl LocationMapping {
    pub fn get(&self, external_id: &str) -> Option<LocationId> {
        self.ids.get(external_id).copied()
    }
    pub fn ids(&self) -> &BTreeMap<String, LocationId> {
        &self.ids
    }
    fn validate(&self) -> Result<(), GraphError> {
        let mut seen = BTreeSet::new();
        let mut max = 0;
        for (external, id) in &self.ids {
            validate_id(external, "location")?;
            if !seen.insert(*id) {
                return Err(GraphError::InvalidMapping);
            }
            max = max.max(id.0);
        }
        if self.next_id == 0 || self.next_id <= max {
            return Err(GraphError::InvalidMapping);
        }
        Ok(())
    }
    fn assign(&mut self, external: &str) -> Result<LocationId, GraphError> {
        if let Some(id) = self.ids.get(external) {
            return Ok(*id);
        }
        let id = LocationId(self.next_id);
        self.next_id = self.next_id.checked_add(1).ok_or(GraphError::IdExhausted)?;
        self.ids.insert(external.to_owned(), id);
        Ok(id)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SemanticLocation {
    pub external_id: String,
    pub id: LocationId,
    pub kind: String,
    pub name: String,
    pub position: Option<serde_json::Value>,
    pub provenance: Provenance,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SemanticEdge {
    pub external_id: String,
    pub from: LocationId,
    pub to: LocationId,
    pub cost: u64,
    pub unit: String,
    pub bidirectional: bool,
    pub mode: Option<String>,
    pub blocked: bool,
    pub provenance: Provenance,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TravelPlan {
    /// Empty when the complete graph establishes that no route exists.
    pub locations: Vec<LocationId>,
    /// Stable manifest edge IDs, in traversal order.
    pub route_ids: Vec<String>,
    pub total_cost: u64,
    pub unit: String,
}

impl TravelPlan {
    pub fn is_reachable(&self) -> bool {
        !self.locations.is_empty()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Manifest {
    schema_version: u16,
    source: String,
    map_mode: String,
    #[serde(default)]
    disclaimer: Option<String>,
    locations: Vec<LocationInput>,
    edges: Vec<EdgeInput>,
    #[serde(default)]
    capabilities: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct LocationInput {
    id: String,
    kind: String,
    name: String,
    position: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct EdgeInput {
    id: String,
    from: String,
    to: String,
    cost: u64,
    unit: String,
    #[serde(default)]
    mode: Option<String>,
    bidirectional: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct SemanticGraph {
    mapping: LocationMapping,
    locations: BTreeMap<LocationId, SemanticLocation>,
    edges: BTreeMap<String, SemanticEdge>,
    source: String,
    cost_unit: String,
    capabilities: BTreeMap<String, String>,
    complete: bool,
    supported: bool,
    actor_locations: BTreeMap<String, LocationId>,
    incident_references: BTreeMap<LocationId, BTreeSet<String>>,
    provenance: Provenance,
}

#[derive(Deserialize)]
struct SemanticGraphWire {
    mapping: LocationMapping,
    locations: BTreeMap<LocationId, SemanticLocation>,
    edges: BTreeMap<String, SemanticEdge>,
    source: String,
    cost_unit: String,
    capabilities: BTreeMap<String, String>,
    complete: bool,
    supported: bool,
    actor_locations: BTreeMap<String, LocationId>,
    incident_references: BTreeMap<LocationId, BTreeSet<String>>,
    provenance: Provenance,
}

impl From<SemanticGraphWire> for SemanticGraph {
    fn from(wire: SemanticGraphWire) -> Self {
        Self {
            mapping: wire.mapping,
            locations: wire.locations,
            edges: wire.edges,
            source: wire.source,
            cost_unit: wire.cost_unit,
            capabilities: wire.capabilities,
            complete: wire.complete,
            supported: wire.supported,
            actor_locations: wire.actor_locations,
            incident_references: wire.incident_references,
            provenance: wire.provenance,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GraphError {
    InvalidJson(String),
    UnsupportedSchema(u16),
    UnsupportedMapMode(String),
    EmptyField(&'static str),
    DuplicateId(String),
    UnresolvedLocation(String),
    MixedCostUnits,
    CostOverflow,
    IdExhausted,
    InvalidMapping,
    InvalidProfile,
    UnknownEdge(String),
    UnknownLocation(String),
    LocationReferenced(String),
    InvalidProvenance(ValidationError),
    FutureObservation,
}

#[derive(Clone, Copy)]
enum EdgeTime {
    Current,
    Observed,
    Any,
}

fn validate_id(id: &str, kind: &'static str) -> Result<(), GraphError> {
    if id.trim().is_empty() {
        Err(GraphError::EmptyField(kind))
    } else {
        Ok(())
    }
}

fn manifest_from_json(json: &str) -> Result<Manifest, GraphError> {
    let manifest: Manifest =
        serde_json::from_str(json).map_err(|error| GraphError::InvalidJson(error.to_string()))?;
    if manifest.schema_version != MANIFEST_SCHEMA_VERSION {
        return Err(GraphError::UnsupportedSchema(manifest.schema_version));
    }
    if manifest.map_mode != "semantic_graph" {
        return Err(GraphError::UnsupportedMapMode(manifest.map_mode));
    }
    validate_id(&manifest.source, "source")?;
    let mut locations = BTreeSet::new();
    for location in &manifest.locations {
        validate_id(&location.id, "location id")?;
        validate_id(&location.kind, "location kind")?;
        validate_id(&location.name, "location name")?;
        if !locations.insert(location.id.as_str()) {
            return Err(GraphError::DuplicateId(location.id.clone()));
        }
    }
    let mut edges = BTreeSet::new();
    let mut cost_unit: Option<&str> = None;
    let mut total_edge_cost = 0u64;
    for edge in &manifest.edges {
        validate_id(&edge.id, "edge id")?;
        validate_id(&edge.unit, "cost unit")?;
        if !edges.insert(edge.id.as_str()) {
            return Err(GraphError::DuplicateId(edge.id.clone()));
        }
        if !locations.contains(edge.from.as_str()) {
            return Err(GraphError::UnresolvedLocation(edge.from.clone()));
        }
        if !locations.contains(edge.to.as_str()) {
            return Err(GraphError::UnresolvedLocation(edge.to.clone()));
        }
        if cost_unit.is_some_and(|unit| unit != edge.unit) {
            return Err(GraphError::MixedCostUnits);
        }
        if i64::try_from(edge.cost)
            .ok()
            .and_then(|cost| cost.checked_mul(Quantity::SCALE))
            .and_then(Quantity::from_scaled)
            .is_none()
        {
            return Err(GraphError::CostOverflow);
        }
        cost_unit = Some(&edge.unit);
        total_edge_cost = total_edge_cost
            .checked_add(edge.cost)
            .ok_or(GraphError::CostOverflow)?;
    }
    if i64::try_from(total_edge_cost)
        .ok()
        .and_then(|cost| cost.checked_mul(Quantity::SCALE))
        .and_then(Quantity::from_scaled)
        .is_none()
    {
        return Err(GraphError::CostOverflow);
    }
    let _ = manifest.disclaimer;
    Ok(manifest)
}

impl SemanticGraph {
    pub fn from_manifest(
        json: &str,
        persisted_mapping: Option<LocationMapping>,
        now: Tick,
    ) -> Result<Self, GraphError> {
        let manifest = manifest_from_json(json)?;
        let mut mapping = persisted_mapping.unwrap_or_default();
        mapping.validate()?;
        let expires_at = now
            .checked_add(OBSERVATION_LIFETIME)
            .unwrap_or(Tick::new(u64::MAX));
        let provenance = Provenance {
            source_id: manifest.source.clone(),
            source_game: "semantic_graph_manifest".into(),
            observed_at: now,
            expires_at,
            scope: "semantic_graph".into(),
            confidence: 1000,
            schema_version: OBSERVATION_SCHEMA_VERSION,
        };
        provenance
            .validate()
            .map_err(GraphError::InvalidProvenance)?;
        let mut locations = BTreeMap::new();
        for input in manifest.locations {
            let id = mapping.assign(&input.id)?;
            locations.insert(
                id,
                SemanticLocation {
                    external_id: input.id,
                    id,
                    kind: input.kind,
                    name: input.name,
                    position: input.position,
                    provenance: provenance.clone(),
                },
            );
        }
        let cost_unit = manifest
            .edges
            .first()
            .map(|edge| edge.unit.clone())
            .unwrap_or_else(|| "abstract_cost".into());
        let mut edges = BTreeMap::new();
        for input in manifest.edges {
            let from = mapping
                .get(&input.from)
                .ok_or_else(|| GraphError::UnresolvedLocation(input.from.clone()))?;
            let to = mapping
                .get(&input.to)
                .ok_or_else(|| GraphError::UnresolvedLocation(input.to.clone()))?;
            edges.insert(
                input.id.clone(),
                SemanticEdge {
                    external_id: input.id,
                    from,
                    to,
                    cost: input.cost,
                    unit: input.unit,
                    bidirectional: input.bidirectional,
                    mode: input.mode,
                    blocked: false,
                    provenance: provenance.clone(),
                },
            );
        }
        Ok(Self {
            mapping,
            locations,
            edges,
            source: manifest.source,
            cost_unit,
            capabilities: manifest.capabilities,
            complete: true,
            supported: true,
            actor_locations: BTreeMap::new(),
            incident_references: BTreeMap::new(),
            provenance,
        })
    }

    pub fn unsupported() -> Self {
        let provenance = Provenance {
            source_id: "unsupported".into(),
            source_game: "unknown".into(),
            observed_at: Tick::ZERO,
            expires_at: Tick::ZERO,
            scope: "semantic_graph".into(),
            confidence: 1000,
            schema_version: OBSERVATION_SCHEMA_VERSION,
        };
        Self {
            mapping: LocationMapping::default(),
            locations: BTreeMap::new(),
            edges: BTreeMap::new(),
            source: "unsupported".into(),
            cost_unit: "abstract_cost".into(),
            capabilities: BTreeMap::new(),
            complete: false,
            supported: false,
            actor_locations: BTreeMap::new(),
            incident_references: BTreeMap::new(),
            provenance,
        }
    }

    pub fn mapping(&self) -> &LocationMapping {
        &self.mapping
    }
    pub fn locations(&self) -> &BTreeMap<LocationId, SemanticLocation> {
        &self.locations
    }
    pub fn edges(&self) -> &BTreeMap<String, SemanticEdge> {
        &self.edges
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn capabilities(&self) -> &BTreeMap<String, String> {
        &self.capabilities
    }
    pub fn set_manifest_complete(&mut self, complete: bool) {
        self.complete = complete;
    }

    pub fn set_route_blocked(&mut self, edge_id: &str, blocked: bool) -> Result<(), GraphError> {
        self.edges
            .get_mut(edge_id)
            .ok_or_else(|| GraphError::UnknownEdge(edge_id.into()))?
            .blocked = blocked;
        Ok(())
    }

    pub fn attach_actor(
        &mut self,
        actor_id: impl Into<String>,
        location: &str,
    ) -> Result<(), GraphError> {
        let id = self
            .mapping
            .get(location)
            .filter(|id| self.locations.contains_key(id))
            .ok_or_else(|| GraphError::UnknownLocation(location.into()))?;
        self.actor_locations.insert(actor_id.into(), id);
        Ok(())
    }

    pub fn add_incident_reference(
        &mut self,
        location: &str,
        incident_id: impl Into<String>,
    ) -> Result<(), GraphError> {
        let id = self
            .mapping
            .get(location)
            .filter(|id| self.locations.contains_key(id))
            .ok_or_else(|| GraphError::UnknownLocation(location.into()))?;
        self.incident_references
            .entry(id)
            .or_default()
            .insert(incident_id.into());
        Ok(())
    }

    pub fn remove_location(&mut self, external_id: &str) -> Result<(), GraphError> {
        let id = self
            .mapping
            .get(external_id)
            .filter(|id| self.locations.contains_key(id))
            .ok_or_else(|| GraphError::UnknownLocation(external_id.into()))?;
        let referenced_by_edge = self
            .edges
            .values()
            .any(|edge| edge.from == id || edge.to == id);
        let referenced_by_actor = self
            .actor_locations
            .values()
            .any(|location| *location == id);
        let referenced_by_incident = self
            .incident_references
            .get(&id)
            .is_some_and(|rows| !rows.is_empty());
        if referenced_by_edge || referenced_by_actor || referenced_by_incident {
            return Err(GraphError::LocationReferenced(external_id.into()));
        }
        self.locations.remove(&id);
        Ok(())
    }

    pub fn route_by_external_id(
        &self,
        from: &str,
        to: &str,
        now: Tick,
    ) -> Availability<TravelPlan> {
        if !self.supported {
            return Availability::Unsupported;
        }
        let Some(from_id) = self
            .mapping
            .get(from)
            .filter(|id| self.locations.contains_key(id))
        else {
            return Availability::Unknown;
        };
        let Some(to_id) = self
            .mapping
            .get(to)
            .filter(|id| self.locations.contains_key(id))
        else {
            return Availability::Unknown;
        };
        self.route_by_ids(from_id, to_id, now)
    }

    fn route_by_ids(
        &self,
        from_id: LocationId,
        to_id: LocationId,
        now: Tick,
    ) -> Availability<TravelPlan> {
        if now < self.provenance.observed_at {
            return Availability::TemporarilyUnavailable;
        }
        if !self.complete {
            return Availability::Unknown;
        }
        let current = self.shortest_route(from_id, to_id, now, EdgeTime::Current);
        if let Some((cost, route_ids, locations)) = current {
            let plan = TravelPlan {
                locations,
                route_ids: route_ids.clone(),
                total_cost: cost,
                unit: self.cost_unit.clone(),
            };
            let provenance = self.route_provenance(&route_ids);
            return if now > provenance.expires_at {
                Availability::Stale {
                    last: plan,
                    provenance,
                }
            } else {
                Availability::Known {
                    value: plan,
                    provenance,
                }
            };
        }

        if let Some((cost, route_ids, locations)) =
            self.shortest_route(from_id, to_id, now, EdgeTime::Observed)
        {
            let plan = TravelPlan {
                locations,
                route_ids: route_ids.clone(),
                total_cost: cost,
                unit: self.cost_unit.clone(),
            };
            return Availability::Stale {
                last: plan,
                provenance: self.route_provenance(&route_ids),
            };
        }

        if self
            .shortest_route(from_id, to_id, now, EdgeTime::Any)
            .is_some()
        {
            return Availability::TemporarilyUnavailable;
        }

        let no_route = TravelPlan {
            locations: Vec::new(),
            route_ids: Vec::new(),
            total_cost: 0,
            unit: self.cost_unit.clone(),
        };
        if now > self.provenance.expires_at {
            Availability::Stale {
                last: no_route,
                provenance: self.provenance.clone(),
            }
        } else {
            Availability::Known {
                value: no_route,
                provenance: self.provenance.clone(),
            }
        }
    }

    fn route_provenance(&self, route_ids: &[String]) -> Provenance {
        route_ids
            .iter()
            .filter_map(|id| self.edges.get(id).map(|edge| &edge.provenance))
            .chain(std::iter::once(&self.provenance))
            .min_by_key(|provenance| {
                (
                    provenance.expires_at,
                    provenance.observed_at,
                    &provenance.source_id,
                )
            })
            .expect("graph provenance is always present")
            .clone()
    }

    fn shortest_route(
        &self,
        from: LocationId,
        to: LocationId,
        now: Tick,
        edge_time: EdgeTime,
    ) -> Option<(u64, Vec<String>, Vec<LocationId>)> {
        let mut best: BTreeMap<LocationId, (u64, Vec<String>, Vec<LocationId>)> = BTreeMap::new();
        let mut pending = BTreeSet::new();
        best.insert(from, (0, Vec::new(), vec![from]));
        pending.insert(from);
        while let Some(current) = pending.iter().next().copied() {
            pending.remove(&current);
            let (cost, route_ids, path) = best.get(&current)?.clone();
            for edge in self.edges.values().filter(|edge| {
                !edge.blocked
                    && match edge_time {
                        EdgeTime::Current => {
                            edge.provenance.observed_at <= now && now <= edge.provenance.expires_at
                        }
                        EdgeTime::Observed => edge.provenance.observed_at <= now,
                        EdgeTime::Any => true,
                    }
            }) {
                let next = if edge.from == current {
                    Some(edge.to)
                } else if edge.bidirectional && edge.to == current {
                    Some(edge.from)
                } else {
                    None
                };
                let Some(next) = next else {
                    continue;
                };
                if path.contains(&next) {
                    continue;
                }
                let next_cost = cost.checked_add(edge.cost)?;
                let mut next_path = path.clone();
                next_path.push(next);
                let mut next_route_ids = route_ids.clone();
                next_route_ids.push(edge.external_id.clone());
                let should_replace = best.get(&next).is_none_or(|old| {
                    (next_cost, &next_route_ids, &next_path) < (old.0, &old.1, &old.2)
                });
                if should_replace {
                    best.insert(next, (next_cost, next_route_ids, next_path));
                    pending.insert(next);
                }
            }
        }
        best.remove(&to)
    }

    /// Build the API snapshot from the same time-aware shortest paths used by route queries.
    /// Self-pairs are known zero-cost observations. In a complete snapshot, known-unreachable
    /// pairs are omitted because the API's `Availability<Quantity>` has no explicit no-route
    /// value. An incomplete or unsupported provider instead leaves `travel_costs` as `None`.
    pub fn environment_snapshot(&self, now: Tick) -> Result<EnvironmentSnapshot, ValidationError> {
        if !self.supported || !self.complete {
            return EnvironmentSnapshot {
                travel_costs: None,
                ..EnvironmentSnapshot::default()
            }
            .validated_at(now);
        }
        let mut rows: BTreeMap<LocationId, BTreeMap<LocationId, Availability<Quantity>>> =
            BTreeMap::new();
        for from in self.locations.keys().copied() {
            for to in self.locations.keys().copied() {
                let (plan, provenance, stale) = match self.route_by_ids(from, to, now) {
                    Availability::Known { value, provenance } if value.is_reachable() => {
                        (value, provenance, false)
                    }
                    Availability::Stale { last, provenance } if last.is_reachable() => {
                        (last, provenance, true)
                    }
                    _ => continue,
                };
                let Some(scaled) = i64::try_from(plan.total_cost)
                    .ok()
                    .and_then(|cost| cost.checked_mul(Quantity::SCALE))
                else {
                    continue;
                };
                let Some(quantity) = Quantity::from_scaled(scaled) else {
                    continue;
                };
                let value = if stale {
                    Availability::Stale {
                        last: quantity,
                        provenance,
                    }
                } else {
                    Availability::Known {
                        value: quantity,
                        provenance,
                    }
                };
                rows.entry(from).or_default().insert(to, value);
            }
        }
        EnvironmentSnapshot {
            travel_costs: Some(rows),
            ..EnvironmentSnapshot::default()
        }
        .validated_at(now)
    }

    pub fn update_manifest(&mut self, json: &str, now: Tick) -> Result<(), GraphError> {
        let next = Self::from_manifest(json, Some(self.mapping.clone()), now)?;
        for old in self.locations.values() {
            if !next.locations.contains_key(&old.id) {
                let external_id = &old.external_id;
                let actor_ref = self.actor_locations.values().any(|id| *id == old.id);
                let incident_ref = self
                    .incident_references
                    .get(&old.id)
                    .is_some_and(|set| !set.is_empty());
                if actor_ref
                    || incident_ref
                    || self
                        .edges
                        .values()
                        .any(|edge| edge.from == old.id || edge.to == old.id)
                {
                    return Err(GraphError::LocationReferenced(external_id.clone()));
                }
            }
        }
        let actors = self.actor_locations.clone();
        let incidents = self.incident_references.clone();
        *self = next;
        self.actor_locations = actors;
        self.incident_references = incidents;
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, GraphError> {
        serde_json::to_string(self).map_err(|error| GraphError::InvalidJson(error.to_string()))
    }

    pub fn from_json(json: &str, now: Tick) -> Result<Self, GraphError> {
        let wire: SemanticGraphWire = serde_json::from_str(json)
            .map_err(|error| GraphError::InvalidJson(error.to_string()))?;
        let graph = Self::from(wire);
        graph.validate_intrinsic(now)?;
        Ok(graph)
    }

    fn validate_intrinsic(&self, now: Tick) -> Result<(), GraphError> {
        self.mapping.validate()?;
        validate_id(&self.source, "source")?;
        validate_id(&self.cost_unit, "cost unit")?;
        self.provenance
            .validate()
            .map_err(GraphError::InvalidProvenance)?;
        if self.provenance.source_id != self.source {
            return Err(GraphError::InvalidProfile);
        }
        if now < self.provenance.observed_at {
            return Err(GraphError::FutureObservation);
        }
        let mut cost_total = 0u64;
        for (id, location) in &self.locations {
            validate_id(&location.external_id, "location id")?;
            validate_id(&location.kind, "location kind")?;
            validate_id(&location.name, "location name")?;
            if *id != location.id || self.mapping.get(&location.external_id) != Some(location.id) {
                return Err(GraphError::InvalidMapping);
            }
            location
                .provenance
                .validate()
                .map_err(GraphError::InvalidProvenance)?;
            if now < location.provenance.observed_at {
                return Err(GraphError::FutureObservation);
            }
            if !same_profile(&self.provenance, &location.provenance) {
                return Err(GraphError::InvalidProfile);
            }
        }
        for (key, edge) in &self.edges {
            validate_id(key, "edge id")?;
            validate_id(&edge.external_id, "edge id")?;
            validate_id(&edge.unit, "cost unit")?;
            if key != &edge.external_id || edge.unit != self.cost_unit {
                return Err(GraphError::InvalidProfile);
            }
            if !self.locations.contains_key(&edge.from) || !self.locations.contains_key(&edge.to) {
                return Err(GraphError::InvalidMapping);
            }
            if i64::try_from(edge.cost)
                .ok()
                .and_then(|cost| cost.checked_mul(Quantity::SCALE))
                .and_then(Quantity::from_scaled)
                .is_none()
            {
                return Err(GraphError::CostOverflow);
            }
            cost_total = cost_total
                .checked_add(edge.cost)
                .ok_or(GraphError::CostOverflow)?;
            edge.provenance
                .validate()
                .map_err(GraphError::InvalidProvenance)?;
            if now < edge.provenance.observed_at {
                return Err(GraphError::FutureObservation);
            }
            if !same_profile(&self.provenance, &edge.provenance) {
                return Err(GraphError::InvalidProfile);
            }
        }
        if i64::try_from(cost_total)
            .ok()
            .and_then(|cost| cost.checked_mul(Quantity::SCALE))
            .and_then(Quantity::from_scaled)
            .is_none()
        {
            return Err(GraphError::CostOverflow);
        }
        for (actor, location) in &self.actor_locations {
            validate_id(actor, "actor id")?;
            if !self.locations.contains_key(location) {
                return Err(GraphError::InvalidMapping);
            }
        }
        for (location, incidents) in &self.incident_references {
            if !self.locations.contains_key(location)
                || incidents.iter().any(|id| id.trim().is_empty())
            {
                return Err(GraphError::InvalidMapping);
            }
        }
        for (name, value) in &self.capabilities {
            validate_id(name, "capability")?;
            validate_id(value, "capability value")?;
        }
        if !self.supported
            && (!self.locations.is_empty() || !self.edges.is_empty() || self.complete)
        {
            return Err(GraphError::InvalidProfile);
        }
        Ok(())
    }
}

fn same_profile(left: &Provenance, right: &Provenance) -> bool {
    left.source_id == right.source_id
        && left.source_game == right.source_game
        && left.scope == right.scope
        && left.schema_version == right.schema_version
}
