//! Slice 10a: the runtime-derived descriptor of every revisable scalar of the
//! Stage 2 configurations. Its bounds are pinned to the runtime's own
//! validation by submitting real revisions one step outside each of them.
use fde_runtime::{
    Command, CommandPayload, CommandStatus, LaboratoryKind, LaboratoryOptions, Runtime, Scenario,
    TravelPolicy, describe_configuration,
};
use serde_json::{Value, json};

/// The regional kind (planner and prices) with a declared travel policy.
fn runtime() -> Runtime {
    let mut scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeRegional,
        1517,
        LaboratoryOptions { population: 8 },
        None,
    )
    .unwrap();
    scenario.config.travel = Some(TravelPolicy::default());
    Runtime::new(scenario).unwrap()
}

fn section(runtime: &Runtime, id: &str) -> Value {
    let metadata = serde_json::to_value(describe_configuration(runtime)).unwrap();
    assert_eq!(metadata["schema_version"], 1);
    metadata["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|section| section["id"] == id)
        .cloned()
        .unwrap()
}

fn live(runtime: &Runtime, id: &str) -> Value {
    let config = runtime.config();
    match id {
        "travel" => serde_json::to_value(config.travel).unwrap(),
        "planner" => serde_json::to_value(&config.planner).unwrap(),
        "prices" => serde_json::to_value(&config.prices).unwrap(),
        other => panic!("unknown section {other}"),
    }
}

/// Submit the section's next revision. A body the typed command cannot even
/// hold (a negative quantity, a number too large for its field) is refused
/// before the runtime; both count as rejected.
fn submit(runtime: &mut Runtime, section: &Value, body: Value, id: &str) -> CommandStatus {
    let payload = json!({
        "kind": section["command"],
        "revision": section["revision"].as_u64().unwrap() + 1,
        section["body"].as_str().unwrap(): body,
    });
    let Ok(payload) = serde_json::from_value::<CommandPayload>(payload) else {
        return CommandStatus::Rejected;
    };
    let command = Command::new(id, runtime, payload);
    runtime.enqueue(command).unwrap();
    runtime.step().unwrap();
    runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == id)
        .unwrap()
        .outcome
        .status
}

#[test]
fn every_section_describes_its_live_configuration() {
    let runtime = runtime();
    for (id, command, body) in [
        ("travel", "set_travel_policy", "policy"),
        ("planner", "set_planner", "config"),
        ("prices", "set_prices", "config"),
    ] {
        let section = section(&runtime, id);
        assert_eq!(section["command"], command);
        assert_eq!(section["body"], body);
        assert_eq!(section["declared"], true);
        assert_eq!(section["revision"], 0);
        assert!(!section["rules"].as_array().unwrap().is_empty(), "{id}");
        let config = live(&runtime, id);
        let parameters = section["parameters"].as_array().unwrap();
        assert!(!parameters.is_empty(), "{id}");
        let mut pointers = std::collections::BTreeSet::new();
        for parameter in parameters {
            let pointer = parameter["pointer"].as_str().unwrap();
            assert!(pointers.insert(pointer.to_owned()), "duplicate {pointer}");
            assert_eq!(
                config.pointer(pointer),
                Some(&parameter["value"]),
                "{id}{pointer}"
            );
            assert_eq!(
                parameter["default"], parameter["value"],
                "an unrevised run is at its opening values: {id}{pointer}"
            );
            let kind = parameter["type"].as_str().unwrap();
            assert!(
                ["integer", "quantity", "boolean", "choice"].contains(&kind),
                "{kind}"
            );
            assert!(!parameter["group"].as_str().unwrap().is_empty());
            if kind == "choice" {
                let choices = parameter["choices"].as_array().unwrap();
                assert!(choices.contains(&parameter["value"]));
            }
        }
    }
    let pointers = |id: &str| -> Vec<String> {
        section(&runtime, id)["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["pointer"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        pointers("travel"),
        [
            "/urgency_threshold",
            "/recovery_target",
            "/destination_cooldown_ticks",
            "/emergency_threshold",
            "/emergency_override"
        ]
    );
    let planner = pointers("planner");
    for expected in [
        "/period_ticks",
        "/max_orders_per_org",
        "/lanes/0/burn_per_period",
        "/lanes/0/price_per_unit",
        "/lanes/0/tier",
        "/lanes/0/funding/reserve",
        "/lanes/0/remittance/keep",
    ] {
        assert!(planner.contains(&expected.to_owned()), "{expected}");
    }
    assert!(
        planner
            .iter()
            .all(|p| !p.ends_with("/customer") && !p.ends_with("/id") && p != "/version"),
        "identities are not parameters"
    );
    let prices = pointers("prices");
    for expected in [
        "/period_ticks",
        "/markets/2/base_price",
        "/markets/2/base_wage",
        "/markets/2/bands/0/below_periods",
        "/markets/2/bands/5/multiplier_percent",
        "/markets/2/hysteresis_periods",
    ] {
        assert!(prices.contains(&expected.to_owned()), "{expected}");
    }
}

#[test]
fn an_undeclared_section_has_no_parameters() {
    let runtime = Runtime::new(Scenario::laboratory(7).unwrap()).unwrap();
    for id in ["travel", "planner", "prices"] {
        let section = section(&runtime, id);
        assert_eq!(section["declared"], false);
        assert_eq!(section["parameters"], json!([]));
    }
}

#[test]
fn a_value_outside_a_listed_bound_is_always_rejected() {
    let mut runtime = runtime();
    let mut attempts = 0;
    for id in ["travel", "planner", "prices"] {
        let described = section(&runtime, id);
        for parameter in described["parameters"].as_array().unwrap() {
            let pointer = parameter["pointer"].as_str().unwrap();
            let outside: Vec<Value> = match parameter["type"].as_str().unwrap() {
                "choice" => vec![json!("no-such-choice")],
                "boolean" => vec![json!(2)],
                _ => [
                    parameter["min"].as_i64().map(|min| min - 1),
                    parameter["max"].as_i64().map(|max| max + 1),
                ]
                .into_iter()
                .flatten()
                .map(Value::from)
                .collect(),
            };
            assert!(
                !outside.is_empty(),
                "{id}{pointer} lists at least one bound"
            );
            for value in outside {
                let mut body = live(&runtime, id);
                *body.pointer_mut(pointer).unwrap() = value.clone();
                attempts += 1;
                let name = format!("out-{attempts}");
                assert_eq!(
                    submit(&mut runtime, &described, body, &name),
                    CommandStatus::Rejected,
                    "{id}{pointer} = {value}"
                );
            }
        }
    }
    assert!(attempts > 40, "{attempts}");
    assert_eq!(
        (
            runtime.travel_revision(),
            runtime.planner_revision(),
            runtime.prices_revision()
        ),
        (0, 0, 0)
    );
}

#[test]
fn the_listed_bounds_are_reachable() {
    let mut runtime = runtime();
    // An unchanged body is the next valid revision of every section.
    for id in ["travel", "planner", "prices"] {
        let described = section(&runtime, id);
        let body = live(&runtime, id);
        assert_eq!(
            submit(&mut runtime, &described, body, &format!("same-{id}")),
            CommandStatus::Applied,
            "{id}"
        );
        assert_eq!(section(&runtime, id)["revision"], 1);
    }
    // The travel thresholds at their extreme listed values, in order.
    let described = section(&runtime, "travel");
    let bound = |pointer: &str, side: &str| {
        described["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["pointer"] == pointer)
            .unwrap()[side]
            .clone()
    };
    let mut body = live(&runtime, "travel");
    body["emergency_threshold"] = bound("/emergency_threshold", "max");
    body["urgency_threshold"] = bound("/urgency_threshold", "max");
    body["recovery_target"] = bound("/recovery_target", "max");
    body["destination_cooldown_ticks"] = bound("/destination_cooldown_ticks", "max");
    assert_eq!(
        submit(&mut runtime, &described, body, "travel-max"),
        CommandStatus::Applied
    );
    let described = section(&runtime, "travel");
    let mut body = live(&runtime, "travel");
    body["emergency_threshold"] = bound("/emergency_threshold", "min");
    body["urgency_threshold"] = bound("/urgency_threshold", "min");
    body["recovery_target"] = bound("/recovery_target", "min");
    body["destination_cooldown_ticks"] = bound("/destination_cooldown_ticks", "min");
    assert_eq!(
        submit(&mut runtime, &described, body, "travel-min"),
        CommandStatus::Applied
    );
    // Planner and price integers at both listed ends (bands keep their order).
    for (id, edits) in [
        (
            "planner",
            vec![
                ("/reorder_periods", "min"),
                ("/target_periods", "max"),
                ("/blocked_cooldown_ticks", "max"),
                ("/max_orders_per_run", "max"),
                ("/max_orders_per_org", "min"),
            ],
        ),
        (
            "prices",
            vec![
                ("/period_ticks", "max"),
                ("/markets/2/bands/0/below_periods", "min"),
                ("/markets/2/bands/5/below_periods", "max"),
                ("/markets/2/bands/0/multiplier_percent", "max"),
                ("/markets/2/bands/5/multiplier_percent", "min"),
            ],
        ),
    ] {
        let described = section(&runtime, id);
        let mut body = live(&runtime, id);
        for (pointer, side) in edits {
            let value = described["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["pointer"] == pointer)
                .unwrap()[side]
                .clone();
            assert!(value.is_i64(), "{id}{pointer} {side}");
            *body.pointer_mut(pointer).unwrap() = value;
        }
        assert_eq!(
            submit(&mut runtime, &described, body, &format!("ends-{id}")),
            CommandStatus::Applied,
            "{id}"
        );
    }
    // After a revision the default still names the opening value.
    let burn = section(&runtime, "prices")["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["pointer"] == "/period_ticks")
        .cloned()
        .unwrap();
    assert_eq!(
        (burn["value"].clone(), burn["default"].clone()),
        (json!(64), json!(4))
    );
}
