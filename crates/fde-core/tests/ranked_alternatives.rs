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
    fixture_where(false)
}

/// The same, and where `eating_pays_the_other` the provisions somebody eats
/// go to the other person's wallet instead of leaving the world.
fn fixture_where(eating_pays_the_other: bool) -> World {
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
        // Eating may not pay anybody: where it pays the other, the action is
        // a paid comfort instead, with the same id and cost.
        ..if eating_pays_the_other {
            template(EAT, ActionKind::Rest, NeedRelief::one(Need::Wellbeing, 20))
        } else {
            template(EAT, ActionKind::Eat, NeedRelief::one(Need::Satiety, 20))
        }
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
    let all: Vec<_> = wallets.iter().map(|(_, wallet)| *wallet).collect();
    for (person, wallet) in wallets {
        let other = all.iter().copied().find(|other| *other != wallet);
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
            (EAT, vec![other.filter(|_| eating_pays_the_other)], vec![]),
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

/// P3: a plan is what arbitration admitted for one actor, bound to the frame
/// it was made for. Applying it starts exactly that, without choosing again.
fn plan_of(world: &World, person: PersonId, action: u64) -> fde_core::world::PlannedAction {
    let proposal = world.propose_bound_actions(person).unwrap();
    let alternative = proposal
        .alternatives
        .iter()
        .find(|alternative| alternative.intent.action_id == action)
        .unwrap();
    fde_core::world::PlannedAction {
        intent: alternative.intent.clone(),
        deferred: alternative.deferred.clone(),
        staff: vec![],
    }
}

#[test]
fn a_plan_starts_what_was_admitted_even_when_it_is_not_the_best() {
    let world = fixture();
    let ranked = world.rank_bound_actions(PersonId(1)).unwrap();
    let best = ranked.alternatives.first().unwrap().intent.action_id;
    let last = ranked.alternatives.last().unwrap().intent.action_id;
    assert_ne!(best, last);
    // The same world as starting that very action today.
    for action in [best, last, LONG_WORK] {
        let mut planned = world.clone();
        let outcomes = planned
            .admit_planned_actions(world.frame(), &[plan_of(&world, PersonId(1), action)])
            .unwrap();
        assert_eq!(outcomes.len(), 1);
        assert_eq!(outcomes[0].intent_id.action_id, action);
        let mut started = world.clone();
        let outcome = started.start_action(PersonId(1), action).unwrap();
        assert_eq!(outcomes[0], outcome);
        assert_eq!(planned, started, "action {action}");
    }
}

#[test]
fn plans_apply_in_the_order_given_in_one_step() {
    let world = fixture();
    let plans = [
        plan_of(&world, PersonId(2), WORK),
        plan_of(&world, PersonId(1), EAT),
    ];
    let mut planned = world.clone();
    let outcomes = planned
        .admit_planned_actions(world.frame(), &plans)
        .unwrap();
    assert_eq!(
        outcomes
            .iter()
            .map(|outcome| (outcome.intent_id.actor, outcome.intent_id.action_id))
            .collect::<Vec<_>>(),
        vec![(PersonId(2), WORK), (PersonId(1), EAT)]
    );
    let mut started = world.clone();
    started.start_action(PersonId(2), WORK).unwrap();
    started.start_action(PersonId(1), EAT).unwrap();
    assert_eq!(planned, started);
}

#[test]
fn a_plan_of_another_frame_is_refused_whole() {
    use fde_core::world::{Frame, WorldError};

    let world = fixture();
    let plans = [plan_of(&world, PersonId(1), WORK)];
    // Another tick.
    let mut later = world.clone();
    later.set_tick(Tick::new(1)).unwrap();
    let before = later.clone();
    assert_eq!(
        later.admit_planned_actions(world.frame(), &plans),
        Err(WorldError::StaleFrame)
    );
    assert_eq!(later, before);
    // The frame of now with a plan made for the tick before.
    assert_eq!(
        later.admit_planned_actions(later.frame(), &plans),
        Err(WorldError::StaleFrame)
    );
    assert_eq!(later, before);
    // Another revision of the rules.
    let mut same = world.clone();
    let frame = Frame {
        rules_revision: world.rules_revision() + 1,
        ..world.frame()
    };
    assert_eq!(
        same.admit_planned_actions(frame, &plans),
        Err(WorldError::StaleFrame)
    );
    assert_eq!(same, world);
}

#[test]
fn a_plan_that_does_not_fit_fails_whole() {
    use fde_core::world::WorldError;

    let world = fixture();
    let good = plan_of(&world, PersonId(1), WORK);
    // An intent that is not the configured action.
    let mut forged = plan_of(&world, PersonId(2), WORK);
    forged.intent.payouts[0].amount = q(50_000);
    // An action that is not open to the person: person 2 has no provisions.
    let mut closed = plan_of(&world, PersonId(1), EAT);
    closed.intent.actor = PersonId(2);
    closed.intent.intent_id.actor = PersonId(2);
    // The same person twice.
    let twice = plan_of(&world, PersonId(1), REST);
    // Staff named for an action that is not a service.
    let mut staffed = plan_of(&world, PersonId(2), REST);
    staffed.staff = vec![PersonId(1)];
    for (bad, error) in [
        (forged, Some(WorldError::InvalidReceipt)),
        (closed, None),
        (twice, Some(WorldError::Busy)),
        (staffed, Some(WorldError::InvalidBinding)),
    ] {
        let mut planned = world.clone();
        let result = planned.admit_planned_actions(world.frame(), &[good.clone(), bad.clone()]);
        match error {
            Some(error) => assert_eq!(result, Err(error), "{bad:?}"),
            None => assert!(result.is_err(), "{bad:?}"),
        }
        assert_eq!(planned, world, "nothing of the first plan stays");
    }
}

#[test]
fn a_person_who_may_not_do_the_action_is_refused_without_scoring() {
    use fde_core::world::WorldError;

    // Somebody who already started something this tick.
    let world = fixture();
    let plan = plan_of(&world, PersonId(1), REST);
    let mut busy = world.clone();
    busy.start_action(PersonId(1), WORK).unwrap();
    let before = busy.clone();
    assert_eq!(
        busy.admit_planned_actions(busy.frame(), &[plan]),
        Err(WorldError::Busy)
    );
    assert_eq!(busy, before);

    // Somebody injured may not work, whatever the plan says; they may rest.
    let work = plan_of(&world, PersonId(1), WORK);
    let rest = plan_of(&world, PersonId(1), REST);
    let mut state = serde_json::to_value(&world).unwrap();
    state["people"]["1"]["injured_until"] = serde_json::json!(5);
    state["people"]["1"]["health"] =
        serde_json::to_value(fde_core::people::Health::Injured(10)).unwrap();
    let injured: World = serde_json::from_value(state).unwrap();
    assert!(
        injured
            .rank_bound_actions(PersonId(1))
            .unwrap()
            .alternatives
            .iter()
            .all(|alternative| alternative.intent.kind != ActionKind::Work),
        "the fixture: an injured person is not offered work"
    );
    let mut tried = injured.clone();
    assert_eq!(
        tried.admit_planned_actions(injured.frame(), &[work]),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(tried, injured);
    tried
        .admit_planned_actions(injured.frame(), &[rest])
        .unwrap();
}

/// V3: the plans of one tick are checked together against the state they
/// were made from. What arrives in a wallet during the commit is not there to
/// spend in the same tick.
#[test]
fn a_plan_cannot_spend_what_arrived_in_this_tick() {
    use fde_core::world::WorldError;

    let world = fixture_where(true);
    let first = plan_of(&world, PersonId(1), EAT);
    // Person 2 holds no provisions in the state read: nothing proposes this.
    assert!(
        world
            .propose_bound_actions(PersonId(2))
            .unwrap()
            .alternatives
            .iter()
            .all(|alternative| alternative.intent.action_id != EAT)
    );
    let mut second = first.clone();
    second.intent.actor = PersonId(2);
    second.intent.intent_id.actor = PersonId(2);
    // One after the other, as two separate steps, the second could eat what
    // the first paid: that is the sequential tick, not this one.
    let mut serial = world.clone();
    serial.start_action(PersonId(1), EAT).unwrap();
    serial.start_action(PersonId(2), EAT).unwrap();

    let mut planned = world.clone();
    assert_eq!(
        planned.admit_planned_actions(world.frame(), &[first.clone(), second]),
        Err(WorldError::InfeasibleAction)
    );
    assert_eq!(planned, world);
    planned
        .admit_planned_actions(world.frame(), &[first])
        .unwrap();
}

#[test]
fn what_is_free_in_the_state_read_is_told_by_thing() {
    use fde_core::arbitration::Thing;
    use fde_core::economy::AccountId;

    let world = fixture();
    for (thing, free) in [
        (
            Thing::Balance {
                account: AccountId(2),
                resource: ResourceId(2),
            },
            1_000,
        ),
        (
            Thing::Balance {
                account: AccountId(3),
                resource: ResourceId(2),
            },
            0,
        ),
        (
            Thing::PersonTime {
                person: PersonId(1),
            },
            1,
        ),
        (
            Thing::PersonalAction {
                person: PersonId(1),
            },
            1,
        ),
    ] {
        assert_eq!(world.free_of(&thing).unwrap(), free, "{thing:?}");
    }
    // Somebody who started something has no time and no action left.
    let mut busy = world.clone();
    busy.start_action(PersonId(1), WORK).unwrap();
    for thing in [
        Thing::PersonTime {
            person: PersonId(1),
        },
        Thing::PersonalAction {
            person: PersonId(1),
        },
    ] {
        assert_eq!(busy.free_of(&thing).unwrap(), 0, "{thing:?}");
    }
}

#[test]
fn a_plan_tells_the_same_transition_as_the_admission_of_today() {
    let world = fixture();
    let mut serial = world.clone();
    let result = serial
        .admit_bound_actions(&[PersonId(1)])
        .unwrap()
        .remove(0);
    let transition = result.transition.unwrap();
    let action = result.decision.selected.unwrap().action_id;

    let mut planned = world.clone();
    let told = planned
        .admit_planned_actions_recorded(world.frame(), &[plan_of(&world, PersonId(1), action)])
        .unwrap();
    assert_eq!(told, vec![transition]);
    assert_eq!(planned, serial);
}
