//! simul-tick T3: herding measured in the three modes.
//!
//! The question is whether `simul`, where everybody decides on the same
//! picture of the tick, makes everybody run to the same seller and leaves
//! supply unused while people go without. The two worlds of `scarcity.rs` are
//! measured at 30, 100 and 300 people, 24 ticks, under `sequential`,
//! `shuffled` and `simul`, for seeds 1..=16 (fewer at 300, see the report).
//!
//! Five measures, for each run:
//! 1. concentration of first choices: of the people who wanted something in
//!    a tick, the share whose first-ranked alternative was the most wanted
//!    seller (the largest share, so a tie between the two sellers is 0.50).
//!    Under `simul` this comes from the `proposal` events. The other two
//!    modes record no ranking, so there is no honest measurement of it there;
//!    the construction's first choice is known and is stated in the report.
//! 2. lost first choice: people a tick who got a later-ranked alternative,
//!    and people who got nothing.
//! 3. waste, in two senses. `waste` is supply of the tick left unused at a
//!    seller while somebody went without; in variant A1 this counts supply
//!    nobody could name, and the report says so. `waste_named` is the strict
//!    reading: supply left at a seller that at least one unserved person had
//!    named (in their proposal under `simul`, in their bindings otherwise).
//! 4. swing: people served at each seller tick by tick (lowest, highest) and
//!    how many times the pair of loads changes from one tick to the next.
//! 5. who: served ticks a person (fewest, most, spread) and the longest run
//!    of ticks a person went without.
//!
//! Variants, built from the public fields of the `Scenario`:
//! - A1 `one seller`: every person is bound to action 1 only.
//! - A2 `half and half`: the first half of the ids is bound to action 1, the
//!   second half to action 2.
//! - B `the second is far`: shops supply 70% / 20%, employers 60% / 20%, so
//!   the total is that of the base world and only its distribution changes.
//!   The recipes' capacity is private, so this variant uses the
//!   `*_with_supply` constructors of `scarcity.rs`; the two original
//!   constructors are unchanged.
//! - C (a ranking that reads last tick's seller state) cannot be built in a
//!   world without regime, planner, prices or travel: nothing a score reads
//!   depends on a seller's stock or load. See the report.
//!
//! The always-run tests at 30 people use seeds 1..=4 and pin the base worlds.
//! The `#[ignore]`d tests print the tables for every size and variant:
//! `cargo test --release -p fde-runtime --test herding_measure -- --ignored --nocapture`.

use fde_core::world::{ActionBinding, ActorBinding, World};
use fde_runtime::{
    CausalEvent, Pipeline, ReasonCode, Runtime, Scenario, two_employers, two_employers_with_supply,
    two_shops, two_shops_with_supply,
};
use fde_types::Tick;
use std::collections::{BTreeMap, BTreeSet};

const TICKS: u64 = 24;
const MODES: [Pipeline; 3] = [Pipeline::Sequential, Pipeline::Shuffled, Pipeline::Simul];
/// Seeds of the always-run tests at 30 people.
const PIN_SEEDS: u64 = 4;
/// Seeds of the tables at 30 and 100 people.
const FULL_SEEDS: u64 = 16;
/// Seeds of the tables at 300 people (the brief allows fewer there).
const LARGE_SEEDS: u64 = 4;

type Make = fn(u64, usize) -> Result<Scenario, fde_runtime::RuntimeError>;
type MakeWith = fn(u64, usize, [u64; 2]) -> Result<Scenario, fde_runtime::RuntimeError>;

struct WorldSpec {
    name: &'static str,
    make: Make,
    make_with: MakeWith,
    per_tick: fn(usize) -> [u64; 2],
    /// Supply of variant B; the total is that of the base world.
    far_percent: [u64; 2],
}

const WORLDS: [WorldSpec; 2] = [
    WorldSpec {
        name: "shops",
        make: two_shops,
        make_with: two_shops_with_supply,
        per_tick: fde_runtime::shop_stock_per_tick,
        far_percent: [70, 20],
    },
    WorldSpec {
        name: "employers",
        make: two_employers,
        make_with: two_employers_with_supply,
        per_tick: fde_runtime::employer_places_per_tick,
        far_percent: [60, 20],
    },
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Variant {
    Base,
    OneSeller,
    HalfAndHalf,
    SecondFar,
}

const VARIANTS: [Variant; 4] = [
    Variant::Base,
    Variant::OneSeller,
    Variant::HalfAndHalf,
    Variant::SecondFar,
];

impl Variant {
    fn name(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::OneSeller => "A1 one seller",
            Self::HalfAndHalf => "A2 half and half",
            Self::SecondFar => "B second far",
        }
    }

    fn supply(self, world: &WorldSpec, population: usize) -> [u64; 2] {
        match self {
            Self::SecondFar => share(population, world.far_percent),
            _ => (world.per_tick)(population),
        }
    }

    /// The alternative a person ranks first, by construction.
    fn first_action(self, actor: u64, population: usize) -> u64 {
        match self {
            Self::HalfAndHalf if actor > population as u64 / 2 => 2,
            _ => 1,
        }
    }

    /// Whether a person can name `action` in this variant.
    fn names(self, actor: u64, action: u64, population: usize) -> bool {
        match self {
            Self::Base | Self::SecondFar => action == 1 || action == 2,
            Self::OneSeller => action == 1,
            Self::HalfAndHalf => action == self.first_action(actor, population),
        }
    }

    fn scenario(self, world: &WorldSpec, seed: u64, population: usize, mode: Pipeline) -> Scenario {
        let mut scenario = match self {
            Self::SecondFar => (world.make_with)(seed, population, world.far_percent).unwrap(),
            _ => (world.make)(seed, population).unwrap(),
        };
        scenario = match self {
            Self::OneSeller => rebind(&scenario, |_, action| action == 1),
            Self::HalfAndHalf => {
                let half = population as u64 / 2;
                rebind(&scenario, move |actor, action| {
                    (actor <= half && action == 1) || (actor > half && action == 2)
                })
            }
            _ => scenario,
        };
        scenario.config.pipeline = mode;
        scenario
    }
}

fn share(population: usize, percent: [u64; 2]) -> [u64; 2] {
    let people = population as u64;
    percent.map(|percent| (people * percent / 100).max(1))
}

/// The same scenario with only the action bindings `keep` accepts. The
/// world is rebuilt through the public core API, so no private field is
/// touched; the economy, accounts and people are the same.
fn rebind(scenario: &Scenario, keep: impl Fn(u64, u64) -> bool) -> Scenario {
    let world = &scenario.world;
    let fresh = World::new(
        Tick::ZERO,
        world.people().clone(),
        world.economy().clone(),
        world.institutions().clone(),
        world.justice().clone(),
        world.action_config().clone(),
        world.decision_config().clone(),
    )
    .unwrap();
    let actors: Vec<ActorBinding> = world
        .people()
        .keys()
        .map(|person| world.actor_binding_of(*person).unwrap().clone())
        .collect();
    let bindings: Vec<ActionBinding> = world
        .action_bindings()
        .iter()
        .filter(|binding| keep(binding.actor.0, binding.action_id))
        .cloned()
        .collect();
    let mut out = scenario.clone();
    out.world = fresh.with_bootstrap_bindings(actors, bindings).unwrap();
    out
}

fn is_action(event: &CausalEvent) -> bool {
    event.kind == "action_started"
        || (event.kind == "action_settled" && event.reason_code == ReasonCode::Applied)
}

#[derive(Clone, Debug, PartialEq)]
struct RunMeasures {
    /// `None` where the mode records no ranking (sequential, shuffled).
    concentration: Option<f64>,
    /// People a tick who got a later-ranked alternative.
    lost_later: f64,
    /// People a tick who wanted something and got nothing.
    got_nothing: f64,
    /// Units of the tick's supply left at a seller while somebody went
    /// without, a tick.
    waste: f64,
    /// Of that, the units left at a seller an unserved person had named.
    waste_named: f64,
    load_min: [f64; 2],
    load_max: [f64; 2],
    /// Tick-to-tick changes of the pair of loads.
    moves: f64,
    served_min: f64,
    served_max: f64,
    served_spread: f64,
    longest_without: f64,
}

/// One world, one variant, one size, one mode, one seed, 24 ticks.
fn measure(
    world: &WorldSpec,
    variant: Variant,
    population: usize,
    mode: Pipeline,
    seed: u64,
) -> RunMeasures {
    let scenario = variant.scenario(world, seed, population, mode);
    let supply = variant.supply(world, population);
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(TICKS as u32).unwrap();

    // Per tick: who wanted something, first choices (simul only), who was
    // served and by which seller.
    let mut wanted: Vec<BTreeSet<u64>> = vec![BTreeSet::new(); TICKS as usize];
    let mut first_counts = vec![[0u64; 2]; TICKS as usize];
    let mut served: Vec<BTreeMap<u64, u64>> = vec![BTreeMap::new(); TICKS as usize];
    for event in runtime.events() {
        let tick = event.tick.get();
        if tick == 0 || tick > TICKS {
            continue;
        }
        let at = (tick - 1) as usize;
        if event.kind == "proposal" {
            let alternatives = event.inputs["alternatives"].as_array().unwrap();
            if alternatives.is_empty() {
                continue;
            }
            let actor = event.actor.unwrap().0;
            wanted[at].insert(actor);
            let first = alternatives[0]["intent"]["action_id"].as_u64().unwrap();
            assert!(first == 1 || first == 2, "unexpected first action {first}");
            first_counts[at][(first - 1) as usize] += 1;
        } else if is_action(event) {
            let action = event.inputs["outcome"]["intent_id"]["action_id"]
                .as_u64()
                .unwrap();
            if action == 1 || action == 2 {
                let actor = event.actor.unwrap().0;
                assert!(
                    served[at].insert(actor, action).is_none(),
                    "{} {mode:?} seed {seed} tick {tick}: actor {actor} acted twice",
                    world.name
                );
            }
        }
    }
    // Only `simul` records proposals. In the other modes the construction
    // makes everybody want one of the two sellers in every tick.
    if mode != Pipeline::Simul {
        for tick in &mut wanted {
            *tick = (1..=population as u64).collect();
        }
    }

    let mut concentration = 0.0;
    let mut lost_later = 0.0;
    let mut got_nothing = 0.0;
    let mut waste = 0.0;
    let mut waste_named = 0.0;
    let mut loads = vec![[0u64; 2]; TICKS as usize];
    let mut served_ticks = vec![0u64; population + 1];
    let mut longest = vec![0u64; population + 1];
    let mut without = vec![0u64; population + 1];
    for tick in 0..TICKS as usize {
        let wanted_now = &wanted[tick];
        let served_now = &served[tick];
        if mode == Pipeline::Simul && !wanted_now.is_empty() {
            let top = first_counts[tick][0].max(first_counts[tick][1]);
            concentration += top as f64 / wanted_now.len() as f64;
        }
        let mut lost = 0u64;
        let mut nothing = 0u64;
        let mut named_unserved = [false; 2];
        for actor in wanted_now {
            match served_now.get(actor) {
                Some(action) => {
                    if *action != variant.first_action(*actor, population) {
                        lost += 1;
                    }
                }
                None => {
                    nothing += 1;
                    for (seller, named) in named_unserved.iter_mut().enumerate() {
                        *named |= variant.names(*actor, seller as u64 + 1, population);
                    }
                }
            }
        }
        for actor in served_now.keys() {
            served_ticks[*actor as usize] += 1;
        }
        for (seller, load) in loads[tick].iter_mut().enumerate() {
            *load = served_now
                .values()
                .filter(|action| **action == seller as u64 + 1)
                .count() as u64;
        }
        if nothing > 0 {
            for seller in 0..2 {
                let unused = supply[seller].saturating_sub(loads[tick][seller]);
                waste += unused as f64;
                if named_unserved[seller] {
                    waste_named += unused as f64;
                }
            }
        }
        lost_later += lost as f64;
        got_nothing += nothing as f64;
        for actor in 1..=population as u64 {
            if served_now.contains_key(&actor) {
                without[actor as usize] = 0;
            } else {
                without[actor as usize] += 1;
                longest[actor as usize] = longest[actor as usize].max(without[actor as usize]);
            }
        }
    }
    let mut load_min = [f64::INFINITY; 2];
    let mut load_max = [f64::NEG_INFINITY; 2];
    for load in &loads {
        for seller in 0..2 {
            load_min[seller] = load_min[seller].min(load[seller] as f64);
            load_max[seller] = load_max[seller].max(load[seller] as f64);
        }
    }
    let moves = loads.windows(2).filter(|pair| pair[0] != pair[1]).count() as f64;
    let served: Vec<u64> = (1..=population).map(|actor| served_ticks[actor]).collect();
    let served_min = *served.iter().min().unwrap() as f64;
    let served_max = *served.iter().max().unwrap() as f64;
    let longest_without = (1..=population).map(|actor| longest[actor]).max().unwrap() as f64;
    let ticks = TICKS as f64;
    RunMeasures {
        concentration: (mode == Pipeline::Simul).then_some(concentration / ticks),
        lost_later: lost_later / ticks,
        got_nothing: got_nothing / ticks,
        waste: waste / ticks,
        waste_named: waste_named / ticks,
        load_min,
        load_max,
        moves,
        served_min,
        served_max,
        served_spread: served_max - served_min,
        longest_without,
    }
}

#[derive(Clone, Copy, Debug)]
struct Summary {
    mean: f64,
    low: f64,
    high: f64,
}

fn summarize(values: impl Iterator<Item = f64>) -> Summary {
    let values: Vec<f64> = values.collect();
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let low = values.iter().copied().fold(f64::INFINITY, f64::min);
    let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Summary { mean, low, high }
}

fn cell(summary: Summary) -> String {
    format!(
        "{:.2} [{:.2}, {:.2}]",
        summary.mean, summary.low, summary.high
    )
}

/// The three ignored tests run in parallel under the documented command;
/// this keeps each table's lines together.
static PRINT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn print_table(world: &WorldSpec, variant: Variant, population: usize, seeds: u64) {
    use std::fmt::Write as _;
    let mut out = String::new();
    writeln!(
        out,
        "\n#### {} / {} / {} people / seeds 1..={}\n",
        world.name,
        variant.name(),
        population,
        seeds
    )
    .unwrap();
    writeln!(
        out,
        "| mode | concentration | lost first -> later | got nothing | unused supply | waste (named) | load 1 min | load 1 max | load 2 min | load 2 max | moves | served min | served max | spread | longest without |"
    )
    .unwrap();
    writeln!(
        out,
        "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
    )
    .unwrap();
    for mode in MODES {
        let runs: Vec<RunMeasures> = (1..=seeds)
            .map(|seed| measure(world, variant, population, mode, seed))
            .collect();
        let concentration = if mode == Pipeline::Simul {
            cell(summarize(runs.iter().map(|run| run.concentration.unwrap())))
        } else {
            "n/a".to_string()
        };
        writeln!(
            out,
            "| {mode:?} | {concentration} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            cell(summarize(runs.iter().map(|run| run.lost_later))),
            cell(summarize(runs.iter().map(|run| run.got_nothing))),
            cell(summarize(runs.iter().map(|run| run.waste))),
            cell(summarize(runs.iter().map(|run| run.waste_named))),
            cell(summarize(runs.iter().map(|run| run.load_min[0]))),
            cell(summarize(runs.iter().map(|run| run.load_max[0]))),
            cell(summarize(runs.iter().map(|run| run.load_min[1]))),
            cell(summarize(runs.iter().map(|run| run.load_max[1]))),
            cell(summarize(runs.iter().map(|run| run.moves))),
            cell(summarize(runs.iter().map(|run| run.served_min))),
            cell(summarize(runs.iter().map(|run| run.served_max))),
            cell(summarize(runs.iter().map(|run| run.served_spread))),
            cell(summarize(runs.iter().map(|run| run.longest_without))),
        )
        .unwrap();
    }
    let _printed = PRINT_LOCK.lock().unwrap();
    print!("{out}");
}

fn print_tables(population: usize, seeds: u64) {
    for world in &WORLDS {
        for variant in VARIANTS {
            print_table(world, variant, population, seeds);
        }
    }
}

// -- Always-run tests: 30 people, seeds 1..=4 --------------------------------

#[test]
fn the_new_constructors_leave_the_two_base_worlds_exactly_as_they_were() {
    for seed in [1, 42] {
        assert_eq!(
            two_shops(seed, 30).unwrap(),
            two_shops_with_supply(seed, 30, [40, 50]).unwrap()
        );
        assert_eq!(
            two_employers(seed, 30).unwrap(),
            two_employers_with_supply(seed, 30, [40, 40]).unwrap()
        );
    }
}

#[test]
fn the_variants_have_the_bindings_and_the_supply_they_claim() {
    for world in &WORLDS {
        let base = (world.make)(1, 30).unwrap();
        let one = Variant::OneSeller.scenario(world, 1, 30, Pipeline::Sequential);
        assert_eq!(one.world.action_bindings().len(), 30);
        assert!(
            one.world
                .action_bindings()
                .iter()
                .all(|binding| binding.action_id == 1)
        );
        let half = Variant::HalfAndHalf.scenario(world, 1, 30, Pipeline::Sequential);
        assert_eq!(half.world.action_bindings().len(), 30);
        for binding in half.world.action_bindings() {
            let expected = if binding.actor.0 <= 15 { 1 } else { 2 };
            assert_eq!(binding.action_id, expected);
        }
        let far = Variant::SecondFar.scenario(world, 1, 30, Pipeline::Sequential);
        let supply = Variant::SecondFar.supply(world, 30);
        let made: Vec<u64> = far
            .config
            .production
            .iter()
            .map(|schedule| schedule.quantity.scaled() as u64 / 1_000)
            .collect();
        assert_eq!(made, supply.to_vec());
        assert_eq!(base.world.people(), far.world.people());
    }
}

#[test]
fn under_simul_the_first_alternative_is_the_constructed_first_choice() {
    for world in &WORLDS {
        for variant in VARIANTS {
            let scenario = variant.scenario(world, 1, 30, Pipeline::Simul);
            let mut runtime = Runtime::new(scenario).unwrap();
            runtime.step().unwrap();
            let mut seen = 0;
            for event in runtime.events().iter().filter(|e| e.kind == "proposal") {
                let alternatives = event.inputs["alternatives"].as_array().unwrap();
                assert!(!alternatives.is_empty());
                let actor = event.actor.unwrap().0;
                assert_eq!(
                    alternatives[0]["intent"]["action_id"].as_u64().unwrap(),
                    variant.first_action(actor, 30),
                    "{} {} actor {actor}",
                    world.name,
                    variant.name()
                );
                seen += 1;
            }
            assert_eq!(seen, 30);
        }
    }
}

#[test]
fn under_simul_the_arbitration_and_the_action_events_tell_the_same_losses() {
    for world in &WORLDS {
        let scenario = Variant::Base.scenario(world, 1, 30, Pipeline::Simul);
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(TICKS as u32).unwrap();
        for tick in 1..=TICKS {
            let mut from_arbitration = (0u64, 0u64);
            for event in runtime
                .events()
                .iter()
                .filter(|event| event.kind == "arbitration" && event.tick.get() == tick)
            {
                let outcome = &event.inputs["outcome"];
                if let Some(admitted) = outcome.get("admitted") {
                    if admitted["alternative"].as_u64().unwrap() >= 1 {
                        from_arbitration.0 += 1;
                    }
                } else {
                    from_arbitration.1 += 1;
                }
            }
            let mut served = BTreeSet::new();
            let mut later = 0u64;
            for event in runtime
                .events()
                .iter()
                .filter(|event| event.tick.get() == tick && is_action(event))
            {
                let actor = event.actor.unwrap().0;
                let action = event.inputs["outcome"]["intent_id"]["action_id"]
                    .as_u64()
                    .unwrap();
                served.insert(actor);
                if action != 1 {
                    later += 1;
                }
            }
            assert_eq!(from_arbitration.0, later, "{} tick {tick}", world.name);
            assert_eq!(
                from_arbitration.1,
                30 - served.len() as u64,
                "{} tick {tick}",
                world.name
            );
        }
    }
}

/// The seed-invariant measures of the base worlds at 30 people. The `who`
/// measures are pinned per seed in `pinned_who`.
fn check_seed_invariant(world: &WorldSpec, mode: Pipeline, seed: u64) -> RunMeasures {
    let run = measure(world, Variant::Base, 30, mode, seed);
    let (lost, nothing, loads) = match world.name {
        "shops" => (15.0, 3.0, [12.0, 15.0]),
        _ => (12.0, 6.0, [12.0, 12.0]),
    };
    assert_eq!(run.lost_later, lost, "{} {mode:?} seed {seed}", world.name);
    assert_eq!(
        run.got_nothing, nothing,
        "{} {mode:?} seed {seed}",
        world.name
    );
    assert_eq!(run.waste, 0.0, "{} {mode:?} seed {seed}", world.name);
    assert_eq!(run.waste_named, 0.0, "{} {mode:?} seed {seed}", world.name);
    assert_eq!(run.load_min, loads, "{} {mode:?} seed {seed}", world.name);
    assert_eq!(run.load_max, loads, "{} {mode:?} seed {seed}", world.name);
    assert_eq!(run.moves, 0.0, "{} {mode:?} seed {seed}", world.name);
    match mode {
        Pipeline::Simul => assert_eq!(run.concentration, Some(1.0)),
        _ => assert_eq!(run.concentration, None),
    }
    run
}

/// The `who` measures at 30 people, base worlds, seeds 1..=4: served ticks
/// (fewest, most, spread) and the longest run without. `sequential` is the
/// same for every seed; the other two are read from the runs.
fn pinned_who(world: &str, mode: Pipeline, seed: u64) -> (f64, f64, f64, f64) {
    let at = (seed - 1) as usize;
    let table: &[(u64, u64, u64, u64); PIN_SEEDS as usize] = match (world, mode) {
        ("shops", Pipeline::Shuffled) => &[
            (18, 24, 6, 3),
            (18, 24, 6, 2),
            (18, 24, 6, 2),
            (18, 24, 6, 2),
        ],
        ("shops", Pipeline::Simul) => &[
            (16, 24, 8, 3),
            (19, 24, 5, 3),
            (17, 24, 7, 2),
            (18, 24, 6, 2),
        ],
        ("employers", Pipeline::Shuffled) => &[
            (16, 22, 6, 4),
            (17, 24, 7, 5),
            (16, 22, 6, 3),
            (15, 24, 9, 5),
        ],
        ("employers", Pipeline::Simul) => &[
            (14, 22, 8, 4),
            (16, 23, 7, 4),
            (14, 22, 8, 3),
            (13, 22, 9, 4),
        ],
        _ => &[(0, 24, 24, 24); PIN_SEEDS as usize],
    };
    let (min, max, spread, longest) = table[at];
    (min as f64, max as f64, spread as f64, longest as f64)
}

#[test]
fn thirty_people_base_measures_are_pinned() {
    for world in &WORLDS {
        for mode in MODES {
            for seed in 1..=PIN_SEEDS {
                let run = check_seed_invariant(world, mode, seed);
                let (min, max, spread, longest) = pinned_who(world.name, mode, seed);
                assert_eq!(run.served_min, min, "{} {mode:?} seed {seed}", world.name);
                assert_eq!(run.served_max, max, "{} {mode:?} seed {seed}", world.name);
                assert_eq!(
                    run.served_spread, spread,
                    "{} {mode:?} seed {seed}",
                    world.name
                );
                assert_eq!(
                    run.longest_without, longest,
                    "{} {mode:?} seed {seed}",
                    world.name
                );
            }
        }
    }
}

/// The seed-invariant measures of the variants at 30 people, seed 1. The
/// `who` measures of `shuffled` and `simul` are in the tables, not pinned.
fn check_variant_invariant(world: &WorldSpec, variant: Variant, mode: Pipeline) {
    let run = measure(world, variant, 30, mode, 1);
    let supply = variant.supply(world, 30);
    let half = 30 / 2;
    let (lost, nothing, loads, top) = match variant {
        Variant::Base => unreachable!("the base is checked apart"),
        Variant::OneSeller => (0.0, 30.0 - supply[0] as f64, [supply[0], 0], 1.0),
        Variant::HalfAndHalf => {
            let loads = [half.min(supply[0]), half.min(supply[1])];
            (0.0, 30.0 - loads[0] as f64 - loads[1] as f64, loads, 0.5)
        }
        Variant::SecondFar => (
            supply[1] as f64,
            30.0 - supply[0] as f64 - supply[1] as f64,
            supply,
            1.0,
        ),
    };
    let unused: u64 = (0..2)
        .map(|seller| supply[seller].saturating_sub(loads[seller]))
        .sum();
    let expected_waste = if nothing > 0.0 { unused as f64 } else { 0.0 };
    assert_eq!(run.lost_later, lost, "{} {variant:?} {mode:?}", world.name);
    assert_eq!(
        run.got_nothing, nothing,
        "{} {variant:?} {mode:?}",
        world.name
    );
    assert_eq!(
        run.waste, expected_waste,
        "{} {variant:?} {mode:?}",
        world.name
    );
    assert_eq!(run.waste_named, 0.0, "{} {variant:?} {mode:?}", world.name);
    assert_eq!(
        run.load_min,
        [loads[0] as f64, loads[1] as f64],
        "{} {variant:?} {mode:?}",
        world.name
    );
    assert_eq!(
        run.load_max,
        [loads[0] as f64, loads[1] as f64],
        "{} {variant:?} {mode:?}",
        world.name
    );
    assert_eq!(run.moves, 0.0, "{} {variant:?} {mode:?}", world.name);
    match mode {
        Pipeline::Simul => assert_eq!(run.concentration, Some(top)),
        _ => assert_eq!(run.concentration, None),
    }
    if mode == Pipeline::Sequential {
        assert_eq!(run.served_min, 0.0);
        assert_eq!(run.served_max, 24.0);
        assert_eq!(run.served_spread, 24.0);
        assert_eq!(run.longest_without, 24.0);
    }
}

#[test]
fn thirty_people_variant_measures_are_pinned() {
    for world in &WORLDS {
        for variant in VARIANTS {
            if variant == Variant::Base {
                continue;
            }
            for mode in MODES {
                check_variant_invariant(world, variant, mode);
            }
        }
    }
}

// -- Ignored tests: the tables ----------------------------------------------

#[ignore = "release: cargo test --release -p fde-runtime --test herding_measure -- --ignored --nocapture"]
#[test]
fn tables_at_thirty() {
    print_tables(30, FULL_SEEDS);
}

#[ignore = "release: cargo test --release -p fde-runtime --test herding_measure -- --ignored --nocapture"]
#[test]
fn tables_at_one_hundred() {
    print_tables(100, FULL_SEEDS);
}

#[ignore = "release: cargo test --release -p fde-runtime --test herding_measure -- --ignored --nocapture"]
#[test]
fn tables_at_three_hundred() {
    print_tables(300, LARGE_SEEDS);
}
