use std::collections::BTreeMap;

use fde_core::{
    assets::{AssetDescription, AssetId, AssetRegistry, OwnershipChange},
    economy::Economy,
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{
        AuthorityGrant, CaseStage, Competency, Justice, LegalCase, LegalProfile, OrderAction,
    },
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::Catalogue,
    world::World,
};
use fde_types::{LocationId, OrganizationId, PersonId, Tick};

fn legal_world() -> World {
    let authority = OrganizationId(1);
    let subject = PersonId(1);
    let organization = Organization::new(
        authority,
        "Court",
        GovernancePolicy::Decentralized { local_limit: 1 },
    )
    .unwrap();
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: authority,
            competencies: vec![Competency::Investigate, Competency::IssueOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    justice
        .enqueue(LegalCase::new(
            "existing-case",
            subject,
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    justice
        .transition("existing-case", CaseStage::Reported, authority, Tick::ZERO)
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        BTreeMap::from([(subject, Individual::new(subject, "Subject"))]),
        Economy::new(Catalogue::new(1)),
        Institutions::new([organization]).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world
        .issue_legal_order(authority, subject, OrderAction::Custody, "district", None)
        .unwrap();
    world
}

fn schema_two_snapshot(world: &World) -> serde_json::Value {
    let mut snapshot = serde_json::to_value(world).unwrap();
    let fields = snapshot.as_object_mut().unwrap();
    fields.insert("schema_version".into(), serde_json::json!(2));
    fields.remove("assets");
    fields.remove("asset_bootstrap");
    snapshot
}

#[test]
fn schema_two_legal_history_migrates_without_rewriting_legal_evidence() {
    let original = legal_world();
    let legacy = schema_two_snapshot(&original);
    assert!(legacy.get("assets").is_none());
    assert!(legacy.get("asset_bootstrap").is_none());
    let upgraded: World = serde_json::from_value(legacy).unwrap();
    assert_eq!(upgraded, original);
    assert_eq!(upgraded.justice(), original.justice());
    assert_eq!(upgraded.economy(), original.economy());
    assert_eq!(
        serde_json::to_value(&upgraded).unwrap()["schema_version"],
        World::SCHEMA_VERSION
    );
    upgraded.validate().unwrap();
}

#[test]
fn legacy_unmapped_labels_are_rejected_instead_of_dropped_or_parsed() {
    for category in ["assets", "contracts"] {
        let mut legacy = schema_two_snapshot(&legal_world());
        legacy["institutions"]["organizations"]["1"][category] = serde_json::json!(["1"]);
        assert!(
            serde_json::from_value::<World>(legacy).is_err(),
            "unmapped {category} must not be interpreted as canonical IDs"
        );
    }
}

#[test]
fn schema_three_requires_registry_and_bootstrap_fields_even_when_empty() {
    // Keep this a schema-3 regression after later schema upgrades.
    let mut original = serde_json::to_value(legal_world()).unwrap();
    original["schema_version"] = serde_json::json!(3);
    original.as_object_mut().unwrap().remove("logistics");
    assert_eq!(original["schema_version"], 3);
    serde_json::from_value::<World>(original.clone()).unwrap();
    for removed in [
        vec!["assets"],
        vec!["asset_bootstrap"],
        vec!["assets", "asset_bootstrap"],
    ] {
        let mut incomplete = original.clone();
        for field in &removed {
            incomplete.as_object_mut().unwrap().remove(*field);
        }
        assert!(
            serde_json::from_value::<World>(incomplete).is_err(),
            "current-schema fields cannot silently default after removing {removed:?}"
        );
    }
}

#[test]
fn legacy_transferred_label_history_requires_explicit_recovery() {
    for marker in ["asset_transferred:hall:0", "contract_transferred:supply:0"] {
        let mut legacy = schema_two_snapshot(&legal_world());
        legacy["institutions"]["organizations"]["1"]["history"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!(marker));
        assert!(
            serde_json::from_value::<World>(legacy).is_err(),
            "legacy transfer history cannot recover canonical references from {marker}"
        );
    }
}

#[test]
fn explicit_bootstrap_preserves_imported_asset_history_and_blocks_downgrade() {
    let first = OrganizationId(1);
    let second = OrganizationId(2);
    let economy = Economy::new(Catalogue::new(1));
    let known = [first, second].into_iter().collect();
    let id = AssetId::new("canonical:imported-building").unwrap();
    let mut assets = AssetRegistry::new();
    assets
        .declare_asset(
            id.clone(),
            first,
            Some(LocationId(9)),
            AssetDescription {
                type_name: "building".into(),
                metadata: serde_json::json!({"name": "Historical hall"}),
            },
            Tick::ZERO,
            "original declaration",
            0,
        )
        .unwrap();
    assets
        .remap_batch(
            &[OwnershipChange {
                asset: id.clone(),
                expected_owner: first,
                new_owner: second,
                tick: Tick::new(1),
                cause: "pre-World transfer".into(),
                operation_boundary: 0,
            }],
            &[],
            &economy,
            &economy,
            &known,
        )
        .unwrap();
    let organizations = [first, second].map(|organization| {
        Organization::new(
            organization,
            format!("Organization {}", organization.0),
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap()
    });
    let world = World::new_with_assets(
        Tick::new(1),
        BTreeMap::new(),
        economy,
        Institutions::new(organizations).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        assets.clone(),
    )
    .unwrap();
    assert_eq!(world.assets(), &assets);
    assert_eq!(world.assets().asset(&id).unwrap().history().len(), 2);
    let snapshot = serde_json::to_value(&world).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(snapshot.clone()).unwrap(),
        world
    );
    for mutation in ["erase", "redirect", "relocate"] {
        let mut corrupted = snapshot.clone();
        match mutation {
            "erase" => corrupted["assets"] = serde_json::to_value(AssetRegistry::new()).unwrap(),
            "redirect" => {
                corrupted["assets"]["assets"][id.as_str()]["owner"] = serde_json::json!(first.0);
                corrupted["assets"]["assets"][id.as_str()]["history"][1]["owner"] =
                    serde_json::json!(first.0);
            }
            "relocate" => {
                corrupted["assets"]["assets"][id.as_str()]["location"] = serde_json::json!(99);
            }
            _ => unreachable!(),
        }
        // Each mutation is valid in isolation; World must enforce the original witness too.
        AssetRegistry::from_json_with_context(
            &corrupted["assets"].to_string(),
            &known,
            world.economy(),
        )
        .unwrap();
        assert!(
            serde_json::from_value::<World>(corrupted).is_err(),
            "{mutation} must not bypass the unchanged bootstrap witness"
        );
    }
    for version in [1, 2] {
        let mut downgraded = snapshot.clone();
        downgraded["schema_version"] = serde_json::json!(version);
        assert!(
            serde_json::from_value::<World>(downgraded).is_err(),
            "claiming schema {version} must not discard nonempty asset state"
        );
    }
}
