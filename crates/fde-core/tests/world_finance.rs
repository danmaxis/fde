use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, LedgerMovement, StockLocation},
    institutions::{AuthorizationRequest, GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        FundingKind, FundingObligationId, FundingOutcome, FundingRegistration,
        FundingSettlementRequest, World, WorldError,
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

fn fixture(funds: i64, locations: (Option<StockLocation>, Option<StockLocation>)) -> World {
    let policy = GovernancePolicy::Decentralized { local_limit: 30 };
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
    for (owner, location) in [
        (AccountOwner::Organization(TREASURY), locations.0),
        (AccountOwner::Organization(COURT), locations.1),
        (AccountOwner::Person(PersonId(3)), None),
    ] {
        economy.create_account(owner, location).unwrap();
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

fn registration(id: &str) -> FundingRegistration {
    let consent = |actor| AuthorizationRequest {
        actor: PersonId(actor),
        local_scope: true,
        amount: 30,
        tick: Tick::new(5),
        votes: vec![],
    };
    FundingRegistration {
        input_id: id.into(),
        kind: FundingKind::Dotation,
        source: SOURCE,
        beneficiary: BENEFICIARY,
        resource: MONEY,
        amount_per_period: q(30),
        period_ticks: 10,
        source_authorization: consent(1),
        beneficiary_authorization: consent(2),
        tick: Tick::new(5),
    }
}

fn settle(id: &str, obligation: FundingObligationId, tick: u64) -> FundingSettlementRequest {
    FundingSettlementRequest {
        input_id: id.into(),
        obligation,
        tick: Tick::new(tick),
    }
}

fn balances(world: &World) -> [Quantity; 3] {
    [SOURCE, BENEFICIARY, JUDGE_ACCOUNT]
        .map(|account| world.economy().try_available(account, MONEY).unwrap())
}

#[test]
fn standing_grant_requires_dual_consent_and_never_creates_a_budget_wallet() {
    let mut w = fixture(100, (None, None));
    let before = w.economy().clone();
    let registered = w.register_funding(registration("grant")).unwrap();
    assert_eq!(registered.next_period, 1);
    assert_eq!(w.economy(), &before);
    assert_eq!(w.funding_obligations().unwrap().len(), 1);
    for case in 0..3 {
        let mut bad = registration(&format!("bad-{case}"));
        match case {
            0 => bad.source_authorization.actor = PersonId(2),
            1 => bad.beneficiary_authorization.actor = PersonId(1),
            2 => {
                bad.source_authorization.amount = 1;
                bad.beneficiary_authorization.amount = 1;
            }
            _ => unreachable!(),
        }
        let before = w.clone();
        assert!(w.register_funding(bad).is_err());
        assert_eq!(w, before);
    }
}

#[test]
fn grant_payment_conserves_resources_and_registration_replay_retains_its_original_result() {
    for location in [None, Some(StockLocation(1))] {
        let mut w = fixture(100, (location, location));
        let original = registration("grant");
        let registered = w.register_funding(original.clone()).unwrap();
        w.set_tick(Tick::new(15)).unwrap();
        let receipt = w
            .settle_funding(settle("payment", registered.id, 15))
            .unwrap();
        let FundingOutcome::Settled { ledger_ids } = &receipt.outcome else {
            panic!("funded grant did not settle");
        };
        assert_eq!(ledger_ids.len(), 1);
        let entry = w
            .economy()
            .ledger
            .iter()
            .find(|entry| entry.id == ledger_ids[0])
            .unwrap();
        assert_eq!(
            (entry.from, entry.to, entry.resource, entry.quantity),
            (Some(SOURCE), Some(BENEFICIARY), MONEY, q(30))
        );
        assert_eq!(entry.movement, LedgerMovement::Transfer);
        assert_eq!(balances(&w), [q(70), q(30), q(0)]);
        assert_eq!(w.funding_obligations().unwrap()[0].next_period, 2);
        let before = w.clone();
        assert_eq!(w.register_funding(original), Ok(registered.clone()));
        assert_eq!(
            w.settle_funding(settle("payment", registered.id, 15)),
            Ok(receipt)
        );
        assert_eq!(w, before);
        let mut conflict = registration("grant");
        conflict.amount_per_period = q(1);
        assert_eq!(
            w.register_funding(conflict),
            Err(WorldError::ConflictingInput)
        );
        assert_eq!(w, before);
        assert_eq!(
            serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
            w
        );
    }
}

#[test]
fn deferred_attempts_do_not_create_debt_or_skip_the_oldest_unpaid_period() {
    let mut w = fixture(45, (None, None));
    let grant = w.register_funding(registration("grant")).unwrap();
    let before = w.clone();
    assert!(w.settle_funding(settle("early", grant.id, 5)).is_err());
    assert_eq!(w, before);
    w.set_tick(Tick::new(15)).unwrap();
    w.settle_funding(settle("first", grant.id, 15)).unwrap();
    let economy = w.economy().clone();
    for (id, tick) in [("defer", 25), ("retry", 25), ("later", 35)] {
        w.set_tick(Tick::new(tick)).unwrap();
        let receipt = w.settle_funding(settle(id, grant.id, tick)).unwrap();
        assert!(matches!(receipt.outcome, FundingOutcome::Deferred { .. }));
        assert_eq!(receipt.period, 2);
        assert_eq!(w.funding_obligations().unwrap()[0].next_period, 2);
        assert_eq!(w.economy(), &economy);
    }
    assert_eq!(balances(&w), [q(15), q(30), q(0)]);
    assert_eq!(w.funding_receipts().len(), 4);
}

#[test]
fn direct_grants_reject_mixed_or_cross_location_accounts_atomically() {
    for destination in [None, Some(StockLocation(2))] {
        let mut w = fixture(100, (Some(StockLocation(1)), destination));
        let before = w.clone();
        assert!(w.register_funding(registration("grant")).is_err());
        assert_eq!(w, before);
    }
}

#[test]
fn schema_six_requires_finance_without_weakening_schema_five_contract_witnesses() {
    let w = fixture(100, (None, None));
    let mut snapshot = serde_json::to_value(&w).unwrap();
    snapshot["schema_version"] = serde_json::json!(6);
    assert_eq!(
        serde_json::from_value::<World>(snapshot.clone()).unwrap(),
        w
    );
    assert!(snapshot["finance"].is_object());
    for null in [false, true] {
        let mut forged = snapshot.clone();
        if null {
            forged["finance"] = serde_json::Value::Null;
        } else {
            forged.as_object_mut().unwrap().remove("finance");
        }
        assert!(serde_json::from_value::<World>(forged).is_err());
    }
    let mut legacy = snapshot;
    legacy["schema_version"] = serde_json::json!(5);
    legacy.as_object_mut().unwrap().remove("finance");
    assert_eq!(serde_json::from_value::<World>(legacy.clone()).unwrap(), w);
    legacy.as_object_mut().unwrap().remove("contract_journal");
    assert!(serde_json::from_value::<World>(legacy).is_err());
}

#[test]
fn owner_drift_preserves_grant_history_but_requires_new_consent_before_payment() {
    let mut w = fixture(100, (None, None));
    let registered = w.register_funding(registration("grant")).unwrap();
    let mut request =
        fde_core::world::LifecycleRequest::merge(TREASURY, COURT, PersonId(2), Tick::new(5));
    request.source_authorization.actor = PersonId(1);
    w.merge_organizations(request).unwrap();
    assert_eq!(
        w.register_funding(registration("grant")),
        Ok(registered.clone())
    );
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
    w.set_tick(Tick::new(15)).unwrap();
    let before = w.clone();
    assert_eq!(
        w.settle_funding(settle("payment", registered.id, 15)),
        Err(WorldError::InvalidBinding)
    );
    assert_eq!(w, before);
}

#[test]
fn existing_grants_survive_authorizer_unavailability_but_new_consent_does_not() {
    use fde_core::world::{LifeChange, StatusObservation};
    for change in [LifeChange::Detained, LifeChange::Dead] {
        let mut w = fixture(100, (None, None));
        let grant = w.register_funding(registration("grant")).unwrap();
        w.set_tick(Tick::new(6)).unwrap();
        w.apply_status(StatusObservation {
            input_id: "status".into(),
            subject: PersonId(1),
            observed_at: Tick::new(6),
            change,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
        let mut new = registration("new-grant");
        new.tick = Tick::new(6);
        new.source_authorization.tick = Tick::new(6);
        new.beneficiary_authorization.tick = Tick::new(6);
        let before = w.clone();
        assert!(w.register_funding(new).is_err());
        assert_eq!(w, before);
        w.set_tick(Tick::new(15)).unwrap();
        w.settle_funding(settle("payment", grant.id, 15)).unwrap();
        assert_eq!(balances(&w), [q(70), q(30), q(0)]);
        assert_eq!(
            serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
            w
        );
    }
}

#[test]
fn funding_receipts_reject_semantically_early_or_future_events_with_matching_phase_copies() {
    use fde_core::world::FundingSettlementReceipt;
    for deferred in [false, true] {
        let mut w = fixture(45, (None, None));
        let grant = w.register_funding(registration("grant")).unwrap();
        w.set_tick(Tick::new(15)).unwrap();
        let mut receipt = w.settle_funding(settle("paid", grant.id, 15)).unwrap();
        if deferred {
            w.set_tick(Tick::new(25)).unwrap();
            receipt = w.settle_funding(settle("deferred", grant.id, 25)).unwrap();
        }
        let mut forged = serde_json::to_value(&w).unwrap();
        receipt.tick = Tick::new(if deferred { 26 } else { 14 });
        receipt.input.tick = receipt.tick;
        let index = usize::try_from(receipt.sequence - 1).unwrap();
        forged["finance"]["receipts"][index] = serde_json::to_value(&receipt).unwrap();
        forged["institutions"]["history"][receipt.phase_history_index] =
            serde_json::json!(format!(
                "world_finance_phase:{}",
                serde_json::to_string::<FundingSettlementReceipt>(&receipt).unwrap(),
            ));
        if let FundingOutcome::Settled { ledger_ids } = &receipt.outcome {
            let entry = forged["economy"]["ledger"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|entry| entry["id"] == serde_json::to_value(ledger_ids[0]).unwrap())
                .unwrap();
            entry["tick"] = serde_json::to_value(receipt.tick).unwrap();
        }
        serde_json::from_value::<Economy>(forged["economy"].clone()).unwrap();
        assert!(serde_json::from_value::<World>(forged).is_err());
    }
}

#[test]
fn funding_journal_deletions_and_changed_grant_amounts_are_rejected() {
    let mut w = fixture(100, (None, None));
    let grant = w.register_funding(registration("grant")).unwrap();
    w.set_tick(Tick::new(15)).unwrap();
    w.settle_funding(settle("payment", grant.id, 15)).unwrap();
    let snapshot = serde_json::to_value(&w).unwrap();
    for case in 0..4 {
        let mut forged = snapshot.clone();
        match case {
            0 => forged["finance"]["receipts"] = serde_json::json!([]),
            1 => forged["finance"]["obligations"] = serde_json::json!([]),
            2 => {
                forged["finance"]["obligations"][0]["registration"]["amount_per_period"] =
                    serde_json::json!(1)
            }
            3 => {
                forged["finance"]["receipts"][0]["outcome"]["ledger_ids"] =
                    serde_json::json!([9999])
            }
            _ => unreachable!(),
        }
        assert_ne!(forged, snapshot);
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "forgery {case}"
        );
    }
}

#[test]
fn imported_ledger_id_gaps_do_not_prevent_a_real_grant_payment() {
    let w = fixture(100, (None, None));
    let mut imported = serde_json::to_value(&w).unwrap();
    imported["economy"]["next_ledger"] = serde_json::json!(100);
    let mut w: World = serde_json::from_value(imported).unwrap();
    let grant = w.register_funding(registration("grant")).unwrap();
    w.set_tick(Tick::new(15)).unwrap();
    let paid = w.settle_funding(settle("payment", grant.id, 15)).unwrap();
    let FundingOutcome::Settled { ledger_ids } = paid.outcome else {
        panic!("funded grant was deferred");
    };
    assert_eq!(ledger_ids, vec![fde_core::economy::LedgerId(100)]);
    assert_eq!(balances(&w), [q(70), q(30), q(0)]);
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn a_deferred_grant_can_settle_its_oldest_period_after_real_refunding() {
    let mut w = fixture(45, (None, None));
    let grant = w.register_funding(registration("grant")).unwrap();
    w.set_tick(Tick::new(15)).unwrap();
    w.settle_funding(settle("first", grant.id, 15)).unwrap();
    w.set_tick(Tick::new(25)).unwrap();
    let deferred = w.settle_funding(settle("deferred", grant.id, 25)).unwrap();
    assert!(matches!(deferred.outcome, FundingOutcome::Deferred { .. }));
    let mut returned = registration("return-grant");
    returned.source = BENEFICIARY;
    returned.beneficiary = SOURCE;
    returned.tick = Tick::new(25);
    returned.source_authorization.actor = PersonId(2);
    returned.beneficiary_authorization.actor = PersonId(1);
    returned.source_authorization.tick = Tick::new(25);
    returned.beneficiary_authorization.tick = Tick::new(25);
    let reverse = w.register_funding(returned).unwrap();
    w.set_tick(Tick::new(35)).unwrap();
    w.settle_funding(settle("return-payment", reverse.id, 35))
        .unwrap();
    assert_eq!(balances(&w), [q(45), q(0), q(0)]);
    let paid = w
        .settle_funding(settle("retry-payment", grant.id, 35))
        .unwrap();
    assert_eq!(paid.period, 2);
    assert!(matches!(paid.outcome, FundingOutcome::Settled { .. }));
    assert_eq!(balances(&w), [q(15), q(30), q(0)]);
    assert_eq!(w.funding_obligations().unwrap()[0].next_period, 3);
    let ids: Vec<_> = w
        .funding_receipts()
        .iter()
        .flat_map(|r| match &r.outcome {
            FundingOutcome::Settled { ledger_ids } => ledger_ids.clone(),
            FundingOutcome::Deferred { .. } => vec![],
        })
        .collect();
    assert_eq!(ids.len(), 3);
    assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
        w
    );
}

#[test]
fn historical_funding_consent_cannot_reference_an_unknown_person() {
    use fde_core::{institutions::Eligibility, world::FundingObligation};
    let mut w = fixture(100, (None, None));
    let mut record = w.register_funding(registration("grant")).unwrap();
    record.source_consent.eligibility.push(Eligibility {
        person: PersonId(999),
        alive: true,
        in_custody: false,
        skills: vec![],
        support: 0,
        member_of: vec![TREASURY],
    });
    let mut forged = serde_json::to_value(&w).unwrap();
    forged["finance"]["obligations"][0] = serde_json::to_value(&record).unwrap();
    forged["institutions"]["history"][record.phase_history_index] = serde_json::json!(format!(
        "world_finance_phase:{}",
        serde_json::to_string::<FundingObligation>(&record).unwrap(),
    ));
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn ignored_ballots_cannot_introduce_unknown_people_into_funding_history() {
    let mut w = fixture(100, (None, None));
    let mut request = registration("grant");
    request
        .source_authorization
        .votes
        .push((PersonId(999), true, 1));
    let before = w.clone();
    assert!(w.register_funding(request).is_err());
    assert_eq!(w, before);
}
