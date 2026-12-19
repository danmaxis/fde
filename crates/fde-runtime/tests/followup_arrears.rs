//! Evidence that `contract_period_arrears` is unreachable through valid runtime
//! inputs. Core records local `Arrears` only when a period is settled after at
//! least one earlier period was skipped: every active contract always holds the
//! next period's goods and payment, so a first, uninterrupted period needs no
//! further funds. The runtime settles each period on its first tick, so a period
//! can only be skipped by an audited rejection, and the only core rejection that
//! can repeat across a period boundary is a party that is no longer alive. A
//! death is terminal, so no later settlement can follow. These tests pin that
//! chain; if any link changes, the arrears branch becomes reachable and needs
//! its own end-to-end test (event kind, effects, reason, causes, replay).
//!
//! A contract that declares a limit of missed periods (`LateTerms.missed_limit`)
//! is the exception: it goes on without holds after a shortage, so its next
//! period does go into arrears. The last test here is that end-to-end test.
use fde_core::{
    economy::{AccountOwner, ContractEventKind, ContractId, LateTerms},
    world::{ContractCommand, ContractInput, LifeChange, StatusObservation},
};
use fde_runtime::{
    Command, CommandPayload, CommandStatus, LaboratoryOptions, ReasonCode, Runtime, Scenario,
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn scenario() -> (Scenario, ContractId) {
    let mut scenario = Scenario::laboratory_with_options(
        11,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
    )
    .unwrap();
    scenario.config.actors.clear();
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
                customer: scenario.accounts[1],
                provider: scenario.accounts[0],
                resource: FOOD,
                payment_resource: CREDITS,
                quantity_per_period: q(1_000),
                wage_per_period: q(500),
                period_ticks: 2,
                late: None,
            },
        })
        .unwrap();
    let contract = receipt.contract.unwrap();
    (scenario, contract)
}

fn status(runtime: &Runtime, id: &str, change: LifeChange) -> Command {
    Command::new(
        id,
        runtime,
        CommandPayload::Status {
            observation: StatusObservation {
                input_id: id.into(),
                subject: PersonId(1),
                observed_at: Tick::new(runtime.world().tick().get() + 1),
                change,
                source: "host".into(),
                proof: "confirmed".into(),
            },
        },
    )
}

fn arrears_events(runtime: &Runtime) -> usize {
    runtime
        .world()
        .economy()
        .contract_events
        .iter()
        .filter(|event| event.kind == ContractEventKind::Arrears)
        .count()
}

#[test]
fn skipped_periods_stay_rejected_and_never_become_arrears() {
    let (scenario, contract) = scenario();
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime
        .enqueue(status(&runtime, "dead", LifeChange::Dead))
        .unwrap();
    let mut kinds = Vec::new();
    // Ticks 1..=8 cross the boundaries of periods 1 to 4. Period 1 stays due
    // (and is audited again) on every tick, so the cursor never moves.
    for _ in 0..8 {
        let result = runtime.step().unwrap();
        for event in result
            .events
            .iter()
            .filter(|e| e.rule_id == "world.contracts.v1")
        {
            assert_eq!(event.kind, "contract_period_rejected");
            assert!(event.effects.is_empty());
            kinds.push(event.tick.get());
        }
    }
    assert_eq!(kinds, vec![2, 3, 4, 5, 6, 7, 8]);
    let held = &runtime.world().economy().contracts[&contract];
    assert!(held.active && held.next_period == 1 && held.arrears == 0);
    assert_eq!(arrears_events(&runtime), 0);
    // Replay of the whole input log reproduces the identical state.
    let replayed = Runtime::replay(
        runtime.scenario().clone(),
        runtime.epoch(),
        runtime.input_log(),
        runtime.world().tick(),
    )
    .unwrap();
    assert_eq!(
        replayed.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
}

#[test]
fn a_dead_party_cannot_be_restored_so_no_later_period_follows() {
    let (scenario, _) = scenario();
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime
        .enqueue(status(&runtime, "dead", LifeChange::Dead))
        .unwrap();
    runtime.step().unwrap();
    for (id, change) in [
        ("release", LifeChange::Released),
        ("detain", LifeChange::Detained),
    ] {
        runtime.enqueue(status(&runtime, id, change)).unwrap();
        runtime.step().unwrap();
        let record = runtime
            .input_log()
            .iter()
            .find(|record| record.command.command_id == id)
            .unwrap();
        assert_eq!(record.outcome.status, CommandStatus::Rejected, "{id}");
    }
    assert!(matches!(
        runtime.world().people()[&PersonId(1)].life,
        fde_core::people::LifeState::Dead { .. }
    ));
    for _ in 0..4 {
        runtime.step().unwrap();
    }
    assert_eq!(arrears_events(&runtime), 0);
    assert!(
        runtime
            .events()
            .iter()
            .all(|event| event.kind != "contract_period_arrears")
    );
}

/// A contract that declares a limit of missed periods, in a running world.
/// The customer can pay one period only: that period settles, the next two
/// go into arrears, and at the limit the contract fails and the customer
/// owes the provider the pay of the two missed periods.
#[test]
fn a_declared_limit_makes_arrears_reachable_and_ends_in_debts() {
    let (mut scenario, _) = scenario();
    let (provider, customer) = (scenario.accounts[0], scenario.accounts[1]);
    let held = scenario.world.economy().accounts[&customer].balances[&CREDITS]
        .available
        .scaled();
    // More than half of what is left after the first contract's hold: one
    // period can be held, never a second.
    let wage = q(held / 2 + 1);
    let receipt = scenario
        .world
        .apply_contract(ContractInput {
            input_id: "create:limited".into(),
            observed_at: Tick::ZERO,
            source: "scenario.v1".into(),
            proof: "limited".into(),
            command: ContractCommand::CreateLocal {
                customer_by: AccountOwner::Person(PersonId(1)),
                provider_by: AccountOwner::Organization(OrganizationId(1)),
                customer,
                provider,
                resource: FOOD,
                payment_resource: CREDITS,
                quantity_per_period: q(0),
                wage_per_period: wage,
                period_ticks: 2,
                late: Some(LateTerms {
                    due_after_ticks: 0,
                    rate_ppm: 0,
                    interest_period_ticks: 0,
                    grace_ticks: 0,
                    late_fee: q(0),
                    compound: false,
                    missed_limit: 2,
                    penalties: None,
                }),
            },
        })
        .unwrap();
    let limited = receipt.contract.unwrap();
    let mut runtime = Runtime::new(scenario).unwrap();
    let mut seen = Vec::new();
    for _ in 0..10 {
        let result = runtime.step().unwrap();
        for event in &result.events {
            if event.rule_id == "world.contracts.v1" && event.inputs["contract"] == limited.0 {
                seen.push(event.clone());
            }
        }
    }
    let kinds: Vec<(&str, u64)> = seen
        .iter()
        .map(|event| (event.kind.as_str(), event.tick.get()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("contract_period_settled", 2),
            ("contract_period_arrears", 4),
            ("contract_period_arrears", 6),
            ("contract_failed", 6),
        ]
    );
    for event in &seen[1..3] {
        assert_eq!(event.reason_code, ReasonCode::InsufficientResources);
        assert!(!event.effects.is_empty());
    }
    assert_eq!(seen[3].caused_by, [seen[2].id]);
    assert_eq!(seen[3].inputs["cause"], "missed_periods_limit");
    let ended = &runtime.world().economy().contracts[&limited];
    assert!(!ended.active && ended.failed && ended.arrears == 2);
    let owed: Vec<_> = runtime
        .world()
        .obligations()
        .iter()
        .map(|debt| {
            (
                debt.terms.debtor,
                debt.terms.creditor,
                debt.terms.resource,
                debt.terms.principal,
                debt.terms.cause.as_str(),
            )
        })
        .collect();
    assert_eq!(
        owed,
        [(customer, provider, CREDITS, wage, "contract_arrears"); 2]
    );
    let replayed = Runtime::replay(
        runtime.scenario().clone(),
        runtime.epoch(),
        runtime.input_log(),
        runtime.world().tick(),
    )
    .unwrap();
    assert_eq!(
        replayed.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}
