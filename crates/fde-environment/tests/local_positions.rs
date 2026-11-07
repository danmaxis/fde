//! D5b: deterministic local anchors and presentation A*.
//!
//! Every anchor is derived from the validated world map and the region's local
//! grid. It never enters canonical state. Unknown is its own outcome, never an
//! invented tile; a shared anchor is spread deterministically in person-id order.
use std::collections::BTreeSet;

use fde_environment::laboratory::{LabWorld, Terrain};
use fde_environment::local_map::{
    COST_TABLE_VERSION, LOCAL_MAP_SCHEMA_VERSION, LocalMap, LocalMapSource, LocationId,
    TerrainSource, traversal_cost,
};
use fde_environment::local_positions::{
    ActivityKind, Anchor, AnchorOutcome, PositionView, anchor_for, astar, path_cost,
    spread_anchors, transit_region,
};
use fde_types::PersonId;

const ALL_ACTIVITIES: [ActivityKind; 9] = [
    ActivityKind::Eat,
    ActivityKind::PurchaseFood,
    ActivityKind::Work,
    ActivityKind::Rest,
    ActivityKind::SeekSafety,
    ActivityKind::Socialize,
    ActivityKind::ShareInformation,
    ActivityKind::Comfort,
    ActivityKind::Wellbeing,
];

/// Build a small local grid from rows. `.` plain, `f` forest, `m` mountain,
/// `#` river water and `=` a ford/bridge. This is a fixture, not a generator.
fn fixture(rows: &[&str]) -> LocalMap {
    let height = u32::try_from(rows.len()).unwrap();
    let width = u32::try_from(rows[0].len()).unwrap();
    let legend = vec![
        Terrain::Plain,
        Terrain::Forest,
        Terrain::Mountain,
        Terrain::River,
    ];
    let mut tiles = Vec::new();
    let mut walkable = Vec::new();
    let mut costs = Vec::new();
    for row in rows {
        assert_eq!(row.len(), width as usize, "fixture rows share a width");
        for cell in row.chars() {
            let (terrain, crossing) = match cell {
                '.' => (Terrain::Plain, false),
                'f' => (Terrain::Forest, false),
                'm' => (Terrain::Mountain, false),
                '#' => (Terrain::River, false),
                '=' => (Terrain::River, true),
                other => panic!("unknown fixture cell {other:?}"),
            };
            let index =
                u8::try_from(legend.iter().position(|entry| *entry == terrain).unwrap()).unwrap();
            tiles.push(index);
            walkable.push(traversal_cost(terrain, crossing).is_some());
            costs.push(traversal_cost(terrain, crossing).unwrap_or(0));
        }
    }
    // The fixture is not a generated map, so derive the gathering tile the
    // generator would: the walkable tile nearest the centre, tied by `(y, x)`.
    let preferred = (width / 2, height / 2);
    let gathering = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .filter(|(x, y)| walkable[(y * width + x) as usize])
        .min_by_key(|(x, y)| (x.abs_diff(preferred.0) + y.abs_diff(preferred.1), *y, *x));
    LocalMap {
        schema_version: LOCAL_MAP_SCHEMA_VERSION,
        region: LocationId(1),
        width,
        height,
        source: LocalMapSource::Generated,
        terrain_source: TerrainSource::Generated,
        legend,
        tiles,
        walkable,
        traversal_cost: costs,
        places: vec![],
        gathering,
        cost_table_version: COST_TABLE_VERSION,
    }
}

fn spawn_of(world: &LabWorld, person: PersonId) -> fde_environment::laboratory::Spawn {
    world
        .spawns
        .iter()
        .find(|spawn| spawn.person == person)
        .cloned()
        .expect("the fixture declares this spawn")
}

fn at(outcome: AnchorOutcome) -> fde_environment::local_positions::LocalAnchor {
    match outcome {
        AnchorOutcome::At(anchor) => anchor,
        other => panic!("expected a local anchor, got {other:?}"),
    }
}

#[test]
fn an_anchor_always_lies_inside_the_canonical_region_and_on_a_walkable_tile() {
    let world = LabWorld::generate_fde15(7, 30).unwrap();
    for region in [1_u64, 2, 3] {
        let region = LocationId(region);
        let local = LocalMap::generate(&world, region).unwrap();
        for person in [PersonId(1), PersonId(4), PersonId(7)] {
            let spawn = spawn_of(&world, person);
            for activity in ALL_ACTIVITIES {
                let anchor = at(anchor_for(
                    &world,
                    &local,
                    person,
                    PositionView::KnownAt(region),
                    Some(activity),
                    Some(&spawn),
                ));
                assert_eq!(anchor.region, region, "{activity:?} in region {region:?}");
                assert!(anchor.x < local.width && anchor.y < local.height);
                let index = (anchor.y * local.width + anchor.x) as usize;
                assert!(
                    local.walkable[index],
                    "{activity:?} anchor {region:?} ({},{}) must be walkable",
                    anchor.x, anchor.y
                );
            }
            let idle = at(anchor_for(
                &world,
                &local,
                person,
                PositionView::KnownAt(region),
                None,
                Some(&spawn),
            ));
            assert_eq!(idle.region, region);
        }
    }
}

#[test]
fn declared_places_are_used_when_the_region_has_them() {
    let world = LabWorld::generate_fde15(7, 30).unwrap();
    let person = PersonId(1);
    let spawn = spawn_of(&world, person);

    let generator_region = LocalMap::generate(&world, LocationId(1)).unwrap();
    let work = at(anchor_for(
        &world,
        &generator_region,
        person,
        PositionView::KnownAt(LocationId(1)),
        Some(ActivityKind::Work),
        Some(&spawn),
    ));
    assert_eq!(work.anchor, Anchor::Place("generator".into()));
    assert_eq!((work.x, work.y), (8, 8));

    let market_region = LocalMap::generate(&world, LocationId(2)).unwrap();
    for activity in [ActivityKind::Eat, ActivityKind::PurchaseFood] {
        let market = at(anchor_for(
            &world,
            &market_region,
            person,
            PositionView::KnownAt(LocationId(2)),
            Some(activity),
            Some(&spawn),
        ));
        assert_eq!(market.anchor, Anchor::Place("market".into()));
        assert_eq!((market.x, market.y), (16, 16));
    }
}

#[test]
fn home_uses_the_spawn_tile_only_in_the_spawn_region() {
    let world = LabWorld::generate_fde15(7, 30).unwrap();
    let person = PersonId(1);
    let spawn = spawn_of(&world, person);
    assert_eq!(spawn.region, LocationId(1));

    let home_region = LocalMap::generate(&world, LocationId(1)).unwrap();
    let home = at(anchor_for(
        &world,
        &home_region,
        person,
        PositionView::KnownAt(LocationId(1)),
        Some(ActivityKind::Rest),
        Some(&spawn),
    ));
    assert_eq!(home.anchor, Anchor::Home);
    let index = (home.y * home_region.width + home.x) as usize;
    assert!(home_region.walkable[index]);
    // The spawn tile is the home tile unless it is not walkable, in which case
    // the nearest walkable tile is used.
    let spawn_index = (spawn.y * home_region.width + spawn.x) as usize;
    if home_region.walkable[spawn_index] {
        assert_eq!((home.x, home.y), (spawn.x, spawn.y));
    }

    let other_region = LocalMap::generate(&world, LocationId(2)).unwrap();
    let rest = at(anchor_for(
        &world,
        &other_region,
        person,
        PositionView::KnownAt(LocationId(2)),
        Some(ActivityKind::Rest),
        Some(&spawn),
    ));
    assert_eq!(rest.anchor, Anchor::Rest);
    assert_ne!((rest.x, rest.y), (spawn.x, spawn.y));
}

#[test]
fn unknown_gives_no_marker() {
    let world = LabWorld::generate(7, 4).unwrap();
    let local = LocalMap::generate(&world, LocationId(1)).unwrap();
    assert_eq!(
        anchor_for(
            &world,
            &local,
            PersonId(1),
            PositionView::Unknown,
            None,
            None
        ),
        AnchorOutcome::Unknown
    );
}

#[test]
fn in_transit_region_progress_is_monotonic_over_ticks() {
    let path = [LocationId(1), LocationId(2), LocationId(3)];
    let duration = 10;
    let mut previous = None;
    for remaining in (0..=duration).rev() {
        let region = transit_region(&path, duration, remaining).unwrap();
        if let Some(previous) = previous {
            assert!(region.0 >= previous, "region must not move backwards");
        }
        previous = Some(region.0);
    }
    assert_eq!(transit_region(&path, duration, 10), Some(LocationId(1)));
    assert_eq!(transit_region(&path, duration, 0), Some(LocationId(3)));
    assert_eq!(transit_region(&[], duration, 0), None);
    // A zero-duration journey is already at its destination, never a division.
    assert_eq!(transit_region(&path, 0, 0), Some(LocationId(3)));
}

#[test]
fn transit_anchors_sit_on_the_edge_facing_the_next_or_previous_region() {
    let world = LabWorld::generate_fde15(7, 30).unwrap();
    let person = PersonId(1);
    let spawn = spawn_of(&world, person);
    let path = [LocationId(1), LocationId(2)];
    let duration = 4;

    let departure_region = transit_region(&path, duration, duration).unwrap();
    let departure_map = LocalMap::generate(&world, departure_region).unwrap();
    let departure = at(anchor_for(
        &world,
        &departure_map,
        person,
        PositionView::InTransit {
            path: &path,
            duration,
            remaining: duration,
        },
        None,
        Some(&spawn),
    ));
    assert_eq!(departure.anchor, Anchor::Edge);
    assert_eq!(departure.region, LocationId(1));
    // Region 2 is to the right of region 1 in the 24-wide world grid.
    assert_eq!(departure.x, departure_map.width - 1);
    assert!(departure_map.walkable[(departure.y * departure_map.width + departure.x) as usize]);

    let arrival_region = transit_region(&path, duration, 0).unwrap();
    let arrival_map = LocalMap::generate(&world, arrival_region).unwrap();
    let arrival = at(anchor_for(
        &world,
        &arrival_map,
        person,
        PositionView::InTransit {
            path: &path,
            duration,
            remaining: 0,
        },
        None,
        Some(&spawn),
    ));
    assert_eq!(arrival.anchor, Anchor::Edge);
    assert_eq!(arrival.region, LocationId(2));
    assert_eq!(arrival.x, 0, "region 1 is to the left of region 2");
    assert!(arrival_map.walkable[(arrival.y * arrival_map.width + arrival.x) as usize]);
}

#[test]
fn a_missing_journey_is_in_transit_unknown() {
    let world = LabWorld::generate(7, 4).unwrap();
    let local = LocalMap::generate(&world, LocationId(1)).unwrap();
    assert_eq!(
        anchor_for(
            &world,
            &local,
            PersonId(1),
            PositionView::InTransit {
                path: &[],
                duration: 0,
                remaining: 0,
            },
            None,
            None,
        ),
        AnchorOutcome::InTransitUnknown
    );
}

#[test]
fn astar_is_optimal_avoids_water_and_is_stable() {
    // A wall of water forces the route around it.
    let local = fixture(&[".....", ".###.", "....."]);
    let from = (0, 1);
    let to = (4, 1);
    let first = astar(&local, from, to).expect("a route exists around the water");
    assert_eq!(first.first(), Some(&from));
    assert_eq!(first.last(), Some(&to));
    for (x, y) in &first {
        assert!(
            local.walkable[(y * local.width + x) as usize],
            "A* must never route through water at ({x},{y})"
        );
    }
    assert_eq!(
        path_cost(&local, &first),
        Some(6),
        "the detour is six steps"
    );
    assert_eq!(astar(&local, from, to), Some(first), "A* is stable");

    // Expensive terrain is only taken when it really is cheaper.
    let local = fixture(&[".f.", "...", "..."]);
    let direct = astar(&local, (0, 0), (2, 0)).expect("a route exists");
    assert_eq!(
        path_cost(&local, &direct),
        Some(3),
        "forest costs two, total three"
    );
    let local = fixture(&[".mm.", "...."]);
    let around = astar(&local, (0, 0), (3, 0)).expect("a route exists");
    assert_eq!(path_cost(&local, &around), Some(5), "the plain detour wins");
    assert_eq!(around, vec![(0, 0), (0, 1), (1, 1), (2, 1), (3, 1), (3, 0)]);
}

#[test]
fn astar_refuses_an_unwalkable_endpoint() {
    let local = fixture(&["..#", "..."]);
    assert_eq!(astar(&local, (0, 0), (2, 0)), None);
    assert_eq!(astar(&local, (2, 0), (0, 0)), None);
    assert_eq!(astar(&local, (0, 0), (9, 9)), None);
}

#[test]
fn spreading_is_deterministic_and_uses_the_nearest_free_tiles() {
    let local = fixture(&[".....", ".....", ".....", ".....", "....."]);
    let preferred = vec![
        (PersonId(3), (2, 2)),
        (PersonId(1), (2, 2)),
        (PersonId(2), (2, 2)),
    ];
    let first = spread_anchors(&local, &preferred);
    let second = spread_anchors(&local, &preferred);
    assert_eq!(first, second, "the same input spreads the same way");

    let mut reversed = preferred.clone();
    reversed.reverse();
    assert_eq!(
        spread_anchors(&local, &reversed),
        first,
        "input order never matters"
    );

    // Person 1 is the first in stable id order and keeps the anchor; the next
    // two take the nearest free tiles, ties broken by (y, x).
    assert_eq!(first[&PersonId(1)], (2, 2));
    assert_eq!(first[&PersonId(2)], (2, 1));
    assert_eq!(first[&PersonId(3)], (1, 2));
    let tiles: BTreeSet<_> = first.values().copied().collect();
    assert_eq!(tiles.len(), 3, "every person gets a distinct tile");
}

#[test]
fn spreading_can_never_pick_water() {
    let local = fixture(&[".#.", ".#.", ".#."]);
    let spread = spread_anchors(
        &local,
        &[
            (PersonId(1), (0, 1)),
            (PersonId(2), (0, 1)),
            (PersonId(3), (0, 1)),
        ],
    );
    for (x, y) in spread.values() {
        assert!(local.walkable[(y * local.width + x) as usize]);
    }
}

#[test]
fn an_anchor_can_be_rendered_without_the_local_grid_leaving_the_addon() {
    assert_eq!(Anchor::Home.label(), "home");
    assert_eq!(Anchor::Rest.label(), "rest");
    assert_eq!(Anchor::Gathering.label(), "gathering");
    assert_eq!(Anchor::Edge.label(), "edge");
    assert_eq!(Anchor::Place("market".into()).label(), "place:market");
}
