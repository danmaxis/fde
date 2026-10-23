use std::collections::BTreeMap;

use fde_core::{
    economy::Economy,
    institutions::Institutions,
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig},
    resources::Catalogue,
    world::World,
};
use fde_types::Tick;

#[test]
fn group_witness_presence_checks_preserve_duplicate_and_null_rejection() {
    let world = World::new(
        Tick::ZERO,
        BTreeMap::new(),
        Economy::new(Catalogue::new(1)),
        Institutions::new([]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    let original = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&original).unwrap(), world);
    for (key, replacement) in [
        (
            "\"existing_internal_group_ids\":[]",
            "\"existing_internal_group_ids\":[],\"existing_internal_group_ids\":[]",
        ),
        (
            "\"existing_internal_group_ids\":[]",
            "\"existing_internal_group_ids\":null",
        ),
        ("\"revision\":1", "\"revision\":1,\"revision\":1"),
    ] {
        assert_eq!(original.matches(key).count(), 1);
        let malformed = original.replace(key, replacement);
        assert!(
            serde_json::from_str::<World>(&malformed).is_err(),
            "presence-aware ingress must reject {replacement}"
        );
    }
}
