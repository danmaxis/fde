//! Circulation diagnosis (plan of 2026-12-01): who is paid for work and who can
//! buy at the market, turn by turn. Cash-paid work is read from settlement
//! receipts, so a repaid wage debt is never mistaken for a wage.
use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    economy::{AccountId, AccountOwner},
    people::{ActionKind, Decision, Need},
    world::{InterestRule, SettlementReceipt, World},
};
use fde_runtime::{
    Command, CommandPayload, Employer, LaboratoryKind, LaboratoryOptions, Measure, OverLimit,
    RegimeConfig, Retention, Runtime, Scenario, Vacancies,
};
use fde_types::{PersonId, Quantity, ResourceId};
use serde_json::json;

const CREDITS: ResourceId = ResourceId(1);

fn q(scaled: i64) -> Quantity {
    Quantity::from_scaled(scaled).unwrap()
}

/// `(actor, action)` pairs whose payout comes from `payer`.
fn jobs_of(world: &World, payer: AccountId) -> BTreeSet<(PersonId, u64)> {
    world
        .action_bindings()
        .iter()
        .filter(|binding| binding.payout_accounts.contains(&payer))
        .map(|binding| (binding.actor, binding.action_id))
        .collect()
}

/// Work `payer` paid in cash and work it owes, among `receipts`.
fn paid_work<'a>(
    receipts: impl IntoIterator<Item = &'a SettlementReceipt>,
    jobs: &BTreeSet<(PersonId, u64)>,
) -> (Vec<PersonId>, Vec<PersonId>) {
    let (mut cash, mut owed) = (Vec::new(), Vec::new());
    for receipt in receipts {
        let intent = &receipt.intent;
        if intent.kind != ActionKind::Work || !jobs.contains(&(intent.actor, intent.action_id)) {
            continue;
        }
        if receipt.deferred.is_empty() {
            cash.push(intent.actor);
        } else {
            owed.push(intent.actor);
        }
    }
    (cash, owed)
}

fn available(world: &World, account: AccountId, resource: ResourceId) -> i64 {
    world
        .economy()
        .try_available(account, resource)
        .map_or(0, |held| held.scaled())
}

fn market_of(scenario: &Scenario) -> AccountId {
    let prices = scenario.config.prices.as_ref().unwrap();
    prices
        .markets
        .iter()
        .find(|market| market.id == "market")
        .unwrap()
        .stock
}

/// A drained employer defers wages, is refunded and repays: the repayment
/// moves credits from the employer to a resident but is no cash-paid work.
#[test]
fn a_repaid_wage_debt_is_not_counted_as_cash_paid_work() {
    let mut scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeRegional,
        1517,
        LaboratoryOptions {
            population: 8,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    let market = market_of(&scenario);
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
    scenario.config.regime = Some(RegimeConfig {
        version: 1,
        period_ticks: 4,
        employers: vec![Employer {
            id: "market".into(),
            account: market,
            resource: CREDITS,
            payroll_per_period: q(20_000),
            leader: None,
            measures: vec![Measure::DeferWages {
                max_owed: q(1_000_000),
                due_after_ticks: 8,
                interest: Some(InterestRule {
                    rate_ppm: 50_000,
                    period_ticks: 4,
                }),
                leader_gate: None,
            }],
            work_bound: None,
        }],
        tax: None,
        lenders: vec![],
        recovery: vec![],
        offences: None,
        disregard: Vec::new(),
        allegiance: None,
        investigators: vec![],
    });
    let mut runtime = Runtime::new(scenario).unwrap();
    let transfer = |runtime: &mut Runtime, id: &str, from, to, amount| {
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
    };
    let held = available(runtime.world(), market, CREDITS);
    transfer(&mut runtime, "drain", market, wallet, held);
    runtime.step_n(20).unwrap();
    transfer(&mut runtime, "refund", wallet, market, held);
    runtime.step_n(12).unwrap();

    let world = runtime.world();
    let jobs = jobs_of(world, market);
    let (cash, owed) = paid_work(world.receipts(), &jobs);
    assert!(!owed.is_empty(), "some work was done on credit");
    assert!(
        !cash.is_empty(),
        "and some was paid in cash after the refund"
    );
    let repaid = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_repayment")
        .count();
    assert!(repaid > 0, "the debt was repaid in part");
    let works = world
        .receipts()
        .iter()
        .filter(|receipt| receipt.intent.kind == ActionKind::Work)
        .filter(|receipt| jobs.contains(&(receipt.intent.actor, receipt.intent.action_id)))
        .count();
    assert_eq!(cash.len() + owed.len(), works);
    // Counting credit flows from the employer to residents would count more.
    let flows = world
        .economy()
        .ledger
        .iter()
        .filter(|row| row.resource == CREDITS && row.from == Some(market))
        .filter(|row| {
            row.to.is_some_and(|to| {
                matches!(world.economy().accounts[&to].owner, AccountOwner::Person(_))
            })
        })
        .count();
    assert!(
        flows > cash.len() + 1,
        "the drain and the repayments are flows too: {flows} flows, {} cash jobs",
        cash.len()
    );
}

#[derive(Default)]
struct Turn {
    work_selected: usize,
    work_lost_on_score: usize,
    work_rejected: BTreeMap<String, usize>,
    work_not_offered: usize,
    food_selected: usize,
    food_lost_on_score: usize,
    food_rejected: BTreeMap<String, usize>,
    busy: usize,
    cash_paid: Vec<u64>,
    owed: Vec<u64>,
    selected: BTreeMap<String, usize>,
}

/// One line per regime turn of the market employer: the allowance and its use,
/// the wage and the food price, who was paid, and why the others were not.
#[test]
#[ignore = "explicit circulation trace"]
fn circulation_trace() {
    let ticks: u64 = std::env::var("FDE_TRACE_TICKS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1_000);
    let seed: u64 = std::env::var("FDE_TRACE_SEED")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1517);
    let kind = match std::env::var("FDE_TRACE_KIND").as_deref() {
        Ok("flexible") => LaboratoryKind::DailyLifeCirculationFlexible,
        _ => LaboratoryKind::DailyLifeCirculationResolute,
    };
    let mut scenario = Scenario::laboratory_of_kind(
        kind,
        seed,
        LaboratoryOptions {
            population: 30,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    scenario.config.retention = Some(Retention {
        seal_every_ticks: 8,
        keep_ticks: 16,
        fold_world: true,
    });
    if std::env::var("FDE_TRACE_QUEUE").is_ok() {
        for employer in &mut scenario.config.regime.as_mut().unwrap().employers {
            if let Some(bound) = &mut employer.work_bound {
                bound.vacancies = Vacancies::LongestWaiting;
            }
        }
    }
    let market = market_of(&scenario);
    let period = scenario.config.regime.as_ref().unwrap().period_ticks;
    let mut runtime = Runtime::new(scenario).unwrap();
    let jobs = jobs_of(runtime.world(), market);
    let workers: BTreeSet<PersonId> = jobs.iter().map(|(actor, _)| *actor).collect();
    let work_of: BTreeMap<PersonId, u64> = jobs.iter().copied().collect();
    let kind_of: BTreeMap<u64, ActionKind> = runtime
        .world()
        .action_config()
        .templates
        .iter()
        .map(|template| (template.action_id, template.kind))
        .collect();
    let wallets: BTreeMap<PersonId, AccountId> = workers
        .iter()
        .map(|actor| {
            (
                *actor,
                runtime.world().actor_binding_of(*actor).unwrap().account,
            )
        })
        .collect();
    println!(
        "{}",
        json!({"kind": format!("{kind:?}"), "seed": seed, "market": market.0,
               "workers": workers.iter().map(|p| p.0).collect::<Vec<_>>()})
    );
    let mut turn = Turn::default();
    let mut allowance = json!(null);
    for tick in 1..=ticks {
        let step = runtime.step().unwrap();
        let world = runtime.world();
        for event in &step.events {
            if event.kind == "regime_allowance" && event.inputs["employer"] == "market" {
                allowance = event.inputs.clone();
            }
            let Some(actor) = event.actor.filter(|actor| workers.contains(actor)) else {
                continue;
            };
            if event.kind == "decision_skipped" {
                turn.busy += 1;
                continue;
            }
            if event.kind != "decision" {
                continue;
            }
            let decision: Decision = serde_json::from_value(event.inputs.clone()).unwrap();
            let chosen = decision.selected.as_ref().map(|intent| intent.kind);
            *turn
                .selected
                .entry(chosen.map_or("none".into(), |kind| format!("{kind:?}")))
                .or_default() += 1;
            let work = work_of[&actor];
            if chosen == Some(ActionKind::Work) {
                turn.work_selected += 1;
            } else if decision.scores.iter().any(|score| score.action_id == work) {
                turn.work_lost_on_score += 1;
            } else if let Some(rejected) = decision
                .rejected
                .iter()
                .find(|rejected| rejected.action_id == work)
            {
                *turn
                    .work_rejected
                    .entry(format!("{:?}", rejected.reason))
                    .or_default() += 1;
            } else {
                turn.work_not_offered += 1;
            }
            let is_food = |id: u64| kind_of.get(&id) == Some(&ActionKind::PurchaseFood);
            if chosen == Some(ActionKind::PurchaseFood) {
                turn.food_selected += 1;
            } else if decision.scores.iter().any(|score| is_food(score.action_id)) {
                turn.food_lost_on_score += 1;
            } else if let Some(rejected) = decision
                .rejected
                .iter()
                .find(|rejected| is_food(rejected.action_id))
            {
                *turn
                    .food_rejected
                    .entry(format!("{:?}", rejected.reason))
                    .or_default() += 1;
            }
        }
        let settled = world
            .receipts()
            .iter()
            .rev()
            .take_while(|receipt| receipt.settled_at.get() == tick);
        let (cash, owed) = paid_work(settled, &jobs);
        turn.cash_paid.extend(cash.iter().map(|actor| actor.0));
        turn.owed.extend(owed.iter().map(|actor| actor.0));
        if tick % period != 0 {
            continue;
        }
        let record = world
            .wage_allowances()
            .iter()
            .rev()
            .find(|record| record.input.account == market);
        let template = |kind: ActionKind| {
            let ids: BTreeSet<u64> = world
                .action_bindings()
                .iter()
                .filter(|binding| workers.contains(&binding.actor))
                .map(|binding| binding.action_id)
                .collect();
            world
                .action_config()
                .templates
                .iter()
                .find(|template| template.kind == kind && ids.contains(&template.action_id))
                .cloned()
        };
        let wage = template(ActionKind::Work)
            .and_then(|template| template.payouts.first().map(|flow| flow.amount.scaled()));
        let price = template(ActionKind::PurchaseFood).map(|template| {
            template
                .costs
                .iter()
                .map(|cost| (cost.resource.0, cost.amount.scaled()))
                .collect::<Vec<_>>()
        });
        let held: Vec<i64> = wallets
            .values()
            .map(|wallet| available(world, *wallet, CREDITS))
            .collect();
        let starving = workers
            .iter()
            .filter(|actor| world.people()[actor].needs[&Need::Satiety].get() == 0)
            .count();
        turn.cash_paid.sort_unstable();
        println!(
            "{}",
            json!({
                "tick": tick,
                "allowance": allowance,
                "used_amount": record.map(|record| record.used_amount.scaled()),
                "used_payouts": record.map(|record| record.used_payouts),
                "wage": wage, "food_price": price,
                "market_cash": available(world, market, CREDITS),
                "market_food": available(world, market, ResourceId(2)),
                "wallets_at_zero": held.iter().filter(|held| **held == 0).count(),
                "wallets_below_price": held.iter().filter(|held| **held < wage.unwrap_or(0)).count(),
                "wallet_total": held.iter().sum::<i64>(),
                "wallet_max": held.iter().max(),
                "satiety_zero": starving,
                "cash_paid": turn.cash_paid, "owed": turn.owed,
                "work": {"selected": turn.work_selected, "lost_on_score": turn.work_lost_on_score,
                         "rejected": turn.work_rejected, "not_offered": turn.work_not_offered},
                "food": {"selected": turn.food_selected, "lost_on_score": turn.food_lost_on_score,
                         "rejected": turn.food_rejected},
                "busy": turn.busy, "selected": turn.selected,
            })
        );
        turn = Turn::default();
        allowance = json!(null);
    }
}

const WINDOW: u64 = 250;
/// The tick at which the shocked runs lose the market employer's cash.
const SHOCK_AT: u64 = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Table {
    Flexible,
    Resolute,
    /// The resolute world with its regime table removed.
    NoRegime,
}

#[derive(Debug, Default)]
struct Window {
    cash_jobs: usize,
    owed_jobs: usize,
    purchases: usize,
    zero_satiety: usize,
    resident_ticks: usize,
    earners: BTreeSet<u64>,
    wage_debt: i64,
}

#[derive(Debug, Default)]
struct Outcome {
    label: String,
    windows: Vec<Window>,
    /// Ticks of the market employer's distress measures and blocks.
    deferrals: Vec<u64>,
    rescues: Vec<u64>,
    blocked: Vec<u64>,
    issued: i64,
    repaid: i64,
    debts_created: usize,
    /// Regime turns after tick 1,000 at which the market held less than its
    /// declared payroll, and at which a wage debt was past due.
    short_turns_late: usize,
    overdue_turns_late: usize,
    open_debt_at_end: i64,
    /// The regime turn since which the market has owed no wages, and the one
    /// since which it has held its payroll.
    debt_free_from: Option<u64>,
    payroll_held_from: Option<u64>,
    replayed: bool,
}

fn acceptance_run(
    table: Table,
    seed: u64,
    (queue, retained_share_ppm): (bool, u32),
    shock: bool,
    ticks: u64,
) -> Outcome {
    let kind = match table {
        Table::Flexible => LaboratoryKind::DailyLifeCirculationFlexible,
        Table::Resolute | Table::NoRegime => LaboratoryKind::DailyLifeCirculationResolute,
    };
    let mut scenario = Scenario::laboratory_of_kind(
        kind,
        seed,
        LaboratoryOptions {
            population: 30,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    scenario.config.retention = Some(Retention {
        seal_every_ticks: 8,
        keep_ticks: 16,
        fold_world: true,
    });
    // The default event budget covers about 1,000 ticks of this population.
    scenario.config.max_events *= 4;
    if table == Table::NoRegime {
        scenario.config.regime = None;
    } else if queue {
        for employer in &mut scenario.config.regime.as_mut().unwrap().employers {
            if let Some(bound) = &mut employer.work_bound {
                bound.vacancies = Vacancies::LongestWaiting;
                bound.retained_share_ppm = retained_share_ppm;
                if let OverLimit::Defer {
                    above_floor_only, ..
                } = &mut bound.over_limit
                {
                    *above_floor_only = retained_share_ppm > 0;
                }
            }
        }
    }
    let market = market_of(&scenario);
    let (period, payroll) = scenario.config.regime.as_ref().map_or((4, 0), |regime| {
        let employer = regime
            .employers
            .iter()
            .find(|employer| employer.account == market)
            .unwrap();
        (regime.period_ticks, employer.payroll_per_period.scaled())
    });
    let mut runtime = Runtime::new(scenario.clone()).unwrap();
    let jobs = jobs_of(runtime.world(), market);
    let workers: BTreeSet<PersonId> = jobs.iter().map(|(actor, _)| *actor).collect();
    let wallet = runtime
        .world()
        .actor_binding_of(*workers.first().unwrap())
        .unwrap()
        .account;
    let mut outcome = Outcome {
        label: format!(
            "{table:?} seed {seed} queue {queue} keeps {retained_share_ppm} ppm shock {shock}"
        ),
        ..Outcome::default()
    };
    let mut window = Window::default();
    for tick in 1..=ticks {
        if shock && tick == SHOCK_AT {
            let held = available(runtime.world(), market, CREDITS);
            let command = Command::new(
                "shock",
                &runtime,
                CommandPayload::Transfer {
                    from: market,
                    to: wallet,
                    resource: CREDITS,
                    amount: q(held),
                },
            );
            runtime.enqueue(command).unwrap();
        }
        let step = runtime.step().unwrap();
        let world = runtime.world();
        for event in &step.events {
            if !event.kind.starts_with("regime_") {
                continue;
            }
            let of_market = event.inputs["employer"] == "market";
            match event.kind.as_str() {
                "regime_deferral" if of_market && event.inputs["action"] == "declared" => {
                    outcome.deferrals.push(tick)
                }
                "regime_rescue" if of_market => {
                    outcome.rescues.push(tick);
                    outcome.issued += event.inputs["issued"].as_i64().unwrap_or(0);
                }
                "regime_blocked" if of_market => outcome.blocked.push(tick),
                "regime_repayment" if of_market => {
                    for paid in event.inputs["paid"].as_array().into_iter().flatten() {
                        outcome.repaid += paid["principal"].as_i64().unwrap_or(0)
                            + paid["interest"].as_i64().unwrap_or(0);
                    }
                }
                _ => {}
            }
        }
        for receipt in world
            .receipts()
            .iter()
            .rev()
            .take_while(|receipt| receipt.settled_at.get() == tick)
        {
            let intent = &receipt.intent;
            if !workers.contains(&intent.actor) {
                continue;
            }
            if intent.kind == ActionKind::PurchaseFood {
                window.purchases += 1;
            }
            if intent.kind == ActionKind::Work && jobs.contains(&(intent.actor, intent.action_id)) {
                if receipt.deferred.is_empty() {
                    window.cash_jobs += 1;
                    window.earners.insert(intent.actor.0);
                } else {
                    window.owed_jobs += 1;
                    outcome.debts_created += 1;
                }
            }
        }
        for person in world.people().values() {
            window.resident_ticks += 1;
            if person.needs[&Need::Satiety].get() == 0 {
                window.zero_satiety += 1;
            }
        }
        let debts = || {
            world.obligations().iter().filter(|debt| {
                debt.terms.debtor == market
                    && matches!(
                        debt.status,
                        fde_core::world::ObligationStatus::Open
                            | fde_core::world::ObligationStatus::Defaulted
                    )
            })
        };
        if tick % period == 0 {
            if debts().next().is_some() {
                outcome.debt_free_from = None;
            } else {
                outcome.debt_free_from.get_or_insert(tick);
            }
            if available(world, market, CREDITS) < payroll {
                outcome.payroll_held_from = None;
            } else {
                outcome.payroll_held_from.get_or_insert(tick);
            }
        }
        if tick > 1_000 && tick % period == 0 {
            if available(world, market, CREDITS) < payroll {
                outcome.short_turns_late += 1;
            }
            if debts().any(|debt| debt.terms.due_at.get() < tick) {
                outcome.overdue_turns_late += 1;
            }
        }
        if tick % WINDOW == 0 {
            window.wage_debt = debts()
                .map(|debt| {
                    debt.principal_outstanding.scaled() + debt.interest_outstanding.scaled()
                })
                .sum();
            outcome.open_debt_at_end = window.wage_debt;
            outcome.windows.push(std::mem::take(&mut window));
        }
    }
    let replayed = Runtime::replay(
        scenario,
        runtime.epoch(),
        runtime.input_log(),
        runtime.world().tick(),
    )
    .unwrap();
    outcome.replayed = replayed.state_hash().unwrap() == runtime.state_hash().unwrap();
    outcome
}

fn report(outcome: &Outcome) {
    println!(
        "{}",
        json!({
            "run": outcome.label,
            "cash_jobs": outcome.windows.iter().map(|w| w.cash_jobs).collect::<Vec<_>>(),
            "owed_jobs": outcome.windows.iter().map(|w| w.owed_jobs).collect::<Vec<_>>(),
            "purchases": outcome.windows.iter().map(|w| w.purchases).collect::<Vec<_>>(),
            "zero_satiety_ppm": outcome.windows.iter()
                .map(|w| w.zero_satiety * 1_000_000 / w.resident_ticks.max(1)).collect::<Vec<_>>(),
            "earners": outcome.windows.iter().map(|w| w.earners.len()).collect::<Vec<_>>(),
            "wage_debt": outcome.windows.iter().map(|w| w.wage_debt).collect::<Vec<_>>(),
            "deferrals": outcome.deferrals.len(), "rescues": outcome.rescues.len(),
            "last_rescue": outcome.rescues.last(), "last_deferral": outcome.deferrals.last(),
            "blocked": outcome.blocked.len(), "last_blocked": outcome.blocked.last(),
            "issued": outcome.issued, "repaid": outcome.repaid,
            "debts_created": outcome.debts_created,
            "short_turns_late": outcome.short_turns_late,
            "overdue_turns_late": outcome.overdue_turns_late,
            "open_debt_at_end": outcome.open_debt_at_end,
            "debt_free_from": outcome.debt_free_from,
            "payroll_held_from": outcome.payroll_held_from,
            "replayed": outcome.replayed,
        })
    );
}

/// The phase's exit gate (plan, "Exit gate"), for one seed. Every failed
/// condition is listed before the test fails.
#[test]
#[ignore = "explicit 2,000-tick circulation acceptance, one seed"]
fn circulation_acceptance() {
    let seed: u64 = std::env::var("FDE_ACCEPT_SEED")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1517);
    let queue = std::env::var("FDE_ACCEPT_STABLE_ORDER").is_err();
    // The candidate tables keep a quarter of revenue while in distress.
    let kept: u32 = std::env::var("FDE_ACCEPT_KEEP_PPM")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(250_000);
    let candidate = (queue, kept);
    let ticks = 2_000;
    // One shocked table alone, reported without judging it.
    if let Ok(only) = std::env::var("FDE_ACCEPT_ONLY") {
        let table = if only == "flexible" {
            Table::Flexible
        } else {
            Table::Resolute
        };
        report(&acceptance_run(table, seed, candidate, true, ticks));
        return;
    }
    let (reference, held, flexible, resolute, control) = std::thread::scope(|scope| {
        let reference =
            scope.spawn(move || acceptance_run(Table::Resolute, seed, (false, 0), false, 500));
        let held =
            scope.spawn(move || acceptance_run(Table::Resolute, seed, candidate, false, ticks));
        let flexible =
            scope.spawn(move || acceptance_run(Table::Flexible, seed, candidate, true, ticks));
        let resolute =
            scope.spawn(move || acceptance_run(Table::Resolute, seed, candidate, true, ticks));
        let control =
            scope.spawn(move || acceptance_run(Table::NoRegime, seed, (false, 0), true, ticks));
        (
            reference.join().unwrap(),
            held.join().unwrap(),
            flexible.join().unwrap(),
            resolute.join().unwrap(),
            control.join().unwrap(),
        )
    });
    for outcome in [&reference, &held, &flexible, &resolute, &control] {
        report(outcome);
    }
    let mut failed = Vec::new();
    let mut check = |ok: bool, what: String| {
        if !ok {
            failed.push(what);
        }
    };
    // Held-up activity, against the unshocked, unchanged run's ticks 251-500.
    let base_jobs = reference.windows[1].cash_jobs;
    for outcome in [&held, &flexible, &resolute] {
        let last: Vec<&Window> = outcome.windows.iter().rev().take(4).rev().collect();
        for (index, window) in last.iter().enumerate() {
            check(
                window.cash_jobs * 10 >= base_jobs * 8,
                format!(
                    "{}: window {} has {} cash jobs, under 80% of {base_jobs}",
                    outcome.label,
                    index + 5,
                    window.cash_jobs
                ),
            );
        }
        let (first, end) = (last[0], last[3]);
        check(
            end.cash_jobs * 10 >= first.cash_jobs * 9,
            format!(
                "{}: cash jobs fall {} -> {}",
                outcome.label, first.cash_jobs, end.cash_jobs
            ),
        );
        check(
            end.purchases * 10 >= first.purchases * 9,
            format!(
                "{}: purchases fall {} -> {}",
                outcome.label, first.purchases, end.purchases
            ),
        );
        check(
            end.zero_satiety * first.resident_ticks <= first.zero_satiety * end.resident_ticks,
            format!(
                "{}: resident-ticks at zero satiety rise {} -> {}",
                outcome.label, first.zero_satiety, end.zero_satiety
            ),
        );
        check(
            outcome.replayed,
            format!("{}: replay differs", outcome.label),
        );
    }
    // Recovered shock.
    for outcome in [&flexible, &resolute] {
        let distress = outcome.deferrals.len() + outcome.rescues.len() + outcome.debts_created;
        check(
            distress > 0,
            format!("{}: no distress observed", outcome.label),
        );
        let late = |ticks: &[u64]| ticks.iter().filter(|tick| **tick > 1_000).count();
        check(
            late(&outcome.rescues) == 0 && late(&outcome.blocked) == 0,
            format!("{}: rescued or blocked after tick 1,000", outcome.label),
        );
        check(
            outcome.short_turns_late == 0,
            format!(
                "{}: {} late turns under the payroll",
                outcome.label, outcome.short_turns_late
            ),
        );
        check(
            outcome.overdue_turns_late == 0,
            format!(
                "{}: {} late turns with overdue wage debt",
                outcome.label, outcome.overdue_turns_late
            ),
        );
        check(
            outcome.debts_created == 0 || outcome.repaid > 0,
            format!("{}: wage debt never repaid", outcome.label),
        );
    }
    check(
        flexible.rescues.len() != resolute.rescues.len()
            || flexible.debts_created != resolute.debts_created,
        "the two tables do not differ in rescue or wage debt".into(),
    );
    assert!(failed.is_empty(), "gate failed:\n{}", failed.join("\n"));
}
