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
    fixture_of(8)
}

fn fixture_of(population: usize) -> Fixture {
    let scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeRegional,
        1517,
        LaboratoryOptions {
            population,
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
    run_table(f, lenders, recovery, (disregard, None), ticks)
}

/// As `run_declaring`, with the table for people of several organizations.
fn run_table(
    f: &Fixture,
    lenders: Vec<Lender>,
    recovery: Vec<RecoveryProfile>,
    (disregard, allegiance): (Vec<Disregard>, Option<fde_runtime::Allegiance>),
    ticks: u32,
) -> Result<Runtime, RuntimeError> {
    // What the world declares, a kind may: said by every kind instead, with
    // the world's turned off, the same happens.
    let by_kind = allegiance
        .as_ref()
        .filter(|_| ticks > 0)
        .and_then(said_by_kind);
    let run = |allegiance| {
        run_table_as_is(
            f,
            lenders.clone(),
            recovery.clone(),
            (disregard.clone(), allegiance),
            ticks,
        )
    };
    let runtime = run(allegiance)?;
    if let Some(by_kind) = by_kind {
        let other = run(Some(by_kind))?;
        assert_eq!(other.events().len(), runtime.events().len());
        for (theirs, ours) in other.events().iter().zip(runtime.events()) {
            assert_eq!((&theirs.kind, &theirs.inputs), (&ours.kind, &ours.inputs));
        }
        assert!(
            serde_json::to_value(other.world()).unwrap()
                == serde_json::to_value(runtime.world()).unwrap(),
            "declared by kind the world ends otherwise"
        );
    }
    Ok(runtime)
}

/// The table with what it declares of the four rules an organization may
/// go by its own numbers in declared by both kinds, and nothing of them by
/// the world. None where it declares none, or says something of its own.
fn said_by_kind(table: &fde_runtime::Allegiance) -> Option<fde_runtime::Allegiance> {
    use fde_runtime::{Breakaway, Controlled, Moves, Takeover, Thresholds};
    let numbers = Thresholds {
        moves: table.moves,
        breakaway: table.breakaway,
        takeover: table.takeover,
        controlled: table.controlled.clone(),
    };
    if numbers == Thresholds::default() || !table.own.is_empty() {
        return None;
    }
    let mut kinds = table.kinds.clone().unwrap_or_default();
    if kinds.of_crime.numbers.is_some() || kinds.of_others.numbers.is_some() {
        return None;
    }
    kinds.of_crime.numbers = Some(numbers.clone());
    kinds.of_others.numbers = Some(numbers);
    Some(fde_runtime::Allegiance {
        moves: table.moves.map(|_| Moves::default()),
        // With neither a founding nor a side to go over to, nobody leaves.
        breakaway: table.breakaway.map(|rule| Breakaway {
            founds: false,
            defects: None,
            inner: None,
            remerge: None,
            ..rule
        }),
        takeover: table.takeover.map(|_| Takeover::default()),
        controlled: table.controlled.as_ref().map(|_| Controlled::default()),
        kinds: Some(kinds),
        ..table.clone()
    })
}

fn run_table_as_is(
    f: &Fixture,
    lenders: Vec<Lender>,
    recovery: Vec<RecoveryProfile>,
    (disregard, allegiance): (Vec<Disregard>, Option<fde_runtime::Allegiance>),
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
        allegiance,
        investigators: vec![],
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
        allegiance: None,
        investigators: vec![],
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
        assaults: false,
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
        assaults: false,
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
            assaults: false,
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
            assaults: false,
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
            loyalty: None,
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
        assaults: false,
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
            config: Box::new(config),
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
            config: Box::new(config),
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
        grudges: None,
        inside: None,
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
            draw: None,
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
            draw: None,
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
        grudges: None,
        inside: None,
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
        assaults: false,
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
                draw: None,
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
        grudges: None,
        inside: None,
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
            config: Box::new(config),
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
        assaults: false,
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
            grudges: None,
            inside: None,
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
        grudges: None,
        inside: None,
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
            draw: None,
        }),
        misconduct: None,
        escape: None,
        good: None,
        reckoning: Some(Reckoning {
            base_chance: 100,
            ..flat
        }),
        grudges: None,
        inside: None,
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
        grudges: None,
        inside: None,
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
        tried: None,
        hostage: None,
    };
    let conduct = |reckoning: Reckoning| Conduct {
        resistance: None,
        misconduct: None,
        escape: Some(escape),
        good: None,
        reckoning: Some(reckoning),
        grudges: None,
        inside: None,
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

/// A served term writes the rest of the debt off, but not for somebody the
/// court has no regard for on a table with the step of custody for life:
/// they go, still owing, and are then tried and held for life.
#[test]
fn a_disregarded_servant_serves_the_term_still_owes_and_is_held_for_life() {
    let (f, police) = policed(&fixture());
    let court = court_of(&f);
    let step = |after_ticks, kind| RecoveryStep { after_ticks, kind };
    let mut table = civil(&f);
    table.executor = police;
    table.steps = vec![
        step(
            4,
            RecoveryKind::Servitude {
                employer: f.market,
                term_ticks: 12,
                // The police take nothing: the term alone ends it.
                protected: q(1_000_000),
            },
        ),
        step(12, RecoveryKind::LifeCustody),
    ];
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
    let rows = |runtime: &Runtime, list: &str, debtor: u64| -> Vec<serde_json::Value> {
        listed(runtime, list)
            .into_iter()
            .filter(|entry| entry["debtor"] == debtor)
            .collect()
    };
    // With regard for everybody the term writes the rest off.
    let plain = run_declaring(&f, bank(&table), vec![table.clone()], of(9_999), 80).unwrap();
    let written: Vec<u64> = listed(&plain, "discharged")
        .iter()
        .map(|entry| entry["debtor"].as_u64().unwrap())
        .collect();
    assert!(written.len() > 1, "{written:?}");
    assert!(listed(&plain, "expired").is_empty());
    let (marked, other) = (written[0], written[1]);

    let run = run_declaring(&f, bank(&table), vec![table.clone()], of(marked), 80).unwrap();
    assert!(rows(&run, "discharged", marked).is_empty(), "written off");
    let expired = rows(&run, "expired", marked);
    assert_eq!(expired.len(), 1, "{expired:?}");
    let ended = expired[0]["tick"].as_u64().unwrap();
    assert!(expired[0]["owed"].as_i64().unwrap() > 0);
    // Not sentenced to work again; tried and held for life, the debt open.
    assert!(
        rows(&run, "sentenced", marked)
            .iter()
            .all(|entry| entry["tick"].as_u64().unwrap() < ended)
    );
    let tried = rows(&run, "prosecuted", marked);
    assert!(
        tried
            .iter()
            .any(|entry| entry["act"] == "detained" && entry["tick"].as_u64().unwrap() >= ended),
        "{tried:?}"
    );
    assert!(tried.iter().all(|entry| entry["act"] != "released"));
    assert!(matches!(
        run.world().people()[&PersonId(marked)].legal_status,
        LegalStatus::Detained { .. }
    ));
    let debt = run
        .world()
        .obligations()
        .iter()
        .find(|debt| debt.id.0 == expired[0]["obligation"].as_u64().unwrap())
        .unwrap();
    assert_eq!(debt.terms_served, 1);
    assert!(matches!(
        debt.status,
        ObligationStatus::Open | ObligationStatus::Defaulted
    ));
    // Anybody else has it written off as before.
    assert!(!rows(&run, "discharged", other).is_empty());
    let loaded = Runtime::load_json(&run.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), run.state_hash().unwrap());
}

/// Helpers of the prison tests: a table that prosecutes for 8 ticks with
/// the given conduct, the rows of one act, and a gate nobody or everybody
/// is within.
mod inside {
    use super::*;
    pub use fde_runtime::{Allegiance, Insiders, Silence};
    pub use fde_runtime::{
        Contraband, GangForm, GangJoin, Gangs, Good, Grudges, GuardHostage, Harder, HostageOwn,
        Hurt, Inside, Leaves, OwnEscape, OwnFight, Parole, Places, PrisonWork, Ransom, Repair,
        ResistDraw, RiotDamage, Routine, Security, SecurityClass, Smuggling, Solitary, Tunnel,
        Turned, Unrest, Workshop,
    };

    pub const NOBODY: LeaderGate = LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least: None,
        at_most: Some(-100),
    };
    pub const EVERYBODY: LeaderGate = LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least: None,
        at_most: Some(100),
    };
    pub const QUIET: Conduct = Conduct {
        resistance: None,
        misconduct: None,
        escape: None,
        good: None,
        reckoning: None,
        grudges: None,
        inside: None,
    };
    /// Everybody held breaks out as soon as one is held for each guard.
    pub const BREAKOUT: Reckoning = Reckoning {
        per_guard: 1,
        base_chance: 0,
        chance_per_step: 0,
        dare_at: 50,
        per_punishment_tick: 0,
        caution: 0,
        breakout_at: Some(1),
        failed_ticks: 0,
        violence: None,
    };
    pub const NO_ESCAPE: Escape = Escape {
        who: NOBODY,
        after_ticks: 1_000,
        added_ticks: 2,
        at_most: 1,
        recaptured_after: Some(4),
        tried: None,
    };
    pub const HARM: Violence = Violence {
        severity: 35,
        heal_ticks: 6,
        injure_at: None,
        kill_at: None,
        grudge: None,
        tried: None,
        hostage: None,
    };

    pub fn table(f: &Fixture, conduct: Conduct) -> RecoveryProfile {
        let mut profile = prosecuting(f, 8);
        profile.conduct = Some(conduct);
        profile
    }

    pub fn run(f: &Fixture, conduct: Conduct, ticks: u32) -> Runtime {
        let runtime = lending(f, Some(table(f, conduct)), ticks);
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    }

    pub fn refused(f: &Fixture, conduct: Conduct) {
        let profile = table(f, conduct);
        let mut lender = lender(f, 1_000_000, 0);
        lender.recovery = Some(profile.id.clone());
        assert_eq!(
            run_with(f, vec![lender], vec![profile], 0).map(|_| ()),
            Err(RuntimeError::InvalidConfig)
        );
    }

    pub fn acts(runtime: &Runtime, act: &str) -> Vec<serde_json::Value> {
        listed(runtime, "prosecuted")
            .into_iter()
            .filter(|entry| entry["act"] == act)
            .collect()
    }

    pub fn ticks(rows: &[serde_json::Value], debtor: u64) -> Vec<u64> {
        rows.iter()
            .filter(|entry| entry["debtor"] == debtor)
            .map(|entry| entry["tick"].as_u64().unwrap())
            .collect()
    }

    pub fn debtors(rows: &[serde_json::Value]) -> Vec<u64> {
        let mut all: Vec<u64> = rows
            .iter()
            .filter_map(|entry| entry["debtor"].as_u64())
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }
}

/// Resisting is a draw where the table says so. Getting away, they are not
/// taken for the delay and it is tried again, a declared number of times;
/// failing, they are taken at once and may be injured by an officer.
#[test]
fn resisting_arrest_is_a_draw_that_may_get_them_away_or_hurt() {
    use fde_core::world::AssaultHarm;
    use inside::*;
    let f = fixture();
    let court = court_of(&f);
    let resisting = |chance: u8, per_officer: u8, injury: Option<Hurt>| Conduct {
        resistance: Some(Resistance {
            who: EVERYBODY,
            delay_ticks: 4,
            added_ticks: 2,
            draw: Some(ResistDraw {
                chance,
                per_officer,
                tries: 2,
                injury,
            }),
        }),
        ..QUIET
    };
    let hurt = Hurt {
        severity: 30,
        heal_ticks: 6,
    };
    // Certain to get away: twice, eight ticks in all, then taken unhurt.
    let away = run(&f, resisting(100, 0, Some(hurt)), 80);
    let got_away = acts(&away, "got_away");
    let taken = acts(&away, "detained");
    assert!(!taken.is_empty(), "nobody was taken");
    for debtor in debtors(&taken) {
        let evaded = ticks(&got_away, debtor);
        let first = ticks(&taken, debtor)[0];
        let before: Vec<u64> = evaded.iter().copied().filter(|at| *at < first).collect();
        assert_eq!(before.len(), 2, "{debtor}: {evaded:?} then {first}");
        assert!(first >= before[0] + 8, "{debtor}: {before:?} then {first}");
    }
    assert!(away.world().assaults().is_empty());
    assert!(acts(&away, "hurt_resisting").is_empty());
    // The time away is not time served: they are let go later than
    // somebody who never resisted.
    let stay = |runtime: &Runtime| {
        let (taken, let_go) = (acts(runtime, "detained"), acts(runtime, "released"));
        debtors(&let_go)
            .into_iter()
            .map(|debtor| ticks(&let_go, debtor)[0] - ticks(&taken, debtor)[0])
            .min()
            .expect("somebody was let go")
    };
    let plain = run(&f, QUIET, 80);
    assert!(stay(&away) > stay(&plain));

    // No chance: taken at once, with the longer term, and hurt by an
    // officer of the court.
    let caught = run(&f, resisting(0, 0, Some(hurt)), 80);
    assert!(acts(&caught, "got_away").is_empty());
    let (found, taken) = (acts(&caught, "convicted"), acts(&caught, "detained"));
    for debtor in debtors(&taken) {
        assert_eq!(ticks(&taken, debtor)[0], ticks(&found, debtor)[0]);
    }
    let injured = acts(&caught, "hurt_resisting");
    assert_eq!(debtors(&injured), debtors(&taken));
    let officers: Vec<PersonId> = f.scenario.world.institutions().organizations[&court]
        .members
        .iter()
        .map(|row| row.person)
        .collect();
    assert!(!caught.world().assaults().is_empty());
    for receipt in caught.world().assaults() {
        assert!(officers.contains(&receipt.input.attacker));
        assert_eq!(
            receipt.input.harm,
            AssaultHarm::Injure {
                severity: 30,
                heal_ticks: 6
            }
        );
    }
    // Each officer makes it less likely: a chance of 5 less 5 for the one
    // officer is none.
    let outnumbered = run(&f, resisting(5, 5, None), 60);
    assert!(acts(&outnumbered, "got_away").is_empty());
    assert!(outnumbered.world().assaults().is_empty());
    // The same seed draws the same.
    let even = run(&f, resisting(50, 0, None), 60);
    assert_eq!(
        listed(&even, "prosecuted"),
        listed(&run(&f, resisting(50, 0, None), 60), "prosecuted")
    );
    // Bounded.
    let mut wrong = resisting(101, 0, None);
    refused(&f, wrong);
    wrong = resisting(50, 0, None);
    wrong
        .resistance
        .as_mut()
        .unwrap()
        .draw
        .as_mut()
        .unwrap()
        .tries = 0;
    refused(&f, wrong);
    refused(
        &f,
        resisting(
            50,
            0,
            Some(Hurt {
                severity: 0,
                heal_ticks: 6,
            }),
        ),
    );
}

/// What a prisoner makes of an officer is a score in the world that acts
/// raise and time lowers; from the declared level it is a grudge, settled
/// in a breakout.
#[test]
fn a_grudge_grows_from_what_officers_do_and_fades_with_time() {
    use inside::*;
    let f = fixture();
    let court = court_of(&f);
    let conduct = |taken_in: u8, fades: u8| Conduct {
        escape: Some(NO_ESCAPE),
        reckoning: Some(Reckoning {
            violence: Some(Violence {
                grudge: Some(GrudgeHarm::Injure),
                ..HARM
            }),
            ..BREAKOUT
        }),
        grudges: Some(Grudges {
            at: 30,
            taken_in,
            brought_back: 0,
            punished: 0,
            attacked: 0,
            fades,
        }),
        ..QUIET
    };
    let officers: Vec<PersonId> = f.scenario.world.institutions().organizations[&court]
        .members
        .iter()
        .map(|row| row.person)
        .collect();
    // Being taken in is enough for a grudge: whoever breaks out injures the
    // officer who took them in, and the score is in the world.
    let bitter = run(&f, conduct(40, 0), 60);
    let injured = acts(&bitter, "guard_injured");
    assert!(!injured.is_empty(), "no grudge was settled");
    for entry in &injured {
        let (by, guard) = (
            PersonId(entry["by"].as_u64().unwrap()),
            PersonId(entry["guard"].as_u64().unwrap()),
        );
        assert!(officers.contains(&guard));
        assert!(bitter.world().regard(by, guard).hostility >= 30);
    }
    // Not enough for one: they only run.
    let mild = run(&f, conduct(10, 0), 60);
    assert!(!acts(&mild, "escaped").is_empty());
    assert!(mild.world().assaults().is_empty());
    let out = PersonId(debtors(&acts(&mild, "escaped"))[0]);
    assert!(
        officers
            .iter()
            .any(|officer| mild.world().regard(out, *officer).hostility >= 10)
    );
    // Faded before the breakout: they only run.
    let faded = run(&f, conduct(40, 40), 60);
    assert!(!acts(&faded, "escaped").is_empty());
    assert!(faded.world().assaults().is_empty());
    // Bounded.
    let mut wrong = conduct(40, 0);
    wrong.grudges.as_mut().unwrap().at = 0;
    refused(&f, wrong);
    wrong = conduct(101, 0);
    refused(&f, wrong);
}

/// An attack on a guard is tried once the attacker is held again: an
/// injury adds the declared term; taking a guard along means custody for
/// life where the table has that step.
#[test]
fn an_attack_on_a_guard_is_tried_when_the_attacker_is_held_again() {
    use inside::*;
    let f = fixture();
    let conduct = |violence: Violence| Conduct {
        escape: Some(NO_ESCAPE),
        reckoning: Some(Reckoning {
            violence: Some(violence),
            ..BREAKOUT
        }),
        ..QUIET
    };
    let hurting = |tried| Violence {
        injure_at: Some(1),
        tried,
        ..HARM
    };
    let trial = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        acts(runtime, act)
            .into_iter()
            .filter(|entry| entry["case"].as_str().unwrap().starts_with("assault:"))
            .collect()
    };
    // Not tried where the table does not say so.
    let untried = run(&f, conduct(hurting(None)), 80);
    assert!(!acts(&untried, "guard_injured").is_empty());
    assert!(trial(&untried, "opened").is_empty());
    // Tried: a case for each attack, opened once the attacker is back,
    // custody for it after the custody they broke out of.
    let tried = run(&f, conduct(hurting(Some(6))), 100);
    let attacks = acts(&tried, "guard_injured");
    let opened = trial(&tried, "opened");
    assert!(!opened.is_empty(), "no attack was tried");
    let back = acts(&tried, "recaptured");
    for entry in &opened {
        let by = entry["debtor"].as_u64().unwrap();
        assert!(attacks.iter().any(|attack| attack["by"] == by));
        assert!(entry["tick"].as_u64().unwrap() >= ticks(&back, by)[0]);
        assert!(entry["guard"].is_u64(), "{entry}");
    }
    assert!(!trial(&tried, "convicted").is_empty());
    assert!(!trial(&tried, "detained").is_empty());
    assert_eq!(
        opened.len(),
        tried
            .world()
            .justice()
            .cases
            .keys()
            .filter(|id| id.starts_with("assault:"))
            .count()
    );
    // Taking a guard along is tried too, and on a table with the step of
    // custody for life it is for life.
    let seizing = Violence {
        hostage: Some(GuardHostage {
            who: EVERYBODY,
            slows_pursuit: 0,
            free_after: None,
            ransom: None,
            own: None,
        }),
        tried: Some(6),
        ..HARM
    };
    let mut profile = table(&f, conduct(seizing));
    profile.steps.push(RecoveryStep {
        after_ticks: 1_000,
        kind: RecoveryKind::LifeCustody,
    });
    // The court declares somebody it has no regard for, who is nobody here.
    let mut bank = lender(&f, 1_000_000, 0);
    bank.loan = q(12_000);
    bank.recovery = Some(profile.id.clone());
    let nobody = vec![Disregard {
        faction: court_of(&f),
        of: vec![Relation::Person {
            person: PersonId(9_999),
        }],
    }];
    let life = run_declaring(&f, vec![bank], vec![profile], nobody, 100).unwrap();
    let seized = acts(&life, "guard_seized");
    assert!(!seized.is_empty(), "no guard was taken along");
    let captor = seized[0]["by"].as_u64().unwrap();
    let held: Vec<_> = trial(&life, "detained")
        .into_iter()
        .filter(|entry| entry["debtor"] == captor)
        .collect();
    assert!(!held.is_empty(), "the captor was not held for it");
    assert!(
        trial(&life, "released")
            .iter()
            .all(|entry| entry["debtor"] != captor)
    );
    assert!(matches!(
        life.world().people()[&PersonId(captor)].legal_status,
        LegalStatus::Detained { .. }
    ));
    // Bounded.
    refused(&f, conduct(hurting(Some(0))));
}

/// A guard taken along in a breakout guards nobody. It ends when the
/// captor is brought back, after a declared time, by a ransom, or by what
/// the captor's grudge makes of it.
#[test]
fn a_guard_taken_hostage_is_freed_let_go_ransomed_or_harmed() {
    use fde_core::people::Health;
    use fde_core::world::AssaultHarm;
    use inside::*;
    let f = fixture();
    let court = court_of(&f);
    let taking = |hostage: GuardHostage| Violence {
        hostage: Some(hostage),
        ..HARM
    };
    let plain = GuardHostage {
        who: EVERYBODY,
        slows_pursuit: 4,
        free_after: None,
        ransom: None,
        own: None,
    };
    let conduct = |violence: Violence, escape: Escape, grudges: Option<Grudges>| Conduct {
        escape: Some(escape),
        reckoning: Some(Reckoning {
            violence: Some(violence),
            ..BREAKOUT
        }),
        grudges,
        ..QUIET
    };
    let seized = |runtime: &Runtime| {
        let rows = acts(runtime, "guard_seized");
        assert!(!rows.is_empty(), "no guard was taken along");
        (
            rows[0]["by"].as_u64().unwrap(),
            rows[0]["guard"].as_u64().unwrap(),
            rows[0]["tick"].as_u64().unwrap(),
        )
    };
    let ended = |runtime: &Runtime, act: &str, guard: u64| -> serde_json::Value {
        acts(runtime, act)
            .into_iter()
            .find(|entry| entry["guard"] == guard)
            .unwrap_or_else(|| panic!("no {act} for {guard}: {:?}", listed(runtime, "prosecuted")))
    };

    // Freed when the captor is brought back, which takes longer for it.
    let back = run(&f, conduct(taking(plain), NO_ESCAPE, None), 80);
    let (by, guard, at) = seized(&back);
    assert!(
        back.world().institutions().organizations[&court]
            .members
            .iter()
            .any(|row| row.person == PersonId(guard))
    );
    assert_eq!(back.world().assaults()[0].input.harm, AssaultHarm::Seize);
    // One guard for one captor.
    assert_eq!(
        acts(&back, "guard_seized")
            .iter()
            .filter(|entry| entry["tick"] == at)
            .count(),
        1
    );
    let returned = ticks(&acts(&back, "recaptured"), by)[0];
    assert!(returned >= at + 8, "{at} then {returned}");
    let freed = ended(&back, "hostage_freed", guard);
    assert_eq!(freed["why"], "recaptured");
    assert_eq!(freed["tick"], returned);
    assert_eq!(
        back.world().people()[&PersonId(guard)].health,
        Health::Healthy
    );
    assert!(
        !back.captives().contains_key(&PersonId(guard)) || {
            // Taken again in a later breakout.
            back.captives()[&PersonId(guard)].since.get() > returned
        }
    );

    // Nobody goes after them: let go after the declared time.
    let no_pursuit = Escape {
        recaptured_after: None,
        ..NO_ESCAPE
    };
    let timed = GuardHostage {
        free_after: Some(8),
        ..plain
    };
    let let_go = run(&f, conduct(taking(timed), no_pursuit, None), 60);
    let (_, guard, at) = seized(&let_go);
    let freed = ended(&let_go, "hostage_freed", guard);
    assert_eq!(freed["why"], "let_go");
    assert!(freed["tick"].as_u64().unwrap() >= at + 8);
    // Held meanwhile, the guard guards nobody and is on the saved state.
    let held = run(&f, conduct(taking(plain), no_pursuit, None), 40);
    let (by, guard, _) = seized(&held);
    let captive = &held.captives()[&PersonId(guard)];
    assert_eq!((captive.by, captive.jailer), (PersonId(by), court));

    // A captor with a grudge against the guard harms them instead.
    let grudges = Grudges {
        at: 30,
        taken_in: 40,
        brought_back: 0,
        punished: 0,
        attacked: 0,
        fades: 0,
    };
    let bitter = Violence {
        grudge: Some(GrudgeHarm::Injure),
        ..taking(timed)
    };
    let settled = run(&f, conduct(bitter, no_pursuit, Some(grudges)), 60);
    let harmed = acts(&settled, "hostage_harmed");
    assert!(!harmed.is_empty(), "no grudge was settled on a hostage");
    assert_eq!(harmed[0]["why"], "grudge");
    assert!(settled.world().assaults().iter().any(|receipt| matches!(
        receipt.input.harm,
        AssaultHarm::Injure { .. }
    ) && receipt.input.victim.0
        == harmed[0]["guard"].as_u64().unwrap()));

    // A ransom nobody can pay: past the deadline the guard is harmed for
    // it and still held.
    let dear = GuardHostage {
        ransom: Some(Ransom {
            resource: CREDITS,
            amount: q(1_000_000_000),
            within_ticks: 8,
        }),
        ..plain
    };
    let unpaid = run(&f, conduct(taking(dear), no_pursuit, None), 60);
    let asked = acts(&unpaid, "ransom_asked");
    let harmed = acts(&unpaid, "hostage_harmed");
    if let Some(asked) = asked.first() {
        // The captor belongs to an organization: it asked, and went unpaid.
        let guard = asked["guard"].as_u64().unwrap();
        let hurt = harmed
            .iter()
            .find(|entry| entry["guard"] == guard)
            .expect("the unpaid ransom cost the guard nothing");
        assert_eq!(hurt["why"], "unpaid");
        assert!(hurt["tick"].as_u64().unwrap() >= asked["tick"].as_u64().unwrap() + 8);
    } else {
        // Nobody who broke out belongs anywhere: nobody asks.
        assert!(harmed.is_empty());
    }
    // Bounded.
    refused(
        &f,
        conduct(
            taking(GuardHostage {
                free_after: Some(0),
                ..plain
            }),
            NO_ESCAPE,
            None,
        ),
    );
    refused(
        &f,
        conduct(
            taking(GuardHostage {
                ransom: Some(Ransom {
                    resource: CREDITS,
                    amount: q(0),
                    within_ticks: 8,
                }),
                ..plain
            }),
            NO_ESCAPE,
            None,
        ),
    );
}

/// More helpers of the prison tests: a longer term, a trait set by hand,
/// and somebody enlisted in an organization.
mod yard {
    use super::inside::*;
    use super::*;

    /// Nobody is within the bounds of character and nobody dares at the
    /// plain chance of 40 against 50.
    pub const RECKON: Reckoning = Reckoning {
        per_guard: 1,
        base_chance: 40,
        chance_per_step: 0,
        dare_at: 50,
        per_punishment_tick: 0,
        caution: 0,
        breakout_at: None,
        failed_ticks: 0,
        violence: None,
    };
    pub const ONCE: Escape = Escape {
        who: NOBODY,
        after_ticks: 0,
        added_ticks: 0,
        at_most: 1,
        recaptured_after: None,
        tried: None,
    };
    /// Whoever was given an opportunism of 100 by hand.
    pub const MARKED: LeaderGate = LeaderGate {
        leader_trait: LeaderTrait::Opportunism,
        at_least: Some(90),
        at_most: None,
    };

    pub fn run_for(f: &Fixture, conduct: Conduct, term: u64, ticks: u32) -> Runtime {
        let mut profile = prosecuting(f, term);
        profile.conduct = Some(conduct);
        let runtime = lending(f, Some(profile), ticks);
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    }

    pub fn edited(f: &Fixture, edit: impl FnOnce(&mut serde_json::Value)) -> Fixture {
        let mut raw = serde_json::to_value(&f.scenario.world).unwrap();
        edit(&mut raw);
        let mut scenario = f.scenario.clone();
        scenario.world = serde_json::from_value(raw).unwrap();
        Fixture {
            scenario,
            market: f.market,
            court: f.court,
        }
    }

    /// Everybody's opportunism is 0 but for `people`, whose is 100.
    pub fn marking(f: &Fixture, people: &[u64]) -> Fixture {
        edited(f, |raw| {
            for (id, person) in raw["people"].as_object_mut().unwrap() {
                let marked = people.iter().any(|person| person.to_string() == *id);
                person["traits"]["opportunism"] = json!(if marked { 100 } else { 0 });
            }
        })
    }

    /// `people` join `organization`.
    pub fn joining(f: &Fixture, people: &[u64], organization: u64) -> Fixture {
        edited(f, |raw| {
            let firm = &mut raw["institutions"]["organizations"][organization.to_string()];
            for person in people {
                firm["members"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"person": person, "joined": 0, "left": null}));
            }
            firm["members"]
                .as_array_mut()
                .unwrap()
                .sort_by_key(|row| row["person"].as_u64());
            for person in people {
                raw["people"][person.to_string()]["relations"]["membership"] = json!(organization);
            }
        })
    }

    /// `people` join `organization`, which is hostile to `against`.
    pub fn enlisting(f: &Fixture, people: &[u64], organization: u64, against: u64) -> Fixture {
        edited(f, |raw| {
            let firm = &mut raw["institutions"]["organizations"][organization.to_string()];
            for person in people {
                firm["members"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"person": person, "joined": 0, "left": null}));
            }
            firm["members"]
                .as_array_mut()
                .unwrap()
                .sort_by_key(|row| row["person"].as_u64());
            firm["relations"] = json!([{
                "target": against, "trust": 0, "hostility": 80, "dependence": 0,
                "legal_cooperation": 0,
            }]);
            for person in people {
                raw["people"][person.to_string()]["relations"]["membership"] = json!(organization);
            }
        })
    }

    /// How long each debtor let go was held, from the first custody.
    pub fn stays(runtime: &Runtime) -> std::collections::BTreeMap<u64, u64> {
        let (taken, let_go) = (acts(runtime, "detained"), acts(runtime, "released"));
        debtors(&let_go)
            .into_iter()
            .map(|debtor| (debtor, ticks(&let_go, debtor)[0] - ticks(&taken, debtor)[0]))
            .collect()
    }
}

/// Somebody held long enough gets hold of a tool, which makes getting away
/// likelier. Searches find tools by a draw; a find is punished, with
/// solitary where the table says so, and in solitary nobody gets another.
#[test]
fn prisoners_get_tools_searches_find_them_and_solitary_follows() {
    use inside::*;
    use yard::*;
    let f = fixture();
    let tools = |search_every: u64, find_chance: u8| Contraband {
        who: EVERYBODY,
        after_ticks: 4,
        chance_bonus: 60,
        search_every,
        find_chance,
        added_ticks: 2,
        goods: None,
    };
    let conduct = |contraband: Option<Contraband>, solitary: Option<Solitary>| Conduct {
        escape: Some(ONCE),
        reckoning: Some(RECKON),
        inside: Some(Inside {
            contraband,
            solitary,
            ..Inside::default()
        }),
        ..QUIET
    };
    // Without tools nobody dares.
    let plain = run_for(&f, conduct(None, None), 16, 80);
    assert!(acts(&plain, "escaped").is_empty());
    assert!(acts(&plain, "contraband").is_empty());
    // Never searched: each gets a tool after 4 ticks, dares with it, and at
    // a chance of 100 gets away.
    let armed = run_for(&f, conduct(Some(tools(1_000, 100)), None), 16, 80);
    let (got, out, taken) = (
        acts(&armed, "contraband"),
        acts(&armed, "escaped"),
        acts(&armed, "detained"),
    );
    assert!(!out.is_empty(), "nobody got away with a tool");
    for debtor in debtors(&out) {
        let tool = ticks(&got, debtor)[0];
        assert!(tool >= ticks(&taken, debtor)[0] + 4);
        assert!(ticks(&out, debtor)[0] >= tool);
    }
    assert!(acts(&armed, "contraband_found").is_empty());
    // Searched every period with a certain find: no tool lasts, nobody gets
    // away, and each find makes the custody 2 longer.
    let searched = run_for(&f, conduct(Some(tools(4, 100)), None), 16, 80);
    let found = acts(&searched, "contraband_found");
    assert!(!found.is_empty(), "no search found anything");
    assert!(acts(&searched, "escaped").is_empty());
    let (before, after) = (stays(&plain), stays(&searched));
    let mut longer = 0;
    for (debtor, stay) in &after {
        let finds = ticks(&found, *debtor).len() as u64;
        if let Some(plain) = before.get(debtor) {
            assert!(
                *stay >= plain + 2 * finds,
                "{debtor}: {stay} against {plain}"
            );
            longer += finds;
        }
    }
    assert!(longer > 0, "nobody found with a tool was let go in time");
    // A search that finds nothing changes nothing.
    let blind = run_for(&f, conduct(Some(tools(4, 0)), None), 16, 80);
    assert!(acts(&blind, "contraband_found").is_empty());
    assert!(!acts(&blind, "escaped").is_empty());
    // With solitary for a find: one find each, and no tool again while
    // they are there.
    let alone = Solitary {
        ticks: 1_000,
        for_misconduct: false,
        for_failed_escape: false,
        for_contraband: true,
    };
    let locked = run_for(&f, conduct(Some(tools(4, 100)), Some(alone)), 16, 80);
    let (found, put, got) = (
        acts(&locked, "contraband_found"),
        acts(&locked, "solitary"),
        acts(&locked, "contraband"),
    );
    assert!(!put.is_empty(), "nobody was put in solitary");
    assert_eq!(debtors(&put), debtors(&found));
    for debtor in debtors(&found) {
        assert_eq!(ticks(&found, debtor).len(), 1, "{debtor}");
        assert_eq!(ticks(&got, debtor).len(), 1, "{debtor}");
    }
    // Bounded.
    refused(&f, conduct(Some(tools(0, 100)), None));
    refused(&f, conduct(Some(tools(4, 101)), None));
    refused(
        &f,
        conduct(
            None,
            Some(Solitary {
                for_contraband: false,
                ..alone
            }),
        ),
    );
    refused(
        &f,
        Conduct {
            inside: Some(Inside {
                tunnel: Some(Tunnel {
                    dig_ticks: 8,
                    find_chance: 0,
                    with: 1,
                }),
                ..Inside::default()
            }),
            ..conduct(None, None)
        },
    );
}

/// Somebody with a tool digs; the tunnel done, they are out with no draw
/// and a declared number of others go along. A search may find the tunnel.
#[test]
fn a_tunnel_takes_its_digger_and_some_others_out_unless_it_is_found() {
    use inside::*;
    use yard::*;
    let f = fixture();
    let plain = run_for(&f, QUIET, 40, 100);
    let held = debtors(&acts(&plain, "detained"));
    assert!(held.len() > 2, "{held:?}");
    // The court tries one after another: the last taken has company.
    let digger = *held.last().unwrap();
    let f = marking(&f, &[digger]);
    let conduct = |search_every: u64, find_chance: u8, with: u32| Conduct {
        escape: Some(ONCE),
        inside: Some(Inside {
            contraband: Some(Contraband {
                who: MARKED,
                after_ticks: 4,
                chance_bonus: 0,
                search_every,
                find_chance: 0,
                added_ticks: 0,
                goods: None,
            }),
            tunnel: Some(Tunnel {
                dig_ticks: 8,
                find_chance,
                with,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let dug = run_for(&f, conduct(1_000, 0, 1), 40, 100);
    let (through, along, out) = (
        acts(&dug, "tunnelled"),
        acts(&dug, "followed"),
        acts(&dug, "escaped"),
    );
    assert_eq!(debtors(&through), vec![digger]);
    let at = ticks(&through, digger)[0];
    assert!(at >= ticks(&acts(&dug, "contraband"), digger)[0] + 8);
    // One other goes along, at once or the period after.
    assert_eq!(along.len(), 1, "{along:?}");
    assert_ne!(along[0]["debtor"], digger);
    assert!((at..=at + 4).contains(&along[0]["tick"].as_u64().unwrap()));
    assert_eq!(debtors(&out).len(), 2);
    // Nobody along where the table lets nobody.
    let alone = run_for(&f, conduct(1_000, 0, 0), 40, 100);
    assert_eq!(debtors(&acts(&alone, "escaped")), vec![digger]);
    assert!(acts(&alone, "followed").is_empty());
    // Found by a search: nobody gets out, and the digging starts again.
    let found = run_for(&f, conduct(4, 100, 1), 40, 100);
    assert!(acts(&found, "escaped").is_empty());
    let finds = acts(&found, "tunnel_found");
    assert!(!finds.is_empty(), "no search found the tunnel");
    assert_eq!(debtors(&finds), vec![digger]);
}

/// Somebody held over a debt works inside for a wage, and a share of it
/// goes to the debt. Whoever refuses is not of good conduct.
#[test]
fn prison_work_pays_a_wage_and_a_share_of_it_goes_to_the_debt() {
    use inside::*;
    use yard::*;
    let f = fixture();
    let plain = run_for(&f, QUIET, 24, 60);
    let held = debtors(&acts(&plain, "detained"));
    assert!(held.len() > 1, "{held:?}");
    let idle = held[0];
    let f = marking(&f, &[idle]);
    let working = |refuses: Option<LeaderGate>| Conduct {
        inside: Some(Inside {
            work: Some(PrisonWork {
                employer: f.market,
                wage: q(400),
                share_ppm: 500_000,
                refuses,
                workshop: None,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let run = run_for(&f, working(Some(MARKED)), 24, 60);
    let worked = acts(&run, "worked");
    assert!(!worked.is_empty(), "nobody worked inside");
    for entry in &worked {
        assert_ne!(entry["debtor"], idle);
        assert_eq!(entry["wage"], 400);
        assert_eq!(entry["paid"], 200, "{entry}");
    }
    // Once for each period held.
    let worker = debtors(&worked)[0];
    assert!(ticks(&worked, worker).len() >= 4);
    // The refuser is told of once and does not work.
    assert_eq!(ticks(&acts(&run, "work_refused"), idle).len(), 1);
    // What went to the debt is off it, and nothing was made or lost.
    let owed = |runtime: &Runtime, debtor: u64| -> i64 {
        runtime
            .world()
            .obligations()
            .iter()
            .filter(|debt| debt.debtor_owner == AccountOwner::Person(PersonId(debtor)))
            .map(|debt| {
                let owed = runtime
                    .world()
                    .obligation_owed(debt.id, runtime.world().tick())
                    .unwrap();
                owed.principal.scaled() + owed.interest.scaled()
            })
            .sum()
    };
    let unpaid = run_for(&f, QUIET, 24, 60);
    assert!(
        owed(&run, worker) < owed(&unpaid, worker),
        "{} against {}",
        owed(&run, worker),
        owed(&unpaid, worker)
    );
    assert_eq!(total_credits(&run), total_credits(&unpaid));
    // Bounded.
    let mut wrong = working(None);
    wrong.inside.as_mut().unwrap().work.as_mut().unwrap().wage = q(0);
    refused(&f, wrong);
    wrong = working(None);
    wrong
        .inside
        .as_mut()
        .unwrap()
        .work
        .as_mut()
        .unwrap()
        .share_ppm = 1_000_001;
    refused(&f, wrong);
}

/// A crowded jail grows restless; at the declared level it riots: the
/// officers are hurt and everybody who may still escape gets out.
#[test]
fn a_crowded_jail_riots_and_everybody_gets_out() {
    use inside::*;
    use yard::*;
    let f = fixture();
    let court = court_of(&f);
    let conduct = |riot_at: u32, calm: u32| Conduct {
        escape: Some(NO_ESCAPE),
        reckoning: Some(Reckoning {
            breakout_at: Some(100_000),
            violence: Some(Violence {
                injure_at: Some(100_000),
                ..HARM
            }),
            ..RECKON
        }),
        inside: Some(Inside {
            unrest: Some(Unrest {
                per_guard: 1,
                per_over: 10,
                per_punishment: 0,
                per_hungry: 0,
                hungry_below: 0,
                calm,
                riot_at,
                damage: None,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let riot = run_for(&f, conduct(30, 0), 24, 60);
    let started = acts(&riot, "riot");
    assert!(!started.is_empty(), "no riot");
    let at = started[0]["tick"].as_u64().unwrap();
    let out = acts(&riot, "escaped");
    assert!(out.len() > 1, "{out:?}");
    assert!(
        out.iter()
            .all(|entry| entry["tick"].as_u64().unwrap() >= at)
    );
    assert!(out.iter().any(|entry| entry["tick"] == at));
    let hurt = acts(&riot, "guard_injured");
    assert!(!hurt.is_empty(), "no officer was hurt in the riot");
    assert_eq!(hurt[0]["tick"], at);
    let jail = &riot.jails()[&court];
    assert!(jail.riots >= 1);
    assert_eq!(jail.riot_at.map(|tick| tick.get() >= at), Some(true));
    // A level never reached, or a jail that calms faster than it stirs:
    // nothing.
    for quiet in [conduct(1_000_000, 0), conduct(30, 1_000)] {
        let calm = run_for(&f, quiet, 24, 60);
        assert!(acts(&calm, "riot").is_empty());
        assert!(acts(&calm, "escaped").is_empty());
        assert!(calm.world().assaults().is_empty());
    }
    // Bounded.
    refused(&f, conduct(0, 0));
    let mut idle = conduct(30, 0);
    idle.inside
        .as_mut()
        .unwrap()
        .unrest
        .as_mut()
        .unwrap()
        .per_over = 0;
    refused(&f, idle);
}

/// After a declared share of the term the court hears the prisoner: with
/// nothing on the record they go free early, on parole until the term
/// would have ended. A class of security says who is heard at all, and
/// somebody of high security counts for more among the crowd.
#[test]
fn parole_frees_the_clean_early_and_security_classes_say_who_is_heard() {
    use inside::*;
    use yard::*;
    let f = fixture();
    let plain = run_for(&f, QUIET, 24, 70);
    let held = debtors(&acts(&plain, "detained"));
    assert!(held.len() > 2, "{held:?}");
    let unruly = held[0];
    let f = marking(&f, &[unruly]);
    let conduct = |security: Option<Security>| Conduct {
        misconduct: Some(Misconduct {
            who: MARKED,
            every_ticks: 4,
            added_ticks: 0,
            at_most: 1,
        }),
        inside: Some(Inside {
            parole: Some(Parole { after_ppm: 500_000 }),
            security,
            ..Inside::default()
        }),
        ..QUIET
    };
    let run = run_for(&f, conduct(None), 24, 70);
    let (taken, freed, denied) = (
        acts(&run, "detained"),
        acts(&run, "paroled"),
        acts(&run, "parole_denied"),
    );
    assert!(!freed.is_empty(), "nobody was paroled");
    for debtor in debtors(&freed) {
        assert_ne!(debtor, unruly);
        let stay = ticks(&freed, debtor)[0] - ticks(&taken, debtor)[0];
        assert!((12..24).contains(&stay), "{debtor}: {stay}");
    }
    // The unruly one is heard and stays the whole term.
    assert_eq!(ticks(&denied, unruly).len(), 1);
    assert!(ticks(&freed, unruly).is_empty());
    assert!(stays(&run)[&unruly] >= 24);
    // Out on parole they are on the saved state until the term would have
    // ended, and a new case against them brings them back for the rest.
    let first = freed
        .iter()
        .map(|entry| entry["tick"].as_u64().unwrap())
        .min()
        .unwrap();
    let early = run_for(&f, conduct(None), 24, u32::try_from(first).unwrap() + 4);
    assert!(
        !early.paroles().is_empty(),
        "{first}: {:?}",
        listed(&early, "prosecuted")
            .iter()
            .filter(|entry| entry["act"].as_str().unwrap().starts_with("parole"))
            .collect::<Vec<_>>()
    );
    let revoked = acts(&run, "parole_revoked");
    for entry in &revoked {
        let debtor = entry["debtor"].as_u64().unwrap();
        assert!(entry["tick"].as_u64().unwrap() > ticks(&freed, debtor)[0]);
        assert!(entry["rest"].as_u64().unwrap() > 0);
    }
    // With classes, and parole only for the lowest: the unruly one, of
    // normal security for the incident, is not even heard.
    let classes = Security {
        high_counts: 3,
        work_up_to: SecurityClass::Normal,
        parole_up_to: SecurityClass::Low,
    };
    let classed = run_for(&f, conduct(Some(classes)), 24, 70);
    assert!(ticks(&acts(&classed, "parole_denied"), unruly).is_empty());
    assert!(ticks(&acts(&classed, "paroled"), unruly).is_empty());
    assert!(!acts(&classed, "paroled").is_empty());
    let during = run_for(&f, conduct(Some(classes)), 24, 36);
    assert_eq!(
        during.security_class(PersonId(unruly)),
        SecurityClass::Normal
    );
    let clean = debtors(&acts(&classed, "paroled"))[0];
    assert_eq!(during.security_class(PersonId(clean)), SecurityClass::Low);

    // Somebody who tried to escape is of high security and counts as three
    // among the crowd. The court tries one after another, so the last
    // taken is held with three others: six for the one officer, and at
    // five everybody breaks out. Counted as one, there are never five.
    let last = *held.last().unwrap();
    let f = marking(&f, &[last]);
    let crowd = |security: Option<Security>| Conduct {
        escape: Some(Escape {
            who: MARKED,
            ..ONCE
        }),
        reckoning: Some(Reckoning {
            base_chance: 0,
            breakout_at: Some(5),
            ..RECKON
        }),
        inside: Some(Inside {
            security,
            ..Inside::default()
        }),
        ..QUIET
    };
    let counted = run_for(&f, crowd(Some(classes)), 24, 76);
    assert_eq!(ticks(&acts(&counted, "escape_failed"), last).len(), 1);
    assert!(
        !acts(&counted, "escaped").is_empty(),
        "no breakout: {:?}",
        listed(&counted, "prosecuted")
            .iter()
            .map(|e| format!("{}:{}@{}", e["debtor"], e["act"], e["tick"]))
            .collect::<Vec<_>>()
    );
    let uncounted = run_for(&f, crowd(None), 24, 76);
    assert_eq!(ticks(&acts(&uncounted, "escape_failed"), last).len(), 1);
    assert!(acts(&uncounted, "escaped").is_empty());
    // Bounded.
    refused(
        &f,
        conduct(Some(Security {
            high_counts: 0,
            ..classes
        })),
    );
    let mut wrong = conduct(None);
    wrong.inside.as_mut().unwrap().parole = Some(Parole { after_ppm: 0 });
    refused(&f, wrong);
}

/// Members of one organization held together back each other and go
/// together; members of organizations hostile to each other fight.
#[test]
fn gangs_inside_back_their_own_and_fight_their_enemies() {
    use fde_core::world::AssaultHarm;
    use inside::*;
    use yard::*;
    let f = fixture();
    let plain = run_for(&f, QUIET, 24, 60);
    let held = debtors(&acts(&plain, "detained"));
    // The steward, Person 3, belongs to the market's organization, 2.
    assert!(held.len() > 3 && held.contains(&3), "{held:?}");
    let others: Vec<u64> = held.iter().copied().filter(|id| *id != 3).collect();
    let (ally, rivals) = (others[0], &others[1..3]);
    let f = enlisting(&enlisting(&f, &[ally], 2, 1), rivals, 1, 2);
    // Backing: 80 alone is under the 90 it takes to dare; with one other
    // member held it is 100. The first away takes the other along.
    let backing = Conduct {
        escape: Some(ONCE),
        reckoning: Some(Reckoning {
            base_chance: 80,
            dare_at: 90,
            ..RECKON
        }),
        inside: Some(Inside {
            gangs: Some(Gangs {
                chance_per_member: 20,
                max_bonus: 20,
                fight_every: None,
                fight: None,
                added_ticks: 0,
                joins: None,
                forms: None,
                second: None,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let together = run_for(&f, backing, 24, 60);
    let out = debtors(&acts(&together, "escaped"));
    assert!(!out.is_empty(), "no gang got away");
    let gang = |person: u64| {
        f.scenario.world.people()[&PersonId(person)]
            .relations
            .membership
    };
    for debtor in &out {
        let fellows = held
            .iter()
            .filter(|other| *other != debtor && gang(**other) == gang(*debtor))
            .count();
        assert!(
            gang(*debtor).is_some() && fellows > 0,
            "{debtor} went alone"
        );
    }
    assert!(!acts(&together, "followed").is_empty(), "nobody went along");
    // Fights: every 4 ticks each attacks somebody of the other side.
    let fighting = Conduct {
        inside: Some(Inside {
            gangs: Some(Gangs {
                chance_per_member: 0,
                max_bonus: 0,
                fight_every: Some(4),
                fight: Some(Hurt {
                    severity: 20,
                    heal_ticks: 4,
                }),
                added_ticks: 2,
                joins: None,
                forms: None,
                second: None,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let feud = run_for(&f, fighting, 24, 120);
    let fights = acts(&feud, "fight");
    assert!(!fights.is_empty(), "nobody fought");
    for entry in &fights {
        let (by, against) = (
            entry["debtor"].as_u64().unwrap(),
            entry["against"].as_u64().unwrap(),
        );
        assert!(gang(by).is_some() && gang(against).is_some());
        assert_ne!(gang(by), gang(against));
    }
    assert!(feud.world().assaults().iter().all(|receipt| {
        receipt.input.harm
            == AssaultHarm::Injure {
                severity: 20,
                heal_ticks: 4,
            }
    }));
    assert_eq!(feud.world().assaults().len(), fights.len());
    // Whoever fought is held longer than somebody who belongs nowhere.
    let (before, after) = (stays(&plain), stays(&feud));
    let fighter = debtors(&fights)
        .into_iter()
        .find(|debtor| after.contains_key(debtor) && before.contains_key(debtor))
        .expect("a fighter was let go");
    assert!(after[&fighter] > before[&fighter]);
    // Bounded: a fight has a time and a harm, or there is none.
    let mut wrong = fighting;
    wrong.inside.as_mut().unwrap().gangs.as_mut().unwrap().fight = None;
    refused(&f, wrong);
}

/// A guard taken along is somebody too: by their own character they may
/// get away, fight the captor, resent them afterwards and treat them
/// harder, leave the police, or come back serving the captor's
/// organization from inside it.
#[test]
fn a_hostage_gets_away_fights_back_resents_leaves_or_is_turned() {
    use fde_core::world::AssaultHarm;
    use inside::*;
    use yard::*;
    let f = fixture();
    let court = court_of(&f);
    let no_pursuit = Escape {
        recaptured_after: None,
        ..NO_ESCAPE
    };
    let conduct = |own: HostageOwn, escape: Escape, inside: Option<Inside>| Conduct {
        escape: Some(escape),
        reckoning: Some(Reckoning {
            violence: Some(Violence {
                hostage: Some(GuardHostage {
                    who: EVERYBODY,
                    // Long enough at large for the guard to be turned.
                    slows_pursuit: 8,
                    free_after: None,
                    ransom: None,
                    own: Some(own),
                }),
                ..HARM
            }),
            ..BREAKOUT
        }),
        inside,
        ..QUIET
    };
    let seized = |runtime: &Runtime| {
        let rows = acts(runtime, "guard_seized");
        assert!(!rows.is_empty(), "no guard was taken along");
        (
            rows[0]["by"].as_u64().unwrap(),
            rows[0]["guard"].as_u64().unwrap(),
            rows[0]["tick"].as_u64().unwrap(),
        )
    };
    let member = |runtime: &Runtime, guard: u64| {
        runtime.world().institutions().organizations[&court]
            .members
            .iter()
            .any(|row| row.person == PersonId(guard) && row.left.is_none())
    };
    let hurt = Hurt {
        severity: 20,
        heal_ticks: 4,
    };

    // Gets away, at a chance of 100 the first turn held.
    let away = HostageOwn {
        escape: Some(OwnEscape {
            who: EVERYBODY,
            chance: 100,
            per_period: 0,
        }),
        ..HostageOwn::default()
    };
    let run_away = run(&f, conduct(away, no_pursuit, None), 40);
    let (_, guard, at) = seized(&run_away);
    let out = acts(&run_away, "hostage_escaped");
    assert_eq!(out[0]["guard"], guard);
    assert!(out[0]["tick"].as_u64().unwrap() > at);
    assert!(member(&run_away, guard));
    // At a chance of 0 that grows by nothing they never do.
    let stuck = HostageOwn {
        escape: Some(OwnEscape {
            who: EVERYBODY,
            chance: 0,
            per_period: 0,
        }),
        ..HostageOwn::default()
    };
    let held = run(&f, conduct(stuck, no_pursuit, None), 40);
    assert!(acts(&held, "hostage_escaped").is_empty());
    assert!(!held.captives().is_empty());

    // Fights back once: winning hurts the captor and frees the guard,
    // losing gets the guard hurt and they stay held.
    let fighting = |chance: u8| HostageOwn {
        fight: Some(OwnFight {
            who: EVERYBODY,
            chance,
            hurt,
        }),
        ..HostageOwn::default()
    };
    let won = run(&f, conduct(fighting(100), no_pursuit, None), 40);
    let (by, guard, _) = seized(&won);
    let fought = acts(&won, "hostage_fought");
    assert_eq!(
        (&fought[0]["guard"], &fought[0]["won"]),
        (&json!(guard), &json!(true))
    );
    assert!(won.world().assaults().iter().any(|receipt| {
        receipt.input.attacker == PersonId(guard)
            && receipt.input.victim == PersonId(by)
            && matches!(receipt.input.harm, AssaultHarm::Injure { severity: 20, .. })
    }));
    // Free from then on, unless taken again in a later breakout.
    let fought_at = fought[0]["tick"].as_u64().unwrap();
    assert!(
        won.captives()
            .get(&PersonId(guard))
            .is_none_or(|captive| captive.since.get() > fought_at)
    );
    let lost = run(&f, conduct(fighting(0), no_pursuit, None), 40);
    let (by, guard, _) = seized(&lost);
    let fought: Vec<_> = acts(&lost, "hostage_fought")
        .into_iter()
        .filter(|entry| entry["guard"] == guard)
        .collect();
    assert_eq!(fought.len(), 1, "{fought:?}");
    assert_eq!(fought[0]["won"], false);
    assert!(lost.world().assaults().iter().any(|receipt| {
        receipt.input.attacker == PersonId(by)
            && receipt.input.victim == PersonId(guard)
            && matches!(receipt.input.harm, AssaultHarm::Injure { .. })
    }));
    assert!(lost.captives().contains_key(&PersonId(guard)));

    // Freed, the guard resents the captor, who is treated harder when held
    // again: a term 8 ticks longer.
    let bitter = HostageOwn {
        resents: 50,
        harder: Some(Harder {
            at: 40,
            added_ticks: 8,
            solitary_ticks: 0,
        }),
        ..HostageOwn::default()
    };
    let back = run(&f, conduct(bitter, NO_ESCAPE, None), 80);
    let (by, guard, _) = seized(&back);
    assert!(back.world().regard(PersonId(guard), PersonId(by)).hostility >= 50);
    let harder = acts(&back, "treated_harder");
    // Each captor of a guard, and nobody else, by that guard.
    assert!(debtors(&harder).contains(&by), "{harder:?}");
    let captors = acts(&back, "guard_seized");
    for entry in &harder {
        assert!(
            captors
                .iter()
                .any(|taken| taken["by"] == entry["debtor"] && taken["guard"] == entry["guard"]),
            "{entry}"
        );
    }
    assert_eq!(harder[0]["guard"], guard);
    let mild = HostageOwn {
        resents: 30,
        ..bitter
    };
    let even = run(&f, conduct(mild, NO_ESCAPE, None), 80);
    assert!(acts(&even, "treated_harder").is_empty());
    let story = |runtime: &Runtime| -> Vec<String> {
        listed(runtime, "prosecuted")
            .iter()
            .filter(|e| e["debtor"] == by)
            .map(|e| format!("{}:{}@{}", e["case"], e["act"], e["tick"]))
            .collect()
    };
    assert!(
        // The court acts every 4 ticks, so 8 more show as 8.
        stays(&back)[&by] >= stays(&even)[&by] + 8,
        "{:?}\n{:?}",
        story(&back),
        story(&even)
    );

    // Freed after being held long enough, the guard leaves the police.
    let leaving = HostageOwn {
        leaves: Some(Leaves {
            who: EVERYBODY,
            held_at_least: 4,
        }),
        ..HostageOwn::default()
    };
    let gone = run(&f, conduct(leaving, NO_ESCAPE, None), 80);
    let (_, guard, _) = seized(&gone);
    let left = acts(&gone, "guard_left");
    assert_eq!(left[0]["guard"], guard);
    assert!(!member(&gone, guard));
    assert!(
        gone.world()
            .departure_receipts()
            .iter()
            .any(|receipt| receipt.input.subject == PersonId(guard))
    );

    // Turned: a captor of an organization sends the guard back belonging
    // to it in secret. As an insider they see to it that searches find
    // nothing on its members.
    // Twelve people: the last two who belong nowhere become guards, so
    // that somebody works beside the one turned; the others who belong
    // nowhere join the market's organization, the ring.
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let (ringed, recruits) = free.split_at(free.len() - 2);
    let ring = OrganizationId(2);
    let f = joining(&enlisting(&f, ringed, ring.0, 1), recruits, court.0);
    // Whoever holds the office lives where the two guards do and is nobody
    // to turn, so that somebody beside them is left to tell of them.
    let f = edited(&f, |raw| {
        raw["people"]["4"]["relations"]["residence"] =
            raw["people"][recruits[0].to_string()]["relations"]["residence"].clone();
        for (person, discipline) in [(4, 50), (recruits[0], -50), (recruits[1], -50)] {
            raw["people"][person.to_string()]["traits"]["discipline"] = json!(discipline);
        }
    });
    let turning = HostageOwn {
        turned: Some(Turned {
            who: LeaderGate {
                at_most: Some(-1),
                ..EVERYBODY
            },
            after_ticks: 4,
            loyalty: 80,
            main_cut: 50,
        }),
        ..HostageOwn::default()
    };
    let searched = |insiders: Option<Insiders>| Inside {
        contraband: Some(Contraband {
            who: EVERYBODY,
            after_ticks: 4,
            chance_bonus: 0,
            search_every: 4,
            find_chance: 100,
            added_ticks: 0,
            goods: None,
        }),
        insiders,
        ..Inside::default()
    };
    let helping = Some(Insiders {
        blind: true,
        chance_bonus: 0,
    });
    let allied = |inside: Inside, allegiance: Option<Allegiance>, ticks: u32| {
        let mut profile = prosecuting(&f, 24);
        profile.conduct = Some(conduct(turning, NO_ESCAPE, Some(inside)));
        let mut lender = lender(&f, 1_000_000, 0);
        lender.loan = q(12_000);
        lender.recovery = Some(profile.id.clone());
        let runtime =
            run_table(&f, vec![lender], vec![profile], (vec![], allegiance), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let turned = |runtime: &Runtime| {
        let rows = acts(runtime, "hostage_turned");
        assert!(!rows.is_empty(), "no guard was turned");
        (
            rows[0]["guard"].as_u64().unwrap(),
            rows[0]["tick"].as_u64().unwrap(),
        )
    };
    let allegiance = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    // Searches find tools while no guard is an insider, and nothing on
    // the ring's people while one is on duty.
    let finds = |runtime: &Runtime| -> Vec<(u64, u64)> {
        acts(runtime, "contraband_found")
            .iter()
            .map(|entry| {
                (
                    entry["tick"].as_u64().unwrap(),
                    entry["debtor"].as_u64().unwrap(),
                )
            })
            .collect()
    };
    let open = allied(searched(None), None, 100);
    let (_, at) = turned(&open);
    assert!(
        finds(&open).iter().any(|(tick, _)| *tick > at),
        "nothing was found after a guard came back: {:?}",
        finds(&open)
    );
    let served = allied(searched(helping), None, 100);
    let (guard, at) = turned(&served);
    let secret = served
        .world()
        .affiliation(PersonId(guard), ring)
        .expect("the guard belongs to the ring besides");
    assert!(secret.secret && secret.loyalty == 80 && secret.known_to.is_empty());
    assert_eq!(served.world().loyalty(PersonId(guard), None), 50);
    assert!(member(&served, guard));
    assert!(
        finds(&served).len() < finds(&open).len(),
        "{:?} against {:?}",
        finds(&served),
        finds(&open)
    );
    assert!(
        acts(&served, "contraband")
            .iter()
            .any(|entry| entry["tick"].as_u64().unwrap() > at)
    );
    // Nobody looks closer where the table has nothing on it.
    assert!(
        served
            .events()
            .iter()
            .all(|event| event.kind != "regime_allegiance")
    );

    // What shows of it makes the guards beside them look closer: found
    // out, told, expelled, tried, and with nowhere else to go the ring is
    // now where they belong.
    let pair = (court.min(ring), court.max(ring));
    let strict = Allegiance {
        seats: None,
        credit: None,
        extract: None,
        gain: None,
        ear: None,
        clique: None,
        inquiry: None,
        recovers: None,
        own: vec![],
        protected: vec![],
        forbidden: vec![pair],
        suspicion: 60,
        scrutiny_at: 50,
        find_chance: 100,
        report_ticks: 4,
        silence: None,
        expels: true,
        tried: Some(6),
        defect_margin: None,
        distrust: 0,
        terms: vec![],
        punish: None,
        divided: None,
        plant: None,
        feud: None,
        kinds: None,
        moves: None,
        breakaway: None,
        takeover: None,
        controlled: None,
    };
    let exposed = allied(searched(helping), Some(strict.clone()), 140);
    turned(&exposed);
    let found = allegiance(&exposed, "found_out");
    assert!(
        !found.is_empty(),
        "nobody found an insider out: {:?}",
        exposed.world().institutions().organizations[&court].members
    );
    let out = allegiance(&exposed, "expelled");
    assert!(!out.is_empty(), "nobody was expelled");
    let guard = out[0]["person"].as_u64().unwrap();
    let at = |rows: &[serde_json::Value]| {
        rows.iter()
            .find(|entry| entry["person"] == guard)
            .map(|entry| entry["tick"].as_u64().unwrap())
            .expect("an act about the expelled guard")
    };
    let told = allegiance(&exposed, "reported");
    assert!(at(&told) >= at(&found) + 4);
    assert!(at(&out) >= at(&told));
    assert!(!member(&exposed, guard));
    assert!(at(&allegiance(&exposed, "defected")) >= at(&out));
    assert_eq!(
        exposed.world().people()[&PersonId(guard)]
            .relations
            .membership,
        Some(ring)
    );
    assert!(
        exposed
            .world()
            .justice()
            .cases
            .values()
            .any(|case| case.id.starts_with("treason:") && case.subject == PersonId(guard))
    );

    // Whoever is found out may kill the one who knows before they tell:
    // the secret is kept.
    let deadly = Allegiance {
        silence: Some(Silence {
            who: EVERYBODY,
            chance: 100,
        }),
        report_ticks: 8,
        ..strict.clone()
    };
    let kept = allied(searched(helping), Some(deadly), 140);
    turned(&kept);
    let silenced = allegiance(&kept, "silenced");
    assert!(!silenced.is_empty(), "nobody was silenced");
    let guard = silenced[0]["person"].as_u64().unwrap();
    let victim = PersonId(silenced[0]["victim"].as_u64().unwrap());
    assert!(matches!(
        kept.world().people()[&victim].life,
        fde_core::people::LifeState::Dead { .. }
    ));
    assert!(kept.world().assaults().iter().any(|receipt| {
        receipt.input.attacker == PersonId(guard)
            && receipt.input.victim == victim
            && receipt.input.harm == AssaultHarm::Kill
    }));
    // The one who knew never told.
    assert!(
        allegiance(&kept, "reported")
            .iter()
            .all(|entry| entry["by"] != victim.0)
    );

    // More loyal to the ring by the declared margin, the guard goes over
    // on their own.
    let free = Allegiance {
        forbidden: vec![],
        suspicion: 0,
        find_chance: 0,
        expels: false,
        tried: None,
        defect_margin: Some(20),
        ..strict
    };
    let over = allied(searched(None), Some(free), 100);
    let (guard, _) = turned(&over);
    assert_eq!(allegiance(&over, "defected")[0]["person"], guard);
    assert!(!member(&over, guard));
    assert_eq!(
        over.world().people()[&PersonId(guard)].relations.membership,
        Some(ring)
    );
    assert_eq!(over.world().loyalty(PersonId(guard), None), 80);

    // Bounded.
    let f = fixture();
    refused(
        &f,
        conduct(
            HostageOwn {
                resents: 101,
                ..HostageOwn::default()
            },
            NO_ESCAPE,
            None,
        ),
    );
    refused(&f, conduct(fighting(101), NO_ESCAPE, None));
}

/// Somebody held who belongs nowhere joins the organization with most
/// members held with them, by character or once attacked; enough of them
/// together found one of their own. Either lasts after they are let go.
#[test]
fn people_inside_join_a_gang_or_found_one() {
    use inside::*;
    use yard::*;
    let f = fixture();
    let market = OrganizationId(2);
    let gangs = |joins: Option<GangJoin>, forms: Option<GangForm>| Conduct {
        inside: Some(Inside {
            gangs: Some(Gangs {
                chance_per_member: 0,
                max_bonus: 0,
                fight_every: None,
                fight: None,
                added_ticks: 0,
                joins,
                forms,
                second: None,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let membership = |runtime: &Runtime, person: u64| {
        runtime.world().people()[&PersonId(person)]
            .relations
            .membership
    };
    // By character: whoever is held with the steward, Person 3 of the
    // market's organization, joins it.
    let joining = GangJoin {
        who: EVERYBODY,
        attacked: false,
        at_least: 1,
        loyalty: None,
    };
    let joined = run_for(&f, gangs(Some(joining), None), 24, 100);
    let rows = acts(&joined, "joined_gang");
    assert!(!rows.is_empty(), "nobody joined");
    // They begin at what the world declares for it, or at the ordinary
    // full: what somebody feels belongs to the membership (A14, step 2).
    let declared = GangJoin {
        loyalty: Some(60),
        ..joining
    };
    let cooler = run_for(&f, gangs(Some(declared), None), 24, 100);
    let cool = acts(&cooler, "joined_gang");
    assert_eq!(debtors(&cool), debtors(&rows));
    for (runtime, rows, felt) in [(&joined, &rows, 100), (&cooler, &cool, 60)] {
        for entry in rows {
            let person = PersonId(entry["debtor"].as_u64().unwrap());
            assert_eq!(runtime.world().loyalty(person, None), felt);
        }
        assert!(
            runtime
                .world()
                .join_receipts()
                .iter()
                .all(|receipt| receipt.input.loyalty == Some(felt).filter(|felt| *felt < 100))
        );
    }
    let over = GangJoin {
        loyalty: Some(101),
        ..joining
    };
    refused(&f, gangs(Some(over), None));
    for entry in &rows {
        let person = entry["debtor"].as_u64().unwrap();
        assert_eq!(entry["organization"], market.0);
        assert!(
            f.scenario.world.people()[&PersonId(person)]
                .relations
                .membership
                .is_none()
        );
        // It lasts.
        assert_eq!(membership(&joined, person), Some(market));
    }
    assert_eq!(joined.world().join_receipts().len(), rows.len());
    assert!(!acts(&joined, "released").is_empty());
    // Somebody who is the market's in secret already does not join it
    // besides: they stay what they are.
    let agent = rows[0]["debtor"].as_u64().unwrap();
    let mut secretly = Fixture {
        scenario: f.scenario.clone(),
        market: f.market,
        court: f.court,
    };
    secretly
        .scenario
        .world
        .affiliate(fde_core::world::AffiliateInput {
            subject: PersonId(agent),
            organization: market,
            secret: true,
            loyalty: 70,
        })
        .unwrap();
    let kept = run_for(&secretly, gangs(Some(joining), None), 24, 100);
    assert!(!debtors(&acts(&kept, "joined_gang")).contains(&agent));
    assert_eq!(membership(&kept, agent), None);
    assert!(
        kept.world()
            .affiliation(PersonId(agent), market)
            .is_some_and(|row| row.secret)
    );
    // Nobody within the bounds, nobody attacked: nobody joins.
    let aloof = GangJoin {
        who: NOBODY,
        attacked: true,
        ..joining
    };
    let none = run_for(&f, gangs(Some(aloof), None), 24, 100);
    assert!(acts(&none, "joined_gang").is_empty());
    // Hurt when taken, they join for protection.
    let mut hurt = gangs(Some(aloof), None);
    hurt.resistance = Some(Resistance {
        who: EVERYBODY,
        delay_ticks: 4,
        added_ticks: 0,
        draw: Some(ResistDraw {
            chance: 0,
            per_officer: 0,
            tries: 1,
            injury: Some(Hurt {
                severity: 20,
                heal_ticks: 4,
            }),
        }),
    });
    let protected = run_for(&f, hurt, 24, 100);
    assert!(
        !acts(&protected, "joined_gang").is_empty(),
        "nobody joined for protection"
    );

    // Two who belong nowhere, held together, found one of their own.
    let forming = GangForm {
        who: EVERYBODY,
        at_least: 2,
        rival: 0,
    };
    let formed = run_for(&f, gangs(None, Some(forming)), 24, 100);
    let rows = acts(&formed, "gang_formed");
    assert!(!rows.is_empty(), "no gang was founded");
    let receipt = &formed.world().foundings()[0];
    assert_eq!(rows[0]["organization"], receipt.organization.0);
    assert!(receipt.input.founders.len() >= 2);
    assert!(
        !f.scenario
            .world
            .institutions()
            .organizations
            .contains_key(&receipt.organization)
    );
    for founder in &receipt.input.founders {
        assert_eq!(membership(&formed, founder.0), Some(receipt.organization));
    }
    // With both rules, later ones join what the first founded or the
    // steward's.
    let both = run_for(&f, gangs(Some(joining), Some(forming)), 24, 100);
    assert!(!acts(&both, "joined_gang").is_empty() || !acts(&both, "gang_formed").is_empty());
    // Bounded.
    refused(
        &f,
        gangs(
            Some(GangJoin {
                at_least: 0,
                ..joining
            }),
            None,
        ),
    );
    refused(
        &f,
        gangs(
            None,
            Some(GangForm {
                at_least: 1,
                ..forming
            }),
        ),
    );
}

/// A jail has blocks, a solitary block of its own size and a routine of
/// the day. A search is of one block at a time, people meet only in their
/// block or where the routine brings everybody together, digging is for
/// when they are locked in and work for the hours of work.
#[test]
fn a_jail_has_blocks_a_solitary_block_and_a_routine_of_the_day() {
    use inside::*;
    use yard::*;
    let f = fixture();
    let places = |routine: Option<Routine>| Places {
        blocks: 2,
        block_places: 4,
        solitary_places: 1,
        routine,
    };
    let tools = Contraband {
        who: EVERYBODY,
        after_ticks: 4,
        chance_bonus: 0,
        search_every: 4,
        find_chance: 100,
        added_ticks: 0,
        goods: None,
    };
    let block = |runtime: &Runtime, person: u64| -> u64 {
        acts(runtime, "housed")
            .iter()
            .find(|entry| entry["debtor"] == person)
            .unwrap_or_else(|| panic!("{person} was given no block"))["block"]
            .as_u64()
            .unwrap()
    };
    // Each is given the emptier block, and a search is of one block.
    let searched = run_for(
        &f,
        Conduct {
            inside: Some(Inside {
                contraband: Some(tools),
                places: Some(places(None)),
                ..Inside::default()
            }),
            ..QUIET
        },
        24,
        80,
    );
    let held = debtors(&acts(&searched, "detained"));
    assert!(held.len() > 2);
    let blocks: std::collections::BTreeSet<u64> = held
        .iter()
        .map(|person| block(&searched, *person))
        .collect();
    assert_eq!(blocks.into_iter().collect::<Vec<_>>(), vec![0, 1]);
    let finds = acts(&searched, "contraband_found");
    assert!(!finds.is_empty());
    for entry in &finds {
        let (tick, person) = (
            entry["tick"].as_u64().unwrap(),
            entry["debtor"].as_u64().unwrap(),
        );
        assert_eq!((tick / 4) % 2, block(&searched, person), "{entry}");
    }
    assert!(
        searched
            .custody()
            .values()
            .all(|record| record.block.is_none_or(|block| block < 2))
    );
    // The blocks take turns by the searches made, whatever the interval:
    // searched every 2 ticks by a regime that acts every 4, both blocks
    // are still searched.
    let often = run_for(
        &f,
        Conduct {
            inside: Some(Inside {
                contraband: Some(Contraband {
                    search_every: 2,
                    ..tools
                }),
                places: Some(places(None)),
                ..Inside::default()
            }),
            ..QUIET
        },
        24,
        80,
    );
    let found: std::collections::BTreeSet<u64> = acts(&often, "contraband_found")
        .iter()
        .map(|entry| block(&often, entry["debtor"].as_u64().unwrap()))
        .collect();
    assert_eq!(found.into_iter().collect::<Vec<_>>(), vec![0, 1]);

    // One place in solitary: while it is taken nobody else goes there.
    let alone = Solitary {
        ticks: 1_000,
        for_misconduct: false,
        for_failed_escape: false,
        for_contraband: true,
    };
    let full = run_for(
        &f,
        Conduct {
            inside: Some(Inside {
                contraband: Some(tools),
                solitary: Some(alone),
                places: Some(places(None)),
                ..Inside::default()
            }),
            ..QUIET
        },
        24,
        80,
    );
    // One at a time: the next goes there only once the one before is out.
    let (put, out) = (acts(&full, "solitary"), acts(&full, "released"));
    assert!(!put.is_empty());
    for pair in put.windows(2) {
        let before = pair[0]["debtor"].as_u64().unwrap();
        let freed = ticks(&out, before);
        assert!(
            freed
                .first()
                .is_some_and(|freed| *freed <= pair[1]["tick"].as_u64().unwrap()),
            "{pair:?}"
        );
    }
    assert!(!acts(&full, "solitary_full").is_empty());

    // Work is for the hours of work: the second half of a day of 8 ticks.
    let day = Routine {
        day_ticks: 8,
        yard: None,
        work: Some((4, 8)),
    };
    let working = |routine: Option<Routine>| Conduct {
        inside: Some(Inside {
            work: Some(PrisonWork {
                employer: f.market,
                wage: q(400),
                share_ppm: 0,
                refuses: None,
                workshop: None,
            }),
            places: Some(places(routine)),
            ..Inside::default()
        }),
        ..QUIET
    };
    let by_day = run_for(&f, working(Some(day)), 24, 80);
    let worked = acts(&by_day, "worked");
    assert!(!worked.is_empty());
    assert!(
        worked
            .iter()
            .all(|entry| entry["tick"].as_u64().unwrap() % 8 == 4)
    );
    let always = run_for(&f, working(None), 24, 80);
    assert!(acts(&always, "worked").len() > worked.len());

    // People of hostile organizations fight only where they meet: in their
    // block, or in the yard.
    let plain = run_for(&f, QUIET, 24, 60);
    let others: Vec<u64> = debtors(&acts(&plain, "detained"))
        .into_iter()
        .filter(|id| *id != 3)
        .collect();
    let feud = enlisting(&enlisting(&f, &others[..1], 2, 1), &others[1..], 1, 2);
    let fighting = |routine: Option<Routine>| Conduct {
        inside: Some(Inside {
            gangs: Some(Gangs {
                chance_per_member: 0,
                max_bonus: 0,
                fight_every: Some(4),
                fight: Some(Hurt {
                    severity: 20,
                    heal_ticks: 4,
                }),
                added_ticks: 0,
                joins: None,
                forms: None,
                second: None,
            }),
            places: Some(places(routine)),
            ..Inside::default()
        }),
        ..QUIET
    };
    let apart = run_for(&feud, fighting(None), 24, 100);
    let fights = acts(&apart, "fight");
    for entry in &fights {
        assert_eq!(
            block(&apart, entry["debtor"].as_u64().unwrap()),
            block(&apart, entry["against"].as_u64().unwrap()),
            "{entry}"
        );
    }
    let yard = Routine {
        day_ticks: 8,
        yard: Some((0, 8)),
        work: None,
    };
    let mixed = run_for(&feud, fighting(Some(yard)), 24, 100);
    assert!(acts(&mixed, "fight").len() > fights.len());
    assert!(acts(&mixed, "fight").iter().any(|entry| {
        block(&mixed, entry["debtor"].as_u64().unwrap())
            != block(&mixed, entry["against"].as_u64().unwrap())
    }));

    // Bounded.
    let wrong = |places: Places| Conduct {
        inside: Some(Inside {
            places: Some(places),
            ..Inside::default()
        }),
        ..QUIET
    };
    refused(
        &f,
        wrong(Places {
            blocks: 0,
            ..places(None)
        }),
    );
    refused(
        &f,
        wrong(Places {
            block_places: 0,
            ..places(None)
        }),
    );
    refused(
        &f,
        wrong(places(Some(Routine {
            day_ticks: 8,
            yard: Some((4, 9)),
            work: None,
        }))),
    );
    refused(
        &f,
        wrong(places(Some(Routine {
            day_ticks: 8,
            yard: Some((0, 6)),
            work: Some((4, 8)),
        }))),
    );
}

/// More helpers: the jail's own account, somebody's account at a place,
/// and goods put into an account before the run.
mod store {
    use super::*;
    use fde_core::economy::AccountId;

    pub const FUEL: ResourceId = ResourceId(3);
    pub const PARTS: ResourceId = ResourceId(4);
    pub const POWER: ResourceId = ResourceId(5);

    /// The court's own account.
    pub fn jail(f: &Fixture) -> AccountId {
        let court = AccountOwner::Organization(court_of(f));
        f.scenario
            .world
            .economy()
            .accounts
            .values()
            .find(|account| account.owner == court)
            .expect("the court has an account")
            .id
    }

    /// The account `person` keeps where `beside` is.
    pub fn account_at(f: &Fixture, person: u64, beside: AccountId) -> AccountId {
        let accounts = &f.scenario.world.economy().accounts;
        let place = accounts[&beside].location;
        accounts
            .values()
            .find(|account| {
                account.owner == AccountOwner::Person(PersonId(person)) && account.location == place
            })
            .expect("an account at that place")
            .id
    }

    pub fn stocked(f: &Fixture, account: AccountId, resource: ResourceId, amount: i64) -> Fixture {
        let mut scenario = f.scenario.clone();
        scenario
            .world
            .inject_resource(account, resource, q(amount), "test stock")
            .unwrap();
        Fixture {
            scenario,
            market: f.market,
            court: f.court,
        }
    }

    pub fn held(runtime: &Runtime, account: AccountId, resource: ResourceId) -> i64 {
        runtime.world().economy().accounts[&account]
            .balances
            .get(&resource)
            .map_or(0, |balance| balance.available.scaled())
    }
}

/// Contraband is goods: somebody of the prisoner's organization brings it
/// to the jail from their own account, a search takes it to the jail's
/// account, and a bribe goes to the officer who searches instead.
#[test]
fn contraband_is_goods_smuggled_in_taken_when_found_or_kept_by_a_bribe() {
    use inside::*;
    use store::*;
    use yard::*;
    let f = fixture();
    let plain = run_for(&f, QUIET, 40, 60);
    let held_people = debtors(&acts(&plain, "detained"));
    let prisoner = *held_people.iter().find(|id| **id != 3).unwrap();
    // The prisoner is of the generator's organization, whose Person 1
    // keeps three spare parts and some fuel where the jail is.
    let f = joining(&f, &[prisoner], 1);
    let jail = jail(&f);
    let visitor = account_at(&f, 1, jail);
    let f = stocked(&stocked(&f, visitor, PARTS, 3_000), visitor, FUEL, 2_000);
    let cell = account_at(&f, prisoner, jail);
    let conduct = |search_every: u64, bribe: Option<Good>| Conduct {
        escape: Some(ONCE),
        inside: Some(Inside {
            store: Some(jail),
            contraband: Some(Contraband {
                who: EVERYBODY,
                after_ticks: 4,
                chance_bonus: 0,
                search_every,
                find_chance: 100,
                added_ticks: 0,
                goods: Some(Smuggling {
                    tool: Some(Good {
                        resource: PARTS,
                        amount: q(1_000),
                    }),
                    bribe,
                    weapon: None,
                }),
            }),
            tunnel: Some(Tunnel {
                dig_ticks: 8,
                find_chance: 0,
                with: 0,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    // Never searched: only who has somebody to bring it gets a tool, it
    // is the visitor's part, and with it they dig their way out.
    let dug = run_for(&f, conduct(1_000, None), 40, 60);
    let got = acts(&dug, "contraband");
    assert_eq!(debtors(&got), vec![prisoner], "{got:?}");
    assert_eq!(
        (&got[0]["kind"], &got[0]["from"]),
        (&json!("tool"), &json!(1))
    );
    assert_eq!(held(&dug, cell, PARTS), 1_000);
    assert_eq!(held(&dug, visitor, PARTS), 2_000);
    assert_eq!(debtors(&acts(&dug, "tunnelled")), vec![prisoner]);
    // Searched: the part goes to the jail's account, and the visitor
    // brings another while they have one.
    let searched = run_for(&f, conduct(4, None), 40, 80);
    let found = acts(&searched, "contraband_found");
    assert!(!found.is_empty());
    assert_eq!(debtors(&found), vec![prisoner]);
    assert_eq!(held(&searched, jail, PARTS), 1_000 * found.len() as i64);
    // Nothing is made or lost on the way: what the visitor had is with
    // the visitor, the prisoner or the jail.
    let of_three = |run: &Runtime, resource| {
        held(run, visitor, resource) + held(run, cell, resource) + held(run, jail, resource)
    };
    assert_eq!(of_three(&searched, PARTS), 3_000);
    assert_eq!(of_three(&dug, PARTS), 3_000);
    assert!(acts(&searched, "contraband").len() <= 3);
    assert!(acts(&searched, "tunnelled").is_empty());
    // With something to bribe the officer with, the search finds nothing
    // and the officer has it.
    let bribe = Good {
        resource: FUEL,
        amount: q(1_000),
    };
    let bribed = run_for(&f, conduct(4, Some(bribe)), 40, 80);
    let paid = acts(&bribed, "bribed");
    assert!(!paid.is_empty(), "nobody was bribed");
    let officer = paid[0]["officer"].as_u64().unwrap();
    assert_eq!(
        held(&bribed, account_at(&f, officer, jail), FUEL),
        1_000 * paid.len() as i64
    );
    // A search that was paid for finds nothing, so the first find comes
    // later than it did.
    let first = |run: &Runtime| {
        ticks(&acts(run, "contraband_found"), prisoner)
            .first()
            .copied()
    };
    let paid_at = ticks(&paid, prisoner);
    assert!(
        ticks(&acts(&bribed, "contraband_found"), prisoner)
            .iter()
            .all(|tick| !paid_at.contains(tick))
    );
    assert!(first(&bribed).is_none_or(|tick| Some(tick) > first(&searched)));
    assert_eq!(
        of_three(&bribed, FUEL) + held(&bribed, account_at(&f, officer, jail), FUEL),
        2_000
    );
    // Bounded: goods need the jail's account to go to.
    let mut homeless = conduct(4, None);
    homeless.inside.as_mut().unwrap().store = None;
    refused(&f, homeless);
    // And the account is one the world has.
    let mut nowhere = conduct(4, None);
    nowhere.inside.as_mut().unwrap().store = Some(AccountId(999_999));
    refused(&f, nowhere);
}

/// Work inside is production: the workshop's recipe uses up what it needs
/// from the workshop's account and the goods come out there; with nothing
/// to work with nobody works and nobody is paid.
#[test]
fn prison_work_is_production_at_the_workshop() {
    use fde_core::economy::RecipeId;
    use inside::*;
    use store::*;
    use yard::*;
    let f = fixture();
    let working = Conduct {
        inside: Some(Inside {
            work: Some(PrisonWork {
                employer: f.market,
                wage: q(400),
                share_ppm: 500_000,
                refuses: None,
                // The generator's recipe: fuel in, as much power out.
                workshop: Some(Workshop {
                    recipe: RecipeId(1),
                    quantity: q(1_000),
                    labor: q(1_000),
                }),
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    // No fuel at the workshop: nobody works, nobody is paid.
    let idle = run_for(&f, working, 24, 60);
    assert!(acts(&idle, "worked").is_empty());
    assert!(!acts(&idle, "work_idle").is_empty());
    assert_eq!(held(&idle, f.market, POWER), 0);
    // With fuel: each period of work uses up one fuel and makes one power.
    let fuelled = stocked(&f, f.market, FUEL, 6_000);
    let run = run_for(&fuelled, working, 24, 80);
    let worked = acts(&run, "worked");
    assert!(!worked.is_empty(), "nobody worked");
    let made = worked.len().min(6) as i64;
    assert_eq!(held(&run, f.market, POWER), 1_000 * made);
    assert_eq!(held(&run, f.market, FUEL), 6_000 - 1_000 * made);
    for entry in &worked {
        assert_eq!(
            (&entry["wage"], &entry["made"]),
            (&json!(400), &json!(1_000))
        );
    }
    // The fuel gone, the work stops.
    assert_eq!(worked.len(), 6, "{}", worked.len());
    assert!(!acts(&run, "work_idle").is_empty());
    // A wage the workshop cannot pay: nobody works for nothing, nothing
    // is used up and nothing is made.
    let mut unpaid = working;
    unpaid.inside.as_mut().unwrap().work.as_mut().unwrap().wage = q(1_000_000_000);
    let broke = run_for(&fuelled, unpaid, 24, 80);
    assert!(acts(&broke, "worked").is_empty());
    assert!(!acts(&broke, "work_unpaid").is_empty());
    assert_eq!(held(&broke, f.market, POWER), 0);
    assert_eq!(held(&broke, f.market, FUEL), 6_000);
}

/// A riot does damage: part of what the jail keeps is destroyed, places
/// are wrecked until repaired, the court's records may burn and people
/// inside are hurt or killed.
#[test]
fn a_riot_destroys_goods_wrecks_places_burns_records_and_hurts_people() {
    use fde_core::world::AssaultHarm;
    use inside::*;
    use store::*;
    use yard::*;
    let f = fixture();
    let court = court_of(&f);
    let jail = jail(&f);
    let f = stocked(&f, jail, PARTS, 10_000);
    let damage = RiotDamage {
        goods_ppm: 500_000,
        looted_ppm: 0,
        places: 2,
        repair: None,
        records_chance: 100,
        hurt_chance: 100,
        kill_chance: 0,
        hurt: Some(Hurt {
            severity: 20,
            heal_ticks: 4,
        }),
    };
    let table = |damage: Option<RiotDamage>, riot_at: u32| Conduct {
        escape: Some(NO_ESCAPE),
        inside: Some(Inside {
            store: Some(jail),
            places: Some(Places {
                blocks: 1,
                block_places: 6,
                solitary_places: 0,
                routine: None,
            }),
            unrest: Some(Unrest {
                per_guard: 1,
                per_over: 10,
                per_punishment: 0,
                per_hungry: 0,
                hungry_below: 0,
                calm: 0,
                riot_at,
                damage,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let conduct = |damage| table(damage, 30);
    let riot = run_for(&f, conduct(Some(damage)), 24, 60);
    let began = acts(&riot, "riot");
    assert!(!began.is_empty(), "no riot");
    let at = began[0]["tick"].as_u64().unwrap();
    // Half of the parts each riot.
    let riots = i64::from(riot.jails()[&court].riots);
    assert!(riots >= 1);
    assert!(held(&riot, jail, PARTS) <= 5_000);
    let lost = acts(&riot, "riot_damage");
    assert_eq!(
        (&lost[0]["resource"], &lost[0]["amount"]),
        (&json!(PARTS.0), &json!(5_000))
    );
    // Places wrecked and, with nothing to repair them, they stay so.
    assert_eq!(i64::from(riot.jails()[&court].wrecked), (2 * riots).min(6));
    // The court's records burn.
    assert!(!acts(&riot, "records_burned").is_empty());
    assert!(riot.court_records_lost().contains_key(&court));
    // Whoever is inside is hurt by somebody else inside.
    let hurt = acts(&riot, "riot_hurt");
    assert!(!hurt.is_empty(), "nobody was hurt in the riot");
    assert_eq!(hurt[0]["tick"], at);
    assert!(riot.world().assaults().iter().any(|receipt| {
        receipt.input.victim.0 == hurt[0]["debtor"].as_u64().unwrap()
            && receipt.input.attacker.0 == hurt[0]["by"].as_u64().unwrap()
            && matches!(receipt.input.harm, AssaultHarm::Injure { severity: 20, .. })
    }));
    // Each row is the victim's own: their case and their debt, and the
    // case the riot was told with apart.
    for entry in &hurt {
        let victim = PersonId(entry["debtor"].as_u64().unwrap());
        let case = &riot.world().justice().cases[entry["case"].as_str().unwrap()];
        assert_eq!(case.subject, victim, "{entry}");
        let id = entry["obligation"].as_u64().unwrap();
        let debt = riot
            .world()
            .obligations()
            .iter()
            .find(|debt| debt.id.0 == id)
            .unwrap();
        assert_eq!(
            debt.debtor_owner,
            fde_core::economy::AccountOwner::Person(victim),
            "{entry}"
        );
        assert!(entry["told_with"].is_string(), "{entry}");
    }
    // Part of what is lost is carried off, not destroyed: it is in what
    // the rioters keep there, and nothing is made or lost by it.
    let looting = RiotDamage {
        looted_ppm: 400_000,
        ..damage
    };
    let cells = |runtime: &Runtime| -> i64 {
        (1..=8u64)
            .map(|person| held(runtime, account_at(&f, person, jail), PARTS))
            .sum()
    };
    let before = cells(&riot);
    let looted = run_for(&f, conduct(Some(looting)), 24, 60);
    let (burnt, carried) = (acts(&looted, "riot_damage"), acts(&looted, "riot_looted"));
    assert_eq!(
        (
            &burnt[0]["amount"],
            &carried[0]["amount"],
            &carried[0]["resource"]
        ),
        (&json!(3_000), &json!(2_000), &json!(PARTS.0))
    );
    let sum = |rows: &[serde_json::Value]| -> i64 {
        rows.iter().map(|row| row["amount"].as_i64().unwrap()).sum()
    };
    assert_eq!(cells(&looted) - before, sum(&carried));
    assert_eq!(
        held(&looted, jail, PARTS),
        10_000 - sum(&burnt) - sum(&carried)
    );
    // The row is the taker's own: their case, with the case the riot was
    // told with beside it.
    let taker = carried[0]["debtor"].as_u64().unwrap();
    assert!(carried[0]["told_with"].is_string(), "{}", carried[0]);
    assert_eq!(
        looted.world().justice().cases[carried[0]["case"].as_str().unwrap()].subject,
        PersonId(taker)
    );
    assert!(
        carried
            .iter()
            .map(|row| row["debtor"].as_u64().unwrap())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            > 1
            || carried.len() == 1,
        "one person carried all of it off: {carried:?}"
    );
    assert!(held(&looted, account_at(&f, taker, jail), PARTS) >= 2_000);
    // A search finds it and it goes back to the jail's account.
    let mut searching = conduct(Some(looting));
    searching.inside.as_mut().unwrap().contraband = Some(Contraband {
        who: NOBODY,
        after_ticks: 4,
        chance_bonus: 0,
        search_every: 4,
        find_chance: 100,
        added_ticks: 0,
        goods: None,
    });
    let searched = run_for(&f, searching, 24, 60);
    let back = acts(&searched, "loot_found");
    assert!(!back.is_empty(), "no loot was found");
    let (burnt, carried) = (
        acts(&searched, "riot_damage"),
        acts(&searched, "riot_looted"),
    );
    assert_eq!(cells(&searched) - before, sum(&carried) - sum(&back));
    assert_eq!(
        held(&searched, jail, PARTS),
        10_000 - sum(&burnt) - sum(&carried) + sum(&back)
    );
    refused(
        &f,
        conduct(Some(RiotDamage {
            looted_ppm: 1_000_001,
            ..damage
        })),
    );
    // With no damage declared a riot is what it was.
    let mild = run_for(&f, conduct(None), 24, 60);
    assert!(!acts(&mild, "riot").is_empty());
    assert_eq!(held(&mild, jail, PARTS), 10_000);
    assert_eq!(mild.jails()[&court].wrecked, 0);
    assert!(mild.court_records_lost().is_empty());
    assert!(mild.world().assaults().is_empty());
    // Killed where the table says so.
    let deadly = RiotDamage {
        hurt_chance: 0,
        kill_chance: 100,
        records_chance: 0,
        ..damage
    };
    let fatal = run_for(&f, conduct(Some(deadly)), 24, 60);
    assert!(!acts(&fatal, "riot_killed").is_empty());
    assert!(fatal.court_records_lost().is_empty());
    // Repaired with goods from the jail's account, one place a time.
    let mended = RiotDamage {
        repair: Some(Repair {
            resource: PARTS,
            amount: q(1_000),
            ticks: 4,
        }),
        hurt_chance: 0,
        records_chance: 0,
        ..damage
    };
    // Nothing is mended while the jail riots, so here it riots seldom.
    let fixed = run_for(&f, table(Some(mended), 60), 24, 100);
    let repaired = acts(&fixed, "repaired");
    assert!(!repaired.is_empty(), "nothing was repaired");
    assert!(
        repaired[0]["tick"].as_u64().unwrap()
            >= acts(&fixed, "riot")[0]["tick"].as_u64().unwrap() + 4
    );
    // Bounded.
    refused(
        &f,
        conduct(Some(RiotDamage {
            goods_ppm: 1_000_001,
            ..damage
        })),
    );
    refused(
        &f,
        conduct(Some(RiotDamage {
            hurt_chance: 50,
            hurt: None,
            ..damage
        })),
    );
}

/// A gang founded inside may be against the gangs founded there before
/// it: its members and theirs then fight where they meet.
#[test]
fn a_gang_founded_inside_is_against_the_ones_before_it() {
    use inside::*;
    use yard::*;
    let f = fixture();
    let gangs = |rival: u8| Conduct {
        inside: Some(Inside {
            gangs: Some(Gangs {
                chance_per_member: 0,
                max_bonus: 0,
                fight_every: Some(4),
                fight: Some(Hurt {
                    severity: 20,
                    heal_ticks: 4,
                }),
                added_ticks: 0,
                joins: None,
                forms: Some(GangForm {
                    who: EVERYBODY,
                    at_least: 2,
                    rival,
                }),
                second: None,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let turf = run_for(&f, gangs(60), 24, 100);
    let founded = turf.world().foundings();
    assert!(founded.len() >= 2, "{} gangs", founded.len());
    assert!(founded[0].input.rivals.is_empty());
    assert_eq!(founded[1].input.rivals, vec![(founded[0].organization, 60)]);
    let fights = acts(&turf, "fight");
    assert!(!fights.is_empty(), "the gangs never fought");
    let of = |person: u64| {
        turf.world().people()[&PersonId(person)]
            .relations
            .membership
    };
    for fight in &fights {
        let (one, other) = (
            fight["debtor"].as_u64().unwrap(),
            fight["against"].as_u64().unwrap(),
        );
        assert_ne!(of(one), of(other), "{fight}");
    }
    // Not against anybody: two gangs and no fight.
    let calm = run_for(&f, gangs(0), 24, 100);
    assert!(calm.world().foundings().len() >= 2);
    assert!(calm.world().foundings()[1].input.rivals.is_empty());
    assert!(acts(&calm, "fight").is_empty());
    refused(&f, gangs(101));
}

/// Somebody of the prisoner's household is a visitor too: they bring what
/// they keep where the jail is.
#[test]
fn somebody_of_the_household_brings_contraband() {
    use fde_core::world::Household;
    use inside::*;
    use store::*;
    use yard::*;
    let f = fixture();
    let plain = run_for(&f, QUIET, 40, 60);
    let held_people = debtors(&acts(&plain, "detained"));
    let prisoner = *held_people.iter().find(|id| **id != 3).unwrap();
    let jail = jail(&f);
    let visitor = account_at(&f, 1, jail);
    let mut f = stocked(&f, visitor, PARTS, 1_000);
    let conduct = Conduct {
        escape: Some(ONCE),
        inside: Some(Inside {
            store: Some(jail),
            contraband: Some(Contraband {
                who: EVERYBODY,
                after_ticks: 4,
                chance_bonus: 0,
                search_every: 1_000,
                find_chance: 100,
                added_ticks: 0,
                goods: Some(Smuggling {
                    tool: Some(Good {
                        resource: PARTS,
                        amount: q(1_000),
                    }),
                    bribe: None,
                    weapon: None,
                }),
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    // Nobody's kin: nobody brings anything.
    assert!(acts(&run_for(&f, conduct, 40, 60), "contraband").is_empty());
    f.scenario
        .world
        .declare_households(vec![Household {
            id: 1,
            members: vec![PersonId(1), PersonId(prisoner)],
        }])
        .unwrap();
    let kin = run_for(&f, conduct, 40, 60);
    let got = acts(&kin, "contraband");
    assert_eq!(debtors(&got), vec![prisoner], "{got:?}");
    assert_eq!(got[0]["from"], 1);
    assert_eq!(held(&kin, visitor, PARTS), 0);
}

/// Somebody found out to belong to a rival: their organization punishes
/// them its own way and the other one answers by its terms for its secret
/// people; where nobody is expelled they are trusted less; and once they
/// have changed sides what the old fellows made of them is forgotten.
#[test]
fn an_exposed_agent_is_punished_and_their_other_organization_answers() {
    use fde_core::world::{AffiliateInput, AssaultHarm, Household};
    use fde_runtime::{Beating, Marked, Operative, Price, Punish};
    use inside::*;
    use store::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    // Twelve people; four who belong nowhere join the generator's firm,
    // the first of them is the ring's in secret and the second knows.
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let (agent, knower, kin) = (free[0], free[1], free[4]);
    let mut f = joining(&f, &free[..4], firm.0);
    let world = &mut f.scenario.world;
    world
        .affiliate(AffiliateInput {
            subject: PersonId(agent),
            organization: ring,
            secret: true,
            loyalty: 80,
        })
        .unwrap();
    world
        .learn_affiliation(PersonId(knower), PersonId(agent), ring)
        .unwrap();
    world
        .shift_seen_loyalty(PersonId(knower), PersonId(agent), -60)
        .unwrap();
    world
        .declare_households(vec![Household {
            id: 1,
            members: vec![PersonId(agent), PersonId(kin)],
        }])
        .unwrap();
    let hurt = Hurt {
        severity: 20,
        heal_ticks: 4,
    };
    let table = |punish: Option<Punish>, terms: Vec<(OrganizationId, Operative)>| Allegiance {
        forbidden: vec![(firm, ring)],
        report_ticks: 4,
        expels: true,
        punish,
        terms,
        ..Allegiance::default()
    };
    let run = |f: &Fixture, table: Allegiance| {
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), 40).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let main = |runtime: &Runtime, person: u64| {
        runtime.world().people()[&PersonId(person)]
            .relations
            .membership
    };
    let dead = |runtime: &Runtime, person: u64| {
        matches!(
            runtime.world().people()[&PersonId(person)].life,
            fde_core::people::LifeState::Dead { .. }
        )
    };
    let attacked = |runtime: &Runtime, victim: u64, kill: bool| -> Vec<u64> {
        runtime
            .world()
            .assaults()
            .iter()
            .filter(|receipt| {
                receipt.input.victim == PersonId(victim)
                    && (receipt.input.harm == AssaultHarm::Kill) == kill
            })
            .map(|receipt| receipt.input.attacker.0)
            .collect()
    };
    let beating = Punish {
        beating: Some(Beating { chance: 100, hurt }),
        ..Punish::default()
    };

    // Nothing declared besides: expelled, and with no terms the ring
    // takes them in openly. What the old fellow made of them is forgotten.
    let plain = run(&f, table(None, vec![]));
    assert_eq!(said(&plain, "expelled")[0]["person"], agent);
    assert!(said(&plain, "beaten").is_empty());
    assert_eq!(main(&plain, agent), Some(ring));
    assert_eq!(said(&plain, "defected")[0]["person"], agent);
    assert_eq!(
        plain
            .world()
            .seen_loyalty(PersonId(knower), PersonId(agent)),
        100
    );

    // A beating by a member of the firm, on record, and their kin too
    // where the table says so.
    let beaten = run(&f, table(Some(beating), vec![]));
    let rows = said(&beaten, "beaten");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["person"], agent);
    let by = rows[0]["by"].as_u64().unwrap();
    assert!([1, 2].contains(&by) || free[1..4].contains(&by), "{by}");
    assert_eq!(attacked(&beaten, agent, false), vec![by]);
    assert!(attacked(&beaten, kin, false).is_empty());
    let family = run(
        &f,
        table(
            Some(Punish {
                kin: true,
                ..beating
            }),
            vec![],
        ),
    );
    let rows = said(&family, "beaten");
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        (&rows[1]["person"], &rows[1]["for"]),
        (&json!(kin), &json!(agent))
    );
    assert_eq!(attacked(&family, kin, false).len(), 1);

    // The ring's terms. It drops a burned agent: they belong nowhere.
    let dropped = run(&f, table(None, vec![(ring, Operative::Drop)]));
    assert_eq!(said(&dropped, "dropped")[0]["person"], agent);
    assert_eq!(main(&dropped, agent), None);
    assert!(dropped.world().affiliation(PersonId(agent), ring).is_none());
    assert!(said(&dropped, "defected").is_empty());
    // It retaliates: one of its own attacks whoever beat them.
    let answered = run(
        &f,
        table(Some(beating), vec![(ring, Operative::Retaliate { hurt })]),
    );
    let by = said(&answered, "beaten")[0]["by"].as_u64().unwrap();
    let back = said(&answered, "retaliated");
    assert_eq!(back.len(), 1, "{back:?}");
    assert_eq!(
        (&back[0]["victim"], &back[0]["by"]),
        (&json!(by), &json!(3))
    );
    assert_eq!(attacked(&answered, by, false), vec![3]);
    assert_eq!(main(&answered, agent), Some(ring));
    // It silences them before they talk.
    let quiet = run(
        &f,
        table(None, vec![(ring, Operative::Silence { chance: 100 })]),
    );
    assert_eq!(said(&quiet, "silenced_by_own")[0]["by"], 3);
    assert!(dead(&quiet, agent));
    assert_eq!(attacked(&quiet, agent, true), vec![3]);

    // Retaliation and silencing set the two against each other, both
    // ways, and it cools when nothing new happens.
    use fde_runtime::{Cooling, Feud};
    let against = |runtime: &Runtime, from: OrganizationId, toward: OrganizationId| {
        runtime.world().institutions().organizations[&from]
            .relations
            .iter()
            .find(|relation| relation.target == toward)
            .map_or(0, |relation| relation.hostility)
    };
    let feuding = |cools: Option<Cooling>, punish, terms| Allegiance {
        feud: Some(Feud {
            retaliation: 20,
            cools,
        }),
        ..table(punish, terms)
    };
    let retaliating = || vec![(ring, Operative::Retaliate { hurt })];
    assert!(answered.feuds().is_empty());
    let hot = run(&f, feuding(None, Some(beating), retaliating()));
    assert_eq!(said(&hot, "retaliated").len(), 1);
    for (from, toward) in [(firm, ring), (ring, firm)] {
        assert_eq!(
            against(&hot, from, toward),
            against(&answered, from, toward) + 20
        );
        assert_eq!(hot.feuds()[&from][&toward].raised, 20);
    }
    let cooling = Cooling { every: 4, by: 5 };
    let cooled = run(&f, feuding(Some(cooling), Some(beating), retaliating()));
    for (from, toward) in [(firm, ring), (ring, firm)] {
        assert_eq!(
            against(&cooled, from, toward),
            against(&answered, from, toward)
        );
    }
    assert!(cooled.feuds().is_empty());
    assert_eq!(said(&cooled, "cooled").len(), 8);
    let hushed = run(
        &f,
        feuding(None, None, vec![(ring, Operative::Silence { chance: 100 })]),
    );
    assert_eq!(
        against(&hushed, firm, ring),
        against(&quiet, firm, ring) + 20
    );
    assert_eq!(
        against(&hushed, ring, firm),
        against(&quiet, ring, firm) + 20
    );
    for wrong in [
        feuding(Some(Cooling { every: 0, by: 5 }), None, vec![]),
        feuding(Some(Cooling { every: 4, by: 0 }), None, vec![]),
        Allegiance {
            feud: Some(Feud {
                retaliation: 101,
                cools: None,
            }),
            ..table(None, vec![])
        },
    ] {
        assert!(run_table(&f, vec![], vec![], (vec![], Some(wrong)), 0).is_err());
    }

    // Marked for death by the firm: its members kill them.
    let marking = Punish {
        marked: Some(Marked {
            who: EVERYBODY,
            chance: 100,
        }),
        ..Punish::default()
    };
    let marked = run(&f, table(Some(marking), vec![]));
    assert_eq!(said(&marked, "marked")[0]["person"], agent);
    assert!(!said(&marked, "mark_killed").is_empty());
    assert!(dead(&marked, agent));
    assert!(marked.death_marks().is_empty());
    // Unless they pay the price: a credit, from what they keep where the
    // firm's account is, to that account.
    let firm_account = AccountId(1);
    let purse = account_at(&f, agent, firm_account);
    let paying = Punish {
        price: Some(Price {
            resource: CREDITS,
            amount: q(1_000),
            within_ticks: 8,
            interest: None,
            index: None,
        }),
        ..marking
    };
    // With nothing to pay with, the mark stands.
    let broke = run(&f, table(Some(paying), vec![]));
    assert!(said(&broke, "price_paid").is_empty());
    assert!(dead(&broke, agent));
    let rich = stocked(&f, purse, CREDITS, 1_000);
    let paid = run(&rich, table(Some(paying), vec![]));
    assert_eq!(said(&paid, "price_paid")[0]["person"], agent);
    assert!(!dead(&paid, agent));
    assert!(said(&paid, "mark_killed").is_empty());
    assert_eq!(held(&paid, purse, CREDITS), 0);
    assert_eq!(said(&paid, "price_paid")[0]["to"], firm_account.0);
    // The price is a debt on the ledger, owed to the firm on the terms it
    // had when it was demanded, and no court has a case about it.
    use fde_core::economy::AccountOwner;
    use fde_core::world::{InterestRule, ObligationKind, ObligationStatus};
    let debt_of = |runtime: &Runtime| {
        runtime
            .world()
            .obligations()
            .iter()
            .find(|debt| debt.terms.cause.starts_with("price"))
            .cloned()
    };
    let owed = debt_of(&broke).expect("the price is a debt");
    assert_eq!(
        (
            owed.terms.kind,
            owed.terms.debtor,
            owed.terms.creditor,
            owed.terms.principal,
        ),
        (ObligationKind::Other, purse, firm_account, q(1_000))
    );
    assert_eq!(owed.debtor_owner, AccountOwner::Person(PersonId(agent)));
    assert_eq!(owed.creditor_owner, AccountOwner::Organization(firm));
    assert_eq!(owed.principal_outstanding, q(1_000));
    assert!(
        broke
            .world()
            .justice()
            .cases
            .keys()
            .all(|case| !case.contains(&format!("debt:{}", owed.id.0)))
    );
    assert_eq!(debt_of(&paid).unwrap().status, ObligationStatus::Settled);
    // Its members take what there is until it is paid: with half of it,
    // half is still owed, and the mark stands.
    let half = run(
        &stocked(&f, purse, CREDITS, 500),
        table(Some(paying), vec![]),
    );
    assert_eq!(debt_of(&half).unwrap().principal_outstanding, q(500));
    assert_eq!(held(&half, purse, CREDITS), 0);
    assert_eq!(said(&half, "price_part")[0]["amount"], 500);
    assert!(said(&half, "price_paid").is_empty());
    assert!(dead(&half, agent));
    // It bears the interest declared for it.
    let interest = InterestRule {
        rate_ppm: 100_000,
        period_ticks: 4,
    };
    let dear = Punish {
        price: Some(Price {
            interest: Some(interest),
            ..paying.price.unwrap()
        }),
        ..paying
    };
    let late = run(&f, table(Some(dear), vec![]));
    assert_eq!(debt_of(&late).unwrap().terms.interest, Some(interest));

    // Where nobody is expelled, being found out costs trust instead.
    let kept = run(
        &f,
        Allegiance {
            expels: false,
            distrust: 30,
            ..table(None, vec![])
        },
    );
    assert_eq!(said(&kept, "distrusted")[0]["person"], agent);
    assert_eq!(main(&kept, agent), Some(firm));
    for fellow in &free[2..4] {
        assert_eq!(
            kept.world()
                .seen_loyalty(PersonId(*fellow), PersonId(agent)),
            70
        );
    }
    assert_eq!(said(&kept, "distrusted").len(), 1);

    // Bounded.
    let refused = |table: Allegiance| {
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table)), 0).is_err());
    };
    refused(Allegiance {
        distrust: 101,
        ..table(None, vec![])
    });
    refused(table(
        Some(Punish {
            beating: Some(Beating { chance: 101, hurt }),
            ..Punish::default()
        }),
        vec![],
    ));
    refused(table(None, vec![(OrganizationId(99), Operative::Drop)]));
    refused(table(
        None,
        vec![(ring, Operative::Drop), (ring, Operative::TakeIn)],
    ));
    refused(table(
        Some(Punish {
            price: Some(Price {
                resource: CREDITS,
                amount: q(0),
                within_ticks: 8,
                interest: None,
                index: None,
            }),
            ..Punish::default()
        }),
        vec![],
    ));
}

/// Between their two organizations somebody who is secretly of the other
/// chooses: they hold back, which shows, or fight to keep cover, which
/// costs what they feel for the other. Its members leave their own alone.
#[test]
fn somebody_of_two_gangs_holds_back_or_fights_to_keep_cover() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::Divided;
    use inside::*;
    use yard::*;
    let f = fixture();
    let plain = run_for(&f, QUIET, 24, 60);
    let held = debtors(&acts(&plain, "detained"));
    let others: Vec<u64> = held.iter().copied().filter(|id| *id != 3).collect();
    let (ally, rivals) = (others[0], &others[1..3]);
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    // The ally and the steward are the ring's; the rivals the firm's, and
    // the first of them the ring's in secret.
    let mut f = enlisting(
        &enlisting(&f, &[ally], ring.0, firm.0),
        rivals,
        firm.0,
        ring.0,
    );
    let agent = rivals[0];
    f.scenario
        .world
        .affiliate(AffiliateInput {
            subject: PersonId(agent),
            organization: ring,
            secret: true,
            loyalty: 80,
        })
        .unwrap();
    let fighting = Conduct {
        inside: Some(Inside {
            gangs: Some(Gangs {
                chance_per_member: 0,
                max_bonus: 0,
                fight_every: Some(4),
                fight: Some(Hurt {
                    severity: 20,
                    heal_ticks: 4,
                }),
                added_ticks: 0,
                joins: None,
                forms: None,
                second: None,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let run = |divided: Option<Divided>| {
        let mut profile = prosecuting(&f, 24);
        profile.conduct = Some(fighting);
        let mut lender = lender(&f, 1_000_000, 0);
        lender.loan = q(12_000);
        lender.recovery = Some(profile.id.clone());
        let table = Allegiance {
            suspicion: 20,
            divided,
            ..Allegiance::default()
        };
        let runtime =
            run_table(&f, vec![lender], vec![profile], (vec![], Some(table)), 120).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let ringed = |person: u64| person == ally || person == 3;
    // How often the agent attacked the ring's people, and they the agent.
    let between = |runtime: &Runtime| -> (usize, usize) {
        let fights = acts(runtime, "fight");
        let count = |by: &dyn Fn(u64) -> bool, on: &dyn Fn(u64) -> bool| {
            fights
                .iter()
                .filter(|entry| {
                    by(entry["debtor"].as_u64().unwrap()) && on(entry["against"].as_u64().unwrap())
                })
                .count()
        };
        (
            count(&|id| id == agent, &ringed),
            count(&ringed, &|id| id == agent),
        )
    };
    let loyalty = |runtime: &Runtime| {
        runtime
            .world()
            .affiliation(PersonId(agent), ring)
            .unwrap()
            .loyalty
    };
    let seen = |runtime: &Runtime| {
        runtime
            .world()
            .seen_loyalty(PersonId(rivals[1]), PersonId(agent))
    };
    // Nothing declared: an ordinary member of the firm, on both sides.
    let ordinary = run(None);
    let (gave, took) = between(&ordinary);
    assert!(gave > 0 && took > 0, "{gave} {took}");
    assert!(acts(&ordinary, "held_back").is_empty());
    assert_eq!((loyalty(&ordinary), seen(&ordinary)), (80, 100));
    // Declared, and nobody keeps cover: the agent holds back, which the
    // one beside them notices; the ring leaves its own alone.
    let quiet = run(Some(Divided {
        keeps_cover: None,
        cover_cost: 10,
    }));
    assert_eq!(between(&quiet), (0, 0));
    let back = acts(&quiet, "held_back");
    assert!(!back.is_empty(), "the agent never held back");
    assert!(back.iter().all(|entry| entry["debtor"] == agent));
    assert!(seen(&quiet) < 100, "nobody noticed");
    assert_eq!(loyalty(&quiet), 80);
    // The others of the firm still fight the ring.
    assert!(
        acts(&quiet, "fight")
            .iter()
            .any(|entry| entry["debtor"] == rivals[1])
    );
    // Keeping cover: the agent fights the ring's people, each time
    // feeling less for it; the ring still leaves them alone.
    let cover = run(Some(Divided {
        keeps_cover: Some(EVERYBODY),
        cover_cost: 10,
    }));
    let (gave, took) = between(&cover);
    assert!(gave > 0, "the agent never fought");
    assert_eq!(took, 0);
    assert!(acts(&cover, "held_back").is_empty());
    assert_eq!(
        u64::from(loyalty(&cover)),
        80u64.saturating_sub(10 * gave as u64)
    );
    assert_eq!(seen(&cover), 100);
    // Bounded.
    let wrong = Allegiance {
        divided: Some(Divided {
            keeps_cover: None,
            cover_cost: 101,
        }),
        ..Allegiance::default()
    };
    assert!(run_table(&f, vec![], vec![], (vec![], Some(wrong)), 0).is_err());
}

/// The host plants an agent: somebody is of another organization besides
/// their own, in secret or openly, as loyal to it as the command says.
#[test]
fn the_host_plants_an_agent() {
    let f = fixture();
    let ring = OrganizationId(2);
    let mut runtime = run_table(&f, vec![], vec![], (vec![], None), 4).unwrap();
    let plant = |runtime: &mut Runtime, id: &str, person: u64, organization: u64, loyalty: u8| {
        let payload = CommandPayload::PlantAgent {
            person: PersonId(person),
            organization: OrganizationId(organization),
            secret: true,
            loyalty,
        };
        let command = Command::new(id, runtime, payload);
        runtime.enqueue(command).unwrap();
        runtime.step_n(1).unwrap();
    };
    plant(&mut runtime, "plant", 2, ring.0, 70);
    let row = runtime
        .world()
        .affiliation(PersonId(2), ring)
        .expect("Person 2 is the ring's besides");
    assert!(row.secret && row.loyalty == 70 && row.known_to.is_empty());
    assert_eq!(
        runtime.world().people()[&PersonId(2)].relations.membership,
        Some(OrganizationId(1))
    );
    let applied = |runtime: &Runtime| {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "command_applied")
            .count()
    };
    let rejected = |runtime: &Runtime| {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "command_rejected")
            .count()
    };
    assert_eq!((applied(&runtime), rejected(&runtime)), (1, 0));
    // Not twice, not into their own organization, not into one that does
    // not exist, not somebody unknown, and no more loyal than can be.
    plant(&mut runtime, "again", 2, ring.0, 70);
    plant(&mut runtime, "own", 2, 1, 70);
    plant(&mut runtime, "nowhere", 2, 99, 70);
    plant(&mut runtime, "nobody", 99, ring.0, 70);
    plant(&mut runtime, "too-loyal", 1, ring.0, 101);
    assert_eq!((applied(&runtime), rejected(&runtime)), (1, 5));
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
}

/// A member of one organization comes to belong to another held with
/// them: by their own choice, in secret or openly (which is harder and
/// costs trust), or approached by a rival's member, whom they take up or
/// report.
#[test]
fn a_member_held_inside_joins_another_organization_besides() {
    use fde_runtime::{Recruit, Second};
    use inside::*;
    use yard::*;
    let f = fixture();
    let plain = run_for(&f, QUIET, 24, 60);
    let held = debtors(&acts(&plain, "detained"));
    let others: Vec<u64> = held.iter().copied().filter(|id| *id != 3).collect();
    let (ally, rivals) = (others[0], &others[1..3]);
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = enlisting(
        &enlisting(&f, &[ally], ring.0, firm.0),
        rivals,
        firm.0,
        ring.0,
    );
    let run = |second: Second| {
        let conduct = Conduct {
            inside: Some(Inside {
                gangs: Some(Gangs {
                    chance_per_member: 0,
                    max_bonus: 0,
                    fight_every: None,
                    fight: None,
                    added_ticks: 0,
                    joins: None,
                    forms: None,
                    second: Some(second),
                }),
                ..Inside::default()
            }),
            ..QUIET
        };
        run_for(&f, conduct, 24, 100)
    };
    let quiet = Second {
        who: NOBODY,
        at_least: 1,
        secret: None,
        open_chance: 100,
        open_cost: 0,
        loyalty: 60,
        recruit: None,
    };
    let firms = |person: u64| rivals.contains(&person);
    let besides = |runtime: &Runtime, person: u64, organization: OrganizationId| {
        runtime
            .world()
            .affiliation(PersonId(person), organization)
            .cloned()
    };
    // Nobody chooses to, nobody is approached: nothing.
    let none = run(quiet);
    assert!(acts(&none, "joined_gang").is_empty() && acts(&none, "recruited").is_empty());
    // By their own choice, in secret: one of the firm's is the ring's
    // besides, and nobody knows.
    let secretly = run(Second {
        who: EVERYBODY,
        secret: Some(EVERYBODY),
        ..quiet
    });
    let rows = acts(&secretly, "joined_gang");
    let of_firm: Vec<_> = rows
        .iter()
        .filter(|entry| firms(entry["debtor"].as_u64().unwrap()))
        .collect();
    assert!(!of_firm.is_empty(), "{rows:?}");
    let agent = of_firm[0]["debtor"].as_u64().unwrap();
    assert_eq!(
        (
            &of_firm[0]["organization"],
            &of_firm[0]["second"],
            &of_firm[0]["secret"]
        ),
        (&json!(ring.0), &json!(true), &json!(true))
    );
    let row = besides(&secretly, agent, ring).expect("the ring's besides");
    assert!(row.secret && row.loyalty == 60 && row.known_to.is_empty());
    assert_eq!(
        secretly.world().people()[&PersonId(agent)]
            .relations
            .membership,
        Some(firm)
    );
    // Once: nobody joins the same one twice.
    assert_eq!(
        rows.iter().filter(|entry| entry["debtor"] == agent).count(),
        1
    );
    // Openly: known to all, and those beside them think less of them.
    let openly = run(Second {
        who: EVERYBODY,
        open_cost: 30,
        ..quiet
    });
    let rows = acts(&openly, "joined_gang");
    let agent = rows
        .iter()
        .map(|entry| entry["debtor"].as_u64().unwrap())
        .find(|person| firms(*person))
        .expect("one of the firm's joined openly");
    assert!(!besides(&openly, agent, ring).unwrap().secret);
    let fellow = *rivals.iter().find(|person| **person != agent).unwrap();
    assert_eq!(
        openly
            .world()
            .seen_loyalty(PersonId(fellow), PersonId(agent)),
        70
    );
    // Openly is harder: where it is never taken, nobody joins.
    let never = run(Second {
        who: EVERYBODY,
        open_chance: 0,
        ..quiet
    });
    assert!(acts(&never, "joined_gang").is_empty());
    // Approached by one of the ring's: whoever takes it up is the ring's
    // in secret.
    let approach = |accepts: LeaderGate| Second {
        recruit: Some(Recruit {
            below: 100,
            accepts,
            reported: None,
        }),
        ..quiet
    };
    let taken = run(approach(EVERYBODY));
    let rows = acts(&taken, "recruited");
    let got: Vec<_> = rows
        .iter()
        .filter(|entry| firms(entry["debtor"].as_u64().unwrap()))
        .collect();
    assert!(!got.is_empty(), "{rows:?}");
    let agent = got[0]["debtor"].as_u64().unwrap();
    let by = got[0]["by"].as_u64().unwrap();
    assert!(by == 3 || by == ally, "{by}");
    assert!(besides(&taken, agent, ring).unwrap().secret);
    // Whoever does not reports it, once, and is nobody's besides.
    let told = run(approach(NOBODY));
    assert!(acts(&told, "recruited").is_empty());
    let reports = acts(&told, "approach_reported");
    assert!(!reports.is_empty());
    for person in rivals {
        assert!(
            reports
                .iter()
                .filter(|entry| entry["debtor"] == *person)
                .count()
                <= 1
        );
        assert!(besides(&told, *person, ring).is_none());
    }
    // Nobody is approached whose loyalty is above the bound and who was
    // not attacked by their own.
    let loyal = run(Second {
        recruit: Some(Recruit {
            below: 50,
            accepts: EVERYBODY,
            reported: None,
        }),
        ..quiet
    });
    assert!(acts(&loyal, "recruited").is_empty());
    // Bounded.
    let refuse = |second: Second| {
        refused(
            &f,
            Conduct {
                inside: Some(Inside {
                    gangs: Some(Gangs {
                        chance_per_member: 0,
                        max_bonus: 0,
                        fight_every: None,
                        fight: None,
                        added_ticks: 0,
                        joins: None,
                        forms: None,
                        second: Some(second),
                    }),
                    ..Inside::default()
                }),
                ..QUIET
            },
        )
    };
    refuse(Second {
        at_least: 0,
        ..quiet
    });
    refuse(Second {
        open_chance: 101,
        ..quiet
    });
    refuse(Second {
        loyalty: 101,
        ..quiet
    });
    refuse(approach(LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least: None,
        at_most: None,
    }));
}

/// An organization's leader sends a loyal member into a hostile one: they
/// join it openly and stay the sender's in secret.
#[test]
fn a_leader_sends_a_loyal_member_into_a_hostile_organization() {
    use fde_runtime::Plant;
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    // Three join the firm, which is against the ring.
    let mut f = enlisting(&f, &free[..3], firm.0, ring.0);
    // One of the ring's thinks little of the loyalty of each of the firm's.
    for id in free[..3].iter().chain(&[2]) {
        f.scenario
            .world
            .shift_seen_loyalty(PersonId(3), PersonId(*id), -80)
            .unwrap();
    }
    let run = |plant: Option<Plant>, ticks: u32| {
        let table = Allegiance {
            plant,
            ..Allegiance::default()
        };
        let runtime = run_table(&f, vec![], vec![], (vec![], Some(table)), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    assert!(said(&run(None, 24), "planted").is_empty());
    let sending = Plant {
        who: EVERYBODY,
        loyal_at_least: 50,
        cover: 60,
        once: false,
    };
    let sent = run(Some(sending), 24);
    let rows = said(&sent, "planted");
    // One from the firm into the ring, and no second while that one is in.
    let from_firm: Vec<_> = rows
        .iter()
        .filter(|entry| entry["main"] == firm.0)
        .collect();
    assert_eq!(from_firm.len(), 1, "{rows:?}");
    let agent = from_firm[0]["person"].as_u64().unwrap();
    // Person 2 was the firm's from the start and holds no office in it.
    assert!(agent == 2 || free[..3].contains(&agent), "{agent}");
    assert_eq!(from_firm[0]["organization"], ring.0);
    let person = &sent.world().people()[&PersonId(agent)];
    assert_eq!(person.relations.membership, Some(ring));
    let row = sent
        .world()
        .affiliation(PersonId(agent), firm)
        .expect("still the firm's in secret");
    assert!(row.secret && row.loyalty == 100);
    // Known to whoever sent them, and to nobody else.
    assert_eq!(
        row.known_to.keys().copied().collect::<Vec<_>>(),
        [PersonId(1)]
    );
    assert_eq!(sent.world().loyalty(PersonId(agent), None), 60);
    // What was made of their loyalty to the firm says nothing of their
    // loyalty to the ring: it is forgotten as they change sides.
    assert_eq!(sent.world().seen_loyalty(PersonId(3), PersonId(agent)), 100);
    // Somebody sent does not change sides for being more loyal to the
    // sender: that is what they were sent for.
    let table = Allegiance {
        plant: Some(sending),
        defect_margin: Some(30),
        ..Allegiance::default()
    };
    let staying = run_table(&f, vec![], vec![], (vec![], Some(table)), 24).unwrap();
    assert_eq!(
        staying.world().people()[&PersonId(agent)]
            .relations
            .membership,
        Some(ring)
    );
    assert!(said(&staying, "defected").is_empty());
    // Nobody loyal enough, nobody sent.
    let mut doubting = f.scenario.clone();
    for id in free[..3].iter().chain(&[2]) {
        doubting
            .world
            .shift_loyalty(PersonId(*id), None, -60)
            .unwrap();
    }
    let doubting = Fixture {
        scenario: doubting,
        market: f.market,
        court: f.court,
    };
    let table = Allegiance {
        plant: Some(sending),
        ..Allegiance::default()
    };
    let none = run_table(&doubting, vec![], vec![], (vec![], Some(table)), 24).unwrap();
    assert!(
        said(&none, "planted")
            .iter()
            .all(|entry| entry["main"] != firm.0)
    );
    // Bounded.
    let wrong = Allegiance {
        plant: Some(Plant {
            cover: 101,
            once: false,
            ..sending
        }),
        ..Allegiance::default()
    };
    assert!(run_table(&f, vec![], vec![], (vec![], Some(wrong)), 0).is_err());
}

/// Somebody who reports a rival's approach is trusted more by those beside
/// them, their organization holds it against the rival's, and whoever
/// approached is beaten by one of theirs and put in solitary.
#[test]
fn a_reported_approach_has_consequences() {
    use fde_runtime::{Recruit, Reported, Second};
    use inside::*;
    use yard::*;
    let f = fixture();
    let plain = run_for(&f, QUIET, 24, 60);
    let held = debtors(&acts(&plain, "detained"));
    let others: Vec<u64> = held.iter().copied().filter(|id| *id != 3).collect();
    let (ally, rivals) = (others[0], &others[1..3]);
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let mut f = enlisting(
        &enlisting(&f, &[ally], ring.0, firm.0),
        rivals,
        firm.0,
        ring.0,
    );
    // Each of the two thinks less of the other than their word.
    for (who, of) in [(rivals[0], rivals[1]), (rivals[1], rivals[0])] {
        f.scenario
            .world
            .shift_seen_loyalty(PersonId(who), PersonId(of), -30)
            .unwrap();
    }
    let hurt = Hurt {
        severity: 20,
        heal_ticks: 4,
    };
    let conduct = |reported: Option<Reported>| Conduct {
        inside: Some(Inside {
            gangs: Some(Gangs {
                chance_per_member: 0,
                max_bonus: 0,
                fight_every: None,
                fight: None,
                added_ticks: 0,
                joins: None,
                forms: None,
                second: Some(Second {
                    who: NOBODY,
                    at_least: 1,
                    secret: None,
                    open_chance: 100,
                    open_cost: 0,
                    loyalty: 60,
                    recruit: Some(Recruit {
                        below: 100,
                        accepts: NOBODY,
                        reported,
                    }),
                }),
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let held_against = |runtime: &Runtime, from: OrganizationId, toward: OrganizationId| {
        runtime.world().institutions().organizations[&from]
            .relations
            .iter()
            .find(|relation| relation.target == toward)
            .map_or(0, |relation| relation.hostility)
    };
    let against = |runtime: &Runtime| held_against(runtime, firm, ring);
    let seen = |runtime: &Runtime, who: u64, of: u64| {
        runtime.world().seen_loyalty(PersonId(who), PersonId(of))
    };
    // Nothing declared for it: reported, and nothing follows.
    let bare = run_for(&f, conduct(None), 24, 100);
    let reports = acts(&bare, "approach_reported");
    assert!(!reports.is_empty());
    assert_eq!(against(&bare), 80);
    assert!(acts(&bare, "recruiter_beaten").is_empty());
    assert!(acts(&bare, "recruiter_isolated").is_empty());
    assert!(bare.feuds().is_empty());
    assert_eq!(seen(&bare, rivals[1], rivals[0]), 70);

    let full = run_for(
        &f,
        conduct(Some(Reported {
            trusted: 10,
            hostility: 5,
            beaten: Some(hurt),
            solitary: Some(8),
        })),
        24,
        100,
    );
    let reports = acts(&full, "approach_reported");
    assert!(!reports.is_empty());
    // Trusted more by the other, once for each report of theirs.
    for (who, of) in [(rivals[0], rivals[1]), (rivals[1], rivals[0])] {
        let told = reports.iter().filter(|entry| entry["debtor"] == of).count() as u8;
        assert!(told <= 1);
        assert_eq!(seen(&full, who, of), 70 + 10 * told, "{who} of {of}");
    }
    // Held against the ring by the firm for each report of one of the
    // firm's, and kept as something that may cool; the ring's own reports
    // of the firm's approaches count the other way.
    let of_firm = reports
        .iter()
        .filter(|entry| rivals.contains(&entry["debtor"].as_u64().unwrap()))
        .count() as i32;
    assert!(of_firm > 0);
    let of_ring = reports.len() as i32 - of_firm;
    assert_eq!(against(&full), 80 + 5 * of_firm);
    assert_eq!(i32::from(full.feuds()[&firm][&ring].raised), 5 * of_firm);
    assert_eq!(
        held_against(&full, ring, firm),
        held_against(&bare, ring, firm) + 5 * of_ring
    );
    // Whoever approached is beaten by one of the firm's and isolated.
    let beaten = acts(&full, "recruiter_beaten");
    let isolated = acts(&full, "recruiter_isolated");
    assert_eq!(beaten.len(), reports.len(), "{beaten:?}");
    assert_eq!(isolated.len(), reports.len(), "{isolated:?}");
    for (report, row) in reports.iter().zip(&beaten) {
        let (by, victim) = (
            row["by"].as_u64().unwrap(),
            row["against"].as_u64().unwrap(),
        );
        assert_eq!(report["by"], victim);
        // By one of the reporter's own organization.
        let reporter = report["debtor"].as_u64().unwrap();
        assert_eq!(rivals.contains(&by), rivals.contains(&reporter), "{by}");
        assert_ne!(by, victim);
        assert!(full.world().assaults().iter().any(|receipt| {
            receipt.input.attacker == PersonId(by) && receipt.input.victim == PersonId(victim)
        }));
    }
    for (report, row) in reports.iter().zip(&isolated) {
        assert_eq!(report["by"], row["against"]);
        // For the ticks declared. The record of a custody is kept only
        // while its case is open, so where it still is, it says so too.
        assert_eq!(
            row["until"].as_u64().unwrap(),
            row["tick"].as_u64().unwrap() + 8
        );
        let recruiter = PersonId(row["against"].as_u64().unwrap());
        for (case, record) in full.custody() {
            if full.world().justice().cases[case].subject == recruiter {
                assert!(record.solitary > 0);
            }
        }
    }
    // Bounded.
    for wrong in [
        Reported {
            trusted: 101,
            hostility: 0,
            beaten: None,
            solitary: None,
        },
        Reported {
            trusted: 0,
            hostility: 101,
            beaten: None,
            solitary: None,
        },
        Reported {
            trusted: 0,
            hostility: 0,
            beaten: None,
            solitary: None,
        },
    ] {
        refused(&f, conduct(Some(wrong)));
    }
}

/// Every way into solitary goes by its places: with none, a failed escape
/// puts nobody there.
#[test]
fn a_failed_escape_goes_to_solitary_only_where_there_is_room() {
    use inside::*;
    use yard::*;
    let f = fixture();
    let table = |solitary_places: u32| Conduct {
        escape: Some(Escape {
            who: EVERYBODY,
            ..ONCE
        }),
        reckoning: Some(Reckoning {
            base_chance: 0,
            ..RECKON
        }),
        inside: Some(Inside {
            solitary: Some(Solitary {
                ticks: 1_000,
                for_misconduct: false,
                for_failed_escape: true,
                for_contraband: false,
            }),
            places: Some(Places {
                blocks: 2,
                block_places: 4,
                solitary_places,
                routine: None,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let none = run_for(&f, table(0), 24, 80);
    assert!(!acts(&none, "escape_failed").is_empty());
    assert!(
        acts(&none, "solitary").is_empty(),
        "{:?}",
        acts(&none, "solitary")
    );
    assert!(!acts(&none, "solitary_full").is_empty());
    // One place: the next goes there only once the one before is let go.
    let one = run_for(&f, table(1), 24, 80);
    assert!(acts(&one, "escape_failed").len() > 1);
    let (put, out) = (acts(&one, "solitary"), acts(&one, "released"));
    assert!(!put.is_empty());
    for pair in put.windows(2) {
        let before = pair[0]["debtor"].as_u64().unwrap();
        assert!(
            ticks(&out, before)
                .first()
                .is_some_and(|freed| *freed <= pair[1]["tick"].as_u64().unwrap()),
            "{pair:?}"
        );
    }
    assert!(!acts(&one, "solitary_full").is_empty());
}

/// An organization with no terms declared for it answers by its kind and
/// its leader: the kind says what it may do, the leader's character picks.
/// One founded inside a jail is a crime organization without being named.
#[test]
fn an_organization_without_terms_answers_by_its_kind_and_its_leader() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Allowed, Answer, Beating, Kinds, Operative, Punish};
    use inside::*;
    use yard::*;
    let firm = OrganizationId(1);
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let (agent, knower) = (free[0], free[1]);
    // A laboratory starts with its own organizations and no other, so
    // the steward's becomes a gang as one founded inside a jail is: on
    // record as founded by the steward and two more, under that input.
    let gang = OrganizationId(2);
    let f = joining(&joining(&f, &free[..4], firm.0), &free[5..7], gang.0);
    let mut raw = serde_json::to_value(&f.scenario.world).unwrap();
    raw["founding_journal"]["receipts"] = json!([{
        "sequence": 1,
        "organization": gang.0,
        "input": {
            "input_id": "regime:gang-founded:test", "observed_at": 0, "source": "test",
            "proof": "test", "name": "Gang", "founders": [3, free[5], free[6]], "rivals": [],
        },
    }]);
    let mut f = Fixture {
        scenario: f.scenario.clone(),
        market: f.market,
        court: f.court,
    };
    f.scenario.world = serde_json::from_value(raw).expect("a gang on record");
    let world = &mut f.scenario.world;
    world
        .affiliate(AffiliateInput {
            subject: PersonId(agent),
            organization: gang,
            secret: true,
            loyalty: 80,
        })
        .unwrap();
    world
        .learn_affiliation(PersonId(knower), PersonId(agent), gang)
        .unwrap();
    world
        .shift_seen_loyalty(PersonId(knower), PersonId(agent), -60)
        .unwrap();
    let hurt = Hurt {
        severity: 20,
        heal_ticks: 4,
    };
    let beating = Punish {
        beating: Some(Beating { chance: 100, hurt }),
        ..Punish::default()
    };
    let table = |kinds: Option<Kinds>, terms: Vec<(OrganizationId, Operative)>| Allegiance {
        forbidden: vec![(firm, gang)],
        report_ticks: 4,
        expels: true,
        kinds,
        terms,
        ..Allegiance::default()
    };
    let run = |table: Allegiance| {
        let runtime = run_table(&f, vec![], vec![], (vec![], Some(table)), 40).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let silence = Operative::Silence { chance: 100 };
    let answer = |who: LeaderGate, does: Operative| Answer { who, does };
    let crime = |answers: Vec<Answer>| Allowed {
        answers,
        ..Allowed::default()
    };
    let kinds = |of_crime: Allowed, of_others: Allowed| Kinds {
        crime: vec![],
        of_crime,
        of_others,
    };
    // No kinds declared: taken in openly, as before.
    let plain = run(table(None, vec![]));
    assert_eq!(said(&plain, "expelled")[0]["person"], agent);
    assert!(said(&plain, "silenced_by_own").is_empty());
    // The gang was founded inside: a crime organization, which may
    // silence, and whose leader would.
    let hushed = run(table(
        Some(kinds(
            crime(vec![answer(EVERYBODY, silence)]),
            Allowed::default(),
        )),
        vec![],
    ));
    let rows = said(&hushed, "silenced_by_own");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!([3, free[5], free[6]].contains(&rows[0]["by"].as_u64().unwrap()));
    // The same allowed to the other kind only: the gang does not.
    let lawful = run(table(
        Some(kinds(
            Allowed::default(),
            crime(vec![answer(EVERYBODY, silence)]),
        )),
        vec![],
    ));
    assert!(said(&lawful, "silenced_by_own").is_empty());
    // The leader picks the first answer their character is for: not one
    // to silence, they retaliate against whoever beat the agent. The firm
    // is of the other kind, which here may beat.
    let picked = run(table(
        Some(kinds(
            crime(vec![
                answer(NOBODY, silence),
                answer(EVERYBODY, Operative::Retaliate { hurt }),
            ]),
            Allowed {
                punish: Some(beating),
                ..Allowed::default()
            },
        )),
        vec![],
    ));
    assert!(said(&picked, "silenced_by_own").is_empty());
    assert_eq!(said(&picked, "beaten").len(), 1);
    assert_eq!(said(&picked, "retaliated").len(), 1);
    // A leader who is for none of them: taken in, as with nothing declared.
    let none = run(table(
        Some(kinds(
            crime(vec![answer(NOBODY, silence)]),
            Allowed::default(),
        )),
        vec![],
    ));
    assert!(said(&none, "silenced_by_own").is_empty());
    // Terms declared for the organization itself come first.
    let declared = run(table(
        Some(kinds(
            crime(vec![answer(EVERYBODY, silence)]),
            Allowed::default(),
        )),
        vec![(gang, Operative::Drop)],
    ));
    assert_eq!(said(&declared, "dropped").len(), 1);
    assert!(said(&declared, "silenced_by_own").is_empty());
    // What the betrayed organization does is by its kind too, and by its
    // leader: named a crime organization, the firm beats; its leader not
    // being one to, it does not.
    let named = |punishes: Option<LeaderGate>| Kinds {
        crime: vec![firm],
        of_crime: Allowed {
            punish: Some(beating),
            punishes,
            ..Allowed::default()
        },
        of_others: Allowed::default(),
    };
    assert_eq!(
        said(&run(table(Some(named(None)), vec![])), "beaten").len(),
        1
    );
    assert_eq!(
        said(&run(table(Some(named(Some(EVERYBODY))), vec![])), "beaten").len(),
        1
    );
    assert!(said(&run(table(Some(named(Some(NOBODY))), vec![])), "beaten").is_empty());
    // Bounded.
    let wrong = |kinds: Kinds| {
        assert!(
            run_table(
                &f,
                vec![],
                vec![],
                (vec![], Some(table(Some(kinds), vec![]))),
                0
            )
            .is_err()
        );
    };
    wrong(Kinds {
        crime: vec![OrganizationId(99)],
        ..kinds(Allowed::default(), Allowed::default())
    });
    wrong(Kinds {
        crime: vec![firm, firm],
        ..kinds(Allowed::default(), Allowed::default())
    });
    wrong(kinds(
        crime(vec![answer(EVERYBODY, Operative::Silence { chance: 101 })]),
        Allowed::default(),
    ));
}

/// A weapon is contraband too: whoever holds one hurts more in a fight and
/// may kill, gets out more easily, serves longer once it is found, loses it
/// to whoever beats them and hands it on before they leave.
#[test]
fn a_smuggled_weapon_hurts_more_helps_out_and_changes_hands() {
    use fde_core::world::AssaultHarm;
    use fde_runtime::Weapon;
    use inside::*;
    use store::*;
    use yard::*;
    let f = fixture();
    let plain = run_for(&f, QUIET, 24, 60);
    let held_people = debtors(&acts(&plain, "detained"));
    let others: Vec<u64> = held_people.iter().copied().filter(|id| *id != 3).collect();
    let (ally, rivals) = (others[0], &others[1..3]);
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = enlisting(
        &enlisting(&f, &[ally], ring.0, firm.0),
        rivals,
        firm.0,
        ring.0,
    );
    // The generator's Person 1, free, keeps one unit of fuel where the
    // jail is: the one weapon there is to bring.
    let jail = jail(&f);
    let visitor = account_at(&f, 1, jail);
    let f = stocked(&f, visitor, FUEL, 1_000);
    let cell = |person: u64| account_at(&f, person, jail);
    let weapon = Weapon {
        good: Good {
            resource: FUEL,
            amount: q(1_000),
        },
        harm: 30,
        kill_chance: 0,
        escape_bonus: 0,
        added_ticks: 10,
    };
    let hurt = Hurt {
        severity: 10,
        heal_ticks: 2,
    };
    let table = |weapon: Option<Weapon>, search_every: u64, fights: bool| Conduct {
        inside: Some(Inside {
            store: Some(jail),
            contraband: Some(Contraband {
                who: EVERYBODY,
                after_ticks: 4,
                chance_bonus: 0,
                search_every,
                find_chance: 100,
                added_ticks: 0,
                goods: Some(Smuggling {
                    // Something else to smuggle, so the table stands
                    // without the weapon too; nobody has it to bring.
                    tool: Some(Good {
                        resource: PARTS,
                        amount: q(1_000),
                    }),
                    bribe: None,
                    weapon,
                }),
            }),
            gangs: fights.then_some(Gangs {
                chance_per_member: 0,
                max_bonus: 0,
                fight_every: Some(4),
                fight: Some(hurt),
                added_ticks: 0,
                joins: None,
                forms: None,
                second: None,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let brought = |runtime: &Runtime| -> Vec<serde_json::Value> {
        acts(runtime, "contraband")
            .into_iter()
            .filter(|entry| entry["kind"] == "weapon")
            .collect()
    };
    let fuel_inside = |runtime: &Runtime| -> Vec<(u64, i64)> {
        held_people
            .iter()
            .map(|person| (*person, held(runtime, cell(*person), FUEL)))
            .filter(|(_, amount)| *amount > 0)
            .collect()
    };
    let severities = |runtime: &Runtime, attacker: u64| -> Vec<u16> {
        runtime
            .world()
            .assaults()
            .iter()
            .filter(|receipt| receipt.input.attacker == PersonId(attacker))
            .filter_map(|receipt| match receipt.input.harm {
                AssaultHarm::Injure { severity, .. } => Some(severity),
                _ => None,
            })
            .collect()
    };

    // No weapon declared: fights hurt as declared and no fuel moves.
    let bare = run_for(&f, table(None, 1_000, true), 24, 60);
    assert!(brought(&bare).is_empty());
    assert!(!acts(&bare, "fight").is_empty());
    assert!(
        bare.world()
            .assaults()
            .iter()
            .all(|receipt| matches!(receipt.input.harm, AssaultHarm::Injure { severity: 10, .. }))
    );
    assert_eq!(held(&bare, visitor, FUEL), 1_000);

    // Nobody fights: one of the firm's is brought it by Person 1, keeps
    // it, and hands it to the other of the firm's before leaving.
    let quiet = run_for(&f, table(Some(weapon), 1_000, false), 24, 60);
    let got = brought(&quiet);
    assert_eq!(got.len(), 1, "{got:?}");
    let armed = got[0]["debtor"].as_u64().unwrap();
    assert!(rivals.contains(&armed));
    assert_eq!(got[0]["from"], 1);
    assert_eq!(held(&quiet, visitor, FUEL), 0);
    let passed = acts(&quiet, "weapon_passed");
    assert_eq!(passed.len(), 1, "{passed:?}");
    let heir = passed[0]["to"].as_u64().unwrap();
    assert_eq!(passed[0]["debtor"], armed);
    assert!(rivals.contains(&heir) && heir != armed);
    // One unit of fuel, in one cell at a time.
    assert_eq!(fuel_inside(&quiet), vec![(heir, 1_000)]);

    // With fights: whoever holds it hurts more, and whoever beats them
    // takes it.
    let fought = run_for(&f, table(Some(weapon), 1_000, true), 24, 60);
    let armed = brought(&fought)[0]["debtor"].as_u64().unwrap();
    let all: Vec<u16> = held_people
        .iter()
        .flat_map(|person| severities(&fought, *person))
        .collect();
    assert!(all.contains(&40), "{all:?}");
    assert!(all.iter().all(|severity| [10, 40].contains(severity)));
    let taken = acts(&fought, "weapon_taken");
    assert!(!taken.is_empty(), "nobody took it");
    assert_eq!(taken[0]["against"], armed);
    assert_eq!(fuel_inside(&fought).len(), 1);
    assert_eq!(
        fuel_inside(&fought)
            .iter()
            .map(|(_, amount)| amount)
            .sum::<i64>()
            + held(&fought, jail, FUEL),
        1_000
    );

    // It may kill.
    let deadly = run_for(
        &f,
        table(
            Some(Weapon {
                kill_chance: 100,
                ..weapon
            }),
            1_000,
            true,
        ),
        24,
        60,
    );
    let armed = brought(&deadly)[0]["debtor"].as_u64().unwrap();
    assert!(deadly.world().assaults().iter().any(|receipt| {
        receipt.input.attacker == PersonId(armed) && receipt.input.harm == AssaultHarm::Kill
    }));
    assert!(
        acts(&deadly, "fight")
            .iter()
            .any(|entry| entry["killed"] == true)
    );

    // Found: it goes to the jail's account and the term is longer.
    // (Twelve ticks more: the regime acts every four.)
    let longer = Weapon {
        added_ticks: 12,
        ..weapon
    };
    let found = run_for(&f, table(Some(longer), 4, false), 24, 90);
    let rows = acts(&found, "weapon_found");
    assert_eq!(rows.len(), 1, "{rows:?}");
    let armed = rows[0]["debtor"].as_u64().unwrap();
    assert_eq!(held(&found, jail, FUEL), 1_000);
    assert!(fuel_inside(&found).is_empty());
    let unsearched = run_for(&f, table(None, 4, false), 24, 90);
    assert_eq!(stays(&found)[&armed], stays(&unsearched)[&armed] + 12);

    // It helps out: where nobody's own attempt succeeds, theirs does.
    // (The one attempt comes after the weapon has had time to arrive.)
    let escaping = |weapon: Option<Weapon>| Conduct {
        escape: Some(Escape {
            who: EVERYBODY,
            after_ticks: 12,
            ..ONCE
        }),
        reckoning: Some(Reckoning {
            base_chance: 0,
            ..RECKON
        }),
        ..table(weapon, 1_000, false)
    };
    let stuck = run_for(&f, escaping(None), 24, 60);
    assert!(acts(&stuck, "escaped").is_empty());
    let out = run_for(
        &f,
        escaping(Some(Weapon {
            escape_bonus: 100,
            ..weapon
        })),
        24,
        60,
    );
    let armed = brought(&out)[0]["debtor"].as_u64().unwrap();
    // They are the first out; others may follow the way they left open.
    let escaped = acts(&out, "escaped");
    assert_eq!(escaped[0]["debtor"], armed, "{escaped:?}");
    assert!(
        acts(&out, "escape_failed")
            .iter()
            .all(|entry| entry["debtor"] != armed)
    );

    // Bounded.
    for wrong in [
        Weapon {
            harm: 101,
            ..weapon
        },
        Weapon {
            kill_chance: 101,
            ..weapon
        },
        Weapon {
            escape_bonus: 101,
            ..weapon
        },
        Weapon {
            good: Good {
                resource: FUEL,
                amount: q(0),
            },
            ..weapon
        },
    ] {
        refused(&f, table(Some(wrong), 4, true));
    }
}

/// What happens to a member moves what they feel for their organization:
/// living away from those who hold its offices with no word from it, and
/// being owed a wage by it past due.
#[test]
fn what_happens_to_a_member_moves_their_loyalty() {
    use fde_runtime::{Away, Moves};
    use inside::*;
    use yard::*;
    let (firm_id, market_id) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    // Three who live at the market join the firm, whose commander lives at
    // the generator, where Person 2 of the firm lives too.
    let f = enlisting(&f, &free[..3], firm_id.0, market_id.0);
    let away = Away {
        after_ticks: 8,
        by: 5,
        same_place: true,
        paid: true,
        visit: false,
        delivery: false,
    };
    let table = |moves: Moves| Allegiance {
        moves: Some(moves),
        ..Allegiance::default()
    };
    let moved = |runtime: &Runtime, person: u64| -> Vec<(u64, String, i64, u64)> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == "loyalty_moved" && entry["person"] == person)
            .map(|entry| {
                (
                    entry["tick"].as_u64().unwrap(),
                    entry["cause"].as_str().unwrap().to_string(),
                    entry["by"].as_i64().unwrap(),
                    entry["loyalty"].as_u64().unwrap(),
                )
            })
            .collect()
    };
    let drifting = Moves {
        away: Some(away),
        ..Moves::default()
    };
    // Nothing declared, nothing moves.
    let plain = run_table(
        &f,
        vec![],
        vec![],
        (vec![], Some(Allegiance::default())),
        24,
    )
    .unwrap();
    assert!(free[..3].iter().all(|id| moved(&plain, *id).is_empty()));
    let runtime = run_table(&f, vec![], vec![], (vec![], Some(table(drifting))), 24).unwrap();
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    // Whoever lives where the commander does hears from the firm.
    assert!(moved(&runtime, 2).is_empty());
    assert_eq!(runtime.world().loyalty(PersonId(2), None), 100);
    // The other two have had no word for 8 ticks at tick 8 and lose 5 each
    // period from then on.
    for id in &free[..3] {
        let rows = moved(&runtime, *id);
        assert_eq!(
            rows.iter().map(|row| row.0).collect::<Vec<_>>(),
            vec![8, 12, 16, 20, 24],
            "{rows:?}"
        );
        assert!(rows.iter().all(|row| row.1 == "away" && row.2 == -5));
        assert_eq!(rows.last().unwrap().3, 75);
        assert_eq!(runtime.world().loyalty(PersonId(*id), None), 75);
    }
    // Being paid is word from it. The market pays those at its site; with
    // an office of its own held by Person 3 and two more members, living
    // at one place not counting, those it pays do not drift and with pay
    // not counting they do.
    let market = edited(&enlisting(&f, &free[3..5], market_id.0, firm_id.0), |raw| {
        raw["institutions"]["organizations"][market_id.0.to_string()]["offices"] = json!([{
            "acting": [], "cardinality": 1, "history": [], "id": 9, "name": "Steward",
            "required_skills": [],
            "titular": [{
                "end": null, "end_reason": null, "person": 3, "start": 0,
                "suspended": false, "temporary": false,
            }],
        }]);
    });
    let apart = |paid: bool| {
        let rule = Moves {
            away: Some(Away {
                same_place: false,
                paid,
                ..away
            }),
            ..Moves::default()
        };
        run_table(&market, vec![], vec![], (vec![], Some(table(rule))), 24).unwrap()
    };
    let (paid, unheard) = (apart(true), apart(false));
    for id in &free[3..5] {
        // A period is without word exactly where the ledger has nothing
        // moved to them from the market in the 8 ticks before.
        let economy = paid.world().economy();
        let owner = |account: Option<fde_core::economy::AccountId>| {
            account.map(|account| economy.accounts[&account].owner)
        };
        let word = |at: u64| {
            economy.ledger.iter().any(|row| {
                row.movement == fde_core::economy::LedgerMovement::Transfer
                    && owner(row.from) == Some(AccountOwner::Organization(market_id))
                    && owner(row.to) == Some(AccountOwner::Person(PersonId(*id)))
                    && row.tick.get() > at - 8
                    && row.tick.get() <= at
            })
        };
        let rows: Vec<u64> = moved(&paid, *id).iter().map(|row| row.0).collect();
        let silent: Vec<u64> = [8, 12, 16, 20, 24]
            .into_iter()
            .filter(|at| !word(*at))
            .collect();
        assert_eq!(rows, silent);
        assert!(
            rows.len() < 5,
            "the market paid them at some time: {rows:?}"
        );
        assert_eq!(
            u64::from(paid.world().loyalty(PersonId(*id), None)),
            100 - 5 * rows.len() as u64
        );
        assert_eq!(
            moved(&unheard, *id)
                .iter()
                .map(|row| row.0)
                .collect::<Vec<_>>(),
            vec![8, 12, 16, 20, 24]
        );
    }
    // Person 3 holds the office and is not away from it.
    assert!(moved(&unheard, 3).is_empty());
    // With neither counting as word from it, living beside the commander
    // is no help.
    let deaf = Moves {
        away: Some(Away {
            same_place: false,
            paid: false,
            ..away
        }),
        ..Moves::default()
    };
    let nothing = run_table(&f, vec![], vec![], (vec![], Some(table(deaf))), 24).unwrap();
    assert_eq!(nothing.world().loyalty(PersonId(2), None), 75);
    // Whoever holds the office is who the others are away from: the
    // commander does not drift, and an organization with no office held
    // has nobody to be away from.
    assert!(moved(&nothing, 1).is_empty());
    assert!(moved(&nothing, 3).is_empty());
    assert!(
        nothing.world().institutions().organizations[&market_id]
            .offices
            .is_empty()
    );
    // Bounded.
    for wrong in [
        Away {
            after_ticks: 0,
            ..away
        },
        Away { by: 101, ..away },
    ] {
        let wrong = Moves {
            away: Some(wrong),
            ..Moves::default()
        };
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table(wrong))), 0).is_err());
    }
    // Owed a wage past due by their own organization: the market cannot
    // pay (its money is moved away) and its member thinks less of it for
    // each period that lasts.
    let owing = |unpaid: u8| {
        let mut scenario = firm(&f, vec![]);
        scenario.config.regime.as_mut().unwrap().allegiance = Some(table(Moves {
            unpaid,
            ..Moves::default()
        }));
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
        runtime.step_n(40).unwrap();
        runtime
    };
    let late = owing(10);
    assert!(wage_debt(&late) > 0, "the market owes late wages");
    let rows = moved(&late, 3);
    assert!(!rows.is_empty(), "the market's member is owed");
    assert!(rows.iter().all(|row| row.1 == "unpaid" && row.2 == -10));
    assert_eq!(
        u64::from(late.world().loyalty(PersonId(3), None)),
        100u64.saturating_sub(10 * rows.len() as u64)
    );
    // Each row is of a period in which a wage of the market to them was
    // past due.
    for row in &rows {
        assert!(late.world().obligations().iter().any(|debt| {
            debt.terms.kind == ObligationKind::Wage
                && debt.debtor_owner == AccountOwner::Organization(market_id)
                && debt.creditor_owner == AccountOwner::Person(PersonId(3))
                && debt.terms.due_at.get() < row.0
        }));
    }
    // Those of the firm are not owed by the firm.
    assert!(moved(&late, 2).is_empty());
    assert!(moved(&owing(0), 3).is_empty());
}

/// Somebody suspended from an office thinks less of the organization each
/// period it lasts, and those who worked beside somebody it expels think
/// less of it once, but for whoever knew what the expelled was.
#[test]
fn a_suspension_and_a_purge_move_loyalty() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::Moves;
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let (agent, knower) = (free[0], free[1]);
    // Four join the firm; the first is the ring's in secret, the second knows.
    let mut f = joining(&f, &free[..4], firm.0);
    let world = &mut f.scenario.world;
    world
        .affiliate(AffiliateInput {
            subject: PersonId(agent),
            organization: ring,
            secret: true,
            loyalty: 80,
        })
        .unwrap();
    world
        .learn_affiliation(PersonId(knower), PersonId(agent), ring)
        .unwrap();
    let table = |moves: Moves| Allegiance {
        forbidden: vec![(firm, ring)],
        report_ticks: 4,
        expels: true,
        moves: Some(moves),
        ..Allegiance::default()
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let purging = Moves {
        purged: 10,
        ..Moves::default()
    };
    let runtime = run_table(&f, vec![], vec![], (vec![], Some(table(purging))), 24).unwrap();
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    let out = said(&runtime, "expelled");
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0]["person"], agent);
    let moved = said(&runtime, "loyalty_moved");
    // Beside them are the two who live where they do and did not know.
    let beside = [free[2], free[3]];
    assert_eq!(
        moved
            .iter()
            .map(|row| row["person"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        beside,
        "{moved:?}"
    );
    for row in &moved {
        assert_eq!(
            (
                &row["cause"],
                &row["by"],
                &row["over"],
                &row["tick"],
                &row["organization"]
            ),
            (
                &json!("purged"),
                &json!(-10),
                &json!(agent),
                &out[0]["tick"],
                &json!(firm.0)
            )
        );
        assert_eq!(row["loyalty"], 90);
    }
    for id in beside {
        assert_eq!(runtime.world().loyalty(PersonId(id), None), 90);
    }
    // Whoever knew, the commander who put them out and Person 2, who lives
    // elsewhere, think no less of the firm for it.
    assert_eq!(runtime.world().loyalty(PersonId(2), None), 100);
    assert_eq!(runtime.world().loyalty(PersonId(knower), None), 100);
    assert_eq!(runtime.world().loyalty(PersonId(1), None), 100);
    // Not declared, an expulsion moves nothing.
    let plain = run_table(
        &f,
        vec![],
        vec![],
        (vec![], Some(table(Moves::default()))),
        24,
    )
    .unwrap();
    assert_eq!(said(&plain, "expelled").len(), 1);
    assert!(said(&plain, "loyalty_moved").is_empty());
    // The commander suspended.
    let suspended = edited(&f, |raw| {
        raw["institutions"]["organizations"]["1"]["offices"][0]["titular"][0]["suspended"] =
            json!(true);
    });
    let resenting = Moves {
        punished: 5,
        ..Moves::default()
    };
    let runtime = run_table(
        &suspended,
        vec![],
        vec![],
        (vec![], Some(table(resenting))),
        12,
    )
    .unwrap();
    let rows: Vec<_> = said(&runtime, "loyalty_moved")
        .into_iter()
        .filter(|row| row["cause"] == "punished")
        .collect();
    assert_eq!(
        rows.iter()
            .map(|row| (
                row["person"].as_u64().unwrap(),
                row["tick"].as_u64().unwrap()
            ))
            .collect::<Vec<_>>(),
        vec![(1, 4), (1, 8), (1, 12)],
        "{rows:?}"
    );
    assert_eq!(runtime.world().loyalty(PersonId(1), None), 85);
    // Bounded.
    let wrong = Moves {
        purged: 101,
        ..Moves::default()
    };
    assert!(run_table(&f, vec![], vec![], (vec![], Some(table(wrong))), 0).is_err());
}

/// Members of one organization who live at one place and share a cause
/// leave it together and found one of their own, where the world lets new
/// ones be founded: little left of what they feel for it, no word from it
/// for long, or a wage it owes them past due.
#[test]
fn those_who_share_a_cause_break_away_and_found_their_own() {
    use fde_runtime::{Away, Breakaway, Moves};
    use inside::*;
    use yard::*;
    let (firm_id, market_id) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    // Three who live at the market join the firm, whose commander lives at
    // the generator with Person 2.
    // Both may have one founded out of them.
    let f = enlisting(&f, &free[..3], firm_id.0, market_id.0);
    let f = mode(&mode(&f, firm_id.0, "dynamic"), market_id.0, "dynamic");
    let drift = Moves {
        away: Some(Away {
            after_ticks: 8,
            by: 5,
            same_place: true,
            paid: true,
            visit: false,
            delivery: false,
        }),
        ..Moves::default()
    };
    let low = Breakaway {
        at_least: 2,
        low: Some(80),
        away: None,
        grievance: false,
        suspected: None,
        purged: None,
        figure: None,
        rival: 40,
        founds: true,
        defects: None,
        inner: None,
        remerge: None,
    };
    let table = |moves: Option<Moves>, breakaway: Breakaway| Allegiance {
        moves,
        breakaway: Some(breakaway),
        ..Allegiance::default()
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let run = |f: &Fixture, table: Allegiance, ticks: u32| {
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    // They lose 5 a period from tick 8 and are at 80 at tick 20.
    let runtime = run(&f, table(Some(drift), low), 32);
    let rows = said(&runtime, "broke_away");
    assert_eq!(rows.len(), 1, "{rows:?}");
    let row = &rows[0];
    let new = OrganizationId(row["organization"].as_u64().unwrap());
    assert_eq!(
        (&row["tick"], &row["origin"], &row["people"], &row["leader"]),
        (
            &json!(20),
            &json!(firm_id.0),
            &json!(free[..3]),
            &json!(free[0])
        )
    );
    for id in &free[..3] {
        assert_eq!(row["causes"][id.to_string()], json!(["low"]));
    }
    assert!(new != firm_id && new != market_id);
    let world = runtime.world();
    let organizations = &world.institutions().organizations;
    let members = |id: OrganizationId| -> Vec<u64> {
        organizations[&id]
            .members
            .iter()
            .filter(|row| row.left.is_none())
            .map(|row| row.person.0)
            .collect()
    };
    assert_eq!(members(new), free[..3]);
    assert_eq!(members(firm_id), vec![1, 2]);
    // It is against the one it left, and they feel for it what one feels
    // for one's own.
    assert!(
        organizations[&new]
            .relations
            .iter()
            .any(|relation| relation.target == firm_id && relation.hostility == 40)
    );
    for id in &free[..3] {
        let person = &world.people()[&PersonId(*id)];
        assert_eq!(person.relations.membership, Some(new));
        assert_eq!(world.loyalty(PersonId(*id), None), 100);
    }
    // Nobody is away from an organization with no office held.
    assert!(
        said(&runtime, "loyalty_moved")
            .iter()
            .all(|row| row["tick"].as_u64().unwrap() <= 20)
    );
    // Too few for the number declared, or a world that founds none: they stay.
    for stays in [
        Breakaway { at_least: 4, ..low },
        Breakaway {
            founds: false,
            ..low
        },
    ] {
        let runtime = run(&f, table(Some(drift), stays), 32);
        assert!(said(&runtime, "broke_away").is_empty());
        assert_eq!(members_of(&runtime, firm_id).len(), 5);
    }
    // No word for 8 ticks is a cause of its own, with nothing moving what
    // they feel.
    let unheard = Breakaway {
        low: None,
        away: Some(Away {
            after_ticks: 8,
            by: 1,
            same_place: true,
            paid: true,
            visit: false,
            delivery: false,
        }),
        ..low
    };
    let runtime = run(&f, table(None, unheard), 12);
    let rows = said(&runtime, "broke_away");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (&rows[0]["tick"], &rows[0]["people"]),
        (&json!(8), &json!(free[..3]))
    );
    assert_eq!(rows[0]["causes"][free[0].to_string()], json!(["away"]));
    // A wage owed past due: the market, with an office held by Person 3
    // and two more members, cannot pay.
    let market = edited(&enlisting(&f, &free[3..5], market_id.0, firm_id.0), |raw| {
        raw["institutions"]["organizations"][market_id.0.to_string()]["offices"] = json!([{
            "acting": [], "cardinality": 1, "history": [], "id": 9, "name": "Steward",
            "required_skills": [],
            "titular": [{
                "end": null, "end_reason": null, "person": 3, "start": 0,
                "suspended": false, "temporary": false,
            }],
        }]);
    });
    let owed = Breakaway {
        low: None,
        grievance: true,
        ..low
    };
    let mut scenario = firm(&market, vec![]);
    scenario.config.regime.as_mut().unwrap().allegiance = Some(table(None, owed));
    let mut runtime = Runtime::new(scenario).unwrap();
    let economy = runtime.world().economy();
    let site = economy.accounts[&market.market].location;
    let wallet = economy
        .accounts
        .values()
        .find(|account| {
            account.location == site && account.owner == AccountOwner::Person(PersonId(1))
        })
        .or_else(|| {
            economy.accounts.values().find(|account| {
                account.location == site && matches!(account.owner, AccountOwner::Person(_))
            })
        })
        .unwrap()
        .id;
    let all = economy.try_available(market.market, CREDITS).unwrap();
    let drain = Command::new(
        "drain",
        &runtime,
        CommandPayload::Transfer {
            from: market.market,
            to: wallet,
            resource: CREDITS,
            amount: all,
        },
    );
    runtime.enqueue(drain).unwrap();
    runtime.step_n(40).unwrap();
    let rows = said(&runtime, "broke_away");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["origin"], market_id.0);
    let people: Vec<u64> = rows[0]["people"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_u64().unwrap())
        .collect();
    assert!(people.len() >= 2 && people.iter().all(|id| free[3..5].contains(id)));
    let at = rows[0]["tick"].as_u64().unwrap();
    for id in &people {
        assert_eq!(rows[0]["causes"][id.to_string()], json!(["grievance"]));
        assert!(runtime.world().obligations().iter().any(|debt| {
            debt.terms.kind == ObligationKind::Wage
                && debt.debtor_owner == AccountOwner::Organization(market_id)
                && debt.creditor_owner == AccountOwner::Person(PersonId(*id))
                && debt.terms.due_at.get() < at
        }));
    }
    // Bounded.
    for wrong in [
        Breakaway { at_least: 1, ..low },
        Breakaway {
            low: Some(101),
            ..low
        },
        Breakaway { rival: 101, ..low },
        Breakaway { low: None, ..low },
    ] {
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table(None, wrong))), 0).is_err());
    }
}

/// `organization` with the lifecycle `mode` named.
fn mode(f: &Fixture, organization: u64, mode: &str) -> Fixture {
    yard::edited(f, |raw| {
        raw["institutions"]["organizations"][organization.to_string()]["lifecycle_mode"] =
            json!(mode);
    })
}

fn members_of(runtime: &Runtime, organization: OrganizationId) -> Vec<u64> {
    runtime.world().institutions().organizations[&organization]
        .members
        .iter()
        .filter(|row| row.left.is_none())
        .map(|row| row.person.0)
        .collect()
}

/// Three more causes: being taken for disloyal by those beside them,
/// having been expelled together, and somebody to follow, living or dead.
/// Somebody is put out by those of their organization who are not
/// themselves openly of the other one. Where there is nobody such, nobody
/// is expelled: two who are both openly of an organization theirs forbids
/// do not put each other out. One who is of it in secret keeps their cover
/// and goes along.
#[test]
fn nobody_is_expelled_where_everybody_is_of_the_other_organization() {
    use fde_core::world::AffiliateInput;
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let table = Allegiance {
        forbidden: vec![(firm, ring)],
        expels: true,
        ..Allegiance::default()
    };
    let expelled = |f: &Fixture| -> Vec<u64> {
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table.clone())), 8).unwrap();
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == "expelled")
            .map(|entry| entry["person"].as_u64().unwrap())
            .collect()
    };
    let openly = |f: &Fixture, people: &[u64]| {
        let mut f = Fixture {
            scenario: f.scenario.clone(),
            market: f.market,
            court: f.court,
        };
        for id in people {
            f.scenario
                .world
                .affiliate(AffiliateInput {
                    subject: PersonId(*id),
                    organization: firm,
                    secret: false,
                    loyalty: 50,
                })
                .unwrap();
        }
        f
    };
    // The ring is these alone, and all of them are openly the firm's.
    let ring_of: Vec<u64> = f.scenario.world.institutions().organizations[&ring]
        .members
        .iter()
        .filter(|row| row.left.is_none())
        .map(|row| row.person.0)
        .collect();
    assert!(!ring_of.is_empty());
    assert!(expelled(&openly(&f, &ring_of)).is_empty());
    // With one more of the ring who is not the firm's, they are put out.
    let joined = joining(&f, &free[..1], ring.0);
    assert_eq!(expelled(&openly(&joined, &ring_of)), ring_of);
    // And that one too being the firm's, again nobody is.
    let mut all = ring_of.clone();
    all.push(free[0]);
    assert!(expelled(&openly(&joined, &all)).is_empty());
    // But being the firm's in secret, they keep their cover and put the
    // others out.
    let mut covert = openly(&joined, &ring_of);
    covert
        .scenario
        .world
        .affiliate(AffiliateInput {
            subject: PersonId(free[0]),
            organization: firm,
            secret: true,
            loyalty: 50,
        })
        .unwrap();
    assert_eq!(expelled(&covert), ring_of);
}

/// Nothing is done where there is nobody to do it. A leader does not send
/// themself into another organization. A merger nobody can ask for is not
/// refused: it waits. Somebody found out is not said to be trusted less
/// where nobody works beside them, nor dropped by an organization with
/// nobody in it.
#[test]
fn nothing_is_done_where_there_is_nobody_to_do_it() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Merger, Operative, Plant, Takeover};
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let run = |f: &Fixture, table: Allegiance, ticks: u32| {
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let clone = |f: &Fixture| Fixture {
        scenario: f.scenario.clone(),
        market: f.market,
        court: f.court,
    };
    let ring_of: Vec<u64> = f.scenario.world.institutions().organizations[&ring]
        .members
        .iter()
        .filter(|row| row.left.is_none())
        .map(|row| row.person.0)
        .collect();
    assert!(
        f.scenario.world.institutions().organizations[&ring]
            .offices
            .is_empty()
    );

    // The ring has no office: its first member leads it. Against the firm,
    // it sends one of the others, never its leader; alone, nobody.
    let sending = Allegiance {
        plant: Some(Plant {
            who: EVERYBODY,
            loyal_at_least: 50,
            cover: 60,
            once: false,
        }),
        ..Allegiance::default()
    };
    let against = |f: &Fixture| {
        edited(f, |raw| {
            raw["institutions"]["organizations"]["2"]["relations"] = json!([{
                "target": 1, "trust": 0, "hostility": 80, "dependence": 0,
                "legal_cooperation": 0,
            }]);
        })
    };
    let alone = run(&against(&f), sending.clone(), 12);
    let from_ring = |runtime: &Runtime| -> Vec<u64> {
        said(runtime, "planted")
            .iter()
            .filter(|entry| entry["main"] == ring.0)
            .map(|entry| entry["person"].as_u64().unwrap())
            .collect()
    };
    assert!(!from_ring(&alone).contains(&ring_of[0]), "{ring_of:?}");
    assert!(members_of(&alone, ring).contains(&ring_of[0]));
    let more = run(&against(&joining(&f, &free[..2], ring.0)), sending, 12);
    let sent = from_ring(&more);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_ne!(sent[0], ring_of[0]);
    // Who sent them is on the row: the ring's leader.
    for entry in said(&more, "planted") {
        if entry["main"] == ring.0 {
            assert_eq!(entry["by"], ring_of[0], "{entry}");
        }
    }

    // The firm is the ring's by its one office holder, and nobody is left
    // in the ring to answer for a merger. It is not refused; it waits.
    let empty = edited(&f, |raw| {
        raw["institutions"]["organizations"]["2"]["members"] = json!([]);
        for id in &ring_of {
            raw["people"][id.to_string()]["relations"]["membership"] = json!(null);
        }
    });
    let merger = Allegiance {
        takeover: Some(Takeover {
            merger: Some(Merger {
                after_ticks: 4,
                rest_loyalty: 20,
            }),
            ..Takeover::default()
        }),
        ..Allegiance::default()
    };
    let mut taken = edited(&mode(&mode(&empty, 1, "dynamic"), 2, "dynamic"), |raw| {
        raw["institutions"]["organizations"]["1"]["capacities"] = json!([["operating", 1]]);
    });
    taken
        .scenario
        .world
        .affiliate(AffiliateInput {
            subject: PersonId(1),
            organization: ring,
            secret: true,
            loyalty: 90,
        })
        .unwrap();
    taken
        .scenario
        .world
        .shift_loyalty(PersonId(1), None, -60)
        .unwrap();
    assert_eq!(taken.scenario.world.controller_of(firm), Some(ring));
    let waiting = run(&taken, merger, 16);
    assert!(
        said(&waiting, "merger_denied").is_empty(),
        "{:?}",
        said(&waiting, "merger_denied")
    );
    assert!(said(&waiting, "merged_openly").is_empty());
    assert_eq!(waiting.holds()[&firm].denied, None);

    // Person 2 is the firm's with nobody beside them but its office
    // holder, who knows they are the ring's and tells.
    let burned = |f: &Fixture| {
        let mut f = clone(f);
        let world = &mut f.scenario.world;
        world
            .affiliate(AffiliateInput {
                subject: PersonId(2),
                organization: ring,
                secret: true,
                loyalty: 80,
            })
            .unwrap();
        world
            .learn_affiliation(PersonId(1), PersonId(2), ring)
            .unwrap();
        f
    };
    let telling = |terms: Vec<(OrganizationId, Operative)>| Allegiance {
        report_ticks: 4,
        distrust: 30,
        terms,
        ..Allegiance::default()
    };
    // Whose office they answer to is beside them, and trusts them less.
    let kept = run(&burned(&f), telling(vec![]), 16);
    assert_eq!(said(&kept, "reported").len(), 1);
    assert_eq!(said(&kept, "distrusted").len(), 1);
    assert_eq!(kept.world().seen_loyalty(PersonId(1), PersonId(2)), 70);
    // The ring drops whoever is found out; with nobody in it, nobody does.
    let dropping = telling(vec![(ring, Operative::Drop)]);
    let dropped = run(&burned(&f), dropping.clone(), 16);
    assert_eq!(said(&dropped, "dropped").len(), 1);
    let nobody = run(&burned(&empty), dropping, 16);
    assert_eq!(said(&nobody, "reported").len(), 1);
    assert!(said(&nobody, "dropped").is_empty());
    assert!(nobody.world().affiliation(PersonId(2), ring).is_some());
}

/// Whoever does a thing is on its record. A vacant seat is filled by one
/// who exercises an office of the organization and is free; with none, it
/// stays vacant. Somebody is put out by one of the organization who is not
/// openly of the other: whoever leads it, where that is one of them.
#[test]
fn what_is_done_names_who_did_it() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Capture, Takeover};
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let run = |f: &Fixture, table: Allegiance| {
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), 12).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    // `agent` of the firm is the ring's in secret and feels little for it.
    let with = |f: &Fixture, agent: u64| {
        let mut fixture = Fixture {
            scenario: f.scenario.clone(),
            market: f.market,
            court: f.court,
        };
        let world = &mut fixture.scenario.world;
        world
            .affiliate(AffiliateInput {
                subject: PersonId(agent),
                organization: ring,
                secret: true,
                loyalty: 90,
            })
            .unwrap();
        world.shift_loyalty(PersonId(agent), None, -60).unwrap();
        fixture
    };
    // The firm has a second office, with nobody in it; Person 1 commands.
    let seat = edited(&joining(&f, &free[..3], firm.0), |raw| {
        raw["institutions"]["organizations"]["1"]["offices"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "acting": [], "cardinality": 1, "history": [], "id": 9,
                "name": "Quartermaster", "required_skills": [], "titular": [],
            }));
    });
    let capturing = Allegiance {
        takeover: Some(Takeover {
            capture: Some(Capture { who: EVERYBODY }),
            ..Takeover::default()
        }),
        ..Allegiance::default()
    };
    let taken = run(&with(&seat, free[1]), capturing.clone());
    let rows = said(&taken, "office_captured");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["by"], json!(1));
    // The commander suspended, nobody exercises an office: nobody appoints.
    let headless = edited(&with(&seat, free[1]), |raw| {
        raw["institutions"]["organizations"]["1"]["offices"][0]["titular"][0]["suspended"] =
            json!(true);
    });
    let vacant = run(&headless, capturing);
    assert!(said(&vacant, "office_captured").is_empty());
    assert!(vacant.world().appointment_receipts().is_empty());

    // Found out, the agent is put out by the commander.
    let mut known = with(&joining(&f, &free[..3], firm.0), free[0]);
    known
        .scenario
        .world
        .learn_affiliation(PersonId(free[1]), PersonId(free[0]), ring)
        .unwrap();
    let out = run(
        &known,
        Allegiance {
            forbidden: vec![(firm, ring)],
            report_ticks: 4,
            expels: true,
            ..Allegiance::default()
        },
    );
    let rows = said(&out, "expelled");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["by"], json!(1));
}

/// A jail acts through its officers. Whoever is taken in is taken by one,
/// and a search is made by one: with no member of the executor fit to
/// serve, nobody is taken in. A captor brought back is in custody: the
/// guard they held is freed, whatever the captor holds against them.
#[test]
fn a_jail_does_nothing_without_an_officer() {
    use inside::*;
    use yard::*;
    let f = fixture();
    let court = court_of(&f);
    let officers: Vec<u64> = f.scenario.world.institutions().organizations[&court]
        .members
        .iter()
        .filter(|row| row.left.is_none())
        .map(|row| row.person.0)
        .collect();
    let searching = Conduct {
        escape: Some(ONCE),
        reckoning: Some(RECKON),
        inside: Some(Inside {
            contraband: Some(Contraband {
                who: EVERYBODY,
                after_ticks: 4,
                chance_bonus: 60,
                search_every: 4,
                find_chance: 100,
                added_ticks: 2,
                goods: None,
            }),
            ..Inside::default()
        }),
        ..QUIET
    };
    let searched = run_for(&f, searching, 16, 80);
    let (taken, found) = (
        acts(&searched, "detained"),
        acts(&searched, "contraband_found"),
    );
    assert!(!taken.is_empty() && !found.is_empty());
    for row in taken.iter().chain(&found) {
        let officer = row["officer"].as_u64().unwrap_or_else(|| panic!("{row}"));
        assert!(officers.contains(&officer), "{row}");
        // Nobody takes themselves in or searches themselves.
        assert_ne!(row["debtor"], officer, "{row}");
    }
    // One of the jail's own is taken in by another of them, and by nobody
    // where they are the only one.
    let debtors: std::collections::BTreeSet<u64> = taken
        .iter()
        .map(|row| row["debtor"].as_u64().unwrap())
        .collect();
    assert!(
        officers.len() > 1 || officers.iter().all(|officer| !debtors.contains(officer)),
        "{officers:?} {debtors:?}"
    );
    // Every officer hurt from the start: nobody is taken in.
    let unfit = edited(&f, |raw| {
        for officer in &officers {
            raw["people"][officer.to_string()]["injured_until"] = json!(100_000);
            raw["people"][officer.to_string()]["health"] = json!({"injured": 20});
        }
    });
    let nobody = run_for(&unfit, searching, 16, 80);
    assert!(acts(&nobody, "detained").is_empty());
    assert!(acts(&nobody, "contraband_found").is_empty());
    // Whoever is locked alone is locked there by an officer.
    let locking = Conduct {
        inside: searching.inside.map(|inside| Inside {
            solitary: Some(Solitary {
                ticks: 1_000,
                for_misconduct: false,
                for_failed_escape: false,
                for_contraband: true,
            }),
            ..inside
        }),
        ..searching
    };
    let locked = run_for(&f, locking, 16, 80);
    let alone = acts(&locked, "solitary");
    assert!(!alone.is_empty(), "nobody was put in solitary");
    for row in &alone {
        let officer = row["officer"].as_u64().unwrap_or_else(|| panic!("{row}"));
        assert!(officers.contains(&officer), "{row}");
    }

    // A captor with a grudge who is brought back harms nobody.
    let grudges = Grudges {
        at: 30,
        taken_in: 40,
        brought_back: 0,
        punished: 0,
        attacked: 0,
        fades: 0,
    };
    let bitter = Conduct {
        escape: Some(NO_ESCAPE),
        reckoning: Some(Reckoning {
            violence: Some(Violence {
                grudge: Some(GrudgeHarm::Injure),
                hostage: Some(GuardHostage {
                    who: EVERYBODY,
                    slows_pursuit: 4,
                    free_after: None,
                    ransom: None,
                    own: None,
                }),
                ..HARM
            }),
            ..BREAKOUT
        }),
        grudges: Some(grudges),
        ..QUIET
    };
    let back = run(&f, bitter, 80);
    let freed: Vec<_> = acts(&back, "hostage_freed")
        .into_iter()
        .filter(|row| row["why"] == "recaptured")
        .collect();
    assert!(!freed.is_empty(), "{:?}", listed(&back, "prosecuted"));
    assert!(acts(&back, "hostage_harmed").is_empty());
}

/// An executor carries out an order through one of its own who is alive,
/// free and unhurt, and the row names them. With nobody such it carries out
/// nothing: the next executor the table names does, and with none the order
/// stands unexecuted and the record says where nobody was to be had.
#[test]
fn an_order_is_carried_out_by_somebody_of_the_executor() {
    use yard::edited;
    let (f, police) = policed(&fixture());
    let court = court_of(&f);
    let mut profile = civil(&f);
    profile.executor = police;
    let base = lending(&f, Some(profile.clone()), 40);
    let of_police = members_of(&base, police);
    let of_court = members_of(&base, court);
    let garnished = listed(&base, "garnished");
    assert!(!garnished.is_empty(), "nothing was garnished");
    for row in &garnished {
        let officer = row["officer"].as_u64().unwrap_or_else(|| panic!("{row}"));
        assert!(of_police.contains(&officer), "{row}");
    }
    assert!(listed(&base, "refused").is_empty());

    // Everybody of the police hurt from the start: nothing is garnished.
    let unfit = edited(&f, |raw| {
        for officer in &of_police {
            raw["people"][officer.to_string()]["injured_until"] = json!(100_000);
            raw["people"][officer.to_string()]["health"] = json!({"injured": 20});
        }
    });
    let nobody = lending(&unfit, Some(profile.clone()), 40);
    assert!(
        listed(&nobody, "garnished").is_empty(),
        "{:?}",
        listed(&nobody, "garnished")
    );
    let passed = listed(&nobody, "refused");
    assert!(!passed.is_empty());
    for row in &passed {
        assert_eq!(row["order"], "garnish", "{row}");
        assert_eq!(row["nobody_at"], json!([police]), "{row}");
        assert_eq!(row["refused_by"], json!([]), "{row}");
        assert!(row["executor"].is_null(), "{row}");
    }
    assert!(
        nobody
            .world()
            .obligation_receipts()
            .iter()
            .all(|receipt| { !matches!(receipt.input.command, ObligationCommand::Garnish { .. }) })
    );

    // The court named to stand in: one of the court garnishes.
    profile.substitutes = vec![court];
    let stood_in = lending(&unfit, Some(profile.clone()), 40);
    let garnished = listed(&stood_in, "garnished");
    assert!(!garnished.is_empty());
    for row in &garnished {
        let officer = row["officer"].as_u64().unwrap_or_else(|| panic!("{row}"));
        assert!(of_court.contains(&officer), "{row}");
    }
    let passed = listed(&stood_in, "refused");
    assert!(!passed.is_empty());
    for row in &passed {
        assert_eq!(row["nobody_at"], json!([police]), "{row}");
        assert_eq!(row["executor"], json!(court), "{row}");
    }
    let loaded = Runtime::load_json(&stood_in.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), stood_in.state_hash().unwrap());

    // A private table has no executor: what it does names its collector.
    let plain = fixture();
    let shark = run_shark(&plain, None, 24);
    let recoveries = |runtime: &Runtime| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery")
            .map(|event| event.inputs["collector"].clone())
            .collect()
    };
    let named = recoveries(&shark);
    assert!(!named.is_empty());
    assert!(
        named.iter().all(|who| *who == json!(steward(&plain))),
        "{named:?}"
    );
    assert!(recoveries(&base).iter().all(serde_json::Value::is_null));
}

/// The same for an order against an organization: an employer's late wages
/// are garnished by somebody of the executor, and by nobody where it has
/// nobody alive, free and unhurt.
#[test]
fn late_wages_are_garnished_by_somebody_of_the_executor() {
    let f = fixture();
    let court = court_of(&f);
    // As in the wage garnishing test: the market's money leaves at once and
    // 5 credits come back at tick 28.
    let go = |f: &Fixture| {
        let mut profile = civil(f);
        profile.employers = vec!["market".into()];
        profile.steps[0].kind = RecoveryKind::Garnish {
            share_ppm: 1_000_000,
            protected: q(1_000),
        };
        let mut runtime = Runtime::new(firm(f, vec![profile])).unwrap();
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
    let base = go(&f);
    let of_court = members_of(&base, court);
    let garnished = listed(&base, "garnished");
    assert!(!garnished.is_empty(), "no wages were garnished");
    for row in &garnished {
        let officer = row["officer"].as_u64().unwrap_or_else(|| panic!("{row}"));
        assert!(of_court.contains(&officer), "{row}");
    }

    let unfit = yard::edited(&f, |raw| {
        for officer in &of_court {
            raw["people"][officer.to_string()]["injured_until"] = json!(100_000);
            raw["people"][officer.to_string()]["health"] = json!({"injured": 20});
        }
    });
    let nobody = go(&unfit);
    assert!(wage_debt(&nobody) > 0, "the market owes late wages");
    assert!(
        listed(&nobody, "garnished").is_empty(),
        "{:?}",
        listed(&nobody, "garnished")
    );
    let blocked: u64 = nobody
        .events()
        .iter()
        .filter(|event| event.kind == "regime_recovery")
        .map(|event| event.inputs["blocked"].as_u64().unwrap_or(0))
        .sum();
    assert!(blocked > 0);
}

#[test]
fn the_suspected_the_purged_and_followers_break_away() {
    use fde_core::world::{AffiliateInput, AssaultHarm, AssaultInput};
    use fde_runtime::{Breakaway, Figure, Operative};
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    // Four who live at the market join the firm.
    let f = mode(&joining(&f, &free[..4], firm.0), firm.0, "dynamic");
    let none = Breakaway {
        at_least: 2,
        low: None,
        away: None,
        grievance: false,
        suspected: None,
        purged: None,
        figure: None,
        rival: 60,
        founds: true,
        defects: None,
        inner: None,
        remerge: None,
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let run = |f: &Fixture, table: Allegiance, ticks: u32| {
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let of = |breakaway: Breakaway| Allegiance {
        breakaway: Some(breakaway),
        ..Allegiance::default()
    };
    // Suspected: one beside them takes two of the four for disloyal.
    let mut doubted = Fixture {
        scenario: f.scenario.clone(),
        market: f.market,
        court: f.court,
    };
    for id in &free[..2] {
        doubted
            .scenario
            .world
            .shift_seen_loyalty(PersonId(free[3]), PersonId(*id), -60)
            .unwrap();
    }
    let suspected = Breakaway {
        suspected: Some(50),
        ..none
    };
    let runtime = run(&doubted, of(suspected), 8);
    let rows = said(&runtime, "broke_away");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (&rows[0]["tick"], &rows[0]["origin"], &rows[0]["people"]),
        (&json!(4), &json!(firm.0), &json!(free[..2]))
    );
    assert_eq!(rows[0]["causes"][free[0].to_string()], json!(["suspected"]));
    // Nobody doubted, nobody leaves.
    assert!(said(&run(&f, of(suspected), 8), "broke_away").is_empty());
    // Purged: two are the ring's in secret, a third knows of both, the firm
    // expels them and the ring drops them. They found one against the firm.
    let mut purge = Fixture {
        scenario: f.scenario.clone(),
        market: f.market,
        court: f.court,
    };
    for id in &free[..2] {
        let world = &mut purge.scenario.world;
        world
            .affiliate(AffiliateInput {
                subject: PersonId(*id),
                organization: ring,
                secret: true,
                loyalty: 80,
            })
            .unwrap();
        world
            .learn_affiliation(PersonId(free[2]), PersonId(*id), ring)
            .unwrap();
    }
    let purging = |breakaway: Breakaway| Allegiance {
        forbidden: vec![(firm, ring)],
        report_ticks: 4,
        expels: true,
        terms: vec![(ring, Operative::Drop)],
        breakaway: Some(breakaway),
        ..Allegiance::default()
    };
    let purged = Breakaway {
        purged: Some(8),
        ..none
    };
    let runtime = run(&purge, purging(purged), 24);
    let out = said(&runtime, "expelled");
    assert_eq!(out.len(), 2, "{out:?}");
    let expelled_at = out[0]["tick"].as_u64().unwrap();
    let rows = said(&runtime, "broke_away");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (&rows[0]["origin"], &rows[0]["people"]),
        (&json!(firm.0), &json!(free[..2]))
    );
    assert_eq!(rows[0]["causes"][free[1].to_string()], json!(["purged"]));
    let at = rows[0]["tick"].as_u64().unwrap();
    assert!(
        at > expelled_at && at <= expelled_at + 8,
        "{at} {expelled_at}"
    );
    let new = OrganizationId(rows[0]["organization"].as_u64().unwrap());
    let organization = &runtime.world().institutions().organizations[&new];
    assert!(
        organization
            .relations
            .iter()
            .any(|relation| relation.target == firm && relation.hostility == 60)
    );
    assert_eq!(members_of(&runtime, new), free[..2]);
    // Not declared, the expelled stay nowhere.
    let runtime = run(
        &purge,
        purging(Breakaway {
            low: Some(0),
            ..none
        }),
        24,
    );
    assert_eq!(said(&runtime, "expelled").len(), 2);
    assert!(said(&runtime, "broke_away").is_empty());
    // A figure: two of the four trust the third of them.
    let following = |dead: bool| {
        let mut led = Fixture {
            scenario: f.scenario.clone(),
            market: f.market,
            court: f.court,
        };
        let world = &mut led.scenario.world;
        for id in &free[..2] {
            world
                .shift_regard(PersonId(*id), PersonId(free[2]), 70, 0)
                .unwrap();
        }
        // The second trusts the first besides.
        world
            .shift_regard(PersonId(free[1]), PersonId(free[0]), 40, 0)
            .unwrap();
        if dead {
            world
                .assault(AssaultInput {
                    input_id: "test:figure".into(),
                    observed_at: world.tick(),
                    source: "test".into(),
                    proof: "test".into(),
                    attacker: PersonId(1),
                    victim: PersonId(free[2]),
                    harm: AssaultHarm::Kill,
                })
                .unwrap();
        }
        led
    };
    let figure = Breakaway {
        figure: Some(Figure {
            who: EVERYBODY,
            trust: 60,
        }),
        ..none
    };
    let runtime = run(&following(false), of(figure), 8);
    let rows = said(&runtime, "broke_away");
    assert_eq!(rows.len(), 1, "{rows:?}");
    // The figure goes with them and leads.
    assert_eq!(
        (&rows[0]["people"], &rows[0]["figure"], &rows[0]["leader"]),
        (&json!(free[..3]), &json!(free[2]), &json!(free[2]))
    );
    assert_eq!(rows[0]["causes"][free[0].to_string()], json!(["figure"]));
    // Dead, they are followed all the same, and the follower the others
    // trust most leads.
    let runtime = run(&following(true), of(figure), 8);
    let rows = said(&runtime, "broke_away");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (&rows[0]["people"], &rows[0]["figure"], &rows[0]["leader"]),
        (&json!(free[..2]), &json!(free[2]), &json!(free[0]))
    );
    // Trusted too little, not followed.
    let cold = Breakaway {
        figure: Some(Figure {
            who: EVERYBODY,
            trust: 80,
        }),
        ..none
    };
    assert!(said(&run(&following(false), of(cold), 8), "broke_away").is_empty());
    // Bounded.
    for wrong in [
        Breakaway {
            suspected: Some(101),
            ..none
        },
        Breakaway {
            purged: Some(0),
            ..none
        },
        Breakaway {
            figure: Some(Figure {
                who: EVERYBODY,
                trust: 0,
            }),
            ..none
        },
    ] {
        assert!(run_table(&f, vec![], vec![], (vec![], Some(of(wrong))), 0).is_err());
    }
}

/// Where the world founds no new organization, those who would break away
/// go over together to an existing one that is against the one they leave.
#[test]
fn where_none_is_founded_they_defect_together() {
    use fde_runtime::Breakaway;
    use inside::*;
    use yard::*;
    let (firm, market) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    // Three join the firm; the market is against the firm (80).
    let mut f = enlisting(&joining(&f, &free[..3], firm.0), &[], market.0, firm.0);
    // The third, who lives where they do, takes two of them for disloyal.
    for id in &free[..2] {
        f.scenario
            .world
            .shift_seen_loyalty(PersonId(free[2]), PersonId(*id), -60)
            .unwrap();
    }
    let rule = Breakaway {
        at_least: 2,
        low: None,
        away: None,
        grievance: false,
        suspected: Some(50),
        purged: None,
        figure: None,
        rival: 60,
        founds: false,
        defects: Some(50),
        inner: None,
        remerge: None,
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let run = |rule: Breakaway| {
        let table = Allegiance {
            breakaway: Some(rule),
            ..Allegiance::default()
        };
        let runtime = run_table(&f, vec![], vec![], (vec![], Some(table)), 8).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let runtime = run(rule);
    assert!(said(&runtime, "broke_away").is_empty());
    let rows = said(&runtime, "defected_together");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (
            &rows[0]["tick"],
            &rows[0]["origin"],
            &rows[0]["organization"],
            &rows[0]["people"]
        ),
        (
            &json!(4),
            &json!(firm.0),
            &json!(market.0),
            &json!(free[..2])
        )
    );
    assert_eq!(rows[0]["causes"][free[0].to_string()], json!(["suspected"]));
    assert_eq!(members_of(&runtime, firm), vec![1, 2, free[2]]);
    assert_eq!(members_of(&runtime, market), vec![3, free[0], free[1]]);
    for id in &free[..2] {
        let world = runtime.world();
        assert_eq!(
            world.people()[&PersonId(*id)].relations.membership,
            Some(market)
        );
        assert_eq!(world.loyalty(PersonId(*id), None), 100);
        // What the firm's made of them is forgotten.
        assert_eq!(world.seen_loyalty(PersonId(2), PersonId(*id)), 100);
    }
    // Nobody against the firm enough to have them: they stay.
    let runtime = run(Breakaway {
        defects: Some(90),
        inner: None,
        ..rule
    });
    assert!(said(&runtime, "defected_together").is_empty());
    assert_eq!(members_of(&runtime, firm).len(), 5);
    // Neither declared: they stay.
    let runtime = run(Breakaway {
        defects: None,
        inner: None,
        remerge: None,
        ..rule
    });
    assert!(said(&runtime, "defected_together").is_empty());
    // The firm is fixed: none is founded out of it (FDE-04 § 7). That is on
    // record once, and where the world lets them they defect instead.
    let runtime = run(Breakaway {
        founds: true,
        ..rule
    });
    assert!(said(&runtime, "broke_away").is_empty());
    let denied = said(&runtime, "breakaway_denied");
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(
        (
            &denied[0]["tick"],
            &denied[0]["origin"],
            &denied[0]["mode"],
            &denied[0]["people"]
        ),
        (
            &json!(4),
            &json!(firm.0),
            &json!("fixed"),
            &json!(free[..2])
        )
    );
    assert_eq!(said(&runtime, "defected_together").len(), 1);
    assert_eq!(members_of(&runtime, market), vec![3, free[0], free[1]]);
    // With nowhere to defect to they stay, and it is said once in 8 ticks.
    let runtime = run(Breakaway {
        founds: true,
        defects: None,
        inner: None,
        ..rule
    });
    assert_eq!(said(&runtime, "breakaway_denied").len(), 1);
    assert!(said(&runtime, "defected_together").is_empty());
    assert_eq!(members_of(&runtime, firm).len(), 5);
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.breakaway_denials(), runtime.breakaway_denials());
    assert_eq!(
        runtime.breakaway_denials().get(&firm).copied(),
        Some(Tick::new(4))
    );
    // An organization that may only group within denies it the same.
    let within = mode(&f, firm.0, "internal_only");
    let table = |rule: Breakaway| Allegiance {
        breakaway: Some(rule),
        ..Allegiance::default()
    };
    let founding = Breakaway {
        founds: true,
        ..rule
    };
    let runtime = run_table(&within, vec![], vec![], (vec![], Some(table(founding))), 8).unwrap();
    let denied = said(&runtime, "breakaway_denied");
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(denied[0]["mode"], json!("internal_only"));
    assert!(said(&runtime, "broke_away").is_empty());
    // Out of a dynamic one they found, and nothing is denied.
    let open = mode(&f, firm.0, "dynamic");
    let runtime = run_table(&open, vec![], vec![], (vec![], Some(table(founding))), 8).unwrap();
    assert!(said(&runtime, "defected_together").is_empty());
    assert!(said(&runtime, "breakaway_denied").is_empty());
    assert_eq!(said(&runtime, "broke_away").len(), 1);
    assert!(runtime.breakaway_denials().is_empty());
    // Bounded.
    let wrong = Allegiance {
        breakaway: Some(Breakaway {
            defects: Some(0),
            inner: None,
            ..rule
        }),
        ..Allegiance::default()
    };
    assert!(run_table(&f, vec![], vec![], (vec![], Some(wrong)), 0).is_err());
}

/// Out of an organization that may only group within, those with cause
/// form a group in it, which whoever decides for it allows, and the group
/// gets a hidden organization they are of besides.
#[test]
fn where_only_groups_are_allowed_they_form_one_with_a_hidden_side() {
    use fde_runtime::{Breakaway, Inner};
    use inside::*;
    use yard::*;
    let firm = OrganizationId(1);
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let mut f = mode(&joining(&f, &free[..3], firm.0), firm.0, "internal_only");
    // The third, who lives where they do, takes two of them for disloyal.
    for id in &free[..2] {
        f.scenario
            .world
            .shift_seen_loyalty(PersonId(free[2]), PersonId(*id), -60)
            .unwrap();
    }
    let rule = Breakaway {
        at_least: 2,
        low: None,
        away: None,
        grievance: false,
        suspected: Some(50),
        purged: None,
        figure: None,
        rival: 60,
        founds: true,
        defects: None,
        inner: Some(Inner {
            loyalty: 70,
            unless_seen: Some(50),
        }),
        remerge: None,
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let run = |f: &Fixture, rule: Breakaway| {
        let table = Allegiance {
            breakaway: Some(rule),
            ..Allegiance::default()
        };
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), 12).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let runtime = run(&f, rule);
    let world = runtime.world();
    // Formed once: afterwards they are of it and form no other.
    let rows = said(&runtime, "inner_group_formed");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(said(&runtime, "breakaway_denied").is_empty());
    assert!(said(&runtime, "inner_group_denied").is_empty());
    assert!(said(&runtime, "broke_away").is_empty());
    let row = &rows[0];
    assert_eq!(
        (&row["tick"], &row["origin"], &row["people"]),
        (&json!(4), &json!(firm.0), &json!(free[..2]))
    );
    assert_eq!(row["causes"][free[0].to_string()], json!(["suspected"]));
    let group = row["group"].as_u64().unwrap();
    let hidden = OrganizationId(row["organization"].as_u64().unwrap());
    assert_eq!(world.institutions().internal_groups[&group].parent, firm);
    assert_eq!(world.bridge_of(group), Some(hidden));
    assert_eq!(world.bound_to(hidden), Some(firm));
    // Somebody of the firm who is not of the group allowed it.
    let by = row["allowed_by"].as_u64().unwrap();
    assert!(members_of(&runtime, firm).contains(&by) && !free[..2].contains(&by));
    // They stay of the firm and are of the hidden one in secret.
    assert_eq!(members_of(&runtime, firm).len(), 5);
    for id in &free[..2] {
        let person = PersonId(*id);
        assert_eq!(world.people()[&person].relations.membership, Some(firm));
        let of_it = world.affiliation(person, hidden).unwrap();
        assert!(of_it.secret && of_it.ended.is_none());
        assert_eq!(of_it.loyalty, 70);
    }
    // Its hidden side takes the firm over as any other would: where they
    // feel less for the firm than for it, one of them is put into a seat
    // nobody holds.
    let mut vacant = edited(&f, |raw| {
        raw["institutions"]["organizations"]["1"]["offices"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "acting": [], "cardinality": 1, "history": [], "id": 9,
                "name": "Quartermaster", "required_skills": [], "titular": [],
            }));
    });
    for id in &free[..2] {
        let world = &mut vacant.scenario.world;
        world.shift_loyalty(PersonId(*id), None, -60).unwrap();
    }
    let taking = Allegiance {
        breakaway: Some(rule),
        takeover: Some(fde_runtime::Takeover {
            capture: Some(fde_runtime::Capture { who: EVERYBODY }),
            ..fde_runtime::Takeover::default()
        }),
        ..Allegiance::default()
    };
    let runtime = run_table(&vacant, vec![], vec![], (vec![], Some(taking)), 12).unwrap();
    let formed = said(&runtime, "inner_group_formed");
    assert_eq!(formed.len(), 1, "{formed:?}");
    let captured = said(&runtime, "office_captured");
    assert_eq!(captured.len(), 1, "{captured:?}");
    assert_eq!(
        (&captured[0]["organization"], &captured[0]["for"]),
        (&json!(firm.0), &formed[0]["organization"])
    );
    assert!(captured[0]["tick"].as_u64() >= formed[0]["tick"].as_u64());
    assert!(free[..2].contains(&captured[0]["person"].as_u64().unwrap()));
    // Being more loyal to the hidden side is no reason to leave for it:
    // nobody has it as their own.
    let leaving = Allegiance {
        breakaway: Some(rule),
        defect_margin: Some(10),
        ..Allegiance::default()
    };
    let runtime = run_table(&vacant, vec![], vec![], (vec![], Some(leaving)), 12).unwrap();
    assert_eq!(said(&runtime, "inner_group_formed").len(), 1);
    assert!(said(&runtime, "defected").is_empty());
    assert_eq!(members_of(&runtime, firm).len(), 5);
    // Whoever decides takes its leader for disloyal: not allowed, said once.
    let mut wary = mode(&f, firm.0, "internal_only");
    let leader = PersonId(row["leader"].as_u64().unwrap());
    for decider in [1, 2] {
        wary.scenario
            .world
            .shift_seen_loyalty(PersonId(decider), leader, -60)
            .unwrap();
    }
    let runtime = run(&wary, rule);
    assert!(said(&runtime, "inner_group_formed").is_empty());
    let denied = said(&runtime, "inner_group_denied");
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(
        (&denied[0]["origin"], &denied[0]["leader"]),
        (&json!(firm.0), &json!(leader))
    );
    assert!(runtime.world().institutions().internal_groups.is_empty());
    assert!(runtime.world().bridges().is_empty());
    // Not declared: founding is denied, as before.
    let runtime = run(
        &f,
        Breakaway {
            inner: None,
            ..rule
        },
    );
    assert!(said(&runtime, "inner_group_formed").is_empty());
    assert_eq!(said(&runtime, "breakaway_denied").len(), 1);
    // A fixed one allows no group either.
    let runtime = run(&mode(&f, firm.0, "fixed"), rule);
    assert!(said(&runtime, "inner_group_formed").is_empty());
    assert_eq!(said(&runtime, "breakaway_denied").len(), 1);
    // Out of a dynamic one they found one of their own instead.
    let runtime = run(&mode(&f, firm.0, "dynamic"), rule);
    assert!(said(&runtime, "inner_group_formed").is_empty());
    assert_eq!(said(&runtime, "broke_away").len(), 1);
    // Bounded.
    for inner in [
        Inner {
            loyalty: 101,
            unless_seen: None,
        },
        Inner {
            loyalty: 70,
            unless_seen: Some(101),
        },
    ] {
        let wrong = Allegiance {
            breakaway: Some(Breakaway {
                inner: Some(inner),
                ..rule
            }),
            ..Allegiance::default()
        };
        assert!(run_table(&f, vec![], vec![], (vec![], Some(wrong)), 0).is_err());
    }
}

/// A breakaway comes back where somebody fit to convince holds office on
/// either side and nothing major stands between the two.
#[test]
fn a_breakaway_merges_back_on_terms() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Breakaway, Operative, Remerge};
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let f = mode(&joining(&f, &free[..3], firm.0), firm.0, "dynamic");
    let coming_back = Remerge {
        who: EVERYBODY,
        after_ticks: 8,
        purged_bars: true,
    };
    let none = Breakaway {
        at_least: 2,
        low: None,
        away: None,
        grievance: false,
        suspected: None,
        purged: None,
        figure: None,
        rival: 60,
        founds: true,
        defects: None,
        inner: None,
        remerge: Some(coming_back),
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let run = |f: &Fixture, table: Allegiance, ticks: u32| {
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let of = |breakaway: Breakaway| Allegiance {
        breakaway: Some(breakaway),
        ..Allegiance::default()
    };
    // The third, who lives where they do, takes the two others for
    // disloyal: they break away at tick 4.
    let mut doubted = Fixture {
        scenario: f.scenario.clone(),
        market: f.market,
        court: f.court,
    };
    for id in &free[..2] {
        doubted
            .scenario
            .world
            .shift_seen_loyalty(PersonId(free[2]), PersonId(*id), -60)
            .unwrap();
    }
    let suspected = Breakaway {
        suspected: Some(50),
        ..none
    };
    let runtime = run(&doubted, of(suspected), 24);
    let left = said(&runtime, "broke_away");
    assert_eq!(left.len(), 1, "{left:?}");
    let new = OrganizationId(left[0]["organization"].as_u64().unwrap());
    let back = said(&runtime, "merged_back");
    assert_eq!(back.len(), 1, "{back:?}");
    // The commander of the firm is who convinces.
    assert_eq!(
        (
            &back[0]["tick"],
            &back[0]["origin"],
            &back[0]["organization"],
            &back[0]["people"],
            &back[0]["by"]
        ),
        (
            &json!(12),
            &json!(firm.0),
            &json!(new.0),
            &json!(free[..2]),
            &json!(1)
        )
    );
    assert_eq!(
        members_of(&runtime, firm),
        vec![1, 2, free[0], free[1], free[2]]
    );
    assert!(members_of(&runtime, new).is_empty());
    for id in &free[..2] {
        let world = runtime.world();
        assert_eq!(
            world.people()[&PersonId(*id)].relations.membership,
            Some(firm)
        );
        assert_eq!(world.loyalty(PersonId(*id), None), 100);
    }
    // Both histories are kept: the record of the breakaway stays, merged.
    let record = &runtime.breakaways()[&new];
    assert_eq!(
        (
            record.origin,
            record.tick.get(),
            record.leader.0,
            record.merged.map(|tick| tick.get())
        ),
        (firm, 4, free[0], Some(12))
    );
    assert_eq!(record.causes, vec!["suspected".to_string()]);
    // Once back they do not leave again over what was forgotten.
    assert_eq!(said(&runtime, "broke_away").len(), 1);
    // Nobody fit to convince on either side: they stay apart.
    let unfit = Breakaway {
        remerge: Some(Remerge {
            who: LeaderGate {
                leader_trait: LeaderTrait::Discipline,
                at_least: Some(100),
                at_most: None,
            },
            ..coming_back
        }),
        ..suspected
    };
    let runtime = run(&doubted, of(unfit), 24);
    assert!(said(&runtime, "merged_back").is_empty());
    assert_eq!(runtime.breakaways()[&new].merged, None);
    // Not declared: apart for good.
    let apart = Breakaway {
        remerge: None,
        ..suspected
    };
    assert!(said(&run(&doubted, of(apart), 24), "merged_back").is_empty());
    // Those expelled do not come back where that bars it, and do where
    // it does not.
    let mut purge = Fixture {
        scenario: f.scenario.clone(),
        market: f.market,
        court: f.court,
    };
    for id in &free[..2] {
        let world = &mut purge.scenario.world;
        world
            .affiliate(AffiliateInput {
                subject: PersonId(*id),
                organization: ring,
                secret: true,
                loyalty: 80,
            })
            .unwrap();
        world
            .learn_affiliation(PersonId(free[2]), PersonId(*id), ring)
            .unwrap();
    }
    let purging = |remerge: Remerge| Allegiance {
        forbidden: vec![(firm, ring)],
        report_ticks: 4,
        expels: true,
        terms: vec![(ring, Operative::Drop)],
        breakaway: Some(Breakaway {
            purged: Some(8),
            remerge: Some(remerge),
            ..none
        }),
        ..Allegiance::default()
    };
    let barred = run(&purge, purging(coming_back), 40);
    assert_eq!(said(&barred, "broke_away").len(), 1);
    assert!(said(&barred, "merged_back").is_empty());
    let forgiven = run(
        &purge,
        purging(Remerge {
            purged_bars: false,
            ..coming_back
        }),
        40,
    );
    assert_eq!(said(&forgiven, "broke_away").len(), 1);
    assert_eq!(said(&forgiven, "merged_back").len(), 1);
    // Bounded.
    let wrong = Breakaway {
        remerge: Some(Remerge {
            after_ticks: 0,
            ..coming_back
        }),
        ..suspected
    };
    assert!(run_table(&f, vec![], vec![], (vec![], Some(of(wrong))), 0).is_err());
}

/// Somebody secretly of another organization, and more loyal to it, wins
/// over those beside them who feel little for their own: the first path
/// of taking an organization over from inside.
#[test]
fn an_insider_recruits_those_beside_them() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Enlist, Takeover};
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let f = joining(&f, &free[..3], firm.0);
    let nobody = LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least: Some(100),
        at_most: None,
    };
    let enlist = Enlist {
        who: EVERYBODY,
        below: 50,
        accepts: EVERYBODY,
        loyalty: 60,
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let run = |f: &Fixture, enlist: Option<Enlist>, ticks: u32| {
        let table = Allegiance {
            takeover: Some(Takeover {
                recruit: enlist,
                ..Takeover::default()
            }),
            ..Allegiance::default()
        };
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    // `agent` is the ring's in secret and feels little for the firm;
    // `weak` feels little for it too.
    let with = |agent: u64, weak: u64| {
        let mut fixture = Fixture {
            scenario: f.scenario.clone(),
            market: f.market,
            court: f.court,
        };
        let world = &mut fixture.scenario.world;
        world
            .affiliate(AffiliateInput {
                subject: PersonId(agent),
                organization: ring,
                secret: true,
                loyalty: 90,
            })
            .unwrap();
        world.shift_loyalty(PersonId(agent), None, -60).unwrap();
        world.shift_loyalty(PersonId(weak), None, -70).unwrap();
        fixture
    };
    // Among those who live at the market.
    let yard = with(free[0], free[1]);
    let runtime = run(&yard, Some(enlist), 12);
    let rows = said(&runtime, "recruited");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (
            &rows[0]["tick"],
            &rows[0]["person"],
            &rows[0]["by"],
            &rows[0]["organization"],
            &rows[0]["main"]
        ),
        (
            &json!(4),
            &json!(free[1]),
            &json!(free[0]),
            &json!(ring.0),
            &json!(firm.0)
        )
    );
    let row = runtime
        .world()
        .affiliation(PersonId(free[1]), ring)
        .expect("the ring's in secret");
    assert!(row.secret && row.loyalty == 60);
    // Known to whoever brought them in, and to nobody else.
    assert_eq!(
        row.known_to.keys().copied().collect::<Vec<_>>(),
        [PersonId(free[0])]
    );
    // Whoever feels enough for the firm is not approached, nor whoever
    // lives elsewhere.
    assert!(
        runtime
            .world()
            .affiliation(PersonId(free[2]), ring)
            .is_none()
    );
    assert!(runtime.world().affiliation(PersonId(2), ring).is_none());
    assert!(said(&runtime, "approach_refused").is_empty());
    // Not declared, nobody is approached.
    assert!(said(&run(&yard, None, 12), "recruited").is_empty());
    // Somebody who will not have it knows of the recruiter from then on,
    // and is not asked again.
    let runtime = run(
        &yard,
        Some(Enlist {
            accepts: nobody,
            ..enlist
        }),
        12,
    );
    assert!(said(&runtime, "recruited").is_empty());
    let rows = said(&runtime, "approach_refused");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (&rows[0]["person"], &rows[0]["by"], &rows[0]["tick"]),
        (&json!(free[1]), &json!(free[0]), &json!(4))
    );
    assert!(
        runtime
            .world()
            .knows_affiliation(PersonId(free[1]), PersonId(free[0]), ring)
    );
    // A recruiter who is not within the bounds declared recruits nobody.
    let runtime = run(
        &yard,
        Some(Enlist {
            who: nobody,
            ..enlist
        }),
        12,
    );
    assert!(said(&runtime, "recruited").is_empty());
    assert!(said(&runtime, "approach_refused").is_empty());
    // Where the one won over holds the only office, the ring controls
    // the firm from inside.
    let top = with(2, 1);
    assert_eq!(top.scenario.world.controller_of(firm), None);
    let runtime = run(&top, Some(enlist), 8);
    let rows = said(&runtime, "recruited");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!((&rows[0]["person"], &rows[0]["by"]), (&json!(1), &json!(2)));
    assert_eq!(runtime.world().controller_of(firm), Some(ring));
    // Bounded.
    let wrong = Allegiance {
        takeover: Some(Takeover {
            recruit: Some(Enlist {
                loyalty: 101,
                ..enlist
            }),
            ..Takeover::default()
        }),
        ..Allegiance::default()
    };
    assert!(run_table(&f, vec![], vec![], (vec![], Some(wrong)), 0).is_err());
}

/// Quiet capture: somebody secretly of another organization, and more loyal
/// to it, is put into a seat nobody holds, where none of those who hold an
/// office knows what they are. An office is felt by whoever gets it and by
/// those passed over.
#[test]
fn an_insider_is_put_into_a_vacant_office() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Capture, Moves, Takeover};
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let plain = joining(&f, &free[..3], firm.0);
    // The firm has a second office, with nobody in it.
    let f = edited(&plain, |raw| {
        raw["institutions"]["organizations"]["1"]["offices"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "acting": [], "cardinality": 1, "history": [], "id": 9,
                "name": "Quartermaster", "required_skills": [], "titular": [],
            }));
    });
    let nobody = LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least: Some(100),
        at_most: None,
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let felt = Moves {
        promoted: 10,
        passed_over: 5,
        ..Moves::default()
    };
    let run = |f: &Fixture, capture: Option<Capture>, moves: Option<Moves>| {
        let table = Allegiance {
            moves,
            takeover: Some(Takeover {
                capture,
                ..Takeover::default()
            }),
            ..Allegiance::default()
        };
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), 12).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    // `agent` is the ring's in secret and feels little for the firm.
    let with = |f: &Fixture, agent: u64| {
        let mut fixture = Fixture {
            scenario: f.scenario.clone(),
            market: f.market,
            court: f.court,
        };
        let world = &mut fixture.scenario.world;
        world
            .affiliate(AffiliateInput {
                subject: PersonId(agent),
                organization: ring,
                secret: true,
                loyalty: 90,
            })
            .unwrap();
        world.shift_loyalty(PersonId(agent), None, -60).unwrap();
        fixture
    };
    let holders = |runtime: &Runtime, office: u64| -> Vec<u64> {
        runtime.world().institutions().organizations[&firm]
            .offices
            .iter()
            .find(|row| row.id.0 == office)
            .unwrap()
            .titular
            .iter()
            .filter(|row| row.end.is_none())
            .map(|row| row.person.0)
            .collect()
    };
    let rule = Capture { who: EVERYBODY };
    let inside = with(&f, free[1]);
    let before = inside.scenario.world.loyalty(PersonId(free[1]), None);
    let runtime = run(&inside, Some(rule), Some(felt));
    let rows = said(&runtime, "office_captured");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (
            &rows[0]["tick"],
            &rows[0]["person"],
            &rows[0]["organization"],
            &rows[0]["office"],
            &rows[0]["for"]
        ),
        (
            &json!(4),
            &json!(free[1]),
            &json!(firm.0),
            &json!(9),
            &json!(ring.0)
        )
    );
    assert_eq!(holders(&runtime, 9), vec![free[1]]);
    assert_eq!(holders(&runtime, 1), vec![1]);
    let receipts = runtime.world().appointment_receipts();
    assert_eq!(receipts.len(), 1);
    assert_eq!(
        (receipts[0].input.subject, receipts[0].input.office.0),
        (PersonId(free[1]), 9)
    );
    // Whoever got it feels 10 more for the firm; those of it with no office
    // who were there as long feel 5 less, and whoever holds one feels nothing.
    let moved = said(&runtime, "loyalty_moved");
    let of = |cause: &str| -> Vec<(u64, i64)> {
        moved
            .iter()
            .filter(|row| row["cause"] == cause)
            .map(|row| {
                assert_eq!(row["over"], json!(free[1]));
                assert_eq!(row["tick"], json!(4));
                (row["person"].as_u64().unwrap(), row["by"].as_i64().unwrap())
            })
            .collect()
    };
    assert_eq!(of("promoted"), vec![(free[1], 10)]);
    assert_eq!(
        of("passed_over"),
        vec![(2, -5), (free[0], -5), (free[2], -5)]
    );
    assert_eq!(
        runtime.world().loyalty(PersonId(free[1]), None),
        before + 10
    );
    // With nothing declared of what an office is felt as, it is taken all
    // the same and nobody's loyalty moves.
    let runtime = run(&inside, Some(rule), None);
    assert_eq!(said(&runtime, "office_captured").len(), 1);
    assert!(said(&runtime, "loyalty_moved").is_empty());
    // Not declared, outside the bounds declared, or with no seat free: no.
    for (fixture, capture) in [
        (&inside, None),
        (&inside, Some(Capture { who: nobody })),
        (&with(&plain, free[1]), Some(rule)),
    ] {
        let runtime = run(fixture, capture, Some(felt));
        assert!(said(&runtime, "office_captured").is_empty());
        assert!(runtime.world().appointment_receipts().is_empty());
    }
    // Nobody of another organization inside: the seat stays empty, for the
    // rule fills none with the firm's own.
    let runtime = run(&f, Some(rule), Some(felt));
    assert!(said(&runtime, "office_captured").is_empty());
    assert!(holders(&runtime, 9).is_empty());
    // The commander knows what they are: they are not put there.
    let mut known = with(&f, free[1]);
    known
        .scenario
        .world
        .learn_affiliation(PersonId(1), PersonId(free[1]), ring)
        .unwrap();
    assert!(said(&run(&known, Some(rule), Some(felt)), "office_captured").is_empty());
    // Unless the commander is the ring's as well, and feels more for it than
    // for the firm: what they know they keep.
    let accomplice = with(&known, 1);
    let rows = said(&run(&accomplice, Some(rule), Some(felt)), "office_captured");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["person"], json!(free[1]));
    // One who is the ring's but feels no less for the firm does not keep it.
    let mut torn = with(&known, 1);
    torn.scenario
        .world
        .shift_loyalty(PersonId(1), None, 60)
        .unwrap();
    assert!(said(&run(&torn, Some(rule), Some(felt)), "office_captured").is_empty());
    // Of two inside, the one who feels more for the other organization.
    let mut two = with(&with(&f, free[1]), free[0]);
    two.scenario
        .world
        .shift_loyalty(PersonId(free[0]), Some(ring), 5)
        .unwrap();
    let runtime = run(&two, Some(rule), Some(felt));
    let rows = said(&runtime, "office_captured");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["person"], json!(free[0]));
    // Bounded.
    let wrong = Allegiance {
        takeover: Some(Takeover {
            coup: None,
            merger: None,
            recruit: None,
            capture: Some(Capture {
                who: LeaderGate {
                    at_least: Some(101),
                    ..nobody
                },
            }),
        }),
        ..Allegiance::default()
    };
    assert!(run_table(&f, vec![], vec![], (vec![], Some(wrong)), 0).is_err());
    let wrong = Allegiance {
        moves: Some(Moves {
            promoted: 101,
            ..Moves::default()
        }),
        ..Allegiance::default()
    };
    assert!(run_table(&f, vec![], vec![], (vec![], Some(wrong)), 0).is_err());
}

/// A coup: those inside who are another organization's, enough of them and
/// with somebody to lead, put the holders out and take the seats where they
/// are a declared share of the organization; otherwise they are put out of
/// it. Whoever holds the court judges what follows.
#[test]
fn a_coup_takes_the_offices_or_fails_and_the_court_judges() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Capture, Coup, Takeover};
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let base = fixture_of(12);
    let court = court_of(&base);
    assert!(court != firm && court != ring);
    let free: Vec<u64> = base
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    // The firm has six: Persons 1 and 2, and four more.
    let f = joining(&base, &free[..4], firm.0);
    let nobody = LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least: Some(100),
        at_most: None,
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    // Two of them are `other`'s in secret and feel little for the firm.
    let with = |f: &Fixture, other: OrganizationId| {
        let mut fixture = Fixture {
            scenario: f.scenario.clone(),
            market: f.market,
            court: f.court,
        };
        let world = &mut fixture.scenario.world;
        for agent in &free[..2] {
            world
                .affiliate(AffiliateInput {
                    subject: PersonId(*agent),
                    organization: other,
                    secret: true,
                    loyalty: 90,
                })
                .unwrap();
            world.shift_loyalty(PersonId(*agent), None, -60).unwrap();
        }
        fixture
    };
    let run_with = |f: &Fixture, table: Allegiance| {
        // The court's table is in use by a lender, so the court sits.
        let profile = prosecuting(f, 8);
        let mut bank = lender(f, 1_000_000, 0);
        bank.recovery = Some(profile.id.clone());
        let runtime = run_table(f, vec![bank], vec![profile], (vec![], Some(table)), 12).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        assert_eq!(loaded.coups(), runtime.coups());
        runtime
    };
    let run = |f: &Fixture, coup: Option<Coup>| {
        run_with(
            f,
            Allegiance {
                takeover: Some(Takeover {
                    coup,
                    ..Takeover::default()
                }),
                ..Allegiance::default()
            },
        )
    };
    let holders = |runtime: &Runtime, office: u64| -> Vec<u64> {
        runtime.world().institutions().organizations[&firm]
            .offices
            .iter()
            .find(|row| row.id.0 == office)
            .unwrap()
            .titular
            .iter()
            .filter(|row| row.end.is_none())
            .map(|row| row.person.0)
            .collect()
    };
    let tried = |runtime: &Runtime| -> Vec<u64> {
        let mut people: Vec<u64> = runtime
            .world()
            .justice()
            .cases
            .values()
            .filter(|case| case.id.starts_with("treason:"))
            .map(|case| case.subject.0)
            .collect();
        people.sort();
        people
    };
    // Two of six are a third; a third is asked.
    let rule = Coup {
        who: EVERYBODY,
        at_least: 2,
        support: 30,
        tried: Some(6),
        tries_deposed: Some(6),
        amnesty: true,
    };
    let plot = with(&f, ring);
    let runtime = run(&plot, Some(rule));
    let rows = said(&runtime, "coup_attempted");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (
            &rows[0]["tick"],
            &rows[0]["organization"],
            &rows[0]["for"],
            &rows[0]["leader"],
            &rows[0]["people"],
            &rows[0]["of"]
        ),
        (
            &json!(4),
            &json!(firm.0),
            &json!(ring.0),
            &json!(free[0]),
            &json!(free[..2]),
            &json!(6)
        )
    );
    let won = said(&runtime, "coup_succeeded");
    assert_eq!(won.len(), 1, "{won:?}");
    assert_eq!(
        (&won[0]["tick"], &won[0]["deposed"], &won[0]["seated"]),
        (&json!(4), &json!([1]), &json!([free[0]]))
    );
    assert!(said(&runtime, "coup_failed").is_empty());
    assert_eq!(holders(&runtime, 1), vec![free[0]]);
    assert_eq!(runtime.world().controller_of(firm), Some(ring));
    let receipts = runtime.world().deposition_receipts();
    assert_eq!(receipts.len(), 1);
    assert_eq!(
        (receipts[0].input.subject, receipts[0].input.successor),
        (PersonId(1), Some(PersonId(free[0])))
    );
    // A coup is open: what they are is no secret any more. The deposed
    // stays of the firm.
    for agent in &free[..2] {
        assert!(
            !runtime
                .world()
                .affiliation(PersonId(*agent), ring)
                .unwrap()
                .secret
        );
    }
    assert!(members_of(&runtime, firm).contains(&1));
    // It is on record, and nobody is tried: the court is not theirs to
    // try the deposed with, and they amnesty themselves.
    let record = &runtime.coups()[&firm];
    assert_eq!(
        (record.tick, record.organization, record.leader, record.won),
        (Tick::new(4), ring, PersonId(free[0]), true)
    );
    assert_eq!(tried(&runtime), Vec::<u64>::new());
    // With no amnesty the court, which is not theirs, tries them.
    let runtime = run(
        &plot,
        Some(Coup {
            amnesty: false,
            ..rule
        }),
    );
    assert_eq!(said(&runtime, "coup_succeeded").len(), 1);
    assert_eq!(tried(&runtime), free[..2]);
    assert_eq!(
        said(&runtime, "coup_tried")
            .iter()
            .map(|row| (row["person"].as_u64().unwrap(), row["as"].clone()))
            .collect::<Vec<_>>(),
        vec![(free[0], json!("plotter")), (free[1], json!("plotter"))]
    );
    // Where they are the court's own, they hold the court: the deposed is
    // tried as declared and they are not, amnesty or none.
    let theirs = with(&f, court);
    for amnesty in [true, false] {
        let runtime = run(&theirs, Some(Coup { amnesty, ..rule }));
        assert_eq!(said(&runtime, "coup_succeeded").len(), 1);
        assert_eq!(tried(&runtime), vec![1]);
        let rows = said(&runtime, "coup_tried");
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            (&rows[0]["person"], &rows[0]["as"]),
            (&json!(1), &json!("deposed"))
        );
    }
    let runtime = run(
        &theirs,
        Some(Coup {
            tries_deposed: None,
            ..rule
        }),
    );
    assert_eq!(tried(&runtime), Vec::<u64>::new());
    // Too few of the organization: it fails. They are put out of it and
    // tried by the court they did not take.
    let failing = Coup {
        support: 50,
        ..rule
    };
    let runtime = run(&plot, Some(failing));
    assert_eq!(said(&runtime, "coup_attempted").len(), 1);
    assert!(said(&runtime, "coup_succeeded").is_empty());
    let lost = said(&runtime, "coup_failed");
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert_eq!(
        (&lost[0]["tick"], &lost[0]["people"]),
        (&json!(4), &json!(free[..2]))
    );
    assert_eq!(holders(&runtime, 1), vec![1]);
    assert_eq!(members_of(&runtime, firm), vec![1, 2, free[2], free[3]]);
    assert!(runtime.world().deposition_receipts().is_empty());
    assert_eq!(tried(&runtime), free[..2]);
    assert!(!runtime.coups()[&firm].won);
    // Unless its judges are theirs: they are put out and not tried, and
    // that is said.
    let runtime = run(&theirs, Some(failing));
    assert_eq!(said(&runtime, "coup_failed").len(), 1);
    assert_eq!(tried(&runtime), Vec::<u64>::new());
    assert_eq!(said(&runtime, "coup_trial_bent").len(), 2);
    // With nothing declared for the plotters of a failed coup, none is tried.
    let runtime = run(
        &plot,
        Some(Coup {
            tried: None,
            ..failing
        }),
    );
    assert_eq!(tried(&runtime), Vec::<u64>::new());
    // Not declared, too few plotters, or nobody to lead: no coup.
    for coup in [
        None,
        Some(Coup {
            at_least: 3,
            ..rule
        }),
        Some(Coup {
            who: nobody,
            ..rule
        }),
    ] {
        let runtime = run(&plot, coup);
        assert!(said(&runtime, "coup_attempted").is_empty());
        assert!(runtime.coups().is_empty());
    }
    // A coup takes offices: where nobody exercises one there is nothing
    // to take, and none is tried. The ring has no office; two of its
    // members are the firm's in secret.
    assert!(
        base.scenario.world.institutions().organizations[&ring]
            .offices
            .is_empty()
    );
    let mut officeless = joining(&base, &free[..2], ring.0);
    for agent in &free[..2] {
        let world = &mut officeless.scenario.world;
        world
            .affiliate(AffiliateInput {
                subject: PersonId(*agent),
                organization: firm,
                secret: true,
                loyalty: 90,
            })
            .unwrap();
        world.shift_loyalty(PersonId(*agent), None, -60).unwrap();
    }
    let runtime = run(&officeless, Some(rule));
    assert!(said(&runtime, "coup_attempted").is_empty());
    assert!(runtime.coups().is_empty());
    // An organization that puts out those of the ring does not put out
    // the ones who took it.
    let strict = Allegiance {
        forbidden: vec![(firm.min(ring), firm.max(ring))],
        expels: true,
        takeover: Some(Takeover {
            coup: Some(rule),
            ..Takeover::default()
        }),
        ..Allegiance::default()
    };
    let runtime = run_with(&plot, strict);
    assert_eq!(said(&runtime, "coup_succeeded").len(), 1);
    assert!(said(&runtime, "expelled").is_empty());
    assert!(members_of(&runtime, firm).contains(&free[0]));
    // A coup is for where capture fails: while a seat is free and capture
    // is declared, the seat is taken first.
    let vacant = edited(&plot, |raw| {
        raw["institutions"]["organizations"]["1"]["offices"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "acting": [], "cardinality": 1, "history": [], "id": 9,
                "name": "Quartermaster", "required_skills": [], "titular": [],
            }));
    });
    let both = Allegiance {
        takeover: Some(Takeover {
            recruit: None,
            capture: Some(Capture { who: EVERYBODY }),
            coup: Some(rule),
            merger: None,
        }),
        ..Allegiance::default()
    };
    let runtime = run_with(&vacant, both);
    assert_eq!(said(&runtime, "office_captured")[0]["tick"], json!(4));
    assert_eq!(said(&runtime, "coup_attempted")[0]["tick"], json!(8));
    assert_eq!(runtime.world().controller_of(firm), Some(ring));
    // Bounded.
    for wrong in [
        Coup {
            at_least: 1,
            ..rule
        },
        Coup { support: 0, ..rule },
        Coup {
            support: 101,
            ..rule
        },
        Coup {
            tried: Some(0),
            ..rule
        },
        Coup {
            tries_deposed: Some(0),
            ..rule
        },
    ] {
        let table = Allegiance {
            takeover: Some(Takeover {
                coup: Some(wrong),
                ..Takeover::default()
            }),
            ..Allegiance::default()
        };
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table)), 0).is_err());
    }
}

/// The open merger: an organization another has controlled from inside
/// for the declared time is merged into it by core's merger, each side
/// authorizing by its own governance. Where core refuses, that is on
/// record once.
#[test]
fn a_controlled_organization_is_merged_into_its_controller() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Coup, Merger, Takeover};
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let base = fixture_of(12);
    let free: Vec<u64> = base
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    // The firm has six; two of them are the ring's in secret and feel
    // little for the firm. Both may be merged, and the firm can operate.
    let fixed = joining(&base, &free[..4], firm.0);
    let able = edited(&fixed, |raw| {
        raw["institutions"]["organizations"]["1"]["capacities"] = json!([["operating", 1]]);
    });
    let with = |f: &Fixture| {
        let mut fixture = Fixture {
            scenario: f.scenario.clone(),
            market: f.market,
            court: f.court,
        };
        let world = &mut fixture.scenario.world;
        for agent in &free[..2] {
            world
                .affiliate(AffiliateInput {
                    subject: PersonId(*agent),
                    organization: ring,
                    secret: true,
                    loyalty: 90,
                })
                .unwrap();
            world.shift_loyalty(PersonId(*agent), None, -60).unwrap();
        }
        fixture
    };
    let dynamic = with(&mode(&mode(&able, 1, "dynamic"), 2, "dynamic"));
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let coup = Coup {
        who: EVERYBODY,
        at_least: 2,
        support: 30,
        tried: None,
        tries_deposed: None,
        amnesty: true,
    };
    let run = |f: &Fixture, merger: Option<Merger>| {
        let table = Allegiance {
            takeover: Some(Takeover {
                coup: Some(coup),
                merger,
                ..Takeover::default()
            }),
            ..Allegiance::default()
        };
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), 20).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        assert_eq!(loaded.holds(), runtime.holds());
        runtime
    };
    let rule = Merger {
        after_ticks: 8,
        rest_loyalty: 20,
    };
    // Taken at tick 4 by the coup, held for 8, merged at 12.
    let before = members_of(&run(&dynamic, None), ring);
    let runtime = run(&dynamic, Some(rule));
    assert_eq!(said(&runtime, "coup_succeeded").len(), 1);
    let rows = said(&runtime, "merged_openly");
    assert_eq!(rows.len(), 1, "{:?}", said(&runtime, "merger_denied"));
    let everyone = vec![1, 2, free[0], free[1], free[2], free[3]];
    assert_eq!(
        (
            &rows[0]["tick"],
            &rows[0]["organization"],
            &rows[0]["into"],
            &rows[0]["since"],
            &rows[0]["people"],
            &rows[0]["by"],
        ),
        (
            &json!(12),
            &json!(firm.0),
            &json!(ring.0),
            &json!(4),
            &json!(everyone),
            &json!(free[0]),
        )
    );
    assert!(said(&runtime, "merger_denied").is_empty());
    let world = runtime.world();
    assert!(world.institutions().organizations[&firm].dissolved);
    assert_eq!(world.lifecycle_journal().len(), 1);
    let mut all = before.clone();
    all.extend(&everyone);
    all.sort();
    assert_eq!(members_of(&runtime, ring), all);
    for person in &everyone {
        assert_eq!(
            world.people()[&PersonId(*person)].relations.membership,
            Some(ring)
        );
    }
    // Those who were the ring's are of it and nothing besides, and feel
    // for it what they felt; the rest feel what is declared.
    for agent in &free[..2] {
        let rows = &world.people()[&PersonId(*agent)].relations.affiliations;
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].organization, rows[0].ended, rows[0].secret),
            (ring, Some(Tick::new(12)), false)
        );
        assert_eq!(world.people()[&PersonId(*agent)].relations.loyalty, 90);
    }
    for rest in [1, 2, free[2], free[3]] {
        assert_eq!(world.people()[&PersonId(rest)].relations.loyalty, 20);
    }
    let held = &runtime.holds()[&firm];
    assert_eq!(
        (held.by, held.since, held.merged, held.denied.clone()),
        (ring, Tick::new(4), Some(Tick::new(12)), None)
    );
    // Not held long enough, or not declared: nothing.
    for merger in [
        None,
        Some(Merger {
            after_ticks: 100,
            ..rule
        }),
    ] {
        let runtime = run(&dynamic, merger);
        assert!(said(&runtime, "merged_openly").is_empty());
        assert!(said(&runtime, "merger_denied").is_empty());
        assert!(runtime.world().lifecycle_journal().is_empty());
        assert_eq!(runtime.holds().is_empty(), merger.is_none());
    }
    // What core refuses is on record once with its reason: an organization
    // that is fixed, or one that cannot operate.
    for refused in [
        with(&mode(&able, 2, "dynamic")),
        with(&mode(&mode(&fixed, 1, "dynamic"), 2, "dynamic")),
    ] {
        let runtime = run(&refused, Some(rule));
        assert!(said(&runtime, "merged_openly").is_empty());
        let rows = said(&runtime, "merger_denied");
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            (&rows[0]["tick"], &rows[0]["organization"], &rows[0]["into"]),
            (&json!(12), &json!(firm.0), &json!(ring.0))
        );
        assert!(!rows[0]["reason"].as_str().unwrap().is_empty());
        assert!(runtime.world().lifecycle_journal().is_empty());
        assert!(!runtime.world().institutions().organizations[&firm].dissolved);
        assert_eq!(
            runtime.holds()[&firm].denied.as_deref(),
            rows[0]["reason"].as_str()
        );
        // Their secret stays one.
        assert!(members_of(&runtime, firm).contains(&free[0]));
    }
    // A wrong rule is refused.
    for wrong in [
        Merger {
            after_ticks: 0,
            ..rule
        },
        Merger {
            rest_loyalty: 101,
            ..rule
        },
    ] {
        let table = Allegiance {
            takeover: Some(Takeover {
                merger: Some(wrong),
                ..Takeover::default()
            }),
            ..Allegiance::default()
        };
        assert!(run_table(&dynamic, vec![], vec![], (vec![], Some(table)), 0).is_err());
    }
}

/// A controlled organization leaks: each period a declared share of what
/// it has goes to its controller, by the hand of one who exercises its
/// office and is the controller's. It is a real transfer, and it shows.
#[test]
fn a_controlled_organization_leaks_to_its_controller() {
    use fde_core::economy::AccountOwner;
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Controlled, Coup, Leak, Takeover};
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let base = fixture_of(12);
    let free: Vec<u64> = base
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let mut f = joining(&base, &free[..4], firm.0);
    for agent in &free[..2] {
        let world = &mut f.scenario.world;
        world
            .affiliate(AffiliateInput {
                subject: PersonId(*agent),
                organization: ring,
                secret: true,
                loyalty: 90,
            })
            .unwrap();
        world.shift_loyalty(PersonId(*agent), None, -60).unwrap();
    }
    // The firm keeps money where the ring has an account too.
    {
        let world = &mut f.scenario.world;
        let of = |world: &fde_core::world::World, organization, funded: bool| {
            world
                .economy()
                .accounts
                .values()
                .find(|account| {
                    account.owner == AccountOwner::Organization(organization)
                        && account.location == Some(fde_core::economy::StockLocation(1))
                        && (!funded
                            || account
                                .balances
                                .get(&CREDITS)
                                .is_some_and(|balance| balance.available >= q(100_000)))
                })
                .map(|account| account.id)
                .unwrap()
        };
        let (from, to) = (of(world, ring, true), of(world, firm, false));
        world
            .transfer_resource(from, to, CREDITS, q(100_000))
            .unwrap();
    }
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    // What an organization has of credits, over all its accounts.
    let has = |runtime: &Runtime, organization: OrganizationId| -> i64 {
        runtime
            .world()
            .economy()
            .accounts
            .values()
            .filter(|account| account.owner == AccountOwner::Organization(organization))
            .filter_map(|account| account.balances.get(&CREDITS))
            .map(|balance| balance.available.scaled())
            .sum()
    };
    let run = |coup: bool, controlled: Option<Controlled>| {
        let table = Allegiance {
            suspicion: 10,
            takeover: Some(Takeover {
                coup: coup.then_some(Coup {
                    who: EVERYBODY,
                    at_least: 2,
                    support: 30,
                    tried: None,
                    tries_deposed: None,
                    amnesty: true,
                }),
                ..Takeover::default()
            }),
            controlled,
            ..Allegiance::default()
        };
        let runtime = run_table(&f, vec![], vec![], (vec![], Some(table)), 12).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let rule = Controlled {
        leak: Some(Leak {
            resource: CREDITS,
            share_ppm: 100_000,
        }),
        ..Controlled::default()
    };
    let honest = run(true, None);
    assert!(has(&honest, firm) > 0, "the firm has nothing to leak");
    let runtime = run(true, Some(rule.clone()));
    assert_eq!(runtime.world().controller_of(firm), Some(ring));
    // Taken at tick 4: it leaks then, and at 8 and 12.
    let rows = said(&runtime, "leaked");
    assert_eq!(
        rows.iter()
            .map(|row| row["tick"].clone())
            .collect::<Vec<_>>(),
        vec![json!(4), json!(8), json!(12)],
        "{rows:?}"
    );
    let accounts = &runtime.world().economy().accounts;
    let mut leaked = 0;
    for row in &rows {
        assert_eq!(
            (
                &row["organization"],
                &row["for"],
                &row["by"],
                &row["resource"]
            ),
            (
                &json!(firm.0),
                &json!(ring.0),
                &json!(free[0]),
                &json!(CREDITS.0)
            )
        );
        let (from, into) = (
            &accounts[&AccountId(row["from_account"].as_u64().unwrap())],
            &accounts[&AccountId(row["to_account"].as_u64().unwrap())],
        );
        assert_eq!(from.owner, AccountOwner::Organization(firm));
        assert_eq!(into.owner, AccountOwner::Organization(ring));
        assert_eq!(from.location, into.location);
        assert!(row["amount"].as_i64().unwrap() > 0);
        leaked += row["amount"].as_i64().unwrap();
    }
    // Nothing is made or lost: what left the firm is what there is less of.
    assert_eq!(total_credits(&runtime), total_credits(&honest));
    assert_eq!(has(&honest, firm) - has(&runtime, firm), leaked);
    // It shows: those beside the one who did it take them for less loyal.
    let seen = |runtime: &Runtime| {
        runtime
            .world()
            .seen_loyalty(PersonId(free[2]), PersonId(free[0]))
    };
    assert!(seen(&runtime) < seen(&honest), "{:?}", seen(&runtime));
    // It leaks every period, so there is always something new of whoever
    // does it: nothing of it fades.
    let held = |recovers: Option<fde_runtime::Recovers>| {
        let table = Allegiance {
            suspicion: 10,
            takeover: Some(Takeover {
                coup: Some(Coup {
                    who: EVERYBODY,
                    at_least: 2,
                    support: 30,
                    tried: None,
                    tries_deposed: None,
                    amnesty: true,
                }),
                ..Takeover::default()
            }),
            controlled: Some(rule.clone()),
            recovers,
            ..Allegiance::default()
        };
        run_table(&f, vec![], vec![], (vec![], Some(table)), 24).unwrap()
    };
    let recovers = fde_runtime::Recovers {
        every: 8,
        by: 10,
        cleared: false,
    };
    let (without, with) = (held(None), held(Some(recovers)));
    assert!(said(&with, "leaked").len() >= 6);
    assert_eq!(seen(&with), seen(&without));
    assert!(
        said(&with, "suspicion_faded")
            .iter()
            .all(|row| row["person"] != free[0])
    );
    // With nobody of another in its offices, nothing leaks.
    let runtime = run(false, Some(rule));
    assert!(said(&runtime, "leaked").is_empty());
    assert_eq!(has(&runtime, firm), has(&run(false, None), firm));
    // A wrong rule is refused.
    for share_ppm in [0, 1_000_001] {
        let table = Allegiance {
            controlled: Some(Controlled {
                leak: Some(Leak {
                    resource: CREDITS,
                    share_ppm,
                }),
                ..Controlled::default()
            }),
            ..Allegiance::default()
        };
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table)), 0).is_err());
    }
}

/// A court controlled from inside bends justice for the controller's own:
/// a shorter term for a fault declared minor, evidence held back, or
/// evidence destroyed so that the case lapses. Each is the act of the one
/// who decides in the court and is the controller's, and is on record.
#[test]
fn a_controlled_court_bends_justice_for_its_controllers_own() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Allegiance, BentJustice, Controlled};
    let f = fixture();
    let (ring, court) = (OrganizationId(2), court_of(&f));
    let judge = f.scenario.world.institutions().organizations[&court]
        .members
        .iter()
        .find(|row| row.left.is_none())
        .unwrap()
        .person;
    let run = |f: &Fixture, justice: Option<BentJustice>| {
        let mut shark = lender(f, 1_000_000, 0);
        shark.recovery = Some("civil".into());
        let table = Allegiance {
            controlled: Some(Controlled {
                justice,
                ..Controlled::default()
            }),
            ..Allegiance::default()
        };
        let runtime = run_table(
            f,
            vec![shark],
            vec![prosecuting(f, 8)],
            (vec![], Some(table)),
            60,
        )
        .unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        assert_eq!(loaded.bent(), runtime.bent());
        runtime
    };
    let at = |runtime: &Runtime, case: &str, act: &str| -> Option<i64> {
        prosecuted(runtime)
            .iter()
            .find(|entry| entry["case"] == case && entry["act"] == act)
            .map(|entry| entry["tick"].as_i64().unwrap())
    };
    let served = |runtime: &Runtime, case: &str| -> Option<i64> {
        Some(at(runtime, case, "released")? - at(runtime, case, "detained")?)
    };
    // With nothing bent, who is prosecuted and serves the term.
    let honest = run(&f, None);
    let cases: Vec<(String, PersonId)> = honest
        .world()
        .justice()
        .cases
        .values()
        .filter(|case| case.allegation == "unpaid_debt" && served(&honest, &case.id).is_some())
        .filter(|case| {
            honest.world().people()[&case.subject].relations.membership != Some(ring)
                && case.subject != judge
        })
        .map(|case| (case.id.clone(), case.subject))
        .collect();
    assert!(cases.len() >= 2, "{cases:?}");
    let (mine, theirs) = (cases[0].clone(), cases[1].clone());
    // The first of them is openly the ring's. The judge is the ring's in
    // secret and feels more for it, or is not.
    let with = |judge_too: bool| {
        let mut fixture = Fixture {
            scenario: f.scenario.clone(),
            market: f.market,
            court: f.court,
        };
        let world = &mut fixture.scenario.world;
        world
            .affiliate(AffiliateInput {
                subject: mine.1,
                organization: ring,
                secret: false,
                loyalty: 50,
            })
            .unwrap();
        if judge_too {
            world
                .affiliate(AffiliateInput {
                    subject: judge,
                    organization: ring,
                    secret: true,
                    loyalty: 90,
                })
                .unwrap();
            world.shift_loyalty(judge, None, -60).unwrap();
        }
        fixture
    };
    let bent = with(true);
    assert_eq!(bent.scenario.world.controller_of(court), Some(ring));
    let rule = BentJustice {
        minor: vec!["unpaid_debt".into()],
        relief_ppm: 500_000,
        holds: None,
        destroys: vec![],
    };
    // Nothing declared: as with an honest court.
    let runtime = run(&bent, None);
    assert_eq!(served(&runtime, &mine.0), served(&honest, &mine.0));
    assert!(runtime.bent().is_empty());
    // A fault declared minor: half the term for the ring's own, the whole
    // for the other.
    let runtime = run(&bent, Some(rule.clone()));
    let rows: Vec<_> = prosecuted(&runtime)
        .into_iter()
        .filter(|entry| entry["act"] == "sentence_bent" && entry["case"] == mine.0)
        .collect();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (
            &rows[0]["case"],
            &rows[0]["person"],
            &rows[0]["court"],
            &rows[0]["for"],
            &rows[0]["by"],
            &rows[0]["term"],
            &rows[0]["of"],
        ),
        (
            &json!(mine.0),
            &json!(mine.1.0),
            &json!(court.0),
            &json!(ring.0),
            &json!(judge.0),
            &json!(4),
            &json!(8),
        )
    );
    assert_eq!(
        served(&runtime, &mine.0).unwrap(),
        served(&honest, &mine.0).unwrap() - 4
    );
    assert_eq!(served(&runtime, &theirs.0), served(&honest, &theirs.0));
    let record = &runtime.bent()[&mine.0];
    assert_eq!(
        (
            record.by,
            record.side,
            record.term,
            record.held,
            record.destroyed
        ),
        (judge, ring, Some(4), None, false)
    );
    // Only the ring's own: the one made so here, and its member.
    assert!(!runtime.bent().contains_key(&theirs.0));
    for case in runtime.bent().keys() {
        let subject = runtime.world().justice().cases[case].subject;
        assert!(
            subject == mine.1
                || runtime.world().people()[&subject].relations.membership == Some(ring)
        );
    }
    // Evidence held back: their hearing comes that much later.
    let runtime = run(
        &bent,
        Some(BentJustice {
            minor: vec![],
            relief_ppm: 0,
            holds: Some(8),
            destroys: vec![],
        }),
    );
    let rows: Vec<_> = prosecuted(&runtime)
        .into_iter()
        .filter(|entry| entry["act"] == "record_held" && entry["case"] == mine.0)
        .collect();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (&rows[0]["case"], &rows[0]["by"], &rows[0]["ticks"]),
        (&json!(mine.0), &json!(judge.0), &json!(8))
    );
    // The court takes one investigation at a time. A case held back is not
    // taken up meanwhile, so the next is heard no later than with an honest
    // court. The hold is read from the case, from its report to the start
    // of its investigation, where its evidence is in at once.
    let reached = |runtime: &Runtime, case: &str, stage: CaseStage| -> u64 {
        runtime.world().justice().cases[case]
            .filings
            .iter()
            .find(|filing| filing.stage == stage)
            .unwrap()
            .tick
            .get()
    };
    let waited = |runtime: &Runtime, case: &str| -> u64 {
        reached(runtime, case, CaseStage::Investigating)
            - reached(runtime, case, CaseStage::Reported)
    };
    assert!(waited(&honest, &mine.0) < 8);
    assert!(waited(&runtime, &mine.0) >= 8);
    for case in [&mine.0, &theirs.0] {
        assert_eq!(
            runtime.world().justice().cases[case].evidence[0].tick.get(),
            reached(&runtime, case, CaseStage::Investigating)
        );
    }
    assert!(waited(&runtime, &theirs.0) <= waited(&honest, &theirs.0));
    assert!(
        at(&runtime, &theirs.0, "hearing").unwrap() <= at(&honest, &theirs.0, "hearing").unwrap()
    );
    assert!(
        at(&runtime, &mine.0, "hearing").unwrap() >= at(&honest, &mine.0, "hearing").unwrap() + 8
    );
    assert_eq!(served(&runtime, &mine.0), served(&honest, &mine.0));
    // Evidence destroyed: it stays on record as one that cannot be used,
    // and the case lapses with nobody held.
    let runtime = run(
        &bent,
        Some(BentJustice {
            destroys: vec!["unpaid_debt".into()],
            ..rule.clone()
        }),
    );
    let rows: Vec<_> = prosecuted(&runtime)
        .into_iter()
        .filter(|entry| entry["act"] == "record_destroyed" && entry["case"] == mine.0)
        .collect();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (&rows[0]["case"], &rows[0]["by"], &rows[0]["for"]),
        (&json!(mine.0), &json!(judge.0), &json!(ring.0))
    );
    let case = &runtime.world().justice().cases[&mine.0];
    assert_eq!(case.stage, CaseStage::Lapsed);
    assert_eq!(case.outcome, None);
    assert_eq!(case.evidence.len(), 1);
    assert!(!case.evidence[0].accessible);
    assert!(at(&runtime, &mine.0, "lapsed_unproven").is_some());
    assert!(at(&runtime, &mine.0, "lapsed").is_none());
    assert!(at(&runtime, &mine.0, "detained").is_none());
    assert!(runtime.bent()[&mine.0].destroyed);
    // The other is tried as before, on evidence that can be used.
    assert_eq!(served(&runtime, &theirs.0), served(&honest, &theirs.0));
    assert!(runtime.world().justice().cases[&theirs.0].evidence[0].accessible);
    // A judge who is nobody's bends nothing.
    let runtime = run(&with(false), Some(rule.clone()));
    assert!(runtime.bent().is_empty());
    assert_eq!(served(&runtime, &mine.0), served(&honest, &mine.0));
    // A wrong rule is refused.
    for wrong in [
        BentJustice {
            minor: vec!["jaywalking".into()],
            ..rule.clone()
        },
        BentJustice {
            relief_ppm: 1_000_001,
            ..rule.clone()
        },
        BentJustice {
            relief_ppm: 0,
            ..rule.clone()
        },
        BentJustice {
            holds: Some(0),
            ..rule.clone()
        },
        BentJustice {
            minor: vec![],
            relief_ppm: 0,
            holds: None,
            destroys: vec![],
        },
    ] {
        let table = Allegiance {
            controlled: Some(Controlled {
                justice: Some(wrong),
                ..Controlled::default()
            }),
            ..Allegiance::default()
        };
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table)), 0).is_err());
    }
}

/// A controlled organization's relations follow its controller: each
/// period its hostility toward every other organization moves a declared
/// step toward the controller's own, by the hand of one who decides there
/// and is the controller's.
#[test]
fn a_controlled_organizations_relations_follow_its_controller() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Controlled, Coup, Follows, Takeover};
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let base = fixture_of(12);
    let court = court_of(&base);
    let free: Vec<u64> = base
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let hostility = |world: &fde_core::world::World, from: OrganizationId, toward| {
        world.institutions().organizations[&from]
            .relations
            .iter()
            .find(|relation| relation.target == toward)
            .map_or(0, |relation| relation.hostility)
    };
    // The ring is hostile to the court by `theirs`, the firm by `own`.
    let fixture = |theirs: i16, own: i16| {
        let mut f = joining(&base, &free[..4], firm.0);
        let world = &mut f.scenario.world;
        for agent in &free[..2] {
            world
                .affiliate(AffiliateInput {
                    subject: PersonId(*agent),
                    organization: ring,
                    secret: true,
                    loyalty: 90,
                })
                .unwrap();
            world.shift_loyalty(PersonId(*agent), None, -60).unwrap();
        }
        let (before, was) = (hostility(world, ring, court), hostility(world, firm, court));
        world
            .shift_hostility(ring, court, theirs - before as i16)
            .unwrap();
        world
            .shift_hostility(firm, court, own - was as i16)
            .unwrap();
        f
    };
    let said = |runtime: &Runtime| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == "relation_bent" && entry["toward"] == court.0)
            .collect()
    };
    let run = |f: &Fixture, coup: bool, step: Option<u8>| {
        let table = Allegiance {
            takeover: Some(Takeover {
                coup: coup.then_some(Coup {
                    who: EVERYBODY,
                    at_least: 2,
                    support: 30,
                    tried: None,
                    tries_deposed: None,
                    amnesty: true,
                }),
                ..Takeover::default()
            }),
            controlled: Some(Controlled {
                relations: step.map(|step| Follows { step }),
                ..Controlled::default()
            }),
            ..Allegiance::default()
        };
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), 16).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    // Taken at tick 4. The ring is hostile to the court and the firm is
    // not: the firm's rises 15 a period until it is the ring's.
    let rising = fixture(40, 0);
    let runtime = run(&rising, true, Some(15));
    assert_eq!(runtime.world().controller_of(firm), Some(ring));
    let rows = said(&runtime);
    assert_eq!(
        rows.iter()
            .map(|row| (
                row["tick"].as_u64().unwrap(),
                row["was"].as_i64().unwrap(),
                row["now"].as_i64().unwrap()
            ))
            .collect::<Vec<_>>(),
        vec![(4, 0, 15), (8, 15, 30), (12, 30, 40)],
        "{rows:?}"
    );
    for row in &rows {
        assert_eq!(
            (&row["organization"], &row["for"], &row["by"]),
            (&json!(firm.0), &json!(ring.0), &json!(free[0]))
        );
    }
    assert_eq!(hostility(runtime.world(), firm, court), 40);
    assert_eq!(hostility(runtime.world(), ring, court), 40);
    // The other way: the firm's own quarrel is dropped.
    let falling = fixture(0, 20);
    let runtime = run(&falling, true, Some(15));
    assert_eq!(
        said(&runtime)
            .iter()
            .map(|row| (row["was"].as_i64().unwrap(), row["now"].as_i64().unwrap()))
            .collect::<Vec<_>>(),
        vec![(20, 5), (5, 0)]
    );
    assert_eq!(hostility(runtime.world(), firm, court), 0);
    // Nothing is said of the controller itself, or where they agree.
    assert!(
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .all(|entry| entry["act"] != "relation_bent" || entry["toward"] != ring.0)
    );
    // Not controlled, or not declared: its relations stay its own.
    for (coup, step) in [(false, Some(15)), (true, None)] {
        let runtime = run(&rising, coup, step);
        assert!(said(&runtime).is_empty());
        assert_eq!(hostility(runtime.world(), firm, court), 0);
    }
    // A wrong rule is refused.
    for step in [0, 101] {
        let table = Allegiance {
            controlled: Some(Controlled {
                relations: Some(Follows { step }),
                ..Controlled::default()
            }),
            ..Allegiance::default()
        };
        assert!(run_table(&rising, vec![], vec![], (vec![], Some(table)), 0).is_err());
    }
}

/// A founded organization has a leader and, with every few members more, a
/// lieutenant. He leads while his lieutenants trust him and feel for the
/// organization, even in custody; held, he needs more of it, and those who
/// would put him out count for less while they are held themselves (user,
/// 2026-12-16).
#[test]
fn lieutenants_keep_their_leader_or_put_him_out() {
    use fde_core::world::{FoundInput, FoundOffice, LifeChange, StatusObservation};
    use fde_runtime::{Allegiance, Seats};
    use serde_json::json;
    let base = fixture_of(12);
    let free: Vec<u64> = base
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let crew: Vec<PersonId> = free[..7].iter().copied().map(PersonId).collect();
    // Seven found a ring, the first of them its leader.
    let ring_with = |held: &[PersonId], cold: &[PersonId]| {
        let mut f = Fixture {
            scenario: base.scenario.clone(),
            market: base.market,
            court: base.court,
        };
        // One organization more than its kind has: no laboratory any more.
        f.scenario.laboratory = false;
        f.scenario.laboratory_kind = fde_runtime::LaboratoryKind::Standard;
        f.scenario.laboratory_space = None;
        let world = &mut f.scenario.world;
        let ring = world
            .found_organization(FoundInput {
                dynamic: false,
                input_id: "found:ring".into(),
                observed_at: world.tick(),
                source: "host".into(),
                proof: "rule".into(),
                name: "Ring".into(),
                founders: crew.clone(),
                rivals: vec![],
                offices: vec![FoundOffice {
                    name: "leader".into(),
                    holder: crew[0],
                    held_in_custody: true,
                }],
            })
            .unwrap()
            .organization;
        for person in held {
            world
                .apply_status(StatusObservation {
                    input_id: format!("held:{}", person.0),
                    subject: *person,
                    observed_at: world.tick(),
                    change: LifeChange::Detained,
                    source: "host".into(),
                    proof: "rule".into(),
                })
                .unwrap();
        }
        for person in cold {
            world.shift_loyalty(*person, None, -45).unwrap();
        }
        (f, ring)
    };
    let rule = Seats {
        every: 3,
        begins: 50,
        trust: 40,
        loyalty: 50,
        held_more: 20,
        held_weight: 50,
        support: 50,
    };
    let run = |f: &Fixture, rule: Seats, ticks: u32| {
        let table = Allegiance {
            seats: Some(rule),
            ..Allegiance::default()
        };
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let seated = |runtime: &Runtime, ring: OrganizationId| -> Vec<(String, Vec<PersonId>)> {
        runtime.world().institutions().organizations[&ring]
            .offices
            .iter()
            .map(|office| {
                let holders = office
                    .titular
                    .iter()
                    .filter(|row| row.end.is_none())
                    .map(|row| row.person)
                    .collect();
                (office.name.clone(), holders)
            })
            .collect()
    };
    let leads = |runtime: &Runtime, ring: OrganizationId| seated(runtime, ring)[0].1.clone();

    // Seven are a leader and two lieutenants, seated by standing; trusted
    // and free, he stays.
    let (f, ring) = ring_with(&[], &[]);
    let calm = run(&f, rule, 24);
    assert_eq!(
        seated(&calm, ring),
        vec![
            ("leader".to_string(), vec![crew[0]]),
            ("lieutenant 1".to_string(), vec![crew[1]]),
            ("lieutenant 2".to_string(), vec![crew[2]]),
        ]
    );
    assert_eq!(said(&calm, "seat_opened").len(), 2);
    let rows = said(&calm, "seated");
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows.iter().all(|row| row["by"] == json!(crew[0])));
    assert_eq!(calm.world().regard(crew[1], crew[0]).trust, 50);
    assert!(said(&calm, "leader_deposed").is_empty());

    // Held, the same trust is too little, and free lieutenants put him out.
    let (f, ring) = ring_with(&crew[..1], &[]);
    let fallen = run(&f, rule, 24);
    let rows = said(&fallen, "leader_deposed");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (
            &rows[0]["person"],
            &rows[0]["by"],
            &rows[0]["people"],
            &rows[0]["held"]
        ),
        (
            &json!(crew[0]),
            &json!(crew[1]),
            &json!(crew[1..3]),
            &json!(true)
        )
    );
    // Whoever led them has one seat, the one left is another's, and he who
    // was put out is not the one to have it.
    assert_eq!(
        seated(&fallen, ring),
        vec![
            ("leader".to_string(), vec![crew[1]]),
            ("lieutenant 1".to_string(), vec![crew[3]]),
            ("lieutenant 2".to_string(), vec![crew[2]]),
        ]
    );

    // Trusted enough for a held leader, he leads from custody.
    let trusted = Seats { begins: 60, ..rule };
    let kept = run(&f, trusted, 24);
    assert!(said(&kept, "leader_deposed").is_empty());
    assert_eq!(leads(&kept, ring), vec![crew[0]]);
    // Trust alone is not enough: both must hold.
    let (f, ring) = ring_with(&crew[..1], &crew[1..]);
    let cold = run(&f, trusted, 24);
    assert_eq!(said(&cold, "leader_deposed").len(), 1);
    assert_eq!(leads(&cold, ring), vec![crew[1]]);

    // All held, two lieutenants are worth one: half is enough where half is
    // asked, and not where more is.
    let (f, ring) = ring_with(&crew, &[]);
    assert_eq!(leads(&run(&f, rule, 12), ring), vec![crew[1]]);
    let harder = Seats {
        support: 51,
        ..rule
    };
    let inside = run(&f, harder, 24);
    assert!(said(&inside, "leader_deposed").is_empty());
    assert_eq!(leads(&inside, ring), vec![crew[0]]);

    // Undeclared, nothing is opened; out of bounds, it is refused.
    let none = run_table(&f, vec![], vec![], (vec![], Some(Allegiance::default())), 8).unwrap();
    assert_eq!(seated(&none, ring).len(), 1);
    for wrong in [
        Seats { every: 0, ..rule },
        Seats {
            begins: 101,
            ..rule
        },
        Seats { trust: 101, ..rule },
        Seats {
            loyalty: 101,
            ..rule
        },
        Seats {
            held_more: 101,
            ..rule
        },
        Seats {
            held_weight: 101,
            ..rule
        },
        Seats { support: 0, ..rule },
        Seats {
            support: 101,
            ..rule
        },
    ] {
        let table = Allegiance {
            seats: Some(wrong),
            ..Allegiance::default()
        };
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table)), 0).is_err());
    }
}

/// A breakaway and a gang founded inside a jail both have their leader from
/// the first tick, in custody or not; and what was seated stands up to a
/// seated member leaving or dying.
#[test]
fn what_is_founded_has_a_leader_from_the_start() {
    use fde_core::world::{DepartureInput, LifeChange, StatusObservation, World};
    use fde_runtime::{Allegiance, Away, Breakaway, Seats};
    use inside::*;
    use yard::*;
    let rule = Seats {
        every: 2,
        begins: 80,
        trust: 40,
        loyalty: 50,
        held_more: 20,
        held_weight: 50,
        support: 50,
    };
    let (firm, market) = (OrganizationId(1), OrganizationId(2));
    let holder = |world: &World, organization: OrganizationId, seat: usize| {
        world.institutions().organizations[&organization].offices[seat]
            .titular
            .iter()
            .find(|row| row.end.is_none())
            .map(|row| row.person)
    };
    let base = fixture_of(12);
    let free: Vec<u64> = base
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let f = mode(
        &enlisting(&base, &free[..3], firm.0, market.0),
        firm.0,
        "dynamic",
    );
    let table = Allegiance {
        breakaway: Some(Breakaway {
            at_least: 2,
            low: None,
            away: Some(Away {
                after_ticks: 8,
                by: 1,
                same_place: true,
                paid: true,
                visit: false,
                delivery: false,
            }),
            grievance: false,
            suspected: None,
            purged: None,
            figure: None,
            rival: 40,
            founds: true,
            defects: None,
            inner: None,
            remerge: None,
        }),
        seats: Some(rule),
        ..Allegiance::default()
    };
    let runtime = run_table(&f, vec![], vec![], (vec![], Some(table)), 16).unwrap();
    let receipt = &runtime.world().foundings()[0];
    assert_eq!(receipt.input.offices.len(), 1);
    assert_eq!(receipt.input.offices[0].holder, PersonId(free[0]));
    let ring = receipt.organization;
    // Three are a leader and a lieutenant.
    assert_eq!(holder(runtime.world(), ring, 0), Some(PersonId(free[0])));
    assert_eq!(holder(runtime.world(), ring, 1), Some(PersonId(free[1])));
    // The lieutenant leaves; the leader dies. The world stands either way.
    let mut left = runtime.world().clone();
    left.record_departure(DepartureInput {
        input_id: "left:lieutenant".into(),
        subject: PersonId(free[1]),
        organization: ring,
        observed_at: left.tick(),
        source: "host".into(),
        proof: "rule".into(),
    })
    .unwrap();
    let mut dead = runtime.world().clone();
    dead.apply_status(StatusObservation {
        input_id: "died:leader".into(),
        subject: PersonId(free[0]),
        observed_at: dead.tick(),
        change: LifeChange::Dead,
        source: "host".into(),
        proof: "rule".into(),
    })
    .unwrap();
    for world in [&left, &dead] {
        world.validate().unwrap();
        let saved = serde_json::to_value(world).unwrap();
        assert_eq!(&serde_json::from_value::<World>(saved).unwrap(), world);
    }
    assert_ne!(holder(&dead, ring, 0), Some(PersonId(free[0])));

    // Two held together found a gang; one of them leads it from custody.
    let f = fixture();
    let mut profile = prosecuting(&f, 24);
    profile.conduct = Some(Conduct {
        inside: Some(Inside {
            gangs: Some(Gangs {
                chance_per_member: 0,
                max_bonus: 0,
                fight_every: None,
                fight: None,
                added_ticks: 0,
                joins: None,
                forms: Some(GangForm {
                    who: EVERYBODY,
                    at_least: 2,
                    rival: 0,
                }),
                second: None,
            }),
            ..Inside::default()
        }),
        ..QUIET
    });
    let mut bank = lender(&f, 1_000_000, 0);
    bank.loan = q(12_000);
    bank.recovery = Some(profile.id.clone());
    let table = Allegiance {
        seats: Some(rule),
        ..Allegiance::default()
    };
    let run = |ticks| {
        run_table(
            &f,
            vec![bank.clone()],
            vec![profile.clone()],
            (vec![], Some(table.clone())),
            ticks,
        )
        .unwrap()
    };
    let whole = run(100);
    let receipt = whole.world().foundings()[0].clone();
    let at = u32::try_from(receipt.input.observed_at.get()).unwrap();
    let then = run(at);
    let leader = receipt.input.founders[0];
    assert_eq!(holder(then.world(), receipt.organization, 0), Some(leader));
    assert!(matches!(
        then.world().people()[&leader].legal_status,
        fde_core::people::LegalStatus::Detained { .. }
    ));
    let loaded = Runtime::load_json(&whole.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), whole.state_hash().unwrap());
}

/// Five who belonged nowhere are a ring against the market: the first
/// leads, the second and third are his lieutenants.
fn ringed() -> (Fixture, OrganizationId, Vec<PersonId>) {
    use fde_core::world::{FoundInput, FoundOffice};
    let mut f = fixture_of(12);
    f.scenario.laboratory = false;
    f.scenario.laboratory_kind = LaboratoryKind::Standard;
    f.scenario.laboratory_space = None;
    let world = &mut f.scenario.world;
    let crew: Vec<PersonId> = world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id)
        .take(5)
        .collect();
    let seat = |name: &str, holder: PersonId| FoundOffice {
        name: name.into(),
        holder,
        held_in_custody: true,
    };
    let ring = world
        .found_organization(FoundInput {
            dynamic: false,
            input_id: "found:ring".into(),
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
            name: "Ring".into(),
            founders: crew.clone(),
            rivals: vec![(OrganizationId(2), 60)],
            offices: vec![
                seat("leader", crew[0]),
                seat("lieutenant 1", crew[1]),
                seat("lieutenant 2", crew[2]),
            ],
        })
        .unwrap()
        .organization;
    (f, ring, crew)
}

/// What the allegiance rules recorded of `act`, in order.
fn told_of(runtime: &Runtime, act: &str) -> Vec<serde_json::Value> {
    runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_allegiance")
        .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
        .filter(|entry| entry["act"] == act)
        .collect()
}

fn run_ring(f: &Fixture, table: fde_runtime::Allegiance, ticks: u32) -> Runtime {
    let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), ticks).unwrap();
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    runtime
}

/// The lieutenant a leader trusts most settles what the leader's character
/// would settle, and answers to him for how it turns out (user,
/// 2026-12-16: "swaying the leader's decisions").
#[test]
fn a_leader_listens_to_the_lieutenant_he_trusts_most() {
    use fde_runtime::{Allegiance, Beating, Credit, Ear, Gain, Hurt, Plant, Punish};
    use inside::EVERYBODY;
    use yard::edited;
    let (f, ring, crew) = ringed();
    let ear = Ear {
        trust: 60,
        right: 5,
        wrong: 20,
    };
    let table = |ear: Option<Ear>| Allegiance {
        scrutiny_at: 100,
        find_chance: 100,
        report_ticks: 8,
        expels: true,
        plant: Some(Plant {
            who: EVERYBODY,
            loyal_at_least: 50,
            cover: 60,
            once: false,
        }),
        punish: Some(Punish {
            beating: Some(Beating {
                chance: 100,
                hurt: Hurt {
                    severity: 20,
                    heal_ticks: 4,
                },
            }),
            ..Punish::default()
        }),
        credit: Some(Credit {
            exposed: 10,
            hurt: 5,
            killed: 25,
            succeeded: 8,
        }),
        gain: Some(Gain {
            who: LeaderGate {
                leader_trait: LeaderTrait::Opportunism,
                at_least: Some(50),
                at_most: None,
            },
            resource: CREDITS,
            take: q(100),
            leave: q(200),
            share: 50,
            enough: q(100),
            earned: 6,
            nothing: 4,
            dominant: 3,
            told: 0,
            convicted: 0,
        }),
        ear,
        ..Allegiance::default()
    };
    // Who is for gain, and whom the leader trusts how much.
    let with = |greedy: PersonId, trusted: &[(PersonId, i16)]| {
        let mut f = edited(&f, |raw| {
            for person in &crew {
                raw["people"][person.0.to_string()]["traits"]["opportunism"] =
                    json!(if *person == greedy { 100 } else { 0 });
            }
        });
        for (person, trust) in trusted {
            f.scenario
                .world
                .shift_regard(crew[0], *person, *trust, 0)
                .unwrap();
        }
        f
    };
    let of_ring = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        told_of(runtime, act)
            .into_iter()
            .filter(|row| row["organization"] == json!(ring) || row["main"] == json!(ring))
            .collect()
    };
    // The leader would fight; the one he trusts most is for gain.
    let calm = with(crew[1], &[(crew[1], 70), (crew[2], 65)]);
    let heard = run_ring(&calm, table(Some(ear)), 8);
    assert!(of_ring(&heard, "planted").is_empty());
    let rows = of_ring(&heard, "protection_taken");
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows.iter().all(|row| row["swayed_by"] == json!(crew[1])));
    // It came out well twice: he is trusted more each time.
    let rows = of_ring(&heard, "adviser_answers");
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        (
            &rows[0]["person"],
            &rows[0]["leader"],
            &rows[0]["cause"],
            &rows[0]["change"]
        ),
        (
            &json!(crew[1]),
            &json!(crew[0]),
            &json!("earned"),
            &json!(5)
        )
    );
    assert_eq!(heard.world().regard(crew[0], crew[1]).trust, 80);
    // With no ear, or nobody he trusts enough, he is as he is.
    let deaf = run_ring(&calm, table(None), 4);
    let rows = of_ring(&deaf, "planted");
    assert_eq!(rows.len(), 1);
    assert!(rows[0].get("swayed_by").is_none());
    let few = with(crew[1], &[(crew[1], 59)]);
    let alone = run_ring(&few, table(Some(ear)), 4);
    let rows = of_ring(&alone, "planted");
    assert!(rows[0].get("swayed_by").is_none());

    // The other way about: he is for gain and listens to one who is not.
    let bold = with(crew[0], &[(crew[2], 70)]);
    let swayed = run_ring(&bold, table(Some(ear)), 24);
    assert_eq!(of_ring(&swayed, "planted")[0]["swayed_by"], json!(crew[2]));
    // The agent is caught and beaten: the adviser loses his trust, and the
    // leader goes by himself from then on.
    let rows = of_ring(&swayed, "adviser_answers");
    let causes: Vec<_> = rows
        .iter()
        .map(|row| {
            (
                row["cause"].as_str().unwrap(),
                row["change"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(causes, vec![("exposed", -20), ("hurt", -20)]);
    assert!(rows.iter().all(|row| row["person"] == json!(crew[2])));
    assert_eq!(swayed.world().regard(crew[0], crew[2]).trust, 30);
    let caught = rows[0]["tick"].as_u64().unwrap();
    let taken = of_ring(&swayed, "protection_taken");
    assert!(!taken.is_empty());
    assert!(
        taken
            .iter()
            .all(|row| row["tick"].as_u64().unwrap() >= caught && row.get("swayed_by").is_none())
    );
    assert_eq!(of_ring(&swayed, "planted").len(), 1);

    for wrong in [
        Ear { trust: 101, ..ear },
        Ear { right: 101, ..ear },
        Ear { wrong: 101, ..ear },
    ] {
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table(Some(wrong)))), 0).is_err());
    }
}

/// Members who trust a lieutenant more than the leader are his own clique:
/// where he no longer keeps the leader they put him in the seat, with no
/// outside organization and no new membership (user, 2026-12-16).
#[test]
fn a_clique_of_members_backs_its_lieutenant() {
    use fde_runtime::{Allegiance, Clique, Seats};
    let (f, ring, crew) = ringed();
    let clique = Clique {
        margin: 20,
        at_least: 2,
        support: 60,
    };
    // All the lieutenants would be needed without the clique.
    let table = |clique: Option<Clique>| Allegiance {
        seats: Some(Seats {
            every: 2,
            begins: 0,
            trust: 40,
            loyalty: 0,
            held_more: 0,
            held_weight: 100,
            support: 100,
        }),
        clique,
        ..Allegiance::default()
    };
    let with = |own: i16, theirs: i16| {
        let mut scenario = f.scenario.clone();
        let world = &mut scenario.world;
        world.shift_regard(crew[1], crew[0], own, 0).unwrap();
        world.shift_regard(crew[2], crew[0], 50, 0).unwrap();
        for person in &crew[3..] {
            world.shift_regard(*person, crew[0], 30, 0).unwrap();
            world.shift_regard(*person, crew[1], theirs, 0).unwrap();
        }
        Fixture {
            scenario,
            market: f.market,
            court: f.court,
        }
    };
    let fallen = |runtime: &Runtime| told_of(runtime, "leader_deposed");
    let backed = with(20, 50);
    assert!(fallen(&run_ring(&backed, table(None), 8)).is_empty());
    let won = run_ring(&backed, table(Some(clique)), 8);
    let rows = fallen(&won);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (&rows[0]["person"], &rows[0]["by"], &rows[0]["backed_by"]),
        (&json!(crew[0]), &json!(crew[1]), &json!([crew[3], crew[4]]))
    );
    assert_eq!(rows[0]["people"], json!([crew[1]]));
    // Nothing was founded and nobody changed sides.
    assert_eq!(won.world().foundings().len(), 1);
    for person in &crew {
        let row = &won.world().people()[person].relations;
        assert_eq!(row.membership, Some(ring));
        assert!(row.affiliations.is_empty());
    }
    // A lieutenant who still keeps the leader does not try, however many
    // are his; nor does one whose people do not trust him that much more.
    for world in [with(50, 50), with(20, 49)] {
        assert!(fallen(&run_ring(&world, table(Some(clique)), 8)).is_empty());
    }
    // Too few of them.
    let few = Clique {
        at_least: 3,
        ..clique
    };
    assert!(fallen(&run_ring(&backed, table(Some(few)), 8)).is_empty());

    let refused =
        |table: Allegiance| run_table(&f, vec![], vec![], (vec![], Some(table)), 0).is_err();
    for wrong in [
        Clique {
            margin: 101,
            ..clique
        },
        Clique {
            at_least: 0,
            ..clique
        },
        Clique {
            support: 0,
            ..clique
        },
        Clique {
            support: 101,
            ..clique
        },
    ] {
        assert!(refused(table(Some(wrong))));
    }
    // There is no seat to contest without the rule of seats.
    assert!(refused(Allegiance {
        seats: None,
        ..table(Some(clique))
    }));
}

/// The same gang under a leader who attacks and under one who is for gain
/// (user, 2026-12-16): the second sends nobody and strikes nobody, takes
/// protection money into the gang's own account, shares it, and his people
/// trust him for the money and for being the strongest.
#[test]
fn a_leader_for_gain_is_kept_for_what_he_brings_in() {
    use fde_core::world::{FoundInput, FoundOffice};
    use fde_runtime::{Allegiance, Beating, Credit, Gain, Hurt, Plant, Punish, Seats};
    use inside::EVERYBODY;
    use yard::edited;
    let base = fixture_of(12);
    let market = OrganizationId(2);
    let nowhere = |f: &Fixture| -> Vec<PersonId> {
        f.scenario
            .world
            .people()
            .values()
            .filter(|person| person.relations.membership.is_none())
            .map(|person| person.id)
            .collect()
    };
    let crew: Vec<PersonId> = nowhere(&base).into_iter().take(5).collect();
    let mut f = Fixture {
        scenario: base.scenario.clone(),
        market: base.market,
        court: base.court,
    };
    f.scenario.laboratory = false;
    f.scenario.laboratory_kind = LaboratoryKind::Standard;
    f.scenario.laboratory_space = None;
    let world = &mut f.scenario.world;
    let ring = world
        .found_organization(FoundInput {
            dynamic: false,
            input_id: "found:ring".into(),
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
            name: "Ring".into(),
            founders: crew.clone(),
            rivals: vec![(market, 60)],
            offices: vec![FoundOffice {
                name: "leader".into(),
                holder: crew[0],
                held_in_custody: true,
            }],
        })
        .unwrap()
        .organization;
    for person in &crew[1..] {
        world.shift_regard(*person, crew[0], 50, 0).unwrap();
    }
    let led_by = |opportunism: i16| {
        edited(&f, |raw| {
            raw["people"][crew[0].0.to_string()]["traits"]["opportunism"] = json!(opportunism);
        })
    };
    let (striker, earner) = (led_by(0), led_by(100));
    let gain = Gain {
        who: LeaderGate {
            leader_trait: LeaderTrait::Opportunism,
            at_least: Some(50),
            at_most: None,
        },
        resource: CREDITS,
        take: q(100),
        leave: q(200),
        share: 50,
        enough: q(100),
        earned: 6,
        nothing: 4,
        dominant: 3,
        told: 0,
        convicted: 0,
    };
    let table = |gain: Option<Gain>| Allegiance {
        scrutiny_at: 100,
        find_chance: 100,
        report_ticks: 8,
        expels: true,
        plant: Some(Plant {
            who: EVERYBODY,
            loyal_at_least: 50,
            cover: 60,
            once: false,
        }),
        punish: Some(Punish {
            beating: Some(Beating {
                chance: 100,
                hurt: Hurt {
                    severity: 20,
                    heal_ticks: 4,
                },
            }),
            ..Punish::default()
        }),
        credit: Some(Credit {
            exposed: 10,
            hurt: 5,
            killed: 25,
            succeeded: 8,
        }),
        seats: Some(Seats {
            every: 2,
            begins: 50,
            trust: 40,
            loyalty: 0,
            held_more: 0,
            held_weight: 100,
            support: 50,
        }),
        gain,
        ..Allegiance::default()
    };
    let run = |f: &Fixture, gain: Option<Gain>, ticks: u32| {
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table(gain))), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act && entry["organization"] != json!(market))
            .collect()
    };
    // What was done to one of the ring by anybody.
    let said_of = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .filter(|entry| crew.iter().any(|person| entry["person"] == json!(person)))
            .collect()
    };
    let money = |runtime: &Runtime, owner: AccountOwner| -> i64 {
        let accounts = &runtime.world().economy().accounts;
        accounts
            .values()
            .filter(|account| account.owner == owner)
            .filter_map(|account| account.balances.get(&CREDITS))
            .map(|balance| balance.available.scaled())
            .sum()
    };
    let purse = |runtime: &Runtime| money(runtime, AccountOwner::Organization(ring));

    // One period: from each of those who belong nowhere, at most `take`
    // and never below `leave`; half of it goes to the members.
    let (before, first) = (run(&earner, None, 4), run(&earner, Some(gain), 4));
    let rows = said(&first, "protection_taken");
    assert_eq!(rows.len(), 1, "{rows:?}");
    let payers: Vec<u64> = rows[0]["people"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_u64().unwrap())
        .collect();
    assert!(!payers.is_empty());
    assert!(
        payers
            .iter()
            .all(|id| nowhere(&f).contains(&PersonId(*id)) && !crew.contains(&PersonId(*id)))
    );
    let taken = rows[0]["amount"].as_i64().unwrap();
    assert!(taken > 0 && taken <= 100 * i64::try_from(payers.len()).unwrap());
    let shares = said(&first, "gain_shared");
    let each = shares[0]["amount"].as_i64().unwrap();
    let sharers = i64::try_from(shares[0]["people"].as_array().unwrap().len()).unwrap();
    assert!(each > 0 && each * sharers <= taken / 2);
    assert_eq!(purse(&first), taken - each * sharers);
    // It is theirs before it is the gang's: nothing is made.
    let all = |runtime: &Runtime| -> i64 {
        let accounts = &runtime.world().economy().accounts;
        accounts
            .values()
            .filter_map(|account| account.balances.get(&CREDITS))
            .map(|balance| balance.available.scaled())
            .sum()
    };
    assert_eq!(all(&before), all(&first));

    // The two leaders, side by side.
    let (war, trade) = (run(&striker, Some(gain), 24), run(&earner, Some(gain), 24));
    assert!(!said(&war, "leader_answers").is_empty());
    assert_eq!(said(&war, "leader_deposed")[0]["person"], json!(crew[0]));
    assert!(said(&trade, "leader_deposed").is_empty());
    assert!(said(&trade, "protection_taken").len() > 1);
    for act in ["planted", "marked", "retaliated"] {
        assert!(
            said(&trade, act)
                .iter()
                .all(|row| row["main"] != json!(ring)),
            "{act}"
        );
    }
    let count = |runtime: &Runtime| {
        runtime
            .world()
            .people()
            .values()
            .filter(|person| {
                person.relations.membership == Some(ring) && person.life == LifeState::Alive
            })
            .count()
    };
    assert_eq!(count(&trade), 5);
    // His agents are beaten for it; nobody is hurt for the other.
    assert!(!said_of(&war, "beaten").is_empty());
    assert!(said_of(&trade, "beaten").is_empty());
    assert!(purse(&trade) > purse(&war));
    let causes = |runtime: &Runtime| -> std::collections::BTreeSet<String> {
        said(runtime, "leader_answers")
            .iter()
            .map(|row| row["cause"].as_str().unwrap().to_string())
            .collect()
    };
    assert!(causes(&trade).contains("earned") && causes(&trade).contains("dominant"));
    let trust = trade.world().regard(crew[1], crew[0]).trust;
    assert!(trust > 50, "{trust}");

    // Nobody has anything to take: it costs him.
    let poor = run(
        &earner,
        Some(Gain {
            leave: q(1_000_000_000),
            dominant: 0,
            ..gain
        }),
        4,
    );
    assert!(said(&poor, "protection_taken").is_empty());
    assert_eq!(poor.world().regard(crew[1], crew[0]).trust, 46);

    for wrong in [
        Gain { take: q(0), ..gain },
        Gain { share: 101, ..gain },
        Gain {
            enough: q(0),
            ..gain
        },
        Gain {
            earned: 101,
            ..gain
        },
        Gain {
            nothing: 101,
            ..gain
        },
        Gain {
            dominant: 101,
            ..gain
        },
        Gain {
            resource: ResourceId(9_999),
            ..gain
        },
    ] {
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table(Some(wrong)))), 0).is_err());
    }
}

/// Somebody the leader sent is in danger once one of the rival's knows of
/// them: where word of it reaches him he orders them out, and gives it to
/// somebody he trusts who trusts him (user, 2026-12-16). Got out, they are
/// openly his again and it is to his credit; a slip gives them away.
#[test]
fn a_leader_has_his_agent_got_out() {
    use fde_core::world::{FoundInput, FoundOffice};
    use fde_runtime::{Allegiance, Beating, Credit, Extract, Hurt, Operative, Plant, Punish};
    use inside::EVERYBODY;
    use serde_json::json;
    let base = fixture_of(12);
    let market = OrganizationId(2);
    let crew: Vec<PersonId> = base
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id)
        .take(5)
        .collect();
    let mut f = Fixture {
        scenario: base.scenario.clone(),
        market: base.market,
        court: base.court,
    };
    f.scenario.laboratory = false;
    f.scenario.laboratory_kind = fde_runtime::LaboratoryKind::Standard;
    f.scenario.laboratory_space = None;
    let world = &mut f.scenario.world;
    let ring = world
        .found_organization(FoundInput {
            dynamic: false,
            input_id: "found:ring".into(),
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
            name: "Ring".into(),
            founders: crew.clone(),
            rivals: vec![(market, 60)],
            offices: vec![FoundOffice {
                name: "leader".into(),
                holder: crew[0],
                held_in_custody: true,
            }],
        })
        .unwrap()
        .organization;
    // They trust him; whom he trusts is set below.
    for person in &crew[1..] {
        world.shift_regard(*person, crew[0], 50, 0).unwrap();
    }
    let hurt = Hurt {
        severity: 20,
        heal_ticks: 4,
    };
    let extract = Extract {
        word: 100,
        trust: 50,
        slips: 0,
        bond: 10,
    };
    let table = |extract: Option<Extract>| Allegiance {
        scrutiny_at: 100,
        find_chance: 100,
        report_ticks: 8,
        expels: true,
        plant: Some(Plant {
            who: EVERYBODY,
            loyal_at_least: 50,
            cover: 60,
            once: false,
        }),
        punish: Some(Punish {
            beating: Some(Beating { chance: 100, hurt }),
            ..Punish::default()
        }),
        terms: vec![(ring, Operative::Retaliate { hurt })],
        credit: Some(Credit {
            exposed: 10,
            hurt: 5,
            killed: 25,
            succeeded: 8,
        }),
        extract,
        ..Allegiance::default()
    };
    let run = |f: &Fixture, extract: Option<Extract>, ticks: u32| {
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table(extract))), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let changes = |runtime: &Runtime, cause: &str| -> Vec<serde_json::Value> {
        said(runtime, "leader_answers")
            .iter()
            .filter(|row| row["cause"] == cause)
            .map(|row| row["change"].clone())
            .collect()
    };
    // Undeclared, he is told of and nobody gets him out.
    let left = run(&f, None, 16);
    let agent = PersonId(said(&left, "planted")[0]["person"].as_u64().unwrap());
    assert_eq!(said(&left, "reported").len(), 1);
    assert!(said(&left, "extracted").is_empty());

    // He trusts nobody as they trust him: he goes himself.
    let alone = run(&f, Some(extract), 12);
    let rows = said(&alone, "extracted");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (&rows[0]["by"], &rows[0]["leader"]),
        (&json!(crew[0]), &json!(crew[0]))
    );
    // After somebody in there knows, before they would have told.
    let at = |row: &serde_json::Value| row["tick"].as_u64().unwrap();
    let known = at(&said(&left, "found_out")[0]);
    let told = at(&said(&left, "reported")[0]);
    let gone = at(&rows[0]);
    assert!(known < gone && gone < told, "{known} {gone} {told}");
    assert_eq!((known, gone, told), (4, 8, 12));

    // He trusts two of those who trust him, one more than the other: that
    // one goes. One he trusts who does not trust him is not asked.
    let others: Vec<PersonId> = crew[1..]
        .iter()
        .copied()
        .filter(|person| *person != agent)
        .collect();
    let mut trusting = Fixture {
        scenario: f.scenario.clone(),
        market: f.market,
        court: f.court,
    };
    let world = &mut trusting.scenario.world;
    world.shift_regard(crew[0], others[0], 55, 0).unwrap();
    world.shift_regard(crew[0], others[1], 60, 0).unwrap();
    world.shift_regard(others[1], crew[0], 5, 0).unwrap();
    world.shift_regard(crew[0], others[2], 90, 0).unwrap();
    world.shift_regard(others[2], crew[0], -20, 0).unwrap();
    let out = run(&trusting, Some(extract), 12);
    let rows = said(&out, "extracted");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (
            &rows[0]["person"],
            &rows[0]["organization"],
            &rows[0]["main"],
            &rows[0]["by"],
            &rows[0]["leader"]
        ),
        (
            &json!(agent),
            &json!(ring),
            &json!(market),
            &json!(others[1]),
            &json!(crew[0])
        )
    );
    let back = &out.world().people()[&agent];
    assert_eq!(back.relations.membership, Some(ring));
    assert!(out.world().affiliation(agent, ring).is_none());
    assert_eq!(out.world().loyalty(agent, None), 100);
    // All of them trust him more for it, and the two each other besides.
    assert_eq!(changes(&out, "succeeded"), vec![json!(8)]);
    let trust = |from: PersonId, toward: PersonId| out.world().regard(from, toward).trust;
    assert_eq!(trust(others[0], crew[0]), 58);
    assert_eq!(trust(others[1], crew[0]), 73);
    assert_eq!(trust(crew[0], others[1]), 70);
    assert_eq!(trust(crew[0], others[0]), 55);
    // Nobody tells of them any more, and they are not sent in there again.
    let later = run(&trusting, Some(extract), 32);
    for act in ["reported", "expelled", "beaten"] {
        assert!(
            said(&later, act)
                .iter()
                .all(|row| row["person"] != json!(agent)),
            "{act}"
        );
    }
    assert!(
        said(&later, "planted")
            .iter()
            .filter(|row| row["person"] == json!(agent))
            .count()
            == 1
    );

    // It slips: they are given away at once, with all that follows, and he
    // answers for it once.
    let slipped = run(
        &trusting,
        Some(Extract {
            slips: 100,
            ..extract
        }),
        12,
    );
    assert!(said(&slipped, "extracted").is_empty());
    assert_eq!(said(&slipped, "extraction_failed").len(), 1);
    for act in ["expelled", "beaten", "retaliated"] {
        assert_eq!(said(&slipped, act).len(), 1, "{act}");
    }
    assert!(said(&slipped, "reported").is_empty());
    assert_eq!(changes(&slipped, "exposed"), vec![json!(-10)]);
    assert_eq!(changes(&slipped, "hurt"), vec![json!(-5)]);
    assert_eq!(slipped.world().regard(crew[0], others[1]).trust, 60);

    for wrong in [
        Extract { word: 0, ..extract },
        Extract {
            word: 101,
            ..extract
        },
        Extract {
            trust: 101,
            ..extract
        },
        Extract {
            slips: 101,
            ..extract
        },
        Extract {
            bond: 101,
            ..extract
        },
    ] {
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table(Some(wrong)))), 0).is_err());
    }
}

/// A leader answers for what he orders: where somebody he sent is exposed,
/// hurt or killed his people trust him less, and where what he ordered is
/// done, more (user, 2026-12-16). Whoever leads after him does not answer
/// for it, and enough of it costs him his seat.
#[test]
fn a_leader_answers_for_what_he_orders() {
    use fde_core::world::{FoundInput, FoundOffice};
    use fde_runtime::{Allegiance, Beating, Credit, Hurt, Operative, Plant, Punish, Seats};
    use inside::EVERYBODY;
    use serde_json::json;
    let base = fixture_of(12);
    let market = OrganizationId(2);
    let free: Vec<u64> = base
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let crew: Vec<PersonId> = free[..5].iter().copied().map(PersonId).collect();
    let mut f = Fixture {
        scenario: base.scenario.clone(),
        market: base.market,
        court: base.court,
    };
    f.scenario.laboratory = false;
    f.scenario.laboratory_kind = fde_runtime::LaboratoryKind::Standard;
    f.scenario.laboratory_space = None;
    let world = &mut f.scenario.world;
    // Five are a ring against the market, where Person 3 works.
    let ring = world
        .found_organization(FoundInput {
            dynamic: false,
            input_id: "found:ring".into(),
            observed_at: world.tick(),
            source: "host".into(),
            proof: "rule".into(),
            name: "Ring".into(),
            founders: crew.clone(),
            rivals: vec![(market, 60)],
            offices: vec![FoundOffice {
                name: "leader".into(),
                holder: crew[0],
                held_in_custody: true,
            }],
        })
        .unwrap()
        .organization;
    for person in &crew[1..] {
        world.shift_regard(*person, crew[0], 50, 0).unwrap();
    }
    let hurt = Hurt {
        severity: 20,
        heal_ticks: 4,
    };
    let credit = Credit {
        exposed: 10,
        hurt: 5,
        killed: 25,
        succeeded: 8,
    };
    // He sends one of them in; they are found out, beaten and put out.
    let table = Allegiance {
        scrutiny_at: 100,
        find_chance: 100,
        report_ticks: 8,
        expels: true,
        plant: Some(Plant {
            who: EVERYBODY,
            loyal_at_least: 50,
            cover: 60,
            once: false,
        }),
        punish: Some(Punish {
            beating: Some(Beating { chance: 100, hurt }),
            ..Punish::default()
        }),
        credit: Some(credit),
        ..Allegiance::default()
    };
    let run = |table: &Allegiance, ticks: u32| {
        let runtime = run_table(&f, vec![], vec![], (vec![], Some(table.clone())), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let causes = |runtime: &Runtime| -> Vec<(String, i64)> {
        said(runtime, "leader_answers")
            .iter()
            .map(|row| {
                (
                    row["cause"].as_str().unwrap().to_string(),
                    row["change"].as_i64().unwrap(),
                )
            })
            .collect()
    };
    let trust = |runtime: &Runtime, person: PersonId| runtime.world().regard(person, crew[0]).trust;
    // By tick 16 the one he sent was found out and told of.
    let blamed = run(&table, 16);
    let sent = said(&blamed, "planted");
    assert_eq!(sent[0]["by"], json!(crew[0]));
    let agent = &sent[0]["person"];
    let rows = said(&blamed, "leader_answers");
    assert_eq!(
        causes(&blamed),
        vec![("exposed".to_string(), -10), ("hurt".to_string(), -5)],
        "{rows:?}"
    );
    for row in &rows {
        assert_eq!(
            (&row["person"], &row["organization"], &row["over"]),
            (&json!(crew[0]), &json!(ring), agent)
        );
    }
    for person in &crew[1..] {
        assert_eq!(trust(&blamed, *person), 35);
    }
    // What he orders in answer is done: that is to his credit.
    let answering = Allegiance {
        terms: vec![(ring, Operative::Retaliate { hurt })],
        ..table.clone()
    };
    let struck = run(&answering, 16);
    assert!(causes(&struck).contains(&("succeeded".to_string(), 8)));
    assert_eq!(trust(&struck, crew[2]), 43);
    // Having one of his own killed is not.
    let silencing = Allegiance {
        terms: vec![(ring, Operative::Silence { chance: 100 })],
        ..table.clone()
    };
    let dead = run(&silencing, 16);
    assert!(causes(&dead).contains(&("killed".to_string(), -25)));

    // It costs him his seat, and whoever leads then does not answer for
    // what he ordered.
    let seats = Seats {
        every: 2,
        begins: 50,
        trust: 40,
        loyalty: 0,
        held_more: 0,
        held_weight: 100,
        support: 50,
    };
    let led = |seats: Seats, ticks: u32| {
        run(
            &Allegiance {
                seats: Some(seats),
                ..table.clone()
            },
            ticks,
        )
    };
    let fallen = led(seats, 24);
    let rows = said(&fallen, "leader_deposed");
    assert_eq!(rows[0]["person"], json!(crew[0]), "{rows:?}");
    // Put out before the agent is found out: nobody answers for it.
    let early = led(
        Seats {
            begins: 0,
            trust: 60,
            ..seats
        },
        16,
    );
    assert!(
        said(&early, "leader_deposed")[0]["tick"].as_u64().unwrap() < 16,
        "he was to fall first"
    );
    assert!(!said(&early, "reported").is_empty());
    assert!(causes(&early).is_empty(), "{:?}", causes(&early));

    // Undeclared, nothing moves; out of bounds or empty, it is refused.
    let silent = run(
        &Allegiance {
            credit: None,
            ..table.clone()
        },
        16,
    );
    assert_eq!(trust(&silent, crew[1]), 50);
    let nothing = Credit {
        exposed: 0,
        hurt: 0,
        killed: 0,
        succeeded: 0,
    };
    for wrong in [
        nothing,
        Credit {
            exposed: 101,
            ..credit
        },
        Credit {
            hurt: 101,
            ..credit
        },
        Credit {
            killed: 101,
            ..credit
        },
        Credit {
            succeeded: 101,
            ..credit
        },
    ] {
        let table = Allegiance {
            credit: Some(wrong),
            ..table.clone()
        };
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table)), 0).is_err());
    }
}

/// Somebody at the leader's own table is the rival's: they tell it of what
/// he orders. He knows only that it was known, suspects whoever knew of the
/// order and tries them one by one with one only they know of (user,
/// 2026-12-16: "a well consolidated leader is seeking who in his inner
/// circle is undermining him").
#[test]
fn a_leader_looks_for_the_one_who_betrays_him() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Allegiance, Extract, Inquiry, Plant};
    use inside::EVERYBODY;
    let (f, ring, crew) = ringed();
    let market = OrganizationId(2);
    let rule = Inquiry {
        tells: 100,
        suspicion: 50,
        test_at: 60,
        within_ticks: 8,
        leaks: 0,
        wronged: 30,
        doubted: 20,
    };
    let table = |inquiry: Option<Inquiry>| Allegiance {
        report_ticks: 4,
        expels: true,
        plant: Some(Plant {
            who: EVERYBODY,
            loyal_at_least: 50,
            cover: 60,
            once: true,
        }),
        inquiry,
        ..Allegiance::default()
    };
    // The second lieutenant is the market's; everybody trusts the leader.
    let mut f = f;
    let world = &mut f.scenario.world;
    for person in &crew[1..] {
        world.shift_regard(*person, crew[0], 80, 0).unwrap();
        world.shift_regard(crew[0], *person, 60, 0).unwrap();
    }
    world.shift_loyalty(crew[2], None, -60).unwrap();
    world
        .affiliate(AffiliateInput {
            subject: crew[2],
            organization: market,
            secret: true,
            loyalty: 90,
        })
        .unwrap();
    let of = |runtime: &Runtime, act: &str| told_of(runtime, act);
    let at = |row: &serde_json::Value| row["tick"].as_u64().unwrap();

    // Without the rule the market never hears of it.
    let quiet = run_ring(&f, table(None), 40);
    assert_eq!(of(&quiet, "planted").len(), 1);
    assert!(of(&quiet, "reported").is_empty());

    let found = run_ring(&f, table(Some(rule)), 40);
    let told = of(&found, "order_betrayed");
    let agent = of(&found, "planted")[0]["person"].clone();
    assert_eq!(
        (
            &told[0]["person"],
            &told[0]["by"],
            &told[0]["organization"],
            &told[0]["main"]
        ),
        (&agent, &json!(crew[2]), &json!(ring), &json!(market))
    );
    assert!(
        found.world().people()[&PersonId(told[0]["to"].as_u64().unwrap())]
            .relations
            .membership
            == Some(market)
    );
    // He sees the agent told of, and suspects both who knew.
    let reported = of(&found, "reported")[0].clone();
    let suspected = of(&found, "suspected")[0].clone();
    assert_eq!(at(&suspected), at(&reported));
    assert_eq!(suspected["by"], json!(crew[0]));
    assert_eq!(suspected["people"], json!([crew[1], crew[2]]));
    assert_eq!(suspected["over"], agent);
    // The first is tried and cleared, the second gives themself away.
    let tested = of(&found, "tested");
    assert_eq!(tested[0]["person"], json!(crew[1]));
    assert!(at(&tested[0]) > at(&suspected));
    let cleared = of(&found, "cleared");
    assert_eq!(cleared[0]["person"], json!(crew[1]));
    assert_eq!(at(&cleared[0]), at(&tested[0]) + 8);
    assert_eq!(found.world().seen_loyalty(crew[0], crew[1]), 100);
    assert_eq!(tested[1]["person"], json!(crew[2]));
    let accused = of(&found, "accused");
    assert_eq!(accused.len(), 1, "{accused:?}");
    assert_eq!(
        (
            &accused[0]["person"],
            &accused[0]["proven"],
            &accused[0]["rival"]
        ),
        (&json!(crew[2]), &json!(true), &json!(market))
    );
    // Found out, they are put out of it like anybody else.
    assert!(
        of(&found, "expelled")
            .iter()
            .any(|row| row["person"] == json!(crew[2]) && row["organization"] == json!(market))
    );
    assert_eq!(
        found.world().people()[&crew[2]].relations.membership,
        Some(market)
    );
    assert_eq!(found.world().regard(crew[1], crew[0]).trust, 80);
    // Nothing is left under way, and a test under way is kept in between.
    assert!(found.loyalty_tests().is_empty());
    let middle = run_ring(&f, table(Some(rule)), at(&tested[0]) as u32);
    assert_eq!(middle.loyalty_tests()[&ring].of, crew[1]);

    // It gets out though nobody told: the wrong one is accused.
    let unlucky = run_ring(
        &f,
        table(Some(Inquiry { leaks: 100, ..rule })),
        at(&tested[0]) as u32 + 4,
    );
    let accused = of(&unlucky, "accused");
    assert_eq!(
        (
            &accused[0]["person"],
            &accused[0]["proven"],
            &accused[0]["rival"]
        ),
        (&json!(crew[1]), &json!(false), &json!(null))
    );
    assert_eq!(unlucky.world().regard(crew[1], crew[0]).trust, 50);
    assert_eq!(unlucky.world().regard(crew[0], crew[1]).trust, 40);
    assert_eq!(
        unlucky.world().people()[&crew[1]].relations.membership,
        Some(ring)
    );

    // Whoever is sent to get the agent out may be the rival's too.
    let mut trusted = Fixture {
        scenario: f.scenario.clone(),
        market: f.market,
        court: f.court,
    };
    for (from, toward) in [(crew[0], crew[2]), (crew[2], crew[0])] {
        trusted
            .scenario
            .world
            .shift_regard(from, toward, 40, 0)
            .unwrap();
    }
    let rescue = Allegiance {
        report_ticks: 40,
        extract: Some(Extract {
            word: 100,
            trust: 50,
            slips: 0,
            bond: 0,
        }),
        ..table(Some(rule))
    };
    let failed = run_ring(&trusted, rescue, 12);
    let rows = of(&failed, "extraction_failed");
    assert_eq!(rows[0]["by"], json!(crew[2]), "{rows:?}");
    assert!(of(&failed, "extracted").is_empty());

    for wrong in [
        Inquiry { tells: 0, ..rule },
        Inquiry { tells: 101, ..rule },
        Inquiry {
            suspicion: 0,
            ..rule
        },
        Inquiry {
            suspicion: 101,
            ..rule
        },
        Inquiry {
            test_at: 100,
            ..rule
        },
        Inquiry {
            within_ticks: 0,
            ..rule
        },
        Inquiry { leaks: 101, ..rule },
        Inquiry {
            wronged: 101,
            ..rule
        },
        Inquiry {
            doubted: 101,
            ..rule
        },
    ] {
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table(Some(wrong)))), 0).is_err());
    }
}

/// Beside somebody are those of their organization at the same place, the
/// same block in a jail; and whoever holds the office they answer to,
/// wherever that one is.
#[test]
fn beside_somebody_are_those_at_the_same_place_and_whom_they_answer_to() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::Second;
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let mut places: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter_map(|person| person.relations.residence)
        .map(|place| place.0)
        .collect();
    places.sort_unstable();
    places.dedup();
    let (here, there) = (places[0], places[1]);
    let (agent, knower, near, far) = (free[0], free[1], free[2], free[3]);
    // The firm's commander (Person 1) and one member live elsewhere.
    let exposed = |chain: bool| {
        let f = joining(&f, &free[..4], firm.0);
        let mut f = edited(&f, |raw| {
            for (person, place) in [
                (1, there),
                (2, here),
                (agent, here),
                (knower, here),
                (near, here),
                (far, there),
            ] {
                raw["people"][person.to_string()]["relations"]["residence"] = json!(place);
            }
            if chain {
                // The far one holds a seat under the commander's, and the
                // agent one under the far one's.
                let seat = |id: u64, name: &str, person: u64, above: Option<u64>| {
                    let mut row = json!({
                        "id": id, "name": name, "cardinality": 1, "required_skills": [],
                        "titular": [{"person": person, "start": 0, "end": null,
                            "temporary": false, "suspended": false}],
                        "acting": [], "history": [],
                    });
                    if let Some(above) = above {
                        row["answers_to"] = json!(above);
                    }
                    row
                };
                let offices = raw["institutions"]["organizations"]["1"]["offices"]
                    .as_array_mut()
                    .unwrap();
                offices.push(seat(901, "second", far, None));
                offices.push(seat(902, "third", agent, Some(901)));
            }
        });
        let world = &mut f.scenario.world;
        world
            .affiliate(AffiliateInput {
                subject: PersonId(agent),
                organization: ring,
                secret: true,
                loyalty: 80,
            })
            .unwrap();
        world
            .learn_affiliation(PersonId(knower), PersonId(agent), ring)
            .unwrap();
        let table = Allegiance {
            report_ticks: 4,
            distrust: 30,
            ..Allegiance::default()
        };
        let runtime = run_table(&f, vec![], vec![], (vec![], Some(table)), 8).unwrap();
        [1, 2, knower, near, far].map(|person| {
            runtime
                .world()
                .seen_loyalty(PersonId(person), PersonId(agent))
        })
    };
    // With no office they answer to whoever governs: the commander, who is
    // not there, as the one other member who is not there is not.
    assert_eq!(exposed(false), [70, 70, 70, 70, 100]);
    // Their seat answers to the far one's, and not to the commander's.
    assert_eq!(exposed(true), [100, 70, 70, 70, 70]);

    // Inside, a block is a place.
    let f = fixture_of(12);
    let plain = run_for(&f, QUIET, 24, 80);
    let held = debtors(&acts(&plain, "detained"));
    let others: Vec<u64> = held.iter().copied().filter(|id| *id != 3).collect();
    // One in each block is the ring's, and the rest are the firm's.
    let ours = &others[2..];
    let f = enlisting(
        &enlisting(&f, &others[..2], ring.0, firm.0),
        ours,
        firm.0,
        ring.0,
    );
    let mut profile = prosecuting(&f, 24);
    profile.conduct = Some(Conduct {
        inside: Some(Inside {
            gangs: Some(Gangs {
                chance_per_member: 0,
                max_bonus: 0,
                fight_every: None,
                fight: None,
                added_ticks: 0,
                joins: None,
                forms: None,
                second: Some(Second {
                    who: EVERYBODY,
                    at_least: 1,
                    secret: None,
                    open_chance: 100,
                    open_cost: 30,
                    loyalty: 60,
                    recruit: None,
                }),
            }),
            places: Some(Places {
                blocks: 2,
                block_places: 8,
                solitary_places: 1,
                routine: None,
            }),
            ..Inside::default()
        }),
        ..QUIET
    });
    let mut lender = lender(&f, 1_000_000, 0);
    lender.loan = q(12_000);
    lender.recovery = Some(profile.id.clone());
    let runtime = run_table(
        &f,
        vec![lender],
        vec![profile],
        (vec![], Some(Allegiance::default())),
        120,
    )
    .unwrap();
    let rows = acts(&runtime, "joined_gang");
    let block = |person: u64| {
        acts(&runtime, "housed")
            .iter()
            .find(|entry| entry["debtor"] == person)
            .map(|entry| (entry["tick"].as_u64().unwrap(), entry["block"].clone()))
    };
    let (mut same, mut apart) = (0, 0);
    for row in &rows {
        let (person, tick) = (
            row["debtor"].as_u64().unwrap(),
            row["tick"].as_u64().unwrap(),
        );
        if row["second"] != json!(true) || !ours.contains(&person) {
            continue;
        }
        let own = block(person).expect("they are housed").1;
        for fellow in ours.iter().filter(|other| **other != person) {
            let Some((since, theirs)) = block(*fellow) else {
                continue;
            };
            // In the jail when it happened.
            let left = acts(&runtime, "released")
                .iter()
                .find(|entry| entry["debtor"] == *fellow)
                .is_some_and(|entry| entry["tick"].as_u64().unwrap() <= tick);
            if since >= tick || left {
                continue;
            }
            let seen = runtime
                .world()
                .seen_loyalty(PersonId(*fellow), PersonId(person));
            if theirs == own {
                same += 1;
                assert_eq!(seen, 70, "{fellow} is in the block of {person}");
            } else {
                apart += 1;
                assert_eq!(seen, 100, "{fellow} is not in the block of {person}");
            }
        }
        assert_eq!(
            runtime.world().seen_loyalty(PersonId(1), PersonId(person)),
            70,
            "the commander, outside"
        );
    }
    assert!(same > 0 && apart > 0, "{same} {apart} {rows:?}");
}

/// Among people, the one with most standing goes first: whoever feels most
/// for their side, then whoever has been of it longest, the lower id only
/// last. And whoever strikes somebody is where that one is.
#[test]
fn the_one_with_most_standing_goes_first_and_strikes_only_who_is_there() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Beating, Operative, Plant, Punish, Silence};
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let mut places: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter_map(|person| person.relations.residence)
        .map(|place| place.0)
        .collect();
    places.sort_unstable();
    places.dedup();
    let (here, there) = (places[0], places[1]);
    let (agent, knower, second) = (free[0], free[1], free[2]);
    let all = [1, 2, agent, knower, second];
    // `less` is who feels less for the firm; `away` who lives elsewhere.
    let world = |less: &[u64], away: &[u64], knowers: &[u64]| {
        let f = joining(&f, &free[..3], firm.0);
        let mut f = edited(&f, |raw| {
            for person in all {
                let place = if away.contains(&person) { there } else { here };
                raw["people"][person.to_string()]["relations"]["residence"] = json!(place);
            }
        });
        let world = &mut f.scenario.world;
        for person in less {
            world.shift_loyalty(PersonId(*person), None, -40).unwrap();
        }
        world
            .affiliate(AffiliateInput {
                subject: PersonId(agent),
                organization: ring,
                secret: true,
                loyalty: 80,
            })
            .unwrap();
        for knower in knowers {
            world
                .learn_affiliation(PersonId(*knower), PersonId(agent), ring)
                .unwrap();
        }
        f
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let run = |f: &Fixture, table: Allegiance| {
        run_table(f, vec![], vec![], (vec![], Some(table)), 8).unwrap()
    };
    let beating = Allegiance {
        forbidden: vec![(firm, ring)],
        report_ticks: 4,
        expels: true,
        punish: Some(Punish {
            beating: Some(Beating {
                chance: 100,
                hurt: Hurt {
                    severity: 20,
                    heal_ticks: 4,
                },
            }),
            ..Punish::default()
        }),
        terms: vec![(ring, Operative::Drop)],
        ..Allegiance::default()
    };
    // Person 1 and the first who knows feel less for the firm: the other
    // one who knows tells, and Person 2 does the beating.
    let runtime = run(
        &world(&[1, knower], &[], &[knower, second]),
        beating.clone(),
    );
    assert_eq!(said(&runtime, "reported")[0]["by"], second);
    assert_eq!(said(&runtime, "beaten")[0]["by"], 2);
    // Only the one who knows is where they are: that one beats them.
    let runtime = run(
        &world(&[knower], &[1, 2, second], &[knower]),
        beating.clone(),
    );
    assert_eq!(said(&runtime, "beaten")[0]["by"], knower);
    // Nobody is: they are put out, and nobody beats them.
    let runtime = run(&world(&[], &[1, 2, knower, second], &[knower]), beating);
    assert_eq!(said(&runtime, "expelled").len(), 1);
    assert!(said(&runtime, "beaten").is_empty());

    // Who knows is killed before they tell only where the agent is.
    let silencing = Allegiance {
        report_ticks: 4,
        silence: Some(Silence {
            who: EVERYBODY,
            chance: 100,
        }),
        ..Allegiance::default()
    };
    let near = run(&world(&[], &[], &[knower]), silencing.clone());
    assert_eq!(said(&near, "silenced")[0]["victim"], knower);
    let far = run(&world(&[], &[knower], &[knower]), silencing);
    assert!(said(&far, "silenced").is_empty());
    assert_eq!(said(&far, "reported").len(), 1);

    // With no office the one with most standing leads, and sends the next.
    let gang = &free[3..6];
    let f = enlisting(&fixture_of(12), gang, ring.0, firm.0);
    let mut f = edited(&f, |raw| {
        raw["institutions"]["organizations"][ring.0.to_string()]["offices"] = json!([]);
    });
    // Person 3 is the ring's from the start.
    for person in [3, gang[0]] {
        f.scenario
            .world
            .shift_loyalty(PersonId(person), None, -40)
            .unwrap();
    }
    let runtime = run(
        &f,
        Allegiance {
            plant: Some(Plant {
                who: EVERYBODY,
                loyal_at_least: 50,
                cover: 60,
                once: false,
            }),
            ..Allegiance::default()
        },
    );
    let sent = said(&runtime, "planted");
    let row = sent
        .iter()
        .find(|row| row["main"] == ring.0)
        .unwrap_or_else(|| panic!("the ring sends nobody: {sent:?}"));
    assert_eq!(
        (&row["by"], &row["person"]),
        (&json!(gang[1]), &json!(gang[2]))
    );
}

/// Two who are secretly of the same organization know it of each other
/// only where one brought the other in, or where one tried to; and neither
/// tells of the other.
#[test]
fn secret_members_know_only_whoever_brought_them_in() {
    use fde_core::world::AffiliateInput;
    use fde_runtime::{Enlist, Plant, Takeover};
    use inside::*;
    use yard::*;
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let f = fixture_of(12);
    let free: Vec<u64> = f
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let f = joining(&f, &free[..3], firm.0);
    let (agent, weak, other) = (free[0], free[1], free[2]);
    let secretly = |people: &[u64]| {
        let mut f = edited(&f, |_| {});
        let world = &mut f.scenario.world;
        for person in people {
            world
                .affiliate(AffiliateInput {
                    subject: PersonId(*person),
                    organization: ring,
                    secret: true,
                    loyalty: 90,
                })
                .unwrap();
        }
        world.shift_loyalty(PersonId(agent), None, -60).unwrap();
        world.shift_loyalty(PersonId(weak), None, -70).unwrap();
        f
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let table = Allegiance {
        report_ticks: 4,
        takeover: Some(Takeover {
            recruit: Some(Enlist {
                who: EVERYBODY,
                below: 50,
                accepts: EVERYBODY,
                loyalty: 60,
            }),
            ..Takeover::default()
        }),
        ..Allegiance::default()
    };
    let run = |f: &Fixture, table: &Allegiance| {
        run_table(f, vec![], vec![], (vec![], Some(table.clone())), 24).unwrap()
    };
    let knows = |runtime: &Runtime, observer: u64, subject: u64| {
        runtime
            .world()
            .knows_affiliation(PersonId(observer), PersonId(subject), ring)
    };
    // Brought in, they know of each other; neither tells, ever.
    let runtime = run(&secretly(&[agent]), &table);
    assert_eq!(said(&runtime, "recruited").len(), 1);
    assert!(knows(&runtime, agent, weak) && knows(&runtime, weak, agent));
    assert!(!knows(&runtime, other, agent) && !knows(&runtime, other, weak));
    assert!(said(&runtime, "reported").is_empty());
    // Both of it already and neither knowing: one tries the other, and they
    // find each other out, once.
    let runtime = run(&secretly(&[agent, weak]), &table);
    let rows = said(&runtime, "recognized");
    assert_eq!(rows.len(), 1, "{rows:?}");
    let pair = [&rows[0]["person"], &rows[0]["by"]].map(|id| id.as_u64().unwrap());
    assert!(pair.contains(&agent) && pair.contains(&weak), "{pair:?}");
    assert_eq!(
        (&rows[0]["organization"], &rows[0]["main"]),
        (&json!(2), &json!(1))
    );
    assert!(said(&runtime, "recruited").is_empty());
    assert!(knows(&runtime, agent, weak) && knows(&runtime, weak, agent));
    assert!(said(&runtime, "reported").is_empty());
    // Whom nobody brought in nobody knows of.
    let runtime = run(
        &secretly(&[agent, weak]),
        &Allegiance {
            report_ticks: 4,
            ..Allegiance::default()
        },
    );
    assert!(!knows(&runtime, agent, weak) && !knows(&runtime, weak, agent));

    // Whoever sends somebody in knows whose they are; those there do not.
    let gang = &free[3..6];
    let f = enlisting(&fixture_of(12), gang, ring.0, firm.0);
    let runtime = run(
        &f,
        &Allegiance {
            report_ticks: 4,
            plant: Some(Plant {
                who: EVERYBODY,
                loyal_at_least: 50,
                cover: 60,
                once: false,
            }),
            ..Allegiance::default()
        },
    );
    let sent = said(&runtime, "planted");
    let row = sent
        .iter()
        .find(|row| row["main"] == ring.0)
        .unwrap_or_else(|| panic!("the ring sends nobody: {sent:?}"));
    let (by, agent) = (row["by"].as_u64().unwrap(), row["person"].as_u64().unwrap());
    assert!(knows(&runtime, by, agent));
    assert!(!knows(&runtime, 1, agent) && !knows(&runtime, 2, agent));
}

/// The order of the rules about loyalty, and who goes first in them, is a
/// version of the pipeline: a save made under another is not continued.
#[test]
fn a_world_that_declares_allegiance_runs_under_its_own_pipeline_version() {
    use fde_runtime::Allegiance;
    let f = fixture_of(12);
    let of = |table: Option<Allegiance>| {
        run_table(&f, vec![], vec![], (vec![], table), 4)
            .unwrap()
            .pipeline_version()
    };
    assert_eq!(of(None), 2);
    assert_eq!(of(Some(Allegiance::default())), 3);
    let runtime = run_table(&f, vec![], vec![], (vec![], Some(Allegiance::default())), 4).unwrap();
    let mut save: serde_json::Value = serde_json::from_str(&runtime.save_json().unwrap()).unwrap();
    assert!(Runtime::load_json(&save.to_string()).is_ok());
    save["canonical"]["pipeline_version"] = json!(2);
    assert_eq!(
        Runtime::load_json(&save.to_string()).err(),
        Some(RuntimeError::InvalidSnapshot)
    );
}

/// What a member is taken to be mends: a declared step for each stretch in
/// which nothing new shows, until nothing is held against them.
#[test]
fn what_is_held_against_a_member_fades_while_nothing_new_shows() {
    use fde_runtime::{Allegiance, Recovers};
    let firm = OrganizationId(1);
    let base = fixture_of(12);
    let free: Vec<u64> = base
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let mut f = yard::joining(&base, &free[..4], firm.0);
    let (observer, subject) = (PersonId(free[2]), PersonId(free[3]));
    f.scenario
        .world
        .shift_seen_loyalty(observer, subject, -25)
        .unwrap();
    let run = |recovers: Option<Recovers>, ticks: u32| {
        let table = Allegiance {
            recovers,
            ..Allegiance::default()
        };
        let runtime = run_table(&f, vec![], vec![], (vec![], Some(table)), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let seen = |runtime: &Runtime| runtime.world().seen_loyalty(observer, subject);
    let rule = Recovers {
        every: 8,
        by: 10,
        cleared: false,
    };
    // Nothing declared: it stays as it is, and nothing is kept of when.
    let still = run(None, 40);
    assert_eq!(seen(&still), 75);
    assert!(still.doubts().is_empty());
    // First counted on the regime's first turn, at 4: up at 12, 20 and 28,
    // the last time by what is left.
    for (ticks, value) in [(11, 75), (12, 85), (19, 85), (20, 95), (28, 100)] {
        assert_eq!(seen(&run(Some(rule), ticks)), value, "{ticks}");
    }
    let halfway = run(Some(rule), 20);
    assert_eq!(halfway.doubts()[&subject][&observer].get(), 20);
    let mended = run(Some(rule), 40);
    assert!(mended.doubts().is_empty());
    let rows: Vec<serde_json::Value> = mended
        .events()
        .iter()
        .filter(|event| event.kind == "regime_allegiance")
        .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
        .collect();
    assert_eq!(
        rows,
        [(12, 85), (20, 95), (28, 100)]
            .map(|(tick, _)| json!({
                "act": "suspicion_faded", "tick": tick, "person": subject,
                "organization": firm, "people": [observer], "by": 10,
            }))
            .to_vec()
    );
    // A rule that does nothing is refused.
    for wrong in [Recovers { every: 0, ..rule }, Recovers { by: 0, ..rule }] {
        let table = Allegiance {
            recovers: Some(wrong),
            ..Allegiance::default()
        };
        assert!(run_table(&f, vec![], vec![], (vec![], Some(table)), 0).is_err());
    }
}

/// Found innocent, somebody is trusted again at once by those who know of
/// the finding: whoever is beside them and whoever sits in the court. The
/// rest hold against them what they held.
#[test]
fn a_court_that_finds_somebody_innocent_clears_them_with_those_who_know() {
    use fde_runtime::{Allegiance, Recovers};
    let base = fixture();
    // Everybody takes everybody else for half loyal.
    let mut f = fixture();
    let everybody: Vec<PersonId> = base.scenario.world.people().keys().copied().collect();
    for observer in &everybody {
        for subject in everybody.iter().filter(|subject| *subject != observer) {
            f.scenario
                .world
                .shift_seen_loyalty(*observer, *subject, -50)
                .unwrap();
        }
    }
    let run = |cleared: bool| {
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
        let table = Allegiance {
            recovers: Some(Recovers {
                every: 1_000,
                by: 1,
                cleared,
            }),
            ..Allegiance::default()
        };
        run_table(&f, vec![shark], vec![profile], (vec![], Some(table)), 40).unwrap()
    };
    let runtime = run(true);
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    let acts = prosecuted(&runtime);
    let of = |act: &str| -> Vec<serde_json::Value> {
        acts.iter()
            .filter(|row| row["act"] == act)
            .cloned()
            .collect()
    };
    let (acquitted, cleared) = (of("acquitted"), of("trusted_again"));
    assert!(!acquitted.is_empty(), "{acts:?}");
    assert!(!cleared.is_empty(), "{acts:?}");
    let world = runtime.world();
    let court = world
        .justice()
        .cases
        .values()
        .find(|case| case.outcome == Some(Finding::Innocent))
        .unwrap()
        .jurisdiction
        .clone();
    let issuer = prosecuting(&f, 6).issuer;
    assert_eq!(court, prosecuting(&f, 6).jurisdiction);
    let main = |person: &PersonId| world.people()[person].relations.membership;
    let mut knew = std::collections::BTreeSet::new();
    for row in &cleared {
        assert!(acquitted.iter().any(|found| found["case"] == row["case"]));
        let subject = PersonId(row["debtor"].as_u64().unwrap());
        for observer in row["people"].as_array().unwrap() {
            let observer = PersonId(observer.as_u64().unwrap());
            assert!(
                main(&observer) == Some(issuer)
                    || (main(&observer).is_some() && main(&observer) == main(&subject)),
                "{row}"
            );
            assert_eq!(world.seen_loyalty(observer, subject), 100);
            knew.insert((observer, subject));
        }
    }
    let mut others = 0;
    for observer in &everybody {
        for subject in everybody.iter().filter(|subject| *subject != observer) {
            if !knew.contains(&(*observer, *subject)) {
                assert_eq!(world.seen_loyalty(*observer, *subject), 50);
                others += 1;
            }
        }
    }
    assert!(others > 0);
    // Not declared, a finding changes nobody's view.
    let unmoved = run(false);
    assert!(
        prosecuted(&unmoved)
            .iter()
            .all(|row| row["act"] != "trusted_again")
    );
    assert_eq!(unmoved.world().seen_loyalty(everybody[0], everybody[1]), 50);
}

/// An organization goes by its own numbers, or else by its kind's, or else
/// by the world's; each of the rules is looked up by itself.
#[test]
fn an_organization_goes_by_its_own_numbers_then_its_kinds_then_the_worlds() {
    use fde_runtime::{Allegiance, Allowed, Away, Kinds, Moves, Takeover, Thresholds};
    let base = fixture_of(12);
    // Two with somebody in an office of theirs to hear from.
    let (firm, court) = (OrganizationId(1), court_of(&base));
    let free: Vec<u64> = base
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    // Two more of each, none of whom hears from their own.
    let f = yard::joining(
        &yard::joining(&base, &free[..2], firm.0),
        &free[2..4],
        court.0,
    );
    let away = |by: u8| Moves {
        away: Some(Away {
            after_ticks: 4,
            by,
            same_place: false,
            paid: false,
            visit: false,
            delivery: false,
        }),
        ..Moves::default()
    };
    let numbers = |by: u8| Thresholds {
        moves: Some(away(by)),
        ..Thresholds::default()
    };
    let nothing = Thresholds {
        takeover: Some(Takeover::default()),
        ..Thresholds::default()
    };
    // What each of the two kinds and each of the two declares for itself.
    let felt = |kinds: Option<(Thresholds, Thresholds)>, own: Vec<(OrganizationId, Thresholds)>| {
        let table = Allegiance {
            moves: Some(away(5)),
            kinds: kinds.map(|(crime, others)| Kinds {
                crime: vec![court],
                of_crime: Allowed {
                    numbers: Some(crime),
                    ..Allowed::default()
                },
                of_others: Allowed {
                    numbers: Some(others),
                    ..Allowed::default()
                },
            }),
            own,
            ..Allegiance::default()
        };
        let runtime = run_table(&f, vec![], vec![], (vec![], Some(table)), 12).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        [free[0], free[2]].map(|person| runtime.world().loyalty(PersonId(person), None))
    };
    // On three turns: at 4, 8 and 12.
    let world = felt(None, vec![]);
    assert_eq!(world, [85, 85]);
    assert_eq!(felt(Some((numbers(9), numbers(1))), vec![]), [97, 73]);
    let kinds = || Some((numbers(9), numbers(1)));
    assert_eq!(felt(kinds(), vec![(court, numbers(2))]), [97, 94]);
    assert_eq!(
        felt(None, vec![(firm, numbers(3)), (court, numbers(2))]),
        [91, 94]
    );
    // One that says nothing of this rule goes on up.
    assert_eq!(felt(kinds(), vec![(court, nothing.clone())]), [97, 73]);
    assert_eq!(felt(None, vec![(court, nothing.clone())]), world);
    // Nothing in it: the rule is off there.
    let off = Thresholds {
        moves: Some(Moves::default()),
        ..Thresholds::default()
    };
    assert_eq!(felt(kinds(), vec![(court, off)]), [97, 100]);
    // Out of bounds, empty, twice, out of order or of nobody: refused.
    let refused = |table: Allegiance| {
        assert!(matches!(
            run_table(&f, vec![], vec![], (vec![], Some(table)), 0),
            Err(RuntimeError::InvalidConfig)
        ));
    };
    let own = |own| Allegiance {
        own,
        ..Allegiance::default()
    };
    let wrong = Thresholds {
        moves: Some(Moves {
            unpaid: 101,
            ..Moves::default()
        }),
        ..Thresholds::default()
    };
    refused(own(vec![(firm, wrong.clone())]));
    refused(own(vec![(firm, Thresholds::default())]));
    refused(own(vec![(firm, numbers(1)), (firm, numbers(1))]));
    refused(own(vec![(court, numbers(1)), (firm, numbers(1))]));
    refused(own(vec![(OrganizationId(9_999), numbers(1))]));
    for numbers in [wrong, Thresholds::default()] {
        refused(Allegiance {
            kinds: Some(Kinds {
                of_crime: Allowed {
                    numbers: Some(numbers),
                    ..Allowed::default()
                },
                ..Kinds::default()
            }),
            ..Allegiance::default()
        });
    }
}

/// What the world bars about one person, told and counted.
fn barred_of(runtime: &Runtime, person: PersonId) -> Vec<(fde_runtime::Bar, String)> {
    let told: Vec<serde_json::Value> = runtime
        .events()
        .iter()
        .filter(|event| event.kind == "regime_allegiance")
        .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
        .filter(|row| row["act"] == "barred")
        .collect();
    let kept: usize = runtime.bars().values().map(Vec::len).sum();
    // Told once each, the first time.
    assert_eq!(told.len(), kept, "{told:?}");
    let rows = runtime.bars().get(&person).cloned().unwrap_or_default();
    for row in &rows {
        assert!(row.times >= 1 && row.since <= row.last);
        assert!(told.iter().any(|entry| entry["person"] == person.0
            && entry["what"] == json!(row.what)
            && entry["why"] == row.why
            && entry["tick"] == json!(row.since)));
    }
    rows.into_iter().map(|row| (row.what, row.why)).collect()
}

/// Whatever a creditor or a court does to somebody by force is not done to
/// one the host protects from it: it is on record as barred, the debt and
/// the order stand, and the rest are treated as before.
#[test]
fn what_is_done_over_a_debt_is_barred_about_a_protected_person() {
    use fde_core::world::Household;
    use fde_runtime::{Allegiance, Bar, Protected};
    let (mut f, police) = policed(&fixture());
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
    let lawful = |kind: RecoveryKind| {
        let mut profile = civil(&f);
        profile.executor = police;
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
                kind,
            },
        ];
        profile
    };
    let private = |kind: RecoveryKind| {
        let mut profile = lawful(kind);
        let market = f.scenario.world.economy().accounts[&f.market].owner;
        let AccountOwner::Organization(market) = market else {
            panic!("the market is an organization's");
        };
        (profile.issuer, profile.executor) = (market, market);
        profile.private = true;
        profile.collector = Some(steward(&f));
        profile
    };
    let go = |profile: &RecoveryProfile, protected: Vec<Protected>| {
        let table = Allegiance {
            protected,
            ..Allegiance::default()
        };
        let runtime = run_table(
            &f,
            vec![shark.clone()],
            vec![profile.clone()],
            (vec![], Some(table)),
            // A trial takes longer than the rest.
            match profile.steps[1].kind {
                RecoveryKind::Prosecute { .. } => 48,
                _ => 24,
            },
        )
        .unwrap_or_else(|error| panic!("{error:?}: {profile:?}"));
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    // Whom it was done to, by the list that tells it.
    let done = |runtime: &Runtime, list: &str| -> Vec<u64> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_recovery")
            .flat_map(|event| event.inputs[list].as_array().cloned().unwrap_or_default())
            .filter(|row| list != "prosecuted" || row["act"] == "detained")
            .filter_map(|row| {
                row["hostage"]
                    .as_u64()
                    .or_else(|| row["kin"].as_u64())
                    .or_else(|| row["debtor"].as_u64())
            })
            .collect()
    };
    for (profile, list, what, why) in [
        (
            lawful(RecoveryKind::Prosecute { term_ticks: 6 }),
            "prosecuted",
            Bar::Arrest,
            "custody",
        ),
        (
            lawful(RecoveryKind::Kill),
            "killed",
            Bar::Kill,
            "death_order",
        ),
        (
            lawful(RecoveryKind::Exile),
            "exiled",
            Bar::Affiliation,
            "exile",
        ),
        (
            lawful(RecoveryKind::Servitude {
                employer: f.market,
                term_ticks: 8,
                protected: q(500),
            }),
            "sentenced",
            Bar::Arrest,
            "servitude",
        ),
        (private(RecoveryKind::Slay), "slain", Bar::Kill, "slay"),
        (
            private(RecoveryKind::Injure {
                severity: 20,
                heal_ticks: 4,
            }),
            "injured",
            Bar::Hurt,
            "injure",
        ),
        (
            private(RecoveryKind::Bond { employer: f.court }),
            "bonded",
            Bar::Arrest,
            "bond",
        ),
        (
            private(RecoveryKind::Hostage),
            "abducted",
            Bar::Arrest,
            "abduct",
        ),
    ] {
        let open = go(&profile, vec![]);
        let suffered = done(&open, list);
        assert!(!suffered.is_empty(), "{list}: it is done to nobody");
        assert!(open.bars().is_empty());
        let person = PersonId(suffered[0]);
        let protect = |barred: Vec<Bar>| go(&profile, vec![Protected { person, barred }]);
        let runtime = protect(vec![what]);
        assert!(
            !done(&runtime, list).contains(&person.0),
            "{list}: done to {person:?} all the same"
        );
        assert_eq!(
            barred_of(&runtime, person),
            [(what, why.to_string())],
            "{list}"
        );
        let row = &runtime.world().people()[&person];
        assert_eq!(row.life, LifeState::Alive, "{list}");
        assert!(
            !matches!(row.legal_status, LegalStatus::Detained { .. }),
            "{list}"
        );
        // Protected from something else, it is done.
        if what == Bar::Kill {
            let same = protect(vec![Bar::Office]);
            assert_eq!(done(&same, list), suffered, "{list}");
            assert!(same.bars().is_empty());
        }
    }
    // Nobody twice, out of order, unknown or protected from nothing.
    let refused = |protected: Vec<Protected>| {
        let table = Allegiance {
            protected,
            ..Allegiance::default()
        };
        assert!(matches!(
            run_table(&f, vec![], vec![], (vec![], Some(table)), 0),
            Err(RuntimeError::InvalidConfig)
        ));
    };
    let row = |person: u64, barred: &[Bar]| Protected {
        person: PersonId(person),
        barred: barred.to_vec(),
    };
    refused(vec![row(3, &[])]);
    refused(vec![row(9_999, &[Bar::Kill])]);
    refused(vec![row(3, &[Bar::Kill, Bar::Kill])]);
    refused(vec![row(3, &[Bar::Kill, Bar::Arrest])]);
    refused(vec![row(3, &[Bar::Kill]), row(3, &[Bar::Hurt])]);
    refused(vec![row(5, &[Bar::Kill]), row(3, &[Bar::Kill])]);
}

/// The same between people of several organizations: one who may not be
/// put out, beaten, hunted, sent, won over, led away or deposed is not.
#[test]
fn what_is_done_over_loyalty_is_barred_about_a_protected_person() {
    use fde_core::people::LifeState;
    use fde_core::world::AffiliateInput;
    use fde_runtime::{
        Allegiance, Bar, Beating, Breakaway, Coup, Enlist, Hurt, Marked, Plant, Protected, Punish,
        Takeover,
    };
    let everybody = LeaderGate {
        leader_trait: LeaderTrait::Discipline,
        at_least: None,
        at_most: Some(100),
    };
    let (firm, ring) = (OrganizationId(1), OrganizationId(2));
    let base = fixture_of(12);
    let free: Vec<u64> = base
        .scenario
        .world
        .people()
        .values()
        .filter(|person| person.relations.membership.is_none())
        .map(|person| person.id.0)
        .collect();
    let f = yard::joining(&base, &free[..4], firm.0);
    // The first so many are the ring's in secret, and feel little for the
    // firm.
    let with = |agents: usize| {
        let mut fixture = Fixture {
            scenario: f.scenario.clone(),
            market: f.market,
            court: f.court,
        };
        let world = &mut fixture.scenario.world;
        for agent in &free[..agents] {
            world
                .affiliate(AffiliateInput {
                    subject: PersonId(*agent),
                    organization: ring,
                    secret: true,
                    loyalty: 90,
                })
                .unwrap();
            world.shift_loyalty(PersonId(*agent), None, -60).unwrap();
        }
        fixture
    };
    let run = |f: &Fixture, table: &Allegiance, protected: &[(u64, &[Bar])], ticks: u32| {
        let table = Allegiance {
            protected: protected
                .iter()
                .map(|(person, barred)| Protected {
                    person: PersonId(*person),
                    barred: barred.to_vec(),
                })
                .collect(),
            ..table.clone()
        };
        let runtime = run_table(f, vec![], vec![], (vec![], Some(table)), ticks).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime
    };
    let said = |runtime: &Runtime, act: &str| -> Vec<serde_json::Value> {
        runtime
            .events()
            .iter()
            .filter(|event| event.kind == "regime_allegiance")
            .flat_map(|event| event.inputs["acts"].as_array().cloned().unwrap_or_default())
            .filter(|entry| entry["act"] == act)
            .collect()
    };
    let main = |runtime: &Runtime, person: u64| {
        runtime.world().people()[&PersonId(person)]
            .relations
            .membership
    };
    let alive = |runtime: &Runtime, person: u64| {
        runtime.world().people()[&PersonId(person)].life == LifeState::Alive
    };

    // An agent found out: expelled, beaten and hunted down.
    let agent = free[0];
    let mut found = with(1);
    found
        .scenario
        .world
        .learn_affiliation(PersonId(free[1]), PersonId(agent), ring)
        .unwrap();
    let hunted = Allegiance {
        forbidden: vec![(firm, ring)],
        report_ticks: 4,
        expels: true,
        punish: Some(Punish {
            beating: Some(Beating {
                chance: 100,
                hurt: Hurt {
                    severity: 20,
                    heal_ticks: 4,
                },
            }),
            marked: Some(Marked {
                who: everybody,
                chance: 100,
            }),
            ..Punish::default()
        }),
        ..Allegiance::default()
    };
    let open = run(&found, &hunted, &[], 24);
    assert!(!alive(&open, agent));
    assert_eq!(said(&open, "beaten").len(), 1);
    // May not be put out: nothing that follows from it does.
    let kept = run(&found, &hunted, &[(agent, &[Bar::Affiliation])], 24);
    assert_eq!(main(&kept, agent), Some(firm));
    assert!(alive(&kept, agent) && said(&kept, "expelled").is_empty());
    assert_eq!(
        barred_of(&kept, PersonId(agent)),
        [(Bar::Affiliation, "regime:allegiance:expelled".to_string())]
    );
    // Tried again each period, told once.
    assert!(kept.bars()[&PersonId(agent)][0].times > 1);
    // Put out, but neither beaten nor killed.
    let spared = run(&found, &hunted, &[(agent, &[Bar::Kill, Bar::Hurt])], 24);
    assert!(alive(&spared, agent));
    assert_eq!(said(&spared, "expelled").len(), 1);
    assert!(said(&spared, "beaten").is_empty() && said(&spared, "mark_killed").is_empty());
    assert_eq!(
        barred_of(&spared, PersonId(agent)),
        [
            (Bar::Hurt, "regime:allegiance:beaten".to_string()),
            (Bar::Kill, "regime:allegiance:mark".to_string()),
        ]
    );
    assert!(spared.bars()[&PersonId(agent)][0].by.is_some());

    // A coup that wins leaves whoever may not be deposed where they sit.
    let coup = Allegiance {
        takeover: Some(Takeover {
            coup: Some(Coup {
                who: everybody,
                at_least: 2,
                support: 30,
                tried: None,
                tries_deposed: None,
                amnesty: true,
            }),
            ..Takeover::default()
        }),
        ..Allegiance::default()
    };
    let plotting = with(2);
    let open = run(&plotting, &coup, &[], 8);
    let deposed = said(&open, "coup_succeeded")[0]["deposed"].clone();
    let holder = deposed[0].as_u64().unwrap();
    let kept = run(&plotting, &coup, &[(holder, &[Bar::Office])], 8);
    let won = said(&kept, "coup_succeeded");
    assert!(
        !won[0]["deposed"]
            .as_array()
            .unwrap()
            .contains(&json!(holder))
    );
    assert_eq!(
        kept.world().institutions().organizations[&firm].offices[0]
            .titular
            .iter()
            .filter(|seat| seat.end.is_none())
            .map(|seat| seat.person.0)
            .filter(|person| *person == holder)
            .count(),
        1
    );
    assert_eq!(
        barred_of(&kept, PersonId(holder)),
        [(Bar::Office, "regime:allegiance:coup".to_string())]
    );

    // One who may not be won over or sent is passed over for the next.
    let mut wooed = with(1);
    for person in &free[1..4] {
        wooed
            .scenario
            .world
            .shift_loyalty(PersonId(*person), None, -80)
            .unwrap();
    }
    let recruits = Allegiance {
        takeover: Some(Takeover {
            recruit: Some(Enlist {
                who: everybody,
                below: 30,
                accepts: everybody,
                loyalty: 50,
            }),
            ..Takeover::default()
        }),
        ..Allegiance::default()
    };
    let open = run(&wooed, &recruits, &[], 4);
    let first = said(&open, "recruited")[0]["person"].as_u64().unwrap();
    let passed = run(&wooed, &recruits, &[(first, &[Bar::Affiliation])], 4);
    let rows = said(&passed, "recruited");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_ne!(rows[0]["person"], first);
    assert!(passed.world().affiliation(PersonId(first), ring).is_none());
    assert_eq!(
        barred_of(&passed, PersonId(first)),
        [(Bar::Affiliation, "regime:allegiance:recruit".to_string())]
    );
    let mut enemies = yard::joining(&base, &free[..4], firm.0);
    enemies
        .scenario
        .world
        .shift_hostility(firm, ring, 60)
        .unwrap();
    let sends = Allegiance {
        plant: Some(Plant {
            who: everybody,
            loyal_at_least: 50,
            cover: 60,
            once: false,
        }),
        ..Allegiance::default()
    };
    let open = run(&enemies, &sends, &[], 4);
    let sent = |runtime: &Runtime| {
        said(runtime, "planted")
            .into_iter()
            .find(|row| row["main"] == firm.0)
            .map(|row| row["person"].as_u64().unwrap())
            .unwrap()
    };
    let first = sent(&open);
    let passed = run(&enemies, &sends, &[(first, &[Bar::Affiliation])], 4);
    assert_ne!(sent(&passed), first);
    assert_eq!(main(&passed, first), Some(firm));

    // Those who break away go without whoever may not.
    let mut leaving = with(0);
    for person in &free[..4] {
        leaving
            .scenario
            .world
            .shift_loyalty(PersonId(*person), None, -90)
            .unwrap();
    }
    leaving
        .scenario
        .world
        .shift_hostility(ring, firm, 60)
        .unwrap();
    let breaks = Allegiance {
        breakaway: Some(Breakaway {
            at_least: 2,
            low: Some(20),
            away: None,
            grievance: false,
            suspected: None,
            purged: None,
            figure: None,
            rival: 0,
            founds: false,
            defects: Some(10),
            inner: None,
            remerge: None,
        }),
        ..Allegiance::default()
    };
    let open = run(&leaving, &breaks, &[], 4);
    let rows = said(&open, "defected_together");
    let group = rows
        .iter()
        .find(|row| row["people"].as_array().unwrap().len() >= 3)
        .unwrap_or_else(|| panic!("no group of three leaves: {rows:?}"));
    let first = group["people"][0].as_u64().unwrap();
    let without = run(&leaving, &breaks, &[(first, &[Bar::Affiliation])], 4);
    let rows = said(&without, "defected_together");
    assert!(!rows.is_empty());
    for row in &rows {
        assert!(!row["people"].as_array().unwrap().contains(&json!(first)));
        assert!(row["causes"].get(first.to_string()).is_none());
        assert_ne!(row["leader"], first);
    }
    assert_eq!(main(&without, first), Some(firm));
    assert_eq!(
        barred_of(&without, PersonId(first)),
        [(Bar::Affiliation, "regime:allegiance:broke_away".to_string())]
    );
}
