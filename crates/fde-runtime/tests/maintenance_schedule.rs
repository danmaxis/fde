//! Scheduled maintenance: a due job is a real, receipted core resource movement
//! that runs before production in the `scheduled_work` phase. The maintenance
//! availability production consumes is derived from the latest job of the
//! current period, never inferred from stocks or appearance. Uncovered
//! schedules keep their host-declared availability.
use fde_core::{
    economy::{AccountId, AccountOwner, RecipeId},
    resources::ProductionAuthority,
    world::{
        ProductionAvailability as Av, ProductionBottleneck, ProductionCommand, ProductionInput,
        ProductionOutcome,
    },
};
use fde_runtime::{
    CausalEvent, Command, CommandPayload, LaboratoryOptions, MaintenanceSchedule,
    ProductionSchedule, ReasonCode, Runtime, RuntimeError, Scenario, StepResult,
};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};

const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

/// Two-person laboratory with a kitchen recipe. The kitchen consumes credits
/// and yields food on Person 1's account; maintenance issues food (as workshop
/// parts) from the cooperative shop to a provider account, so the two scheduled
/// jobs never share a balance.
fn laboratory() -> (Scenario, AccountId, AccountId, AccountId, RecipeId) {
    let mut scenario =
        Scenario::laboratory_with_options(11, LaboratoryOptions { population: 2 }).unwrap();
    // No automated actors: this fixture isolates scheduled work from actions.
    scenario.config.actors.clear();
    let shop = scenario.accounts[0];
    let producer = scenario.accounts[1];
    let provider = scenario.accounts[2];
    let receipt = scenario
        .world
        .apply_production(ProductionInput {
            input_id: "register:kitchen".into(),
            observed_at: Tick::ZERO,
            source: "scenario.v1".into(),
            proof: "kitchen".into(),
            command: ProductionCommand::RegisterRecipe {
                source: "lab_kitchen".into(),
                output: FOOD,
                output_capacity: q(5_000),
                labor_capacity: q(5_000),
                inputs: vec![(CREDITS, q(5_000))],
                authority: ProductionAuthority::Fde,
            },
        })
        .unwrap();
    let ProductionOutcome::Registered(recipe) = receipt.outcome else {
        panic!("recipe registered");
    };
    (scenario, shop, provider, producer, recipe)
}

fn generator(producer: AccountId, recipe: RecipeId) -> ProductionSchedule {
    ProductionSchedule {
        id: "generator".into(),
        by: AccountOwner::Person(fde_types::PersonId(1)),
        account: producer,
        recipe,
        quantity: q(1_000),
        labor: q(1_000),
        first_tick: 1,
        every: 1,
        access: Av::Granted,
        maintenance: Av::Granted,
    }
}

/// Every two ticks, one job issues 1_000 food from the shop to the provider.
fn overhaul(shop: AccountId, provider: AccountId) -> MaintenanceSchedule {
    MaintenanceSchedule {
        id: "overhaul".into(),
        by: AccountOwner::Organization(OrganizationId(1)),
        account: shop,
        provider,
        covers: vec!["generator".into()],
        resource: FOOD,
        quantity: q(1_000),
        first_tick: 1,
        every: 2,
    }
}

fn balance(runtime: &Runtime, account: AccountId, resource: ResourceId) -> Quantity {
    runtime.world().economy().accounts[&account].balances[&resource].available
}

fn event<'a>(step: &'a StepResult, kind: &str) -> &'a CausalEvent {
    step.events
        .iter()
        .find(|event| event.kind == kind)
        .unwrap_or_else(|| panic!("missing {kind}: {:?}", step.events))
}

#[test]
fn completed_maintenance_issues_stock_and_causes_production() {
    let (mut scenario, shop, provider, producer, recipe) = laboratory();
    scenario.config.production = vec![generator(producer, recipe)];
    scenario.config.maintenance = vec![overhaul(shop, provider)];
    let mut runtime = Runtime::new(scenario).unwrap();
    assert!(!runtime.save_json().unwrap().contains("maintenance_jobs"));

    let shop_before = balance(&runtime, shop, FOOD);
    let provider_before = balance(&runtime, provider, FOOD);
    let first = runtime.step().unwrap();

    let maintenance = event(&first, "maintenance_completed");
    assert_eq!(maintenance.rule_id, "world.production.v1");
    assert_eq!(maintenance.inputs["schedule_id"], "overhaul");
    assert_eq!(maintenance.inputs["input_id"], "maintenance:overhaul:1");
    assert_eq!(maintenance.inputs["source"], "runtime.production.v1");
    assert_eq!(
        maintenance.inputs["covers"],
        serde_json::json!(["generator"])
    );
    assert_eq!(maintenance.inputs["result"]["outcome"], "completed");
    assert!(!maintenance.effects.is_empty());
    assert_eq!(maintenance.reason_code, ReasonCode::Applied);
    // The job really moves the declared stock through the core ledger.
    assert_eq!(
        balance(&runtime, shop, FOOD),
        shop_before.checked_sub(q(1_000)).unwrap()
    );
    assert_eq!(
        balance(&runtime, provider, FOOD),
        provider_before.checked_add(q(1_000)).unwrap()
    );
    assert!(runtime.save_json().unwrap().contains("maintenance_jobs"));

    // Production runs after the job and cites it as the enabling cause.
    let production = event(&first, "production_completed");
    assert_eq!(production.inputs["schedule_id"], "generator");
    assert!(maintenance.id < production.id);
    assert!(production.caused_by.contains(&maintenance.id));
    assert!(runtime.causes(maintenance.id).unwrap().is_empty());
}

#[test]
fn the_granted_state_spans_the_period_and_survives_save_and_replay() {
    let (mut scenario, shop, provider, producer, recipe) = laboratory();
    scenario.config.production = vec![generator(producer, recipe)];
    scenario.config.maintenance = vec![overhaul(shop, provider)];
    let mut runtime = Runtime::new(scenario).unwrap();

    let first = runtime.step().unwrap();
    let job = event(&first, "maintenance_completed");
    // Off-cadence tick: no job, but the period's completed job still grants.
    let second = runtime.step().unwrap();
    assert!(
        !second
            .events
            .iter()
            .any(|e| e.kind == "maintenance_completed")
    );
    let production = event(&second, "production_completed");
    assert!(production.caused_by.contains(&job.id));

    let before_continuation = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&before_continuation).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    let third = runtime.step().unwrap();
    assert_eq!(loaded.step().unwrap(), third);
    let next_job = event(&third, "maintenance_completed");
    assert_eq!(next_job.inputs["input_id"], "maintenance:overhaul:3");
    assert!(
        event(&third, "production_completed")
            .caused_by
            .contains(&next_job.id)
    );
}

#[test]
fn blocked_maintenance_denies_production_until_a_host_resupply() {
    let (mut scenario, shop, provider, producer, recipe) = laboratory();
    let mut schedule = overhaul(shop, provider);
    schedule.every = 1;
    // More parts than the shop holds: the job blocks on real stock, no effects.
    schedule.quantity = q(90_000_000);
    scenario.config.production = vec![generator(producer, recipe)];
    scenario.config.maintenance = vec![schedule];
    let mut runtime = Runtime::new(scenario).unwrap();
    let shop_before = balance(&runtime, shop, FOOD);

    let first = runtime.step().unwrap();
    let blocked = event(&first, "maintenance_blocked");
    assert_eq!(blocked.rule_id, "world.production.v1");
    assert_eq!(blocked.inputs["schedule_id"], "overhaul");
    assert_eq!(blocked.inputs["input_id"], "maintenance:overhaul:1");
    assert_eq!(blocked.reason_code, ReasonCode::InsufficientResources);
    assert_eq!(blocked.inputs["result"]["outcome"], "blocked");
    assert_eq!(
        blocked.inputs["result"]["reason"]["kind"],
        "insufficient_stock"
    );
    assert_eq!(
        blocked.inputs["result"]["reason"]["available"],
        serde_json::json!(shop_before)
    );
    assert_eq!(
        blocked.inputs["result"]["reason"]["needed"],
        serde_json::json!(q(90_000_000))
    );
    assert!(blocked.effects.is_empty());
    assert_eq!(balance(&runtime, shop, FOOD), shop_before);

    // A blocked job is a known denial, not an unknown availability.
    let denied = event(&first, "production_blocked");
    assert!(denied.caused_by.contains(&blocked.id));
    let receipt = runtime.world().production_receipts().last().unwrap();
    assert_eq!(
        receipt.outcome,
        ProductionOutcome::Blocked(vec![ProductionBottleneck::Maintenance(Av::Denied)])
    );

    // The existing host resupply path restores the next due job and production.
    runtime
        .enqueue(Command::new(
            "parts-resupply",
            &runtime,
            CommandPayload::Inject {
                account: shop,
                resource: FOOD,
                amount: q(100_000_000),
                cause: "host maintenance resupply".into(),
            },
        ))
        .unwrap();
    let second = runtime.step().unwrap();
    assert_eq!(
        event(&second, "maintenance_completed").inputs["input_id"],
        "maintenance:overhaul:2"
    );
    assert_eq!(
        event(&second, "production_completed").inputs["schedule_id"],
        "generator"
    );
}

#[test]
fn a_completed_job_overrides_a_declared_unknown_availability() {
    let (mut scenario, shop, provider, producer, recipe) = laboratory();
    let mut declared = generator(producer, recipe);
    declared.maintenance = Av::Unknown;
    scenario.config.production = vec![declared];
    scenario.config.maintenance = vec![overhaul(shop, provider)];
    let mut runtime = Runtime::new(scenario).unwrap();
    // The job is due before production, so a covered schedule is never left
    // unknown once its first job has run.
    let first = runtime.step().unwrap();
    assert_eq!(
        event(&first, "production_completed").inputs["schedule_id"],
        "generator"
    );
}

#[test]
fn uncovered_schedules_keep_their_declared_availability() {
    let (mut scenario, _shop, _provider, producer, recipe) = laboratory();
    let mut declared = generator(producer, recipe);
    declared.maintenance = Av::Unknown;
    scenario.config.production = vec![declared];
    scenario.config.maintenance.clear();
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step().unwrap();
    let receipt = runtime.world().production_receipts().last().unwrap();
    // Unknown is still distinct from a known denial.
    assert_eq!(
        receipt.outcome,
        ProductionOutcome::Blocked(vec![ProductionBottleneck::Maintenance(Av::Unknown)])
    );
}

#[test]
fn invalid_maintenance_schedules_are_rejected_at_construction() {
    let (scenario, shop, provider, producer, recipe) = laboratory();
    let invalid: [fn(&mut Vec<MaintenanceSchedule>); 10] = [
        |s| s[0].every = 0,
        |s| s[0].first_tick = 0,
        |s| s[0].quantity = Quantity::ZERO,
        |s| s[0].covers = vec!["absent".into()],
        |s| s[0].covers.push("absent".into()),
        |s| s[0].covers.clear(),
        |s| s[0].provider = s[0].account,
        |s| s[0].provider = AccountId(999),
        |s| s[0].by = AccountOwner::Person(fde_types::PersonId(1)),
        |s| {
            let copy = s[0].clone();
            s.push(copy);
        },
    ];
    for mutate in invalid {
        let mut candidate = scenario.clone();
        candidate.config.production = vec![generator(producer, recipe)];
        let mut schedules = vec![overhaul(shop, provider)];
        mutate(&mut schedules);
        candidate.config.maintenance = schedules;
        assert!(
            matches!(Runtime::new(candidate), Err(RuntimeError::InvalidConfig)),
            "accepted invalid maintenance schedule"
        );
    }

    // Two maintenance schedules may not claim the same production schedule.
    let mut overlapping = scenario.clone();
    overlapping.config.production = vec![generator(producer, recipe)];
    let mut second = overhaul(shop, provider);
    second.id = "overhaul-2".into();
    overlapping.config.maintenance = vec![overhaul(shop, provider), second];
    assert!(matches!(
        Runtime::new(overlapping),
        Err(RuntimeError::InvalidConfig)
    ));
}

#[test]
fn no_maintenance_keeps_the_config_wire_form_unchanged() {
    let (scenario, _shop, _provider, producer, recipe) = laboratory();
    let mut scenario = scenario;
    scenario.config.production = vec![generator(producer, recipe)];
    let runtime = Runtime::new(scenario).unwrap();
    assert!(!runtime.save_json().unwrap().contains("\"maintenance\":["));
    assert!(
        !runtime
            .save_json()
            .unwrap()
            .contains("\"maintenance_jobs\"")
    );
}

#[test]
fn an_arithmetic_failure_in_a_job_discards_the_tick_instead_of_auditing_a_block() {
    // An overflow is not a domain refusal: like production, it must abort the
    // whole candidate tick rather than become an audited `maintenance_blocked`.
    let (mut scenario, shop, provider, producer, recipe) = laboratory();
    let held = scenario.world.economy().accounts[&provider].balances[&FOOD].available;
    let headroom = Quantity::from_scaled(i64::MAX - held.scaled() - 500).unwrap();
    scenario
        .world
        .inject_resource(provider, FOOD, headroom, "near_capacity")
        .unwrap();
    scenario.config.production = vec![generator(producer, recipe)];
    scenario.config.maintenance = vec![overhaul(shop, provider)];
    let mut runtime = Runtime::new(scenario).unwrap();
    let before = runtime.save_json().unwrap();
    assert!(runtime.step().is_err(), "an overflow must not be audited");
    assert_eq!(
        runtime.save_json().unwrap(),
        before,
        "the tick is discarded"
    );
}
