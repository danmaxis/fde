use fde_core::draw::{DRAW_VERSION, DrawError, DrawKey, domain, draw, draw_below, drawn_order};

#[allow(clippy::too_many_arguments)]
fn key(
    seed: u64,
    tick: u64,
    domain: u32,
    entity: u64,
    alternative: u64,
    round: u32,
    draw: u32,
    attempt: u32,
) -> DrawKey {
    DrawKey {
        seed,
        tick,
        domain,
        entity,
        alternative,
        round,
        draw,
        attempt,
    }
}

fn base() -> DrawKey {
    key(1, 2, 1, 3, 4, 5, 6, 7)
}

#[test]
fn draw_version_is_one() {
    assert_eq!(DRAW_VERSION, 1);
}

#[test]
fn golden_vectors() {
    let cases: [(u64, DrawKey); 11] = [
        (0x83ed_e9fc_8863_99dd, key(0, 0, 0, 0, 0, 0, 0, 0)),
        (
            0x8c1a_2566_069c_3501,
            key(
                u64::MAX,
                u64::MAX,
                u32::MAX,
                u64::MAX,
                u64::MAX,
                u32::MAX,
                u32::MAX,
                u32::MAX,
            ),
        ),
        (0x1436_5ddf_8557_e87a, base()),
        (0xda11_3839_89a1_2fa5, key(2, 2, 1, 3, 4, 5, 6, 7)),
        (0x7062_a36e_4bd4_1444, key(1, 3, 1, 3, 4, 5, 6, 7)),
        (0x6dd5_06b5_425a_f136, key(1, 2, 2, 3, 4, 5, 6, 7)),
        (0x64b5_6979_18cc_66ee, key(1, 2, 1, 4, 4, 5, 6, 7)),
        (0x8f57_831f_e258_127b, key(1, 2, 1, 3, 5, 5, 6, 7)),
        (0x6d6a_497c_75b8_749c, key(1, 2, 1, 3, 4, 6, 6, 7)),
        (0x19ba_5dcc_3a89_9d1c, key(1, 2, 1, 3, 4, 5, 7, 7)),
        (0x153e_0fe1_3096_d215, key(1, 2, 1, 3, 4, 5, 6, 8)),
    ];
    for (expected, key) in cases {
        assert_eq!(draw(key), expected, "key {key:?}");
    }
}

fn key_from_fields(fields: [u64; 8]) -> DrawKey {
    key(
        fields[0],
        fields[1],
        fields[2] as u32,
        fields[3],
        fields[4],
        fields[5] as u32,
        fields[6] as u32,
        fields[7] as u32,
    )
}

#[test]
fn swapping_any_two_fields_changes_the_result() {
    let fields = [1, 2, 3, 4, 5, 6, 7, 8];
    let original = draw(key_from_fields(fields));
    for i in 0..fields.len() {
        for j in (i + 1)..fields.len() {
            let mut swapped = fields;
            swapped.swap(i, j);
            assert_ne!(
                draw(key_from_fields(swapped)),
                original,
                "swapping fields {i} and {j} did not change the draw"
            );
        }
    }
}

#[test]
fn draw_below_rejects_zero_bound() {
    assert_eq!(draw_below(base(), 0), Err(DrawError::ZeroBound));
}

#[test]
fn draw_below_one_is_always_zero() {
    for entity in 0..256 {
        let mut k = base();
        k.entity = entity;
        assert_eq!(draw_below(k, 1), Ok(0));
    }
}

#[test]
fn draw_below_stays_in_range() {
    let bounds = [2, 3, 10, 1 << 63, u64::MAX];
    for bound in bounds {
        for i in 0..1024u64 {
            let mut k = key(
                0x0123_4567_89ab_cdef,
                i,
                domain::ORDER,
                i.wrapping_mul(0x9e37_79b9),
                i,
                (i % 7) as u32,
                (i % 11) as u32,
                0,
            );
            k.attempt = (i % 5) as u32;
            let value = draw_below(k, bound).expect("draw below bound");
            assert!(value < bound, "value {value} is not below {bound}");
        }
    }
}

#[test]
fn draw_below_is_approximately_uniform() {
    let mut buckets = [0u64; 6];
    for i in 0..60_000u64 {
        let k = key(0xfeed_face_cafe_beef, i, domain::REMAINDER, 0, 0, 0, 0, 0);
        let value = draw_below(k, 6).expect("draw below 6");
        buckets[value as usize] += 1;
    }
    for (bucket, count) in buckets.into_iter().enumerate() {
        assert!(
            (9_500..=10_500).contains(&count),
            "bucket {bucket} has {count} draws"
        );
    }
}

#[test]
fn drawn_order_ignores_input_order() {
    let entities: Vec<u64> = (1..=30).collect();
    let ascending = drawn_order(17, 9, domain::ORDER, 2, &entities).unwrap();
    let mut descending = entities.clone();
    descending.reverse();
    let descending = drawn_order(17, 9, domain::ORDER, 2, &descending).unwrap();
    assert_eq!(ascending, descending);

    let mut rotated = entities.clone();
    rotated.rotate_left(11);
    let rotated = drawn_order(17, 9, domain::ORDER, 2, &rotated).unwrap();
    assert_eq!(ascending, rotated);

    let mut expected = entities.clone();
    expected.sort_by_key(|&entity| {
        let k = key(17, 9, domain::ORDER, entity, 0, 2, 0, 0);
        (draw(k), entity)
    });
    assert_eq!(ascending, expected);
}

#[test]
fn drawn_order_refuses_duplicates() {
    assert_eq!(
        drawn_order(1, 2, domain::ORDER, 3, &[4, 5, 4]),
        Err(DrawError::Duplicate)
    );
}

#[test]
fn drawn_order_of_nothing_is_empty() {
    assert_eq!(drawn_order(1, 2, domain::ORDER, 3, &[]), Ok(Vec::new()));
}

#[test]
fn drawn_order_first_place_is_spread_fairly_among_thirty() {
    let entities: Vec<u64> = (1..=30).collect();
    let mut entity_one_first = 0u32;
    for tick in 0..4096u64 {
        let order = drawn_order(0x5eed, tick, domain::ORDER, 0, &entities).unwrap();
        if order.first() == Some(&1) {
            entity_one_first += 1;
        }
    }
    assert!(
        (80..=200).contains(&entity_one_first),
        "entity 1 came first {entity_one_first} times"
    );
}

#[test]
fn draw_is_pure() {
    let k = key(
        0xdead_beef_0123_4567,
        99,
        domain::ARBITRATION,
        0xaaaa_bbbb_cccc_dddd,
        3,
        4,
        5,
        6,
    );
    let first = draw(k);
    let second = draw(k);
    assert_eq!(first, second);
}
