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
    const FALLEN: u64 = 5;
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
