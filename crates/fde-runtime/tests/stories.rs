//! Worlds built around one dynamic of the trust rules (user, 2026-12-16).
//! Each starts from the same opening for every seed but for what people
//! make of each other; how it ends is the run's.
use fde_runtime::{LaboratoryKind, LaboratoryOptions, Runtime, RuntimeError, Scenario};
use fde_types::{OrganizationId, PersonId};
use serde_json::{Value, json};

mod doers;
use doers::unaccounted;

const TICKS: u32 = 96;

fn build(kind: LaboratoryKind, seed: u64, population: usize) -> Result<Scenario, RuntimeError> {
    Scenario::laboratory_of_kind(
        kind,
        seed,
        LaboratoryOptions {
            population,
            household_size: 0,
        },
        None,
    )
}

fn played(kind: LaboratoryKind, seed: u64) -> Runtime {
    let mut runtime = Runtime::new(build(kind, seed, 20).unwrap()).unwrap();
    runtime.step_n(TICKS).unwrap();
    runtime
}

/// What the trust rules recorded, in order.
fn acts(runtime: &Runtime) -> Vec<Value> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_allegiance")
        .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
        .collect()
}

fn of(acts: &[Value], act: &str, organization: OrganizationId) -> Vec<Value> {
    acts.iter()
        .filter(|row| row["act"] == act)
        .filter(|row| {
            row["organization"] == json!(organization) || row["main"] == json!(organization)
        })
        .cloned()
        .collect()
}

/// Whoever sits in the first office of an organization.
fn leads(runtime: &Runtime, organization: OrganizationId) -> Option<PersonId> {
    runtime.world().institutions().organizations[&organization].offices[0]
        .titular
        .iter()
        .find(|seat| seat.end.is_none())
        .map(|seat| seat.person)
}

mod two_voices {
    use super::*;

    const KIND: LaboratoryKind = LaboratoryKind::DailyLifeTwoVoices;
    const BAND: OrganizationId = OrganizationId(4);
    const RIDERS: OrganizationId = OrganizationId(5);
    const LEADER: PersonId = PersonId(5);
    const BOLD: PersonId = PersonId(6);
    const GREEDY: PersonId = PersonId(7);
    /// The band still follows him; his two lieutenants put him out
    /// together; one of them does, with members of his own.
    const KEPT: u64 = 16;
    const FALLEN: u64 = 8;
    const BETRAYED: u64 = 22;

    /// A band on the run whose leader hears two lieutenants of opposite
    /// character, and the riders who hunt it.
    #[test]
    fn the_world_declares_its_people_and_says_so() {
        let scenario = build(KIND, KEPT, 20).unwrap();
        let organizations = &scenario.world.institutions().organizations;
        assert_eq!(organizations.len(), 5);
        let holders: Vec<PersonId> = organizations[&BAND]
            .offices
            .iter()
            .map(|office| office.titular[0].person)
            .collect();
        assert_eq!(holders, [LEADER, BOLD, GREEDY]);
        assert_eq!(organizations[&BAND].relations[0].target, RIDERS);
        let people = scenario.world.people();
        assert!(people[&BOLD].traits.opportunism < 0 && people[&BOLD].traits.risk_aversion < 0);
        assert!(people[&GREEDY].traits.opportunism > 0 && people[&GREEDY].traits.risk_aversion > 0);
        let regime = scenario.config.regime.as_ref().unwrap();
        let rule = regime.allegiance.as_ref().unwrap();
        assert!(
            rule.seats.is_some()
                && rule.credit.is_some()
                && rule.extract.is_some()
                && rule.gain.is_some()
                && rule.ear.is_some()
                && rule.clique.is_some()
        );
        // He listens to one or the other from the start.
        let least = i16::from(rule.ear.unwrap().trust);
        for lieutenant in [BOLD, GREEDY] {
            assert!(scenario.world.regard(LEADER, lieutenant).trust >= least);
        }
        for word in ["band", "lieutenant", "protection", "riders"] {
            assert!(
                scenario.assumptions.iter().any(|line| line.contains(word)),
                "the assumptions do not say {word}"
            );
        }
        // Too few people for its cast, refused rather than cut down.
        assert_eq!(build(KIND, KEPT, 15), Err(RuntimeError::InvalidScenario));
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.reset_laboratory(KEPT, 16).unwrap();
        assert_eq!(runtime.scenario().laboratory_kind, KIND);
        // What people make of each other comes from the seed.
        let opening = |seed| {
            let scenario = build(KIND, seed, 20).unwrap();
            [BOLD, GREEDY].map(|person| scenario.world.regard(LEADER, person).trust)
        };
        assert!((1..20).any(|seed| opening(seed) != opening(seed + 1)));
    }

    /// The same opening ends either way. Each of the three runs by itself,
    /// so that they run beside each other.
    #[test]
    fn the_band_follows_him() {
        ends(KEPT, true, false);
    }

    #[test]
    fn his_two_lieutenants_put_him_out_together() {
        ends(FALLEN, false, false);
    }

    #[test]
    fn a_lieutenant_with_members_behind_them_puts_him_out() {
        ends(BETRAYED, false, true);
    }

    fn ends(seed: u64, kept: bool, backed: bool) {
        let runtime = played(KIND, seed);
        let acts = acts(&runtime);
        assert_eq!(leads(&runtime, BAND) == Some(LEADER), kept);
        let fallen: Vec<Value> = of(&acts, "leader_deposed", BAND)
            .into_iter()
            .filter(|row| row["person"] == json!(LEADER))
            .collect();
        assert_eq!(fallen.len(), usize::from(!kept), "{fallen:?}");
        assert_eq!(fallen.iter().any(|row| row["backed_by"].is_array()), backed);
        // Both were heard, and he answered for what he did.
        for voice in [BOLD, GREEDY] {
            assert!(
                acts.iter().any(|row| row["swayed_by"] == json!(voice)),
                "{voice:?} was never heard"
            );
        }
        assert!(!of(&acts, "leader_answers", BAND).is_empty());
        let wrong = unaccounted(&runtime);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    }

    /// Not a check: how each seed ends, for tuning.
    /// `FDE_TUNE_SEEDS=1,2,3 cargo test --test stories -- --ignored --nocapture tune_`
    #[test]
    #[ignore = "prints how each seed ends; for tuning"]
    fn tune_two_voices() {
        let seeds = std::env::var("FDE_TUNE_SEEDS").unwrap_or_else(|_| "1,2,3,4,5,6,7,8".into());
        for seed in seeds.split(',').map(|seed| seed.parse::<u64>().unwrap()) {
            let runtime = played(KIND, seed);
            let acts = acts(&runtime);
            let mut seen = std::collections::BTreeMap::<String, usize>::new();
            for row in &acts {
                let by = row["swayed_by"].as_u64().map(|id| format!(" by {id}"));
                let name = format!("{}{}", row["act"].as_str().unwrap(), by.unwrap_or_default());
                *seen.entry(name).or_default() += 1;
            }
            println!("SEED {seed}: leads {:?}; {seen:?}", leads(&runtime, BAND));
            for row in of(&acts, "leader_deposed", BAND) {
                println!("  {row}");
            }
            if std::env::var_os("FDE_TUNE_ALL").is_some() {
                for row in &acts {
                    println!("  {row}");
                }
            }
        }
    }
}

mod one_at_the_table {
    use super::*;

    const KIND: LaboratoryKind = LaboratoryKind::DailyLifeOneAtTheTable;
    const FAMILY: OrganizationId = OrganizationId(4);
    const RING: OrganizationId = OrganizationId(5);
    const LEADER: PersonId = PersonId(5);
    const TABLE: [PersonId; 3] = [PersonId(6), PersonId(7), PersonId(8)];
    /// He finds them; he accuses an innocent and is put out; they are never
    /// found while the run lasts.
    const FOUND: u64 = 35;
    const WRONGED: u64 = 12;
    const HIDDEN: u64 = 8;

    /// The one at the table who is secretly the ring's as the world opens.
    fn traitor(seed: u64) -> PersonId {
        let scenario = build(KIND, seed, 20).unwrap();
        let of: Vec<PersonId> = TABLE
            .into_iter()
            .filter(|person| {
                scenario
                    .world
                    .affiliation(*person, RING)
                    .is_some_and(|row| row.secret)
            })
            .collect();
        assert_eq!(of.len(), 1);
        of[0]
    }

    /// A leader all trust, and one at his table who is the rival's.
    #[test]
    fn the_world_declares_its_people_and_says_so() {
        let scenario = build(KIND, FOUND, 20).unwrap();
        let organizations = &scenario.world.institutions().organizations;
        let holders: Vec<PersonId> = organizations[&FAMILY]
            .offices
            .iter()
            .map(|office| office.titular[0].person)
            .collect();
        assert_eq!(holders, [LEADER, TABLE[0], TABLE[1], TABLE[2]]);
        for person in 6..=12 {
            assert!(scenario.world.regard(PersonId(person), LEADER).trust >= 70);
        }
        // Nothing of it shows as the world opens.
        for person in TABLE {
            assert_eq!(scenario.world.seen_loyalty(LEADER, person), 100);
        }
        let rule = scenario.config.regime.as_ref().unwrap();
        let rule = rule.allegiance.as_ref().unwrap();
        assert!(rule.inquiry.is_some() && rule.seats.is_some() && rule.extract.is_some());
        for word in ["family", "table", "accuses", "innocent"] {
            assert!(
                scenario.assumptions.iter().any(|line| line.contains(word)),
                "the assumptions do not say {word}"
            );
        }
        assert_eq!(build(KIND, FOUND, 15), Err(RuntimeError::InvalidScenario));
        // Each of the three may be the one.
        let who: std::collections::BTreeSet<PersonId> = (1..=12).map(traitor).collect();
        assert_eq!(who.into_iter().collect::<Vec<_>>(), TABLE);
    }

    #[test]
    fn he_finds_the_one_who_betrays_him() {
        let (runtime, acts) = told(FOUND);
        let traitor = traitor(FOUND);
        let accused = of(&acts, "accused", FAMILY);
        assert!(
            accused
                .iter()
                .any(|row| row["person"] == json!(traitor) && row["proven"] == true)
        );
        assert_ne!(
            runtime.world().people()[&traitor].relations.membership,
            Some(FAMILY)
        );
        assert_eq!(leads(&runtime, FAMILY), Some(LEADER));
    }

    #[test]
    fn he_accuses_an_innocent_and_is_put_out() {
        let (runtime, acts) = told(WRONGED);
        let wronged = of(&acts, "accused", FAMILY)
            .into_iter()
            .find(|row| row["proven"] == false && row["person"] != json!(traitor(WRONGED)))
            .expect("an innocent accused");
        let fallen = of(&acts, "leader_deposed", FAMILY);
        assert_eq!(fallen[0]["person"], json!(LEADER));
        let people = fallen[0]["people"].as_array().unwrap();
        assert!(people.contains(&wronged["person"]));
        assert_ne!(leads(&runtime, FAMILY), Some(LEADER));
    }

    #[test]
    fn the_one_who_betrays_him_stays_hidden() {
        let (runtime, acts) = told(HIDDEN);
        let traitor = traitor(HIDDEN);
        assert!(!of(&acts, "order_betrayed", FAMILY).is_empty());
        assert!(!of(&acts, "tested", FAMILY).is_empty());
        assert!(
            runtime
                .world()
                .affiliation(traitor, RING)
                .is_some_and(|row| row.secret)
        );
    }

    fn told(seed: u64) -> (Runtime, Vec<Value>) {
        let runtime = played(KIND, seed);
        let wrong = unaccounted(&runtime);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        let acts = acts(&runtime);
        (runtime, acts)
    }

    /// Not a check: how each seed ends, for tuning.
    #[test]
    #[ignore = "prints how each seed ends; for tuning"]
    fn tune_one_at_the_table() {
        let seeds = std::env::var("FDE_TUNE_SEEDS").unwrap_or_else(|_| "1,2,3,4,5,6,7,8".into());
        for seed in seeds.split(',').map(|seed| seed.parse::<u64>().unwrap()) {
            let runtime = played(KIND, seed);
            print!(
                "SEED {seed}: leads {:?}, traitor {:?};",
                leads(&runtime, FAMILY).map(|person| person.0),
                traitor(seed).0
            );
            for row in acts(&runtime) {
                let act = row["act"].as_str().unwrap();
                if std::env::var_os("FDE_TUNE_ALL").is_some() {
                    print!("\n  {row}");
                } else if [
                    "planted",
                    "order_betrayed",
                    "extracted",
                    "extraction_failed",
                    "reported",
                    "tested",
                    "cleared",
                    "accused",
                    "leader_deposed",
                    "mark_killed",
                ]
                .contains(&act)
                {
                    print!(
                        " {}:{act}:{}{}",
                        row["tick"],
                        row["person"],
                        if row["proven"] == false { "!" } else { "" }
                    );
                }
            }
            println!();
        }
    }
}
