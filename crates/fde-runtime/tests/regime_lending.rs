//! Lenders of the regime table (arrears plan): a declared lender lends a
//! fixed sum to residents short of money, on its own terms, and a borrower
//! repays a due loan from what it holds above the threshold.

use fde_core::{
    economy::{AccountId, AccountOwner},
    justice::{AuthorityGrant, CaseStage, Competency, Finding, OrderAction},
    people::{ActionKind, LegalStatus, LifeState},
    world::{
        ArrearsTerms, Household, InterestRule, JoinInput, ObligationCommand, ObligationKind,
        ObligationStatus,
    },
};
use fde_runtime::{
    CausalEvent, CollectorStance, Command, CommandPayload, Conduct, Discipline, Disregard,
    Employer, Escape, Flight, GoodConduct, GrudgeHarm, HostageTerms, HostageWork, HostageWorkBy,
    Indenture, LaboratoryKind, LaboratoryOptions, LeaderGate, LeaderTrait, Lender, Measure,
    Misconduct, OffenceRule, OrderKind, OverLimit, Pursuit, Reckoning, RecoveryKind,
    RecoveryProfile, RecoveryStep, Refusal, RegimeConfig, Relation, RelationTerms, Resistance,
    Restitution, Runtime, RuntimeError, Scenario, Strain, Vacancies, Violence, WorkBound,
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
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
        recovery: None,
        strain: None,
        memory: None,
    }
}

fn run(f: &Fixture, lenders: Vec<Lender>, ticks: u32) -> Result<Runtime, RuntimeError> {
    run_with(f, lenders, vec![], ticks)
}

fn run_with(
    f: &Fixture,
    lenders: Vec<Lender>,
    recovery: Vec<RecoveryProfile>,
    ticks: u32,
) -> Result<Runtime, RuntimeError> {
    run_declaring(f, lenders, recovery, vec![], ticks)
}

/// As `run_with`, with the factions that declare no regard for the human
/// condition.
fn run_declaring(
    f: &Fixture,
    lenders: Vec<Lender>,
    recovery: Vec<RecoveryProfile>,
    disregard: Vec<Disregard>,
    ticks: u32,
) -> Result<Runtime, RuntimeError> {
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
        recovery,
        offences: None,
        disregard,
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

/// The court garnishes half of what a debtor holds above half a credit, once
/// a loan is 4 ticks late.
/// The organization that issues orders.
fn court_of(f: &Fixture) -> fde_types::OrganizationId {
    f.scenario
        .world
        .justice()
        .authorities
        .iter()
        .find(|grant| grant.competencies.contains(&Competency::IssueOrder))
        .expect("a court")
        .organization
}

fn civil(f: &Fixture) -> RecoveryProfile {
    let court = court_of(f);
    RecoveryProfile {
        id: "civil".into(),
        issuer: court,
        executor: court,
        jurisdiction: "district".into(),
        employers: vec![],
        private: false,
        collector: None,
        discipline: None,
        kin: false,
        indenture: None,
        hostage_work: None,
        servitude_fixes_prices: false,
        refusals: vec![],
        substitutes: vec![],
        pursuit: None,
        flight: None,
        conduct: None,
        steps: vec![RecoveryStep {
            after_ticks: 4,
            kind: RecoveryKind::Garnish {
                share_ppm: 500_000,
                protected: q(500),
            },
        }],
    }
}

fn loan_debt(runtime: &Runtime) -> i64 {
    let world = runtime.world();
    world
        .obligations()
        .iter()
        .filter(|debt| debt.terms.kind == ObligationKind::Loan)
        .map(|debt| {
            let owed = world.obligation_owed(debt.id, world.tick()).unwrap();
            owed.principal.scaled() + owed.interest.scaled()
        })
        .sum()
}

#[test]
fn a_late_loan_is_garnished_under_an_order_once_its_step_is_reached() {
    let f = fixture();
    let mut shark = lender(&f, 1_000_000, 0);
    let unrecovered = run(&f, vec![shark.clone()], 24).unwrap();
    shark.recovery = Some("civil".into());
    let runtime = run_with(&f, vec![shark], vec![civil(&f)], 24).unwrap();
    let world = runtime.world();
    let recoveries: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .collect();
    // Lent at tick 4, due at 12, the step is reached at 16.
    assert!(!recoveries.is_empty(), "nothing was recovered");
    let mut total = 0;
    for event in &recoveries {
        assert_eq!(event.inputs["lender"], "market-loans");
        assert_eq!(event.inputs["profile"], "civil");
        for taken in event.inputs["garnished"].as_array().unwrap() {
            let field = |name: &str| taken[name].as_i64().unwrap();
            assert!(field("tick") >= 16);
            assert!(field("taken") > 0);
            assert!(field("taken") <= (field("held") - 500) / 2);
            total += field("taken");
        }
    }
    assert!(total > 0, "{:?}", recoveries[0].inputs);
    // Core receipted each taking under the court's order, for the same sums.
    let mut receipted = 0;
    for receipt in world.obligation_receipts() {
        if let ObligationCommand::Garnish { executor, .. } = receipt.input.command {
            assert_eq!(executor, civil(&f).executor);
            if let fde_core::world::ObligationOutcome::Paid {
                principal,
                interest,
            } = receipt.outcome
            {
                receipted += principal.scaled() + interest.scaled();
            }
        }
    }
    assert_eq!(receipted, total);
    // A repaid borrower may borrow again, so only the direction is compared.
    assert!(loan_debt(&runtime) < loan_debt(&unrecovered));
    // One standing order per debtor, not one per turn.
    let orders = &world.justice().orders;
    assert!(!orders.is_empty());
    assert!(
        orders
            .iter()
            .all(|order| order.action == OrderAction::Seizure)
    );
    let debtors: std::collections::BTreeSet<_> = orders.iter().map(|order| order.target).collect();
    assert_eq!(debtors.len(), orders.len());
    assert_eq!(total_credits(&runtime), total_credits(&unrecovered));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// An organization without legal authority takes nothing: core refuses its
/// orders and the attempt is reported.
#[test]
fn a_profile_without_authority_recovers_nothing() {
    let f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    let mut private = civil(&f);
    private.issuer = market;
    private.executor = market;
    let mut shark = lender(&f, 1_000_000, 0);
    shark.recovery = Some("civil".into());
    let runtime = run_with(&f, vec![shark.clone()], vec![private], 24).unwrap();
    shark.recovery = None;
    assert_eq!(
        loan_debt(&runtime),
        loan_debt(&run(&f, vec![shark], 24).unwrap())
    );
    assert!(runtime.world().justice().orders.is_empty());
    let blocked: u64 = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .map(|event| event.inputs["blocked"].as_u64().unwrap())
        .sum();
    assert!(blocked > 0);
}

#[test]
fn an_unsound_recovery_profile_is_refused() {
    let f = fixture();
    let refuse = |lenders: Vec<Lender>, profiles: Vec<RecoveryProfile>| {
        assert!(matches!(
            run_with(&f, lenders, profiles, 0),
            Err(RuntimeError::InvalidConfig)
        ));
    };
    let mut named = lender(&f, 1_000, 0);
    named.recovery = Some("civil".into());
    refuse(vec![named.clone()], vec![]);
    let mut none = civil(&f);
    none.steps.clear();
    refuse(vec![named.clone()], vec![none]);
    let mut nothing = civil(&f);
    nothing.steps[0].kind = RecoveryKind::Garnish {
        share_ppm: 0,
        protected: q(500),
    };
    refuse(vec![named.clone()], vec![nothing]);
    let mut nowhere = civil(&f);
    nowhere.jurisdiction = String::new();
    refuse(vec![named.clone()], vec![nowhere]);
    refuse(vec![named], vec![civil(&f), civil(&f)]);
    let save: serde_json::Value =
        serde_json::from_str(&run(&f, vec![], 0).unwrap().save_json().unwrap()).unwrap();
    assert!(
        save["canonical"]["config"]["regime"]
            .get("recovery")
            .is_none()
    );
}

const FOOD: ResourceId = ResourceId(2);

/// At the court's site the court holds an account of its own: the market's
/// branch there lends, the one resident borrows, and once the loan is 4 ticks
/// late the court seizes the resident's food and sells it to the branch at a
/// credit a unit.
#[test]
fn a_late_borrower_s_goods_are_seized_and_sold_and_the_proceeds_pay_the_debt() {
    let f = fixture();
    let world = &f.scenario.world;
    let court = world.justice().authorities[0].organization;
    let site = world.economy().accounts[&f.court].location;
    let at_site = |owner: &dyn Fn(AccountOwner) -> bool| {
        world
            .economy()
            .accounts
            .values()
            .find(|account| account.location == site && owner(account.owner))
            .unwrap()
            .id
    };
    let custody = at_site(&|owner| owner == AccountOwner::Organization(court));
    let wallet = at_site(&|owner| matches!(owner, AccountOwner::Person(_)));
    let mut branch = lender(&f, 1_000_000, 0);
    branch.account = f.court;
    branch.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.steps[0].kind = RecoveryKind::Seize {
        good: FOOD,
        buyer: f.court,
        unit_price: q(1_000),
        custody,
    };
    let go = |recovery: Vec<RecoveryProfile>, mut branch: Lender| {
        if recovery.is_empty() {
            branch.recovery = None;
        }
        let mut scenario = f.scenario.clone();
        scenario.config.regime = run_with(&f, vec![branch], recovery, 0)
            .unwrap()
            .scenario()
            .config
            .regime
            .clone();
        let mut runtime = Runtime::new(scenario).unwrap();
        // The resident is given food to hold.
        let gift = Command::new(
            "gift",
            &runtime,
            CommandPayload::Transfer {
                from: f.court,
                to: wallet,
                resource: FOOD,
                amount: q(50_000),
            },
        );
        runtime.enqueue(gift).unwrap();
        runtime.step_n(24).unwrap();
        runtime
    };
    let unrecovered = go(vec![], branch.clone());
    let runtime = go(vec![profile], branch);
    let seized: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .flat_map(|event| {
            event.inputs["seized"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    assert!(!seized.is_empty(), "nothing was seized");
    for sale in &seized {
        let field = |name: &str| sale[name].as_i64().unwrap();
        assert!(field("tick") >= 16);
        assert_eq!(field("proceeds"), field("units"), "a credit a unit");
        assert_eq!(field("paid") + field("returned"), field("proceeds"));
        assert!(field("paid") > 0);
    }
    let world = runtime.world();
    // The court keeps nothing.
    let holds = |resource| {
        world
            .economy()
            .try_available(custody, resource)
            .map_or(0, |held| held.scaled())
    };
    assert_eq!((holds(FOOD), holds(CREDITS)), (0, 0));
    let commands: Vec<_> = world
        .obligation_receipts()
        .iter()
        .map(|receipt| &receipt.input.command)
        .collect();
    let seizures = commands
        .iter()
        .filter(|command| matches!(command, ObligationCommand::Seize { .. }))
        .count();
    let remittances = commands
        .iter()
        .filter(|command| matches!(command, ObligationCommand::Remit { .. }))
        .count();
    assert_eq!((seizures, remittances), (seized.len(), seized.len()));
    assert!(loan_debt(&runtime) < loan_debt(&unrecovered));
    assert_eq!(total_credits(&runtime), total_credits(&unrecovered));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

#[test]
fn an_unsound_seizure_step_is_refused() {
    let f = fixture();
    let mut named = lender(&f, 1_000, 0);
    named.recovery = Some("civil".into());
    let refuse = |kind: RecoveryKind| {
        let mut profile = civil(&f);
        profile.steps[0].kind = kind;
        assert!(matches!(
            run_with(&f, vec![named.clone()], vec![profile], 0),
            Err(RuntimeError::InvalidConfig)
        ));
    };
    let court = f.scenario.world.justice().authorities[0].organization;
    let custody = f
        .scenario
        .world
        .economy()
        .accounts
        .values()
        .find(|account| account.owner == AccountOwner::Organization(court))
        .unwrap()
        .id;
    let sound = |unit_price: i64, buyer: AccountId, custody: AccountId| RecoveryKind::Seize {
        good: FOOD,
        buyer,
        unit_price: q(unit_price),
        custody,
    };
    refuse(sound(0, f.market, custody));
    refuse(sound(1_000, AccountId(9_999), custody));
    // Custody belongs to the executor.
    refuse(sound(1_000, f.market, f.market));
}

fn prosecuting(f: &Fixture, term_ticks: u64) -> RecoveryProfile {
    let mut profile = civil(f);
    profile.steps[0].kind = RecoveryKind::Prosecute { term_ticks };
    profile
}

fn prosecuted(runtime: &Runtime) -> Vec<serde_json::Value> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .flat_map(|event| {
            event.inputs["prosecuted"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect()
}

/// A loan 4 ticks late is prosecuted by the court: a case for the unpaid
/// debt with the ledger as evidence, a hearing, a guilty finding, custody for
/// the declared term and release. The debt is still owed afterwards.
#[test]
fn a_late_borrower_is_prosecuted_detained_for_the_term_and_released_still_owing() {
    let f = fixture();
    let mut shark = lender(&f, 1_000_000, 0);
    shark.recovery = Some("civil".into());
    let runtime = run_with(&f, vec![shark], vec![prosecuting(&f, 6)], 60).unwrap();
    let world = runtime.world();
    let acts = prosecuted(&runtime);
    let stage_ticks = |case: &str, act: &str| -> Vec<i64> {
        acts.iter()
            .filter(|entry| entry["case"] == case && entry["act"] == act)
            .map(|entry| entry["tick"].as_i64().unwrap())
            .collect()
    };
    let cases: Vec<_> = world
        .justice()
        .cases
        .values()
        .filter(|case| case.allegation == "unpaid_debt")
        .collect();
    assert!(!cases.is_empty(), "nobody was prosecuted");
    let mut released = 0;
    for case in &cases {
        let debt = world
            .obligations()
            .iter()
            .find(|debt| case.id == format!("debt:{}", debt.id.0))
            .expect("the case names its debt");
        assert_eq!(debt.terms.kind, ObligationKind::Loan);
        let owner = world.economy().accounts[&debt.terms.debtor].owner;
        assert_eq!(owner, AccountOwner::Person(case.subject));
        assert!(case.opened.get() >= 16, "opened at {}", case.opened.get());
        assert!(!case.evidence.is_empty());
        let (opened, detained, freed) = (
            stage_ticks(&case.id, "opened"),
            stage_ticks(&case.id, "detained"),
            stage_ticks(&case.id, "released"),
        );
        assert_eq!(opened.len(), 1, "{}", case.id);
        assert!(detained.len() <= 1 && freed.len() <= detained.len());
        if let (Some(from), Some(until)) = (detained.first(), freed.first()) {
            released += 1;
            assert!(until - from >= 6, "{from}..{until}");
            assert_eq!(case.stage, CaseStage::Finalized);
            assert_eq!(case.outcome, Some(Finding::Guilty));
            assert!(!matches!(
                world.people()[&case.subject].legal_status,
                LegalStatus::Detained { .. }
            ));
            // Custody ended, not the debt.
            assert_eq!(debt.status, ObligationStatus::Open);
            let owed = world.obligation_owed(debt.id, world.tick()).unwrap();
            assert!(owed.principal.scaled() + owed.interest.scaled() >= 2_000);
        }
    }
    assert!(released > 0, "nobody served a term: {acts:?}");
    // Custody was ordered and executed by the court.
    assert!(
        world
            .justice()
            .orders
            .iter()
            .any(|order| order.action == OrderAction::Custody)
    );
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// Prosecution does not stop the taking of money: a later garnishment that
/// clears the debt before the finding leaves the borrower innocent.
#[test]
fn a_borrower_whose_debt_is_cleared_before_the_finding_is_acquitted() {
    let f = fixture();
    let mut shark = lender(&f, 1_000_000, 0);
    shark.recovery = Some("civil".into());
    let mut profile = prosecuting(&f, 6);
    profile.steps.push(RecoveryStep {
        after_ticks: 8,
        kind: RecoveryKind::Garnish {
            share_ppm: 1_000_000,
            protected: q(0),
        },
    });
    let runtime = run_with(&f, vec![shark], vec![profile], 40).unwrap();
    let world = runtime.world();
    let acts = prosecuted(&runtime);
    let acquitted: Vec<_> = world
        .justice()
        .cases
        .values()
        .filter(|case| case.allegation == "unpaid_debt" && case.outcome == Some(Finding::Innocent))
        .collect();
    assert!(!acquitted.is_empty(), "{acts:?}");
    for case in acquitted {
        let debt = world
            .obligations()
            .iter()
            .find(|debt| case.id == format!("debt:{}", debt.id.0))
            .unwrap();
        assert_eq!(debt.status, ObligationStatus::Settled);
        // Core records the proven innocence on the person.
        assert!(matches!(
            world.people()[&case.subject].legal_status,
            LegalStatus::Acquitted { .. }
        ));
        assert!(
            acts.iter()
                .all(|entry| entry["case"] != case.id.as_str() || entry["act"] != "detained")
        );
    }
    // Nobody is found guilty of a debt that was cleared.
    for case in world.justice().cases.values() {
        if case.outcome == Some(Finding::Guilty) {
            let debt = world
                .obligations()
                .iter()
                .find(|debt| case.id == format!("debt:{}", debt.id.0))
                .unwrap();
            let found = case
                .filings
                .iter()
                .find(|filing| filing.note == "finding")
                .unwrap()
                .tick;
            let receipts = world.obligation_receipts();
            let settled_before = receipts.iter().any(|receipt| {
                receipt.obligation == debt.id
                    && receipt.tick < found
                    && debt.status == ObligationStatus::Settled
                    && receipts
                        .iter()
                        .filter(|later| later.obligation == debt.id)
                        .all(|later| later.tick < found)
            });
            assert!(!settled_before, "{}", case.id);
        }
    }
}

#[test]
fn a_prosecution_step_needs_a_term() {
    let f = fixture();
    let mut shark = lender(&f, 1_000, 0);
    shark.recovery = Some("civil".into());
    assert!(matches!(
        run_with(&f, vec![shark], vec![prosecuting(&f, 0)], 0),
        Err(RuntimeError::InvalidConfig)
    ));
}

/// A harsh table: 4 ticks late, the borrower is killed under the court's
/// order. What they held pays the debt as far as it goes and the rest is
/// written off; nothing is created or destroyed.
#[test]
fn a_late_borrower_is_killed_and_the_debt_is_collected_from_what_they_leave_then_written_off() {
    let f = fixture();
    let mut shark = lender(&f, 1_000_000, 0);
    let unrecovered = run(&f, vec![shark.clone()], 24).unwrap();
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.steps[0].kind = RecoveryKind::Kill;
    let runtime = run_with(&f, vec![shark], vec![profile], 24).unwrap();
    let world = runtime.world();
    let killed: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .flat_map(|event| {
            event.inputs["killed"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    assert!(!killed.is_empty(), "nobody was killed");
    let was_alive = |person: u64| {
        unrecovered
            .world()
            .people()
            .iter()
            .any(|(id, p)| id.0 == person && p.life == LifeState::Alive)
    };
    for entry in &killed {
        let field = |name: &str| entry[name].as_i64().unwrap();
        assert!(field("tick") >= 16);
        let person = entry["debtor"].as_u64().unwrap();
        assert!(was_alive(person), "they live where nobody collects");
        let (id, dead) = world
            .people()
            .iter()
            .find(|(id, _)| id.0 == person)
            .unwrap();
        assert!(matches!(dead.life, LifeState::Dead { .. }));
        // The death names its order, issued and executed by the court.
        let order = world
            .justice()
            .orders
            .iter()
            .find(|order| order.id == entry["death_order"].as_u64().unwrap())
            .unwrap();
        assert_eq!(
            (order.action, order.target, order.executed),
            (OrderAction::Death, *id, true)
        );
        // The debt is closed on the record: collected, then written off.
        let debt = world
            .obligations()
            .iter()
            .find(|debt| debt.id.0 == entry["obligation"].as_u64().unwrap())
            .unwrap();
        assert!(
            matches!(
                debt.status,
                ObligationStatus::Settled | ObligationStatus::WrittenOff
            ),
            "{:?}",
            debt.status
        );
        assert!(field("collected") >= 0 && field("written_off") >= 0);
        assert!(field("collected") + field("written_off") > 0);
        assert_eq!(field("collected"), field("held").min(field("owed")));
        assert_eq!(field("written_off"), field("owed") - field("collected"));
    }
    // Each person dies once.
    let mut people: Vec<_> = killed
        .iter()
        .map(|entry| entry["debtor"].as_u64())
        .collect();
    people.sort();
    people.dedup();
    assert_eq!(people.len(), killed.len());
    assert_eq!(total_credits(&runtime), total_credits(&unrecovered));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// With a late fee far above what a borrower holds, the dead leave less than
/// they owe: all of it is collected and the rest is written off.
#[test]
fn what_the_dead_cannot_cover_is_written_off() {
    let f = fixture();
    let mut shark = lender(&f, 1_000_000, 0);
    shark.arrears = Some(ArrearsTerms {
        late_fee: q(100_000),
        compound: true,
        ..ArrearsTerms::default()
    });
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.steps[0].kind = RecoveryKind::Kill;
    let runtime = run_with(&f, vec![shark], vec![profile], 24).unwrap();
    let world = runtime.world();
    let killed: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .flat_map(|event| {
            event.inputs["killed"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    assert!(!killed.is_empty());
    for entry in &killed {
        let field = |name: &str| entry[name].as_i64().unwrap();
        assert!(field("owed") > 100_000);
        assert_eq!(field("collected"), field("held"));
        assert!(field("written_off") > 0);
        let debt = world
            .obligations()
            .iter()
            .find(|debt| debt.id.0 == entry["obligation"].as_u64().unwrap())
            .unwrap();
        assert_eq!(debt.status, ObligationStatus::WrittenOff);
        let wallet = AccountId(entry["wallet"].as_u64().unwrap());
        assert_eq!(
            world.economy().try_available(wallet, CREDITS).unwrap(),
            q(0)
        );
    }
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// Exile: a late borrower who belongs to a faction is expelled from it under
/// the court's order. They stay alive, unfactioned and still owing; a
/// borrower with no faction has nothing to be expelled from.
#[test]
fn a_late_borrower_is_expelled_from_their_faction_and_still_owes() {
    let f = fixture();
    let mut shark = lender(&f, 1_000_000, 0);
    let unrecovered = run(&f, vec![shark.clone()], 24).unwrap();
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.steps[0].kind = RecoveryKind::Exile;
    let runtime = run_with(&f, vec![shark], vec![profile], 24).unwrap();
    let world = runtime.world();
    let exiled: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .flat_map(|event| {
            event.inputs["exiled"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    assert!(!exiled.is_empty(), "nobody was expelled");
    let membership = |runtime: &Runtime, person: u64| {
        runtime
            .world()
            .people()
            .iter()
            .find(|(id, _)| id.0 == person)
            .map(|(_, p)| (p.relations.membership, p.life == LifeState::Alive))
            .unwrap()
    };
    for entry in &exiled {
        let person = entry["debtor"].as_u64().unwrap();
        assert!(entry["tick"].as_u64().unwrap() >= 16);
        let (before, _) = membership(&unrecovered, person);
        assert_eq!(
            before.map(|org| org.0),
            entry["organization"].as_u64(),
            "expelled from the faction they belonged to"
        );
        assert_eq!(membership(&runtime, person), (None, true));
        let order = world
            .justice()
            .orders
            .iter()
            .find(|order| order.id == entry["order"].as_u64().unwrap())
            .unwrap();
        assert_eq!((order.action, order.executed), (OrderAction::Exile, true));
        let debt = world
            .obligations()
            .iter()
            .find(|debt| debt.id.0 == entry["obligation"].as_u64().unwrap())
            .unwrap();
        assert_eq!(debt.status, ObligationStatus::Open);
    }
    // Only members were expelled, each once, and nobody else changed faction.
    let mut people: Vec<_> = exiled
        .iter()
        .map(|entry| entry["debtor"].as_u64())
        .collect();
    people.sort();
    people.dedup();
    assert_eq!(people.len(), exiled.len());
    for (id, person) in unrecovered.world().people() {
        if !people.contains(&Some(id.0)) {
            assert_eq!(
                membership(&runtime, id.0).0,
                person.relations.membership,
                "person {}",
                id.0
            );
        }
    }
    assert_eq!(
        world.departure_receipts().len(),
        exiled.len(),
        "every expulsion is a recorded departure"
    );
    assert_eq!(total_credits(&runtime), total_credits(&unrecovered));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// The market employs on deferred wages and never holds its declared payroll,
/// so it never repays them by itself.
fn firm(f: &Fixture, recovery: Vec<RecoveryProfile>) -> Scenario {
    let mut scenario = f.scenario.clone();
    scenario.config.regime = Some(RegimeConfig {
        version: 1,
        period_ticks: 4,
        employers: vec![Employer {
            id: "market".into(),
            account: f.market,
            resource: CREDITS,
            payroll_per_period: q(900_000_000),
            leader: None,
            measures: vec![Measure::DeferWages {
                max_owed: q(900_000_000),
                due_after_ticks: 8,
                interest: None,
                leader_gate: None,
            }],
            work_bound: None,
        }],
        tax: None,
        lenders: vec![],
        recovery,
        offences: None,
        disregard: vec![],
    });
    scenario
}

fn wage_debt(runtime: &Runtime) -> i64 {
    let world = runtime.world();
    world
        .obligations()
        .iter()
        .filter(|debt| debt.terms.kind == ObligationKind::Wage)
        .map(|debt| {
            let owed = world.obligation_owed(debt.id, world.tick()).unwrap();
            owed.principal.scaled() + owed.interest.scaled()
        })
        .sum()
}

/// An organization as debtor: wages 4 ticks late are garnished from the
/// employer's account under a seizure order against the organization.
#[test]
fn an_employer_s_late_wages_are_garnished_under_an_order_against_the_organization() {
    let f = fixture();
    // The market's money is moved to a resident at its site, so it cannot
    // fund wages; 5 credits come back at tick 28, far below its payroll.
    let go = |recovery: Vec<RecoveryProfile>| {
        let mut runtime = Runtime::new(firm(&f, recovery)).unwrap();
        let economy = runtime.world().economy();
        let site = economy.accounts[&f.market].location;
        let wallet = economy
            .accounts
            .values()
            .find(|account| {
                account.location == site && matches!(account.owner, AccountOwner::Person(_))
            })
            .unwrap()
            .id;
        let all = economy.try_available(f.market, CREDITS).unwrap();
        let drain = Command::new(
            "drain",
            &runtime,
            CommandPayload::Transfer {
                from: f.market,
                to: wallet,
                resource: CREDITS,
                amount: all,
            },
        );
        runtime.enqueue(drain).unwrap();
        runtime.step_n(27).unwrap();
        let back = Command::new(
            "back",
            &runtime,
            CommandPayload::Transfer {
                from: wallet,
                to: f.market,
                resource: CREDITS,
                amount: q(5_000),
            },
        );
        runtime.enqueue(back).unwrap();
        runtime.step_n(13).unwrap();
        runtime
    };
    let unrecovered = go(vec![]);
    assert!(wage_debt(&unrecovered) > 0, "the market owes late wages");
    let mut profile = civil(&f);
    profile.employers = vec!["market".into()];
    profile.steps[0].kind = RecoveryKind::Garnish {
        share_ppm: 1_000_000,
        protected: q(1_000),
    };
    let runtime = go(vec![profile.clone()]);
    let world = runtime.world();
    let market_org = match world.economy().accounts[&f.market].owner {
        AccountOwner::Organization(id) => id,
        AccountOwner::Person(_) => panic!("the market is an organization"),
    };
    let taken: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery" && event.inputs["employer"] == "market")
        .flat_map(|event| {
            event.inputs["garnished"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    assert!(!taken.is_empty(), "nothing was garnished");
    let mut total = 0;
    for entry in &taken {
        let field = |name: &str| entry[name].as_i64().unwrap();
        assert!(field("taken") > 0);
        assert!(
            field("held") - field("taken") >= 1_000,
            "the protected balance"
        );
        total += field("taken");
        let debt = world
            .obligations()
            .iter()
            .find(|debt| debt.id.0 == entry["obligation"].as_u64().unwrap())
            .unwrap();
        assert_eq!(debt.terms.kind, ObligationKind::Wage);
        assert_eq!(debt.terms.debtor, f.market);
        assert!(field("tick") as u64 >= debt.terms.due_at.get() + 4);
        let order = world
            .justice()
            .orders
            .iter()
            .find(|order| order.id == entry["order"].as_u64().unwrap())
            .unwrap();
        assert_eq!(
            (order.action, order.against),
            (OrderAction::Seizure, Some(market_org))
        );
    }
    // One standing order against the organization.
    assert_eq!(
        world
            .justice()
            .orders
            .iter()
            .filter(|order| order.against == Some(market_org))
            .count(),
        1
    );
    let mut receipted = 0;
    for receipt in world.obligation_receipts() {
        if let (
            ObligationCommand::Garnish { .. },
            fde_core::world::ObligationOutcome::Paid {
                principal,
                interest,
            },
        ) = (&receipt.input.command, receipt.outcome.clone())
        {
            receipted += principal.scaled() + interest.scaled();
        }
    }
    assert_eq!(receipted, total);
    assert!(wage_debt(&runtime) < wage_debt(&unrecovered));
    assert_eq!(total_credits(&runtime), total_credits(&unrecovered));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    // A profile cannot name an employer the table does not declare.
    profile.employers = vec!["nobody".into()];
    assert!(matches!(
        Runtime::new(firm(&f, vec![profile])),
        Err(RuntimeError::InvalidConfig)
    ));
}

/// The last step for an organization: under a court's dissolution order its
/// holdings pay the wages it owes, oldest first, the workers write off the
/// rest, and the organization is dissolved into the declared successor.
#[test]
fn an_indebted_employer_is_liquidated_and_dissolved_under_a_court_order() {
    let f = fixture();
    let court = f.scenario.world.justice().authorities[0].organization;
    let market_org = match f.scenario.world.economy().accounts[&f.market].owner {
        AccountOwner::Organization(id) => id,
        AccountOwner::Person(_) => panic!("the market is an organization"),
    };
    let judge = f.scenario.world.institutions().organizations[&court]
        .members
        .first()
        .unwrap()
        .person;
    let go = |dissolvable: bool| {
        let mut profile = civil(&f);
        profile.employers = vec!["market".into()];
        profile.steps[0].kind = RecoveryKind::Dissolve {
            successor: court,
            receiver: judge,
        };
        let mut scenario = firm(&f, vec![profile]);
        if dissolvable {
            // The scenario marks the market as dissolvable.
            let mut world = serde_json::to_value(&scenario.world).unwrap();
            let organizations = world["institutions"]["organizations"]
                .as_object_mut()
                .unwrap();
            let market = organizations
                .values_mut()
                .find(|org| org["id"] == market_org.0)
                .unwrap();
            market["lifecycle_mode"] = json!("dynamic");
            market["capacities"]
                .as_array_mut()
                .unwrap()
                .push(json!(["operating", 1]));
            scenario.world = serde_json::from_value(world).unwrap();
        }
        let mut runtime = Runtime::new(scenario).unwrap();
        let economy = runtime.world().economy();
        let site = economy.accounts[&f.market].location;
        let wallet = economy
            .accounts
            .values()
            .find(|account| {
                account.location == site && matches!(account.owner, AccountOwner::Person(_))
            })
            .unwrap()
            .id;
        let all = economy.try_available(f.market, CREDITS).unwrap();
        let drain = Command::new(
            "drain",
            &runtime,
            CommandPayload::Transfer {
                from: f.market,
                to: wallet,
                resource: CREDITS,
                amount: all,
            },
        );
        runtime.enqueue(drain).unwrap();
        runtime.step_n(26).unwrap();
        // 5 credits come back just before the step is reached.
        let back = Command::new(
            "back",
            &runtime,
            CommandPayload::Transfer {
                from: wallet,
                to: f.market,
                resource: CREDITS,
                amount: q(5_000),
            },
        );
        runtime.enqueue(back).unwrap();
        runtime.step_n(14).unwrap();
        runtime
    };
    let dissolved_entries = |runtime: &Runtime| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery")
            .flat_map(|event| {
                event.inputs["dissolved"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            })
            .collect()
    };
    // A market the scenario did not mark stays, and nothing is taken from it
    // under this step.
    let fixed = go(false);
    assert!(dissolved_entries(&fixed).is_empty());
    assert!(!fixed.world().institutions().organizations[&market_org].dissolved);
    assert!(
        fixed
            .events()
            .iter()
            .any(|event| event.kind == "regime_recovery"
                && event.inputs["blocked"].as_u64().unwrap() > 0)
    );
    assert!(fixed.world().obligation_receipts().iter().all(|receipt| {
        !matches!(
            receipt.input.command,
            ObligationCommand::Garnish { .. } | ObligationCommand::WriteOff { .. }
        )
    }));

    let runtime = go(true);
    let world = runtime.world();
    let entries = dissolved_entries(&runtime);
    assert_eq!(entries.len(), 1, "{entries:?}");
    let entry = &entries[0];
    let field = |name: &str| entry[name].as_i64().unwrap();
    assert!(world.institutions().organizations[&market_org].dissolved);
    assert_eq!(
        world.economy().accounts[&f.market].owner,
        AccountOwner::Organization(court)
    );
    assert_eq!(entry["organization"], market_org.0);
    assert_eq!(entry["successor"], court.0);
    assert!(
        field("collected") > 0 && field("written_off") > 0,
        "{entry}"
    );
    let order = world
        .justice()
        .orders
        .iter()
        .find(|order| order.id == entry["order"].as_u64().unwrap())
        .unwrap();
    assert_eq!(
        (order.action, order.against),
        (OrderAction::Dissolution, Some(market_org))
    );
    let journal = world.lifecycle_journal().last().unwrap();
    assert_eq!(journal.warrant.map(|warrant| warrant.order), Some(order.id));
    // Every wage debt that existed at the dissolution is closed on the record.
    let at = fde_types::Tick::new(entry["tick"].as_u64().unwrap());
    let (mut paid, mut written) = (0, 0);
    for debt in world.obligations() {
        if debt.terms.kind == ObligationKind::Wage && debt.terms.due_at.get() <= at.get() + 8 {
            let created_before = world
                .obligation_receipts()
                .iter()
                .any(|receipt| receipt.obligation == debt.id && receipt.tick < at);
            if created_before {
                assert!(
                    matches!(
                        debt.status,
                        ObligationStatus::Settled | ObligationStatus::WrittenOff
                    ),
                    "{:?}",
                    debt.status
                );
            }
        }
    }
    for receipt in world.obligation_receipts() {
        if receipt.tick != at {
            continue;
        }
        match (&receipt.input.command, receipt.outcome.clone()) {
            (
                ObligationCommand::Garnish { .. },
                fde_core::world::ObligationOutcome::Paid {
                    principal,
                    interest,
                },
            ) => paid += principal.scaled() + interest.scaled(),
            (
                ObligationCommand::WriteOff { .. },
                fde_core::world::ObligationOutcome::WrittenOff {
                    principal,
                    interest,
                },
            ) => written += principal.scaled() + interest.scaled(),
            _ => {}
        }
    }
    assert_eq!((paid, written), (field("collected"), field("written_off")));
    // The successor keeps the market's scheduled production going.
    assert!(
        runtime
            .events()
            .iter()
            .any(|event| event.kind == "production_completed" && event.tick > at),
        "no production after the dissolution"
    );
    assert_eq!(total_credits(&runtime), total_credits(&fixed));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// A loan shark: the lender's own organization, which holds no legal
/// authority, takes late debts by force. No order is issued; every taking is
/// on the record as an offence by the lender against the borrower.
#[test]
fn a_private_profile_takes_by_force_and_every_taking_is_an_offence() {
    let f = fixture();
    let market = f.scenario.world.economy().accounts[&f.market].owner;
    let AccountOwner::Organization(market_org) = market else {
        panic!("the market account belongs to an organization")
    };
    let mut shark = lender(&f, 1_000_000, 0);
    let unrecovered = run(&f, vec![shark.clone()], 24).unwrap();
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.issuer = market_org;
    profile.executor = market_org;
    profile.private = true;
    profile.collector = Some(steward(&f));
    let runtime = run_with(&f, vec![shark.clone()], vec![profile.clone()], 24).unwrap();
    let world = runtime.world();
    let taken: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .inspect(|event| assert_eq!(event.inputs["private"], true))
        .flat_map(|event| {
            event.inputs["garnished"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    assert!(!taken.is_empty(), "nothing was taken");
    assert!(world.justice().orders.is_empty(), "no order was issued");
    let offences = world.offences();
    assert_eq!(offences.len(), taken.len());
    let mut total = 0;
    for (entry, offence) in taken.iter().zip(offences) {
        let field = |name: &str| entry[name].as_i64().unwrap();
        assert_eq!(entry["offence"].as_u64(), Some(offence.sequence));
        assert_eq!(field("taken"), offence.taken.scaled());
        assert!(field("tick") >= 16);
        assert!(field("taken") <= (field("held") - 500) / 2);
        assert_eq!(offence.offender, market);
        assert_eq!(offence.hand, steward(&f));
        assert!(matches!(offence.victim, AccountOwner::Person(_)));
        total += field("taken");
    }
    assert!(total > 0);
    assert!(
        world
            .obligation_receipts()
            .iter()
            .all(|receipt| !matches!(receipt.input.command, ObligationCommand::Garnish { .. }))
    );
    assert!(loan_debt(&runtime) < loan_debt(&unrecovered));
    assert_eq!(total_credits(&runtime), total_credits(&unrecovered));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    // Somebody has to do the taking, and it is one of the lender's own.
    for collector in [None, Some(PersonId(5))] {
        let mut nobody = profile.clone();
        nobody.collector = collector;
        assert!(matches!(
            run_with(&f, vec![shark.clone()], vec![nobody], 0),
            Err(RuntimeError::InvalidConfig)
        ));
    }
    // For now a private profile only takes money.
    profile.steps[0].kind = RecoveryKind::Kill;
    assert!(matches!(
        run_with(&f, vec![shark], vec![profile], 0),
        Err(RuntimeError::InvalidConfig)
    ));
}

/// A living member of the market organization: its collector.
fn steward(f: &Fixture) -> PersonId {
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    f.scenario.world.institutions().organizations[&market]
        .members
        .iter()
        .find(|member| member.left.is_none())
        .expect("the market has a member")
        .person
}

fn run_shark(f: &Fixture, offences: Option<OffenceRule>, ticks: u32) -> Runtime {
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    let mut shark = lender(f, 1_000_000, 0);
    shark.recovery = Some("civil".into());
    let mut profile = civil(f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(f));
    let mut scenario = f.scenario.clone();
    let mut probe = run_with(f, vec![shark], vec![profile], 0).unwrap();
    let mut regime = probe.config().regime.clone().unwrap();
    regime.offences = offences;
    scenario.config.regime = Some(regime);
    probe = Runtime::new(scenario).unwrap();
    probe.step_n(ticks).unwrap();
    probe
}

/// The court prosecutes the collector for a taking by force: a case for the
/// offence with the offence record as evidence, a guilty finding and custody
/// for the declared term. A collector in custody takes nothing.
#[test]
fn the_collector_is_prosecuted_for_a_taking_and_takes_nothing_from_custody() {
    let f = fixture();
    let civil = civil(&f);
    let rule = OffenceRule {
        court: civil.issuer,
        executor: civil.executor,
        jurisdiction: civil.jurisdiction.clone(),
        term_ticks: 12,
        restitution: None,
        conduct: None,
    };
    let unpunished = run_shark(&f, None, 44);
    let runtime = run_shark(&f, Some(rule.clone()), 44);
    let collector = steward(&f);
    let acts: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_offences")
        .flat_map(|event| {
            event.inputs["prosecuted"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    let first = runtime.world().offences()[0].clone();
    let case_id = format!("offence:{}", first.sequence);
    let of_first: Vec<_> = acts
        .iter()
        .filter(|act| act["case"] == case_id.as_str())
        .map(|act| {
            assert_eq!(act["offender"].as_u64(), Some(collector.0));
            assert_eq!(act["offence"].as_u64(), Some(first.sequence));
            (
                act["act"].as_str().unwrap().to_owned(),
                act["tick"].as_u64().unwrap(),
            )
        })
        .collect();
    let names: Vec<_> = of_first.iter().map(|(act, _)| act.as_str()).collect();
    assert_eq!(
        names,
        [
            "opened",
            "hearing",
            "convicted",
            "detained",
            "released",
            "closed"
        ]
    );
    assert!(of_first[0].1 >= first.tick.get());
    let at = |name: &str| of_first.iter().find(|(act, _)| act == name).unwrap().1;
    assert_eq!(at("released") - at("convicted"), 12);
    let case = &runtime.world().justice().cases[&case_id];
    assert_eq!(case.subject, collector);
    assert_eq!(case.allegation, "taking_by_force");
    assert_eq!(case.evidence.len(), 1);
    assert_eq!(case.evidence[0].id, format!("offence:{}", first.sequence));
    // Nothing is taken while the collector is detained.
    let (from, to) = (at("detained"), at("released"));
    let during = |runtime: &Runtime| {
        runtime
            .world()
            .offences()
            .iter()
            .filter(|offence| (from + 1..to).contains(&offence.tick.get()))
            .count()
    };
    assert_eq!(during(&runtime), 0);
    assert!(
        during(&unpunished) > 0,
        "the unpunished collector kept taking"
    );
    assert!(runtime.world().offences().len() < unpunished.world().offences().len());
    assert!(unpunished.world().justice().cases.is_empty());
    assert_eq!(total_credits(&runtime), total_credits(&unpunished));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    // The rule needs a real court and a term.
    let mut bad = rule;
    bad.term_ticks = 0;
    let mut scenario = f.scenario.clone();
    let mut regime = runtime.config().regime.clone().unwrap();
    regime.offences = Some(bad);
    scenario.config.regime = Some(regime);
    assert!(matches!(
        Runtime::new(scenario),
        Err(RuntimeError::InvalidConfig)
    ));
}

/// A loan shark's collector injures a borrower whose loan is late. Nothing
/// is paid by it; the injured borrower does no work until healed; each
/// injury is an offence on the record, and nobody is injured twice at once.
#[test]
fn a_private_profile_injures_a_late_borrower_who_cannot_work_until_healed() {
    let f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    let mut shark = lender(&f, 1_000_000, 0);
    let unrecovered = run(&f, vec![shark.clone()], 40).unwrap();
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(&f));
    profile.steps[0].kind = RecoveryKind::Injure {
        severity: 40,
        heal_ticks: 6,
    };
    let runtime = run_with(&f, vec![shark.clone()], vec![profile.clone()], 40).unwrap();
    let world = runtime.world();
    let injured: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .flat_map(|event| {
            event.inputs["injured"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    assert!(!injured.is_empty(), "nobody was injured");
    let offences = world.offences();
    assert_eq!(offences.len(), injured.len());
    for (entry, offence) in injured.iter().zip(offences) {
        let field = |name: &str| entry[name].as_u64().unwrap();
        let injury = offence.injury.expect("the offence is an injury");
        assert_eq!(field("offence"), offence.sequence);
        assert_eq!(field("obligation"), offence.obligation.0);
        assert_eq!((field("severity"), injury.severity), (40, 40));
        assert_eq!(field("heals_at"), injury.heals_at.get());
        assert_eq!(field("heals_at"), field("tick") + 6);
        assert_eq!(offence.taken, Quantity::ZERO);
        assert_eq!(offence.hand, steward(&f));
        let AccountOwner::Person(victim) = offence.victim else {
            panic!("the victim is a person")
        };
        assert_eq!(field("debtor"), victim.0);
        assert_ne!(victim, steward(&f), "the collector injured himself");
        // No work while injured.
        let worked = world.people()[&victim]
            .activity_history
            .iter()
            .filter(|event| {
                event.action == ActionKind::Work
                    && (field("tick") + 1..field("heals_at")).contains(&event.tick.get())
            })
            .count();
        assert_eq!(worked, 0, "person {} worked while injured", victim.0);
        // Not injured again before healing.
        let again = offences
            .iter()
            .filter(|other| {
                other.victim == offence.victim
                    && (offence.tick.get() + 1..injury.heals_at.get()).contains(&other.tick.get())
            })
            .count();
        assert_eq!(again, 0);
    }
    // Violence collects nothing. The collector does not borrow from the
    // lender he collects for, so his own debt in the run with no profile is
    // left out of the comparison.
    let owed_by_others = |runtime: &Runtime| -> i64 {
        let world = runtime.world();
        world
            .obligations()
            .iter()
            .filter(|debt| {
                debt.terms.kind == ObligationKind::Loan
                    && world.economy().accounts[&debt.terms.debtor].owner
                        != AccountOwner::Person(steward(&f))
            })
            .map(|debt| {
                let owed = world.obligation_owed(debt.id, world.tick()).unwrap();
                owed.principal.scaled() + owed.interest.scaled()
            })
            .sum()
    };
    assert!(owed_by_others(&runtime) >= owed_by_others(&unrecovered));
    assert_eq!(total_credits(&runtime), total_credits(&unrecovered));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    // A court does not injure, and an injury is a real one.
    let mut lawful = profile.clone();
    lawful.private = false;
    lawful.collector = None;
    let mut none = profile;
    none.steps[0].kind = RecoveryKind::Injure {
        severity: 0,
        heal_ticks: 6,
    };
    for bad in [lawful, none] {
        assert!(matches!(
            run_with(&f, vec![shark.clone()], vec![bad], 0),
            Err(RuntimeError::InvalidConfig)
        ));
    }
}

/// Kin liability under a loan shark: what a late borrower cannot cover is
/// taken from the members of their household, and each of those takings is
/// an offence against the relative.
#[test]
fn a_private_profile_takes_a_late_debt_from_the_borrower_s_household() {
    let mut f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    // Residents 5 to 8 live as two households.
    f.scenario
        .world
        .declare_households(vec![
            Household {
                id: 1,
                members: vec![PersonId(5), PersonId(6)],
            },
            Household {
                id: 2,
                members: vec![PersonId(7), PersonId(8)],
            },
        ])
        .unwrap();
    let mut shark = lender(&f, 1_000_000, 0);
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(&f));
    // A tenth of what the borrower holds does not cover the debt.
    profile.steps[0].kind = RecoveryKind::Garnish {
        share_ppm: 100_000,
        protected: q(500),
    };
    let alone = run_with(&f, vec![shark.clone()], vec![profile.clone()], 32).unwrap();
    profile.kin = true;
    let runtime = run_with(&f, vec![shark.clone()], vec![profile.clone()], 32).unwrap();
    let world = runtime.world();
    let taken: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .flat_map(|event| {
            event.inputs["garnished"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    let from_kin: Vec<_> = taken
        .iter()
        .filter(|entry| !entry["kin"].is_null())
        .collect();
    assert!(!from_kin.is_empty(), "nothing was taken from a relative");
    for entry in &from_kin {
        let field = |name: &str| entry[name].as_u64().unwrap();
        let (debtor, kin) = (PersonId(field("debtor")), PersonId(field("kin")));
        assert!(world.are_kin(debtor, kin));
        let offence = &world.offences()[usize::try_from(field("offence")).unwrap() - 1];
        assert_eq!(offence.victim, AccountOwner::Person(kin));
        assert_eq!(offence.obligation.0, field("obligation"));
        assert_eq!(offence.taken.scaled(), entry["taken"].as_i64().unwrap());
        let debt = world
            .obligations()
            .iter()
            .find(|debt| debt.id == offence.obligation)
            .unwrap();
        assert_eq!(debt.debtor_owner, AccountOwner::Person(debtor));
    }
    assert_eq!(world.offences().len(), taken.len());
    // Nobody outside a household pays for another.
    assert!(alone.world().offences().iter().all(|offence| {
        alone
            .world()
            .obligations()
            .iter()
            .any(|debt| debt.id == offence.obligation && debt.debtor_owner == offence.victim)
    }));
    // At the first recovery turn the household's money lowers what is still
    // owed on the late loans. Totals are not comparable: whoever is paid off
    // borrows again in the same turn.
    let late_after_first_turn = |kin: bool| -> i64 {
        let mut profile = profile.clone();
        profile.kin = kin;
        let runtime = run_with(&f, vec![shark.clone()], vec![profile], 16).unwrap();
        runtime
            .world()
            .obligations()
            .iter()
            .filter(|debt| debt.terms.kind == ObligationKind::Loan && debt.terms.due_at.get() <= 12)
            .map(|debt| debt.principal_outstanding.scaled() + debt.interest_outstanding.scaled())
            .sum()
    };
    assert!(late_after_first_turn(true) < late_after_first_turn(false));
    assert_eq!(total_credits(&runtime), total_credits(&alone));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    // Only a private profile reaches the household.
    profile.private = false;
    profile.collector = None;
    assert!(matches!(
        run_with(&f, vec![shark], vec![profile], 0),
        Err(RuntimeError::InvalidConfig)
    ));
}

/// The regime of `run_with`, plus the market as an employer with two
/// positions a period.
fn bonded_run(
    f: &Fixture,
    recovery: Vec<RecoveryProfile>,
    ticks: u32,
) -> Result<Runtime, RuntimeError> {
    let mut shark = lender(f, 1_000_000, 0);
    shark.recovery = (!recovery.is_empty()).then(|| "civil".into());
    let probe = run_with(f, vec![], vec![], 0)?;
    let mut regime = probe.config().regime.clone().unwrap();
    regime.lenders = vec![shark];
    regime.recovery = recovery;
    let mut market = regime.employers[0].clone();
    market.id = "market".into();
    market.account = f.market;
    market.work_bound = Some(WorkBound {
        positions: 2,
        reserve_draw_per_period: q(0),
        reserve_floor: q(0),
        over_limit: OverLimit::Refuse,
        vacancies: Vacancies::StableOrder,
        retained_share_ppm: 0,
    });
    regime.employers.push(market);
    let mut scenario = f.scenario.clone();
    scenario.config.regime = Some(regime);
    let mut runtime = Runtime::new(scenario)?;
    if ticks > 0 {
        runtime.step_n(ticks).unwrap();
    }
    Ok(runtime)
}

/// Debt bondage under a loan shark: a late borrower is bound to work for
/// the market. The bond is an offence on the record; the bound are offered
/// the market's positions before anyone else.
#[test]
fn a_private_profile_binds_a_late_borrower_to_work_for_an_employer() {
    let f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    let mut profile = civil(&f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(&f));
    profile.steps[0].kind = RecoveryKind::Bond { employer: f.market };
    let free = bonded_run(&f, vec![], 40).unwrap();
    let runtime = bonded_run(&f, vec![profile.clone()], 40).unwrap();
    let world = runtime.world();
    let bonded: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .flat_map(|event| {
            event.inputs["bonded"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    assert!(!bonded.is_empty(), "nobody was bound");
    let mut people = Vec::new();
    for entry in &bonded {
        let field = |name: &str| entry[name].as_u64().unwrap();
        let offence = &world.offences()[usize::try_from(field("offence")).unwrap() - 1];
        let person = PersonId(field("debtor"));
        assert_eq!(offence.victim, AccountOwner::Person(person));
        assert_eq!(offence.bound_to, Some(f.market));
        assert_eq!(offence.hand, steward(&f));
        assert_eq!(field("employer"), f.market.0);
        assert_ne!(person, steward(&f));
        people.push((person, field("tick")));
    }
    // Still bound while the debt is open, and bound once at a time.
    let (person, since) = people[0];
    let bond = world.bond_of(person).expect("the debt is still open");
    assert_eq!(bond.employer, f.market);
    assert!(bond.since.get() >= since);
    // The bound get the market's positions first: they work more than they
    // did free, and nobody else gains work.
    let work = |runtime: &Runtime, bound: bool| -> usize {
        runtime
            .world()
            .people()
            .values()
            .filter(|person| people.iter().any(|(id, _)| *id == person.id) == bound)
            .map(|person| {
                person
                    .activity_history
                    .iter()
                    .filter(|event| event.action == ActionKind::Work && event.tick.get() > since)
                    .count()
            })
            .sum()
    };
    assert!(work(&runtime, true) > work(&free, true));
    assert!(work(&runtime, false) <= work(&free, false));
    assert_eq!(total_credits(&runtime), total_credits(&free));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    // A court does not bind, and the employer must be declared.
    let mut lawful = profile.clone();
    lawful.private = false;
    lawful.collector = None;
    let mut nowhere = profile;
    nowhere.steps[0].kind = RecoveryKind::Bond {
        employer: AccountId(9_999),
    };
    for bad in [lawful, nowhere] {
        assert!(matches!(
            bonded_run(&f, vec![bad], 0),
            Err(RuntimeError::InvalidConfig)
        ));
    }
}

/// Harm to kin: when a late borrower is already hurt, the collector of a
/// profile with kin liability injures a member of their household instead.
#[test]
fn a_private_profile_injures_a_relative_when_the_borrower_is_already_hurt() {
    let mut f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    f.scenario
        .world
        .declare_households(vec![Household {
            id: 1,
            members: vec![PersonId(1), PersonId(5)],
        }])
        .unwrap();
    let mut shark = lender(&f, 1_000_000, 0);
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(&f));
    // An injury outlasts the period, so the borrower is still hurt next turn.
    profile.steps[0].kind = RecoveryKind::Injure {
        severity: 40,
        heal_ticks: 12,
    };
    let injuries = |runtime: &Runtime| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery")
            .flat_map(|event| {
                event.inputs["injured"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            })
            .collect()
    };
    let alone = run_with(&f, vec![shark.clone()], vec![profile.clone()], 28).unwrap();
    assert!(injuries(&alone).iter().all(|entry| entry["kin"].is_null()));
    profile.kin = true;
    let runtime = run_with(&f, vec![shark], vec![profile], 28).unwrap();
    let world = runtime.world();
    let all = injuries(&runtime);
    let to_kin: Vec<_> = all.iter().filter(|entry| !entry["kin"].is_null()).collect();
    assert!(!to_kin.is_empty(), "no relative was injured");
    for entry in &to_kin {
        let field = |name: &str| entry[name].as_u64().unwrap();
        let (debtor, kin) = (PersonId(field("debtor")), PersonId(field("kin")));
        assert_eq!((debtor, kin), (PersonId(5), PersonId(1)));
        assert!(world.are_kin(debtor, kin));
        let offence = &world.offences()[usize::try_from(field("offence")).unwrap() - 1];
        assert_eq!(offence.victim, AccountOwner::Person(kin));
        assert_eq!(offence.obligation.0, field("obligation"));
        assert!(offence.injury.is_some());
        // The borrower was still hurt when the relative was.
        assert!(world.offences().iter().any(|earlier| {
            earlier.victim == AccountOwner::Person(debtor)
                && earlier.injury.is_some_and(|injury| {
                    earlier.tick < offence.tick && injury.heals_at > offence.tick
                })
        }));
    }
    assert_eq!(world.offences().len(), all.len());
    assert!(world.offences().len() > alone.world().offences().len());
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// Deterrence: with a declared debt rule, residents whose loans are late
/// take more paid work than the same residents without the rule.
#[test]
fn a_declared_debt_rule_makes_late_borrowers_work_more() {
    let run_ruled = |rule: Option<serde_json::Value>| -> Runtime {
        let mut f = fixture();
        if let Some(rule) = rule {
            let mut world = serde_json::to_value(&f.scenario.world).unwrap();
            // The rule is part of the scenario's opening rules.
            world["decisions"]["weights"]["debt"] = rule.clone();
            for snapshot in world["rules_history"].as_array_mut().unwrap() {
                snapshot["decisions"]["weights"]["debt"] = rule.clone();
            }
            f.scenario.world = serde_json::from_value(world).unwrap();
        }
        run(&f, vec![lender(&f, 1_000_000, 0)], 40).unwrap()
    };
    let plain = run_ruled(None);
    let ruled = run_ruled(Some(json!({
        "full_after_ticks": 8,
        "earning_boost_percent": 300,
        "spending_penalty_percent": 300,
    })));
    // Loans fall due at tick 12; before that the two runs are the same.
    let work = |runtime: &Runtime, from: u64| -> usize {
        runtime
            .world()
            .people()
            .values()
            .map(|person| {
                person
                    .activity_history
                    .iter()
                    .filter(|event| event.action == ActionKind::Work && event.tick.get() >= from)
                    .count()
            })
            .sum()
    };
    assert_eq!(
        work(&plain, 0) - work(&plain, 12),
        work(&ruled, 0) - work(&ruled, 12)
    );
    assert!(work(&ruled, 12) > work(&plain, 12));
    assert!(loan_debt(&ruled) <= loan_debt(&plain));
    assert_eq!(total_credits(&ruled), total_credits(&plain));
}

/// Slice A9, the robbery experiment: an outside hand empties the loan
/// shark's cash at a declared tick. It is an ordinary audited command; what
/// follows comes out of the rules.
#[test]
fn robbing_the_loan_shark_is_an_audited_command_with_consequences() {
    let f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    let mut shark = lender(&f, 1_000_000, 0);
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(&f));
    let robber = PersonId(8);
    let go = |rob: bool| -> (Runtime, i64) {
        let mut runtime = run_with(&f, vec![shark.clone()], vec![profile.clone()], 0).unwrap();
        runtime.step_n(18).unwrap();
        let economy = runtime.world().economy();
        let loot = economy.try_available(f.market, CREDITS).unwrap();
        if rob {
            let wallet = economy
                .accounts
                .values()
                .find(|account| {
                    account.owner == AccountOwner::Person(robber)
                        && account.balances.contains_key(&CREDITS)
                })
                .unwrap()
                .id;
            let command = Command::new(
                "robbery",
                &runtime,
                CommandPayload::Transfer {
                    from: f.market,
                    to: wallet,
                    resource: CREDITS,
                    amount: loot,
                },
            );
            runtime.enqueue(command).unwrap();
        }
        runtime.step_n(30).unwrap();
        (runtime, loot.scaled())
    };
    let (untouched, _) = go(false);
    let (robbed, loot) = go(true);
    assert!(loot > 0);
    // The robbery is on the record as a command, and no money was made.
    assert!(
        robbed
            .events()
            .iter()
            .any(|event| event.kind == "command_applied" && event.tick.get() == 19)
    );
    assert_eq!(total_credits(&robbed), total_credits(&untouched));
    // The same world up to the robbery.
    let until = |runtime: &Runtime, tick: u64| {
        loans(runtime)
            .iter()
            .filter(|event| event.tick.get() <= tick)
            .count()
    };
    assert_eq!(until(&robbed, 18), until(&untouched, 18));
    // Afterwards the shark has less to lend and to pay wages with.
    let after = |runtime: &Runtime| loans(runtime).len() - until(runtime, 18);
    let wealth = |runtime: &Runtime, person: PersonId| -> i64 {
        runtime
            .world()
            .economy()
            .accounts
            .values()
            .filter(|account| account.owner == AccountOwner::Person(person))
            .filter_map(|account| account.balances.get(&CREDITS))
            .map(|balance| balance.available.scaled())
            .sum()
    };
    let work = |runtime: &Runtime| -> usize {
        runtime
            .world()
            .people()
            .values()
            .map(|person| {
                person
                    .activity_history
                    .iter()
                    .filter(|event| event.action == ActionKind::Work && event.tick.get() > 19)
                    .count()
            })
            .sum()
    };
    let taken = |runtime: &Runtime| -> i64 {
        runtime
            .world()
            .offences()
            .iter()
            .filter(|offence| offence.tick.get() > 19)
            .map(|offence| offence.taken.scaled())
            .sum()
    };
    assert!(after(&robbed) <= after(&untouched));
    assert!(wealth(&robbed, robber) > wealth(&untouched, robber));
    // The shark is also the employer here: with its cash gone, less work is
    // paid for. It goes on collecting what it is owed all the same.
    assert!(work(&robbed) < work(&untouched));
    assert_eq!(taken(&robbed), taken(&untouched));
    // Nothing in the rules answers the robbery itself.
    assert_eq!(
        robbed.world().offences().len(),
        untouched.world().offences().len()
    );
}

/// A robbery done as a robbery: the outside hand takes the lender's cash
/// through the core act. It has a victim on the record, and a court that
/// prosecutes offences tries the robber and holds them for the term.
#[test]
fn a_robber_of_the_lender_is_on_the_record_and_prosecuted() {
    let f = fixture();
    let robber = PersonId(8);
    let civil = civil(&f);
    let rule = OffenceRule {
        court: civil.issuer,
        executor: civil.executor,
        jurisdiction: civil.jurisdiction.clone(),
        term_ticks: 12,
        restitution: None,
        conduct: None,
    };
    let go = |offences: Option<OffenceRule>| -> Runtime {
        let probe = run_with(&f, vec![lender(&f, 1_000_000, 0)], vec![], 0).unwrap();
        let mut regime = probe.config().regime.clone().unwrap();
        regime.offences = offences;
        let mut scenario = f.scenario.clone();
        scenario.config.regime = Some(regime);
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(18).unwrap();
        let economy = runtime.world().economy();
        let wallet = economy
            .accounts
            .values()
            .find(|account| {
                account.owner == AccountOwner::Person(robber)
                    && account.location == economy.accounts[&f.market].location
                    && account.balances.contains_key(&CREDITS)
            })
            .unwrap()
            .id;
        let command = Command::new(
            "robbery",
            &runtime,
            CommandPayload::Rob {
                robber,
                from: f.market,
                to: wallet,
                resource: CREDITS,
                amount: q(1_000_000_000),
            },
        );
        runtime.enqueue(command).unwrap();
        runtime.step_n(30).unwrap();
        runtime
    };
    let unpunished = go(None);
    let runtime = go(Some(rule));
    for runtime in [&unpunished, &runtime] {
        let robberies = runtime.world().robberies();
        assert_eq!(robberies.len(), 1);
        assert_eq!(robberies[0].input.robber, robber);
        assert_eq!(robberies[0].tick.get(), 19);
        assert!(robberies[0].taken.scaled() > 100_000);
        assert!(matches!(robberies[0].victim, AccountOwner::Organization(_)));
    }
    assert!(unpunished.world().justice().cases.is_empty());
    assert_eq!(
        unpunished.world().people()[&robber].legal_status,
        LegalStatus::Free
    );
    let case = &runtime.world().justice().cases["robbery:1"];
    assert_eq!(case.subject, robber);
    assert_eq!(case.allegation, "robbery");
    assert_eq!(case.evidence[0].id, "robbery:1");
    let acts: Vec<_> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_offences")
        .flat_map(|event| {
            event.inputs["prosecuted"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter(|act| act["case"] == "robbery:1")
        .map(|act| act["act"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        acts,
        [
            "opened",
            "hearing",
            "convicted",
            "detained",
            "released",
            "closed"
        ]
    );
    assert_eq!(total_credits(&runtime), total_credits(&unpunished));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// Phase acceptance, lender comparison: the same world and seed, the same
/// sum lent and missed, once by a bank that goes through the court and once
/// by a loan shark that does not.
#[test]
fn a_bank_recovers_through_the_court_and_a_loan_shark_by_force() {
    let mut f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    f.scenario
        .world
        .declare_households(vec![
            Household {
                id: 1,
                members: vec![PersonId(5), PersonId(6)],
            },
            Household {
                id: 2,
                members: vec![PersonId(7), PersonId(8)],
            },
        ])
        .unwrap();
    let court = civil(&f);
    let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
    // A tenth a period does not clear a 12-credit loan before the later
    // steps are reached.
    let take = RecoveryKind::Garnish {
        share_ppm: 100_000,
        protected: q(500),
    };
    let mut bank = court.clone();
    bank.steps = vec![
        step(4, take),
        step(12, RecoveryKind::Prosecute { term_ticks: 6 }),
    ];
    let mut shark = court.clone();
    shark.issuer = market;
    shark.executor = market;
    shark.private = true;
    shark.collector = Some(steward(&f));
    shark.kin = true;
    shark.steps = vec![
        step(4, take),
        step(
            8,
            RecoveryKind::Injure {
                severity: 40,
                heal_ticks: 6,
            },
        ),
        step(12, RecoveryKind::Bond { employer: f.market }),
    ];
    let go = |profile: RecoveryProfile, rate_ppm: u32| -> Runtime {
        let mut lender = lender(&f, 1_000_000, 0);
        lender.interest = Some(InterestRule {
            rate_ppm,
            period_ticks: 4,
        });
        lender.loan = q(12_000);
        lender.recovery = Some("civil".into());
        let probe = run_with(&f, vec![], vec![], 0).unwrap();
        let mut regime = probe.config().regime.clone().unwrap();
        let mut employer = regime.employers[0].clone();
        employer.id = "market".into();
        employer.account = f.market;
        regime.employers.push(employer);
        regime.lenders = vec![lender];
        regime.recovery = vec![profile];
        regime.offences = Some(OffenceRule {
            court: court.issuer,
            executor: court.executor,
            jurisdiction: court.jurisdiction.clone(),
            term_ticks: 6,
            restitution: None,
            conduct: None,
        });
        let mut scenario = f.scenario.clone();
        scenario.config.regime = Some(regime);
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(60).unwrap();
        runtime
    };
    let banked = go(bank, 100_000);
    let sharked = go(shark, 500_000);
    let count = |runtime: &Runtime, list: &str| -> usize {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery")
            .map(|event| event.inputs[list].as_array().map_or(0, Vec::len))
            .sum()
    };
    let collected = |runtime: &Runtime| -> i64 {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery")
            .flat_map(|event| {
                event.inputs["garnished"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            })
            .map(|entry| entry["taken"].as_i64().unwrap())
            .sum()
    };
    let cases = |runtime: &Runtime, prefix: &str| -> usize {
        runtime
            .world()
            .justice()
            .cases
            .keys()
            .filter(|id| id.starts_with(prefix))
            .count()
    };
    // The bank: every taking under an order, nobody harmed, debtors tried.
    assert!(collected(&banked) > 0);
    assert!(banked.world().offences().is_empty());
    assert_eq!(
        (count(&banked, "injured"), count(&banked, "bonded")),
        (0, 0)
    );
    assert!(cases(&banked, "debt:") > 0);
    assert_eq!(cases(&banked, "offence:"), 0);
    // The shark: no order of its own, every act an offence, its collector
    // tried by the court; the debtors are never taken to court.
    assert!(collected(&sharked) > 0);
    assert!(count(&sharked, "injured") > 0);
    assert!(count(&sharked, "bonded") > 0);
    // The shark's interest outruns what it collects.
    assert!(loan_debt(&sharked) > loan_debt(&banked));
    assert!(!sharked.world().offences().is_empty());
    assert_eq!(cases(&sharked, "debt:"), 0);
    assert!(cases(&sharked, "offence:") > 0);
    assert!(
        sharked
            .world()
            .justice()
            .orders
            .iter()
            .all(|order| order.action == OrderAction::Custody && order.target == steward(&f))
    );
    assert_eq!(total_credits(&banked), total_credits(&sharked));
}

/// Phase acceptance, the two court tables, on three seeds: a civil table
/// (garnish, then prosecute) and a harsh one (garnish, then death), for the
/// same 12-credit loan missed.
#[test]
fn a_civil_table_keeps_debtors_alive_and_a_harsh_table_does_not() {
    for seed in [1517, 1518, 1519] {
        let mut f = fixture();
        f.scenario = Scenario::laboratory_of_kind(
            LaboratoryKind::DailyLifeRegional,
            seed,
            LaboratoryOptions {
                population: 8,
                household_size: 0,
            },
            None,
        )
        .unwrap();
        let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
        let take = RecoveryKind::Garnish {
            share_ppm: 100_000,
            protected: q(500),
        };
        let mut civil_table = civil(&f);
        civil_table.steps = vec![
            step(4, take),
            step(12, RecoveryKind::Prosecute { term_ticks: 6 }),
        ];
        let mut harsh_table = civil(&f);
        harsh_table.steps = vec![step(4, take), step(12, RecoveryKind::Kill)];
        let go = |profile: RecoveryProfile| -> Runtime {
            let mut lender = lender(&f, 1_000_000, 0);
            lender.loan = q(12_000);
            lender.recovery = Some("civil".into());
            run_with(&f, vec![lender], vec![profile], 60).unwrap()
        };
        let (civil_run, harsh_run) = (go(civil_table), go(harsh_table));
        let dead = |runtime: &Runtime| {
            runtime
                .world()
                .people()
                .values()
                .filter(|person| person.life != LifeState::Alive)
                .count()
        };
        let open = |runtime: &Runtime| {
            runtime
                .world()
                .obligations()
                .iter()
                .filter(|debt| {
                    debt.terms.kind == ObligationKind::Loan
                        && matches!(
                            debt.status,
                            ObligationStatus::Open | ObligationStatus::Defaulted
                        )
                })
                .count()
        };
        let written_off = |runtime: &Runtime| {
            runtime
                .world()
                .obligations()
                .iter()
                .filter(|debt| {
                    debt.terms.kind == ObligationKind::Loan
                        && debt.status == ObligationStatus::WrittenOff
                })
                .count()
        };
        // Civil: nobody dies, debtors are tried, the debts stay on record.
        assert_eq!(dead(&civil_run), 0, "seed {seed}");
        assert!(!civil_run.world().justice().cases.is_empty(), "seed {seed}");
        assert_eq!(written_off(&civil_run), 0, "seed {seed}");
        // Harsh: at least one debtor dies, and fewer debts are left open.
        assert!(dead(&harsh_run) > 0, "seed {seed}");
        assert!(open(&harsh_run) < open(&civil_run), "seed {seed}");
        assert!(civil_run.world().offences().is_empty() && harsh_run.world().offences().is_empty());
        assert_eq!(total_credits(&civil_run), total_credits(&harsh_run));
    }
}

/// Restitution: where the offence rule declares it, the court orders what a
/// convicted robber still holds returned to the account robbed.
#[test]
fn a_convicted_robber_returns_the_loot_where_the_rule_orders_restitution() {
    let f = fixture();
    let robber = PersonId(8);
    let civil = civil(&f);
    let go = |restitution: Option<Restitution>| -> Runtime {
        let probe = run_with(&f, vec![lender(&f, 1_000_000, 0)], vec![], 0).unwrap();
        let mut regime = probe.config().regime.clone().unwrap();
        regime.offences = Some(OffenceRule {
            court: civil.issuer,
            executor: civil.executor,
            jurisdiction: civil.jurisdiction.clone(),
            term_ticks: 12,
            restitution,
            conduct: None,
        });
        let mut scenario = f.scenario.clone();
        scenario.config.regime = Some(regime);
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(18).unwrap();
        let economy = runtime.world().economy();
        let wallet = economy
            .accounts
            .values()
            .find(|account| {
                account.owner == AccountOwner::Person(robber)
                    && account.location == economy.accounts[&f.market].location
                    && account.balances.contains_key(&CREDITS)
            })
            .unwrap()
            .id;
        let command = Command::new(
            "robbery",
            &runtime,
            CommandPayload::Rob {
                robber,
                from: f.market,
                to: wallet,
                resource: CREDITS,
                amount: q(1_000_000_000),
            },
        );
        runtime.enqueue(command).unwrap();
        runtime.step_n(30).unwrap();
        runtime
    };
    let kept = go(None);
    let restored = go(Some(Restitution { protected: q(500) }));
    let taken = restored.world().robberies()[0].taken;
    assert!(kept.world().restitutions().is_empty());
    assert_eq!(kept.world().robbery_outstanding(1), Some(taken));
    // Nothing is returned before the finding.
    let convicted_at = restored
        .events()
        .iter()
        .filter(|event| event.kind == "regime_offences")
        .find(|event| {
            event.inputs["prosecuted"]
                .as_array()
                .is_some_and(|acts| acts.iter().any(|act| act["act"] == "convicted"))
        })
        .unwrap()
        .tick;
    let restitutions = restored.world().restitutions();
    assert!(!restitutions.is_empty());
    assert!(
        restitutions
            .iter()
            .all(|receipt| receipt.tick >= convicted_at)
    );
    let returned: i64 = restitutions
        .iter()
        .map(|receipt| receipt.returned.scaled())
        .sum();
    assert_eq!(
        restored.world().robbery_outstanding(1).unwrap().scaled(),
        taken.scaled() - returned
    );
    // Most of the loot is back; the event names each return.
    assert!(returned * 2 > taken.scaled());
    let noted: i64 = restored
        .events()
        .iter()
        .filter(|event| event.kind == "regime_offences")
        .flat_map(|event| {
            event.inputs["restored"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .map(|entry| entry["returned"].as_i64().unwrap())
        .sum();
    assert_eq!(noted, returned);
    assert_eq!(total_credits(&restored), total_credits(&kept));
    let loaded = Runtime::load_json(&restored.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), restored.state_hash().unwrap());
}

/// A lender that reacts to its own cash: while it holds less than its
/// declared level, its recovery steps are reached earlier. Robbed, the loan
/// shark turns to violence sooner; nothing is scripted for the robbery.
#[test]
fn a_lender_short_of_cash_reaches_its_recovery_steps_earlier() {
    let f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    let mut shark = lender(&f, 1_000_000, 0);
    shark.loan = q(12_000);
    shark.recovery = Some("civil".into());
    shark.strain = Some(Strain {
        below: q(100_000),
        advance_ticks: 12,
    });
    let mut profile = civil(&f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(&f));
    profile.steps = vec![
        RecoveryStep {
            after_ticks: 4,
            kind: RecoveryKind::Garnish {
                share_ppm: 100_000,
                protected: q(500),
            },
        },
        RecoveryStep {
            after_ticks: 20,
            kind: RecoveryKind::Injure {
                severity: 40,
                heal_ticks: 6,
            },
        },
    ];
    let robber = PersonId(8);
    let go = |rob: bool, strain: bool| -> Runtime {
        let mut shark = shark.clone();
        if !strain {
            shark.strain = None;
        }
        let mut runtime = run_with(&f, vec![shark], vec![profile.clone()], 0).unwrap();
        runtime.step_n(18).unwrap();
        if rob {
            let economy = runtime.world().economy();
            let wallet = economy
                .accounts
                .values()
                .find(|account| {
                    account.owner == AccountOwner::Person(robber)
                        && account.location == economy.accounts[&f.market].location
                        && account.balances.contains_key(&CREDITS)
                })
                .unwrap()
                .id;
            let command = Command::new(
                "robbery",
                &runtime,
                CommandPayload::Rob {
                    robber,
                    from: f.market,
                    to: wallet,
                    resource: CREDITS,
                    amount: q(1_000_000_000),
                },
            );
            runtime.enqueue(command).unwrap();
        }
        runtime.step_n(12).unwrap();
        runtime
    };
    let injuries = |runtime: &Runtime| -> Vec<u64> {
        runtime
            .world()
            .offences()
            .iter()
            .filter(|offence| offence.injury.is_some())
            .map(|offence| offence.tick.get())
            .collect()
    };
    let strained = |runtime: &Runtime| -> Vec<u64> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery" && event.inputs["advance_ticks"] == 12)
            .map(|event| event.tick.get())
            .collect()
    };
    let untouched = go(false, true);
    let robbed = go(true, true);
    let unreactive = go(true, false);
    // With its cash, the shark has not reached the injuring step by tick 30.
    assert!(injuries(&untouched).is_empty());
    assert!(strained(&untouched).is_empty());
    // Robbed and reactive, it has; robbed without the rule, it has not.
    assert!(!injuries(&robbed).is_empty());
    assert!(injuries(&robbed).iter().all(|tick| *tick > 19));
    assert!(strained(&robbed).iter().all(|tick| *tick > 19));
    assert!(!strained(&robbed).is_empty());
    assert!(injuries(&unreactive).is_empty());
    let loaded = Runtime::load_json(&robbed.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), robbed.state_hash().unwrap());
}

/// The collector as a role an outside hand can play: a host command sets
/// whether the collector of a private profile carries out its steps, delays
/// them or refuses. A refusal is on the record, and the lender dismisses a
/// collector who withholds for too long.
#[test]
fn a_collector_may_delay_or_refuse_and_is_dismissed_for_it() {
    let mut f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    let mut shark = lender(&f, 1_000_000, 0);
    shark.loan = q(12_000);
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(&f));
    profile.discipline = Some(Discipline {
        dismiss_after_turns: 2,
    });
    profile.steps[0].kind = RecoveryKind::Garnish {
        share_ppm: 100_000,
        protected: q(500),
    };
    let first = steward(&f);
    // A second member of the lender's organization.
    let second = *f
        .scenario
        .world
        .people()
        .iter()
        .rfind(|(_, person)| person.relations.membership.is_none())
        .expect("somebody with no organization")
        .0;
    let lone = f.scenario.clone();
    let now = f.scenario.world.tick();
    f.scenario
        .world
        .record_joining(JoinInput {
            input_id: "join-market".into(),
            subject: second,
            organization: market,
            observed_at: now,
            source: "test".into(),
            proof: "join-market".into(),
        })
        .unwrap();
    let go = |collector: PersonId, stance: Option<CollectorStance>| -> Runtime {
        let mut runtime = run_with(&f, vec![shark.clone()], vec![profile.clone()], 0).unwrap();
        runtime.step_n(10).unwrap();
        if let Some(stance) = stance {
            let command = Command::new(
                "stance",
                &runtime,
                CommandPayload::CollectorStance {
                    profile: "civil".into(),
                    collector,
                    stance,
                },
            );
            runtime.enqueue(command).unwrap();
        }
        runtime.step_n(30).unwrap();
        runtime
    };
    let hands = |runtime: &Runtime| -> Vec<(u64, PersonId)> {
        runtime
            .world()
            .offences()
            .iter()
            .map(|offence| (offence.tick.get(), offence.hand))
            .collect()
    };
    let noted = |runtime: &Runtime, key: &str| -> Vec<(u64, serde_json::Value)> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery" && !event.inputs[key].is_null())
            .map(|event| (event.tick.get(), event.inputs[key].clone()))
            .collect()
    };
    let obedient = go(first, None);
    let refusing = go(first, Some(CollectorStance::Refuse));
    let delaying = go(
        first,
        Some(CollectorStance::Delay {
            until: Tick::new(18),
        }),
    );
    let impostor = go(PersonId(8), Some(CollectorStance::Refuse));
    // Left to the simulation, the declared collector carries out every step.
    let start = hands(&obedient)[0].0;
    assert!(hands(&obedient).iter().all(|(_, hand)| *hand == first));
    assert!(noted(&obedient, "withheld").is_empty());
    // Somebody who is not the collector decides nothing.
    assert_eq!(hands(&impostor), hands(&obedient));
    // Refusing: nothing is taken while they hold the role; after two turns
    // withheld the lender dismisses them and another member takes over.
    let withheld = noted(&refusing, "withheld");
    assert_eq!(withheld.len(), 2);
    assert_eq!(withheld[0].0, start);
    assert_eq!(withheld[0].1["collector"], json!(first));
    assert_eq!(withheld[0].1["stance"], "refuse");
    let dismissed = noted(&refusing, "dismissed");
    assert_eq!(dismissed.len(), 1);
    assert_eq!(dismissed[0].0, withheld[1].0);
    assert_eq!(dismissed[0].1["collector"], json!(first));
    let successor = dismissed[0].1["replaced_by"].as_u64().unwrap();
    assert_eq!(successor, second.0);
    assert!(!hands(&refusing).is_empty());
    assert!(
        hands(&refusing)
            .iter()
            .all(|(tick, hand)| *tick > dismissed[0].0 && hand.0 == successor)
    );
    // Delaying: one turn withheld, then the same collector carries on.
    assert_eq!(noted(&delaying, "withheld").len(), 1);
    assert!(noted(&delaying, "dismissed").is_empty());
    assert!(
        hands(&delaying)
            .iter()
            .all(|(tick, hand)| *tick >= 18 && *hand == first)
    );
    assert!(!hands(&delaying).is_empty());
    let loaded = Runtime::load_json(&refusing.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), refusing.state_hash().unwrap());
    // With nobody else in the organization the refusing collector cannot be
    // replaced: nothing is ever taken, and the record says so.
    f.scenario = lone;
    let mut alone = run_with(&f, vec![shark.clone()], vec![profile.clone()], 10).unwrap();
    let command = Command::new(
        "stance",
        &alone,
        CommandPayload::CollectorStance {
            profile: "civil".into(),
            collector: first,
            stance: CollectorStance::Refuse,
        },
    );
    alone.enqueue(command).unwrap();
    alone.step_n(30).unwrap();
    assert!(alone.world().offences().is_empty());
    assert!(noted(&alone, "dismissed").is_empty());
    let withheld = noted(&alone, "withheld");
    assert!(withheld.len() > 2);
    assert_eq!(withheld[0].1["no_successor"], json!(null));
    assert_eq!(withheld[1].1["no_successor"], json!(true));
}

/// Killing as a private step: the loan shark's collector kills over a late
/// debt, a relative first where the profile reaches the household, then the
/// debtor. No court is asked, the debt stays, and each killing is an offence.
#[test]
fn a_loan_shark_kills_a_relative_before_the_debtor() {
    let mut f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    f.scenario
        .world
        .declare_households(vec![
            Household {
                id: 1,
                members: vec![PersonId(5), PersonId(6)],
            },
            Household {
                id: 2,
                members: vec![PersonId(7), PersonId(8)],
            },
        ])
        .unwrap();
    let mut shark = lender(&f, 1_000_000, 0);
    shark.loan = q(12_000);
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(&f));
    profile.steps = vec![
        RecoveryStep {
            after_ticks: 4,
            kind: RecoveryKind::Garnish {
                share_ppm: 100_000,
                protected: q(500),
            },
        },
        RecoveryStep {
            after_ticks: 8,
            kind: RecoveryKind::Slay,
        },
    ];
    let go = |kin: bool| -> Runtime {
        let mut profile = profile.clone();
        profile.kin = kin;
        run_with(&f, vec![shark.clone()], vec![profile], 24).unwrap()
    };
    let slain = |runtime: &Runtime| -> Vec<(u64, u64, Option<u64>)> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery")
            .flat_map(|event| {
                event.inputs["slain"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            })
            .map(|entry| {
                (
                    entry["tick"].as_u64().unwrap(),
                    entry["debtor"].as_u64().unwrap(),
                    entry["kin"].as_u64(),
                )
            })
            .collect()
    };
    let dead = |runtime: &Runtime| -> Vec<u64> {
        runtime
            .world()
            .people()
            .iter()
            .filter(|(_, person)| person.life != LifeState::Alive)
            .map(|(id, _)| id.0)
            .collect()
    };
    let (alone, with_kin) = (go(false), go(true));
    for runtime in [&alone, &with_kin] {
        let killings: Vec<_> = runtime
            .world()
            .offences()
            .iter()
            .filter(|offence| offence.killed)
            .collect();
        assert_eq!(killings.len(), slain(runtime).len());
        assert!(!killings.is_empty());
        assert!(killings.iter().all(|offence| offence.hand == steward(&f)));
        // No court ordered any of it.
        assert!(
            runtime
                .world()
                .justice()
                .orders
                .iter()
                .all(|order| order.action != OrderAction::Death)
        );
        // Nothing is settled by a killing.
        assert!(loan_debt(runtime) > 0);
    }
    // Without the household in reach, it is the debtor who dies.
    assert!(slain(&alone).iter().all(|(_, _, kin)| kin.is_none()));
    // With it, the first to die for a debt is a relative, never the hand.
    let first = slain(&with_kin)[0];
    assert!(
        first
            .2
            .is_some_and(|kin| kin != first.1 && kin != steward(&f).0)
    );
    assert!(dead(&with_kin).contains(&first.2.unwrap()));
    // Nobody is killed for the debt of somebody already dead.
    let killings = slain(&with_kin);
    for (index, (_, debtor, _)) in killings.iter().enumerate() {
        let earlier = &killings[..index];
        assert!(
            earlier
                .iter()
                .all(|(_, other, kin)| kin.unwrap_or(*other) != *debtor),
            "a killing for dead debtor {debtor}"
        );
    }
    let loaded = Runtime::load_json(&with_kin.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), with_kin.state_hash().unwrap());
}

/// The entries a recovery event lists under `name`, in order.
fn listed(runtime: &Runtime, name: &str) -> Vec<serde_json::Value> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .flat_map(|event| event.inputs[name].as_array().cloned().unwrap_or_default())
        .collect()
}

/// The fixture with a police: an organization that is neither the court nor
/// the market and has only the authority to execute orders.
fn policed(f: &Fixture) -> (Fixture, fde_types::OrganizationId) {
    let world = &f.scenario.world;
    let court = court_of(f);
    let owner = |account| world.economy().accounts[&account].owner;
    let police = *world
        .institutions()
        .organizations
        .keys()
        .find(|id| **id != court && AccountOwner::Organization(**id) != owner(f.market))
        .expect("a third organization");
    let mut raw = serde_json::to_value(world).unwrap();
    raw["justice"]["authorities"].as_array_mut().unwrap().push(
        serde_json::to_value(AuthorityGrant {
            organization: police,
            competencies: vec![Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap(),
    );
    // Grants are kept in ascending organization.
    raw["justice"]["authorities"]
        .as_array_mut()
        .unwrap()
        .sort_by_key(|grant| grant["organization"].as_u64());
    let mut scenario = f.scenario.clone();
    scenario.world = serde_json::from_value(raw).unwrap();
    (
        Fixture {
            scenario,
            market: f.market,
            court: f.court,
        },
        police,
    )
}

fn lending(f: &Fixture, profile: Option<RecoveryProfile>, ticks: u32) -> Runtime {
    let mut lender = lender(f, 1_000_000, 0);
    lender.loan = q(12_000);
    lender.recovery = profile.as_ref().map(|profile| profile.id.clone());
    run_with(f, vec![lender], profile.into_iter().collect(), ticks).unwrap()
}

/// Forced servitude where the table makes it lawful: the court orders it,
/// a police that is not the court carries it out, and from then on the debt
/// stands still, the police take what the servant holds above the protected
/// balance, no other step runs, and what is left after the term is written
/// off. None of it is an offence.
#[test]
fn a_court_sentences_a_late_borrower_to_servitude_and_the_police_carry_it_out() {
    let (f, police) = policed(&fixture());
    let court = court_of(&f);
    assert_ne!(police, court);
    let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
    let mut profile = civil(&f);
    profile.executor = police;
    profile.steps = vec![
        step(
            4,
            RecoveryKind::Garnish {
                share_ppm: 100_000,
                protected: q(500),
            },
        ),
        step(
            8,
            RecoveryKind::Servitude {
                employer: f.market,
                term_ticks: 12,
                protected: q(500),
            },
        ),
    ];
    let runtime = lending(&f, Some(profile.clone()), 60);
    let world = runtime.world();
    let sentenced = listed(&runtime, "sentenced");
    assert!(!sentenced.is_empty(), "nobody was sentenced");
    assert!(world.offences().is_empty(), "an order is no offence");
    let garnished = listed(&runtime, "garnished");
    let served = listed(&runtime, "served");
    let discharged = listed(&runtime, "discharged");
    for entry in &sentenced {
        let field = |name: &str| entry[name].as_u64().unwrap();
        let debt = &world.obligations()[usize::try_from(field("obligation")).unwrap() - 1];
        let servitude = debt.servitude.expect("the debt carries its servitude");
        assert!(servitude.forced);
        assert_eq!(servitude.employer, f.market);
        assert_eq!(servitude.since.get(), field("tick"));
        assert_eq!(servitude.until.get(), field("tick") + 12);
        assert_eq!(field("until"), servitude.until.get());
        let order = world
            .justice()
            .orders
            .iter()
            .find(|order| Some(order.id) == servitude.order)
            .expect("the order exists");
        assert_eq!(order.action, OrderAction::Servitude);
        assert_eq!((order.issuer, order.target.0), (court, field("debtor")));
        assert_eq!(field("order"), order.id);
        // From then on the ordinary taking stops for this debt.
        assert!(
            garnished.iter().all(|taken| {
                taken["obligation"] != entry["obligation"]
                    || taken["tick"].as_u64().unwrap() <= field("tick")
            }),
            "debt {} was garnished while served",
            field("obligation")
        );
        // The term ends the debt: paid by then, or the rest written off.
        if servitude.until.get() + 4 <= world.tick().get() {
            assert!(
                matches!(
                    debt.status,
                    ObligationStatus::Settled | ObligationStatus::WrittenOff
                ),
                "debt {} outlived its term: {:?}",
                field("obligation"),
                debt.status
            );
        }
    }
    // What the police take is on the event, as is every write-off.
    for entry in &served {
        assert_eq!(entry["forced"], json!(true));
        assert!(
            sentenced
                .iter()
                .any(|sentence| sentence["obligation"] == entry["obligation"])
        );
    }
    let written_off = world
        .obligations()
        .iter()
        .filter(|debt| debt.status == ObligationStatus::WrittenOff)
        .count();
    assert_eq!(discharged.len(), written_off);
    assert!(
        !served.is_empty() || !discharged.is_empty(),
        "servitude neither paid nor ended anything"
    );
    assert_eq!(
        total_credits(&runtime),
        total_credits(&lending(&f, None, 60))
    );
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    // Where the servant holds nothing above the protected balance the
    // police take nothing, and the term still ends the debt: what is written
    // off is what was owed on the day of the sentence, twelve ticks earlier.
    let mut poor = profile.clone();
    poor.steps[0].kind = RecoveryKind::Garnish {
        share_ppm: 100_000,
        protected: q(1_000_000),
    };
    poor.steps[1].kind = RecoveryKind::Servitude {
        employer: f.market,
        term_ticks: 12,
        protected: q(1_000_000),
    };
    let unpaid = lending(&f, Some(poor), 60);
    let (sentences, ended) = (listed(&unpaid, "sentenced"), listed(&unpaid, "discharged"));
    assert!(listed(&unpaid, "served").is_empty());
    assert!(!ended.is_empty(), "no term ended a debt");
    for entry in &ended {
        let sentence = sentences
            .iter()
            .find(|sentence| sentence["obligation"] == entry["obligation"])
            .expect("a discharged debt was sentenced");
        assert_eq!(entry["written_off"], sentence["owed"]);
        assert_eq!(entry["tick"], sentence["until"]);
        assert_eq!(entry["forced"], json!(true));
        let id = usize::try_from(entry["obligation"].as_u64().unwrap()).unwrap();
        assert_eq!(
            unpaid.world().obligations()[id - 1].status,
            ObligationStatus::WrittenOff
        );
    }
    assert_eq!(total_credits(&unpaid), total_credits(&runtime));
    // Without a police nobody is sentenced: the market has no authority.
    let AccountOwner::Organization(market) = world.economy().accounts[&f.market].owner else {
        panic!("the market account belongs to an organization")
    };
    let mut unpoliced = profile.clone();
    unpoliced.executor = market;
    let none = lending(&f, Some(unpoliced), 40);
    assert!(listed(&none, "sentenced").is_empty());
    assert!(
        none.world()
            .obligations()
            .iter()
            .all(|debt| debt.servitude.is_none())
    );
    // A loan shark has no court to order it.
    let mut private = profile;
    private.private = true;
    private.collector = Some(steward(&f));
    let mut shark = lender(&f, 1_000_000, 0);
    shark.recovery = Some("civil".into());
    assert!(matches!(
        run_with(&f, vec![shark], vec![private], 0),
        Err(RuntimeError::InvalidConfig)
    ));
}

/// Voluntary servitude where the table offers it: a late borrower whose
/// next step is a prosecution binds themself instead. They pay a share of
/// what they hold, the debt stands still, nobody is tried, and the term ends
/// the debt.
#[test]
fn a_borrower_enters_servitude_freely_rather_than_face_the_next_step() {
    let f = fixture();
    let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
    let mut harsh = civil(&f);
    harsh.steps = vec![
        step(
            4,
            RecoveryKind::Garnish {
                share_ppm: 100_000,
                protected: q(500),
            },
        ),
        step(12, RecoveryKind::Prosecute { term_ticks: 6 }),
    ];
    let mut offered = harsh.clone();
    offered.indenture = Some(Indenture {
        employer: f.market,
        term_ticks: 12,
        share_ppm: 500_000,
        places: 8,
        keeps: q(0),
    });
    let tried = lending(&f, Some(harsh), 60);
    let runtime = lending(&f, Some(offered.clone()), 60);
    let world = runtime.world();
    assert!(!tried.world().justice().cases.is_empty());
    assert!(world.justice().cases.is_empty(), "a servant was tried");
    assert!(world.offences().is_empty());
    let indentured = listed(&runtime, "indentured");
    assert!(!indentured.is_empty(), "nobody entered servitude");
    for entry in &indentured {
        let field = |name: &str| entry[name].as_u64().unwrap();
        let debt = &world.obligations()[usize::try_from(field("obligation")).unwrap() - 1];
        let servitude = debt.servitude.expect("the debt carries its servitude");
        assert!(!servitude.forced);
        assert_eq!(servitude.order, None);
        assert_eq!(servitude.employer, f.market);
        assert_eq!(servitude.until.get(), field("tick") + 12);
        // They entered once the garnishing had begun and before the trial.
        let late = field("late");
        assert!((4..12).contains(&late), "entered {late} ticks late");
        if servitude.until.get() + 4 <= world.tick().get() {
            assert!(matches!(
                debt.status,
                ObligationStatus::Settled | ObligationStatus::WrittenOff
            ));
        }
    }
    let served = listed(&runtime, "served");
    assert!(!served.is_empty(), "no servant paid anything");
    assert!(served.iter().all(|entry| entry["forced"] == json!(false)));
    // The debt of a servant stands still: never more is owed than on entry.
    for entry in &indentured {
        let id = fde_core::world::ObligationId(entry["obligation"].as_u64().unwrap());
        let owed = world.obligation_owed(id, world.tick()).unwrap();
        assert!(
            owed.principal.scaled() + owed.interest.scaled() <= entry["owed"].as_i64().unwrap(),
            "debt {} grew in servitude",
            id.0
        );
    }
    assert_eq!(total_credits(&runtime), total_credits(&tried));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    // Only a lawful table offers it, to a real share and term.
    let mut private = offered.clone();
    private.private = true;
    private.collector = Some(steward(&f));
    private.steps.truncate(1);
    let mut no_share = offered.clone();
    no_share.indenture.as_mut().unwrap().share_ppm = 0;
    let mut no_term = offered;
    no_term.indenture.as_mut().unwrap().term_ticks = 0;
    let mut no_place = no_term.clone();
    no_place.indenture.as_mut().unwrap().term_ticks = 12;
    no_place.indenture.as_mut().unwrap().places = 0;
    for bad in [private, no_share, no_term, no_place] {
        let mut lender = lender(&f, 1_000_000, 0);
        lender.recovery = Some("civil".into());
        assert!(matches!(
            run_with(&f, vec![lender], vec![bad], 0),
            Err(RuntimeError::InvalidConfig)
        ));
    }
}

/// Hostages under a loan shark: from the declared lateness the collector
/// takes a member of the debtor's household and holds them, one for a debt.
/// Each taking is an offence; a hostage does no work. Where a court tries
/// offences, it frees the hostage once the collector is found guilty.
#[test]
fn a_loan_shark_holds_a_relative_hostage_and_a_court_frees_them() {
    let mut f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    let court = court_of(&f);
    f.scenario
        .world
        .declare_households(vec![
            Household {
                id: 1,
                members: vec![PersonId(5), PersonId(6)],
            },
            Household {
                id: 2,
                members: vec![PersonId(7), PersonId(8)],
            },
        ])
        .unwrap();
    let mut shark = lender(&f, 1_000_000, 0);
    shark.loan = q(12_000);
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(&f));
    let take = RecoveryStep {
        after_ticks: 4,
        kind: RecoveryKind::Garnish {
            share_ppm: 100_000,
            protected: q(500),
        },
    };
    profile.steps = vec![
        take,
        RecoveryStep {
            after_ticks: 8,
            kind: RecoveryKind::Hostage,
        },
    ];
    let go = |profile: &RecoveryProfile, offences: Option<OffenceRule>, ticks: u32| -> Runtime {
        let probe = run_with(&f, vec![shark.clone()], vec![profile.clone()], 0).unwrap();
        let mut regime = probe.config().regime.clone().unwrap();
        regime.offences = offences;
        let mut scenario = f.scenario.clone();
        scenario.config.regime = Some(regime);
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(ticks).unwrap();
        runtime
    };
    let runtime = go(&profile, None, 28);
    let world = runtime.world();
    let abducted = listed(&runtime, "abducted");
    assert!(!abducted.is_empty(), "nobody was taken");
    for entry in &abducted {
        let field = |name: &str| entry[name].as_u64().unwrap();
        let (debtor, hostage) = (PersonId(field("debtor")), PersonId(field("hostage")));
        assert_ne!(debtor, hostage);
        assert_ne!(hostage, steward(&f));
        assert!(
            world
                .household_of(debtor)
                .is_some_and(|household| household.members.contains(&hostage))
        );
        let offence = &world.offences()[usize::try_from(field("offence")).unwrap() - 1];
        assert!(offence.held);
        assert_eq!(offence.victim, AccountOwner::Person(hostage));
        assert_eq!(offence.hand, steward(&f));
        assert_eq!(offence.obligation.0, field("obligation"));
        // With no court and the debt open, they are still held, and have
        // not worked since.
        let debt = &world.obligations()[usize::try_from(field("obligation")).unwrap() - 1];
        if matches!(
            debt.status,
            ObligationStatus::Open | ObligationStatus::Defaulted
        ) {
            let held = world.hostage_of(hostage).expect("still held");
            assert!(held.since.get() <= field("tick") || held.obligation.0 != field("obligation"));
            let worked = world.people()[&hostage]
                .activity_history
                .iter()
                .filter(|event| {
                    event.action == ActionKind::Work && event.tick.get() > held.since.get()
                })
                .count();
            assert_eq!(worked, 0, "hostage {} worked", hostage.0);
        }
    }
    // One hostage for a debt at a time.
    assert!(
        world
            .obligations()
            .iter()
            .all(|debt| debt.hostages.len() <= 1)
    );
    let mut plain = profile.clone();
    plain.steps.truncate(1);
    assert_eq!(
        total_credits(&runtime),
        total_credits(&go(&plain, None, 28))
    );
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    // Where the court tries offences it frees the hostage of a collector it
    // finds guilty, under a protection order naming the hostage.
    let rule = OffenceRule {
        court,
        executor: court,
        jurisdiction: "district".into(),
        term_ticks: 6,
        restitution: None,
        conduct: None,
    };
    let tried = go(&profile, Some(rule), 60);
    let freed: Vec<_> = tried
        .events()
        .iter()
        .filter(|event| event.kind == "regime_offences")
        .flat_map(|event| {
            event.inputs["freed"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    assert!(!freed.is_empty(), "the court freed nobody");
    for entry in &freed {
        let field = |name: &str| entry[name].as_u64().unwrap();
        let offence = &tried.world().offences()[usize::try_from(field("offence")).unwrap() - 1];
        assert!(offence.held);
        assert_eq!(
            offence.victim,
            AccountOwner::Person(PersonId(field("hostage")))
        );
        let case = &tried.world().justice().cases[&format!("offence:{}", offence.sequence)];
        assert_eq!(case.outcome, Some(Finding::Guilty));
        let order = tried
            .world()
            .justice()
            .orders
            .iter()
            .find(|order| order.id == field("order"))
            .expect("the order exists");
        assert_eq!(order.action, OrderAction::Protection);
        assert_eq!((order.issuer, order.target.0), (court, field("hostage")));
    }
    let loaded = Runtime::load_json(&tried.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), tried.state_hash().unwrap());
    // A court takes no hostages.
    let mut lawful = profile;
    lawful.private = false;
    lawful.collector = None;
    assert!(matches!(
        run_with(&f, vec![shark.clone()], vec![lawful], 0),
        Err(RuntimeError::InvalidConfig)
    ));
}

/// A hostage held long enough offers to work off the debt, on the terms the
/// holder's profile declares: a volunteer's, harsher ones, or none at all.
#[test]
fn a_long_held_hostage_works_off_the_debt_on_the_holder_s_terms() {
    let mut f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    f.scenario
        .world
        .declare_households(vec![
            Household {
                id: 1,
                members: vec![PersonId(5), PersonId(6)],
            },
            Household {
                id: 2,
                members: vec![PersonId(7), PersonId(8)],
            },
        ])
        .unwrap();
    let mut shark = lender(&f, 1_000_000, 0);
    shark.loan = q(12_000);
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(&f));
    profile.steps = vec![
        RecoveryStep {
            after_ticks: 4,
            kind: RecoveryKind::Garnish {
                share_ppm: 100_000,
                protected: q(500),
            },
        },
        RecoveryStep {
            after_ticks: 8,
            kind: RecoveryKind::Hostage,
        },
    ];
    let go = |terms: Option<HostageTerms>| -> Result<Runtime, RuntimeError> {
        let mut profile = profile.clone();
        profile.hostage_work = terms.map(|terms| HostageWork {
            after_ticks: 4,
            employer: f.market,
            terms,
            by: HostageWorkBy::Offer,
            relations: vec![],
            unless_debtor_can_pay: false,
        });
        run_with(&f, vec![shark.clone()], vec![profile], 44)
    };
    let held_only = go(None).unwrap();
    for terms in [
        HostageTerms::Voluntary {
            term_ticks: 12,
            share_ppm: 500_000,
        },
        HostageTerms::Harsh {
            term_ticks: 12,
            protected: q(500),
        },
        HostageTerms::Bondage { protected: q(500) },
    ] {
        let runtime = go(Some(terms)).unwrap();
        let world = runtime.world();
        let (abducted, offered) = (listed(&runtime, "abducted"), listed(&runtime, "offered"));
        let (served, garnished) = (listed(&runtime, "served"), listed(&runtime, "garnished"));
        assert!(!offered.is_empty(), "{terms:?}: nobody offered");
        let bondage = matches!(terms, HostageTerms::Bondage { .. });
        let voluntary = matches!(terms, HostageTerms::Voluntary { .. });
        for entry in &offered {
            let field = |name: &str| entry[name].as_u64().unwrap();
            // Held for the declared time first.
            let taken = abducted
                .iter()
                .rfind(|taken| {
                    taken["obligation"] == entry["obligation"]
                        && taken["hostage"] == entry["hostage"]
                        && taken["tick"].as_u64().unwrap() <= field("tick")
                })
                .expect("the hostage was taken first");
            assert!(field("tick") >= taken["tick"].as_u64().unwrap() + 4);
            let debt = &world.obligations()[usize::try_from(field("obligation")).unwrap() - 1];
            let servitude = debt.servitude.expect("the debt carries the servitude");
            assert_eq!(servitude.servant, Some(PersonId(field("hostage"))));
            assert_eq!(servitude.employer, f.market);
            assert_eq!(servitude.unending, bondage);
            assert_eq!(servitude.forced, !voluntary);
            // On terms, nothing else is taken for the debt while they serve.
            if !bondage {
                assert!(
                    garnished.iter().all(|row| {
                        row["obligation"] != entry["obligation"]
                            || row["tick"].as_u64().unwrap() < field("tick")
                    }),
                    "{terms:?}: debt {} garnished while served",
                    field("obligation")
                );
                if servitude.until.get() + 4 <= world.tick().get() {
                    assert!(matches!(
                        debt.status,
                        ObligationStatus::Settled | ObligationStatus::WrittenOff
                    ));
                }
            }
        }
        // The offer is no offence: only takings of money and of hostages.
        assert!(
            world
                .offences()
                .iter()
                .all(|offence| offence.bound_to.is_none() && offence.injury.is_none())
        );
        for entry in &served {
            assert!(
                offered
                    .iter()
                    .any(|offer| offer["hostage"] == entry["servant"])
            );
        }
        assert_eq!(total_credits(&runtime), total_credits(&held_only));
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    }
    // Only a holder of hostages declares it.
    let work = HostageWork {
        after_ticks: 4,
        employer: f.market,
        terms: HostageTerms::Bondage { protected: q(500) },
        by: HostageWorkBy::Offer,
        relations: vec![],
        unless_debtor_can_pay: false,
    };
    let mut no_hostages = profile.clone();
    no_hostages.steps.truncate(1);
    no_hostages.hostage_work = Some(work.clone());
    let mut lawful = civil(&f);
    lawful.hostage_work = Some(work.clone());
    let mut no_term = profile.clone();
    no_term.hostage_work = Some(HostageWork {
        terms: HostageTerms::Harsh {
            term_ticks: 0,
            protected: q(500),
        },
        ..work
    });
    for bad in [no_hostages, lawful, no_term] {
        assert!(matches!(
            run_with(&f, vec![shark.clone()], vec![bad], 0),
            Err(RuntimeError::InvalidConfig)
        ));
    }
}

/// Who puts a hostage to work, and on what terms for whom: the holder by
/// force (a second offence), a court by order where the holder's faction
/// has one, terms chosen by who the debtor is, and a hostage who offers only
/// when the debtor cannot pay.
#[test]
fn a_hostage_is_put_to_work_by_force_or_by_order_on_terms_that_depend_on_the_debtor() {
    let mut f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    let court = court_of(&f);
    f.scenario
        .world
        .declare_households(vec![
            Household {
                id: 1,
                members: vec![PersonId(5), PersonId(6)],
            },
            Household {
                id: 2,
                members: vec![PersonId(7), PersonId(8)],
            },
        ])
        .unwrap();
    let mut shark = lender(&f, 1_000_000, 0);
    shark.loan = q(12_000);
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(&f));
    profile.steps = vec![
        RecoveryStep {
            after_ticks: 4,
            kind: RecoveryKind::Garnish {
                share_ppm: 100_000,
                protected: q(500),
            },
        },
        RecoveryStep {
            after_ticks: 8,
            kind: RecoveryKind::Hostage,
        },
    ];
    let bondage = HostageTerms::Bondage { protected: q(500) };
    let harsh = HostageTerms::Harsh {
        term_ticks: 12,
        protected: q(500),
    };
    let voluntary = HostageTerms::Voluntary {
        term_ticks: 12,
        share_ppm: 500_000,
    };
    let work = HostageWork {
        after_ticks: 4,
        employer: f.market,
        terms: bondage,
        by: HostageWorkBy::Offer,
        relations: vec![],
        unless_debtor_can_pay: false,
    };
    let go = |work: HostageWork| -> Result<Runtime, RuntimeError> {
        let mut profile = profile.clone();
        profile.hostage_work = Some(work);
        run_with(&f, vec![shark.clone()], vec![profile], 44)
    };
    // By force: the hostage is bound, and what they earn is taken.
    let forced = go(HostageWork {
        by: HostageWorkBy::Force,
        ..work.clone()
    })
    .unwrap();
    let pressed = listed(&forced, "pressed");
    assert!(!pressed.is_empty(), "nobody was put to work");
    assert!(listed(&forced, "offered").is_empty());
    for entry in &pressed {
        let field = |name: &str| entry[name].as_u64().unwrap();
        let hostage = AccountOwner::Person(PersonId(field("hostage")));
        let offence = &forced.world().offences()[usize::try_from(field("offence")).unwrap() - 1];
        assert_eq!(
            (offence.victim, offence.bound_to),
            (hostage, Some(f.market))
        );
        let debt = &forced.world().obligations()[usize::try_from(field("obligation")).unwrap() - 1];
        assert!(debt.servitude.is_none(), "force is no servitude");
    }
    let taken_from_hostages = forced
        .world()
        .offences()
        .iter()
        .filter(|offence| {
            offence.taken > Quantity::ZERO
                && pressed.iter().any(|entry| {
                    offence.victim
                        == AccountOwner::Person(PersonId(entry["hostage"].as_u64().unwrap()))
                        && offence.obligation.0 == entry["obligation"].as_u64().unwrap()
                        && offence.tick.get() > entry["tick"].as_u64().unwrap()
                })
        })
        .count();
    // By order of the faction's court: lawful, no further offence.
    let ordered = go(HostageWork {
        terms: harsh,
        by: HostageWorkBy::Court {
            issuer: court,
            executor: court,
            jurisdiction: "district".into(),
        },
        ..work.clone()
    })
    .unwrap();
    let sentenced = listed(&ordered, "sentenced");
    assert!(!sentenced.is_empty(), "no hostage was sentenced");
    for entry in &sentenced {
        let field = |name: &str| entry[name].as_u64().unwrap();
        let debt =
            &ordered.world().obligations()[usize::try_from(field("obligation")).unwrap() - 1];
        let servitude = debt.servitude.expect("the debt carries the servitude");
        assert_eq!(servitude.servant, Some(PersonId(field("servant"))));
        assert_eq!(servitude.order, Some(field("order")));
        let order = ordered
            .world()
            .justice()
            .orders
            .iter()
            .find(|order| order.id == field("order"))
            .unwrap();
        assert_eq!(order.action, OrderAction::Servitude);
        assert_eq!((order.issuer, order.target.0), (court, field("servant")));
    }
    assert!(
        ordered
            .world()
            .offences()
            .iter()
            .all(|offence| offence.bound_to.is_none())
    );
    let served = listed(&ordered, "served");
    assert!(
        taken_from_hostages > 0,
        "nothing was taken from a pressed hostage"
    );
    assert!(served.iter().all(|entry| entry["forced"] == json!(true)));
    for runtime in [&forced, &ordered] {
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    }
    // Terms by who the debtor is: easier on person 5 than on the rest.
    let chosen = go(HostageWork {
        relations: vec![RelationTerms {
            who: Relation::Person {
                person: PersonId(5),
            },
            terms: voluntary,
        }],
        ..work.clone()
    })
    .unwrap();
    let offered = listed(&chosen, "offered");
    assert!(offered.iter().any(|entry| entry["debtor"] == json!(5)));
    assert!(offered.iter().any(|entry| entry["debtor"] != json!(5)));
    for entry in &offered {
        let expected = if entry["debtor"] == json!(5) {
            "voluntary"
        } else {
            "bondage"
        };
        assert_eq!(entry["terms"], json!(expected), "{entry}");
    }
    // Terms by the debtor's organization, read from the world.
    let by_faction = go(HostageWork {
        relations: vec![
            RelationTerms {
                who: Relation::Unaffiliated,
                terms: voluntary,
            },
            RelationTerms {
                who: Relation::OwnFaction,
                terms: harsh,
            },
        ],
        ..work.clone()
    })
    .unwrap();
    let offered = listed(&by_faction, "offered");
    assert!(!offered.is_empty());
    let mut seen = std::collections::BTreeSet::new();
    for entry in &offered {
        let debtor = PersonId(entry["debtor"].as_u64().unwrap());
        let membership = by_faction.world().people()[&debtor].relations.membership;
        let expected = match membership {
            None => "voluntary",
            Some(organization) if organization == market => "harsh",
            Some(_) => "bondage",
        };
        assert_eq!(entry["terms"], json!(expected), "{entry}");
        seen.insert(expected);
    }
    assert!(seen.contains("voluntary"));
    // A hostage who offers only when the debtor cannot pay.
    let always = listed(&go(work.clone()).unwrap(), "offered");
    let reluctant = listed(
        &go(HostageWork {
            unless_debtor_can_pay: true,
            ..work.clone()
        })
        .unwrap(),
        "offered",
    );
    assert!(reluctant.len() < always.len());
    for entry in &reluctant {
        assert!(entry["debtor_holds"].as_i64().unwrap() < entry["owed"].as_i64().unwrap());
    }
    // Force takes no terms but bondage; a court orders a term.
    for bad in [
        HostageWork {
            by: HostageWorkBy::Force,
            terms: voluntary,
            ..work.clone()
        },
        HostageWork {
            by: HostageWorkBy::Court {
                issuer: court,
                executor: court,
                jurisdiction: "district".into(),
            },
            ..work.clone()
        },
        HostageWork {
            relations: vec![RelationTerms {
                who: Relation::Unaffiliated,
                terms: HostageTerms::Harsh {
                    term_ticks: 0,
                    protected: q(500),
                },
            }],
            ..work.clone()
        },
    ] {
        let mut profile = profile.clone();
        profile.hostage_work = Some(bad);
        assert!(matches!(
            run_with(&f, vec![shark.clone()], vec![profile], 0),
            Err(RuntimeError::InvalidConfig)
        ));
    }
}

/// A hostage who offers only when the debtor cannot pay does offer once the
/// debtor is left with less than the debt; and a holder who is a person
/// alone forces a hostage to work even where a court is declared.
#[test]
fn a_reluctant_hostage_offers_for_a_debtor_who_cannot_pay_and_a_lone_holder_forces() {
    let mut f = fixture();
    let AccountOwner::Organization(market) = f.scenario.world.economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    let court = court_of(&f);
    f.scenario
        .world
        .declare_households(vec![
            Household {
                id: 1,
                members: vec![PersonId(5), PersonId(6)],
            },
            Household {
                id: 2,
                members: vec![PersonId(7), PersonId(8)],
            },
        ])
        .unwrap();
    let mut shark = lender(&f, 1_000_000, 0);
    shark.loan = q(12_000);
    shark.recovery = Some("civil".into());
    let mut profile = civil(&f);
    profile.issuer = market;
    profile.executor = market;
    profile.private = true;
    profile.collector = Some(steward(&f));
    // Half as much again every four ticks: the debt outgrows what the
    // debtor holds.
    shark.interest = Some(InterestRule {
        rate_ppm: 500_000,
        period_ticks: 4,
    });
    profile.steps = vec![
        RecoveryStep {
            after_ticks: 4,
            kind: RecoveryKind::Garnish {
                share_ppm: 100_000,
                protected: q(500),
            },
        },
        RecoveryStep {
            after_ticks: 8,
            kind: RecoveryKind::Hostage,
        },
    ];
    let work = HostageWork {
        after_ticks: 4,
        employer: f.market,
        terms: HostageTerms::Bondage { protected: q(500) },
        by: HostageWorkBy::Offer,
        relations: vec![],
        unless_debtor_can_pay: true,
    };
    profile.hostage_work = Some(work.clone());
    let reluctant = run_with(&f, vec![shark.clone()], vec![profile.clone()], 44).unwrap();
    let offered = listed(&reluctant, "offered");
    assert!(!offered.is_empty(), "no hostage offered");
    for entry in &offered {
        assert!(entry["debtor_holds"].as_i64().unwrap() < entry["owed"].as_i64().unwrap());
    }
    // The lender is a person alone: the declared court is not theirs.
    let alone = steward(&f);
    let purse = f
        .scenario
        .world
        .economy()
        .accounts
        .values()
        .find(|account| {
            account.owner == AccountOwner::Person(alone) && account.balances.contains_key(&CREDITS)
        })
        .unwrap()
        .id;
    let mut loner = shark.clone();
    loner.account = purse;
    loner.loan = q(2_500);
    profile.hostage_work = Some(HostageWork {
        terms: HostageTerms::Harsh {
            term_ticks: 12,
            protected: q(500),
        },
        by: HostageWorkBy::Court {
            issuer: court,
            executor: court,
            jurisdiction: "district".into(),
        },
        unless_debtor_can_pay: false,
        ..work
    });
    let forced = run_with(&f, vec![loner], vec![profile], 44).unwrap();
    assert!(!listed(&forced, "pressed").is_empty(), "nobody was forced");
    assert!(listed(&forced, "sentenced").is_empty());
    assert!(
        forced
            .world()
            .offences()
            .iter()
            .all(|offence| offence.offender == AccountOwner::Person(alone))
    );
    assert!(
        forced
            .world()
            .obligations()
            .iter()
            .all(|debt| debt.servitude.is_none())
    );
}

/// A lender that loses its credit records collects only what its declared
/// keepers remember: so many debts each, the biggest and most recent first.
/// What nobody remembers is still owed but is no longer asked for, and the
/// lender lends to those debtors again. A keeper who dies takes what they
/// remembered with them.
#[test]
fn a_lender_that_loses_its_records_collects_only_what_its_keepers_remember() {
    use fde_core::world::{LifeChange, StatusObservation};
    use fde_runtime::Memory;
    let f = fixture();
    let keeper = steward(&f);
    let mut bank = lender(&f, 1_000_000, 0);
    bank.recovery = Some("civil".into());
    bank.memory = Some(Memory {
        per_person: 1,
        keepers: vec![keeper],
    });
    let mut profile = civil(&f);
    profile.steps[0].kind = RecoveryKind::Garnish {
        share_ppm: 100_000,
        protected: q(500),
    };
    // What happened: lose the records at tick 12, and optionally the keeper.
    let go = |bank: &Lender, lose: bool, keeper_dies: bool| -> Runtime {
        let mut runtime = run_with(&f, vec![bank.clone()], vec![profile.clone()], 0).unwrap();
        runtime.step_n(12).unwrap();
        if lose {
            let command = Command::new(
                "burn",
                &runtime,
                CommandPayload::LoseRecords {
                    lender: "market-loans".into(),
                },
            );
            runtime.enqueue(command).unwrap();
        }
        runtime.step_n(4).unwrap();
        if keeper_dies {
            let observation = StatusObservation {
                input_id: "dead".into(),
                subject: keeper,
                observed_at: Tick::new(runtime.world().tick().get() + 1),
                change: LifeChange::Dead,
                source: "host".into(),
                proof: "confirmed".into(),
            };
            let command = Command::new("dead", &runtime, CommandPayload::Status { observation });
            runtime.enqueue(command).unwrap();
        }
        runtime.step_n(28).unwrap();
        runtime
    };
    // Debts garnished after `from`, by debt id.
    let garnished = |runtime: &Runtime, from: u64| -> std::collections::BTreeSet<u64> {
        runtime
            .world()
            .obligation_receipts()
            .iter()
            .filter(|receipt| receipt.tick.get() > from)
            .filter_map(|receipt| match receipt.input.command {
                ObligationCommand::Garnish { obligation, .. } => Some(obligation.0),
                _ => None,
            })
            .collect()
    };
    let old = |runtime: &Runtime| -> Vec<u64> {
        runtime
            .world()
            .obligations()
            .iter()
            .filter(|debt| debt.created_at.get() <= 13)
            .map(|debt| debt.id.0)
            .collect()
    };
    let kept = go(&bank, false, false);
    let before = old(&kept);
    assert!(before.len() >= 3, "{before:?}");
    assert!(garnished(&kept, 16).len() >= 3);
    assert!(kept.lost_records().is_empty());

    let lost = go(&bank, true, false);
    let loss = &lost.lost_records()["market-loans"];
    assert_eq!(loss.at, Tick::new(13));
    // One keeper, one debt each: the most recent of the equally big ones.
    let remembered = *before.last().unwrap();
    assert_eq!(
        loss.remembered,
        std::collections::BTreeMap::from([(keeper, vec![remembered])])
    );
    // Only the remembered debt, and loans made on the new books, are asked for.
    let asked = garnished(&lost, 13);
    assert!(asked.contains(&remembered), "{asked:?}");
    for id in &asked {
        assert!(
            *id == remembered || !before.contains(id),
            "debt {id} was forgotten"
        );
    }
    // The forgotten debts are still owed, and their debtors are lent to again.
    for id in before.iter().filter(|id| **id != remembered) {
        let debt = &lost.world().obligations()[usize::try_from(*id).unwrap() - 1];
        assert!(matches!(
            debt.status,
            ObligationStatus::Open | ObligationStatus::Defaulted
        ));
    }
    assert!(lost.world().obligations().len() > kept.world().obligations().len());
    let loaded = Runtime::load_json(&lost.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), lost.state_hash().unwrap());
    assert_eq!(loaded.lost_records(), lost.lost_records());

    // The keeper dies: nothing from the old books is asked for any more.
    let orphaned = go(&bank, true, true);
    let died = orphaned.world().tick().get() - 28;
    assert!(
        garnished(&orphaned, died)
            .iter()
            .all(|id| !before.contains(id))
    );

    // No declared memory: nothing is remembered.
    let mut blank = bank.clone();
    blank.memory = None;
    let blank = go(&blank, true, false);
    assert!(blank.lost_records()["market-loans"].remembered.is_empty());
    assert!(garnished(&blank, 13).iter().all(|id| !before.contains(id)));

    // A keeper must act for the lender; a lender nobody declared loses nothing.
    let mut stranger = bank.clone();
    stranger.memory = Some(Memory {
        per_person: 1,
        keepers: vec![PersonId(5)],
    });
    assert!(matches!(
        run_with(&f, vec![stranger], vec![profile.clone()], 0),
        Err(RuntimeError::InvalidConfig)
    ));
    let mut runtime = run_with(&f, vec![bank.clone()], vec![profile.clone()], 4).unwrap();
    let command = Command::new(
        "nobody",
        &runtime,
        CommandPayload::LoseRecords {
            lender: "nobody".into(),
        },
    );
    runtime.enqueue(command).unwrap();
    runtime.step_n(2).unwrap();
    assert!(runtime.lost_records().is_empty());
}

/// A volunteer leaves servitude once what they hold covers the debt, by
/// paying it. A host can make one leave: the debt grows again from there and
/// they are not offered servitude for it a second time.
#[test]
fn a_volunteer_leaves_servitude_by_paying_the_debt_or_when_a_host_says_so() {
    let f = fixture();
    let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
    let mut offered = civil(&f);
    offered.steps = vec![
        step(
            4,
            RecoveryKind::Garnish {
                share_ppm: 100_000,
                protected: q(500),
            },
        ),
        step(40, RecoveryKind::Prosecute { term_ticks: 6 }),
    ];
    offered.indenture = Some(Indenture {
        employer: f.market,
        term_ticks: 40,
        share_ppm: 100_000,
        places: 8,
        keeps: q(0),
    });
    let mut bank = lender(&f, 1_000_000, 0);
    bank.loan = q(12_000);
    bank.recovery = Some("civil".into());
    // Half as much again every four ticks: more is owed than a borrower
    // holds, so none can simply pay.
    bank.interest = Some(InterestRule {
        rate_ppm: 500_000,
        period_ticks: 4,
    });
    let mut runtime = run_with(&f, vec![bank], vec![offered], 0).unwrap();
    while listed(&runtime, "indentured").len() < 2 {
        runtime.step_n(1).unwrap();
        assert!(
            runtime.world().tick().get() < 60,
            "nobody entered servitude"
        );
    }
    let entered = listed(&runtime, "indentured");
    let field = |entry: &serde_json::Value, name: &str| entry[name].as_u64().unwrap();
    let (rich, sent) = (&entered[0], &entered[1]);
    let debt_of = |runtime: &Runtime, entry: &serde_json::Value| {
        runtime.world().obligations()[usize::try_from(field(entry, "obligation")).unwrap() - 1]
            .clone()
    };
    // One is given enough to pay; the other is told to leave.
    let wallet = debt_of(&runtime, rich).terms.debtor;
    let gift = Command::new(
        "gift",
        &runtime,
        CommandPayload::Inject {
            account: wallet,
            resource: CREDITS,
            amount: q(500_000),
            cause: "windfall".into(),
        },
    );
    runtime.enqueue(gift).unwrap();
    let leave = Command::new(
        "leave",
        &runtime,
        CommandPayload::LeaveServitude {
            person: PersonId(field(sent, "debtor")),
            obligation: field(sent, "obligation"),
        },
    );
    runtime.enqueue(leave).unwrap();
    runtime.step_n(1).unwrap();
    let left_at = runtime.world().tick();
    let walked = debt_of(&runtime, sent);
    assert!(
        walked.servitude.is_none(),
        "the host's order did not end it"
    );
    assert!(matches!(
        walked.status,
        ObligationStatus::Open | ObligationStatus::Defaulted
    ));
    let owed_then = runtime.world().obligation_owed(walked.id, left_at).unwrap();
    runtime.step_n(12).unwrap();
    // Paid in full at the lender's next turn, and free.
    let left = listed(&runtime, "left");
    assert!(
        left.iter()
            .any(|entry| entry["obligation"] == rich["obligation"])
    );
    // Exactly those who held enough left, each by paying all that was owed.
    for entry in listed(&runtime, "served") {
        let gone = left
            .iter()
            .find(|row| row["obligation"] == entry["obligation"] && row["tick"] == entry["tick"]);
        match gone {
            Some(row) => {
                assert_eq!(row["paid"], entry["taken"]);
                assert!(entry["held"].as_i64() >= entry["taken"].as_i64());
                let debt = debt_of(&runtime, &entry);
                assert_eq!(debt.status, ObligationStatus::Settled);
            }
            None => assert!(entry["taken"].as_i64() < entry["held"].as_i64()),
        }
    }
    assert!(
        left.iter()
            .all(|entry| entry["obligation"] != sent["obligation"])
    );
    let paid = debt_of(&runtime, rich);
    assert_eq!(paid.status, ObligationStatus::Settled);
    assert_eq!(
        runtime
            .world()
            .servitude_of(PersonId(field(rich, "debtor"))),
        None
    );
    // The one who walked owes more again and was not taken back.
    let now = runtime.world().tick();
    let owed_now = runtime.world().obligation_owed(walked.id, now).unwrap();
    assert!(
        owed_now.interest > owed_then.interest,
        "{owed_then:?} {owed_now:?}"
    );
    assert!(debt_of(&runtime, sent).servitude.is_none());
    assert_eq!(
        listed(&runtime, "indentured")
            .iter()
            .filter(|entry| entry["obligation"] == sent["obligation"])
            .count(),
        1
    );
    // Somebody who serves nothing cannot be told to leave.
    let nobody = Command::new(
        "nobody",
        &runtime,
        CommandPayload::LeaveServitude {
            person: PersonId(field(rich, "debtor")),
            obligation: field(rich, "obligation"),
        },
    );
    runtime.enqueue(nobody).unwrap();
    let before = runtime.world().obligation_receipts().len();
    runtime.step_n(1).unwrap();
    assert_eq!(runtime.world().obligation_receipts().len(), before);
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// A profile declares what a volunteer keeps to live on: only money above
/// it counts towards paying the debt off and leaving. With nothing declared
/// any money held counts.
#[test]
fn a_profile_declares_what_a_volunteer_keeps_before_paying_the_debt_off() {
    let f = fixture();
    let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
    let run = |keeps: i64| {
        let mut offered = civil(&f);
        offered.steps = vec![
            step(
                4,
                RecoveryKind::Garnish {
                    share_ppm: 100_000,
                    protected: q(500),
                },
            ),
            step(40, RecoveryKind::Prosecute { term_ticks: 6 }),
        ];
        offered.indenture = Some(Indenture {
            employer: f.market,
            term_ticks: 40,
            share_ppm: 100_000,
            places: 8,
            keeps: q(keeps),
        });
        let mut bank = lender(&f, 1_000_000, 0);
        bank.loan = q(12_000);
        bank.recovery = Some("civil".into());
        bank.interest = Some(InterestRule {
            rate_ppm: 500_000,
            period_ticks: 4,
        });
        let mut runtime = run_with(&f, vec![bank], vec![offered], 0).unwrap();
        while listed(&runtime, "indentured").len() < 2 {
            runtime.step_n(1).unwrap();
            assert!(
                runtime.world().tick().get() < 60,
                "nobody entered servitude"
            );
        }
        let rich = listed(&runtime, "indentured")[0].clone();
        let at = usize::try_from(rich["obligation"].as_u64().unwrap()).unwrap() - 1;
        let gift = Command::new(
            "gift",
            &runtime,
            CommandPayload::Inject {
                account: runtime.world().obligations()[at].terms.debtor,
                resource: CREDITS,
                amount: q(500_000),
                cause: "windfall".into(),
            },
        );
        runtime.enqueue(gift).unwrap();
        runtime.step_n(12).unwrap();
        (runtime, rich)
    };
    // Nothing kept back: whoever holds the debt's amount pays and leaves.
    let (runtime, rich) = run(0);
    let freely = listed(&runtime, "left");
    assert!(freely.len() > 1, "{freely:?}");
    assert!(
        freely
            .iter()
            .any(|entry| entry["obligation"] == rich["obligation"])
    );
    // A hundred thousand kept back: only the one given a fortune can.
    let (runtime, rich) = run(100_000);
    let left = listed(&runtime, "left");
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0]["obligation"], rich["obligation"]);
    let mut stayed = 0;
    for entry in listed(&runtime, "served") {
        let gone = left
            .iter()
            .any(|row| row["obligation"] == entry["obligation"] && row["tick"] == entry["tick"]);
        let (held, taken) = (
            entry["held"].as_i64().unwrap(),
            entry["taken"].as_i64().unwrap(),
        );
        if gone {
            assert!(held - 100_000 >= taken, "{entry}");
        } else {
            // Held enough for the whole debt, but not above what is kept.
            stayed += i32::from(held >= 12_000);
            assert!(taken < held, "{entry}");
        }
    }
    assert!(stayed > 0, "nobody stayed who could have paid outright");
    // Omitted, a saved profile keeps nothing back.
    let mut value = serde_json::to_value(civil(&f)).unwrap();
    value["indenture"] = json!({
        "employer": f.market, "term_ticks": 4, "share_ppm": 1, "places": 1
    });
    let read: RecoveryProfile = serde_json::from_value(value).unwrap();
    assert_eq!(read.indenture.unwrap().keeps, q(0));
    assert!(
        serde_json::to_value(&read).unwrap()["indenture"]
            .get("keeps")
            .is_none()
    );
}

/// A profile declares whether servitude also holds the debt at the price
/// level it was entered at; every servitude it starts carries that.
#[test]
fn a_profile_declares_whether_servitude_fixes_the_price_level() {
    let f = fixture();
    let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
    let mut offered = civil(&f);
    offered.steps = vec![
        step(
            4,
            RecoveryKind::Garnish {
                share_ppm: 100_000,
                protected: q(500),
            },
        ),
        step(12, RecoveryKind::Prosecute { term_ticks: 6 }),
    ];
    offered.indenture = Some(Indenture {
        employer: f.market,
        term_ticks: 12,
        share_ppm: 100_000,
        places: 2,
        keeps: q(0),
    });
    let mut sentencing = civil(&f);
    sentencing.steps = vec![step(
        4,
        RecoveryKind::Servitude {
            employer: f.market,
            term_ticks: 12,
            protected: q(500),
        },
    )];
    for profile in [offered, sentencing] {
        for fixes in [false, true] {
            let mut profile = profile.clone();
            profile.servitude_fixes_prices = fixes;
            let runtime = lending(&f, Some(profile), 24);
            let flags: Vec<bool> = runtime
                .world()
                .obligations()
                .iter()
                .filter_map(|debt| debt.servitude)
                .map(|served| served.index_frozen)
                .collect();
            assert!(!flags.is_empty(), "nobody serves");
            assert!(flags.iter().all(|flag| *flag == fixes), "{flags:?}");
        }
    }
    // Omitted, a saved profile reads as not fixing prices.
    let mut value = serde_json::to_value(civil(&f)).unwrap();
    assert!(value.get("servitude_fixes_prices").is_none());
    value["servitude_fixes_prices"] = json!(true);
    let read: RecoveryProfile = serde_json::from_value(value).unwrap();
    assert!(read.servitude_fixes_prices);
}

/// A police may refuse to carry out an order: by its declared stance on the
/// kind of order, and by who the order is against. The table then appoints
/// the next executor it names; with none willing the order stands
/// unexecuted, on record as refused.
#[test]
fn a_police_that_refuses_an_order_is_replaced_or_the_order_goes_unexecuted() {
    let (f, police) = policed(&fixture());
    let court = court_of(&f);
    let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
    let mut profile = civil(&f);
    profile.executor = police;
    profile.steps = vec![
        step(
            4,
            RecoveryKind::Garnish {
                share_ppm: 100_000,
                protected: q(500),
            },
        ),
        step(
            8,
            RecoveryKind::Servitude {
                employer: f.market,
                term_ticks: 12,
                protected: q(500),
            },
        ),
    ];
    let base = lending(&f, Some(profile.clone()), 40);
    let sentenced = listed(&base, "sentenced");
    assert!(!sentenced.is_empty(), "nobody was sentenced");
    assert!(listed(&base, "refused").is_empty());

    // By stance: the police carries out no servitude; the court does.
    let mut stance = profile.clone();
    stance.refusals = vec![Refusal {
        executor: police,
        orders: vec![OrderKind::Servitude],
        against: vec![],
    }];
    stance.substitutes = vec![court];
    let runtime = lending(&f, Some(stance.clone()), 40);
    assert_eq!(listed(&runtime, "sentenced"), sentenced);
    let refused = listed(&runtime, "refused");
    assert_eq!(refused.len(), sentenced.len(), "{refused:?}");
    for (entry, refusal) in sentenced.iter().zip(&refused) {
        assert_eq!(
            *refusal,
            json!({
                "obligation": entry["obligation"],
                "debtor": entry["debtor"],
                "order": "servitude",
                "refused_by": [police],
                "executor": court,
                "tick": entry["tick"],
            })
        );
    }
    assert!(runtime.world().offences().is_empty());

    // Nobody else named: the order stands unexecuted and nobody serves.
    stance.substitutes = vec![];
    let runtime = lending(&f, Some(stance.clone()), 40);
    assert!(listed(&runtime, "sentenced").is_empty());
    let refused = listed(&runtime, "refused");
    assert!(!refused.is_empty());
    assert!(
        refused
            .iter()
            .all(|entry| entry["executor"].is_null() && entry["order"] == "servitude")
    );
    let world = runtime.world();
    assert!(
        world
            .obligations()
            .iter()
            .all(|debt| debt.servitude.is_none())
    );
    // The earlier step it does not refuse still runs.
    assert!(!listed(&runtime, "garnished").is_empty());

    // By relationship: no order at all against one named debtor.
    let spared = sentenced[0]["debtor"].as_u64().unwrap();
    let mut relation = profile.clone();
    relation.refusals = vec![Refusal {
        executor: police,
        orders: vec![],
        against: vec![Relation::Person {
            person: fde_types::PersonId(spared),
        }],
    }];
    let runtime = lending(&f, Some(relation.clone()), 40);
    let of_spared = |name: &str| {
        listed(&runtime, name)
            .into_iter()
            .filter(|entry| entry["debtor"] == spared)
            .count()
    };
    assert_eq!(of_spared("sentenced"), 0);
    assert_eq!(of_spared("garnished"), 0);
    assert!(of_spared("refused") > 0);
    assert!(!listed(&runtime, "sentenced").is_empty());
    assert!(
        listed(&runtime, "refused")
            .iter()
            .all(|entry| entry["debtor"] == spared)
    );

    // Only a lawful table has executors to refuse, and only its own.
    let lender_with = |profile: RecoveryProfile| {
        let mut lender = lender(&f, 1_000_000, 0);
        lender.recovery = Some(profile.id.clone());
        run_with(&f, vec![lender], vec![profile], 0).map(|_| ())
    };
    let mut stranger = stance.clone();
    stranger.refusals[0].executor = court;
    assert_eq!(lender_with(stranger), Err(RuntimeError::InvalidConfig));
    let mut twice = stance.clone();
    twice.substitutes = vec![police];
    assert_eq!(lender_with(twice), Err(RuntimeError::InvalidConfig));
    let saved = serde_json::to_value(&profile).unwrap();
    assert!(saved.get("refusals").is_none() && saved.get("substitutes").is_none());
}

/// Custody, death and exile are orders an executor may refuse like any
/// other: with nobody else appointed nobody is tried, killed or expelled.
#[test]
fn a_refused_death_or_exile_order_is_not_carried_out() {
    let (f, police) = policed(&fixture());
    for (kind, order, list) in [
        (RecoveryKind::Kill, OrderKind::Death, "killed"),
        (RecoveryKind::Exile, OrderKind::Exile, "exiled"),
    ] {
        let mut profile = civil(&f);
        profile.steps[0].kind = kind;
        let done = listed(&lending(&f, Some(profile.clone()), 24), list).len();
        assert!(done > 0, "{list}: nothing to refuse");
        profile.refusals = vec![Refusal {
            executor: profile.executor,
            orders: vec![order],
            against: vec![],
        }];
        let runtime = lending(&f, Some(profile.clone()), 24);
        assert!(listed(&runtime, list).is_empty(), "{list}");
        let refused = listed(&runtime, "refused");
        assert_eq!(refused.is_empty(), done == 0, "{list}");
        let name = serde_json::to_value(order).unwrap();
        assert!(
            refused
                .iter()
                .all(|entry| entry["order"] == name && entry["executor"].is_null())
        );
        // Another kind of order is no concern of that stance.
        profile.refusals[0].orders = vec![OrderKind::Seize];
        profile.substitutes = vec![police];
        let runtime = lending(&f, Some(profile), 24);
        assert_eq!(listed(&runtime, list).len(), done, "{list}");
        assert!(listed(&runtime, "refused").is_empty());
    }
}

/// Custody nobody will carry out. The court tries the debtor all the same;
/// found guilty, the sentence stands unexecuted and nobody is held, however
/// long it waits. Once an executor accepts, it is carried out for its whole
/// term.
#[test]
fn a_debtor_is_tried_though_nobody_will_take_them_into_custody() {
    let f = fixture();
    let mut profile = prosecuting(&f, 6);
    let willing = profile.clone();
    profile.refusals = vec![Refusal {
        executor: profile.executor,
        orders: vec![OrderKind::Custody],
        against: vec![],
    }];
    let mut runtime = lending(&f, Some(profile), 40);
    let acts = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        listed(runtime, "prosecuted")
            .into_iter()
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let of = |rows: &[serde_json::Value], case: &serde_json::Value| {
        rows.iter()
            .find(|row| row["case"] == *case)
            .map(|row| row["tick"].as_u64().unwrap())
    };
    let detained_now = |runtime: &Runtime| {
        runtime
            .world()
            .people()
            .values()
            .filter(|person| matches!(person.legal_status, LegalStatus::Detained { .. }))
            .count()
    };
    let convicted = acts(&runtime, "convicted");
    assert!(!convicted.is_empty(), "nobody was tried");
    let waiting = acts(&runtime, "unexecuted");
    assert_eq!(waiting.len(), convicted.len());
    let (closed, changed_at) = (acts(&runtime, "closed"), runtime.world().tick().get());
    let mut long_waiting = 0;
    for case in &convicted {
        assert_eq!(of(&waiting, &case["case"]), of(&convicted, &case["case"]));
        // Even long past the six ticks of the term, the sentence waits.
        long_waiting += i32::from(of(&convicted, &case["case"]).unwrap() + 6 < changed_at);
        assert_eq!(of(&closed, &case["case"]), None);
    }
    assert!(
        long_waiting > 0,
        "no sentence has waited longer than its term"
    );
    assert!(acts(&runtime, "detained").is_empty());
    assert_eq!(detained_now(&runtime), 0);
    let refused = listed(&runtime, "refused");
    assert!(!refused.is_empty());
    assert!(
        refused
            .iter()
            .all(|entry| entry["order"] == "custody" && entry["executor"].is_null())
    );
    assert!(runtime.world().offences().is_empty());
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());

    // The host changes the table: the executor no longer refuses.
    let mut config = runtime.config().regime.clone().unwrap();
    config.recovery = vec![willing];
    let change = Command::new(
        "accept",
        &runtime,
        CommandPayload::SetRegime {
            revision: 1,
            config,
        },
    );
    runtime.enqueue(change).unwrap();
    runtime.step_n(20).unwrap();
    let (detained, released, closed) = (
        acts(&runtime, "detained"),
        acts(&runtime, "released"),
        acts(&runtime, "closed"),
    );
    for case in &convicted {
        let held_at = of(&detained, &case["case"]).expect("the sentence was not carried out");
        assert!(held_at > changed_at);
        // The whole term from the tick they were taken, to the lender's
        // first turn after it (every four ticks).
        let out = of(&released, &case["case"]).expect("never released");
        assert!(
            (held_at + 6..held_at + 10).contains(&out),
            "{held_at} {out}"
        );
        assert_eq!(of(&closed, &case["case"]), Some(out));
    }
    assert_eq!(detained_now(&runtime), 0);
}

/// A sentence that waits is valid while the process exists somewhere: in
/// the court's records, in the lender's books, or in a living member of the
/// court. With the records gone and nobody left who knew of it, the
/// sentence is gone too, and no executor who accepts later carries it out.
#[test]
fn a_waiting_sentence_dies_with_the_records_and_everybody_who_knew_of_it() {
    use fde_core::world::{LifeChange, StatusObservation};
    let f = fixture();
    let court = court_of(&f);
    let judges: Vec<PersonId> = f.scenario.world.institutions().organizations[&court]
        .members
        .iter()
        .map(|row| row.person)
        .collect();
    assert_eq!(judges.len(), 1);
    let willing = prosecuting(&f, 6);
    let mut refusing = willing.clone();
    refusing.refusals = vec![Refusal {
        executor: refusing.executor,
        orders: vec![OrderKind::Custody],
        against: vec![],
    }];
    let acts = |runtime: &Runtime, act: &str| -> Vec<String> {
        listed(runtime, "prosecuted")
            .into_iter()
            .filter(|entry| entry["act"] == act)
            .map(|entry| entry["case"].as_str().unwrap().to_string())
            .collect()
    };
    // What happens at tick 40, while the sentences wait; four ticks later
    // the executor accepts.
    let go = |court_burns: bool, books_burn: bool, judge_dies: bool| -> (Runtime, Vec<String>) {
        let mut runtime = lending(&f, Some(refusing.clone()), 40);
        let waiting = acts(&runtime, "unexecuted");
        assert!(!waiting.is_empty(), "no sentence waits");
        if court_burns {
            let payload = CommandPayload::LoseCourtRecords { court };
            let command = Command::new("court-burns", &runtime, payload);
            runtime.enqueue(command).unwrap();
        }
        if books_burn {
            let payload = CommandPayload::LoseRecords {
                lender: "market-loans".into(),
            };
            let command = Command::new("books-burn", &runtime, payload);
            runtime.enqueue(command).unwrap();
        }
        if judge_dies {
            let observation = StatusObservation {
                input_id: "dead".into(),
                subject: judges[0],
                observed_at: Tick::new(runtime.world().tick().get() + 1),
                change: LifeChange::Dead,
                source: "host".into(),
                proof: "confirmed".into(),
            };
            let command = Command::new("dead", &runtime, CommandPayload::Status { observation });
            runtime.enqueue(command).unwrap();
        }
        runtime.step_n(4).unwrap();
        assert_eq!(
            runtime.court_records_lost().get(&court).is_some(),
            court_burns
        );
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        assert_eq!(loaded.court_records_lost(), runtime.court_records_lost());
        let mut config = runtime.config().regime.clone().unwrap();
        config.recovery = vec![willing.clone()];
        let payload = CommandPayload::SetRegime {
            revision: 1,
            config,
        };
        let change = Command::new("accept", &runtime, payload);
        runtime.enqueue(change).unwrap();
        runtime.step_n(20).unwrap();
        (runtime, waiting)
    };
    let stage = |runtime: &Runtime, case: &str| runtime.world().justice().cases[case].stage;

    // Everything gone: the court's records, the lender's books, the judge.
    let (gone, waiting) = go(true, true, true);
    // Every waiting sentence lapsed; anything else that lapsed was a trial
    // still under way, which is closed without a verdict.
    let lapsed = acts(&gone, "lapsed");
    assert!(waiting.iter().all(|case| lapsed.contains(case)));
    for case in lapsed.iter().filter(|case| !waiting.contains(case)) {
        assert_eq!(stage(&gone, case), CaseStage::Lapsed, "{case}");
    }
    let detained = acts(&gone, "detained");
    for case in &waiting {
        assert_eq!(stage(&gone, case), CaseStage::Finalized);
        assert!(!detained.contains(case), "{case} was carried out");
    }

    // Any one of the three left keeps every sentence alive.
    for (court_burns, books_burn, judge_dies) in [
        (false, true, true),
        (true, false, true),
        (true, true, false),
        (false, false, false),
    ] {
        let (kept, _) = go(court_burns, books_burn, judge_dies);
        let what = format!("{court_burns} {books_burn} {judge_dies}");
        assert!(acts(&kept, "lapsed").is_empty(), "{what}");
    }
    // And with the judge alive it is carried out once somebody accepts.
    let (kept, waiting) = go(true, true, false);
    let detained = acts(&kept, "detained");
    for case in &waiting {
        assert!(detained.contains(case), "{case} was not carried out");
    }

    // Only a court of the table loses its records this way.
    let mut runtime = lending(&f, Some(refusing.clone()), 4);
    let payload = CommandPayload::LoseCourtRecords {
        court: OrganizationId(9_999),
    };
    let command = Command::new("nobody", &runtime, payload);
    runtime.enqueue(command).unwrap();
    runtime.step_n(2).unwrap();
    assert!(runtime.court_records_lost().is_empty());
}

/// One host command destroys a place: everybody there dies, and every court
/// and lender seated there (all its members lived there) loses its records.
/// People who are elsewhere or on the road are spared.
#[test]
fn destroying_a_location_kills_who_is_there_and_takes_the_records_seated_there() {
    use fde_core::world::CurrentPosition;
    use fde_types::LocationId;
    let f = fixture();
    let court = court_of(&f);
    let mut refusing = prosecuting(&f, 6);
    refusing.refusals = vec![Refusal {
        executor: refusing.executor,
        orders: vec![OrderKind::Custody],
        against: vec![],
    }];
    let acts = |runtime: &Runtime, act: &str| -> Vec<String> {
        listed(runtime, "prosecuted")
            .into_iter()
            .filter(|entry| entry["act"] == act)
            .map(|entry| entry["case"].as_str().unwrap().to_string())
            .collect()
    };
    let home = |runtime: &Runtime, organization: OrganizationId| {
        let world = runtime.world();
        let person = world.institutions().organizations[&organization].members[0].person;
        world.people()[&person].relations.residence.unwrap()
    };
    let alive = |runtime: &Runtime| -> Vec<PersonId> {
        runtime
            .world()
            .people()
            .values()
            .filter(|person| person.life == LifeState::Alive)
            .map(|person| person.id)
            .collect()
    };
    let present = |runtime: &Runtime, location: LocationId| -> Vec<PersonId> {
        alive(runtime)
            .into_iter()
            .filter(|person| {
                runtime.world().current_position(*person)
                    == Some(CurrentPosition::KnownAt(location))
            })
            .collect()
    };
    let destroy = |runtime: &mut Runtime, id: &str, location: LocationId| {
        let payload = CommandPayload::DestroyLocation { location };
        let command = Command::new(id, runtime, payload);
        runtime.enqueue(command).unwrap();
        runtime.step_n(1).unwrap();
    };
    let mut runtime = lending(&f, Some(refusing), 40);
    let waiting = acts(&runtime, "unexecuted");
    assert!(!waiting.is_empty(), "no sentence waits");
    let AccountOwner::Organization(market) = runtime.world().economy().accounts[&f.market].owner
    else {
        panic!("the market account belongs to an organization")
    };
    let (seat, shop) = (home(&runtime, court), home(&runtime, market));
    assert_ne!(seat, shop);

    // The court's seat goes: who was there is dead, the archive is gone,
    // the lender's books are whole and everybody elsewhere lives.
    let (before, there) = (alive(&runtime), present(&runtime, seat));
    assert!(!there.is_empty(), "nobody is at the court");
    destroy(&mut runtime, "seat", seat);
    assert_eq!(
        runtime
            .events()
            .iter()
            .filter(|e| e.kind == "command_applied")
            .count(),
        1
    );
    let after = alive(&runtime);
    for person in &before {
        assert_eq!(
            after.contains(person),
            !there.contains(person),
            "{person:?}"
        );
    }
    assert!(runtime.court_records_lost().contains_key(&court));
    assert!(runtime.lost_records().is_empty());
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    runtime.step_n(8).unwrap();
    // The books still show the debts: no sentence is gone.
    assert!(acts(&runtime, "lapsed").is_empty());

    // Two roads are known: one to the shop, one between places far away.
    let road = |runtime: &mut Runtime, id: &str, from: LocationId, to: LocationId| {
        let at = Tick::new(runtime.world().tick().get() + 1);
        let observation = fde_core::world::RouteObservation {
            input_id: format!("route:{id}"),
            route_id: id.into(),
            from,
            to,
            path: vec![from, to],
            duration: 4,
            costs: vec![],
            fees: vec![],
            status: fde_core::world::RouteAvailability::Open,
            schema_version: 1,
            observed_at: at,
            expires_at: Tick::new(at.get() + 1_000),
            source: "synthetic.v1".into(),
            proof: format!("road:{id}"),
        };
        let command = Command::new(id, runtime, CommandPayload::Route { observation });
        runtime.enqueue(command).unwrap();
        runtime.step_n(1).unwrap();
    };
    road(&mut runtime, "to-shop", seat, shop);
    road(&mut runtime, "far", LocationId(7_001), LocationId(7_002));
    let stored = |runtime: &Runtime, location: LocationId| -> i64 {
        runtime
            .world()
            .economy()
            .accounts
            .values()
            .filter(|account| account.location.map(|at| at.0) == Some(location.0))
            .flat_map(|account| account.balances.values())
            // What is reserved there goes with the rest.
            .map(|balance| balance.available.scaled() + balance.reserved.scaled())
            .sum()
    };
    let destroyed = |runtime: &Runtime| -> i64 {
        runtime
            .world()
            .economy()
            .ledger
            .iter()
            .filter(|entry| entry.cause == "location_destroyed")
            .map(|entry| {
                assert!(entry.to.is_none(), "{entry:?}");
                entry.quantity.scaled()
            })
            .sum()
    };
    let goods = stored(&runtime, shop);
    assert!(goods > 0, "nothing is stored at the shop");
    // What was stored at the court's seat went with it.
    let already = destroyed(&runtime);
    assert!(already > 0, "nothing was destroyed at the court's seat");

    // The lender's seat goes too: now nothing is left of the processes,
    // of what was stored there, or of the road to it.
    let (before, there) = (alive(&runtime), present(&runtime, shop));
    destroy(&mut runtime, "shop", shop);
    // Everything that was held there left through the ledger, named.
    assert_eq!(destroyed(&runtime), already + goods);
    let status =
        |runtime: &Runtime, id: &str| runtime.world().route_observation(id).unwrap().status;
    assert_eq!(
        status(&runtime, "to-shop"),
        fde_core::world::RouteAvailability::Blocked
    );
    assert_eq!(
        status(&runtime, "far"),
        fde_core::world::RouteAvailability::Open
    );
    let after = alive(&runtime);
    for person in &before {
        assert_eq!(
            after.contains(person),
            !there.contains(person),
            "{person:?}"
        );
    }
    assert!(runtime.lost_records().contains_key("market-loans"));
    runtime.step_n(8).unwrap();
    let lapsed = acts(&runtime, "lapsed");
    for case in &waiting {
        assert!(lapsed.contains(case), "{case} still waits");
    }
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());

    // A place with nobody in it and nothing seated there is refused.
    let rejected = |runtime: &Runtime| {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "command_rejected")
            .count()
    };
    assert_eq!(rejected(&runtime), 0);
    destroy(&mut runtime, "nowhere", LocationId(9_999));
    assert_eq!(rejected(&runtime), 1);
}

/// With the court's records gone and nobody left who knows of the process,
/// a trial under way ends too, and somebody already held stays held only
/// while their jailer has a living member.
#[test]
fn a_trial_lapses_and_a_prisoner_walks_free_when_nobody_is_left_who_knows() {
    use fde_core::world::{LifeChange, StatusObservation};
    let (f, police) = policed(&fixture());
    let court = court_of(&f);
    let members = |organization| -> Vec<PersonId> {
        f.scenario.world.institutions().organizations[&organization]
            .members
            .iter()
            .map(|row| row.person)
            .collect()
    };
    let acts = |runtime: &Runtime, act: &str| -> Vec<String> {
        listed(runtime, "prosecuted")
            .into_iter()
            .filter(|entry| entry["act"] == act)
            .map(|entry| entry["case"].as_str().unwrap().to_string())
            .collect()
    };
    let detained_now = |runtime: &Runtime| {
        runtime
            .world()
            .people()
            .values()
            .filter(|person| matches!(person.legal_status, LegalStatus::Detained { .. }))
            .count()
    };
    // The archive and the books burn and the named people die.
    let ruin = |runtime: &mut Runtime, dead: &[PersonId]| {
        let payload = CommandPayload::LoseCourtRecords { court };
        let command = Command::new("court-burns", runtime, payload);
        runtime.enqueue(command).unwrap();
        let payload = CommandPayload::LoseRecords {
            lender: "market-loans".into(),
        };
        let command = Command::new("books-burn", runtime, payload);
        runtime.enqueue(command).unwrap();
        for person in dead {
            let observation = StatusObservation {
                input_id: format!("dead-{}", person.0),
                subject: *person,
                observed_at: Tick::new(runtime.world().tick().get() + 1),
                change: LifeChange::Dead,
                source: "host".into(),
                proof: "confirmed".into(),
            };
            let id = format!("dead-{}", person.0);
            let command = Command::new(&id, runtime, CommandPayload::Status { observation });
            runtime.enqueue(command).unwrap();
        }
    };
    let mut profile = prosecuting(&f, 60);
    profile.executor = police;

    // A trial under way: opened, not yet decided.
    let mut runtime = lending(&f, Some(profile.clone()), 0);
    while acts(&runtime, "opened").is_empty() {
        assert!(runtime.world().tick().get() < 60, "no case was opened");
        runtime.step_n(4).unwrap();
    }
    let open = acts(&runtime, "opened");
    assert!(acts(&runtime, "convicted").is_empty());
    let mut kept = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    ruin(&mut runtime, &members(court));
    runtime.step_n(40).unwrap();
    // Each is closed as lapsed, once: a court with nobody alive decides
    // nothing, so there is no verdict and nobody is convicted.
    let lapsed = acts(&runtime, "lapsed");
    for case in &open {
        assert_eq!(
            lapsed.iter().filter(|other| *other == case).count(),
            1,
            "{case}"
        );
        let closed = &runtime.world().justice().cases[case];
        assert_eq!(closed.stage, CaseStage::Lapsed);
        assert_eq!(closed.outcome, None);
    }
    let lapsed_at = listed(&runtime, "prosecuted")
        .iter()
        .filter(|entry| entry["act"] == "lapsed")
        .map(|entry| entry["tick"].as_u64().unwrap())
        .max()
        .unwrap();
    // Nothing more is asked of the court for them.
    assert!(!runtime.events().iter().any(|event| {
        event.tick.get() > lapsed_at
            && event.kind.starts_with("justice_")
            && open
                .iter()
                .any(|case| event.inputs["schedule_id"] == case.as_str())
    }));
    assert!(acts(&runtime, "convicted").is_empty());
    assert_eq!(detained_now(&runtime), 0);
    // With the judge alive the same trials go on to a conviction.
    ruin(&mut kept, &[]);
    kept.step_n(40).unwrap();
    assert!(acts(&kept, "lapsed").is_empty());
    assert!(!acts(&kept, "convicted").is_empty());

    // Somebody already held, for sixty ticks.
    let mut runtime = lending(&f, Some(profile.clone()), 0);
    while acts(&runtime, "detained").is_empty() {
        assert!(runtime.world().tick().get() < 80, "nobody was held");
        runtime.step_n(4).unwrap();
    }
    let held = acts(&runtime, "detained");
    let mut jailed = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    // The court and the books are gone but the police live: still held.
    ruin(&mut jailed, &members(court));
    jailed.step_n(12).unwrap();
    assert!(acts(&jailed, "walked_free").is_empty());
    assert!(detained_now(&jailed) >= held.len());
    // The police gone too: they walk free and the case is closed.
    let mut everybody = members(court);
    everybody.extend(members(police));
    ruin(&mut runtime, &everybody);
    runtime.step_n(12).unwrap();
    let free = acts(&runtime, "walked_free");
    for case in &held {
        assert!(free.contains(case), "{case} is still held");
        assert_eq!(
            runtime.world().justice().cases[case].stage,
            CaseStage::Finalized
        );
    }
    assert!(acts(&runtime, "released").is_empty());
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// Flight from a servitude a court ordered. On a host's command the servant
/// walks out: nothing is taken from them, the debt grows again. A table that
/// declares pursuit has its executor bring them back after the declared
/// ticks, to serve the rest of the term, and its court tries the flight.
/// A table that declares none leaves them at large.
#[test]
fn a_servant_who_flees_a_sentence_is_pursued_brought_back_and_tried() {
    let (f, police) = policed(&fixture());
    let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
    let mut profile = civil(&f);
    profile.executor = police;
    profile.steps = vec![step(
        4,
        RecoveryKind::Servitude {
            employer: f.market,
            term_ticks: 60,
            protected: q(500),
        },
    )];
    let field = |entry: &serde_json::Value, name: &str| entry[name].as_u64().unwrap();
    let run = |pursuit: Option<Pursuit>| {
        let mut profile = profile.clone();
        profile.pursuit = pursuit;
        let mut runtime = lending(&f, Some(profile), 0);
        while listed(&runtime, "sentenced").is_empty() {
            assert!(runtime.world().tick().get() < 60, "nobody was sentenced");
            runtime.step_n(4).unwrap();
        }
        let sent = listed(&runtime, "sentenced")[0].clone();
        let (person, obligation) = (PersonId(field(&sent, "debtor")), field(&sent, "obligation"));
        let flee = Command::new(
            "flee",
            &runtime,
            CommandPayload::FleeServitude { person, obligation },
        );
        runtime.enqueue(flee).unwrap();
        runtime.step_n(1).unwrap();
        (runtime, sent)
    };
    let debt = |runtime: &Runtime, sent: &serde_json::Value| {
        runtime.world().obligations()[usize::try_from(field(sent, "obligation")).unwrap() - 1]
            .clone()
    };
    let owed = |runtime: &Runtime, sent: &serde_json::Value| {
        let world = runtime.world();
        let owed = world
            .obligation_owed(debt(runtime, sent).id, world.tick())
            .unwrap();
        owed.principal.scaled() + owed.interest.scaled()
    };
    let of = |runtime: &Runtime, name: &str, sent: &serde_json::Value| -> Vec<serde_json::Value> {
        listed(runtime, name)
            .into_iter()
            .filter(|entry| entry["obligation"] == sent["obligation"])
            .collect()
    };

    // No pursuit declared: at large, owing more, out of reach.
    let (mut runtime, sent) = run(None);
    let fled = debt(&runtime, &sent).servitude.unwrap().fled_at;
    assert_eq!(fled, Some(runtime.world().tick()));
    let (owed_then, taken_then) = (owed(&runtime, &sent), of(&runtime, "served", &sent).len());
    runtime.step_n(24).unwrap();
    assert_eq!(debt(&runtime, &sent).servitude.unwrap().fled_at, fled);
    assert!(owed(&runtime, &sent) > owed_then);
    assert_eq!(of(&runtime, "served", &sent).len(), taken_then);
    assert!(of(&runtime, "recaptured", &sent).is_empty());
    assert!(of(&runtime, "flight", &sent).is_empty());
    assert!(runtime.world().offences().is_empty());

    // Pursuit: found after eight ticks, brought back, tried.
    let (mut runtime, sent) = run(Some(Pursuit {
        after_ticks: 8,
        custody_ticks: Some(4),
    }));
    let before = debt(&runtime, &sent).servitude.unwrap();
    let fled = before.fled_at.unwrap().get();
    runtime.step_n(40).unwrap();
    let back = of(&runtime, "recaptured", &sent);
    assert_eq!(back.len(), 1, "{back:?}");
    let at = field(&back[0], "tick");
    assert!(at >= fled + 8 && at < fled + 12, "{back:?}");
    assert_eq!(back[0]["executor"], json!(police));
    assert_eq!(field(&back[0], "away"), at - fled);
    let served = debt(&runtime, &sent).servitude.unwrap();
    assert_eq!(served.fled_at, None);
    // The time away is not time served.
    assert_eq!(served.until.get(), before.until.get() + (at - fled));
    assert_eq!(field(&back[0], "until"), served.until.get());
    assert!(
        of(&runtime, "served", &sent)
            .iter()
            .all(|entry| !(fled..at).contains(&field(entry, "tick")))
    );
    let acts: Vec<String> = of(&runtime, "flight", &sent)
        .iter()
        .map(|entry| entry["act"].as_str().unwrap().to_string())
        .collect();
    assert!(acts.contains(&"opened".to_string()), "{acts:?}");
    assert!(acts.contains(&"detained".to_string()), "{acts:?}");
    let case = &runtime.world().justice().cases[&format!("flight:{}:{fled}", sent["obligation"])];
    assert_eq!(case.allegation, "flight_from_servitude");
    assert_eq!(case.subject, PersonId(field(&sent, "debtor")));

    // Pursuit belongs to a lawful table and is found in bounded time.
    let refuse = |edit: &dyn Fn(&mut RecoveryProfile)| {
        let mut profile = profile.clone();
        edit(&mut profile);
        let mut lender = lender(&f, 1_000_000, 0);
        lender.recovery = Some(profile.id.clone());
        assert_eq!(
            run_with(&f, vec![lender], vec![profile], 0).map(|_| ()),
            Err(RuntimeError::InvalidConfig)
        );
    };
    refuse(&|profile| {
        profile.pursuit = Some(Pursuit {
            after_ticks: 2_000_000,
            custody_ticks: None,
        })
    });
    refuse(&|profile| {
        profile.pursuit = Some(Pursuit {
            after_ticks: 4,
            custody_ticks: Some(0),
        })
    });
}

/// Who flees is a matter of the servant's own character. A table declares
/// which recorded trait decides and within what bounds: a sentenced servant
/// inside them walks out once they have served the declared ticks, and
/// again after being brought back; one outside them serves the term.
#[test]
fn a_sentenced_servant_flees_or_complies_by_their_own_character() {
    let (f, police) = policed(&fixture());
    // Every other person is unruly, the rest are disciplined.
    let mut raw = serde_json::to_value(&f.scenario.world).unwrap();
    for (id, person) in raw["people"].as_object_mut().unwrap() {
        let unruly = id.parse::<u64>().unwrap() % 2 == 0;
        person["traits"]["discipline"] = json!(if unruly { -50 } else { 50 });
    }
    let mut f = f;
    f.scenario.world = serde_json::from_value(raw).unwrap();
    let mut profile = civil(&f);
    profile.executor = police;
    profile.steps = vec![RecoveryStep {
        after_ticks: 4,
        kind: RecoveryKind::Servitude {
            employer: f.market,
            term_ticks: 60,
            protected: q(500),
        },
    }];
    let rule = Flight {
        servant_trait: LeaderTrait::Discipline,
        at_least: None,
        at_most: Some(-1),
        // Before the police first take what the servant holds.
        after_ticks: 4,
    };
    let unruly = |runtime: &Runtime, entry: &serde_json::Value| {
        let person = PersonId(entry["debtor"].as_u64().unwrap());
        runtime.world().people()[&person].traits.discipline <= -1
    };
    let tick_of = |entry: &serde_json::Value| entry["tick"].as_u64().unwrap();

    // Nothing declared: nobody flees on their own.
    let quiet = lending(&f, Some(profile.clone()), 60);
    assert!(!listed(&quiet, "sentenced").is_empty());
    assert!(listed(&quiet, "fled").is_empty());

    // Declared, with no pursuit: the unruly walk out and stay away.
    profile.flight = Some(rule);
    let runtime = lending(&f, Some(profile.clone()), 60);
    let (sentenced, fled) = (listed(&runtime, "sentenced"), listed(&runtime, "fled"));
    let (mut ran, mut stayed) = (0, 0);
    for entry in &sentenced {
        let flights: Vec<_> = fled
            .iter()
            .filter(|row| row["obligation"] == entry["obligation"])
            .collect();
        let due = tick_of(entry) + 4 <= 60;
        if unruly(&runtime, entry) && due {
            ran += 1;
            assert_eq!(flights.len(), 1, "{entry} {flights:?}");
            let at = tick_of(flights[0]);
            // At the lender's first turn once four ticks are served.
            assert!((tick_of(entry) + 4..tick_of(entry) + 8).contains(&at));
            assert_eq!(flights[0]["debtor"], entry["debtor"]);
            assert_eq!(flights[0]["discipline"], json!(-50));
            let at_large = runtime.world().obligations()
                [usize::try_from(entry["obligation"].as_u64().unwrap()).unwrap() - 1]
                .servitude
                .unwrap();
            assert_eq!(at_large.fled_at.map(Tick::get), Some(at));
        } else {
            stayed += i32::from(!unruly(&runtime, entry));
            assert!(flights.is_empty(), "{entry} {flights:?}");
        }
    }
    assert!(ran > 0 && stayed > 0, "{ran} fled, {stayed} complied");
    assert!(runtime.world().offences().is_empty());
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());

    // Pursued and brought back, the same person walks out again.
    profile.pursuit = Some(Pursuit {
        after_ticks: 4,
        custody_ticks: None,
    });
    let runtime = lending(&f, Some(profile.clone()), 80);
    let fled = listed(&runtime, "fled");
    let again = fled.iter().any(|row| {
        fled.iter()
            .filter(|other| other["obligation"] == row["obligation"])
            .count()
            > 1
    });
    assert!(again, "{fled:?}");
    assert!(!listed(&runtime, "recaptured").is_empty());
    assert!(fled.iter().all(|row| unruly(&runtime, row)));

    // The rule reads back; it needs a bound, a lawful table and a bounded
    // wait.
    let value = serde_json::to_value(&profile).unwrap();
    assert_eq!(
        value["flight"],
        json!({"servant_trait": "discipline", "at_most": -1, "after_ticks": 4})
    );
    assert!(
        serde_json::to_value(civil(&f))
            .unwrap()
            .get("flight")
            .is_none()
    );
    let refuse = |edit: &dyn Fn(&mut RecoveryProfile)| {
        let mut profile = profile.clone();
        edit(&mut profile);
        let mut lender = lender(&f, 1_000_000, 0);
        lender.recovery = Some(profile.id.clone());
        assert_eq!(
            run_with(&f, vec![lender], vec![profile], 0).map(|_| ()),
            Err(RuntimeError::InvalidConfig)
        );
    };
    refuse(&|profile| profile.flight.as_mut().unwrap().at_most = None);
    refuse(&|profile| profile.flight.as_mut().unwrap().at_most = Some(101));
    refuse(&|profile| profile.flight.as_mut().unwrap().after_ticks = u64::MAX);
}

/// Custody has its own behaviours, each by the prisoner's own character:
/// resisting being taken, misconduct inside, and escape. A table declares
/// which trait decides each and what it costs; prisoners outside the bounds
/// are taken at once, serve the plain term and go.
#[test]
fn prisoners_resist_misbehave_or_escape_by_their_own_character() {
    use std::collections::BTreeMap;
    let f = fixture();
    // Every other person is unruly, the rest are disciplined.
    let mut raw = serde_json::to_value(&f.scenario.world).unwrap();
    for (id, person) in raw["people"].as_object_mut().unwrap() {
        let unruly = id.parse::<u64>().unwrap() % 2 == 0;
        person["traits"]["discipline"] = json!(if unruly { -50 } else { 50 });
    }
    let mut f = f;
    f.scenario.world = serde_json::from_value(raw).unwrap();
    let unruly = LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least: None,
        at_most: Some(-1),
    };
    let none = Conduct {
        resistance: None,
        misconduct: None,
        escape: None,
        good: None,
        reckoning: None,
    };
    // Per case: the debtor, and the ticks of each act.
    type Cases = BTreeMap<String, (u64, BTreeMap<String, Vec<u64>>)>;
    let run = |conduct: Option<Conduct>, ticks: u32| -> (Runtime, Cases) {
        let mut profile = prosecuting(&f, 8);
        profile.conduct = conduct;
        let runtime = lending(&f, Some(profile), ticks);
        let mut cases = Cases::new();
        for entry in listed(&runtime, "prosecuted") {
            let case = cases
                .entry(entry["case"].as_str().unwrap().into())
                .or_insert((entry["debtor"].as_u64().unwrap(), BTreeMap::new()));
            case.1
                .entry(entry["act"].as_str().unwrap().into())
                .or_default()
                .push(entry["tick"].as_u64().unwrap());
        }
        assert!(runtime.world().offences().is_empty());
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        (runtime, cases)
    };
    let at = |acts: &BTreeMap<String, Vec<u64>>, act: &str| -> Vec<u64> {
        acts.get(act).cloned().unwrap_or_default()
    };
    // Cases convicted early enough for everything to have played out.
    let settled = |cases: &Cases| -> Vec<(bool, BTreeMap<String, Vec<u64>>)> {
        let rows: Vec<_> = cases
            .values()
            .filter(|(_, acts)| {
                at(acts, "convicted")
                    .first()
                    .is_some_and(|tick| *tick <= 40)
            })
            .map(|(debtor, acts)| (debtor % 2 == 0, acts.clone()))
            .collect();
        assert!(rows.iter().any(|(unruly, _)| *unruly), "no unruly convict");
        assert!(rows.iter().any(|(unruly, _)| !*unruly), "no calm convict");
        rows
    };
    // The plain term: taken when convicted, out at the lender's first turn
    // (every four ticks) once eight ticks are served.
    let plain = |acts: &BTreeMap<String, Vec<u64>>| {
        let convicted = at(acts, "convicted")[0];
        assert_eq!(at(acts, "detained"), [convicted], "{acts:?}");
        let out = at(acts, "released");
        assert_eq!(out.len(), 1, "{acts:?}");
        assert!(
            (convicted + 8..convicted + 12).contains(&out[0]),
            "{acts:?}"
        );
        for act in ["resisted", "misconduct", "escaped", "recaptured"] {
            assert!(at(acts, act).is_empty(), "{act} {acts:?}");
        }
    };

    // Nothing declared: everybody serves the plain term.
    let (_, cases) = run(None, 80);
    for (_, acts) in settled(&cases) {
        plain(&acts);
    }

    // Resistance: the unruly are taken four ticks late and held four more.
    let resistance = Conduct {
        resistance: Some(Resistance {
            who: unruly,
            delay_ticks: 4,
            added_ticks: 4,
        }),
        ..none
    };
    let (_, cases) = run(Some(resistance), 80);
    for (wild, acts) in settled(&cases) {
        if !wild {
            plain(&acts);
            continue;
        }
        let convicted = at(&acts, "convicted")[0];
        assert_eq!(at(&acts, "resisted"), [convicted], "{acts:?}");
        let taken = at(&acts, "detained");
        assert_eq!(taken.len(), 1, "{acts:?}");
        assert!(
            (convicted + 4..convicted + 8).contains(&taken[0]),
            "{acts:?}"
        );
        let out = at(&acts, "released");
        assert_eq!(out.len(), 1, "{acts:?}");
        assert!(
            (convicted + 16..convicted + 20).contains(&out[0]),
            "{acts:?}"
        );
    }

    // Misconduct: every four ticks inside, twice at most, each adds four.
    let misconduct = Conduct {
        misconduct: Some(Misconduct {
            who: unruly,
            every_ticks: 4,
            added_ticks: 4,
            at_most: 2,
        }),
        ..none
    };
    let (_, cases) = run(Some(misconduct), 80);
    for (wild, acts) in settled(&cases) {
        if !wild {
            plain(&acts);
            continue;
        }
        let taken = at(&acts, "detained")[0];
        assert_eq!(at(&acts, "misconduct").len(), 2, "{acts:?}");
        let out = at(&acts, "released");
        assert_eq!(out.len(), 1, "{acts:?}");
        assert!((taken + 16..taken + 20).contains(&out[0]), "{acts:?}");
    }

    // Escape, pursued: out after four ticks inside, brought back four ticks
    // later; the time away does not count and the escape adds four. Having
    // tried once they serve the rest.
    let escape = |recaptured_after| Conduct {
        escape: Some(Escape {
            who: unruly,
            after_ticks: 4,
            added_ticks: 4,
            at_most: 1,
            recaptured_after,
            tried: None,
        }),
        ..none
    };
    let (_, cases) = run(Some(escape(Some(4))), 80);
    for (wild, acts) in settled(&cases) {
        if !wild {
            plain(&acts);
            continue;
        }
        let taken = at(&acts, "detained")[0];
        let (gone, back) = (at(&acts, "escaped"), at(&acts, "recaptured"));
        assert_eq!((gone.len(), back.len()), (1, 1), "{acts:?}");
        assert!((taken + 4..taken + 8).contains(&gone[0]), "{acts:?}");
        assert!((gone[0] + 4..gone[0] + 8).contains(&back[0]), "{acts:?}");
        // Eight of term, the ticks away, four for the escape.
        let due = taken + 8 + (back[0] - gone[0]) + 4;
        let out = at(&acts, "released");
        assert_eq!(out.len(), 1, "{acts:?}");
        assert!((due..due + 4).contains(&out[0]), "{acts:?}");
    }

    // Escape with nobody pursuing: they stay at large and the case stays
    // open.
    let (runtime, cases) = run(Some(escape(None)), 80);
    for ((debtor, _), (wild, acts)) in cases
        .values()
        .filter(|(_, acts)| {
            at(acts, "convicted")
                .first()
                .is_some_and(|tick| *tick <= 40)
        })
        .zip(settled(&cases))
    {
        if !wild {
            plain(&acts);
            continue;
        }
        assert_eq!(at(&acts, "escaped").len(), 1, "{acts:?}");
        assert!(at(&acts, "recaptured").is_empty(), "{acts:?}");
        assert!(at(&acts, "released").is_empty(), "{acts:?}");
        assert!(at(&acts, "closed").is_empty(), "{acts:?}");
        assert!(!matches!(
            runtime.world().people()[&PersonId(*debtor)].legal_status,
            LegalStatus::Detained { .. }
        ));
    }

    // The table reads back; a private table declares none, and each
    // behaviour needs a bound and sound numbers.
    let mut profile = prosecuting(&f, 8);
    profile.conduct = Some(escape(Some(4)));
    assert_eq!(
        serde_json::to_value(&profile).unwrap()["conduct"],
        json!({"escape": {
            "who": {"leader_trait": "discipline", "at_most": -1},
            "after_ticks": 4,
            "added_ticks": 4,
            "at_most": 1,
            "recaptured_after": 4,
        }})
    );
    assert!(
        serde_json::to_value(prosecuting(&f, 8))
            .unwrap()
            .get("conduct")
            .is_none()
    );
    let refuse = |conduct: Conduct| {
        let mut profile = prosecuting(&f, 8);
        profile.conduct = Some(conduct);
        let mut lender = lender(&f, 1_000_000, 0);
        lender.recovery = Some(profile.id.clone());
        assert_eq!(
            run_with(&f, vec![lender], vec![profile], 0).map(|_| ()),
            Err(RuntimeError::InvalidConfig)
        );
    };
    let unbounded = LeaderGate {
        at_most: None,
        ..unruly
    };
    refuse(Conduct {
        resistance: Some(Resistance {
            who: unbounded,
            delay_ticks: 4,
            added_ticks: 4,
        }),
        ..none
    });
    refuse(Conduct {
        misconduct: Some(Misconduct {
            who: unruly,
            every_ticks: 0,
            added_ticks: 4,
            at_most: 2,
        }),
        ..none
    });
    refuse(Conduct {
        escape: Some(Escape {
            who: unruly,
            after_ticks: 4,
            added_ticks: 4,
            at_most: 0,
            recaptured_after: None,
            tried: None,
        }),
        ..none
    });
}

/// More of custody, each as the table declares: an escape may be tried as
/// its own offence, served after the first custody ends; good conduct lets
/// a prisoner off a share of the term; and the court for takings by force
/// declares the conduct of the people it holds too.
#[test]
fn an_escape_is_tried_good_conduct_shortens_a_term_and_offenders_behave_too() {
    use std::collections::BTreeMap;
    let f = fixture();
    let mut raw = serde_json::to_value(&f.scenario.world).unwrap();
    for (id, person) in raw["people"].as_object_mut().unwrap() {
        let unruly = id.parse::<u64>().unwrap() % 2 == 0;
        person["traits"]["discipline"] = json!(if unruly { -50 } else { 50 });
    }
    let mut f = f;
    f.scenario.world = serde_json::from_value(raw).unwrap();
    let gate = |at_least, at_most| LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least,
        at_most,
    };
    let none = Conduct {
        resistance: None,
        misconduct: None,
        escape: None,
        good: None,
        reckoning: None,
    };
    type Acts = BTreeMap<String, Vec<u64>>;
    let run = |conduct: Conduct, ticks: u32| -> BTreeMap<String, (u64, Acts)> {
        let mut profile = prosecuting(&f, 8);
        profile.conduct = Some(conduct);
        let runtime = lending(&f, Some(profile), ticks);
        let mut cases = BTreeMap::<String, (u64, Acts)>::new();
        for entry in listed(&runtime, "prosecuted") {
            let case = cases
                .entry(entry["case"].as_str().unwrap().into())
                .or_insert((entry["debtor"].as_u64().unwrap(), BTreeMap::new()));
            case.1
                .entry(entry["act"].as_str().unwrap().into())
                .or_default()
                .push(entry["tick"].as_u64().unwrap());
        }
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        cases
    };
    let at = |acts: &Acts, act: &str| -> Vec<u64> { acts.get(act).cloned().unwrap_or_default() };
    let early = |acts: &Acts| {
        at(acts, "convicted")
            .first()
            .is_some_and(|tick| *tick <= 40)
    };

    // Good conduct: the calm are let off half of the eight ticks.
    let good = Conduct {
        good: Some(GoodConduct {
            who: gate(Some(1), None),
            off_ppm: 500_000,
        }),
        ..none
    };
    let cases = run(good, 80);
    let (mut calm, mut wild) = (0, 0);
    for (case, (debtor, acts)) in &cases {
        if !case.starts_with("debt:") || !early(acts) {
            continue;
        }
        let (taken, out) = (at(acts, "detained")[0], at(acts, "released"));
        assert_eq!(out.len(), 1, "{acts:?}");
        if debtor % 2 == 0 {
            wild += 1;
            assert!((taken + 8..taken + 12).contains(&out[0]), "{acts:?}");
        } else {
            calm += 1;
            assert!((taken + 4..taken + 8).contains(&out[0]), "{acts:?}");
        }
    }
    assert!(calm > 0 && wild > 0, "{calm} calm, {wild} unruly");

    // An escape tried: brought back, they serve what was left; the court
    // tries the escape meanwhile and its eight ticks follow the first
    // custody.
    let tried = Conduct {
        escape: Some(Escape {
            who: gate(None, Some(-1)),
            after_ticks: 4,
            added_ticks: 0,
            at_most: 1,
            recaptured_after: Some(4),
            tried: Some(8),
        }),
        ..none
    };
    let cases = run(tried, 140);
    let mut trials = 0;
    for (case, (debtor, acts)) in &cases {
        if !case.starts_with("debt:") || !early(acts) {
            continue;
        }
        let trial = cases.get(&format!("escape:{case}:1"));
        if debtor % 2 != 0 {
            assert!(
                at(acts, "escaped").is_empty() && trial.is_none(),
                "{acts:?}"
            );
            continue;
        }
        let (gone, back) = (at(acts, "escaped")[0], at(acts, "recaptured")[0]);
        let taken = at(acts, "detained")[0];
        let due = taken + 8 + (back - gone);
        let out = at(acts, "released")[0];
        assert!((due..due + 4).contains(&out), "{acts:?}");
        let (offender, trial) = trial.expect("the escape was not tried");
        assert_eq!(offender, debtor);
        trials += 1;
        assert!(at(trial, "opened")[0] >= back, "{trial:?}");
        assert_eq!(at(trial, "convicted").len(), 1, "{trial:?}");
        // Served after the first custody, for its own eight ticks.
        let again = at(trial, "detained");
        assert_eq!(again.len(), 1, "{trial:?}");
        assert!(again[0] >= out, "{trial:?} {acts:?}");
        let free = at(trial, "released");
        assert_eq!(free.len(), 1, "{trial:?}");
        assert!(
            (again[0] + 8..again[0] + 12).contains(&free[0]),
            "{trial:?}"
        );
        assert!(at(trial, "escaped").is_empty(), "{trial:?}");
    }
    assert!(trials > 0, "no escape was tried");

    // Up to two escapes for one sentence, from the first custody or from
    // the custody served for an earlier escape: each is tried as a case of
    // its own, and no third follows.
    let twice = Conduct {
        escape: Some(Escape {
            at_most: 2,
            ..tried.escape.unwrap()
        }),
        ..none
    };
    let cases = run(twice, 200);
    let mut repeated = 0;
    for (case, (debtor, acts)) in &cases {
        if !case.starts_with("debt:") || !early(acts) || debtor % 2 != 0 {
            continue;
        }
        let family: Vec<(&String, &Acts)> = cases
            .iter()
            .filter(|(id, _)| {
                *id == case
                    || id.strip_prefix("escape:").is_some_and(|rest| {
                        rest.trim_start_matches("escape:")
                            .starts_with(&format!("{case}:"))
                    })
            })
            .map(|(id, (who, acts))| {
                assert_eq!(who, debtor, "{id}");
                (id, acts)
            })
            .collect();
        let escapes: usize = family
            .iter()
            .map(|(_, acts)| at(acts, "escaped").len())
            .sum();
        assert_eq!(escapes, 2, "{family:?}");
        let trials: Vec<_> = family.iter().filter(|(id, _)| *id != case).collect();
        assert_eq!(trials.len(), 2, "{family:?}");
        for (id, trial) in trials {
            assert_eq!(at(trial, "convicted").len(), 1, "{id} {trial:?}");
            assert_eq!(at(trial, "detained").len(), 1, "{id} {trial:?}");
        }
        // Never two custodies at once: each is taken after the one before
        // let them go or lost them.
        let mut taken: Vec<u64> = family
            .iter()
            .flat_map(|(_, acts)| at(acts, "detained"))
            .collect();
        taken.sort_unstable();
        assert!(taken.windows(2).all(|pair| pair[0] < pair[1]), "{family:?}");
        repeated += 1;
    }
    assert!(repeated > 0, "nobody escaped twice");

    // The court for takings by force: the collector resists being taken.
    let civil = civil(&f);
    let rule = OffenceRule {
        court: civil.issuer,
        executor: civil.executor,
        jurisdiction: civil.jurisdiction.clone(),
        term_ticks: 12,
        restitution: None,
        conduct: Some(Conduct {
            resistance: Some(Resistance {
                who: gate(Some(-100), None),
                delay_ticks: 4,
                added_ticks: 0,
            }),
            ..none
        }),
    };
    let runtime = run_shark(&f, Some(rule), 60);
    let acts: Vec<(String, u64)> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_offences")
        .flat_map(|event| {
            event.inputs["prosecuted"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter(|act| act["case"] == format!("offence:{}", runtime.world().offences()[0].sequence))
        .map(|act| {
            (
                act["act"].as_str().unwrap().into(),
                act["tick"].as_u64().unwrap(),
            )
        })
        .collect();
    let tick_of = |name: &str| {
        acts.iter()
            .find(|(act, _)| act == name)
            .map(|(_, tick)| *tick)
    };
    let convicted = tick_of("convicted").expect("convicted");
    assert_eq!(tick_of("resisted"), Some(convicted));
    assert!(
        tick_of("detained").expect("detained") >= convicted + 4,
        "{acts:?}"
    );

    // Good conduct needs a share to let off, and an escape that is tried a
    // term.
    let refuse = |conduct: Conduct| {
        let mut profile = prosecuting(&f, 8);
        profile.conduct = Some(conduct);
        let mut lender = lender(&f, 1_000_000, 0);
        lender.recovery = Some(profile.id.clone());
        assert_eq!(
            run_with(&f, vec![lender], vec![profile], 0).map(|_| ()),
            Err(RuntimeError::InvalidConfig)
        );
    };
    refuse(Conduct {
        good: Some(GoodConduct {
            who: gate(Some(1), None),
            off_ppm: 0,
        }),
        ..none
    });
    refuse(Conduct {
        escape: Some(Escape {
            tried: Some(0),
            ..tried.escape.unwrap()
        }),
        ..none
    });
    // An escape costs the flat time or a trial, never both.
    refuse(Conduct {
        escape: Some(Escape {
            added_ticks: 2,
            ..tried.escape.unwrap()
        }),
        ..none
    });
}

/// Custody for life: the court tries the unpaid debt as it does for a
/// prosecution, and the one found guilty is never released. Only a table
/// whose court is ruled by one office or one leader may declare it.
#[test]
fn a_court_ruled_by_one_holds_a_debtor_for_life() {
    let f = fixture();
    let court = court_of(&f);
    let mut profile = civil(&f);
    profile.steps[0].kind = RecoveryKind::LifeCustody;
    let acts = |runtime: &Runtime, act: &str| {
        listed(runtime, "prosecuted")
            .into_iter()
            .filter(|entry| entry["act"] == act)
            .collect::<Vec<_>>()
    };
    let detained_now = |runtime: &Runtime| {
        runtime
            .world()
            .people()
            .values()
            .filter(|person| {
                matches!(
                    person.legal_status,
                    fde_core::people::LegalStatus::Detained { .. }
                )
            })
            .count()
    };
    // A term ends; the same table with a term releases everybody it held.
    let term = lending(&f, Some(prosecuting(&f, 6)), 80);
    assert!(!acts(&term, "released").is_empty());
    let bank = |f: &Fixture, profile: &RecoveryProfile| {
        let mut lender = lender(f, 1_000_000, 0);
        lender.loan = q(12_000);
        lender.recovery = Some(profile.id.clone());
        vec![lender]
    };
    // The faction disregards everybody.
    let all = |faction| Disregard {
        faction,
        of: vec![],
    };
    let declared = vec![all(court)];
    let life = run_declaring(
        &f,
        bank(&f, &profile),
        vec![profile.clone()],
        declared.clone(),
        80,
    )
    .unwrap();
    let held = acts(&life, "detained");
    assert!(!held.is_empty(), "nobody was held");
    assert!(acts(&life, "released").is_empty());
    assert!(acts(&life, "closed").is_empty());
    assert_eq!(detained_now(&life), held.len());
    assert!(life.world().offences().is_empty(), "a court ordered it");

    let refuse = |f: &Fixture, profile: RecoveryProfile, disregard: &[Disregard]| {
        assert_eq!(
            run_declaring(f, bank(f, &profile), vec![profile], disregard.to_vec(), 0).map(|_| ()),
            Err(RuntimeError::InvalidConfig)
        );
    };
    // Rule by one office is not enough: the faction must also declare that
    // it has no regard for the human condition.
    refuse(&f, profile.clone(), &[]);
    // Only a faction of the world declares it, and once.
    refuse(&f, profile.clone(), &[all(OrganizationId(9_999))]);
    refuse(&f, profile.clone(), &[all(court), all(court)]);
    // The declaration reads back, and is not written while nobody declares.
    let saved = serde_json::to_value(life.config().regime.as_ref().unwrap()).unwrap();
    assert_eq!(saved["disregard"], json!([{"faction": court}]));
    let plain = lending(&f, Some(prosecuting(&f, 6)), 0);
    let saved = serde_json::to_value(plain.config().regime.as_ref().unwrap()).unwrap();
    assert!(saved.get("disregard").is_none());
    // Not together with a term of custody for the same debt.
    let mut both = profile.clone();
    both.steps.push(RecoveryStep {
        after_ticks: 12,
        kind: RecoveryKind::Prosecute { term_ticks: 6 },
    });
    refuse(&f, both, &declared);
    // A court that decides by council does not hold for life.
    let mut raw = serde_json::to_value(&f.scenario.world).unwrap();
    let governance = &mut raw["institutions"]["organizations"][court.0.to_string()]["governance"];
    assert_eq!(governance["policy"], "hierarchical");
    *governance = json!({"policy": "council", "quorum": 1, "majority": 1});
    let mut council = Fixture {
        scenario: f.scenario.clone(),
        market: f.market,
        court: f.court,
    };
    council.scenario.world = serde_json::from_value(raw).unwrap();
    refuse(&council, profile.clone(), &declared);
    // The same table with a term is sound there.
    lending(&council, Some(prosecuting(&council, 6)), 0);
}

/// A faction's disregard is its own and may be for some people only: its
/// court holds those for life and everybody else for the declared term.
#[test]
fn a_court_holds_for_life_only_the_people_its_faction_disregards() {
    let f = fixture();
    let court = court_of(&f);
    let acts = |runtime: &Runtime, act: &str| -> Vec<u64> {
        listed(runtime, "prosecuted")
            .into_iter()
            .filter(|entry| entry["act"] == act)
            .map(|entry| entry["debtor"].as_u64().unwrap())
            .collect()
    };
    let bank = |profile: &RecoveryProfile| {
        let mut lender = lender(&f, 1_000_000, 0);
        lender.loan = q(12_000);
        lender.recovery = Some(profile.id.clone());
        vec![lender]
    };
    // Who a term alone would hold.
    let term = lending(&f, Some(prosecuting(&f, 6)), 80);
    let tried = acts(&term, "detained");
    assert!(tried.len() > 1, "{tried:?}");
    let marked = tried[0];
    let mut profile = civil(&f);
    profile.steps = vec![
        RecoveryStep {
            after_ticks: 4,
            kind: RecoveryKind::LifeCustody,
        },
        RecoveryStep {
            after_ticks: 5,
            kind: RecoveryKind::Prosecute { term_ticks: 6 },
        },
    ];
    let of = |of: Vec<Relation>| vec![Disregard { faction: court, of }];
    let only = of(vec![Relation::Person {
        person: PersonId(marked),
    }]);
    let run = run_declaring(&f, bank(&profile), vec![profile.clone()], only.clone(), 80).unwrap();
    let held = acts(&run, "detained");
    assert!(held.contains(&marked), "{held:?}");
    assert!(held.iter().any(|debtor| *debtor != marked), "{held:?}");
    // Everybody else serves the term and goes; the one disregarded stays.
    let released = acts(&run, "released");
    assert!(!released.is_empty());
    assert!(!released.contains(&marked), "{released:?}");
    assert!(!acts(&run, "closed").contains(&marked));
    let detained = |person: u64| {
        matches!(
            run.world().people()[&PersonId(person)].legal_status,
            LegalStatus::Detained { .. }
        )
    };
    assert!(detained(marked));
    for debtor in &released {
        assert!(!detained(*debtor), "{debtor}");
    }
    assert!(run.world().offences().is_empty(), "a court ordered it");
    // It reads back with whom it is for.
    let saved = serde_json::to_value(run.config().regime.as_ref().unwrap()).unwrap();
    assert_eq!(
        saved["disregard"],
        json!([{"faction": court, "of": [{"kind": "person", "person": marked}]}])
    );
    // A term beside custody for life is dead where the faction disregards
    // everybody, and whom it is for is a short list.
    let refuse = |disregard: Vec<Disregard>| {
        assert_eq!(
            run_declaring(&f, bank(&profile), vec![profile.clone()], disregard, 0).map(|_| ()),
            Err(RuntimeError::InvalidConfig)
        );
    };
    refuse(of(vec![]));
    refuse(of(vec![Relation::Unaffiliated; 17]));
}

/// Somebody the court's faction has no regard for cannot volunteer for
/// servitude, but the court sentences them to work like anybody else while
/// the step of custody for life is still ahead; once it is reached they are
/// held for life and not put to work. Nothing is taken from somebody held
/// for life: the debt stays open and no garnishing runs.
#[test]
fn the_disregarded_are_sentenced_to_work_but_not_offered_it_and_life_stops_the_garnishing() {
    let (f, police) = policed(&fixture());
    let court = court_of(&f);
    let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
    let garnish = RecoveryKind::Garnish {
        share_ppm: 100_000,
        protected: q(500),
    };
    let work = RecoveryKind::Servitude {
        employer: f.market,
        term_ticks: 12,
        protected: q(500),
    };
    let mut table = civil(&f);
    table.executor = police;
    table.indenture = Some(Indenture {
        employer: f.market,
        term_ticks: 12,
        share_ppm: 500_000,
        places: 8,
        keeps: q(0),
    });
    table.steps = vec![
        step(4, garnish),
        step(8, work),
        step(16, RecoveryKind::LifeCustody),
    ];
    let bank = |profile: &RecoveryProfile| {
        let mut lender = lender(&f, 1_000_000, 0);
        lender.loan = q(12_000);
        lender.recovery = Some(profile.id.clone());
        vec![lender]
    };
    let debtors = |runtime: &Runtime, name: &str| -> Vec<u64> {
        listed(runtime, name)
            .into_iter()
            .map(|entry| entry["debtor"].as_u64().unwrap())
            .collect()
    };
    let of = |person: u64| {
        vec![Disregard {
            faction: court,
            of: vec![Relation::Person {
                person: PersonId(person),
            }],
        }]
    };
    // Whoever volunteers first while the court has regard for everybody
    // but one who never borrows.
    let plain = run_declaring(&f, bank(&table), vec![table.clone()], of(9_999), 60).unwrap();
    let volunteers = debtors(&plain, "indentured");
    assert!(volunteers.len() > 1, "{volunteers:?}");
    let marked = volunteers[0];
    let run = run_declaring(&f, bank(&table), vec![table.clone()], of(marked), 60).unwrap();
    let (offered, sentenced) = (debtors(&run, "indentured"), debtors(&run, "sentenced"));
    assert!(!offered.contains(&marked), "{offered:?}");
    assert!(!offered.is_empty(), "nobody else volunteered");
    assert!(sentenced.contains(&marked), "{sentenced:?}");
    assert!(
        listed(&run, "prosecuted")
            .iter()
            .all(|entry| entry["debtor"] != marked),
        "sentenced to work before the step of custody for life"
    );
    let loaded = Runtime::load_json(&run.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), run.state_hash().unwrap());

    // The step of custody for life first: tried and held, never put to work,
    // and from the day they are held nothing more is taken from them.
    let mut life_first = table.clone();
    life_first.steps = vec![
        step(4, garnish),
        step(8, RecoveryKind::LifeCustody),
        step(16, work),
    ];
    let run = run_declaring(
        &f,
        bank(&life_first),
        vec![life_first.clone()],
        of(marked),
        80,
    )
    .unwrap();
    assert!(!debtors(&run, "sentenced").contains(&marked));
    assert!(!debtors(&run, "indentured").contains(&marked));
    let held = listed(&run, "prosecuted")
        .into_iter()
        .find(|entry| entry["debtor"] == marked && entry["act"] == "detained")
        .expect("held for life");
    let since = held["tick"].as_u64().unwrap();
    assert!(since + 16 <= 80, "held too late to tell: {since}");
    assert!(matches!(
        run.world().people()[&PersonId(marked)].legal_status,
        LegalStatus::Detained { .. }
    ));
    let taken: Vec<u64> = listed(&run, "garnished")
        .into_iter()
        .filter(|entry| entry["debtor"] == marked)
        .map(|entry| entry["tick"].as_u64().unwrap())
        .collect();
    assert!(!taken.is_empty(), "nothing was ever taken from them");
    assert!(taken.iter().all(|tick| *tick <= since), "{taken:?} {since}");
    // The debt is still open.
    let debt = run
        .world()
        .obligations()
        .iter()
        .find(|debt| debt.id.0 == held["obligation"].as_u64().unwrap())
        .unwrap();
    assert!(matches!(
        debt.status,
        ObligationStatus::Open | ObligationStatus::Defaulted
    ));
}

/// A faction may declare no regard for whoever has escaped custody as often
/// as a table allowed: tried for a later debt, they are held for life while
/// everybody else serves the term.
#[test]
fn whoever_used_up_their_escapes_is_held_for_life_where_the_faction_says() {
    let f = fixture();
    let mut raw = serde_json::to_value(&f.scenario.world).unwrap();
    for (id, person) in raw["people"].as_object_mut().unwrap() {
        let unruly = id.parse::<u64>().unwrap() % 2 == 0;
        person["traits"]["discipline"] = json!(if unruly { -50 } else { 50 });
    }
    let mut f = f;
    f.scenario.world = serde_json::from_value(raw).unwrap();
    let court = court_of(&f);
    let mut profile = civil(&f);
    profile.steps = vec![
        RecoveryStep {
            after_ticks: 4,
            kind: RecoveryKind::LifeCustody,
        },
        RecoveryStep {
            after_ticks: 5,
            kind: RecoveryKind::Prosecute { term_ticks: 6 },
        },
    ];
    profile.conduct = Some(Conduct {
        resistance: None,
        misconduct: None,
        escape: Some(Escape {
            who: LeaderGate {
                leader_trait: LeaderTrait::Discipline,
                at_least: None,
                at_most: Some(-1),
            },
            after_ticks: 2,
            added_ticks: 2,
            at_most: 1,
            recaptured_after: Some(2),
            tried: None,
        }),
        good: None,
        reckoning: None,
    });
    let lenders = || {
        let mut lender = lender(&f, 1_000_000, 0);
        lender.loan = q(12_000);
        lender.recovery = Some(profile.id.clone());
        vec![lender]
    };
    let declared = vec![Disregard {
        faction: court,
        of: vec![Relation::Escaper],
    }];
    let mut run =
        run_declaring(&f, lenders(), vec![profile.clone()], declared.clone(), 60).unwrap();
    // Every first custody is over; the lender now lends a second time.
    let mut config = run.config().regime.clone().unwrap();
    config.lenders[0].max_open = 2;
    let change = Command::new(
        "again",
        &run,
        CommandPayload::SetRegime {
            revision: 1,
            config,
        },
    );
    run.enqueue(change).unwrap();
    run.step_n(80).unwrap();
    let acts = |act: &str| -> Vec<(u64, u64)> {
        listed(&run, "prosecuted")
            .into_iter()
            .filter(|entry| entry["act"] == act)
            .map(|entry| {
                (
                    entry["debtor"].as_u64().unwrap(),
                    entry["obligation"].as_u64().unwrap(),
                )
            })
            .collect()
    };
    let escaped: Vec<u64> = acts("escaped").into_iter().map(|(who, _)| who).collect();
    assert!(!escaped.is_empty(), "nobody escaped");
    assert!(escaped.iter().all(|who| who % 2 == 0), "{escaped:?}");
    for who in &escaped {
        assert!(run.escapers().contains(&PersonId(*who)), "{who}");
    }
    assert_eq!(run.escapers().len(), {
        let mut all = escaped.clone();
        all.sort_unstable();
        all.dedup();
        all.len()
    });
    // Each debtor's later debt, where it was tried to a custody.
    let (held, released) = (acts("detained"), acts("released"));
    let (mut for_life, mut for_a_term) = (0, 0);
    for who in held
        .iter()
        .map(|(who, _)| *who)
        .collect::<std::collections::BTreeSet<_>>()
    {
        let debts: Vec<u64> = held
            .iter()
            .filter(|(debtor, _)| *debtor == who)
            .map(|(_, debt)| *debt)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        if debts.len() < 2 {
            continue;
        }
        let later = *debts.last().unwrap();
        let out = released.contains(&(who, later));
        if escaped.contains(&who) {
            for_life += 1;
            assert!(!out, "an escaper was released from the later debt: {who}");
            assert!(matches!(
                run.world().people()[&PersonId(who)].legal_status,
                LegalStatus::Detained { .. }
            ));
        } else {
            for_a_term += 1;
            assert!(out, "{who} was not released from the later debt");
        }
        // The first custody was for the term either way.
        assert!(released.contains(&(who, debts[0])), "{who}");
    }
    assert!(for_life > 0 && for_a_term > 0, "{for_life} {for_a_term}");
    let loaded = Runtime::load_json(&run.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), run.state_hash().unwrap());
    assert_eq!(loaded.escapers(), run.escapers());
    let saved = serde_json::to_value(run.config().regime.as_ref().unwrap()).unwrap();
    assert_eq!(
        saved["disregard"],
        json!([{"faction": court, "of": [{"kind": "escaper"}]}])
    );
    // It is a relation to a court only: no executor refuses by it.
    let mut refusing = profile.clone();
    refusing.refusals = vec![Refusal {
        executor: refusing.executor,
        orders: vec![],
        against: vec![Relation::Escaper],
    }];
    let mut lender = lender(&f, 1_000_000, 0);
    lender.recovery = Some(refusing.id.clone());
    assert_eq!(
        run_declaring(&f, vec![lender], vec![refusing], declared, 0).map(|_| ()),
        Err(RuntimeError::InvalidConfig)
    );
}

/// The court for takings by force tries an escape from a sentence of its
/// own as the debt court does: a case of its own once they are back, served
/// after the first custody, counted against the same limit.
#[test]
fn the_offences_court_tries_an_escape_from_its_own_sentence() {
    use std::collections::BTreeMap;
    let f = fixture();
    let civil = civil(&f);
    let rule = OffenceRule {
        court: civil.issuer,
        executor: civil.executor,
        jurisdiction: civil.jurisdiction.clone(),
        term_ticks: 12,
        restitution: None,
        conduct: Some(Conduct {
            resistance: None,
            misconduct: None,
            escape: Some(Escape {
                who: LeaderGate {
                    leader_trait: LeaderTrait::Discipline,
                    at_least: Some(-100),
                    at_most: None,
                },
                after_ticks: 4,
                added_ticks: 0,
                at_most: 1,
                recaptured_after: Some(4),
                tried: Some(8),
            }),
            good: None,
            reckoning: None,
        }),
    };
    let runtime = run_shark(&f, Some(rule), 120);
    let mut cases = BTreeMap::<String, BTreeMap<String, Vec<u64>>>::new();
    for act in runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_offences")
        .flat_map(|event| {
            event.inputs["prosecuted"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
    {
        cases
            .entry(act["case"].as_str().unwrap().into())
            .or_default()
            .entry(act["act"].as_str().unwrap().into())
            .or_default()
            .push(act["tick"].as_u64().unwrap());
    }
    let first = format!("offence:{}", runtime.world().offences()[0].sequence);
    let at = |case: &str, act: &str| -> Vec<u64> {
        cases
            .get(case)
            .and_then(|acts| acts.get(act))
            .cloned()
            .unwrap_or_default()
    };
    let (gone, back) = (at(&first, "escaped"), at(&first, "recaptured"));
    assert_eq!((gone.len(), back.len()), (1, 1), "{cases:?}");
    let out = at(&first, "released");
    assert_eq!(out.len(), 1, "{cases:?}");
    let trial = format!("escape:{first}:1");
    assert!(
        cases.contains_key(&trial),
        "the escape was not tried: {cases:?}"
    );
    assert!(at(&trial, "opened")[0] >= back[0], "{cases:?}");
    assert_eq!(at(&trial, "convicted").len(), 1, "{cases:?}");
    let again = at(&trial, "detained");
    assert_eq!(again.len(), 1, "{cases:?}");
    assert!(again[0] >= out[0], "{cases:?}");
    let free = at(&trial, "released");
    assert_eq!(free.len(), 1, "{cases:?}");
    assert!(
        (again[0] + 8..again[0] + 12).contains(&free[0]),
        "{cases:?}"
    );
    // The limit is for the whole sentence: no escape from the second custody.
    assert!(at(&trial, "escaped").is_empty(), "{cases:?}");
    let case = &runtime.world().justice().cases[&trial];
    assert_eq!(case.allegation, "escape_from_custody");
    assert_eq!(case.subject, runtime.world().offences()[0].hand);
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// Where a table declares a reckoning, a prisoner outside the bounds of
/// character still tries when the chance they perceive is enough for them:
/// the chance grows with how many are held for each guard, what they need
/// grows with the punishment for being caught and with their own aversion to
/// risk, and past a declared number per guard everybody held gets out at
/// once.
#[test]
fn prisoners_weigh_their_chance_by_the_numbers_held_the_punishment_and_their_own_risk() {
    use std::collections::BTreeMap;
    let f = fixture();
    // Nobody is unruly; every other person is bold, the rest are cautious.
    let mut raw = serde_json::to_value(&f.scenario.world).unwrap();
    for (id, person) in raw["people"].as_object_mut().unwrap() {
        let bold = id.parse::<u64>().unwrap() % 2 == 0;
        person["traits"]["discipline"] = json!(0);
        person["traits"]["risk_aversion"] = json!(if bold { -100 } else { 100 });
    }
    let mut f = f;
    f.scenario.world = serde_json::from_value(raw).unwrap();
    let nobody = LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least: None,
        at_most: Some(-100),
    };
    let escape = Escape {
        who: nobody,
        after_ticks: 2,
        added_ticks: 2,
        at_most: 1,
        recaptured_after: Some(4),
        tried: None,
    };
    let flat = Reckoning {
        per_guard: 1,
        base_chance: 50,
        chance_per_step: 0,
        dare_at: 50,
        per_punishment_tick: 0,
        caution: 30,
        breakout_at: None,
        failed_ticks: 0,
        violence: None,
    };
    type Acts = BTreeMap<String, Vec<u64>>;
    let run_for = |conduct: Conduct, ticks: u32| -> BTreeMap<u64, Acts> {
        let mut profile = prosecuting(&f, 8);
        profile.conduct = Some(conduct);
        let runtime = lending(&f, Some(profile), ticks);
        let mut debtors = BTreeMap::<u64, Acts>::new();
        for entry in listed(&runtime, "prosecuted") {
            debtors
                .entry(entry["debtor"].as_u64().unwrap())
                .or_default()
                .entry(entry["act"].as_str().unwrap().into())
                .or_default()
                .push(entry["tick"].as_u64().unwrap());
        }
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        debtors
    };
    let run = |conduct: Conduct| run_for(conduct, 80);
    let with = |reckoning: Option<Reckoning>, escape: Escape| Conduct {
        resistance: None,
        misconduct: None,
        escape: Some(escape),
        good: None,
        reckoning,
    };
    let escaped = |debtors: &BTreeMap<u64, Acts>| -> Vec<u64> {
        debtors
            .iter()
            .filter(|(_, acts)| acts.contains_key("escaped"))
            .map(|(debtor, _)| *debtor)
            .collect()
    };
    let held = |debtors: &BTreeMap<u64, Acts>| -> Vec<u64> {
        debtors
            .iter()
            .filter(|(_, acts)| {
                acts.get("detained")
                    .is_some_and(|ticks| ticks.iter().any(|tick| *tick <= 56))
            })
            .map(|(debtor, _)| *debtor)
            .collect()
    };

    // Character alone: nobody is within the bounds, nobody escapes.
    let plain = run(with(None, escape));
    assert!(held(&plain).len() > 2, "{plain:?}");
    assert!(held(&plain).iter().any(|debtor| debtor % 2 == 0));
    assert!(held(&plain).iter().any(|debtor| debtor % 2 != 0));
    assert_eq!(escaped(&plain), Vec::<u64>::new());

    // An even chance: enough for the bold to try, not for the cautious.
    // Whether an attempt succeeds is a draw from the seed at that chance,
    // and a failed one makes the custody longer.
    let tried = |debtors: &BTreeMap<u64, Acts>, act: &str| -> Vec<u64> {
        debtors
            .iter()
            .filter(|(_, acts)| acts.contains_key(act))
            .map(|(debtor, _)| *debtor)
            .collect()
    };
    let costly_failure = Reckoning {
        failed_ticks: 5,
        ..flat
    };
    let even = run_for(with(Some(costly_failure), escape), 100);
    let (out, failed) = (escaped(&even), tried(&even, "escape_failed"));
    assert!(!out.is_empty(), "nobody got away: {even:?}");
    assert!(!failed.is_empty(), "no attempt failed: {even:?}");
    assert!(out.iter().chain(&failed).all(|debtor| debtor % 2 == 0));
    for debtor in held(&even).iter().filter(|debtor| *debtor % 2 == 0) {
        assert!(
            out.contains(debtor) || failed.contains(debtor),
            "{debtor} did not dare"
        );
    }
    // One attempt for the one escape the table allows, and whoever failed
    // is held at least 5 ticks longer than somebody who never tried.
    let stay = |acts: &Acts| match (acts.get("detained"), acts.get("released")) {
        (Some(taken), Some(let_go)) => Some(let_go[0] - taken[0]),
        _ => None,
    };
    let quiet = even
        .values()
        .filter(|acts| !acts.contains_key("escaped") && !acts.contains_key("escape_failed"))
        .find_map(stay)
        .expect("somebody who never tried was let go");
    let mut measured = 0;
    for debtor in &failed {
        let acts = &even[debtor];
        assert_eq!(acts["escape_failed"].len(), 1, "{acts:?}");
        assert!(!acts.contains_key("escaped"), "{acts:?}");
        if let Some(stay) = stay(acts) {
            assert!(stay >= quiet + 5, "{stay} against {quiet}: {acts:?}");
            measured += 1;
        }
    }
    assert!(
        measured > 0,
        "nobody who failed was let go in time: {:?}",
        failed
            .iter()
            .map(|debtor| &even[debtor])
            .collect::<Vec<_>>()
    );
    // The same seed draws the same.
    assert_eq!(run_for(with(Some(costly_failure), escape), 100), even);

    // A punishment that weighs enough keeps the bold in too.
    let costly = Reckoning {
        per_punishment_tick: 20,
        ..flat
    };
    assert_eq!(escaped(&run(with(Some(costly), escape))), Vec::<u64>::new());

    // The chance comes from the numbers: with a guard enough for a
    // thousand it is none; with one prisoner a guard's worth it is certain
    // and the cautious go too.
    let by_numbers = |per_guard| Reckoning {
        per_guard,
        base_chance: 0,
        chance_per_step: 100,
        ..flat
    };
    assert_eq!(
        escaped(&run(with(Some(by_numbers(1_000)), escape))),
        Vec::<u64>::new()
    );
    let crowded = run(with(Some(by_numbers(1)), escape));
    assert!(
        escaped(&crowded).iter().any(|debtor| debtor % 2 != 0),
        "{crowded:?}"
    );

    // Past the declared number per guard everybody held gets out at once,
    // long before anybody would on their own.
    let patient = Escape {
        after_ticks: 1_000,
        ..escape
    };
    let breakout = Reckoning {
        base_chance: 0,
        breakout_at: Some(1),
        ..flat
    };
    let broke = run(with(Some(breakout), patient));
    for debtor in held(&broke) {
        assert_eq!(broke[&debtor]["escaped"].len(), 1, "{debtor}: {broke:?}");
    }
    assert!(escaped(&broke).iter().any(|debtor| debtor % 2 != 0));
    assert_eq!(escaped(&run(with(None, patient))), Vec::<u64>::new());

    // Resisting being taken is weighed the same way.
    let resisting = Conduct {
        resistance: Some(Resistance {
            who: nobody,
            delay_ticks: 4,
            added_ticks: 0,
        }),
        misconduct: None,
        escape: None,
        good: None,
        reckoning: Some(Reckoning {
            base_chance: 100,
            ..flat
        }),
    };
    let resisted = run(resisting);
    assert!(
        resisted.values().any(|acts| acts.contains_key("resisted")),
        "{resisted:?}"
    );
    assert!(
        run(Conduct {
            reckoning: None,
            ..resisting
        })
        .values()
        .all(|acts| !acts.contains_key("resisted"))
    );

    // The table reads back, and its numbers are bounded.
    let mut profile = prosecuting(&f, 8);
    profile.conduct = Some(with(Some(breakout), escape));
    assert_eq!(
        serde_json::to_value(&profile).unwrap()["conduct"]["reckoning"],
        json!({
            "per_guard": 1,
            "base_chance": 0,
            "chance_per_step": 0,
            "dare_at": 50,
            "per_punishment_tick": 0,
            "caution": 30,
            "breakout_at": 1,
        })
    );
    let refuse = |conduct: Conduct| {
        let mut profile = prosecuting(&f, 8);
        profile.conduct = Some(conduct);
        let mut lender = lender(&f, 1_000_000, 0);
        lender.recovery = Some(profile.id.clone());
        assert_eq!(
            run_with(&f, vec![lender], vec![profile], 0).map(|_| ()),
            Err(RuntimeError::InvalidConfig)
        );
    };
    refuse(with(
        Some(Reckoning {
            per_guard: 0,
            ..flat
        }),
        escape,
    ));
    refuse(with(
        Some(Reckoning {
            base_chance: 101,
            ..flat
        }),
        escape,
    ));
    refuse(with(
        Some(Reckoning {
            breakout_at: Some(0),
            ..flat
        }),
        escape,
    ));
    refuse(with(
        Some(Reckoning {
            failed_ticks: 1_000_001,
            ..flat
        }),
        escape,
    ));
    // A reckoning needs something to reckon about.
    refuse(Conduct {
        resistance: None,
        misconduct: None,
        escape: None,
        good: None,
        reckoning: Some(flat),
    });
}

/// Somebody the court's faction has no regard for, sentenced to work before
/// the step of custody for life, who walks out of it: brought back and
/// found guilty of the flight, they are held for life where the table has
/// that step. Anybody else is held for the flight's term and let go.
#[test]
fn a_disregarded_servant_who_fled_is_held_for_life_when_brought_back() {
    let (f, police) = policed(&fixture());
    // Everybody is unruly: every sentenced servant walks out.
    let mut raw = serde_json::to_value(&f.scenario.world).unwrap();
    for (_, person) in raw["people"].as_object_mut().unwrap() {
        person["traits"]["discipline"] = json!(-50);
    }
    let mut f = f;
    f.scenario.world = serde_json::from_value(raw).unwrap();
    let court = court_of(&f);
    let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
    let mut table = civil(&f);
    table.executor = police;
    table.steps = vec![
        step(
            4,
            RecoveryKind::Servitude {
                employer: f.market,
                term_ticks: 60,
                protected: q(500),
            },
        ),
        step(40, RecoveryKind::LifeCustody),
    ];
    table.flight = Some(Flight {
        servant_trait: LeaderTrait::Discipline,
        at_least: None,
        at_most: Some(-1),
        after_ticks: 4,
    });
    table.pursuit = Some(Pursuit {
        after_ticks: 4,
        custody_ticks: Some(6),
    });
    let bank = |profile: &RecoveryProfile| {
        let mut lender = lender(&f, 1_000_000, 0);
        lender.recovery = Some(profile.id.clone());
        vec![lender]
    };
    let of = |person: u64| {
        vec![Disregard {
            faction: court,
            of: vec![Relation::Person {
                person: PersonId(person),
            }],
        }]
    };
    let acts = |runtime: &Runtime, debtor: u64, act: &str| -> Vec<u64> {
        listed(runtime, "flight")
            .into_iter()
            .filter(|entry| entry["debtor"] == debtor && entry["act"] == act)
            .map(|entry| entry["tick"].as_u64().unwrap())
            .collect()
    };
    // With regard for everybody who borrows, each fugitive is held and let go.
    let plain = run_declaring(&f, bank(&table), vec![table.clone()], of(9_999), 120).unwrap();
    let held: Vec<u64> = listed(&plain, "flight")
        .into_iter()
        .filter(|entry| entry["act"] == "detained" && entry["tick"].as_u64().unwrap() <= 90)
        .map(|entry| entry["debtor"].as_u64().unwrap())
        .collect();
    let marked = held[0];
    let other = *held
        .iter()
        .find(|debtor| **debtor != marked)
        .expect("a second fugitive was held");
    assert!(!acts(&plain, marked, "released").is_empty());

    let run = run_declaring(&f, bank(&table), vec![table.clone()], of(marked), 120).unwrap();
    assert!(!acts(&run, marked, "detained").is_empty(), "never held");
    assert!(acts(&run, marked, "released").is_empty(), "let go");
    assert!(matches!(
        run.world().people()[&PersonId(marked)].legal_status,
        LegalStatus::Detained { .. }
    ));
    // Nothing is taken from them once held, and the debt is still open.
    let since = acts(&run, marked, "detained")[0];
    assert!(
        listed(&run, "served")
            .iter()
            .all(|entry| entry["debtor"] != marked || entry["tick"].as_u64().unwrap() <= since)
    );
    assert!(run.world().obligations().iter().any(|debt| {
        debt.servitude.is_some()
            && matches!(
                debt.status,
                ObligationStatus::Open | ObligationStatus::Defaulted
            )
            && run.world().economy().accounts[&debt.terms.debtor].owner
                == AccountOwner::Person(PersonId(marked))
    }));
    // Anybody else is let go as before.
    assert!(
        !acts(&run, other, "released").is_empty(),
        "{other}: {:?} / before: {:?}",
        listed(&run, "flight")
            .iter()
            .filter(|entry| entry["debtor"] == other)
            .map(|entry| format!("{}@{}:{}", entry["act"], entry["tick"], entry["case"]))
            .collect::<Vec<_>>(),
        listed(&plain, "flight")
            .iter()
            .filter(|entry| entry["debtor"] == other)
            .map(|entry| format!("{}@{}:{}", entry["act"], entry["tick"], entry["case"]))
            .collect::<Vec<_>>()
    );
    let loaded = Runtime::load_json(&run.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), run.state_hash().unwrap());

    // Without the step of custody for life the disregarded are let go too.
    let mut mild = table.clone();
    mild.steps.pop();
    let run = run_declaring(&f, bank(&mild), vec![mild.clone()], of(marked), 120).unwrap();
    assert!(!acts(&run, marked, "released").is_empty());
}

/// What a breakout does to the guards is the table's to declare. Most only
/// run; a crowd big enough for each guard injures or kills them, and whoever
/// has a grudge against a guard settles it whatever the numbers. Each attack
/// is on the world's record, and an injured guard guards nobody.
#[test]
fn a_breakout_may_hurt_or_kill_the_guards_and_grudges_are_settled() {
    use fde_core::people::LifeState;
    use fde_core::world::AssaultHarm;
    let f = fixture();
    let court = court_of(&f);
    let nobody = LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least: None,
        at_most: Some(-100),
    };
    let escape = Escape {
        who: nobody,
        after_ticks: 1_000,
        added_ticks: 2,
        at_most: 1,
        recaptured_after: Some(4),
        tried: None,
    };
    let breakout = |violence: Option<Violence>| Reckoning {
        per_guard: 1,
        base_chance: 0,
        chance_per_step: 0,
        dare_at: 50,
        per_punishment_tick: 0,
        caution: 0,
        breakout_at: Some(1),
        failed_ticks: 0,
        violence,
    };
    let harm = Violence {
        severity: 35,
        heal_ticks: 6,
        injure_at: None,
        kill_at: None,
        grudge: None,
    };
    let conduct = |reckoning: Reckoning| Conduct {
        resistance: None,
        misconduct: None,
        escape: Some(escape),
        good: None,
        reckoning: Some(reckoning),
    };
    let run = |f: &Fixture, violence: Option<Violence>| {
        let mut profile = prosecuting(f, 8);
        profile.conduct = Some(conduct(breakout(violence)));
        lending(f, Some(profile), 60)
    };
    let acts = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        listed(runtime, "prosecuted")
            .into_iter()
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let guards: Vec<PersonId> = f.scenario.world.institutions().organizations[&court]
        .members
        .iter()
        .map(|row| row.person)
        .collect();
    assert!(!guards.is_empty());

    // Nothing declared: they run and no guard is touched.
    let quiet = run(&f, None);
    assert!(!acts(&quiet, "escaped").is_empty(), "nobody broke out");
    assert!(quiet.world().assaults().is_empty());

    // A crowd of one for each guard injures every guard; the record names
    // who did it, and nobody fit is attacked twice while unfit.
    let hurt = run(
        &f,
        Some(Violence {
            injure_at: Some(1),
            ..harm
        }),
    );
    let injured = acts(&hurt, "guard_injured");
    assert!(!injured.is_empty(), "no guard was hurt");
    let escapers: Vec<u64> = acts(&hurt, "escaped")
        .iter()
        .map(|entry| entry["debtor"].as_u64().unwrap())
        .collect();
    for entry in &injured {
        assert!(guards.contains(&PersonId(entry["guard"].as_u64().unwrap())));
        assert!(escapers.contains(&entry["by"].as_u64().unwrap()), "{entry}");
        assert_eq!(entry["severity"], 35);
    }
    assert_eq!(hurt.world().assaults().len(), injured.len());
    let mut unfit = std::collections::BTreeMap::<PersonId, u64>::new();
    for receipt in hurt.world().assaults() {
        assert!(guards.contains(&receipt.input.victim));
        assert_eq!(
            receipt.input.harm,
            AssaultHarm::Injure {
                severity: 35,
                heal_ticks: 6
            }
        );
        let at = receipt.tick.get();
        if let Some(until) = unfit.insert(receipt.input.victim, at + 6) {
            assert!(at >= until, "attacked again at {at}, unfit until {until}");
        }
    }
    assert!(acts(&hurt, "guard_killed").is_empty());
    let loaded = Runtime::load_json(&hurt.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), hurt.state_hash().unwrap());

    // A crowd big enough to kill: the guards are dead.
    let deadly = run(
        &f,
        Some(Violence {
            injure_at: Some(1),
            kill_at: Some(1),
            ..harm
        }),
    );
    let killed = acts(&deadly, "guard_killed");
    assert!(!killed.is_empty(), "no guard was killed");
    for entry in &killed {
        let guard = PersonId(entry["guard"].as_u64().unwrap());
        assert!(matches!(
            deadly.world().people()[&guard].life,
            LifeState::Dead { .. }
        ));
    }
    assert!(
        deadly
            .world()
            .assaults()
            .iter()
            .all(|receipt| receipt.input.harm == AssaultHarm::Kill)
    );

    // No crowd rule, only grudges: nobody has one, so nobody is touched.
    let grudge = Violence {
        grudge: Some(GrudgeHarm::Injure),
        ..harm
    };
    let calm = run(&f, Some(grudge));
    let out: Vec<PersonId> = acts(&calm, "escaped")
        .iter()
        .map(|entry| PersonId(entry["debtor"].as_u64().unwrap()))
        .collect();
    assert!(!out.is_empty());
    assert!(calm.world().assaults().is_empty());
    // The court's organization is hostile to the one somebody held belongs
    // to: its members settle it, the others only run.
    let membership = |person: &PersonId| {
        f.scenario.world.people()[person]
            .relations
            .membership
            .filter(|organization| *organization != court)
    };
    let (marked, theirs) = out
        .iter()
        .find_map(|person| membership(person).map(|theirs| (*person, theirs)))
        .unwrap_or_else(|| panic!("nobody who broke out belongs anywhere: {out:?}"));
    let mut raw = serde_json::to_value(&f.scenario.world).unwrap();
    raw["institutions"]["organizations"][court.0.to_string()]["relations"] = json!([{
        "target": theirs.0, "trust": 0, "hostility": 80, "dependence": 0, "legal_cooperation": 0,
    }]);
    let mut feud = Fixture {
        scenario: f.scenario.clone(),
        market: f.market,
        court: f.court,
    };
    feud.scenario.world = serde_json::from_value(raw).unwrap();
    let settled = run(&feud, Some(grudge));
    let injured = acts(&settled, "guard_injured");
    assert!(!injured.is_empty(), "the grudge was not settled");
    let of_theirs = |person: u64| {
        settled.world().people()[&PersonId(person)]
            .relations
            .membership
            == Some(theirs)
    };
    assert!(
        injured
            .iter()
            .all(|entry| of_theirs(entry["by"].as_u64().unwrap())),
        "{injured:?}"
    );
    assert!(of_theirs(marked.0));
    assert!(
        acts(&settled, "escaped")
            .iter()
            .any(|entry| !of_theirs(entry["debtor"].as_u64().unwrap())),
        "nobody without a grudge broke out"
    );

    // The table reads back, and its numbers are bounded.
    let mut profile = prosecuting(&f, 8);
    profile.conduct = Some(conduct(breakout(Some(Violence {
        injure_at: Some(2),
        kill_at: Some(5),
        ..grudge
    }))));
    assert_eq!(
        serde_json::to_value(&profile).unwrap()["conduct"]["reckoning"]["violence"],
        json!({"severity": 35, "heal_ticks": 6, "injure_at": 2, "kill_at": 5, "grudge": "injure"})
    );
    let refuse = |violence: Violence, breakout_at: Option<u32>| {
        let mut profile = prosecuting(&f, 8);
        profile.conduct = Some(conduct(Reckoning {
            breakout_at,
            ..breakout(Some(violence))
        }));
        let mut lender = lender(&f, 1_000_000, 0);
        lender.recovery = Some(profile.id.clone());
        assert_eq!(
            run_with(&f, vec![lender], vec![profile], 0).map(|_| ()),
            Err(RuntimeError::InvalidConfig)
        );
    };
    // Violence says what it does, within bounds, and is of a breakout.
    refuse(harm, Some(1));
    for wrong in [
        Violence {
            severity: 0,
            ..grudge
        },
        Violence {
            severity: 101,
            ..grudge
        },
        Violence {
            heal_ticks: 0,
            ..grudge
        },
        Violence {
            injure_at: Some(0),
            ..grudge
        },
    ] {
        refuse(wrong, Some(1));
    }
    refuse(grudge, None);
}
