use fde_environment::laboratory::{LabWorld, LabWorldError, Terrain};
use fde_environment_api::Availability;
use fde_types::{LocationId, Tick};
use serde_json::json;

fn tiled() -> serde_json::Value {
    json!({
        "type":"map", "orientation":"orthogonal", "infinite":false,
        "width":2, "height":2, "tilewidth":32, "tileheight":32,
        "properties":[{"name":"fde.quadrant_size","type":"int","value":32}],
        "tilesets":[{"firstgid":1,"tiles":[
            {"id":0,"properties":[{"name":"fde.terrain","type":"string","value":"plain"}]},
            {"id":1,"properties":[{"name":"fde.terrain","type":"string","value":"forest"}]},
            {"id":2,"properties":[{"name":"fde.terrain","type":"string","value":"river"}]},
            {"id":3,"properties":[{"name":"fde.terrain","type":"string","value":"urban"}]}
        ]}],
        "layers":[
            {"type":"tilelayer","name":"terrain","width":2,"height":2,"data":[1,2,3,4]},
            {"type":"objectgroup","name":"entities","objects":[
                {"id":1,"name":"market","type":"facility","x":32,"y":32,"properties":[
                    {"name":"fde.kind","type":"string","value":"market"},
                    {"name":"fde.local_x","type":"int","value":10},
                    {"name":"fde.local_y","type":"int","value":12}]},
                {"id":2,"name":"person","type":"spawn","x":0,"y":0,"properties":[
                    {"name":"fde.person_id","type":"int","value":101},
                    {"name":"fde.local_x","type":"int","value":2},
                    {"name":"fde.local_y","type":"int","value":3}]}
            ]}
        ]
    })
}

#[test]
fn generated_tiles_are_deterministic_and_do_not_mint_resource_stocks() {
    let map = LabWorld::generate(42, 3_000).unwrap();
    assert_eq!(map, LabWorld::generate(42, 3_000).unwrap());
    assert_ne!(map.cells, LabWorld::generate(43, 3_000).unwrap().cells);
    assert_eq!((map.width, map.height, map.quadrant_size), (24, 24, 32));
    assert_eq!(map.cells.len(), 24 * 24);
    assert_eq!(map.spawns.len(), 3_000);
    let snapshot = map.snapshot(Tick::new(5), 10).unwrap();
    snapshot.validate().unwrap();
    assert!(snapshot.stock_observations.is_none());
    assert!(snapshot.service_capacities.is_none());
    assert_eq!(snapshot.locations.as_ref().unwrap().len(), 3_000);
    for opportunity in snapshot.opportunities.as_ref().unwrap().values() {
        if let Availability::Known { value, .. } = opportunity {
            assert!(value.iter().all(|entry| entry.quantity.is_none()));
        }
    }
    assert_eq!(
        map.snapshot(Tick::new(1), u64::MAX),
        Err(LabWorldError::Overflow)
    );
}

#[test]
fn connected_fde15_geometry_uses_runtime_places_and_named_facilities() {
    let map = LabWorld::generate_fde15(1517, 8).unwrap();
    assert_eq!(map, LabWorld::generate_fde15(1517, 8).unwrap());
    assert_eq!((map.width, map.height, map.quadrant_size), (24, 24, 32));
    assert_eq!(map.cells.len(), 24 * 24);
    assert_eq!(map.source, "generated.v1");
    assert_eq!(map.seed, Some(1517));
    for (spawn, site) in map.spawns.iter().zip([1, 1, 2, 3, 2, 2, 2, 2]) {
        assert_eq!(spawn.region, LocationId(site));
        assert!(spawn.x < map.quadrant_size && spawn.y < map.quadrant_size);
    }
    let ids: Vec<_> = map.spawns.iter().map(|spawn| spawn.person.0).collect();
    assert_eq!(ids, (1..=8).collect::<Vec<_>>(), "stable person identities");
    assert_eq!(map.facilities.len(), 3);
    let names: Vec<_> = map
        .facilities
        .iter()
        .map(|facility| {
            (
                facility.id.as_str(),
                facility.kind.as_str(),
                facility.region.0,
                facility.x,
                facility.y,
            )
        })
        .collect();
    assert_eq!(
        names,
        vec![
            ("generator-directorate", "generator", 1, 8, 8),
            ("market-cooperative", "market", 2, 16, 16),
            ("district-court", "court", 3, 24, 24),
        ]
    );
    // The environment snapshot projects the same identities and facilities at
    // the same logical regions; it mints no stock and no service capacity.
    let snapshot = map.snapshot(Tick::new(1), 10).unwrap();
    snapshot.validate().unwrap();
    assert!(snapshot.stock_observations.is_none());
    assert!(snapshot.service_capacities.is_none());
    let locations = snapshot.locations.as_ref().unwrap();
    assert_eq!(locations.len(), 8);
    for spawn in &map.spawns {
        match &locations[&spawn.person] {
            Availability::Known { value, .. } => assert_eq!(*value, spawn.region),
            other => panic!("spawn location must be known: {other:?}"),
        }
    }
    let facilities = snapshot.facilities.as_ref().unwrap();
    for (site, descriptor) in [
        (1, "generator:generator-directorate"),
        (2, "market:market-cooperative"),
        (3, "court:district-court"),
    ] {
        let Availability::Known { value, .. } = &facilities[&LocationId(site)] else {
            panic!("facility site {site} is known");
        };
        assert_eq!(value.len(), 1);
        assert_eq!(value[0].descriptor, descriptor);
        assert!(value[0].capacity.is_none(), "features never mint capacity");
    }
    assert_eq!(
        map.snapshot(Tick::new(1), u64::MAX),
        Err(LabWorldError::Overflow)
    );
}

#[test]
fn tiled_import_uses_declared_properties_and_stable_domain_ids() {
    let map = LabWorld::from_tiled_json(&tiled().to_string()).unwrap();
    assert_eq!(
        map.cells,
        vec![
            Terrain::Plain,
            Terrain::Forest,
            Terrain::River,
            Terrain::Urban
        ]
    );
    assert_eq!(map.spawns[0].person.0, 101);
    assert_eq!(map.spawns[0].region, LocationId(1));
    assert_eq!((map.spawns[0].x, map.spawns[0].y), (2, 3));
    assert_eq!(map.facilities[0].region, LocationId(4));
    assert_eq!(map.facilities[0].kind, "market");
    let encoded = serde_json::to_string(&map).unwrap();
    assert_eq!(serde_json::from_str::<LabWorld>(&encoded).unwrap(), map);
    let mut numeric = tiled();
    numeric["layers"][1]["objects"][0]["x"] = json!(32.0);
    numeric["layers"][0]["offsetx"] = json!(0.0);
    assert_eq!(
        LabWorld::from_tiled_json(&numeric.to_string()).unwrap(),
        map
    );
}

#[test]
fn unsupported_encodings_and_ambiguous_domain_data_are_rejected() {
    for (field, value) in [
        ("infinite", json!(true)),
        ("orientation", json!("isometric")),
    ] {
        let mut input = tiled();
        input[field] = value;
        assert!(LabWorld::from_tiled_json(&input.to_string()).is_err());
    }
    let mut input = tiled();
    input["layers"][0]["data"] = json!("base64-data");
    assert!(LabWorld::from_tiled_json(&input.to_string()).is_err());
    let mut input = tiled();
    input["tilesets"][0]["source"] = json!("../external.tsj");
    assert!(LabWorld::from_tiled_json(&input.to_string()).is_err());
    let mut input = tiled();
    input["layers"][0]["data"][0] = json!(999);
    assert!(LabWorld::from_tiled_json(&input.to_string()).is_err());
    let mut input = tiled();
    input["layers"][0]["data"][0] = json!(0x8000_0001_u32);
    assert!(LabWorld::from_tiled_json(&input.to_string()).is_err());
    let mut input = tiled();
    input["layers"][1]["objects"][1]["x"] = json!(1);
    assert!(LabWorld::from_tiled_json(&input.to_string()).is_err());
    let mut input = tiled();
    input["layers"][0]["offsetx"] = json!(32);
    assert!(LabWorld::from_tiled_json(&input.to_string()).is_err());
    let mut input = tiled();
    let duplicate = input["layers"][1]["objects"][1].clone();
    input["layers"][1]["objects"]
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    assert!(LabWorld::from_tiled_json(&input.to_string()).is_err());
}

#[test]
fn canonical_ingress_checks_geometry_spawns_and_versions() {
    let wire = serde_json::to_value(LabWorld::generate(42, 1).unwrap()).unwrap();
    for (field, value) in [
        ("schema_version", json!(9)),
        ("width", json!(0)),
        ("cells", json!([])),
    ] {
        let mut forged = wire.clone();
        forged[field] = value;
        assert!(serde_json::from_value::<LabWorld>(forged).is_err());
    }
    let mut forged = wire;
    forged["spawns"][0]["x"] = json!(32);
    assert!(serde_json::from_value::<LabWorld>(forged).is_err());
}
