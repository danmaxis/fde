//! Opt-in fuel-shortage laboratory: finite fuel and spare parts make the run
//! show fuel exhaustion, production blocked by stock, maintenance blocked, and
//! production denied by maintenance, in that order. A host resupply through the
//! existing command path restores production on a later tick. The default
//! laboratory and its frozen 12-tick hash are untouched.
use fde_core::world::{ProductionAvailability as Av, ProductionBottleneck, ProductionOutcome};
use fde_runtime::{
    CausalEvent, Command, CommandPayload, LaboratoryKind, LaboratoryOptions, ReasonCode, Runtime,
    Scenario, StepResult,
};
use fde_types::{Quantity, ResourceId};

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn event<'a>(step: &'a StepResult, kind: &str) -> &'a CausalEvent {
    step.events
        .iter()
        .find(|event| event.kind == kind)
        .unwrap_or_else(|| panic!("missing {kind}: {:?}", step.events))
}

fn last_receipt_outcome(runtime: &Runtime) -> ProductionOutcome {
    runtime
        .world()
        .production_receipts()
        .last()
        .expect("a scheduled production receipt")
        .outcome
        .clone()
}

#[test]
fn fuel_shortage_laboratory_shows_the_whole_chain_and_recovers() {
    let mut runtime = Runtime::new(
        Scenario::fuel_shortage_laboratory(
            19,
            LaboratoryOptions {
                population: 3,
                household_size: 0,
            },
        )
        .unwrap(),
    )
    .unwrap();
    let shop = runtime.scenario().accounts[0];

    // Ticks 1..=3: the generator runs while its finite fuel lasts.
    for _ in 0..3 {
        let step = runtime.step().unwrap();
        assert_eq!(
            event(&step, "production_completed").inputs["schedule_id"],
            "generator"
        );
    }

    // Tick 4: fuel is exhausted. Maintenance still completed, so the only
    // bottleneck is the real stock shortage.
    let fourth = runtime.step().unwrap();
    let first_job = event(&fourth, "maintenance_completed");
    assert_eq!(first_job.inputs["input_id"], "maintenance:overhaul:4");
    assert_eq!(first_job.inputs["result"]["outcome"], "completed");
    let starved = event(&fourth, "production_blocked");
    assert_eq!(starved.reason_code, ReasonCode::InsufficientResources);
    let starved_outcome = last_receipt_outcome(&runtime);
    let fuel = match &starved_outcome {
        ProductionOutcome::Blocked(bottlenecks) => match bottlenecks.as_slice() {
            [ProductionBottleneck::InputShortage { resource, .. }] => *resource,
            other => panic!("expected a single fuel shortage, got {other:?}"),
        },
        other => panic!("expected blocked production, got {other:?}"),
    };

    // Ticks 5 and 6 stay blocked by stock while maintenance remains granted.
    for _ in 0..2 {
        let step = runtime.step().unwrap();
        assert_eq!(
            event(&step, "production_blocked").reason_code,
            ReasonCode::InsufficientResources
        );
    }

    // Host resupply through the existing command path: production returns on
    // the next tick, before maintenance ever blocks.
    runtime
        .enqueue(Command::new(
            "fuel-resupply",
            &runtime,
            CommandPayload::Inject {
                account: shop,
                resource: fuel,
                amount: q(5_000),
                cause: "host fuel resupply".into(),
            },
        ))
        .unwrap();
    let seventh = runtime.step().unwrap();
    assert_eq!(
        event(&seventh, "production_completed").inputs["schedule_id"],
        "generator"
    );

    // Tick 8: spare parts run out, so the job blocks and the covered schedule
    // is denied by maintenance, not by stock.
    let eighth = runtime.step().unwrap();
    let blocked_job = event(&eighth, "maintenance_blocked");
    assert_eq!(blocked_job.inputs["schedule_id"], "overhaul");
    assert_eq!(blocked_job.reason_code, ReasonCode::InsufficientResources);
    assert_eq!(
        blocked_job.inputs["result"]["reason"]["kind"],
        "insufficient_stock"
    );
    assert!(blocked_job.effects.is_empty());
    let denied = event(&eighth, "production_blocked");
    assert!(denied.caused_by.contains(&blocked_job.id));
    assert_eq!(
        last_receipt_outcome(&runtime),
        ProductionOutcome::Blocked(vec![ProductionBottleneck::Maintenance(Av::Denied)])
    );

    // Spare-parts resupply reaches a later job; the denial holds until then.
    let parts = blocked_job.inputs["result"]["reason"]["resource"]
        .as_u64()
        .map(ResourceId)
        .expect("typed maintenance resource");
    // Ticks 9..=10 are still denied by the blocked period.
    for _ in 0..2 {
        let step = runtime.step().unwrap();
        assert_eq!(
            last_receipt_outcome(&runtime),
            ProductionOutcome::Blocked(vec![ProductionBottleneck::Maintenance(Av::Denied)])
        );
        assert!(
            step.events
                .iter()
                .all(|e| e.kind != "maintenance_completed")
        );
    }
    runtime
        .enqueue(Command::new(
            "parts-resupply",
            &runtime,
            CommandPayload::Inject {
                account: shop,
                resource: parts,
                amount: q(10_000),
                cause: "host spare parts resupply".into(),
            },
        ))
        .unwrap();
    let eleventh = runtime.step().unwrap();
    assert_eq!(
        last_receipt_outcome(&runtime),
        ProductionOutcome::Blocked(vec![ProductionBottleneck::Maintenance(Av::Denied)])
    );

    // The next due job (tick 12) completes and production resumes, and the
    // whole continuation replays from the save identically.
    let before_twelfth = runtime.save_json().unwrap();
    let twelfth = runtime.step().unwrap();
    assert_eq!(
        event(&twelfth, "maintenance_completed").inputs["input_id"],
        "maintenance:overhaul:12"
    );
    assert_eq!(
        event(&twelfth, "production_completed").inputs["schedule_id"],
        "generator"
    );
    let mut loaded = Runtime::load_json(&before_twelfth).unwrap();
    assert_eq!(loaded.step().unwrap(), twelfth);
    assert!(eleventh.events.iter().any(|e| e.kind == "command_applied"));
}

#[test]
fn a_fuel_shortage_reset_rebuilds_the_same_kind_and_continues_equally() {
    let mut runtime = Runtime::new(
        Scenario::fuel_shortage_laboratory(
            19,
            LaboratoryOptions {
                population: 3,
                household_size: 0,
            },
        )
        .unwrap(),
    )
    .unwrap();
    let shop = runtime.scenario().accounts[0];
    let stock = |runtime: &Runtime, resource: u64| {
        runtime.world().economy().accounts[&shop]
            .balances
            .get(&ResourceId(resource))
            .map_or(Quantity::ZERO, |balance| balance.available)
    };
    let epoch = runtime.epoch();
    runtime.step_n(3).unwrap();
    runtime.reset(20).unwrap();

    // Same kind and absolute scarcity stocks, a fresh epoch and world.
    assert_eq!(
        runtime.scenario().laboratory_kind,
        LaboratoryKind::FuelShortage
    );
    assert_eq!(runtime.scenario().seed, 20);
    assert_eq!(runtime.epoch(), epoch + 1);
    assert_eq!(runtime.scenario().accounts[0], shop);
    assert_eq!(stock(&runtime, 3), q(3_000));
    assert_eq!(stock(&runtime, 4), q(3_000));

    // Save/load and continuation after the reset are equal.
    let saved = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&saved).unwrap();
    assert_eq!(runtime.step_n(5).unwrap(), loaded.step_n(5).unwrap());
    assert_eq!(runtime.state_hash().unwrap(), loaded.state_hash().unwrap());
}

#[test]
fn the_default_laboratory_is_unchanged_and_has_no_fuel_shortage_domain() {
    let mut default = Runtime::new(
        Scenario::laboratory_with_options(
            19,
            LaboratoryOptions {
                population: 3,
                household_size: 0,
            },
        )
        .unwrap(),
    )
    .unwrap();
    let step = default.step().unwrap();
    assert!(!step.events.iter().any(|e| {
        matches!(
            e.kind.as_str(),
            "maintenance_completed" | "maintenance_blocked" | "production_completed"
        )
    }));
    assert!(!default.save_json().unwrap().contains("\"fuel\""));
}
