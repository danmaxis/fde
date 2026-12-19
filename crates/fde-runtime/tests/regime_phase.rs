//! The regime phase: per employer, an ordered table of measures applied while
//! the employer cannot meet its declared payroll, and repayment once it can.
//! A regime is nothing but its table.
use fde_core::{
    economy::{AccountId, AccountOwner},
    people::Individual,
    world::{
        InterestRule, IssuerChannel, IssuerCommand, IssuerInput, ObligationKind, ObligationStatus,
    },
};
use fde_runtime::{
    CausalEvent, Command, CommandPayload, CommandStatus, Employer, LaboratoryKind,
    LaboratoryOptions, LeaderGate, LeaderTrait, Measure, OverLimit, RegimeConfig, Runtime,
    RuntimeError, Scenario, Vacancies, WorkBound,
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId};
use serde_json::json;

const CREDITS: ResourceId = ResourceId(1);
const MARKET: OrganizationId = OrganizationId(2);
const COMMANDER: PersonId = PersonId(1);

fn q(scaled: i64) -> Quantity {
    Quantity::from_scaled(scaled).unwrap()
}

struct Fixture {
    scenario: Scenario,
    /// The market site's employer account and a resident's wallet beside it.
    market: AccountId,
    wallet: AccountId,
    /// The court site's employer account and the market-owned escrow beside it.
    court: AccountId,
    escrow: AccountId,
}

fn fixture() -> Fixture {
    let scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeRegional,
        1517,
        LaboratoryOptions {
            population: 8,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    let prices = scenario.config.prices.as_ref().unwrap();
    let stock = |id: &str| prices.markets.iter().find(|m| m.id == id).unwrap().stock;
    let (market, court) = (stock("market"), stock("court"));
    let planner = scenario.config.planner.as_ref().unwrap();
    let escrow = planner
        .lanes
        .iter()
        .find(|lane| lane.provider == court)
        .unwrap()
        .escrow;
    let site = scenario.world.economy().accounts[&market].location;
    let wallet = scenario
        .world
        .economy()
        .accounts
        .values()
        .find(|account| {
            matches!(account.owner, AccountOwner::Person(_))
                && account.location == site
                && account.balances.contains_key(&CREDITS)
        })
        .unwrap()
        .id;
    Fixture {
        scenario,
        market,
        wallet,
        court,
        escrow,
    }
}

fn employer(id: &str, account: AccountId, payroll: i64, measures: Vec<Measure>) -> Employer {
    Employer {
        id: id.into(),
        account,
        resource: CREDITS,
        payroll_per_period: q(payroll),
        leader: None,
        measures,
        work_bound: None,
    }
}

fn regime(employers: Vec<Employer>) -> RegimeConfig {
    RegimeConfig {
        version: 1,
        period_ticks: 4,
        employers,
        tax: None,
        lenders: vec![],
        recovery: vec![],
        offences: None,
        disregard: Vec::new(),
        allegiance: None,
        investigators: vec![],
    }
}

fn defer(max_owed: i64) -> Measure {
    Measure::DeferWages {
        max_owed: q(max_owed),
        due_after_ticks: 8,
        interest: Some(InterestRule {
            rate_ppm: 50_000,
            period_ticks: 4,
        }),
        leader_gate: None,
    }
}

fn rescue(issuer: AccountId, max_per_period: i64, max_total: i64) -> Measure {
    Measure::Rescue {
        issuer,
        channel: IssuerChannel::Discretion,
        max_per_period: q(max_per_period),
        max_total: q(max_total),
        leader_gate: None,
    }
}

fn of_kind<'a>(runtime: &'a Runtime, kind: &str) -> Vec<&'a CausalEvent> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == kind)
        .collect()
}

fn available(runtime: &Runtime, account: AccountId) -> i64 {
    runtime
        .world()
        .economy()
        .try_available(account, CREDITS)
        .unwrap()
        .scaled()
}

fn transfer(runtime: &mut Runtime, id: &str, from: AccountId, to: AccountId, amount: i64) {
    let command = Command::new(
        id,
        runtime,
        CommandPayload::Transfer {
            from,
            to,
            resource: CREDITS,
            amount: q(amount),
        },
    );
    runtime.enqueue(command).unwrap();
}

/// Move everything the market account holds to a resident's wallet.
fn drain_market(runtime: &mut Runtime, f: &Fixture) {
    let held = available(runtime, f.market);
    transfer(runtime, "drain", f.market, f.wallet, held);
}

fn wage_debt(runtime: &Runtime, account: AccountId) -> i64 {
    runtime
        .world()
        .obligations()
        .iter()
        .filter(|debt| {
            debt.terms.debtor == account
                && matches!(
                    debt.status,
                    ObligationStatus::Open | ObligationStatus::Defaulted
                )
        })
        .map(|debt| debt.principal_outstanding.scaled())
        .sum()
}

#[test]
fn an_undeclared_regime_leaves_the_run_untouched() {
    let f = fixture();
    let mut runtime = Runtime::new(f.scenario).unwrap();
    runtime.step_n(8).unwrap();
    assert!(
        runtime
            .events()
            .iter()
            .all(|event| !event.kind.starts_with("regime_"))
    );
    let save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert!(save["canonical"].get("regime").is_none());
    assert!(save["canonical"]["config"].get("regime").is_none());
}

#[test]
fn an_employer_in_distress_defers_wages_and_its_workers_are_owed() {
    let mut f = fixture();
    f.scenario.config.regime = Some(regime(vec![employer(
        "market",
        f.market,
        5_000,
        vec![defer(1_000_000)],
    )]));
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    drain_market(&mut runtime, &f);
    runtime.step_n(4).unwrap();
    let declared = of_kind(&runtime, "regime_deferral");
    assert_eq!(declared.len(), 1);
    assert_eq!(declared[0].rule_id, "runtime.regime.v1");
    assert_eq!(declared[0].inputs["employer"], "market");
    assert_eq!(declared[0].inputs["action"], "declared");
    assert_eq!(declared[0].inputs["available"], json!(0));
    assert_eq!(declared[0].inputs["payroll_per_period"], json!(5_000));
    let record = &runtime.world().wage_deferrals()[0];
    assert_eq!(record.input.account, f.market);
    assert_eq!(record.input.by, AccountOwner::Organization(MARKET));
    assert_eq!(record.input.terms.unwrap().due_after_ticks, 8);

    // Residents take paid work once their needs call for it (tick 13 here).
    runtime.step_n(16).unwrap();
    assert_eq!(
        of_kind(&runtime, "regime_deferral").len(),
        1,
        "declared once"
    );
    let debts = runtime.world().obligations();
    assert!(!debts.is_empty(), "unfunded work became wage debt");
    assert!(
        debts
            .iter()
            .all(|debt| debt.terms.kind == ObligationKind::Wage && debt.terms.debtor == f.market)
    );
    assert!(wage_debt(&runtime, f.market) > 0);
}

#[test]
fn at_the_debt_ceiling_the_deferral_is_withdrawn_and_the_distress_is_reported() {
    let mut f = fixture();
    f.scenario.config.regime = Some(regime(vec![employer(
        "market",
        f.market,
        5_000,
        vec![defer(2_000)],
    )]));
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    drain_market(&mut runtime, &f);
    runtime.step_n(40).unwrap();
    let changes: Vec<_> = of_kind(&runtime, "regime_deferral")
        .iter()
        .map(|event| event.inputs["action"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(changes.first().map(String::as_str), Some("declared"));
    assert!(changes.contains(&"withdrawn".to_owned()), "{changes:?}");
    let withdrawn = of_kind(&runtime, "regime_deferral")
        .into_iter()
        .find(|event| event.inputs["action"] == "withdrawn")
        .unwrap();
    assert_eq!(withdrawn.inputs["reason"], "debt_ceiling");
    assert!(withdrawn.inputs["owed"].as_i64().unwrap() >= 2_000);
    let blocked = of_kind(&runtime, "regime_blocked");
    assert!(!blocked.is_empty());
    assert_eq!(blocked[0].inputs["blocked"], "no_measure_applies");
    assert_eq!(blocked[0].inputs["employer"], "market");
}

#[test]
fn a_recovered_employer_withdraws_the_deferral_and_repays_oldest_first() {
    let mut f = fixture();
    f.scenario.config.regime = Some(regime(vec![employer(
        "market",
        f.market,
        20_000,
        vec![defer(1_000_000)],
    )]));
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    drain_market(&mut runtime, &f);
    runtime.step_n(20).unwrap();
    let owed = wage_debt(&runtime, f.market);
    assert!(owed > 0);
    // Some money comes back: the payroll need, a margin and about half the debt.
    // The margin covers cash wages reserved before the next regime turn.
    let back = 20_000 + 9_000 + (owed / 2_000) * 1_000;
    assert!(back <= available(&runtime, f.wallet));
    transfer(&mut runtime, "refund", f.wallet, f.market, back);
    runtime.step_n(4).unwrap();
    let withdrawn = of_kind(&runtime, "regime_deferral")
        .into_iter()
        .find(|event| event.inputs["action"] == "withdrawn")
        .expect("the deferral ends with the distress");
    assert_eq!(withdrawn.inputs["reason"], "recovered");
    let repayments = of_kind(&runtime, "regime_repayment");
    assert!(!repayments.is_empty());
    let first = repayments[0].inputs["paid"].as_array().unwrap();
    let ids: Vec<_> = first
        .iter()
        .map(|p| p["obligation"].as_u64().unwrap())
        .collect();
    assert!(ids.windows(2).all(|pair| pair[0] < pair[1]), "oldest first");
    assert_eq!(ids[0], 1);
    // It pays only with what it holds above its payroll need.
    let spent: i64 = first
        .iter()
        .map(|p| p["principal"].as_i64().unwrap() + p["interest"].as_i64().unwrap())
        .sum();
    let held = repayments[0].inputs["available"].as_i64().unwrap();
    assert!(spent > 0 && spent <= held - 20_000, "{spent} of {held}");
    let left = wage_debt(&runtime, f.market);
    assert!(
        left > 0 && left < owed,
        "part of the debt is still owed: {left} of {owed}"
    );
    assert!(
        runtime
            .world()
            .obligations()
            .iter()
            .any(|debt| debt.status == ObligationStatus::Settled)
    );
}

fn with_issuer(f: &mut Fixture) {
    f.scenario
        .world
        .apply_issuer(IssuerInput {
            input_id: "declare-issuer".into(),
            observed_at: f.scenario.world.tick(),
            source: "scenario".into(),
            proof: "fixture".into(),
            by: AccountOwner::Organization(MARKET),
            command: IssuerCommand::Declare {
                account: f.escrow,
                resource: CREDITS,
            },
        })
        .unwrap();
}

#[test]
fn a_rescue_issues_the_shortfall_within_its_period_and_total_limits() {
    let mut f = fixture();
    with_issuer(&mut f);
    let held = f
        .scenario
        .world
        .economy()
        .try_available(f.court, CREDITS)
        .unwrap()
        .scaled();
    // Three credits short; at most two per period and five in total.
    f.scenario.config.regime = Some(regime(vec![employer(
        "court",
        f.court,
        held + 3_000,
        vec![rescue(f.escrow, 2_000, 5_000)],
    )]));
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    runtime.step_n(4).unwrap();
    let rescues = of_kind(&runtime, "regime_rescue");
    assert_eq!(rescues.len(), 1);
    assert_eq!(rescues[0].inputs["employer"], "court");
    assert_eq!(rescues[0].inputs["issued"], json!(2_000));
    assert_eq!(rescues[0].inputs["channel"], "discretion");
    assert_eq!(rescues[0].inputs["rescued_total"], json!(2_000));
    assert_eq!(runtime.world().issuer_receipts().len(), 2, "declare, issue");
    assert_eq!(
        available(&runtime, f.escrow),
        0,
        "what was issued was passed on"
    );
    let save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(save["canonical"]["regime"]["court"], json!(2_000));

    // The total limit ends the rescue; the distress is then reported.
    runtime.step_n(40).unwrap();
    let issued: i64 = of_kind(&runtime, "regime_rescue")
        .iter()
        .map(|event| event.inputs["issued"].as_i64().unwrap())
        .sum();
    assert!(issued <= 5_000, "{issued}");
    let credits: i64 = runtime
        .world()
        .issuer_receipts()
        .iter()
        .filter_map(|receipt| match receipt.input.command {
            IssuerCommand::Issue { amount, .. } => Some(amount.scaled()),
            _ => None,
        })
        .sum();
    assert_eq!(credits, issued, "every issued credit is a receipted act");
}

#[test]
fn the_first_applicable_measure_wins_and_a_leader_gate_can_skip_one() {
    let mut f = fixture();
    with_issuer(&mut f);
    let held = f
        .scenario
        .world
        .economy()
        .try_available(f.court, CREDITS)
        .unwrap()
        .scaled();
    let gated = |gate: LeaderGate| {
        let mut scenario = f.scenario.clone();
        let mut first = rescue(f.escrow, 2_000, 5_000);
        if let Measure::Rescue { leader_gate, .. } = &mut first {
            *leader_gate = Some(gate);
        }
        let mut court = employer(
            "court",
            f.court,
            held + 3_000,
            vec![first, defer(1_000_000)],
        );
        court.leader = Some(COMMANDER);
        scenario.config.regime = Some(regime(vec![court]));
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(4).unwrap();
        runtime
    };
    let discipline: i16 = Individual::new(COMMANDER, "x").traits.discipline;
    // A leader within the gate: the rescue is first in the table and applies.
    let lenient = gated(LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least: Some(discipline),
        at_most: None,
    });
    assert_eq!(of_kind(&lenient, "regime_rescue").len(), 1);
    assert!(of_kind(&lenient, "regime_deferral").is_empty());
    // A leader outside the gate: the rescue is skipped and the next measure applies.
    let strict = gated(LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least: Some(discipline + 1),
        at_most: None,
    });
    assert!(of_kind(&strict, "regime_rescue").is_empty());
    let deferral = of_kind(&strict, "regime_deferral");
    assert_eq!(deferral.len(), 1);
    assert_eq!(deferral[0].inputs["skipped"][0]["measure"], "rescue");
    assert_eq!(deferral[0].inputs["skipped"][0]["reason"], "leader_gate");
}

#[test]
fn an_unsound_table_is_refused_when_the_run_is_created() {
    let f = fixture();
    let refuse = |edit: &dyn Fn(&mut RegimeConfig)| {
        let mut scenario = f.scenario.clone();
        let mut config = regime(vec![employer(
            "market",
            f.market,
            5_000,
            vec![defer(10_000)],
        )]);
        edit(&mut config);
        scenario.config.regime = Some(config);
        assert!(matches!(
            Runtime::new(scenario),
            Err(RuntimeError::InvalidConfig)
        ));
    };
    refuse(&|c| c.version = 2);
    refuse(&|c| c.period_ticks = 0);
    refuse(&|c| c.employers.clear());
    refuse(&|c| c.employers[0].id = "Not An Id".into());
    refuse(&|c| c.employers[0].account = AccountId(9_999));
    refuse(&|c| c.employers[0].account = f.wallet);
    refuse(&|c| c.employers[0].payroll_per_period = Quantity::ZERO);
    refuse(&|c| c.employers[0].measures.clear());
    refuse(&|c| c.employers[0].leader = Some(PersonId(9_999)));
    refuse(&|c| c.employers.push(c.employers[0].clone()));
    refuse(&|c| c.employers[0].measures = vec![defer(0)]);
    // One table row per account.
    refuse(&|c| {
        let mut twin = c.employers[0].clone();
        twin.id = "twin".into();
        c.employers.push(twin);
    });
    // A rescue needs an issuer beside the employer, and a declared one.
    refuse(&|c| c.employers[0].measures = vec![rescue(f.escrow, 1_000, 1_000)]);
    refuse(&|c| {
        c.employers[0].account = f.court;
        c.employers[0].measures = vec![rescue(f.escrow, 1_000, 1_000)];
    });
}

#[test]
fn a_run_with_a_regime_replays_to_the_same_state() {
    let mut f = fixture();
    f.scenario.config.regime = Some(regime(vec![employer(
        "market",
        f.market,
        2_000,
        vec![defer(3_000)],
    )]));
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    drain_market(&mut runtime, &f);
    runtime.step_n(24).unwrap();
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

fn bounded(f: &Fixture, bound: WorkBound, measures: Vec<Measure>) -> Runtime {
    let mut scenario = f.scenario.clone();
    let mut market = employer("market", f.market, 2_000, measures);
    market.work_bound = Some(bound);
    scenario.config.regime = Some(regime(vec![market]));
    Runtime::new(scenario).unwrap()
}

fn bound(positions: u32, draw: i64, floor: i64, over_limit: OverLimit) -> WorkBound {
    WorkBound {
        positions,
        reserve_draw_per_period: q(draw),
        reserve_floor: q(floor),
        over_limit,
        vacancies: Vacancies::StableOrder,
        retained_share_ppm: 0,
    }
}

/// The workers the market paid in cash, one entry per job, as settled.
fn hired(runtime: &Runtime, f: &Fixture) -> Vec<PersonId> {
    let world = runtime.world();
    world
        .receipts()
        .iter()
        .filter(|receipt| {
            receipt.intent.kind == fde_core::people::ActionKind::Work
                && receipt.deferred.is_empty()
                && world.action_bindings().iter().any(|binding| {
                    binding.actor == receipt.intent.actor
                        && binding.action_id == receipt.intent.action_id
                        && binding.payout_accounts.contains(&f.market)
                })
        })
        .map(|receipt| receipt.intent.actor)
        .collect()
}

fn jobs_per_worker(hired: &[PersonId]) -> std::collections::BTreeMap<PersonId, usize> {
    let mut jobs = std::collections::BTreeMap::new();
    for worker in hired {
        *jobs.entry(*worker).or_default() += 1;
    }
    jobs
}

/// One funded position per period. In stable order the same worker takes it
/// whenever willing; with the declared queue the one who waited longest does.
#[test]
fn a_declared_queue_gives_the_vacancy_to_whoever_waited_longest() {
    let f = fixture();
    let one = bound(1, 50_000, 0, OverLimit::Refuse);
    let mut stable = bounded(&f, one, vec![]);
    let mut queued = bounded(
        &f,
        WorkBound {
            vacancies: Vacancies::LongestWaiting,
            ..one
        },
        vec![],
    );
    stable.step_n(120).unwrap();
    queued.step_n(120).unwrap();
    let (stable_jobs, queued_jobs) = (
        jobs_per_worker(&hired(&stable, &f)),
        jobs_per_worker(&hired(&queued, &f)),
    );
    let total = |jobs: &std::collections::BTreeMap<PersonId, usize>| jobs.values().sum::<usize>();
    assert!(total(&queued_jobs) >= 10, "{queued_jobs:?}");
    let spread = |jobs: &std::collections::BTreeMap<PersonId, usize>| {
        jobs.values().max().unwrap() - jobs.values().min().unwrap()
    };
    assert!(
        stable_jobs.len() < queued_jobs.len() || spread(&stable_jobs) > spread(&queued_jobs),
        "stable {stable_jobs:?}, queued {queued_jobs:?}"
    );
    assert!(queued_jobs.len() >= 4, "{queued_jobs:?}");
    assert!(spread(&queued_jobs) <= 2, "{queued_jobs:?}");
    // Nobody is hired again while a colleague hired longer ago was passed over
    // by more than one round.
    let order = hired(&queued, &f);
    for window in order.windows(queued_jobs.len()) {
        let distinct: std::collections::BTreeSet<_> = window.iter().collect();
        assert!(
            distinct.len() + 1 >= window.len(),
            "a round repeats workers: {window:?}"
        );
    }
    // The queue's place is canonical state, absent when no queue is declared.
    let save = |runtime: &Runtime| -> serde_json::Value {
        serde_json::from_str(&runtime.save_json().unwrap()).unwrap()
    };
    assert!(save(&stable)["canonical"].get("regime_queue").is_none());
    let place = &save(&queued)["canonical"]["regime_queue"]["market"];
    // It names the worker hired last: the last one paid, or one still at work.
    let place = PersonId(place.as_u64().expect("a place in the queue"));
    assert!(
        order.last() == Some(&place) || queued.world().people()[&place].activity.is_some(),
        "{place:?} after {order:?}"
    );
    assert_eq!(
        save(&queued)["canonical"]["config"]["regime"]["employers"][0]["work_bound"]["vacancies"],
        json!("longest_waiting")
    );
    assert!(
        save(&stable)["canonical"]["config"]["regime"]["employers"][0]["work_bound"]
            .get("vacancies")
            .is_none()
    );
}

/// A run with a queue continues from a save exactly as it would have run on.
#[test]
fn a_queued_run_resumes_from_a_save() {
    let f = fixture();
    let queue = WorkBound {
        vacancies: Vacancies::LongestWaiting,
        ..bound(1, 50_000, 0, OverLimit::Refuse)
    };
    let mut straight = bounded(&f, queue, vec![]);
    straight.step_n(40).unwrap();
    let mut resumed = Runtime::load_json(&straight.save_json().unwrap()).unwrap();
    straight.step_n(40).unwrap();
    resumed.step_n(40).unwrap();
    assert_eq!(
        straight.state_hash().unwrap(),
        resumed.state_hash().unwrap()
    );
    assert_eq!(hired(&straight, &f), hired(&resumed, &f));
}

/// simul-tick S2: under `shuffled` the one vacancy goes to whoever comes
/// first in the tick's drawn order, so stable order no longer favours the
/// lowest id; the declared queue still gives it to whoever waited longest,
/// "after the last hired" being read in the drawn order.
#[test]
fn under_shuffled_the_vacancy_follows_the_drawn_order_and_the_queue_still_rotates() {
    let f = fixture();
    let one = bound(1, 50_000, 0, OverLimit::Refuse);
    let run = |bound: WorkBound, pipeline: fde_runtime::Pipeline| {
        let mut scenario = f.scenario.clone();
        scenario.config.pipeline = pipeline;
        let mut market = employer("market", f.market, 2_000, vec![]);
        market.work_bound = Some(bound);
        scenario.config.regime = Some(regime(vec![market]));
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(120).unwrap();
        runtime
    };
    let queue = WorkBound {
        vacancies: Vacancies::LongestWaiting,
        ..one
    };
    let spread = |jobs: &std::collections::BTreeMap<PersonId, usize>| {
        jobs.values().max().unwrap() - jobs.values().min().unwrap()
    };
    let sequential = jobs_per_worker(&hired(&run(one, fde_runtime::Pipeline::Sequential), &f));
    let drawn = run(one, fde_runtime::Pipeline::Shuffled);
    let drawn_jobs = jobs_per_worker(&hired(&drawn, &f));
    // Stable order: more people get the vacancy than by ascending id.
    assert!(
        drawn_jobs.len() > sequential.len(),
        "sequential {sequential:?}, shuffled {drawn_jobs:?}"
    );

    let queued = run(queue, fde_runtime::Pipeline::Shuffled);
    let queued_jobs = jobs_per_worker(&hired(&queued, &f));
    assert!(queued_jobs.values().sum::<usize>() >= 10, "{queued_jobs:?}");
    assert!(queued_jobs.len() >= 4, "{queued_jobs:?}");
    // The queue evens the jobs out more than the draw alone does.
    assert!(
        spread(&queued_jobs) <= spread(&drawn_jobs),
        "queued {queued_jobs:?}, drawn {drawn_jobs:?}"
    );
    // It resumes from a save exactly.
    let mut scenario = f.scenario.clone();
    scenario.config.pipeline = fde_runtime::Pipeline::Shuffled;
    let mut market = employer("market", f.market, 2_000, vec![]);
    market.work_bound = Some(queue);
    scenario.config.regime = Some(regime(vec![market]));
    let mut straight = Runtime::new(scenario).unwrap();
    straight.step_n(40).unwrap();
    let mut resumed = Runtime::load_json(&straight.save_json().unwrap()).unwrap();
    straight.step_n(80).unwrap();
    resumed.step_n(80).unwrap();
    assert_eq!(resumed.save_json().unwrap(), straight.save_json().unwrap());
    assert_eq!(hired(&straight, &f), hired(&queued, &f));
}

/// An employer that lost its cash keeps the declared share of each period's
/// revenue out of its wage allowance until it holds its payroll and what it
/// owes; then the allowance is the whole revenue again.
#[test]
fn a_bound_in_distress_keeps_its_declared_share_of_revenue() {
    let f = fixture();
    let plain = bound(50, 0, 0, OverLimit::Refuse);
    let keeping = WorkBound {
        retained_share_ppm: 250_000,
        ..plain
    };
    let run = |bound: WorkBound| {
        let mut runtime = bounded(&f, bound, vec![]);
        drain_market(&mut runtime, &f);
        runtime.step_n(160).unwrap();
        runtime
    };
    let (plain, keeping) = (run(plain), run(keeping));
    let mut kept = 0;
    let mut released = 0;
    for event in of_kind(&keeping, "regime_allowance") {
        let field = |name: &str| event.inputs[name].as_i64().unwrap();
        let short = field("available") < field("payroll_per_period") + field("owed");
        let expected = if short { field("revenue") / 4 } else { 0 };
        // Credits are kept to the hundredth.
        assert_eq!(field("retained"), expected - expected % 10, "{event:?}");
        assert_eq!(
            field("amount"),
            field("revenue") - field("retained") + field("reserve_draw")
        );
        if field("retained") > 0 {
            kept += 1;
        } else if !short {
            released += 1;
        }
    }
    assert!(kept > 0, "nothing was kept");
    assert!(released > 0, "the payroll was never held again");
    assert!(
        of_kind(&plain, "regime_allowance")
            .iter()
            .all(|event| event.inputs.get("retained").is_none())
    );
    assert!(available(&keeping, f.market) >= 2_000);
    assert!(available(&keeping, f.market) > available(&plain, f.market));
    // Declared configuration, absent while nothing is kept.
    let bound_of = |runtime: &Runtime| -> serde_json::Value {
        let save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
        save["canonical"]["config"]["regime"]["employers"][0]["work_bound"].clone()
    };
    assert_eq!(bound_of(&keeping)["retained_share_ppm"], json!(250_000));
    assert!(bound_of(&plain).get("retained_share_ppm").is_none());
    let loaded = Runtime::load_json(&keeping.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), keeping.state_hash().unwrap());
}

/// Credits people paid into `account` in ledger rows after `after`.
fn sales(runtime: &Runtime, account: AccountId, after: u64) -> (i64, u64) {
    let economy = runtime.world().economy();
    let mut total = 0;
    for row in economy.ledger.iter().filter(|row| row.id.0 > after) {
        let from_person = row
            .from
            .is_some_and(|from| matches!(economy.accounts[&from].owner, AccountOwner::Person(_)));
        if row.to == Some(account) && row.resource == CREDITS && from_person {
            total += row.quantity.scaled();
        }
    }
    (total, economy.ledger.last().map_or(0, |row| row.id.0))
}

#[test]
fn each_period_the_allowance_is_last_periods_sales_within_the_positions() {
    let f = fixture();
    let mut runtime = bounded(&f, bound(2, 0, 0, OverLimit::Refuse), vec![]);
    let mut mark = 0;
    for period in 1..=5 {
        // The phase runs before the tick's decisions: measure what it saw.
        runtime.step_n(3).unwrap();
        let (expected, _) = sales(&runtime, f.market, mark);
        runtime.step_n(1).unwrap();
        let event = *of_kind(&runtime, "regime_allowance").last().unwrap();
        assert_eq!(event.rule_id, "runtime.regime.v1");
        assert_eq!(event.inputs["employer"], "market");
        assert_eq!(event.inputs["positions"], json!(2));
        assert_eq!(event.inputs["reserve_draw"], json!(0));
        let revenue = event.inputs["revenue"].as_i64().unwrap();
        assert_eq!(event.inputs["amount"], json!(revenue));
        assert!(
            revenue >= expected,
            "period {period}: {revenue} < {expected}"
        );
        mark = event.inputs["ledger_mark"].as_u64().unwrap();
        // Everything it saw up to its mark, and nothing twice.
        let record = runtime.world().wage_allowances().last().unwrap();
        assert_eq!(record.input.account, f.market);
        let terms = record.input.terms.unwrap();
        assert_eq!((terms.amount.scaled(), terms.payouts), (revenue, 2));
    }
    assert_eq!(of_kind(&runtime, "regime_allowance").len(), 5);
    let total: i64 = of_kind(&runtime, "regime_allowance")
        .iter()
        .map(|event| event.inputs["revenue"].as_i64().unwrap())
        .sum();
    assert_eq!(
        total,
        sales(&runtime, f.market, 0).0 - sales(&runtime, f.market, mark).0
    );
    // No period bought more work than its allowance.
    for record in runtime.world().wage_allowances() {
        let terms = record.input.terms.unwrap();
        assert!(record.used_payouts <= terms.payouts);
        assert!(record.used_amount <= terms.amount);
    }
    let save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(save["canonical"]["regime_marks"]["market"], json!(mark));
}

#[test]
fn the_reserve_is_drawn_only_above_its_floor() {
    let f = fixture();
    let held = f
        .scenario
        .world
        .economy()
        .try_available(f.market, CREDITS)
        .unwrap()
        .scaled();
    // Three credits per period, but only one credit sits above the floor.
    let mut runtime = bounded(
        &f,
        bound(50, 3_000, held - 1_000, OverLimit::Refuse),
        vec![],
    );
    runtime.step_n(4).unwrap();
    let event = of_kind(&runtime, "regime_allowance")[0];
    let available = event.inputs["available"].as_i64().unwrap();
    let above = (available - (held - 1_000)).max(0);
    let draw = event.inputs["reserve_draw"].as_i64().unwrap();
    assert_eq!(draw, above.min(3_000));
    assert_eq!(
        event.inputs["amount"].as_i64().unwrap(),
        event.inputs["revenue"].as_i64().unwrap() + draw
    );
}

#[test]
fn over_the_limit_a_refusing_table_offers_no_work_and_a_deferring_one_owes_it() {
    let f = fixture();
    // No positions at all: every job is over the limit.
    let mut refusing = bounded(&f, bound(0, 0, 0, OverLimit::Refuse), vec![]);
    refusing.step_n(24).unwrap();
    assert!(refusing.world().obligations().is_empty());
    assert!(refusing.world().wage_deferrals().is_empty());
    let paid = |runtime: &Runtime| {
        runtime
            .world()
            .wage_allowances()
            .iter()
            .map(|record| record.used_payouts)
            .sum::<u32>()
    };
    assert_eq!(paid(&refusing), 0);

    let deferring = OverLimit::Defer {
        max_owed: q(1_000_000),
        due_after_ticks: 8,
        interest: None,
        above_floor_only: false,
    };
    let mut owing = bounded(&f, bound(0, 0, 0, deferring), vec![]);
    owing.step_n(24).unwrap();
    assert_eq!(paid(&owing), 0);
    let declared = of_kind(&owing, "regime_deferral");
    assert_eq!(declared.len(), 1);
    assert_eq!(declared[0].inputs["action"], "declared");
    assert_eq!(declared[0].inputs["reason"], "work_bound");
    assert!(
        wage_debt(&owing, f.market) > 0,
        "work over the limit is owed"
    );
}

#[test]
fn a_deferring_bound_stops_at_its_debt_ceiling() {
    let f = fixture();
    let deferring = OverLimit::Defer {
        max_owed: q(2_000),
        due_after_ticks: 8,
        interest: None,
        above_floor_only: false,
    };
    let mut runtime = bounded(&f, bound(0, 0, 0, deferring), vec![]);
    runtime.step_n(40).unwrap();
    let withdrawn = of_kind(&runtime, "regime_deferral")
        .into_iter()
        .find(|event| event.inputs["action"] == "withdrawn")
        .expect("the ceiling ends the deferral");
    assert_eq!(withdrawn.inputs["reason"], "debt_ceiling");
    let owed = wage_debt(&runtime, f.market);
    runtime.step_n(12).unwrap();
    assert_eq!(
        wage_debt(&runtime, f.market),
        owed,
        "no new debt past the ceiling"
    );
}

/// A table may let its employer owe work only while its reserve is whole:
/// below the floor the work beyond the bound is refused and nothing is added
/// to what it owes.
#[test]
fn a_reserve_backed_deferral_ends_below_the_floor() {
    let f = fixture();
    let held = available(
        &bounded(&f, bound(0, 0, 0, OverLimit::Refuse), vec![]),
        f.market,
    );
    let backed = |floor: i64| {
        bound(
            0,
            0,
            floor,
            OverLimit::Defer {
                max_owed: q(1_000_000),
                due_after_ticks: 8,
                interest: None,
                above_floor_only: true,
            },
        )
    };
    // Never whole: nothing is ever owed.
    let mut short = bounded(&f, backed(held * 4), vec![]);
    short.step_n(24).unwrap();
    assert!(short.world().wage_deferrals().is_empty());
    assert_eq!(wage_debt(&short, f.market), 0);
    // Whole, then drained: the deferral is withdrawn and the debt stops growing.
    let mut runtime = bounded(&f, backed(held / 2), vec![]);
    runtime.step_n(24).unwrap();
    assert!(wage_debt(&runtime, f.market) > 0);
    drain_market(&mut runtime, &f);
    runtime.step_n(8).unwrap();
    let withdrawn = of_kind(&runtime, "regime_deferral")
        .into_iter()
        .find(|event| event.inputs["action"] == "withdrawn")
        .expect("the deferral ends below the floor");
    assert_eq!(withdrawn.inputs["reason"], "below_reserve_floor");
    let owed = wage_debt(&runtime, f.market);
    runtime.step_n(12).unwrap();
    assert!(wage_debt(&runtime, f.market) <= owed, "no new debt");
    let save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(
        save["canonical"]["config"]["regime"]["employers"][0]["work_bound"]["over_limit"]["above_floor_only"],
        json!(true)
    );
}

#[test]
fn an_unsound_work_bound_is_refused() {
    let f = fixture();
    let refuse = |bound: WorkBound, measures: Vec<Measure>| {
        let mut scenario = f.scenario.clone();
        let mut market = employer("market", f.market, 2_000, measures);
        market.work_bound = Some(bound);
        scenario.config.regime = Some(regime(vec![market]));
        assert!(matches!(
            Runtime::new(scenario),
            Err(RuntimeError::InvalidConfig)
        ));
    };
    refuse(bound(10_001, 0, 0, OverLimit::Refuse), vec![]);
    refuse(
        WorkBound {
            retained_share_ppm: 1_000_001,
            ..bound(1, 0, 0, OverLimit::Refuse)
        },
        vec![],
    );
    let no_ceiling = OverLimit::Defer {
        max_owed: Quantity::ZERO,
        due_after_ticks: 8,
        interest: None,
        above_floor_only: false,
    };
    refuse(bound(1, 0, 0, no_ceiling), vec![]);
    // One source of deferral per employer.
    let deferring = OverLimit::Defer {
        max_owed: q(1_000),
        due_after_ticks: 8,
        interest: None,
        above_floor_only: false,
    };
    refuse(bound(1, 0, 0, deferring), vec![defer(1_000)]);
    // Without a bound an employer still needs a measure.
    let mut scenario = f.scenario.clone();
    scenario.config.regime = Some(regime(vec![employer("market", f.market, 2_000, vec![])]));
    assert!(matches!(
        Runtime::new(scenario),
        Err(RuntimeError::InvalidConfig)
    ));
}

#[test]
fn a_bounded_run_replays_to_the_same_state() {
    let f = fixture();
    let mut runtime = bounded(&f, bound(1, 500, 0, OverLimit::Refuse), vec![defer(3_000)]);
    runtime.step_n(24).unwrap();
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// Found by the 1,000-tick runs: an employer holding less than its floor
/// draws nothing; the run does not stop.
#[test]
fn an_employer_below_its_reserve_floor_draws_nothing() {
    let f = fixture();
    let held = f
        .scenario
        .world
        .economy()
        .try_available(f.market, CREDITS)
        .unwrap()
        .scaled();
    let mut runtime = bounded(&f, bound(50, 3_000, held * 2, OverLimit::Refuse), vec![]);
    runtime.step_n(8).unwrap();
    for event in of_kind(&runtime, "regime_allowance") {
        assert_eq!(event.inputs["reserve_draw"], json!(0));
        assert_eq!(event.inputs["amount"], event.inputs["revenue"]);
    }
    assert_eq!(of_kind(&runtime, "regime_allowance").len(), 2);
}

fn revise(runtime: &mut Runtime, id: &str, revision: u64, config: RegimeConfig) {
    let command = Command::new(
        id,
        runtime,
        CommandPayload::SetRegime {
            revision,
            config: Box::new(config),
        },
    );
    runtime.enqueue(command).unwrap();
}

fn status(runtime: &Runtime, id: &str) -> CommandStatus {
    runtime
        .input_log()
        .iter()
        .find(|record| record.command.command_id == id)
        .unwrap()
        .outcome
        .status
}

/// The regime table is revisable only by an audited, replayable command; the
/// revised table governs from the employer's next turn.
#[test]
fn a_regime_revision_is_audited_and_governs_the_next_turn() {
    let f = fixture();
    let mut runtime = bounded(&f, bound(2, 0, 0, OverLimit::Refuse), vec![]);
    runtime.step_n(5).unwrap();
    assert_eq!(runtime.regime_revision(), 0);
    let unrevised: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert!(unrevised["canonical"].get("regime_revision").is_none());
    assert_eq!(
        of_kind(&runtime, "regime_allowance").last().unwrap().inputs["positions"],
        json!(2)
    );

    let mut revised = runtime.config().regime.clone().unwrap();
    revised.employers[0].work_bound = Some(bound(1, 750, 0, OverLimit::Refuse));
    revised.employers[0].payroll_per_period = q(3_000);
    revise(&mut runtime, "one-position", 1, revised.clone());
    runtime.step().unwrap();
    assert_eq!(status(&runtime, "one-position"), CommandStatus::Applied);
    assert_eq!(runtime.regime_revision(), 1);
    assert_eq!(runtime.config().regime.as_ref(), Some(&revised));
    let applied = runtime
        .events()
        .iter()
        .find(|event| event.kind == "command_applied" && event.inputs["result"]["revision"] == 1)
        .expect("the revision is an audited event");
    let result = &applied.inputs["result"];
    assert_eq!(
        result["before"]["employers"][0]["work_bound"]["positions"],
        2
    );
    assert_eq!(
        result["after"]["employers"][0]["work_bound"]["positions"],
        1
    );
    assert!(applied.effects.iter().any(|change| {
        change.path == "/runtime/config/regime/employers/0/work_bound/positions"
    }));

    let applied_id = applied.id;
    runtime.step_n(4).unwrap();
    let turn = of_kind(&runtime, "regime_allowance");
    assert_eq!(turn.last().unwrap().inputs["positions"], json!(1));
    assert!(turn.last().unwrap().id > applied_id);

    let save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(save["canonical"]["regime_revision"], 1);
    let mut restored = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    runtime.step_n(4).unwrap();
    restored.step_n(4).unwrap();
    assert_eq!(
        restored.state_hash().unwrap(),
        runtime.state_hash().unwrap()
    );
}

#[test]
fn invalid_regime_revisions_are_rejected_without_change() {
    let f = fixture();
    let mut runtime = bounded(&f, bound(2, 0, 0, OverLimit::Refuse), vec![]);
    runtime.step_n(4).unwrap();
    let current = runtime.config().regime.clone().unwrap();
    let edit = |change: &dyn Fn(&mut RegimeConfig)| {
        let mut config = current.clone();
        change(&mut config);
        config
    };
    let cases: Vec<(&str, u64, RegimeConfig)> = vec![
        ("skipped revision", 2, current.clone()),
        ("stale revision", 0, current.clone()),
        ("invalid period", 1, edit(&|c| c.period_ticks = 0)),
        (
            "invalid bound",
            1,
            edit(&|c| c.employers[0].work_bound = Some(bound(10_001, 0, 0, OverLimit::Refuse))),
        ),
        (
            "an employer cannot be removed",
            1,
            edit(&|c| c.employers.clear()),
        ),
        (
            "an employer cannot be renamed",
            1,
            edit(&|c| c.employers[0].id = "other".into()),
        ),
        (
            "the employer account is fixed",
            1,
            edit(&|c| c.employers[0].account = f.court),
        ),
        (
            "an employer cannot be added",
            1,
            edit(&|c| {
                c.employers
                    .push(employer("court", f.court, 2_000, vec![defer(1_000)]))
            }),
        ),
    ];
    for (index, (name, revision, config)) in cases.into_iter().enumerate() {
        let id = format!("bad-{index}");
        revise(&mut runtime, &id, revision, config);
        runtime.step().unwrap();
        assert_eq!(status(&runtime, &id), CommandStatus::Rejected, "{name}");
        assert_eq!(runtime.config().regime.as_ref(), Some(&current), "{name}");
        assert_eq!(runtime.regime_revision(), 0, "{name}");
    }

    // A run that declared no regime cannot gain one by revision.
    let mut plain = Runtime::new(f.scenario.clone()).unwrap();
    revise(&mut plain, "late", 1, current.clone());
    plain.step().unwrap();
    assert_eq!(status(&plain, "late"), CommandStatus::Rejected);
    assert!(plain.config().regime.is_none());
}
