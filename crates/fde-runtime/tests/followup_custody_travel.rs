//! Custody that interrupts a target's journey must maintain the travel cause
//! cursor on the scheduled path exactly as the immediate host path does: the
//! change of position cites the journey's latest cause, and the cursor leaves
//! state once the person is no longer in transit.
use std::collections::BTreeMap;

use fde_core::{
    institutions::{Eligibility, Institutions, Office},
    justice::{AuthorityGrant, Competency, OrderAction},
    people::LegalStatus,
    world::{
        ActorBinding, CurrentPosition, JourneyStatus, RelocationObservation, RouteAvailability,
        RouteObservation, World, WorldConfirmation,
    },
};
use fde_runtime::{
    Command, CommandPayload, JusticeCommand, JusticeInput, LaboratoryOptions, LaboratorySpace,
    Runtime, Scenario,
};
use fde_types::{LocationId, OfficeId, OrganizationId, PersonId, Tick};

const ORG: OrganizationId = OrganizationId(1);
const TRAVELLER: PersonId = PersonId(1);
const FROM: LocationId = LocationId(1);

/// Two bound people at location 1 in organization 1, which may issue and
/// execute custody orders. A custody order against person 1 is issued at tick 0.
fn scenario() -> (Scenario, u64) {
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
    organization.capacities = vec![("legal_staff".into(), 1)];
    for id in [PersonId(1), PersonId(2)] {
        organization.add_member(id, Tick::ZERO).unwrap();
        people.get_mut(&id).unwrap().relations.membership = Some(organization.id);
    }
    organization
        .define_office(Office::new(OfficeId(1), "Coordinator", 1, vec![]))
        .unwrap();
    organization
        .assign(
            OfficeId(1),
            &Eligibility {
                person: TRAVELLER,
                alive: true,
                in_custody: false,
                skills: vec![],
                support: 50,
                member_of: vec![organization.id],
            },
            Tick::ZERO,
            false,
        )
        .unwrap();
    let mut justice = scenario.world.justice().clone();
    justice
        .register_authority(AuthorityGrant {
            organization: ORG,
            competencies: vec![Competency::IssueOrder, Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let world = World::new(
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
    let mut world = world;
    for id in [PersonId(1), PersonId(2)] {
        world
            .bind_actor(ActorBinding {
                person: id,
                account: scenario.accounts[id.0 as usize],
                capabilities: vec![],
                skills: BTreeMap::new(),
                location: Some(FROM),
            })
            .unwrap();
    }
    let order = world
        .issue_legal_order(ORG, TRAVELLER, OrderAction::Custody, "district", None)
        .unwrap();
    scenario.world = world;
    scenario.config.actors.clear();
    scenario.laboratory = false;
    scenario.laboratory_space = None;
    scenario.laboratory_options = None;
    (scenario, order)
}

fn custody(order: u64, at: u64, due: Option<u64>) -> JusticeInput {
    JusticeInput {
        input_id: "custody".into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: "proof-custody".into(),
        due: due.map(Tick::new),
        command: JusticeCommand::ExecuteOrder {
            order_id: order,
            target: TRAVELLER,
            action: OrderAction::Custody,
            executor: ORG,
            confirmation: WorldConfirmation::Confirmed,
        },
    }
}

fn travel_cursor(runtime: &Runtime) -> Option<u64> {
    let save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    save["canonical"]["travel_causes"]["1"].as_u64()
}

/// Person 1 starts a four-tick journey at tick 1 and is in transit through
/// tick 3. A custody order applies at tick 3, immediately or as scheduled work.
fn travelling(scheduled: bool) -> Runtime {
    let (scenario, order) = scenario();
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
                    duration: 4,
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
    if scheduled {
        // Scheduled at tick 2 for tick 3.
        runtime
            .enqueue(Command::new(
                "custody",
                &runtime,
                CommandPayload::Justice {
                    input: custody(order, 2, Some(3)),
                },
            ))
            .unwrap();
        runtime.step().unwrap();
        assert!(matches!(
            runtime.world().current_position(TRAVELLER),
            Some(CurrentPosition::InTransit { .. })
        ));
    } else {
        runtime.step().unwrap();
        runtime
            .enqueue(Command::new(
                "custody",
                &runtime,
                CommandPayload::Justice {
                    input: custody(order, 3, None),
                },
            ))
            .unwrap();
    }
    assert!(travel_cursor(&runtime).is_some());
    runtime
}

/// The custody step is the same in both modes: it must cite the journey's
/// latest cause, interrupt the journey and drop the cursor, and then continue
/// identically after a save/load.
fn assert_custody_maintains_the_travel_cursor(mut runtime: Runtime, kind: &str) {
    let result = runtime.step().unwrap();
    assert_eq!(runtime.world().tick(), Tick::new(3));
    let custody_event = result
        .events
        .iter()
        .find(|event| event.kind == kind)
        .expect("the custody event is emitted at tick 3");
    assert!(matches!(
        runtime.world().people()[&TRAVELLER].legal_status,
        LegalStatus::Detained { .. }
    ));
    assert_eq!(
        runtime.world().journeys()[&1].status,
        JourneyStatus::Interrupted
    );
    assert_eq!(
        runtime.world().current_position(TRAVELLER),
        Some(CurrentPosition::Unknown)
    );
    // The latest cause of the journey before the custody event.
    let latest = runtime
        .events()
        .iter()
        .filter(|event| {
            event.actor == Some(TRAVELLER)
                && matches!(
                    event.kind.as_str(),
                    "journey_progressed" | "command_applied"
                )
                && event.id < custody_event.id
        })
        .map(|event| event.id)
        .max()
        .expect("the journey has a cause");
    assert!(
        custody_event.caused_by.contains(&latest),
        "custody {:?} must cite the journey cause {latest}",
        custody_event.caused_by
    );
    assert_eq!(
        travel_cursor(&runtime),
        None,
        "the cursor leaves with the journey"
    );
    // Nothing progresses the interrupted journey afterwards.
    let mut restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    for _ in 0..5 {
        assert_eq!(runtime.step().unwrap(), restored.step().unwrap());
    }
    assert!(
        !runtime
            .events()
            .iter()
            .any(|event| event.kind == "journey_progressed" && event.tick.get() > 3)
    );
    assert_eq!(travel_cursor(&runtime), None);
}

#[test]
fn an_immediate_custody_order_cites_and_clears_the_travel_cause() {
    assert_custody_maintains_the_travel_cursor(travelling(false), "command_applied");
}

#[test]
fn a_scheduled_custody_order_cites_and_clears_the_travel_cause() {
    assert_custody_maintains_the_travel_cursor(travelling(true), "justice_execute_order_applied");
}
