//! Per-account reconciliation of balances against ledger totals.
//!
//! `Economy::validate` derives the per-account totals from the ordered
//! ledger, then checks every account against them. These tests pin the
//! semantics that matter to that pass: a balance-only or ledger-only key is
//! still compared with a missing side counted as zero, and a nonzero total
//! with no matching balance is `InvalidLedger`.
use fde_core::economy::{AccountId, AccountOwner, Balance, Economy, EconomyError};
use fde_core::resources::{Catalogue, ResourceDefinition};
use fde_types::{PersonId, Quantity, ResourceId, Tick};

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn economy(resources: &[ResourceId]) -> Economy {
    let mut catalogue = Catalogue::new(Catalogue::SCHEMA_VERSION);
    for (index, resource) in resources.iter().enumerate() {
        let mut definition =
            ResourceDefinition::stock(*resource, format!("r{index}"), "test", "unit");
        definition.transferable = true;
        catalogue.insert(definition).unwrap();
    }
    Economy::new(catalogue)
}

fn account(economy: &mut Economy, n: u64) -> AccountId {
    economy
        .create_account(AccountOwner::Person(PersonId(n)), None)
        .unwrap()
}

#[test]
fn a_balance_without_a_ledger_total_is_zero_on_both_sides() {
    let mut economy = economy(&[ResourceId(1), ResourceId(2)]);
    let empty = account(&mut economy, 1);
    let funded = account(&mut economy, 2);
    economy
        .initialize(funded, ResourceId(2), q(5_000), "seed")
        .unwrap();
    // No ledger row mentions (empty, resource 1): both sides are zero.
    economy
        .accounts
        .get_mut(&empty)
        .unwrap()
        .balances
        .insert(ResourceId(1), Balance::default());
    economy.validate().unwrap();

    let text = serde_json::to_string(&economy).unwrap();
    let loaded: Economy = serde_json::from_str(&text).unwrap();
    assert_eq!(loaded, economy);
}

#[test]
fn a_nonzero_total_without_a_balance_is_invalid_ledger() {
    let mut economy = economy(&[ResourceId(1)]);
    let a = account(&mut economy, 1);
    let b = account(&mut economy, 2);
    economy
        .initialize(a, ResourceId(1), q(100_000), "seed")
        .unwrap();
    economy
        .transfer(a, b, ResourceId(1), q(40_000), Tick::new(1))
        .unwrap();

    // A's ledger total is 60_000, but its balance entry is gone. B receives
    // the missing 60_000 so the whole-ledger total still matches and only
    // per-account reconciliation can reject the state.
    economy
        .accounts
        .get_mut(&a)
        .unwrap()
        .balances
        .remove(&ResourceId(1));
    economy
        .accounts
        .get_mut(&b)
        .unwrap()
        .balances
        .get_mut(&ResourceId(1))
        .unwrap()
        .available = q(100_000);

    assert_eq!(economy.validate(), Err(EconomyError::InvalidLedger));
}

#[test]
fn totals_for_an_account_that_does_not_exist_are_rejected() {
    let mut economy = economy(&[ResourceId(1)]);
    let holder = account(&mut economy, 1);
    economy
        .initialize(holder, ResourceId(1), q(10_000), "seed")
        .unwrap();

    // The ledger row now gives the per-account total to an account that does
    // not exist. Reconciliation only walks existing accounts, and validation
    // rejects the unknown holder before it gets there.
    let ghost = AccountId(9_999);
    economy.ledger[0].to = Some(ghost);
    assert_eq!(economy.validate(), Err(EconomyError::InvalidLedger));
}

#[test]
fn many_accounts_and_resources_reconcile() {
    let resources: Vec<ResourceId> = (1..=5).map(ResourceId).collect();
    // Resource 6 exists in the catalogue but never appears in the ledger.
    let mut all = resources.clone();
    all.push(ResourceId(6));
    let mut economy = economy(&all);
    let accounts: Vec<AccountId> = (1..=12).map(|n| account(&mut economy, n)).collect();

    for (i, account) in accounts.iter().enumerate() {
        for (j, resource) in resources.iter().enumerate() {
            economy
                .initialize(*account, *resource, q(1_000 + (i * j) as i64), "seed")
                .unwrap();
        }
        // Balance-only key, zero on both sides.
        economy
            .accounts
            .get_mut(account)
            .unwrap()
            .balances
            .insert(ResourceId(6), Balance::default());
    }
    for i in 0..accounts.len() {
        let from = accounts[i];
        let to = accounts[(i + 1) % accounts.len()];
        economy
            .transfer(
                from,
                to,
                resources[i % resources.len()],
                q(100),
                Tick::new(1 + i as u64),
            )
            .unwrap();
    }
    economy.validate().unwrap();

    let text = serde_json::to_string(&economy).unwrap();
    let loaded: Economy = serde_json::from_str(&text).unwrap();
    assert_eq!(loaded, economy);
}

/// A folded economy whose opening positions and available balances agree.
fn folded() -> (Economy, AccountId, AccountId) {
    let mut economy = economy(&[ResourceId(1)]);
    let a = account(&mut economy, 1);
    let b = account(&mut economy, 2);
    economy
        .initialize(a, ResourceId(1), q(100_000), "seed")
        .unwrap();
    economy
        .initialize(b, ResourceId(1), q(50_000), "seed")
        .unwrap();
    economy
        .set_inaccessible(b, ResourceId(1), q(20_000), true, Tick::new(1), "blocked")
        .unwrap();
    economy
        .transfer(a, b, ResourceId(1), q(10_000), Tick::new(2))
        .unwrap();
    economy.fold_ledger(Tick::new(2)).unwrap();
    economy.validate().unwrap();
    (economy, a, b)
}

#[test]
fn a_folded_opening_reconciles() {
    let (economy, _, _) = folded();
    let text = serde_json::to_string(&economy).unwrap();
    let loaded: Economy = serde_json::from_str(&text).unwrap();
    assert_eq!(loaded, economy);
}

#[test]
fn a_folded_opening_still_rejects_a_per_account_mismatch() {
    let (mut economy, a, b) = folded();
    // Move 20_000 of total between the accounts without touching available
    // balances or the ledger. The whole-ledger total and the opening's
    // available positions still match; only the per-account totals differ.
    let a_balance = economy
        .accounts
        .get_mut(&a)
        .unwrap()
        .balances
        .get_mut(&ResourceId(1))
        .unwrap();
    a_balance.inaccessible = a_balance.inaccessible.checked_add(q(20_000)).unwrap();
    let b_balance = economy
        .accounts
        .get_mut(&b)
        .unwrap()
        .balances
        .get_mut(&ResourceId(1))
        .unwrap();
    b_balance.inaccessible = b_balance.inaccessible.checked_sub(q(20_000)).unwrap();

    assert_eq!(economy.validate(), Err(EconomyError::InvalidLedger));
}
