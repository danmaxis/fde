//! simul-tick S3: fairness of the `shuffled` pipeline.
//!
//! # The world of scarcity
//!
//! Thirty people share one funded position that is offered afresh every tick.
//! The world starts from the standard thirty-person laboratory and is rebuilt
//! through the public core API (`World::new` and `with_bootstrap_bindings`) so
//! that the people are equal in everything that bears on the contest:
//!
//! - every person has the same needs: Wellbeing 0, every other need 100;
//! - every person has the same opening money (10 credits) and food (2 units);
//! - the standard laboratory has no declared places, so all live at the same
//!   (anonymous) place;
//! - all thirty have the same capabilities, empty skills, default traits, no
//!   membership, and the same five bound actions (eat, buy food, work, rest,
//!   socialize), with the same accounts and provisions;
//! - only the stable identity differs: `PersonId` 1..=30 and its name. That is
//!   the input to the draw, not a behavioural advantage.
//!
//! Their needs never decay (`RuntimeConfig::needs.base_decay` is set to zero),
//! so at the opening and forever after Work (action 3) scores at least as much
//! as every other affordable action. Work gives 8 * 10 * (100 - Wellbeing),
//! which is never negative; Rest and Socialize give 0 when Energy and
//! Sociability are 100; Eat and BuyFood pay 1 credit (or 1 food) for negative
//! need gain once Satiety is 100. Ties go to the lower action id, which is
//! Work (3) over Rest (4) and Socialize (5).
//!
//! The scarcity is a regime with one employer account (the laboratory shop),
//! `period_ticks = 1`, and a work bound of one funded position per period:
//! every tick the regime declares a wage allowance with one payout and enough
//! amount (a 50-credit reserve draw). The first eligible actor in the tick's
//! order who starts Work takes the single payout; everyone after sees the
//! allowance exhausted and is rejected from Work. Work lasts two ticks, so
//! the winner of a tick is busy and ineligible on the next; everyone else is
//! free. `OverLimit::Refuse` ensures no unpaid work exists.
//!
//! Thus exactly one person starts Work each tick. On tick 1 all thirty are
//! free, so the winner of tick 1 is the first actor in the tick's order among
//! thirty symmetric people: under `shuffled` an even draw (one of thirty),
//! under `sequential` always the lowest id. The seed no longer feeds the
//! people (their state is seed-independent); it feeds only the drawn order.
//!
//! # What each test catches
//!
//! - `sequential_control_breaks_the_fairness_bound` fails if the fixed order
//!   stops serving PersonId(1) first (so the fixture is not a one-vacancy
//!   contest any more), and shows the fairness bound rejecting that order.
//! - `shuffled_is_fair_over_256_seeds` and its 4,096-seed companion fail if
//!   `shuffled` falls back to ascending ids, uses a fixed permutation, or the
//!   order draw is biased (wrong domain, entity, tick, or no draw at all).
//! - `nobody_starves_in_a_long_shuffled_run` fails if the drawn order stops
//!   changing between ticks (or repeatedly favours a subset): a starved
//!   person's wait then exceeds the bound. It also fails if a tick stops
//!   producing exactly one worker.

use std::collections::BTreeMap;

use fde_core::economy::AccountId;
use fde_core::people::{ActionCapability, Individual, Need, NeedValue};
use fde_core::world::{ActionBinding, ActorBinding, Provision, World};
use fde_runtime::{
    CausalEvent, Employer, LaboratoryOptions, OverLimit, Pipeline, RegimeConfig, Retention,
    Runtime, Scenario, StepResult, Vacancies, WorkBound,
};
use fde_types::{PersonId, Quantity, ResourceId, Tick};

const POPULATION: usize = 30;
const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const WORK_ACTION: u64 = 3;
const ONE_CREDIT: i64 = 1_000;
const RESERVE_DRAW: i64 = 50_000;
const PAYROLL: i64 = 2_000;

fn q(scaled: i64) -> Quantity {
    Quantity::from_scaled(scaled).unwrap()
}

/// Rebuild the standard laboratory's world with thirty identical people
/// (apart from their stable ids and names). Everything else is cloned from
/// the generated laboratory so the catalogue, accounts, institutions, justice
/// and action templates stay exactly those of the existing fixture.
fn equal_world(lab: &Scenario) -> World {
    let mut people = BTreeMap::new();
    for id in 1..=POPULATION as u64 {
        let actor = PersonId(id);
        let mut person = Individual::new(actor, format!("Person {id}"));
        for need in Need::ALL {
            let value = if need == Need::Wellbeing { 0 } else { 100 };
            person.needs.insert(need, NeedValue::new(value).unwrap());
        }
        people.insert(actor, person);
    }
    let world = World::new(
        Tick::ZERO,
        people,
        lab.world.economy().clone(),
        lab.world.institutions().clone(),
        lab.world.justice().clone(),
        lab.world.action_config().clone(),
        lab.world.decision_config().clone(),
    )
    .unwrap();
    let shop = lab.accounts[0];
    let mut actors = Vec::new();
    let mut bindings = Vec::new();
    for id in 1..=POPULATION as u64 {
        let actor = PersonId(id);
        actors.push(ActorBinding {
            person: actor,
            account: lab.accounts[id as usize],
            capabilities: vec![
                ActionCapability::Supplier,
                ActionCapability::Employer,
                ActionCapability::SocialContact,
            ],
            skills: BTreeMap::new(),
            location: None,
        });
        for action_id in 1..=5 {
            bindings.push(ActionBinding {
                actor,
                action_id,
                cost_destinations: match action_id {
                    1 => vec![None],
                    2 => vec![Some(shop)],
                    _ => vec![],
                },
                provisions: if action_id == 2 {
                    vec![Provision {
                        from: shop,
                        resource: FOOD,
                        amount: q(ONE_CREDIT),
                    }]
                } else {
                    vec![]
                },
                payout_accounts: if action_id == WORK_ACTION {
                    vec![shop]
                } else {
                    vec![]
                },
            });
        }
    }
    world.with_bootstrap_bindings(actors, bindings).unwrap()
}

fn one_vacancy(account: AccountId) -> RegimeConfig {
    RegimeConfig {
        version: 1,
        period_ticks: 1,
        employers: vec![Employer {
            id: "shop".into(),
            account,
            resource: CREDITS,
            payroll_per_period: q(PAYROLL),
            leader: None,
            measures: vec![],
            work_bound: Some(WorkBound {
                positions: 1,
                reserve_draw_per_period: q(RESERVE_DRAW),
                reserve_floor: q(0),
                over_limit: OverLimit::Refuse,
                vacancies: Vacancies::StableOrder,
                retained_share_ppm: 0,
            }),
        }],
        tax: None,
        lenders: vec![],
        recovery: vec![],
        offences: None,
        disregard: Vec::new(),
        allegiance: None,
        investigators: vec![],
    }
}

/// The common opening. The seed is set per test; the world itself does not
/// depend on it, so the seed is only what the `ORDER` draw absorbs.
fn base_scenario(pipeline: Pipeline) -> Scenario {
    let mut scenario = Scenario::laboratory_with_options(
        0,
        LaboratoryOptions {
            population: POPULATION,
            household_size: 0,
        },
    )
    .unwrap();
    let world = equal_world(&scenario);
    scenario.world = world;
    for decay in scenario.config.needs.base_decay.values_mut() {
        *decay = 0;
    }
    scenario.config.regime = Some(one_vacancy(scenario.accounts[0]));
    scenario.config.pipeline = pipeline;
    // Keep the retained event window to one tick so a 1,000-tick run does not
    // clone a growing history each tick. Sealing preserves a digest of every
    // sealed event; it changes nothing about the decisions or the world.
    scenario.config.retention = Some(Retention {
        seal_every_ticks: 1,
        keep_ticks: 1,
        fold_world: true,
    });
    scenario.assumptions = vec![
        "30 equal synthetic people share one standard laboratory; needs are fixed (no decay)".into(),
        "one shop employer offers one work payout per tick through a one-position work bound".into(),
        "the seed affects only the drawn order of the shuffled pipeline; the world is seed-independent".into(),
    ];
    scenario
}

/// The actor who starts the tick's work action. Work lasts two ticks, so it
/// is the only action that emits `action_started`; every other action lasts
/// one tick and settles at once.
fn worker_of(result: &StepResult) -> PersonId {
    let workers: Vec<PersonId> = result
        .events
        .iter()
        .filter(|event: &&CausalEvent| event.kind == "action_started")
        .filter_map(|event| event.actor)
        .collect();
    assert_eq!(
        workers.len(),
        1,
        "tick {} took exactly one funded position: {workers:?}",
        result.tick.get()
    );
    workers[0]
}

fn first_tick_worker(template: &Scenario, seed: u64) -> PersonId {
    let mut scenario = template.clone();
    scenario.seed = seed;
    let mut runtime = Runtime::new(scenario).unwrap();
    worker_of(&runtime.step().unwrap())
}

fn fairness_counts(template: &Scenario, seeds: u64) -> Vec<usize> {
    let mut counts = vec![0usize; POPULATION];
    for seed in 1..=seeds {
        let winner = first_tick_worker(template, seed);
        counts[winner.0 as usize - 1] += 1;
    }
    counts
}

/// Exact integer form of the five-standard-deviation bound for a
/// `Binomial(n, 1/30)` count: mean n/30, variance 29n/900,
/// `|c - n/30| <= 5 * sqrt(29n/900)` squared and multiplied by 900 is
/// `(30c - n)^2 <= 725n`. No rounding or floating point is involved.
fn within_five_sigma(count: usize, seeds: u64) -> bool {
    let diff = 30i128 * i128::try_from(count).unwrap() - i128::from(seeds);
    diff * diff <= 725i128 * i128::from(seeds)
}

fn assert_fair(counts: &[usize], seeds: u64, label: &str) {
    assert_eq!(counts.len(), POPULATION);
    assert_eq!(
        counts.iter().sum::<usize>(),
        usize::try_from(seeds).unwrap(),
        "{label}: one winner per seed"
    );
    for (index, &count) in counts.iter().enumerate() {
        assert!(
            within_five_sigma(count, seeds),
            "{label}: person {} won {count} of {seeds} seeds; \
             mean {:.3}, allowed counts within (30c - n)^2 <= 725n",
            index + 1,
            seeds as f64 / 30.0
        );
    }
    let worst = counts
        .iter()
        .map(|&count| {
            (count as f64 - seeds as f64 / 30.0).abs() / (seeds as f64 * 29.0 / 900.0).sqrt()
        })
        .fold(0.0f64, f64::max);
    println!("{label}: seeds {seeds}, counts {counts:?}, worst |z| {worst:.3}");
}

/// The fixed ascending order always serves the lowest id: PersonId(1) takes
/// every first-tick vacancy. That count is far outside the fairness bound, so
/// the measure bites.
#[test]
fn sequential_control_breaks_the_fairness_bound() {
    let template = base_scenario(Pipeline::Sequential);
    let seeds = 256;
    let counts = fairness_counts(&template, seeds);
    assert_eq!(counts[0], seeds as usize);
    assert!(counts[1..].iter().all(|&count| count == 0), "{counts:?}");
    assert!(!within_five_sigma(counts[0], seeds));
    let low: Vec<usize> = counts.iter().copied().filter(|&count| count > 0).collect();
    assert_eq!(low, vec![seeds as usize]);
    println!("sequential control: seeds {seeds}, counts {counts:?}");
}

/// The always-run version: 256 seeds, bound recomputed in integers:
/// `(30c - 256)^2 <= 725 * 256 = 185_600`, so counts 0..=22 are accepted
/// (mean 8.533, five standard deviations 14.360).
#[test]
fn shuffled_is_fair_over_256_seeds() {
    let template = base_scenario(Pipeline::Shuffled);
    let counts = fairness_counts(&template, 256);
    assert_fair(&counts, 256, "shuffled");
}

/// Full count: seeds 1..=4096. Ignored in debug because 4,096 fresh runtimes
/// are slow there; run in release with:
/// `cargo test --release -p fde-runtime --test shuffled_fairness -- --ignored`
///
/// The integer bound is `(30c - 4096)^2 <= 725 * 4096 = 2_969_600`, so counts
/// 80..=193 are accepted (mean 136.533, five standard deviations 57.442).
#[test]
#[ignore = "4,096 seeds are slow in debug; run in release with -- --ignored"]
fn shuffled_is_fair_over_4096_seeds() {
    let template = base_scenario(Pipeline::Shuffled);
    let counts = fairness_counts(&template, 4096);
    assert_fair(&counts, 4096, "shuffled");
}

/// One long run of 700 ticks with seed 1. Every tick offers one position and
/// Work lasts two ticks, so the previous winner is busy on the next tick.
///
/// The wait counted is consecutive ticks without the position, the busy tick
/// after one's own win included. A wait of K ticks starts either at tick 1
/// or right after a win (corrected at review V2):
/// - at tick 1 the person is one of 30 (misses with 29/30), then one of 29
///   on each later tick (28/29): (29/30)(28/29)^(K-1); over 30 people that
///   is 29(28/29)^(K-1);
/// - after a win the first miss is certain (busy), then K-1 misses at 28/29
///   each: (28/29)^(K-1); at most 700-K wins leave room for K more ticks.
///
/// Union bound: (29 + 700 - K)(28/29)^(K-1). At K = 544 it is
/// 185 * (28/29)^543 = 9.8e-7 < 1e-6, so under an even draw a wait of 544
/// ticks or more is a false alarm less than once in a million. This is a
/// bound for the model of an even draw; it is wide because the alarm is
/// rare, and it catches only somebody served almost never.
#[test]
#[ignore = "700 ticks are slow in debug; run in release with -- --ignored"]
fn nobody_starves_in_a_long_shuffled_run() {
    const TICKS: u64 = 700;
    /// A wait this long fails the test.
    const WAIT_BOUND: usize = 544;
    let template = base_scenario(Pipeline::Shuffled);
    let mut scenario = template.clone();
    scenario.seed = 1;
    let mut runtime = Runtime::new(scenario).unwrap();
    let mut wins = vec![0usize; POPULATION];
    let mut misses = vec![0usize; POPULATION];
    let mut longest_miss = vec![0usize; POPULATION];
    let mut order = Vec::new();
    for _ in 0..TICKS {
        let result = runtime.step().unwrap();
        let winner = worker_of(&result);
        order.push(winner);
        for index in 0..POPULATION {
            if index + 1 == winner.0 as usize {
                wins[index] += 1;
                misses[index] = 0;
            } else {
                misses[index] += 1;
                longest_miss[index] = longest_miss[index].max(misses[index]);
            }
        }
    }
    assert_eq!(wins.iter().sum::<usize>(), TICKS as usize);
    assert!(
        wins.iter().all(|&count| count > 0),
        "everybody won at least once: {wins:?}"
    );
    let longest = longest_miss.iter().copied().max().unwrap();
    assert!(
        longest < WAIT_BOUND,
        "someone went {longest} ticks without the position; bound {WAIT_BOUND}"
    );
    println!(
        "starvation: seed 1, ticks {TICKS}, wins {wins:?}, longest wait {longest} (bound {WAIT_BOUND})"
    );
}
