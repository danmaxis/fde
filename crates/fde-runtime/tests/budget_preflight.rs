//! Versioned budget preflight (plan §2, review F5): an explicit event budget
//! that cannot hold one declared tick of the scenario's bound is refused before
//! execution, at construction and at reset, and is never silently enlarged.
use fde_runtime::{
    BUDGET_ESTIMATOR_VERSION, BudgetError, BudgetInputs, LaboratoryKind, LaboratoryOptions,
    PhaseBound, Runtime, RuntimeError, Scenario, TickBudget, estimate_tick_budget,
};

const SEED: u64 = 42;

fn options(population: usize) -> LaboratoryOptions {
    LaboratoryOptions {
        population,
        household_size: 0,
    }
}

fn bound(scenario: &Scenario) -> usize {
    let budget = estimate_tick_budget(&scenario.world, &scenario.config).unwrap();
    usize::try_from(budget.events).unwrap()
}

fn inputs() -> BudgetInputs {
    BudgetInputs {
        people: 30,
        actors: 30,
        shipments: 2,
        contracts: 3,
        production: 4,
        maintenance: 5,
        max_pending: 128,
        max_commands: 10_000,
        travel_actors: 0,
        planner_lanes: 0,
        planner_remittances: 0,
        price_markets: 0,
        regime_employers: 0,
        simul: false,
    }
}

#[test]
fn one_event_budget_is_refused_at_construction() {
    let mut scenario = Scenario::laboratory(SEED).unwrap();
    let required = bound(&scenario);
    scenario.config.max_events = 1;
    match Runtime::new(scenario) {
        Err(RuntimeError::BudgetTooSmall {
            required: r,
            available,
        }) => {
            assert_eq!(r, required);
            assert_eq!(available, 1);
        }
        Err(other) => panic!("wrong error: {other:?}"),
        Ok(_) => panic!("a one-event budget must be refused before execution"),
    }
}

#[test]
fn budget_exactly_at_the_one_tick_bound_is_accepted_and_the_tick_runs() {
    let mut scenario = Scenario::laboratory(SEED).unwrap();
    scenario.config.max_events = bound(&scenario);
    let mut runtime = Runtime::new(scenario).unwrap();
    let result = runtime.step().unwrap();
    assert!(!result.events.is_empty());
}

#[test]
fn budget_one_below_the_bound_is_refused() {
    let mut scenario = Scenario::laboratory(SEED).unwrap();
    let required = bound(&scenario);
    scenario.config.max_events = required - 1;
    assert!(matches!(
        Runtime::new(scenario),
        Err(RuntimeError::BudgetTooSmall { required: r, available })
            if r == required && available == required - 1
    ));
}

#[test]
fn refused_budget_is_also_refused_through_save_restore() {
    let mut runtime = Runtime::new(Scenario::laboratory(SEED).unwrap()).unwrap();
    runtime.step().unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    value["scenario"]["config"]["max_events"] = 1.into();
    value["canonical"]["config"]["max_events"] = 1.into();
    assert!(matches!(
        Runtime::load_json(&value.to_string()),
        Err(RuntimeError::BudgetTooSmall { available: 1, .. })
    ));
}

#[test]
fn reset_to_a_population_that_no_longer_fits_leaves_the_runtime_byte_identical() {
    let mut scenario = Scenario::laboratory_with_options(SEED, options(30)).unwrap();
    // Explicit and non-default: it holds one tick of 30 people exactly.
    let explicit = bound(&scenario);
    scenario.config.max_events = explicit;
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step().unwrap();
    let before = runtime.save_json().unwrap();
    let epoch = runtime.epoch();
    let error = runtime.reset_laboratory(SEED + 1, 1_000).unwrap_err();
    assert!(
        matches!(error, RuntimeError::BudgetTooSmall { .. }),
        "{error:?}"
    );
    assert_eq!(before, runtime.save_json().unwrap());
    assert_eq!(epoch, runtime.epoch());
    // A smaller population still fits, and the explicit request is not changed.
    runtime.reset_laboratory(SEED + 1, 10).unwrap();
    assert_eq!(runtime.config().max_events, explicit);
}

#[test]
fn estimator_is_deterministic_versioned_and_reports_every_phase() {
    assert_eq!(BUDGET_ESTIMATOR_VERSION, 2);
    let first = TickBudget::from_inputs(&inputs()).unwrap();
    let second = TickBudget::from_inputs(&inputs()).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.version, BUDGET_ESTIMATOR_VERSION);
    let names: Vec<_> = first.phases.iter().map(|p| p.phase).collect();
    assert_eq!(
        names,
        [
            "commands",
            "scheduled_work",
            "needs",
            "decisions_and_admissions",
            "prior_activities",
            "prior_journeys",
            "justice",
            "operation_scheduler",
            "institution_scheduler",
            "operation_institution_due",
            "validation_hash_diff",
        ]
    );
    assert_eq!(
        first.events,
        first.phases.iter().map(|p| p.events).sum::<u64>()
    );
    assert_eq!(first.work, first.phases.iter().map(|p| p.work).sum::<u64>());
    // Pinned so a formula change must bump the version.
    let named = |name: &str| {
        first
            .phases
            .iter()
            .find(|p| p.phase == name)
            .unwrap()
            .events
    };
    assert_eq!(named("commands"), 128);
    assert_eq!(named("scheduled_work"), (2 + 128) + 5 + 4 + 2 * (3 + 128));
    assert_eq!(named("needs"), 30);
    assert_eq!(named("decisions_and_admissions"), 60);
    assert_eq!(named("prior_activities"), 30);
    assert_eq!(named("prior_journeys"), 30);
    assert_eq!(named("justice"), 10_000);
    assert_eq!(named("operation_scheduler"), 0);
    assert_eq!(named("institution_scheduler"), 0);
    assert_eq!(named("operation_institution_due"), 256);
    assert_eq!(named("validation_hash_diff"), 0);
}

#[test]
fn operation_and_institution_cursor_scans_and_due_bursts_are_bounded() {
    let mut sample = inputs();
    sample.max_pending = 7;
    sample.max_commands = 11;
    let budget = TickBudget::from_inputs(&sample).unwrap();
    let bound = |name: &str| budget.phases.iter().find(|p| p.phase == name).unwrap();
    assert_eq!(bound("operation_scheduler").work, 7);
    assert_eq!(bound("institution_scheduler").work, 7);
    assert_eq!(bound("operation_institution_due").events, 11);
    assert_eq!(bound("operation_institution_due").work, 11);
    let prior_work: u64 = budget.phases[..7]
        .iter()
        .chain(std::iter::once(budget.phases.last().unwrap()))
        .map(|p| p.work)
        .sum();
    let prior_events: u64 = budget.phases[..7]
        .iter()
        .chain(std::iter::once(budget.phases.last().unwrap()))
        .map(|p| p.events)
        .sum();
    assert_eq!(budget.work, prior_work + 7 + 7 + 11);
    assert_eq!(budget.events, prior_events + 11);
    // A large command retention cap cannot exceed the two cursor capacities.
    sample.max_commands = 20;
    let budget = TickBudget::from_inputs(&sample).unwrap();
    assert_eq!(bound_value(&budget, "operation_institution_due").events, 14);
    assert_eq!(bound_value(&budget, "operation_institution_due").work, 14);

    sample.max_pending = 0;
    sample.max_commands = 0;
    let budget = TickBudget::from_inputs(&sample).unwrap();
    assert_eq!(bound_value(&budget, "operation_scheduler").work, 0);
    assert_eq!(bound_value(&budget, "institution_scheduler").work, 0);
    assert_eq!(bound_value(&budget, "operation_institution_due").events, 0);
}

fn bound_value(budget: &TickBudget, name: &str) -> PhaseBound {
    *budget.phases.iter().find(|p| p.phase == name).unwrap()
}

#[test]
fn estimator_overflow_is_a_typed_error() {
    let mut huge = inputs();
    huge.people = usize::MAX;
    assert_eq!(TickBudget::from_inputs(&huge), Err(BudgetError::Overflow));
    let mut huge = inputs();
    huge.contracts = usize::MAX;
    assert_eq!(TickBudget::from_inputs(&huge), Err(BudgetError::Overflow));
    let mut huge = inputs();
    huge.max_pending = usize::MAX;
    assert_eq!(TickBudget::from_inputs(&huge), Err(BudgetError::Overflow));
    let mut huge = inputs();
    huge.max_commands = usize::MAX;
    assert_eq!(TickBudget::from_inputs(&huge), Err(BudgetError::Overflow));
}

#[test]
fn runtime_reports_the_bound_it_enforces() {
    let runtime = Runtime::new(Scenario::laboratory(SEED).unwrap()).unwrap();
    let reported = runtime.tick_budget().unwrap();
    assert_eq!(
        reported,
        estimate_tick_budget(&runtime.scenario().world, runtime.config()).unwrap()
    );
    assert!(usize::try_from(reported.events).unwrap() <= runtime.config().max_events);
}

#[test]
fn default_budget_always_holds_the_bound_and_keeps_its_serialized_value() {
    for population in [1_usize, 2, 30, 500, 3_000] {
        let scenario = Scenario::laboratory_with_options(SEED, options(population)).unwrap();
        assert_eq!(scenario.config.max_events, population * 240 * 8 + 100_000);
        assert!(
            bound(&scenario) <= scenario.config.max_events,
            "{population}"
        );
    }
}

#[test]
fn builtin_fixtures_still_construct_and_run() {
    for kind in [
        LaboratoryKind::Standard,
        LaboratoryKind::FuelShortage,
        LaboratoryKind::Fde15,
    ] {
        let scenario = Scenario::laboratory_of_kind(kind, SEED, options(12), None).unwrap();
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(3).unwrap();
    }
}

/// Replacement coverage for the intent of `runtime.rs`'s
/// `limits_fail_atomically_without_losing_history`, which can no longer build a
/// one-event runtime: a budget that passes preflight still stops a later tick
/// when cumulative retention is exhausted, atomically and without trimming.
#[test]
fn retention_exhausted_after_preflight_fails_atomically() {
    // Small declared queue ceilings keep the one-tick bound, and so the run, short.
    let mut scenario = Scenario::laboratory_with_options(SEED, options(2)).unwrap();
    scenario.config.max_pending = 1;
    scenario.config.max_commands = 1;
    scenario.config.max_events = bound(&scenario);
    let limit = scenario.config.max_events;
    let mut runtime = Runtime::new(scenario).unwrap();
    let error = loop {
        let before = runtime.save_json().unwrap();
        match runtime.step() {
            Ok(_) => assert!(runtime.events().len() <= limit),
            Err(error) => {
                assert_eq!(before, runtime.save_json().unwrap());
                break error;
            }
        }
    };
    assert_eq!(error, RuntimeError::LimitExceeded);
    let before = runtime.save_json().unwrap();
    assert!(runtime.step_n(10_001).is_err());
    assert_eq!(before, runtime.save_json().unwrap());
}
