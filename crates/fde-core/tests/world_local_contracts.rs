//! World-level local (co-located, non-shipping) recurring supply contracts.
//!
//! These tests pin the hostile-ingress behaviour of `CreateLocal`,
//! `SettleLocalPeriod`, `CancelLocal` and `due_local_contract_periods`: real
//! Economy reservations and ledger rows, a settlement branch re-derived from the
//! historical ledger instead of the receipt, and atomic rejection of no-ops.

use std::collections::BTreeMap;

use fde_core::{
    economy::{
        AccountId, AccountOwner, ContractEventKind, ContractId, Economy, LateTerms, LedgerEntry,
        ReservationId, RouteSummary, ShortCause, ShortSide, Shortfall, StockLocation,
    },
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        ContractCommand, ContractInput, ContractReceipt, LifeChange, RouteAvailability,
        RouteEvidence, StatusObservation, World, WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::json;

const CUSTOMER: AccountId = AccountId(1);
const PROVIDER: AccountId = AccountId(2);
const WORKER: AccountId = AccountId(3);
const HEAD_A: AccountId = AccountId(4);
const HEAD_B: AccountId = AccountId(5);
const FAR: AccountId = AccountId(6);
const ESCROW: AccountId = AccountId(7);
const MONEY: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
const ORG1: AccountOwner = AccountOwner::Organization(OrganizationId(1));
const ORG2: AccountOwner = AccountOwner::Organization(OrganizationId(2));
const WORKER_OWNER: AccountOwner = AccountOwner::Person(PersonId(1));
const ORG1_ID: u64 = 1;
const ORG2_ID: u64 = 2;

fn q(value: i64) -> Quantity {
    Quantity::from_scaled(value).unwrap()
}

fn owner(account: AccountId) -> AccountOwner {
    match account.0 {
        3 => WORKER_OWNER,
        1 | 4 => ORG1,
        _ => ORG2,
    }
}

fn base() -> Economy {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(MONEY, "credits"), (FOOD, "food")] {
        let mut resource = ResourceDefinition::stock(id, name, "goods", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    for (who, location) in [
        (ORG1, Some(1)),
        (ORG2, Some(1)),
        (WORKER_OWNER, Some(1)),
        (ORG1, None),
        (ORG2, None),
        (ORG2, Some(2)),
        (ORG2, Some(1)),
    ] {
        economy
            .create_account(who, location.map(StockLocation))
            .unwrap();
    }
    economy
}

fn fund(economy: &mut Economy, items: &[(AccountId, ResourceId, i64)]) {
    for (account, resource, amount) in items {
        economy
            .initialize(*account, *resource, q(*amount), "stock")
            .unwrap();
    }
}

fn standard(economy: &mut Economy) {
    fund(
        economy,
        &[
            (PROVIDER, FOOD, 10),
            (CUSTOMER, MONEY, 10),
            (HEAD_A, MONEY, 5),
            (HEAD_B, FOOD, 5),
            (ESCROW, MONEY, 5),
        ],
    );
}

fn lean(economy: &mut Economy) {
    fund(economy, &[(PROVIDER, FOOD, 1), (CUSTOMER, MONEY, 10)]);
}

fn assemble(tick: u64, economy: Economy) -> World {
    let organizations = [1, 2].map(|id| {
        let policy = GovernancePolicy::Decentralized { local_limit: 1 };
        Organization::new(OrganizationId(id), format!("Organization {id}"), policy).unwrap()
    });
    let people = BTreeMap::from([(PersonId(1), Individual::new(PersonId(1), "Worker"))]);
    World::new(
        Tick::new(tick),
        people,
        economy,
        Institutions::new(organizations).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap()
}

fn world(prepare: impl FnOnce(&mut Economy)) -> World {
    let mut economy = base();
    prepare(&mut economy);
    assemble(0, economy)
}

fn input(id: &str, at: u64, command: ContractCommand) -> ContractInput {
    ContractInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

fn local_by(
    id: &str,
    by: (AccountOwner, AccountOwner),
    (customer, provider): (AccountId, AccountId),
    (qty, wage, period_ticks): (i64, i64, u64),
) -> ContractInput {
    input(
        id,
        0,
        ContractCommand::CreateLocal {
            customer_by: by.0,
            provider_by: by.1,
            customer,
            provider,
            resource: if qty == 0 { MONEY } else { FOOD },
            payment_resource: MONEY,
            quantity_per_period: q(qty),
            wage_per_period: q(wage),
            period_ticks,
            late: None,
        },
    )
}

fn local(id: &str, customer: AccountId, provider: AccountId, qty: i64, wage: i64) -> ContractInput {
    let by = (owner(customer), owner(provider));
    local_by(id, by, (customer, provider), (qty, wage, 10))
}

fn settle(id: &str, at: u64, contract: ContractId) -> ContractInput {
    input(id, at, ContractCommand::SettleLocalPeriod { contract })
}

fn cancel(id: &str, at: u64, by: AccountOwner, contract: ContractId) -> ContractInput {
    input(id, at, ContractCommand::CancelLocal { by, contract })
}

fn rows<T>(w: &World, r: &ContractReceipt, f: impl Fn(&LedgerEntry) -> T) -> Vec<T> {
    let ledger = &w.economy().ledger;
    r.ledger_ids
        .iter()
        .map(|id| f(ledger.iter().find(|entry| entry.id == *id).unwrap()))
        .collect()
}

fn causes(w: &World, r: &ContractReceipt) -> Vec<String> {
    rows(w, r, |entry| entry.cause.clone())
}

fn ops(w: &World, r: &ContractReceipt) -> Vec<String> {
    rows(w, r, |entry| entry.operation.clone())
}

fn bal(w: &World, account: AccountId, resource: ResourceId) -> (i64, i64) {
    let b = w.economy().try_balance(account, resource).unwrap();
    (b.available.scaled(), b.reserved.scaled())
}

fn total(w: &World, resource: ResourceId) -> i64 {
    let balances = w
        .economy()
        .accounts
        .values()
        .filter_map(|a| a.balances.get(&resource));
    balances
        .map(|b| b.available.scaled() + b.reserved.scaled())
        .sum()
}

fn at(w: &mut World, tick: u64) {
    w.set_tick(Tick::new(tick)).unwrap();
}

/// Move one organization's cached `resources` total, mirroring a real balance
/// change. Used by incoherence tests that must isolate one remaining defect.
fn shift_resources(world: &mut serde_json::Value, org: u64, resource: ResourceId, delta: i64) {
    let entries = world
        .pointer_mut(&format!("/institutions/organizations/{org}/resources"))
        .expect("organization resources")
        .as_array_mut()
        .unwrap();
    if let Some(entry) = entries
        .iter_mut()
        .find(|entry| entry[0] == json!(resource.0))
    {
        let current = entry[1].as_i64().unwrap();
        let next = current + delta;
        if next == 0 {
            let index = entries
                .iter()
                .position(|entry| entry[0] == json!(resource.0))
                .unwrap();
            entries.remove(index);
        } else {
            entry[1] = json!(next);
        }
        return;
    }
    entries.push(json!([resource.0, delta]));
    entries.sort_by_key(|entry| entry[0].as_u64());
}

fn reject(w: &mut World, rejected: ContractInput) {
    let before = w.clone();
    assert!(w.apply_contract(rejected).is_err());
    assert_eq!(*w, before);
}

fn rt(w: &World) -> World {
    serde_json::from_value(serde_json::to_value(w).unwrap()).unwrap()
}

fn create(w: &mut World, input: ContractInput) -> (ContractId, ContractReceipt) {
    let receipt = w.apply_contract(input).unwrap();
    (receipt.contract.unwrap(), receipt)
}

#[test]
fn wage_only_contract_pays_an_independent_person_each_period() {
    let mut w = world(standard);
    let money = total(&w, MONEY);
    let (id, made) = create(&mut w, local("c", CUSTOMER, WORKER, 0, 2));
    assert_eq!(made.reservation_ids.len(), 1, "no goods hold for wage-only");
    assert_eq!(causes(&w, &made), ["contract_payment"]);
    assert_eq!(ops(&w, &made), ["reserve"]);
    assert_eq!(bal(&w, CUSTOMER, MONEY), (8, 2));
    at(&mut w, 10);
    assert_eq!(w.due_local_contract_periods(), vec![id]);
    let paid = w.apply_contract(settle("s1", 10, id)).unwrap();
    assert_eq!(
        causes(&w, &paid),
        ["contract_wage_payment", "contract_payment"]
    );
    assert_eq!(ops(&w, &paid), ["reserved_transfer", "reserve"]);
    assert_eq!(paid.reservation_ids.len(), 2);
    assert_eq!(paid.reservation_ids[0], made.reservation_ids[0]);
    assert_eq!(bal(&w, WORKER, MONEY), (2, 0));
    assert_eq!(bal(&w, CUSTOMER, MONEY), (6, 2));
    assert_eq!(total(&w, MONEY), money, "no money created");
    assert!(w.due_local_contract_periods().is_empty());
    reject(&mut w, settle("s2", 10, id));
    assert_eq!(rt(&w), w);
}

#[test]
fn headless_accounts_settle_goods_and_wages_in_reciprocal_directions() {
    let mut w = world(standard);
    let (id, _) = create(&mut w, local("c", HEAD_A, HEAD_B, 1, 2));
    assert_eq!(w.economy().accounts[&HEAD_A].location, None);
    at(&mut w, 10);
    let paid = w.apply_contract(settle("s", 10, id)).unwrap();
    let expected = [
        "contract_supply_delivery",
        "contract_wage_payment",
        "contract_supply",
        "contract_payment",
    ];
    assert_eq!(causes(&w, &paid), expected);
    assert_eq!(
        ops(&w, &paid),
        [
            "reserved_transfer",
            "reserved_transfer",
            "reserve",
            "reserve"
        ]
    );
    let flows = rows(&w, &paid, |e| (e.from, e.to, e.quantity.scaled()));
    assert_eq!(flows[0], (Some(HEAD_B), Some(HEAD_A), 1));
    assert_eq!(flows[1], (Some(HEAD_A), Some(HEAD_B), 2));
    assert_eq!(bal(&w, HEAD_A, FOOD), (1, 0));
    assert_eq!(bal(&w, HEAD_B, MONEY), (2, 0));
    assert_eq!(bal(&w, HEAD_B, FOOD), (3, 1));
    assert_eq!(bal(&w, HEAD_A, MONEY), (1, 2));
    assert_eq!(rt(&w), w);
}

#[test]
fn same_good_and_currency_funds_next_hold_from_wage_receipts() {
    let mut w = world(|e| fund(e, &[(PROVIDER, MONEY, 1), (CUSTOMER, MONEY, 10)]));
    let mut contract = local("c", CUSTOMER, PROVIDER, 1, 1);
    if let ContractCommand::CreateLocal { resource, .. } = &mut contract.command {
        *resource = MONEY;
    }
    let (id, _) = create(&mut w, contract);
    assert_eq!(bal(&w, PROVIDER, MONEY), (0, 1));
    at(&mut w, 10);
    w.apply_contract(settle("s", 10, id)).unwrap();
    let c = &w.economy().contracts[&id];
    assert!(
        c.active && !c.failed,
        "wage receipts fund the next goods hold"
    );
    assert!(c.goods_reservation.is_some() && c.payment_reservation.is_some());
    assert_eq!(bal(&w, PROVIDER, MONEY), (0, 1));
    assert_eq!(bal(&w, CUSTOMER, MONEY), (9, 1));
    assert_eq!(rt(&w), w);
}

#[test]
fn multi_period_jump_pays_every_elapsed_period_once() {
    let mut w = world(standard);
    let (id, _) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
    at(&mut w, 30);
    assert_eq!(w.due_local_contract_periods(), vec![id]);
    let paid = w.apply_contract(settle("s", 30, id)).unwrap();
    let expected = [
        "contract_catchup_supply",
        "contract_catchup_payment",
        "contract_supply_delivery",
        "contract_supply_delivery",
        "contract_wage_payment",
        "contract_wage_payment",
        "contract_supply",
        "contract_payment",
    ];
    assert_eq!(causes(&w, &paid), expected);
    let quantities = rows(&w, &paid, |e| e.quantity.scaled());
    assert_eq!(quantities, [2, 2, 1, 2, 1, 2, 1, 1]);
    let c = &w.economy().contracts[&id];
    assert_eq!(
        (c.last_paid_period, c.arrears, c.next_period),
        (Some(3), 0, 4)
    );
    assert_eq!(bal(&w, CUSTOMER, FOOD), (3, 0));
    assert_eq!(bal(&w, PROVIDER, MONEY), (3, 0));
    assert_eq!(bal(&w, PROVIDER, FOOD), (6, 1));
    assert_eq!(bal(&w, CUSTOMER, MONEY), (6, 1));
    reject(&mut w, settle("again", 30, id));
    assert_eq!(rt(&w), w);
}

#[test]
fn bootstrap_contract_with_real_arrears_is_caught_up_after_world_construction() {
    let mut economy = base();
    lean(&mut economy);
    let id = economy
        .create_contract(CUSTOMER, PROVIDER, FOOD, MONEY, q(1), q(1), 10, Tick::ZERO)
        .unwrap();
    assert!(!economy.settle_contract_period(id, Tick::new(20)).unwrap());
    assert_eq!(economy.contracts[&id].arrears, 2);
    fund(&mut economy, &[(PROVIDER, FOOD, 5)]);
    let mut w = assemble(20, economy);
    at(&mut w, 30);
    assert_eq!(w.due_local_contract_periods(), vec![id]);
    w.apply_contract(settle("s", 30, id)).unwrap();
    let c = &w.economy().contracts[&id];
    assert_eq!(
        (c.last_paid_period, c.arrears, c.next_period),
        (Some(3), 0, 4)
    );
    assert_eq!(bal(&w, CUSTOMER, FOOD), (3, 0));
    assert_eq!(bal(&w, PROVIDER, MONEY), (3, 0));
    assert_eq!(rt(&w), w);
}

#[test]
fn suspended_bootstrap_contract_accrues_nothing_and_can_be_cancelled() {
    let mut economy = base();
    standard(&mut economy);
    let id = economy
        .create_contract(CUSTOMER, PROVIDER, FOOD, MONEY, q(1), q(1), 10, Tick::ZERO)
        .unwrap();
    economy.suspend_contract(id, Tick::ZERO, "audit").unwrap();
    let mut w = assemble(0, economy);
    at(&mut w, 40);
    assert!(w.due_local_contract_periods().is_empty());
    reject(&mut w, settle("s", 40, id));
    let done = w.apply_contract(cancel("c", 40, ORG1, id)).unwrap();
    assert!(
        done.ledger_ids.is_empty(),
        "suspension already released the holds"
    );
    let c = &w.economy().contracts[&id];
    assert!((c.arrears, c.active, c.suspended) == (0, false, false));
    assert_eq!(rt(&w), w);
}

#[test]
fn unfunded_periods_record_arrears_and_cancel_captures_only_uncovered_periods() {
    let mut w = world(lean);
    let (id, _) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
    assert_eq!(bal(&w, PROVIDER, FOOD), (0, 1));
    at(&mut w, 20);
    assert_eq!(w.due_local_contract_periods(), vec![id]);
    let late = w.apply_contract(settle("s1", 20, id)).unwrap();
    assert!(late.ledger_ids.is_empty() && late.reservation_ids.is_empty());
    assert_eq!(late.contract_event_count, 1);
    let last = w.economy().contract_events.last().unwrap();
    assert_eq!(last.kind, ContractEventKind::Arrears);
    let c = &w.economy().contracts[&id];
    assert_eq!((c.arrears, c.next_period, c.active), (2, 3, true));
    assert_eq!(bal(&w, PROVIDER, FOOD), (0, 1), "standing holds are kept");
    reject(&mut w, settle("s2", 20, id));
    for (n, (tick, by, arrears, events)) in
        [(25, ORG1, 2, 1), (35, ORG2, 3, 2)].into_iter().enumerate()
    {
        let mut x = w.clone();
        at(&mut x, tick);
        reject(&mut x, cancel(&format!("bad{n}"), tick, WORKER_OWNER, id));
        let done = x
            .apply_contract(cancel(&format!("c{n}"), tick, by, id))
            .unwrap();
        assert_eq!(ops(&x, &done), ["release", "release"]);
        assert_eq!(done.reservation_ids.len(), 2);
        assert_eq!(done.contract_event_count, events);
        let c = &x.economy().contracts[&id];
        assert!(!c.active && !c.suspended && c.last_paid_period.is_none());
        assert_eq!(c.arrears, arrears);
        assert_eq!(bal(&x, PROVIDER, FOOD), (1, 0));
        assert_eq!(bal(&x, CUSTOMER, MONEY), (10, 0));
        reject(&mut x, cancel("again", tick, by, id));
        reject(&mut x, settle("s3", tick, id));
        assert_eq!(rt(&x), x);
    }
}

#[test]
fn funded_settlement_with_unfunded_next_period_fails_the_contract() {
    let mut w = world(lean);
    let (id, _) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
    at(&mut w, 10);
    let done = w.apply_contract(settle("s", 10, id)).unwrap();
    let expected = [
        "contract_supply_delivery",
        "contract_wage_payment",
        "contract_payment",
        "contract_payment",
    ];
    assert_eq!(causes(&w, &done), expected);
    assert_eq!(
        ops(&w, &done),
        [
            "reserved_transfer",
            "reserved_transfer",
            "reserve",
            "release"
        ]
    );
    assert_eq!(done.contract_event_count, 2);
    let c = &w.economy().contracts[&id];
    assert!(!c.active && c.failed && c.failure_cause.as_deref() == Some("next_period_unfunded"));
    assert!(c.goods_reservation.is_none() && c.payment_reservation.is_none());
    assert_eq!(bal(&w, CUSTOMER, FOOD), (1, 0));
    assert_eq!(bal(&w, PROVIDER, MONEY), (1, 0));
    assert_eq!(bal(&w, CUSTOMER, MONEY), (9, 0));
    assert!(w.due_local_contract_periods().is_empty());
    reject(&mut w, settle("again", 10, id));
    reject(&mut w, cancel("late", 10, ORG1, id));
    assert_eq!(rt(&w), w);
}

#[test]
fn invalid_local_commands_reject_atomically() {
    let mut w = world(standard);
    let (id, _) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
    let swapped = local_by("swap", (ORG2, ORG1), (CUSTOMER, PROVIDER), (1, 1, 10));
    let cases = [
        local("zero", CUSTOMER, PROVIDER, 0, 0),
        local_by("period", (ORG1, ORG2), (CUSTOMER, PROVIDER), (1, 1, 0)),
        local("same", CUSTOMER, CUSTOMER, 1, 1),
        local("far", CUSTOMER, FAR, 1, 1),
        local("none-vs-some", HEAD_A, PROVIDER, 1, 1),
        local("broke", CUSTOMER, PROVIDER, 1, 100),
        swapped,
        settle("ghost", 0, ContractId(99)),
        cancel("ghost-cancel", 0, ORG1, ContractId(99)),
        settle("not-due", 0, id),
    ];
    for rejected in cases {
        reject(&mut w, rejected);
    }
    assert_eq!(w.contract_receipts().len(), 1);
}

#[test]
fn exact_retry_returns_the_receipt_and_conflicting_payloads_reject() {
    let mut w = world(standard);
    let made = local("c", CUSTOMER, PROVIDER, 1, 1);
    let (id, first) = create(&mut w, made.clone());
    at(&mut w, 10);
    let paid_input = settle("s", 10, id);
    let paid = w.apply_contract(paid_input.clone()).unwrap();
    at(&mut w, 11);
    let before = w.clone();
    assert_eq!(w.apply_contract(made.clone()).unwrap(), first);
    assert_eq!(w.apply_contract(paid_input.clone()).unwrap(), paid);
    assert_eq!(w, before);
    let conflicts = [
        ContractInput {
            proof: "other".into(),
            ..paid_input.clone()
        },
        ContractInput {
            source: "other".into(),
            ..paid_input.clone()
        },
        ContractInput {
            observed_at: Tick::new(11),
            ..paid_input.clone()
        },
        cancel("s", 10, ORG1, id),
        local("c", CUSTOMER, PROVIDER, 1, 2),
    ];
    for conflict in conflicts {
        assert!(matches!(
            w.apply_contract(conflict),
            Err(WorldError::ConflictingInput)
        ));
        assert_eq!(w, before);
    }
}

fn evidence() -> RouteEvidence {
    RouteEvidence {
        route: RouteSummary {
            locations: vec![StockLocation(1), StockLocation(2)],
            duration: 4,
            capacity: q(10),
            risk: 0,
            maximum_accepted_risk: 10,
        },
        claims: vec![],
        availability: RouteAvailability::Open,
        expires_at: Tick::new(100),
    }
}

#[test]
fn remote_controls_still_reject_local_and_local_commands_reject_remote() {
    let mut w = world(standard);
    let remote = ContractCommand::CreateRemote {
        customer_by: ORG2,
        provider_by: ORG2,
        customer: FAR,
        provider: PROVIDER,
        escrow: ESCROW,
        resource: FOOD,
        payment_resource: MONEY,
        quantity_per_period: q(1),
        wage_per_period: q(1),
        period_ticks: 10,
        evidence: evidence(),
        late: None,
    };
    let (far_id, _) = create(&mut w, input("remote", 0, remote));
    let (id, _) = create(&mut w, local("local", CUSTOMER, PROVIDER, 1, 1));
    assert!(far_id < id, "contract ids stay monotonic across both kinds");
    for (n, by) in [ORG1, ORG2].into_iter().enumerate() {
        let cause = || "audit".to_string();
        let controls = [
            ContractCommand::Suspend {
                by,
                contract: id,
                cause: cause(),
            },
            ContractCommand::Resume { by, contract: id },
            ContractCommand::DeferPeriod {
                by,
                contract: id,
                cause: cause(),
            },
            ContractCommand::Cancel { by, contract: id },
            ContractCommand::Fail {
                by,
                contract: id,
                cause: cause(),
            },
            ContractCommand::DispatchPeriod {
                contract: id,
                evidence: evidence(),
            },
            ContractCommand::CancelLocal {
                by,
                contract: far_id,
            },
            ContractCommand::SettleLocalPeriod { contract: far_id },
        ];
        for (k, command) in controls.into_iter().enumerate() {
            reject(&mut w, input(&format!("x{n}-{k}"), 0, command));
        }
    }
    at(&mut w, 10);
    assert_eq!(w.due_contract_periods(), vec![far_id]);
    assert_eq!(w.due_local_contract_periods(), vec![id]);
    let dispatch = ContractCommand::DispatchPeriod {
        contract: far_id,
        evidence: evidence(),
    };
    w.apply_contract(input("d", 10, dispatch)).unwrap();
    w.apply_contract(settle("s", 10, id)).unwrap();
    assert_eq!(rt(&w), w);
}

#[test]
fn dead_provider_cannot_settle_but_the_customer_cancels_and_keeps_history() {
    let mut w = world(standard);
    let money = total(&w, MONEY);
    let (id, _) = create(&mut w, local("c", CUSTOMER, WORKER, 0, 2));
    at(&mut w, 10);
    w.apply_contract(settle("s1", 10, id)).unwrap();
    at(&mut w, 20);
    let dead = StatusObservation {
        input_id: "dead".into(),
        subject: PersonId(1),
        observed_at: Tick::new(20),
        change: LifeChange::Dead,
        source: "host".into(),
        proof: "confirmed".into(),
    };
    w.apply_status(dead).unwrap();
    reject(&mut w, settle("s2", 20, id));
    reject(&mut w, cancel("by-dead", 20, WORKER_OWNER, id));
    reject(&mut w, local("again", CUSTOMER, WORKER, 0, 1));
    let done = w.apply_contract(cancel("c2", 20, ORG1, id)).unwrap();
    assert_eq!(ops(&w, &done), ["release"]);
    let c = &w.economy().contracts[&id];
    assert_eq!(
        (c.last_paid_period, c.arrears, c.active),
        (Some(1), 1, false)
    );
    assert_eq!(bal(&w, CUSTOMER, MONEY), (8, 0));
    assert_eq!(bal(&w, WORKER, MONEY), (2, 0));
    assert_eq!(total(&w, MONEY), money);
    assert_eq!(rt(&w), w);
}

/// A cancelled contract frees the highest ids, but the allocator never rewinds:
/// the next settlement must witness the ids it actually allocated, never the
/// highest surviving hold.
#[test]
fn settlement_ids_follow_the_allocator_after_higher_holds_are_released() {
    let mut w = world(standard);
    let (a, made_a) = create(&mut w, local("a", CUSTOMER, PROVIDER, 1, 1));
    let (b, made_b) = create(&mut w, local("b", CUSTOMER, PROVIDER, 1, 1));
    assert_eq!(
        made_a.reservation_ids,
        [ReservationId(1), ReservationId(2)],
        "goods then payment"
    );
    assert_eq!(made_b.reservation_ids, [ReservationId(3), ReservationId(4)]);
    let cancelled = w.apply_contract(cancel("cb", 0, ORG2, b)).unwrap();
    assert_eq!(
        cancelled.reservation_ids,
        [ReservationId(3), ReservationId(4)],
        "the highest allocated ids are the ones released"
    );
    let cancelled_contract = &w.economy().contracts[&b];
    assert!(!cancelled_contract.active && !cancelled_contract.suspended);
    assert!(
        w.economy()
            .reservations
            .keys()
            .copied()
            .eq([ReservationId(1), ReservationId(2)])
    );
    at(&mut w, 10);
    assert_eq!(w.due_local_contract_periods(), vec![a]);
    let paid = w.apply_contract(settle("s", 10, a)).unwrap();
    assert_eq!(
        paid.reservation_ids,
        [
            ReservationId(1),
            ReservationId(2),
            ReservationId(5),
            ReservationId(6)
        ],
        "released ids 3 and 4 must not be re-used; the allocator continues past them"
    );
    assert_eq!(
        ops(&w, &paid),
        [
            "reserved_transfer",
            "reserved_transfer",
            "reserve",
            "reserve"
        ]
    );
    let c = &w.economy().contracts[&a];
    assert!(
        c.active && !c.failed,
        "the funded contract stays active after settlement"
    );
    assert_eq!(
        (c.goods_reservation, c.payment_reservation),
        (Some(ReservationId(5)), Some(ReservationId(6)))
    );
    assert!(
        w.economy()
            .reservations
            .keys()
            .copied()
            .eq([ReservationId(5), ReservationId(6)]),
        "only the retained contract's next-period holds survive"
    );
    assert_eq!(bal(&w, PROVIDER, FOOD), (8, 1));
    assert_eq!(bal(&w, CUSTOMER, MONEY), (8, 1));
    assert_eq!(rt(&w), w);
    // Reverting the receipt to the surviving-hold derivation must fail: the
    // ids it names were already released.
    let mut forged = serde_json::to_value(&w).unwrap();
    let index = w.contract_receipts().len() - 1;
    forged["contract_journal"]["receipts"][index]["reservation_ids"] = json!([1, 2, 1, 2]);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut forged = serde_json::to_value(&w).unwrap();
    forged["contract_journal"]["receipts"][index]["reservation_ids"] = json!([1, 2, 3, 4]);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

/// Catch-up reserves several ids that are consumed in the same call, so the
/// allocator anchor must count those transient allocations too.
#[test]
fn catchup_settlement_ids_account_for_consumed_allocations() {
    let mut w = world(standard);
    let (a, _) = create(&mut w, local("a", CUSTOMER, PROVIDER, 1, 1));
    let (b, _) = create(&mut w, local("b", CUSTOMER, PROVIDER, 1, 1));
    w.apply_contract(cancel("cb", 0, ORG2, b)).unwrap();
    at(&mut w, 30);
    let paid = w.apply_contract(settle("s", 30, a)).unwrap();
    let expected: Vec<ReservationId> = (1..=2).chain(5..=8).map(ReservationId).collect();
    assert_eq!(
        paid.reservation_ids, expected,
        "standing 1-2, catch-up 5-6, next period 7-8"
    );
    assert_eq!(
        causes(&w, &paid),
        [
            "contract_catchup_supply",
            "contract_catchup_payment",
            "contract_supply_delivery",
            "contract_supply_delivery",
            "contract_wage_payment",
            "contract_wage_payment",
            "contract_supply",
            "contract_payment",
        ]
    );
    let c = &w.economy().contracts[&a];
    assert_eq!(
        (c.last_paid_period, c.arrears, c.next_period),
        (Some(3), 0, 4)
    );
    assert_eq!(
        (c.goods_reservation, c.payment_reservation),
        (Some(ReservationId(7)), Some(ReservationId(8)))
    );
    assert!(
        w.economy()
            .reservations
            .keys()
            .copied()
            .eq([ReservationId(7), ReservationId(8)])
    );
    assert_eq!(rt(&w), w);
}

/// The next-period-unfunded branch reserves then releases its hold in the same
/// call, so that id is never visible afterwards and must still be witnessed.
#[test]
fn unfunded_next_period_ids_follow_the_allocator_not_surviving_holds() {
    let mut w = world(lean);
    let (a, _) = create(&mut w, local("a", CUSTOMER, PROVIDER, 1, 1));
    // Wage-only contract, only to allocate and then free a higher payment id.
    let (b, _) = create(&mut w, local("b", CUSTOMER, PROVIDER, 0, 1));
    assert_eq!(
        w.economy().contracts[&b].payment_reservation,
        Some(ReservationId(3))
    );
    w.apply_contract(cancel("cb", 0, ORG2, b)).unwrap();
    at(&mut w, 10);
    let done = w.apply_contract(settle("s", 10, a)).unwrap();
    assert_eq!(
        done.reservation_ids,
        [ReservationId(1), ReservationId(2), ReservationId(4)],
        "the failed next-period reserve still consumes allocator id 4"
    );
    assert_eq!(
        ops(&w, &done),
        [
            "reserved_transfer",
            "reserved_transfer",
            "reserve",
            "release"
        ]
    );
    assert_eq!(
        causes(&w, &done),
        [
            "contract_supply_delivery",
            "contract_wage_payment",
            "contract_payment",
            "contract_payment",
        ]
    );
    assert!(w.economy().reservations.is_empty());
    let c = &w.economy().contracts[&a];
    assert!(!c.active && c.failed && c.failure_cause.as_deref() == Some("next_period_unfunded"));
    assert_eq!(bal(&w, CUSTOMER, FOOD), (1, 0));
    assert_eq!(bal(&w, PROVIDER, MONEY), (1, 0));
    assert_eq!(rt(&w), w);
    let mut forged = serde_json::to_value(&w).unwrap();
    let index = w.contract_receipts().len() - 1;
    forged["contract_journal"]["receipts"][index]["reservation_ids"] = json!([1, 2, 3]);
    assert!(serde_json::from_value::<World>(forged).is_err());
}

/// A bootstrap economy may already hold local-purpose reservations that no
/// contract references: the host reserved them before handing the economy to
/// World. They are imported opening state with ledger provenance, so they load
/// and round-trip; that must not blanket-exempt later forgeries.
#[test]
fn bootstrap_local_purpose_holds_without_contracts_load_and_roundtrip() {
    let mut economy = base();
    standard(&mut economy);
    let goods = economy
        .reserve(PROVIDER, FOOD, q(3), "contract_supply", Tick::ZERO)
        .unwrap();
    let pay = economy
        .reserve(
            CUSTOMER,
            MONEY,
            q(2),
            "contract_catchup_payment",
            Tick::ZERO,
        )
        .unwrap();
    let mut w = assemble(0, economy);
    assert_eq!(w.economy().reservations[&goods].purpose, "contract_supply");
    assert_eq!(
        w.economy().reservations[&pay].purpose,
        "contract_catchup_payment"
    );
    assert_eq!(bal(&w, PROVIDER, FOOD), (7, 3));
    assert_eq!(bal(&w, CUSTOMER, MONEY), (8, 2));
    assert_eq!(rt(&w), w);
    // The imported holds stay outside the contract journal, which keeps working.
    let (id, made) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
    assert_eq!(made.reservation_ids, [ReservationId(3), ReservationId(4)]);
    at(&mut w, 10);
    let paid = w.apply_contract(settle("s", 10, id)).unwrap();
    assert_eq!(
        paid.reservation_ids,
        [
            ReservationId(3),
            ReservationId(4),
            ReservationId(5),
            ReservationId(6)
        ]
    );
    assert_eq!(rt(&w), w);
}

/// The same shape as an imported allocation is not enough: once the bootstrap
/// ledger records its release, a stray hold is a forgery, not opening state.
#[test]
fn post_bootstrap_local_hold_with_a_released_imported_shape_rejects() {
    let mut economy = base();
    standard(&mut economy);
    let released = economy
        .reserve(PROVIDER, FOOD, q(3), "contract_supply", Tick::ZERO)
        .unwrap();
    economy.release(released, Tick::ZERO).unwrap();
    // One still-outstanding hold, so "the economy has some local holds" cannot
    // be what lets the forgery below through.
    let live = economy
        .reserve(
            CUSTOMER,
            MONEY,
            q(2),
            "contract_catchup_payment",
            Tick::ZERO,
        )
        .unwrap();
    let w = assemble(0, economy);
    assert_eq!(
        w.economy().reservations.keys().copied().collect::<Vec<_>>(),
        vec![live]
    );
    let snapshot = serde_json::to_value(&w).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(snapshot.clone()).unwrap(),
        w
    );
    // A forged hold with no imported allocation at its ordinal: Economy alone
    // accepts it because the reserved aggregate and both id fields still line up.
    let mut forged = snapshot.clone();
    inject_hold(
        &mut forged,
        &w,
        ReservationId(3),
        PROVIDER,
        FOOD,
        3,
        "contract_supply",
    );
    serde_json::from_value::<Economy>(forged["economy"].clone())
        .expect("the forged economy is internally consistent");
    let error = serde_json::from_value::<World>(forged).expect_err("stray local hold");
    assert!(
        error.to_string().contains("InvalidReceipt"),
        "the rejection must come from contract replay: {error}"
    );
    // Resurrecting the released id itself must also fail: its own canonical row
    // was released, so it is not outstanding imported state.
    let mut again = snapshot.clone();
    again["economy"]["reservations"][released.0.to_string()] = json!({
        "id": released.0,
        "account": PROVIDER.0,
        "resource": FOOD.0,
        "quantity": q(3),
        "purpose": "contract_supply",
    });
    again["economy"]["next_reservation"] = json!(live.0 + 1);
    again["economy"]["accounts"][PROVIDER.0.to_string()]["balances"][FOOD.0.to_string()] = json!({
        "available": q(7),
        "reserved": q(3),
        "in_transit": 0,
        "inaccessible": 0,
    });
    serde_json::from_value::<Economy>(again["economy"].clone())
        .expect("the resurrected economy is internally consistent");
    assert!(
        serde_json::from_value::<World>(again.clone()).is_err(),
        "a hold whose canonical row was released cannot come back"
    );
    // A hand-written store could record the released hold itself. Even then the
    // recorded exemption must refuse it, because the canonical shape has already
    // been released more often than reserved.
    let mut recorded = again.clone();
    recorded["contract_journal"]["bootstrap"]["imported_local_holds"][released.0.to_string()] = json!({
        "id": released.0,
        "account": PROVIDER.0,
        "resource": FOOD.0,
        "quantity": q(3),
        "purpose": "contract_supply",
    });
    serde_json::from_value::<Economy>(recorded["economy"].clone())
        .expect("the resurrected economy is internally consistent");
    assert!(
        serde_json::from_value::<World>(recorded).is_err(),
        "a recorded exemption cannot resurrect a released allocation"
    );
}

#[test]
fn post_bootstrap_reserve_cannot_back_a_released_imported_hold() {
    let mut economy = base();
    standard(&mut economy);
    let released = economy
        .reserve(PROVIDER, FOOD, q(3), "contract_supply", Tick::ZERO)
        .unwrap();
    economy.release(released, Tick::ZERO).unwrap();
    economy
        .reserve(
            CUSTOMER,
            MONEY,
            q(2),
            "contract_catchup_payment",
            Tick::ZERO,
        )
        .unwrap();
    let mut w = assemble(0, economy);
    let (contract, _) = create(&mut w, local("same-shape", CUSTOMER, PROVIDER, 3, 1));
    assert_eq!(
        w.economy().contracts[&contract].goods_reservation,
        Some(ReservationId(3))
    );
    assert_eq!(rt(&w), w);
    let snapshot = serde_json::to_value(&w).unwrap();
    let mut forged = snapshot.clone();
    inject_hold(
        &mut forged,
        &w,
        released,
        PROVIDER,
        FOOD,
        3,
        "contract_supply",
    );
    forged["economy"]["next_reservation"] = snapshot["economy"]["next_reservation"].clone();
    forged["contract_journal"]["bootstrap"]["imported_local_holds"][released.0.to_string()] =
        forged["economy"]["reservations"][released.0.to_string()].clone();
    serde_json::from_value::<Economy>(forged["economy"].clone())
        .expect("the forged economy retains consistent balances and allocator");
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "a post-bootstrap reserve cannot inflate imported opening-state allowance"
    );
}

/// Replace one account/resource balance and add a matching hold. Institutions
/// cache available+reserved totals, so moving between the two buckets keeps
/// their derived totals coherent without extra edits.
fn inject_hold(
    forged: &mut serde_json::Value,
    w: &World,
    id: ReservationId,
    account: AccountId,
    resource: ResourceId,
    quantity: i64,
    purpose: &str,
) {
    let (available, reserved) = bal(w, account, resource);
    forged["economy"]["reservations"]
        .as_object_mut()
        .unwrap()
        .insert(
            id.0.to_string(),
            json!({
                "id": id.0,
                "account": account.0,
                "resource": resource.0,
                "quantity": q(quantity),
                "purpose": purpose,
            }),
        );
    forged["economy"]["next_reservation"] = json!(id.0 + 1);
    forged["economy"]["accounts"][account.0.to_string()]["balances"][resource.0.to_string()] = json!({
        "available": q(available - quantity),
        "reserved": q(reserved + quantity),
        "in_transit": 0,
        "inaccessible": 0,
    });
}

/// The exemption for imported holds is recorded state, not a default or a shape
/// rule: editing the recorded hold, or dropping the field while such holds
/// exist, must fail closed.
#[test]
fn imported_local_hold_exemption_is_recorded_state_not_a_default() {
    let mut economy = base();
    standard(&mut economy);
    let goods = economy
        .reserve(PROVIDER, FOOD, q(3), "contract_supply", Tick::ZERO)
        .unwrap();
    let w = assemble(0, economy);
    let snapshot = serde_json::to_value(&w).unwrap();
    let load = |v: serde_json::Value| serde_json::from_value::<World>(v);
    assert_eq!(load(snapshot.clone()).unwrap(), w);
    assert_eq!(
        snapshot["contract_journal"]["bootstrap"]["imported_local_holds"][goods.0.to_string()]["purpose"],
        json!("contract_supply")
    );
    // Changing the recorded quantity makes the exemption point at a hold the
    // economy does not contain, so the real hold is unprotected and the stray
    // recorded entry is skipped: either way the final state is unexplainable.
    for (path, value) in [
        (
            format!(
                "/contract_journal/bootstrap/imported_local_holds/{}/quantity",
                goods.0
            ),
            json!(q(4)),
        ),
        (
            format!(
                "/contract_journal/bootstrap/imported_local_holds/{}/purpose",
                goods.0
            ),
            json!("contract_payment"),
        ),
        (
            format!(
                "/contract_journal/bootstrap/imported_local_holds/{}/account",
                goods.0
            ),
            json!(CUSTOMER.0),
        ),
        (
            format!(
                "/contract_journal/bootstrap/imported_local_holds/{}/id",
                goods.0
            ),
            json!(goods.0 + 1),
        ),
    ] {
        let mut forged = snapshot.clone();
        *forged.pointer_mut(&path).expect(&path) = value;
        assert!(load(forged).is_err(), "{path} was accepted");
    }
    // Omitting the whole map is the older-store shape. It loads only when there
    // is nothing to exempt; with an imported hold present it must reject rather
    // than silently default to "exempt nothing" and accept.
    let mut without = snapshot.clone();
    without["contract_journal"]["bootstrap"]
        .as_object_mut()
        .unwrap()
        .remove("imported_local_holds");
    assert!(
        load(without.clone()).is_err(),
        "dropping the record must not silently accept the imported hold"
    );
    // The same omission on a journal with no imported holds is a valid decode of
    // an older save, and the world then round-trips in the current schema.
    let mut plain = world(standard);
    let (id, _) = create(&mut plain, local("c", CUSTOMER, PROVIDER, 1, 1));
    at(&mut plain, 10);
    plain.apply_contract(settle("s", 10, id)).unwrap();
    let mut older = serde_json::to_value(&plain).unwrap();
    assert_eq!(
        older["contract_journal"]["bootstrap"]["imported_local_holds"],
        json!({})
    );
    older["contract_journal"]["bootstrap"]
        .as_object_mut()
        .unwrap()
        .remove("imported_local_holds");
    let decoded: World = load(older).expect("older store without the map");
    assert_eq!(decoded.economy(), plain.economy());
    assert_eq!(decoded.contract_receipts(), plain.contract_receipts());
    assert_eq!(
        serde_json::to_value(&decoded).unwrap()["contract_journal"]["bootstrap"]["imported_local_holds"],
        json!({})
    );
}

/// A hold cannot be both contract-referenced and imported opening state, and a
/// hold may not borrow another allocation's slot.
#[test]
fn imported_hold_exemption_cannot_cover_a_contract_reference_or_another_slot() {
    let mut economy = base();
    standard(&mut economy);
    let stray = economy
        .reserve(PROVIDER, FOOD, q(2), "contract_catchup_supply", Tick::ZERO)
        .unwrap();
    let w = assemble(0, economy);
    let snapshot = serde_json::to_value(&w).unwrap();
    let load = |v: serde_json::Value| serde_json::from_value::<World>(v);
    assert_eq!(load(snapshot.clone()).unwrap(), w);
    // Point the recorded exemption at an id at or above the allocator anchor:
    // that id is a post-import allocation, so it cannot describe opening state
    // however well the shape matches.
    let mut swapped = snapshot.clone();
    let recorded = swapped["contract_journal"]["bootstrap"]["imported_local_holds"]
        .as_object_mut()
        .unwrap()
        .remove(&stray.0.to_string())
        .unwrap();
    swapped["contract_journal"]["bootstrap"]["imported_local_holds"]
        .as_object_mut()
        .unwrap()
        .insert(
            (stray.0 + 1).to_string(),
            json!({
                "id": stray.0 + 1,
                "account": recorded["account"],
                "resource": recorded["resource"],
                "quantity": recorded["quantity"],
                "purpose": recorded["purpose"],
            }),
        );
    assert!(
        load(swapped).is_err(),
        "an imported hold cannot occupy a post-import allocation slot"
    );
    // Below the anchor the journal proves shape and outstanding count, not the
    // exact slot. Relabelling an imported allocation to a shape no pre-boundary
    // `reserve` row records must fail even though the economy stays coherent.
    let mut economy = base();
    standard(&mut economy);
    let stray = economy
        .reserve(PROVIDER, FOOD, q(2), "contract_catchup_supply", Tick::ZERO)
        .unwrap();
    for purpose in ["contract_payment", "contract_supply"] {
        let mut forged = serde_json::to_value(assemble(0, economy.clone())).unwrap();
        forged["contract_journal"]["bootstrap"]["imported_local_holds"] = json!({ stray.0.to_string(): {
            "id": stray.0,
            "account": PROVIDER.0,
            "resource": FOOD.0,
            "quantity": q(2),
            "purpose": purpose,
        }});
        forged["economy"]["reservations"][stray.0.to_string()]["purpose"] = json!(purpose);
        serde_json::from_value::<Economy>(forged["economy"].clone())
            .expect("the relabelled hold is internally consistent");
        assert!(
            load(forged).is_err(),
            "no pre-boundary reserve row records purpose {purpose} at that allocation"
        );
    }
    // A recorded exemption may not cover a hold a contract already references:
    // one hold cannot be both journaled and imported opening state.
    let mut w = world(standard);
    let (contract, made) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
    let _ = contract;
    let mut referenced = serde_json::to_value(&w).unwrap();
    assert_eq!(
        referenced["contract_journal"]["bootstrap"]["imported_local_holds"],
        json!({})
    );
    let goods = made.reservation_ids[0];
    referenced["contract_journal"]["bootstrap"]["imported_local_holds"][goods.0.to_string()] =
        serde_json::to_value(&w.economy().reservations[&goods]).unwrap();
    assert!(
        load(referenced).is_err(),
        "a contract-referenced hold cannot also be imported opening state"
    );
}

/// Legacy saves without a contract journal bootstrap the recorded exemption from
/// the economy itself, so genuine unreferenced local holds survive migration.
#[test]
fn legacy_save_without_contract_journal_bootstraps_the_imported_holds() {
    let mut economy = base();
    standard(&mut economy);
    let goods = economy
        .reserve(PROVIDER, FOOD, q(3), "contract_supply", Tick::ZERO)
        .unwrap();
    let w = assemble(0, economy);
    let mut legacy = serde_json::to_value(&w).unwrap();
    legacy["schema_version"] = json!(4);
    legacy.as_object_mut().unwrap().remove("contract_journal");
    let upgraded: World = serde_json::from_value(legacy).expect("legacy bootstrap");
    assert_eq!(upgraded.economy(), w.economy());
    assert!(upgraded.contract_receipts().is_empty());
    assert_eq!(
        serde_json::to_value(&upgraded).unwrap()["contract_journal"]["bootstrap"]["imported_local_holds"]
            [goods.0.to_string()]["purpose"],
        json!("contract_supply")
    );
    // A legacy save whose recorded exemption cannot be re-derived is rejected:
    // the journal is trusted only as far as it describes the economy.
    let mut broken = serde_json::to_value(&w).unwrap();
    broken["schema_version"] = json!(4);
    broken.as_object_mut().unwrap().remove("contract_journal");
    broken["economy"]["ledger"]
        .as_array_mut()
        .unwrap()
        .retain(|entry| {
            entry["operation"] != json!("reserve") || entry["cause"] != json!("contract_supply")
        });
    assert!(serde_json::from_value::<World>(broken).is_err());
}

/// Economy accepts any private reservation counter above every surviving id, so
/// a host may import an economy whose allocator is ahead of its own journal.
/// That is valid imported state, not malformed provenance: World must witness
/// the ids it really allocated from the counter, including the transient catch-up
/// and next-period allocations, and must not number `reserve` rows by ordinal.
#[test]
fn imported_jumped_allocator_settles_with_the_real_counter_anchor() {
    let mut economy = base();
    standard(&mut economy);
    let first = economy
        .reserve(PROVIDER, FOOD, q(1), "boot_goods", Tick::ZERO)
        .unwrap();
    assert_eq!(first, ReservationId(1));
    let mut w = assemble(0, jump_counter(economy, 50));
    let (id, made) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
    assert_eq!(
        made.reservation_ids,
        [ReservationId(50), ReservationId(51)],
        "the real allocator, not the journal ordinal, assigned these"
    );
    assert_eq!(
        w.economy()
            .ledger
            .iter()
            .filter(|entry| entry.operation == "reserve")
            .count(),
        3,
        "one imported row plus the two holds the create receipt explains"
    );
    // A three-period jump reserves catch-up holds that are transferred away in
    // the same call, then the next-period holds. All six ids come from the
    // counter, and none can be recovered from the surviving reservation map.
    at(&mut w, 30);
    let paid = w.apply_contract(settle("s", 30, id)).unwrap();
    assert_eq!(
        paid.reservation_ids,
        [
            ReservationId(50),
            ReservationId(51),
            ReservationId(52),
            ReservationId(53),
            ReservationId(54),
            ReservationId(55),
        ],
        "standing 50-51, catch-up 52-53, next period 54-55"
    );
    assert_eq!(
        causes(&w, &paid),
        [
            "contract_catchup_supply",
            "contract_catchup_payment",
            "contract_supply_delivery",
            "contract_supply_delivery",
            "contract_wage_payment",
            "contract_wage_payment",
            "contract_supply",
            "contract_payment",
        ]
    );
    let c = &w.economy().contracts[&id];
    assert_eq!(
        (c.last_paid_period, c.arrears, c.next_period),
        (Some(3), 0, 4)
    );
    assert_eq!(
        (c.goods_reservation, c.payment_reservation),
        (Some(ReservationId(54)), Some(ReservationId(55)))
    );
    // Provider food: 10 - 1 boot hold - 1 standing - 2 catch-up - 1 next = 5
    // available, with the boot hold and the next-period hold still reserved.
    assert_eq!(bal(&w, PROVIDER, FOOD), (5, 2));
    assert_eq!(bal(&w, CUSTOMER, MONEY), (6, 1));
    assert_eq!(rt(&w), w);
    // The allocator keeps running from where the imported counter left it: a
    // second settle allocates 56-57, not the next free row ordinal.
    at(&mut w, 40);
    let again = w.apply_contract(settle("s2", 40, id)).unwrap();
    assert_eq!(
        again.reservation_ids,
        [
            ReservationId(54),
            ReservationId(55),
            ReservationId(56),
            ReservationId(57),
        ]
    );
    assert_eq!(rt(&w), w);
    // Malformed provenance guard: a stored receipt may not substitute journal
    // row ordinals for the ids the allocator handed out. The store round-trips
    // above, but rewriting the second receipt to ordinal ids must fail closed.
    let snapshot = serde_json::to_value(&w).unwrap();
    for forged_ids in [json!([2, 3, 4, 5]), json!([54, 55, 2, 3])] {
        let mut forged = snapshot.clone();
        forged["contract_journal"]["receipts"][1]["reservation_ids"] = forged_ids;
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "row ordinals are not allocator ids"
        );
    }
}

/// The same valid import also carries an unrelated local-purpose hold, so the
/// bootstrap exemption must be proven from real allocation evidence rather than
/// from the ordinal of the n-th `reserve` row. The jumped counter leaves ids the
/// journal never numbered, which is exactly the shape that has to load.
#[test]
fn imported_jumped_allocator_with_unrelated_local_hold_loads_and_settles() {
    let mut economy = base();
    standard(&mut economy);
    let mut economy = jump_counter(economy, 50);
    let imported = economy
        .reserve(CUSTOMER, MONEY, q(2), "contract_payment", Tick::ZERO)
        .unwrap();
    assert_eq!(imported, ReservationId(50));
    assert_eq!(
        economy
            .ledger
            .iter()
            .filter(|entry| entry.operation == "reserve")
            .count(),
        1,
        "one journal row, but the allocator skipped to 50"
    );
    let mut w = assemble(0, economy);
    assert_eq!(
        serde_json::to_value(&w).unwrap()["contract_journal"]["bootstrap"]["imported_local_holds"]
            [imported.0.to_string()]["purpose"],
        json!("contract_payment"),
        "the unreferenced hold is recorded as opening state"
    );
    assert_eq!(bal(&w, CUSTOMER, MONEY), (8, 2));
    assert_eq!(rt(&w), w);
    // Contracts continue from the real counter and leave the imported hold alone.
    let (id, made) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
    assert_eq!(made.reservation_ids, [ReservationId(51), ReservationId(52)]);
    at(&mut w, 10);
    let paid = w.apply_contract(settle("s", 10, id)).unwrap();
    assert_eq!(
        paid.reservation_ids,
        [
            ReservationId(51),
            ReservationId(52),
            ReservationId(53),
            ReservationId(54),
        ]
    );
    assert_eq!(
        w.economy().reservations[&imported].purpose,
        "contract_payment"
    );
    assert_eq!(bal(&w, CUSTOMER, MONEY), (6, 3));
    assert_eq!(rt(&w), w);
}

/// Economy validates only buckets and counter bounds, so a jump can be the work
/// of a host that injects reservations directly. It cannot turn an allocation the
/// journal never recorded into opening state: rewriting the hold's purpose so no
/// `reserve` row of that shape exists must still fail closed.
#[test]
fn imported_hold_without_a_matching_allocation_rejects_under_a_jumped_counter() {
    let mut economy = base();
    standard(&mut economy);
    let mut economy = jump_counter(economy, 50);
    let imported = economy
        .reserve(CUSTOMER, MONEY, q(2), "contract_payment", Tick::ZERO)
        .unwrap();
    let w = assemble(0, economy);
    let snapshot = serde_json::to_value(&w).unwrap();
    let load = |v: serde_json::Value| serde_json::from_value::<World>(v);
    assert_eq!(load(snapshot.clone()).unwrap(), w);
    for path in [
        format!(
            "/contract_journal/bootstrap/imported_local_holds/{}/purpose",
            imported.0
        ),
        format!("/economy/reservations/{}/purpose", imported.0),
    ] {
        let mut forged = snapshot.clone();
        *forged.pointer_mut(&path).expect(&path) = json!("contract_catchup_supply");
        serde_json::from_value::<Economy>(forged["economy"].clone())
            .expect("the rewritten economy is internally consistent");
        assert!(
            load(forged).is_err(),
            "{path} claims an allocation no reserve row records"
        );
    }
}

/// Rebase an economy's private reservation counter, as a host that injected
/// reservations directly would: Economy only requires the counter to exceed
/// every surviving id.
fn jump_counter(economy: Economy, next: u64) -> Economy {
    let mut snapshot = serde_json::to_value(&economy).unwrap();
    snapshot["next_reservation"] = json!(next);
    serde_json::from_value(snapshot).unwrap()
}

/// A receipt may not name an id the allocator never issued. The case that only
/// the allocator witness can catch is a transient allocation: a next-period hold
/// that is reserved and released in the same call never survives in the
/// reservation map, so no final-state comparison sees its id. `[1, 2, 5]` is
/// ascending, above every surviving id and shaped exactly right, yet the
/// allocator only reached 4.
#[test]
fn receipt_cannot_name_reservation_ids_the_allocator_never_issued() {
    let mut w = world(lean);
    let (a, _) = create(&mut w, local("a", CUSTOMER, PROVIDER, 1, 1));
    // Allocate then free a higher payment id, so the anchor is not 3.
    let (b, _) = create(&mut w, local("b", CUSTOMER, PROVIDER, 0, 1));
    w.apply_contract(cancel("cb", 0, ORG2, b)).unwrap();
    at(&mut w, 10);
    let done = w.apply_contract(settle("s", 10, a)).unwrap();
    assert_eq!(
        done.reservation_ids,
        [ReservationId(1), ReservationId(2), ReservationId(4)],
        "the failed next-period reserve still consumed allocator id 4"
    );
    assert!(
        w.economy().reservations.is_empty(),
        "every allocation of this settle was consumed in the same call"
    );
    let snapshot = serde_json::to_value(&w).unwrap();
    let load = |v: serde_json::Value| serde_json::from_value::<World>(v);
    assert_eq!(load(snapshot.clone()).unwrap(), w);
    let index = w.contract_receipts().len() - 1;
    for forged in [json!([1, 2, 5]), json!([1, 2, 9]), json!([1, 2, 3])] {
        let mut tampered = snapshot.clone();
        rephase(&mut tampered, index, forged.clone());
        assert!(
            load(tampered).is_err(),
            "{forged} was accepted although the allocator never issued it"
        );
    }
    // The same receipt with its real transient id still loads, and the control
    // proves the rephase helper itself does not decide the outcome.
    let mut control = snapshot.clone();
    rephase(
        &mut control,
        index,
        serde_json::to_value(done.reservation_ids.clone()).unwrap(),
    );
    assert_eq!(load(control).unwrap(), w);
    assert_eq!(load(snapshot).unwrap(), w);
}

/// Catch-up in one-sided contracts allocates and transfers only the side that
/// actually owes periods, so the receipt cannot invent a zero-side hold.
#[test]
fn one_sided_catchup_reserves_and_transfers_only_the_owing_side() {
    // Wage only: goods side has no hold, no catch-up and no delivery row.
    let mut w = world(standard);
    let (id, _) = create(&mut w, local("w", CUSTOMER, WORKER, 0, 2));
    at(&mut w, 30);
    let paid = w.apply_contract(settle("s", 30, id)).unwrap();
    assert_eq!(
        causes(&w, &paid),
        [
            "contract_catchup_payment",
            "contract_wage_payment",
            "contract_wage_payment",
            "contract_payment",
        ]
    );
    assert_eq!(
        paid.reservation_ids,
        [ReservationId(1), ReservationId(2), ReservationId(3)],
        "standing 1, catch-up 2, next 3"
    );
    assert_eq!(bal(&w, WORKER, MONEY), (6, 0));
    assert_eq!(bal(&w, CUSTOMER, MONEY), (2, 2));
    assert_eq!(rt(&w), w);
    // Goods only: no payment hold, so the customer receives without paying.
    let mut economy = base();
    fund(&mut economy, &[(PROVIDER, FOOD, 10)]);
    let mut w = assemble(0, economy);
    let (id, made) = create(&mut w, local("g", CUSTOMER, PROVIDER, 1, 0));
    assert_eq!(made.reservation_ids, [ReservationId(1)]);
    at(&mut w, 20);
    let paid = w.apply_contract(settle("s", 20, id)).unwrap();
    assert_eq!(
        causes(&w, &paid),
        [
            "contract_catchup_supply",
            "contract_supply_delivery",
            "contract_supply_delivery",
            "contract_supply",
        ]
    );
    assert_eq!(
        paid.reservation_ids,
        [ReservationId(1), ReservationId(2), ReservationId(3)],
        "standing 1, catch-up 2, next 3"
    );
    assert_eq!(bal(&w, CUSTOMER, FOOD), (2, 0));
    assert_eq!(bal(&w, PROVIDER, FOOD), (7, 1));
    assert_eq!(rt(&w), w);
}

/// Characterization, not a policy endorsement: cancelling an active local
/// contract records the uncovered periods as arrears even when the provider is
/// no longer able to serve. `arrears` therefore means "unsettled periods", not
/// "earned but unpaid delivery". The documentation only says late wages are an
/// economic/legal event and that settlement failure/cancellation is recorded, so
/// both readings are admissible; changing the policy needs an explicit decision.
#[test]
fn cancellation_records_uncovered_periods_as_arrears_not_earned_delivery() {
    let mut w = world(|e| {
        standard(e);
        fund(e, &[(WORKER, FOOD, 5)]);
    });
    let (id, made) = create(&mut w, local("made", CUSTOMER, WORKER, 1, 1));
    assert_eq!(
        made.reservation_ids,
        [ReservationId(1), ReservationId(2)],
        "worker goods hold then customer wage hold"
    );
    // The provider dies before the first due period, so it can never deliver.
    let dead = StatusObservation {
        input_id: "dead".into(),
        subject: PersonId(1),
        observed_at: Tick::new(5),
        change: LifeChange::Dead,
        source: "host".into(),
        proof: "confirmed".into(),
    };
    at(&mut w, 5);
    w.apply_status(dead).unwrap();
    at(&mut w, 20);
    reject(&mut w, settle("s", 20, id));
    // The customer stops the line; the two uncovered periods become arrears even
    // though nothing was ever earned.
    let done = w.apply_contract(cancel("stop", 20, ORG1, id)).unwrap();
    assert_eq!(ops(&w, &done), ["release", "release"]);
    let c = &w.economy().contracts[&id];
    assert_eq!(
        (c.last_paid_period, c.arrears, c.next_period, c.active),
        (None, 2, 3, false)
    );
    // No delivery ever happened: the money and goods never crossed.
    assert!(
        !w.economy()
            .ledger
            .iter()
            .any(|entry| entry.cause.contains("delivery") || entry.cause.contains("wage_payment")),
        "arrears must not be recorded as delivered value"
    );
    assert_eq!(bal(&w, WORKER, FOOD), (5, 0));
    assert_eq!(bal(&w, CUSTOMER, MONEY), (10, 0));
    assert_eq!(rt(&w), w);
}

#[test]
fn catchup_overflow_rolls_back_every_store() {
    let big = i64::MAX / 2 + 1;
    let mut w = world(|e| fund(e, &[(CUSTOMER, MONEY, big)]));
    let (id, _) = create(&mut w, local("c", CUSTOMER, WORKER, 0, big));
    at(&mut w, 30);
    reject(&mut w, settle("s", 30, id));
    assert_eq!(w.contract_receipts().len(), 1);
}

#[test]
fn forged_receipts_and_changed_funded_branch_reject_on_ingress() {
    let mut w = world(lean);
    let (id, _) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
    at(&mut w, 20);
    w.apply_contract(settle("s", 20, id)).unwrap();
    let snapshot = serde_json::to_value(&w).unwrap();
    let load = |v: serde_json::Value| serde_json::from_value::<World>(v);
    assert_eq!(load(snapshot.clone()).unwrap(), w);
    let edits = [
        (
            "/contract_journal/receipts/1/contract_event_count",
            json!(0),
        ),
        ("/contract_journal/receipts/1/ledger_ids", json!([999])),
        ("/contract_journal/receipts/1/reservation_ids", json!([1])),
        (
            "/contract_journal/receipts/1/input/command/contract",
            json!(99),
        ),
    ];
    for (path, value) in edits {
        let mut forged = snapshot.clone();
        *forged.pointer_mut(path).expect(path) = value;
        assert!(load(forged).is_err(), "{path}");
    }
    let mut unreceipted = snapshot.clone();
    unreceipted["contract_journal"]["receipts"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert!(
        load(unreceipted).is_err(),
        "arrears state without its receipt"
    );
    // Coherent baseline: the provider could have funded the period, so the
    // recorded arrears branch must be rejected by the ledger fold.
    let row = w
        .economy()
        .ledger
        .iter()
        .position(|e| e.to == Some(PROVIDER) && e.resource == FOOD)
        .unwrap();
    let quantity = format!("/economy/ledger/{row}/quantity");
    let available = format!(
        "/economy/accounts/{}/balances/{}/available",
        PROVIDER.0, FOOD.0
    );
    let mut forged = snapshot.clone();
    *forged.pointer_mut(&quantity).expect("ledger quantity") = serde_json::to_value(q(3)).unwrap();
    *forged.pointer_mut(&available).expect("balance") = serde_json::to_value(q(2)).unwrap();
    // Keep the world internally coherent otherwise, so the rejection can only
    // come from re-deriving the funded branch at the receipt boundary.
    shift_resources(&mut forged, ORG2_ID, FOOD, 2);
    let error = load(forged).expect_err("forged arrears branch");
    assert!(
        error.to_string().contains("InvalidReceipt"),
        "the rejection must come from receipt replay, not from an unrelated \
         snapshot mismatch: {error}"
    );
    // A coherent rewrite that cannot change the funded branch still loads: more
    // customer funds do not make up for missing provider goods, so the
    // rejection above is attributable to the funding decision.
    let money_row = w
        .economy()
        .ledger
        .iter()
        .position(|e| {
            e.operation == "initialization" && e.to == Some(CUSTOMER) && e.resource == MONEY
        })
        .unwrap();
    let (available_now, reserved_now) = bal(&w, CUSTOMER, MONEY);
    let extra = q(5);
    let money_quantity = format!("/economy/ledger/{money_row}/quantity");
    let money_available = format!(
        "/economy/accounts/{}/balances/{}/available",
        CUSTOMER.0, MONEY.0
    );
    let mut harmless = snapshot.clone();
    *harmless
        .pointer_mut(&money_quantity)
        .expect("ledger quantity") =
        serde_json::to_value(q(10).checked_add(extra).unwrap()).unwrap();
    *harmless.pointer_mut(&money_available).expect("balance") =
        serde_json::to_value(q(available_now).checked_add(extra).unwrap()).unwrap();
    assert_eq!(
        reserved_now, 1,
        "only the standing payment hold is reserved"
    );
    // Institutional totals are a derived cache of real balances, so a coherent
    // rewrite must move them too or the snapshot is already inconsistent.
    let resources = harmless
        .pointer_mut(&format!(
            "/institutions/organizations/{}/resources",
            ORG1_ID
        ))
        .expect("organization resources")
        .as_array_mut()
        .unwrap();
    let money = resources
        .iter_mut()
        .find(|entry| entry[0] == json!(MONEY.0))
        .expect("organization money total");
    money[1] = serde_json::to_value(q(10).checked_add(extra).unwrap()).unwrap();
    assert!(
        load(harmless.clone()).is_ok(),
        "a rewrite that cannot change the funded branch stays loadable: {:?}",
        load(harmless).unwrap_err()
    );
}

#[test]
fn unreceipted_local_ledger_rows_and_holds_reject_on_ingress() {
    let mut w = world(standard);
    let (id, _) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
    at(&mut w, 10);
    w.apply_contract(settle("s", 10, id)).unwrap();
    let snapshot = serde_json::to_value(&w).unwrap();
    let load = |v: serde_json::Value| serde_json::from_value::<World>(v);
    assert_eq!(load(snapshot.clone()).unwrap(), w);
    assert!(
        snapshot["economy"]["ledger"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["cause"] == json!("contract_supply_delivery")),
        "the settled period must have real local ledger rows"
    );
    // Append a fully balance-coherent but unreceipted local transfer. The
    // economy alone cannot reject this: conservation, buckets and ownership all
    // still hold, so only receipt coverage over local causes can.
    let last = snapshot["economy"]["ledger"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    let next_ledger = last["id"].as_u64().unwrap() + 1;
    let (provider_available, provider_reserved) = bal(&w, PROVIDER, FOOD);
    let (customer_available, customer_reserved) = bal(&w, CUSTOMER, FOOD);
    let mut forged = snapshot.clone();
    forged["economy"]["ledger"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "id": next_ledger,
            "tick": 10,
            "resource": FOOD.0,
            "quantity": 1,
            "from": PROVIDER.0,
            "to": CUSTOMER.0,
            "cause": "contract_supply_delivery",
            "operation": "reserved_transfer",
            "movement": "transfer",
        }));
    forged["economy"]["next_ledger"] = json!(next_ledger + 1);
    let food = |available: i64, reserved: i64| {
        json!({
            "available": available,
            "reserved": reserved,
            "in_transit": 0,
            "inaccessible": 0,
        })
    };
    forged["economy"]["accounts"][PROVIDER.0.to_string()]["balances"][FOOD.0.to_string()] =
        food(provider_available - 1, provider_reserved);
    forged["economy"]["accounts"][CUSTOMER.0.to_string()]["balances"][FOOD.0.to_string()] =
        food(customer_available + 1, customer_reserved);
    // Institutional totals are a derived cache of real balances; move them in
    // step so the only remaining inconsistency is unreceipted local history.
    shift_resources(&mut forged, ORG2_ID, FOOD, -1);
    shift_resources(&mut forged, ORG1_ID, FOOD, 1);
    assert!(
        load(forged.clone()).is_err(),
        "a balance-coherent extra local transfer with no receipt must reject: {:?}",
        load(forged).unwrap_err()
    );
    // A bare local-purpose hold nobody receipted is the same class of forgery.
    let mut forged = snapshot.clone();
    let next = snapshot["economy"]["reservations"]
        .as_object()
        .unwrap()
        .keys()
        .filter_map(|key| key.parse::<u64>().ok())
        .max()
        .unwrap()
        + 1;
    forged["economy"]["reservations"]
        .as_object_mut()
        .unwrap()
        .insert(
            next.to_string(),
            json!({
                "id": next,
                "account": PROVIDER.0,
                "resource": FOOD.0,
                "quantity": 1,
                "purpose": "contract_catchup_supply",
            }),
        );
    forged["economy"]["next_reservation"] = json!(next + 1);
    forged["economy"]["accounts"][PROVIDER.0.to_string()]["balances"][FOOD.0.to_string()] =
        food(provider_available - 1, provider_reserved + 1);
    assert!(
        load(forged).is_err(),
        "an unreceipted local-purpose hold must reject"
    );
}

/// Rebuild the phase marker for a receipt after rewriting its reservation ids,
/// so a forgery is measured by the allocator witness rather than by a stale
/// marker. `serde_json::json!` sorts keys, so the body is assembled as text to
/// keep the exact `ContractPhaseWitness` field order.
fn rephase(world: &mut serde_json::Value, index: usize, ids: serde_json::Value) {
    let receipt = world
        .pointer(&format!("/contract_journal/receipts/{index}"))
        .unwrap()
        .clone();
    world["contract_journal"]["receipts"][index]["reservation_ids"] = ids.clone();
    let text = |key: &str| serde_json::to_string(&receipt[key]).unwrap();
    let body = format!(
        concat!(
            "{{\"sequence\":{},\"tick\":{},\"ownership_sequence\":{},",
            "\"ledger_before\":{},\"rules_revision\":{},\"contract\":{},",
            "\"shipment\":{},\"ledger_ids\":{},\"shipment_events\":{},",
            "\"contract_event_start\":{},\"contract_event_count\":{},",
            "\"reservation_ids\":{}}}"
        ),
        text("sequence"),
        text("tick"),
        text("ownership_sequence"),
        text("ledger_before"),
        text("rules_revision"),
        text("contract"),
        text("shipment"),
        text("ledger_ids"),
        text("shipment_events"),
        text("contract_event_start"),
        text("contract_event_count"),
        serde_json::to_string(&ids).unwrap(),
    );
    if let Some(slot) = world.pointer_mut(&format!("/institutions/history/{index}")) {
        *slot = json!(format!("world_contract_phase:{body}"));
    }
}

/// What `w` records as owed, as (debtor, creditor, resource, principal, due).
fn debts(w: &World) -> Vec<(AccountId, AccountId, ResourceId, i64, u64)> {
    w.obligations()
        .iter()
        .map(|debt| {
            assert_eq!(debt.terms.kind, fde_core::world::ObligationKind::Supply);
            assert_eq!(debt.terms.cause, "contract_arrears");
            (
                debt.terms.debtor,
                debt.terms.creditor,
                debt.terms.resource,
                debt.terms.principal.scaled(),
                debt.terms.due_at.get(),
            )
        })
        .collect()
}

fn short(periods: u64, side: ShortSide) -> Shortfall {
    Shortfall {
        periods,
        side,
        cause: ShortCause::Shortage,
    }
}

/// Missed periods name the side that lacked what they needed, and at the
/// end of the contract that side owes them: goods by the provider, pay by
/// the customer. Periods both sides missed, and the periods a cancellation
/// sweeps up, are nobody's debt.
#[test]
fn a_cancelled_contract_turns_the_periods_a_side_missed_into_that_side_s_debt() {
    type Funds = &'static [(AccountId, ResourceId, i64)];
    let cases: [(Funds, ShortSide, Vec<_>); 3] = [
        (
            &[(PROVIDER, FOOD, 1), (CUSTOMER, MONEY, 10)],
            ShortSide::Provider,
            vec![(PROVIDER, CUSTOMER, FOOD, 2, 25)],
        ),
        (
            &[(PROVIDER, FOOD, 10), (CUSTOMER, MONEY, 1)],
            ShortSide::Customer,
            vec![(CUSTOMER, PROVIDER, MONEY, 2, 25)],
        ),
        (
            &[(PROVIDER, FOOD, 1), (CUSTOMER, MONEY, 1)],
            ShortSide::Both,
            vec![],
        ),
    ];
    for (funds, side, owed) in cases {
        let mut w = world(|economy| fund(economy, funds));
        let (id, _) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
        at(&mut w, 20);
        w.apply_contract(settle("s1", 20, id)).unwrap();
        assert_eq!(w.economy().contracts[&id].shortfalls, [short(2, side)]);
        assert!(w.obligations().is_empty());
        let (food, money) = (total(&w, FOOD), total(&w, MONEY));
        at(&mut w, 25);
        w.apply_contract(cancel("end", 25, ORG1, id)).unwrap();
        assert_eq!(debts(&w), owed, "{side:?}");
        // The count stays as history; nothing moved.
        let c = &w.economy().contracts[&id];
        assert_eq!((c.arrears, c.active), (2, false));
        assert_eq!((total(&w, FOOD), total(&w, MONEY)), (food, money));
        w.validate().unwrap();
        assert_eq!(rt(&w), w);
        // The same cancellation again is the same receipt, not a second debt.
        w.apply_contract(cancel("end", 25, ORG1, id)).unwrap();
        assert_eq!(debts(&w), owed);
    }
}

/// The period a cancellation sweeps up is nobody's shortfall, and catching
/// up clears what was recorded.
#[test]
fn swept_up_periods_make_no_debt_and_catching_up_clears_the_record() {
    let mut w = world(lean);
    let (id, _) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
    at(&mut w, 20);
    w.apply_contract(settle("s1", 20, id)).unwrap();
    let mut late = w.clone();
    at(&mut late, 35);
    late.apply_contract(cancel("end", 35, ORG2, id)).unwrap();
    let c = &late.economy().contracts[&id];
    assert_eq!(c.arrears, 3);
    assert_eq!(c.shortfalls, [short(2, ShortSide::Provider)]);
    assert_eq!(debts(&late), [(PROVIDER, CUSTOMER, FOOD, 2, 35)]);
    late.validate().unwrap();
    // A forged debt for the contract is not accepted on load.
    let mut forged = serde_json::to_value(&late).unwrap();
    let principal = forged
        .pointer_mut("/obligation_journal/receipts/0/input/command/terms/principal")
        .unwrap();
    *principal = json!(3);
    assert!(serde_json::from_value::<World>(forged).is_err());
    // Caught up, nothing is on record and a later end owes nothing.
    let mut economy = w.economy().clone();
    fund(&mut economy, &[(PROVIDER, FOOD, 5)]);
    assert!(economy.settle_contract_period(id, Tick::new(30)).unwrap());
    assert!(economy.contracts[&id].shortfalls.is_empty());
    assert_eq!(economy.contracts[&id].arrears, 0);
}

/// Making good what was missed, after the end, revives the exchange: the
/// provider who hands over the missed goods is owed their price, and the
/// customer who pays the missed pay is owed the goods. The half that comes
/// back is an ordinary debt and revives nothing further.
#[test]
fn making_good_a_missed_period_after_the_end_revives_the_exchange() {
    use fde_core::world::{ObligationCommand, ObligationInput, ObligationKind, ObligationStatus};
    type Funds = &'static [(AccountId, ResourceId, i64)];
    // (funds, who fell short, what they owe, the other side, what comes back)
    type Case = (
        Funds,
        AccountId,
        (ResourceId, i64),
        AccountId,
        (ResourceId, i64),
    );
    let cases: [Case; 2] = [
        (
            &[(PROVIDER, FOOD, 1), (CUSTOMER, MONEY, 10)],
            PROVIDER,
            (FOOD, 2),
            CUSTOMER,
            (MONEY, 2),
        ),
        (
            &[(PROVIDER, FOOD, 10), (CUSTOMER, MONEY, 1)],
            CUSTOMER,
            (MONEY, 2),
            PROVIDER,
            (FOOD, 2),
        ),
    ];
    let pay = |w: &mut World, id: &str, by: AccountId, debt: usize, amount: i64| {
        let input = ObligationInput {
            input_id: id.into(),
            observed_at: w.tick(),
            source: "host".into(),
            proof: format!("proof-{id}"),
            command: ObligationCommand::Pay {
                by: owner(by),
                obligation: w.obligations()[debt].id,
                amount: q(amount),
            },
        };
        w.apply_obligation(input).unwrap()
    };
    for (funds, short_side, (owed, amount), other, (back, price)) in cases {
        let mut w = world(|economy| fund(economy, funds));
        // One unit of food for one of money, each period.
        let (id, _) = create(&mut w, local("c", CUSTOMER, PROVIDER, 1, 1));
        at(&mut w, 20);
        w.apply_contract(settle("s1", 20, id)).unwrap();
        at(&mut w, 25);
        w.apply_contract(cancel("end", 25, ORG1, id)).unwrap();
        assert_eq!(w.obligations().len(), 1);
        at(&mut w, 30);
        w.inject_resource(short_side, owed, q(amount), "windfall")
            .unwrap();
        // Part of it revives nothing yet.
        pay(&mut w, "part", short_side, 0, 1);
        assert_eq!(w.obligations().len(), 1);
        at(&mut w, 32);
        pay(&mut w, "rest", short_side, 0, amount - 1);
        let debts = w.obligations();
        assert_eq!(debts.len(), 2, "{short_side:?}");
        assert_eq!(debts[0].status, ObligationStatus::Settled);
        let terms = &debts[1].terms;
        assert_eq!(
            (terms.kind, terms.cause.as_str()),
            (ObligationKind::Supply, "contract_catch_up")
        );
        assert_eq!(
            (terms.debtor, terms.creditor, terms.resource),
            (other, short_side, back)
        );
        assert_eq!((terms.principal, terms.due_at), (q(price), Tick::new(32)));
        assert_eq!(debts[1].status, ObligationStatus::Open);
        w.validate().unwrap();
        assert_eq!(rt(&w), w);
        // A changed amount for what comes back is not accepted on load.
        let mut forged = serde_json::to_value(&w).unwrap();
        let last = forged["obligation_journal"]["receipts"]
            .as_array()
            .unwrap()
            .len()
            - 1;
        let principal = forged
            .pointer_mut(&format!(
                "/obligation_journal/receipts/{last}/input/command/terms/principal"
            ))
            .unwrap();
        *principal = json!(1);
        assert!(serde_json::from_value::<World>(forged).is_err());
        // The other half is paid like any debt and brings nothing back.
        w.inject_resource(other, back, q(price), "windfall")
            .unwrap();
        pay(&mut w, "back", other, 1, price);
        assert_eq!(w.obligations().len(), 2);
        assert_eq!(w.obligations()[1].status, ObligationStatus::Settled);
        w.validate().unwrap();
        assert_eq!(rt(&w), w);
    }
}

fn local_late(id: &str, late: LateTerms) -> ContractInput {
    let mut input = local(id, CUSTOMER, PROVIDER, 1, 1);
    let ContractCommand::CreateLocal { late: declared, .. } = &mut input.command else {
        unreachable!()
    };
    *declared = Some(late);
    input
}

/// A contract that declares how many periods in a row it may miss does not
/// fail on a shortage. Each missed period is recorded against the side that
/// was short; supplied again in time the contract catches up and goes on;
/// at the limit it fails and the missed periods become that side's debts.
#[test]
fn a_declared_limit_puts_a_short_contract_in_arrears_and_fails_it_at_the_limit() {
    let late = LateTerms {
        due_after_ticks: 0,
        rate_ppm: 0,
        interest_period_ticks: 0,
        grace_ticks: 0,
        late_fee: q(0),
        compound: false,
        missed_limit: 2,
        penalties: None,
    };
    // The provider holds food for the first period only.
    let mut w = world(lean);
    let (id, _) = create(&mut w, local_late("c", late));
    at(&mut w, 10);
    let done = w.apply_contract(settle("s1", 10, id)).unwrap();
    assert_eq!(
        ops(&w, &done),
        [
            "reserved_transfer",
            "reserved_transfer",
            "reserve",
            "release"
        ]
    );
    assert_eq!(done.contract_event_count, 1);
    let c = &w.economy().contracts[&id];
    assert!(c.active && !c.failed && c.failure_cause.is_none());
    assert!(c.goods_reservation.is_none() && c.payment_reservation.is_none());
    assert_eq!((c.arrears, c.shortfalls.len()), (0, 0));
    w.validate().unwrap();
    assert_eq!(rt(&w), w);
    // The next period finds the provider short: arrears, not failure.
    at(&mut w, 20);
    assert_eq!(w.due_local_contract_periods(), [id]);
    let missed = w.apply_contract(settle("s2", 20, id)).unwrap();
    assert!(ops(&w, &missed).is_empty());
    let c = &w.economy().contracts[&id];
    assert!(c.active && !c.failed);
    assert_eq!(c.arrears, 1);
    assert_eq!(c.shortfalls, [short(1, ShortSide::Provider)]);
    assert!(w.obligations().is_empty());
    w.validate().unwrap();
    assert_eq!(rt(&w), w);
    let mut supplied = w.clone();

    // A second period missed in a row is the limit.
    at(&mut w, 30);
    let failed = w.apply_contract(settle("s3", 30, id)).unwrap();
    assert_eq!(failed.contract_event_count, 2);
    let c = &w.economy().contracts[&id];
    assert!(!c.active && c.failed);
    assert_eq!(c.failure_cause.as_deref(), Some("missed_periods_limit"));
    assert_eq!(c.arrears, 2);
    assert_eq!(
        debts(&w),
        [
            (PROVIDER, CUSTOMER, FOOD, 1, 30),
            (PROVIDER, CUSTOMER, FOOD, 1, 30)
        ]
    );
    assert!(w.due_local_contract_periods().is_empty());
    reject(&mut w, settle("again", 30, id));
    w.validate().unwrap();
    assert_eq!(rt(&w), w);
    // A debt of the failure with a changed amount is not accepted on load.
    let mut forged = serde_json::to_value(&w).unwrap();
    let principal = forged
        .pointer_mut("/obligation_journal/receipts/0/input/command/terms/principal")
        .unwrap();
    *principal = json!(3);
    assert!(serde_json::from_value::<World>(forged).is_err());

    // Supplied again before the limit, it catches up and goes on.
    at(&mut supplied, 25);
    supplied
        .inject_resource(PROVIDER, FOOD, q(5), "harvest")
        .unwrap();
    at(&mut supplied, 30);
    supplied.apply_contract(settle("s3", 30, id)).unwrap();
    let c = &supplied.economy().contracts[&id];
    assert!(c.active && !c.failed);
    assert_eq!((c.arrears, c.shortfalls.len()), (0, 0));
    assert!(c.goods_reservation.is_some() && c.payment_reservation.is_some());
    assert_eq!(bal(&supplied, CUSTOMER, FOOD), (3, 0));
    assert!(supplied.obligations().is_empty());
    supplied.validate().unwrap();
    assert_eq!(rt(&supplied), supplied);

    // Without a declared limit a shortage still fails the contract at once
    // (`funded_settlement_with_unfunded_next_period_fails_the_contract`),
    // and a limit beyond a thousand periods is refused.
    let mut w = world(lean);
    let beyond = LateTerms {
        missed_limit: 1_001,
        ..late
    };
    reject(&mut w, local_late("far", beyond));
}

/// A contract may declare penalties. At its end the side at fault for a
/// missed period owes the other the declared sum for each, by the reason
/// the period was missed, beside the goods or pay themselves; and the side
/// whose shortage failed the contract owes the failure penalty once. They
/// are debts like the others, in the contract's pay, and paying one brings
/// nothing back.
#[test]
fn a_contract_s_declared_penalties_fall_on_the_side_at_fault() {
    use fde_core::economy::{Penalties, PenaltyDue};
    use fde_core::world::{ObligationCommand, ObligationInput, ObligationStatus};
    let penalties = Penalties {
        shortage: q(2),
        deferral: q(0),
        lost_shipment: q(0),
        failure: q(5),
        due: PenaltyDue::AtEnd,
    };
    let late = LateTerms {
        due_after_ticks: 3,
        rate_ppm: 0,
        interest_period_ticks: 0,
        grace_ticks: 0,
        late_fee: q(0),
        compound: false,
        missed_limit: 2,
        penalties: Some(penalties),
    };
    let owed = |w: &World| -> Vec<(AccountId, AccountId, ResourceId, i64, u64, String)> {
        w.obligations()
            .iter()
            .map(|debt| {
                (
                    debt.terms.debtor,
                    debt.terms.creditor,
                    debt.terms.resource,
                    debt.terms.principal.scaled(),
                    debt.terms.due_at.get(),
                    debt.terms.cause.clone(),
                )
            })
            .collect()
    };
    // The provider holds food for the first period only.
    let mut w = world(lean);
    let (id, _) = create(&mut w, local_late("c", late));
    assert_eq!(w.economy().contracts[&id].late, Some(late));
    for (name, tick) in [("s1", 10), ("s2", 20)] {
        at(&mut w, tick);
        w.apply_contract(settle(name, tick, id)).unwrap();
    }
    // Nothing is owed while the contract may still catch up.
    assert!(w.obligations().is_empty());
    at(&mut w, 30);
    w.apply_contract(settle("s3", 30, id)).unwrap();
    assert!(w.economy().contracts[&id].failed);
    let arrears = |resource, amount: i64, cause: &str| {
        (PROVIDER, CUSTOMER, resource, amount, 33, cause.to_string())
    };
    assert_eq!(
        owed(&w),
        [
            arrears(FOOD, 1, "contract_arrears"),
            arrears(MONEY, 2, "contract_penalty"),
            arrears(FOOD, 1, "contract_arrears"),
            arrears(MONEY, 2, "contract_penalty"),
            arrears(MONEY, 5, "contract_failure_penalty"),
        ]
    );
    w.validate().unwrap();
    assert_eq!(rt(&w), w);
    // A penalty with a changed amount is not accepted on load.
    let mut forged = serde_json::to_value(&w).unwrap();
    let principal = forged
        .pointer_mut("/obligation_journal/receipts/1/input/command/terms/principal")
        .unwrap();
    assert_eq!(*principal, json!(2));
    *principal = json!(1);
    assert!(serde_json::from_value::<World>(forged).is_err());
    // Paying a penalty settles it and brings nothing back.
    at(&mut w, 31);
    w.inject_resource(PROVIDER, MONEY, q(2), "windfall")
        .unwrap();
    let input = ObligationInput {
        input_id: "fine".into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: "proof-fine".into(),
        command: ObligationCommand::Pay {
            by: owner(PROVIDER),
            obligation: w.obligations()[1].id,
            amount: q(2),
        },
    };
    w.apply_obligation(input).unwrap();
    assert_eq!(w.obligations().len(), 5);
    assert_eq!(w.obligations()[1].status, ObligationStatus::Settled);
    w.validate().unwrap();
    assert_eq!(rt(&w), w);

    // A contract that declares none owes only the goods.
    let mut plain = world(lean);
    let none = LateTerms {
        penalties: None,
        ..late
    };
    let (id, _) = create(&mut plain, local_late("c", none));
    for (name, tick) in [("s1", 10), ("s2", 20), ("s3", 30)] {
        at(&mut plain, tick);
        plain.apply_contract(settle(name, tick, id)).unwrap();
    }
    assert_eq!(
        owed(&plain),
        [
            arrears(FOOD, 1, "contract_arrears"),
            arrears(FOOD, 1, "contract_arrears"),
        ]
    );
    // A negative penalty cannot be declared: it does not parse, or the
    // contract is refused.
    let mut wire = serde_json::to_value(penalties).unwrap();
    wire["shortage"] = json!(-1);
    if let Ok(negative) = serde_json::from_value::<Penalties>(wire) {
        let mut w = world(lean);
        let terms = LateTerms {
            penalties: Some(negative),
            ..late
        };
        reject(&mut w, local_late("neg", terms));
    }
}

/// A contract may charge its penalties at the moment of the fault instead:
/// the penalty for a missed period is owed at once, and catching up later
/// does not undo it. Nothing is charged for it a second time at the end.
#[test]
fn a_contract_may_charge_its_penalties_at_the_moment_of_the_fault() {
    use fde_core::economy::{Penalties, PenaltyDue};
    let late = LateTerms {
        due_after_ticks: 3,
        rate_ppm: 0,
        interest_period_ticks: 0,
        grace_ticks: 0,
        late_fee: q(0),
        compound: false,
        missed_limit: 2,
        penalties: Some(Penalties {
            shortage: q(2),
            deferral: q(0),
            lost_shipment: q(0),
            failure: q(5),
            due: PenaltyDue::AtFault,
        }),
    };
    let owed = |w: &World| -> Vec<(AccountId, ResourceId, i64, u64, String)> {
        w.obligations()
            .iter()
            .map(|debt| {
                assert_eq!(debt.terms.creditor, CUSTOMER);
                (
                    debt.terms.debtor,
                    debt.terms.resource,
                    debt.terms.principal.scaled(),
                    debt.terms.due_at.get(),
                    debt.terms.cause.clone(),
                )
            })
            .collect()
    };
    let row = |resource, amount: i64, due: u64, cause: &str| {
        (PROVIDER, resource, amount, due, cause.to_string())
    };
    // The provider holds food for the first period only.
    let mut w = world(lean);
    let (id, _) = create(&mut w, local_late("c", late));
    at(&mut w, 10);
    w.apply_contract(settle("s1", 10, id)).unwrap();
    assert!(w.obligations().is_empty());
    at(&mut w, 20);
    w.apply_contract(settle("s2", 20, id)).unwrap();
    // Owed at once, though the contract may still catch up.
    assert_eq!(owed(&w), [row(MONEY, 2, 23, "contract_penalty")]);
    w.validate().unwrap();
    assert_eq!(rt(&w), w);
    // A changed amount is not accepted on load.
    let mut forged = serde_json::to_value(&w).unwrap();
    let principal = forged
        .pointer_mut("/obligation_journal/receipts/0/input/command/terms/principal")
        .unwrap();
    *principal = json!(1);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let mut supplied = w.clone();

    // Missed again: the second penalty at once, then the goods and the
    // failure penalty at the end, and no penalty for the periods twice.
    at(&mut w, 30);
    w.apply_contract(settle("s3", 30, id)).unwrap();
    assert!(w.economy().contracts[&id].failed);
    assert_eq!(
        owed(&w),
        [
            row(MONEY, 2, 23, "contract_penalty"),
            row(MONEY, 2, 33, "contract_penalty"),
            row(FOOD, 1, 33, "contract_arrears"),
            row(FOOD, 1, 33, "contract_arrears"),
            row(MONEY, 5, 33, "contract_failure_penalty"),
        ]
    );
    w.validate().unwrap();
    assert_eq!(rt(&w), w);

    // Supplied again in time, the contract catches up and the penalty
    // already charged stays owed.
    at(&mut supplied, 25);
    supplied
        .inject_resource(PROVIDER, FOOD, q(5), "harvest")
        .unwrap();
    at(&mut supplied, 30);
    supplied.apply_contract(settle("s3", 30, id)).unwrap();
    let c = &supplied.economy().contracts[&id];
    assert!(c.active && !c.failed && c.shortfalls.is_empty());
    assert_eq!(owed(&supplied), [row(MONEY, 2, 23, "contract_penalty")]);
    supplied.validate().unwrap();
    assert_eq!(rt(&supplied), supplied);
}

/// A contract declares the terms its debts are born with: when they fall
/// due, the interest, the grace, the fee and whether interest compounds.
#[test]
fn a_contract_s_debts_are_born_with_the_late_terms_it_declared() {
    use fde_core::world::{ArrearsTerms, InterestRule};
    let late = LateTerms {
        due_after_ticks: 5,
        rate_ppm: 500_000,
        interest_period_ticks: 4,
        grace_ticks: 2,
        late_fee: q(1),
        compound: true,
        missed_limit: 0,
        penalties: None,
    };
    let mut w = world(lean);
    let (id, _) = create(&mut w, local_late("c", late));
    assert_eq!(w.economy().contracts[&id].late, Some(late));
    at(&mut w, 20);
    w.apply_contract(settle("s1", 20, id)).unwrap();
    at(&mut w, 25);
    w.apply_contract(cancel("end", 25, ORG1, id)).unwrap();
    let terms = &w.obligations()[0].terms;
    assert_eq!((terms.principal, terms.due_at), (q(2), Tick::new(30)));
    assert_eq!(
        terms.interest,
        Some(InterestRule {
            rate_ppm: 500_000,
            period_ticks: 4,
        })
    );
    assert_eq!(
        terms.arrears,
        Some(ArrearsTerms {
            grace_ticks: 2,
            late_fee: q(1),
            compound: true,
        })
    );
    // Two periods late: the fee once the grace ended, and interest on
    // interest. 2, then 3 after one period, then fee and half again.
    at(&mut w, 38);
    let owed = w
        .obligation_owed(w.obligations()[0].id, Tick::new(38))
        .unwrap();
    assert!(owed.interest > q(2), "{owed:?}");
    w.validate().unwrap();
    assert_eq!(rt(&w), w);
    // No interest declared: none on the debt; no terms at all: a plain debt.
    let plain = LateTerms {
        rate_ppm: 0,
        interest_period_ticks: 0,
        compound: false,
        late_fee: q(0),
        grace_ticks: 0,
        ..late
    };
    let mut w = world(lean);
    let (id, _) = create(&mut w, local_late("c", plain));
    at(&mut w, 20);
    w.apply_contract(settle("s1", 20, id)).unwrap();
    w.apply_contract(cancel("end", 20, ORG1, id)).unwrap();
    let terms = &w.obligations()[0].terms;
    assert_eq!((terms.interest, terms.arrears), (None, None));
    assert_eq!(terms.due_at, Tick::new(25));
    // Terms that could not make a debt are refused when the contract is made.
    for bad in [
        LateTerms {
            rate_ppm: 1_000_001,
            ..late
        },
        LateTerms {
            interest_period_ticks: 0,
            ..late
        },
        LateTerms {
            rate_ppm: 0,
            interest_period_ticks: 0,
            ..late
        },
        LateTerms {
            rate_ppm: 0,
            ..late
        },
    ] {
        let mut w = world(lean);
        reject(&mut w, local_late("c", bad));
    }
}
