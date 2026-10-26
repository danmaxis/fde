//! Budget authorization, earmark commitments and configurable cancellation.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, EconomyError, LedgerMovement},
    institutions::{AuthorizationRequest, GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        BudgetAuthorization, BudgetCancelRequest, BudgetCancellation, BudgetCancellationPolicy,
        BudgetCommitRequest, BudgetCommitmentId, BudgetLineId, BudgetLineView,
        BudgetSettlementRequest, FundingKind, FundingRegistration, LifecycleRequest, World,
        WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const TREASURY: OrganizationId = OrganizationId(10);
const COURT: OrganizationId = OrganizationId(20);
const SOURCE: AccountId = AccountId(1);
const BENEFICIARY: AccountId = AccountId(2);
const JUDGE_ACCOUNT: AccountId = AccountId(3);
const MONEY: ResourceId = ResourceId(1);

fn q(value: i64) -> Quantity {
    Quantity::from_scaled(value).unwrap()
}

fn fixture(funds: i64) -> World {
    // A wide local ceiling keeps authorization limits out of the way; the
    // scenarios under test are budget rules, not governance thresholds.
    let policy = GovernancePolicy::Decentralized { local_limit: 1_000 };
    let mut treasury = Organization::new(TREASURY, "Treasury", policy.clone()).unwrap();
    let mut court = Organization::new(COURT, "Court", policy).unwrap();
    for org in [&mut treasury, &mut court] {
        org.set_lifecycle_mode(fde_core::institutions::LifecycleMode::Dynamic);
        org.capacities = vec![("operating".into(), 1)];
    }
    let mut people = BTreeMap::new();
    for (id, org) in [(1, TREASURY), (2, COURT), (3, COURT)] {
        let id = PersonId(id);
        let mut person = Individual::new(id, "member");
        person.relations.membership = Some(org);
        people.insert(id, person);
        if org == TREASURY {
            treasury.add_member(id, Tick::ZERO).unwrap();
        } else {
            court.add_member(id, Tick::ZERO).unwrap();
        }
    }
    let mut catalogue = Catalogue::new(1);
    let mut money = ResourceDefinition::stock(MONEY, "credits", "currency", "unit");
    money.transferable = true;
    catalogue.insert(money).unwrap();
    let mut economy = Economy::new(catalogue);
    for owner in [
        AccountOwner::Organization(TREASURY),
        AccountOwner::Organization(COURT),
        AccountOwner::Person(PersonId(3)),
    ] {
        economy.create_account(owner, None).unwrap();
    }
    if funds > 0 {
        economy
            .initialize(SOURCE, MONEY, q(funds), "funds")
            .unwrap();
    }
    let mut world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([treasury, court]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world.set_tick(Tick::new(5)).unwrap();
    world
}

fn authorization(input_id: &str, limit: i64) -> BudgetAuthorization {
    BudgetAuthorization {
        input_id: input_id.into(),
        organization: TREASURY,
        account: SOURCE,
        resource: MONEY,
        limit: q(limit),
        purpose: "operating appropriation".into(),
        payee: None,
        policy_version: 1,
        cancellation_policy: BudgetCancellationPolicy::RestoreHeadroom,
        valid_from: Tick::new(5),
        valid_until: None,
        authorization: AuthorizationRequest {
            actor: PersonId(1),
            local_scope: true,
            amount: u64::try_from(q(limit).scaled()).unwrap(),
            tick: Tick::new(5),
            votes: Vec::new(),
        },
        tick: Tick::new(5),
    }
}

fn commit(
    input_id: &str,
    line: BudgetLineId,
    payee: AccountId,
    amount: i64,
    tick: u64,
) -> BudgetCommitRequest {
    BudgetCommitRequest {
        input_id: input_id.into(),
        line,
        payee,
        amount: q(amount),
        tick: Tick::new(tick),
    }
}

fn settle(input_id: &str, commitment: BudgetCommitmentId, tick: u64) -> BudgetSettlementRequest {
    BudgetSettlementRequest {
        input_id: input_id.into(),
        commitment,
        tick: Tick::new(tick),
    }
}

fn cancel(
    input_id: &str,
    organization: OrganizationId,
    commitment: BudgetCommitmentId,
    tick: u64,
    actor: PersonId,
    restore_headroom: bool,
) -> BudgetCancelRequest {
    BudgetCancelRequest {
        input_id: input_id.into(),
        organization,
        commitment,
        cause: "abandoned appropriation".into(),
        authorization: AuthorizationRequest {
            actor,
            local_scope: true,
            amount: 0,
            tick: Tick::new(tick),
            votes: Vec::new(),
        },
        restore_headroom,
        tick: Tick::new(tick),
    }
}

fn grant(input_id: &str) -> FundingRegistration {
    let consent = |actor: u64| AuthorizationRequest {
        actor: PersonId(actor),
        local_scope: true,
        amount: 10,
        tick: Tick::new(5),
        votes: Vec::new(),
    };
    FundingRegistration {
        input_id: input_id.into(),
        kind: FundingKind::Dotation,
        source: SOURCE,
        beneficiary: BENEFICIARY,
        resource: MONEY,
        amount_per_period: q(10),
        period_ticks: 10,
        source_authorization: consent(1),
        beneficiary_authorization: consent(2),
        tick: Tick::new(5),
    }
}

fn view(world: &World, line: BudgetLineId) -> BudgetLineView {
    world
        .budget_lines()
        .unwrap()
        .into_iter()
        .find(|view| view.line.id == line)
        .expect("known budget line")
}

fn bucket_total(world: &World, account: AccountId) -> i64 {
    let balance = world.economy().try_balance(account, MONEY).unwrap();
    balance.available.scaled()
        + balance.reserved.scaled()
        + balance.in_transit.scaled()
        + balance.inaccessible.scaled()
}

#[test]
fn budget_authorization_is_planning_and_never_reserves_or_creates_a_wallet() {
    let mut w = fixture(100);
    let economy_before = w.economy().clone();
    let line = w.authorize_budget(authorization("line", 30)).unwrap();
    assert_eq!(line.id, BudgetLineId(1));
    assert_eq!(w.economy(), &economy_before);
    assert!(w.economy().reservations.is_empty());
    assert!(w.budget_commitments().is_empty());
    assert!(w.budget_settlements().is_empty());
    assert!(w.budget_cancellations().is_empty());
    let registered = view(&w, line.id);
    assert_eq!(registered.outstanding, Quantity::ZERO);
    assert_eq!(registered.spent, Quantity::ZERO);
    assert_eq!(registered.remaining, q(30));

    let mut amount = authorization("bad-amount", 30);
    amount.authorization.amount = 1;
    let mut owner = authorization("bad-owner", 30);
    owner.account = BENEFICIARY;
    let mut zero = authorization("bad-zero", 30);
    zero.limit = Quantity::ZERO;
    zero.authorization.amount = 0;
    let mut payee = authorization("bad-payee", 30);
    payee.payee = Some(SOURCE);
    let mut window = authorization("bad-window", 30);
    window.valid_from = Tick::new(30);
    window.valid_until = Some(Tick::new(20));
    let mut version = authorization("bad-version", 30);
    version.policy_version = 2;
    let mut purpose = authorization("bad-purpose", 30);
    purpose.purpose = "  ".into();
    let mut stale = authorization("bad-tick", 30);
    stale.tick = Tick::new(4);
    stale.authorization.tick = Tick::new(4);
    for request in [amount, owner, zero, payee, window, version, purpose, stale] {
        let before = w.clone();
        assert!(w.authorize_budget(request).is_err());
        assert_eq!(w, before);
    }
}

#[test]
fn budget_commitment_reserves_real_stock_and_rejects_double_spend() {
    let mut w = fixture(100);
    let first = w.authorize_budget(authorization("first", 60)).unwrap();
    let second = w.authorize_budget(authorization("second", 60)).unwrap();
    let ledger = w.economy().ledger.len();
    let commitment = w
        .commit_budget_expense(commit("commit-first", first.id, BENEFICIARY, 60, 5))
        .unwrap();
    assert_eq!(w.economy().ledger.len(), ledger + 1);
    let balance = w.economy().try_balance(SOURCE, MONEY).unwrap();
    assert_eq!((balance.available, balance.reserved), (q(40), q(60)));
    let reservation = w
        .economy()
        .reservations
        .get(&commitment.reservation)
        .unwrap();
    assert_eq!(
        (
            reservation.account,
            reservation.resource,
            reservation.quantity
        ),
        (SOURCE, MONEY, q(60))
    );
    assert!(reservation.purpose.starts_with("world_finance_budget:"));
    assert!(!reservation.purpose.starts_with("world:"));

    let before = w.clone();
    assert!(matches!(
        w.commit_budget_expense(commit("commit-second", second.id, BENEFICIARY, 60, 5)),
        Err(WorldError::Economy(EconomyError::InsufficientAvailable))
    ));
    assert_eq!(w, before);

    let remainder = w
        .commit_budget_expense(commit("commit-second", second.id, BENEFICIARY, 40, 5))
        .unwrap();
    assert_eq!(remainder.input.amount, q(40));
    let balance = w.economy().try_balance(SOURCE, MONEY).unwrap();
    assert_eq!(
        (balance.available, balance.reserved),
        (Quantity::ZERO, q(100))
    );
    assert_eq!(w.budget_commitments().len(), 2);
}

#[test]
fn budget_settlement_pays_the_typed_payee_and_conserves_every_bucket() {
    let mut w = fixture(100);
    let line = w.authorize_budget(authorization("line", 30)).unwrap();
    let commitment = w
        .commit_budget_expense(commit("commit", line.id, BENEFICIARY, 30, 5))
        .unwrap();
    w.set_tick(Tick::new(15)).unwrap();
    let before = w.clone();
    let receipt = w
        .settle_budget_expense(settle("pay", commitment.id, 15))
        .unwrap();
    assert_ne!(w, before);
    assert_eq!(
        (
            receipt.account,
            receipt.payee,
            receipt.resource,
            receipt.amount
        ),
        (SOURCE, BENEFICIARY, MONEY, q(30))
    );
    assert!(receipt.release_ledger < receipt.transfer_ledger);
    let release = w
        .economy()
        .ledger
        .iter()
        .find(|entry| entry.id == receipt.release_ledger)
        .unwrap();
    assert_eq!(
        (release.from, release.to, release.quantity),
        (Some(SOURCE), Some(SOURCE), q(30))
    );
    assert_eq!(release.movement, LedgerMovement::BucketMovement);
    assert_eq!(release.operation, "release");
    let transfer = w
        .economy()
        .ledger
        .iter()
        .find(|entry| entry.id == receipt.transfer_ledger)
        .unwrap();
    assert_eq!(
        (
            transfer.from,
            transfer.to,
            transfer.resource,
            transfer.quantity
        ),
        (Some(SOURCE), Some(BENEFICIARY), MONEY, q(30))
    );
    assert_eq!(transfer.movement, LedgerMovement::Transfer);
    assert_eq!(transfer.operation, "transfer");
    assert!(w.economy().reservations.is_empty());
    assert_eq!(bucket_total(&w, SOURCE), 70);
    assert_eq!(bucket_total(&w, BENEFICIARY), 30);
    assert_eq!(bucket_total(&w, JUDGE_ACCOUNT), 0);
    let settled = view(&w, line.id);
    assert_eq!(settled.outstanding, Quantity::ZERO);
    assert_eq!(settled.spent, q(30));
    assert_eq!(settled.remaining, Quantity::ZERO);
    assert_eq!(w.budget_settlements().len(), 1);
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );

    let replay = w.clone();
    assert_eq!(
        w.settle_budget_expense(settle("pay", commitment.id, 15)),
        Ok(receipt)
    );
    assert_eq!(w, replay);
}

#[test]
fn budget_ceiling_aggregates_settled_and_outstanding_spending() {
    let mut w = fixture(100);
    let line = w.authorize_budget(authorization("line", 30)).unwrap();
    let first = w
        .commit_budget_expense(commit("first", line.id, BENEFICIARY, 20, 5))
        .unwrap();
    w.set_tick(Tick::new(15)).unwrap();
    w.settle_budget_expense(settle("pay", first.id, 15))
        .unwrap();
    let after_settlement = view(&w, line.id);
    assert_eq!(after_settlement.outstanding, Quantity::ZERO);
    assert_eq!(after_settlement.spent, q(20));
    assert_eq!(after_settlement.remaining, q(10));

    let before = w.clone();
    assert!(
        w.commit_budget_expense(commit("over", line.id, BENEFICIARY, 15, 15))
            .is_err()
    );
    assert_eq!(w, before);

    let second = w
        .commit_budget_expense(commit("second", line.id, BENEFICIARY, 10, 15))
        .unwrap();
    assert_eq!(second.input.amount, q(10));
    let exact = view(&w, line.id);
    assert_eq!(exact.outstanding, q(10));
    assert_eq!(exact.spent, q(20));
    assert_eq!(exact.remaining, Quantity::ZERO);

    // The same verdict survives a snapshot roundtrip.
    let mut restored: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
    assert!(
        restored
            .commit_budget_expense(commit("third", line.id, BENEFICIARY, 1, 15))
            .is_err()
    );
    assert_eq!(restored.budget_commitments().len(), 2);
    assert_eq!(view(&restored, line.id).remaining, Quantity::ZERO);
}

#[test]
fn budget_payee_restriction_is_typed_and_free_text_never_binds() {
    let mut w = fixture(100);
    let mut restricted = authorization("restricted", 30);
    restricted.payee = Some(JUDGE_ACCOUNT);
    let restricted = w.authorize_budget(restricted).unwrap();

    let before = w.clone();
    assert!(
        w.commit_budget_expense(commit("wrong-payee", restricted.id, BENEFICIARY, 10, 5))
            .is_err()
    );
    assert_eq!(w, before);

    let paid = w
        .commit_budget_expense(commit("right-payee", restricted.id, JUDGE_ACCOUNT, 10, 5))
        .unwrap();
    assert_eq!(paid.input.payee, JUDGE_ACCOUNT);
    assert_eq!(paid.payee_owner, AccountOwner::Person(PersonId(3)));

    // Identical free text is not an identity and imposes no restriction.
    let mut first = authorization("text-a", 30);
    first.purpose = "pay the judge".into();
    let mut second = authorization("text-b", 30);
    second.purpose = "pay the judge".into();
    let text_a = w.authorize_budget(first).unwrap();
    let text_b = w.authorize_budget(second).unwrap();
    assert_ne!(text_a.id, text_b.id);
    assert_eq!(w.budget_lines().unwrap().len(), 3);
    w.commit_budget_expense(commit("text-a-pay", text_a.id, BENEFICIARY, 10, 5))
        .unwrap();

    // A caller-authored reservation purpose is never reused verbatim.
    let mut spoof = authorization("spoof", 30);
    spoof.purpose = "world:1:5:1".into();
    let spoof = w.authorize_budget(spoof).unwrap();
    let commitment = w
        .commit_budget_expense(commit("spoof-pay", spoof.id, BENEFICIARY, 10, 5))
        .unwrap();
    let reservation = w
        .economy()
        .reservations
        .get(&commitment.reservation)
        .unwrap();
    assert!(reservation.purpose.starts_with("world_finance_budget:"));
    assert_ne!(reservation.purpose, "world:1:5:1");
}

#[test]
fn budget_commitment_respects_the_validity_window() {
    let mut w = fixture(100);
    let mut request = authorization("line", 30);
    request.valid_from = Tick::new(10);
    request.valid_until = Some(Tick::new(25));
    let line = w.authorize_budget(request).unwrap();

    let before = w.clone();
    assert!(
        w.commit_budget_expense(commit("early", line.id, BENEFICIARY, 10, 5))
            .is_err()
    );
    assert_eq!(w, before);

    w.set_tick(Tick::new(10)).unwrap();
    let first = w
        .commit_budget_expense(commit("open", line.id, BENEFICIARY, 10, 10))
        .unwrap();
    w.set_tick(Tick::new(25)).unwrap();
    w.commit_budget_expense(commit("last", line.id, BENEFICIARY, 10, 25))
        .unwrap();
    w.set_tick(Tick::new(26)).unwrap();
    let before = w.clone();
    assert!(
        w.commit_budget_expense(commit("late", line.id, BENEFICIARY, 10, 26))
            .is_err()
    );
    assert_eq!(w, before);

    // Closing the window for new commitments does not strand an outstanding one.
    w.set_tick(Tick::new(40)).unwrap();
    let receipt = w
        .settle_budget_expense(settle("pay", first.id, 40))
        .unwrap();
    assert_eq!(receipt.amount, q(10));
}

#[test]
fn restore_headroom_policy_frees_the_ceiling_after_cancellation() {
    let mut w = fixture(100);
    let line = w.authorize_budget(authorization("line", 30)).unwrap();
    assert_eq!(
        line.input.cancellation_policy,
        BudgetCancellationPolicy::RestoreHeadroom
    );
    let commitment = w
        .commit_budget_expense(commit("commit", line.id, BENEFICIARY, 30, 5))
        .unwrap();
    let ledger = w.economy().ledger.len();
    w.set_tick(Tick::new(15)).unwrap();
    let cancellation = w
        .cancel_budget_commitment(cancel(
            "cancel",
            TREASURY,
            commitment.id,
            15,
            PersonId(1),
            true,
        ))
        .unwrap();
    assert_eq!(w.economy().ledger.len(), ledger + 1);
    let release = w
        .economy()
        .ledger
        .iter()
        .find(|entry| entry.id == cancellation.released_ledger)
        .unwrap();
    assert_eq!(
        (release.from, release.to, release.quantity),
        (Some(SOURCE), Some(SOURCE), q(30))
    );
    assert_eq!(release.movement, LedgerMovement::BucketMovement);
    assert_eq!(release.operation, "release");
    assert!(w.economy().reservations.is_empty());
    assert!(w.budget_settlements().is_empty());
    assert_eq!(bucket_total(&w, SOURCE), 100);
    let restored = view(&w, line.id);
    assert_eq!(restored.outstanding, Quantity::ZERO);
    assert_eq!(restored.spent, Quantity::ZERO);
    assert_eq!(restored.remaining, q(30));

    // Restored headroom is genuinely reusable.
    let again = w
        .commit_budget_expense(commit("again", line.id, BENEFICIARY, 30, 15))
        .unwrap();
    assert_eq!(view(&w, line.id).remaining, Quantity::ZERO);

    // A restoring line rejects the contradictory non-restoring request.
    let before = w.clone();
    assert!(
        w.cancel_budget_commitment(cancel("bad", TREASURY, again.id, 15, PersonId(1), false))
            .is_err()
    );
    assert_eq!(w, before);
}

#[test]
fn require_reauthorization_burns_headroom_without_destroying_money() {
    let mut w = fixture(100);
    let mut first = authorization("first", 30);
    first.cancellation_policy = BudgetCancellationPolicy::RequireReauthorization;
    let mut second = authorization("second", 30);
    second.cancellation_policy = BudgetCancellationPolicy::RequireReauthorization;
    let first = w.authorize_budget(first).unwrap();
    let second = w.authorize_budget(second).unwrap();
    let a = w
        .commit_budget_expense(commit("a", first.id, BENEFICIARY, 30, 5))
        .unwrap();
    let b = w
        .commit_budget_expense(commit("b", second.id, BENEFICIARY, 30, 5))
        .unwrap();
    w.set_tick(Tick::new(15)).unwrap();
    let cancellation = w
        .cancel_budget_commitment(cancel("cancel-a", TREASURY, a.id, 15, PersonId(1), false))
        .unwrap();
    assert!(!cancellation.input.restore_headroom);

    // Money is returned to the account; only the authorization is consumed.
    assert_eq!(bucket_total(&w, SOURCE), 100);
    assert_eq!(
        w.economy().try_balance(SOURCE, MONEY).unwrap().available,
        q(70)
    );
    assert_eq!(
        w.economy().try_balance(SOURCE, MONEY).unwrap().reserved,
        q(30)
    );
    assert!(w.economy().reservations.contains_key(&b.reservation));
    assert!(w.budget_settlements().is_empty());
    let burned = view(&w, first.id);
    assert_eq!(burned.outstanding, Quantity::ZERO);
    assert_eq!(burned.spent, Quantity::ZERO);
    assert_eq!(burned.remaining, Quantity::ZERO);

    let before = w.clone();
    assert!(
        w.commit_budget_expense(commit("over", first.id, BENEFICIARY, 1, 15))
            .is_err()
    );
    assert_eq!(w, before);

    // A non-restoring line rejects the contradictory restoring request, then
    // still accepts the policy-consistent one.
    assert!(
        w.cancel_budget_commitment(cancel("bad", TREASURY, b.id, 15, PersonId(1), true))
            .is_err()
    );
    assert_eq!(w, before);
    w.cancel_budget_commitment(cancel("cancel-b", TREASURY, b.id, 15, PersonId(1), false))
        .unwrap();
    assert_eq!(bucket_total(&w, SOURCE), 100);
    assert!(w.economy().reservations.is_empty());
}

#[test]
fn authorized_decision_accepts_either_choice_only_with_current_owner_governance() {
    let mut w = fixture(100);
    let mut request = authorization("line", 60);
    request.cancellation_policy = BudgetCancellationPolicy::AuthorizedDecision;
    let line = w.authorize_budget(request).unwrap();
    let a = w
        .commit_budget_expense(commit("a", line.id, BENEFICIARY, 20, 5))
        .unwrap();
    let b = w
        .commit_budget_expense(commit("b", line.id, BENEFICIARY, 20, 5))
        .unwrap();
    w.set_tick(Tick::new(15)).unwrap();

    // The authorized person may restore headroom.
    w.cancel_budget_commitment(cancel("restore", TREASURY, a.id, 15, PersonId(1), true))
        .unwrap();
    assert_eq!(view(&w, line.id).remaining, q(40));

    // Or burn it, without moving any money.
    w.cancel_budget_commitment(cancel("burn", TREASURY, b.id, 15, PersonId(1), false))
        .unwrap();
    let burned = view(&w, line.id);
    assert_eq!(burned.outstanding, Quantity::ZERO);
    assert_eq!(burned.spent, Quantity::ZERO);
    assert_eq!(burned.remaining, q(40));
    assert_eq!(bucket_total(&w, SOURCE), 100);

    // Delegation does not replace governance: a foreign or unknown actor fails.
    let c = w
        .commit_budget_expense(commit("c", line.id, BENEFICIARY, 10, 15))
        .unwrap();
    let before = w.clone();
    assert!(
        w.cancel_budget_commitment(cancel("foreign", TREASURY, c.id, 15, PersonId(2), true))
            .is_err()
    );
    assert_eq!(w, before);
    assert!(
        w.cancel_budget_commitment(cancel("unknown", TREASURY, c.id, 15, PersonId(99), true))
            .is_err()
    );
    assert_eq!(w, before);
    w.cancel_budget_commitment(cancel("own", TREASURY, c.id, 15, PersonId(1), true))
        .unwrap();
}

#[test]
fn expired_line_still_cancels_but_a_foreign_organization_cannot() {
    // Abandonment normally surfaces after the line stopped accepting commitments.
    let mut w = fixture(100);
    let mut request = authorization("line", 30);
    request.valid_until = Some(Tick::new(25));
    let line = w.authorize_budget(request).unwrap();
    let commitment = w
        .commit_budget_expense(commit("commit", line.id, BENEFICIARY, 30, 5))
        .unwrap();
    w.set_tick(Tick::new(40)).unwrap();
    let cancellation = w
        .cancel_budget_commitment(cancel(
            "cancel",
            TREASURY,
            commitment.id,
            40,
            PersonId(1),
            true,
        ))
        .unwrap();
    assert_eq!(cancellation.amount, q(30));
    assert!(w.economy().reservations.is_empty());
    assert_eq!(bucket_total(&w, SOURCE), 100);

    // An organization that does not own the account cannot release its stock.
    let mut w = fixture(100);
    let line = w.authorize_budget(authorization("line", 30)).unwrap();
    let commitment = w
        .commit_budget_expense(commit("commit", line.id, BENEFICIARY, 30, 5))
        .unwrap();
    w.set_tick(Tick::new(15)).unwrap();
    let before = w.clone();
    assert!(
        w.cancel_budget_commitment(cancel(
            "foreign",
            COURT,
            commitment.id,
            15,
            PersonId(2),
            true
        ))
        .is_err()
    );
    assert_eq!(w, before);
    assert!(
        w.economy()
            .reservations
            .contains_key(&commitment.reservation)
    );
}

#[test]
fn post_merge_successor_cancellation_requires_lifecycle_novation() {
    let mut w = fixture(100);
    let line = w.authorize_budget(authorization("line", 30)).unwrap();
    let commitment = w
        .commit_budget_expense(commit("commit", line.id, BENEFICIARY, 30, 5))
        .unwrap();

    let mut request = LifecycleRequest::merge(TREASURY, COURT, PersonId(2), Tick::new(5));
    request.source_authorization.actor = PersonId(1);
    w.merge_organizations(request).unwrap();
    assert_eq!(
        w.economy().account(SOURCE).unwrap().owner,
        AccountOwner::Organization(COURT)
    );
    w.set_tick(Tick::new(15)).unwrap();

    // Settlement stays bound to the recorded owner: no historical authority and
    // no implicit re-parenting of the standing commitment.
    let before = w.clone();
    assert_eq!(
        w.settle_budget_expense(settle("pay", commitment.id, 15)),
        Err(WorldError::InvalidBinding)
    );
    assert_eq!(w, before);
    // Nothing was voided automatically, so the earmark still holds real stock.
    assert!(
        w.economy()
            .reservations
            .contains_key(&commitment.reservation)
    );
    assert_eq!(w.budget_commitments().len(), 1);
    let drifted = view(&w, line.id);
    assert_eq!(drifted.outstanding, q(30));

    // The dissolved historical owner cannot reach the successor account.
    assert!(
        w.cancel_budget_commitment(cancel(
            "old",
            TREASURY,
            commitment.id,
            15,
            PersonId(1),
            true
        ))
        .is_err()
    );
    assert_eq!(w, before);

    // The current owner, authorized by its own governance, releases the stock.
    let cancellation = w
        .cancel_budget_commitment(cancel("new", COURT, commitment.id, 15, PersonId(2), true))
        .unwrap();
    assert_eq!(cancellation.owner, AccountOwner::Organization(COURT));
    assert_eq!(
        cancellation.commitment_owner,
        AccountOwner::Organization(TREASURY)
    );
    assert!(w.economy().reservations.is_empty());
    assert_eq!(bucket_total(&w, SOURCE), 100);

    let loaded = serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap();
    assert_eq!(loaded, w);

    // Claiming the dissolved owner in the record, with a matching phase copy,
    // is rejected even though the journal is internally consistent.
    let mut forged_record: BudgetCancellation = cancellation;
    forged_record.owner = AccountOwner::Organization(TREASURY);
    let mut forged = serde_json::to_value(&w).unwrap();
    let index = usize::try_from(forged_record.id.0 - 1).unwrap();
    forged["finance"]["budgets"]["cancellations"][index] =
        serde_json::to_value(&forged_record).unwrap();
    forged["institutions"]["history"][forged_record.phase_history_index] =
        serde_json::json!(format!(
            "world_finance_phase:{}",
            serde_json::to_string(&forged_record).unwrap(),
        ));
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn budget_replays_are_idempotent_and_input_conflicts_are_rejected() {
    let mut w = fixture(100);
    let line = w.authorize_budget(authorization("line", 30)).unwrap();
    let commitment = w
        .commit_budget_expense(commit("commit", line.id, BENEFICIARY, 30, 5))
        .unwrap();
    w.set_tick(Tick::new(15)).unwrap();
    let request = cancel("cancel", TREASURY, commitment.id, 15, PersonId(1), true);
    let cancellation = w.cancel_budget_commitment(request.clone()).unwrap();

    let settled = w.clone();
    assert_eq!(
        w.cancel_budget_commitment(request),
        Ok(cancellation.clone())
    );
    assert_eq!(w, settled);

    // Late replay after the clock advanced still returns the original result.
    w.set_tick(Tick::new(25)).unwrap();
    let advanced = w.clone();
    assert_eq!(
        w.cancel_budget_commitment(cancel(
            "cancel",
            TREASURY,
            commitment.id,
            15,
            PersonId(1),
            true
        )),
        Ok(cancellation)
    );
    assert_eq!(w, advanced);

    let before = w.clone();
    assert_eq!(
        w.cancel_budget_commitment(cancel(
            "again",
            TREASURY,
            commitment.id,
            25,
            PersonId(1),
            true
        )),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(w, before);
    assert!(
        w.settle_budget_expense(settle("pay", commitment.id, 25))
            .is_err()
    );
    assert_eq!(w, before);

    // Same input id with a changed payload is a conflict, not a new record.
    let mut changed = cancel("cancel", TREASURY, commitment.id, 25, PersonId(1), true);
    changed.cause = "different cause".into();
    assert_eq!(
        w.cancel_budget_commitment(changed),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(w, before);

    // Grants and budget commands share one finance input namespace.
    let mut w = fixture(100);
    w.register_funding(grant("shared")).unwrap();
    let mut collision = authorization("shared", 30);
    collision.input_id = "shared".into();
    let before = w.clone();
    assert_eq!(
        w.authorize_budget(collision),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(w, before);
    let mut w = fixture(100);
    w.authorize_budget(authorization("shared", 30)).unwrap();
    let mut reverse = grant("shared");
    reverse.amount_per_period = q(10);
    let before = w.clone();
    assert_eq!(
        w.register_funding(reverse),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(w, before);
}

#[test]
fn budget_future_or_mismatched_settlement_witnesses_with_matching_phase_copies_are_rejected() {
    let mut w = fixture(100);
    let line = w.authorize_budget(authorization("line", 30)).unwrap();
    let commitment = w
        .commit_budget_expense(commit("commit", line.id, BENEFICIARY, 30, 5))
        .unwrap();
    w.set_tick(Tick::new(15)).unwrap();
    let receipt = w
        .settle_budget_expense(settle("pay", commitment.id, 15))
        .unwrap();

    // A settlement dated after the canonical clock, with the ledger and the
    // phase marker rewritten coherently.
    let mut future = receipt.clone();
    future.tick = Tick::new(16);
    future.input.tick = Tick::new(16);
    let mut forged = serde_json::to_value(&w).unwrap();
    let index = usize::try_from(receipt.sequence - 1).unwrap();
    forged["finance"]["budgets"]["settlements"][index] = serde_json::to_value(&future).unwrap();
    forged["institutions"]["history"][receipt.phase_history_index] = serde_json::json!(format!(
        "world_finance_phase:{}",
        serde_json::to_string(&future).unwrap(),
    ));
    for id in [receipt.release_ledger, receipt.transfer_ledger] {
        let entry = forged["economy"]["ledger"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|entry| entry["id"] == serde_json::to_value(id).unwrap())
            .unwrap();
        entry["tick"] = serde_json::to_value(future.tick).unwrap();
    }
    serde_json::from_value::<Economy>(forged["economy"].clone()).unwrap();
    assert!(serde_json::from_value::<World>(forged).is_err());

    // Swapped release/transfer witnesses leave the ledger untouched and still
    // must not become a valid payment record.
    let mut swapped = receipt;
    std::mem::swap(&mut swapped.release_ledger, &mut swapped.transfer_ledger);
    let mut forged = serde_json::to_value(&w).unwrap();
    let index = usize::try_from(swapped.sequence - 1).unwrap();
    forged["finance"]["budgets"]["settlements"][index] = serde_json::to_value(&swapped).unwrap();
    forged["institutions"]["history"][swapped.phase_history_index] = serde_json::json!(format!(
        "world_finance_phase:{}",
        serde_json::to_string(&swapped).unwrap(),
    ));
    serde_json::from_value::<Economy>(forged["economy"].clone()).unwrap();
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn budget_reservations_must_close_exactly_over_outstanding_commitments() {
    let mut w = fixture(100);
    let line = w.authorize_budget(authorization("line", 30)).unwrap();
    let commitment = w
        .commit_budget_expense(commit("commit", line.id, BENEFICIARY, 30, 5))
        .unwrap();
    let snapshot = serde_json::to_value(&w).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(snapshot.clone()).unwrap(),
        w
    );

    // (a) the commitment record is erased while its finance reservation stays:
    // standalone Economy validation still accepts the orphan reservation.
    let mut orphan = snapshot.clone();
    orphan["finance"]["budgets"]["commitments"] = serde_json::json!([]);
    orphan["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .remove(commitment.phase_history_index);
    serde_json::from_value::<Economy>(orphan["economy"].clone()).unwrap();
    assert_eq!(
        orphan["economy"]["reservations"].as_object().unwrap().len(),
        1
    );
    assert!(serde_json::from_value::<World>(orphan).is_err());

    // (b) an outstanding commitment naming a reservation that does not exist.
    let mut dangling = snapshot.clone();
    let mut record = commitment.clone();
    record.reservation = fde_core::economy::ReservationId(999);
    dangling["finance"]["budgets"]["commitments"][0] = serde_json::to_value(&record).unwrap();
    dangling["institutions"]["history"][record.phase_history_index] = serde_json::json!(format!(
        "world_finance_phase:{}",
        serde_json::to_string(&record).unwrap(),
    ));
    serde_json::from_value::<Economy>(dangling["economy"].clone()).unwrap();
    assert!(serde_json::from_value::<World>(dangling).is_err());
}

#[test]
fn schema_seven_requires_the_budget_journal_and_retains_earlier_witnesses() {
    let w = fixture(100);
    let snapshot = serde_json::to_value(&w).unwrap();
    assert_eq!(snapshot["schema_version"], World::SCHEMA_VERSION);
    assert!(snapshot["finance"]["budgets"].is_object());
    let mut schema_seven = snapshot.clone();
    schema_seven["schema_version"] = serde_json::json!(7);
    assert_eq!(serde_json::from_value::<World>(schema_seven).unwrap(), w);
    for schema in [7, World::SCHEMA_VERSION] {
        for null in [false, true] {
            let mut forged = snapshot.clone();
            forged["schema_version"] = serde_json::json!(schema);
            if null {
                forged["finance"]["budgets"] = serde_json::Value::Null;
            } else {
                forged["finance"].as_object_mut().unwrap().remove("budgets");
            }
            assert!(serde_json::from_value::<World>(forged).is_err());
        }
    }

    // Genuine schema-6 saves predate the budget journal and still load.
    let mut legacy = snapshot.clone();
    legacy["schema_version"] = serde_json::json!(6);
    legacy["finance"].as_object_mut().unwrap().remove("budgets");
    assert_eq!(serde_json::from_value::<World>(legacy.clone()).unwrap(), w);
    // ...but schema 6 already requires the finance journal.
    let mut no_finance = legacy.clone();
    no_finance.as_object_mut().unwrap().remove("finance");
    assert!(serde_json::from_value::<World>(no_finance).is_err());

    // Schema 5 requires the contract journal, and no longer the finance one.
    let mut v5 = legacy.clone();
    v5["schema_version"] = serde_json::json!(5);
    assert!(serde_json::from_value::<World>(v5.clone()).is_ok());
    v5.as_object_mut().unwrap().remove("contract_journal");
    assert!(serde_json::from_value::<World>(v5).is_err());

    // Schema 4 requires the logistics bootstrap.
    let mut v4 = legacy;
    v4["schema_version"] = serde_json::json!(4);
    v4.as_object_mut().unwrap().remove("contract_journal");
    assert!(serde_json::from_value::<World>(v4.clone()).is_ok());
    v4.as_object_mut().unwrap().remove("logistics");
    assert!(serde_json::from_value::<World>(v4).is_err());
}

#[test]
fn cancellation_follows_council_votes_not_only_the_named_actor() {
    let base = fixture(100);
    let mut people = base.people().clone();
    let mut councillor = Individual::new(PersonId(4), "councillor");
    councillor.relations.membership = Some(TREASURY);
    people.insert(councillor.id, councillor);
    let mut institutions = base.institutions().clone();
    let treasury = institutions.organizations.get_mut(&TREASURY).unwrap();
    treasury.governance = GovernancePolicy::Council {
        quorum: 2,
        majority: 2,
    };
    treasury.add_member(PersonId(4), Tick::ZERO).unwrap();
    let mut w = World::new(
        Tick::new(5),
        people,
        base.economy().clone(),
        institutions,
        base.justice().clone(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    let ballots = vec![(PersonId(1), true, 1), (PersonId(4), true, 1)];
    let mut request = authorization("council-budget", 30);
    request.cancellation_policy = BudgetCancellationPolicy::AuthorizedDecision;
    let before = w.clone();
    assert!(w.authorize_budget(request.clone()).is_err());
    assert_eq!(w, before);
    request.authorization.votes = ballots.clone();
    let line = w.authorize_budget(request).unwrap();
    let commitment = w
        .commit_budget_expense(commit("commit", line.id, BENEFICIARY, 30, 5))
        .unwrap();
    let mut decision = cancel("cancel", TREASURY, commitment.id, 5, PersonId(1), true);
    let before = w.clone();
    assert!(w.cancel_budget_commitment(decision.clone()).is_err());
    assert_eq!(w, before);
    decision.authorization.votes = ballots;
    let receipt = w.cancel_budget_commitment(decision).unwrap();
    assert!(receipt.consent.decision.allowed);
    assert_eq!(receipt.consent.decision.yes_weight, 2);
    assert_eq!(view(&w, line.id).remaining, q(30));
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn grant_settlement_rejects_input_ids_from_every_budget_command() {
    let mut w = fixture(100);
    let obligation = w.register_funding(grant("grant")).unwrap();
    let line = w.authorize_budget(authorization("line", 60)).unwrap();
    let paid = w
        .commit_budget_expense(commit("hold", line.id, BENEFICIARY, 20, 5))
        .unwrap();
    w.settle_budget_expense(settle("budget-pay", paid.id, 5))
        .unwrap();
    let cancelled = w
        .commit_budget_expense(commit("hold2", line.id, BENEFICIARY, 20, 5))
        .unwrap();
    w.cancel_budget_commitment(cancel(
        "budget-cancel",
        TREASURY,
        cancelled.id,
        5,
        PersonId(1),
        true,
    ))
    .unwrap();
    w.set_tick(Tick::new(15)).unwrap();
    for input_id in ["line", "hold", "budget-pay", "hold2", "budget-cancel"] {
        let before = w.clone();
        assert_eq!(
            w.settle_funding(fde_core::world::FundingSettlementRequest {
                input_id: input_id.into(),
                obligation: obligation.id,
                tick: Tick::new(15),
            }),
            Err(WorldError::ConflictingInput)
        );
        assert_eq!(w, before);
    }
    w.settle_funding(fde_core::world::FundingSettlementRequest {
        input_id: "new-payment".into(),
        obligation: obligation.id,
        tick: Tick::new(15),
    })
    .unwrap();
}

#[test]
fn successor_cannot_commit_against_a_historical_owners_budget_on_ingress() {
    let mut w = fixture(100);
    let line = w.authorize_budget(authorization("line", 30)).unwrap();
    let mut merger = LifecycleRequest::merge(TREASURY, COURT, PersonId(2), Tick::new(5));
    merger.source_authorization.actor = PersonId(1);
    w.merge_organizations(merger).unwrap();
    w.set_tick(Tick::new(15)).unwrap();
    let request = commit("unauthorized-inheritance", line.id, BENEFICIARY, 30, 15);
    let before = w.clone();
    assert_eq!(
        w.commit_budget_expense(request.clone()),
        Err(WorldError::InvalidBinding)
    );
    assert_eq!(w, before);

    let mut economy = w.economy().clone();
    let ledger_before = economy.ledger.last().unwrap().id.0;
    let reservation = economy
        .reserve(
            SOURCE,
            MONEY,
            q(30),
            "world_finance_budget:1:1",
            Tick::new(15),
        )
        .unwrap();
    let phase = w.institutions().history.len();
    let record = fde_core::world::BudgetCommitment {
        id: BudgetCommitmentId(1),
        input: request,
        owner: AccountOwner::Organization(COURT),
        payee_owner: AccountOwner::Organization(COURT),
        reservation,
        reserve_ledger: economy.ledger.last().unwrap().id,
        ledger_before,
        tick: Tick::new(15),
        ownership_sequence: economy
            .ownership_history
            .values()
            .flatten()
            .map(|event| event.sequence)
            .max()
            .unwrap(),
        rules_revision: w.rules_history().last().unwrap().revision,
        phase_history_index: phase,
    };
    let mut forged = serde_json::to_value(&w).unwrap();
    forged["economy"] = serde_json::to_value(&economy).unwrap();
    forged["finance"]["budgets"]["commitments"] = serde_json::json!([record]);
    forged["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!(format!(
            "world_finance_phase:{}",
            serde_json::to_string(&record).unwrap(),
        )));
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn terminal_budget_commitments_cannot_reuse_a_historical_reservation_id() {
    let mut w = fixture(100);
    let line = w.authorize_budget(authorization("line", 60)).unwrap();
    let first = w
        .commit_budget_expense(commit("first", line.id, BENEFICIARY, 20, 5))
        .unwrap();
    w.settle_budget_expense(settle("pay-first", first.id, 5))
        .unwrap();
    let mut second = w
        .commit_budget_expense(commit("second", line.id, BENEFICIARY, 20, 5))
        .unwrap();
    let mut payment = w
        .settle_budget_expense(settle("pay-second", second.id, 5))
        .unwrap();
    assert_ne!(first.reservation, second.reservation);
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
    second.reservation = first.reservation;
    payment.reservation = first.reservation;
    let mut forged = serde_json::to_value(&w).unwrap();
    forged["finance"]["budgets"]["commitments"][1] = serde_json::to_value(&second).unwrap();
    forged["finance"]["budgets"]["settlements"][1] = serde_json::to_value(&payment).unwrap();
    for (phase, record) in [
        (
            second.phase_history_index,
            serde_json::to_string(&second).unwrap(),
        ),
        (
            payment.phase_history_index,
            serde_json::to_string(&payment).unwrap(),
        ),
    ] {
        forged["institutions"]["history"][phase] =
            serde_json::json!(format!("world_finance_phase:{record}"));
    }
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn split_and_mixed_split_merge_successors_can_release_inherited_earmarks() {
    for merge_after_split in [false, true] {
        let base = fixture(100);
        let mut people = base.people().clone();
        let mut institutions = base.institutions().clone();
        for id in [PersonId(4), PersonId(5)] {
            let mut member = Individual::new(id, "splinter member");
            member.relations.membership = Some(TREASURY);
            people.insert(id, member);
            institutions
                .organizations
                .get_mut(&TREASURY)
                .unwrap()
                .add_member(id, Tick::ZERO)
                .unwrap();
        }
        let mut w = World::new(
            Tick::new(5),
            people,
            base.economy().clone(),
            institutions,
            base.justice().clone(),
            ActionTemplateConfig {
                version: 1,
                templates: vec![],
            },
            DecisionConfig::default(),
        )
        .unwrap();
        let line = w.authorize_budget(authorization("line", 30)).unwrap();
        let commitment = w
            .commit_budget_expense(commit("hold", line.id, BENEFICIARY, 30, 5))
            .unwrap();
        let target = OrganizationId(40);
        let receipt = w
            .split_organization(fde_core::world::OrganizationSplitRequest {
                source: TREASURY,
                target,
                name: "Splinter".into(),
                target_governance: GovernancePolicy::Decentralized { local_limit: 1_000 },
                target_office_id: None,
                leader: PersonId(4),
                members: vec![PersonId(4), PersonId(5)],
                accounts: vec![SOURCE],
                offices: vec![],
                authorization: AuthorizationRequest {
                    actor: PersonId(1),
                    local_scope: true,
                    amount: 0,
                    tick: Tick::new(5),
                    votes: vec![],
                },
                tick: Tick::new(5),
            })
            .unwrap();
        assert_eq!(receipt.outcome, fde_core::world::SplitOutcome::Split);
        let (owner, actor) = if merge_after_split {
            let mut merger = LifecycleRequest::merge(target, COURT, PersonId(2), Tick::new(5));
            merger.source_authorization.actor = PersonId(4);
            w.merge_organizations(merger).unwrap();
            (COURT, PersonId(2))
        } else {
            (target, PersonId(4))
        };
        let mut w: World = serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
        let before = w.clone();
        assert_eq!(
            w.settle_budget_expense(settle("pay", commitment.id, 5)),
            Err(WorldError::InvalidBinding)
        );
        assert_eq!(w, before);
        assert!(
            w.cancel_budget_commitment(cancel(
                "old-owner",
                TREASURY,
                commitment.id,
                5,
                PersonId(1),
                true,
            ))
            .is_err()
        );
        assert_eq!(w, before);
        let released = w
            .cancel_budget_commitment(cancel("release", owner, commitment.id, 5, actor, true))
            .unwrap();
        assert_eq!(released.owner, AccountOwner::Organization(owner));
        assert!(w.economy().reservations.is_empty());
        let balance = w.economy().try_balance(SOURCE, MONEY).unwrap();
        assert_eq!(
            (balance.available, balance.reserved),
            (q(100), Quantity::ZERO)
        );
        assert_eq!(
            serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
            w
        );
    }
}

#[test]
fn budget_commitment_ingress_checks_location_and_input_identity() {
    let base = fixture(100);
    let mut economy = base.economy().clone();
    economy.accounts.get_mut(&JUDGE_ACCOUNT).unwrap().location =
        Some(fde_core::economy::StockLocation(9));
    let mut w = World::new(
        Tick::new(5),
        base.people().clone(),
        economy,
        base.institutions().clone(),
        base.justice().clone(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    let line = w.authorize_budget(authorization("line", 30)).unwrap();
    let commitment = w
        .commit_budget_expense(commit("hold", line.id, BENEFICIARY, 20, 5))
        .unwrap();
    let before = w.clone();
    assert_eq!(
        w.commit_budget_expense(commit("remote", line.id, JUDGE_ACCOUNT, 10, 5)),
        Err(WorldError::InvalidBinding)
    );
    assert_eq!(w, before);
    let mut rejected = Vec::new();
    for remote in [false, true] {
        let mut record = commitment.clone();
        if remote {
            record.input.payee = JUDGE_ACCOUNT;
            record.payee_owner = AccountOwner::Person(PersonId(3));
        } else {
            record.input.input_id.clear();
        }
        let mut forged = serde_json::to_value(&w).unwrap();
        forged["finance"]["budgets"]["commitments"][0] = serde_json::to_value(&record).unwrap();
        forged["institutions"]["history"][record.phase_history_index] = serde_json::json!(format!(
            "world_finance_phase:{}",
            serde_json::to_string(&record).unwrap(),
        ));
        serde_json::from_value::<Economy>(forged["economy"].clone()).unwrap();
        rejected.push(serde_json::from_value::<World>(forged).is_err());
    }
    assert_eq!(rejected, vec![true, true]);
}
