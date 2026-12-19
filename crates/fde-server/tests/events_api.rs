//! D1: the read-only event-history routes.
//!
//! `GET /api/v1/events` pages the runtime's retained causal log (not the
//! snapshot's bounded presentation window) and `GET /api/v1/events/{id}/causes`
//! returns the recorded causal neighbourhood. Both are reads: the state
//! version, the state hash and the recorded events must be identical before and
//! after, including for rejected queries.
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_runtime::{Runtime, Scenario};
use fde_server::{
    BackendError, BackendSnapshot, Control, LabBackend, MAX_RECENT_EVENTS, RuntimeBackend,
    ServerConfig, build_app,
};
use serde_json::{Value, json};
use tower::ServiceExt;

const INSTANCE: &str = "events-test";

async fn get(app: &axum::Router, uri: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .uri(uri)
        .header("host", "localhost:8080")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn control(id: &str, version: u64) -> Value {
    json!({"schema_version":1,"request_id":id,"expected_instance_id":INSTANCE,"expected_state_version":version})
}

async fn post(app: &axum::Router, route: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(route)
        .header("host", "localhost:8080")
        .header("content-type", "application/json")
        .header("x-fde-lab", "1")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

/// A real runtime, paused, after `ticks` explicit autonomous ticks.
async fn app_after_ticks(ticks: u64) -> (axum::Router, fde_server::LabHandle) {
    let (app, handle) = build_app(
        RuntimeBackend::new(Scenario::laboratory(42011).unwrap()).unwrap(),
        ServerConfig::new(8080, INSTANCE, None).unwrap(),
    )
    .unwrap();
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let (status, started) = post(
        &app,
        "/api/v1/simulation/start",
        control("start", snapshot["state_version"].as_u64().unwrap()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    let mut stepped = 0;
    while stepped < ticks {
        let batch = (ticks - stepped).min(100);
        for _ in 0..batch {
            assert!(handle.pump_once().await.unwrap());
        }
        stepped += batch;
    }
    let (status, paused) = post(
        &app,
        "/api/v1/simulation/pause",
        control(
            "pause",
            snapshot["state_version"].as_u64().unwrap() + stepped,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paused}");
    (app, handle)
}

fn ids(events: &Value) -> Vec<u64> {
    events
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["id"].as_u64().unwrap())
        .collect()
}

#[tokio::test]
async fn the_history_route_pages_the_retained_log_without_touching_canonical_state() {
    let (app, _handle) = app_after_ticks(4).await;
    let (_, before) = get(&app, "/api/v1/simulation/state").await;

    let history = before["scenario"]["event_window"]["total"]
        .as_u64()
        .unwrap();
    let (status, page) = get(&app, "/api/v1/events?limit=256").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["schema_version"], 1);
    assert_eq!(page["instance_id"], before["instance_id"]);
    assert_eq!(page["state_version"], before["state_version"]);
    assert_eq!(page["tick"], before["tick"]);
    let page_ids = ids(&page["events"]);
    assert_eq!(page_ids.len(), 256);
    assert!(
        page_ids.windows(2).all(|pair| pair[0] < pair[1]),
        "ascending event-ID order: {page_ids:?}"
    );
    assert_eq!(page["total_matching"], json!(history));
    assert_eq!(page["next_after"], json!(255));
    // The records are the runtime's own wire form, not a re-rendering: the
    // newest retained event is exactly the snapshot window's last record.
    let window = before["events"].as_array().unwrap();
    let (_, tail) = get(
        &app,
        &format!("/api/v1/events?after={}&limit=256", history - 2),
    )
    .await;
    assert_eq!(
        tail["events"].as_array().unwrap().last().unwrap(),
        window.last().unwrap()
    );
    assert_eq!(tail["next_after"], Value::Null);

    // Read-only: the state version, the hash and the recorded events are equal.
    let (_, after) = get(&app, "/api/v1/simulation/state").await;
    assert_eq!(after, before);
}

#[tokio::test]
async fn the_history_route_pages_older_events_the_snapshot_window_omitted() {
    // Enough ticks that the snapshot's presentation window drops real records.
    let (app, _handle) = app_after_ticks(4).await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let window = &snapshot["scenario"]["event_window"];
    let omitted = window["omitted"].as_u64().unwrap();
    assert!(
        omitted > 0,
        "expected a bounded window with omitted history: {window}"
    );
    assert_eq!(window["limit"], json!(MAX_RECENT_EVENTS));
    let window_ids = ids(&snapshot["events"]);
    assert_eq!(window_ids.len(), MAX_RECENT_EVENTS);
    let first_window_id = window_ids[0];

    // The oldest retained record is retrievable even though the window hides it.
    let (status, oldest) = get(&app, "/api/v1/events?limit=1").await;
    assert_eq!(status, StatusCode::OK, "{oldest}");
    assert_eq!(ids(&oldest["events"]), vec![0]);
    assert_eq!(oldest["next_after"], json!(0));
    assert_eq!(
        oldest["total_matching"],
        json!(first_window_id + MAX_RECENT_EVENTS as u64)
    );

    // `before` returns the events immediately older than the window, ascending.
    let (status, older) = get(
        &app,
        &format!("/api/v1/events?before={first_window_id}&limit=3"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{older}");
    let older_ids = ids(&older["events"]);
    assert_eq!(older_ids.len(), 3);
    assert!(older_ids.iter().all(|id| *id < first_window_id));
    assert_eq!(
        older_ids.last().copied(),
        Some(first_window_id - 1),
        "the page must end at the window boundary, with no gap"
    );
    assert_eq!(older["next_after"], json!(first_window_id - 1));
}

#[tokio::test]
async fn the_history_route_filters_by_tick_actor_and_rule_and_pages_by_cursor() {
    let (app, _handle) = app_after_ticks(4).await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let history = snapshot["scenario"]["event_window"]["total"]
        .as_u64()
        .unwrap();
    let (_, all) = get(&app, "/api/v1/events?limit=256").await;
    let events = all["events"].as_array().unwrap().clone();
    assert_eq!(events.len(), 256);

    // A stable page and its continuation.
    let (status, first) = get(&app, "/api/v1/events?limit=2").await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(ids(&first["events"]), ids(&json!(events[..2])));
    assert_eq!(first["next_after"], json!(events[1]["id"]));
    assert_eq!(first["total_matching"], json!(history));
    let (_, second) = get(
        &app,
        &format!(
            "/api/v1/events?after={}&limit=2",
            events[1]["id"].as_u64().unwrap()
        ),
    )
    .await;
    assert_eq!(ids(&second["events"]), ids(&json!(events[2..4])));

    // Tick range, inclusive on both ends.
    let tick = events[events.len() / 2]["tick"].as_u64().unwrap();
    let (_, ranged) = get(
        &app,
        &format!("/api/v1/events?from_tick={tick}&to_tick={tick}"),
    )
    .await;
    assert!(!ids(&ranged["events"]).is_empty());
    assert!(
        ranged["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|event| event["tick"] == json!(tick))
    );

    // Actor filter: only that person's recorded events, ascending.
    let actor = events
        .iter()
        .find_map(|event| event["actor"].as_u64())
        .expect("the laboratory records actor-bearing events");
    let (_, actor_page) = get(&app, &format!("/api/v1/events?actor={actor}")).await;
    let actor_ids = ids(&actor_page["events"]);
    assert!(!actor_ids.is_empty());
    assert!(
        actor_page["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|event| event["actor"] == json!(actor))
    );
    assert_eq!(actor_page["total_matching"], json!(actor_ids.len()));

    // Rule filter: only that rule's recorded events.
    let rule = events
        .iter()
        .find_map(|event| event["rule_id"].as_str())
        .expect("the laboratory records rule ids");
    let (_, rule_page) = get(&app, &format!("/api/v1/events?rule={rule}")).await;
    assert!(!ids(&rule_page["events"]).is_empty());
    assert!(
        rule_page["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|event| event["rule_id"] == json!(rule))
    );

    // A filter that matches nothing is a known empty list, not an error.
    let (status, empty) = get(&app, "/api/v1/events?from_tick=999999").await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    assert_eq!(empty["events"], json!([]));
    assert_eq!(empty["next_after"], Value::Null);
    assert_eq!(empty["total_matching"], json!(0));

    // An unknown but well-formed actor id is also a known empty list.
    let (status, nobody) = get(&app, "/api/v1/events?actor=999999").await;
    assert_eq!(status, StatusCode::OK, "{nobody}");
    assert_eq!(nobody["events"], json!([]));
}

#[tokio::test]
async fn the_history_route_refuses_invalid_queries_with_a_stable_code() {
    let (app, _handle) = app_after_ticks(1).await;
    let (_, before) = get(&app, "/api/v1/simulation/state").await;
    for query in [
        "?limit=0",
        "?limit=257",
        "?limit=abc",
        "?limit=1.5",
        "?limit=",
        "?limit=1&limit=2",
        "?actor=-1",
        "?actor=nan",
        "?rule=",
        "?after=-1",
        "?before=abc",
        "?from_tick=5&to_tick=2",
        "?from_tick=9007199254740992",
        "?unknown=1",
        "?from_tick=1&unknown=1",
    ] {
        let (status, body) = get(&app, &format!("/api/v1/events{query}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query} -> {body}");
        assert_eq!(body["error"]["code"], "INVALID_EVENT_QUERY", "{query}");
    }
    let (_, after) = get(&app, "/api/v1/simulation/state").await;
    assert_eq!(after, before);
}

#[tokio::test]
async fn the_causes_route_returns_the_recorded_neighbourhood_of_one_event() {
    let (app, _handle) = app_after_ticks(4).await;
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let history = snapshot["scenario"]["event_window"]["total"]
        .as_u64()
        .unwrap();
    let (_, all) = get(&app, "/api/v1/events?limit=256").await;
    let events = all["events"].as_array().unwrap().clone();
    let child = events
        .iter()
        .find(|event| {
            event["caused_by"]
                .as_array()
                .is_some_and(|causes| !causes.is_empty())
        })
        .expect("the laboratory records caused events")
        .clone();
    let child_id = child["id"].as_u64().unwrap();
    let (_, before) = get(&app, "/api/v1/simulation/state").await;

    let (status, chain) = get(&app, &format!("/api/v1/events/{child_id}/causes")).await;
    assert_eq!(status, StatusCode::OK, "{chain}");
    assert_eq!(chain["schema_version"], 1);
    assert_eq!(chain["instance_id"], before["instance_id"]);
    assert_eq!(chain["state_version"], before["state_version"]);
    assert_eq!(chain["focus"]["id"], json!(child_id));
    assert_eq!(chain["focus"], child);
    let causes = chain["causes"].as_array().unwrap();
    assert!(!causes.is_empty());
    assert!(causes.iter().all(|id| id.as_u64().unwrap() < child_id));
    assert!(
        causes
            .windows(2)
            .all(|pair| pair[0].as_u64() < pair[1].as_u64())
    );
    // The recorded citation is present, and it is a real record from the log.
    for cause in child["caused_by"].as_array().unwrap() {
        assert!(causes.contains(cause), "recorded cause {cause} missing");
    }
    // `events` carries the focus plus both directions, ascending by id.
    let union = ids(&chain["events"]);
    assert!(union.contains(&child_id));
    assert!(union.windows(2).all(|pair| pair[0] < pair[1]));
    for cause in causes {
        assert!(union.contains(&cause.as_u64().unwrap()));
    }
    // The focus event itself is at least one consequence of its own cause.
    let (_, parent) = get(
        &app,
        &format!(
            "/api/v1/events/{}/causes",
            child["caused_by"][0].as_u64().unwrap()
        ),
    )
    .await;
    assert!(
        parent["consequences"]
            .as_array()
            .unwrap()
            .contains(&json!(child_id)),
        "forward citations must be recorded: {parent}"
    );
    assert!(ids(&parent["events"]).contains(&child_id));

    // Depth bound: `depth=1` keeps direct causes only and reports the cut.
    let (status, shallow) = get(&app, &format!("/api/v1/events/{child_id}/causes?depth=1")).await;
    assert_eq!(status, StatusCode::OK, "{shallow}");
    assert_eq!(shallow["depth"], json!(1));
    assert_eq!(shallow["causes"], child["caused_by"]);

    // Unknown id is 404; a malformed id or bound is a 400.
    let (status, missing) = get(&app, &format!("/api/v1/events/{history}/causes")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");
    assert_eq!(missing["error"]["code"], "EVENT_NOT_FOUND");
    for query in [
        "?depth=0",
        "?depth=33",
        "?depth=x",
        "?unknown=1",
        "?depth=1&depth=2",
    ] {
        let (status, body) = get(&app, &format!("/api/v1/events/{child_id}/causes{query}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query} -> {body}");
        assert_eq!(body["error"]["code"], "INVALID_EVENT_QUERY", "{query}");
    }
    let (status, malformed) = get(&app, "/api/v1/events/abc/causes").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{malformed}");
    assert_eq!(malformed["error"]["code"], "INVALID_EVENT_QUERY");

    // Read-only, like the page route.
    let (_, after) = get(&app, "/api/v1/simulation/state").await;
    assert_eq!(after, before);
}

struct NoHistory {
    runtime: Runtime,
}

impl LabBackend for NoHistory {
    fn snapshot(&self) -> Result<BackendSnapshot, BackendError> {
        Ok(BackendSnapshot {
            tick: self.runtime.world().tick().get(),
            state_hash: self.runtime.state_hash().unwrap(),
            seed: 1,
            running: false,
            speed_ticks_per_second: 1,
            scenario: json!({"id":"test","title":"Test"}),
            world: json!({}),
            events: vec![],
            profiler: fde_profiler::Profiler::new(Default::default())
                .unwrap()
                .snapshot(),
            tuning: fde_runtime::tuning::TuningMetadata::default(),
        })
    }
    fn apply_control(&mut self, _control: Control) -> Result<(), BackendError> {
        Ok(())
    }
    fn pump(&mut self) -> Result<bool, BackendError> {
        Ok(false)
    }
}

#[tokio::test]
async fn a_backend_without_a_queryable_log_reports_history_unavailable() {
    let (app, _) = build_app(
        NoHistory {
            runtime: Runtime::new(Scenario::laboratory(7).unwrap()).unwrap(),
        },
        ServerConfig::new(8080, INSTANCE, None).unwrap(),
    )
    .unwrap();
    let (status, body) = get(&app, "/api/v1/events").await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{body}");
    assert_eq!(body["error"]["code"], "EVENT_HISTORY_UNAVAILABLE");
    let (status, body) = get(&app, "/api/v1/events/0/causes").await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{body}");
    assert_eq!(body["error"]["code"], "EVENT_HISTORY_UNAVAILABLE");
}

async fn app_with_retention(
    retention: Option<fde_runtime::Retention>,
    ticks: u64,
) -> (axum::Router, fde_server::LabHandle) {
    let mut scenario = Scenario::laboratory(42011).unwrap();
    scenario.config.retention = retention;
    let (app, handle) = build_app(
        RuntimeBackend::new(scenario).unwrap(),
        ServerConfig::new(8080, INSTANCE, None).unwrap(),
    )
    .unwrap();
    let (_, snapshot) = get(&app, "/api/v1/simulation/state").await;
    let (status, started) = post(
        &app,
        "/api/v1/simulation/start",
        control("start", snapshot["state_version"].as_u64().unwrap()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    let mut stepped = 0;
    while stepped < ticks {
        let batch = (ticks - stepped).min(100);
        for _ in 0..batch {
            assert!(handle.pump_once().await.unwrap());
        }
        stepped += batch;
    }
    let (status, paused) = post(
        &app,
        "/api/v1/simulation/pause",
        control(
            "pause",
            snapshot["state_version"].as_u64().unwrap() + stepped,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paused}");
    (app, handle)
}

#[tokio::test]
async fn event_endpoints_with_retention_return_identical_pages_and_cause_walks() {
    let (plain_app, _) = app_with_retention(None, 40).await;
    let (retained_app, _) = app_with_retention(
        Some(fde_runtime::Retention {
            seal_every_ticks: 8,
            keep_ticks: 4,
            fold_world: false,
        }),
        40,
    )
    .await;

    // Both apps have same tick
    let (_, plain_state) = get(&plain_app, "/api/v1/simulation/state").await;
    let (_, retained_state) = get(&retained_app, "/api/v1/simulation/state").await;
    assert_eq!(plain_state["tick"], 40);
    assert_eq!(retained_state["tick"], 40);

    // Snapshot event_window: plain total retains all events; retained total holds only the window
    let plain_total = plain_state["scenario"]["event_window"]["total"]
        .as_u64()
        .unwrap();
    let retained_total = retained_state["scenario"]["event_window"]["total"]
        .as_u64()
        .unwrap();
    assert!(
        retained_total < plain_total,
        "retained total {retained_total} must be less than plain total {plain_total}"
    );

    // GET /api/v1/events: first page (limit=50) matches identically
    let (s1, p1) = get(&plain_app, "/api/v1/events?limit=50").await;
    let (s2, p2) = get(&retained_app, "/api/v1/events?limit=50").await;
    assert_eq!(s1, StatusCode::OK);
    assert_eq!(s2, StatusCode::OK);
    assert_eq!(p1["total_matching"], p2["total_matching"]);
    assert_eq!(p1["next_after"], p2["next_after"]);
    assert_eq!(p1["events"], p2["events"]);

    // An event sealed into the archive is queryable
    let archived_id = 5u64;
    let (s_arch, p_arch) = get(
        &retained_app,
        &format!("/api/v1/events?after={}&limit=1", archived_id - 1),
    )
    .await;
    assert_eq!(s_arch, StatusCode::OK);
    assert_eq!(ids(&p_arch["events"]), vec![archived_id]);

    // Cause walk for an event in the window whose causes are in the archive
    let (_, plain_causes) = get(&plain_app, "/api/v1/events/100/causes").await;
    let (_, retained_causes) = get(&retained_app, "/api/v1/events/100/causes").await;
    assert_eq!(plain_causes["causes"], retained_causes["causes"]);
    assert_eq!(
        plain_causes["consequences"],
        retained_causes["consequences"]
    );
    assert_eq!(plain_causes["events"], retained_causes["events"]);
}

/// Consequences are bounded by distance from the focus: at depth 1 only the
/// events that cite it directly, at depth 2 those and the events citing them.
/// The walk is marked truncated exactly when a consequence at the bound is
/// itself cited.
#[tokio::test]
async fn the_causes_route_bounds_consequences_by_distance() {
    let (app, _handle) = app_after_ticks(6).await;
    let mut events: Vec<Value> = Vec::new();
    loop {
        let after = events
            .last()
            .map(|event| format!("&after={}", event["id"]))
            .unwrap_or_default();
        let (_, page) = get(&app, &format!("/api/v1/events?limit=256{after}")).await;
        let batch = page["events"].as_array().unwrap();
        if batch.is_empty() {
            break;
        }
        events.extend(batch.iter().cloned());
    }
    let numbers = |list: &Value| -> Vec<u64> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_u64().unwrap())
            .collect()
    };
    let citing = |ids: &[u64]| -> Vec<u64> {
        events
            .iter()
            .filter(|event| {
                event["caused_by"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|cause| ids.contains(&cause.as_u64().unwrap()))
            })
            .map(|event| event["id"].as_u64().unwrap())
            .collect()
    };
    // A focus with consequences three links deep.
    let (focus, first, second) = events
        .iter()
        .find_map(|event| {
            let id = event["id"].as_u64().unwrap();
            let first = citing(&[id]);
            let second = citing(&first);
            (!citing(&second).is_empty()).then_some((id, first, second))
        })
        .expect("the laboratory records a three-link chain");

    let (status, chain) = get(&app, &format!("/api/v1/events/{focus}/causes?depth=1")).await;
    assert_eq!(status, StatusCode::OK, "{chain}");
    assert_eq!(numbers(&chain["consequences"]), first);
    assert_eq!(chain["truncated"], true);

    let mut within_two: Vec<u64> = first.iter().chain(second.iter()).copied().collect();
    within_two.sort_unstable();
    within_two.dedup();
    let (_, chain) = get(&app, &format!("/api/v1/events/{focus}/causes?depth=2")).await;
    assert_eq!(numbers(&chain["consequences"]), within_two);
    assert_eq!(chain["truncated"], true);

    // A leaf has no consequences and nothing was cut off below it.
    let leaf = events
        .iter()
        .rev()
        .map(|event| event["id"].as_u64().unwrap())
        .find(|id| citing(&[*id]).is_empty())
        .unwrap();
    let (_, chain) = get(&app, &format!("/api/v1/events/{leaf}/causes?depth=1")).await;
    assert_eq!(numbers(&chain["consequences"]), Vec::<u64>::new());
}
