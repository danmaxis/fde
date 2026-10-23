use fde_core::foundation::{Person, Society, TransferError};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId};

fn society() -> Society {
    Society::new(
        [Person {
            id: PersonId(7),
            name: "Ada".into(),
            organization: None,
        }],
        [],
        [(
            OrganizationId(3),
            ResourceId(1),
            Quantity::from_scaled(100).unwrap(),
        )],
    )
    .unwrap()
}

#[test]
fn society_with_balances_roundtrips_readable_json() {
    let original = society();
    let encoded =
        serde_json::to_string(&original).expect("balances must have JSON-compatible keys");
    let decoded: Society = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, original);
}

#[test]
fn oversized_tick_batch_returns_error_without_allocation_or_mutation() {
    let mut state = society();
    let before = state.clone();
    assert!(state.advance(u64::MAX).is_err());
    assert_eq!(state, before);
}

#[test]
fn rejected_transfer_is_atomic_and_conserves_balances() {
    let mut s = society();
    let before = s.clone();
    assert_eq!(
        s.transfer(
            OrganizationId(3),
            OrganizationId(4),
            ResourceId(1),
            Quantity::from_scaled(1).unwrap()
        ),
        Err(TransferError::UnknownAccount)
    );
    assert_eq!(s, before);
}

#[test]
fn transfer_conserves_total_and_does_not_change_person_affiliation() {
    let mut s = Society::new(
        [],
        [OrganizationId(4)],
        [
            (
                OrganizationId(3),
                ResourceId(1),
                Quantity::from_scaled(100).unwrap(),
            ),
            (OrganizationId(4), ResourceId(1), Quantity::ZERO),
        ],
    )
    .unwrap();
    let person = Person {
        id: PersonId(7),
        name: "Ada".into(),
        organization: None,
    };
    s.add_person(person.clone()).unwrap();
    s.transfer(
        OrganizationId(3),
        OrganizationId(4),
        ResourceId(1),
        Quantity::from_scaled(25).unwrap(),
    )
    .unwrap();
    assert_eq!(
        s.balance(OrganizationId(3), ResourceId(1)),
        Some(Quantity::from_scaled(75).unwrap())
    );
    assert_eq!(
        s.balance(OrganizationId(4), ResourceId(1)),
        Some(Quantity::from_scaled(25).unwrap())
    );
    assert_eq!(s.people().get(&person.id), Some(&person));
}

#[test]
fn explicit_hundred_tick_runs_are_identical_without_environment() {
    let mut a = society();
    let mut b = society();
    let ea = a.advance(100).unwrap();
    let eb = b.advance(100).unwrap();
    assert_eq!(a, b);
    assert_eq!(ea, eb);
    assert_eq!(a.tick().get(), 100);
}

#[test]
fn quantity_serde_rejects_negative_and_roundtrips_valid_values() {
    assert!(serde_json::from_str::<Quantity>("-1").is_err());
    let amount = Quantity::from_scaled(1234).unwrap();
    let encoded = serde_json::to_string(&amount).unwrap();
    assert_eq!(serde_json::from_str::<Quantity>(&encoded).unwrap(), amount);
}

#[test]
fn quantity_checked_arithmetic_rejects_overflow_and_underflow() {
    let max = Quantity::from_scaled(i64::MAX).unwrap();
    let one = Quantity::from_scaled(1).unwrap();
    assert_eq!(max.checked_add(one), None);
    assert_eq!(Quantity::ZERO.checked_sub(one), None);
}

#[test]
fn repeated_transfers_over_one_hundred_ticks_are_deterministic_and_conserve() {
    let make = || {
        Society::new(
            [],
            [],
            [
                (
                    OrganizationId(3),
                    ResourceId(1),
                    Quantity::from_scaled(1_000).unwrap(),
                ),
                (OrganizationId(4), ResourceId(1), Quantity::ZERO),
            ],
        )
        .unwrap()
    };
    let run = |mut society: Society| {
        let mut emitted = Vec::new();
        for tick in 1..=100 {
            emitted.extend(society.advance(1).unwrap());
            let (from, to) = if tick % 2 == 1 {
                (OrganizationId(3), OrganizationId(4))
            } else {
                (OrganizationId(4), OrganizationId(3))
            };
            society
                .transfer(from, to, ResourceId(1), Quantity::from_scaled(1).unwrap())
                .unwrap();
            emitted.push(society.events().last().unwrap().clone());
        }
        (society, emitted)
    };
    let (a, events_a) = run(make());
    let (b, events_b) = run(make());
    assert_eq!(events_a, events_b);
    assert_eq!(a, b);
    let total = a
        .balance(OrganizationId(3), ResourceId(1))
        .unwrap()
        .scaled()
        + a.balance(OrganizationId(4), ResourceId(1))
            .unwrap()
            .scaled();
    assert_eq!(total, 1_000);
    assert_eq!(events_a.len(), 200);
}

#[test]
fn overflowing_transfer_rejection_leaves_entire_society_unchanged() {
    let mut society = Society::new(
        [],
        [],
        [
            (
                OrganizationId(3),
                ResourceId(1),
                Quantity::from_scaled(1).unwrap(),
            ),
            (
                OrganizationId(4),
                ResourceId(1),
                Quantity::from_scaled(i64::MAX).unwrap(),
            ),
        ],
    )
    .unwrap();
    let before = society.clone();
    assert_eq!(
        society.transfer(
            OrganizationId(3),
            OrganizationId(4),
            ResourceId(1),
            Quantity::from_scaled(1).unwrap()
        ),
        Err(TransferError::ArithmeticOverflow)
    );
    assert_eq!(society, before);
}
