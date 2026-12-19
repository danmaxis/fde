//! World-level LOCAL one-off trade offers (doc 05 §6/§7/§13, E06).
//!
//! These tests pin the public contract `World::apply_offer` /
//! `World::offer_receipts`, the schema-10 `offer_journal` store and its
//! `world_offer_phase:` markers over real Economy `make_offer`, `accept_offer`,
//! `cancel_offer` and `fail_offer` semantics. `source`/`proof` are
//! consistency provenance, not authentication. There is no automatic expiry
//! driver and no physical environment dependency.
//!
//! Honest gaps (not faked here):
//! - An account owned by a *dissolved* organization cannot be reached through
//!   World APIs, because a merger or dissolution remaps every source account.
//!   The dissolved-owner case is therefore covered only as "the predecessor
//!   owner can no longer act" after a real merger.
//! - When both current owners are inactive, nobody may close the offer and the
//!   hold stays reserved. That is the accepted policy (no detached host
//!   override), so it is asserted as a known stuck hold, not as a fix.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    economy::{
        AccountId, AccountOwner, Economy, EconomyError, LedgerEntry, LedgerId, LedgerMovement,
        OfferId, ProductionPlan, ReservationId, RouteSummary, StockLocation, TariffSettlement,
    },
    institutions::{
        AuthorizationRequest, GovernancePolicy, Institutions, LifecycleMode, Organization,
    },
    justice::{Justice, LegalProfile},
    people::{
        ActionCapability, ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig,
        DecisionConfig, Individual, Need, NeedRelief, NeedValue,
    },
    resources::{Catalogue, ProductionAuthority, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, BudgetAuthorization, BudgetCancellationPolicy,
        BudgetCommitRequest, ContractCommand, ContractInput, LifeChange, LifecycleRequest,
        OfferCommand, OfferInput, OfferReceipt, ProductionAvailability, ProductionCommand,
        ProductionEvidence, ProductionInput, ProductionOutcome, StatusObservation, World,
        WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const SELLER: AccountId = AccountId(1);
const BUYER: AccountId = AccountId(2);
const PERSON: AccountId = AccountId(3);
const DEAD_ACC: AccountId = AccountId(4);
const FAR: AccountId = AccountId(5);
const HEAD_S: AccountId = AccountId(6);
const HEAD_B: AccountId = AccountId(7);
const SELLER2: AccountId = AccountId(8);
const BUYER2: AccountId = AccountId(9);
const OTHER: AccountId = AccountId(10);
const MONEY: ResourceId = ResourceId(1);
const GOODS: ResourceId = ResourceId(2);
const ADVICE: ResourceId = ResourceId(3);
const ORG1: AccountOwner = AccountOwner::Organization(OrganizationId(1));
const ORG2: AccountOwner = AccountOwner::Organization(OrganizationId(2));
const P1: AccountOwner = AccountOwner::Person(PersonId(1));
const P2: AccountOwner = AccountOwner::Person(PersonId(2));
const P3: AccountOwner = AccountOwner::Person(PersonId(3));
const PHASE: &str = "world_offer_phase:";

type Shape = (
    ResourceId,
    i64,
    Option<AccountId>,
    Option<AccountId>,
    String,
    String,
    LedgerMovement,
);

fn q(value: i64) -> Quantity {
    Quantity::from_scaled(value).unwrap()
}

fn owner(account: AccountId) -> AccountOwner {
    match account.0 {
        1 | 6 | 8 => ORG1,
        3 => P1,
        4 => P2,
        10 => P3,
        _ => ORG2,
    }
}

fn catalogue() -> Catalogue {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(MONEY, "credits"), (GOODS, "goods")] {
        let mut resource = ResourceDefinition::stock(id, name, "goods", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    catalogue
        .insert(ResourceDefinition::service(
            ADVICE, "advice", "service", "unit",
        ))
        .unwrap();
    catalogue
}

/// Seller and buyer organizations, a live person, a dead estate, a remote
/// buyer account, two headless accounts, a second account of each organization
/// and a second live person, all at fixed ids.
fn base() -> Economy {
    let mut economy = Economy::new(catalogue());
    for (account, location) in [
        (SELLER, Some(1)),
        (BUYER, Some(1)),
        (PERSON, Some(1)),
        (DEAD_ACC, Some(1)),
        (FAR, Some(2)),
        (HEAD_S, None),
        (HEAD_B, None),
        (SELLER2, Some(1)),
        (BUYER2, Some(1)),
        (OTHER, Some(1)),
    ] {
        let id = economy
            .create_account(owner(account), location.map(StockLocation))
            .unwrap();
        assert_eq!(id, account);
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

fn try_assemble(tick: u64, economy: Economy) -> Result<World, WorldError> {
    let organizations = [1, 2].map(|id| {
        let policy = GovernancePolicy::Decentralized { local_limit: 1 };
        Organization::new(OrganizationId(id), format!("Organization {id}"), policy).unwrap()
    });
    let mut estate = Individual::new(PersonId(2), "estate");
    estate.die(Tick::ZERO).expect("valid death record");
    let people = BTreeMap::from([
        (PersonId(1), Individual::new(PersonId(1), "buyer")),
        (PersonId(2), estate),
        (PersonId(3), Individual::new(PersonId(3), "neighbour")),
    ]);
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
}

fn assemble(tick: u64, economy: Economy) -> World {
    try_assemble(tick, economy).unwrap()
}

fn world(prepare: impl FnOnce(&mut Economy)) -> World {
    let mut economy = base();
    prepare(&mut economy);
    assemble(0, economy)
}

fn input(id: &str, at: u64, command: OfferCommand) -> OfferInput {
    OfferInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

fn make_cmd(
    seller_by: AccountOwner,
    seller: AccountId,
    buyer: AccountId,
    (good, amount): (ResourceId, i64),
    (payment, price): (ResourceId, i64),
    expires: u64,
) -> OfferCommand {
    OfferCommand::Make {
        seller_by,
        seller,
        buyer,
        good,
        amount: q(amount),
        payment,
        price: q(price),
        expires: Tick::new(expires),
    }
}

/// Goods for credits, signed by the seller account's fixture owner.
fn make(
    id: &str,
    at: u64,
    seller: AccountId,
    buyer: AccountId,
    amount: i64,
    price: i64,
) -> OfferInput {
    let command = make_cmd(
        owner(seller),
        seller,
        buyer,
        (GOODS, amount),
        (MONEY, price),
        100,
    );
    input(id, at, command)
}

fn signed_by(mut proposal: OfferInput, by: AccountOwner) -> OfferInput {
    if let OfferCommand::Make { seller_by, .. } = &mut proposal.command {
        *seller_by = by;
    }
    proposal
}

fn accept(id: &str, at: u64, buyer_by: AccountOwner, offer: OfferId) -> OfferInput {
    input(id, at, OfferCommand::Accept { buyer_by, offer })
}

fn cancel(id: &str, at: u64, by: AccountOwner, offer: OfferId) -> OfferInput {
    input(id, at, OfferCommand::Cancel { by, offer })
}

fn fail(id: &str, at: u64, by: AccountOwner, offer: OfferId, cause: &str) -> OfferInput {
    let cause = cause.to_string();
    input(id, at, OfferCommand::Fail { by, offer, cause })
}

fn apply(w: &mut World, offer_input: OfferInput) -> OfferReceipt {
    let id = offer_input.input_id.clone();
    w.apply_offer(offer_input)
        .unwrap_or_else(|error| panic!("{id}: {error:?}"))
}

fn reject(w: &mut World, rejected: OfferInput) {
    let before = w.clone();
    let id = rejected.input_id.clone();
    let result = w.apply_offer(rejected);
    assert!(result.is_err(), "{id} was accepted: {result:?}");
    assert_eq!(*w, before, "{id} mutated the World");
}

fn rows(w: &World, r: &OfferReceipt) -> Vec<LedgerEntry> {
    r.ledger_ids
        .iter()
        .map(|id| {
            w.economy()
                .ledger
                .iter()
                .find(|entry| entry.id == *id)
                .cloned()
                .expect("receipted ledger row")
        })
        .collect()
}

fn shape(entry: &LedgerEntry) -> Shape {
    (
        entry.resource,
        entry.quantity.scaled(),
        entry.from,
        entry.to,
        entry.cause.clone(),
        entry.operation.clone(),
        entry.movement,
    )
}

fn shapes(entries: &[LedgerEntry]) -> Vec<Shape> {
    entries.iter().map(shape).collect()
}

fn ids(entries: &[LedgerEntry]) -> Vec<LedgerId> {
    entries.iter().map(|entry| entry.id).collect()
}

fn reserve_row(account: AccountId, resource: ResourceId, amount: i64, cause: &str) -> Shape {
    (
        resource,
        amount,
        Some(account),
        Some(account),
        cause.into(),
        "reserve".into(),
        LedgerMovement::BucketMovement,
    )
}

/// Cancel and Fail release the goods hold with the hold purpose as cause.
fn release_row(account: AccountId, resource: ResourceId, amount: i64) -> Shape {
    (
        resource,
        amount,
        Some(account),
        Some(account),
        "trade_goods".into(),
        "release".into(),
        LedgerMovement::BucketMovement,
    )
}

fn transfer_row(
    from: AccountId,
    to: AccountId,
    resource: ResourceId,
    amount: i64,
    cause: &str,
) -> Shape {
    (
        resource,
        amount,
        Some(from),
        Some(to),
        cause.into(),
        "reserved_transfer".into(),
        LedgerMovement::Transfer,
    )
}

fn contiguous(ledger_ids: &[LedgerId]) -> bool {
    ledger_ids.windows(2).all(|pair| pair[1].0 == pair[0].0 + 1)
}

/// (available, reserved) in scaled units.
fn bal(w: &World, account: AccountId, resource: ResourceId) -> (i64, i64) {
    let b = w.economy().try_balance(account, resource).unwrap();
    (b.available.scaled(), b.reserved.scaled())
}

fn total(w: &World, resource: ResourceId) -> i64 {
    w.economy()
        .accounts
        .values()
        .filter_map(|account| account.balances.get(&resource))
        .map(|b| {
            b.available.scaled()
                + b.reserved.scaled()
                + b.in_transit.scaled()
                + b.inaccessible.scaled()
        })
        .sum()
}

fn tail(w: &World) -> u64 {
    w.economy().ledger.iter().map(|e| e.id.0).max().unwrap_or(0)
}

fn ownership_tail(w: &World) -> u64 {
    w.economy()
        .ownership_history
        .values()
        .flatten()
        .map(|event| event.sequence)
        .max()
        .unwrap_or(0)
}

/// Economy keeps its allocators private; its own serialization exposes them.
fn counter(w: &World, key: &str) -> u64 {
    serde_json::to_value(w.economy()).unwrap()[key]
        .as_u64()
        .expect("economy allocator")
}

fn is_open(w: &World, id: OfferId) -> bool {
    let offer = &w.economy().offers[&id];
    !offer.completed
        && !offer.cancelled
        && !offer.failed
        && offer
            .reservation
            .is_some_and(|hold| w.economy().reservations.contains_key(&hold))
}

fn snapshot(w: &World) -> Value {
    serde_json::to_value(w).unwrap()
}

fn load(value: Value) -> Result<World, serde_json::Error> {
    serde_json::from_value(value)
}

fn roundtrip(w: &World) {
    assert_eq!(load(snapshot(w)).unwrap(), *w);
}

fn reject_load(original: &Value, forged: Value, name: &str) {
    assert_ne!(original, &forged, "{name}: unchanged forgery");
    assert!(load(forged).is_err(), "{name} was accepted");
}

fn economy_loads(s: &Value) {
    assert!(
        serde_json::from_value::<Economy>(s["economy"].clone()).is_ok(),
        "the forged Economy is internally consistent"
    );
}

/// The canonical phase marker is the whole typed receipt.
fn marker(r: &OfferReceipt) -> String {
    format!("{PHASE}{}", serde_json::to_string(r).unwrap())
}

/// The canonical status-phase marker for the observation named by `input_id`,
/// rebuilt from the serialized observations exactly as `legal.rs` derives it
/// (field order is part of the marker text).
fn marker_for(observations: &Value, input_id: &Value) -> String {
    let id = input_id.as_str().expect("observation id");
    let observation = &observations[id];
    format!(
        "world_status_phase:{{\"input_id\":{},\"subject\":{},\"change\":{},\"at\":{}}}",
        json!(id),
        observation["subject"],
        observation["change"],
        observation["observed_at"],
    )
}

/// Edit one receipt through its real type and re-seal its marker, so only the
/// semantic forgery can cause a rejection.
fn forge(mut s: Value, index: usize, edit: impl FnOnce(&mut OfferReceipt)) -> Value {
    let mut r: OfferReceipt =
        serde_json::from_value(s["offer_journal"]["receipts"][index].clone()).unwrap();
    edit(&mut r);
    s["offer_journal"]["receipts"][index] = serde_json::to_value(&r).unwrap();
    s["institutions"]["history"][r.phase_history_index] = json!(marker(&r));
    s
}

fn rename_offer(s: &mut Value, from: u64, to: u64) {
    let offers = s["economy"]["offers"].as_object_mut().unwrap();
    let mut offer = offers.remove(&from.to_string()).expect("known offer");
    offer["id"] = json!(to);
    offers.insert(to.to_string(), offer);
}

/// Tag-agnostic injection into a serialized command: top level for an
/// internally tagged enum, otherwise inside the single variant body.
fn inject_command(command: &mut Value) {
    if command.get("kind").is_some() {
        command["injected"] = json!(true);
        return;
    }
    let object = command.as_object_mut().expect("serialized command");
    assert_eq!(object.len(), 1, "externally tagged command");
    let body = object.values_mut().next().unwrap();
    body["injected"] = json!(true);
}

fn strip(s: &Value, schema: u32, keys: &[&str]) -> Value {
    let mut s = s.clone();
    s["schema_version"] = json!(schema);
    for key in keys {
        s.as_object_mut().unwrap().remove(*key);
    }
    s
}

fn status(id: &str, subject: u64, at: u64, change: LifeChange) -> StatusObservation {
    StatusObservation {
        input_id: id.into(),
        subject: PersonId(subject),
        observed_at: Tick::new(at),
        change,
        source: "host".into(),
        proof: "confirmed".into(),
    }
}

#[test]
fn local_trade_reserves_at_proposal_settles_in_order_and_conserves() {
    let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 30)]));
    let (goods, money) = (total(&w, GOODS), total(&w, MONEY));
    let (len, before, owners) = (w.economy().ledger.len(), tail(&w), ownership_tail(&w));
    let proposal = make("make", 0, SELLER, PERSON, 10, 30);
    let made = w.apply_offer(proposal.clone()).unwrap();
    assert_eq!(made.offer, OfferId(1));
    assert_eq!(
        (made.sequence, made.tick, made.rules_revision),
        (1, Tick::ZERO, w.rules_revision())
    );
    assert_eq!(made.input, proposal);
    assert_eq!(
        (made.ledger_before, made.ownership_sequence),
        (before, owners)
    );
    assert_eq!(
        made.parties,
        vec![(SELLER, ORG1), (PERSON, P1)],
        "seller then buyer"
    );
    assert_eq!(made.reservation_ids, vec![ReservationId(1)]);
    let added = w.economy().ledger[len..].to_vec();
    assert_eq!(
        shapes(&added),
        vec![reserve_row(SELLER, GOODS, 10, "trade_goods")]
    );
    assert_eq!(made.ledger_ids, ids(&added));
    assert_eq!(
        w.economy().offers[&made.offer].reservation,
        Some(ReservationId(1))
    );
    assert!(is_open(&w, made.offer));
    assert_eq!(
        w.economy().reservations[&ReservationId(1)].purpose,
        "trade_goods"
    );
    assert_eq!(bal(&w, SELLER, GOODS), (0, 10));
    assert_eq!(bal(&w, PERSON, MONEY), (30, 0), "no buyer hold at proposal");
    assert_eq!(w.offer_receipts(), std::slice::from_ref(&made));
    assert_eq!(
        w.institutions().history[made.phase_history_index],
        marker(&made)
    );
    roundtrip(&w);

    let (len, before) = (w.economy().ledger.len(), tail(&w));
    let done = apply(&mut w, accept("accept", 0, P1, made.offer));
    assert_eq!(
        (done.sequence, done.offer, done.ledger_before),
        (2, made.offer, before)
    );
    assert_eq!(done.parties, made.parties);
    assert_eq!(
        done.reservation_ids,
        vec![ReservationId(1), ReservationId(2)],
        "the goods hold, then the payment hold allocated and consumed in the same call"
    );
    let added = w.economy().ledger[len..].to_vec();
    assert_eq!(
        shapes(&added),
        vec![
            reserve_row(PERSON, MONEY, 30, "trade_payment"),
            transfer_row(SELLER, PERSON, GOODS, 10, "trade_goods"),
            transfer_row(PERSON, SELLER, MONEY, 30, "trade_payment"),
        ]
    );
    assert_eq!(done.ledger_ids, ids(&added));
    assert!(contiguous(&done.ledger_ids));
    assert!(done.phase_history_index > made.phase_history_index);
    assert_eq!(
        w.institutions().history[done.phase_history_index],
        marker(&done)
    );
    let offer = &w.economy().offers[&made.offer];
    assert!(offer.completed && !offer.cancelled && !offer.failed);
    assert!(offer.reservation.is_none() && offer.shipment.is_none());
    assert!(w.economy().reservations.is_empty());
    assert!(
        w.economy().shipments.is_empty(),
        "a local trade never ships"
    );
    assert_eq!(bal(&w, SELLER, GOODS), (0, 0));
    assert_eq!(bal(&w, SELLER, MONEY), (30, 0));
    assert_eq!(bal(&w, PERSON, GOODS), (10, 0));
    assert_eq!(bal(&w, PERSON, MONEY), (0, 0));
    assert_eq!(
        (total(&w, GOODS), total(&w, MONEY)),
        (goods, money),
        "nothing is created or destroyed"
    );
    assert_eq!(
        w.institutions().organizations[&OrganizationId(1)].resources,
        vec![(MONEY, q(30))]
    );
    assert_eq!(w.offer_receipts().len(), 2);
    roundtrip(&w);
}

#[test]
fn buyer_funding_is_checked_only_at_acceptance_and_reserved_stock_cannot_pay() {
    let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 30)]));
    // The buyer neither consents nor holds any payment at proposal time.
    assert_eq!(bal(&w, BUYER, MONEY), (0, 0));
    let unfunded = apply(&mut w, make("unfunded", 0, SELLER, BUYER, 4, 5)).offer;
    let before = w.clone();
    assert_eq!(
        w.apply_offer(accept("broke", 0, ORG2, unfunded)),
        Err(WorldError::Economy(EconomyError::InsufficientAvailable))
    );
    assert_eq!(w, before);
    assert!(is_open(&w, unfunded));
    // The seller must hold the goods as available stock at proposal.
    assert_eq!(
        w.apply_offer(make("too-much", 0, SELLER, PERSON, 7, 30)),
        Err(WorldError::Economy(EconomyError::InsufficientAvailable))
    );
    assert_eq!(w, before);
    let wanted = apply(&mut w, make("wanted", 0, SELLER, PERSON, 6, 30)).offer;
    // The buyer's own open offer reserves its credits, and reserved stock is
    // not available to pay for anything else.
    let own_terms = make_cmd(P1, PERSON, BUYER, (MONEY, 30), (GOODS, 1), 100);
    let own = apply(&mut w, input("own", 0, own_terms)).offer;
    assert_eq!(bal(&w, PERSON, MONEY), (0, 30));
    let before = w.clone();
    assert_eq!(
        w.apply_offer(accept("held", 0, P1, wanted)),
        Err(WorldError::Economy(EconomyError::InsufficientAvailable))
    );
    assert_eq!(w, before);
    assert!(is_open(&w, wanted));
    apply(&mut w, cancel("free", 0, P1, own));
    assert_eq!(bal(&w, PERSON, MONEY), (30, 0));
    // The rejected input id was never consumed.
    apply(&mut w, accept("held", 0, P1, wanted));
    assert_eq!(bal(&w, PERSON, GOODS), (6, 0));
    assert_eq!(bal(&w, PERSON, MONEY), (0, 0));
    assert_eq!(bal(&w, SELLER, MONEY), (30, 0));
    assert_eq!(bal(&w, SELLER, GOODS), (0, 4));
    // Buyer-side refusal is a receipted failure returning the seller's goods.
    let refused = apply(&mut w, fail("refuse", 0, ORG2, unfunded, "declined"));
    assert_eq!(
        shapes(&rows(&w, &refused)),
        vec![release_row(SELLER, GOODS, 4)]
    );
    assert_eq!(bal(&w, SELLER, GOODS), (4, 0));
    roundtrip(&w);
}

#[test]
fn same_resource_trade_requires_prefunded_payment() {
    let mut w = world(|e| fund(e, &[(SELLER, MONEY, 10), (BUYER, MONEY, 8)]));
    let money = total(&w, MONEY);
    let swap = |id: &str, buyer: AccountId| {
        input(
            id,
            0,
            make_cmd(ORG1, SELLER, buyer, (MONEY, 5), (MONEY, 3), 100),
        )
    };
    let unfunded = apply(&mut w, swap("unfunded", PERSON)).offer;
    let funded = apply(&mut w, swap("funded", BUYER)).offer;
    assert_eq!(bal(&w, SELLER, MONEY), (0, 10));
    let before = w.clone();
    assert_eq!(
        w.apply_offer(accept("circular", 0, P1, unfunded)),
        Err(WorldError::Economy(EconomyError::InsufficientAvailable)),
        "incoming goods cannot fund their own payment"
    );
    assert_eq!(w, before);
    let done = apply(&mut w, accept("prefunded", 0, ORG2, funded));
    assert_eq!(
        shapes(&rows(&w, &done)),
        vec![
            reserve_row(BUYER, MONEY, 3, "trade_payment"),
            transfer_row(SELLER, BUYER, MONEY, 5, "trade_goods"),
            transfer_row(BUYER, SELLER, MONEY, 3, "trade_payment"),
        ]
    );
    assert_eq!(bal(&w, SELLER, MONEY), (3, 5));
    assert_eq!(bal(&w, BUYER, MONEY), (10, 0));
    apply(&mut w, cancel("withdraw", 0, ORG1, unfunded));
    assert_eq!(bal(&w, SELLER, MONEY), (8, 0));
    assert_eq!(total(&w, MONEY), money);
    roundtrip(&w);
}

#[test]
fn zero_terms_follow_economy_legality_and_same_owner_accounts_may_trade() {
    let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10), (SELLER2, MONEY, 10)]));
    let (goods, money) = (total(&w, GOODS), total(&w, MONEY));
    // A zero-price gift is an Economy-valid offer; World does not ban it.
    let gift = apply(&mut w, make("gift", 0, SELLER, PERSON, 2, 0));
    let taken = apply(&mut w, accept("take", 0, P1, gift.offer));
    assert_eq!(
        shapes(&rows(&w, &taken)),
        vec![
            reserve_row(PERSON, MONEY, 0, "trade_payment"),
            transfer_row(SELLER, PERSON, GOODS, 2, "trade_goods"),
            transfer_row(PERSON, SELLER, MONEY, 0, "trade_payment"),
        ]
    );
    assert!(w.economy().offers[&gift.offer].completed);
    assert_eq!(bal(&w, PERSON, GOODS), (2, 0));
    // A zero amount is equally Economy-valid and keeps its real zero hold.
    let empty = apply(&mut w, make("empty", 0, SELLER, PERSON, 0, 1));
    assert_eq!(
        shapes(&rows(&w, &empty)),
        vec![reserve_row(SELLER, GOODS, 0, "trade_goods")]
    );
    assert!(is_open(&w, empty.offer));
    let withdrawn = apply(&mut w, cancel("withdraw", 0, ORG1, empty.offer));
    assert_eq!(
        shapes(&rows(&w, &withdrawn)),
        vec![release_row(SELLER, GOODS, 0)]
    );
    // One account cannot trade with itself, and services are never stock.
    for rejected in [
        input(
            "self",
            0,
            make_cmd(ORG1, SELLER, SELLER, (GOODS, 1), (MONEY, 1), 100),
        ),
        input(
            "service-good",
            0,
            make_cmd(ORG1, SELLER, PERSON, (ADVICE, 1), (MONEY, 1), 100),
        ),
        input(
            "service-payment",
            0,
            make_cmd(ORG1, SELLER, PERSON, (GOODS, 1), (ADVICE, 1), 100),
        ),
    ] {
        reject(&mut w, rejected);
    }
    // Distinct accounts of one owner are separate stock positions.
    let org = w.institutions().organizations[&OrganizationId(1)]
        .resources
        .clone();
    let internal_terms = make_cmd(ORG1, SELLER, SELLER2, (GOODS, 3), (MONEY, 4), 100);
    let internal = apply(&mut w, input("internal", 0, internal_terms));
    assert_eq!(internal.parties, vec![(SELLER, ORG1), (SELLER2, ORG1)]);
    apply(&mut w, accept("internal-accept", 0, ORG1, internal.offer));
    assert_eq!(bal(&w, SELLER, GOODS), (5, 0));
    assert_eq!(bal(&w, SELLER2, GOODS), (3, 0));
    assert_eq!(bal(&w, SELLER, MONEY), (4, 0));
    assert_eq!(bal(&w, SELLER2, MONEY), (6, 0));
    assert_eq!(
        w.institutions().organizations[&OrganizationId(1)].resources,
        org,
        "an internal trade moves nothing out of the owner"
    );
    assert_eq!((total(&w, GOODS), total(&w, MONEY)), (goods, money));
    roundtrip(&w);
}

#[test]
fn terminal_offers_reject_every_later_command_atomically() {
    let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 10)]));
    let sold = apply(&mut w, make("sold", 0, SELLER, PERSON, 1, 1)).offer;
    apply(&mut w, accept("accept", 0, P1, sold));
    let withdrawn = apply(&mut w, make("withdrawn", 0, SELLER, PERSON, 2, 1)).offer;
    let cancelled = apply(&mut w, cancel("cancel", 0, ORG1, withdrawn));
    let refused = apply(&mut w, make("refused", 0, SELLER, PERSON, 2, 1)).offer;
    let failed = apply(&mut w, fail("fail", 0, P1, refused, "declined"));
    let spoiled = apply(&mut w, make("spoiled", 0, SELLER, PERSON, 1, 1)).offer;
    apply(&mut w, fail("spoil", 0, ORG1, spoiled, "stock_spoiled"));
    // Cancel and Fail write the same hold-purpose release row; only the offer
    // record says which happened and why.
    assert_eq!(
        shapes(&rows(&w, &cancelled)),
        vec![release_row(SELLER, GOODS, 2)]
    );
    assert_eq!(
        shapes(&rows(&w, &failed)),
        vec![release_row(SELLER, GOODS, 2)]
    );
    assert_eq!(cancelled.reservation_ids.len(), 1);
    assert_eq!(failed.reservation_ids.len(), 1);
    let c = &w.economy().offers[&withdrawn];
    assert!(c.cancelled && !c.failed && c.failure_cause.is_none());
    let f = &w.economy().offers[&refused];
    assert!(f.failed && !f.cancelled);
    assert_eq!(f.failure_cause.as_deref(), Some("declined"));
    let receipts = w.offer_receipts().len();
    for (n, offer) in [sold, withdrawn, refused, spoiled, OfferId(99)]
        .into_iter()
        .enumerate()
    {
        reject(&mut w, accept(&format!("accept-{n}"), 0, P1, offer));
        reject(&mut w, cancel(&format!("cancel-{n}"), 0, ORG1, offer));
        reject(&mut w, fail(&format!("fail-{n}"), 0, ORG1, offer, "late"));
        reject(&mut w, fail(&format!("refuse-{n}"), 0, P1, offer, "late"));
    }
    assert_eq!(w.offer_receipts().len(), receipts);
    assert_eq!(bal(&w, SELLER, GOODS), (9, 0));
    roundtrip(&w);
}

#[test]
fn exact_retry_precedes_clock_validation_and_changed_payloads_conflict() {
    let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 10)]));
    let proposal = make("make", 0, SELLER, PERSON, 2, 3);
    let made = apply(&mut w, proposal.clone());
    w.set_tick(Tick::new(3)).unwrap();
    let before = w.clone();
    assert_eq!(w.apply_offer(proposal.clone()), Ok(made.clone()));
    assert_eq!(w, before, "an exact retry is immutable");
    let conflicts = [
        OfferInput {
            proof: "other".into(),
            ..proposal.clone()
        },
        OfferInput {
            source: "other".into(),
            ..proposal.clone()
        },
        OfferInput {
            observed_at: Tick::new(3),
            ..proposal.clone()
        },
        make("make", 0, SELLER, PERSON, 2, 4),
        cancel("make", 3, ORG1, made.offer),
    ];
    for conflict in conflicts {
        assert_eq!(w.apply_offer(conflict), Err(WorldError::ConflictingInput));
        assert_eq!(w, before);
    }
    // New inputs must be well formed and observed at the current tick.
    let stale = accept("stale", 2, P1, made.offer);
    let mut no_proof = accept("no-proof", 3, P1, made.offer);
    no_proof.proof.clear();
    let mut padded = accept("padded", 3, P1, made.offer);
    padded.source = " host".into();
    let empty_id = accept("", 3, P1, made.offer);
    for rejected in [stale, no_proof, padded, empty_id] {
        let result = w.apply_offer(rejected);
        assert!(
            matches!(
                result,
                Err(WorldError::InvalidObservation | WorldError::InvalidReceipt)
            ),
            "{result:?}"
        );
        assert_eq!(w, before);
    }
    let accepted_input = accept("accept", 3, P1, made.offer);
    let accepted = apply(&mut w, accepted_input.clone());
    assert_eq!(accepted.tick, Tick::new(3));
    w.set_tick(Tick::new(9)).unwrap();
    let after = w.clone();
    assert_eq!(w.apply_offer(accepted_input), Ok(accepted));
    assert_eq!(w, after);
    roundtrip(&w);
    // A loaded journal must hold each retry key once.
    let original = snapshot(&w);
    assert_eq!(
        load(forge(original.clone(), 1, |_| {})).unwrap(),
        w,
        "re-sealing alone is valid"
    );
    let duplicate = forge(original.clone(), 1, |r| r.input.input_id = "make".into());
    reject_load(&original, duplicate, "duplicate input id across receipts");
}

#[test]
fn expiry_is_inclusive_and_nothing_expires_without_an_explicit_command() {
    let mut economy = base();
    fund(&mut economy, &[(SELLER, GOODS, 10), (PERSON, MONEY, 10)]);
    let mut w = assemble(5, economy);
    let expiring = |id: &str, at: u64, expires: u64| {
        input(
            id,
            at,
            make_cmd(ORG1, SELLER, PERSON, (GOODS, 1), (MONEY, 1), expires),
        )
    };
    reject(&mut w, expiring("past", 5, 4));
    let last_tick = apply(&mut w, expiring("last-tick", 5, 5)).offer;
    apply(&mut w, accept("at-expiry", 5, P1, last_tick));
    assert!(
        w.economy().offers[&last_tick].completed,
        "expiry is inclusive"
    );
    let lapsing = apply(&mut w, expiring("lapsing", 5, 6)).offer;
    let lapsed = apply(&mut w, expiring("lapsed", 5, 6)).offer;
    let frozen = w.economy().offers[&lapsing].clone();
    let holds = w.economy().reservations.clone();
    w.set_tick(Tick::new(7)).unwrap();
    // Advancing the clock is not an expiry driver.
    assert_eq!(w.economy().offers[&lapsing], frozen);
    assert_eq!(w.economy().reservations, holds);
    assert!(is_open(&w, lapsing));
    reject(&mut w, accept("too-late", 7, P1, lapsing));
    assert!(is_open(&w, lapsing));
    let released = apply(&mut w, cancel("withdraw", 7, ORG1, lapsing));
    assert_eq!(
        shapes(&rows(&w, &released)),
        vec![release_row(SELLER, GOODS, 1)]
    );
    w.set_tick(Tick::new(20)).unwrap();
    apply(&mut w, fail("lapse", 20, P1, lapsed, "expired"));
    assert!(w.economy().reservations.is_empty());
    assert_eq!(bal(&w, SELLER, GOODS), (9, 0));
    roundtrip(&w);
}

#[test]
fn authority_follows_live_current_parties_without_a_custody_freeze() {
    let mut w = world(|e| {
        fund(
            e,
            &[
                (SELLER, GOODS, 10),
                (PERSON, GOODS, 10),
                (PERSON, MONEY, 10),
                (BUYER, MONEY, 20),
                (DEAD_ACC, GOODS, 5),
                (OTHER, MONEY, 5),
            ],
        )
    });
    // Economy alone has no liveness rule, so these rejections are World's.
    let mut bare = w.economy().clone();
    let (until, now) = (Tick::new(100), Tick::ZERO);
    bare.make_offer(SELLER, DEAD_ACC, GOODS, q(1), MONEY, q(1), until, now)
        .expect("Economy accepts a dead buyer account");
    bare.make_offer(DEAD_ACC, BUYER, GOODS, q(1), MONEY, q(1), until, now)
        .expect("Economy accepts a dead seller account");
    reject(&mut w, make("to-dead", 0, SELLER, DEAD_ACC, 1, 1));
    reject(&mut w, make("by-dead", 0, DEAD_ACC, BUYER, 1, 1));
    reject(
        &mut w,
        signed_by(make("forged-seller", 0, SELLER, BUYER, 1, 1), ORG2),
    );
    reject(
        &mut w,
        signed_by(make("buyer-signs", 0, SELLER, PERSON, 1, 1), P1),
    );
    // Proposal needs neither buyer consent nor buyer funds.
    let from_person = apply(&mut w, make("from-person", 0, PERSON, BUYER, 2, 3)).offer;
    let to_person = apply(&mut w, make("to-person", 0, SELLER, PERSON, 2, 3)).offer;
    let to_org = apply(&mut w, make("to-org", 0, SELLER, BUYER, 1, 1)).offer;
    let estate = apply(&mut w, make("estate", 0, PERSON, OTHER, 1, 1)).offer;
    let spoiled = apply(&mut w, make("spoiled", 0, SELLER, BUYER, 1, 1)).offer;
    // Only the current seller cancels; only the current buyer accepts; either
    // party fails with a well-formed cause.
    reject(&mut w, cancel("buyer-cancels", 0, ORG2, to_org));
    reject(&mut w, accept("seller-accepts", 0, ORG1, to_org));
    reject(&mut w, accept("stranger-accepts", 0, P3, to_org));
    reject(&mut w, fail("stranger-fails", 0, P3, to_org, "meddling"));
    reject(&mut w, fail("blank-cause", 0, ORG2, to_org, ""));
    reject(&mut w, fail("padded-cause", 0, ORG2, to_org, " declined"));
    apply(&mut w, fail("declined", 0, ORG2, to_org, "declined"));
    apply(
        &mut w,
        fail("seller-fails", 0, ORG1, spoiled, "stock_spoiled"),
    );
    assert_eq!(bal(&w, SELLER, GOODS), (8, 2));
    // Detention is a custody fact, not an automatic trade freeze.
    let mut held = w.clone();
    held.set_tick(Tick::new(1)).unwrap();
    held.apply_status(status("detain", 1, 1, LifeChange::Detained))
        .unwrap();
    apply(&mut held, accept("detained-accepts", 1, P1, to_person));
    apply(&mut held, make("detained-offers", 1, PERSON, BUYER, 1, 1));
    roundtrip(&held);
    // Death of a party moves authority to the surviving party only.
    let mut alive = w.clone();
    w.set_tick(Tick::new(2)).unwrap();
    w.apply_status(status("dead-1", 1, 2, LifeChange::Dead))
        .unwrap();
    w.apply_status(status("dead-3", 3, 2, LifeChange::Dead))
        .unwrap();
    apply(&mut alive, accept("seller-alive", 0, ORG2, from_person));
    reject(&mut w, accept("seller-dead", 2, ORG2, from_person));
    reject(&mut w, cancel("dead-cancels", 2, P1, from_person));
    let closed = apply(
        &mut w,
        fail("seller-gone", 2, ORG2, from_person, "seller_dead"),
    );
    assert_eq!(closed.parties, vec![(PERSON, P1), (BUYER, ORG2)]);
    assert_eq!(
        shapes(&rows(&w, &closed)),
        vec![release_row(PERSON, GOODS, 2)]
    );
    reject(&mut w, accept("buyer-dead", 2, P1, to_person));
    reject(&mut w, fail("dead-fails", 2, P1, to_person, "gone"));
    apply(&mut w, cancel("buyer-gone", 2, ORG1, to_person));
    // Both parties gone: no live current owner may close the offer and there
    // is no detached host override, so the hold stays reserved (known gap).
    for (n, by) in [P1, P3, ORG1, ORG2].into_iter().enumerate() {
        reject(&mut w, cancel(&format!("estate-cancel-{n}"), 2, by, estate));
        reject(
            &mut w,
            fail(&format!("estate-fail-{n}"), 2, by, estate, "estate"),
        );
    }
    assert!(is_open(&w, estate));
    assert_eq!(bal(&w, PERSON, GOODS), (9, 1));
    roundtrip(&w);
}

#[test]
fn same_tick_death_after_a_receipt_is_recorded_and_blocks_only_later_commands() {
    // Positive control: the same death, alone, is accepted at tick 0. Nothing
    // in this test may make death itself harder to observe.
    let mut control = world(|e| fund(e, &[(SELLER, GOODS, 10)]));
    assert_eq!(
        control.apply_status(status("dead-control", 1, 0, LifeChange::Dead)),
        Ok(true)
    );
    roundtrip(&control);
    // The buyer's owner proposes nothing here; the buyer is a live person when
    // the proposal is recorded and dies in the same tick afterwards.
    let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10)]));
    let made = apply(&mut w, make("make", 0, SELLER, PERSON, 4, 0));
    assert_eq!(
        w.apply_status(status("dead-buyer", 1, 0, LifeChange::Dead)),
        Ok(true),
        "a death observed after a same-tick receipt must still be recordable"
    );
    roundtrip(&w);
    // A new command by the dead person is rejected, and exactly as before this
    // change: no clock check can revive them.
    reject(&mut w, accept("late-accept", 0, P1, made.offer));
    // The exact retry is answered from the frozen journal, before any clock or
    // liveness check, even after the death and a later tick.
    let retry = make("make", 0, SELLER, PERSON, 4, 0);
    w.set_tick(Tick::new(3)).unwrap();
    assert_eq!(w.apply_offer(retry), Ok(made.clone()));
    roundtrip(&w);
}

#[test]
fn same_tick_death_after_a_person_signed_cancel_or_fail_is_recorded() {
    // Cancel is the seller's own act: a person seller signs it and then dies in
    // the same tick.
    let mut cancelled = world(|e| fund(e, &[(PERSON, GOODS, 10)]));
    let proposal = apply(&mut cancelled, make("make", 0, PERSON, BUYER, 2, 3));
    let revoked = apply(&mut cancelled, cancel("cancel", 0, P1, proposal.offer));
    assert_eq!(revoked.parties, proposal.parties);
    assert_eq!(
        cancelled.apply_status(status("dead-seller", 1, 0, LifeChange::Dead)),
        Ok(true),
        "a same-tick death after a signed cancellation must be recordable"
    );
    assert!(cancelled.economy().reservations.is_empty());
    roundtrip(&cancelled);

    // Fail may be declared by either live party, so the person seller records
    // it and only then dies.
    let mut failed = world(|e| fund(e, &[(PERSON, GOODS, 10)]));
    let proposal = apply(&mut failed, make("make", 0, PERSON, BUYER, 2, 3));
    apply(&mut failed, fail("fail", 0, P1, proposal.offer, "spoiled"));
    assert_eq!(
        failed.apply_status(status("dead-seller", 1, 0, LifeChange::Dead)),
        Ok(true)
    );
    roundtrip(&failed);

    // The buyer is the person here: acceptance is a buyer act.
    let mut taken = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 9)]));
    let proposal = apply(&mut taken, make("make", 0, SELLER, PERSON, 2, 3));
    apply(&mut taken, accept("accept", 0, P1, proposal.offer));
    assert_eq!(
        taken.apply_status(status("dead-buyer", 1, 0, LifeChange::Dead)),
        Ok(true)
    );
    roundtrip(&taken);

    // A seller who is a person, with the buyer still alive, keeps the offer
    // closable by the surviving party only through Fail.
    let mut survivor = world(|e| fund(e, &[(PERSON, GOODS, 10), (BUYER, MONEY, 5)]));
    let proposal = apply(&mut survivor, make("make", 0, PERSON, BUYER, 2, 3));
    assert_eq!(
        survivor.apply_status(status("dead-seller", 1, 0, LifeChange::Dead)),
        Ok(true)
    );
    apply(
        &mut survivor,
        fail("survivor", 0, ORG2, proposal.offer, "seller_dead"),
    );
    roundtrip(&survivor);
}

/// A same-tick death is ordered against a receipt only by the phase marker
/// index recorded for it in the shared append-only institutional history. The
/// tick alone cannot separate the two orders, so an unproven, missing or
/// contradictory index fails closed instead of being guessed.
#[test]
fn same_tick_offer_order_is_proven_by_the_status_witness_not_by_the_tick() {
    let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 30)]));
    let made = apply(&mut w, make("make", 0, SELLER, PERSON, 2, 3));
    let taken = apply(&mut w, accept("accept", 0, P1, made.offer));
    assert_eq!(
        w.apply_status(status("dead", 1, 0, LifeChange::Dead)),
        Ok(true)
    );
    roundtrip(&w);
    let original = snapshot(&w);
    // The genuine order: the death marker is the last of the three markers, so
    // both receipts precede it.
    let status_index = 2;
    assert!(made.phase_history_index < status_index);
    assert!(taken.phase_history_index < status_index);
    assert_eq!(
        original["institutions"]["history"][status_index],
        json!(
            "world_status_phase:{\"input_id\":\"dead\",\"subject\":1,\"change\":\"dead\",\"at\":0}"
        )
    );
    assert_eq!(
        original["status"]["events"][0]["phase_history_index"],
        json!(status_index)
    );
    let moved = |target: usize| {
        let mut s = original.clone();
        s["status"]["events"][0]["phase_history_index"] = json!(target);
        s
    };
    let nulled = {
        let mut s = original.clone();
        s["status"]["events"][0]["phase_history_index"] = Value::Null;
        s
    };
    // Re-pointing the witness at a receipt's marker claims the death happened
    // before that receipt, which the marker's own tick and payload disprove.
    for (name, forged) in [
        ("death before every receipt", moved(0)),
        (
            "death between the receipts",
            moved(taken.phase_history_index),
        ),
        ("impossible index", moved(99)),
        ("missing witness", {
            let mut s = original.clone();
            s["status"]["events"][0]
                .as_object_mut()
                .unwrap()
                .remove("phase_history_index");
            s
        }),
        ("explicit null witness", nulled),
    ] {
        reject_load(&original, forged, name);
    }
    // A marker re-used for a different person or change is not a witness.
    for (name, entry) in [
        (
            "marker for another subject",
            "world_status_phase:{\"input_id\":\"dead\",\"subject\":2,\"change\":\"dead\",\"at\":0}",
        ),
        (
            "marker for another change",
            "world_status_phase:{\"input_id\":\"dead\",\"subject\":1,\"change\":\"detained\",\"at\":0}",
        ),
        (
            "marker for another tick",
            "world_status_phase:{\"input_id\":\"dead\",\"subject\":1,\"change\":\"dead\",\"at\":1}",
        ),
    ] {
        let mut s = original.clone();
        s["institutions"]["history"][status_index] = json!(entry);
        reject_load(&original, s, name);
    }
    // An unclaimed extra status marker cannot be smuggled into the log.
    let mut orphan = original.clone();
    orphan["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .push(json!("world_status_phase:{}"));
    reject_load(&original, orphan, "orphan status marker");
    // Positive control: re-sealing the genuine snapshot changes nothing.
    assert_eq!(load(original).unwrap(), w);
    // A death observed at a later tick is ordered by its tick, and its marker
    // still cannot borrow an earlier receipt's slot.
    let mut later = w.clone();
    later.set_tick(Tick::new(1)).unwrap();
    assert_eq!(
        later.apply_status(status("dead-later", 3, 1, LifeChange::Dead)),
        Ok(true)
    );
    roundtrip(&later);
    let later_original = snapshot(&later);
    let later_index = later_original["status"]["events"][1]["phase_history_index"]
        .as_u64()
        .unwrap() as usize;
    assert!(later_index > taken.phase_history_index);
    let mut rewound = later_original.clone();
    rewound["status"]["events"][1]["phase_history_index"] = json!(taken.phase_history_index);
    reject_load(&later_original, rewound, "borrowed earlier offer marker");
}

/// A genuine receipt appended *after* a same-tick death is the forgery the
/// witness exists to reject. Without a death the identical journal loads, so
/// only the ordering witness can be the reason for the refusal.
#[test]
fn a_receipt_appended_after_a_same_tick_death_is_rejected_although_it_reseals() {
    let build = |dead: bool| {
        let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 10)]));
        // A first receipt, so the death is not the very first history entry.
        apply(&mut w, make("first", 0, SELLER, BUYER, 1, 1));
        if dead {
            assert_eq!(
                w.apply_status(status("dead", 1, 0, LifeChange::Dead)),
                Ok(true)
            );
        }
        // The second receipt is written by the seller organization to the dead
        // buyer's person account: after the death, this must be impossible.
        let second = make("second", 0, SELLER, PERSON, 2, 0);
        if dead {
            reject(&mut w, second.clone());
            (w, None)
        } else {
            let receipt = apply(&mut w, second);
            (w, Some(receipt))
        }
    };
    // No death: the same journal is genuinely valid, so the fixture is coherent.
    let (alive, receipt) = build(false);
    let receipt = receipt.expect("the control receipt is accepted");
    roundtrip(&alive);
    assert_eq!(alive.offer_receipts().len(), 2);
    // With the death first, the command is refused at the API...
    let (dead, _) = build(true);
    assert_eq!(dead.offer_receipts().len(), 1);
    assert!(is_open(&dead, OfferId(1)));
    roundtrip(&dead);
    // ...and the same receipt cannot be spliced in afterwards even when every
    // canonical artefact is re-sealed: the Economy effect, the receipt with its
    // own marker slot appended *after* the death's status marker, and the
    // re-derived phase lookup all agree with each other.
    let mut forged = snapshot(&dead);
    forged["economy"] = snapshot(&alive)["economy"].clone();
    let dead_len = forged["institutions"]["history"].as_array().unwrap().len();
    let mut spliced = receipt.clone();
    spliced.phase_history_index = dead_len;
    forged["offer_journal"]["receipts"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::to_value(&spliced).unwrap());
    forged["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .push(json!(marker(&spliced)));
    // The forged receipt's own marker really is at its declared index.
    assert_eq!(
        forged["institutions"]["history"][dead_len],
        json!(marker(&spliced))
    );
    economy_loads(&forged);
    let status_index = forged["status"]["events"][0]["phase_history_index"]
        .as_u64()
        .expect("witnessed death") as usize;
    assert!(
        spliced.phase_history_index > status_index,
        "the forged receipt is ordered after the death"
    );
    reject_load(&snapshot(&dead), forged, "receipt appended after the death");
}

#[test]
fn deaths_of_people_outside_an_offer_never_bound_its_receipts() {
    let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10)]));
    let first = apply(&mut w, make("make", 0, SELLER, PERSON, 2, 0));
    apply(&mut w, cancel("cancel", 0, ORG1, first.offer));
    // PersonId(3) owns OTHER and is party to no receipt here.
    assert_eq!(
        w.apply_status(status("dead-neighbour", 3, 0, LifeChange::Dead)),
        Ok(true)
    );
    let second = apply(&mut w, make("after", 0, SELLER, BUYER, 1, 1));
    assert_eq!(second.parties, vec![(SELLER, ORG1), (BUYER, ORG2)]);
    assert_eq!(w.offer_receipts().len(), 3);
    roundtrip(&w);
}

const SOURCE_ORG: OrganizationId = OrganizationId(10);
const SUCCESSOR_ORG: OrganizationId = OrganizationId(20);
const SOURCE_MEMBER: PersonId = PersonId(31);
const SUCCESSOR_MEMBER: PersonId = PersonId(32);
const TRADER: PersonId = PersonId(33);

/// Two dynamic organizations with legal members, plus an independent trader,
/// so a real `World::merge_organizations` remaps the source account.
fn mergeable() -> World {
    let mut economy = Economy::new(catalogue());
    for holder in [
        AccountOwner::Organization(SOURCE_ORG),
        AccountOwner::Organization(SUCCESSOR_ORG),
        AccountOwner::Person(TRADER),
    ] {
        economy.create_account(holder, None).unwrap();
    }
    fund(
        &mut economy,
        &[
            (AccountId(1), GOODS, 10),
            (AccountId(1), MONEY, 10),
            (AccountId(3), GOODS, 10),
            (AccountId(3), MONEY, 10),
        ],
    );
    let policy = GovernancePolicy::Decentralized { local_limit: 10 };
    let mut source = Organization::new(SOURCE_ORG, "source", policy.clone()).unwrap();
    let mut successor = Organization::new(SUCCESSOR_ORG, "successor", policy).unwrap();
    for organization in [&mut source, &mut successor] {
        organization.set_lifecycle_mode(LifecycleMode::Dynamic);
        organization.capacities = vec![("operating".into(), 1)];
    }
    source.add_member(SOURCE_MEMBER, Tick::ZERO).unwrap();
    successor.add_member(SUCCESSOR_MEMBER, Tick::ZERO).unwrap();
    let mut people = BTreeMap::new();
    for (id, membership) in [
        (SOURCE_MEMBER, Some(SOURCE_ORG)),
        (SUCCESSOR_MEMBER, Some(SUCCESSOR_ORG)),
        (TRADER, None),
    ] {
        let mut person = Individual::new(id, "person");
        person.relations.membership = membership;
        people.insert(id, person);
    }
    World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([source, successor]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap()
}

#[test]
fn merger_moves_current_authority_while_receipts_keep_historical_parties() {
    const SRC: AccountId = AccountId(1);
    const TRADE: AccountId = AccountId(3);
    let source = AccountOwner::Organization(SOURCE_ORG);
    let successor = AccountOwner::Organization(SUCCESSOR_ORG);
    let trader = AccountOwner::Person(TRADER);
    let sell = |id: &str,
                by: AccountOwner,
                seller: AccountId,
                buyer: AccountId,
                amount: i64,
                price: i64| {
        input(
            id,
            0,
            make_cmd(by, seller, buyer, (GOODS, amount), (MONEY, price), 100),
        )
    };
    let mut w = mergeable();
    let outbound = apply(&mut w, sell("outbound", source, SRC, TRADE, 2, 3)).offer;
    let inbound = apply(&mut w, sell("inbound", trader, TRADE, SRC, 4, 5)).offer;
    let withdrawn = apply(&mut w, sell("withdrawn", source, SRC, TRADE, 1, 1)).offer;
    let history = w.offer_receipts().to_vec();
    let mut request =
        LifecycleRequest::merge(SOURCE_ORG, SUCCESSOR_ORG, SUCCESSOR_MEMBER, Tick::ZERO);
    request.source_authorization.actor = SOURCE_MEMBER;
    w.merge_organizations(request).unwrap();
    assert_eq!(w.economy().account(SRC).unwrap().owner, successor);
    assert!(w.institutions().organizations[&SOURCE_ORG].dissolved);
    assert_eq!(
        w.offer_receipts(),
        history.as_slice(),
        "historical parties are never rewritten"
    );
    assert_eq!(history[0].parties, vec![(SRC, source), (TRADE, trader)]);
    let merged_at = w
        .economy()
        .ownership_history(SRC)
        .unwrap()
        .last()
        .unwrap()
        .sequence;
    assert!(history.iter().all(|r| r.ownership_sequence < merged_at));
    // The dissolved predecessor no longer controls anything.
    reject(&mut w, cancel("old-cancel", 0, source, withdrawn));
    reject(&mut w, accept("old-accept", 0, source, inbound));
    reject(&mut w, fail("old-fail", 0, source, outbound, "merged"));
    reject(&mut w, sell("old-make", source, SRC, TRADE, 1, 1));
    // The successor acts in the same tick as the merger.
    let cancelled = apply(&mut w, cancel("new-cancel", 0, successor, withdrawn));
    assert_eq!(cancelled.parties, vec![(SRC, successor), (TRADE, trader)]);
    assert!(cancelled.ownership_sequence >= merged_at);
    assert_eq!(cancelled.tick, Tick::ZERO);
    let bought = apply(&mut w, accept("trader-accepts", 0, trader, outbound));
    assert_eq!(bought.parties, vec![(SRC, successor), (TRADE, trader)]);
    let sold = apply(&mut w, accept("successor-accepts", 0, successor, inbound));
    assert_eq!(sold.parties, vec![(TRADE, trader), (SRC, successor)]);
    assert_eq!(bal(&w, SRC, GOODS), (12, 0));
    assert_eq!(bal(&w, SRC, MONEY), (8, 0));
    assert_eq!(bal(&w, TRADE, GOODS), (8, 0));
    assert_eq!(bal(&w, TRADE, MONEY), (12, 0));
    roundtrip(&w);
    // Same-tick ownership history: a pre-merger proposal cannot be re-signed
    // by the later owner epoch, and a later acceptance cannot be attributed
    // to the dissolved owner.
    let original = snapshot(&w);
    assert_eq!(load(forge(original.clone(), 0, |_| {})).unwrap(), w);
    let future = forge(original.clone(), 0, |r| {
        r.ownership_sequence = merged_at;
        r.parties[0].1 = successor;
        if let OfferCommand::Make { seller_by, .. } = &mut r.input.command {
            *seller_by = successor;
        }
    });
    reject_load(
        &original,
        future,
        "pre-merger proposal signed by the successor epoch",
    );
    let stale = forge(original.clone(), 4, |r| r.parties[0].1 = source);
    reject_load(
        &original,
        stale,
        "post-merger acceptance attributed to the dissolved owner",
    );
}

#[test]
fn jumped_allocators_interleave_with_actions_contracts_and_budgets() {
    const TREASURY: OrganizationId = OrganizationId(10);
    const COURT: OrganizationId = OrganizationId(20);
    const FUNDS: AccountId = AccountId(1);
    const COURT_FUNDS: AccountId = AccountId(2);
    const WALLET: AccountId = AccountId(3);
    const EATER: PersonId = PersonId(3);
    let treasury = AccountOwner::Organization(TREASURY);
    let court = AccountOwner::Organization(COURT);
    let mut economy = Economy::new(catalogue());
    for holder in [treasury, court, AccountOwner::Person(EATER)] {
        economy.create_account(holder, None).unwrap();
    }
    fund(
        &mut economy,
        &[
            (FUNDS, MONEY, 100),
            (FUNDS, GOODS, 20),
            (COURT_FUNDS, MONEY, 100),
            (COURT_FUNDS, GOODS, 20),
            (WALLET, GOODS, 5),
        ],
    );
    // Imported history: one cancelled offer, then allocators a host advanced.
    let imported = economy
        .make_offer(
            FUNDS,
            COURT_FUNDS,
            GOODS,
            q(1),
            MONEY,
            q(1),
            Tick::new(100),
            Tick::ZERO,
        )
        .unwrap();
    economy.cancel_offer(imported, Tick::ZERO).unwrap();
    let mut raw = serde_json::to_value(&economy).unwrap();
    raw["next_offer"] = json!(20);
    raw["next_reservation"] = json!(50);
    let economy: Economy = serde_json::from_value(raw).expect("a legal imported allocator jump");
    let policy = GovernancePolicy::Decentralized { local_limit: 1_000 };
    let mut treasury_org = Organization::new(TREASURY, "Treasury", policy.clone()).unwrap();
    let mut court_org = Organization::new(COURT, "Court", policy).unwrap();
    for org in [&mut treasury_org, &mut court_org] {
        org.set_lifecycle_mode(LifecycleMode::Dynamic);
        org.capacities = vec![("operating".into(), 1)];
    }
    let mut people = BTreeMap::new();
    for (id, org) in [(1, TREASURY), (2, COURT), (3, COURT)] {
        let id = PersonId(id);
        let mut person = Individual::new(id, "member");
        person.relations.membership = Some(org);
        if id == EATER {
            person
                .needs
                .insert(Need::Satiety, NeedValue::new(40).unwrap());
        }
        people.insert(id, person);
        if org == TREASURY {
            treasury_org.add_member(id, Tick::ZERO).unwrap();
        } else {
            court_org.add_member(id, Tick::ZERO).unwrap();
        }
    }
    let eat = ActionTemplate {
        action_id: 5,
        kind: ActionKind::Eat,
        relief: NeedRelief::one(Need::Satiety, 20),
        costs: vec![ActionCost {
            resource: GOODS,
            amount: q(1),
        }],
        payouts: vec![],
        duration: 1,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![],
        required_skill: None,
        belief_subject: None,
    };
    let mut w = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([treasury_org, court_org]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![eat],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    roundtrip(&w);
    w.set_tick(Tick::new(5)).unwrap();
    assert_eq!(
        (counter(&w, "next_offer"), counter(&w, "next_reservation")),
        (20, 50)
    );
    // 1. A real paid action allocates (and settles) reservation 50.
    w.bind_actor(ActorBinding {
        person: EATER,
        account: WALLET,
        capabilities: vec![ActionCapability::Supplier],
        skills: BTreeMap::new(),
        location: None,
    })
    .unwrap();
    w.bind_action(ActionBinding {
        actor: EATER,
        action_id: 5,
        cost_destinations: vec![None],
        provisions: vec![],
        payout_accounts: vec![],
    })
    .unwrap();
    w.start_action(EATER, 5).unwrap();
    assert_eq!(counter(&w, "next_reservation"), 51);
    // 2. A local contract holds 51 (goods) and 52 (payment).
    let created = w
        .apply_contract(ContractInput {
            input_id: "contract".into(),
            observed_at: Tick::new(5),
            source: "host".into(),
            proof: "proof-contract".into(),
            command: ContractCommand::CreateLocal {
                customer_by: court,
                provider_by: treasury,
                customer: COURT_FUNDS,
                provider: FUNDS,
                resource: GOODS,
                payment_resource: MONEY,
                quantity_per_period: q(1),
                wage_per_period: q(1),
                period_ticks: 10,
                late: None,
            },
        })
        .unwrap();
    assert_eq!(
        created.reservation_ids,
        vec![ReservationId(51), ReservationId(52)]
    );
    let contract = created.contract.unwrap();
    // 3. A budget commitment holds 53.
    let line = w
        .authorize_budget(BudgetAuthorization {
            input_id: "line".into(),
            organization: TREASURY,
            account: FUNDS,
            resource: MONEY,
            limit: q(10),
            purpose: "operating appropriation".into(),
            payee: None,
            policy_version: 1,
            cancellation_policy: BudgetCancellationPolicy::RestoreHeadroom,
            valid_from: Tick::new(5),
            valid_until: None,
            authorization: AuthorizationRequest {
                actor: PersonId(1),
                local_scope: true,
                amount: 10,
                tick: Tick::new(5),
                votes: Vec::new(),
            },
            tick: Tick::new(5),
        })
        .unwrap();
    let commitment = w
        .commit_budget_expense(BudgetCommitRequest {
            input_id: "commit".into(),
            line: line.id,
            payee: COURT_FUNDS,
            amount: q(4),
            tick: Tick::new(5),
        })
        .unwrap();
    assert_eq!(commitment.reservation, ReservationId(53));
    // 4. Offers continue from both imported counters, never from max+1 or a
    // row ordinal.
    let a_terms = make_cmd(treasury, FUNDS, COURT_FUNDS, (GOODS, 2), (MONEY, 3), 100);
    let a = apply(&mut w, input("make-a", 5, a_terms));
    assert_eq!(
        (a.offer, a.reservation_ids.clone()),
        (OfferId(20), vec![ReservationId(54)])
    );
    let b_terms = make_cmd(court, COURT_FUNDS, FUNDS, (GOODS, 1), (MONEY, 2), 100);
    let b = apply(&mut w, input("make-b", 5, b_terms));
    assert_eq!(
        (b.offer, b.reservation_ids.clone()),
        (OfferId(21), vec![ReservationId(55)])
    );
    let withdrawn = apply(&mut w, cancel("cancel-a", 5, treasury, a.offer));
    assert_eq!(withdrawn.reservation_ids, vec![ReservationId(54)]);
    let bought = apply(&mut w, accept("accept-b", 5, treasury, b.offer));
    assert_eq!(
        bought.reservation_ids,
        vec![ReservationId(55), ReservationId(56)]
    );
    assert_eq!(
        (counter(&w, "next_offer"), counter(&w, "next_reservation")),
        (22, 57)
    );
    assert!(
        w.economy().offers[&imported].cancelled,
        "imported offer history survives"
    );
    roundtrip(&w);
    // 5. A later local settlement still follows the shared allocator.
    w.set_tick(Tick::new(15)).unwrap();
    assert_eq!(w.due_local_contract_periods(), vec![contract]);
    let paid = w
        .apply_contract(ContractInput {
            input_id: "settle".into(),
            observed_at: Tick::new(15),
            source: "host".into(),
            proof: "proof-settle".into(),
            command: ContractCommand::SettleLocalPeriod { contract },
        })
        .unwrap();
    assert_eq!(
        paid.reservation_ids,
        vec![
            ReservationId(51),
            ReservationId(52),
            ReservationId(57),
            ReservationId(58)
        ]
    );
    roundtrip(&w);
    // Forgeries: offer receipts 0 make-a, 1 make-b, 2 cancel-a, 3 accept-b.
    let original = snapshot(&w);
    assert_eq!(load(forge(original.clone(), 0, |_| {})).unwrap(), w);
    // Identity derived as max(imported)+1 instead of the imported allocator.
    let mut renamed = original.clone();
    rename_offer(&mut renamed, 20, 2);
    let renamed = forge(renamed, 0, |r| r.offer = OfferId(2));
    let renamed = forge(renamed, 2, |r| {
        r.offer = OfferId(2);
        if let OfferCommand::Cancel { offer, .. } = &mut r.input.command {
            *offer = OfferId(2);
        }
    });
    economy_loads(&renamed);
    reject_load(
        &original,
        renamed,
        "offer id at max+1 instead of the allocator",
    );
    // Identity ahead of the allocator inside one journal.
    let mut skipped = original.clone();
    rename_offer(&mut skipped, 21, 25);
    skipped["economy"]["next_offer"] = json!(26);
    let skipped = forge(skipped, 1, |r| r.offer = OfferId(25));
    let skipped = forge(skipped, 3, |r| {
        r.offer = OfferId(25);
        if let OfferCommand::Accept { offer, .. } = &mut r.input.command {
            *offer = OfferId(25);
        }
    });
    economy_loads(&skipped);
    reject_load(&original, skipped, "offer id ahead of the allocator");
    // Reserve-row ordinals are not allocator ids.
    let ordinal = w
        .economy()
        .ledger
        .iter()
        .filter(|entry| entry.operation == "reserve")
        .position(|entry| entry.id == b.ledger_ids[0])
        .unwrap();
    let ordinal = u64::try_from(ordinal).unwrap() + 1;
    assert_ne!(ordinal, 55);
    let relabelled = forge(original.clone(), 1, |r| {
        r.reservation_ids = vec![ReservationId(ordinal)];
    });
    let relabelled = forge(relabelled, 3, |r| {
        r.reservation_ids = vec![ReservationId(ordinal), ReservationId(ordinal + 1)];
    });
    reject_load(&original, relabelled, "reserve-row ordinals as hold ids");
}

#[test]
fn late_overflow_after_economy_success_rolls_back_the_whole_world() {
    let max = i64::MAX;
    // The buyer organization's second co-located account is nearly full, so
    // the per-account credit succeeds but the organization total overflows.
    let mut w = world(|e| {
        fund(
            e,
            &[
                (SELLER, GOODS, 10),
                (BUYER, MONEY, 5),
                (BUYER2, GOODS, max - 5),
            ],
        )
    });
    let offer = apply(&mut w, make("make", 0, SELLER, BUYER, 10, 5)).offer;
    let mut bare = w.economy().clone();
    bare.accept_offer(offer, Tick::ZERO)
        .expect("Economy alone accepts the trade");
    let before = w.clone();
    let bytes = serde_json::to_string(&w).unwrap();
    assert_eq!(
        w.apply_offer(accept("accept", 0, ORG2, offer)),
        Err(WorldError::Overflow)
    );
    assert_eq!(w, before);
    assert_eq!(serde_json::to_string(&w).unwrap(), bytes);
    assert!(is_open(&w, offer));
    assert_eq!(w.offer_receipts().len(), 1);
    // The failed input id was not consumed.
    apply(&mut w, cancel("accept", 0, ORG1, offer));
    roundtrip(&w);

    // Companion: the seller's payment credit overflows inside Economy.
    let mut w = world(|e| {
        fund(
            e,
            &[
                (SELLER, GOODS, 10),
                (SELLER, MONEY, max - 2),
                (PERSON, MONEY, 5),
            ],
        )
    });
    let offer = apply(&mut w, make("make", 0, SELLER, PERSON, 1, 5)).offer;
    let mut bare = w.economy().clone();
    assert_eq!(
        bare.accept_offer(offer, Tick::ZERO),
        Err(EconomyError::Overflow)
    );
    let before = w.clone();
    let result = w.apply_offer(accept("accept", 0, P1, offer));
    assert!(
        matches!(
            result,
            Err(WorldError::Economy(EconomyError::Overflow) | WorldError::Overflow)
        ),
        "{result:?}"
    );
    assert_eq!(w, before);
    assert!(is_open(&w, offer));
}

#[test]
fn coherent_marker_forgeries_fail_closed_while_the_genuine_journal_loads() {
    let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 10)]));
    let first = apply(&mut w, make("make-1", 0, SELLER, PERSON, 2, 3)).offer;
    let second = apply(&mut w, make("make-2", 0, SELLER, PERSON, 2, 3)).offer;
    let early = apply(&mut w, cancel("cancel-1", 0, ORG1, first));
    let late = apply(&mut w, cancel("cancel-2", 0, ORG1, second));
    let third = apply(&mut w, make("make-3", 0, SELLER, PERSON, 1, 1)).offer;
    let accepted = apply(&mut w, accept("accept-3", 0, P1, third));
    roundtrip(&w);
    let original = snapshot(&w);
    // Positive control: re-sealing alone is valid, and the canonical marker is
    // the whole typed receipt.
    assert_eq!(load(forge(original.clone(), 5, |_| {})).unwrap(), w);
    for r in w.offer_receipts() {
        assert_eq!(
            original["institutions"]["history"][r.phase_history_index],
            json!(marker(r))
        );
    }
    // The two cancellations wrote shape-identical release rows.
    assert_eq!(shapes(&rows(&w, &early)), shapes(&rows(&w, &late)));
    assert_ne!(early.ledger_ids, late.ledger_ids);
    let borrowed = early.ledger_ids[0];
    let fresh = snapshot(&world(|e| fund(e, &[(SELLER, GOODS, 10)])));
    let cases: Vec<(&str, Value)> = vec![
        (
            "duplicate input id",
            forge(original.clone(), 1, |r| r.input.input_id = "make-1".into()),
        ),
        (
            "borrowed identical release row",
            forge(original.clone(), 3, |r| {
                r.ledger_ids = vec![borrowed];
                r.ledger_before = borrowed.0 - 1;
            }),
        ),
        (
            "noncontiguous window",
            forge(original.clone(), 5, |r| {
                r.ledger_ids.remove(1);
            }),
        ),
        (
            "reversed window",
            forge(original.clone(), 5, |r| r.ledger_ids.reverse()),
        ),
        (
            "rewritten buyer attribution",
            forge(original.clone(), 0, |r| r.parties[1].1 = ORG2),
        ),
        (
            "swapped parties",
            forge(original.clone(), 0, |r| r.parties.reverse()),
        ),
        (
            "reused hold id",
            forge(original.clone(), 4, |r| {
                r.reservation_ids = vec![ReservationId(1)];
            }),
        ),
        (
            "edited amount",
            forge(original.clone(), 4, |r| {
                if let OfferCommand::Make { amount, .. } = &mut r.input.command {
                    *amount = q(2);
                }
            }),
        ),
        (
            "retargeted cancellation",
            forge(original.clone(), 3, |r| {
                r.offer = first;
                if let OfferCommand::Cancel { offer, .. } = &mut r.input.command {
                    *offer = first;
                }
            }),
        ),
        (
            "edited sequence",
            forge(original.clone(), 2, |r| r.sequence = 9),
        ),
        (
            "future tick",
            forge(original.clone(), 5, |r| {
                r.tick = Tick::new(1);
                r.input.observed_at = Tick::new(1);
            }),
        ),
        (
            "edited rules revision",
            forge(original.clone(), 0, |r| r.rules_revision = 2),
        ),
        ("deleted receipts", {
            let mut s = original.clone();
            s["offer_journal"]["receipts"] = json!([]);
            s
        }),
        ("unreceipted acceptance", {
            let mut s = original.clone();
            let history = s["institutions"]["history"].as_array_mut().unwrap();
            assert_eq!(accepted.phase_history_index, history.len() - 1);
            history.remove(accepted.phase_history_index);
            s["offer_journal"]["receipts"].as_array_mut().unwrap().pop();
            s
        }),
        ("orphan marker with receipts", {
            let mut s = original.clone();
            s["institutions"]["history"]
                .as_array_mut()
                .unwrap()
                .push(json!(format!("{PHASE}{{}}")));
            s
        }),
        ("orphan marker alone", {
            let mut s = fresh.clone();
            s["institutions"]["history"]
                .as_array_mut()
                .unwrap()
                .push(json!(format!("{PHASE}{{}}")));
            s
        }),
        ("cancelled flipped to failed", {
            let mut s = original.clone();
            let offer = &mut s["economy"]["offers"][first.0.to_string()];
            offer["cancelled"] = json!(false);
            offer["failed"] = json!(true);
            offer["failure_cause"] = json!("flipped");
            economy_loads(&s);
            s
        }),
        ("unreceipted open offer", {
            let mut s = original.clone();
            let hold = s["economy"]["next_reservation"].as_u64().unwrap();
            let id = s["economy"]["next_offer"].as_u64().unwrap();
            let row = s["economy"]["next_ledger"].as_u64().unwrap();
            s["economy"]["ledger"].as_array_mut().unwrap().push(json!({
                "id": row,
                "tick": 0,
                "resource": GOODS.0,
                "quantity": 1,
                "from": SELLER.0,
                "to": SELLER.0,
                "cause": "trade_goods",
                "operation": "reserve",
                "movement": "bucket_movement",
            }));
            s["economy"]["next_ledger"] = json!(row + 1);
            s["economy"]["reservations"][hold.to_string()] = json!({
                "id": hold,
                "account": SELLER.0,
                "resource": GOODS.0,
                "quantity": 1,
                "purpose": "trade_goods",
            });
            s["economy"]["next_reservation"] = json!(hold + 1);
            s["economy"]["offers"][id.to_string()] = json!({
                "id": id,
                "seller": SELLER.0,
                "buyer": PERSON.0,
                "good": GOODS.0,
                "amount": 1,
                "payment": MONEY.0,
                "price": 1,
                "expires": 100,
                "reservation": hold,
                "completed": false,
                "cancelled": false,
                "failed": false,
                "failure_cause": null,
                "shipment": null,
            });
            s["economy"]["next_offer"] = json!(id + 1);
            let (available, reserved) = bal(&w, SELLER, GOODS);
            s["economy"]["accounts"][SELLER.0.to_string()]["balances"][GOODS.0.to_string()] = json!({
                "available": available - 1,
                "reserved": reserved + 1,
                "in_transit": 0,
                "inaccessible": 0,
            });
            economy_loads(&s);
            s
        }),
    ];
    for (name, forged) in cases {
        reject_load(&original, forged, name);
    }
    roundtrip(&w);
}

#[test]
fn legacy_offers_of_every_status_and_unreferenced_trade_holds_bootstrap() {
    let mut economy = base();
    fund(
        &mut economy,
        &[
            (SELLER, GOODS, 20),
            (SELLER, MONEY, 1),
            (BUYER, MONEY, 20),
            (PERSON, MONEY, 5),
        ],
    );
    let (t, until) = (Tick::ZERO, Tick::new(100));
    let completed = economy
        .make_offer(SELLER, BUYER, GOODS, q(2), MONEY, q(3), until, t)
        .unwrap();
    economy.accept_offer(completed, t).unwrap();
    let cancelled = economy
        .make_offer(SELLER, BUYER, GOODS, q(1), MONEY, q(1), until, t)
        .unwrap();
    economy.cancel_offer(cancelled, t).unwrap();
    let failed = economy
        .make_offer(SELLER, PERSON, GOODS, q(1), MONEY, q(1), until, t)
        .unwrap();
    economy.fail_offer(failed, t, "spoiled").unwrap();
    let shipped = economy
        .make_offer(SELLER, FAR, GOODS, q(2), MONEY, q(2), until, t)
        .unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 4,
        capacity: q(10),
        risk: 0,
        maximum_accepted_risk: 10,
    };
    let tariff = TariffSettlement {
        payer: BUYER,
        recipient: SELLER,
        resource: MONEY,
        amount: Quantity::ZERO,
    };
    let shipment = economy
        .accept_offer_shipped(shipped, BUYER, route, tariff, t)
        .unwrap();
    let gift = economy
        .make_offer(SELLER, PERSON, GOODS, q(3), MONEY, Quantity::ZERO, until, t)
        .unwrap();
    economy.accept_offer(gift, t).unwrap();
    let open = economy
        .make_offer(SELLER, BUYER, GOODS, q(4), MONEY, q(5), until, t)
        .unwrap();
    let withdrawable = economy
        .make_offer(SELLER, PERSON, GOODS, q(1), MONEY, q(1), until, t)
        .unwrap();
    let empty = economy
        .make_offer(SELLER, PERSON, GOODS, Quantity::ZERO, MONEY, q(1), until, t)
        .unwrap();
    let stray_goods = economy
        .reserve(SELLER, GOODS, q(1), "trade_goods", t)
        .unwrap();
    let stray_payment = economy
        .reserve(BUYER, MONEY, q(2), "trade_payment", t)
        .unwrap();
    let holds: Vec<ReservationId> = [open, withdrawable, empty]
        .iter()
        .map(|id| economy.offers[id].reservation.unwrap())
        .collect();
    let mut w = assemble(0, economy.clone());
    assert!(w.offer_receipts().is_empty());
    roundtrip(&w);
    let s = snapshot(&w);
    let boot = &s["offer_journal"]["bootstrap"];
    assert_eq!(boot["tick"], json!(0));
    assert_eq!(boot["rules_revision"], json!(1));
    assert_eq!(boot["ledger_boundary"], json!(tail(&w)));
    assert_eq!(boot["ownership_sequence"], json!(ownership_tail(&w)));
    let keys = |v: &Value| {
        v.as_object()
            .unwrap()
            .keys()
            .map(|key| key.parse::<u64>().unwrap())
            .collect::<BTreeSet<u64>>()
    };
    assert_eq!(
        keys(&boot["offers"]),
        economy
            .offers
            .keys()
            .map(|id| id.0)
            .collect::<BTreeSet<u64>>(),
        "every imported offer is baseline, whatever its status"
    );
    assert_eq!(
        keys(&boot["open_holds"]),
        holds.iter().map(|id| id.0).collect::<BTreeSet<u64>>()
    );
    assert_eq!(
        keys(&boot["imported_trade_holds"]),
        [stray_goods.0, stray_payment.0]
            .into_iter()
            .collect::<BTreeSet<u64>>()
    );
    assert_eq!(
        boot["offers"][shipped.0.to_string()]["shipment"],
        json!(shipment.0)
    );
    // Imported open offers keep working through World.
    let anchor = counter(&w, "next_reservation");
    let bought = apply(&mut w, accept("accept-open", 0, ORG2, open));
    assert_eq!(
        bought.reservation_ids,
        vec![holds[0], ReservationId(anchor)]
    );
    apply(&mut w, cancel("cancel-open", 0, ORG1, withdrawable));
    let nothing = apply(&mut w, accept("accept-empty", 0, P1, empty));
    assert_eq!(
        shapes(&rows(&w, &nothing))[1],
        transfer_row(SELLER, PERSON, GOODS, 0, "trade_goods")
    );
    // Unreferenced imported trade holds stay untouched opening state.
    assert_eq!(
        w.economy().reservations[&stray_goods].purpose,
        "trade_goods"
    );
    assert_eq!(
        w.economy().reservations[&stray_payment].purpose,
        "trade_payment"
    );
    let next = apply(&mut w, make("make", 0, SELLER, PERSON, 1, 1));
    assert_eq!(next.offer, OfferId(empty.0 + 1));
    roundtrip(&w);
    // A recipe may still legally name `trade_goods` as its production source.
    let registered = w
        .apply_production(ProductionInput {
            input_id: "recipe".into(),
            observed_at: Tick::ZERO,
            source: "host".into(),
            proof: "proof-recipe".into(),
            command: ProductionCommand::RegisterRecipe {
                source: "trade_goods".into(),
                output: GOODS,
                output_capacity: q(10),
                labor_capacity: q(10),
                inputs: vec![(MONEY, q(1))],
                authority: ProductionAuthority::Fde,
            },
        })
        .unwrap();
    let recipe = match registered.outcome {
        ProductionOutcome::Registered(recipe) => recipe,
        other => panic!("{other:?}"),
    };
    let produced = w
        .apply_production(ProductionInput {
            input_id: "produce".into(),
            observed_at: Tick::ZERO,
            source: "host".into(),
            proof: "proof-produce".into(),
            command: ProductionCommand::Produce {
                by: ORG1,
                plan: ProductionPlan {
                    account: SELLER,
                    recipe,
                    quantity: q(1),
                    labor: q(1),
                    access_granted: true,
                    maintenance_current: true,
                },
                evidence: ProductionEvidence {
                    access: ProductionAvailability::Granted,
                    maintenance: ProductionAvailability::Granted,
                    expires_at: Tick::new(100),
                },
            },
        })
        .unwrap();
    assert_eq!(produced.outcome, ProductionOutcome::Completed);
    let source_row = w
        .economy()
        .ledger
        .iter()
        .find(|entry| Some(&entry.id) == produced.ledger_ids.last())
        .unwrap();
    assert_eq!(
        (source_row.cause.as_str(), source_row.operation.as_str()),
        ("trade_goods", "production")
    );
    roundtrip(&w);

    // One hold cannot back both a contract and an open offer. Economy alone
    // does not check hold uniqueness across the two.
    let mut shared = base();
    fund(&mut shared, &[(SELLER, GOODS, 10), (BUYER, MONEY, 10)]);
    let contract = shared
        .create_contract(BUYER, SELLER, GOODS, MONEY, q(2), q(1), 10, t)
        .unwrap();
    let contract_hold = shared.contracts[&contract].goods_reservation.unwrap();
    let offer = shared
        .make_offer(SELLER, BUYER, GOODS, q(2), MONEY, q(1), until, t)
        .unwrap();
    let offer_hold = shared.offers[&offer].reservation.unwrap();
    assert!(
        try_assemble(0, shared.clone()).is_ok(),
        "distinct holds load"
    );
    let mut raw = serde_json::to_value(&shared).unwrap();
    raw["offers"][offer.0.to_string()]["reservation"] = json!(contract_hold.0);
    raw["reservations"]
        .as_object_mut()
        .unwrap()
        .remove(&offer_hold.0.to_string());
    raw["accounts"][SELLER.0.to_string()]["balances"][GOODS.0.to_string()] = json!({
        "available": 8,
        "reserved": 2,
        "in_transit": 0,
        "inaccessible": 0,
    });
    let double: Economy =
        serde_json::from_value(raw).expect("Economy does not check hold uniqueness");
    assert!(
        try_assemble(0, double).is_err(),
        "one hold cannot back a contract and an open offer"
    );
}

/// Legacy snapshots kept their status history but predate the offer journal, so
/// they carry no status phase witness. They must still load and keep working,
/// and an order that genuinely reverses a legacy death must be refused for
/// liveness — not merely because some marker is missing.
#[test]
fn legacy_status_history_without_phase_witness_still_loads_and_cannot_order_offers() {
    // Build the real history, then strip it to the legacy shape, then append a
    // genuine offer whose phase is real. The only thing that can decide the
    // person's liveness is the legacy death itself.
    let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 10)]));
    assert_eq!(
        w.apply_status(status("arrest", 3, 0, LifeChange::Detained)),
        Ok(true)
    );
    w.set_tick(Tick::new(1)).unwrap();
    // P1 owns PERSON, the buyer in the counterfactual below.
    assert_eq!(
        w.apply_status(status("dead", 1, 1, LifeChange::Dead)),
        Ok(true)
    );
    roundtrip(&w);
    // Strip every witness: a genuine pre-offer snapshot has no field and no
    // marker entry at all.
    let mut legacy = snapshot(&w);
    for event in legacy["status"]["events"].as_array_mut().unwrap() {
        event.as_object_mut().unwrap().remove("phase_history_index");
    }
    legacy["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .retain(|entry| !entry.as_str().unwrap().starts_with("world_status_phase:"));
    let mut restored: World = load(legacy.clone()).expect("legacy status history still loads");
    // Absent witnesses stay absent; nothing is invented on load.
    for event in serde_json::to_value(&restored).unwrap()["status"]["events"]
        .as_array()
        .unwrap()
        .clone()
    {
        assert!(event.get("phase_history_index").is_none());
    }
    // The real status history still governs current state.
    assert!(matches!(
        restored.people()[&PersonId(3)].legal_status,
        fde_core::people::LegalStatus::Detained { .. }
    ));
    assert!(matches!(
        restored.people()[&PersonId(1)].life,
        fde_core::people::LifeState::Dead { .. }
    ));
    // A new command naming the dead person is refused.
    reject(&mut restored, make("new", 1, SELLER, PERSON, 1, 1));
    // Build a genuinely coherent person-party receipt in a world where that
    // person is alive, so its Economy effect, parties and marker are real.
    let mut donor = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 10)]));
    assert_eq!(
        donor.apply_status(status("arrest", 3, 0, LifeChange::Detained)),
        Ok(true)
    );
    donor.set_tick(Tick::new(1)).unwrap();
    let genuine = apply(&mut donor, make("dead-party", 1, SELLER, PERSON, 1, 1));
    assert_eq!(genuine.parties, vec![(SELLER, ORG1), (PERSON, P1)]);
    roundtrip(&donor);
    // Splice that genuine receipt and its Economy effect into the legacy
    // history, which carries an unmasked same-tick death and no marker for it.
    // Everything except the dead person's liveness is coherent.
    let mut forged = legacy.clone();
    forged["economy"] = snapshot(&donor)["economy"].clone();
    let mut receipt = genuine.clone();
    receipt.phase_history_index = forged["institutions"]["history"].as_array().unwrap().len();
    forged["offer_journal"]["receipts"] = json!([serde_json::to_value(&receipt).unwrap()]);
    forged["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .push(json!(marker(&receipt)));
    economy_loads(&forged);
    assert_eq!(
        forged["institutions"]["history"][receipt.phase_history_index],
        json!(marker(&receipt)),
        "the spliced receipt's own marker is canonical"
    );
    reject_load(
        &snapshot(&restored),
        forged,
        "offer ordered against a legacy death",
    );
    // Live counterfactual: the same legacy history without that death, plus the
    // identical genuine receipt, loads and roundtrips. So the refusal above is
    // the legacy death's liveness, not the absent status marker.
    let mut alive = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 10)]));
    assert_eq!(
        alive.apply_status(status("arrest", 3, 0, LifeChange::Detained)),
        Ok(true)
    );
    let mut alive_legacy = snapshot(&alive);
    for event in alive_legacy["status"]["events"].as_array_mut().unwrap() {
        event.as_object_mut().unwrap().remove("phase_history_index");
    }
    alive_legacy["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .retain(|entry| !entry.as_str().unwrap().starts_with("world_status_phase:"));
    let mut alive_restored: World = load(alive_legacy).expect("the live legacy prefix still loads");
    alive_restored.set_tick(Tick::new(1)).unwrap();
    assert!(matches!(
        alive_restored.people()[&PersonId(1)].life,
        fde_core::people::LifeState::Alive
    ));
    let kept = apply(
        &mut alive_restored,
        make("dead-party", 1, SELLER, PERSON, 1, 1),
    );
    assert_eq!(kept.parties, vec![(SELLER, ORG1), (PERSON, P1)]);
    roundtrip(&alive_restored);
}

/// Runtime and load must agree. A status history may not have a witness-less
/// changed event after a witnessed one, and stripping a later witness from an
/// offer-free snapshot must not produce a World that runs but cannot reload.
/// The genuine history, and every unmarked legacy prefix, must still load.
#[test]
fn a_stripped_later_status_witness_is_refused_at_load_not_only_after_running() {
    let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 10)]));
    // Two changing observations at different ticks for two different people.
    assert_eq!(
        w.apply_status(status("arrest", 3, 0, LifeChange::Detained)),
        Ok(true)
    );
    w.set_tick(Tick::new(1)).unwrap();
    assert_eq!(
        w.apply_status(status("dead", 1, 1, LifeChange::Dead)),
        Ok(true)
    );
    roundtrip(&w);
    let original = snapshot(&w);
    assert_eq!(
        original["offer_journal"]["receipts"],
        json!([]),
        "this fixture has no offers, so the old hook skipped its check"
    );
    // Positive control: the genuine history loads and every changed event has
    // its own marker.
    assert_eq!(load(original.clone()).unwrap(), w);
    for index in [0usize, 1] {
        let at = original["status"]["events"][index]["phase_history_index"]
            .as_u64()
            .expect("witnessed changed event") as usize;
        assert_eq!(
            original["institutions"]["history"][at],
            json!(marker_for(
                &original["status"]["observations"],
                &original["status"]["events"][index]["input_id"]
            ))
        );
    }
    // Strip only the *later* witness and its marker, leaving the earlier one.
    // This is a coherent no-offer snapshot: Economy still loads on its own.
    let mut stripped = original.clone();
    let later_at = stripped["status"]["events"][1]["phase_history_index"]
        .as_u64()
        .unwrap() as usize;
    stripped["status"]["events"][1]
        .as_object_mut()
        .unwrap()
        .remove("phase_history_index");
    stripped["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .remove(later_at);
    economy_loads(&stripped);
    // The defect: this used to load, accept a real offer, and only then fail to
    // reload. It must be refused immediately instead.
    assert!(
        load(stripped.clone()).is_err(),
        "a witness-less changed event after a witnessed one was accepted"
    );
    // Stripping every witness is a genuine legacy snapshot and still loads:
    // every changed event is in the pre-journal prefix and stays unwitnessed.
    let mut legacy = original.clone();
    for event in legacy["status"]["events"].as_array_mut().unwrap() {
        event.as_object_mut().unwrap().remove("phase_history_index");
    }
    legacy["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .retain(|entry| !entry.as_str().unwrap().starts_with("world_status_phase:"));
    let mut upgraded: World =
        load(legacy.clone()).expect("an entirely unmarked history still loads");
    // Only the witness fields differ; the observations and state are identical.
    assert_eq!(upgraded.people(), w.people());
    assert_eq!(upgraded.economy(), w.economy());
    assert_eq!(
        serde_json::to_value(&upgraded).unwrap()["status"]["observations"],
        original["status"]["observations"]
    );
    assert!(
        serde_json::to_value(&upgraded).unwrap()["status"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|event| event.get("phase_history_index").is_none())
    );
    // The legacy snapshot keeps working, and new commands get witnesses again.
    upgraded.set_tick(Tick::new(2)).unwrap();
    let after = apply(&mut upgraded, make("after", 2, SELLER, BUYER, 1, 1));
    roundtrip(&upgraded);
    assert!(
        serde_json::to_value(&upgraded).unwrap()["institutions"]["history"]
            [after.phase_history_index]
            .as_str()
            .unwrap()
            .starts_with(PHASE)
    );
    // An unchanged event may follow a changed one without any witness at all.
    let mut quiet = w.clone();
    assert_eq!(
        quiet.apply_status(status("dead", 1, 1, LifeChange::Dead)),
        Ok(false),
        "an exact retry of a true fact changes nothing"
    );
    roundtrip(&quiet);
}

#[test]
fn schema_ten_requires_the_offer_journal_and_schema_nine_migrates() {
    assert_eq!(
        World::SCHEMA_VERSION,
        12,
        "the social slice declares schema 12; offers stay mandatory from 10"
    );
    let w = world(|e| fund(e, &[(SELLER, GOODS, 10), (PERSON, MONEY, 10)]));
    let original = snapshot(&w);
    assert_eq!(original["schema_version"], json!(World::SCHEMA_VERSION));
    assert_eq!(original["offer_journal"]["receipts"], json!([]));
    for key in [
        "tick",
        "rules_revision",
        "ledger_boundary",
        "ownership_sequence",
        "offers",
        "open_holds",
        "imported_trade_holds",
    ] {
        assert!(
            original["offer_journal"]["bootstrap"].get(key).is_some(),
            "bootstrap field {key}"
        );
    }
    // Schema 9 saves predate offers and bootstrap the journal from Economy.
    let mut upgraded = load(strip(&original, 9, &["offer_journal"])).expect("schema 9 migrates");
    assert_eq!(upgraded, w);
    assert_eq!(
        snapshot(&upgraded)["schema_version"],
        json!(World::SCHEMA_VERSION)
    );
    let made = apply(
        &mut upgraded,
        make("after-upgrade", 0, SELLER, PERSON, 1, 1),
    );
    assert_eq!(made.sequence, 1);
    roundtrip(&upgraded);
    assert_eq!(
        load(strip(
            &original,
            8,
            &["offer_journal", "production_journal"]
        ))
        .unwrap(),
        w
    );
    // Older presence requirements are unchanged.
    let missing = [
        (
            "schema 9 without production journal",
            strip(&original, 9, &["offer_journal", "production_journal"]),
        ),
        (
            "schema 8 without capacity journal",
            strip(
                &original,
                8,
                &["offer_journal", "production_journal", "capacity_journal"],
            ),
        ),
        (
            "schema 10 without offer journal",
            strip(&original, 10, &["offer_journal"]),
        ),
    ];
    for (name, forged) in missing {
        reject_load(&original, forged, name);
    }
    for (schema, key) in [
        (10, "offer_journal"),
        (9, "offer_journal"),
        (9, "production_journal"),
        (8, "capacity_journal"),
    ] {
        let mut null = strip(&original, schema, &[]);
        null[key] = Value::Null;
        reject_load(
            &original,
            null,
            &format!("schema {schema} with explicit null {key}"),
        );
    }
    // An explicit journal in an older schema is still fully validated.
    assert_eq!(load(strip(&original, 9, &[])).unwrap(), w);
    let mut traded = w.clone();
    apply(&mut traded, make("make", 0, SELLER, PERSON, 2, 3));
    let present = snapshot(&traded);
    assert_eq!(load(strip(&present, 9, &[])).unwrap(), traded);
    let mut emptied = strip(&present, 9, &[]);
    emptied["offer_journal"]["receipts"] = json!([]);
    reject_load(&present, emptied, "schema 9 markers without receipts");
    reject_load(
        &present,
        strip(&present, 9, &["offer_journal"]),
        "schema 9 offer history without its journal",
    );
}

#[test]
fn offer_types_and_nested_economy_values_reject_unknown_keys() {
    let mut economy = base();
    fund(
        &mut economy,
        &[(SELLER, GOODS, 10), (BUYER, MONEY, 10), (PERSON, MONEY, 10)],
    );
    let imported = economy
        .make_offer(
            SELLER,
            BUYER,
            GOODS,
            q(1),
            MONEY,
            q(1),
            Tick::new(100),
            Tick::ZERO,
        )
        .unwrap();
    let open_hold = economy.offers[&imported].reservation.unwrap();
    let stray = economy
        .reserve(BUYER, MONEY, q(1), "trade_payment", Tick::ZERO)
        .unwrap();
    let mut w = assemble(0, economy);
    let offer = apply(&mut w, make("make", 0, SELLER, PERSON, 2, 3)).offer;
    apply(&mut w, accept("accept", 0, P1, offer));
    roundtrip(&w);
    let original = snapshot(&w);
    let receipt = w.offer_receipts()[0].clone();
    // Direct decoding, each with an unmodified control.
    let input_value = serde_json::to_value(&receipt.input).unwrap();
    assert_eq!(
        serde_json::from_value::<OfferInput>(input_value.clone()).unwrap(),
        receipt.input
    );
    let mut injected = input_value.clone();
    injected["injected"] = json!(true);
    assert!(
        serde_json::from_value::<OfferInput>(injected).is_err(),
        "OfferInput accepts an unknown key"
    );
    let mut nested = input_value;
    inject_command(&mut nested["command"]);
    assert!(
        serde_json::from_value::<OfferInput>(nested).is_err(),
        "OfferInput accepts an unknown key in its command"
    );
    let commands = [
        receipt.input.command.clone(),
        accept("a", 0, P1, offer).command,
        cancel("c", 0, ORG1, offer).command,
        fail("f", 0, ORG1, offer, "cause").command,
    ];
    for command in commands {
        let value = serde_json::to_value(&command).unwrap();
        assert_eq!(
            serde_json::from_value::<OfferCommand>(value.clone()).unwrap(),
            command
        );
        let mut injected = value;
        inject_command(&mut injected);
        assert!(
            serde_json::from_value::<OfferCommand>(injected).is_err(),
            "{command:?} accepts an unknown key"
        );
    }
    let value = serde_json::to_value(&receipt).unwrap();
    assert_eq!(
        serde_json::from_value::<OfferReceipt>(value.clone()).unwrap(),
        receipt
    );
    let mut injected = value;
    injected["injected"] = json!(true);
    assert!(
        serde_json::from_value::<OfferReceipt>(injected).is_err(),
        "OfferReceipt accepts an unknown key"
    );
    // World ingress with every marker left byte-identical, so only strict
    // decoding can reject.
    assert_eq!(load(original.clone()).unwrap(), w);
    let edit = |f: &dyn Fn(&mut Value)| {
        let mut s = original.clone();
        f(&mut s);
        s
    };
    let imported_key = imported.0.to_string();
    let open_key = open_hold.0.to_string();
    let stray_key = stray.0.to_string();
    let cases: Vec<(&str, Value)> = vec![
        (
            "receipt",
            edit(&|s| s["offer_journal"]["receipts"][1]["injected"] = json!(true)),
        ),
        (
            "receipt input",
            edit(&|s| s["offer_journal"]["receipts"][1]["input"]["injected"] = json!(true)),
        ),
        (
            "receipt command",
            edit(&|s| inject_command(&mut s["offer_journal"]["receipts"][1]["input"]["command"])),
        ),
        (
            "store",
            edit(&|s| s["offer_journal"]["injected"] = json!(true)),
        ),
        (
            "bootstrap",
            edit(&|s| s["offer_journal"]["bootstrap"]["injected"] = json!(true)),
        ),
        (
            "bootstrap trade offer",
            edit(&|s| {
                s["offer_journal"]["bootstrap"]["offers"][imported_key.as_str()]["injected"] =
                    json!(true);
                s["economy"]["offers"][imported_key.as_str()]["injected"] = json!(true);
                economy_loads(s);
            }),
        ),
        (
            "bootstrap open hold",
            edit(&|s| {
                s["offer_journal"]["bootstrap"]["open_holds"][open_key.as_str()]["injected"] =
                    json!(true);
                s["economy"]["reservations"][open_key.as_str()]["injected"] = json!(true);
                economy_loads(s);
            }),
        ),
        (
            "bootstrap imported trade hold",
            edit(&|s| {
                s["offer_journal"]["bootstrap"]["imported_trade_holds"][stray_key.as_str()]["injected"] =
                    json!(true);
                s["economy"]["reservations"][stray_key.as_str()]["injected"] = json!(true);
                economy_loads(s);
            }),
        ),
    ];
    for (name, forged) in cases {
        reject_load(&original, forged, &format!("{name} accepts an unknown key"));
    }
}

#[test]
fn local_offers_need_equal_locations_and_headless_pairs_trade() {
    let mut economy = base();
    fund(
        &mut economy,
        &[
            (SELLER, GOODS, 10),
            (HEAD_S, GOODS, 5),
            (HEAD_B, MONEY, 5),
            (FAR, MONEY, 5),
            (BUYER, MONEY, 5),
        ],
    );
    let remote = economy
        .make_offer(
            SELLER,
            FAR,
            GOODS,
            q(2),
            MONEY,
            q(1),
            Tick::new(100),
            Tick::ZERO,
        )
        .unwrap();
    let mut w = assemble(0, economy);
    // Economy alone cannot complete the imported cross-location offer locally.
    let mut bare = w.economy().clone();
    assert_eq!(
        bare.accept_offer(remote, Tick::ZERO),
        Err(EconomyError::InvalidLocation)
    );
    let holds = w.economy().reservations.len();
    for rejected in [
        make("far", 0, SELLER, FAR, 1, 1),
        make("headless-to-located", 0, HEAD_S, BUYER, 1, 1),
        make("located-to-headless", 0, SELLER, HEAD_B, 1, 1),
    ] {
        reject(&mut w, rejected);
    }
    assert_eq!(
        w.economy().reservations.len(),
        holds,
        "no hold for a rejected proposal"
    );
    reject(&mut w, accept("remote-accept", 0, ORG2, remote));
    assert!(is_open(&w, remote));
    apply(&mut w, cancel("remote-cancel", 0, ORG1, remote));
    assert_eq!(bal(&w, SELLER, GOODS), (10, 0));
    // Two headless accounts are co-located for local trade.
    let headless = apply(&mut w, make("headless", 0, HEAD_S, HEAD_B, 3, 2));
    assert_eq!(w.economy().accounts[&HEAD_S].location, None);
    apply(&mut w, accept("headless-accept", 0, ORG2, headless.offer));
    assert_eq!(bal(&w, HEAD_B, GOODS), (3, 0));
    assert_eq!(bal(&w, HEAD_S, MONEY), (2, 0));
    assert!(w.economy().shipments.is_empty(), "local trade never ships");
    roundtrip(&w);
}

/// A legal imported offer hold whose Economy purpose is not a `trade_*` name
/// must not make the offer journal claim another store's ledger rows. The
/// ledger closure may only widen by causes this journal itself authored.
#[test]
fn imported_non_trade_purpose_hold_does_not_widen_the_offer_ledger_closure() {
    let mut economy = base();
    fund(&mut economy, &[(SELLER, GOODS, 10), (BUYER, MONEY, 20)]);
    let (t, until) = (Tick::ZERO, Tick::new(100));
    let open = economy
        .make_offer(SELLER, BUYER, GOODS, q(2), MONEY, q(3), until, t)
        .unwrap();
    let hold = economy.offers[&open].reservation.unwrap();
    // Rewrite only the hold purpose, exactly as a host economy may legitimately
    // do; the shape stays identical so Economy still validates.
    let mut raw = serde_json::to_value(&economy).unwrap();
    raw["reservations"][hold.0.to_string()]["purpose"] = json!("escrowed_goods");
    raw["ledger"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|entry| entry["operation"] == json!("reserve"))
        .unwrap()["cause"] = json!("escrowed_goods");
    let economy: Economy = serde_json::from_value(raw).expect("Economy accepts the purpose");
    let mut w = assemble(0, economy);
    // The imported hold is preserved with its real purpose...
    assert_eq!(
        w.economy().reservations[&hold].purpose.as_str(),
        "escrowed_goods"
    );
    // ...and closing the offer releases it with that actual cause, not a
    // synthesized `trade_goods` one.
    let closed = apply(&mut w, cancel("withdraw", 0, ORG1, open));
    assert_eq!(closed.reservation_ids, vec![hold]);
    assert_eq!(
        shapes(&rows(&w, &closed)),
        vec![(
            GOODS,
            2,
            Some(SELLER),
            Some(SELLER),
            "escrowed_goods".into(),
            "release".into(),
            LedgerMovement::BucketMovement,
        )]
    );
    roundtrip(&w);
    // Economy remains internally valid and a fresh offer still works.
    let next = apply(&mut w, make("make", 0, SELLER, BUYER, 1, 1));
    assert!(is_open(&w, next.offer));
    roundtrip(&w);
    // The purpose above is imported opening state, not a cause this journal
    // authored. This control only pins the *release cause*: no other store
    // writes `escrowed_goods`. The companion test
    // `imported_contract_purpose_hold_does_not_get_claimed_by_the_offer_closure`
    // exercises a real collision and catches removing either exact-id closure
    // exclusion. With those exclusions, imported-purpose seeding alone no longer
    // breaks coexistence; the production code still does not seed from imports.
    let created = w
        .apply_contract(ContractInput {
            input_id: "contract".into(),
            observed_at: Tick::ZERO,
            source: "host".into(),
            proof: "proof-contract".into(),
            command: ContractCommand::CreateLocal {
                customer_by: ORG2,
                provider_by: ORG1,
                customer: BUYER,
                provider: SELLER,
                resource: GOODS,
                payment_resource: MONEY,
                quantity_per_period: q(1),
                wage_per_period: q(1),
                period_ticks: 10,
                late: None,
            },
        })
        .expect("a real local contract inside the same World");
    assert_eq!(
        created.reservation_ids.len(),
        2,
        "goods and payment holds are allocated post-bootstrap"
    );
    assert_eq!(
        w.economy().reservations[&created.reservation_ids[0]]
            .purpose
            .as_str(),
        "contract_supply"
    );
    w.validate()
        .expect("the offer closure leaves contract rows alone");
    roundtrip(&w);
    // Closing the imported offer still works with contract holds present.
    apply(&mut w, cancel("withdraw-again", 0, ORG1, next.offer));
    w.validate().unwrap();
    roundtrip(&w);
}

/// The closure test above only pins the *release cause*, because no other store
/// writes `escrowed_goods`. This control makes the collision real and
/// mutation-sensitive: one World holds an imported open offer whose cause is a
/// contract *ledger* cause, plus a real post-bootstrap local settlement with
/// that cause. Both closures must exclude the other store's exact receipt ids.
/// With reciprocal exclusions, imported-purpose seeding alone no longer breaks
/// this control; removing either exact-id exclusion does. The contract store's
/// claim on its own rows must survive closing the imported offer.
#[test]
fn imported_contract_purpose_hold_does_not_get_claimed_by_the_offer_closure() {
    let mut economy = base();
    fund(&mut economy, &[(SELLER, GOODS, 10), (BUYER, MONEY, 20)]);
    let (t, until) = (Tick::ZERO, Tick::new(100));
    let open = economy
        .make_offer(SELLER, BUYER, GOODS, q(2), MONEY, q(3), until, t)
        .unwrap();
    let hold = economy.offers[&open].reservation.unwrap();
    // `contract_supply_delivery` is both an Economy-legal hold purpose and the
    // cause of a contract period transfer, so it is exactly the colliding name.
    let mut raw = serde_json::to_value(&economy).unwrap();
    raw["reservations"][hold.0.to_string()]["purpose"] = json!("contract_supply_delivery");
    raw["ledger"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|entry| entry["operation"] == json!("reserve"))
        .unwrap()["cause"] = json!("contract_supply_delivery");
    let economy: Economy = serde_json::from_value(raw).expect("Economy accepts the purpose");
    let mut w = assemble(0, economy);
    w.validate()
        .expect("the imported open offer is accepted opening state");
    // A real post-bootstrap local contract writes `contract_supply` reserve
    // rows and settles into `contract_supply_delivery` transfer rows.
    let created = w
        .apply_contract(ContractInput {
            input_id: "contract".into(),
            observed_at: Tick::ZERO,
            source: "host".into(),
            proof: "proof-contract".into(),
            command: ContractCommand::CreateLocal {
                customer_by: ORG2,
                provider_by: ORG1,
                customer: BUYER,
                provider: SELLER,
                resource: GOODS,
                payment_resource: MONEY,
                quantity_per_period: q(1),
                wage_per_period: q(1),
                period_ticks: 10,
                late: None,
            },
        })
        .expect("a real local contract");
    assert_eq!(created.reservation_ids.len(), 2);
    // Settling a due period writes `contract_supply_delivery` transfer rows —
    // the very cause the imported hold carries — so this World really holds two
    // stores' rows with one cause. Both lifecycles must keep their own claim.
    w.set_tick(Tick::new(10)).unwrap();
    let settled = w
        .apply_contract(ContractInput {
            input_id: "settle".into(),
            observed_at: Tick::new(10),
            source: "host".into(),
            proof: "proof-settle".into(),
            command: ContractCommand::SettleLocalPeriod {
                contract: created.contract.expect("local contract"),
            },
        })
        .expect("a due local period settles");
    assert!(
        settled.ledger_ids.iter().any(|id| w
            .economy()
            .ledger
            .iter()
            .any(|entry| entry.id == *id && entry.cause == "contract_supply_delivery")),
        "the settling receipt really wrote the colliding cause"
    );
    // The offer closure must not have claimed the contract's rows: the World
    // stays valid and the contract store still owns its own holds.
    w.validate()
        .expect("the offer closure never claims contract ledger causes");
    roundtrip(&w);
    // Closing the imported offer must preserve the contract store's claim on
    // its real settlement rows, despite the identical cause string.
    let closed = apply(&mut w, cancel("withdraw", 10, ORG1, open));
    assert_eq!(closed.reservation_ids, vec![hold]);
    assert_eq!(rows(&w, &closed)[0].cause, "contract_supply_delivery");
    assert!(
        closed
            .ledger_ids
            .iter()
            .all(|id| !settled.ledger_ids.contains(id))
    );
    assert!(!w.economy().reservations.contains_key(&hold));
    w.validate().expect("both journals retain their exact rows");
    roundtrip(&w);
}

/// A purpose string is a label, not ownership of every later row with that
/// cause. Economy accepts these imported holds; World must support their real
/// terminal commands without synthesizing a different release cause.
fn imported_collision(purpose: &str) -> (World, OfferId, ReservationId) {
    let mut economy = base();
    fund(&mut economy, &[(SELLER, GOODS, 10), (BUYER, MONEY, 20)]);
    let (t, until) = (Tick::ZERO, Tick::new(100));
    let open = economy
        .make_offer(SELLER, BUYER, GOODS, q(2), MONEY, q(3), until, t)
        .unwrap();
    let hold = economy.offers[&open].reservation.unwrap();
    let mut raw = serde_json::to_value(&economy).unwrap();
    raw["reservations"][hold.0.to_string()]["purpose"] = json!(purpose);
    raw["ledger"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|entry| entry["operation"] == json!("reserve"))
        .unwrap()["cause"] = json!(purpose);
    let economy: Economy = serde_json::from_value(raw).expect("Economy accepts the purpose");
    let w = assemble(0, economy);
    w.validate()
        .expect("the imported offer is accepted opening state");
    roundtrip(&w);
    (w, open, hold)
}

fn close_imported_collisions(failed: bool, purposes: &[&str]) {
    for &purpose in purposes {
        let (mut w, open, hold) = imported_collision(purpose);
        assert_eq!(bal(&w, SELLER, GOODS), (8, 2));
        let command = if failed {
            fail("close", 0, ORG2, open, "declined")
        } else {
            cancel("close", 0, ORG1, open)
        };
        let mut bare = w.economy().clone();
        if failed {
            bare.fail_offer(open, Tick::ZERO, "declined").unwrap();
        } else {
            bare.cancel_offer(open, Tick::ZERO).unwrap();
        }
        bare.validate().expect("Economy positive control");
        let receipt = apply(&mut w, command.clone());
        assert_eq!(receipt.reservation_ids, vec![hold]);
        assert_eq!(
            shapes(&rows(&w, &receipt)),
            vec![(
                GOODS,
                2,
                Some(SELLER),
                Some(SELLER),
                purpose.into(),
                "release".into(),
                LedgerMovement::BucketMovement,
            )]
        );
        assert_eq!(bal(&w, SELLER, GOODS), (10, 0));
        assert_eq!(bal(&w, BUYER, MONEY), (20, 0));
        assert!(!w.economy().reservations.contains_key(&hold));
        let offer = &w.economy().offers[&open];
        assert_eq!(offer.failed, failed);
        assert_eq!(offer.cancelled, !failed);
        assert_eq!(offer.failure_cause.as_deref(), failed.then_some("declined"));
        roundtrip(&w);
        w.set_tick(Tick::new(1)).unwrap();
        let before = w.clone();
        assert_eq!(w.apply_offer(command), Ok(receipt));
        assert_eq!(w, before, "exact retry cannot release twice");
        reject(&mut w, cancel("double-cancel", 1, ORG1, open));
        reject(&mut w, fail("double-fail", 1, ORG2, open, "late"));
        reject(&mut w, accept("double-accept", 1, ORG2, open));
        roundtrip(&w);
    }
}

#[test]
fn imported_contract_supply_cause_offers_cancel_and_release_exact_holds() {
    close_imported_collisions(false, &["contract_supply_delivery"]);
}

#[test]
fn imported_contract_supply_cause_offers_fail_and_release_exact_holds() {
    close_imported_collisions(true, &["contract_supply_delivery"]);
}

#[test]
fn imported_contract_wage_cause_offers_cancel_and_release_exact_holds() {
    close_imported_collisions(false, &["contract_wage_payment"]);
}

#[test]
fn imported_contract_wage_cause_offers_fail_and_release_exact_holds() {
    close_imported_collisions(true, &["contract_wage_payment"]);
}

#[test]
fn imported_contract_ledger_cause_offers_accept_positive_controls() {
    for purpose in ["contract_supply_delivery", "contract_wage_payment"] {
        let (mut w, open, hold) = imported_collision(purpose);
        let receipt = apply(&mut w, accept("accept", 0, ORG2, open));
        assert_eq!(receipt.reservation_ids[0], hold);
        assert_eq!(bal(&w, SELLER, GOODS), (8, 0));
        assert_eq!(bal(&w, BUYER, GOODS), (2, 0));
        assert_eq!(bal(&w, SELLER, MONEY), (3, 0));
        assert_eq!(bal(&w, BUYER, MONEY), (17, 0));
        assert!(w.economy().reservations.is_empty());
        roundtrip(&w);
    }
}

fn local_contract(w: &mut World, quantity: i64, wage: i64) -> fde_core::world::ContractReceipt {
    w.apply_contract(ContractInput {
        input_id: "local".into(),
        observed_at: Tick::ZERO,
        source: "host".into(),
        proof: "proof-local".into(),
        command: ContractCommand::CreateLocal {
            customer_by: ORG2,
            provider_by: ORG1,
            customer: BUYER,
            provider: SELLER,
            resource: GOODS,
            payment_resource: MONEY,
            quantity_per_period: q(quantity),
            wage_per_period: q(wage),
            period_ticks: 10,
            late: None,
        },
    })
    .expect("real local contract")
}

#[test]
fn imported_collision_closures_coexist_with_real_local_settlements() {
    for purpose in ["contract_supply_delivery", "contract_wage_payment"] {
        for failed in [false, true] {
            let (mut w, open, hold) = imported_collision(purpose);
            let created = local_contract(&mut w, 1, 1);
            w.set_tick(Tick::new(10)).unwrap();
            let settle = |id: &str, at| ContractInput {
                input_id: id.into(),
                observed_at: Tick::new(at),
                source: "host".into(),
                proof: format!("proof-{id}"),
                command: ContractCommand::SettleLocalPeriod {
                    contract: created.contract.unwrap(),
                },
            };
            let settled = w.apply_contract(settle("settle", 10)).unwrap();
            let colliding = settled
                .ledger_ids
                .iter()
                .find(|id| {
                    w.economy()
                        .ledger
                        .iter()
                        .any(|row| row.id == **id && row.cause == purpose)
                })
                .expect("the real settlement writes this collision cause");
            assert!(
                w.economy()
                    .ledger
                    .iter()
                    .any(|row| { row.id == *colliding && row.operation == "reserved_transfer" })
            );
            roundtrip(&w);
            let close = if failed {
                fail("close", 10, ORG2, open, "declined")
            } else {
                cancel("close", 10, ORG1, open)
            };
            let closed = apply(&mut w, close);
            assert_eq!(closed.reservation_ids, vec![hold]);
            assert_eq!(rows(&w, &closed)[0].cause, purpose);
            assert_eq!(rows(&w, &closed)[0].operation, "release");
            assert!(
                closed
                    .ledger_ids
                    .iter()
                    .all(|id| !settled.ledger_ids.contains(id))
            );
            assert!(!w.economy().reservations.contains_key(&hold));
            assert_eq!(bal(&w, SELLER, GOODS), (8, 1));
            assert_eq!(bal(&w, BUYER, MONEY), (18, 1));
            w.validate().unwrap();
            roundtrip(&w);
            // The offer release also cannot prevent the next genuine period.
            w.set_tick(Tick::new(20)).unwrap();
            w.apply_contract(settle("settle-again", 20)).unwrap();
            assert_eq!(bal(&w, SELLER, GOODS), (7, 1));
            assert_eq!(bal(&w, BUYER, MONEY), (17, 1));
            roundtrip(&w);
        }
    }
}

#[test]
fn imported_collision_closures_reject_unclaimed_same_cause_rows() {
    for purpose in ["contract_supply_delivery", "contract_wage_payment"] {
        let (w, open, _) = imported_collision(purpose);
        // A separate imported person-owned hold gives a real single release
        // with no extra reserve row or organization-summary mismatch to reject.
        let mut economy = w.economy().clone();
        economy.initialize(OTHER, GOODS, q(2), "stock").unwrap();
        let imported = economy
            .reserve(OTHER, GOODS, q(2), purpose, Tick::ZERO)
            .unwrap();
        let mut w = assemble(0, economy);
        apply(&mut w, cancel("close", 0, ORG1, open));
        roundtrip(&w);
        let original = snapshot(&w);
        let mut bare = w.economy().clone();
        bare.release(imported, Tick::ZERO).unwrap();
        assert_eq!(bare.ledger.len(), w.economy().ledger.len() + 1);
        assert_eq!(bare.ledger.last().unwrap().operation, "release");
        let mut forged = original.clone();
        forged["economy"] = serde_json::to_value(&bare).unwrap();
        economy_loads(&forged);
        reject_load(&original, forged, "unclaimed single imported-hold release");
        // Real Economy operations give a balanced extra reserve/release pair,
        // including a release identical to the legitimate offer's release.
        let mut bare = w.economy().clone();
        let extra = bare
            .reserve(SELLER, GOODS, q(2), purpose, Tick::ZERO)
            .unwrap();
        bare.release(extra, Tick::ZERO).unwrap();
        let mut forged = original.clone();
        forged["economy"] = serde_json::to_value(&bare).unwrap();
        economy_loads(&forged);
        reject_load(&original, forged, "unclaimed collision reserve/release");
        // An unrelated transfer with the same label is not exempt either.
        let mut bare = w.economy().clone();
        bare.transfer(SELLER, SELLER2, GOODS, q(1), Tick::ZERO)
            .unwrap();
        bare.ledger.last_mut().unwrap().cause = purpose.into();
        let mut forged = original.clone();
        forged["economy"] = serde_json::to_value(&bare).unwrap();
        economy_loads(&forged);
        reject_load(&original, forged, "unclaimed unrelated collision transfer");
    }
}

fn reject_collision_borrowing(purpose: &str) {
    // A real settlement and an imported offer release carry the same cause.
    // They remain different operations: replay must not let the cause label
    // turn one store's actual row into the other's evidence.
    let (mut w, open, _) = imported_collision(purpose);
    let created = local_contract(&mut w, 1, 1);
    w.set_tick(Tick::new(10)).unwrap();
    let settled = w
        .apply_contract(ContractInput {
            input_id: "settle-local".into(),
            observed_at: Tick::new(10),
            source: "host".into(),
            proof: "proof-settle-local".into(),
            command: ContractCommand::SettleLocalPeriod {
                contract: created.contract.unwrap(),
            },
        })
        .unwrap();
    let closed = apply(&mut w, cancel("cancel-offer", 10, ORG1, open));
    let contract_row = w
        .economy()
        .ledger
        .iter()
        .find(|row| settled.ledger_ids.contains(&row.id) && row.cause == purpose)
        .unwrap();
    assert_eq!(contract_row.cause, rows(&w, &closed)[0].cause);
    assert_eq!(contract_row.operation, "reserved_transfer");
    assert_eq!(rows(&w, &closed)[0].operation, "release");
    roundtrip(&w);
    let original = snapshot(&w);
    // The offer's full typed receipt and its own canonical marker agree.
    let borrowed = forge(original.clone(), 0, |r| {
        r.ledger_ids = vec![contract_row.id];
        r.ledger_before = contract_row.id.0 - 1;
    });
    economy_loads(&borrowed);
    reject_load(
        &original,
        borrowed,
        "offer borrows real contract settlement row",
    );

    // Reverse direction: re-seal the contract's canonical phase witness with
    // the offer's genuine release id and boundary. Preserve field ordering by
    // replacing only the two witness values in the genuine marker text.
    let mut borrowed = original.clone();
    let marker = original["institutions"]["history"][settled.phase_history_index]
        .as_str()
        .unwrap()
        .replace(
            &format!("\"ledger_ids\":{}", json!(settled.ledger_ids)),
            &format!("\"ledger_ids\":{}", json!(closed.ledger_ids)),
        )
        .replace(
            &format!("\"ledger_before\":{}", settled.ledger_before),
            &format!("\"ledger_before\":{}", closed.ledger_before),
        );
    borrowed["contract_journal"]["receipts"][1]["ledger_ids"] = json!(closed.ledger_ids);
    borrowed["contract_journal"]["receipts"][1]["ledger_before"] = json!(closed.ledger_before);
    borrowed["institutions"]["history"][settled.phase_history_index] = json!(marker);
    let witness: Value =
        serde_json::from_str(marker.strip_prefix("world_contract_phase:").unwrap()).unwrap();
    assert_eq!(witness["ledger_ids"], json!(closed.ledger_ids));
    assert_eq!(witness["ledger_before"], json!(closed.ledger_before));
    economy_loads(&borrowed);
    reject_load(&original, borrowed, "contract borrows real offer release");
}

#[test]
fn imported_collision_closures_reject_coherently_resealed_cross_store_borrowing() {
    for purpose in ["contract_supply_delivery", "contract_wage_payment"] {
        reject_collision_borrowing(purpose);
    }
}

#[test]
fn offer_ledger_binding_resealed_past_tail_ids_reject_on_world_load() {
    let mut w = world(|e| fund(e, &[(SELLER, GOODS, 10)]));
    let made = apply(&mut w, make("make", 0, SELLER, BUYER, 2, 0));
    apply(&mut w, cancel("cancel", 0, ORG1, made.offer));
    roundtrip(&w);
    let original = snapshot(&w);
    let nonexistent = LedgerId(tail(&w) + 1);
    let forged = forge(original.clone(), 1, |r| r.ledger_ids = vec![nonexistent]);
    economy_loads(&forged);
    // This already rejects via unclaimed-row closure before the binding fix.
    // The focused verify_ledger unit test supplies the binding-specific RED.
    reject_load(&original, forged, "resealed nonexistent release id");
}

#[test]
fn normal_offer_boundaries_migrate_but_reversed_mixed_era_load_then_stuck_rejects_at_ingress() {
    let (mut w, open, _) = imported_collision("contract_supply_delivery");
    let prefix = snapshot(&w);
    assert_eq!(
        prefix["offer_journal"]["bootstrap"]["ledger_boundary"],
        prefix["contract_journal"]["bootstrap"]["ledger_boundary"],
        "World::new captures both stores from the same Economy"
    );
    let created = local_contract(&mut w, 1, 1);
    w.set_tick(Tick::new(10)).unwrap();
    let settled = w
        .apply_contract(ContractInput {
            input_id: "settle-for-migration".into(),
            observed_at: Tick::new(10),
            source: "host".into(),
            proof: "proof-settle-for-migration".into(),
            command: ContractCommand::SettleLocalPeriod {
                contract: created.contract.unwrap(),
            },
        })
        .unwrap();
    roundtrip(&w);
    assert!(w.offer_receipts().is_empty());
    // Schema 9 predates the offer journal, while retaining the contract journal
    // and its genuine runtime settlement rows. No bootstrap fields are forged.
    let mut migrated = load(strip(&snapshot(&w), 9, &["offer_journal"])).unwrap();
    let migrated_snapshot = snapshot(&migrated);
    let offer_boundary = migrated_snapshot["offer_journal"]["bootstrap"]["ledger_boundary"]
        .as_u64()
        .unwrap();
    let contract_boundary = migrated_snapshot["contract_journal"]["bootstrap"]["ledger_boundary"]
        .as_u64()
        .unwrap();
    assert_eq!(offer_boundary, tail(&w));
    assert!(offer_boundary > contract_boundary);
    assert!(
        settled
            .ledger_ids
            .iter()
            .all(|id| id.0 > contract_boundary && id.0 <= offer_boundary)
    );
    apply(&mut migrated, cancel("after-migration", 10, ORG1, open));
    roundtrip(&migrated);
    let reloaded = load(snapshot(&migrated)).unwrap();
    assert_eq!(
        snapshot(&reloaded)["offer_journal"]["bootstrap"],
        migrated_snapshot["offer_journal"]["bootstrap"]
    );
    assert_eq!(
        snapshot(&reloaded)["contract_journal"]["bootstrap"],
        migrated_snapshot["contract_journal"]["bootstrap"]
    );

    // Host adoption through World::new can also import that actual Economy's
    // contract history as opening state. A pre-schema-5 save has neither store;
    // migration bootstraps both from the same tail, including those real rows.
    let adopted = assemble(10, w.economy().clone());
    let mut migrated = load(strip(
        &snapshot(&adopted),
        4,
        &[
            "contract_journal",
            "finance",
            "capacity_journal",
            "production_journal",
            "offer_journal",
        ],
    ))
    .unwrap();
    let migrated_snapshot = snapshot(&migrated);
    assert_eq!(
        migrated_snapshot["offer_journal"]["bootstrap"]["ledger_boundary"],
        json!(tail(&w))
    );
    assert_eq!(
        migrated_snapshot["contract_journal"]["bootstrap"]["ledger_boundary"],
        json!(tail(&w))
    );
    apply(
        &mut migrated,
        cancel("after-older-migration", 10, ORG1, open),
    );
    roundtrip(&migrated);

    // Former load-then-stuck hole: the older envelope retains the real offer
    // bootstrap but imports contracts at the newer Economy tail. This used to
    // load and roundtrip, then Cancel failed on the intervening settlement rows
    // (captured in the boundary-C RED log). Reject that ambiguity at initial
    // ingress, not only when the first offer command tries to use the state.
    let explicit = strip(
        &snapshot(&w),
        4,
        &[
            "contract_journal",
            "finance",
            "capacity_journal",
            "production_journal",
        ],
    );
    economy_loads(&explicit);
    assert_eq!(
        explicit["offer_journal"]["bootstrap"],
        prefix["offer_journal"]["bootstrap"]
    );
    assert!(explicit.get("contract_journal").is_none());
    assert!(settled.ledger_ids.iter().any(|id| {
        id.0 > prefix["offer_journal"]["bootstrap"]["ledger_boundary"]
            .as_u64()
            .unwrap()
            && w.economy()
                .ledger
                .iter()
                .any(|row| row.id == *id && row.cause == "contract_supply_delivery")
    }));
    let error = load(explicit)
        .map(|_| ())
        .expect_err("reversed boundaries must reject before the offer can get stuck");
    assert_eq!(error.to_string(), "InvalidConfiguration");
}
