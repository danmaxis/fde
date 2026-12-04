//! Scheduled aggregate operations (plan §3.B step 7). The host resolves an
//! operation request or cancellation and declares the tick it falls due
//! (`OperationInput::due`); the runtime fires each due item exactly once, after
//! activities and journeys progress and before step-8 justice, as the same core
//! call an immediate command would make, with `operation:<kind>:<id>:<tick>`
//! event inputs, rule `world.operation.v1` and causes from the scheduling event
//! plus same-tick commands. Refusals are audited without effects.
use std::collections::BTreeMap;

use fde_core::{
    assets::{AssetDescription, AssetId, AssetLabelBinding, AssetRegistry},
    economy::{AccountId, AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, LifecycleMode, Organization},
    justice::{AuthorityGrant, CaseStage, Competency, Justice, LegalCase, LegalProfile},
    resources::{Catalogue, ResourceDefinition},
    world::{
        AssetRole, CurrentPosition, OperationInterruption, OperationRequest, OperationTemplate,
        OperationalConfig, RelocationObservation, RouteAvailability, RouteObservation, World,
    },
};
use fde_runtime::{
    CausalEvent, Command, CommandPayload, CommandStatus, JusticeCommand, JusticeInput,
    LaboratoryOptions, LaboratorySpace, OperationCommand, OperationInput, ReasonCode, Runtime,
    Scenario,
};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const GUARD: OrganizationId = OrganizationId(10);
const FUEL: ResourceId = ResourceId(1);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn asset(name: &str) -> AssetId {
    AssetId::new(name).unwrap()
}

fn template(duration: u32) -> OperationTemplate {
    OperationTemplate {
        id: 1,
        name: "Patrol".into(),
        competency: Competency::ExecuteOrder,
        jurisdiction: "district".into(),
        per_operation: vec![(FUEL, q(5))],
        personnel: 1,
        vehicles: 1,
        facilities: 0,
        duration,
        required_capabilities: vec![],
    }
}

/// One guard organization (persons 1 and 3) with an account holding 10 fuel
/// (two patrols), one vehicle and the competency to run patrols.
fn fixture() -> (Scenario, AccountId) {
    let lab = Scenario::laboratory_with_options(
        5,
        LaboratoryOptions {
            population: 3,
            household_size: 0,
        },
    )
    .unwrap();
    let mut people = lab.world.people().clone();
    let mut guard = Organization::new(
        GUARD,
        "Guard",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    guard.set_lifecycle_mode(LifecycleMode::Dynamic);
    guard.capacities = vec![("operating".into(), 1)];
    for id in [PersonId(1), PersonId(3)] {
        guard.add_member(id, Tick::ZERO).unwrap();
        people.get_mut(&id).unwrap().relations.membership = Some(GUARD);
    }
    let mut catalogue = Catalogue::new(1);
    let mut fuel = ResourceDefinition::stock(FUEL, "fuel", "energy", "litre");
    fuel.transferable = true;
    catalogue.insert(fuel).unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(GUARD), None)
        .unwrap();
    economy
        .initialize(account, FUEL, q(10), "seed fuel")
        .unwrap();
    let known = std::collections::BTreeSet::from([GUARD]);
    let mut registry = AssetRegistry::new();
    let id = asset("veh-1");
    registry
        .declare_asset(
            id.clone(),
            GUARD,
            None,
            AssetDescription {
                type_name: "vehicle".into(),
                metadata: serde_json::json!({}),
            },
            Tick::ZERO,
            "seed vehicle",
            0,
        )
        .unwrap();
    registry
        .bind_asset_label(AssetLabelBinding::new(GUARD, "veh-1", id), &known, &economy)
        .unwrap();
    guard.assets.push("veh-1".into());
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: GUARD,
            competencies: vec![Competency::ExecuteOrder, Competency::Investigate],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let mut world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([guard]).unwrap(),
        justice,
        lab.world.action_config().clone(),
        lab.world.decision_config().clone(),
        registry,
    )
    .unwrap();
    world
        .configure_operations(OperationalConfig {
            templates: vec![template(3)],
            asset_roles: vec![(asset("veh-1"), AssetRole::Vehicle, 2)],
            schedule_slots: vec![],
        })
        .unwrap();
    let mut config = lab.config.clone();
    config.actors.clear();
    let scenario = Scenario {
        schema_version: lab.schema_version,
        seed: 5,
        world,
        config,
        accounts: vec![],
        assumptions: vec![],
        laboratory: false,
        laboratory_options: None,
        laboratory_space: None,
        actor_selection_explicit: false,
        laboratory_kind: Default::default(),
    };
    (scenario, account)
}

fn request(
    input_id: u64,
    count: u32,
    account: AccountId,
    person: u64,
    tick: u64,
) -> OperationRequest {
    OperationRequest {
        input_id,
        template: 1,
        organization: GUARD,
        count,
        accounts: vec![account],
        personnel: vec![PersonId(person)],
        assets: vec![asset("veh-1")],
        tick: Tick::new(tick),
    }
}

fn input(id: &str, at: u64, due: Option<u64>, command: OperationCommand) -> OperationInput {
    OperationInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        due: due.map(Tick::new),
        command,
    }
}

fn send(runtime: &mut Runtime, id: &str, input: OperationInput) {
    let command = Command::new(id, runtime, CommandPayload::Operation { input });
    runtime.enqueue(command).unwrap();
}

fn outcome(runtime: &Runtime, id: &str) -> (CommandStatus, ReasonCode) {
    let record = runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == id)
        .expect("command is logged");
    (record.outcome.status, record.outcome.reason)
}

/// The domain state a refused item must leave untouched. (A stepped tick also
/// advances per-tick people state, so the whole World is not comparable.)
fn untimed(runtime: &Runtime) -> serde_json::Value {
    serde_json::json!({
        "institutions": runtime.world().institutions(),
        "economy": runtime.world().economy(),
        "justice": runtime.world().justice(),
        "receipts": runtime.world().operation_receipts(),
    })
}

fn named<'a>(events: &'a [CausalEvent], kind: &str) -> Vec<&'a CausalEvent> {
    events.iter().filter(|e| e.kind == kind).collect()
}

fn fuel(runtime: &Runtime, account: AccountId) -> Quantity {
    runtime.world().economy().accounts[&account].balances[&FUEL].available
}

/// Schedule one patrol at tick 1 (the next tick) for `due`.
fn schedule_patrol(runtime: &mut Runtime, account: AccountId, id: &str, due: u64) {
    let patrol = request(1, 1, account, 1, due);
    send(
        runtime,
        id,
        input(
            id,
            1,
            Some(due),
            OperationCommand::Execute { request: patrol },
        ),
    );
}

#[test]
fn a_scheduled_operation_fires_once_at_its_tick_and_really_executes() {
    let (scenario, account) = fixture();
    let mut runtime = Runtime::new(scenario).unwrap();
    schedule_patrol(&mut runtime, account, "patrol", 3);
    let scheduling = runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "patrol"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    let scheduled_by = named(&scheduling.events, "command_applied")[0].id;
    // Nothing executes, and nothing is paid, before the due tick.
    runtime.step().unwrap();
    assert!(runtime.world().operation_receipts().is_empty());
    assert_eq!(fuel(&runtime, account), q(10));

    let due = runtime.step().unwrap();
    assert_eq!(due.tick, Tick::new(3));
    let fired = named(&due.events, "operation_execute_applied");
    assert_eq!(fired.len(), 1);
    let event = fired[0];
    assert_eq!(event.rule_id, "world.operation.v1");
    assert_eq!(event.reason_code, ReasonCode::Applied);
    assert_eq!(event.inputs["input_id"], "operation:execute:patrol:3");
    assert!(event.caused_by.contains(&scheduled_by));
    assert!(!event.effects.is_empty());
    // The state changed exactly as the core API would change it.
    let receipts = runtime.world().operation_receipts();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0].request, request(1, 1, account, 1, 3));
    assert_eq!(receipts[0].ends_at, Tick::new(6));
    assert_eq!(fuel(&runtime, account), q(5));

    // Exactly once: later ticks neither execute again nor audit.
    for _ in 0..3 {
        let result = runtime.step().unwrap();
        assert!(named(&result.events, "operation_execute_applied").is_empty());
        assert!(named(&result.events, "operation_execute_rejected").is_empty());
    }
    assert_eq!(runtime.world().operation_receipts().len(), 1);
    assert!(!runtime.save_json().unwrap().contains("operation_pending"));
}

#[test]
fn an_immediate_operation_applies_in_the_command_phase_without_a_cursor() {
    let (scenario, account) = fixture();
    let mut runtime = Runtime::new(scenario).unwrap();
    send(
        &mut runtime,
        "now",
        input(
            "now",
            1,
            None,
            OperationCommand::Execute {
                request: request(7, 1, account, 1, 1),
            },
        ),
    );
    let result = runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "now"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert_eq!(named(&result.events, "command_applied").len(), 1);
    assert!(named(&result.events, "operation_execute_applied").is_empty());
    assert_eq!(runtime.world().operation_receipts().len(), 1);
    assert_eq!(fuel(&runtime, account), q(5));
    assert!(!runtime.save_json().unwrap().contains("operation_pending"));
}

#[test]
fn a_scheduled_cancellation_interrupts_the_receipt_and_never_refunds() {
    let (scenario, account) = fixture();
    let mut runtime = Runtime::new(scenario).unwrap();
    send(
        &mut runtime,
        "go",
        input(
            "go",
            1,
            None,
            OperationCommand::Execute {
                request: request(1, 1, account, 1, 1),
            },
        ),
    );
    send(
        &mut runtime,
        "stop",
        input("stop", 1, Some(2), OperationCommand::Cancel { sequence: 1 }),
    );
    runtime.step().unwrap();
    assert!(
        runtime.world().operation_receipts()[0]
            .interrupted
            .is_none()
    );
    let result = runtime.step().unwrap();
    let fired = named(&result.events, "operation_cancel_applied");
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].inputs["input_id"], "operation:cancel:stop:2");
    let interrupted = runtime.world().operation_receipts()[0]
        .interrupted
        .clone()
        .expect("cancelled");
    assert_eq!(interrupted.at, Tick::new(2));
    assert_eq!(interrupted.cause, OperationInterruption::Cancelled);
    assert_eq!(fuel(&runtime, account), q(5), "costs are never refunded");
}

#[test]
fn a_refused_scheduled_operation_is_an_audited_rejection_without_effects() {
    let (scenario, account) = fixture();
    let mut runtime = Runtime::new(scenario).unwrap();
    // Nine patrols exceed the two the fuel affords: refused when it falls due.
    send(
        &mut runtime,
        "too-many",
        input(
            "too-many",
            1,
            Some(2),
            OperationCommand::Execute {
                request: request(1, 9, account, 1, 2),
            },
        ),
    );
    runtime.step().unwrap();
    let before = untimed(&runtime);
    let result = runtime.step().unwrap();
    assert_eq!(result.tick, Tick::new(2), "the tick continued");
    let rejected = named(&result.events, "operation_execute_rejected");
    assert_eq!(rejected.len(), 1);
    assert!(rejected[0].effects.is_empty());
    assert_eq!(rejected[0].reason_code, ReasonCode::DomainRejected);
    assert_eq!(rejected[0].rule_id, "world.operation.v1");
    assert_eq!(untimed(&runtime), before);
    assert!(runtime.world().operation_receipts().is_empty());
    assert_eq!(fuel(&runtime, account), q(10));
    // It is consumed: no retry on a later tick.
    let later = runtime.step().unwrap();
    assert!(named(&later.events, "operation_execute_rejected").is_empty());
    assert!(!runtime.save_json().unwrap().contains("operation_pending"));
}

#[test]
fn an_exact_retry_is_idempotent_and_a_conflicting_retry_is_refused() {
    let (scenario, account) = fixture();
    let mut runtime = Runtime::new(scenario).unwrap();
    schedule_patrol(&mut runtime, account, "patrol", 4);
    runtime.step().unwrap();
    // Exact retry (it repeats the original observation): a replay, nothing
    // scheduled twice. The same input ID with another payload conflicts.
    let original = input(
        "patrol",
        1,
        Some(4),
        OperationCommand::Execute {
            request: request(1, 1, account, 1, 4),
        },
    );
    send(&mut runtime, "retry-same", original.clone());
    let mut different = original.clone();
    different.observed_at = Tick::new(2);
    different.due = Some(Tick::new(5));
    different.command = OperationCommand::Execute {
        request: request(1, 1, account, 1, 5),
    };
    send(&mut runtime, "retry-diff", different);
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "retry-same"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert_eq!(
        outcome(&runtime, "retry-diff"),
        (CommandStatus::Rejected, ReasonCode::ConflictingInput)
    );
    for _ in 0..3 {
        runtime.step().unwrap();
    }
    assert_eq!(runtime.world().operation_receipts().len(), 1);
    // The fired original is still recognised as the exact payload.
    send(&mut runtime, "retry-late", original);
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "retry-late"),
        (CommandStatus::Applied, ReasonCode::Applied)
    );
    assert_eq!(runtime.world().operation_receipts().len(), 1);
}

#[test]
fn the_scheduler_owned_operation_prefix_cannot_be_claimed_by_the_host() {
    let (scenario, account) = fixture();
    let mut runtime = Runtime::new(scenario).unwrap();
    send(
        &mut runtime,
        "squat",
        input(
            "operation:execute:patrol:3",
            1,
            Some(3),
            OperationCommand::Execute {
                request: request(1, 1, account, 1, 3),
            },
        ),
    );
    runtime.step().unwrap();
    assert_eq!(
        outcome(&runtime, "squat"),
        (CommandStatus::Rejected, ReasonCode::InvalidInput)
    );
    assert!(!runtime.save_json().unwrap().contains("operation_pending"));
}

#[test]
fn an_invalid_due_or_embedded_tick_is_rejected_without_a_cursor() {
    let (scenario, account) = fixture();
    let mut runtime = Runtime::new(scenario).unwrap();
    // due not in the future, due beyond the horizon, request tick != due.
    for (id, due, tick) in [("past", 1, 1), ("far", u64::MAX, u64::MAX), ("skew", 3, 2)] {
        send(
            &mut runtime,
            id,
            input(
                id,
                1,
                Some(due),
                OperationCommand::Execute {
                    request: request(1, 1, account, 1, tick),
                },
            ),
        );
    }
    runtime.step().unwrap();
    for id in ["past", "far", "skew"] {
        assert_eq!(
            outcome(&runtime, id),
            (CommandStatus::Rejected, ReasonCode::InvalidInput),
            "{id}"
        );
    }
    assert!(!runtime.save_json().unwrap().contains("operation_pending"));
}

#[test]
fn pending_operations_survive_save_load_and_replay_with_equal_results() {
    let (scenario, account) = fixture();
    let mut runtime = Runtime::new(scenario).unwrap();
    schedule_patrol(&mut runtime, account, "patrol", 5);
    runtime.step().unwrap();
    let json = runtime.save_json().unwrap();
    assert!(json.contains("operation_pending"));
    let mut loaded = Runtime::load_json(&json).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    for _ in 0..4 {
        assert_eq!(runtime.step().unwrap(), loaded.step().unwrap());
    }
    assert_eq!(loaded.world().operation_receipts().len(), 1);
    assert!(!loaded.save_json().unwrap().contains("operation_pending"));
    let mut again = Runtime::load_json(&loaded.save_json().unwrap()).unwrap();
    assert_eq!(loaded.step().unwrap(), again.step().unwrap());
}

#[test]
fn a_forged_operation_cursor_is_rejected_by_replay() {
    let (scenario, account) = fixture();
    let mut runtime = Runtime::new(scenario).unwrap();
    schedule_patrol(&mut runtime, account, "patrol", 6);
    runtime.step().unwrap();
    let mut save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    save["canonical"]["operation_pending"]["patrol"]["cause"] = serde_json::json!(0);
    assert!(Runtime::load_json(&save.to_string()).is_err());
    let mut save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    save["canonical"]["operation_pending"] = serde_json::json!({});
    assert!(Runtime::load_json(&save.to_string()).is_err());
}

#[test]
fn due_items_fire_in_stable_id_order_with_same_tick_commands_as_causes() {
    let (scenario, account) = fixture();
    let mut runtime = Runtime::new(scenario).unwrap();
    // Two patrols by different people; "zeta" is queued first.
    for (id, core_id, person) in [("zeta", 1, 1), ("alpha", 2, 3)] {
        send(
            &mut runtime,
            id,
            input(
                id,
                1,
                Some(2),
                OperationCommand::Execute {
                    request: request(core_id, 1, account, person, 2),
                },
            ),
        );
    }
    runtime.step().unwrap();
    runtime
        .enqueue(Command::new(
            "inject",
            &runtime,
            CommandPayload::Inject {
                account,
                resource: FUEL,
                amount: q(1),
                cause: "top up".into(),
            },
        ))
        .unwrap();
    let result = runtime.step().unwrap();
    // Both want the single vehicle. Stable input-ID order decides: "alpha" is
    // fired first (though queued second) and wins; "zeta" is then refused.
    let applied: Vec<_> = named(&result.events, "operation_execute_applied")
        .iter()
        .map(|e| e.inputs["input_id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(applied, ["operation:execute:alpha:2"]);
    let rejected = named(&result.events, "operation_execute_rejected");
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].inputs["input_id"], "operation:execute:zeta:2");
    assert!(rejected[0].id > named(&result.events, "operation_execute_applied")[0].id);
    assert_eq!(runtime.world().operation_receipts().len(), 1);
    assert_eq!(runtime.world().operation_receipts()[0].request.input_id, 2);
    let command = named(&result.events, "command_applied")[0].id;
    for event in result
        .events
        .iter()
        .filter(|e| e.kind.starts_with("operation_execute_"))
    {
        assert!(event.caused_by.contains(&command), "same-tick command");
        assert!(event.caused_by.len() >= 2, "plus the scheduling event");
    }
}

// --- ordering relative to journeys and justice -----------------------------

const ORG: OrganizationId = OrganizationId(1);
const TRAVELLER: PersonId = PersonId(1);
const FROM: LocationId = LocationId(1);

/// A journeying person (1) and an idle one (2) in an organization that can run
/// operations. A justice item and an operation fall due on the same tick as a
/// journey progresses.
fn spatial() -> Runtime {
    let mut scenario = Scenario::laboratory_with_space(
        42,
        LaboratoryOptions {
            population: 2,
            household_size: 0,
        },
        LaboratorySpace {
            source: "generated.v1".into(),
            market: Some(FROM),
            locations: BTreeMap::from([(PersonId(1), FROM), (PersonId(2), FROM)]),
        },
    )
    .unwrap();
    let mut people = scenario.world.people().clone();
    let mut organization = scenario.world.institutions().organizations[&ORG].clone();
    organization.capacities = vec![("operating".into(), 1)];
    for id in [PersonId(1), PersonId(2)] {
        organization.add_member(id, Tick::ZERO).unwrap();
        people.get_mut(&id).unwrap().relations.membership = Some(organization.id);
    }
    let mut justice = scenario.world.justice().clone();
    justice
        .register_authority(AuthorityGrant {
            organization: ORG,
            competencies: vec![Competency::ExecuteOrder, Competency::Investigate],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        people,
        scenario.world.economy().clone(),
        Institutions::new([organization]).unwrap(),
        justice,
        scenario.world.action_config().clone(),
        scenario.world.decision_config().clone(),
    )
    .unwrap()
    .with_initial_positions(
        [PersonId(1), PersonId(2)]
            .into_iter()
            .map(|subject| RelocationObservation {
                input_id: format!("spawn:{}", subject.0),
                subject,
                observed_at: Tick::ZERO,
                position: CurrentPosition::KnownAt(FROM),
                source: "synthetic.v1".into(),
                proof: format!("spawn:{}", subject.0),
            })
            .collect(),
    )
    .unwrap();
    world
        .configure_operations(OperationalConfig {
            templates: vec![OperationTemplate {
                id: 1,
                name: "Drill".into(),
                competency: Competency::ExecuteOrder,
                jurisdiction: "district".into(),
                per_operation: vec![],
                personnel: 1,
                vehicles: 0,
                facilities: 0,
                duration: 2,
                required_capabilities: vec![],
            }],
            asset_roles: vec![],
            schedule_slots: vec![],
        })
        .unwrap();
    scenario.world = world;
    scenario.config.actors.clear();
    scenario.laboratory = false;
    scenario.laboratory_space = None;
    scenario.laboratory_options = None;
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime
        .enqueue(Command::new(
            "route",
            &runtime,
            CommandPayload::Route {
                observation: RouteObservation {
                    input_id: "route:1".into(),
                    route_id: "road".into(),
                    from: FROM,
                    to: LocationId(2),
                    path: vec![FROM, LocationId(2)],
                    duration: 6,
                    costs: vec![],
                    fees: vec![],
                    status: RouteAvailability::Open,
                    schema_version: 1,
                    observed_at: Tick::new(1),
                    expires_at: Tick::new(20),
                    source: "synthetic.v1".into(),
                    proof: "road:1".into(),
                },
            },
        ))
        .unwrap();
    runtime
        .enqueue(Command::new(
            "travel",
            &runtime,
            CommandPayload::StartTravel {
                actor: TRAVELLER,
                route_id: "road".into(),
            },
        ))
        .unwrap();
    runtime.step().unwrap();
    runtime
}

#[test]
fn step_seven_operations_run_after_journeys_and_before_step_eight_justice() {
    let mut runtime = spatial();
    let drill = OperationRequest {
        input_id: 1,
        template: 1,
        organization: ORG,
        count: 1,
        accounts: vec![],
        personnel: vec![PersonId(2)],
        assets: vec![],
        tick: Tick::new(3),
    };
    send(
        &mut runtime,
        "drill",
        input(
            "drill",
            2,
            Some(3),
            OperationCommand::Execute { request: drill },
        ),
    );
    let case = LegalCase::new(
        "c1",
        PersonId(2),
        "district",
        CaseStage::Observed,
        Tick::new(3),
    );
    let scheduled = JusticeInput {
        input_id: "case".into(),
        observed_at: Tick::new(2),
        source: "host".into(),
        proof: "proof-case".into(),
        due: Some(Tick::new(3)),
        command: JusticeCommand::EnqueueCase { case },
    };
    runtime
        .enqueue(Command::new(
            "case",
            &runtime,
            CommandPayload::Justice { input: scheduled },
        ))
        .unwrap();
    runtime.step().unwrap();
    let result = runtime.step().unwrap();
    assert_eq!(result.tick, Tick::new(3));
    let position = |kind: &str| {
        result
            .events
            .iter()
            .position(|event| event.kind == kind)
            .unwrap_or_else(|| panic!("{kind} missing"))
    };
    let journey = position("journey_progressed");
    let operation = position("operation_execute_applied");
    let justice = position("justice_enqueue_case_applied");
    assert!(
        journey < operation && operation < justice,
        "journeys {journey} < operations {operation} < justice {justice}"
    );
    assert_eq!(runtime.world().operation_receipts().len(), 1);
}

#[test]
fn scheduled_operations_count_inside_the_existing_scheduled_work_phase() {
    let (scenario, account) = fixture();
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.set_profiler_enabled(true);
    schedule_patrol(&mut runtime, account, "patrol", 3);
    for _ in 0..4 {
        runtime.step().unwrap();
    }
    let snapshot = runtime.profile_snapshot();
    assert_eq!(snapshot.phases["scheduled_work"].work_items, 1);
    assert!(
        snapshot.phases.len() <= 8,
        "no phase was added: {:?}",
        snapshot.phases.keys().collect::<Vec<_>>()
    );
}
