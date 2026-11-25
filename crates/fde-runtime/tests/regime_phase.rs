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
    CausalEvent, Command, CommandPayload, Employer, LaboratoryKind, LaboratoryOptions, LeaderGate,
    LeaderTrait, Measure, RegimeConfig, Runtime, RuntimeError, Scenario,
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
        LaboratoryOptions { population: 8 },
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
    }
}

fn regime(employers: Vec<Employer>) -> RegimeConfig {
    RegimeConfig {
        version: 1,
        period_ticks: 4,
        employers,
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
