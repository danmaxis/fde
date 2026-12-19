//! Word from one's organization (A14, step 7.1): having been in one place
//! with somebody who exercises an office of it, and a delivery from it.
mod doers;

use fde_core::{
    economy::{AccountOwner, ShipmentEventKind},
    world::{CurrentPosition, JoinInput, RelocationObservation},
};
use fde_runtime::{
    Allegiance, Away, Command, CommandPayload, LaboratoryKind, LaboratoryOptions, Moves, Runtime,
    Scenario,
};
use fde_types::{LocationId, OrganizationId, PersonId, Tick};
use serde_json::json;

const FIRM: OrganizationId = OrganizationId(1);
const MARKET: OrganizationId = OrganizationId(2);
const COMMANDER: PersonId = PersonId(1);
const STEWARD: PersonId = PersonId(3);
const HEADQUARTERS: LocationId = LocationId(1);
const OUTPOST: LocationId = LocationId(2);

/// Nothing counts as word but what a test turns on.
const SILENT: Away = Away {
    after_ticks: 8,
    by: 5,
    same_place: false,
    paid: false,
    visit: false,
    delivery: false,
};

/// The servitude world, and the first `count` people of no organization who
/// live at `OUTPOST`, as members of `organization`.
fn fixture(organization: OrganizationId, count: usize) -> (Scenario, Vec<PersonId>) {
    let mut scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeLendingServitude,
        1517,
        LaboratoryOptions {
            population: 16,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    let world = &mut scenario.world;
    let people: Vec<PersonId> = world
        .people()
        .values()
        .filter(|person| {
            person.relations.membership.is_none() && person.relations.residence == Some(OUTPOST)
        })
        .map(|person| person.id)
        .take(count)
        .collect();
    assert_eq!(people.len(), count);
    let now = world.tick();
    for person in &people {
        let id = format!("join-{}", person.0);
        world
            .record_joining(JoinInput {
                input_id: id.clone(),
                subject: *person,
                organization,
                observed_at: now,
                source: "test".into(),
                proof: id,
                loyalty: None,
            })
            .unwrap();
    }
    (scenario, people)
}

/// Only drifting apart moves loyalty here; nobody lends or goes to court.
fn start(scenario: &Scenario, away: Away) -> Runtime {
    let mut scenario = scenario.clone();
    let regime = scenario.config.regime.as_mut().unwrap();
    regime.lenders.clear();
    regime.recovery.clear();
    regime.offences = None;
    regime.disregard.clear();
    regime.allegiance = Some(Allegiance {
        moves: Some(Moves {
            away: Some(away),
            ..Moves::default()
        }),
        ..Allegiance::default()
    });
    Runtime::new(scenario).unwrap()
}

/// The ticks `person` felt less for want of word.
fn drifted(runtime: &Runtime, person: PersonId) -> Vec<u64> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_allegiance")
        .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
        .filter(|row| row["act"] == "loyalty_moved" && row["person"] == json!(person))
        .map(|row| {
            assert_eq!(row["cause"], "away");
            row["tick"].as_u64().unwrap()
        })
        .collect()
}

fn sound(runtime: &Runtime) {
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    assert_eq!(doers::unaccounted(runtime), Vec::<String>::new());
}

/// Says where `person` is from the next tick on.
fn go(runtime: &mut Runtime, person: PersonId, to: LocationId) {
    let next = Tick::new(runtime.world().tick().get() + 1);
    let id = format!("go-{}-{}", person.0, next.get());
    let payload = CommandPayload::Relocation {
        observation: RelocationObservation {
            input_id: id.clone(),
            subject: person,
            observed_at: next,
            position: CurrentPosition::KnownAt(to),
            source: "test".into(),
            proof: id.clone(),
        },
    };
    let command = Command::new(&id, runtime, payload);
    runtime.enqueue(command).unwrap();
}

/// Where `person` was at the end of `tick`, read from the record.
fn at(runtime: &Runtime, person: PersonId, tick: u64) -> CurrentPosition {
    runtime
        .world()
        .position_history()
        .iter()
        .rfind(|event| event.actor == person && event.at.get() <= tick)
        .map_or(CurrentPosition::Unknown, |event| event.position)
}

/// The periods from `after_ticks` on with no meeting in the 8 ticks before,
/// counted tick by tick.
fn unmet(runtime: &Runtime, person: PersonId, leader: PersonId, last: u64) -> Vec<u64> {
    (8..=last)
        .step_by(4)
        .filter(|now| {
            !(now - 7..=*now).any(|tick| {
                let place = at(runtime, person, tick);
                matches!(place, CurrentPosition::KnownAt(_)) && place == at(runtime, leader, tick)
            })
        })
        .collect()
}

#[test]
fn meeting_somebody_who_leads_is_word_from_them() {
    let (scenario, people) = fixture(FIRM, 3);
    let visited = |visit: bool, trips: &[(u64, PersonId, LocationId)]| {
        let mut runtime = start(&scenario, Away { visit, ..SILENT });
        for tick in 0..32 {
            for (_, person, to) in trips.iter().filter(|trip| trip.0 == tick + 1) {
                go(&mut runtime, *person, *to);
            }
            runtime.step_n(1).unwrap();
        }
        sound(&runtime);
        runtime
    };
    let every: Vec<u64> = (8..=32).step_by(4).collect();
    // One of the three goes to headquarters at 10 and is back at 12.
    let goes = [(10, people[0], HEADQUARTERS), (12, people[0], OUTPOST)];
    let runtime = visited(true, &goes);
    assert_eq!(drifted(&runtime, people[0]), vec![8, 20, 24, 28, 32]);
    for person in &people {
        assert_eq!(
            drifted(&runtime, *person),
            unmet(&runtime, *person, COMMANDER, 32)
        );
    }
    assert_eq!(drifted(&runtime, people[1]), every);
    // The commander comes to them: all three have word of it, for as long.
    let comes = [(14, COMMANDER, OUTPOST), (17, COMMANDER, HEADQUARTERS)];
    let runtime = visited(true, &comes);
    for person in &people {
        let apart = drifted(&runtime, *person);
        // Last together at 16: 8 ticks later that is no longer word.
        assert_eq!(apart, vec![8, 12, 24, 28, 32]);
        assert_eq!(apart, unmet(&runtime, *person, COMMANDER, 32));
    }
    // Where it is not declared it is not word.
    let runtime = visited(false, &comes);
    for person in &people {
        assert_eq!(drifted(&runtime, *person), every);
    }
}

#[test]
fn a_delivery_to_where_they_live_is_word_from_it() {
    let (mut scenario, people) = fixture(MARKET, 2);
    // The market's office is held by its steward; the first of the two lives
    // where the market sends goods to a store of its own.
    let mut raw = serde_json::to_value(&scenario.world).unwrap();
    raw["institutions"]["organizations"][MARKET.0.to_string()]["offices"] = json!([{
        "acting": [], "cardinality": 1, "history": [], "id": 9, "name": "Steward",
        "required_skills": [],
        "titular": [{
            "end": null, "end_reason": null, "person": STEWARD, "start": 0,
            "suspended": false, "temporary": false,
        }],
    }]);
    raw["people"][people[0].0.to_string()]["relations"]["residence"] = json!(HEADQUARTERS);
    scenario.world = serde_json::from_value(raw).unwrap();
    let run = |delivery: bool| {
        let mut runtime = start(&scenario, Away { delivery, ..SILENT });
        runtime.step_n(32).unwrap();
        sound(&runtime);
        runtime
    };
    let every: Vec<u64> = (8..=32).step_by(4).collect();
    let runtime = run(true);
    // Arrivals from the market at its own store in that place.
    let economy = runtime.world().economy();
    let own = AccountOwner::Organization(MARKET);
    let arrivals = |place: LocationId| -> Vec<u64> {
        economy
            .shipment_events
            .iter()
            .filter(|event| event.kind == ShipmentEventKind::Arrived)
            .filter(|event| {
                let sent = &economy.shipments[&event.shipment];
                let to = &economy.accounts[&sent.to];
                economy.accounts[&sent.from].owner == own
                    && to.owner == own
                    && to.location == Some(place.into())
            })
            .map(|event| event.tick.get())
            .collect()
    };
    let without = |place: LocationId| -> Vec<u64> {
        let came = arrivals(place);
        every
            .iter()
            .copied()
            .filter(|now| !came.iter().any(|tick| (now - 7..=*now).contains(tick)))
            .collect()
    };
    assert!(!arrivals(HEADQUARTERS).is_empty(), "nothing was delivered");
    assert!(without(HEADQUARTERS).len() < every.len());
    assert_eq!(drifted(&runtime, people[0]), without(HEADQUARTERS));
    assert_eq!(drifted(&runtime, people[1]), without(OUTPOST));
    // Where it is not declared it is not word.
    let runtime = run(false);
    for person in &people {
        assert_eq!(drifted(&runtime, *person), every);
    }
}

#[test]
fn a_table_that_says_neither_is_written_as_before() {
    let raw = serde_json::to_value(SILENT).unwrap();
    assert!(raw.get("visit").is_none() && raw.get("delivery").is_none());
    let read: Away = serde_json::from_value(
        json!({"after_ticks": 8, "by": 5, "same_place": false, "paid": false}),
    )
    .unwrap();
    assert_eq!(read, SILENT);
}
