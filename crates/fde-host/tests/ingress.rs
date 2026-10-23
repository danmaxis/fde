use std::collections::{BTreeMap, BTreeSet};

use fde_host::{ConfigRegistry, ObservationKey, Parameter, WorldPolicy};

#[test]
fn world_policy_with_property_authority_roundtrips_json() {
    let key = ObservationKey {
        subject: "npc:captain".into(),
        property: "alive".into(),
    };
    let policy = WorldPolicy {
        death_authority: BTreeMap::from([(key.clone(), BTreeSet::from(["game".into()]))]),
        property_priority: BTreeMap::from([(key, BTreeMap::from([("game".into(), 0)]))]),
        ..WorldPolicy::default()
    };
    let json = serde_json::to_string(&policy).expect("authority profiles must be serializable");
    assert_eq!(serde_json::from_str::<WorldPolicy>(&json).unwrap(), policy);
}

#[test]
fn integer_control_extreme_range_does_not_overflow() {
    let mut registry = ConfigRegistry::reference();
    registry.parameters.insert(
        "wide".into(),
        Parameter::Number {
            scale: 1000,
            min: i64::MIN,
            max: i64::MAX,
            step: 1,
            default: 0,
            value: 0,
        },
    );
    assert!(
        registry
            .apply(
                1,
                BTreeMap::from([("wide".into(), serde_json::json!(i64::MAX))])
            )
            .is_ok()
    );
    let json = serde_json::to_string(&registry).unwrap();
    assert_eq!(ConfigRegistry::from_json(&json).unwrap(), registry);
}
