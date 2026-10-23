use fde_environment::semantic_graph::{GraphError, SemanticGraph, TravelPlan};
use fde_environment_api::Availability;
use fde_types::{LocationId, Tick};

const EXAMPLE: &str =
    include_str!("../../../FDE_Documentacao_v0.2/examples/semantic_game_manifest.json");

#[test]
fn accumulated_route_cost_cannot_exceed_snapshot_quantity_range() {
    let mut manifest: serde_json::Value = serde_json::from_str(EXAMPLE).unwrap();
    for edge in manifest["edges"].as_array_mut().unwrap() {
        edge["cost"] = serde_json::json!(i64::MAX / 1000);
    }
    assert_eq!(
        SemanticGraph::from_manifest(&manifest.to_string(), None, Tick::ZERO).unwrap_err(),
        GraphError::CostOverflow
    );
}

#[test]
fn original_manifest_loads_and_json_roundtrips_persisted_mapping() {
    let graph = SemanticGraph::from_manifest(EXAMPLE, None, Tick::ZERO).unwrap();
    assert_eq!(graph.locations().len(), 3);
    assert_eq!(graph.source(), "adapter:curated_manifest");
    assert_eq!(graph.capabilities()["read_native_terrain"], "unsupported");
    assert_eq!(
        graph.locations()[&LocationId(1)].provenance.source_id,
        graph.source()
    );
    assert_eq!(graph.edges()["road_1"].provenance.source_id, graph.source());
    let snapshot = graph.environment_snapshot(Tick::ZERO).unwrap();
    assert!(snapshot.travel_costs.is_some());
    assert!(snapshot.stock_observations.is_none());
    assert!(snapshot.opportunities.is_none());
    assert!(
        matches!(graph.route_by_external_id("market", "guard_post", Tick::ZERO),
        Availability::Known { value: TravelPlan { locations, route_ids, total_cost: 2, unit }, .. }
            if locations == vec![LocationId(1), LocationId(2)] && route_ids == vec!["road_1"] && unit == "abstract_cost")
    );
    let decoded = SemanticGraph::from_json(&graph.to_json().unwrap(), Tick::ZERO).unwrap();
    assert_eq!(decoded, graph);
}

#[test]
fn deterministic_equal_cost_route_uses_lexicographic_location_path() {
    let json = r#"{"schema_version":1,"source":"test","map_mode":"semantic_graph","locations":[{"id":"a","kind":"x","name":"A","position":null},{"id":"b","kind":"x","name":"B","position":null},{"id":"c","kind":"x","name":"C","position":null},{"id":"d","kind":"x","name":"D","position":null}],"edges":[{"id":"ab","from":"a","to":"b","cost":1,"unit":"u","bidirectional":true},{"id":"bd","from":"b","to":"d","cost":1,"unit":"u","bidirectional":true},{"id":"ac","from":"a","to":"c","cost":1,"unit":"u","bidirectional":true},{"id":"cd","from":"c","to":"d","cost":1,"unit":"u","bidirectional":true}],"capabilities":{}}"#;
    let graph = SemanticGraph::from_manifest(json, None, Tick::ZERO).unwrap();
    let route = graph.route_by_external_id("a", "d", Tick::ZERO);
    assert!(
        matches!(route, Availability::Known { value: TravelPlan { locations, route_ids, .. }, .. } if locations == vec![LocationId(1), LocationId(2), LocationId(4)] && route_ids == vec!["ab", "bd"])
    );
}

#[test]
fn snapshots_report_shortest_costs_for_multihop_pairs_and_self_routes() {
    let graph = SemanticGraph::from_manifest(EXAMPLE, None, Tick::ZERO).unwrap();
    let snapshot = graph.environment_snapshot(Tick::ZERO).unwrap();
    let costs = snapshot.travel_costs.unwrap();
    let market = graph.mapping().get("market").unwrap();
    let guard = graph.mapping().get("guard_post").unwrap();
    let village = graph.mapping().get("village").unwrap();
    assert!(
        matches!(costs[&guard][&village], Availability::Known { value, .. } if value.scaled() == 7_000)
    );
    assert!(
        matches!(costs[&village][&village], Availability::Known { value, .. } if value == fde_types::Quantity::ZERO)
    );
    assert!(!costs.contains_key(&LocationId(99)));
    assert!(matches!(
        graph.route_by_external_id("guard_post", "village", Tick::ZERO),
        Availability::Known {
            value: TravelPlan { total_cost: 7, .. },
            ..
        }
    ));
    assert_eq!(market, LocationId(1));
}

#[test]
fn snapshot_parallel_edges_match_cheapest_route_and_zero_cost_cycles_terminate() {
    let json = r#"{"schema_version":1,"source":"test","map_mode":"semantic_graph","locations":[{"id":"a","kind":"x","name":"A","position":null},{"id":"b","kind":"x","name":"B","position":null},{"id":"c","kind":"x","name":"C","position":null}],"edges":[{"id":"a_expensive","from":"a","to":"b","cost":9,"unit":"u","bidirectional":true},{"id":"z_cheap","from":"a","to":"b","cost":2,"unit":"u","bidirectional":true},{"id":"bc","from":"b","to":"c","cost":0,"unit":"u","bidirectional":true},{"id":"ca","from":"c","to":"a","cost":0,"unit":"u","bidirectional":true}],"capabilities":{}}"#;
    let graph = SemanticGraph::from_manifest(json, None, Tick::ZERO).unwrap();
    let a = graph.mapping().get("a").unwrap();
    let b = graph.mapping().get("b").unwrap();
    let snapshot = graph.environment_snapshot(Tick::ZERO).unwrap();
    assert!(
        matches!(snapshot.travel_costs.unwrap()[&a][&b], Availability::Known { value, .. } if value.scaled() == 0)
    );
    assert!(
        matches!(graph.route_by_external_id("a", "b", Tick::ZERO), Availability::Known { value: TravelPlan { total_cost: 0, route_ids, .. }, .. } if route_ids == vec!["ca", "bc"])
    );
}

#[test]
fn future_graph_and_expired_edge_are_not_reported_as_current_routes() {
    let future = SemanticGraph::from_manifest(EXAMPLE, None, Tick::new(5)).unwrap();
    assert!(matches!(
        future.route_by_external_id("market", "guard_post", Tick::new(4)),
        Availability::TemporarilyUnavailable
    ));

    let graph = SemanticGraph::from_manifest(EXAMPLE, None, Tick::ZERO).unwrap();
    let mut encoded: serde_json::Value = serde_json::from_str(&graph.to_json().unwrap()).unwrap();
    encoded["edges"]["road_1"]["provenance"]["expires_at"] = 0.into();
    let graph = SemanticGraph::from_json(&encoded.to_string(), Tick::ZERO).unwrap();
    assert!(matches!(
        graph.route_by_external_id("market", "guard_post", Tick::new(1)),
        Availability::Stale { .. }
    ));
    let snapshot = graph.environment_snapshot(Tick::new(1)).unwrap();
    assert!(matches!(
        snapshot.travel_costs.unwrap()[&LocationId(1)][&LocationId(2)],
        Availability::Stale { .. }
    ));
}

#[test]
fn forged_persisted_graph_with_inconsistent_keys_or_profiles_is_rejected() {
    let graph = SemanticGraph::from_manifest(EXAMPLE, None, Tick::ZERO).unwrap();
    let mut encoded: serde_json::Value = serde_json::from_str(&graph.to_json().unwrap()).unwrap();
    let location = encoded["locations"]["1"].clone();
    encoded["locations"].as_object_mut().unwrap().remove("1");
    encoded["locations"]["9"] = location;
    assert!(matches!(
        SemanticGraph::from_json(&encoded.to_string(), Tick::ZERO),
        Err(GraphError::InvalidMapping | GraphError::InvalidProfile)
    ));
    let mut encoded: serde_json::Value = serde_json::from_str(&graph.to_json().unwrap()).unwrap();
    let edge = encoded["edges"]["road_1"].clone();
    encoded["edges"].as_object_mut().unwrap().remove("road_1");
    encoded["edges"]["fake"] = edge;
    assert!(matches!(
        SemanticGraph::from_json(&encoded.to_string(), Tick::ZERO),
        Err(GraphError::InvalidProfile)
    ));
}

#[test]
fn blocked_stale_partial_unknown_unreachable_and_unsupported_are_distinct() {
    let mut graph = SemanticGraph::from_manifest(EXAMPLE, None, Tick::ZERO).unwrap();
    graph.set_route_blocked("road_1", true).unwrap();
    graph.set_route_blocked("road_2", true).unwrap();
    assert!(
        matches!(graph.route_by_external_id("market", "guard_post", Tick::ZERO),
        Availability::Known { value: TravelPlan { locations, .. }, .. } if locations.is_empty())
    );
    graph.set_manifest_complete(false);
    assert!(matches!(
        graph.route_by_external_id("market", "guard_post", Tick::ZERO),
        Availability::Unknown
    ));
    graph.set_manifest_complete(true);
    assert!(matches!(
        graph.route_by_external_id("market", "guard_post", Tick::new(101)),
        Availability::Stale { .. }
    ));
    assert!(matches!(
        graph.route_by_external_id("market", "missing", Tick::ZERO),
        Availability::Unknown
    ));
    let unsupported = SemanticGraph::unsupported();
    assert!(matches!(
        unsupported.route_by_external_id("market", "guard_post", Tick::ZERO),
        Availability::Unsupported
    ));
}

#[test]
fn mappings_append_and_referenced_location_removal_is_rejected() {
    let first = SemanticGraph::from_manifest(EXAMPLE, None, Tick::ZERO).unwrap();
    let update = EXAMPLE.replace(
        "{\"id\":\"village\", \"kind\":\"settlement\", \"name\":\"Vila\", \"position\":null}",
        "{\"id\":\"village\", \"kind\":\"settlement\", \"name\":\"Vila\", \"position\":null}, {\"id\":\"new_location\", \"kind\":\"outpost\", \"name\":\"Outpost\", \"position\":null}",
    );
    let mut next = first.clone();
    next.update_manifest(&update, Tick::ZERO).unwrap();
    assert_eq!(next.mapping().get("market"), first.mapping().get("market"));
    assert_eq!(next.mapping().get("new_location"), Some(LocationId(4)));
    assert!(matches!(
        next.remove_location("market"),
        Err(GraphError::LocationReferenced(_))
    ));
}

#[test]
fn actor_and_incident_references_prevent_location_removal() {
    let one_location = r#"{"schema_version":1,"source":"test","map_mode":"semantic_graph","locations":[{"id":"village","kind":"settlement","name":"Village","position":null}],"edges":[],"capabilities":{}}"#;
    let mut graph = SemanticGraph::from_manifest(one_location, None, Tick::ZERO).unwrap();
    graph.attach_actor("npc:1", "village").unwrap();
    assert!(matches!(
        graph.remove_location("village"),
        Err(GraphError::LocationReferenced(id)) if id == "village"
    ));
    let mut graph = SemanticGraph::from_manifest(one_location, None, Tick::ZERO).unwrap();
    graph
        .add_incident_reference("village", "incident:1")
        .unwrap();
    assert!(matches!(
        graph.remove_location("village"),
        Err(GraphError::LocationReferenced(id)) if id == "village"
    ));
}

#[test]
fn malformed_ids_cost_units_and_checked_total_cost_are_rejected() {
    assert!(matches!(
        SemanticGraph::from_manifest(
            &EXAMPLE.replace("\"id\":\"guard_post\"", "\"id\":\"market\""),
            None,
            Tick::ZERO
        ),
        Err(GraphError::DuplicateId(_))
    ));
    assert!(matches!(
        SemanticGraph::from_manifest(
            &EXAMPLE.replace("\"schema_version\": 1", "\"schema_version\": 9"),
            None,
            Tick::ZERO
        ),
        Err(GraphError::UnsupportedSchema(9))
    ));
    assert!(matches!(
        SemanticGraph::from_manifest(
            &EXAMPLE.replace("\"id\":\"market\"", "\"id\":\"\""),
            None,
            Tick::ZERO
        ),
        Err(GraphError::EmptyField(_))
    ));
    assert!(matches!(
        SemanticGraph::from_manifest(
            &EXAMPLE.replace("\"to\":\"guard_post\"", "\"to\":\"missing\""),
            None,
            Tick::ZERO
        ),
        Err(GraphError::UnresolvedLocation(_))
    ));
    assert!(matches!(
        SemanticGraph::from_manifest(
            &EXAMPLE.replacen("abstract_cost", "minutes", 1),
            None,
            Tick::ZERO
        ),
        Err(GraphError::MixedCostUnits)
    ));
    let overflow = EXAMPLE
        .replace("\"cost\":2", "\"cost\":18446744073709551615")
        .replace("\"cost\":5", "\"cost\":1");
    assert_eq!(
        SemanticGraph::from_manifest(&overflow, None, Tick::ZERO).unwrap_err(),
        GraphError::CostOverflow
    );
}

#[test]
fn three_node_two_edge_logistics_runs_for_one_thousand_ticks() {
    use fde_core::foundation::Society;
    use fde_types::{OrganizationId, Quantity, ResourceId};

    let mut graph = SemanticGraph::from_manifest(EXAMPLE, None, Tick::ZERO).unwrap();
    let mut society = Society::new(
        [],
        [OrganizationId(1), OrganizationId(2)],
        [
            (
                OrganizationId(1),
                ResourceId(1),
                Quantity::from_scaled(1_000_000).unwrap(),
            ),
            (OrganizationId(2), ResourceId(1), Quantity::ZERO),
        ],
    )
    .unwrap();
    for tick in 0..1_000 {
        if tick % 100 == 0 && tick > 0 {
            graph.update_manifest(EXAMPLE, Tick::new(tick)).unwrap();
        }
        let route = graph.route_by_external_id("market", "guard_post", Tick::new(tick));
        assert!(matches!(route, Availability::Known { .. }));
        society
            .transfer(
                OrganizationId(1),
                OrganizationId(2),
                ResourceId(1),
                Quantity::from_scaled(10).unwrap(),
            )
            .unwrap();
        society.advance(1).unwrap();
    }
    assert_eq!(
        society.balance(OrganizationId(1), ResourceId(1)),
        Some(Quantity::from_scaled(990_000).unwrap())
    );
    assert_eq!(
        society.balance(OrganizationId(2), ResourceId(1)),
        Some(Quantity::from_scaled(10_000).unwrap())
    );
}
