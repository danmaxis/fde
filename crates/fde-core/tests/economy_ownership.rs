use fde_core::economy::{
    AccountId, AccountOwner, Economy, EconomyError, LedgerId, OwnershipRemap, RouteSummary,
    StockLocation,
};
use fde_core::resources::{Catalogue, ResourceDefinition};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn economy() -> Economy {
    let mut catalogue = Catalogue::new(Catalogue::SCHEMA_VERSION);
    let mut credits = ResourceDefinition::stock(ResourceId(1), "credits", "money", "credit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut goods = ResourceDefinition::stock(ResourceId(2), "goods", "goods", "unit");
    goods.transferable = true;
    catalogue.insert(goods).unwrap();
    Economy::new(catalogue)
}

#[test]
fn owner_history_tracks_actual_ledger_boundaries_and_same_tick_order() {
    let mut e = economy();
    let owner_a = AccountOwner::Person(PersonId(1));
    let owner_b = AccountOwner::Organization(OrganizationId(2));
    let owner_c = AccountOwner::Organization(OrganizationId(3));
    let source = e
        .create_account_at(owner_a, Some(StockLocation(1)), Tick::new(1), "opened")
        .unwrap();
    let sink = e
        .create_account_at(
            AccountOwner::Person(PersonId(9)),
            Some(StockLocation(1)),
            Tick::new(1),
            "opened",
        )
        .unwrap();
    e.initialize_at(
        source,
        ResourceId(1),
        q(2_000),
        Tick::new(1),
        "opening_credit",
    )
    .unwrap();
    let before_remap = e.ledger.last().unwrap().id;
    e.remap_ownership_batch(
        &[OwnershipRemap {
            account: source,
            expected_owner: owner_a,
            new_owner: owner_b,
        }],
        Tick::new(5),
        "organization_transfer",
    )
    .unwrap();
    e.remap_ownership_batch(
        &[OwnershipRemap {
            account: source,
            expected_owner: owner_b,
            new_owner: owner_c,
        }],
        Tick::new(5),
        "followup_transfer",
    )
    .unwrap();
    e.transfer(source, sink, ResourceId(1), q(500), Tick::new(5))
        .unwrap();
    let after_remaps = e.ledger.last().unwrap().id;
    assert_eq!(e.owner_at_ledger(source, before_remap).unwrap(), owner_a);
    assert_eq!(e.owner_at_ledger(source, after_remaps).unwrap(), owner_c);
    let history = e.ownership_history(source).unwrap();
    assert_eq!(history.len(), 3);
    assert_eq!(history[1].ledger_boundary, before_remap);
    assert_eq!(history[2].ledger_boundary, before_remap);
    assert_eq!(history[1].previous_owner, Some(owner_a));
    assert_eq!(history[1].new_owner, owner_b);
    assert_eq!(history[2].previous_owner, Some(owner_b));
    assert_eq!(history[2].new_owner, owner_c);
    assert_eq!(
        serde_json::from_str::<Economy>(&serde_json::to_string(&e).unwrap()).unwrap(),
        e
    );
}

#[test]
fn owner_lookup_distinguishes_unknown_ledger_and_precreation_ledger() {
    let mut e = economy();
    let prior = e
        .create_account(AccountOwner::Person(PersonId(1)), None)
        .unwrap();
    e.initialize(prior, ResourceId(1), q(1_000), "seed")
        .unwrap();
    let earlier = e.ledger.last().unwrap().id;
    let created = e
        .create_account_at(
            AccountOwner::Person(PersonId(2)),
            None,
            Tick::ZERO,
            "opened",
        )
        .unwrap();
    e.initialize_at(created, ResourceId(1), q(1_000), Tick::ZERO, "seed")
        .unwrap();
    let first_entry = e.ledger.last().unwrap().id;
    assert_eq!(
        e.owner_at_ledger(created, earlier),
        Err(EconomyError::AccountNotYetCreated)
    );
    assert_eq!(
        e.owner_at_ledger(created, LedgerId(u64::MAX)),
        Err(EconomyError::UnknownLedger)
    );
    assert_eq!(
        e.owner_at_ledger(AccountId(u64::MAX), first_entry),
        Err(EconomyError::UnknownAccount)
    );
}

#[test]
fn ownership_batch_remaps_remote_customer_and_escrow_without_moving_liabilities() {
    let mut e = economy();
    let old_owner = AccountOwner::Person(PersonId(11));
    let new_owner = AccountOwner::Organization(OrganizationId(12));
    let customer = e.create_account(old_owner, Some(StockLocation(2))).unwrap();
    let escrow = e.create_account(old_owner, Some(StockLocation(1))).unwrap();
    let provider = e
        .create_account(
            AccountOwner::Organization(OrganizationId(13)),
            Some(StockLocation(1)),
        )
        .unwrap();
    e.initialize(escrow, ResourceId(1), q(2_000), "customer_funds")
        .unwrap();
    e.initialize(provider, ResourceId(2), q(2_000), "provider_goods")
        .unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 4,
        capacity: q(2_000),
        risk: 0,
        maximum_accepted_risk: 10,
    };
    let contract = e
        .create_remote_contract(
            customer,
            provider,
            escrow,
            ResourceId(2),
            ResourceId(1),
            q(500),
            q(500),
            10,
            route,
            Tick::ZERO,
        )
        .unwrap();
    let shipment = e
        .dispatch_remote_contract_period(contract, Tick::new(10))
        .unwrap();
    let reservation = e.contracts[&contract].payment_reservation.unwrap();
    let reserved_before = e.try_balance(escrow, ResourceId(1)).unwrap().reserved;
    let cargo_before = e.try_balance(provider, ResourceId(2)).unwrap().in_transit;
    let ledger_len = e.ledger.len();
    e.remap_ownership_batch(
        &[
            OwnershipRemap {
                account: customer,
                expected_owner: old_owner,
                new_owner,
            },
            OwnershipRemap {
                account: escrow,
                expected_owner: old_owner,
                new_owner,
            },
        ],
        Tick::new(11),
        "novation",
    )
    .unwrap();
    assert_eq!(e.accounts[&customer].owner, new_owner);
    assert_eq!(e.accounts[&escrow].owner, new_owner);
    assert_eq!(e.contracts[&contract].customer, customer);
    assert_eq!(e.contracts[&contract].payment_account, Some(escrow));
    assert_eq!(
        e.contracts[&contract].payment_reservation,
        Some(reservation)
    );
    assert_eq!(e.reservations[&reservation].account, escrow);
    assert_eq!(e.shipments[&shipment].to, customer);
    assert_eq!(
        e.try_balance(escrow, ResourceId(1)).unwrap().reserved,
        reserved_before
    );
    assert_eq!(
        e.try_balance(provider, ResourceId(2)).unwrap().in_transit,
        cargo_before
    );
    assert_eq!(e.ledger.len(), ledger_len);
    e.validate().unwrap();
    e.arrive(shipment, Tick::new(14)).unwrap();
    assert_eq!(e.try_available(customer, ResourceId(2)).unwrap(), q(500));
    assert_eq!(e.try_available(provider, ResourceId(1)).unwrap(), q(500));
}

#[test]
fn invalid_owner_batches_are_atomic() {
    let mut e = economy();
    let a_owner = AccountOwner::Person(PersonId(21));
    let b_owner = AccountOwner::Organization(OrganizationId(22));
    let a = e.create_account(a_owner, None).unwrap();
    let b = e.create_account(b_owner, None).unwrap();
    let before = e.clone();
    assert_eq!(
        e.remap_ownership_batch(
            &[
                OwnershipRemap {
                    account: a,
                    expected_owner: a_owner,
                    new_owner: b_owner
                },
                OwnershipRemap {
                    account: a,
                    expected_owner: a_owner,
                    new_owner: b_owner
                },
            ],
            Tick::new(1),
            "duplicate"
        ),
        Err(EconomyError::DuplicateId)
    );
    assert_eq!(e, before);
    assert!(
        e.remap_ownership_batch(
            &[
                OwnershipRemap {
                    account: a,
                    expected_owner: b_owner,
                    new_owner: b_owner
                },
                OwnershipRemap {
                    account: b,
                    expected_owner: b_owner,
                    new_owner: a_owner
                },
            ],
            Tick::new(1),
            "mismatch"
        )
        .is_err()
    );
    assert_eq!(e, before);
    assert!(
        e.remap_ownership_batch(
            &[
                OwnershipRemap {
                    account: a,
                    expected_owner: a_owner,
                    new_owner: b_owner
                },
                OwnershipRemap {
                    account: AccountId(u64::MAX),
                    expected_owner: a_owner,
                    new_owner: b_owner
                },
            ],
            Tick::new(1),
            "unknown"
        )
        .is_err()
    );
    assert_eq!(e, before);
}

#[test]
fn malformed_owner_history_and_direct_owner_edits_are_rejected_on_ingress() {
    let mut e = economy();
    let original = AccountOwner::Person(PersonId(31));
    let replacement = AccountOwner::Organization(OrganizationId(32));
    let id = e.create_account(original, None).unwrap();
    e.remap_ownership_batch(
        &[OwnershipRemap {
            account: id,
            expected_owner: original,
            new_owner: replacement,
        }],
        Tick::new(2),
        "remap",
    )
    .unwrap();
    let snapshot = serde_json::to_string(&e).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
    value["accounts"][id.0.to_string() + ""]["owner"] =
        serde_json::json!({"kind":"person","id":31});
    assert!(serde_json::from_value::<Economy>(value).is_err());
    let mut value: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
    value["ownership_history"][id.0.to_string() + ""][1]["previous_owner"] =
        serde_json::json!({"kind":"person","id":99});
    assert!(serde_json::from_value::<Economy>(value).is_err());
    let mut value: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
    value["next_ownership_event"] = serde_json::json!(1);
    assert!(serde_json::from_value::<Economy>(value).is_err());
}

#[test]
fn no_financial_entry_can_be_backdated_past_an_ownership_change() {
    let mut e = economy();
    let before_owner = AccountOwner::Person(PersonId(41));
    let after_owner = AccountOwner::Organization(OrganizationId(42));
    let account = e.create_account(before_owner, None).unwrap();
    e.initialize(account, ResourceId(1), q(2_000), "seed")
        .unwrap();
    e.remap_ownership_batch(
        &[OwnershipRemap {
            account,
            expected_owner: before_owner,
            new_owner: after_owner,
        }],
        Tick::new(5),
        "remap",
    )
    .unwrap();
    let before = e.clone();
    assert_eq!(
        e.initialize_at(account, ResourceId(1), q(100), Tick::ZERO, "backdated_seed"),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, before);
    assert_eq!(
        e.consume(account, ResourceId(1), q(100), Tick::new(4)),
        Err(EconomyError::InvalidState)
    );
    assert_eq!(e, before);
}

#[test]
fn ownership_sequence_and_time_must_agree_with_the_financial_boundary() {
    let mut e = economy();
    let old = AccountOwner::Person(PersonId(51));
    let new = AccountOwner::Organization(OrganizationId(52));
    let a = e.create_account(old, None).unwrap();
    let b = e.create_account(new, None).unwrap();
    e.initialize_at(a, ResourceId(1), q(1_000), Tick::new(1), "initial")
        .unwrap();
    e.remap_ownership_batch(
        &[OwnershipRemap {
            account: a,
            expected_owner: old,
            new_owner: new,
        }],
        Tick::new(2),
        "remap",
    )
    .unwrap();
    e.transfer(a, b, ResourceId(1), q(100), Tick::new(2))
        .unwrap();
    let encoded = serde_json::to_value(&e).unwrap();
    let mut future = encoded.clone();
    future["ownership_history"][a.0.to_string()][1]["tick"] = serde_json::json!(3);
    assert!(
        serde_json::from_value::<Economy>(future).is_err(),
        "ownership cannot start after a ledger entry already attributed to it"
    );
    let mut reordered = encoded;
    let first = reordered["ownership_history"][a.0.to_string()][0]["sequence"].clone();
    let last = reordered["ownership_history"][a.0.to_string()][1]["sequence"].clone();
    reordered["ownership_history"][a.0.to_string()][0]["sequence"] = last;
    reordered["ownership_history"][a.0.to_string()][1]["sequence"] = first;
    assert!(
        serde_json::from_value::<Economy>(reordered).is_err(),
        "per-account history cannot reverse the global sequence"
    );
}

#[test]
fn owner_lookup_returns_an_error_for_a_corrupted_empty_history_not_a_panic() {
    let mut e = economy();
    let account = e
        .create_account(AccountOwner::Person(PersonId(61)), None)
        .unwrap();
    e.initialize(account, ResourceId(1), q(1_000), "initial")
        .unwrap();
    let entry = e.ledger[0].id;
    e.ownership_history.get_mut(&account).unwrap().clear();
    assert_eq!(
        e.owner_at_ledger(account, entry),
        Err(EconomyError::InvalidState)
    );
}
