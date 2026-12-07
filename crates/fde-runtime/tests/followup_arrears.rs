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
use fde_core::{
    economy::{AccountOwner, ContractEventKind, ContractId},
    world::{ContractCommand, ContractInput, LifeChange, StatusObservation},
};
use fde_runtime::{Command, CommandPayload, CommandStatus, LaboratoryOptions, Runtime, Scenario};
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
