//! A2 of the simul-tick plan: the resolver of bundles (contract K3). One
//! pass in the order of the tick; each unit gets the first alternative of its
//! own ranking that fits what the units before it left, whole or not at all.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::arbitration::{
    Alternative, ArbitrationError, Body, Bundle, Claim, Entry, Group, GroupMember, Limits, Mode,
    Outcome, Pool, Reason, Resolution, Thing, Unit, UnitKey, resolve,
};
use fde_core::economy::AccountId;
use fde_types::{PersonId, ResourceId};

const SEED: u64 = 7;
const TICK: u64 = 3;

fn key(subject: u64) -> UnitKey {
    UnitKey {
        rule: 1,
        origin: 0,
        subjects: vec![subject],
        occurrence: 0,
    }
}

fn unit(subject: u64) -> Unit {
    Unit {
        phase: 10,
        subphase: 1,
        follow_up: false,
        priority: vec![],
        host_rank: None,
        key: key(subject),
    }
}

fn cash(account: u64) -> Thing {
    Thing::Balance {
        account: AccountId(account),
        resource: ResourceId(1),
    }
}

fn time(person: u64) -> Thing {
    Thing::PersonTime {
        person: PersonId(person),
    }
}

fn bundle(claims: &[(Thing, u64)]) -> Bundle {
    Bundle {
        claims: claims
            .iter()
            .cloned()
            .map(|(thing, amount)| Claim { thing, amount })
            .collect(),
        pools: vec![],
        requires: vec![],
    }
}

fn alt(claims: &[(Thing, u64)]) -> Alternative {
    Alternative {
        bundle: bundle(claims),
        floored: vec![],
        forbids: vec![],
    }
}

fn proposal(subject: u64, alternatives: Vec<Alternative>) -> Entry {
    Entry {
        unit: unit(subject),
        body: Body::Proposal(alternatives),
    }
}

fn free(things: &[(Thing, u64)]) -> BTreeMap<Thing, u64> {
    things.iter().cloned().collect()
}

/// Resolved in the order of the subjects, with no floors, nobody unable and
/// no limit in the way.
fn run(start: &BTreeMap<Thing, u64>, entries: &[Entry]) -> Resolution {
    resolve(
        Mode::StableIdOrder,
        SEED,
        TICK,
        start,
        &BTreeMap::new(),
        &BTreeSet::new(),
        Limits::default(),
        entries,
    )
    .unwrap()
}

fn admitted(outcome: &Outcome) -> Option<usize> {
    match outcome {
        Outcome::Admitted { alternative, .. } => Some(*alternative),
        _ => None,
    }
}

#[test]
fn each_unit_gets_its_first_alternative_that_fits_what_earlier_units_left() {
    // Ten of account 1; units 1, 2 and 3 each prefer six of it, and fall
    // back on account 2.
    let start = free(&[(cash(1), 10), (cash(2), 6)]);
    let wants = || vec![alt(&[(cash(1), 6)]), alt(&[(cash(2), 6)])];
    let entries = [
        proposal(3, wants()),
        proposal(1, wants()),
        proposal(2, wants()),
    ];
    let resolution = run(&start, &entries);
    // The order of the tick, as indices of the input.
    assert_eq!(resolution.order, vec![1, 2, 0]);
    assert_eq!(admitted(&resolution.outcomes[1]), Some(0), "unit 1: first");
    assert_eq!(admitted(&resolution.outcomes[2]), Some(1), "unit 2: second");
    assert_eq!(admitted(&resolution.outcomes[0]), None, "unit 3: nothing");
    assert_eq!(resolution.free, free(&[(cash(1), 4), (cash(2), 0)]));

    // Why each alternative was passed over is kept, with who took the thing.
    let Outcome::Admitted { skipped, .. } = &resolution.outcomes[2] else {
        panic!()
    };
    assert_eq!(
        skipped,
        &vec![(
            0,
            Reason::Contended {
                thing: cash(1),
                by: vec![key(1)]
            }
        )]
    );
    let Outcome::NotAdmitted { skipped } = &resolution.outcomes[0] else {
        panic!()
    };
    assert_eq!(
        skipped,
        &vec![
            (
                0,
                Reason::Contended {
                    thing: cash(1),
                    by: vec![key(1)]
                }
            ),
            (
                1,
                Reason::Contended {
                    thing: cash(2),
                    by: vec![key(2)]
                }
            ),
        ]
    );
}

#[test]
fn a_later_unit_cannot_change_what_an_earlier_one_received() {
    let start = free(&[(cash(1), 10), (cash(2), 6)]);
    let wants = || vec![alt(&[(cash(1), 6)]), alt(&[(cash(2), 6)])];
    let two = [proposal(1, wants()), proposal(2, wants())];
    let three = [
        proposal(1, wants()),
        proposal(2, wants()),
        proposal(3, vec![alt(&[(cash(1), 4)])]),
    ];
    let before = run(&start, &two);
    let after = run(&start, &three);
    assert_eq!(before.outcomes[..], after.outcomes[..2]);
    assert_eq!(admitted(&after.outcomes[2]), Some(0));
}

#[test]
fn the_order_in_which_proposals_were_computed_does_not_enter() {
    let start = free(&[(cash(1), 10), (cash(2), 6), (time(9), 1)]);
    let entries: Vec<Entry> = (1..=6)
        .map(|n| {
            proposal(
                n,
                vec![
                    alt(&[(cash(1), 3), (time(9), 1)]),
                    alt(&[(cash(1), 3)]),
                    alt(&[(cash(2), 3)]),
                ],
            )
        })
        .collect();
    let by_key = |entries: &[Entry], resolution: &Resolution| -> BTreeMap<UnitKey, Outcome> {
        entries
            .iter()
            .zip(&resolution.outcomes)
            .map(|(entry, outcome)| (entry.unit.key.clone(), outcome.clone()))
            .collect()
    };
    let expected = by_key(&entries, &run(&start, &entries));
    let mut reversed = entries.clone();
    reversed.reverse();
    assert_eq!(by_key(&reversed, &run(&start, &reversed)), expected);
    let mut rotated = entries.clone();
    rotated.rotate_left(2);
    assert_eq!(by_key(&rotated, &run(&start, &rotated)), expected);
    // The draw too depends on the keys alone.
    let drawn = |entries: &[Entry]| {
        let resolution = resolve(
            Mode::SeededPriority,
            SEED,
            TICK,
            &start,
            &BTreeMap::new(),
            &BTreeSet::new(),
            Limits::default(),
            entries,
        )
        .unwrap();
        by_key(entries, &resolution)
    };
    assert_eq!(drawn(&entries), drawn(&reversed));
}

#[test]
fn a_bundle_is_admitted_whole_or_not_at_all() {
    // Unit 1 needs cash and a person's time; the time was never there. The
    // cash it also asked for stays for unit 2.
    let start = free(&[(cash(1), 5), (time(9), 0)]);
    let entries = [
        proposal(1, vec![alt(&[(cash(1), 5), (time(9), 1)])]),
        proposal(2, vec![alt(&[(cash(1), 5)])]),
    ];
    let resolution = run(&start, &entries);
    assert_eq!(
        resolution.outcomes[0],
        Outcome::NotAdmitted {
            skipped: vec![(0, Reason::ShortFromStart { thing: time(9) })]
        }
    );
    assert_eq!(admitted(&resolution.outcomes[1]), Some(0));
    assert_eq!(resolution.free[&cash(1)], 0);
}

#[test]
fn short_from_the_start_is_not_contention() {
    // Four are there; unit 1 takes one, unit 2 asks for five. Nobody could
    // have given unit 2 its five.
    let start = free(&[(cash(1), 4)]);
    let entries = [
        proposal(1, vec![alt(&[(cash(1), 1)])]),
        proposal(2, vec![alt(&[(cash(1), 5)])]),
        proposal(3, vec![alt(&[(cash(7), 1)])]),
    ];
    let resolution = run(&start, &entries);
    assert_eq!(
        resolution.outcomes[1],
        Outcome::NotAdmitted {
            skipped: vec![(0, Reason::ShortFromStart { thing: cash(1) })]
        }
    );
    // A thing nobody listed is a thing with nothing free.
    assert_eq!(
        resolution.outcomes[2],
        Outcome::NotAdmitted {
            skipped: vec![(0, Reason::ShortFromStart { thing: cash(7) })]
        }
    );
}

#[test]
fn a_pool_takes_the_first_free_candidates_in_their_order() {
    let start = free(&[(time(21), 1), (time(22), 1)]);
    let customer = |subject| {
        proposal(
            subject,
            vec![Alternative {
                bundle: Bundle {
                    claims: vec![],
                    pools: vec![Pool {
                        candidates: vec![time(21), time(22)],
                        count: 1,
                    }],
                    requires: vec![],
                },
                floored: vec![],
                forbids: vec![],
            }],
        )
    };
    let entries = [customer(1), customer(2), customer(3)];
    let resolution = run(&start, &entries);
    assert_eq!(
        resolution.outcomes[0],
        Outcome::Admitted {
            alternative: 0,
            pools: vec![vec![time(21)]],
            skipped: vec![]
        }
    );
    assert_eq!(
        resolution.outcomes[1],
        Outcome::Admitted {
            alternative: 0,
            pools: vec![vec![time(22)]],
            skipped: vec![]
        }
    );
    assert_eq!(
        resolution.outcomes[2],
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::PoolContended {
                    pool: 0,
                    by: vec![key(1), key(2)],
                    unable: vec![]
                }
            )]
        }
    );
    // A pool that never had enough.
    let resolution = run(&free(&[(time(21), 1)]), &{
        let mut entry = customer(1);
        let Body::Proposal(alternatives) = &mut entry.body else {
            panic!()
        };
        alternatives[0].bundle.pools[0].count = 2;
        [entry]
    });
    assert_eq!(
        resolution.outcomes[0],
        Outcome::NotAdmitted {
            skipped: vec![(0, Reason::PoolShortFromStart { pool: 0 })]
        }
    );
}

#[test]
fn only_an_admitted_proposal_makes_another_requirement_false() {
    let requires = |subject: u64, person: u64| {
        let mut alternative = alt(&[]);
        alternative.bundle.requires = vec![PersonId(person)];
        proposal(subject, vec![alternative])
    };
    let detains = |subject: u64, person: u64, cost: u64| {
        let mut alternative = alt(&[(cash(1), cost)]);
        alternative.forbids = vec![PersonId(person)];
        proposal(subject, vec![alternative])
    };
    let start = free(&[(cash(1), 1)]);
    // Unit 1 detains person 5 and is admitted; unit 2 would detain person 6
    // and is not (no cash left). Units 3 and 4 need them.
    let entries = [
        detains(1, 5, 1),
        detains(2, 6, 1),
        requires(3, 5),
        requires(4, 6),
    ];
    let resolution = run(&start, &entries);
    assert_eq!(admitted(&resolution.outcomes[0]), Some(0));
    assert_eq!(admitted(&resolution.outcomes[1]), None);
    assert_eq!(
        resolution.outcomes[2],
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::RequirementFalse {
                    person: PersonId(5),
                    by: Some(key(1))
                }
            )]
        }
    );
    assert_eq!(
        admitted(&resolution.outcomes[3]),
        Some(0),
        "a loser forbids nobody"
    );

    // Somebody unable from the start is named without an admission.
    let resolution = resolve(
        Mode::StableIdOrder,
        SEED,
        TICK,
        &start,
        &BTreeMap::new(),
        &BTreeSet::from([PersonId(5)]),
        Limits::default(),
        &[requires(3, 5)],
    )
    .unwrap();
    assert_eq!(
        resolution.outcomes[0],
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::RequirementFalse {
                    person: PersonId(5),
                    by: None
                }
            )]
        }
    );

    // Two that would each stop the other: the earlier in the order happens.
    let attack = |subject: u64, actor: u64, victim: u64| {
        let mut alternative = alt(&[]);
        alternative.bundle.requires = vec![PersonId(actor)];
        alternative.forbids = vec![PersonId(victim)];
        proposal(subject, vec![alternative])
    };
    let resolution = run(&start, &[attack(2, 6, 5), attack(1, 5, 6)]);
    assert_eq!(admitted(&resolution.outcomes[1]), Some(0));
    assert_eq!(admitted(&resolution.outcomes[0]), None);
}

#[test]
fn a_floor_holds_across_all_the_debits_it_applies_to() {
    // Ten in the account, a floor of five. Two lenders may each take down
    // to the floor: five between them, not each. A debit the floor does not
    // apply to is not limited by it.
    let start = free(&[(cash(1), 10)]);
    let floors = free(&[(cash(1), 5)]);
    let lender = |subject: u64, amount: u64| {
        let mut alternative = alt(&[(cash(1), amount)]);
        alternative.floored = vec![cash(1)];
        proposal(subject, vec![alternative])
    };
    let entries = [
        lender(1, 3),
        lender(2, 3),
        lender(3, 2),
        proposal(4, vec![alt(&[(cash(1), 5)])]),
        lender(5, 6),
    ];
    let resolution = resolve(
        Mode::StableIdOrder,
        SEED,
        TICK,
        &start,
        &floors,
        &BTreeSet::new(),
        Limits::default(),
        &entries,
    )
    .unwrap();
    assert_eq!(admitted(&resolution.outcomes[0]), Some(0));
    assert_eq!(
        resolution.outcomes[1],
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::Contended {
                    thing: cash(1),
                    by: vec![key(1)]
                }
            )]
        }
    );
    assert_eq!(admitted(&resolution.outcomes[2]), Some(0));
    assert_eq!(admitted(&resolution.outcomes[3]), Some(0), "not floored");
    assert_eq!(
        resolution.outcomes[4],
        Outcome::NotAdmitted {
            skipped: vec![(0, Reason::ShortFromStart { thing: cash(1) })]
        },
        "six above a floor of five was never there"
    );
    assert_eq!(resolution.free[&cash(1)], 0);
}

fn group(subject: u64, lot: u64, members: Vec<GroupMember>) -> Entry {
    Entry {
        unit: unit(subject),
        body: Body::Group(Group {
            thing: cash(1),
            lot,
            members,
        }),
    }
}

fn member(subject: u64, demand_lots: u64) -> GroupMember {
    GroupMember {
        key: key(subject),
        demand_lots,
        private: Bundle::default(),
    }
}

/// Resolved in the default mode, the host ranking the units by their
/// subject.
fn shares(start: &BTreeMap<Thing, u64>, entries: &[Entry]) -> Resolution {
    let ranked: Vec<Entry> = entries
        .iter()
        .cloned()
        .map(|mut entry| {
            entry.unit.host_rank = Some(entry.unit.key.subjects[0]);
            entry
        })
        .collect();
    let entries = &ranked[..];
    resolve(
        Mode::ByKindOfResource,
        SEED,
        TICK,
        start,
        &BTreeMap::new(),
        &BTreeSet::new(),
        Limits::default(),
        entries,
    )
    .unwrap()
}

#[test]
fn a_share_group_divides_by_what_each_is_owed() {
    // Debts of 100 and 10 and ten to give: 9 and 1.
    let resolution = shares(
        &free(&[(cash(1), 10)]),
        &[group(1, 1, vec![member(100, 100), member(101, 10)])],
    );
    assert_eq!(
        resolution.outcomes[0],
        Outcome::Group {
            members: vec![(key(100), Ok(9)), (key(101), Ok(1))]
        }
    );
    assert_eq!(resolution.free[&cash(1)], 0);

    // Lots of five: twelve free are two lots; what is left stays free.
    let resolution = shares(
        &free(&[(cash(1), 12)]),
        &[group(1, 5, vec![member(100, 3), member(101, 3)])],
    );
    assert_eq!(
        resolution.outcomes[0],
        Outcome::Group {
            members: vec![(key(100), Ok(1)), (key(101), Ok(1))]
        }
    );
    assert_eq!(resolution.free[&cash(1)], 2);

    // More than is asked is never given.
    let resolution = shares(
        &free(&[(cash(1), 50)]),
        &[group(1, 1, vec![member(100, 4), member(101, 6)])],
    );
    assert_eq!(
        resolution.outcomes[0],
        Outcome::Group {
            members: vec![(key(100), Ok(4)), (key(101), Ok(6))]
        }
    );
    assert_eq!(resolution.free[&cash(1)], 40);
}

#[test]
fn a_member_left_out_or_given_nothing_says_why() {
    // Member 101 needs person 5, made unable by unit 1 before the group.
    // Member 102 needs a private thing that is not there. Of the two left,
    // one lot goes to the larger debt and the other gets a zero share.
    let mut needs_person = member(101, 50);
    needs_person.private.requires = vec![PersonId(5)];
    let mut needs_thing = member(102, 50);
    needs_thing.private = bundle(&[(time(9), 1)]);
    let mut detains = alt(&[]);
    detains.forbids = vec![PersonId(5)];
    let entries = [
        proposal(1, vec![detains]),
        group(
            2,
            1,
            vec![member(100, 9), needs_person, needs_thing, member(103, 1)],
        ),
        proposal(3, vec![alt(&[(cash(1), 1)])]),
    ];
    let resolution = shares(&free(&[(cash(1), 1), (time(9), 0)]), &entries);
    assert_eq!(
        resolution.outcomes[1],
        Outcome::Group {
            members: vec![
                (key(100), Ok(1)),
                (
                    key(101),
                    Err(Reason::RequirementFalse {
                        person: PersonId(5),
                        by: Some(key(1))
                    })
                ),
                (key(102), Err(Reason::ShortFromStart { thing: time(9) })),
                (key(103), Err(Reason::ZeroShare)),
            ]
        }
    );
    // What the group took is contention for a later unit, by the unit of the
    // group: the key in the order of the tick, not a member's.
    assert_eq!(
        resolution.outcomes[2],
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::Contended {
                    thing: cash(1),
                    by: vec![key(2)]
                }
            )]
        }
    );
}

#[test]
fn what_cannot_be_resolved_is_refused_whole() {
    let start = free(&[(cash(1), 10)]);
    let call = |mode, limits, entries: &[Entry]| {
        resolve(
            mode,
            SEED,
            TICK,
            &start,
            &BTreeMap::new(),
            &BTreeSet::new(),
            limits,
            entries,
        )
    };
    // A group where the mode forms none.
    assert_eq!(
        call(
            Mode::SeededPriority,
            Limits::default(),
            &[group(1, 1, vec![member(100, 1)])]
        ),
        Err(ArbitrationError::GroupNotAllowed {
            mode: Mode::SeededPriority
        })
    );
    // A lot of nothing.
    assert_eq!(
        call(
            Mode::ByKindOfResource,
            Limits::default(),
            &[group(1, 0, vec![member(100, 1)])]
        ),
        Err(ArbitrationError::Inconsistent)
    );
    // Two units with one key; a member with the key of a unit.
    assert_eq!(
        call(
            Mode::StableIdOrder,
            Limits::default(),
            &[proposal(1, vec![]), proposal(1, vec![])]
        ),
        Err(ArbitrationError::DuplicateKey)
    );
    assert_eq!(
        call(
            Mode::ByKindOfResource,
            Limits::default(),
            &[proposal(100, vec![]), group(1, 1, vec![member(100, 1)])]
        ),
        Err(ArbitrationError::DuplicateKey)
    );
    // The host's limits refuse the tick; nothing is cut short. A group
    // counts as its members.
    let three = [
        proposal(1, vec![alt(&[]), alt(&[])]),
        group(2, 1, vec![member(100, 1), member(101, 1)]),
    ];
    assert_eq!(
        call(
            Mode::ByKindOfResource,
            Limits {
                proposals: 2,
                alternatives: 100
            },
            &three
        ),
        Err(ArbitrationError::OverLimit {
            proposals: 3,
            alternatives: 4
        })
    );
    assert_eq!(
        call(
            Mode::ByKindOfResource,
            Limits {
                proposals: 3,
                alternatives: 3
            },
            &three
        ),
        Err(ArbitrationError::OverLimit {
            proposals: 3,
            alternatives: 4
        })
    );
    assert!(
        call(
            Mode::ByKindOfResource,
            Limits {
                proposals: 3,
                alternatives: 4
            },
            &three
        )
        .is_ok()
    );
}

#[test]
fn it_ends_after_one_visit_of_each_alternative() {
    // Many units with many alternatives that never fit: every one is visited
    // once and reported once.
    let start = free(&[(cash(1), 1)]);
    let entries: Vec<Entry> = (1..=200)
        .map(|n| proposal(n, (0..5).map(|_| alt(&[(cash(1), 2)])).collect()))
        .collect();
    let resolution = run(&start, &entries);
    for outcome in &resolution.outcomes {
        let Outcome::NotAdmitted { skipped } = outcome else {
            panic!()
        };
        assert_eq!(
            skipped.iter().map(|(index, _)| *index).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4]
        );
    }
}

// ---- F1: the arithmetic of the resolver is checked ----

fn resolve_with_floor(
    start: &BTreeMap<Thing, u64>,
    floor: u64,
    entries: &[Entry],
) -> Result<Resolution, ArbitrationError> {
    resolve(
        Mode::StableIdOrder,
        SEED,
        TICK,
        start,
        &free(&[(cash(1), floor)]),
        &BTreeSet::new(),
        Limits::default(),
        entries,
    )
}

fn floored(claims: &[(Thing, u64)]) -> Alternative {
    let mut alternative = alt(claims);
    alternative.floored = vec![cash(1)];
    alternative
}

#[test]
fn a_claim_with_its_floor_that_overflows_is_refused_not_spent() {
    let start = free(&[(cash(1), u64::MAX)]);
    let entries = [proposal(1, vec![floored(&[(cash(1), u64::MAX)])])];
    assert_eq!(
        resolve_with_floor(&start, 1, &entries),
        Err(ArbitrationError::Overflow)
    );
}

#[test]
fn two_claims_on_one_thing_that_overflow_are_refused_not_undercharged() {
    let start = free(&[(cash(1), u64::MAX)]);
    let entries = [proposal(1, vec![alt(&[(cash(1), u64::MAX), (cash(1), 1)])])];
    assert_eq!(
        resolve_with_floor(&start, 0, &entries),
        Err(ArbitrationError::Overflow)
    );
}

#[test]
fn exact_equality_at_the_top_of_the_range_is_admitted_and_charged_whole() {
    let start = free(&[(cash(1), u64::MAX)]);
    // All of it, no floor.
    let resolution =
        resolve_with_floor(&start, 0, &[proposal(1, vec![alt(&[(cash(1), u64::MAX)])])]).unwrap();
    assert_eq!(admitted(&resolution.outcomes[0]), Some(0));
    assert_eq!(resolution.free[&cash(1)], 0);
    // All but the floor.
    let resolution = resolve_with_floor(
        &start,
        1,
        &[proposal(1, vec![floored(&[(cash(1), u64::MAX - 1)])])],
    )
    .unwrap();
    assert_eq!(admitted(&resolution.outcomes[0]), Some(0));
    assert_eq!(resolution.free[&cash(1)], 1);
    // Two claims that sum to exactly all of it.
    let resolution = resolve_with_floor(
        &start,
        0,
        &[proposal(
            1,
            vec![alt(&[(cash(1), u64::MAX - 1), (cash(1), 1)])],
        )],
    )
    .unwrap();
    assert_eq!(admitted(&resolution.outcomes[0]), Some(0));
    assert_eq!(resolution.free[&cash(1)], 0);
    // One more than there is: refused as short, not as an overflow.
    let resolution = resolve_with_floor(
        &free(&[(cash(1), u64::MAX - 1)]),
        1,
        &[proposal(1, vec![floored(&[(cash(1), u64::MAX - 1)])])],
    )
    .unwrap();
    assert_eq!(
        resolution.outcomes[0],
        Outcome::NotAdmitted {
            skipped: vec![(0, Reason::ShortFromStart { thing: cash(1) })]
        }
    );
}

// ---- F4: contention is never invented ----

#[test]
fn a_bundle_short_from_the_start_is_never_contended() {
    // A has one, B has none. Unit 1 takes A; unit 2 needs one of each. The
    // bundle never fitted: B was short from the start, whatever unit 1 did.
    let start = free(&[(cash(1), 1), (cash(2), 0)]);
    let entries = [
        proposal(1, vec![alt(&[(cash(1), 1)])]),
        proposal(2, vec![alt(&[(cash(1), 1), (cash(2), 1)])]),
    ];
    let resolution = run(&start, &entries);
    assert_eq!(
        resolution.outcomes[1],
        Outcome::NotAdmitted {
            skipped: vec![(0, Reason::ShortFromStart { thing: cash(2) })]
        }
    );
}

#[test]
fn a_requirement_made_false_does_not_hide_a_shortage_from_the_start() {
    let mut detains = alt(&[]);
    detains.forbids = vec![PersonId(5)];
    let mut needs = alt(&[(cash(1), 9)]);
    needs.bundle.requires = vec![PersonId(5)];
    let entries = [proposal(1, vec![detains]), proposal(2, vec![needs])];
    let resolution = run(&free(&[(cash(1), 1)]), &entries);
    assert_eq!(
        resolution.outcomes[1],
        Outcome::NotAdmitted {
            skipped: vec![(0, Reason::ShortFromStart { thing: cash(1) })]
        }
    );
}

fn pools_alt(pools: Vec<Pool>) -> Alternative {
    Alternative {
        bundle: Bundle {
            claims: vec![],
            pools,
            requires: vec![],
        },
        floored: vec![],
        forbids: vec![],
    }
}

fn pool(candidates: Vec<Thing>, count: u32) -> Pool {
    Pool { candidates, count }
}

#[test]
fn a_pool_counts_what_the_bundle_itself_uses_before_it_is_contended() {
    // A direct claim on the only person, then a pool needing that same
    // person: the bundle never fitted, and nobody took anything.
    let mut alternative = pools_alt(vec![pool(vec![time(5)], 1)]);
    alternative.bundle.claims = vec![Claim {
        thing: time(5),
        amount: 1,
    }];
    let resolution = run(&free(&[(time(5), 1)]), &[proposal(1, vec![alternative])]);
    assert_eq!(
        resolution.outcomes[0],
        Outcome::NotAdmitted {
            skipped: vec![(0, Reason::PoolShortFromStart { pool: 0 })]
        }
    );
    // Two pools of one bundle that need the same single candidate.
    let alternative = pools_alt(vec![pool(vec![time(5)], 1), pool(vec![time(5)], 1)]);
    let resolution = run(&free(&[(time(5), 1)]), &[proposal(1, vec![alternative])]);
    assert_eq!(
        resolution.outcomes[0],
        Outcome::NotAdmitted {
            skipped: vec![(0, Reason::PoolShortFromStart { pool: 1 })]
        }
    );
}

#[test]
fn pool_contention_names_only_who_took_what_was_there() {
    // Two of three candidates are needed. Unit 1 takes one cash of five
    // (still available afterwards) and unit 2 takes the person.
    let start = free(&[(cash(1), 5), (time(2), 1), (time(3), 1)]);
    let entries = [
        proposal(1, vec![alt(&[(cash(1), 1)])]),
        proposal(2, vec![alt(&[(time(2), 1)])]),
        proposal(
            3,
            vec![pools_alt(vec![pool(vec![time(2), time(3), time(4)], 2)])],
        ),
    ];
    let resolution = run(&start, &entries);
    assert_eq!(
        resolution.outcomes[2],
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::PoolContended {
                    pool: 0,
                    by: vec![key(2)],
                    unable: vec![]
                }
            )]
        }
    );
    // A candidate still free is not blamed: cash(1) is a candidate with
    // four left after unit 1.
    let entries = [
        proposal(1, vec![alt(&[(cash(1), 1)])]),
        proposal(2, vec![alt(&[(time(2), 1)])]),
        proposal(
            3,
            vec![pools_alt(vec![pool(vec![cash(1), time(2), time(3)], 3)])],
        ),
    ];
    let resolution = run(&start, &entries);
    assert_eq!(
        resolution.outcomes[2],
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::PoolContended {
                    pool: 0,
                    by: vec![key(2)],
                    unable: vec![]
                }
            )]
        }
    );
}

#[test]
fn pool_contention_does_not_name_who_forbade_a_candidate_that_was_never_there() {
    // Candidates 1 and 2 are there, 3 never was. Unit 1 forbids person 3,
    // who was not there anyway; unit 2 forbids person 2, who was.
    let forbids = |subject: u64, person: u64| {
        let mut alternative = alt(&[]);
        alternative.forbids = vec![PersonId(person)];
        proposal(subject, vec![alternative])
    };
    let start = free(&[(time(1), 1), (time(2), 1), (time(3), 0)]);
    let entries = [
        forbids(1, 3),
        forbids(2, 2),
        proposal(
            3,
            vec![pools_alt(vec![pool(vec![time(1), time(2), time(3)], 2)])],
        ),
    ];
    let resolution = run(&start, &entries);
    assert_eq!(
        resolution.outcomes[2],
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::PoolUnable {
                    pool: 0,
                    unable: vec![(PersonId(2), key(2))]
                }
            )]
        }
    );
}

/// Unit 3 asks for the pools given; units 1 and 2 are `first` and `second`.
fn third_asks(
    start: &BTreeMap<Thing, u64>,
    first: Entry,
    second: Entry,
    pools: Vec<Pool>,
) -> Outcome {
    let entries = [first, second, proposal(3, vec![pools_alt(pools)])];
    run(start, &entries).outcomes[2].clone()
}

fn forbidding(subject: u64, person: u64) -> Entry {
    let mut alternative = alt(&[]);
    alternative.forbids = vec![PersonId(person)];
    proposal(subject, vec![alternative])
}

fn taking(subject: u64, thing: Thing) -> Entry {
    proposal(subject, vec![alt(&[(thing, 1)])])
}

#[test]
fn a_pool_blames_only_who_took_the_candidates_of_the_pool_that_failed() {
    // Unit 1 takes person 2, unit 2 takes person 3. The first pool still
    // has person 1; the second lost its only candidate to unit 2 alone.
    let start = free(&[(time(1), 1), (time(2), 1), (time(3), 1)]);
    assert_eq!(
        third_asks(
            &start,
            taking(1, time(2)),
            taking(2, time(3)),
            vec![pool(vec![time(1), time(2)], 1), pool(vec![time(3)], 1)],
        ),
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::PoolContended {
                    pool: 1,
                    by: vec![key(2)],
                    unable: vec![]
                }
            )]
        }
    );
}

#[test]
fn a_candidate_taken_is_not_blamed_on_who_forbade_the_person_afterwards() {
    let start = free(&[(time(2), 1)]);
    assert_eq!(
        third_asks(
            &start,
            taking(1, time(2)),
            forbidding(2, 2),
            vec![pool(vec![time(2)], 1)],
        ),
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::PoolContended {
                    pool: 0,
                    by: vec![key(1)],
                    unable: vec![]
                }
            )]
        }
    );
}

#[test]
fn a_pool_that_lost_to_a_taker_and_to_a_ban_says_both_apart() {
    let start = free(&[(time(1), 1), (time(2), 1)]);
    assert_eq!(
        third_asks(
            &start,
            taking(1, time(1)),
            forbidding(2, 2),
            vec![pool(vec![time(1), time(2)], 1)],
        ),
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::PoolContended {
                    pool: 0,
                    by: vec![key(1)],
                    unable: vec![(PersonId(2), key(2))]
                }
            )]
        }
    );
}

#[test]
fn a_pool_whose_candidate_went_to_an_earlier_pool_names_what_that_pool_lost() {
    // Unit 1 takes person 1. The first pool then takes person 2, the only
    // candidate of the second, which lost nothing itself.
    let start = free(&[(time(1), 1), (time(2), 1), (cash(1), 1)]);
    assert_eq!(
        third_asks(
            &start,
            taking(1, time(1)),
            taking(2, cash(1)),
            vec![pool(vec![time(1), time(2)], 1), pool(vec![time(2)], 1)],
        ),
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::PoolContended {
                    pool: 1,
                    by: vec![key(1)],
                    unable: vec![]
                }
            )]
        }
    );
}

#[test]
fn a_pool_that_repeats_a_candidate_is_refused() {
    let alternative = pools_alt(vec![pool(vec![time(1), time(1)], 2)]);
    let result = resolve(
        Mode::StableIdOrder,
        SEED,
        TICK,
        &free(&[(time(1), 2)]),
        &BTreeMap::new(),
        &BTreeSet::new(),
        Limits::default(),
        &[proposal(1, vec![alternative])],
    );
    assert_eq!(result, Err(ArbitrationError::RepeatedPoolCandidate));
}

// ---- F5: groups ----

fn run_groups(
    start: &BTreeMap<Thing, u64>,
    entries: &[Entry],
) -> Result<Resolution, ArbitrationError> {
    let ranked: Vec<Entry> = entries
        .iter()
        .cloned()
        .map(|mut entry| {
            entry.unit.host_rank = Some(entry.unit.key.subjects[0]);
            entry
        })
        .collect();
    resolve(
        Mode::ByKindOfResource,
        SEED,
        TICK,
        start,
        &BTreeMap::new(),
        &BTreeSet::new(),
        Limits::default(),
        &ranked,
    )
}

#[test]
fn a_group_is_charged_once_under_the_key_of_its_unit() {
    // Ten free, split 9 and 1. A later unit finds nothing and is told that
    // the group unit took it, once.
    let entries = [
        group(1, 1, vec![member(100, 100), member(101, 10)]),
        proposal(2, vec![alt(&[(cash(1), 1)])]),
    ];
    let resolution = run_groups(&free(&[(cash(1), 10)]), &entries).unwrap();
    assert_eq!(
        resolution.outcomes[1],
        Outcome::NotAdmitted {
            skipped: vec![(
                0,
                Reason::Contended {
                    thing: cash(1),
                    by: vec![key(1)]
                }
            )]
        }
    );
}

#[test]
fn only_members_with_a_positive_grant_are_charged_for_their_private_claims() {
    let mut big = member(100, 9);
    big.private = bundle(&[(time(9), 1)]);
    let mut small = member(101, 1);
    small.private = bundle(&[(time(8), 1)]);
    let resolution = run_groups(
        &free(&[(cash(1), 1), (time(9), 1), (time(8), 1)]),
        &[group(1, 1, vec![big, small])],
    )
    .unwrap();
    assert_eq!(
        resolution.outcomes[0],
        Outcome::Group {
            members: vec![(key(100), Ok(1)), (key(101), Err(Reason::ZeroShare))]
        }
    );
    assert_eq!(resolution.free[&time(9)], 0, "charged");
    assert_eq!(resolution.free[&time(8)], 1, "a zero share is not charged");
}

#[test]
fn a_group_with_a_private_claim_on_the_shared_thing_is_refused() {
    let mut greedy = member(100, 1);
    greedy.private = bundle(&[(cash(1), 1)]);
    assert_eq!(
        run_groups(&free(&[(cash(1), 5)]), &[group(1, 1, vec![greedy])]),
        Err(ArbitrationError::GroupPrivateClaimOnSharedThing)
    );
}

#[test]
fn a_group_with_private_pools_is_refused() {
    let mut pooled = member(100, 1);
    pooled.private = pools_alt(vec![pool(vec![time(1)], 1)]).bundle;
    assert_eq!(
        run_groups(
            &free(&[(cash(1), 5), (time(1), 1)]),
            &[group(1, 1, vec![pooled])]
        ),
        Err(ArbitrationError::GroupPrivatePools)
    );
}

#[test]
fn an_empty_group_is_refused() {
    assert_eq!(
        run_groups(&free(&[(cash(1), 5)]), &[group(1, 1, vec![])]),
        Err(ArbitrationError::EmptyGroup)
    );
}

#[test]
fn two_members_of_a_group_cannot_claim_one_private_thing() {
    // Each would fit alone; together they would take person 9 twice.
    let with = |subject: u64, claims: &[(Thing, u64)]| {
        let mut one = member(subject, 1);
        one.private = bundle(claims);
        one
    };
    for there in [1, 2] {
        assert_eq!(
            run_groups(
                &free(&[(cash(1), 2), (cash(2), there)]),
                &[group(
                    1,
                    1,
                    vec![with(100, &[(cash(2), 1)]), with(101, &[(cash(2), 1)])]
                )]
            ),
            Err(ArbitrationError::GroupPrivateOverlap),
            "{there} free"
        );
    }
    // One member may claim a thing of its own twice.
    let resolution = run_groups(
        &free(&[(cash(1), 2), (cash(2), 2)]),
        &[group(
            1,
            1,
            vec![with(100, &[(cash(2), 1), (cash(2), 1)]), member(101, 1)],
        )],
    )
    .unwrap();
    assert_eq!(resolution.free[&cash(2)], 0);
}
