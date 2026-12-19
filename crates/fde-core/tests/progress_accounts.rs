//! O5: progressing actions copy only the accounts they touch. The before and
//! after evidence of each progressed actor names exactly the accounts its
//! ledger rows moved, with their values just before and just after that actor,
//! as one `progress_action` at a time gives; copying it must not cost a copy
//! of every account in the World for each actor.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    cost,
    economy::{Account, AccountId, AccountOwner, Economy, LedgerEntry},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionCapability, ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig,
        DecisionConfig, Individual, Need, NeedRelief, NeedValue, PaymentFlow,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{ActionBinding, ActionOutcome, ActorBinding, World, WorldError},
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const PEOPLE: [PersonId; 3] = [PersonId(1), PersonId(2), PersonId(3)];

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

/// Three people, one employer, one wallet each, a two-tick and a three-tick
/// work action, and `bystanders` funded accounts no action ever touches.
fn fixture(bystanders: usize) -> World {
    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(1, "credits"), (2, "provisions")] {
        let mut resource = ResourceDefinition::stock(ResourceId(id), name, name, name);
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let organization = OrganizationId(2);
    let shop = economy
        .create_account(AccountOwner::Organization(organization), None)
        .unwrap();
    economy
        .initialize(shop, ResourceId(1), q(100_000), "initial")
        .unwrap();
    for _ in 0..bystanders {
        let idle = economy
            .create_account(AccountOwner::Organization(organization), None)
            .unwrap();
        economy
            .initialize(idle, ResourceId(1), q(1_000), "initial")
            .unwrap();
    }
    let mut people = BTreeMap::new();
    let mut wallets = Vec::new();
    for person in PEOPLE {
        let wallet = economy
            .create_account(AccountOwner::Person(person), None)
            .unwrap();
        economy
            .initialize(wallet, ResourceId(1), q(5_000), "initial")
            .unwrap();
        economy
            .initialize(wallet, ResourceId(2), q(1_000), "initial")
            .unwrap();
        wallets.push((person, wallet));
        let mut individual = Individual::new(person, "Worker");
        individual
            .needs
            .insert(Need::Satiety, NeedValue::new(40).unwrap());
        individual
            .needs
            .insert(Need::Wellbeing, NeedValue::new(40).unwrap());
        people.insert(person, individual);
    }
    let eat = ActionTemplate {
        action_id: 10,
        kind: ActionKind::Eat,
        relief: NeedRelief::one(Need::Satiety, 20),
        costs: vec![ActionCost {
            resource: ResourceId(2),
            amount: q(1_000),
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
    let work = ActionTemplate {
        action_id: 11,
        kind: ActionKind::Work,
        relief: NeedRelief::one(Need::Wellbeing, 5),
        costs: vec![],
        payouts: vec![PaymentFlow {
            payer: organization,
            resource: ResourceId(1),
            amount: q(1_000),
        }],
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
    let long_work = ActionTemplate {
        action_id: 12,
        duration: 3,
        ..work.clone()
    };
    let mut world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([Organization::new(
            organization,
            "Cooperative",
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .unwrap()])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![eat, work, long_work],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    for (person, wallet) in wallets {
        world
            .bind_actor(ActorBinding {
                person,
                account: wallet,
                capabilities: vec![ActionCapability::Supplier],
                skills: BTreeMap::new(),
                location: None,
            })
            .unwrap();
        for (action_id, cost_destinations, payout_accounts) in [
            (10u64, vec![None], vec![]),
            (11, vec![], vec![shop]),
            (12, vec![], vec![shop]),
        ] {
            world
                .bind_action(ActionBinding {
                    actor: person,
                    action_id,
                    cost_destinations,
                    provisions: vec![],
                    payout_accounts,
                })
                .unwrap();
        }
    }
    world
}

/// People 1 and 2 start the two-tick work, person 3 the three-tick one; at
/// tick 1 the first two complete and settle, the third only advances.
fn working_world(bystanders: usize) -> World {
    let mut world = fixture(bystanders);
    for (person, action) in [(PersonId(1), 11), (PersonId(2), 11), (PersonId(3), 12)] {
        world.start_action(person, action).unwrap();
    }
    world.set_tick(Tick::new(1)).unwrap();
    world
}

type Evidence = (
    PersonId,
    ActionOutcome,
    Individual,
    Individual,
    BTreeMap<AccountId, Account>,
    BTreeMap<AccountId, Account>,
    Vec<LedgerEntry>,
);

/// The evidence one `progress_action` at a time gives, read through the public
/// API with a copy of every account before each actor.
fn one_at_a_time(world: &mut World, actors: &[PersonId]) -> Result<Vec<Evidence>, WorldError> {
    let mut out = Vec::new();
    for &actor in actors {
        let person_before = world.people()[&actor].clone();
        let all_before = world.economy().accounts.clone();
        let start = world.economy().ledger.len();
        let outcome = world.progress_action(actor)?;
        let ledger = world.economy().ledger[start..].to_vec();
        let touched: BTreeSet<AccountId> = ledger
            .iter()
            .flat_map(|entry| entry.from.into_iter().chain(entry.to))
            .collect();
        let before = touched
            .iter()
            .filter_map(|id| all_before.get(id).cloned().map(|a| (*id, a)))
            .collect();
        let after = touched
            .iter()
            .map(|id| (*id, world.economy().accounts[id].clone()))
            .collect();
        out.push((
            actor,
            outcome,
            person_before,
            world.people()[&actor].clone(),
            before,
            after,
            ledger,
        ));
    }
    Ok(out)
}

fn batched(world: &mut World, actors: &[PersonId]) -> Result<Vec<Evidence>, WorldError> {
    Ok(world
        .progress_actions(actors)?
        .into_iter()
        .map(|r| {
            (
                r.actor,
                r.outcome,
                r.person_before,
                r.person_after,
                r.accounts_before,
                r.accounts_after,
                r.ledger,
            )
        })
        .collect())
}

#[test]
fn progress_copies_no_account_it_does_not_touch() {
    let copies = |bystanders| {
        let mut world = working_world(bystanders);
        cost::reset();
        let records = world.progress_actions(&PEOPLE).unwrap();
        let touched: usize = records.iter().map(|r| r.accounts_before.len()).sum();
        (cost::snapshot().progress_accounts_copied, touched)
    };
    let (alone, touched) = copies(0);
    let (crowded, crowded_touched) = copies(40);
    assert_eq!(touched, 4, "two settlements, each a wallet and the shop");
    assert_eq!(crowded_touched, touched);
    assert_eq!(
        crowded, alone,
        "forty untouched accounts must not be copied for each actor"
    );
    assert_eq!(
        alone, touched as u64,
        "exactly one copy per touched account"
    );
}

#[test]
fn batched_evidence_is_the_one_at_a_time_evidence() {
    let base = working_world(5);
    let mut sequential = base.clone();
    let mut batch = base;
    // Tick 1: two settle against the shared shop, one moves nothing.
    let expected = one_at_a_time(&mut sequential, &PEOPLE).unwrap();
    let got = batched(&mut batch, &PEOPLE).unwrap();
    assert!(expected[2].6.is_empty() && expected[2].4.is_empty());
    assert_eq!(got, expected);
    assert_eq!(batch, sequential);

    // Tick 2: the third completes; the first two have nothing pending.
    sequential.set_tick(Tick::new(2)).unwrap();
    batch.set_tick(Tick::new(2)).unwrap();
    let expected = one_at_a_time(&mut sequential, &[PersonId(3)]).unwrap();
    let got = batched(&mut batch, &[PersonId(3)]).unwrap();
    assert!(!expected[0].6.is_empty());
    assert_eq!(got, expected);
    assert_eq!(batch, sequential);
}

#[test]
fn the_same_endpoint_in_successive_actors_reads_the_previous_writes() {
    // The shop pays both workers: the second sees the first's payment.
    let mut world = working_world(0);
    let records = world.progress_actions(&PEOPLE[..2]).unwrap();
    let shop = *records[0]
        .accounts_before
        .keys()
        .find(|id| records[1].accounts_before.contains_key(id))
        .expect("a shared endpoint");
    assert_eq!(
        records[1].accounts_before[&shop],
        records[0].accounts_after[&shop]
    );
    assert_ne!(
        records[0].accounts_before[&shop],
        records[0].accounts_after[&shop]
    );
}

#[test]
fn a_failing_actor_rolls_the_whole_batch_back_with_the_same_error() {
    let base = working_world(3);
    let mut sequential = base.clone();
    let mut batch = base.clone();
    // Person 2 has nothing pending after this: progressing it again fails.
    let actors = [PersonId(1), PersonId(2), PersonId(3)];
    one_at_a_time(&mut sequential, &actors[..2]).unwrap();
    batched(&mut batch, &actors[..2]).unwrap();
    let before = batch.clone();
    let expected = one_at_a_time(&mut sequential.clone(), &actors).unwrap_err();
    let got = batched(&mut batch, &actors).unwrap_err();
    assert_eq!(got, expected);
    assert_eq!(batch, before);
}

#[test]
fn an_actor_that_settled_is_undone_when_a_later_actor_fails() {
    let mut base = working_world(3);
    // Only person 2 completes beforehand; person 1 still has work to settle.
    batched(&mut base, &[PersonId(2)]).unwrap();
    let before = serde_json::to_string(&base).unwrap();
    let actors = [PersonId(1), PersonId(2)];

    // One at a time, person 1 settles (accounts and ledger move) and then
    // person 2 fails for having nothing pending.
    let mut sequential = base.clone();
    let settled = one_at_a_time(&mut sequential, &actors[..1]).unwrap();
    assert!(!settled[0].6.is_empty(), "person 1 moved the ledger");
    assert_ne!(settled[0].4, settled[0].5, "person 1 wrote accounts");
    let expected = one_at_a_time(&mut sequential, &actors[1..]).unwrap_err();
    assert!(
        matches!(expected, WorldError::MissingPendingAction),
        "{expected:?}"
    );

    // The batch fails with that error and leaves every byte as it was,
    // person 1's settlement included.
    let mut batch = base.clone();
    let got = batched(&mut batch, &actors).unwrap_err();
    assert_eq!(got, expected);
    assert_eq!(serde_json::to_string(&batch).unwrap(), before);
    assert_eq!(batch, base);
}
