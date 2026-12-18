//! Audited laboratory host controls through the real router: the laboratory
//! kind and the typed host-command route. The server decides no domain outcome;
//! it enqueues, and the runtime applies at the next step with its usual audit.
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_environment::laboratory::LabWorld;
use fde_runtime::{LaboratoryKind, LaboratoryOptions, Scenario, TravelPolicy};
use fde_server::{RuntimeBackend, ServerConfig, build_app};
use serde_json::{Value, json};
use tower::ServiceExt;

const SEED: u64 = 1517;
const INSTANCE: &str = "host-controls";

#[tokio::test]
async fn daily_life_reset_is_an_explicit_connected_kind_and_rotates_identity() {
    let mut client = Client::spatial_fde15(8).await;
    let before = client.snapshot["instance_id"].clone();
    client
        .post(
            "reset",
            "daily-life",
            json!({"seed": 1517, "population": 8, "kind": "daily_life"}),
        )
        .await;
    assert_eq!(client.snapshot["scenario"]["id"], "laboratory-daily-life");
    assert_ne!(client.snapshot["instance_id"], before);
    assert_eq!(client.snapshot["tick"], 0);
    assert_eq!(
        client.snapshot["world"]["people"]
            .as_object()
            .unwrap()
            .len(),
        8
    );
    assert_eq!(
        client.snapshot["scenario"]["map_authority"],
        "synthetic-logical-locations"
    );
    assert_eq!(
        client.snapshot["world"]["movement"]["positions"]["4"]["known_at"],
        3
    );
    client.step(1).await;
    assert_eq!(client.tick(), 1);
}

#[tokio::test]
async fn the_planner_daily_life_kind_is_a_reset_choice() {
    let mut client = Client::spatial_fde15(8).await;
    client
        .post(
            "reset",
            "daily-life-planner",
            json!({"seed": 1517, "population": 8, "kind": "daily_life_planner"}),
        )
        .await;
    assert_eq!(
        client.snapshot["scenario"]["id"],
        "laboratory-daily-life-planner"
    );
    assert_eq!(client.snapshot["tick"], 0);
    client.step(4).await;
    assert_eq!(client.tick(), 4);
}

#[tokio::test]
async fn the_regional_daily_life_kind_is_a_reset_choice() {
    let mut client = Client::spatial_fde15(8).await;
    client
        .post(
            "reset",
            "daily-life-regional",
            json!({"seed": 1517, "population": 8, "kind": "daily_life_regional"}),
        )
        .await;
    assert_eq!(
        client.snapshot["scenario"]["id"],
        "laboratory-daily-life-regional"
    );
    client.step(4).await;
    assert_eq!(client.tick(), 4);
}

#[tokio::test]
async fn a_host_lane_observation_reaches_the_planner_journal() {
    let mut client = Client::spatial_fde15(8).await;
    client
        .post(
            "reset",
            "daily-life-planner",
            json!({"seed": 1517, "population": 8, "kind": "daily_life_planner"}),
        )
        .await;
    let observe = json!({"payload": {"kind": "observe_lane",
    "lane_id": "food-generator-market",
    "evidence": {
        "route": {"locations": [1, 2], "duration": 2, "capacity": 1_000_000,
            "risk": 0, "maximum_accepted_risk": 0},
        "claims": [],
        "availability": "open",
        "expires_at": 1000
    }}});
    client.post("command", "host-lane", observe).await;
    client.step(1).await;
    let applied = client.events("command_applied");
    assert_eq!(applied.len(), 1, "{applied:?}");
    // An undeclared lane is typed input the runtime rejects with its audit.
    let unknown = json!({"payload": {"kind": "observe_lane",
    "lane_id": "no-such-lane",
    "evidence": {
        "route": {"locations": [1, 2], "duration": 2, "capacity": 1_000_000,
            "risk": 0, "maximum_accepted_risk": 0},
        "claims": [],
        "availability": "open",
        "expires_at": 1000
    }}});
    client.post("command", "host-lane-unknown", unknown).await;
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    assert_eq!(client.events("command_rejected").len(), 1);
}

#[tokio::test]
async fn configuration_revisions_are_audited_host_commands() {
    let mut client = Client::spatial_fde15(8).await;
    client
        .post(
            "reset",
            "daily-life-planner",
            json!({"seed": 1517, "population": 8, "kind": "daily_life_planner"}),
        )
        .await;
    // The snapshot shows what a client needs to build the next revision.
    let configuration = client.snapshot["scenario"]["configuration"].clone();
    assert_eq!(configuration["pipeline_version"], 2);
    assert_eq!(configuration["travel"]["revision"], 0);
    assert_eq!(configuration["travel"]["policy"], Value::Null);
    assert_eq!(configuration["planner"]["revision"], 0);
    let mut planner = configuration["planner"]["config"].clone();
    assert_eq!(planner["lanes"][0]["id"], "food-generator-market");
    let burn = planner["lanes"][0]["burn_per_period"].as_i64().unwrap();
    planner["lanes"][0]["burn_per_period"] = json!(burn * 2);
    let revise = json!({"payload": {"kind": "set_planner", "revision": 1, "config": planner}});
    client.post("command", "planner-1", revise.clone()).await;
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    let configuration = &client.snapshot["scenario"]["configuration"];
    assert_eq!(configuration["planner"]["revision"], 1);
    assert_eq!(
        configuration["planner"]["config"]["lanes"][0]["burn_per_period"],
        json!(burn * 2)
    );
    // The runtime, not the transport, decides: a stale revision and a travel
    // policy for a run that declared none are audited rejections.
    client.post("command", "planner-1-again", revise).await;
    let travel = json!({"payload": {"kind": "set_travel_policy", "revision": 1, "policy": {
        "version": 1, "urgency_threshold": 30, "recovery_target": 60,
        "destination_cooldown_ticks": 4, "emergency_threshold": 10,
        "emergency_override": true
    }}});
    client.post("command", "travel-1", travel).await;
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    assert_eq!(client.events("command_rejected").len(), 2);
    assert_eq!(
        client.snapshot["scenario"]["configuration"]["travel"]["revision"],
        0
    );
}

#[tokio::test]
async fn a_price_revision_applies_over_http() {
    let plain = Client::fde15(6).await;
    let prices = &plain.snapshot["scenario"]["configuration"]["prices"];
    assert_eq!(prices["config"], Value::Null, "not declared");
    assert_eq!(prices["revision"], 0);
    let mut client = Client::spatial_fde15(8).await;
    client
        .post(
            "reset",
            "daily-life-regional",
            json!({"seed": 1517, "population": 8, "kind": "daily_life_regional"}),
        )
        .await;
    let prices = client.snapshot["scenario"]["configuration"]["prices"].clone();
    assert_eq!(prices["revision"], 0);
    assert_eq!(prices["multipliers"], json!({}), "every market at its base");
    let mut config = prices["config"].clone();
    assert_eq!(config["markets"][2]["id"], "market");
    // A band that the full market shelf is already below: 300 % at once.
    config["markets"][2]["bands"] = json!([{"below_periods": 64, "multiplier_percent": 300}]);
    config["markets"][2]["burn_per_period"] = json!(900_000);
    let revise = json!({"payload": {"kind": "set_prices", "revision": 1, "config": config}});
    client.post("command", "prices-1", revise.clone()).await;
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    assert_eq!(
        client.snapshot["scenario"]["configuration"]["prices"]["revision"],
        1
    );
    client.step(4).await;
    assert_eq!(
        client.snapshot["scenario"]["configuration"]["prices"]["multipliers"],
        json!({"market": 300})
    );
    // A stale revision is an audited rejection decided by the runtime.
    client.post("command", "prices-1-again", revise).await;
    client.step(1).await;
    assert_eq!(client.events("command_rejected").len(), 1);
}

#[tokio::test]
async fn the_snapshot_describes_the_revisable_configuration() {
    let plain = Client::fde15(6).await;
    let metadata = &plain.snapshot["scenario"]["configuration"]["metadata"];
    assert_eq!(metadata["schema_version"], 1);
    for section in metadata["sections"].as_array().unwrap() {
        assert_eq!(section["declared"], false);
        assert_eq!(section["parameters"], json!([]));
    }
    let mut client = Client::spatial_fde15(8).await;
    client
        .post(
            "reset",
            "daily-life-regional",
            json!({"seed": 1517, "population": 8, "kind": "daily_life_regional"}),
        )
        .await;
    let configuration = client.snapshot["scenario"]["configuration"].clone();
    let sections = configuration["metadata"]["sections"].as_array().unwrap();
    let ids: Vec<_> = sections.iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["travel", "planner", "prices", "regime"]);
    assert_eq!(
        sections[3]["declared"], false,
        "this kind declares no regime"
    );
    assert_eq!(
        configuration["regime"],
        json!({"revision": 0, "config": null})
    );
    let prices = &sections[2];
    assert_eq!(
        (&prices["command"], &prices["body"], &prices["declared"]),
        (&json!("set_prices"), &json!("config"), &json!(true))
    );
    // Every parameter points at the value the snapshot shows.
    for parameter in prices["parameters"].as_array().unwrap() {
        let pointer = parameter["pointer"].as_str().unwrap();
        assert_eq!(
            configuration["prices"]["config"].pointer(pointer),
            Some(&parameter["value"]),
            "{pointer}"
        );
    }
    // A revision built only from the metadata: the period at its listed maximum.
    let period = prices["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["pointer"] == "/period_ticks")
        .unwrap();
    let mut config = configuration["prices"]["config"].clone();
    config["period_ticks"] = period["max"].clone();
    let revise = json!({"payload": {
        "kind": prices["command"],
        "revision": prices["revision"].as_u64().unwrap() + 1,
        prices["body"].as_str().unwrap(): config,
    }});
    client.post("command", "prices-1", revise).await;
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    let prices = &client.snapshot["scenario"]["configuration"]["metadata"]["sections"][2];
    assert_eq!(prices["revision"], 1);
    let period = &prices["parameters"][0];
    assert_eq!(
        (&period["value"], &period["default"]),
        (&json!(64), &json!(4))
    );
}

#[tokio::test]
async fn a_travel_policy_revision_applies_over_http() {
    let plain = Client::fde15(6).await;
    let configuration = &plain.snapshot["scenario"]["configuration"];
    assert_eq!(configuration["pipeline_version"], 1);
    assert_eq!(configuration["planner"]["config"], Value::Null);
    let mut scenario = Scenario::laboratory(SEED).unwrap();
    scenario.config.travel = Some(TravelPolicy::default());
    let mut client = Client::new(RuntimeBackend::new(scenario).unwrap()).await;
    let configuration = client.snapshot["scenario"]["configuration"].clone();
    assert_eq!(configuration["pipeline_version"], 2);
    assert_eq!(configuration["travel"]["revision"], 0);
    let mut policy = configuration["travel"]["policy"].clone();
    assert_eq!(policy["destination_cooldown_ticks"], 4);
    policy["destination_cooldown_ticks"] = json!(6);
    client
        .post(
            "command",
            "travel-1",
            json!({"payload": {"kind": "set_travel_policy", "revision": 1, "policy": policy}}),
        )
        .await;
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    let travel = &client.snapshot["scenario"]["configuration"]["travel"];
    assert_eq!(travel["revision"], 1);
    assert_eq!(travel["policy"]["destination_cooldown_ticks"], 6);
}

async fn raw(app: &axum::Router, route: &str, body: Option<Vec<u8>>) -> (StatusCode, Vec<u8>) {
    let mut req = Request::builder()
        .uri(route)
        .header("host", "localhost:8080");
    let body = if let Some(body) = body {
        req = req
            .method("POST")
            .header("content-type", "application/json")
            .header("x-fde-lab", "1");
        Body::from(body)
    } else {
        Body::empty()
    };
    let response = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    (
        response.status(),
        to_bytes(response.into_body(), 8 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
}

/// Drives the envelope the way a UI consumer must: every control carries the
/// identity and version of the last snapshot it saw.
struct Client {
    app: axum::Router,
    snapshot: Value,
    next: u64,
}

impl Client {
    async fn new(backend: RuntimeBackend) -> Self {
        let (app, _) =
            build_app(backend, ServerConfig::new(8080, INSTANCE, None).unwrap()).unwrap();
        let mut client = Self {
            app,
            snapshot: Value::Null,
            next: 0,
        };
        client.refresh().await;
        client
    }
    async fn fde15(population: usize) -> Self {
        Self::new(
            RuntimeBackend::new(
                Scenario::fde15_laboratory(
                    SEED,
                    LaboratoryOptions {
                        population,
                        household_size: 0,
                    },
                )
                .unwrap(),
            )
            .unwrap(),
        )
        .await
    }
    /// The exact connected host fixture the binary serves for FDE-15: one map,
    /// one canonical space, declared routes and a routed remote contract.
    async fn spatial_fde15(population: usize) -> Self {
        let map = LabWorld::generate_fde15(SEED, population).unwrap();
        let scenario = RuntimeBackend::scenario_for_kind(
            SEED,
            LaboratoryOptions {
                population,
                household_size: 0,
            },
            LaboratoryKind::Fde15,
            &map,
        )
        .unwrap();
        Self::new(
            RuntimeBackend::new(scenario)
                .unwrap()
                .with_lab_world(map)
                .unwrap(),
        )
        .await
    }
    async fn refresh(&mut self) {
        let (status, bytes) = raw(&self.app, "/api/v1/simulation/state", None).await;
        assert_eq!(status, StatusCode::OK);
        self.snapshot = serde_json::from_slice(&bytes).unwrap();
    }
    fn envelope(&mut self, id: &str) -> Value {
        self.next += 1;
        json!({
            "schema_version": 1,
            "request_id": id,
            "expected_instance_id": self.snapshot["instance_id"],
            "expected_state_version": self.snapshot["state_version"],
        })
    }
    /// Raw outcome without adopting the response, for rejection assertions.
    async fn try_post(&self, route: &str, body: Value) -> (StatusCode, Value) {
        let (status, bytes) = raw(
            &self.app,
            &format!("/api/v1/simulation/{route}"),
            Some(body.to_string().into_bytes()),
        )
        .await;
        (status, serde_json::from_slice(&bytes).unwrap())
    }
    /// A control that must succeed; adopts the returned snapshot.
    async fn post(&mut self, route: &str, id: &str, extra: Value) -> Value {
        let mut body = self.envelope(id);
        for (key, value) in extra.as_object().unwrap() {
            body[key] = value.clone();
        }
        let (status, response) = self.try_post(route, body).await;
        assert_eq!(status, StatusCode::OK, "{route} {id}: {response}");
        self.snapshot = response.clone();
        response
    }
    async fn step(&mut self, ticks: u32) {
        let id = format!("step-{}", self.next);
        self.post("step", &id, json!({"ticks": ticks})).await;
    }
    fn tick(&self) -> u64 {
        self.snapshot["tick"].as_u64().unwrap()
    }
    fn events(&self, kind: &str) -> Vec<Value> {
        self.snapshot["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| event["kind"] == kind)
            .cloned()
            .collect()
    }
}

fn payload_justice(id: &str, observed_at: u64, due: Option<u64>, command: Value) -> Value {
    let mut input = json!({
        "input_id": id,
        "observed_at": observed_at,
        "source": "host",
        "proof": format!("confirmed:{id}"),
        "command": command,
    });
    if let Some(due) = due {
        input["due"] = json!(due);
    }
    json!({"payload": {"kind": "justice", "input": input}})
}

fn payload_status(id: &str, observed_at: u64, subject: u64, change: &str) -> Value {
    json!({"payload": {"kind": "status", "observation": {
        "input_id": id,
        "subject": subject,
        "observed_at": observed_at,
        "change": change,
        "source": "host",
        "proof": format!("confirmed:{id}"),
    }}})
}

fn payload_inject(account: u64, resource: u64, amount: i64, cause: &str) -> Value {
    json!({"payload": {"kind": "inject", "account": account, "resource": resource,
        "amount": amount, "cause": cause}})
}

fn organization<'a>(snapshot: &'a Value, name: &str) -> &'a Value {
    snapshot["world"]["institutions"]["organizations"]
        .as_object()
        .unwrap()
        .values()
        .find(|organization| organization["name"] == name)
        .unwrap_or_else(|| panic!("missing organization {name}"))
}

fn commander_office(snapshot: &Value) -> Value {
    organization(snapshot, "Generator Directorate")["offices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|office| office["name"] == "Commander")
        .unwrap()
        .clone()
}

fn generator_account(snapshot: &Value) -> u64 {
    snapshot["world"]["economy"]["accounts"]
        .as_object()
        .unwrap()
        .values()
        .find(|account| account["owner"] == json!({"kind": "organization", "id": 1}))
        .expect("the directorate account")["id"]
        .as_u64()
        .unwrap()
}

fn stock_part(snapshot: &Value, account: u64, resource: &str, part: &str) -> i64 {
    snapshot["world"]["economy"]["accounts"][account.to_string()]["balances"][resource][part]
        .as_i64()
        .unwrap_or(0)
}

fn total_stock(snapshot: &Value, resource: &str) -> i64 {
    snapshot["world"]["economy"]["accounts"]
        .as_object()
        .unwrap()
        .values()
        .map(|account| {
            ["available", "reserved", "in_transit", "inaccessible"]
                .into_iter()
                .map(|part| account["balances"][resource][part].as_i64().unwrap_or(0))
                .sum::<i64>()
        })
        .sum()
}

fn detained(snapshot: &Value, person: u64) -> bool {
    snapshot["world"]["people"][person.to_string()]["legal_status"]
        .get("detained")
        .is_some()
}

#[tokio::test]
async fn the_fde15_story_runs_through_audited_host_commands() {
    let mut client = Client::fde15(8).await;
    assert_eq!(client.snapshot["scenario"]["id"], "laboratory-fde15");

    // Scarcity: eight ticks drain the absolute fuel stock.
    client.step(8).await;
    assert!(!client.events("production_blocked").is_empty());
    assert_eq!(client.tick(), 8);

    // The court issues a custody order (applied at the next step).
    let at = client.tick() + 1;
    let before = client.snapshot["state_hash"].clone();
    let queued = client
        .post(
            "command",
            "custody-order",
            payload_justice(
                "custody-order",
                at,
                None,
                json!({"kind": "issue_order", "issuer": 3, "target": 1,
                    "action": "custody", "jurisdiction": "district", "expiry": null}),
            ),
        )
        .await;
    assert_eq!(queued["tick"], 8, "enqueue never advances the tick");
    assert_ne!(
        queued["state_hash"], before,
        "the audited acceptance is canonical state"
    );
    assert_eq!(client.events("command_accepted").len(), 1);
    assert!(client.events("command_applied").is_empty());
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    let order = client.snapshot["world"]["justice"]["orders"]
        .as_array()
        .unwrap()
        .last()
        .expect("the issued order")["id"]
        .as_u64()
        .unwrap();

    // The commander is not yet detained: issuing is not executing.
    assert!(!detained(&client.snapshot, 1));
    let at = client.tick() + 1;
    client
        .post(
            "command",
            "custody-execution",
            payload_justice(
                "custody-execution",
                at,
                None,
                json!({"kind": "execute_order", "order_id": order, "target": 1,
                    "action": "custody", "executor": 3, "confirmation": "confirmed"}),
            ),
        )
        .await;
    client.step(1).await;
    assert!(detained(&client.snapshot, 1), "the commander is detained");
    let office = commander_office(&client.snapshot);
    assert_eq!(office["titular"][0]["person"], 1);
    assert_eq!(office["titular"][0]["suspended"], true);
    assert_eq!(
        office["acting"][0]["person"], 2,
        "the deputy covers temporarily"
    );

    // The court opens the case for the detained commander in one tick: the
    // host resolves each input, the runtime applies them in order. The judge is
    // the court's only staff, so the host lets the custody tick settle first
    // (the same cadence as the runtime fixture); legal staff must be idle.
    client.step(1).await;
    let at = client.tick() + 1;
    let case = "fde15-case";
    let transition =
        |to: &str| json!({"kind": "transition", "case_id": case, "to": to, "authority": 3});
    let inputs = [
        (
            "case-enqueue",
            json!({"kind": "enqueue_case", "case": {
                "id": case, "subject": 1, "jurisdiction": "district", "allegation": case,
                "stage": "observed", "opened": at, "stage_since": at,
                "appeal_pending": false, "deadline": null, "evidence": [],
                "filings": [], "outcome": null, "reputation_delta": 0}}),
        ),
        (
            "case-offices",
            json!({"kind": "associate_offices", "case_id": case, "organization": 1, "offices": [1]}),
        ),
        ("case-reported", transition("reported")),
        ("case-investigating", transition("investigating")),
        (
            "case-evidence",
            json!({"kind": "add_evidence", "case_id": case, "evidence": {
                "id": "host-record-1", "allegation": case, "polarity": "inculpatory",
                "origin": "host-record", "source": null, "reliability": 90,
                "accessible": true, "admissible": true, "tick": at}}),
        ),
        ("case-accused", transition("accused")),
        ("case-hearing", transition("hearing")),
    ];
    for (id, command) in inputs {
        client
            .post("command", id, payload_justice(id, at, None, command))
            .await;
    }
    client.step(1).await;
    assert_eq!(
        client.snapshot["world"]["justice"]["cases"][case]["stage"],
        "hearing"
    );
    // Proven innocence, then release plus both resupplies.
    let at = client.tick() + 1;
    client
        .post(
            "command",
            "case-finding",
            payload_justice(
                "case-finding",
                at,
                None,
                json!({"kind": "record_finding", "case_id": case, "authority": 3,
                    "finding": "innocent"}),
            ),
        )
        .await;
    client.step(1).await;
    let at = client.tick() + 1;
    let account = generator_account(&client.snapshot);
    client
        .post(
            "command",
            "release",
            payload_status("release", at, 1, "released"),
        )
        .await;
    client
        .post(
            "command",
            "fuel",
            payload_inject(account, 3, 5_000, "host fuel resupply"),
        )
        .await;
    client
        .post(
            "command",
            "parts",
            payload_inject(account, 4, 10_000, "host parts resupply"),
        )
        .await;
    client.step(1).await;
    assert!(!detained(&client.snapshot, 1), "released");
    let office = commander_office(&client.snapshot);
    assert_eq!(office["titular"][0]["suspended"], false);
    assert!(
        office["acting"]
            .as_array()
            .unwrap()
            .iter()
            .all(|assignment| !assignment["end"].is_null()),
        "temporary service ended and stays in the record"
    );
    client.step(8).await;
    assert!(
        !client.events("production_completed").is_empty(),
        "production recovered after the resupply"
    );
    assert_eq!(
        client.events("command_applied").len(),
        client.events("command_accepted").len(),
        "every accepted host command was applied by the runtime"
    );
    assert!(client.events("command_rejected").is_empty());
}

#[tokio::test]
async fn retries_conflicts_and_stale_versions_follow_the_control_envelope() {
    let mut client = Client::fde15(6).await;
    let account = generator_account(&client.snapshot);
    let mut body = client.envelope("resupply");
    for (key, value) in payload_inject(account, 3, 100, "host fuel resupply")
        .as_object()
        .unwrap()
    {
        body[key] = value.clone();
    }
    let (status, first) = client.try_post("command", body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    // Exact retry: cached response, no second acceptance.
    let (status, again) = client.try_post("command", body.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first, again);
    client.refresh().await;
    assert_eq!(client.events("command_accepted").len(), 1);
    assert_eq!(client.snapshot["state_version"], first["state_version"]);
    // Same ID, different content.
    let mut other = body.clone();
    other["payload"]["amount"] = json!(200);
    let (status, conflict) = client.try_post("command", other).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["error"]["code"], "REQUEST_ID_CONFLICT");
    // Same ID on a different route.
    let (status, conflict) = client
        .try_post("step", {
            let mut step = body.clone();
            step.as_object_mut().unwrap().remove("payload");
            step["ticks"] = json!(1);
            step
        })
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["error"]["code"], "REQUEST_ID_CONFLICT");
    // Stale expected_state_version: rejected, nothing enqueued.
    let hash = client.snapshot["state_hash"].clone();
    let mut stale = client.envelope("stale");
    stale["expected_state_version"] = json!(0);
    for (key, value) in payload_inject(account, 3, 100, "stale")
        .as_object()
        .unwrap()
    {
        stale[key] = value.clone();
    }
    let (status, error) = client.try_post("command", stale).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "STATE_VERSION_CONFLICT");
    let before = client.snapshot.clone();
    client.refresh().await;
    assert_eq!(client.snapshot, before);
    assert_eq!(client.snapshot["state_hash"], hash);
}

#[tokio::test]
async fn only_the_small_explicit_payload_subset_is_accepted_without_mutation() {
    let mut client = Client::fde15(6).await;
    client.refresh().await;
    let before = client.snapshot.clone();
    let disallowed = [
        json!({"kind": "transfer", "from": 1, "to": 2, "resource": 1, "amount": 1}),
        json!({"kind": "set_needs", "revision": 1, "config": {}}),
        json!({"kind": "observe_lane", "lane_id": "x", "evidence": {}}),
        json!({"kind": "resume_action", "actor": 1}),
        json!({"kind": "contract", "input": {}}),
        json!({"kind": "route", "observation": {}}),
        json!({"kind": "relocation", "observation": {}}),
        json!({"kind": "no_such_kind"}),
        json!("inject"),
        json!(null),
    ];
    for (index, payload) in disallowed.into_iter().enumerate() {
        let mut body = client.envelope(&format!("bad-{index}"));
        body["payload"] = payload.clone();
        let (status, error) = client.try_post("command", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{payload}: {error}");
        assert!(
            ["INVALID_CONTROL", "INVALID_JSON"].contains(&error["error"]["code"].as_str().unwrap()),
            "{error}"
        );
    }
    // The widened subset admits contract inputs only for remote creation and
    // dispatch; scheduler-owned arrival and local settlement stay unreachable.
    for (index, command) in [
        json!({"kind": "arrive", "shipment": 1}),
        json!({"kind": "settle_local_period", "contract": 1}),
        json!({"kind": "cancel_local", "by": "organization", "contract": 1}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut body = client.envelope(&format!("scheduler-{index}"));
        body["payload"] = json!({"kind": "contract", "input": {
            "input_id": format!("host:scheduler:{index}"),
            "observed_at": 0,
            "source": "host",
            "proof": format!("host:scheduler:{index}"),
            "command": command,
        }});
        let (status, error) = client.try_post("command", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
        assert_eq!(error["error"]["code"], "INVALID_CONTROL");
    }
    // A structurally valid remote dispatch proves the nesting probe: unknown
    // members, including explicit nulls, are refused at every level.
    let dispatch = json!({"kind": "contract", "input": {
        "input_id": "host:dispatch-probe",
        "observed_at": 0,
        "source": "host",
        "proof": "host:dispatch-probe",
        "command": {
            "kind": "dispatch_period",
            "contract": 1,
            "evidence": {
                "route": {"locations": [1, 2], "duration": 1, "capacity": 1, "risk": 0, "maximum_accepted_risk": 0},
                "claims": [],
                "availability": "open",
                "expires_at": 10,
            },
        },
    }});
    let route_probe = json!({"kind": "route", "observation": {
        "input_id": "host:route-probe",
        "route_id": "probe",
        "from": 1,
        "to": 2,
        "path": [1, 2],
        "duration": 1,
        "costs": [],
        "fees": [],
        "status": "open",
        "schema_version": 1,
        "observed_at": 0,
        "expires_at": 10,
        "source": "host",
        "proof": "host:route-probe",
    }});
    for (index, (payload, pointer)) in [
        (dispatch.clone(), "/input/surprise"),
        (dispatch.clone(), "/input/command/surprise"),
        (dispatch.clone(), "/input/command/evidence/route/surprise"),
        (route_probe.clone(), "/observation/surprise"),
    ]
    .into_iter()
    .enumerate()
    {
        for value in [json!(null), json!(1)] {
            let mut body = client.envelope(&format!("nested-{index}"));
            let mut payload = payload.clone();
            let (parent, key) = pointer.rsplit_once('/').unwrap();
            payload.pointer_mut(parent).unwrap()[key] = value.clone();
            body["payload"] = payload;
            let (status, error) = client.try_post("command", body).await;
            assert_eq!(
                status,
                StatusCode::BAD_REQUEST,
                "{pointer} {value}: {error}"
            );
        }
    }
    // Unknown fields are rejected on the envelope and inside the payload.
    let account = generator_account(&client.snapshot);
    let mut body = client.envelope("unknown-envelope");
    body["payload"] = payload_inject(account, 3, 1, "x")["payload"].clone();
    body["extra"] = json!(true);
    assert_eq!(
        client.try_post("command", body).await.0,
        StatusCode::BAD_REQUEST
    );
    let mut body = client.envelope("unknown-payload");
    body["payload"] = payload_inject(account, 3, 1, "x")["payload"].clone();
    body["payload"]["surprise"] = json!(1);
    assert_eq!(
        client.try_post("command", body).await.0,
        StatusCode::BAD_REQUEST
    );
    // The command route requires a payload; other routes must not carry one.
    let body = client.envelope("missing-payload");
    assert_eq!(
        client.try_post("command", body).await.0,
        StatusCode::BAD_REQUEST
    );
    let mut body = client.envelope("payload-on-pause");
    body["payload"] = payload_inject(account, 3, 1, "x")["payload"].clone();
    assert_eq!(
        client.try_post("pause", body).await.0,
        StatusCode::BAD_REQUEST
    );
    client.refresh().await;
    assert_eq!(client.snapshot, before, "no rejected body mutated anything");
}

#[tokio::test]
async fn served_spatial_fde15_has_declared_routes_and_completes_one_real_trip() {
    let mut client = Client::spatial_fde15(8).await;
    assert_eq!(client.snapshot["scenario"]["id"], "laboratory-fde15");
    assert_eq!(
        client.snapshot["scenario"]["map_authority"],
        "synthetic-logical-locations"
    );
    assert_eq!(
        client.snapshot["scenario"]["map"]["facilities"]
            .as_array()
            .unwrap()
            .len(),
        3,
        "the served map declares the three faction facilities"
    );
    assert_eq!(
        client.snapshot["world"]["movement"]["routes"]["fde15:corridor:market-generator"]["from"],
        2
    );
    assert_eq!(
        client.snapshot["world"]["movement"]["routes"]["fde15:corridor:market-generator"]["to"],
        1
    );
    // The route is part of the served fixture; no ad-hoc observation is posted.
    let start = json!({"payload":{"kind":"start_travel","actor":3,
        "route_id":"fde15:corridor:market-generator"}});
    client.post("command", "steward-trip", start).await;
    client.step(2).await;
    assert_eq!(client.events("journey_arrived").len(), 1);
    assert_eq!(
        client.snapshot["world"]["movement"]["positions"]["3"]["known_at"],
        1
    );
    client.step(1).await;
    assert_eq!(
        client.events("journey_arrived").len(),
        1,
        "a completed journey is never delivered twice"
    );
}

#[tokio::test]
async fn served_spatial_fde15_accepts_a_host_route_refresh_without_geometry() {
    let mut client = Client::spatial_fde15(8).await;
    let refresh = json!({"payload":{"kind":"route","observation":{
        "input_id":"host:route-refresh:1",
        "route_id":"fde15:corridor:market-generator",
        "from":2,
        "to":1,
        "path":[2,1],
        "duration":1,
        "costs":[],
        "fees":[],
        "status":"open",
        "schema_version":1,
        "observed_at":1,
        "expires_at":100,
        "source":"host.laboratory.v1",
        "proof":"host:route-refresh:1"
    }}});
    let accepted = client.post("command", "host-route", refresh).await;
    assert_eq!(accepted["events"].as_array().unwrap().len(), 1);
    assert_eq!(client.events("command_applied").len(), 0);
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    assert_eq!(
        client.snapshot["world"]["movement"]["routes"]["fde15:corridor:market-generator"]["proof"],
        "host:route-refresh:1"
    );
}

#[tokio::test]
async fn served_spatial_fde15_dispatch_moves_conserved_power_and_payment_after_delay() {
    let map = LabWorld::generate_fde15(SEED, 8).unwrap();
    let scenario = RuntimeBackend::scenario_for_kind(
        SEED,
        LaboratoryOptions {
            population: 8,
            household_size: 0,
        },
        LaboratoryKind::Fde15,
        &map,
    )
    .unwrap();
    let contract = scenario
        .world
        .economy()
        .contracts
        .values()
        .next()
        .unwrap()
        .clone();
    let generator = scenario.accounts[0].0;
    let market = scenario.accounts[1].0;
    let escrow = contract.payment_account.unwrap().0;
    let contract_id = contract.id.0;
    let evidence = json!({
        "route": contract.route,
        "claims": contract.capacity_claims,
        "availability": "open",
        "expires_at": 100_000,
    });
    let mut client = Client::new(
        RuntimeBackend::new(scenario)
            .unwrap()
            .with_lab_world(map)
            .unwrap(),
    )
    .await;
    client.step(3).await;
    let before = client.snapshot.clone();
    let power_before = total_stock(&before, "5");
    let credits_before = total_stock(&before, "1");
    let generator_credits = stock_part(&before, generator, "1", "available");
    assert_eq!(stock_part(&before, generator, "5", "reserved"), 3000);
    let dispatch = json!({"payload":{"kind":"contract","input":{
        "input_id":"host:power-period:1",
        "observed_at":4,
        "source":"laboratory.fde15.v1",
        "proof":"host:power-period:1",
        "command":{"kind":"dispatch_period","contract":contract_id,"evidence":evidence},
    }}});
    client
        .post("command", "host-power-dispatch", dispatch)
        .await;
    assert_eq!(client.events("command_applied").len(), 0);
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    assert_eq!(
        client.snapshot["world"]["economy"]["contracts"][contract_id.to_string()]["pending_shipment"],
        1
    );
    assert_eq!(
        stock_part(&client.snapshot, generator, "5", "reserved"),
        0,
        "the standing period hold becomes the shipment"
    );
    assert_eq!(
        stock_part(&client.snapshot, generator, "5", "in_transit"),
        3000
    );
    assert_eq!(total_stock(&client.snapshot, "5"), power_before);
    // The shipment arrives one tick later: delivery is delayed, not instant.
    client.step(1).await;
    assert_eq!(client.events("contract_shipment_arrived").len(), 1);
    assert_eq!(stock_part(&client.snapshot, market, "5", "available"), 3000);
    assert_eq!(
        stock_part(&client.snapshot, generator, "5", "in_transit"),
        0
    );
    assert_eq!(stock_part(&client.snapshot, escrow, "1", "reserved"), 0);
    assert_eq!(
        stock_part(&client.snapshot, generator, "1", "available"),
        generator_credits + 8000
    );
    assert_eq!(total_stock(&client.snapshot, "5"), power_before);
    assert_eq!(total_stock(&client.snapshot, "1"), credits_before);
}

#[tokio::test]
async fn null_valued_unknown_fields_are_refused_at_every_nesting_level() {
    let mut client = Client::fde15(6).await;
    client.refresh().await;
    let before = client.snapshot.clone();
    let account = generator_account(&client.snapshot);
    let tick = client.tick();
    let execute = json!({"kind": "execute_order", "order_id": 1, "target": 1,
        "action": "custody", "executor": 3, "confirmation": "confirmed"});
    let mut top = payload_inject(account, 3, 1, "x")["payload"].clone();
    top["unrecognized_authority"] = Value::Null;
    let mut observation = payload_status("s", tick + 1, 1, "detained")["payload"].clone();
    observation["observation"]["unrecognized_authority"] = Value::Null;
    let mut input = payload_justice("j", tick + 1, None, execute.clone())["payload"].clone();
    input["input"]["unrecognized_authority"] = Value::Null;
    let mut command = payload_justice("k", tick + 1, None, execute.clone())["payload"].clone();
    command["input"]["command"]["unrecognized_authority"] = Value::Null;
    for (index, payload) in [top, observation, input, command].into_iter().enumerate() {
        let mut body = client.envelope(&format!("null-unknown-{index}"));
        body["payload"] = payload.clone();
        let (status, error) = client.try_post("command", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{payload}: {error}");
    }
    client.refresh().await;
    assert_eq!(client.snapshot, before, "no rejected body mutated anything");

    // A known optional member stays omittable as an explicit null.
    let mut known = payload_justice("due-null", tick + 1, None, execute)["payload"].clone();
    known["input"]["due"] = Value::Null;
    let mut body = client.envelope("known-null");
    body["payload"] = known;
    let (status, error) = client.try_post("command", body).await;
    assert_eq!(status, StatusCode::OK, "{error}");
}

#[tokio::test]
async fn a_domain_rejection_is_audited_at_the_step_not_decided_by_the_server() {
    let mut client = Client::fde15(6).await;
    // Well-formed but unknown account: accepted, rejected by the runtime at the step.
    client
        .post(
            "command",
            "ghost",
            payload_inject(9_999, 3, 1, "ghost account"),
        )
        .await;
    assert_eq!(client.events("command_accepted").len(), 1);
    client.step(1).await;
    assert_eq!(client.events("command_rejected").len(), 1);
    assert!(client.events("command_applied").is_empty());
}

#[tokio::test]
async fn an_oversized_command_body_is_refused_before_parsing() {
    let client = Client::fde15(6).await;
    let mut body = client.snapshot.clone();
    body = json!({
        "schema_version": 1,
        "request_id": "huge",
        "expected_instance_id": body["instance_id"],
        "expected_state_version": body["state_version"],
        "payload": {"kind": "inject", "account": 1, "resource": 3, "amount": 1,
            "cause": "x".repeat(70 * 1024)},
    });
    let (status, error) = client.try_post("command", body).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(error["error"]["code"], "BODY_TOO_LARGE");
}

#[tokio::test]
async fn startup_scenario_id_names_the_real_laboratory_kind() {
    let standard =
        Client::new(RuntimeBackend::new(Scenario::laboratory(SEED).unwrap()).unwrap()).await;
    assert_eq!(standard.snapshot["scenario"]["id"], "laboratory");
    let fuel = Client::new(
        RuntimeBackend::new(
            Scenario::fuel_shortage_laboratory(
                SEED,
                LaboratoryOptions {
                    population: 6,
                    household_size: 0,
                },
            )
            .unwrap(),
        )
        .unwrap(),
    )
    .await;
    assert_eq!(fuel.snapshot["scenario"]["id"], "laboratory-fuel-shortage");
    let map = LabWorld::generate(SEED, 6).unwrap();
    let spatial = Client::new(
        RuntimeBackend::new(
            RuntimeBackend::scenario_for_map(
                SEED,
                LaboratoryOptions {
                    population: 6,
                    household_size: 0,
                },
                &map,
            )
            .unwrap(),
        )
        .unwrap(),
    )
    .await;
    assert_eq!(spatial.snapshot["scenario"]["id"], "laboratory-spatial");
}

#[tokio::test]
async fn reset_with_kind_rebuilds_that_fixture_and_rotates_identity() {
    let mut client =
        Client::new(RuntimeBackend::new(Scenario::laboratory(SEED).unwrap()).unwrap()).await;
    let old_instance = client.snapshot["instance_id"].clone();
    let after = client
        .post(
            "reset",
            "to-fde15",
            json!({"seed": 9, "kind": "fde15", "population": 8}),
        )
        .await;
    assert_ne!(after["instance_id"], old_instance);
    assert_eq!(after["scenario"]["id"], "laboratory-fde15");
    assert_eq!(after["tick"], 0);
    assert_eq!(
        after["world"]["institutions"]["organizations"]
            .as_object()
            .unwrap()
            .len(),
        3
    );
    // A kindless reset keeps the kind; a population change keeps it too.
    let again = client
        .post("reset", "same-kind", json!({"seed": 10, "population": 9}))
        .await;
    assert_eq!(again["scenario"]["id"], "laboratory-fde15");
    assert_eq!(again["scenario"]["population"], 9);
    // Back to standard: the connected kind made this instance spatial, and a
    // spatial laboratory keeps its host space across a kind switch.
    let standard = client
        .post(
            "reset",
            "to-standard",
            json!({"seed": 7, "kind": "standard"}),
        )
        .await;
    assert_eq!(standard["scenario"]["id"], "laboratory-spatial");
    // The switch keeps the current population (9) and rebuilds from the new seed.
    let fresh_map = LabWorld::generate(7, 9).unwrap();
    let fresh = Client::new(
        RuntimeBackend::new(
            Scenario::laboratory_with_space(
                7,
                LaboratoryOptions {
                    population: 9,
                    household_size: 0,
                },
                RuntimeBackend::space_for_map(&fresh_map),
            )
            .unwrap(),
        )
        .unwrap(),
    )
    .await;
    assert_eq!(standard["state_hash"], fresh.snapshot["state_hash"]);
    assert_eq!(standard["world"], fresh.snapshot["world"]);
    let fuel = client
        .post(
            "reset",
            "to-fuel",
            json!({"seed": 7, "kind": "fuel_shortage"}),
        )
        .await;
    assert_eq!(fuel["scenario"]["id"], "laboratory-fuel-shortage");
}

#[tokio::test]
async fn a_kind_switch_over_http_continues_the_runtime_epoch() {
    let mut client =
        Client::new(RuntimeBackend::new(Scenario::laboratory(SEED).unwrap()).unwrap()).await;
    assert_eq!(client.snapshot["scenario"]["epoch"], 0);
    let mut versions = vec![client.snapshot["state_version"].as_u64().unwrap()];
    for (id, kind, scenario_id, seed) in [
        ("to-fde15", "fde15", "laboratory-fde15", 9_u32),
        ("to-fuel", "fuel_shortage", "laboratory-fuel-shortage", 10),
        // The FDE-15 switch introduced a host space, and every later kind keeps it.
        ("to-standard", "standard", "laboratory-spatial", 11),
    ] {
        let epoch = u64::try_from(versions.len()).unwrap();
        let after = client
            .post(
                "reset",
                id,
                json!({"seed": seed, "kind": kind, "population": 8}),
            )
            .await;
        assert_eq!(after["scenario"]["id"], scenario_id, "{kind}");
        assert_eq!(
            after["scenario"]["epoch"], epoch,
            "{kind} continues the runtime epoch instead of restarting it"
        );
        let version = after["state_version"].as_u64().unwrap();
        assert!(
            version > *versions.last().unwrap(),
            "transport state_version stays monotonic across a kind switch"
        );
        versions.push(version);
    }
    // A same-kind reset continues the same sequence, so a kind switch is not a
    // special case at the transport boundary.
    let after = client
        .post("reset", "same-kind", json!({"seed": 12, "population": 8}))
        .await;
    assert_eq!(after["scenario"]["epoch"], 4);
    assert!(after["state_version"].as_u64().unwrap() > *versions.last().unwrap());
}

#[tokio::test]
async fn a_spatial_laboratory_switches_to_the_scarcity_fixture_in_the_same_space() {
    let map = LabWorld::generate(SEED, 6).unwrap();
    let mut client = Client::new(
        RuntimeBackend::new(
            RuntimeBackend::scenario_for_map(
                SEED,
                LaboratoryOptions {
                    population: 6,
                    household_size: 0,
                },
                &map,
            )
            .unwrap(),
        )
        .unwrap()
        .with_lab_world(map)
        .unwrap(),
    )
    .await;
    assert_eq!(client.snapshot["scenario"]["id"], "laboratory-spatial");
    // The runtime supports a spatial fuel-shortage fixture, so the switch keeps
    // the host's space instead of the host refusing it.
    let after = client
        .post(
            "reset",
            "spatial-fuel",
            json!({"seed": 9, "kind": "fuel_shortage"}),
        )
        .await;
    assert_eq!(after["scenario"]["id"], "laboratory-fuel-shortage");
    assert_eq!(after["scenario"]["epoch"], 1);
    assert_eq!(
        after["scenario"]["map_authority"],
        "synthetic-logical-locations"
    );
    assert_eq!(after["scenario"]["map"]["seed"], 9);
    // And back to the standard laboratory in the same space.
    let back = client
        .post(
            "reset",
            "spatial-standard",
            json!({"seed": 10, "kind": "standard"}),
        )
        .await;
    assert_eq!(back["scenario"]["id"], "laboratory-spatial");
    assert_eq!(back["scenario"]["epoch"], 2);
}

#[tokio::test]
async fn invalid_kind_resets_are_typed_rejections_without_mutation() {
    let mut client =
        Client::new(RuntimeBackend::new(Scenario::laboratory(SEED).unwrap()).unwrap()).await;
    client.step(2).await;
    let before = client.snapshot.clone();
    // Below the FDE-15 minimum population.
    let mut body = client.envelope("small");
    body["seed"] = json!(1);
    body["kind"] = json!("fde15");
    body["population"] = json!(4);
    let (status, error) = client.try_post("reset", body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    assert_eq!(error["error"]["code"], "RUNTIME_INVALID_SCENARIO");
    // An unknown kind never reaches the backend.
    let mut body = client.envelope("bogus");
    body["seed"] = json!(1);
    body["kind"] = json!("bogus");
    assert_eq!(
        client.try_post("reset", body).await.0,
        StatusCode::BAD_REQUEST
    );
    // A kind on a non-reset control is invalid.
    let mut body = client.envelope("kind-on-pause");
    body["kind"] = json!("fde15");
    assert_eq!(
        client.try_post("pause", body).await.0,
        StatusCode::BAD_REQUEST
    );
    client.refresh().await;
    assert_eq!(client.snapshot, before);

    // A generic spatial laboratory can switch to FDE-15: the host generates the
    // connected map for the target kind and the runtime takes its places.
    let map = LabWorld::generate(SEED, 8).unwrap();
    let mut spatial = Client::new(
        RuntimeBackend::new(
            RuntimeBackend::scenario_for_map(
                SEED,
                LaboratoryOptions {
                    population: 8,
                    household_size: 0,
                },
                &map,
            )
            .unwrap(),
        )
        .unwrap()
        .with_lab_world(map)
        .unwrap(),
    )
    .await;
    let switched = spatial
        .post(
            "reset",
            "connected",
            json!({"seed": 1, "kind": "fde15", "population": 8}),
        )
        .await;
    assert_eq!(switched["scenario"]["id"], "laboratory-fde15");
    assert_eq!(
        switched["scenario"]["map"]["facilities"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        switched["world"]["movement"]["positions"]["4"]["known_at"],
        3
    );

    // An imported map without the three declared faction facilities is refused
    // before any mutation of the running spatial laboratory.
    let tiled =
        LabWorld::from_tiled_json(include_str!("../../../scenarios/laboratory/tiled-demo.tmj"))
            .unwrap();
    let mut imported = Client::new(
        RuntimeBackend::new(
            Scenario::laboratory_with_space(
                SEED,
                LaboratoryOptions {
                    population: 1,
                    household_size: 0,
                },
                RuntimeBackend::space_for_map(&tiled),
            )
            .unwrap(),
        )
        .unwrap()
        .with_lab_world(tiled)
        .unwrap(),
    )
    .await;
    imported.step(1).await;
    let before = imported.snapshot.clone();
    let mut body = imported.envelope("foreign-map");
    body["seed"] = json!(1);
    body["kind"] = json!("fde15");
    body["population"] = json!(8);
    let (status, error) = imported.try_post("reset", body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    assert_eq!(error["error"]["code"], "LAB_MAP_MISMATCH");
    imported.refresh().await;
    assert_eq!(imported.snapshot, before);
}

/// Slice 20: the regime table is shown in the snapshot and revised over HTTP
/// with a body built from the metadata alone.
#[tokio::test]
async fn a_regime_revision_applies_over_http() {
    let mut client = Client::spatial_fde15(8).await;
    client
        .post(
            "reset",
            "circulation",
            json!({"seed": 1517, "population": 8, "kind": "daily_life_circulation_resolute"}),
        )
        .await;
    let configuration = client.snapshot["scenario"]["configuration"].clone();
    let regime = &configuration["metadata"]["sections"][3];
    assert_eq!(
        (
            &regime["id"],
            &regime["command"],
            &regime["body"],
            &regime["declared"]
        ),
        (
            &json!("regime"),
            &json!("set_regime"),
            &json!("config"),
            &json!(true)
        )
    );
    assert_eq!(configuration["regime"]["revision"], 0);
    for parameter in regime["parameters"].as_array().unwrap() {
        let pointer = parameter["pointer"].as_str().unwrap();
        assert_eq!(
            configuration["regime"]["config"].pointer(pointer),
            Some(&parameter["value"]),
            "{pointer}"
        );
    }
    let mut config = configuration["regime"]["config"].clone();
    assert_eq!(config["employers"][2]["id"], "market");
    config["employers"][2]["work_bound"]["positions"] = json!(3);
    let revise = json!({"payload": {
        "kind": regime["command"],
        "revision": regime["revision"].as_u64().unwrap() + 1,
        regime["body"].as_str().unwrap(): config,
    }});
    client.post("command", "regime-1", revise.clone()).await;
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    let regime = &client.snapshot["scenario"]["configuration"]["regime"];
    assert_eq!(regime["revision"], 1);
    assert_eq!(
        regime["config"]["employers"][2]["work_bound"]["positions"],
        3
    );
    assert_eq!(
        client.snapshot["scenario"]["configuration"]["metadata"]["sections"][3]["revision"],
        1
    );
    // A stale revision is an audited rejection decided by the runtime.
    client.post("command", "regime-1-again", revise).await;
    client.step(1).await;
    assert_eq!(client.events("command_rejected").len(), 1);
}

/// The two outside-hand commands of the lending worlds are host commands: a
/// robbery, and the collector's stance.
#[tokio::test]
async fn a_robbery_and_a_collector_stance_apply_over_http() {
    let mut client = Client::spatial_fde15(8).await;
    client
        .post(
            "reset",
            "shark",
            json!({"seed": 1517, "population": 8, "kind": "daily_life_lending_shark"}),
        )
        .await;
    assert_eq!(
        client.snapshot["scenario"]["id"],
        "laboratory-daily-life-lending-shark"
    );
    let lender =
        client.snapshot["scenario"]["configuration"]["regime"]["config"]["lenders"][0]["account"]
            .as_u64()
            .unwrap();
    let accounts = client.snapshot["world"]["economy"]["accounts"]
        .as_object()
        .unwrap()
        .clone();
    let place = accounts[&lender.to_string()]["location"].clone();
    let wallet = accounts
        .values()
        .find(|account| {
            account["owner"] == json!({"kind": "person", "id": 8}) && account["location"] == place
        })
        .expect("resident 8 has an account at the market")["id"]
        .as_u64()
        .unwrap();
    let rob = json!({"payload":{"kind":"rob","robber":8,"from":lender,"to":wallet,
        "resource":1,"amount":1000}});
    client.post("command", "rob-the-shark", rob).await;
    let stance = json!({"payload":{"kind":"collector_stance","profile":"shark",
        "collector":3,"stance":"refuse"}});
    client.post("command", "steward-refuses", stance).await;
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 2);
    let robbery = &client.snapshot["world"]["robbery_journal"]["receipts"][0];
    assert_eq!(robbery["input"]["robber"], 8);
    assert_eq!(robbery["taken"], 1000);
    // Somebody who does not hold the role is refused by the runtime, audited.
    let impostor = json!({"payload":{"kind":"collector_stance","profile":"shark",
        "collector":8,"stance":{"delay":{"until":40}}}});
    client.post("command", "impostor", impostor).await;
    client.step(1).await;
    assert_eq!(client.events("command_rejected").len(), 1);
    assert_eq!(client.events("command_applied").len(), 2);
}

/// A lender losing its credit records is a host command; a lender the table
/// does not declare is refused by the runtime, audited.
#[tokio::test]
async fn a_lender_losing_its_records_applies_over_http() {
    let mut client = Client::spatial_fde15(8).await;
    client
        .post(
            "reset",
            "shark",
            json!({"seed": 1517, "population": 8, "kind": "daily_life_lending_shark"}),
        )
        .await;
    let lose = |lender: &str| json!({"payload":{"kind":"lose_records","lender":lender}});
    client
        .post("command", "burn-the-books", lose("market-loans"))
        .await;
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    client
        .post("command", "no-such-lender", lose("nobody"))
        .await;
    client.step(1).await;
    assert_eq!(client.events("command_rejected").len(), 1);
    assert_eq!(client.events("command_applied").len(), 1);
    // Leaving a servitude is a host command too; nobody serves here, so
    // the runtime refuses it, audited.
    let leave = json!({"payload":{"kind":"leave_servitude","person":5,"obligation":1}});
    client.post("command", "nobody-serves", leave).await;
    client.step(1).await;
    assert_eq!(client.events("command_rejected").len(), 2);
    // So is fleeing one a court ordered.
    let flee = json!({"payload":{"kind":"flee_servitude","person":5,"obligation":1}});
    client.post("command", "nobody-flees", flee).await;
    client.step(1).await;
    assert_eq!(client.events("command_rejected").len(), 3);
}

/// A court losing its records is a host command; an organization that is no
/// court of the table is refused by the runtime, audited.
#[tokio::test]
async fn a_court_losing_its_records_applies_over_http() {
    let mut client = Client::spatial_fde15(8).await;
    client
        .post(
            "reset",
            "servitude",
            json!({"seed": 1517, "population": 8, "kind": "daily_life_lending_servitude"}),
        )
        .await;
    let court =
        client.snapshot["scenario"]["configuration"]["regime"]["config"]["recovery"][0]["issuer"]
            .as_u64()
            .expect("a court");
    let lose = |court: u64| json!({"payload":{"kind":"lose_court_records","court":court}});
    client
        .post("command", "burn-the-archive", lose(court))
        .await;
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    // The snapshot shows what the regime keeps beside the world: which
    // courts lost their records, and each custody under way.
    let state = &client.snapshot["scenario"]["regime_state"];
    assert!(state["court_records_lost"][court.to_string()].is_u64());
    assert!(state["custody"].is_object());
    // And who used up their escapes and which places were destroyed.
    assert_eq!(state["escapers"], json!([]));
    assert_eq!(state["razed"], json!([]));
    // And what each jail has been through, which guards are held hostage
    // and who is out on parole.
    // And what organizations hold against each other that may cool.
    for kept in [
        "jails",
        "captives",
        "paroles",
        "expelled",
        "death_marks",
        "feuds",
        // And what loyalty has done: who founded out of whom, which
        // foundings were denied, the coups plotted, the organizations
        // held from inside and the cases a controller bent.
        "breakaways",
        "breakaway_denials",
        "coups",
        "holds",
        "bent",
        // And whom a leader is trying.
        "loyalty_tests",
    ] {
        assert_eq!(state[kept], json!({}), "{kept}");
    }
    client.post("command", "no-such-court", lose(9_999)).await;
    client.step(1).await;
    assert_eq!(client.events("command_rejected").len(), 1);
    assert_eq!(client.events("command_applied").len(), 1);
    // So is the destruction of a place; one with nobody and nothing in it is
    // refused by the runtime.
    let destroy =
        |location: u64| json!({"payload":{"kind":"destroy_location","location":location}});
    client.post("command", "raze", destroy(3)).await;
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 2);
    assert_eq!(
        client.snapshot["scenario"]["regime_state"]["razed"],
        json!([3])
    );
    client.post("command", "raze-nowhere", destroy(9_999)).await;
    client.step(1).await;
    assert_eq!(client.events("command_rejected").len(), 2);
    // The host plants an agent: Person 2 is the market's besides, in
    // secret; the same again is refused by the runtime.
    let plant = json!({"payload":{
        "kind":"plant_agent","person":2,"organization":2,"secret":true,"loyalty":70,
    }});
    client.post("command", "plant", plant.clone()).await;
    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 3);
    client.post("command", "plant-again", plant).await;
    client.step(1).await;
    assert_eq!(client.events("command_rejected").len(), 3);
}

/// A world told around one dynamic of the trust rules is a kind like any
/// other.
#[tokio::test]
async fn the_worlds_of_one_dynamic_are_kinds_a_host_can_reset_to() {
    for (kind, id, rules) in [
        (
            "daily_life_two_voices",
            "laboratory-daily-life-two-voices",
            &["seats", "clique", "credit", "extract", "gain", "ear"][..],
        ),
        (
            "daily_life_one_at_the_table",
            "laboratory-daily-life-one-at-the-table",
            &["seats", "credit", "extract", "inquiry"][..],
        ),
        (
            "daily_life_for_gain",
            "laboratory-daily-life-for-gain",
            &["seats", "credit", "gain"][..],
        ),
        (
            "daily_life_factions",
            "laboratory-daily-life-factions",
            &["breakaway", "takeover", "controlled", "gain"][..],
        ),
    ] {
        let mut client = Client::spatial_fde15(8).await;
        client
            .post(
                "reset",
                kind,
                json!({"seed": 22, "population": 27, "kind": kind}),
            )
            .await;
        assert_eq!(client.snapshot["scenario"]["id"], id);
        let rule = &client.snapshot["scenario"]["configuration"]["regime"]["config"]["allegiance"];
        for declared in rules {
            assert!(rule[*declared].is_object(), "{declared}");
        }
    }
}

/// The world where servitude for a debt is lawful is one more laboratory
/// kind a host can reset to.
#[tokio::test]
async fn the_servitude_lending_world_is_a_kind_a_host_can_reset_to() {
    let mut client = Client::spatial_fde15(8).await;
    client
        .post(
            "reset",
            "servitude",
            json!({"seed": 1517, "population": 8, "kind": "daily_life_lending_servitude"}),
        )
        .await;
    assert_eq!(
        client.snapshot["scenario"]["id"],
        "laboratory-daily-life-lending-servitude"
    );
    let profile = &client.snapshot["scenario"]["configuration"]["regime"]["config"]["recovery"][0];
    assert_eq!(profile["id"], "servitude");
    assert_ne!(profile["issuer"], profile["executor"]);
    assert_eq!(profile["indenture"]["places"], 2);
    assert_eq!(profile["steps"][1]["kind"]["kind"], "servitude");
}
