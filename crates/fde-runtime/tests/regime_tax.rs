//! Circulation Part C: the regime table may declare a tax. Each period the
//! authority (the declared issuer) imposes on every resident a share of the
//! cash wages the table's employers paid them since the last turn, as a tax
//! debt in the obligations ledger. Residents pay what they hold, oldest debt
//! first; what they cannot pay stays owed on the declared terms. What was
//! collected is spent by the rule the table declares.
use fde_core::{
    economy::{AccountId, AccountOwner},
    world::{InterestRule, ObligationKind, ObligationStatus},
};
use fde_runtime::{
    CausalEvent, Command, CommandPayload, Employer, LaboratoryKind, LaboratoryOptions, Measure,
    OverLimit, RegimeConfig, Retention, Runtime, Scenario, TaxRule, TaxSpending, WorkBound,
};
use fde_types::{Quantity, ResourceId};

const CREDITS: ResourceId = ResourceId(1);

fn q(scaled: i64) -> Quantity {
    Quantity::from_scaled(scaled).unwrap()
}

struct Fixture {
    scenario: Scenario,
    /// The market site's and the court site's employer accounts.
    market: AccountId,
    court: AccountId,
    /// The authority's accounts, one beside each of the two employers.
    offices: Vec<AccountId>,
}

/// The circulation world: it declares an issuer whose owner has an account
/// at the market site and one at the court site. Its own table is replaced
/// by each test's.
fn fixture() -> Fixture {
    let scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeCirculationResolute,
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
    let economy = scenario.world.economy();
    let authority = economy.accounts[&scenario.world.issuer(CREDITS).unwrap()].owner;
    let sites = [market, court].map(|employer| economy.accounts[&employer].location);
    let offices: Vec<AccountId> = economy
        .accounts
        .values()
        .filter(|account| account.owner == authority && sites.contains(&account.location))
        .map(|account| account.id)
        .collect();
    assert_eq!(offices.len(), 2, "one office beside each employer");
    Fixture {
        scenario,
        market,
        court,
        offices,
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
        interest: None,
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

fn tax(f: &Fixture, rate_ppm: u32, spending: TaxSpending) -> TaxRule {
    TaxRule {
        resource: CREDITS,
        offices: f.offices.clone(),
        rate_ppm,
        due_after_ticks: 4,
        interest: Some(InterestRule {
            rate_ppm: 100_000,
            period_ticks: 4,
        }),
        spending,
    }
}

/// Both employers under a table that never bites, with the tax declared.
fn taxed(rate_ppm: u32, spending: TaxSpending) -> (Fixture, Runtime) {
    let mut f = fixture();

    let mut table = regime(vec![
        employer("court", f.court, 1, vec![defer(1_000)]),
        employer("market", f.market, 1, vec![defer(1_000)]),
    ]);
    table.tax = Some(tax(&f, rate_ppm, spending));
    f.scenario.config.regime = Some(table);
    let runtime = Runtime::new(f.scenario.clone()).unwrap();
    (f, runtime)
}

fn is_person(runtime: &Runtime, account: AccountId) -> bool {
    matches!(
        runtime.world().economy().accounts[&account].owner,
        AccountOwner::Person(_)
    )
}

/// Cash the two employers paid to residents in ledger rows after `after`,
/// per wallet, and the last row seen.
fn wages(runtime: &Runtime, f: &Fixture, after: u64) -> (Vec<(AccountId, i64)>, u64) {
    let economy = runtime.world().economy();
    let mut paid = std::collections::BTreeMap::<AccountId, i64>::new();
    for row in economy.ledger.iter().filter(|row| row.id.0 > after) {
        if let (Some(from), Some(to)) = (row.from, row.to)
            && [f.market, f.court].contains(&from)
            && row.resource == CREDITS
            && is_person(runtime, to)
        {
            *paid.entry(to).or_default() += row.quantity.scaled();
        }
    }
    (
        paid.into_iter().collect(),
        economy.ledger.last().map_or(0, |row| row.id.0),
    )
}

fn held_by_offices(runtime: &Runtime, f: &Fixture) -> i64 {
    f.offices
        .iter()
        .map(|office| available(runtime, *office))
        .sum()
}

/// The employer at the same site as `wallet`.
fn employer_beside(runtime: &Runtime, f: &Fixture, wallet: AccountId) -> AccountId {
    let accounts = &runtime.world().economy().accounts;
    [f.market, f.court]
        .into_iter()
        .find(|employer| accounts[employer].location == accounts[&wallet].location)
        .unwrap()
}

fn tax_debts(runtime: &Runtime) -> Vec<&fde_core::world::Obligation> {
    runtime
        .world()
        .obligations()
        .iter()
        .filter(|debt| debt.terms.kind == ObligationKind::Tax)
        .collect()
}

fn number(event: &CausalEvent, field: &str) -> i64 {
    event.inputs[field]
        .as_i64()
        .unwrap_or_else(|| panic!("{field} in {}", event.inputs))
}

#[test]
fn an_undeclared_tax_leaves_the_table_and_the_run_as_they_were() {
    let mut f = fixture();

    let table = regime(vec![employer("market", f.market, 1, vec![defer(1_000)])]);
    assert!(serde_json::to_value(&table).unwrap().get("tax").is_none());
    f.scenario.config.regime = Some(table);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    runtime.step_n(16).unwrap();
    assert!(of_kind(&runtime, "regime_tax").is_empty());
    assert!(tax_debts(&runtime).is_empty());
}

#[test]
fn each_period_residents_owe_a_share_of_the_wages_they_were_paid() {
    let (f, mut runtime) = taxed(200_000, TaxSpending::Hold);
    let mut mark = 0;
    let mut turns = 0;
    let mut collected_total = 0;
    for period in 1..=6 {
        runtime.step_n(3).unwrap();
        // What the turn at the next tick will see.
        let (paid, last) = wages(&runtime, &f, mark);
        let debts_before = tax_debts(&runtime).len();
        runtime.step_n(1).unwrap();
        mark = last;
        let events = of_kind(&runtime, "regime_tax");
        let levied: Vec<(AccountId, i64)> = paid
            .iter()
            .map(|(wallet, amount)| (*wallet, amount * 200_000 / 1_000_000))
            .filter(|(_, tax)| *tax > 0)
            .collect();
        if paid.is_empty() {
            assert_eq!(events.len(), turns, "period {period}: nothing to report");
            continue;
        }
        turns += 1;
        assert_eq!(events.len(), turns, "period {period}");
        let event = events.last().unwrap();
        assert_eq!(
            number(event, "wages"),
            paid.iter().map(|(_, amount)| amount).sum::<i64>()
        );
        assert_eq!(
            number(event, "levied"),
            levied.iter().map(|(_, tax)| tax).sum::<i64>()
        );
        // One tax debt per taxed resident, for exactly the share.
        let debts = tax_debts(&runtime);
        // (Imposed office by office; compared in wallet order.)
        let mut new: Vec<(AccountId, i64)> = debts[debts_before..]
            .iter()
            .map(|debt| (debt.terms.debtor, debt.terms.principal.scaled()))
            .collect();
        new.sort();
        assert_eq!(new, levied, "period {period}");
        for debt in &debts[debts_before..] {
            assert!(f.offices.contains(&debt.terms.creditor));
            assert_eq!(debt.terms.due_at.get(), runtime.world().tick().get() + 4);
        }
        collected_total += number(event, "collected");
    }
    assert!(turns >= 3, "residents were paid wages in most periods");
    assert!(collected_total > 0);
    // Held: everything collected is still with the authority.
    assert_eq!(held_by_offices(&runtime, &f), collected_total);
    // The run saves, loads and replays.
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

#[test]
fn a_resident_who_cannot_pay_owes_the_tax_with_interest_and_pays_it_first() {
    let (f, mut runtime) = taxed(500_000, TaxSpending::Hold);
    // Find a resident who is paid in the first periods, and empty the wallet
    // just before each turn so the tax cannot be paid.
    // Stop one tick before the first turn that has wages to tax.
    let mut mark = 0;
    let (wallet, wage) = loop {
        runtime.step_n(3).unwrap();
        let (paid, last) = wages(&runtime, &f, mark);
        if let Some(first) = paid.first() {
            break *first;
        }
        assert!(runtime.world().tick().get() < 96, "nobody was ever paid");
        runtime.step_n(1).unwrap();
        mark = last;
    };
    let held = available(&runtime, wallet);
    let employer = employer_beside(&runtime, &f, wallet);
    transfer(&mut runtime, "empty", wallet, employer, held);
    runtime.step_n(1).unwrap();
    let debt = tax_debts(&runtime)
        .into_iter()
        .find(|debt| debt.terms.debtor == wallet)
        .expect("the resident was taxed")
        .clone();
    assert_eq!(debt.terms.principal.scaled(), wage / 2);
    assert_eq!(debt.status, ObligationStatus::Open);
    assert_eq!(debt.principal_outstanding, debt.terms.principal);
    let event = *of_kind(&runtime, "regime_tax").last().unwrap();
    assert!(number(event, "owed") >= wage / 2);

    // Kept without means for two more periods, the debt is late by a whole
    // interest period.
    for period in 0..2 {
        runtime.step_n(3).unwrap();
        let held = available(&runtime, wallet);
        if held > 0 {
            transfer(
                &mut runtime,
                &format!("empty-{period}"),
                wallet,
                employer,
                held,
            );
        }
        runtime.step_n(1).unwrap();
    }
    runtime.step_n(3).unwrap();
    let next = fde_types::Tick::new(runtime.world().tick().get() + 1);
    let owed = runtime.world().obligation_owed(debt.id, next).unwrap();
    assert_eq!(owed.principal, debt.terms.principal, "still unpaid");
    assert!(owed.interest.scaled() > 0, "late interest accrued");
    // Given the means, the resident pays the oldest debt, interest included.
    let office_before = held_by_offices(&runtime, &f);
    let held = available(&runtime, wallet);
    transfer(
        &mut runtime,
        "means",
        employer,
        wallet,
        owed.principal.scaled() + owed.interest.scaled() - held,
    );
    runtime.step_n(1).unwrap();
    let after = runtime
        .world()
        .obligations()
        .iter()
        .find(|record| record.id == debt.id)
        .unwrap();
    assert_eq!(after.status, ObligationStatus::Settled);
    assert!(
        held_by_offices(&runtime, &f) - office_before
            >= owed.principal.scaled() + owed.interest.scaled()
    );
}

#[test]
fn collected_tax_is_spent_by_the_declared_rule() {
    // Subsidy: the authority passes what it collected to the employers, and
    // a bounded employer counts it as revenue for its next allowance.
    let (f, mut subsidy) = taxed(200_000, TaxSpending::WageSubsidy);
    subsidy.step_n(24).unwrap();
    let events = of_kind(&subsidy, "regime_tax");
    let collected: i64 = events.iter().map(|event| number(event, "collected")).sum();
    let spent: i64 = events.iter().map(|event| number(event, "spent")).sum();
    assert!(collected > 0);
    assert!(spent > 0 && spent <= collected);
    assert_eq!(held_by_offices(&subsidy, &f), collected - spent);
    let economy = subsidy.world().economy();
    let to_employers: i64 = economy
        .ledger
        .iter()
        .filter(|row| {
            row.from.is_some_and(|from| f.offices.contains(&from))
                && row.to.is_some_and(|to| [f.market, f.court].contains(&to))
        })
        .map(|row| row.quantity.scaled())
        .sum();
    assert_eq!(to_employers, spent);

    // Transfer: it goes back to the residents in equal parts, and is not
    // itself taxed as a wage.
    let (f, mut transfer) = taxed(200_000, TaxSpending::ResidentTransfer);
    transfer.step_n(24).unwrap();
    let events = of_kind(&transfer, "regime_tax");
    let spent: i64 = events.iter().map(|event| number(event, "spent")).sum();
    assert!(spent > 0);
    let economy = transfer.world().economy();
    let rows: Vec<i64> = economy
        .ledger
        .iter()
        .filter(|row| {
            row.from.is_some_and(|from| f.offices.contains(&from))
                && row.to.is_some_and(|to| is_person(&transfer, to))
        })
        .map(|row| row.quantity.scaled())
        .collect();
    assert_eq!(rows.iter().sum::<i64>(), spent);
    let (paid, _) = wages(&transfer, &f, 0);
    let wages_total: i64 = paid.iter().map(|(_, amount)| amount).sum();
    let taxed_total: i64 = events.iter().map(|event| number(event, "wages")).sum();
    assert!(taxed_total <= wages_total);

    // Hold: nothing leaves the authority.
    let (f, mut hold) = taxed(200_000, TaxSpending::Hold);
    hold.step_n(24).unwrap();
    assert!(
        of_kind(&hold, "regime_tax")
            .iter()
            .all(|event| number(event, "spent") == 0)
    );
    assert!(
        hold.world()
            .economy()
            .ledger
            .iter()
            .all(|row| row.from.is_none_or(|from| !f.offices.contains(&from)))
    );
}

#[test]
fn a_subsidy_counts_as_revenue_for_a_bounded_employer() {
    let mut f = fixture();

    let mut market = employer("market", f.market, 1, vec![]);
    market.work_bound = Some(WorkBound {
        positions: 8,
        reserve_draw_per_period: q(2_000),
        reserve_floor: q(0),
        over_limit: OverLimit::Refuse,
        vacancies: Default::default(),
        retained_share_ppm: 0,
    });
    let mut table = regime(vec![market]);
    table.tax = Some(tax(&f, 500_000, TaxSpending::WageSubsidy));
    f.scenario.config.regime = Some(table);
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    runtime.step_n(48).unwrap();

    let subsidies: Vec<(fde_types::Tick, i64)> = of_kind(&runtime, "regime_tax")
        .iter()
        .filter(|event| number(event, "spent") > 0)
        .map(|event| (event.tick, number(event, "spent")))
        .collect();
    let (tick, spent) = *subsidies.first().expect("a subsidy was paid");
    // The tax turn runs before the employer's, so the same tick's allowance
    // already counts it.
    let allowance = of_kind(&runtime, "regime_allowance")
        .into_iter()
        .find(|event| event.tick == tick)
        .unwrap();
    // Revenue is what people paid the employer since its last turn, plus the
    // subsidy.
    let mark = |event: &CausalEvent| event.inputs["ledger_mark"].as_u64().unwrap();
    let before = of_kind(&runtime, "regime_allowance")
        .into_iter()
        .filter(|event| event.tick < tick)
        .map(mark)
        .max()
        .unwrap_or(0);
    let economy = runtime.world().economy();
    let sold: i64 = economy
        .ledger
        .iter()
        .filter(|row| {
            row.id.0 > before
                && row.id.0 <= mark(allowance)
                && row.to == Some(f.market)
                && row.resource == CREDITS
                && row.from.is_some_and(|from| is_person(&runtime, from))
        })
        .map(|row| row.quantity.scaled())
        .sum();
    assert_eq!(
        number(allowance, "revenue"),
        sold + spent,
        "{}",
        allowance.inputs
    );
}

#[test]
fn an_unsound_tax_rule_is_refused_when_the_run_is_created() {
    let f = fixture();

    let table = |rule: TaxRule| {
        let mut table = regime(vec![employer("market", f.market, 1, vec![defer(1_000)])]);
        table.tax = Some(rule);
        let mut scenario = f.scenario.clone();
        scenario.config.regime = Some(table);
        Runtime::new(scenario)
    };
    let good = tax(&f, 200_000, TaxSpending::Hold);
    assert!(table(good.clone()).is_ok());
    // An office is an account of the issuer's owner, one per site, in order.
    let mut foreign = good.clone();
    foreign.offices = vec![f.court];
    assert!(table(foreign).is_err());
    let mut unordered = good.clone();
    unordered.offices.reverse();
    assert!(table(unordered).is_err());
    let mut none = good.clone();
    none.offices.clear();
    assert!(table(none).is_err());
    let mut twice = good.clone();
    twice.offices = vec![f.offices[0], f.offices[0]];
    assert!(table(twice).is_err());
    for rate in [0, 1_000_001] {
        let mut bad = good.clone();
        bad.rate_ppm = rate;
        assert!(table(bad).is_err(), "rate {rate}");
    }
    let mut interest = good.clone();
    interest.interest = Some(InterestRule {
        rate_ppm: 0,
        period_ticks: 4,
    });
    assert!(table(interest).is_err());
    let mut due = good.clone();
    due.due_after_ticks = 10_001;
    assert!(table(due).is_err());
    let mut other = good;
    other.resource = ResourceId(2);
    assert!(table(other).is_err());
    // Without a declared issuer there is no authority to name.
    let mut bare = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeRegional,
        1517,
        LaboratoryOptions {
            population: 8,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    assert!(bare.world.issuer(CREDITS).is_none());
    let mut unbacked = regime(vec![employer("market", f.market, 1, vec![defer(1_000)])]);
    unbacked.tax = Some(tax(&f, 200_000, TaxSpending::Hold));
    bare.config.regime = Some(unbacked);
    assert!(Runtime::new(bare).is_err());
}

#[test]
fn a_revision_declares_changes_and_withdraws_the_tax() {
    let mut f = fixture();

    let table = regime(vec![employer("market", f.market, 1, vec![defer(1_000)])]);
    f.scenario.config.regime = Some(table.clone());
    let mut runtime = Runtime::new(f.scenario.clone()).unwrap();
    runtime.step_n(8).unwrap();
    assert!(of_kind(&runtime, "regime_tax").is_empty());
    let revise = |runtime: &mut Runtime, id: &str, revision: u64, rule: Option<TaxRule>| {
        let mut config = table.clone();
        config.tax = rule;
        let command = Command::new(
            id,
            runtime,
            CommandPayload::SetRegime {
                revision,
                config: Box::new(config),
            },
        );
        runtime.enqueue(command).unwrap();
    };
    revise(
        &mut runtime,
        "declare",
        1,
        Some(tax(&f, 200_000, TaxSpending::Hold)),
    );
    runtime.step_n(12).unwrap();
    let declared = of_kind(&runtime, "regime_tax").len();
    assert!(declared > 0);
    // A newly declared tax reads the wages of its own period only.
    let own_period = |runtime: &Runtime, event: &CausalEvent| -> i64 {
        let economy = runtime.world().economy();
        let turn = event.tick.get();
        economy
            .ledger
            .iter()
            .filter(|row| {
                row.tick.get() > turn - 4
                    && row.tick.get() <= turn
                    && row.id.0 <= event.inputs["ledger_mark"].as_u64().unwrap()
                    && row.from == Some(f.market)
                    && row.resource == CREDITS
                    && row.to.is_some_and(|to| is_person(runtime, to))
            })
            .map(|row| row.quantity.scaled())
            .sum()
    };
    let first = of_kind(&runtime, "regime_tax")[0];
    assert_eq!(number(first, "wages"), own_period(&runtime, first));
    let (all, _) = wages(&runtime, &f, 0);
    assert!(number(first, "wages") < all.iter().map(|(_, amount)| amount).sum::<i64>());
    revise(&mut runtime, "withdraw", 2, None);
    runtime.step_n(12).unwrap();
    assert_eq!(of_kind(&runtime, "regime_tax").len(), declared);
    // Declared again, it starts again from its own period: what was paid
    // while there was no tax stays untaxed.
    revise(
        &mut runtime,
        "again",
        3,
        Some(tax(&f, 200_000, TaxSpending::Hold)),
    );
    runtime.step_n(12).unwrap();
    let again = of_kind(&runtime, "regime_tax")[declared];
    assert_eq!(number(again, "wages"), own_period(&runtime, again));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// The tax turn reads wages from ledger rows; a folding run keeps the rows
/// it has not read yet and publishes what an unfolded run publishes.
#[test]
fn a_taxed_run_is_the_same_with_the_world_folded() {
    let run = |fold_world: bool| {
        let f = fixture();
        let mut scenario = f.scenario.clone();
        let mut table = regime(vec![
            employer("court", f.court, 1, vec![defer(1_000)]),
            employer("market", f.market, 1, vec![defer(1_000)]),
        ]);
        table.tax = Some(tax(&f, 200_000, TaxSpending::ResidentTransfer));
        scenario.config.regime = Some(table);
        scenario.config.retention = Some(Retention {
            seal_every_ticks: 2,
            keep_ticks: 1,
            fold_world,
        });
        let mut runtime = Runtime::new(scenario).unwrap();
        let mut events = Vec::new();
        let mut folded = 0;
        for _ in 0..40 {
            let step = runtime.step().unwrap();
            events.extend(step.events);
            folded += usize::from(step.folded.is_some());
        }
        (events, folded)
    };
    let (plain, none) = run(false);
    let (folding, segments) = run(true);
    assert_eq!(none, 0);
    // Rows wait for the tax turn that reads them, so about one fold a period.
    assert!(segments >= 8, "the run folded: {segments}");
    assert!(plain.iter().any(|event| event.kind == "regime_tax"));
    assert_eq!(folding, plain);
}

/// Measurement, not a gate: the circulation world over a long run with no
/// tax and with each spending rule. `FDE_TAX_TICKS` (default 1000) and
/// `FDE_TAX_RATE_PPM` (default 200000) choose the run. The World is folded,
/// which changes no outcome and keeps the run short.
#[test]
#[ignore = "explicit tax measurement"]
fn tax_measurement() {
    let env = |name: &str, default: u64| {
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(default)
    };
    let ticks = env("FDE_TAX_TICKS", 1000);
    let rate = u32::try_from(env("FDE_TAX_RATE_PPM", 200_000)).unwrap();
    let window = ticks / 4;
    for spending in [
        None,
        Some(TaxSpending::Hold),
        Some(TaxSpending::WageSubsidy),
        Some(TaxSpending::ResidentTransfer),
    ] {
        let mut scenario = Scenario::laboratory_of_kind(
            LaboratoryKind::DailyLifeCirculationResolute,
            1517,
            LaboratoryOptions {
                population: 30,
                household_size: 0,
            },
            None,
        )
        .unwrap();
        let economy = scenario.world.economy();
        let authority = economy.accounts[&scenario.world.issuer(CREDITS).unwrap()].owner;
        let table = scenario.config.regime.as_mut().unwrap();
        let employers: Vec<AccountId> = table.employers.iter().map(|e| e.account).collect();
        let sites: Vec<_> = employers
            .iter()
            .map(|employer| economy.accounts[employer].location)
            .collect();
        let offices: Vec<AccountId> = economy
            .accounts
            .values()
            .filter(|account| account.owner == authority && sites.contains(&account.location))
            .map(|account| account.id)
            .collect();
        if let Some(spending) = spending {
            table.tax = Some(TaxRule {
                resource: CREDITS,
                offices: offices.clone(),
                rate_ppm: rate,
                due_after_ticks: 24,
                interest: Some(InterestRule {
                    rate_ppm: 10_000,
                    period_ticks: 24,
                }),
                spending,
            });
        }
        scenario.config.retention = Some(Retention {
            seal_every_ticks: 8,
            keep_ticks: 16,
            fold_world: true,
        });
        let mut runtime = Runtime::new(scenario).unwrap();
        println!(
            "spending {spending:?}, rate {rate} ppm, offices {offices:?}, employers {employers:?}"
        );
        let (mut wages_paid, mut sold, mut collected, mut spent) = (0i64, 0i64, 0i64, 0i64);
        for tick in 1..=ticks {
            let step = runtime.step().unwrap();
            for event in &step.events {
                if event.kind == "regime_tax" {
                    collected += number(event, "collected");
                    spent += number(event, "spent");
                }
            }
            let economy = runtime.world().economy();
            for row in economy
                .ledger
                .iter()
                .rev()
                .take_while(|row| row.tick.get() == tick)
            {
                if row.resource != CREDITS {
                    continue;
                }
                let person = |account: Option<AccountId>| {
                    account.is_some_and(|account| is_person(&runtime, account))
                };
                if row.from.is_some_and(|from| employers.contains(&from)) && person(row.to) {
                    wages_paid += row.quantity.scaled();
                }
                if row.to.is_some_and(|to| employers.contains(&to)) && person(row.from) {
                    sold += row.quantity.scaled();
                }
            }
            if tick % window == 0 {
                let mut residents = 0i64;
                let mut held_by_employers = 0i64;
                let mut held_by_offices = 0i64;
                for account in economy.accounts.values() {
                    let held = account
                        .balances
                        .get(&CREDITS)
                        .map_or(0, |balance| balance.available.scaled());
                    if matches!(account.owner, AccountOwner::Person(_)) {
                        residents += held;
                    } else if employers.contains(&account.id) {
                        held_by_employers += held;
                    } else if offices.contains(&account.id) {
                        held_by_offices += held;
                    }
                }
                let owed: i64 = tax_debts(&runtime)
                    .iter()
                    .filter(|debt| {
                        matches!(
                            debt.status,
                            ObligationStatus::Open | ObligationStatus::Defaulted
                        )
                    })
                    .map(|debt| debt.principal_outstanding.scaled())
                    .sum();
                println!(
                    "  through {tick}: wages {wages_paid}, sales {sold}, tax collected {collected}, spent {spent}, tax owed {owed}; held: residents {residents}, employers {held_by_employers}, offices {held_by_offices}"
                );
                (wages_paid, sold, collected, spent) = (0, 0, 0, 0);
            }
        }
    }
}
