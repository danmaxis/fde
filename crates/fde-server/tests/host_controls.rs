//! Audited laboratory host controls through the real router: the laboratory
//! kind and the typed host-command route. The server decides no domain outcome;
//! it enqueues, and the runtime applies at the next step with its usual audit.
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_environment::laboratory::LabWorld;
use fde_runtime::{LaboratoryOptions, Scenario};
use fde_server::{RuntimeBackend, ServerConfig, build_app};
use serde_json::{Value, json};
use tower::ServiceExt;

const SEED: u64 = 1517;
const INSTANCE: &str = "host-controls";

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
                Scenario::fde15_laboratory(SEED, LaboratoryOptions { population }).unwrap(),
            )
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
        json!({"kind": "start_travel", "actor": 1, "route_id": "r"}),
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
            Scenario::fuel_shortage_laboratory(SEED, LaboratoryOptions { population: 6 }).unwrap(),
        )
        .unwrap(),
    )
    .await;
    assert_eq!(fuel.snapshot["scenario"]["id"], "laboratory-fuel-shortage");
    let map = LabWorld::generate(SEED, 6).unwrap();
    let spatial = Client::new(
        RuntimeBackend::new(
            RuntimeBackend::scenario_for_map(SEED, LaboratoryOptions { population: 6 }, &map)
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
    // Back to standard, byte-identical to a fresh standard laboratory.
    let standard = client
        .post(
            "reset",
            "to-standard",
            json!({"seed": 7, "kind": "standard"}),
        )
        .await;
    assert_eq!(standard["scenario"]["id"], "laboratory");
    // The switch keeps the current population (9) and rebuilds from the new seed.
    let fresh = Client::new(
        RuntimeBackend::new(
            Scenario::laboratory_with_options(7, LaboratoryOptions { population: 9 }).unwrap(),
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
        ("to-standard", "standard", "laboratory", 11),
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
            RuntimeBackend::scenario_for_map(SEED, LaboratoryOptions { population: 6 }, &map)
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

    // FDE-15 cannot take a host space: the spatial laboratory refuses the switch.
    let map = LabWorld::generate(SEED, 8).unwrap();
    let mut spatial = Client::new(
        RuntimeBackend::new(
            RuntimeBackend::scenario_for_map(SEED, LaboratoryOptions { population: 8 }, &map)
                .unwrap(),
        )
        .unwrap()
        .with_lab_world(map)
        .unwrap(),
    )
    .await;
    let before = spatial.snapshot.clone();
    let mut body = spatial.envelope("space");
    body["seed"] = json!(1);
    body["kind"] = json!("fde15");
    let (status, error) = spatial.try_post("reset", body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    assert_eq!(error["error"]["code"], "RUNTIME_INVALID_SCENARIO");
    spatial.refresh().await;
    assert_eq!(spatial.snapshot, before);
}
