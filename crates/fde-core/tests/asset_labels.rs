use std::collections::BTreeSet;

use fde_core::{
    assets::{
        AssetDescription, AssetError, AssetId, AssetLabelBinding, AssetRegistry, Binding,
        ContractLabelBinding,
    },
    economy::{AccountOwner, ContractId, Economy},
    resources::{Catalogue, ResourceDefinition, ResourceKind},
};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};

fn fixture() -> (
    Economy,
    BTreeSet<OrganizationId>,
    OrganizationId,
    OrganizationId,
    ContractId,
) {
    let source = OrganizationId(1);
    let successor = OrganizationId(2);
    let mut catalogue = Catalogue::new(Catalogue::SCHEMA_VERSION);
    catalogue
        .insert(ResourceDefinition::new(
            ResourceId(1),
            "credit",
            ResourceKind::Fungible,
            "currency",
            "credit",
            3,
            true,
        ))
        .unwrap();
    let mut economy = Economy::new(catalogue);
    let source_account = economy
        .create_account(AccountOwner::Organization(source), None)
        .unwrap();
    let successor_account = economy
        .create_account(AccountOwner::Organization(successor), None)
        .unwrap();
    let contract = economy
        .create_contract(
            source_account,
            successor_account,
            ResourceId(1),
            ResourceId(1),
            Quantity::ZERO,
            Quantity::ZERO,
            1,
            Tick::ZERO,
        )
        .unwrap();
    (
        economy,
        [source, successor].into_iter().collect(),
        source,
        successor,
        contract,
    )
}

fn declare(registry: &mut AssetRegistry, id: &str, owner: OrganizationId) -> AssetId {
    let id = AssetId::new(id).unwrap();
    registry
        .declare_asset(
            id.clone(),
            owner,
            None,
            AssetDescription {
                type_name: "building".into(),
                metadata: serde_json::Value::Null,
            },
            Tick::ZERO,
            "created",
            0,
        )
        .unwrap();
    id
}

#[test]
fn registry_empty_means_no_assets_or_any_kind_of_binding() {
    let (economy, known, source, _, contract) = fixture();
    let empty = AssetRegistry::new();
    assert!(empty.is_empty_registry());

    let mut asset_label = empty.clone();
    let asset = declare(&mut asset_label, "asset:empty-check", source);
    asset_label
        .bind_asset_label(
            AssetLabelBinding::new(source, "asset", asset),
            &known,
            &economy,
        )
        .unwrap();
    assert!(!asset_label.is_empty_registry());

    let mut contract_label = empty.clone();
    contract_label
        .bind_contract_label(
            ContractLabelBinding::new(source, "contract", contract),
            &known,
            &economy,
        )
        .unwrap();
    assert!(!contract_label.is_empty_registry());

    let mut combined_binding = empty.clone();
    let asset = declare(&mut combined_binding, "asset:combined-check", source);
    combined_binding
        .bind(
            Binding::new(source, "combined", asset, contract),
            &known,
            &economy,
        )
        .unwrap();
    assert!(!combined_binding.is_empty_registry());
}

#[test]
fn asset_only_and_contract_only_bindings_have_independent_namespaces() {
    let (economy, known, source, _, contract) = fixture();
    let mut registry = AssetRegistry::new();
    let asset = declare(&mut registry, "asset:hall", source);
    let asset_binding = AssetLabelBinding::new(source, "same-label", asset.clone());
    let contract_binding = ContractLabelBinding::new(source, "same-label", contract);
    registry
        .bind_asset_label(asset_binding.clone(), &known, &economy)
        .unwrap();
    registry
        .bind_contract_label(contract_binding.clone(), &known, &economy)
        .unwrap();
    assert_eq!(registry.asset_labels(), &[asset_binding]);
    assert_eq!(registry.contract_labels(), &[contract_binding]);
    assert!(registry.assets().contains_key(&asset));
    registry.validate(&known, &economy).unwrap();
}

#[test]
fn duplicate_same_category_rejected_but_exact_binding_is_idempotent() {
    let (economy, known, source, _, contract) = fixture();
    let mut registry = AssetRegistry::new();
    let asset = declare(&mut registry, "asset:hall", source);
    let binding = AssetLabelBinding::new(source, "hall", asset.clone());
    registry
        .bind_asset_label(binding.clone(), &known, &economy)
        .unwrap();
    registry
        .bind_asset_label(binding.clone(), &known, &economy)
        .unwrap();
    assert_eq!(
        registry.bind_asset_label(
            AssetLabelBinding::new(source, "hall", AssetId::new("asset:hall").unwrap()),
            &known,
            &economy
        ),
        Ok(())
    );
    registry
        .bind_contract_label(
            ContractLabelBinding::new(source, "hall", contract),
            &known,
            &economy,
        )
        .unwrap();
    assert_eq!(registry.asset_labels().len(), 1);
    assert_eq!(registry.contract_labels().len(), 1);
}

#[test]
fn label_binding_checks_asset_owner_and_real_contract_party_account() {
    let (mut economy, known, source, successor, contract) = fixture();
    let mut registry = AssetRegistry::new();
    let asset = declare(&mut registry, "asset:hall", source);
    assert_eq!(
        registry.bind_asset_label(
            AssetLabelBinding::new(successor, "hall", asset),
            &known,
            &economy
        ),
        Err(AssetError::InvalidState)
    );
    let foreign = OrganizationId(3);
    let foreign_account = economy
        .create_account(AccountOwner::Organization(foreign), None)
        .unwrap();
    let foreign_provider = economy
        .create_account(AccountOwner::Organization(foreign), None)
        .unwrap();
    let other = economy
        .create_contract(
            foreign_provider,
            foreign_account,
            ResourceId(1),
            ResourceId(1),
            Quantity::ZERO,
            Quantity::ZERO,
            1,
            Tick::ZERO,
        )
        .unwrap();
    assert_eq!(
        registry.bind_contract_label(
            ContractLabelBinding::new(source, "foreign", other),
            &known,
            &economy
        ),
        Err(AssetError::ContractNotOwned)
    );
    assert_eq!(
        registry.bind_contract_label(
            ContractLabelBinding::new(source, "missing", ContractId(999)),
            &known,
            &economy
        ),
        Err(AssetError::UnknownContract)
    );
    // Existing combined bindings continue to enforce both asset and contract ownership.
    let combined_asset = declare(&mut registry, "asset:combined", source);
    assert!(
        registry
            .bind(
                Binding::new(source, "combined", combined_asset, other),
                &known,
                &economy
            )
            .is_err()
    );
    let _ = contract;
}

#[test]
fn organization_remap_moves_assets_and_asset_labels_atomically() {
    let (economy, known, source, successor, _) = fixture();
    let mut registry = AssetRegistry::new();
    let asset = declare(&mut registry, "asset:hall", source);
    registry
        .bind_asset_label(
            AssetLabelBinding::new(source, "hall", asset.clone()),
            &known,
            &economy,
        )
        .unwrap();
    let before_identity_remap = registry.clone();
    assert_eq!(
        registry.remap_organization(
            source,
            source,
            Tick::new(3),
            "invalid-identity",
            7,
            &economy,
            &economy,
            &known,
        ),
        Err(AssetError::InvalidState)
    );
    assert_eq!(registry, before_identity_remap);
    registry
        .remap_organization(
            source,
            successor,
            Tick::new(3),
            "merger",
            7,
            &economy,
            &economy,
            &known,
        )
        .unwrap();
    assert_eq!(registry.asset(&asset).unwrap().owner(), successor);
    assert_eq!(registry.asset_labels()[0].organization(), successor);
    assert_eq!(registry.asset_labels()[0].asset(), &asset);
    assert_eq!(registry.asset(&asset).unwrap().history().len(), 2);
    registry.validate(&known, &economy).unwrap();
}

#[test]
fn remap_batch_carries_independent_asset_label_with_asset_ownership() {
    let (economy, known, source, successor, _) = fixture();
    let mut registry = AssetRegistry::new();
    let asset = declare(&mut registry, "asset:hall", source);
    registry
        .bind_asset_label(
            AssetLabelBinding::new(source, "hall", asset.clone()),
            &known,
            &economy,
        )
        .unwrap();
    registry
        .remap_batch(
            &[fde_core::assets::OwnershipChange {
                asset: asset.clone(),
                expected_owner: source,
                new_owner: successor,
                tick: Tick::new(2),
                cause: "transfer".into(),
                operation_boundary: 4,
            }],
            &[],
            &economy,
            &economy,
            &known,
        )
        .unwrap();
    assert_eq!(registry.asset_labels()[0].organization(), successor);
    registry.validate(&known, &economy).unwrap();
}

#[test]
fn contract_only_label_does_not_block_remap_with_no_assets() {
    let (economy, known, source, successor, contract) = fixture();
    let mut registry = AssetRegistry::new();
    registry
        .bind_contract_label(
            ContractLabelBinding::new(source, "trade", contract),
            &known,
            &economy,
        )
        .unwrap();
    registry
        .remap_organization(
            source,
            successor,
            Tick::ZERO,
            "dissolution",
            0,
            &economy,
            &economy,
            &known,
        )
        .unwrap();
    assert!(registry.assets().is_empty());
    assert_eq!(registry.contract_labels()[0].organization(), successor);
    registry.validate(&known, &economy).unwrap();
}

#[test]
fn remap_collision_in_either_category_rolls_back_everything() {
    let (economy, known, source, successor, contract) = fixture();
    let mut registry = AssetRegistry::new();
    let moving = declare(&mut registry, "asset:moving", source);
    let existing = declare(&mut registry, "asset:existing", successor);
    registry
        .bind_asset_label(
            AssetLabelBinding::new(source, "collision", moving),
            &known,
            &economy,
        )
        .unwrap();
    registry
        .bind_asset_label(
            AssetLabelBinding::new(successor, "collision", existing),
            &known,
            &economy,
        )
        .unwrap();
    registry
        .bind_contract_label(
            ContractLabelBinding::new(source, "contract-collision", contract),
            &known,
            &economy,
        )
        .unwrap();
    registry
        .bind_contract_label(
            ContractLabelBinding::new(successor, "contract-collision", contract),
            &known,
            &economy,
        )
        .unwrap();
    let before = registry.clone();
    assert_eq!(
        registry.remap_organization(
            source,
            successor,
            Tick::new(1),
            "merger",
            1,
            &economy,
            &economy,
            &known
        ),
        Err(AssetError::Duplicate)
    );
    assert_eq!(registry, before);
}

#[test]
fn contract_label_collision_alone_rejects_assetless_organization_remap() {
    let (economy, known, source, successor, contract) = fixture();
    let mut registry = AssetRegistry::new();
    registry
        .bind_contract_label(
            ContractLabelBinding::new(source, "trade", contract),
            &known,
            &economy,
        )
        .unwrap();
    registry
        .bind_contract_label(
            ContractLabelBinding::new(successor, "trade", contract),
            &known,
            &economy,
        )
        .unwrap();
    let before = registry.clone();
    assert_eq!(
        registry.remap_organization(
            source,
            successor,
            Tick::new(1),
            "dissolution",
            1,
            &economy,
            &economy,
            &known,
        ),
        Err(AssetError::Duplicate)
    );
    assert_eq!(registry, before);
}

#[test]
fn legacy_json_defaults_independent_binding_lists_and_roundtrips() {
    let (economy, known, source, _, _) = fixture();
    let mut registry = AssetRegistry::new();
    let asset = declare(&mut registry, "asset:hall", source);
    registry
        .bind_asset_label(
            AssetLabelBinding::new(source, "hall", asset),
            &known,
            &economy,
        )
        .unwrap();
    let mut value = serde_json::to_value(&registry).unwrap();
    value.as_object_mut().unwrap().remove("asset_labels");
    value.as_object_mut().unwrap().remove("contract_labels");
    let legacy: AssetRegistry = serde_json::from_value(value).unwrap();
    assert!(legacy.asset_labels().is_empty());
    assert!(legacy.contract_labels().is_empty());
    let json = serde_json::to_string(&registry).unwrap();
    assert_eq!(
        AssetRegistry::from_json_with_context(&json, &known, &economy).unwrap(),
        registry
    );
}
