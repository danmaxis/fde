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

/// The court does what the world says of it: whoever beat or killed somebody
/// is tried for it and held.
fn the_court_answers(runtime: &Runtime, acts: &[Value]) {
    let tried: Vec<Value> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_offences")
        .flat_map(|event| {
            let rows = event.inputs["prosecuted"].as_array().cloned();
            rows.unwrap_or_default()
        })
        .collect();
    for row in acts
        .iter()
        .filter(|row| {
            ["beaten", "retaliated", "mark_killed"]
                .iter()
                .any(|act| row["act"] == *act)
        })
        // In time for the case to be heard before the end.
        .filter(|row| row["tick"].as_u64().unwrap() + 32 <= u64::from(TICKS))
    {
        assert!(
            tried.iter().any(|entry| {
                entry["act"] == "detained"
                    && entry["offender"] == row["by"]
                    && entry["tick"].as_u64() > row["tick"].as_u64()
            }),
            "nobody is held for {row}: {tried:?}"
        );
    }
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
    const FALLEN: u64 = 21;
    const BETRAYED: u64 = 3;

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
        the_court_answers(&runtime, &acts);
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
        the_court_answers(&runtime, &acts(&runtime));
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

mod factions {
    use super::*;

    const KIND: LaboratoryKind = LaboratoryKind::DailyLifeFactions;
    const MARKET: OrganizationId = OrganizationId(2);
    const COURT: OrganizationId = OrganizationId(3);
    const FIRM: OrganizationId = OrganizationId(4);
    const RING: OrganizationId = OrganizationId(5);
    const GENERATOR: OrganizationId = OrganizationId(1);
    /// Two of the generator's crew, who feel little for it.
    const CREW: [u64; 2] = [25, 26];
    const INSIDERS: [(OrganizationId, PersonId); 3] = [
        (MARKET, PersonId(9)),
        (COURT, PersonId(13)),
        (FIRM, PersonId(20)),
    ];
    /// By then each of the seeds below has shown the whole chain.
    const CHAIN_TICKS: u32 = 120;

    #[test]
    fn the_world_declares_its_people_and_says_so() {
        let scenario = build(KIND, 9, 27).unwrap();
        let organizations = &scenario.world.institutions().organizations;
        assert_eq!(organizations.len(), 5);
        for (organization, insider) in INSIDERS {
            let inside = scenario.world.affiliation(insider, RING).unwrap();
            assert!(inside.secret && inside.loyalty > scenario.world.loyalty(insider, None));
            assert_eq!(
                scenario.world.people()[&insider].relations.membership,
                Some(organization)
            );
            // Somebody else decides there, and a seat stands empty.
            let offices = &organizations[&organization].offices;
            assert!(offices.iter().any(|office| office.titular.is_empty()));
            assert!(
                offices
                    .iter()
                    .flat_map(|office| &office.titular)
                    .all(|seat| seat.person != insider)
            );
        }
        let rule = scenario.config.regime.as_ref().unwrap();
        assert_eq!(rule.investigators.len(), 1);
        let rule = rule.allegiance.as_ref().unwrap();
        assert!(
            rule.breakaway.is_some_and(|rule| rule.remerge.is_some())
                && rule.takeover.is_some()
                && rule.controlled.is_some()
                && rule.gain.is_some()
        );
        // What a controlled organization does for the ring is all declared.
        let controlled = rule.controlled.as_ref().unwrap();
        assert!(controlled.favours.is_some_and(|rule| rule.hires));
        assert!(controlled.police.as_ref().is_some_and(|rule| rule.hides));
        // The generator's crew may only group within it, and feels little
        // for it, with nobody of its office where they live.
        assert!(rule.breakaway.is_some_and(|rule| rule.inner.is_some()));
        let generator = &organizations[&GENERATOR];
        assert_eq!(
            generator.lifecycle_mode,
            fde_core::institutions::LifecycleMode::InternalOnly
        );
        for person in CREW.map(PersonId) {
            assert_eq!(
                scenario.world.people()[&person].relations.membership,
                Some(GENERATOR)
            );
            assert!(scenario.world.loyalty(person, None) <= 40);
        }
        for word in [
            "ring",
            "secretly",
            "outpost",
            "owes",
            "investigate",
            "crew",
            "favours",
            "hides",
        ] {
            assert!(
                scenario.assumptions.iter().any(|line| line.contains(word)),
                "the assumptions do not say {word}"
            );
        }
        assert_eq!(build(KIND, 9, 26), Err(RuntimeError::InvalidScenario));
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.reset_laboratory(9, 27).unwrap();
        assert_eq!(runtime.scenario().laboratory_kind, KIND);
    }

    /// Each seed shows every step by which an organization is lost and won
    /// back. Each runs by itself, so that they run beside each other.
    #[test]
    fn the_whole_chain_shows_in_one_run() {
        chain(11);
    }

    #[test]
    fn the_whole_chain_shows_in_a_second_run() {
        chain(14);
    }

    #[test]
    fn the_whole_chain_shows_in_a_third_run() {
        chain(39);
    }

    fn chain(seed: u64) {
        let mut runtime = Runtime::new(build(KIND, seed, 27).unwrap()).unwrap();
        runtime.step_n(CHAIN_TICKS).unwrap();
        let acts = acts(&runtime);
        let first = |act: &str, organization: OrganizationId| -> Value {
            let rows = of(&acts, act, organization);
            assert!(
                !rows.is_empty(),
                "seed {seed}: no {act} in {organization:?}"
            );
            rows[0].clone()
        };
        let at = |row: &Value| row["tick"].as_u64().unwrap();
        // Somebody of the ring's is put into an empty seat of each.
        for (organization, insider) in INSIDERS {
            let seat = first("office_captured", organization);
            assert_eq!(
                (&seat["person"], &seat["for"]),
                (&json!(insider), &json!(RING))
            );
        }
        // Another is won over, and the rest of the seats are taken by force.
        assert!(acts.iter().any(|row| row["act"] == "recruited"));
        for organization in [MARKET, COURT] {
            let coup = first("coup_succeeded", organization);
            assert!(coup["seated"].as_array().unwrap().len() >= 2);
            // What is the ring's works for it.
            assert!(at(&first("relation_bent", organization)) >= at(&coup));
        }
        assert!(at(&first("leaked", MARKET)) >= at(&first("coup_succeeded", MARKET)));
        // The firm ends inside the ring in the open.
        assert_eq!(first("merged_openly", FIRM)["into"], json!(RING));
        assert!(runtime.world().institutions().organizations[&FIRM].dissolved);
        // Those far from the market leave it for want of word, and it wins
        // them back.
        let left = acts
            .iter()
            .find(|row| row["act"] == "broke_away" && row["origin"] == json!(MARKET))
            .expect("nobody left the market");
        let back = first(
            "merged_back",
            serde_json::from_value(left["organization"].clone()).unwrap(),
        );
        assert_eq!(back["origin"], json!(MARKET));
        assert!(at(&back) >= at(left) + 24);
        // Loyalty moves for every reason the world has.
        for cause in ["away", "unpaid", "promoted", "passed_over"] {
            assert!(
                acts.iter()
                    .any(|row| row["act"] == "loyalty_moved" && row["cause"] == cause),
                "seed {seed}: nobody is moved by {cause}"
            );
        }
        // The ring's court is slow and lenient with the ring's own.
        for act in ["record_held", "sentence_bent", "convicted"] {
            assert!(
                runtime
                    .events()
                    .iter()
                    .filter(|event| event.kind == "regime_offences")
                    .flat_map(|event| event.inputs["prosecuted"].as_array().into_iter().flatten())
                    .any(|row| row["kind"] == "extortion" && row["act"] == act),
                "seed {seed}: no {act}"
            );
        }
        assert!(!of(&acts, "suspicion_faded", MARKET).is_empty());
        // Once the court is the ring's, nobody takes the ring's own.
        assert!(
            runtime
                .events()
                .iter()
                .filter(|event| event.kind == "regime_offences")
                .flat_map(|event| event.inputs["prosecuted"].as_array().into_iter().flatten())
                .any(|row| row["act"] == "hidden" && row["for"] == json!(RING)),
            "seed {seed}: nobody is hidden"
        );
        // The market under the ring gives its work to the ring's first.
        let favour = first("favoured", MARKET);
        assert_eq!(
            (&favour["what"], &favour["for"]),
            (&json!("hire"), &json!(RING))
        );
        // The generator's crew may found nothing: they form a group within
        // it, with a hidden side.
        let group = acts
            .iter()
            .find(|row| row["act"] == "inner_group_formed" && row["origin"] == json!(GENERATOR))
            .unwrap_or_else(|| panic!("seed {seed}: no group within the generator"));
        let hidden: OrganizationId = serde_json::from_value(group["organization"].clone()).unwrap();
        assert_eq!(runtime.world().bound_to(hidden), Some(GENERATOR));
        let wrong = unaccounted(&runtime);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    }

    /// Not a check: which seeds show the whole chain, one line for each.
    #[test]
    #[ignore = "prints which seeds show the whole chain; for choosing them"]
    fn sweep_factions() {
        let seeds = std::env::var("FDE_TUNE_SEEDS").unwrap_or_else(|_| "1,2,3,4,5,6,7,8".into());
        for seed in seeds.split(',').map(|seed| seed.parse::<u64>().unwrap()) {
            match std::panic::catch_unwind(|| chain(seed)) {
                Ok(()) => println!("MISSING {seed}: 0 []"),
                Err(why) => {
                    let why = why
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| why.downcast_ref::<&str>().map(|text| text.to_string()))
                        .unwrap_or_default();
                    println!("MISSING {seed}: 1 [{}]", why.replace('\n', " "));
                }
            }
        }
    }

    /// Not a check: what each seed shows, for tuning.
    #[test]
    #[ignore = "prints what each seed shows; for tuning"]
    fn tune_factions() {
        let seeds = std::env::var("FDE_TUNE_SEEDS").unwrap_or_else(|_| "1,2,3,4,5,6,7,8".into());
        for seed in seeds.split(',').map(|seed| seed.parse::<u64>().unwrap()) {
            let mut runtime = Runtime::new(build(KIND, seed, 27).unwrap()).unwrap();
            runtime.step_n(160).unwrap();
            let mut seen = std::collections::BTreeMap::<String, Vec<u64>>::new();
            for row in acts(&runtime) {
                let cause = row["cause"].as_str().unwrap_or_default();
                let name = format!(
                    "{} {cause} {}",
                    row["act"].as_str().unwrap(),
                    row["organization"]
                );
                seen.entry(name)
                    .or_default()
                    .push(row["tick"].as_u64().unwrap());
            }
            println!("SEED {seed}");
            for (name, ticks) in seen {
                println!(
                    "  {name}: {} {:?}",
                    ticks.len(),
                    &ticks[..ticks.len().min(6)]
                );
            }
            for line in unaccounted(&runtime) {
                println!("  WRONG {line}");
            }
            let mut other = std::collections::BTreeMap::<String, Vec<u64>>::new();
            for event in runtime.events() {
                for key in ["prosecuted", "acts", "steps"] {
                    if event.kind == "regime_allegiance" {
                        continue;
                    }
                    for row in event.inputs[key].as_array().into_iter().flatten() {
                        let name = format!(
                            "{} {} {} {}",
                            event.kind, row["kind"], row["act"], row["reason"]
                        );
                        other
                            .entry(name)
                            .or_default()
                            .push(row["tick"].as_u64().unwrap_or(0));
                    }
                }
            }
            let late = runtime
                .world()
                .obligations()
                .iter()
                .filter(|o| {
                    o.terms.due_at.get() + 1 < 160 && format!("{:?}", o.status) != "Settled"
                })
                .count();
            let held: Vec<String> = runtime
                .events()
                .iter()
                .filter(|e| e.inputs["employer"] == "market" && e.kind == "regime_allowance")
                .map(|e| format!("{}/{}", e.inputs["available"], e.inputs["owed"]))
                .collect();
            println!("  court holds/owes {held:?}");
            println!(
                "  owed {} open past due {late}",
                runtime.world().obligations().len()
            );
            for (name, ticks) in other {
                println!(
                    "  ~ {name}: {} {:?}",
                    ticks.len(),
                    &ticks[..ticks.len().min(6)]
                );
            }
            if std::env::var_os("FDE_TUNE_ALL").is_some() {
                for row in acts(&runtime) {
                    println!("  {row}");
                }
                for event in runtime
                    .events()
                    .iter()
                    .filter(|e| e.kind == "regime_offences")
                {
                    println!("  EV {}", event.inputs);
                }
                for case in runtime.world().justice().cases.values().take(3) {
                    println!("  CASE {case:?}");
                }
            }
        }
    }
}

mod for_gain {
    use super::*;

    const KIND: LaboratoryKind = LaboratoryKind::DailyLifeForGain;
    const CREW: OrganizationId = OrganizationId(4);
    const LOT: OrganizationId = OrganizationId(5);
    const LEADER: PersonId = PersonId(5);
    /// He is kept; put out with no money coming in; put out for those the
    /// court took.
    const KEPT: u64 = 1;
    const DRY: u64 = 15;
    const BROKEN: u64 = 13;

    fn gain(scenario: &mut Scenario) -> &mut fde_runtime::Gain {
        let regime = scenario.config.regime.as_mut().unwrap();
        regime.allegiance.as_mut().unwrap().gain.as_mut().unwrap()
    }

    /// The world of `seed` after `change`, run to the end.
    fn run(seed: u64, change: impl FnOnce(&mut Scenario)) -> (Runtime, Vec<Value>) {
        let mut scenario = build(KIND, seed, 20).unwrap();
        // Changed by hand, it is no longer the laboratory its seed makes.
        scenario.laboratory = false;
        scenario.laboratory_kind = LaboratoryKind::Standard;
        scenario.laboratory_space = None;
        change(&mut scenario);
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(TICKS).unwrap();
        let acts = acts(&runtime);
        (runtime, acts)
    }

    /// What the court did about protection money.
    fn trials(runtime: &Runtime, act: &str) -> Vec<Value> {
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

    #[test]
    fn the_world_declares_its_people_and_says_so() {
        let scenario = build(KIND, 1, 20).unwrap();
        let organizations = &scenario.world.institutions().organizations;
        assert_eq!(organizations.len(), 5);
        assert_eq!(organizations[&CREW].offices[0].titular[0].person, LEADER);
        assert_eq!(organizations[&CREW].relations[0].target, LOT);
        // As many on one side as on the other: money makes the difference.
        let count = |id| organizations[&id].members.len();
        assert_eq!(count(CREW), count(LOT));
        assert!(scenario.world.people()[&LEADER].traits.opportunism > 0);
        for word in ["crew", "protection", "court", "stronger"] {
            assert!(
                scenario.assumptions.iter().any(|line| line.contains(word)),
                "the assumptions do not say {word}"
            );
        }
        assert_eq!(build(KIND, 1, 16), Err(RuntimeError::InvalidScenario));
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.reset_laboratory(1, 17).unwrap();
        assert_eq!(runtime.scenario().laboratory_kind, KIND);
    }

    /// Somebody who was squeezed tells, whoever asked is tried and held,
    /// another asks in their place, and the crew holds it against him.
    /// Where nobody tells, nobody is tried.
    #[test]
    fn whoever_is_squeezed_tells_and_whoever_asked_is_held() {
        let (silent, quiet) = run(1, |scenario| {
            gain(scenario).told = 0;
        });
        assert!(!of(&quiet, "protection_taken", CREW).is_empty());
        assert!(of(&quiet, "protection_reported", CREW).is_empty());
        assert!(trials(&silent, "opened").is_empty());

        let (runtime, acts) = run(1, |scenario| {
            gain(scenario).told = 100;
            // So little that he still leads when another has to ask.
            gain(scenario).convicted = 1;
        });
        let taken = of(&acts, "protection_taken", CREW);
        let told = of(&acts, "protection_reported", CREW);
        let first = &told[0];
        assert_eq!(first["tick"], taken[0]["tick"]);
        assert_eq!(first["person"], taken[0]["by"]);
        assert!(
            taken[0]["people"]
                .as_array()
                .unwrap()
                .contains(&first["by"])
        );
        let held = trials(&runtime, "detained");
        assert_eq!(held[0]["offender"], taken[0]["by"]);
        // Nobody held asks for it; somebody else does in their place.
        let freed = trials(&runtime, "released");
        let mut in_place = 0;
        for row in &taken {
            let asked = row["tick"].as_u64();
            for term in held.iter().filter(|term| term["tick"].as_u64() <= asked) {
                let over = freed
                    .iter()
                    .find(|free| free["case"] == term["case"])
                    .and_then(|free| free["tick"].as_u64());
                if over.is_none_or(|over| asked < Some(over)) {
                    assert_ne!(row["by"], term["offender"], "asked while held: {row}");
                    in_place += 1;
                }
            }
        }
        assert!(in_place > 0);
        let cost = of(&acts, "leader_answers", CREW)
            .into_iter()
            .find(|row| row["cause"] == "convicted")
            .expect("he answers for whoever was held");
        assert!(cost["change"].as_i64().unwrap() < 0);
        assert_eq!(cost["over"], taken[0]["by"]);
        let wrong = unaccounted(&runtime);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    }

    /// He brings money in and is trusted more than at the start; nobody is
    /// sent, struck or hurt for him. The same crew under somebody who
    /// attacks puts them out.
    #[test]
    fn he_is_kept_for_what_he_brings_in_and_one_who_attacks_is_not() {
        let (trade, acts) = ends(KEPT, None);
        for act in ["planted", "retaliated", "marked"] {
            assert!(of(&acts, act, CREW).is_empty(), "{act}");
        }
        // A beating is on record as of whoever gave it.
        let beaten = |acts: &[Value]| {
            acts.iter()
                .filter(|row| row["act"] == "beaten")
                .filter(|row| (5..=9).any(|id| row["person"] == json!(id)))
                .count()
        };
        assert_eq!(beaten(&acts), 0);
        let opening = build(KIND, KEPT, 20).unwrap();
        let trust = |world: &fde_runtime::World| -> i16 {
            let crew = [6, 7, 8, 9].map(PersonId);
            crew.iter().map(|id| world.regard(*id, LEADER).trust).sum()
        };
        assert!(trust(trade.world()) > trust(&opening.world));
        let causes: Vec<Value> = of(&acts, "leader_answers", CREW)
            .into_iter()
            .map(|row| row["cause"].clone())
            .collect();
        for cause in ["earned", "dominant"] {
            assert!(causes.contains(&json!(cause)), "{cause}");
        }
        let (war, acts) = run(KEPT, strike);
        assert!(of(&acts, "protection_taken", CREW).is_empty());
        assert!(!of(&acts, "planted", CREW).is_empty());
        assert!(beaten(&acts) > 0);
        assert_eq!(
            of(&acts, "leader_deposed", CREW)[0]["person"],
            json!(LEADER)
        );
        assert_ne!(leads(&war, CREW), Some(LEADER));
    }

    /// Those who belong nowhere have too little to take.
    #[test]
    fn he_is_put_out_where_no_money_comes_in() {
        let (_, acts) = ends(DRY, Some(0));
        let nothing = of(&acts, "leader_answers", CREW)
            .iter()
            .filter(|row| row["cause"] == "nothing")
            .count();
        assert!(nothing >= 3, "{nothing}");
    }

    /// Money comes in, and the court takes whoever goes for it.
    #[test]
    fn he_is_put_out_where_the_court_takes_his_people() {
        ends(BROKEN, Some(3));
    }

    /// Plays the world of `seed` to the end. He is kept, or put out with at
    /// least so many of his people found guilty before; none at all for 0.
    fn ends(seed: u64, put_out: Option<usize>) -> (Runtime, Vec<Value>) {
        let runtime = played(KIND, seed);
        let acts = acts(&runtime);
        let fallen = of(&acts, "leader_deposed", CREW);
        assert_eq!(leads(&runtime, CREW) == Some(LEADER), put_out.is_none());
        if let Some(least) = put_out {
            assert_eq!(fallen[0]["person"], json!(LEADER));
            let fell = fallen[0]["tick"].as_u64().unwrap();
            let guilty = of(&acts, "leader_answers", CREW)
                .iter()
                .filter(|row| row["cause"] == "convicted" && row["tick"].as_u64() <= Some(fell))
                .count();
            assert!(guilty >= least && (least > 0 || guilty == 0), "{guilty}");
        }
        the_court_answers(&runtime, &acts);
        let wrong = unaccounted(&runtime);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        (runtime, acts)
    }

    /// Not a check: how each seed ends, for tuning.
    #[test]
    #[ignore = "prints how each seed ends; for tuning"]
    fn tune_for_gain() {
        let seeds = std::env::var("FDE_TUNE_SEEDS").unwrap_or_else(|_| "1,2,3,4,5,6,7,8".into());
        for seed in seeds.split(',').map(|seed| seed.parse::<u64>().unwrap()) {
            for striker in [false, true] {
                let (runtime, acts) = run(seed, |scenario| {
                    if striker {
                        strike(scenario);
                    }
                });
                let mut seen = std::collections::BTreeMap::<String, usize>::new();
                for row in acts.iter().filter(|row| row["organization"] == json!(CREW)) {
                    let cause = row["cause"].as_str().unwrap_or_default();
                    let name = format!("{} {cause}", row["act"].as_str().unwrap());
                    *seen.entry(name.trim().into()).or_default() += 1;
                }
                let fell: Vec<_> = of(&acts, "leader_deposed", CREW)
                    .iter()
                    .map(|row| format!("{}@{}", row["person"], row["tick"]))
                    .collect();
                println!(
                    "SEED {seed} {}: leads {:?} fell {fell:?} held {} trust {:?} {seen:?}",
                    if striker { "strikes" } else { "gain" },
                    leads(&runtime, CREW),
                    trials(&runtime, "detained").len(),
                    [6, 7, 8, 9].map(|id| runtime.world().regard(PersonId(id), LEADER).trust),
                );
            }
        }
    }

    /// The same opening under somebody who attacks.
    fn strike(scenario: &mut Scenario) {
        let mut raw = serde_json::to_value(&scenario.world).unwrap();
        let traits = &mut raw["people"][LEADER.0.to_string()]["traits"];
        traits["opportunism"] = json!(0);
        traits["risk_aversion"] = json!(-40);
        scenario.world = serde_json::from_value(raw).unwrap();
    }
}

/// Where somebody of the cast lives, as the kind says it.
#[test]
fn a_kind_says_where_its_cast_lives() {
    use fde_types::LocationId;
    let site = |kind: LaboratoryKind, person: u64| kind.home_site(PersonId(person));
    assert_eq!(
        site(LaboratoryKind::DailyLifeFactions, 6),
        Some(LocationId(3))
    );
    assert_eq!(
        site(LaboratoryKind::DailyLifeFactions, 9),
        Some(LocationId(2))
    );
    assert_eq!(
        site(LaboratoryKind::DailyLifeLendingServitude, 6),
        Some(LocationId(1))
    );
    assert_eq!(site(LaboratoryKind::DailyLife, 6), Some(LocationId(2)));
    assert_eq!(site(LaboratoryKind::DailyLife, 4), Some(LocationId(3)));
    assert_eq!(site(LaboratoryKind::Standard, 6), None);
    let scenario = build(LaboratoryKind::DailyLifeFactions, 9, 27).unwrap();
    for (person, place) in scenario.laboratory_space.unwrap().locations {
        assert_eq!(
            site(LaboratoryKind::DailyLifeFactions, person.0),
            Some(place)
        );
    }
}
