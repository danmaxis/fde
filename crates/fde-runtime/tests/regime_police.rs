//! What a controlled police does for its controller's own (A14, step 7.3):
//! it does not bring their minor faults to the court, and does not take
//! those of them the court finds guilty.
mod doers;

use fde_core::world::AffiliateInput;
use fde_runtime::{
    BentPolice, Controlled, LaboratoryKind, LaboratoryOptions, Runtime, RuntimeError, Scenario,
};
use fde_types::{OrganizationId, PersonId};
use serde_json::{Value, json};

const COURT: OrganizationId = OrganizationId(3);
const RING: OrganizationId = OrganizationId(5);
/// They exercise the offices of the court, which carries out its own orders.
const HOLDERS: [PersonId; 3] = [PersonId(4), PersonId(11), PersonId(12)];
const TICKS: u32 = 64;

/// The world of the factions with only the ring's protection money going
/// on, which every payer tells the court of. Those of the court serve the
/// ring, or `honest`, nobody.
fn opening(police: Option<BentPolice>, honest: bool) -> Scenario {
    let mut scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeFactions,
        9,
        LaboratoryOptions {
            population: 27,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    // Changed by hand, it is no longer the laboratory its seed makes.
    scenario.laboratory = false;
    scenario.laboratory_kind = LaboratoryKind::Standard;
    scenario.laboratory_space = None;
    if !honest {
        for holder in HOLDERS {
            let world = &mut scenario.world;
            world.shift_loyalty(holder, None, -80).unwrap();
            world
                .affiliate(AffiliateInput {
                    subject: holder,
                    organization: RING,
                    secret: true,
                    loyalty: 80,
                })
                .unwrap();
        }
    }
    let regime = scenario.config.regime.as_mut().unwrap();
    let table = regime.allegiance.as_mut().unwrap();
    table.suspicion = 1;
    table.moves = None;
    table.breakaway = None;
    table.takeover = None;
    table.own.clear();
    table.recovers = None;
    table.gain.as_mut().unwrap().told = 100;
    table.controlled = Some(Controlled {
        police,
        ..Controlled::default()
    });
    scenario
}

fn run(scenario: Scenario) -> Runtime {
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(TICKS).unwrap();
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    assert_eq!(loaded.shields(), runtime.shields());
    assert_eq!(doers::unaccounted(&runtime), Vec::<String>::new());
    runtime
}

/// What the court did about protection money, of one kind of act.
fn tried(runtime: &Runtime, act: &str) -> Vec<Value> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_offences")
        .flat_map(|event| {
            let rows = event.inputs["prosecuted"].as_array().cloned();
            rows.unwrap_or_default()
        })
        .filter(|row| row["kind"] == "extortion" && row["act"] == act)
        .collect()
}

fn relieves() -> BentPolice {
    BentPolice {
        relieves: vec!["extortion".into()],
        hides: false,
    }
}

const HIDES: BentPolice = BentPolice {
    relieves: vec![],
    hides: true,
};

/// How loyal those beside `person` take them to be, at the least.
fn seen(runtime: &Runtime, person: PersonId) -> u8 {
    (1..=24)
        .map(PersonId)
        .filter(|observer| *observer != person)
        .map(|observer| runtime.world().seen_loyalty(observer, person))
        .min()
        .unwrap()
}

#[test]
fn an_honest_police_brings_them_in() {
    for police in [None, Some(relieves()), Some(HIDES)] {
        let runtime = run(opening(police, true));
        assert!(!tried(&runtime, "opened").is_empty());
        assert!(!tried(&runtime, "detained").is_empty());
        assert!(tried(&runtime, "relieved").is_empty());
        assert!(tried(&runtime, "hidden").is_empty());
        assert!(runtime.shields().is_empty());
    }
    // Controlled with nothing declared, the same.
    let runtime = run(opening(None, false));
    assert!(!tried(&runtime, "detained").is_empty());
    assert!(runtime.shields().is_empty());
}

#[test]
fn a_minor_fault_of_the_controllers_own_never_reaches_the_court() {
    let runtime = run(opening(Some(relieves()), false));
    let rows = tried(&runtime, "relieved");
    assert!(!rows.is_empty());
    assert!(tried(&runtime, "opened").is_empty());
    assert!(runtime.world().justice().cases.is_empty());
    // Once for each fault, by somebody of the court who is the ring's.
    let mut cases: Vec<&Value> = rows.iter().map(|row| &row["case"]).collect();
    cases.sort_by_key(|case| case.to_string());
    cases.dedup();
    assert_eq!(cases.len(), rows.len());
    for row in &rows {
        assert_eq!((&row["for"], &row["court"]), (&json!(RING), &json!(COURT)));
        let by: PersonId = serde_json::from_value(row["by"].clone()).unwrap();
        assert!(HOLDERS.contains(&by));
        let shield = &runtime.shields()[row["case"].as_str().unwrap()];
        assert_eq!((shield.by, shield.side), (by, RING));
        assert_eq!(
            shield.relieved.map(|at| json!(at)),
            Some(row["tick"].clone())
        );
        assert!(seen(&runtime, by) < 100);
    }
}

#[test]
fn whoever_of_the_controllers_own_is_found_guilty_is_not_taken() {
    let runtime = run(opening(Some(HIDES), false));
    let convicted = tried(&runtime, "convicted");
    assert!(!convicted.is_empty());
    assert!(tried(&runtime, "detained").is_empty());
    let rows = tried(&runtime, "hidden");
    assert_eq!(rows.len(), convicted.len());
    for (row, sentence) in rows.iter().zip(&convicted) {
        assert_eq!(row["case"], sentence["case"]);
        assert_eq!(row["tick"], sentence["tick"]);
        assert_eq!(row["for"], json!(RING));
        let by: PersonId = serde_json::from_value(row["by"].clone()).unwrap();
        assert!(HOLDERS.contains(&by));
        assert!(seen(&runtime, by) < 100);
        let person: PersonId = serde_json::from_value(row["offender"].clone()).unwrap();
        assert!(!matches!(
            runtime.world().people()[&person].legal_status,
            fde_core::people::LegalStatus::Detained { .. }
        ));
    }
}

#[test]
fn a_table_that_does_nothing_or_names_no_fault_is_refused() {
    for wrong in [
        BentPolice {
            relieves: vec![],
            hides: false,
        },
        BentPolice {
            relieves: vec!["stealing_apples".into()],
            hides: false,
        },
    ] {
        assert_eq!(
            Runtime::new(opening(Some(wrong), false)).err(),
            Some(RuntimeError::InvalidConfig)
        );
    }
    let table = serde_json::to_value(Controlled::default()).unwrap();
    assert!(table.get("police").is_none());
}
