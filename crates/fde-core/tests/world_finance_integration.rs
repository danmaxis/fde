use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, LedgerMovement},
    institutions::{
        AuthorizationRequest, Eligibility, GovernancePolicy, Institutions, Office, Organization,
    },
    justice::{AuthorityGrant, CaseStage, Competency, Justice, LegalCase, LegalCost, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        BudgetAuthorization, BudgetCancellationPolicy, BudgetCommitRequest,
        BudgetSettlementRequest, FundingKind, FundingOutcome, FundingRegistration,
        FundingSettlementRequest, World,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const MONEY: ResourceId = ResourceId(1);
const TREASURY: OrganizationId = OrganizationId(1);
const COURT: OrganizationId = OrganizationId(2);
const SOURCE: AccountId = AccountId(1);
const BENEFICIARY: AccountId = AccountId(2);
const JUDGE: AccountId = AccountId(3);
const SUPPLIER: AccountId = AccountId(4);
const SUBJECT: PersonId = PersonId(6);

fn q(value: i64) -> Quantity {
    Quantity::from_scaled(value).unwrap()
}

fn consent(council: bool, org: OrganizationId, amount: u64, at: u64) -> AuthorizationRequest {
    let first = if org == TREASURY { 1 } else { 3 };
    AuthorizationRequest {
        actor: PersonId(first),
        local_scope: true,
        amount,
        tick: Tick::new(at),
        votes: if council {
            vec![(PersonId(first), true, 1), (PersonId(first + 1), true, 1)]
        } else {
            vec![]
        },
    }
}

fn fixture(council: bool) -> World {
    let mut people = BTreeMap::new();
    let mut organizations = Vec::new();
    for (org, first) in [(TREASURY, 1), (COURT, 3)] {
        let office = OfficeId(org.0);
        let policy = if council {
            GovernancePolicy::Council {
                quorum: 2,
                majority: 2,
            }
        } else {
            GovernancePolicy::Hierarchical { office }
        };
        let mut organization = Organization::new(org, "institution", policy).unwrap();
        for id in [first, first + 1] {
            organization.add_member(PersonId(id), Tick::ZERO).unwrap();
            let mut person = Individual::new(PersonId(id), "member");
            person.relations.membership = Some(org);
            people.insert(person.id, person);
        }
        if !council {
            organization
                .define_office(Office::new(office, "head", 1, vec![]))
                .unwrap();
            organization
                .assign(
                    office,
                    &Eligibility {
                        person: PersonId(first),
                        alive: true,
                        in_custody: false,
                        skills: vec![],
                        support: 50,
                        member_of: vec![org],
                    },
                    Tick::ZERO,
                    false,
                )
                .unwrap();
        }
        organization.capacities = vec![("legal_staff".into(), 2)];
        organizations.push(organization);
    }
    for id in [PersonId(5), SUBJECT] {
        people.insert(id, Individual::new(id, "independent"));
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
        AccountOwner::Person(PersonId(5)),
    ] {
        economy.create_account(owner, None).unwrap();
    }
    economy
        .initialize(SOURCE, MONEY, q(100), "initial treasury")
        .unwrap();
    let mut justice = Justice::new(LegalProfile {
        investigation_cost: LegalCost {
            resource: MONEY,
            amount: q(20),
        },
        ..LegalProfile::default()
    })
    .unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: COURT,
            competencies: vec![Competency::Investigate],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new(organizations).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world
        .bind_legal_account(COURT, CaseStage::Investigating, MONEY, BENEFICIARY)
        .unwrap();
    world
        .enqueue_case(LegalCase::new(
            "case",
            SUBJECT,
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    world
        .transition_case("case", CaseStage::Reported, COURT)
        .unwrap();
    world.set_tick(Tick::new(5)).unwrap();
    world
}

fn registration(council: bool, amount: u64) -> FundingRegistration {
    FundingRegistration {
        input_id: "grant".into(),
        kind: FundingKind::Dotation,
        source: SOURCE,
        beneficiary: BENEFICIARY,
        resource: MONEY,
        amount_per_period: q(i64::try_from(amount).unwrap()),
        period_ticks: 10,
        source_authorization: consent(council, TREASURY, amount, 5),
        beneficiary_authorization: consent(council, COURT, amount, 5),
        tick: Tick::new(5),
    }
}

fn balances(world: &World) -> [i64; 4] {
    [SOURCE, BENEFICIARY, JUDGE, SUPPLIER].map(|account| {
        let b = world.economy().try_balance(account, MONEY).unwrap();
        b.available.scaled() + b.reserved.scaled() + b.in_transit.scaled() + b.inaccessible.scaled()
    })
}

#[test]
fn grant_funded_court_pays_distinct_supplier_and_case_cost_under_hierarchy_and_council() {
    for council in [false, true] {
        let mut world = fixture(council);
        let people = world.people().clone();
        let justice = world.justice().clone();
        let economy = world.economy().clone();
        let registered = world.register_funding(registration(council, 60)).unwrap();
        assert_eq!(world.economy(), &economy);
        world.set_tick(Tick::new(15)).unwrap();
        let request = FundingSettlementRequest {
            input_id: "fund".into(),
            obligation: registered.id,
            tick: Tick::new(15),
        };
        let funding = world.settle_funding(request.clone()).unwrap();
        assert!(matches!(funding.outcome, FundingOutcome::Settled { .. }));
        assert_eq!(balances(&world), [40, 60, 0, 0]);
        let line = world
            .authorize_budget(BudgetAuthorization {
                input_id: "budget".into(),
                organization: COURT,
                account: BENEFICIARY,
                resource: MONEY,
                limit: q(25),
                purpose: "separate supplier invoice".into(),
                payee: Some(SUPPLIER),
                policy_version: 1,
                cancellation_policy: BudgetCancellationPolicy::RestoreHeadroom,
                valid_from: Tick::new(15),
                valid_until: None,
                authorization: consent(council, COURT, 25, 15),
                tick: Tick::new(15),
            })
            .unwrap();
        for payee in [JUDGE, SOURCE] {
            let before = world.clone();
            assert!(
                world
                    .commit_budget_expense(BudgetCommitRequest {
                        input_id: "wrong payee".into(),
                        line: line.id,
                        payee,
                        amount: q(25),
                        tick: Tick::new(15),
                    })
                    .is_err()
            );
            assert_eq!(world, before);
        }
        let held = world
            .commit_budget_expense(BudgetCommitRequest {
                input_id: "commit".into(),
                line: line.id,
                payee: SUPPLIER,
                amount: q(25),
                tick: Tick::new(15),
            })
            .unwrap();
        let pay = BudgetSettlementRequest {
            input_id: "pay".into(),
            commitment: held.id,
            tick: Tick::new(15),
        };
        let payment = world.settle_budget_expense(pay.clone()).unwrap();
        assert_eq!(balances(&world), [40, 35, 0, 25]);
        assert_eq!(
            world.people(),
            &people,
            "audit is not knowledge propagation"
        );
        assert_eq!(
            world.justice(),
            &justice,
            "funding grants no competence or verdict"
        );
        let before = world.clone();
        assert!(
            world
                .transition_case("case", CaseStage::Investigating, TREASURY)
                .is_err()
        );
        assert_eq!(world, before);
        world
            .transition_case("case", CaseStage::Investigating, COURT)
            .unwrap();
        let cost = &world.case_cost_receipts()[0];
        assert_ne!(cost.ledger_id, payment.transfer_ledger);
        assert_ne!(cost.ledger_id, payment.release_ledger);
        assert_ne!(cost.ledger_id, held.reserve_ledger);
        let entry = world
            .economy()
            .ledger
            .iter()
            .find(|entry| entry.id == cost.ledger_id)
            .unwrap();
        assert_eq!(
            (entry.from, entry.to, entry.quantity, entry.movement),
            (Some(BENEFICIARY), None, q(20), LedgerMovement::Sink)
        );
        assert_eq!(balances(&world), [40, 15, 0, 25]);
        assert_eq!(balances(&world).iter().sum::<i64>() + 20, 100);
        assert_eq!(world.justice().cases["case"].outcome, None);
        assert_eq!(world.people(), &people);
        let before = world.clone();
        assert_eq!(world.settle_funding(request), Ok(funding));
        assert_eq!(world.settle_budget_expense(pay), Ok(payment));
        assert_eq!(world, before);
        let snapshot = serde_json::to_value(&world).unwrap();
        assert_eq!(
            serde_json::from_value::<World>(snapshot.clone()).unwrap(),
            world
        );
        let mut forged = snapshot;
        forged["cases"]["cost_receipts"][0]["ledger_id"] =
            serde_json::to_value(held.reserve_ledger).unwrap();
        assert!(serde_json::from_value::<World>(forged).is_err());
    }
}

#[test]
fn funding_shortage_preserves_case_queue_authority_and_oldest_unpaid_period() {
    for council in [false, true] {
        let mut world = fixture(council);
        let grant = world.register_funding(registration(council, 120)).unwrap();
        let justice = world.justice().clone();
        let people = world.people().clone();
        world.set_tick(Tick::new(15)).unwrap();
        for attempt in ["attempt1", "attempt2"] {
            let receipt = world
                .settle_funding(FundingSettlementRequest {
                    input_id: attempt.into(),
                    obligation: grant.id,
                    tick: Tick::new(15),
                })
                .unwrap();
            assert!(matches!(receipt.outcome, FundingOutcome::Deferred { .. }));
            assert_eq!(receipt.period, 1);
            assert_eq!(world.funding_obligations().unwrap()[0].next_period, 1);
            let before = world.clone();
            assert!(
                world
                    .transition_case("case", CaseStage::Investigating, COURT)
                    .is_err()
            );
            assert_eq!(world, before);
        }
        assert_eq!(world.justice(), &justice);
        assert_eq!(world.people(), &people);
        assert_eq!(world.justice().cases["case"].stage, CaseStage::Reported);
        assert_eq!(world.justice().cases["case"].outcome, None);
        assert!(world.queued_cases().contains(&"case".to_string()));
        assert!(world.case_cost_receipts().is_empty());
        assert_eq!(balances(&world), [100, 0, 0, 0]);
        assert_eq!(
            serde_json::from_value::<World>(serde_json::to_value(&world).unwrap()).unwrap(),
            world
        );
    }
}
