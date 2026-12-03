//! Lenders of the regime table (arrears plan): a declared lender lends a
//! fixed sum to residents short of money, on its own terms, and a borrower
//! repays a due loan from what it holds above the threshold.

use fde_core::{
    economy::{AccountId, AccountOwner},
    world::{ArrearsTerms, InterestRule, ObligationKind, ObligationStatus},
};
use fde_runtime::{
    CausalEvent, Employer, LaboratoryKind, LaboratoryOptions, Lender, Measure, RegimeConfig,
    Runtime, RuntimeError, Scenario,
};
use fde_types::{Quantity, ResourceId};
use serde_json::json;

const CREDITS: ResourceId = ResourceId(1);

fn q(scaled: i64) -> Quantity {
    Quantity::from_scaled(scaled).unwrap()
}

struct Fixture {
    scenario: Scenario,
    market: AccountId,
    court: AccountId,
}

fn fixture() -> Fixture {
    let scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeRegional,
        1517,
        LaboratoryOptions { population: 8 },
        None,
    )
    .unwrap();
    let prices = scenario.config.prices.as_ref().unwrap();
    let stock = |id: &str| prices.markets.iter().find(|m| m.id == id).unwrap().stock;
    let (market, court) = (stock("market"), stock("court"));
    Fixture {
        scenario,
        market,
        court,
    }
}

/// The market lends 2 credits, due after 8 ticks, to residents holding less
/// than `below`, while it keeps `reserve`.
fn lender(f: &Fixture, below: i64, reserve: i64) -> Lender {
    Lender {
        id: "market-loans".into(),
        account: f.market,
        resource: CREDITS,
        loan: q(2_000),
        below: q(below),
        due_after_ticks: 8,
        interest: Some(InterestRule {
            rate_ppm: 100_000,
            period_ticks: 4,
        }),
        arrears: Some(ArrearsTerms {
            compound: true,
            ..ArrearsTerms::default()
        }),
        index: None,
        max_open: 1,
        reserve: q(reserve),
    }
}

fn run(f: &Fixture, lenders: Vec<Lender>, ticks: u32) -> Result<Runtime, RuntimeError> {
    let mut scenario = f.scenario.clone();
    scenario.config.regime = Some(RegimeConfig {
        version: 1,
        period_ticks: 4,
        employers: vec![Employer {
            id: "court".into(),
            account: f.court,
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
        lenders,
    });
    let mut runtime = Runtime::new(scenario)?;
    if ticks > 0 {
        runtime.step_n(ticks).unwrap();
    }
    Ok(runtime)
}

fn loans(runtime: &Runtime) -> Vec<&CausalEvent> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_loan")
        .collect()
}

fn total_credits(runtime: &Runtime) -> i64 {
    runtime
        .world()
        .economy()
        .accounts
        .values()
        .filter_map(|account| account.balances.get(&CREDITS))
        .map(|balance| balance.available.scaled() + balance.reserved.scaled())
        .sum()
}

#[test]
fn a_lender_lends_once_to_each_resident_short_of_money_on_its_own_terms() {
    let f = fixture();
    let plain = run(&f, vec![], 12).unwrap();
    assert!(loans(&plain).is_empty());
    assert!(
        plain
            .world()
            .obligations()
            .iter()
            .all(|debt| debt.terms.kind != ObligationKind::Loan)
    );
    // Everyone holds less than a thousand credits.
    let runtime = run(&f, vec![lender(&f, 1_000_000, 0)], 12).unwrap();
    let world = runtime.world();
    let debts: Vec<_> = world
        .obligations()
        .iter()
        .filter(|debt| debt.terms.kind == ObligationKind::Loan)
        .collect();
    assert!(!debts.is_empty(), "nobody borrowed");
    let site = world.economy().accounts[&f.market].location;
    let mut borrowers = std::collections::BTreeSet::new();
    for debt in &debts {
        let wallet = &world.economy().accounts[&debt.terms.debtor];
        assert!(matches!(wallet.owner, AccountOwner::Person(_)));
        assert_eq!(wallet.location, site, "a lender lends at its own site");
        assert_eq!(debt.terms.creditor, f.market);
        assert_eq!(debt.terms.principal, q(2_000));
        assert_eq!(debt.terms.due_at.get(), debt.created_at.get() + 8);
        assert_eq!(debt.terms.interest.unwrap().rate_ppm, 100_000);
        assert!(debt.terms.arrears.unwrap().compound);
        assert_eq!(debt.created_at.get(), 4, "one open loan each");
        assert!(borrowers.insert(debt.terms.debtor));
        // The money really moved: one row from the lender to the wallet.
        assert!(world.economy().ledger.iter().any(|row| {
            row.from == Some(f.market)
                && row.to == Some(debt.terms.debtor)
                && row.quantity == q(2_000)
                && row.tick == debt.created_at
        }));
    }
    let event = loans(&runtime)[0];
    assert_eq!(event.rule_id, "runtime.regime.v1");
    assert_eq!(event.inputs["lender"], "market-loans");
    assert_eq!(event.inputs["lent"].as_array().unwrap().len(), debts.len());
    assert_eq!(total_credits(&runtime), total_credits(&plain));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

#[test]
fn a_lender_keeps_its_reserve() {
    let f = fixture();
    let held = f
        .scenario
        .world
        .economy()
        .try_available(f.market, CREDITS)
        .unwrap()
        .scaled();
    // Room for exactly one loan above the reserve.
    let runtime = run(&f, vec![lender(&f, 1_000_000, held - 2_000)], 4).unwrap();
    let lent = loans(&runtime)[0].inputs["lent"].as_array().unwrap().len();
    assert_eq!(lent, 1);
}

#[test]
fn a_borrower_repays_a_due_loan_from_what_it_holds_above_the_threshold() {
    let f = fixture();
    // Nobody is short: no loans.
    assert!(loans(&run(&f, vec![lender(&f, 0, 0)], 12).unwrap()).is_empty());
    let runtime = run(&f, vec![lender(&f, 1_000_000, 0)], 16).unwrap();
    // Borrowers still hold less than the threshold: nothing is repaid, the
    // loans are late and their interest compounds.
    let world = runtime.world();
    let late: Vec<_> = world
        .obligations()
        .iter()
        .filter(|debt| debt.terms.kind == ObligationKind::Loan)
        .collect();
    assert!(
        late.iter()
            .all(|debt| debt.status == ObligationStatus::Open)
    );
    let owed = world.obligation_owed(late[0].id, world.tick()).unwrap();
    assert_eq!(owed.interest, q(200), "one period late at 10 %");
    // With a threshold they are above after borrowing, the loan is repaid
    // when due, with nothing more than what is owed.
    let wallet = late[0].terms.debtor;
    let before = f
        .scenario
        .world
        .economy()
        .try_available(wallet, CREDITS)
        .unwrap()
        .scaled();
    let mut only = lender(&f, before + 1, 0);
    only.max_open = 1;
    let runtime = run(&f, vec![only], 40).unwrap();
    let repaid: Vec<_> = loans(&runtime)
        .into_iter()
        .flat_map(|event| {
            event.inputs["repaid"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    assert!(!repaid.is_empty(), "nothing was repaid");
    for payment in &repaid {
        assert!(payment["held"].as_i64().unwrap() - payment["paid"].as_i64().unwrap() > before);
        assert!(payment["tick_due"].as_u64().unwrap() <= payment["tick"].as_u64().unwrap());
    }
}

#[test]
fn an_unsound_lender_is_refused() {
    let f = fixture();
    let refuse = |edit: &dyn Fn(&mut Lender)| {
        let mut bad = lender(&f, 1_000, 0);
        edit(&mut bad);
        assert!(matches!(
            run(&f, vec![bad], 0),
            Err(RuntimeError::InvalidConfig)
        ));
    };
    refuse(&|lender| lender.loan = Quantity::ZERO);
    refuse(&|lender| lender.id = "Bad Id".into());
    refuse(&|lender| lender.max_open = 0);
    refuse(&|lender| lender.account = AccountId(9_999));
    refuse(&|lender| lender.interest = None);
    let twice = vec![lender(&f, 1_000, 0), lender(&f, 1_000, 0)];
    assert!(matches!(
        run(&f, twice, 0),
        Err(RuntimeError::InvalidConfig)
    ));
    // Declared configuration, absent when there is no lender.
    let save = |runtime: &Runtime| -> serde_json::Value {
        serde_json::from_str(&runtime.save_json().unwrap()).unwrap()
    };
    let plain = run(&f, vec![], 0).unwrap();
    assert!(
        save(&plain)["canonical"]["config"]["regime"]
            .get("lenders")
            .is_none()
    );
    let lending = run(&f, vec![lender(&f, 1_000, 0)], 0).unwrap();
    assert_eq!(
        save(&lending)["canonical"]["config"]["regime"]["lenders"][0]["id"],
        json!("market-loans")
    );
}
