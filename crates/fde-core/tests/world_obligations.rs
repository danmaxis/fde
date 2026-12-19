//! The obligations ledger: a receipted record of who owes whom. Recording,
//! defaulting or forgiving a debt never moves a balance; only a payment does,
//! as a real ledger transfer. Validation re-derives every stored figure.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, LedgerMovement},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        InterestRule, ObligationCommand, ObligationId, ObligationInput, ObligationKind,
        ObligationOutcome, ObligationOwed, ObligationReceipt, ObligationStatus, ObligationTerms,
        World, WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::Value;

const EMPLOYER: AccountId = AccountId(1);
const LENDER: AccountId = AccountId(2);
const WALLET: AccountId = AccountId(3);
const CREDITS: ResourceId = ResourceId(1);
const WORKER: PersonId = PersonId(9);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}
fn org(id: u64) -> AccountOwner {
    AccountOwner::Organization(OrganizationId(id))
}
fn worker() -> AccountOwner {
    AccountOwner::Person(WORKER)
}

/// The employer holds `employer_credits`; the lender 50 and the worker 0.
fn fixture(employer_credits: i64) -> World {
    let mut catalogue = Catalogue::new(1);
    let mut credits = ResourceDefinition::stock(CREDITS, "credits", "currency", "credit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut economy = Economy::new(catalogue);
    economy.create_account(org(1), None).unwrap();
    economy.create_account(org(2), None).unwrap();
    economy.create_account(worker(), None).unwrap();
    if employer_credits > 0 {
        economy
            .initialize(EMPLOYER, CREDITS, q(employer_credits), "seed")
            .unwrap();
    }
    economy
        .initialize(LENDER, CREDITS, q(50_000), "seed")
        .unwrap();
    let organizations = [1, 2].map(|id| {
        Organization::new(
            OrganizationId(id),
            "organization",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap()
    });
    World::new(
        Tick::ZERO,
        BTreeMap::from([(WORKER, Individual::new(WORKER, "worker"))]),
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

fn input(id: &str, at: u64, command: ObligationCommand) -> ObligationInput {
    ObligationInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}

/// The employer owes the worker 10 credits, due at tick 4, 5 % per 2 ticks late.
fn wage_terms() -> ObligationTerms {
    ObligationTerms {
        kind: ObligationKind::Wage,
        debtor: EMPLOYER,
        creditor: WALLET,
        resource: CREDITS,
        principal: q(10_000),
        due_at: Tick::new(4),
        interest: Some(InterestRule {
            rate_ppm: 50_000,
            period_ticks: 2,
        }),
        index: None,
        arrears: None,
        cause: "unpaid work".into(),
    }
}

fn create(w: &mut World, id: &str, terms: ObligationTerms) -> ObligationReceipt {
    let by = w.economy().account(terms.debtor).unwrap().owner;
    w.apply_obligation(input(
        id,
        w.tick().get(),
        ObligationCommand::Create { by, terms },
    ))
    .unwrap()
}

fn pay(w: &mut World, id: &str, amount: i64) -> Result<ObligationReceipt, WorldError> {
    w.apply_obligation(input(
        id,
        w.tick().get(),
        ObligationCommand::Pay {
            by: org(1),
            obligation: ObligationId(1),
            amount: q(amount),
        },
    ))
}

fn owed(w: &World, at: u64) -> (i64, i64) {
    let ObligationOwed {
        principal,
        interest,
    } = w.obligation_owed(ObligationId(1), Tick::new(at)).unwrap();
    (principal.scaled(), interest.scaled())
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

#[test]
fn a_world_without_obligations_serializes_exactly_as_before() {
    let w = fixture(0);
    let json = serde_json::to_value(&w).unwrap();
    assert!(json.get("obligation_journal").is_none());
    assert!(w.obligations().is_empty() && w.obligation_receipts().is_empty());
    roundtrip(&w);
}

#[test]
fn creating_an_obligation_records_the_debt_and_moves_nothing() {
    let mut w = fixture(0);
    let ledger = w.economy().ledger.len();
    let receipt = create(&mut w, "owe-1", wage_terms());
    assert_eq!(receipt.outcome, ObligationOutcome::Created);
    assert_eq!((receipt.sequence, receipt.obligation), (1, ObligationId(1)));
    assert!(receipt.ledger_ids.is_empty());
    assert_eq!(w.economy().ledger.len(), ledger, "no balance moved");
    let record = &w.obligations()[0];
    assert_eq!(
        (record.debtor_owner, record.creditor_owner, record.status),
        (org(1), worker(), ObligationStatus::Open)
    );
    assert_eq!(record.terms, wage_terms());
    assert_eq!(owed(&w, 0), (10_000, 0));
    roundtrip(&w);
}

#[test]
fn an_identical_resend_returns_the_receipt_and_a_different_one_conflicts() {
    let mut w = fixture(0);
    let first = create(&mut w, "owe-1", wage_terms());
    let before = w.clone();
    assert_eq!(create(&mut w, "owe-1", wage_terms()), first);
    assert_eq!(w, before);
    let mut other = wage_terms();
    other.principal = q(11_000);
    assert_eq!(
        w.apply_obligation(input(
            "owe-1",
            0,
            ObligationCommand::Create {
                by: org(1),
                terms: other
            }
        )),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(w, before);
}

#[test]
fn only_the_debtor_can_bind_itself_and_terms_must_be_sound() {
    let w = fixture(0);
    let refuse = |by: AccountOwner, edit: &dyn Fn(&mut ObligationTerms)| {
        let mut candidate = w.clone();
        let mut terms = wage_terms();
        edit(&mut terms);
        let result =
            candidate.apply_obligation(input("owe-1", 0, ObligationCommand::Create { by, terms }));
        assert!(result.is_err(), "{result:?}");
        assert_eq!(candidate, w, "a refused command changes nothing");
    };
    refuse(worker(), &|_| {});
    refuse(org(2), &|_| {});
    refuse(org(1), &|t| t.principal = Quantity::ZERO);
    refuse(org(1), &|t| t.creditor = EMPLOYER);
    refuse(org(1), &|t| t.creditor = AccountId(99));
    refuse(org(1), &|t| t.resource = ResourceId(77));
    refuse(org(1), &|t| t.cause = " ".into());
    refuse(org(1), &|t| {
        t.interest = Some(InterestRule {
            rate_ppm: 0,
            period_ticks: 2,
        })
    });
    refuse(org(1), &|t| {
        t.interest = Some(InterestRule {
            rate_ppm: 50_000,
            period_ticks: 0,
        })
    });
    refuse(org(1), &|t| {
        t.interest = Some(InterestRule {
            rate_ppm: 1_000_001,
            period_ticks: 1,
        })
    });
    // A command observed at another tick is not this tick's input.
    let mut candidate = w.clone();
    assert!(
        candidate
            .apply_obligation(input(
                "owe-1",
                3,
                ObligationCommand::Create {
                    by: org(1),
                    terms: wage_terms()
                }
            ))
            .is_err()
    );
}

#[test]
fn late_interest_is_simple_and_accrues_per_whole_period_after_the_due_tick() {
    let mut w = fixture(0);
    create(&mut w, "owe-1", wage_terms());
    assert_eq!(owed(&w, 4), (10_000, 0), "nothing is late at the due tick");
    assert_eq!(owed(&w, 5), (10_000, 0), "a part period accrues nothing");
    assert_eq!(owed(&w, 6), (10_000, 500));
    assert_eq!(
        owed(&w, 11),
        (10_000, 1_500),
        "three whole periods, not compounded"
    );
    // The view never changes the record.
    assert_eq!(w.obligations()[0].interest_outstanding, Quantity::ZERO);
    // Without an interest rule a late debt stays at its principal.
    let mut plain = fixture(0);
    let mut terms = wage_terms();
    terms.interest = None;
    create(&mut plain, "owe-1", terms);
    assert_eq!(owed(&plain, 400), (10_000, 0));
}

#[test]
fn a_payment_is_a_real_transfer_and_pays_interest_before_principal() {
    let mut w = fixture(20_000);
    create(&mut w, "owe-1", wage_terms());
    w.set_tick(Tick::new(8)).unwrap();
    assert_eq!(owed(&w, 8), (10_000, 1_000));
    let ledger = w.economy().ledger.len();
    let receipt = pay(&mut w, "pay-1", 4_000).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Paid {
            principal: q(3_000),
            interest: q(1_000)
        }
    );
    assert_eq!(receipt.ledger_ids.len(), 1);
    let row = &w.economy().ledger[ledger];
    assert_eq!(w.economy().ledger.len(), ledger + 1);
    assert_eq!(
        (row.id, row.movement, row.from, row.to, row.quantity),
        (
            receipt.ledger_ids[0],
            LedgerMovement::Transfer,
            Some(EMPLOYER),
            Some(WALLET),
            q(4_000)
        )
    );
    assert_eq!(
        (balance(&w, EMPLOYER), balance(&w, WALLET)),
        (16_000, 4_000)
    );
    assert_eq!(owed(&w, 8), (7_000, 0));
    assert_eq!(w.obligations()[0].status, ObligationStatus::Open);
    // Later interest runs on what is still owed.
    assert_eq!(owed(&w, 10), (7_000, 350));
    roundtrip(&w);
}

#[test]
fn paying_everything_settles_and_an_overpayment_moves_only_what_is_owed() {
    let mut w = fixture(20_000);
    create(&mut w, "owe-1", wage_terms());
    w.set_tick(Tick::new(6)).unwrap();
    let receipt = pay(&mut w, "pay-1", 15_000).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Paid {
            principal: q(10_000),
            interest: q(500)
        }
    );
    assert_eq!(
        (balance(&w, EMPLOYER), balance(&w, WALLET)),
        (9_500, 10_500)
    );
    assert_eq!(w.obligations()[0].status, ObligationStatus::Settled);
    assert_eq!(owed(&w, 90), (0, 0), "a settled debt accrues nothing");
    let before = w.clone();
    assert!(pay(&mut w, "pay-2", 1_000).is_err(), "nothing left to pay");
    assert_eq!(w, before);
    roundtrip(&w);
}

#[test]
fn a_payment_the_debtor_cannot_cover_is_receipted_as_short_and_moves_nothing() {
    let mut w = fixture(2_000);
    create(&mut w, "owe-1", wage_terms());
    w.set_tick(Tick::new(6)).unwrap();
    let ledger = w.economy().ledger.len();
    let receipt = pay(&mut w, "pay-1", 5_000).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::Short {
            available: q(2_000)
        }
    );
    assert!(receipt.ledger_ids.is_empty());
    assert_eq!(w.economy().ledger.len(), ledger);
    assert_eq!(owed(&w, 6), (10_000, 500));
    // What it can cover, it may pay.
    let part = pay(&mut w, "pay-2", 2_000).unwrap();
    assert_eq!(
        part.outcome,
        ObligationOutcome::Paid {
            principal: q(1_500),
            interest: q(500)
        }
    );
    roundtrip(&w);
}

#[test]
fn only_the_debtor_pays_and_only_what_the_resource_can_express() {
    let mut w = fixture(20_000);
    create(&mut w, "owe-1", wage_terms());
    let before = w.clone();
    for (by, amount) in [
        (worker(), 1_000),
        (org(2), 1_000),
        (org(1), 0),
        (org(1), -5),
    ] {
        let Some(amount) = Quantity::from_scaled(amount) else {
            continue;
        };
        let result = w.apply_obligation(input(
            "pay-1",
            0,
            ObligationCommand::Pay {
                by,
                obligation: ObligationId(1),
                amount,
            },
        ));
        assert!(result.is_err(), "{by:?} {amount:?}");
        assert_eq!(w, before);
    }
    assert!(
        w.apply_obligation(input(
            "pay-1",
            0,
            ObligationCommand::Pay {
                by: org(1),
                obligation: ObligationId(7),
                amount: q(1_000),
            },
        ))
        .is_err()
    );
}

#[test]
fn the_creditor_may_declare_default_only_once_the_debt_is_late() {
    let mut w = fixture(20_000);
    create(&mut w, "owe-1", wage_terms());
    let declare = |w: &mut World, id: &str, by: AccountOwner| {
        w.apply_obligation(input(
            id,
            w.tick().get(),
            ObligationCommand::Default {
                by,
                obligation: ObligationId(1),
            },
        ))
    };
    w.set_tick(Tick::new(4)).unwrap();
    assert!(
        declare(&mut w, "d-early", worker()).is_err(),
        "not late yet"
    );
    w.set_tick(Tick::new(6)).unwrap();
    assert!(
        declare(&mut w, "d-debtor", org(1)).is_err(),
        "not the creditor"
    );
    let ledger = w.economy().ledger.len();
    let receipt = declare(&mut w, "d-1", worker()).unwrap();
    assert_eq!(receipt.outcome, ObligationOutcome::Defaulted);
    assert_eq!(w.economy().ledger.len(), ledger);
    assert_eq!(w.obligations()[0].status, ObligationStatus::Defaulted);
    assert!(
        declare(&mut w, "d-2", worker()).is_err(),
        "already defaulted"
    );
    // A defaulted debt is still owed, still accrues, and can still be paid.
    assert_eq!(owed(&w, 8), (10_000, 1_000));
    w.set_tick(Tick::new(8)).unwrap();
    pay(&mut w, "pay-1", 11_000).unwrap();
    assert_eq!(w.obligations()[0].status, ObligationStatus::Settled);
    roundtrip(&w);
}

#[test]
fn the_creditor_may_forgive_what_is_owed_and_the_record_closes() {
    let mut w = fixture(20_000);
    create(&mut w, "owe-1", wage_terms());
    w.set_tick(Tick::new(6)).unwrap();
    let forgive = |w: &mut World, id: &str, by: AccountOwner| {
        w.apply_obligation(input(
            id,
            w.tick().get(),
            ObligationCommand::WriteOff {
                by,
                obligation: ObligationId(1),
            },
        ))
    };
    assert!(
        forgive(&mut w, "w-debtor", org(1)).is_err(),
        "not the creditor"
    );
    let ledger = w.economy().ledger.len();
    let receipt = forgive(&mut w, "w-1", worker()).unwrap();
    assert_eq!(
        receipt.outcome,
        ObligationOutcome::WrittenOff {
            principal: q(10_000),
            interest: q(500)
        }
    );
    assert_eq!(w.economy().ledger.len(), ledger, "forgiving moves nothing");
    assert_eq!(w.obligations()[0].status, ObligationStatus::WrittenOff);
    assert_eq!(owed(&w, 50), (0, 0));
    assert!(pay(&mut w, "pay-1", 1_000).is_err());
    assert!(forgive(&mut w, "w-2", worker()).is_err());
    roundtrip(&w);
}

#[test]
fn validation_rederives_every_stored_figure() {
    let mut w = fixture(20_000);
    create(&mut w, "owe-1", wage_terms());
    w.set_tick(Tick::new(8)).unwrap();
    pay(&mut w, "pay-1", 4_000).unwrap();
    w.validate().unwrap();
    let journal = "obligation_journal";
    // A debt cannot be shrunk, re-dated or re-assigned after the fact.
    rejects(&w, |s| {
        s[journal]["obligations"][0]["principal_outstanding"] = serde_json::json!(1_000)
    });
    rejects(&w, |s| {
        s[journal]["obligations"][0]["terms"]["principal"] = serde_json::json!(5_000)
    });
    rejects(&w, |s| {
        s[journal]["obligations"][0]["status"] = serde_json::json!("settled")
    });
    rejects(&w, |s| {
        s[journal]["obligations"][0]["creditor_owner"] = serde_json::json!({"organization": 2})
    });
    // A payment cannot be claimed without its ledger row, nor claim another row.
    rejects(&w, |s| {
        s[journal]["receipts"][1]["ledger_ids"] = serde_json::json!([])
    });
    rejects(&w, |s| {
        s[journal]["receipts"][1]["ledger_ids"] = serde_json::json!([1])
    });
    rejects(&w, |s| {
        s[journal]["receipts"][1]["outcome"]["interest"] = serde_json::json!(0)
    });
    // History cannot be reordered or dropped.
    rejects(&w, |s| {
        s[journal]["receipts"].as_array_mut().unwrap().remove(1);
    });
    rejects(&w, |s| {
        s[journal]["receipts"][1]["sequence"] = serde_json::json!(5)
    });
}

#[test]
fn a_short_receipt_must_match_what_the_ledger_held() {
    let mut w = fixture(2_000);
    create(&mut w, "owe-1", wage_terms());
    w.set_tick(Tick::new(6)).unwrap();
    pay(&mut w, "pay-1", 5_000).unwrap();
    rejects(&w, |s| {
        s["obligation_journal"]["receipts"][1]["outcome"]["available"] = serde_json::json!(1_000)
    });
}

#[test]
fn a_payment_row_is_claimed_by_one_receipt_only() {
    let mut w = fixture(20_000);
    create(&mut w, "owe-1", wage_terms());
    pay(&mut w, "pay-1", 1_000).unwrap();
    pay(&mut w, "pay-2", 1_000).unwrap();
    let first = w.obligation_receipts()[1].ledger_ids[0].0;
    rejects(&w, |s| {
        s["obligation_journal"]["receipts"][2]["ledger_ids"] = serde_json::json!([first])
    });
}

#[test]
fn a_payment_cannot_claim_an_unrelated_transfer() {
    let mut w = fixture(20_000);
    create(&mut w, "owe-1", wage_terms());
    pay(&mut w, "pay-1", 1_000).unwrap();
    // Two ordinary transfers after the payment: one of another amount to the
    // same creditor, one of the same amount to somebody else.
    let other_amount = w
        .transfer_resource(EMPLOYER, WALLET, CREDITS, q(2_000))
        .unwrap()[0]
        .0;
    let other_party = w
        .transfer_resource(EMPLOYER, LENDER, CREDITS, q(1_000))
        .unwrap()[0]
        .0;
    w.validate().unwrap();
    for row in [other_amount, other_party] {
        rejects(&w, |s| {
            s["obligation_journal"]["receipts"][1]["ledger_ids"] = serde_json::json!([row])
        });
    }
}

/// ADR-0007: a checkpoint folds the old receipts and carries, for every debt
/// still owed at the boundary, the record as it stood there.
#[test]
fn a_checkpoint_folds_obligation_receipts_and_carries_the_open_debts() {
    let pay_on = |w: &mut World, id: &str, obligation: u64, amount: i64| {
        w.apply_obligation(input(
            id,
            w.tick().get(),
            ObligationCommand::Pay {
                by: org(1),
                obligation: ObligationId(obligation),
                amount: q(amount),
            },
        ))
    };
    let mut w = fixture(40_000);
    create(&mut w, "owe-1", wage_terms());
    create(&mut w, "owe-2", wage_terms());
    w.set_tick(Tick::new(6)).unwrap();
    pay_on(&mut w, "pay-1", 1, 4_000).unwrap();
    pay_on(&mut w, "pay-2", 2, 20_000).unwrap();
    w.set_tick(Tick::new(8)).unwrap();
    let mut later = wage_terms();
    later.due_at = Tick::new(12);
    create(&mut w, "owe-3", later);
    pay_on(&mut w, "pay-3", 1, 1_000).unwrap();
    w.set_tick(Tick::new(9)).unwrap();
    let plain = w.clone();

    let segment = w.checkpoint(Tick::new(6)).unwrap();
    assert_eq!(
        segment.obligation_receipts,
        plain.obligation_receipts()[..4]
    );
    assert_eq!(w.obligation_receipts(), &plain.obligation_receipts()[4..]);
    assert_eq!(w.obligations(), plain.obligations());
    let folded = serde_json::to_value(&w).unwrap();
    let opening = &folded["checkpoint"]["obligations"];
    assert_eq!(opening["receipts"], 4);
    assert_eq!(opening["obligations"], 2);
    // Debt 2 was settled by the boundary; debt 1 is carried as it stood then.
    assert_eq!(opening["open"].as_object().unwrap().len(), 1);
    assert_eq!(opening["open"]["1"]["principal_outstanding"], 6_500);
    assert_eq!(opening["open"]["1"]["periods_accrued"], 1);
    roundtrip(&w);

    // The folded World goes on exactly as the plain one.
    let (mut a, mut b) = (w.clone(), plain.clone());
    assert_eq!(
        pay_on(&mut a, "pay-4", 1, 2_000).unwrap(),
        pay_on(&mut b, "pay-4", 1, 2_000).unwrap()
    );
    assert_eq!(a.obligations(), b.obligations());
    assert_eq!(a.economy().accounts, b.economy().accounts);
    roundtrip(&a);
    // A resend from before the boundary can no longer be answered.
    let before = a.clone();
    let by = org(1);
    assert_eq!(
        a.apply_obligation(input(
            "owe-1",
            0,
            ObligationCommand::Create {
                by,
                terms: wage_terms()
            }
        ))
        .unwrap_err(),
        WorldError::ConflictingInput
    );
    assert_eq!(a, before);
    // A second checkpoint continues the first.
    a.set_tick(Tick::new(12)).unwrap();
    let second = a.checkpoint(Tick::new(9)).unwrap();
    assert_eq!(second.obligation_receipts.len(), 3);
    let twice = serde_json::to_value(&a).unwrap();
    assert_eq!(twice["checkpoint"]["obligations"]["receipts"], 7);
    assert_eq!(twice["checkpoint"]["obligations"]["obligations"], 3);
    assert_eq!(
        twice["checkpoint"]["obligations"]["open"]
            .as_object()
            .unwrap()
            .len(),
        2
    );
    roundtrip(&a);

    // What the summary states is checked against what is kept.
    rejects(&w, |v| {
        v["checkpoint"]["obligations"]["receipts"] = 3.into()
    });
    rejects(&w, |v| {
        v["checkpoint"]["obligations"]["obligations"] = 3.into()
    });
    rejects(&w, |v| {
        v["checkpoint"]["obligations"]["obligations"] = 1.into()
    });
    rejects(&w, |v| {
        v["checkpoint"]["obligations"]["open"]
            .as_object_mut()
            .unwrap()
            .remove("1");
    });
    rejects(&w, |v| {
        v["checkpoint"]["obligations"]["open"]["1"]["principal_outstanding"] = 6_000.into()
    });
    rejects(&w, |v| {
        v["checkpoint"]["obligations"]["open"]["1"]["periods_accrued"] = 0.into()
    });
    rejects(&w, |v| {
        let settled = v["obligation_journal"]["obligations"][1].clone();
        v["checkpoint"]["obligations"]["open"]["2"] = settled;
    });
    rejects(&w, |v| {
        let other = v["checkpoint"]["obligations"]["open"]["1"].clone();
        v["checkpoint"]["obligations"]["open"]["3"] = other;
    });
    rejects(&w, |v| v["checkpoint"]["obligations"]["tick"] = 7.into());
    rejects(&w, |v| v["checkpoint"]["obligations"]["ledger"] = 99.into());
    rejects(&w, |v| {
        v["obligation_journal"]["receipts"]
            .as_array_mut()
            .unwrap()
            .remove(0);
    });
    rejects(&w, |v| {
        let row = serde_json::to_value(segment.obligation_receipts.last().unwrap()).unwrap();
        v["obligation_journal"]["receipts"]
            .as_array_mut()
            .unwrap()
            .insert(0, row);
    });
    // The boundary cannot move over a kept receipt, and the replay resumes
    // after the last folded row, not before a kept receipt's own position.
    rejects(&w, |v| v["checkpoint"]["through_tick"] = 8.into());
    let tail = w.economy().ledger.last().unwrap().id.0;
    rejects(&w, |v| {
        v["checkpoint"]["obligations"]["ledger"] = tail.into()
    });
    // A debt closed at the boundary cannot come back as owed.
    rejects(&w, |v| {
        v["obligation_journal"]["obligations"][1]["status"] = "open".into()
    });
}
