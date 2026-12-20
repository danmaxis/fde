//! Tests of the arbitration rules (contract K2 "The order of the tick",
//! "Shares"; K3).

use fde_core::arbitration::{
    ArbitrationError, Member, Mode, Unit, UnitKey, divide_shares, order_units, shares_enabled,
    unit_entity,
};

fn key(rule: u32, origin: u64, subjects: &[u64], occurrence: u64) -> UnitKey {
    UnitKey {
        rule,
        origin,
        subjects: subjects.to_vec(),
        occurrence,
    }
}

fn unit(phase: u16, subphase: u16, k: UnitKey) -> Unit {
    Unit {
        phase,
        subphase,
        follow_up: false,
        priority: vec![],
        host_rank: None,
        key: k,
    }
}

fn keys_in_order(mode: Mode, seed: u64, tick: u64, units: &[Unit]) -> Vec<UnitKey> {
    order_units(mode, seed, tick, units)
        .unwrap()
        .into_iter()
        .map(|i| units[i].key.clone())
        .collect()
}

/// splitmix64, for generating test inputs only.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i as u64 + 1) as usize;
            v.swap(i, j);
        }
    }
}

// ---- the five parts ----

#[test]
fn part1_phase_then_subphase_decides_and_overrides_all_later_parts() {
    let mut a = unit(2, 5, key(9, 9, &[9], 9));
    let mut b = unit(1, 9, key(1, 1, &[1], 1));
    let mut c = unit(1, 3, key(5, 5, &[5], 5));
    // Later parts that would reverse it: follow-up, priority, rank.
    a.priority = vec![-100];
    b.follow_up = false;
    c.priority = vec![100];
    let units = [a, b, c];
    let order = order_units(Mode::SeededPriority, 7, 1, &units).unwrap();
    assert_eq!(order, vec![2, 1, 0]);
    for mode in [Mode::StableIdOrder, Mode::ProRata, Mode::ByKindOfResource] {
        assert_eq!(order_units(mode, 7, 1, &units).unwrap(), vec![2, 1, 0]);
    }
}

#[test]
fn part2_follow_up_before_regular_and_overrides_priority_and_key() {
    let mut f = unit(1, 1, key(9, 9, &[9], 9));
    f.follow_up = true;
    f.priority = vec![50];
    let mut r = unit(1, 1, key(1, 1, &[1], 1));
    r.priority = vec![-50];
    let units = [r, f];
    assert_eq!(
        order_units(Mode::StableIdOrder, 1, 1, &units).unwrap(),
        vec![1, 0]
    );
    assert_eq!(
        order_units(Mode::SeededPriority, 1, 1, &units).unwrap(),
        vec![1, 0]
    );
}

#[test]
fn part2_does_not_override_phase() {
    let mut f = unit(2, 1, key(1, 1, &[1], 1));
    f.follow_up = true;
    let r = unit(1, 1, key(9, 9, &[9], 9));
    let units = [f, r];
    assert_eq!(
        order_units(Mode::StableIdOrder, 1, 1, &units).unwrap(),
        vec![1, 0]
    );
}

#[test]
fn part3_priority_lexicographic_lower_first_overrides_rank_draw_key() {
    let mut a = unit(6, 1, key(1, 1, &[1], 1));
    a.priority = vec![2, 0];
    let mut b = unit(6, 1, key(2, 2, &[2], 2));
    b.priority = vec![1, 99];
    let mut c = unit(6, 1, key(3, 3, &[3], 3));
    c.priority = vec![1, 5];
    let mut d = unit(6, 1, key(4, 4, &[4], 4));
    d.priority = vec![-3];
    let units = [a, b, c, d];
    for mode in [
        Mode::StableIdOrder,
        Mode::SeededPriority,
        Mode::ProRata,
        Mode::ByKindOfResource,
    ] {
        assert_eq!(
            order_units(mode, 3, 3, &units).unwrap(),
            vec![3, 2, 1, 0],
            "{mode:?}"
        );
    }
    // Host ranks reversed do not override priority.
    let mut h = units.clone();
    for (i, u) in h.iter_mut().enumerate() {
        u.host_rank = Some(10 - i as u64);
    }
    assert_eq!(
        order_units(Mode::HostPriority, 3, 3, &h).unwrap(),
        vec![3, 2, 1, 0]
    );
}

#[test]
fn part3_empty_priority_sorts_before_non_empty() {
    let mut a = unit(1, 1, key(1, 1, &[1], 1));
    a.priority = vec![0];
    let b = unit(1, 1, key(2, 2, &[2], 2));
    assert_eq!(
        order_units(Mode::StableIdOrder, 0, 0, &[a, b]).unwrap(),
        vec![1, 0]
    );
}

#[test]
fn part4_stable_id_order_subjects_before_origin_without_draw() {
    // Same subjects tie-break by origin; subjects dominate origin.
    let a = unit(1, 1, key(1, 1, &[5], 1));
    let b = unit(1, 1, key(1, 9, &[2], 1));
    let c = unit(1, 1, key(1, 3, &[2], 1));
    let d = unit(1, 1, key(1, 0, &[2, 1], 1));
    let units = [a, b, c, d];
    // subjects: [2] < [2,1] < [5]; among [2]: origin 3 < 9.
    let order = order_units(Mode::StableIdOrder, 0, 0, &units).unwrap();
    assert_eq!(order, vec![2, 1, 3, 0]);
    // Independent of seed and tick.
    assert_eq!(
        order_units(Mode::StableIdOrder, 99, 77, &units).unwrap(),
        order
    );
}

#[test]
fn part4_seeded_draw_depends_on_seed_and_tick_and_ignores_key_order() {
    let units: Vec<Unit> = (0..8).map(|i| unit(1, 1, key(1, i, &[i], 0))).collect();
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..40 {
        seen.insert(order_units(Mode::SeededPriority, seed, 1, &units).unwrap());
    }
    assert!(seen.len() > 20, "draw looks constant: {}", seen.len());
    let a = order_units(Mode::SeededPriority, 5, 1, &units).unwrap();
    let b = order_units(Mode::SeededPriority, 5, 2, &units).unwrap();
    assert_ne!(a, b);
    // ProRata is the same draw.
    assert_eq!(a, order_units(Mode::ProRata, 5, 1, &units).unwrap());
}

#[test]
fn part4_host_rank_where_given_draw_elsewhere() {
    let mut a = unit(1, 1, key(1, 1, &[1], 0));
    let mut b = unit(1, 1, key(1, 2, &[2], 0));
    let mut c = unit(1, 1, key(1, 3, &[3], 0));
    a.host_rank = Some(30);
    b.host_rank = Some(10);
    c.host_rank = Some(20);
    let units = [a, b, c];
    for mode in [Mode::HostPriority, Mode::ByKindOfResource] {
        assert_eq!(order_units(mode, 1, 1, &units).unwrap(), vec![1, 2, 0]);
        assert_eq!(order_units(mode, 2, 9, &units).unwrap(), vec![1, 2, 0]);
    }
    // A phase with no ranks is drawn; a ranked one elsewhere stays ranked.
    let mut u2: Vec<Unit> = (0..6).map(|i| unit(2, 1, key(2, i, &[i], 0))).collect();
    u2.extend(units.iter().cloned());
    let o = order_units(Mode::HostPriority, 4, 4, &u2).unwrap();
    let ranked: Vec<usize> = o.iter().copied().filter(|i| *i >= 6).collect();
    assert_eq!(ranked, vec![7, 8, 6]);
    // The drawn part equals the SeededPriority draw of those units alone.
    let drawn_only: Vec<Unit> = u2[..6].to_vec();
    let expect = order_units(Mode::SeededPriority, 4, 4, &drawn_only).unwrap();
    let got: Vec<usize> = o.iter().copied().filter(|i| *i < 6).collect();
    assert_eq!(got, expect);
    // Phase 1 comes first: the ranked ones before phase 2.
    assert_eq!(&o[..3], &[7, 8, 6]);
}

#[test]
fn host_rank_errors() {
    let mk = |r: Option<u64>, i: u64| {
        let mut u = unit(1, 1, key(1, i, &[i], 0));
        u.host_rank = r;
        u
    };
    // Mixed.
    assert!(matches!(
        order_units(Mode::HostPriority, 0, 0, &[mk(Some(1), 1), mk(None, 2)]),
        Err(ArbitrationError::MixedHostRank {
            phase: 1,
            subphase: 1
        })
    ));
    assert!(matches!(
        order_units(Mode::ByKindOfResource, 0, 0, &[mk(Some(1), 1), mk(None, 2)]),
        Err(ArbitrationError::MixedHostRank { .. })
    ));
    // Repeated.
    assert!(matches!(
        order_units(Mode::HostPriority, 0, 0, &[mk(Some(4), 1), mk(Some(4), 2)]),
        Err(ArbitrationError::RepeatedHostRank { rank: 4, .. })
    ));
    // Rank under modes that use none.
    for mode in [Mode::SeededPriority, Mode::StableIdOrder, Mode::ProRata] {
        assert!(matches!(
            order_units(mode, 0, 0, &[mk(Some(1), 1), mk(Some(2), 2)]),
            Err(ArbitrationError::HostRankNotUsed { .. })
        ));
    }
    // The rule is per phase, across classes: a ranked follow-up and an
    // unranked regular unit of one phase are mixed.
    let mut f = mk(Some(1), 1);
    f.follow_up = true;
    assert!(matches!(
        order_units(Mode::HostPriority, 0, 0, &[f.clone(), mk(None, 2)]),
        Err(ArbitrationError::MixedHostRank { phase: 1, .. })
    ));
    // ... and so are two subphases of one phase.
    let mut other = mk(None, 2);
    other.subphase = 2;
    assert!(matches!(
        order_units(Mode::HostPriority, 0, 0, &[mk(Some(1), 1), other.clone()]),
        Err(ArbitrationError::MixedHostRank { phase: 1, .. })
    ));
    // The same rank in another class or subphase of one phase is a repeat.
    let mut f4 = mk(Some(4), 2);
    f4.follow_up = true;
    assert!(matches!(
        order_units(Mode::HostPriority, 0, 0, &[mk(Some(4), 1), f4]),
        Err(ArbitrationError::RepeatedHostRank {
            phase: 1,
            rank: 4,
            ..
        })
    ));
    let mut other4 = mk(Some(4), 2);
    other4.subphase = 2;
    assert!(matches!(
        order_units(Mode::HostPriority, 0, 0, &[mk(Some(4), 1), other4]),
        Err(ArbitrationError::RepeatedHostRank {
            phase: 1,
            rank: 4,
            ..
        })
    ));
    // Different phases are independent: a rank may repeat, and a phase may
    // be ranked while another is drawn.
    let mut p2 = mk(Some(4), 2);
    p2.phase = 2;
    assert!(order_units(Mode::HostPriority, 0, 0, &[mk(Some(4), 1), p2]).is_ok());
    let mut p3 = mk(None, 2);
    p3.phase = 3;
    assert!(order_units(Mode::HostPriority, 0, 0, &[mk(Some(4), 1), p3]).is_ok());
    // Ranks across the classes and subphases of one phase, all distinct and
    // complete, are accepted.
    let mut c = mk(Some(2), 2);
    c.follow_up = true;
    let mut d = mk(Some(3), 3);
    d.subphase = 2;
    assert_eq!(
        order_units(Mode::HostPriority, 0, 0, &[mk(Some(1), 1), c, d]).unwrap(),
        vec![1, 0, 2]
    );
}

#[test]
fn duplicate_keys_are_an_error_in_every_mode() {
    let a = unit(1, 1, key(1, 1, &[1], 0));
    let mut b = unit(2, 2, key(1, 1, &[1], 0));
    b.follow_up = true;
    for mode in [
        Mode::SeededPriority,
        Mode::StableIdOrder,
        Mode::HostPriority,
        Mode::ProRata,
        Mode::ByKindOfResource,
    ] {
        assert!(matches!(
            order_units(mode, 0, 0, &[a.clone(), b.clone()]),
            Err(ArbitrationError::DuplicateKey)
        ));
    }
}

#[test]
fn part5_key_decides_when_draw_ties() {
    // Distinct keys that share an entity number cannot be built honestly, so
    // test the key part through StableIdOrder: same subjects and origin fall
    // to rule, then occurrence.
    let a = unit(1, 1, key(2, 1, &[1], 0));
    let b = unit(1, 1, key(1, 1, &[1], 5));
    let c = unit(1, 1, key(1, 1, &[1], 2));
    let order = order_units(Mode::StableIdOrder, 0, 0, &[a, b, c]).unwrap();
    assert_eq!(order, vec![2, 1, 0]);
}

#[test]
fn empty_and_single() {
    assert_eq!(
        order_units(Mode::ByKindOfResource, 0, 0, &[]).unwrap(),
        Vec::<usize>::new()
    );
    assert_eq!(
        order_units(
            Mode::ByKindOfResource,
            0,
            0,
            &[unit(1, 1, key(1, 1, &[], 0))]
        )
        .unwrap(),
        vec![0]
    );
}

#[test]
fn shares_enabled_by_mode() {
    assert!(shares_enabled(Mode::ProRata));
    assert!(shares_enabled(Mode::ByKindOfResource));
    assert!(!shares_enabled(Mode::SeededPriority));
    assert!(!shares_enabled(Mode::StableIdOrder));
    assert!(!shares_enabled(Mode::HostPriority));
    assert_eq!(Mode::default(), Mode::ByKindOfResource);
}

#[test]
fn mode_serde_snake_case() {
    assert_eq!(
        serde_json::to_string(&Mode::ByKindOfResource).unwrap(),
        "\"by_kind_of_resource\""
    );
    assert_eq!(
        serde_json::to_string(&Mode::SeededPriority).unwrap(),
        "\"seeded_priority\""
    );
    assert_eq!(
        serde_json::from_str::<Mode>("\"pro_rata\"").unwrap(),
        Mode::ProRata
    );
    assert_eq!(
        serde_json::from_str::<Mode>("\"stable_id_order\"").unwrap(),
        Mode::StableIdOrder
    );
    assert_eq!(
        serde_json::from_str::<Mode>("\"host_priority\"").unwrap(),
        Mode::HostPriority
    );
}

// ---- input order independence ----

fn mixed_units(n: u64) -> Vec<Unit> {
    (0..n)
        .map(|i| {
            let mut u = unit(
                (i % 3) as u16 + 1,
                (i % 2) as u16,
                key((i % 4) as u32, i * 7 % 5, &[i % 6, i], i % 2),
            );
            u.follow_up = i % 5 == 0;
            if i % 4 == 0 {
                u.priority = vec![(i % 3) as i64];
            }
            u
        })
        .collect()
}

fn permutations(n: usize) -> Vec<Vec<usize>> {
    fn go(cur: &mut Vec<usize>, used: &mut [bool], out: &mut Vec<Vec<usize>>) {
        if cur.len() == used.len() {
            out.push(cur.clone());
            return;
        }
        for i in 0..used.len() {
            if !used[i] {
                used[i] = true;
                cur.push(i);
                go(cur, used, out);
                cur.pop();
                used[i] = false;
            }
        }
    }
    let mut out = vec![];
    go(&mut vec![], &mut vec![false; n], &mut out);
    out
}

#[test]
fn every_permutation_of_a_small_set_gives_the_same_keys() {
    let base = mixed_units(6);
    for mode in [
        Mode::SeededPriority,
        Mode::StableIdOrder,
        Mode::ProRata,
        Mode::ByKindOfResource,
    ] {
        let want = keys_in_order(mode, 11, 4, &base);
        for p in permutations(6) {
            let shuffled: Vec<Unit> = p.iter().map(|&i| base[i].clone()).collect();
            assert_eq!(
                keys_in_order(mode, 11, 4, &shuffled),
                want,
                "{mode:?} {p:?}"
            );
        }
    }
    // Host priority with ranks, per (phase, subphase, class) group.
    let mut ranked = base.clone();
    for (i, u) in ranked.iter_mut().enumerate() {
        u.host_rank = Some(100 - i as u64);
    }
    let want = keys_in_order(Mode::HostPriority, 1, 1, &ranked);
    for p in permutations(6) {
        let shuffled: Vec<Unit> = p.iter().map(|&i| ranked[i].clone()).collect();
        assert_eq!(keys_in_order(Mode::HostPriority, 1, 1, &shuffled), want);
    }
}

#[test]
fn many_shuffles_of_a_larger_set_give_the_same_keys() {
    let base = mixed_units(60);
    let mut rng = Rng(42);
    for mode in [
        Mode::SeededPriority,
        Mode::StableIdOrder,
        Mode::ProRata,
        Mode::ByKindOfResource,
    ] {
        let want = keys_in_order(mode, 5, 9, &base);
        for _ in 0..200 {
            let mut s = base.clone();
            rng.shuffle(&mut s);
            assert_eq!(keys_in_order(mode, 5, 9, &s), want);
        }
    }
}

#[test]
fn result_is_a_permutation_of_indices() {
    let base = mixed_units(30);
    let mut o = order_units(Mode::ByKindOfResource, 1, 1, &base).unwrap();
    o.sort_unstable();
    assert_eq!(o, (0..30).collect::<Vec<_>>());
}

// ---- pinned vectors ----

#[test]
fn unit_entity_vectors() {
    // Pins the construction: any change of it changes these numbers.
    assert_eq!(unit_entity(&key(0, 0, &[], 0)), 5389392687825388133);
    assert_eq!(unit_entity(&key(1, 2, &[3, 4], 5)), 6231720614502214992);
    assert_eq!(unit_entity(&key(1, 2, &[3], 4)), 8926152927107613458);
    assert_eq!(
        unit_entity(&key(u32::MAX, u64::MAX, &[u64::MAX, 0], u64::MAX)),
        18058439942553504725
    );
}

#[test]
fn unit_entity_separates_subject_boundaries() {
    // (subjects [1,2], occurrence 3) vs (subjects [1], occurrence 2 ...) etc.
    assert_ne!(
        unit_entity(&key(1, 1, &[1, 2], 3)),
        unit_entity(&key(1, 1, &[1], 2))
    );
    assert_ne!(
        unit_entity(&key(1, 1, &[1], 2)),
        unit_entity(&key(1, 1, &[], 1))
    );
    assert_ne!(
        unit_entity(&key(1, 2, &[], 3)),
        unit_entity(&key(1, 3, &[], 2))
    );
}

#[test]
fn drawn_order_vectors() {
    let units: Vec<Unit> = (1..=6).map(|i| unit(3, 1, key(1, i, &[i], 0))).collect();
    let pinned: [(u64, u64, [usize; 6]); 4] = [
        (1, 1, [1, 0, 2, 5, 3, 4]),
        (2, 1, [2, 5, 3, 1, 0, 4]),
        (1, 2, [0, 2, 1, 3, 4, 5]),
        (u64::MAX, 7, [0, 4, 5, 2, 3, 1]),
    ];
    for (seed, tick, want) in pinned {
        assert_eq!(
            order_units(Mode::SeededPriority, seed, tick, &units).unwrap(),
            want
        );
    }
}

// ---- fairness ----

#[test]
fn each_of_n_equal_units_comes_first_about_equally_often() {
    let n = 5usize;
    let units: Vec<Unit> = (0..n as u64)
        .map(|i| unit(3, 2, key(1, i, &[i], 0)))
        .collect();
    let seeds = 10_000u64;
    let mut firsts = vec![0u64; n];
    for seed in 0..seeds {
        firsts[order_units(Mode::SeededPriority, seed, 1, &units).unwrap()[0]] += 1;
    }
    // Expected 2000 each; allow 1800..=2200 (about 9 standard deviations of
    // 40 for a fair draw).
    for (i, f) in firsts.iter().enumerate() {
        assert!(
            (1800..=2200).contains(f),
            "unit {i} first {f} times of {seeds}"
        );
    }
    // Same over ticks for a fixed seed.
    let mut firsts = vec![0u64; n];
    for tick in 0..seeds {
        firsts[order_units(Mode::ProRata, 77, tick, &units).unwrap()[0]] += 1;
    }
    for (i, f) in firsts.iter().enumerate() {
        assert!((1800..=2200).contains(f), "tick unit {i} first {f} times");
    }
}

// ---- shares ----

fn m(i: u64, d: u64) -> Member {
    Member {
        key: key(1, i, &[i], 0),
        demand_lots: d,
    }
}

#[test]
fn shares_contract_example() {
    assert_eq!(
        divide_shares(0, 0, 10, &[m(1, 100), m(2, 10)]).unwrap(),
        vec![9, 1]
    );
}

#[test]
fn shares_supply_above_demand_grants_demand() {
    assert_eq!(
        divide_shares(0, 0, 500, &[m(1, 100), m(2, 10)]).unwrap(),
        vec![100, 10]
    );
    assert_eq!(
        divide_shares(0, 0, 110, &[m(1, 100), m(2, 10)]).unwrap(),
        vec![100, 10]
    );
}

#[test]
fn shares_zero_supply_zero_demand_one_member_empty() {
    assert_eq!(
        divide_shares(0, 0, 0, &[m(1, 100), m(2, 10)]).unwrap(),
        vec![0, 0]
    );
    assert_eq!(
        divide_shares(0, 0, 10, &[m(1, 0), m(2, 0)]).unwrap(),
        vec![0, 0]
    );
    assert_eq!(divide_shares(0, 0, 10, &[m(1, 4)]).unwrap(), vec![4]);
    assert_eq!(divide_shares(0, 0, 3, &[m(1, 4)]).unwrap(), vec![3]);
    assert_eq!(divide_shares(0, 0, 3, &[]).unwrap(), Vec::<u64>::new());
    // A zero-demand member gets nothing and the others share.
    assert_eq!(
        divide_shares(0, 0, 5, &[m(1, 0), m(2, 10)]).unwrap(),
        vec![0, 5]
    );
}

#[test]
fn shares_remainders_largest_first() {
    // supply 10, demands 3,3,4 -> exact 3,3,4 (total 10): no remainders.
    assert_eq!(
        divide_shares(0, 0, 10, &[m(1, 3), m(2, 3), m(3, 4)]).unwrap(),
        vec![3, 3, 4]
    );
    // supply 5, demands 1,1,10 (total 12): exact .4166,.4166,4.1666 ->
    // floors 0,0,4, one left; largest remainder is the 4.1666's? remainders:
    // 5*1%12=5, 5*1%12=5, 50%12=2 -> the two small ones tie at 5.
    let g = divide_shares(0, 0, 5, &[m(1, 1), m(2, 1), m(3, 10)]).unwrap();
    assert_eq!(g[2], 4);
    assert_eq!(g[0] + g[1], 1);
}

#[test]
fn shares_ties_decided_by_remainder_draw_then_key() {
    // Two equal members, one lot: the draw decides, and it varies with seed.
    let mut wins = [0u64; 2];
    for seed in 0..2000 {
        let g = divide_shares(seed, 1, 1, &[m(1, 1), m(2, 1)]).unwrap();
        assert_eq!(g[0] + g[1], 1);
        wins[g[1] as usize] += 1;
    }
    assert!(
        (800..=1200).contains(&wins[0]) && (800..=1200).contains(&wins[1]),
        "{wins:?}"
    );
    // Same seed and tick: same answer regardless of input order.
    let a = divide_shares(9, 2, 1, &[m(1, 1), m(2, 1)]).unwrap();
    let b = divide_shares(9, 2, 1, &[m(2, 1), m(1, 1)]).unwrap();
    assert_eq!(a[0], b[1]);
    assert_eq!(a[1], b[0]);
}

#[test]
fn shares_draw_is_the_remainder_domain_not_arbitration() {
    // The leftover winner of a tie is the member with the lower REMAINDER
    // draw. Verify with the draw directly.
    use fde_core::draw::{DrawKey, domain, draw};
    for seed in 0..50u64 {
        let ma = m(1, 1);
        let mb = m(2, 1);
        let d = |mem: &Member| {
            draw(DrawKey {
                seed,
                tick: 3,
                domain: domain::REMAINDER,
                entity: unit_entity(&mem.key),
                alternative: 0,
                round: 0,
                draw: 0,
                attempt: 0,
            })
        };
        let g = divide_shares(seed, 3, 1, &[ma.clone(), mb.clone()]).unwrap();
        let first = if d(&ma) <= d(&mb) { 0 } else { 1 };
        assert_eq!(g[first], 1, "seed {seed}");
    }
}

#[test]
fn shares_duplicate_member_keys_are_an_error() {
    assert!(matches!(
        divide_shares(0, 0, 5, &[m(1, 3), m(1, 4)]),
        Err(ArbitrationError::DuplicateKey)
    ));
}

#[test]
fn shares_properties_over_generated_cases() {
    let mut rng = Rng(2024);
    for case in 0..2000u64 {
        let n = 1 + rng.below(8) as usize;
        let mut members: Vec<Member> = (0..n as u64)
            .map(|i| m(i + 1, if rng.below(4) == 0 { 0 } else { rng.below(50) }))
            .collect();
        let supply = rng.below(200);
        let total: u64 = members.iter().map(|x| x.demand_lots).sum();
        let seed = rng.next();
        let tick = rng.below(100);
        let g = divide_shares(seed, tick, supply, &members).unwrap();
        assert_eq!(g.len(), n);
        assert_eq!(g.iter().sum::<u64>(), supply.min(total), "case {case}");
        for (gi, mem) in g.iter().zip(&members) {
            assert!(*gi <= mem.demand_lots);
        }
        // Each grant is the floor or the floor plus one of the pro-rata share.
        if total > 0 {
            let amount = supply.min(total) as u128;
            for (gi, mem) in g.iter().zip(&members) {
                let floor = (amount * mem.demand_lots as u128 / total as u128) as u64;
                assert!(*gi == floor || *gi == floor + 1);
            }
        }
        // Input order independence.
        let mut idx: Vec<usize> = (0..n).collect();
        rng.shuffle(&mut idx);
        let shuffled: Vec<Member> = idx.iter().map(|&i| members[i].clone()).collect();
        let g2 = divide_shares(seed, tick, supply, &shuffled).unwrap();
        for (pos, &i) in idx.iter().enumerate() {
            assert_eq!(g2[pos], g[i], "case {case}");
        }
        members.clear();
    }
}

#[test]
fn shares_near_u64_max() {
    let max = u64::MAX;
    // One member, supply and demand at the maximum.
    assert_eq!(divide_shares(0, 0, max, &[m(1, max)]).unwrap(), vec![max]);
    // Two members, each near max: total demand exceeds u64, no overflow.
    let g = divide_shares(0, 0, max, &[m(1, max), m(2, max)]).unwrap();
    assert_eq!(g.iter().map(|x| *x as u128).sum::<u128>(), max as u128);
    assert!(g[0].abs_diff(g[1]) <= 1);
    // Many members at max.
    let many: Vec<Member> = (0..10).map(|i| m(i, max)).collect();
    let g = divide_shares(3, 3, max, &many).unwrap();
    assert_eq!(g.iter().map(|x| *x as u128).sum::<u128>(), max as u128);
    // Small supply, huge demands.
    let g = divide_shares(0, 0, 7, &[m(1, max), m(2, max - 1)]).unwrap();
    assert_eq!(g.iter().sum::<u64>(), 7);
}
