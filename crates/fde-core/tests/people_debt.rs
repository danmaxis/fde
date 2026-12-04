//! Arrears A7: deterrence. A declared debt rule makes paid work pull harder
//! and optional spending weigh more while the actor has a debt past due, in
//! proportion to how late it is. Undeclared, or with nothing late, every
//! score is what it was.
use fde_core::people::*;
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const CREDITS: ResourceId = ResourceId(1);

fn q(amount: i64) -> Quantity {
    Quantity::from_scaled(amount).unwrap()
}

fn rule(earning: u16, spending: u16) -> DecisionConfig {
    let mut config = DecisionConfig::default();
    config.weights.debt = Some(DebtRule {
        full_after_ticks: 10,
        earning_boost_percent: earning,
        spending_penalty_percent: spending,
    });
    config
}

/// Paid work worth 5,000, by someone whose debt is `late` ticks late.
fn work(late: u64) -> ActionCandidate {
    let mut work = ActionCandidate::new(1, ActionKind::Work);
    work.economic_value = 5_000;
    work.payouts.push(PaymentFlow {
        payer: OrganizationId(1),
        resource: CREDITS,
        amount: q(1_000),
    });
    work.payout_available
        .entry(OrganizationId(1))
        .or_default()
        .insert(CREDITS, q(1_000));
    work.debt_late_ticks = late;
    work
}

/// Something costing one credit.
fn spend(kind: ActionKind, late: u64) -> ActionCandidate {
    let mut spend = ActionCandidate::new(2, kind);
    spend.costs.push(ActionCost {
        resource: CREDITS,
        amount: q(1_000),
    });
    spend.available.insert(CREDITS, q(5_000));
    spend.debt_late_ticks = late;
    spend
}

fn score(candidate: ActionCandidate, config: &DecisionConfig) -> i64 {
    let decision = Individual::new(PersonId(1), "p")
        .decide(
            &DecisionInput {
                tick: Tick::ZERO,
                candidates: vec![candidate],
            },
            config,
        )
        .unwrap();
    decision.scores[0].score
}

#[test]
fn a_late_debt_makes_paid_work_pull_harder_in_proportion_to_the_delay() {
    let plain = DecisionConfig::default();
    let config = rule(100, 0);
    let base = score(work(0), &plain);
    // Nothing late: nothing changes, declared or not.
    assert_eq!(score(work(0), &config), base);
    assert_eq!(score(work(7), &plain), base);
    // Half way to full, the pull is up by half the boost; at full by all of it.
    assert_eq!(score(work(5), &config), base * 3 / 2);
    assert_eq!(score(work(10), &config), base * 2);
    // Later than full adds nothing more.
    assert_eq!(score(work(400), &config), base * 2);
    // A bad prospect is not made attractive.
    let mut poor = work(10);
    poor.economic_value = -300;
    let mut same = poor.clone();
    same.debt_late_ticks = 0;
    assert_eq!(score(poor, &config), score(same, &config));
}

#[test]
fn a_late_debt_makes_optional_spending_weigh_more_and_food_no_more() {
    let config = rule(0, 100);
    for kind in [
        ActionKind::Comfort,
        ActionKind::Wellbeing,
        ActionKind::Socialize,
    ] {
        let free = score(spend(kind, 0), &config);
        let half = score(spend(kind, 5), &config);
        let full = score(spend(kind, 10), &config);
        assert!(full < half && half < free, "{kind:?}: {free} {half} {full}");
        // Linear in the delay, and at full pressure the cost counts double.
        assert_eq!(free - full, 2 * (free - half));
        let mut costless = spend(kind, 0);
        costless.costs.clear();
        assert_eq!(free - full, score(costless, &config) - free);
    }
    // Eating and buying food cost what they cost.
    for kind in [ActionKind::Eat, ActionKind::PurchaseFood] {
        assert_eq!(
            score(spend(kind, 10), &config),
            score(spend(kind, 0), &config)
        );
    }
}

#[test]
fn an_unsound_debt_rule_is_refused() {
    for (full, earning, spending) in [(0, 50, 50), (10, 1_001, 0), (10, 0, 1_001)] {
        let mut config = DecisionConfig::default();
        config.weights.debt = Some(DebtRule {
            full_after_ticks: full,
            earning_boost_percent: earning,
            spending_penalty_percent: spending,
        });
        assert_eq!(config.validate(), Err(PeopleError::InvalidConfig));
    }
    assert_eq!(rule(1_000, 1_000).validate(), Ok(()));
}
