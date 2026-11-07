//! Audited tuning through the real router. The server validates a named change,
//! enqueues the runtime's own `SetNeeds`, and the runtime applies it at the next
//! step with its usual audit. Acceptance is never execution.
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fde_runtime::{
    Command, CommandPayload, Runtime, Scenario,
    tuning::{self, TuningMetadata},
};
use fde_server::{RuntimeBackend, ServerConfig, build_app};
use serde_json::{Value, json};
use tower::ServiceExt;

const SEED: u64 = 1517;
const INSTANCE: &str = "tuning-route";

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

struct Client {
    app: axum::Router,
    snapshot: Value,
    next: u64,
}

impl Client {
    async fn new() -> Self {
        let (app, _) = build_app(
            RuntimeBackend::new(Scenario::laboratory(SEED).unwrap()).unwrap(),
            ServerConfig::new(8080, INSTANCE, None).unwrap(),
        )
        .unwrap();
        let mut client = Self {
            app,
            snapshot: Value::Null,
            next: 0,
        };
        client.refresh().await;
        client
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

    fn tuning_body(&mut self, id: &str, revision: u64, changes: Value) -> Value {
        let mut body = self.envelope(id);
        body["revision"] = json!(revision);
        body["changes"] = changes;
        body
    }

    async fn try_post(&self, route: &str, body: Value) -> (StatusCode, Value) {
        let (status, bytes) = raw(
            &self.app,
            &format!("/api/v1/simulation/{route}"),
            Some(body.to_string().into_bytes()),
        )
        .await;
        (status, serde_json::from_slice(&bytes).unwrap())
    }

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

    async fn tune(&mut self, id: &str, revision: u64, changes: Value) -> Value {
        self.post(
            "tuning",
            id,
            json!({"revision": revision, "changes": changes}),
        )
        .await
    }

    async fn step(&mut self, ticks: u32) {
        let id = format!("step-{}", self.next);
        self.post("step", &id, json!({"ticks": ticks})).await;
    }

    fn tuning(&self) -> &Value {
        &self.snapshot["tuning"]
    }

    fn parameter(&self, name: &str) -> &Value {
        self.tuning()["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|parameter| parameter["name"] == name)
            .unwrap_or_else(|| panic!("missing tuning parameter {name}"))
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

#[tokio::test]
async fn the_snapshot_advertises_typed_tuning_metadata() {
    let client = Client::new().await;
    let tuning = client.tuning();
    assert_eq!(tuning["schema_version"], 1);
    assert_eq!(tuning["revision"], 0);
    let parameters = tuning["parameters"].as_array().unwrap();
    // Six base decays plus six activity kinds times six needs.
    assert_eq!(parameters.len(), 6 + 6 * 6);
    for parameter in parameters {
        assert!(parameter["name"].as_str().is_some_and(|name| {
            name.starts_with("needs.base_decay.") || name.starts_with("needs.activity_decay.")
        }));
        assert!(!parameter["group"].as_str().unwrap().is_empty());
        assert_eq!(parameter["type"], "integer");
        assert!(!parameter["unit"].as_str().unwrap().is_empty());
        assert_eq!(parameter["min"], 0);
        assert_eq!(parameter["max"], 100);
        let value = parameter["value"].as_u64().unwrap();
        assert!((0..=100).contains(&value));
        assert!((0..=100).contains(&parameter["default"].as_u64().unwrap()));
    }
    let satiety = client.parameter("needs.base_decay.satiety");
    assert_eq!(satiety["value"], 1);
    assert_eq!(satiety["default"], 1);
    assert_eq!(
        client.parameter("needs.activity_decay.working.satiety")["value"],
        0
    );
}

#[tokio::test]
async fn an_accepted_tuning_change_applies_at_the_next_step_and_is_audited() {
    let mut client = Client::new().await;
    let hash = client.snapshot["state_hash"].clone();
    let accepted = client
        .tune("satiety-4", 1, json!({"needs.base_decay.satiety": 4}))
        .await;
    assert_eq!(accepted["tick"], 0, "acceptance never advances the tick");
    assert_ne!(
        accepted["state_hash"], hash,
        "the audited acceptance is canonical state"
    );
    assert_eq!(accepted["tuning"]["revision"], 0, "not applied yet");
    assert_eq!(client.parameter("needs.base_decay.satiety")["value"], 1);
    assert_eq!(client.events("command_accepted").len(), 1);
    assert!(client.events("command_applied").is_empty());

    client.step(1).await;
    assert_eq!(client.events("command_applied").len(), 1);
    assert!(client.events("command_rejected").is_empty());
    assert_eq!(client.tuning()["revision"], 1);
    assert_eq!(client.parameter("needs.base_decay.satiety")["value"], 4);
    let applied = client.events("command_applied").remove(0);
    assert!(
        applied["effects"].as_array().unwrap().iter().any(|effect| {
            effect["path"]
                .as_str()
                .is_some_and(|path| path.starts_with("/runtime/config/needs/"))
        }),
        "{applied}"
    );
    // The next revision is advertised only after application.
    let second = client
        .tune("satiety-5", 2, json!({"needs.base_decay.satiety": 5}))
        .await;
    assert_eq!(second["tuning"]["revision"], 1);
    client.step(1).await;
    assert_eq!(client.parameter("needs.base_decay.satiety")["value"], 5);
}

#[tokio::test]
async fn out_of_range_values_are_typed_refusals_without_mutation() {
    let mut client = Client::new().await;
    client.refresh().await;
    let before = client.snapshot.clone();
    for (id, name, value) in [
        ("too-high", "needs.base_decay.satiety", json!(101)),
        ("negative", "needs.base_decay.satiety", json!(-1)),
        (
            "activity-too-high",
            "needs.activity_decay.working.satiety",
            json!(101),
        ),
    ] {
        let mut changes = serde_json::Map::new();
        changes.insert(name.to_string(), value);
        let body = client.tuning_body(id, 1, Value::Object(changes));
        let (status, error) = client.try_post("tuning", body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
        assert_eq!(error["error"]["code"], "TUNING_OUT_OF_RANGE");
    }
    client.refresh().await;
    assert_eq!(client.snapshot, before, "no refused value mutated anything");
    assert!(client.events("command_accepted").is_empty());
    assert_eq!(client.tuning()["revision"], 0);
}

#[tokio::test]
async fn unknown_parameters_and_stale_revisions_are_typed_refusals() {
    let mut client = Client::new().await;
    client.refresh().await;
    let before = client.snapshot.clone();
    let body = client.tuning_body("invariant", 1, json!({"needs.version": 2}));
    let (status, error) = client.try_post("tuning", body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    assert_eq!(error["error"]["code"], "TUNING_UNKNOWN_PARAMETER");
    for (id, revision) in [("stale-zero", 0_u64), ("stale-ahead", 2)] {
        let body = client.tuning_body(id, revision, json!({"needs.base_decay.satiety": 2}));
        let (status, error) = client.try_post("tuning", body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
        assert_eq!(error["error"]["code"], "TUNING_REVISION_CONFLICT");
    }
    client.refresh().await;
    assert_eq!(client.snapshot, before);
}

#[tokio::test]
async fn retries_are_idempotent_and_conflicting_content_is_refused() {
    let mut client = Client::new().await;
    let mut body = client.envelope("tune-retry");
    body["revision"] = json!(1);
    body["changes"] = json!({"needs.base_decay.satiety": 3});
    let (status, first) = client.try_post("tuning", body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, again) = client.try_post("tuning", body.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first, again, "an exact retry returns the cached response");
    client.refresh().await;
    assert_eq!(client.events("command_accepted").len(), 1);

    let mut other = body;
    other["changes"] = json!({"needs.base_decay.satiety": 4});
    let (status, error) = client.try_post("tuning", other).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "REQUEST_ID_CONFLICT");
}

#[tokio::test]
async fn unknown_fields_including_null_are_refused_without_mutation() {
    let mut client = Client::new().await;
    client.refresh().await;
    let before = client.snapshot.clone();
    let mutations: [fn(&mut Value); 6] = [
        |body: &mut Value| body["extra"] = Value::Null,
        |body: &mut Value| body["changes"]["needs.base_decay.satiety"] = Value::Null,
        |body: &mut Value| body["revision"] = Value::Null,
        |body: &mut Value| body["changes"] = Value::Null,
        |body: &mut Value| body["payload"] = json!({"kind": "inject"}),
        |body: &mut Value| body["changes"] = json!({}),
    ];
    for (index, mutate) in mutations.into_iter().enumerate() {
        let mut body = client.envelope(&format!("invalid-{index}"));
        body["revision"] = json!(1);
        body["changes"] = json!({"needs.base_decay.satiety": 2});
        mutate(&mut body);
        let (status, error) = client.try_post("tuning", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{index}: {error}");
        assert!(
            ["INVALID_CONTROL", "INVALID_JSON"].contains(&error["error"]["code"].as_str().unwrap()),
            "{index}: {error}"
        );
    }
    // Tuning fields are not accepted on the command route either.
    let mut body = client.envelope("tuning-fields-on-command");
    body["revision"] = json!(1);
    body["changes"] = json!({"needs.base_decay.satiety": 2});
    body["payload"] = json!({"kind": "inject", "account": 1, "resource": 3,
        "amount": 1, "cause": "x"});
    assert_eq!(
        client.try_post("command", body).await.0,
        StatusCode::BAD_REQUEST
    );
    client.refresh().await;
    assert_eq!(client.snapshot, before);
}

#[tokio::test]
async fn an_oversized_tuning_body_is_refused_before_parsing() {
    let mut client = Client::new().await;
    let body = {
        let mut body = client.envelope("huge-tuning");
        body["revision"] = json!(1);
        body["changes"] = json!({"needs.base_decay.satiety": 2, "padding": "x".repeat(70 * 1024)});
        body
    };
    let (status, error) = client.try_post("tuning", body).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(error["error"]["code"], "BODY_TOO_LARGE");
}

#[test]
fn the_saved_runtime_replays_the_same_tuning() {
    let mut runtime = Runtime::new(Scenario::laboratory(SEED).unwrap()).unwrap();
    let mut needs = runtime.config().needs.clone();
    tuning::apply_change(&mut needs, "needs.base_decay.satiety", 4).unwrap();
    tuning::apply_change(&mut needs, "needs.activity_decay.working.satiety", 9).unwrap();
    runtime
        .enqueue(Command::new(
            "tune-replay",
            &runtime,
            CommandPayload::SetNeeds {
                revision: 1,
                config: needs,
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    let metadata = tuning::describe(&runtime);
    assert_eq!(metadata.revision, 1);
    assert_eq!(
        metadata
            .parameters
            .iter()
            .find(|parameter| parameter.name == "needs.base_decay.satiety")
            .unwrap()
            .value,
        4
    );
    let restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        runtime.state_hash().unwrap(),
        restored.state_hash().unwrap()
    );
    assert_eq!(tuning::describe(&restored), metadata);
    // The metadata type is also the wire shape the snapshot embeds.
    let wire: TuningMetadata = serde_json::from_value(serde_json::to_value(&metadata).unwrap())
        .expect("metadata round-trips");
    assert_eq!(wire, metadata);
}

async fn current_snapshot(app: &axum::Router) -> Value {
    let (status, bytes) = raw(app, "/api/v1/simulation/state", None).await;
    assert_eq!(status, StatusCode::OK);
    serde_json::from_slice(&bytes).unwrap()
}

/// Presets are read-only metadata carried next to the tuning values. Reading
/// them twice changes nothing, and the same scenario stepped through HTTP still
/// matches a bare canonical runtime byte for byte: the additive field is not
/// canonical state.
#[tokio::test]
async fn presets_are_read_only_and_never_perturb_canonical_state() {
    let scenario = Scenario::laboratory(SEED).unwrap();
    let (app, _) = build_app(
        RuntimeBackend::new(scenario.clone()).unwrap(),
        ServerConfig::new(8080, "preset-route", None).unwrap(),
    )
    .unwrap();
    let before = current_snapshot(&app).await;
    let again = current_snapshot(&app).await;
    for key in ["state_version", "state_hash", "tick", "events", "world"] {
        assert_eq!(
            before[key], again[key],
            "reading presets must not change {key}"
        );
    }

    let advertised = before["tuning"]["presets"]
        .as_array()
        .expect("the snapshot advertises presets")
        .clone();
    assert_eq!(advertised.len(), 4);
    let presets: Vec<fde_runtime::tuning::TuningPreset> =
        serde_json::from_value(json!(advertised)).expect("presets round-trip");
    assert_eq!(
        fde_runtime::tuning::validate_presets(&presets),
        Ok(()),
        "the shipped presets are validated by the runtime"
    );
    let parameters = before["tuning"]["parameters"].as_array().unwrap();
    let mut drafts = 0;
    for preset in &advertised {
        for key in ["id", "version", "title", "description", "origin", "changes"] {
            assert!(!preset[key].is_null(), "{key} is recorded");
        }
        assert!(preset["version"].as_u64().unwrap() >= 1);
        assert!(!preset["title"].as_str().unwrap().trim().is_empty());
        assert!(!preset["description"].as_str().unwrap().trim().is_empty());
        let origin = preset["origin"].as_str().unwrap();
        assert!(
            ["built-in", "laboratory-draft"].contains(&origin),
            "{origin}"
        );
        if origin == "laboratory-draft" {
            drafts += 1;
        }
        let changes = preset["changes"].as_object().unwrap();
        assert!(!changes.is_empty(), "{} carries changes", preset["id"]);
        for (name, value) in changes {
            let parameter = parameters
                .iter()
                .find(|parameter| parameter["name"] == *name)
                .unwrap_or_else(|| panic!("{} names an advertised parameter", name));
            let min = parameter["min"].as_u64().unwrap();
            let max = parameter["max"].as_u64().unwrap();
            let value = value.as_u64().unwrap();
            assert!(
                (min..=max).contains(&value),
                "{}={} outside {}..={}",
                name,
                value,
                min,
                max
            );
        }
    }
    assert!(
        (2..=3).contains(&drafts),
        "the plan ships two or three laboratory drafts"
    );

    let mut canonical = Runtime::new(scenario).unwrap();
    canonical.step_n_atomic(24).unwrap();
    let (status, bytes) = raw(
        &app,
        "/api/v1/simulation/step",
        Some(
            json!({
                "schema_version": 1,
                "request_id": "preset-step",
                "expected_instance_id": before["instance_id"],
                "expected_state_version": before["state_version"],
                "ticks": 24,
            })
            .to_string()
            .into_bytes(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let stepped: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        stepped["state_hash"],
        canonical.state_hash().unwrap(),
        "presets must not perturb the canonical hash"
    );
    assert_eq!(stepped["tick"], canonical.world().tick().get());
    let events = canonical.events();
    let expected: Vec<Value> = events[events.len().saturating_sub(fde_server::MAX_RECENT_EVENTS)..]
        .iter()
        .map(|event| serde_json::to_value(event).unwrap())
        .collect();
    assert_eq!(stepped["events"], json!(expected));
    assert_eq!(
        stepped["tuning"]["presets"],
        json!(advertised),
        "preset definitions are static, not derived from applied values"
    );
}

/// A tuning revision changes the applied values and the audited revision; it
/// never rewrites the preset catalogue it was built from.
#[tokio::test]
async fn presets_stay_static_across_an_applied_tuning_revision() {
    let mut client = Client::new().await;
    let before = client.tuning()["presets"].clone();
    assert!(before.as_array().is_some_and(|presets| !presets.is_empty()));
    let accepted = client
        .tune("preset-draft", 1, json!({"needs.base_decay.satiety": 2}))
        .await;
    assert_eq!(accepted["tuning"]["presets"], before);
    client.step(1).await;
    assert_eq!(client.tuning()["revision"], 1);
    assert_eq!(client.tuning()["presets"], before);
}
