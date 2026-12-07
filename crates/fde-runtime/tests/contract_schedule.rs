//! Scheduled contract work: every due local contract period is settled (or
//! recorded as arrears) by the real core contract input, after production and
//! before needs. A party that can no longer act yields an audited rejection,
//! never a failed tick.
use fde_core::{
    economy::{AccountId, AccountOwner, ContractEventKind, ContractId},
    world::{ContractCommand, ContractInput, LifeChange, StatusObservation},
};
use fde_runtime::{Command, CommandPayload, LaboratoryOptions, Runtime, Scenario};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

/// Person 1 buys 1_000 food for `wage` credits from the cooperative shop
/// every two ticks, created at tick 0.
fn supply(wage: i64) -> (Scenario, AccountId, AccountId, ContractId) {
    let mut scenario = Scenario::laboratory_with_options(
        11,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
    )
    .unwrap();
    scenario.config.actors.clear();
    let shop = scenario.accounts[0];
    let customer = scenario.accounts[1];
    let receipt = scenario
        .world
        .apply_contract(ContractInput {
            input_id: "create:supply".into(),
            observed_at: Tick::ZERO,
            source: "scenario.v1".into(),
            proof: "supply".into(),
            command: ContractCommand::CreateLocal {
                customer_by: AccountOwner::Person(PersonId(1)),
                provider_by: AccountOwner::Organization(OrganizationId(1)),
                customer,
                provider: shop,
                resource: FOOD,
                payment_resource: CREDITS,
                quantity_per_period: q(1_000),
                wage_per_period: q(wage),
                period_ticks: 2,
                late: None,
            },
        })
        .unwrap();
    (scenario, shop, customer, receipt.contract.unwrap())
}

fn balance(runtime: &Runtime, account: AccountId, resource: ResourceId) -> Quantity {
    runtime.world().economy().accounts[&account].balances[&resource].available
}

fn contract_events(runtime: &Runtime, kind: ContractEventKind) -> Vec<u64> {
    runtime
        .world()
        .economy()
        .contract_events
        .iter()
        .filter(|event| event.kind == kind)
        .map(|event| event.period)
        .collect()
}

#[test]
fn due_local_periods_settle_once_each_and_replay() {
    let (scenario, shop, customer, contract) = supply(500);
    let mut runtime = Runtime::new(scenario).unwrap();
    let food = balance(&runtime, customer, FOOD);
    let credits = balance(&runtime, customer, CREDITS);
    let mut settled_events = Vec::new();
    for _ in 0..3 {
        let result = runtime.step().unwrap();
        settled_events.extend(
            result
                .events
                .into_iter()
                .filter(|event| event.rule_id == "world.contracts.v1"),
        );
    }
    let mut loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    for _ in 0..3 {
        let result = runtime.step().unwrap();
        assert_eq!(loaded.step().unwrap(), result);
        settled_events.extend(
            result
                .events
                .into_iter()
                .filter(|event| event.rule_id == "world.contracts.v1"),
        );
    }
    // Ticks 1..=6 with period 2 cover periods 1, 2 and 3.
    let periods = contract_events(&runtime, ContractEventKind::Settled);
    assert_eq!(periods, vec![1, 2, 3]);
    assert_eq!(settled_events.len(), 3);
    for event in &settled_events {
        assert_eq!(event.kind, "contract_period_settled");
        assert_eq!(event.inputs["contract"], contract.0);
        assert!(
            event.tick.get().is_multiple_of(2),
            "settled only on period boundaries"
        );
        assert!(!event.effects.is_empty());
    }
    assert_eq!(
        balance(&runtime, customer, FOOD),
        food.checked_add(q(3_000)).unwrap()
    );
    assert_eq!(
        balance(&runtime, customer, CREDITS),
        credits.checked_sub(q(1_500)).unwrap()
    );
    assert!(balance(&runtime, shop, CREDITS) > q(0));
}

fn status(runtime: &Runtime, id: &str, tick: u64, change: LifeChange) -> Command {
    Command::new(
        id,
        runtime,
        CommandPayload::Status {
            observation: StatusObservation {
                input_id: id.into(),
                subject: PersonId(1),
                observed_at: Tick::new(tick),
                change,
                source: "host".into(),
                proof: "confirmed".into(),
            },
        },
    )
}

fn scheduled(runtime: &mut Runtime) -> Vec<(u64, String, Vec<u64>, u64)> {
    let result = runtime.step().unwrap();
    result
        .events
        .into_iter()
        .filter(|event| event.rule_id == "world.contracts.v1")
        .map(|event| {
            let causes = runtime
                .causes(event.id)
                .unwrap()
                .iter()
                .map(|cause| cause.id)
                .collect();
            (event.tick.get(), event.kind, causes, event.id)
        })
        .collect()
}

#[test]
fn an_unfunded_next_period_fails_the_contract_with_its_own_caused_event() {
    // Creation holds one 6_000 wage of the customer's 10_000 credits. Period 1
    // settles from that hold; the next period cannot be held, so core fails it.
    let (scenario, _, customer, _) = supply(6_000);
    let mut runtime = Runtime::new(scenario).unwrap();
    assert!(scheduled(&mut runtime).is_empty());
    let events = scheduled(&mut runtime);
    assert_eq!(events.len(), 2);
    assert_eq!(
        (events[0].0, events[0].1.as_str()),
        (2, "contract_period_settled")
    );
    assert_eq!((events[1].0, events[1].1.as_str()), (2, "contract_failed"));
    assert_eq!(events[1].2, vec![events[0].3]);
    assert_eq!(
        contract_events(&runtime, ContractEventKind::Settled),
        vec![1]
    );
    assert_eq!(
        contract_events(&runtime, ContractEventKind::Failed),
        vec![2]
    );
    // A failed contract is no longer scheduled.
    for _ in 0..3 {
        assert!(scheduled(&mut runtime).is_empty());
    }
    assert_eq!(balance(&runtime, customer, CREDITS), q(4_000));
}

#[test]
fn custody_does_not_suspend_a_customer_s_standing_obligations() {
    // Custody restricts physical action, not account control or property
    // obligations, and implies no guilt: periods keep settling while detained.
    let (scenario, _, customer, _) = supply(500);
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime
        .enqueue(status(&runtime, "detain", 1, LifeChange::Detained))
        .unwrap();
    let credits = balance(&runtime, customer, CREDITS);
    let mut kinds = Vec::new();
    for _ in 0..4 {
        kinds.extend(scheduled(&mut runtime).into_iter().map(|e| (e.0, e.1)));
    }
    assert_eq!(
        kinds,
        vec![
            (2, "contract_period_settled".to_string()),
            (4, "contract_period_settled".to_string())
        ]
    );
    assert_eq!(
        balance(&runtime, customer, CREDITS),
        credits.checked_sub(q(1_000)).unwrap()
    );
}

#[test]
fn a_party_that_cannot_act_is_audited_without_failing_the_tick() {
    let (scenario, _, customer, _) = supply(500);
    let mut runtime = Runtime::new(scenario).unwrap();
    let credits = balance(&runtime, customer, CREDITS);
    runtime
        .enqueue(status(&runtime, "dead", 1, LifeChange::Dead))
        .unwrap();
    runtime.step().unwrap();
    let result = runtime.step().unwrap();
    let event = result
        .events
        .iter()
        .find(|event| event.rule_id == "world.contracts.v1")
        .expect("due period is audited");
    assert_eq!(event.kind, "contract_period_rejected");
    assert!(event.effects.is_empty());
    assert!(contract_events(&runtime, ContractEventKind::Settled).is_empty());
    assert_eq!(balance(&runtime, customer, CREDITS), credits);
    // The runtime keeps advancing.
    runtime.step().unwrap();
}

#[test]
fn an_arithmetic_failure_in_settlement_discards_the_tick_instead_of_auditing_a_rejection() {
    // The customer can hold only 500 more scaled food, so delivering period 1
    // at tick 2 overflows. That discards the tick; it is never a rejection.
    let (mut scenario, _, customer, _) = supply(500);
    let held = balance_in(&scenario, customer, FOOD);
    scenario
        .world
        .inject_resource(
            customer,
            FOOD,
            q(i64::MAX - held.scaled() - 500),
            "near_capacity",
        )
        .unwrap();
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step().unwrap();
    let before = runtime.save_json().unwrap();
    assert!(runtime.step().is_err(), "an overflow must not be audited");
    assert_eq!(runtime.save_json().unwrap(), before);
}

fn balance_in(scenario: &Scenario, account: AccountId, resource: ResourceId) -> Quantity {
    scenario.world.economy().accounts[&account].balances[&resource].available
}
