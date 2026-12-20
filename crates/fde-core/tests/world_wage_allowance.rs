//! Wage allowance: a payer account may declare how much paid work it will
//! still commit to. Work beyond the allowance is refused, or owed as a wage
//! obligation when the account also declared a deferral. How the allowance is
//! computed is host policy.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionKind, ActionTemplate, ActionTemplateConfig, DecisionConfig, Individual, Need,
        NeedRelief, NeedValue, PaymentFlow,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, InterestRule, ObligationKind, ObligationStatus, WageAllowance,
        WageAllowanceInput, WageDeferral, WageDeferralInput, World, WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const CREDITS: ResourceId = ResourceId(1);
const EMPLOYER: OrganizationId = OrganizationId(2);
const SHOP: AccountId = AccountId(1);
const WALLET: AccountId = AccountId(2);
const SECOND: AccountId = AccountId(3);
const WORKER: PersonId = PersonId(1);
const WORK: u64 = 11;

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

/// One employer holding `shop_credits`, one worker, one two-tick work action
/// paying 1 credit.
fn fixture(shop_credits: i64) -> World {
    fixture_with(shop_credits, None)
}

/// The same; with `second`, the employer has a second account holding that
/// much and the work pays 1 credit from each.
fn fixture_with(shop_credits: i64, second: Option<i64>) -> World {
    let mut catalogue = Catalogue::new(1);
    let mut credits = ResourceDefinition::stock(CREDITS, "credits", "currency", "credit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut economy = Economy::new(catalogue);
    economy
        .create_account(AccountOwner::Organization(EMPLOYER), None)
        .unwrap();
    economy
        .create_account(AccountOwner::Person(WORKER), None)
        .unwrap();
    if shop_credits > 0 {
        economy
            .initialize(SHOP, CREDITS, q(shop_credits), "initial")
            .unwrap();
    }
    economy
        .initialize(WALLET, CREDITS, q(5_000), "initial")
        .unwrap();
    if let Some(credits) = second {
        let account = economy
            .create_account(AccountOwner::Organization(EMPLOYER), None)
            .unwrap();
        assert_eq!(account, SECOND);
        if credits > 0 {
            economy
                .initialize(SECOND, CREDITS, q(credits), "initial")
                .unwrap();
        }
    }
    let payout = PaymentFlow {
        payer: EMPLOYER,
        resource: CREDITS,
        amount: q(1_000),
    };
    let mut worker = Individual::new(WORKER, "Worker");
    worker
        .needs
        .insert(Need::Wellbeing, NeedValue::new(40).unwrap());
    let work = ActionTemplate {
        action_id: WORK,
        kind: ActionKind::Work,
        relief: NeedRelief::one(Need::Wellbeing, 5),
        costs: vec![],
        payouts: vec![payout; if second.is_some() { 2 } else { 1 }],
        duration: 2,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![],
        required_skill: None,
        belief_subject: None,
    };
    let mut world = World::new(
        Tick::ZERO,
        BTreeMap::from([(WORKER, worker)]),
        economy,
        Institutions::new([Organization::new(
            EMPLOYER,
            "Cooperative",
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap()])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![work],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world
        .bind_actor(ActorBinding {
            person: WORKER,
            account: WALLET,
            capabilities: vec![],
            skills: BTreeMap::new(),
            location: None,
        })
        .unwrap();
    world
        .bind_action(ActionBinding {
            actor: WORKER,
            action_id: WORK,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: if second.is_some() {
                vec![SHOP, SECOND]
            } else {
                vec![SHOP]
            },
        })
        .unwrap();
    world
}

fn terms() -> WageDeferral {
    WageDeferral {
        due_after_ticks: 8,
        interest: Some(InterestRule {
            rate_ppm: 100_000,
            period_ticks: 4,
        }),
    }
}

fn declare(w: &mut World, id: &str, terms: Option<WageDeferral>) -> Result<u64, WorldError> {
    w.set_wage_deferral(WageDeferralInput {
        input_id: id.into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: format!("proof-{id}"),
        by: AccountOwner::Organization(EMPLOYER),
        account: SHOP,
        terms,
    })
    .map(|record| record.sequence)
}

/// Start the work at the current tick, complete it on the next one and move
/// to the tick after.
fn work_once(w: &mut World) {
    w.start_action(WORKER, WORK).unwrap();
    w.set_tick(Tick::new(w.tick().get() + 1)).unwrap();
    assert!(w.progress_action(WORKER).unwrap().completed);
    // A worker cannot start again in the tick the work finished.
    w.set_tick(Tick::new(w.tick().get() + 1)).unwrap();
}

fn balance(w: &World, account: AccountId) -> i64 {
    w.economy()
        .try_available(account, CREDITS)
        .unwrap()
        .scaled()
}

fn roundtrip(w: &World) {
    let decoded: World = serde_json::from_value(serde_json::to_value(w).unwrap()).unwrap();
    assert_eq!(&decoded, w);
}

fn rejects(w: &World, edit: impl FnOnce(&mut Value)) {
    let original = serde_json::to_value(w).unwrap();
    let mut forged = original.clone();
    edit(&mut forged);
    assert_ne!(original, forged, "unchanged forgery");
    assert!(serde_json::from_value::<World>(forged).is_err());
}

fn allow(w: &mut World, id: &str, terms: Option<WageAllowance>) -> Result<u64, WorldError> {
    w.set_wage_allowance(WageAllowanceInput {
        input_id: id.into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: format!("proof-{id}"),
        by: AccountOwner::Organization(EMPLOYER),
        account: SHOP,
        resource: CREDITS,
        terms,
    })
    .map(|record| record.sequence)
}

fn allowance(amount: i64, payouts: u32) -> Option<WageAllowance> {
    Some(WageAllowance {
        amount: q(amount),
        payouts,
    })
}

#[test]
fn without_an_allowance_a_funded_employer_buys_all_the_work() {
    let mut w = fixture(10_000);
    for _ in 0..4 {
        work_once(&mut w);
    }
    assert_eq!(balance(&w, SHOP), 6_000);
    assert!(w.wage_allowances().is_empty());
    let save = serde_json::to_value(&w).unwrap();
    assert!(
        save["obligation_journal"].is_null(),
        "an unused store is not written"
    );
}

#[test]
fn the_allowance_bounds_paid_work_by_number_of_payouts() {
    let mut w = fixture(10_000);
    allow(&mut w, "a1", allowance(100_000, 2)).unwrap();
    work_once(&mut w);
    work_once(&mut w);
    // The third job is not on offer although the employer could pay it.
    assert_eq!(
        w.plan_action(WORKER, WORK),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(
        w.start_action(WORKER, WORK),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(balance(&w, SHOP), 8_000);
    let record = &w.wage_allowances()[0];
    assert_eq!((record.used_amount, record.used_payouts), (q(2_000), 2));
    roundtrip(&w);
}

#[test]
fn the_allowance_bounds_paid_work_by_amount() {
    let mut w = fixture(10_000);
    allow(&mut w, "a1", allowance(1_500, 10)).unwrap();
    work_once(&mut w);
    // Half a credit is left: not enough for one wage.
    assert_eq!(
        w.start_action(WORKER, WORK),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(balance(&w, SHOP), 9_000);
}

#[test]
fn a_new_declaration_replaces_the_allowance_and_a_withdrawal_lifts_it() {
    let mut w = fixture(10_000);
    assert_eq!(allow(&mut w, "a1", allowance(1_000, 1)).unwrap(), 1);
    work_once(&mut w);
    assert_eq!(
        w.start_action(WORKER, WORK),
        Err(WorldError::InfeasibleAction)
    );
    // The next period's allowance starts from nothing used.
    assert_eq!(allow(&mut w, "a2", allowance(1_000, 1)).unwrap(), 2);
    work_once(&mut w);
    assert_eq!(
        w.start_action(WORKER, WORK),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(allow(&mut w, "a3", None).unwrap(), 3);
    work_once(&mut w);
    work_once(&mut w);
    assert_eq!(balance(&w, SHOP), 6_000);
    roundtrip(&w);
}

#[test]
fn work_already_started_this_tick_counts_against_a_new_allowance() {
    let mut w = fixture(10_000);
    w.start_action(WORKER, WORK).unwrap();
    allow(&mut w, "a1", allowance(5_000, 5)).unwrap();
    let record = &w.wage_allowances()[0];
    assert_eq!((record.used_amount, record.used_payouts), (q(1_000), 1));
    roundtrip(&w);
}

#[test]
fn beyond_the_allowance_a_declared_deferral_turns_the_wage_into_a_debt() {
    let mut w = fixture(10_000);
    allow(&mut w, "a1", allowance(1_000, 1)).unwrap();
    declare(&mut w, "d1", Some(terms())).unwrap();
    work_once(&mut w);
    assert_eq!(balance(&w, SHOP), 9_000, "within the allowance: cash");
    work_once(&mut w);
    assert_eq!(balance(&w, SHOP), 9_000, "beyond it: nothing moves");
    let debts = w.obligations();
    assert_eq!(debts.len(), 1);
    assert_eq!(debts[0].terms.kind, ObligationKind::Wage);
    assert_eq!(debts[0].principal_outstanding, q(1_000));
    assert_eq!(debts[0].status, ObligationStatus::Open);
    // Deferred work does not use the allowance up.
    let record = &w.wage_allowances()[0];
    assert_eq!((record.used_amount, record.used_payouts), (q(1_000), 1));
    roundtrip(&w);
}

#[test]
fn only_the_account_owner_declares_and_a_resend_is_safe() {
    let mut w = fixture(10_000);
    let input = WageAllowanceInput {
        input_id: "a1".into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: "p".into(),
        by: AccountOwner::Person(WORKER),
        account: SHOP,
        resource: CREDITS,
        terms: allowance(1_000, 1),
    };
    assert_eq!(
        w.set_wage_allowance(input.clone()).unwrap_err(),
        WorldError::InvalidBinding
    );
    let own = WageAllowanceInput {
        by: AccountOwner::Organization(EMPLOYER),
        ..input
    };
    let first = w.set_wage_allowance(own.clone()).unwrap();
    assert_eq!(w.set_wage_allowance(own.clone()).unwrap(), first);
    assert_eq!(w.wage_allowances().len(), 1);
    let mut other = own.clone();
    other.terms = allowance(2_000, 1);
    assert_eq!(
        w.set_wage_allowance(other).unwrap_err(),
        WorldError::ConflictingInput
    );
    // An unknown resource is refused.
    let unknown = WageAllowanceInput {
        input_id: "z2".into(),
        resource: ResourceId(9),
        ..own.clone()
    };
    assert!(w.set_wage_allowance(unknown).is_err());
}

#[test]
fn validation_rederives_what_the_active_allowance_has_used() {
    let mut w = fixture(10_000);
    allow(&mut w, "a1", allowance(5_000, 5)).unwrap();
    work_once(&mut w);
    w.start_action(WORKER, WORK).unwrap();
    roundtrip(&w);
    let journal = "obligation_journal";
    // Understating or overstating what was used is caught.
    rejects(&w, |s| {
        s[journal]["allowances"][0]["used_payouts"] = json!(1)
    });
    rejects(&w, |s| {
        s[journal]["allowances"][0]["used_payouts"] = json!(3)
    });
    rejects(&w, |s| {
        s[journal]["allowances"][0]["used_amount"] = json!(1_000)
    });
    rejects(&w, |s| s[journal]["allowances"][0]["sequence"] = json!(4));
    rejects(&w, |s| {
        s[journal]["allowances"][0]["input"]["by"] =
            serde_json::to_value(AccountOwner::Person(WORKER)).unwrap()
    });
    rejects(&w, |s| {
        s[journal]["allowances"][0]["input"]["resource"] = json!(9)
    });
}

#[test]
fn an_allowance_of_nothing_means_no_paid_work() {
    let mut w = fixture(10_000);
    allow(&mut w, "a1", allowance(0, 5)).unwrap();
    assert_eq!(
        w.start_action(WORKER, WORK),
        Err(WorldError::InfeasibleAction)
    );
    allow(&mut w, "a2", allowance(5_000, 0)).unwrap();
    assert_eq!(
        w.start_action(WORKER, WORK),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(balance(&w, SHOP), 10_000);
    roundtrip(&w);
}

/// A worker who dies in the middle of paid work is never paid: the wage
/// that was counted when the work started goes back to the allowance.
#[test]
fn a_wage_never_paid_because_the_worker_died_returns_to_the_allowance() {
    use fde_core::world::{LifeChange, StatusObservation};
    let mut w = fixture(10_000);
    allow(&mut w, "a1", allowance(100_000, 2)).unwrap();
    work_once(&mut w);
    w.start_action(WORKER, WORK).unwrap();
    let record = &w.wage_allowances()[0];
    assert_eq!((record.used_amount, record.used_payouts), (q(2_000), 2));
    let dead = StatusObservation {
        input_id: "dead".into(),
        subject: WORKER,
        observed_at: w.tick(),
        change: LifeChange::Dead,
        source: "host".into(),
        proof: "seen".into(),
    };
    assert_eq!(w.apply_status(dead), Ok(true));
    let record = &w.wage_allowances()[0];
    assert_eq!((record.used_amount, record.used_payouts), (q(1_000), 1));
    // One wage was paid; the hold for the second is free again.
    assert_eq!(balance(&w, SHOP), 9_000);
    w.validate().unwrap();
    roundtrip(&w);
    // A use that is not derivable from the work on record is refused.
    rejects(&w, |save| {
        save["obligation_journal"]["allowances"][0]["used_payouts"] = json!(2);
    });
}

// P2 of the simul-tick plan: what a paid work claims of its payer, and the
// owed form that stands behind the paid one where a deferral is declared.

fn shop_claims(alternative: &fde_core::world::ProposedAlternative) -> Vec<(String, u64)> {
    use fde_core::arbitration::Thing;
    alternative
        .bundle
        .claims
        .iter()
        .filter_map(|claim| match &claim.thing {
            Thing::Balance { account, resource } if *account == SHOP && *resource == CREDITS => {
                Some(("balance".to_string(), claim.amount))
            }
            Thing::WageAmount { payer, resource } if *payer == SHOP && *resource == CREDITS => {
                Some(("wage_amount".to_string(), claim.amount))
            }
            Thing::WagePayouts { payer, resource } if *payer == SHOP && *resource == CREDITS => {
                Some(("wage_payouts".to_string(), claim.amount))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn paid_work_claims_the_balance_and_a_declared_allowance() {
    let mut w = fixture(10_000);
    let proposal = w.propose_bound_actions(WORKER).unwrap();
    assert_eq!(proposal.alternatives.len(), 1);
    assert_eq!(
        shop_claims(&proposal.alternatives[0]),
        vec![("balance".to_string(), 1_000)],
        "no allowance declared: no limit, nothing of it to claim"
    );
    allow(&mut w, "a1", allowance(3_000, 2)).unwrap();
    let proposal = w.propose_bound_actions(WORKER).unwrap();
    assert_eq!(proposal.alternatives.len(), 1);
    assert_eq!(
        shop_claims(&proposal.alternatives[0]),
        vec![
            ("balance".to_string(), 1_000),
            ("wage_amount".to_string(), 1_000),
            ("wage_payouts".to_string(), 1),
        ]
    );
    assert!(proposal.alternatives[0].deferred.is_empty());
}

#[test]
fn with_a_deferral_the_paid_form_comes_first_and_the_owed_form_behind_it() {
    let mut w = fixture(10_000);
    allow(&mut w, "a1", allowance(1_000, 1)).unwrap();
    let policy = declare(&mut w, "d1", Some(terms())).unwrap();
    let proposal = w.propose_bound_actions(WORKER).unwrap();
    assert_eq!(proposal.alternatives.len(), 2, "one action, two forms");
    let (paid, owed) = (&proposal.alternatives[0], &proposal.alternatives[1]);
    assert_eq!(paid.intent, owed.intent);
    assert_eq!(paid.score, owed.score);
    assert!(paid.deferred.is_empty());
    assert_eq!(shop_claims(paid).len(), 3);
    assert_eq!(owed.deferred.len(), 1);
    assert_eq!(
        (owed.deferred[0].payout, owed.deferred[0].policy),
        (0, policy)
    );
    assert_eq!(owed.deferred[0].obligation, None);
    assert!(shop_claims(owed).is_empty(), "owed work takes nothing now");
    // The evaluation of today is the paid form.
    assert_eq!(
        w.evaluate_bound_actions(WORKER).unwrap().selected,
        Some(paid.intent.clone())
    );
}

#[test]
fn where_nothing_can_be_paid_only_the_owed_form_is_proposed() {
    // No room in the allowance.
    let mut w = fixture(10_000);
    allow(&mut w, "a1", allowance(0, 0)).unwrap();
    let proposal = w.propose_bound_actions(WORKER).unwrap();
    assert!(proposal.alternatives.is_empty(), "no deferral: no work");
    assert_eq!(proposal.rejected.len(), 1);
    declare(&mut w, "d1", Some(terms())).unwrap();
    let proposal = w.propose_bound_actions(WORKER).unwrap();
    assert_eq!(proposal.alternatives.len(), 1);
    assert_eq!(proposal.alternatives[0].deferred.len(), 1);
    assert!(shop_claims(&proposal.alternatives[0]).is_empty());

    // No cash.
    let mut w = fixture(0);
    declare(&mut w, "d1", Some(terms())).unwrap();
    let proposal = w.propose_bound_actions(WORKER).unwrap();
    assert_eq!(proposal.alternatives.len(), 1);
    assert_eq!(proposal.alternatives[0].deferred.len(), 1);
    assert!(shop_claims(&proposal.alternatives[0]).is_empty());
}

fn planned(alternative: &fde_core::world::ProposedAlternative) -> fde_core::world::PlannedAction {
    fde_core::world::PlannedAction {
        intent: alternative.intent.clone(),
        deferred: alternative.deferred.clone(),
        staff: vec![],
    }
}

/// P3: the plan says which form starts; the executor does not choose it.
#[test]
fn a_plan_starts_the_form_it_names() {
    let mut w = fixture(10_000);
    allow(&mut w, "a1", allowance(1_000, 1)).unwrap();
    declare(&mut w, "d1", Some(terms())).unwrap();
    let proposal = w.propose_bound_actions(WORKER).unwrap();
    let (paid, owed) = (&proposal.alternatives[0], &proposal.alternatives[1]);

    // The paid form is what starting the action does today.
    let mut by_plan = w.clone();
    by_plan
        .admit_planned_actions(w.frame(), &[planned(paid)])
        .unwrap();
    let mut today = w.clone();
    today.start_action(WORKER, WORK).unwrap();
    assert_eq!(by_plan, today);
    assert_eq!(balance(&by_plan, SHOP), 9_000, "the wage is held");

    // The owed form holds nothing of the shop and uses no allowance, though
    // the shop could pay: arbitration gave its cash to somebody else.
    let mut on_credit = w.clone();
    on_credit
        .admit_planned_actions(w.frame(), &[planned(owed)])
        .unwrap();
    assert_eq!(balance(&on_credit, SHOP), 10_000);
    let state = serde_json::to_value(&on_credit).unwrap();
    assert_eq!(state["pending"]["1"]["deferred"][0]["payout"], json!(0));
    roundtrip(&on_credit);
    // The allowance is still whole: a second worker could be paid.
    assert_eq!(
        state["obligation_journal"]["allowances"][0]["used_payouts"],
        json!(0)
    );
}

#[test]
fn a_plan_cannot_owe_without_a_deferral_or_pay_beyond_the_allowance() {
    use fde_core::world::DeferredPayout;

    // Owed, with no deferral declared.
    let w = fixture(10_000);
    let proposal = w.propose_bound_actions(WORKER).unwrap();
    let mut plan = planned(&proposal.alternatives[0]);
    plan.deferred = vec![DeferredPayout {
        payout: 0,
        policy: 1,
        obligation: None,
    }];
    let mut tried = w.clone();
    assert_eq!(
        tried.admit_planned_actions(w.frame(), &[plan]),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(tried, w);

    // Owed under a policy that is not the one in force, a payout that does
    // not exist, a debt already named.
    let mut w = fixture(10_000);
    let policy = declare(&mut w, "d1", Some(terms())).unwrap();
    let proposal = w.propose_bound_actions(WORKER).unwrap();
    for entry in [
        DeferredPayout {
            payout: 0,
            policy: policy + 1,
            obligation: None,
        },
        DeferredPayout {
            payout: 1,
            policy,
            obligation: None,
        },
    ] {
        let mut plan = planned(&proposal.alternatives[0]);
        plan.deferred = vec![entry];
        let mut tried = w.clone();
        assert_eq!(
            tried.admit_planned_actions(w.frame(), &[plan]),
            Err(WorldError::InfeasibleAction)
        );
        assert_eq!(tried, w);
    }

    // Two payouts of one employer from two accounts that hold one wage
    // each: the decision refuses it (the employer is judged by its poorest
    // account against the sum), so a plan cannot start it either.
    let rich = fixture_with(10_000, Some(10_000));
    let plan = planned(&rich.propose_bound_actions(WORKER).unwrap().alternatives[0]);
    let mut poor = fixture_with(1_000, Some(1_000));
    assert!(poor.clone().start_action(WORKER, WORK).is_err());
    assert!(
        poor.propose_bound_actions(WORKER)
            .unwrap()
            .alternatives
            .is_empty()
    );
    let before = poor.clone();
    assert_eq!(
        poor.admit_planned_actions(before.frame(), std::slice::from_ref(&plan)),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(poor, before);

    // Two payers with a deferral each and the cash to pay: the forms are
    // all paid or all owed, not one of each.
    let mut w = fixture_with(10_000, Some(10_000));
    let first = declare(&mut w, "d1", Some(terms())).unwrap();
    let second = w
        .set_wage_deferral(WageDeferralInput {
            input_id: "d2".into(),
            observed_at: w.tick(),
            source: "host".into(),
            proof: "proof-d2".into(),
            by: AccountOwner::Organization(EMPLOYER),
            account: SECOND,
            terms: Some(terms()),
        })
        .unwrap()
        .sequence;
    let proposal = w.propose_bound_actions(WORKER).unwrap();
    assert_eq!(proposal.alternatives.len(), 2);
    assert!(proposal.alternatives[0].deferred.is_empty());
    assert_eq!(proposal.alternatives[1].deferred.len(), 2);
    let owe = |payout: usize, policy: u64| DeferredPayout {
        payout,
        policy,
        obligation: None,
    };
    for deferred in [vec![owe(0, first)], vec![owe(1, second)]] {
        let mut plan = planned(&proposal.alternatives[0]);
        plan.deferred = deferred;
        let mut tried = w.clone();
        assert_eq!(
            tried.admit_planned_actions(w.frame(), &[plan]),
            Err(WorldError::InfeasibleAction)
        );
        assert_eq!(tried, w);
    }
    for alternative in &proposal.alternatives {
        w.clone()
            .admit_planned_actions(w.frame(), &[planned(alternative)])
            .unwrap();
    }

    // Paid, after the allowance of the frame was replaced by none.
    let mut w = fixture(10_000);
    allow(&mut w, "a1", allowance(1_000, 1)).unwrap();
    let proposal = w.propose_bound_actions(WORKER).unwrap();
    let plan = planned(&proposal.alternatives[0]);
    allow(&mut w, "a2", allowance(0, 0)).unwrap();
    let before = w.clone();
    assert_eq!(
        w.admit_planned_actions(before.frame(), &[plan]),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(w, before);
}
