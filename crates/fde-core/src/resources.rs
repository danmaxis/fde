//! Extensible resource ontology; environmental opportunity is not inventory.
use fde_types::{Quantity, ResourceId};
use serde::{Deserialize, Deserializer, Serialize, de::Error as _};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    Fungible,
    Stock,
    Service,
    Attribute,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ResourceDefinition {
    pub id: ResourceId,
    pub name: String,
    pub kind: ResourceKind,
    pub dimension: String,
    pub unit: String,
    pub precision: u8,
    pub transferable: bool,
}
impl ResourceDefinition {
    pub fn new(
        id: ResourceId,
        name: impl Into<String>,
        kind: ResourceKind,
        dimension: impl Into<String>,
        unit: impl Into<String>,
        precision: u8,
        transferable: bool,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            kind,
            dimension: dimension.into(),
            unit: unit.into(),
            precision,
            transferable,
        }
    }
    pub fn stock(
        id: ResourceId,
        name: impl Into<String>,
        dimension: impl Into<String>,
        unit: impl Into<String>,
    ) -> Self {
        Self::new(id, name, ResourceKind::Stock, dimension, unit, 3, false)
    }
    pub fn service(
        id: ResourceId,
        name: impl Into<String>,
        dimension: impl Into<String>,
        unit: impl Into<String>,
    ) -> Self {
        Self::new(id, name, ResourceKind::Service, dimension, unit, 3, false)
    }
    pub fn attribute(
        id: ResourceId,
        name: impl Into<String>,
        dimension: impl Into<String>,
        unit: impl Into<String>,
    ) -> Self {
        Self::new(id, name, ResourceKind::Attribute, dimension, unit, 3, false)
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct UnitDefinition {
    pub id: String,
    pub dimension: String,
    pub precision: u8,
}
impl UnitDefinition {
    pub fn new(id: impl Into<String>, dimension: impl Into<String>, precision: u8) -> Self {
        Self {
            id: id.into(),
            dimension: dimension.into(),
            precision,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rounding {
    Reject,
    Floor,
    Ceil,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct UnitConversion {
    pub from: String,
    pub to: String,
    pub numerator: u64,
    pub denominator: u64,
    pub rounding: Rounding,
}
impl UnitConversion {
    pub fn new(
        from: impl Into<String>,
        to: impl Into<String>,
        numerator: u64,
        denominator: u64,
        rounding: Rounding,
    ) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            numerator,
            denominator,
            rounding,
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Catalogue {
    pub schema_version: u32,
    pub resources: Vec<ResourceDefinition>,
    pub units: Vec<UnitDefinition>,
    pub conversions: Vec<UnitConversion>,
}
#[derive(Deserialize)]
struct CatalogueWire {
    schema_version: u32,
    resources: Vec<ResourceDefinition>,
    #[serde(default)]
    units: Vec<UnitDefinition>,
    conversions: Vec<UnitConversion>,
}
impl<'de> Deserialize<'de> for Catalogue {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let w = CatalogueWire::deserialize(d)?;
        let c = Self {
            schema_version: w.schema_version,
            resources: w.resources,
            units: w.units,
            conversions: w.conversions,
        };
        c.validate()
            .map_err(|error| D::Error::custom(format!("{error:?}")))?;
        Ok(c)
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResourceError {
    SchemaVersion,
    DuplicateResource,
    UnknownResource,
    InvalidDefinition,
    NotTransferable,
    InvalidConversion,
    DimensionMismatch,
    PrecisionExceeded,
    Overflow,
    RoundingRequired,
}
impl std::fmt::Display for ResourceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl Catalogue {
    pub const SCHEMA_VERSION: u32 = 1;
    pub fn new(schema_version: u32) -> Self {
        Self {
            schema_version,
            resources: vec![],
            units: vec![],
            conversions: vec![],
        }
    }
    pub fn validate(&self) -> Result<(), ResourceError> {
        if self.schema_version != Self::SCHEMA_VERSION {
            return Err(ResourceError::SchemaVersion);
        }
        for (i, u) in self.units.iter().enumerate() {
            if u.id.is_empty() || u.dimension.is_empty() || u.precision > 3 {
                return Err(ResourceError::InvalidDefinition);
            }
            if self.units[..i].iter().any(|x| x.id == u.id) {
                return Err(ResourceError::InvalidDefinition);
            }
        }
        for (i, r) in self.resources.iter().enumerate() {
            if r.name.is_empty()
                || r.dimension.is_empty()
                || r.unit.is_empty()
                || r.precision > 3
                || matches!(r.kind, ResourceKind::Service | ResourceKind::Attribute)
                    && r.transferable
            {
                return Err(ResourceError::InvalidDefinition);
            }
            if self.resources[..i]
                .iter()
                .any(|x| x.id == r.id || x.name == r.name)
            {
                return Err(ResourceError::DuplicateResource);
            }
            if let Some(u) = self.units.iter().find(|u| u.id == r.unit)
                && (u.dimension != r.dimension || u.precision < r.precision)
            {
                return Err(ResourceError::InvalidDefinition);
            }
        }
        for (i, c) in self.conversions.iter().enumerate() {
            if c.from.is_empty()
                || c.to.is_empty()
                || c.from == c.to
                || c.numerator == 0
                || c.denominator == 0
                || self.conversions[..i]
                    .iter()
                    .any(|x| x.from == c.from && x.to == c.to)
            {
                return Err(ResourceError::InvalidConversion);
            }
            let a = self
                .units
                .iter()
                .find(|u| u.id == c.from)
                .ok_or(ResourceError::InvalidConversion)?;
            let b = self
                .units
                .iter()
                .find(|u| u.id == c.to)
                .ok_or(ResourceError::InvalidConversion)?;
            if a.dimension != b.dimension {
                return Err(ResourceError::DimensionMismatch);
            }
        }
        Ok(())
    }
    pub fn define_unit(&mut self, u: UnitDefinition) -> Result<(), ResourceError> {
        let mut candidate = self.clone();
        if candidate.units.iter().any(|x| x.id == u.id) {
            return Err(ResourceError::InvalidDefinition);
        }
        candidate.units.push(u);
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }
    pub fn insert(&mut self, r: ResourceDefinition) -> Result<(), ResourceError> {
        let mut c = self.clone();
        c.resources.push(r);
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn get(&self, id: ResourceId) -> Option<&ResourceDefinition> {
        self.resources.iter().find(|r| r.id == id)
    }
    pub fn validate_transfer(&self, id: ResourceId, q: Quantity) -> Result<(), ResourceError> {
        self.validate()?;
        let r = self.get(id).ok_or(ResourceError::UnknownResource)?;
        if !r.transferable || !matches!(r.kind, ResourceKind::Fungible | ResourceKind::Stock) {
            return Err(ResourceError::NotTransferable);
        }
        precision(q, r.precision)
    }
    pub fn add_conversion(&mut self, x: UnitConversion) -> Result<(), ResourceError> {
        let mut c = self.clone();
        c.conversions.push(x);
        c.validate()?;
        *self = c;
        Ok(())
    }
    pub fn convert(&self, from: &str, to: &str, q: Quantity) -> Result<Quantity, ResourceError> {
        self.validate()?;
        let c = self
            .conversions
            .iter()
            .find(|x| x.from == from && x.to == to)
            .ok_or(ResourceError::InvalidConversion)?;
        let source = self
            .units
            .iter()
            .find(|x| x.id == from)
            .ok_or(ResourceError::InvalidConversion)?;
        let target = self
            .units
            .iter()
            .find(|x| x.id == to)
            .ok_or(ResourceError::InvalidConversion)?;
        precision(q, source.precision)?;
        let a = (q.scaled() as i128)
            .checked_mul(c.numerator as i128)
            .ok_or(ResourceError::Overflow)?;
        let d = c.denominator as i128;
        let v = match c.rounding {
            Rounding::Reject => {
                if a % d != 0 {
                    return Err(ResourceError::RoundingRequired);
                }
                a / d
            }
            Rounding::Floor => a / d,
            Rounding::Ceil => a / d + i128::from(a % d != 0),
        };
        let result = i64::try_from(v)
            .ok()
            .and_then(Quantity::from_scaled)
            .ok_or(ResourceError::Overflow)?;
        precision(result, target.precision)?;
        Ok(result)
    }
}
fn precision(q: Quantity, p: u8) -> Result<(), ResourceError> {
    if p < 3 && q.scaled() % 10_i64.pow((3 - p) as u32) != 0 {
        Err(ResourceError::PrecisionExceeded)
    } else {
        Ok(())
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Stock {
    pub resource: ResourceId,
    pub quantity: Quantity,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    pub id: String,
    pub attributes: Vec<(String, String)>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Opportunity {
    pub feature_id: String,
    pub resource: ResourceId,
    pub potential: Quantity,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ExtractionSource {
    pub id: String,
    pub output: ResourceId,
    pub capacity: Quantity,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Service {
    pub resource: ResourceId,
    pub capacity: Quantity,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AccessPolicy {
    pub subject: String,
    pub allowed: bool,
    pub cost: Option<Quantity>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Flow {
    pub resource: ResourceId,
    pub quantity: Quantity,
    pub source: String,
    pub destination: String,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProductionAuthority {
    Game,
    Fde,
}
pub fn validate_opportunity(
    c: &Catalogue,
    f: &Feature,
    o: &Opportunity,
) -> Result<(), ResourceError> {
    if f.id != o.feature_id {
        return Err(ResourceError::InvalidDefinition);
    }
    if c.get(o.resource).is_none() {
        return Err(ResourceError::UnknownResource);
    }
    Ok(())
}
pub fn feature_grants_stock(_: &Feature, _: ResourceId) -> Result<(), ResourceError> {
    Err(ResourceError::NotTransferable)
}
pub fn mint_synthetic_stock(
    authority: ProductionAuthority,
    _: Quantity,
) -> Result<(), ResourceError> {
    if authority == ProductionAuthority::Game {
        Err(ResourceError::NotTransferable)
    } else {
        Ok(())
    }
}
