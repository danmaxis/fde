use std::collections::BTreeSet;

use fde_core::{
    assets::{AssetDescription, AssetId, AssetRegistry, Binding, OwnershipChange},
    economy::{AccountOwner, Economy},
    resources::{Catalogue, ResourceDefinition, ResourceKind},
};
use fde_types::{LocationId, OrganizationId, Quantity, ResourceId, Tick};

fn q0() -> Quantity {
    Quantity::ZERO
}
fn fixture() -> (
    Economy,
    BTreeSet<OrganizationId>,
    OrganizationId,
    OrganizationId,
    fde_core::economy::ContractId,
) {
    let a = OrganizationId(1);
    let b = OrganizationId(2);
    let mut cat = Catalogue::new(Catalogue::SCHEMA_VERSION);
    cat.insert(ResourceDefinition::new(
        ResourceId(1),
        "credit",
        ResourceKind::Fungible,
        "currency",
        "credit",
        3,
        true,
    ))
    .unwrap();
    let mut e = Economy::new(cat);
    let aa = e
        .create_account(AccountOwner::Organization(a), None)
        .unwrap();
    let ba = e
        .create_account(AccountOwner::Organization(b), None)
        .unwrap();
    let c = e
        .create_contract(
            aa,
            ba,
            ResourceId(1),
            ResourceId(1),
            q0(),
            q0(),
            1,
            Tick::ZERO,
        )
        .unwrap();
    (e, [a, b].into_iter().collect(), a, b, c)
}
fn desc() -> AssetDescription {
    AssetDescription {
        type_name: "building".into(),
        metadata: serde_json::json!({"name":"Hall"}),
    }
}
fn registry(
    e: &Economy,
    known: &BTreeSet<OrganizationId>,
    owner: OrganizationId,
    c: fde_core::economy::ContractId,
) -> AssetRegistry {
    let mut r = AssetRegistry::new();
    r.declare_asset(
        AssetId::new("asset:hall").unwrap(),
        owner,
        Some(LocationId(9)),
        desc(),
        Tick::ZERO,
        "created",
        0,
    )
    .unwrap();
    r.bind(
        Binding::new(owner, "hall", AssetId::new("asset:hall").unwrap(), c),
        known,
        e,
    )
    .unwrap();
    r
}

#[test]
fn actual_asset_identity_and_explicit_contract_binding_never_guess_from_label() {
    let (e, known, a, _, c) = fixture();
    let r = registry(&e, &known, a, c);
    assert_eq!(
        r.asset(&AssetId::new("asset:hall").unwrap())
            .unwrap()
            .owner(),
        a
    );
    assert_eq!(r.binding(a, "hall").unwrap().contract(), c);
    assert!(r.binding(a, "1").is_none());
}

#[test]
fn rejects_foreign_or_missing_contract_binding() {
    let (e, known, a, _, _) = fixture();
    let mut r = AssetRegistry::new();
    let id = AssetId::new("asset:hall").unwrap();
    r.declare_asset(id.clone(), a, None, desc(), Tick::ZERO, "created", 0)
        .unwrap();
    let bad = Binding::new(a, "hall", id, fde_core::economy::ContractId(999));
    assert_eq!(
        r.bind(bad, &known, &e),
        Err(fde_core::assets::AssetError::UnknownContract)
    );
}

#[test]
fn real_successor_label_collision_rolls_back_every_asset_and_binding() {
    let (e, known, a, b, c) = fixture();
    let mut r = registry(&e, &known, a, c);
    let annex = AssetId::new("asset:annex").unwrap();
    r.declare_asset(annex.clone(), b, None, desc(), Tick::ZERO, "created", 0)
        .unwrap();
    r.bind(Binding::new(b, "hall", annex, c), &known, &e)
        .unwrap();
    let before = r.clone();
    assert!(
        r.remap_batch(
            &[OwnershipChange {
                asset: AssetId::new("asset:hall").unwrap(),
                expected_owner: a,
                new_owner: b,
                tick: Tick::ZERO,
                cause: "merge".into(),
                operation_boundary: 0,
            }],
            &[],
            &e,
            &e,
            &known
        )
        .is_err()
    );
    assert_eq!(r, before);
    r.validate(&known, &e).unwrap();
}

#[test]
fn rejects_existing_contract_whose_real_accounts_belong_to_another_organization() {
    let (mut e, mut known, _a, b, _c) = fixture();
    let foreign = OrganizationId(3);
    known.insert(foreign);
    let fa = e
        .create_account(AccountOwner::Organization(foreign), None)
        .unwrap();
    let fb = e
        .create_account(AccountOwner::Organization(foreign), None)
        .unwrap();
    let foreign_contract = e
        .create_contract(
            fa,
            fb,
            ResourceId(1),
            ResourceId(1),
            q0(),
            q0(),
            1,
            Tick::ZERO,
        )
        .unwrap();
    let mut r = AssetRegistry::new();
    let id = AssetId::new("asset:foreign").unwrap();
    r.declare_asset(id.clone(), b, None, desc(), Tick::ZERO, "created", 0)
        .unwrap();
    assert!(
        r.bind(Binding::new(b, "foreign", id, foreign_contract), &known, &e)
            .is_err()
    );
}

#[test]
fn owner_remap_preserves_asset_identity_location_and_history_without_financial_mutation() {
    let (before, known, a, b, c) = fixture();
    let mut r = registry(&before, &known, a, c);
    let after = before.clone();
    let financial_before = serde_json::to_value(&before).unwrap();
    r.remap_batch(
        &[OwnershipChange {
            asset: AssetId::new("asset:hall").unwrap(),
            expected_owner: a,
            new_owner: b,
            tick: Tick::ZERO,
            cause: "merger".into(),
            operation_boundary: 0,
        }],
        &[],
        &before,
        &after,
        &known,
    )
    .unwrap();
    assert_eq!(
        r.asset(&AssetId::new("asset:hall").unwrap())
            .unwrap()
            .owner(),
        b
    );
    assert_eq!(
        r.asset(&AssetId::new("asset:hall").unwrap())
            .unwrap()
            .location(),
        Some(LocationId(9))
    );
    assert_eq!(
        r.history(&AssetId::new("asset:hall").unwrap())
            .unwrap()
            .len(),
        2
    );
    assert_eq!(serde_json::to_value(&before).unwrap(), financial_before);
    r.validate(&known, &after).unwrap();
    let json = serde_json::to_string(&r).unwrap();
    assert_eq!(
        AssetRegistry::from_json_with_context(&json, &known, &after).unwrap(),
        r
    );
}

#[test]
fn remap_rebinds_local_label_to_successor_without_retaining_an_invalid_old_binding() {
    let (e, known, a, b, c) = fixture();
    let mut r = registry(&e, &known, a, c);
    let id = AssetId::new("asset:hall").unwrap();
    r.remap_batch(
        &[OwnershipChange {
            asset: id.clone(),
            expected_owner: a,
            new_owner: b,
            tick: Tick::ZERO,
            cause: "merge".into(),
            operation_boundary: 0,
        }],
        &[Binding::new(b, "successor-hall", id.clone(), c)],
        &e,
        &e,
        &known,
    )
    .unwrap();
    assert!(r.binding(a, "hall").is_none());
    assert!(r.binding(b, "hall").is_none());
    assert_eq!(r.binding(b, "successor-hall").unwrap().asset(), &id);
    r.validate(&known, &e).unwrap();
}

#[test]
fn contextual_ingress_rejects_backdated_ownership_history() {
    let (e, known, a, b, c) = fixture();
    let mut r = registry(&e, &known, a, c);
    let id = AssetId::new("asset:hall").unwrap();
    r.remap_batch(
        &[OwnershipChange {
            asset: id.clone(),
            expected_owner: a,
            new_owner: b,
            tick: Tick::new(2),
            cause: "merge".into(),
            operation_boundary: 0,
        }],
        &[Binding::new(b, "hall", id, c)],
        &e,
        &e,
        &known,
    )
    .unwrap();
    let mut value = serde_json::to_value(&r).unwrap();
    // Remove bindings to isolate the ownership-history invariant.
    value["bindings"] = serde_json::json!([]);
    value["assets"]["asset:hall"]["history"][0]["tick"] = serde_json::json!(3);
    assert!(AssetRegistry::from_json_with_context(&value.to_string(), &known, &e).is_err());
}

#[test]
fn contextual_ingress_rejects_reused_global_ownership_sequences() {
    let (e, known, a, _, c) = fixture();
    let mut r = registry(&e, &known, a, c);
    r.declare_asset(
        AssetId::new("asset:annex").unwrap(),
        a,
        None,
        desc(),
        Tick::ZERO,
        "created",
        0,
    )
    .unwrap();
    let mut value = serde_json::to_value(&r).unwrap();
    value["assets"]["asset:annex"]["history"][0]["sequence"] = serde_json::json!(1);
    assert!(AssetRegistry::from_json_with_context(&value.to_string(), &known, &e).is_err());
}

#[test]
fn json_roundtrip_and_rejects_intrinsically_malformed_registry() {
    let (e, known, a, _, c) = fixture();
    let r = registry(&e, &known, a, c);
    let json = serde_json::to_string(&r).unwrap();
    let loaded = AssetRegistry::from_json_with_context(&json, &known, &e).unwrap();
    assert_eq!(loaded, r);
    assert!(AssetRegistry::from_json_with_context("{\"version\":77}", &known, &e).is_err());
}

#[test]
fn duplicate_target_labels_fail_atomically_unless_same_contract_coalesces() {
    let (e, known, a, b, c) = fixture();
    let mut r = registry(&e, &known, a, c);
    let before = r.clone();
    let change = OwnershipChange {
        asset: AssetId::new("asset:hall").unwrap(),
        expected_owner: a,
        new_owner: b,
        tick: Tick::ZERO,
        cause: "merge".into(),
        operation_boundary: 0,
    };
    let bad = Binding::new(b, "hall", AssetId::new("other").unwrap(), c);
    assert!(r.remap_batch(&[change], &[bad], &e, &e, &known).is_err());
    assert_eq!(r, before);
}

#[test]
fn failed_contextual_binding_does_not_commit_asset_remap_or_history() {
    let (mut e, mut known, a, b, c) = fixture();
    let foreign = OrganizationId(3);
    known.insert(foreign);
    let fa = e
        .create_account(AccountOwner::Organization(foreign), None)
        .unwrap();
    let fb = e
        .create_account(AccountOwner::Organization(foreign), None)
        .unwrap();
    let foreign_contract = e
        .create_contract(
            fa,
            fb,
            ResourceId(1),
            ResourceId(1),
            q0(),
            q0(),
            1,
            Tick::ZERO,
        )
        .unwrap();
    let mut r = registry(&e, &known, a, c);
    let before = r.clone();
    let change = OwnershipChange {
        asset: AssetId::new("asset:hall").unwrap(),
        expected_owner: a,
        new_owner: b,
        tick: Tick::ZERO,
        cause: "merge".into(),
        operation_boundary: 0,
    };
    let invalid = Binding::new(
        b,
        "hall",
        AssetId::new("asset:hall").unwrap(),
        foreign_contract,
    );
    assert!(
        r.remap_batch(&[change], &[invalid], &e, &e, &known)
            .is_err()
    );
    assert_eq!(r, before);
}

#[test]
fn malformed_ingress_and_malformed_identity_are_rejected() {
    let (e, known, a, _, c) = fixture();
    assert!(AssetId::new("  ").is_err());
    let r = registry(&e, &known, a, c);
    let mut value = serde_json::to_value(&r).unwrap();
    value["assets"]["asset:hall"]["history"][0]["sequence"] = serde_json::json!(0);
    assert!(AssetRegistry::from_json_with_context(&value.to_string(), &known, &e).is_err());
}

#[test]
fn direct_asset_id_deserialization_rejects_malformed_identity() {
    assert!(serde_json::from_str::<AssetId>("\"  \"").is_err());
}

#[test]
fn direct_registry_deserialization_rejects_intrinsically_malformed_history() {
    let (e, known, a, _, c) = fixture();
    let r = registry(&e, &known, a, c);
    let mut value = serde_json::to_value(&r).unwrap();
    value["assets"]["asset:hall"]["history"][0]["sequence"] = serde_json::json!(0);
    assert!(serde_json::from_value::<AssetRegistry>(value).is_err());
}

#[test]
fn direct_registry_ingress_checks_internal_binding_references_and_sequence_counter() {
    let (e, known, a, _, c) = fixture();
    let r = registry(&e, &known, a, c);
    let mut missing = serde_json::to_value(&r).unwrap();
    missing["bindings"][0]["asset"] = serde_json::json!("asset:missing");
    assert!(serde_json::from_value::<AssetRegistry>(missing).is_err());
    let mut wrong_owner = serde_json::to_value(&r).unwrap();
    wrong_owner["bindings"][0]["organization"] = serde_json::json!(2);
    assert!(serde_json::from_value::<AssetRegistry>(wrong_owner).is_err());
    let mut counter = serde_json::to_value(&r).unwrap();
    counter["next_sequence"] = serde_json::json!(99);
    assert!(serde_json::from_value::<AssetRegistry>(counter).is_err());
}

#[test]
fn rejects_unknown_organization_and_same_tick_history_is_sequence_ordered() {
    let (e, known, a, b, c) = fixture();
    let mut r = registry(&e, &known, a, c);
    let x = AssetId::new("asset:hall").unwrap();
    r.remap_batch(
        &[OwnershipChange {
            asset: x.clone(),
            expected_owner: a,
            new_owner: b,
            tick: Tick::ZERO,
            cause: "merge".into(),
            operation_boundary: 1,
        }],
        &[],
        &e,
        &e,
        &known,
    )
    .unwrap();
    assert!(
        r.remap_batch(
            &[OwnershipChange {
                asset: x.clone(),
                expected_owner: b,
                new_owner: OrganizationId(8),
                tick: Tick::ZERO,
                cause: "split".into(),
                operation_boundary: 2
            }],
            &[],
            &e,
            &e,
            &known
        )
        .is_err()
    );
    let h = r.history(&x).unwrap();
    assert_eq!(h[0].sequence, 1);
    assert_eq!(h[1].sequence, 2);
}
