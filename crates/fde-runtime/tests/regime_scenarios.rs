//! Slice 16: the regional scenario under two regime tables. The kinds differ
//! from `daily_life_regional` only in the declared table (and, for the
//! resolute one, a declared issuer beside the market).
use fde_core::economy::AccountOwner;
use fde_runtime::{LaboratoryKind, LaboratoryOptions, Measure, Runtime, Scenario};
use fde_types::{OrganizationId, PersonId, ResourceId};

const CREDITS: ResourceId = ResourceId(1);
const COURT: OrganizationId = OrganizationId(3);

fn build(kind: LaboratoryKind, population: usize) -> Scenario {
    Scenario::laboratory_of_kind(kind, 1517, LaboratoryOptions { population }, None).unwrap()
}

fn names(measures: &[Measure]) -> Vec<&'static str> {
    measures
        .iter()
        .map(|measure| match measure {
            Measure::Rescue { .. } => "rescue",
            Measure::DeferWages { .. } => "defer_wages",
        })
        .collect()
}

#[test]
fn both_kinds_keep_the_regional_economy_and_add_only_a_table() {
    let base = build(LaboratoryKind::DailyLifeRegional, 8);
    assert!(base.config.regime.is_none());
    for kind in [
        LaboratoryKind::DailyLifeRegionalFlexible,
        LaboratoryKind::DailyLifeRegionalResolute,
    ] {
        let scenario = build(kind, 8);
        assert_eq!(scenario.config.prices, base.config.prices, "{kind:?}");
        assert_eq!(scenario.config.planner, base.config.planner, "{kind:?}");
        assert_eq!(scenario.config.production, base.config.production);
        let regime = scenario.config.regime.as_ref().unwrap();
        let prices = base.config.prices.as_ref().unwrap();
        // One employer per market, paying from the market's own account.
        assert_eq!(
            regime
                .employers
                .iter()
                .map(|e| (e.id.clone(), e.account))
                .collect::<Vec<_>>(),
            prices
                .markets
                .iter()
                .map(|m| (m.id.clone(), m.stock))
                .collect::<Vec<_>>()
        );
        // The same people hold the same credits in both worlds.
        let credits = |s: &Scenario| -> i64 {
            s.world
                .economy()
                .accounts
                .values()
                .filter_map(|a| a.balances.get(&CREDITS))
                .map(|b| b.available.scaled())
                .sum()
        };
        assert_eq!(credits(&scenario), credits(&base));
        Runtime::new(scenario).unwrap();
    }
}

#[test]
fn the_flexible_table_only_defers_and_needs_no_issuer() {
    let scenario = build(LaboratoryKind::DailyLifeRegionalFlexible, 8);
    assert_eq!(scenario.world.issuer(CREDITS), None);
    for employer in &scenario.config.regime.as_ref().unwrap().employers {
        assert_eq!(names(&employer.measures), ["defer_wages"]);
        assert_eq!(employer.leader, None);
    }
}

#[test]
fn the_resolute_table_rescues_the_market_through_a_court_issuer() {
    let scenario = build(LaboratoryKind::DailyLifeRegionalResolute, 8);
    let issuer = scenario.world.issuer(CREDITS).expect("a declared issuer");
    let account = &scenario.world.economy().accounts[&issuer];
    assert_eq!(account.owner, AccountOwner::Organization(COURT));
    assert!(account.balances.values().all(|b| b.available.scaled() == 0));
    let regime = scenario.config.regime.as_ref().unwrap();
    for employer in &regime.employers {
        if employer.id == "market" {
            assert_eq!(names(&employer.measures), ["rescue", "defer_wages"]);
            assert_eq!(employer.leader, Some(PersonId(4)), "the judge");
            let Measure::Rescue {
                issuer: named,
                leader_gate,
                max_per_period,
                max_total,
                ..
            } = &employer.measures[0]
            else {
                unreachable!()
            };
            assert_eq!(*named, issuer);
            assert!(leader_gate.is_some());
            assert!(max_total > max_per_period);
        } else {
            assert_eq!(names(&employer.measures), ["defer_wages"]);
        }
    }
}

#[test]
fn a_resize_regenerates_the_table_and_a_run_replays() {
    for kind in [
        LaboratoryKind::DailyLifeRegionalFlexible,
        LaboratoryKind::DailyLifeRegionalResolute,
    ] {
        let mut runtime = Runtime::new(build(kind, 8)).unwrap();
        runtime.step_n(12).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
        runtime.reset_laboratory(1517, 12).unwrap();
        let resized = runtime.scenario();
        assert_eq!(resized.laboratory_kind, kind);
        // The table follows the accounts of the new population.
        let regime = resized.config.regime.as_ref().unwrap();
        let prices = resized.config.prices.as_ref().unwrap();
        assert!(
            regime
                .employers
                .iter()
                .map(|e| (&e.id, e.account))
                .eq(prices.markets.iter().map(|m| (&m.id, m.stock))),
            "{kind:?}"
        );
        let payroll: i64 = regime
            .employers
            .iter()
            .map(|e| e.payroll_per_period.scaled())
            .sum();
        assert_eq!(payroll, 12 * 500, "half a credit per resident");
        runtime.step_n(4).unwrap();
    }
}

/// Part C: the circulation kinds are the regime kinds plus a declared wealth
/// rule in the decision weights, and nothing else.
#[test]
fn the_circulation_kinds_add_only_a_wealth_rule() {
    for (kind, base) in [
        (
            LaboratoryKind::DailyLifeCirculationFlexible,
            LaboratoryKind::DailyLifeRegionalFlexible,
        ),
        (
            LaboratoryKind::DailyLifeCirculationResolute,
            LaboratoryKind::DailyLifeRegionalResolute,
        ),
    ] {
        let (scenario, base) = (build(kind, 8), build(base, 8));
        assert_eq!(scenario.config, base.config, "{kind:?}");
        assert_eq!(scenario.world.economy(), base.world.economy());
        assert_eq!(base.world.decision_config().weights.wealth, None);
        let rule = scenario
            .world
            .decision_config()
            .weights
            .wealth
            .expect("a declared wealth rule");
        assert_eq!(rule.resource, CREDITS);
        // Comfortable is twice the ten credits a person opens with.
        assert_eq!(rule.comfortable.scaled(), 20_000);
        assert_eq!(rule.earning_relief_percent, 100);
        assert_eq!(rule.cost_relief_percent, 50);
        let mut runtime = Runtime::new(scenario).unwrap();
        runtime.step_n(8).unwrap();
        let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
        assert_eq!(loaded.state_hash().unwrap(), runtime.state_hash().unwrap());
    }
}
