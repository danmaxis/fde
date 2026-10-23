use fde_core::resources::*;
use fde_types::{Quantity, ResourceId};
fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}
fn water_catalogue() -> Catalogue {
    let mut c = Catalogue::new(1);
    c.define_unit(UnitDefinition::new("liter", "volume", 3))
        .unwrap();
    c.define_unit(UnitDefinition::new("milliliter", "volume", 0))
        .unwrap();
    c.define_unit(UnitDefinition::new("fractional", "volume", 3))
        .unwrap();
    c.insert(ResourceDefinition::stock(
        ResourceId(1),
        "treated_water",
        "volume",
        "liter",
    ))
    .unwrap();
    c.insert(ResourceDefinition::service(
        ResourceId(2),
        "water_supply",
        "volume_rate",
        "liter_day",
    ))
    .unwrap();
    c.insert(ResourceDefinition::attribute(
        ResourceId(3),
        "trust",
        "score",
        "point",
    ))
    .unwrap();
    c
}
#[test]
fn schema_validation_on_deserialize() {
    assert!(
        serde_json::from_str::<Catalogue>(
            r#"{"schema_version":99,"resources":[],"units":[],"conversions":[]}"#
        )
        .is_err()
    );
}
#[test]
fn duplicate_definitions_and_invalid_conversions_rejected_during_deserialize() {
    let r = ResourceDefinition::stock(ResourceId(1), "x", "d", "u");
    let duplicate = serde_json::json!({"schema_version":1,"resources":[r.clone(),r],"units":[],"conversions":[]});
    assert!(serde_json::from_value::<Catalogue>(duplicate).is_err());
    let invalid = serde_json::json!({"schema_version":1,"resources":[],"units":[{"id":"u","dimension":"d","precision":3}],"conversions":[{"from":"u","to":"z","numerator":1,"denominator":0,"rounding":"reject"}]});
    assert!(serde_json::from_value::<Catalogue>(invalid).is_err());
}
#[test]
fn service_attribute_and_nontransferable_stock_cannot_transfer() {
    let mut c = water_catalogue();
    assert!(c.validate_transfer(ResourceId(2), q(1000)).is_err());
    assert!(c.validate_transfer(ResourceId(3), q(1000)).is_err());
    let mut r = ResourceDefinition::stock(ResourceId(4), "bound", "count", "item");
    r.transferable = false;
    c.insert(r).unwrap();
    assert!(c.validate_transfer(ResourceId(4), q(1000)).is_err());
}
#[test]
fn conversions_obey_all_rounding_modes() {
    let mut c = water_catalogue();
    for (name, mode) in [
        ("reject", Rounding::Reject),
        ("floor", Rounding::Floor),
        ("ceil", Rounding::Ceil),
    ] {
        c.add_conversion(UnitConversion::new("liter", "fractional", 1, 3, mode))
            .unwrap();
        let result = c.convert("liter", "fractional", q(1));
        if name == "reject" {
            assert_eq!(result, Err(ResourceError::RoundingRequired));
        } else {
            assert_eq!(
                result.unwrap().scaled(),
                if name == "floor" { 0 } else { 1 }
            );
        }
        c.conversions.clear();
    }
}
#[test]
fn conversion_checks_precision_overflow_and_dimensions() {
    let mut c = water_catalogue();
    c.add_conversion(UnitConversion::new(
        "liter",
        "milliliter",
        1000,
        1,
        Rounding::Reject,
    ))
    .unwrap();
    assert_eq!(
        c.convert("liter", "milliliter", q(1000)).unwrap().scaled(),
        1_000_000
    );
    let mut low = Catalogue::new(1);
    low.define_unit(UnitDefinition::new("a", "d", 3)).unwrap();
    low.define_unit(UnitDefinition::new("b", "d", 1)).unwrap();
    low.add_conversion(UnitConversion::new("a", "b", 1, 1, Rounding::Reject))
        .unwrap();
    assert_eq!(
        low.convert("a", "b", q(1)),
        Err(ResourceError::PrecisionExceeded)
    );
    let mut cross = Catalogue::new(1);
    cross
        .define_unit(UnitDefinition::new("a", "d1", 3))
        .unwrap();
    cross
        .define_unit(UnitDefinition::new("b", "d2", 3))
        .unwrap();
    assert_eq!(
        cross.add_conversion(UnitConversion::new("a", "b", 1, 1, Rounding::Reject)),
        Err(ResourceError::DimensionMismatch)
    );
    assert_eq!(
        cross.convert("a", "b", q(1)),
        Err(ResourceError::InvalidConversion)
    );
    let mut huge = water_catalogue();
    huge.add_conversion(UnitConversion::new(
        "liter",
        "milliliter",
        u64::MAX,
        1,
        Rounding::Reject,
    ))
    .unwrap();
    assert_eq!(
        huge.convert("liter", "milliliter", q(i64::MAX)),
        Err(ResourceError::Overflow)
    );
}
#[test]
fn failed_insertions_are_atomic() {
    let mut c = water_catalogue();
    let before = c.clone();
    assert!(
        c.insert(ResourceDefinition::stock(ResourceId(1), "other", "d", "u"))
            .is_err()
    );
    assert_eq!(c, before);
    let mut bad = ResourceDefinition::stock(ResourceId(9), "bad", "d", "u");
    bad.precision = 4;
    assert!(c.insert(bad).is_err());
    assert_eq!(c, before);
    let before = c.clone();
    assert!(
        c.add_conversion(UnitConversion::new(
            "liter",
            "milliliter",
            1,
            0,
            Rounding::Reject
        ))
        .is_err()
    );
    assert_eq!(c, before);
}
#[test]
fn native_production_cannot_mint_synthetic_stock() {
    assert!(mint_synthetic_stock(ProductionAuthority::Game, q(1)).is_err());
    assert!(mint_synthetic_stock(ProductionAuthority::Fde, q(1)).is_ok());
}
#[test]
fn catalogue_and_resource_dtos_roundtrip_in_deterministic_order() {
    let c = water_catalogue();
    let json = serde_json::to_string(&c).unwrap();
    let decoded: Catalogue = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_string(&decoded).unwrap(), json);
    let stock = Stock {
        resource: ResourceId(1),
        quantity: q(2000),
    };
    assert_eq!(
        serde_json::from_str::<Stock>(&serde_json::to_string(&stock).unwrap()).unwrap(),
        stock
    );
}
#[test]
fn feature_opportunity_does_not_grant_stock() {
    let c = water_catalogue();
    let f = Feature {
        id: "river".into(),
        attributes: vec![("water".into(), "true".into())],
    };
    let o = Opportunity {
        feature_id: "river".into(),
        resource: ResourceId(1),
        potential: q(1000),
    };
    assert!(validate_opportunity(&c, &f, &o).is_ok());
    assert!(feature_grants_stock(&f, ResourceId(1)).is_err());
}
