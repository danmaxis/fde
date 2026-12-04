//! Scheduled production: validated, versioned runtime configuration issues real
//! receipted core production inputs on a declared cadence, after commands and
//! before needs. Availability is declared by the host, never inferred.
use fde_core::{
    economy::{AccountId, AccountOwner, RecipeId},
    resources::ProductionAuthority,
    world::{
        ProductionAvailability as Av, ProductionBottleneck, ProductionCommand, ProductionInput,
        ProductionOutcome,
    },
};
use fde_runtime::{LaboratoryOptions, ProductionSchedule, Runtime, RuntimeError, Scenario};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};

const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

/// Two-person laboratory with a kitchen recipe registered at tick 0 for the
/// cooperative's shop. Core recipe inputs are declared at full output capacity
/// (5_000) and scale with the planned quantity, so a 1_000 batch consumes
/// `input_per_batch` credits.
fn kitchen(input_per_batch: i64) -> (Scenario, AccountId, RecipeId) {
    let mut scenario = Scenario::laboratory_with_options(
        7,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
    )
    .unwrap();
    scenario.config.actors.clear();
    let shop = scenario.accounts[0];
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
                inputs: vec![(CREDITS, q(input_per_batch * 5))],
                authority: ProductionAuthority::Fde,
            },
        })
        .unwrap();
    let ProductionOutcome::Registered(recipe) = receipt.outcome else {
        panic!("recipe registered");
    };
    (scenario, shop, recipe)
}

fn schedule(shop: AccountId, recipe: RecipeId) -> ProductionSchedule {
    ProductionSchedule {
        id: "kitchen".into(),
        by: AccountOwner::Organization(OrganizationId(1)),
        account: shop,
        recipe,
        quantity: q(1_000),
        labor: q(1_000),
        first_tick: 1,
        every: 2,
        access: Av::Granted,
        maintenance: Av::Granted,
    }
}

fn balance(runtime: &Runtime, account: AccountId, resource: ResourceId) -> Quantity {
    runtime.world().economy().accounts[&account].balances[&resource].available
}

#[test]
fn due_schedules_produce_receipted_output_on_their_cadence_and_replay() {
    let (mut scenario, shop, recipe) = kitchen(100);
    scenario.config.production = vec![schedule(shop, recipe)];
    let mut runtime = Runtime::new(scenario).unwrap();
    let food = balance(&runtime, shop, FOOD);
    let credits = balance(&runtime, shop, CREDITS);

    let first = runtime.step().unwrap();
    let produced: Vec<_> = first
        .events
        .iter()
        .filter(|event| event.rule_id == "world.production.v1")
        .collect();
    assert_eq!(produced.len(), 1);
    assert_eq!(produced[0].kind, "production_completed");
    assert_eq!(produced[0].inputs["schedule_id"], "kitchen");
    assert_eq!(produced[0].inputs["input_id"], "schedule:kitchen:1");
    assert!(!produced[0].effects.is_empty());
    assert_eq!(
        balance(&runtime, shop, FOOD),
        food.checked_add(q(1_000)).unwrap()
    );
    assert_eq!(
        balance(&runtime, shop, CREDITS),
        credits.checked_sub(q(100)).unwrap()
    );
    // Production precedes needs inside the tick (plan phase order).
    let needs = first
        .events
        .iter()
        .find(|event| event.kind == "needs_advanced")
        .unwrap();
    assert!(produced[0].id < needs.id);

    let off_cadence = runtime.step().unwrap();
    assert!(
        !off_cadence
            .events
            .iter()
            .any(|event| event.rule_id == "world.production.v1")
    );
    let mut loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    let third = runtime.step().unwrap();
    assert_eq!(loaded.step().unwrap(), third);
    assert!(
        third
            .events
            .iter()
            .any(|event| event.inputs["input_id"] == "schedule:kitchen:3")
    );
    let completed = runtime
        .world()
        .production_receipts()
        .iter()
        .filter(|receipt| receipt.outcome == ProductionOutcome::Completed)
        .count();
    assert_eq!(completed, 2);
}

#[test]
fn unknown_availability_and_input_shortage_block_with_typed_receipts() {
    let (mut scenario, shop, recipe) = kitchen(100);
    let mut unknown = schedule(shop, recipe);
    unknown.maintenance = Av::Unknown;
    unknown.every = 1;
    scenario.config.production = vec![unknown];
    let mut runtime = Runtime::new(scenario).unwrap();
    let food = balance(&runtime, shop, FOOD);
    let result = runtime.step().unwrap();
    let blocked = result
        .events
        .iter()
        .find(|event| event.rule_id == "world.production.v1")
        .unwrap();
    assert_eq!(blocked.kind, "production_blocked");
    assert_eq!(balance(&runtime, shop, FOOD), food);
    let receipt = runtime.world().production_receipts().last().unwrap();
    // Unknown is not a known-zero denial.
    assert_eq!(
        receipt.outcome,
        ProductionOutcome::Blocked(vec![ProductionBottleneck::Maintenance(Av::Unknown)])
    );

    // An input the producer cannot afford blocks with the real shortage.
    let (mut scarce, shop, recipe) = kitchen(300_000);
    let mut due = schedule(shop, recipe);
    due.every = 1;
    scarce.config.production = vec![due];
    let mut runtime = Runtime::new(scarce).unwrap();
    runtime.step().unwrap();
    let receipt = runtime.world().production_receipts().last().unwrap();
    assert!(matches!(
        &receipt.outcome,
        ProductionOutcome::Blocked(bottlenecks)
            if matches!(bottlenecks.as_slice(),
                [ProductionBottleneck::InputShortage { resource, .. }] if *resource == CREDITS)
    ));
}

#[test]
fn invalid_production_schedules_are_rejected_at_construction() {
    let (scenario, shop, recipe) = kitchen(100);
    let invalid: [fn(&mut Vec<ProductionSchedule>); 6] = [
        |s| s[0].every = 0,
        |s| s[0].first_tick = 0,
        |s| s[0].recipe = RecipeId(999),
        |s| s[0].account = AccountId(999),
        |s| s[0].quantity = Quantity::ZERO,
        |s| {
            let copy = s[0].clone();
            s.push(copy);
        },
    ];
    for mutate in invalid {
        let mut candidate = scenario.clone();
        let mut schedules = vec![schedule(shop, recipe)];
        mutate(&mut schedules);
        candidate.config.production = schedules;
        assert!(matches!(
            Runtime::new(candidate),
            Err(RuntimeError::InvalidConfig)
        ));
    }
}

#[test]
fn no_schedules_keep_the_wire_format_unchanged() {
    let (scenario, _, _) = kitchen(100);
    let runtime = Runtime::new(scenario).unwrap();
    assert!(!runtime.save_json().unwrap().contains("\"production\":["));
}
