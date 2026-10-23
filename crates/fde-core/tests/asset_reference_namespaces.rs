use std::collections::BTreeSet;

use fde_core::{
    assets::{
        AssetDescription, AssetId, AssetLabelBinding, AssetRegistry, Binding, ContractLabelBinding,
    },
    economy::{AccountOwner, Economy},
    resources::{Catalogue, ResourceDefinition, ResourceKind},
};
use fde_types::{OrganizationId, Quantity, ResourceId, Tick};

fn check_combined_and_independent_namespaces(combined_first: bool) {
    let organization = OrganizationId(1);
    let known = BTreeSet::from([organization]);
    let mut catalogue = Catalogue::new(1);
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
    let customer = economy
        .create_account(AccountOwner::Organization(organization), None)
        .unwrap();
    let provider = economy
        .create_account(AccountOwner::Organization(organization), None)
        .unwrap();
    let contract = economy
        .create_contract(
            customer,
            provider,
            ResourceId(1),
            ResourceId(1),
            Quantity::ZERO,
            Quantity::ZERO,
            1,
            Tick::ZERO,
        )
        .unwrap();
    let mut registry = AssetRegistry::new();
    let asset = AssetId::new("canonical:hall").unwrap();
    registry
        .declare_asset(
            asset.clone(),
            organization,
            None,
            AssetDescription {
                type_name: "building".into(),
                metadata: serde_json::Value::Null,
            },
            Tick::ZERO,
            "bootstrap",
            0,
        )
        .unwrap();
    let combined = Binding::new(organization, "hall", asset.clone(), contract);
    if combined_first {
        registry.bind(combined.clone(), &known, &economy).unwrap();
    }
    registry
        .bind_asset_label(
            AssetLabelBinding::new(organization, "hall", asset),
            &known,
            &economy,
        )
        .unwrap();
    registry
        .bind_contract_label(
            ContractLabelBinding::new(organization, "hall", contract),
            &known,
            &economy,
        )
        .unwrap();
    if !combined_first {
        registry.bind(combined.clone(), &known, &economy).unwrap();
    }
    assert_eq!(registry.binding(organization, "hall"), Some(&combined));
    assert_eq!(registry.asset_labels().len(), 1);
    assert_eq!(registry.contract_labels().len(), 1);
    registry.validate(&known, &economy).unwrap();
    let json = serde_json::to_string(&registry).unwrap();
    assert_eq!(
        AssetRegistry::from_json_with_context(&json, &known, &economy).unwrap(),
        registry
    );
}

#[test]
fn combined_binding_does_not_occupy_independent_label_namespaces() {
    check_combined_and_independent_namespaces(true);
}

#[test]
fn adding_combined_binding_after_independent_labels_keeps_registry_valid() {
    check_combined_and_independent_namespaces(false);
}
