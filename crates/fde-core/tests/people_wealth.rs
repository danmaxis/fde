//! Part C, slice 18: wealth-sensitive decisions. A declared wealth rule makes
//! earning matter less, and spending weigh less, as the actor's own holding
//! of one resource approaches a declared comfortable level. Undeclared, every
//! score is what it was.
use fde_core::people::*;
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);

fn q(amount: i64) -> Quantity {
    Quantity::from_scaled(amount).unwrap()
}

fn rule(earning: u8, cost: u8) -> DecisionConfig {
    let mut config = DecisionConfig::default();
    config.weights.wealth = Some(WealthRule {
        resource: CREDITS,
        comfortable: q(20_000),
        earning_relief_percent: earning,
        cost_relief_percent: cost,
    });
    config
}

/// Paid work worth 5,000 with no need relief; the wallet holds `held`.
fn work(held: Option<i64>) -> ActionCandidate {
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
    if let Some(held) = held {
        work.available.insert(CREDITS, q(held));
    }
    work
}

/// A purchase costing one credit; the wallet holds `held`.
fn buy(held: i64) -> ActionCandidate {
    let mut buy = ActionCandidate::new(2, ActionKind::PurchaseFood);
    buy.costs.push(ActionCost {
        resource: CREDITS,
        amount: q(1_000),
    });
    buy.available.insert(CREDITS, q(held));
    buy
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
    assert!(decision.rejected.is_empty(), "{:?}", decision.rejected);
    decision.scores[0].score
}

#[test]
fn an_undeclared_rule_changes_no_score_and_no_bytes() {
    let plain = DecisionConfig::default();
    assert_eq!(plain.weights.wealth, None);
    assert!(
        serde_json::to_value(&plain).unwrap()["weights"]
            .get("wealth")
            .is_none()
    );
    // A declared rule is neutral for an actor holding nothing.
    assert_eq!(
        score(work(Some(0)), &rule(100, 100)),
        score(work(Some(0)), &plain)
    );
}

#[test]
fn earning_matters_less_as_the_wallet_fills() {
    let plain = score(work(Some(0)), &DecisionConfig::default());
    let config = rule(100, 0);
    assert_eq!(score(work(Some(0)), &config), plain);
    assert_eq!(score(work(Some(10_000)), &config), plain - 2_500);
    assert_eq!(score(work(Some(20_000)), &config), plain - 5_000);
    // Beyond comfortable is comfortable.
    assert_eq!(score(work(Some(900_000)), &config), plain - 5_000);
    // A partial relief keeps part of the pull even when comfortable.
    assert_eq!(score(work(Some(20_000)), &rule(40, 0)), plain - 2_000);
}

#[test]
fn spending_weighs_less_as_the_wallet_fills() {
    let plain = score(buy(20_000), &DecisionConfig::default());
    assert_eq!(score(buy(20_000), &rule(0, 0)), plain);
    assert_eq!(score(buy(20_000), &rule(0, 50)), plain + 500);
    assert_eq!(score(buy(10_000), &rule(0, 50)), plain + 250);
    assert_eq!(score(buy(20_000), &rule(0, 100)), plain + 1_000);
}

#[test]
fn only_the_declared_resource_and_a_known_holding_count() {
    let plain = DecisionConfig::default();
    let config = rule(100, 100);
    // Pay in another resource is not eased by a full wallet of credits.
    let mut in_kind = work(Some(20_000));
    in_kind.payouts[0].resource = FOOD;
    in_kind
        .payout_available
        .get_mut(&OrganizationId(1))
        .unwrap()
        .insert(FOOD, q(1_000));
    assert_eq!(score(in_kind.clone(), &config), score(in_kind, &plain));
    // A cost in another resource keeps its full weight.
    let mut barter = buy(20_000);
    barter.costs[0].resource = FOOD;
    barter.available.insert(FOOD, q(1_000));
    assert_eq!(score(barter.clone(), &config), score(barter, &plain));
    // An unknown holding is not a known zero and not a known fortune.
    assert_eq!(score(work(None), &config), score(work(None), &plain));
}

#[test]
fn a_bad_prospect_is_not_softened_by_wealth() {
    let mut poor_job = work(Some(20_000));
    poor_job.economic_value = -300;
    assert_eq!(
        score(poor_job.clone(), &rule(100, 0)),
        score(poor_job, &DecisionConfig::default())
    );
}

#[test]
fn an_unsound_rule_is_refused() {
    for (comfortable, earning, cost) in [(0, 50, 50), (1_000, 101, 0), (1_000, 0, 101)] {
        let mut config = DecisionConfig::default();
        config.weights.wealth = Some(WealthRule {
            resource: CREDITS,
            comfortable: q(comfortable),
            earning_relief_percent: earning,
            cost_relief_percent: cost,
        });
        assert_eq!(config.validate(), Err(PeopleError::InvalidConfig));
    }
    assert_eq!(rule(100, 100).validate(), Ok(()));
}
