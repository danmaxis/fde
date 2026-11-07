//! Authored local tile layers (gap round §6.4, `data-tiled-local`).
//!
//! A Tiled map may name tile layers `local:<region>`. Each is exactly
//! `quadrant_size`² and its gids map to terrains through the same `fde.terrain`
//! tile property the `terrain` layer uses. Authored terrain is explicit, so the
//! local derivation uses it verbatim: no blending, no invented river band and no
//! silently moved facility.
use fde_environment::laboratory::{FacilityPlacement, LabWorld, LabWorldError, Terrain};
use fde_environment::local_map::{
    LocalMap, LocalMapError, MAX_AUTHORED_LOCAL_TILES, TerrainSource,
};
use fde_types::LocationId;
use serde_json::{Value, json};

/// Gid 1 plain, 2 forest, 3 river, 4 urban.
fn tiled() -> Value {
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

fn local_layer(name: &str, side: u64, data: Vec<u64>) -> Value {
    json!({
        "type":"tilelayer", "name":name, "width":side, "height":side, "data":data
    })
}

fn with_layer(map: &Value, layer: Value) -> Value {
    let mut map = map.clone();
    map["layers"].as_array_mut().unwrap().push(layer);
    map
}

fn import(map: &Value) -> Result<LabWorld, LabWorldError> {
    LabWorld::from_tiled_json(&map.to_string())
}

#[test]
fn an_authored_local_layer_is_imported_and_used_verbatim() {
    let mut data = vec![2_u64; 32 * 32];
    data[0] = 4; // (0, 0) is urban
    data[16 * 32 + 31] = 3; // (31, 16) is river water
    let map = import(&with_layer(&tiled(), local_layer("local:1", 32, data))).unwrap();

    let layer = map
        .local_terrain
        .get(&LocationId(1))
        .expect("region 1 is authored");
    assert_eq!(layer.len(), 32 * 32);
    assert_eq!(layer[0], Terrain::Urban);
    assert_eq!(layer[1], Terrain::Forest);
    assert_eq!(layer[16 * 32 + 31], Terrain::River);

    let local = LocalMap::generate(&map, LocationId(1)).unwrap();
    local.validate(&map).unwrap();
    assert_eq!(local.terrain_source, TerrainSource::Authored);
    assert_eq!(local.legend[local.tiles[0] as usize], Terrain::Urban);
    assert_eq!(local.legend[local.tiles[1] as usize], Terrain::Forest);
    // Authored terrain is not blended and no invented crossing is added.
    assert_eq!(
        local.legend[local.tiles[16 * 32 + 31] as usize],
        Terrain::River
    );
    assert!(
        !local.walkable[16 * 32 + 31],
        "authored water is impassable"
    );
    assert_eq!(local.traversal_cost[16 * 32 + 31], 0);
    assert!(local.places.is_empty(), "region 1 declares no facility");
    assert_eq!(
        local.gathering,
        Some((16, 16)),
        "no places: the nearest walkable tile to the region centre"
    );
    for (index, walkable) in local.walkable.iter().enumerate() {
        if *walkable {
            let terrain = local.legend[local.tiles[index] as usize];
            let expected = match terrain {
                Terrain::Forest => 2,
                Terrain::Mountain => 4,
                _ => 1,
            };
            assert_eq!(local.traversal_cost[index], expected, "cost at {index}");
        }
    }

    // A region with no authored layer keeps the seeded derivation.
    let generated = LocalMap::generate(&map, LocationId(2)).unwrap();
    generated.validate(&map).unwrap();
    assert_eq!(generated.terrain_source, TerrainSource::Generated);

    // The authored terrain survives the documented wire round trip.
    let encoded = serde_json::to_string(&map).unwrap();
    assert!(encoded.contains(r#""local_terrain":{"1":"#), "{encoded}");
    assert_eq!(serde_json::from_str::<LabWorld>(&encoded).unwrap(), map);
}

#[test]
fn authored_local_layers_reject_duplicates_wrong_sizes_unknown_gids_and_bad_regions() {
    // A region is authored twice.
    let mut data = vec![1_u64; 32 * 32];
    data[12 * 32 + 10] = 1;
    let duplicate = with_layer(
        &with_layer(&tiled(), local_layer("local:1", 32, data.clone())),
        local_layer("local:1", 32, data.clone()),
    );
    assert_eq!(import(&duplicate), Err(LabWorldError::InvalidGeometry));

    // A local layer that is not quadrant_size by quadrant_size.
    let wrong = with_layer(&tiled(), local_layer("local:1", 8, vec![1; 8 * 8]));
    assert_eq!(import(&wrong), Err(LabWorldError::InvalidGeometry));

    // A local layer with a gid the tilesets do not define.
    let mut unknown = vec![1_u64; 32 * 32];
    unknown[0] = 999;
    let unknown = with_layer(&tiled(), local_layer("local:1", 32, unknown));
    assert_eq!(import(&unknown), Err(LabWorldError::InvalidTile));

    // Regions are positive and within the world map's width * height (four).
    for name in ["local:0", "local:5", "local:x", "local:"] {
        let layer = local_layer(name, 32, vec![1; 32 * 32]);
        assert_eq!(
            import(&with_layer(&tiled(), layer)),
            Err(LabWorldError::InvalidPlacement),
            "{name}"
        );
    }
}

#[test]
fn a_facility_on_authored_water_or_a_disconnected_place_is_refused_at_import() {
    // The demo declares its market in region 4 at local (10, 12).
    let mut water = vec![1_u64; 32 * 32];
    water[12 * 32 + 10] = 3;
    let wet = with_layer(&tiled(), local_layer("local:4", 32, water));
    assert_eq!(import(&wet), Err(LabWorldError::InvalidPlacement));

    // Two facilities cut off from each other by authored water.
    let mut two = tiled();
    let mut second = two["layers"][1]["objects"][0].clone();
    second["id"] = json!(3);
    second["name"] = json!("depot");
    second["properties"][0]["value"] = json!("depot");
    second["properties"][1]["value"] = json!(0);
    second["properties"][2]["value"] = json!(0);
    two["layers"][1]["objects"]
        .as_array_mut()
        .unwrap()
        .push(second);
    let mut islands = vec![3_u64; 32 * 32];
    islands[12 * 32 + 10] = 1;
    islands[0] = 1;
    let split = with_layer(&two, local_layer("local:4", 32, islands));
    assert_eq!(import(&split), Err(LabWorldError::InvalidPlacement));
}

#[test]
fn generation_never_moves_a_facility_off_authored_water() {
    // A hand-built world bypasses import: generation must not force the tile
    // walkable or carve a corridor around it.
    let world = LabWorld {
        schema_version: 1,
        source: "tiled-json.v1".into(),
        seed: None,
        width: 1,
        height: 1,
        quadrant_size: 8,
        cells: vec![Terrain::Plain],
        facilities: vec![FacilityPlacement {
            id: "market".into(),
            kind: "market".into(),
            region: LocationId(1),
            x: 2,
            y: 2,
        }],
        spawns: vec![],
        local_terrain: [(
            LocationId(1),
            (0..8 * 8)
                .map(|index| {
                    if index == 2 * 8 + 2 {
                        Terrain::River
                    } else {
                        Terrain::Plain
                    }
                })
                .collect(),
        )]
        .into_iter()
        .collect(),
    };
    let local = LocalMap::generate(&world, LocationId(1)).unwrap();
    assert_eq!(local.terrain_source, TerrainSource::Authored);
    assert!(
        !local.walkable[2 * 8 + 2],
        "the facility tile is not forced"
    );
    assert_eq!(local.places[0].x, 2);
    assert_eq!(local.places[0].y, 2);
    assert_eq!(local.validate(&world), Err(LocalMapError::NotWalkable));
}

#[test]
fn authored_local_layers_are_bounded_before_allocation() {
    // 257² = 66_049 exceeds the 65_536-tile local budget.
    let mut wide = tiled();
    wide["width"] = json!(1);
    wide["height"] = json!(1);
    wide["properties"][0]["value"] = json!(257);
    wide["layers"] = json!([
        {"type":"tilelayer","name":"terrain","width":1,"height":1,"data":[1]}
    ]);
    let wide = with_layer(&wide, local_layer("local:1", 257, vec![1; 257 * 257]));
    assert_eq!(import(&wide), Err(LabWorldError::Unsupported));

    // 256² = 65_536 per layer; 17 authored regions exceed 1_048_576 total.
    let mut many = tiled();
    many["width"] = json!(4);
    many["height"] = json!(5);
    many["properties"][0]["value"] = json!(256);
    many["layers"] = json!([
        {"type":"tilelayer","name":"terrain","width":4,"height":5,
         "data":vec![1; 20]}
    ]);
    let mut layers = Vec::new();
    for region in 1..=17 {
        layers.push(local_layer(
            &format!("local:{region}"),
            256,
            vec![1; 256 * 256],
        ));
    }
    many["layers"].as_array_mut().unwrap().extend(layers);
    assert_eq!(import(&many), Err(LabWorldError::Capacity));
    assert_eq!(MAX_AUTHORED_LOCAL_TILES, 1_048_576);
}

#[test]
fn maps_without_authored_layers_keep_their_wire_form() {
    let generated = LabWorld::generate(42, 3).unwrap();
    let fde15 = LabWorld::generate_fde15(7, 8).unwrap();
    let demo =
        LabWorld::from_tiled_json(include_str!("../../../scenarios/laboratory/tiled-demo.tmj"))
            .unwrap();
    for map in [&generated, &fde15, &demo] {
        assert!(map.local_terrain.is_empty());
        let text = serde_json::to_string(map).unwrap();
        assert!(!text.contains("local_terrain"), "{text}");
        assert_eq!(serde_json::from_str::<LabWorld>(&text).unwrap(), *map);
    }
    // Frozen pre-change bytes: adding the field must not add a member.
    assert_eq!(
        serde_json::to_string(&demo).unwrap(),
        concat!(
            r#"{"schema_version":1,"source":"tiled-json.v1","seed":null,"#,
            r#""width":2,"height":2,"quadrant_size":32,"#,
            r#""cells":["plain","forest","river","urban"],"#,
            r#""facilities":[{"id":"market","kind":"market","region":4,"x":10,"y":12}],"#,
            r#""spawns":[{"person":1,"region":1,"x":2,"y":3}]}"#
        )
    );
}
