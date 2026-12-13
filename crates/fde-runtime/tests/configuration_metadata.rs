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
        LaboratoryOptions {
            population: 8,
            household_size: 0,
        },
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
        "regime" => serde_json::to_value(&config.regime).unwrap(),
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
    for id in ["travel", "planner", "prices", "regime"] {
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

fn circulation(kind: LaboratoryKind) -> Runtime {
    Runtime::new(
        Scenario::laboratory_of_kind(
            kind,
            1517,
            LaboratoryOptions {
                population: 8,
                household_size: 0,
            },
            None,
        )
        .unwrap(),
    )
    .unwrap()
}

/// Slice 20: the regime table is a fourth section, revised by `set_regime`.
#[test]
fn the_regime_section_describes_the_declared_table() {
    for (kind, expected) in [
        (
            LaboratoryKind::DailyLifeCirculationResolute,
            vec![
                "/period_ticks",
                "/employers/0/payroll_per_period",
                "/employers/0/work_bound/positions",
                "/employers/0/work_bound/reserve_draw_per_period",
                "/employers/0/work_bound/reserve_floor",
                "/employers/2/measures/0/max_per_period",
                "/employers/2/measures/0/max_total",
                "/employers/2/measures/1/max_owed",
                "/employers/2/measures/1/due_after_ticks",
                "/employers/2/measures/1/interest/rate_ppm",
            ],
        ),
        (
            LaboratoryKind::DailyLifeCirculationFlexible,
            vec![
                "/employers/2/work_bound/over_limit/max_owed",
                "/employers/2/work_bound/over_limit/due_after_ticks",
                "/employers/2/work_bound/over_limit/interest/rate_ppm",
                "/employers/2/work_bound/over_limit/interest/period_ticks",
            ],
        ),
    ] {
        let runtime = circulation(kind);
        let section = section(&runtime, "regime");
        assert_eq!(section["command"], "set_regime");
        assert_eq!(section["body"], "config");
        assert_eq!(section["declared"], true);
        assert_eq!(section["revision"], 0);
        assert!(!section["rules"].as_array().unwrap().is_empty());
        let config = live(&runtime, "regime");
        let parameters = section["parameters"].as_array().unwrap();
        let mut pointers = std::collections::BTreeSet::new();
        for parameter in parameters {
            let pointer = parameter["pointer"].as_str().unwrap();
            assert!(pointers.insert(pointer.to_owned()), "duplicate {pointer}");
            assert_eq!(
                config.pointer(pointer),
                Some(&parameter["value"]),
                "{pointer}"
            );
            assert_eq!(parameter["default"], parameter["value"], "{pointer}");
            assert!(
                parameter["group"]
                    .as_str()
                    .unwrap()
                    .starts_with("employer ")
                    || pointer == "/period_ticks",
                "{pointer}"
            );
        }
        for pointer in expected {
            assert!(pointers.contains(pointer), "{kind:?} {pointer}");
        }
        assert!(
            pointers.iter().all(|p| !p.ends_with("/id")
                && !p.ends_with("/account")
                && !p.ends_with("/issuer")
                && !p.ends_with("/kind")
                && !p.contains("/leader_gate/")
                && p != "/version"),
            "identities are not parameters"
        );
    }
}

#[test]
fn the_regime_bounds_are_enforced_and_reachable() {
    for kind in [
        LaboratoryKind::DailyLifeCirculationResolute,
        LaboratoryKind::DailyLifeCirculationFlexible,
    ] {
        let mut runtime = circulation(kind);
        let described = section(&runtime, "regime");
        let mut attempts = 0;
        for parameter in described["parameters"].as_array().unwrap() {
            let pointer = parameter["pointer"].as_str().unwrap();
            let outside: Vec<Value> = [
                parameter["min"].as_i64().map(|min| min - 1),
                parameter["max"].as_i64().map(|max| max + 1),
            ]
            .into_iter()
            .flatten()
            .map(Value::from)
            .collect();
            assert!(!outside.is_empty(), "{pointer} lists at least one bound");
            for value in outside {
                let mut body = live(&runtime, "regime");
                *body.pointer_mut(pointer).unwrap() = value.clone();
                attempts += 1;
                assert_eq!(
                    submit(&mut runtime, &described, body, &format!("out-{attempts}")),
                    CommandStatus::Rejected,
                    "{pointer} = {value}"
                );
            }
        }
        assert!(attempts > 20, "{attempts}");
        assert_eq!(runtime.regime_revision(), 0);

        // An unchanged body is the next valid revision, and so is one with
        // every employer's positions at each listed bound.
        let body = live(&runtime, "regime");
        assert_eq!(
            submit(&mut runtime, &described, body, "same"),
            CommandStatus::Applied
        );
        for side in ["min", "max"] {
            let described = section(&runtime, "regime");
            let mut body = live(&runtime, "regime");
            for parameter in described["parameters"].as_array().unwrap() {
                let pointer = parameter["pointer"].as_str().unwrap();
                if pointer.ends_with("/work_bound/positions") {
                    *body.pointer_mut(pointer).unwrap() = parameter[side].clone();
                }
            }
            assert_eq!(
                submit(&mut runtime, &described, body, &format!("edge-{side}")),
                CommandStatus::Applied,
                "{side}"
            );
        }
        assert_eq!(runtime.regime_revision(), 3);
        assert_eq!(section(&runtime, "regime")["revision"], 3);
    }
}

/// Where a table declares who flees, resists, misbehaves, escapes or earns
/// time off, the section lists those numbers, the signed trait bounds
/// among them, with the bounds the runtime itself enforces; a revision of
/// one of them is applied and audited like any other.
#[test]
fn the_regime_section_lists_the_conduct_a_table_declares_with_signed_bounds() {
    let mut runtime = circulation(LaboratoryKind::DailyLifeLendingServitude);
    let described = section(&runtime, "regime");
    let listed: Vec<&Value> = described["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|parameter| {
            parameter["pointer"]
                .as_str()
                .unwrap()
                .starts_with("/recovery/0/")
        })
        .collect();
    let find = |pointer: &str| {
        listed
            .iter()
            .find(|parameter| parameter["pointer"] == pointer)
            .unwrap_or_else(|| panic!("{pointer} is not listed"))
    };
    let flee = find("/recovery/0/flight/at_most");
    assert_eq!(
        (&flee["min"], &flee["max"], &flee["value"], &flee["type"]),
        (&json!(-100), &json!(100), &json!(-20), &json!("integer"))
    );
    assert_eq!(flee["group"], "recovery servitude");
    for pointer in [
        "/recovery/0/flight/after_ticks",
        "/recovery/0/pursuit/after_ticks",
        "/recovery/0/pursuit/custody_ticks",
        "/recovery/0/conduct/resistance/who/at_most",
        "/recovery/0/conduct/resistance/delay_ticks",
        "/recovery/0/conduct/resistance/added_ticks",
        "/recovery/0/conduct/misconduct/who/at_most",
        "/recovery/0/conduct/misconduct/every_ticks",
        "/recovery/0/conduct/misconduct/added_ticks",
        "/recovery/0/conduct/misconduct/at_most",
        "/recovery/0/conduct/escape/who/at_least",
        "/recovery/0/conduct/escape/after_ticks",
        "/recovery/0/conduct/escape/at_most",
        "/recovery/0/conduct/escape/recaptured_after",
        "/recovery/0/conduct/escape/tried",
        "/recovery/0/conduct/good/who/at_least",
        "/recovery/0/conduct/good/off_ppm",
        "/recovery/0/conduct/reckoning/per_guard",
        "/recovery/0/conduct/reckoning/base_chance",
        "/recovery/0/conduct/reckoning/chance_per_step",
        "/recovery/0/conduct/reckoning/dare_at",
        "/recovery/0/conduct/reckoning/per_punishment_tick",
        "/recovery/0/conduct/reckoning/caution",
        "/recovery/0/conduct/reckoning/breakout_at",
    ] {
        find(pointer);
    }
    // A bound the table does not declare is not listed.
    assert!(
        !listed
            .iter()
            .any(|parameter| parameter["pointer"] == "/recovery/0/flight/at_least")
    );
    // One step outside any listed bound is refused.
    let mut attempts = 0;
    for parameter in &listed {
        let pointer = parameter["pointer"].as_str().unwrap();
        for value in [
            parameter["min"].as_i64().map(|min| min - 1),
            parameter["max"].as_i64().map(|max| max + 1),
        ]
        .into_iter()
        .flatten()
        {
            let mut body = live(&runtime, "regime");
            *body.pointer_mut(pointer).unwrap() = Value::from(value);
            attempts += 1;
            assert_eq!(
                submit(&mut runtime, &described, body, &format!("out-{attempts}")),
                CommandStatus::Rejected,
                "{pointer} = {value}"
            );
        }
    }
    assert!(attempts >= 30, "{attempts}");
    assert_eq!(runtime.regime_revision(), 0);
    // Fewer people flee: only the very undisciplined.
    let mut body = live(&runtime, "regime");
    *body.pointer_mut("/recovery/0/flight/at_most").unwrap() = json!(-60);
    assert_eq!(
        submit(&mut runtime, &described, body, "fewer-flee"),
        CommandStatus::Applied
    );
    assert_eq!(runtime.regime_revision(), 1);
    let after = section(&runtime, "regime");
    let flee = after["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|parameter| parameter["pointer"] == "/recovery/0/flight/at_most")
        .unwrap();
    assert_eq!(
        (&flee["value"], &flee["default"]),
        (&json!(-60), &json!(-20))
    );
}
