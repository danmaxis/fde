use std::collections::BTreeMap;

use fde_core::{
    economy::Economy,
    institutions::Institutions,
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::Catalogue,
    world::{World, WorldError},
};
use fde_types::{PersonId, Tick};

fn empty_world() -> World {
    World::new(
        Tick::new(0),
        BTreeMap::from([(PersonId(1), Individual::new(PersonId(1), "Ada"))]),
        Economy::new(Catalogue::new(Catalogue::SCHEMA_VERSION)),
        Institutions::new([]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap()
}

#[test]
fn world_roundtrips_with_one_canonical_clock() {
    let world = empty_world();
    let encoded = serde_json::to_string(&world).unwrap();
    let decoded: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, world);
    assert_eq!(decoded.tick(), Tick::new(0));
}

#[test]
fn failed_staged_update_preserves_every_world_store() {
    let mut world = empty_world();
    let before = world.clone();
    let result = world.set_tick(Tick::new(1));
    assert!(result.is_ok());
    let committed = world.clone();
    assert_eq!(
        world.set_tick(Tick::new(0)),
        Err(WorldError::RetrogradeTick)
    );
    assert_eq!(world, committed);
    assert_ne!(world, before);
}
