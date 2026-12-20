//! P1 of the simul-tick plan: the complete ranked alternatives of an actor.
//! `evaluate_bound_actions` keeps only the winner's intent; a simultaneous
//! tick needs every action the actor could start, best first, so that
//! arbitration can fall to the next one. The ranking is read-only, and its
//! first alternative is exactly what the present evaluation selects.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionCapability, ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig,
        DecisionConfig, Individual, Need, NeedRelief, NeedValue, PaymentFlow, RejectionReason,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{ActionBinding, ActorBinding, World},
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

// The ids are not in the order of the scores, so a ranking that only kept
// the order of ids would show.
const REST: u64 = 10;
const WORK: u64 = 11;
const LONG_WORK: u64 = 12;
const EAT: u64 = 13;

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn template(action_id: u64, kind: ActionKind, relief: NeedRelief) -> ActionTemplate {
    ActionTemplate {
        action_id,
        kind,
        relief,
        costs: vec![],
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
    }
}

/// Two people with a wallet each and one employer. Each may eat (costs
/// provisions), take a two-tick or a three-tick paid work (equal in
/// everything the score reads), or rest. Person 1 holds provisions; person 2
/// holds none, so eating is not open to them.
fn fixture() -> World {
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
    let mut people = BTreeMap::new();
    let mut wallets = Vec::new();
    for (person, provisions) in [(PersonId(1), 1_000), (PersonId(2), 0)] {
        let wallet = economy
            .create_account(AccountOwner::Person(person), None)
            .unwrap();
        economy
            .initialize(wallet, ResourceId(1), q(5_000), "initial")
            .unwrap();
        if provisions > 0 {
            economy
                .initialize(wallet, ResourceId(2), q(provisions), "initial")
                .unwrap();
        }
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
        costs: vec![ActionCost {
            resource: ResourceId(2),
            amount: q(1_000),
        }],
        ..template(EAT, ActionKind::Eat, NeedRelief::one(Need::Satiety, 20))
    };
    let work = ActionTemplate {
        payouts: vec![PaymentFlow {
            payer: organization,
            resource: ResourceId(1),
            amount: q(1_000),
        }],
        duration: 2,
        ..template(WORK, ActionKind::Work, NeedRelief::one(Need::Wellbeing, 5))
    };
    let long_work = ActionTemplate {
        action_id: LONG_WORK,
        duration: 3,
        ..work.clone()
    };
    let rest = template(REST, ActionKind::Rest, NeedRelief::one(Need::Wellbeing, 1));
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
            templates: vec![eat, work, long_work, rest],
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
            (EAT, vec![None], vec![]),
            (WORK, vec![], vec![shop]),
            (LONG_WORK, vec![], vec![shop]),
            (REST, vec![], vec![]),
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

#[test]
fn every_open_action_is_ranked_best_first() {
    let world = fixture();
    let ranked = world.rank_bound_actions(PersonId(1)).unwrap();
    let ids: Vec<u64> = ranked
        .alternatives
        .iter()
        .map(|alternative| alternative.intent.action_id)
        .collect();
    assert_eq!(ids.len(), 4, "all four actions are open to person 1");
    // Never a lower score before a higher one; equal scores by lower id.
    for pair in ranked.alternatives.windows(2) {
        assert!(
            pair[0].score > pair[1].score
                || (pair[0].score == pair[1].score
                    && pair[0].intent.action_id < pair[1].intent.action_id),
            "{:?} before {:?}",
            (pair[0].intent.action_id, pair[0].score),
            (pair[1].intent.action_id, pair[1].score)
        );
    }
    // The two works differ only in length, which the score does not read:
    // the tie falls to the lower id, and both are kept.
    let work = ids.iter().position(|id| *id == WORK).unwrap();
    let long_work = ids.iter().position(|id| *id == LONG_WORK).unwrap();
    assert_eq!(
        ranked.alternatives[work].score,
        ranked.alternatives[long_work].score
    );
    assert_eq!(long_work, work + 1);
    // The ranking is not the order of ids: the fixture would hide a ranking
    // that never sorted.
    let mut by_id = ids.clone();
    by_id.sort_unstable();
    assert_ne!(ids, by_id, "the fixture must rank out of id order");
    // Every alternative is a whole intent of this actor at this tick.
    for alternative in &ranked.alternatives {
        assert_eq!(alternative.intent.actor, PersonId(1));
        assert_eq!(alternative.intent.intent_id.tick, world.tick());
        assert_eq!(
            alternative.intent.intent_id.action_id,
            alternative.intent.action_id
        );
    }
}

#[test]
fn the_first_alternative_is_what_the_evaluation_selects() {
    let world = fixture();
    for person in [PersonId(1), PersonId(2)] {
        let decision = world.evaluate_bound_actions(person).unwrap();
        let ranked = world.rank_bound_actions(person).unwrap();
        assert_eq!(
            ranked.alternatives.first().map(|a| a.intent.clone()),
            decision.selected,
            "{person:?}"
        );
        assert!(decision.selected.is_some());
        // The same scores, the same refusals, the same weights.
        let mut scores: Vec<(u64, i64)> = ranked
            .alternatives
            .iter()
            .map(|a| (a.intent.action_id, a.score))
            .collect();
        scores.sort_unstable();
        let expected: Vec<(u64, i64)> = decision
            .scores
            .iter()
            .map(|s| (s.action_id, s.score))
            .collect();
        assert_eq!(scores, expected, "{person:?}");
        assert_eq!(ranked.rejected, decision.rejected, "{person:?}");
        assert_eq!(ranked.weights, decision.weights, "{person:?}");
    }
}

#[test]
fn an_action_that_is_not_open_is_refused_and_not_ranked() {
    let world = fixture();
    let ranked = world.rank_bound_actions(PersonId(2)).unwrap();
    let ids: Vec<u64> = ranked
        .alternatives
        .iter()
        .map(|a| a.intent.action_id)
        .collect();
    assert_eq!(ids.len(), 3);
    assert!(!ids.contains(&EAT), "no provisions, no eating");
    let refused: Vec<(u64, RejectionReason)> = ranked
        .rejected
        .iter()
        .map(|r| (r.action_id, r.reason))
        .collect();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].0, EAT);
}

#[test]
fn ranking_reads_and_changes_nothing() {
    let world = fixture();
    let before = serde_json::to_string(&world).unwrap();
    let first = world.rank_bound_actions(PersonId(1)).unwrap();
    let second = world.rank_bound_actions(PersonId(1)).unwrap();
    assert_eq!(first, second);
    assert_eq!(serde_json::to_string(&world).unwrap(), before);
}

#[test]
fn a_person_who_cannot_act_has_no_alternative_and_the_same_errors() {
    let mut world = fixture();
    world.start_action(PersonId(1), WORK).unwrap();
    // Busy: the evaluation and the ranking answer alike, whatever that is.
    let decision = world.evaluate_bound_actions(PersonId(1));
    let ranked = world.rank_bound_actions(PersonId(1));
    match (decision, ranked) {
        (Ok(decision), Ok(ranked)) => {
            assert_eq!(
                ranked.alternatives.first().map(|a| a.intent.clone()),
                decision.selected
            );
            assert_eq!(ranked.rejected, decision.rejected);
        }
        (Err(expected), Err(got)) => assert_eq!(got, expected),
        (decision, ranked) => panic!("they differ: {decision:?} and {ranked:?}"),
    }
    // Unknown person: the same error.
    assert_eq!(
        world.rank_bound_actions(PersonId(99)).unwrap_err(),
        world.evaluate_bound_actions(PersonId(99)).unwrap_err()
    );
}

/// P2: what each alternative would take if it started, from the state read.
#[test]
fn each_alternative_claims_what_starting_it_would_hold() {
    use fde_core::arbitration::{Claim, Thing};
    use fde_core::economy::AccountId;

    let world = fixture();
    let proposal = world.propose_bound_actions(PersonId(1)).unwrap();
    let ranked = world.rank_bound_actions(PersonId(1)).unwrap();
    // The same actions in the same order with the same scores.
    assert_eq!(
        proposal
            .alternatives
            .iter()
            .map(|a| (a.intent.clone(), a.score))
            .collect::<Vec<_>>(),
        ranked
            .alternatives
            .iter()
            .map(|a| (a.intent.clone(), a.score))
            .collect::<Vec<_>>()
    );
    assert_eq!(proposal.actor, PersonId(1));
    assert_eq!(proposal.rejected, ranked.rejected);
    assert_eq!(proposal.weights, ranked.weights);

    let shop = AccountId(1);
    let wallet = AccountId(2);
    let person = [
        Claim {
            thing: Thing::PersonTime {
                person: PersonId(1),
            },
            amount: 1,
        },
        Claim {
            thing: Thing::PersonalAction {
                person: PersonId(1),
            },
            amount: 1,
        },
    ];
    let with = |first: Option<Claim>| -> Vec<Claim> {
        first.into_iter().chain(person.iter().cloned()).collect()
    };
    for alternative in &proposal.alternatives {
        let expected = match alternative.intent.action_id {
            EAT => with(Some(Claim {
                thing: Thing::Balance {
                    account: wallet,
                    resource: ResourceId(2),
                },
                amount: 1_000,
            })),
            WORK | LONG_WORK => with(Some(Claim {
                thing: Thing::Balance {
                    account: shop,
                    resource: ResourceId(1),
                },
                amount: 1_000,
            })),
            REST => with(None),
            other => panic!("unexpected action {other}"),
        };
        assert_eq!(
            alternative.bundle.claims, expected,
            "action {}",
            alternative.intent.action_id
        );
        assert!(alternative.bundle.pools.is_empty());
        assert_eq!(alternative.bundle.requires, vec![PersonId(1)]);
        assert!(alternative.deferred.is_empty());
    }
    assert_eq!(proposal.alternatives.len(), 4);
}

#[test]
fn proposing_reads_and_changes_nothing() {
    let world = fixture();
    let before = serde_json::to_string(&world).unwrap();
    let first = world.propose_bound_actions(PersonId(1)).unwrap();
    let second = world.propose_bound_actions(PersonId(1)).unwrap();
    assert_eq!(first, second);
    assert_eq!(serde_json::to_string(&world).unwrap(), before);
    assert_eq!(
        world.propose_bound_actions(PersonId(99)).unwrap_err(),
        world.rank_bound_actions(PersonId(99)).unwrap_err()
    );
}
