//! The court's staff investigate (A14, step 6): who takes a case, how long
//! they need by their skill, and what happens to the cases with nobody.
mod doers;

use fde_core::{
    economy::AccountId,
    justice::{CaseStage, Competency},
    world::{AffiliateInput, JoinInput, LifeChange, StatusObservation},
};
use fde_runtime::{
    Allegiance, BentJustice, Command, CommandPayload, Controlled, Employer, Investigators,
    LaboratoryKind, LaboratoryOptions, Lender, Measure, RecoveryKind, RecoveryProfile,
    RecoveryStep, RegimeConfig, Runtime, Scenario,
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const CREDITS: ResourceId = ResourceId(1);
const JUDGE: PersonId = PersonId(4);
const INQUIRY: OfficeId = OfficeId(9);
const SKILL: &str = "inquiry";

fn q(scaled: i64) -> Quantity {
    Quantity::from_scaled(scaled).unwrap()
}

struct Fixture {
    scenario: Scenario,
    market: AccountId,
    court_account: AccountId,
    court: OrganizationId,
    /// Two residents of the court's investigating office.
    staff: [PersonId; 2],
}

/// The regional world with two residents in the court, who hold its
/// investigating office with the skill levels given; room for every case.
fn fixture(levels: [u16; 2]) -> Fixture {
    let mut scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeRegional,
        1517,
        LaboratoryOptions {
            population: 10,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    let prices = scenario.config.prices.as_ref().unwrap();
    let stock = |id: &str| prices.markets.iter().find(|m| m.id == id).unwrap().stock;
    let (market, court_account) = (stock("market"), stock("court"));
    let world = &mut scenario.world;
    let court = world
        .justice()
        .authorities
        .iter()
        .find(|grant| grant.competencies.contains(&Competency::IssueOrder))
        .unwrap()
        .organization;
    let staff: Vec<PersonId> = world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id)
        .take(2)
        .collect();
    let now = world.tick();
    for person in &staff {
        let id = format!("join-court-{}", person.0);
        world
            .record_joining(JoinInput {
                input_id: id.clone(),
                subject: *person,
                organization: court,
                observed_at: now,
                source: "test".into(),
                proof: id,
                loyalty: None,
            })
            .unwrap();
    }
    let mut raw = serde_json::to_value(&*world).unwrap();
    let row = &mut raw["institutions"]["organizations"][court.0.to_string()];
    row["capacities"] = json!([["legal_staff", 16]]);
    let seat = |person: &PersonId| {
        json!({
            "end": null, "end_reason": null, "person": person, "start": now,
            "suspended": false, "temporary": false,
        })
    };
    row["offices"].as_array_mut().unwrap().push(json!({
        "acting": [], "cardinality": 2, "history": [], "id": INQUIRY,
        "name": "Investigator", "required_skills": [],
        "titular": staff.iter().map(seat).collect::<Vec<_>>(),
    }));
    let able = |actors: &mut Value| {
        for (person, level) in staff.iter().zip(levels) {
            actors[person.0.to_string()]["skills"] = json!({SKILL: level});
        }
    };
    able(&mut raw["actors"]);
    able(
        &mut raw["rules_history"]
            .as_array_mut()
            .unwrap()
            .last_mut()
            .unwrap()["actors"],
    );
    scenario.world = serde_json::from_value(raw).unwrap();
    Fixture {
        scenario,
        market,
        court_account,
        court,
        staff: [staff[0], staff[1]],
    }
}

/// Somebody of level 2 needs 8 ticks.
fn inquiry(f: &Fixture) -> Investigators {
    Investigators {
        court: f.court,
        office: INQUIRY,
        skill: SKILL.into(),
        base_level: 2,
        base_ticks: 8,
    }
}

/// The market lends to everybody and prosecutes whoever is 4 ticks late.
fn table(
    f: &Fixture,
    investigators: Vec<Investigators>,
    allegiance: Option<Allegiance>,
) -> RegimeConfig {
    RegimeConfig {
        version: 1,
        period_ticks: 4,
        employers: vec![Employer {
            id: "court".into(),
            account: f.court_account,
            resource: CREDITS,
            payroll_per_period: q(1_000),
            leader: None,
            measures: vec![Measure::DeferWages {
                max_owed: q(1_000),
                due_after_ticks: 8,
                interest: None,
                leader_gate: None,
            }],
            work_bound: None,
        }],
        tax: None,
        lenders: vec![Lender {
            id: "market-loans".into(),
            account: f.market,
            resource: CREDITS,
            loan: q(12_000),
            below: q(1_000_000),
            due_after_ticks: 8,
            interest: None,
            arrears: None,
            index: None,
            max_open: 1,
            reserve: q(0),
            recovery: Some("civil".into()),
            strain: None,
            memory: None,
        }],
        recovery: vec![RecoveryProfile {
            id: "civil".into(),
            issuer: f.court,
            executor: f.court,
            jurisdiction: "district".into(),
            employers: vec![],
            private: false,
            collector: None,
            discipline: None,
            kin: false,
            indenture: None,
            hostage_work: None,
            servitude_fixes_prices: false,
            refusals: vec![],
            substitutes: vec![],
            pursuit: None,
            flight: None,
            conduct: None,
            steps: vec![RecoveryStep {
                after_ticks: 4,
                kind: RecoveryKind::Prosecute { term_ticks: 8 },
            }],
        }],
        offences: None,
        disregard: vec![],
        allegiance,
        investigators,
    }
}

fn start(f: &Fixture, regime: RegimeConfig) -> Runtime {
    let mut scenario = f.scenario.clone();
    scenario.config.regime = Some(regime);
    Runtime::new(scenario).unwrap()
}

/// The run as it is saved and loaded, and every act with somebody to do it.
fn sound(runtime: &Runtime) {
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    assert_eq!(doers::unaccounted(runtime), Vec::<String>::new());
}

fn said(runtime: &Runtime, act: &str) -> Vec<Value> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .flat_map(|event| {
            event.inputs["prosecuted"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter(|row| row["act"] == act)
        .collect()
}

/// Case, who, from when and until when, as told.
fn taken(runtime: &Runtime) -> Vec<(String, PersonId, u64, u64)> {
    said(runtime, "investigating")
        .iter()
        .map(|row| {
            (
                row["case"].as_str().unwrap().to_string(),
                PersonId(row["by"].as_u64().unwrap()),
                row["tick"].as_u64().unwrap(),
                row["until"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn each_investigator_takes_one_case_at_a_time_and_the_skilled_are_quicker() {
    let f = fixture([4, 2]);
    let [quick, slow] = f.staff;
    let mut runtime = start(&f, table(&f, vec![inquiry(&f)], None));
    runtime.step_n(48).unwrap();
    sound(&runtime);
    let rows = taken(&runtime);
    assert!(rows.len() >= 4, "{rows:?}");
    // The quicker takes the first case, the other the next.
    assert_eq!((rows[0].1, rows[1].1), (quick, slow));
    assert_eq!(rows[0].2, rows[1].2, "both at once");
    for (case, who, from, until) in &rows {
        assert_eq!(
            until - from,
            if *who == quick { 4 } else { 8 },
            "{case} by {who:?}"
        );
        assert_ne!(
            runtime.world().justice().cases[case].subject,
            *who,
            "nobody investigates themselves"
        );
    }
    // One case at a time, and the next only when it is done.
    for who in f.staff {
        let mine: Vec<_> = rows.iter().filter(|row| row.1 == who).collect();
        assert!(
            mine.windows(2).all(|pair| pair[0].3 <= pair[1].2),
            "{mine:?}"
        );
    }
    // Brought by whoever worked on it, no sooner than their work was done.
    let done = said(&runtime, "investigated");
    assert!(!done.is_empty());
    for row in &done {
        let (_, who, _, until) = rows.iter().rfind(|taken| row["case"] == taken.0).unwrap();
        assert_eq!(row["by"], json!(who));
        assert!(row["tick"].as_u64().unwrap() >= *until);
    }
    // With nobody named, the court's unnamed staff go on as before.
    let mut before = start(&f, table(&f, vec![], None));
    before.step_n(48).unwrap();
    sound(&before);
    assert!(taken(&before).is_empty() && said(&before, "investigated").is_empty());
    assert!(before.world().justice().investigations.is_empty());
    assert!(!said(&before, "hearing").is_empty());
}

#[test]
fn a_court_investigates_as_much_as_it_has_people_able_to() {
    let working = |levels: [u16; 2]| {
        let f = fixture(levels);
        let mut runtime = start(&f, table(&f, vec![inquiry(&f)], None));
        let mut most = 0;
        for _ in 0..40 {
            runtime.step_n(1).unwrap();
            let cases = &runtime.world().justice().cases;
            most = most.max(
                cases
                    .values()
                    .filter(|case| case.stage == CaseStage::Investigating)
                    .count(),
            );
        }
        sound(&runtime);
        (most, runtime)
    };
    assert_eq!(working([2, 2]).0, 2);
    // One without the skill cannot.
    let (most, runtime) = working([0, 2]);
    assert_eq!(most, 1);
    let first = taken(&runtime);
    assert!(first.iter().all(|row| row.1 == first[0].1));
    // Nobody able, nothing investigated: the cases wait, none is lost.
    let (most, runtime) = working([0, 0]);
    assert_eq!(most, 0);
    assert!(said(&runtime, "hearing").is_empty());
    let cases = &runtime.world().justice().cases;
    assert!(!cases.is_empty());
    assert!(
        cases.values().all(|case| case.stage == CaseStage::Reported),
        "{cases:?}"
    );
    assert_eq!(runtime.world().queued_cases().len(), cases.len());
}

#[test]
fn a_case_whose_investigator_is_taken_goes_to_another() {
    let f = fixture([4, 2]);
    let [quick, slow] = f.staff;
    let mut runtime = start(&f, table(&f, vec![inquiry(&f)], None));
    while taken(&runtime).is_empty() {
        runtime.step_n(1).unwrap();
    }
    let (case, who, _, until) = taken(&runtime)[0].clone();
    assert_eq!(who, quick);
    let status = StatusObservation {
        input_id: "held".into(),
        subject: quick,
        observed_at: Tick::new(runtime.world().tick().get() + 1),
        change: LifeChange::Detained,
        source: "test".into(),
        proof: "held".into(),
    };
    let held = Command::new(
        "held",
        &runtime,
        CommandPayload::Status {
            observation: status,
        },
    );
    runtime.enqueue(held).unwrap();
    runtime.step_n(28).unwrap();
    sound(&runtime);
    let mine: Vec<_> = taken(&runtime)
        .into_iter()
        .filter(|row| row.0 == case)
        .collect();
    assert_eq!(
        mine.iter().map(|row| row.1).collect::<Vec<_>>(),
        [quick, slow],
        "{mine:?}"
    );
    // Their own time, from the beginning.
    assert_eq!(mine[1].3 - mine[1].2, 8);
    assert!(mine[1].3 > until);
    let heard = said(&runtime, "investigated")
        .into_iter()
        .find(|row| row["case"] == case.as_str())
        .unwrap();
    assert_eq!(heard["by"], json!(slow));
    assert_eq!(
        runtime.world().justice().investigations[&case]
            .iter()
            .map(|row| row.person)
            .collect::<Vec<_>>(),
        [quick, slow]
    );
}

#[test]
fn a_case_held_back_occupies_nobody_and_the_next_goes_ahead() {
    // One able investigator; the judge and the other, who cannot, are the
    // ring's in secret: most of the court's offices.
    let ring = OrganizationId(2);
    let mut f = fixture([0, 2]);
    let held_for = 12;
    let controlled = Allegiance {
        controlled: Some(Controlled {
            justice: Some(BentJustice {
                minor: vec![],
                relief_ppm: 0,
                holds: Some(held_for),
                destroys: vec![],
            }),
            ..Controlled::default()
        }),
        ..Allegiance::default()
    };
    let mut honest = start(&f, table(&f, vec![inquiry(&f)], None));
    honest.step_n(60).unwrap();
    let order = taken(&honest);
    let first = order[0].clone();
    assert!(order[1].2 >= first.3, "the one after the other");
    // Whoever is accused in the first is the ring's own; the next is the
    // first case of somebody who is not.
    let of_ring = |runtime: &Runtime, case: &str| {
        let subject = runtime.world().justice().cases[case].subject;
        runtime.world().people()[&subject].relations.membership == Some(ring)
    };
    assert!(of_ring(&honest, &first.0));
    let second = order
        .iter()
        .find(|row| {
            let subject = honest.world().justice().cases[&row.0].subject;
            !of_ring(&honest, &row.0) && subject != f.staff[0]
        })
        .unwrap()
        .clone();
    let world = &mut f.scenario.world;
    for subject in [JUDGE, f.staff[0]] {
        world
            .affiliate(AffiliateInput {
                subject,
                organization: ring,
                secret: true,
                loyalty: 90,
            })
            .unwrap();
        world.shift_loyalty(subject, None, -60).unwrap();
    }
    assert_eq!(world.controller_of(f.court), Some(ring));
    let mut bent = start(&f, table(&f, vec![inquiry(&f)], Some(controlled)));
    bent.step_n(60).unwrap();
    sound(&bent);
    let held = said(&bent, "record_held");
    assert!(held.iter().any(|row| row["case"] == first.0.as_str()));
    let rows = taken(&bent);
    let of = |case: &str| rows.iter().find(|row| row.0 == case).unwrap().clone();
    // The next takes its place at once, the one held is taken up after.
    assert_eq!(of(&second.0).2, first.2, "{rows:?}");
    let late = of(&first.0);
    assert!(late.2 >= first.2 + held_for, "{rows:?}");
    // And at the first turn somebody is free after that.
    assert!(
        rows.iter()
            .all(|row| row.2 < first.2 + held_for || row.2 >= late.2),
        "{rows:?}"
    );
}

#[test]
fn a_wrong_declaration_is_refused() {
    let f = fixture([4, 2]);
    let good = inquiry(&f);
    let accepted = |rows: Vec<Investigators>| {
        let mut scenario = f.scenario.clone();
        scenario.config.regime = Some(table(&f, rows, None));
        Runtime::new(scenario).is_ok()
    };
    assert!(accepted(vec![good.clone()]));
    for wrong in [
        Investigators {
            court: OrganizationId(99),
            ..good.clone()
        },
        Investigators {
            office: OfficeId(99),
            ..good.clone()
        },
        Investigators {
            skill: " ".into(),
            ..good.clone()
        },
        Investigators {
            base_level: 0,
            ..good.clone()
        },
        Investigators {
            base_ticks: 0,
            ..good.clone()
        },
        Investigators {
            base_ticks: 10_001,
            ..good.clone()
        },
    ] {
        assert!(!accepted(vec![wrong.clone()]), "{wrong:?}");
    }
    // One declaration for each court.
    assert!(!accepted(vec![good.clone(), good]));
    // Where none is declared, the table is written as before.
    let raw = serde_json::to_value(table(&f, vec![], None)).unwrap();
    assert!(raw.get("investigators").is_none());
}
