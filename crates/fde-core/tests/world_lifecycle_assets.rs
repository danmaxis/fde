use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    assets::{
        AssetDescription, AssetId, AssetLabelBinding, AssetRegistry, Binding, ContractLabelBinding,
    },
    economy::{AccountOwner, Economy, OwnershipRemap, RouteSummary, ShipmentStatus, StockLocation},
    institutions::{GovernancePolicy, Institutions, LifecycleMode, Organization},
    justice::{AuthorityGrant, CaseStage, Competency, Justice, LegalCase, LegalCost, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{LifecycleRequest, World, WorldError},
};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const SOURCE: OrganizationId = OrganizationId(10);
const TARGET: OrganizationId = OrganizationId(20);
const UNRELATED: OrganizationId = OrganizationId(30);
const FINAL: OrganizationId = OrganizationId(40);
const FARM_ASSET: &str = "asset-source-farm";
const FARM_LABEL: &str = "operating";
const SUPPLY_LABEL: &str = "operating";
const SHARED_CONTRACT_LABEL: &str = "shared-contract";

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

#[test]
fn merge_novates_real_asset_and_contract_references_without_changing_economy() {
    let (mut world, account) = fixture(&[SOURCE, TARGET], true, true, true, false, false);
    let economy_before = world.economy().clone();
    let mut expected_economy = economy_before.clone();
    expected_economy
        .remap_ownership_batch(
            &[OwnershipRemap {
                account,
                expected_owner: AccountOwner::Organization(SOURCE),
                new_owner: AccountOwner::Organization(TARGET),
            }],
            Tick::ZERO,
            "world_merge",
        )
        .unwrap();

    merge(&mut world, SOURCE, TARGET, PersonId(2));

    assert_eq!(world.economy(), &expected_economy);
    assert!(world.institutions().organizations[&SOURCE].dissolved);
    assert_eq!(world.assets().assets().len(), 1);
    let asset_id = AssetId::new(FARM_ASSET).unwrap();
    let asset = world.assets().asset(&asset_id).unwrap();
    assert_eq!(asset.owner(), TARGET);
    assert_eq!(asset.location(), Some(LocationId(7)));
    assert_eq!(asset.history().len(), 2);
    assert_eq!(asset.history()[0].owner, SOURCE);
    assert_eq!(asset.history()[1].owner, TARGET);
    assert_eq!(world.assets().asset_labels()[0].organization(), TARGET);
    assert_eq!(world.assets().asset_labels()[0].asset(), &asset_id);
    assert_eq!(world.assets().contract_labels()[0].organization(), TARGET);
    assert_eq!(
        world.assets().binding(TARGET, FARM_LABEL).unwrap().asset(),
        &asset_id
    );
    assert_eq!(
        world.assets().contract_labels()[0].contract(),
        world.economy().contracts.keys().next().copied().unwrap()
    );
    assert_eq!(
        world.institutions().organizations[&TARGET].assets,
        [FARM_LABEL]
    );
    assert_eq!(
        world.institutions().organizations[&TARGET].contracts,
        [SUPPLY_LABEL]
    );

    let restored: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
}

#[test]
fn bootstrap_requires_explicit_registry_for_resolved_labels() {
    let (world, _) = fixture(&[SOURCE, TARGET], true, true, true, false, false);
    let result = World::new(
        world.tick(),
        world.people().clone(),
        world.economy().clone(),
        world.institutions().clone(),
        world.justice().clone(),
        world.action_config().clone(),
        world.decision_config().clone(),
    );
    assert!(
        result.is_err(),
        "legacy bootstrap must not invent canonical references"
    );
}

#[test]
fn erased_bootstrap_registry_or_lifecycle_journal_is_rejected() {
    let (mut world, _) = fixture(&[SOURCE, TARGET], true, true, true, false, false);
    merge(&mut world, SOURCE, TARGET, PersonId(2));
    let mut snapshot = serde_json::to_value(&world).unwrap();

    snapshot["asset_bootstrap"] = serde_json::to_value(AssetRegistry::new()).unwrap();
    assert!(serde_json::from_value::<World>(snapshot.clone()).is_err());

    snapshot = serde_json::to_value(&world).unwrap();
    snapshot["lifecycle_journal"][0]["transferred_asset_ids"] = serde_json::json!([]);
    assert!(serde_json::from_value::<World>(snapshot).is_err());

    snapshot = serde_json::to_value(&world).unwrap();
    snapshot["assets"]["assets"][FARM_ASSET]["owner"] = serde_json::json!(999);
    assert!(serde_json::from_value::<World>(snapshot).is_err());

    snapshot = serde_json::to_value(&world).unwrap();
    snapshot["asset_bootstrap"]["assets"][FARM_ASSET]["owner"] = serde_json::json!(999);
    assert!(serde_json::from_value::<World>(snapshot).is_err());

    snapshot = serde_json::to_value(&world).unwrap();
    snapshot["assets"]["asset_labels"][0]["asset"] = serde_json::json!("unknown-asset");
    assert!(serde_json::from_value::<World>(snapshot).is_err());

    snapshot = serde_json::to_value(&world).unwrap();
    snapshot["assets"]["asset_labels"] = serde_json::json!([]);
    assert!(serde_json::from_value::<World>(snapshot).is_err());
}

#[test]
fn asset_and_contract_categories_allow_the_same_label_for_unrelated_references() {
    let (world, _) = fixture(&[SOURCE, TARGET], true, true, true, false, false);
    let asset_label = world
        .assets()
        .asset_labels()
        .iter()
        .find(|b| b.label() == FARM_LABEL)
        .unwrap();
    let contract_label = world
        .assets()
        .contract_labels()
        .iter()
        .find(|b| b.label() == SUPPLY_LABEL)
        .unwrap();
    assert_eq!(asset_label.label(), contract_label.label());
    assert_eq!(asset_label.asset().as_str(), FARM_ASSET);
    assert_eq!(
        contract_label.contract(),
        *world.economy().contracts.keys().next().unwrap()
    );
}

#[test]
fn unlabeled_canonical_assets_also_follow_their_owner() {
    let (mut world, _) = fixture(&[SOURCE, TARGET], false, false, true, false, false);
    let id = AssetId::new(FARM_ASSET).unwrap();
    assert!(world.assets().asset_labels().is_empty());
    assert!(world.assets().contract_labels().is_empty());

    merge(&mut world, SOURCE, TARGET, PersonId(2));

    assert_eq!(world.assets().asset(&id).unwrap().owner(), TARGET);
    assert!(world.assets().asset_labels().is_empty());
}

#[test]
fn labeled_asset_only_organization_transfers_without_any_contracts() {
    let (mut world, account) = fixture(&[SOURCE, TARGET], true, false, true, false, false);
    assert_eq!(world.assets().asset_labels().len(), 1);
    assert!(world.assets().contract_labels().is_empty());
    assert!(world.economy().contracts.is_empty());
    let before = world.economy().clone();
    let mut expected = before.clone();
    expected
        .remap_ownership_batch(
            &[OwnershipRemap {
                account,
                expected_owner: AccountOwner::Organization(SOURCE),
                new_owner: AccountOwner::Organization(TARGET),
            }],
            Tick::ZERO,
            "world_merge",
        )
        .unwrap();

    merge(&mut world, SOURCE, TARGET, PersonId(2));

    assert_eq!(world.economy(), &expected);
    assert_eq!(world.assets().asset_labels().len(), 1);
    assert!(world.assets().contract_labels().is_empty());
    assert!(world.economy().contracts.is_empty());
    let asset = world
        .assets()
        .asset(&AssetId::new(FARM_ASSET).unwrap())
        .unwrap();
    assert_eq!(asset.owner(), TARGET);
    assert_eq!(asset.location(), Some(LocationId(7)));
    assert_eq!(
        asset
            .history()
            .iter()
            .map(|event| event.owner)
            .collect::<Vec<_>>(),
        [SOURCE, TARGET]
    );
    let restored: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
}

#[test]
fn same_category_successor_label_collision_rolls_back_every_store() {
    let (mut world, _) = fixture(&[SOURCE, TARGET], true, false, true, true, false);
    let before = world.clone();
    let mut request = LifecycleRequest::merge(SOURCE, TARGET, PersonId(2), Tick::ZERO);
    request.source_authorization.actor = PersonId(1);
    let result = world.merge_organizations(request);
    assert_eq!(result, Err(WorldError::InvalidBinding));
    assert_eq!(world, before);
}

#[test]
fn same_canonical_contract_label_collision_rolls_back_merge_atomically() {
    let (mut world, _) = fixture(&[SOURCE, TARGET], false, false, false, false, true);
    let before = world.clone();
    let mut request = LifecycleRequest::merge(SOURCE, TARGET, PersonId(2), Tick::ZERO);
    request.source_authorization.actor = PersonId(1);
    assert_eq!(
        world.merge_organizations(request),
        Err(WorldError::InvalidBinding)
    );
    assert_eq!(world, before);
}

#[test]
fn merge_then_dissolve_at_tick_zero_preserves_all_canonical_references() {
    let (mut world, account) =
        fixture(&[SOURCE, TARGET, UNRELATED], true, true, true, false, false);
    let mut expected = world.economy().clone();
    expected
        .remap_ownership_batch(
            &[OwnershipRemap {
                account,
                expected_owner: AccountOwner::Organization(SOURCE),
                new_owner: AccountOwner::Organization(TARGET),
            }],
            Tick::ZERO,
            "world_merge",
        )
        .unwrap();
    expected
        .remap_ownership_batch(
            &[OwnershipRemap {
                account,
                expected_owner: AccountOwner::Organization(TARGET),
                new_owner: AccountOwner::Organization(UNRELATED),
            }],
            Tick::ZERO,
            "world_dissolve",
        )
        .unwrap();

    merge(&mut world, SOURCE, TARGET, PersonId(2));
    let mut request = LifecycleRequest::dissolve(TARGET, UNRELATED, PersonId(3), Tick::ZERO);
    request.source_authorization.actor = PersonId(2);
    world.dissolve_organization(request).unwrap();

    assert_eq!(world.economy(), &expected);
    assert!(world.institutions().organizations[&SOURCE].dissolved);
    assert_eq!(
        world.assets().assets().values().next().unwrap().owner(),
        UNRELATED
    );
    assert!(
        world
            .assets()
            .asset_labels()
            .iter()
            .all(|binding| binding.organization() == UNRELATED)
    );
    assert!(
        world
            .assets()
            .contract_labels()
            .iter()
            .all(|binding| binding.organization() == UNRELATED)
    );
}

#[test]
fn lifecycle_chain_at_ticks_seven_eight_nine_preserves_canonical_ids_and_history() {
    let (mut world, account) = fixture(
        &[SOURCE, TARGET, UNRELATED, FINAL],
        true,
        true,
        true,
        false,
        false,
    );
    world.set_tick(Tick::new(7)).unwrap();
    let mut expected = world.economy().clone();
    expected
        .remap_ownership_batch(
            &[OwnershipRemap {
                account,
                expected_owner: AccountOwner::Organization(SOURCE),
                new_owner: AccountOwner::Organization(TARGET),
            }],
            Tick::new(7),
            "world_merge",
        )
        .unwrap();
    expected
        .remap_ownership_batch(
            &[OwnershipRemap {
                account,
                expected_owner: AccountOwner::Organization(TARGET),
                new_owner: AccountOwner::Organization(UNRELATED),
            }],
            Tick::new(8),
            "world_merge",
        )
        .unwrap();
    expected
        .remap_ownership_batch(
            &[OwnershipRemap {
                account,
                expected_owner: AccountOwner::Organization(UNRELATED),
                new_owner: AccountOwner::Organization(FINAL),
            }],
            Tick::new(9),
            "world_merge",
        )
        .unwrap();

    merge(&mut world, SOURCE, TARGET, PersonId(2));
    world.set_tick(Tick::new(8)).unwrap();
    merge(&mut world, TARGET, UNRELATED, PersonId(3));
    world.set_tick(Tick::new(9)).unwrap();
    merge(&mut world, UNRELATED, FINAL, PersonId(4));

    assert_eq!(world.economy(), &expected);
    assert!(world.institutions().organizations[&SOURCE].dissolved);
    assert!(world.institutions().organizations[&TARGET].dissolved);
    assert!(world.institutions().organizations[&UNRELATED].dissolved);
    let asset = world
        .assets()
        .asset(&AssetId::new(FARM_ASSET).unwrap())
        .unwrap();
    assert_eq!(asset.owner(), FINAL);
    assert_eq!(
        asset
            .history()
            .iter()
            .map(|event| event.owner)
            .collect::<Vec<_>>(),
        [SOURCE, TARGET, UNRELATED, FINAL]
    );
    assert_eq!(world.assets().asset_labels()[0].organization(), FINAL);
    assert_eq!(world.assets().contract_labels()[0].organization(), FINAL);
}

#[test]
fn contract_only_source_can_merge_without_asset_references() {
    let (mut world, _) = fixture(&[SOURCE, TARGET], false, true, false, false, false);
    assert!(
        world.institutions().organizations[&SOURCE]
            .assets
            .is_empty()
    );
    assert_eq!(world.assets().assets().len(), 0);
    assert_eq!(world.assets().contract_labels().len(), 1);

    merge(&mut world, SOURCE, TARGET, PersonId(2));

    assert_eq!(world.assets().assets().len(), 0);
    assert_eq!(world.assets().contract_labels()[0].organization(), TARGET);
    assert_eq!(
        world.institutions().organizations[&TARGET].contracts,
        [SUPPLY_LABEL]
    );
}

#[test]
fn in_transit_escrow_arrears_and_paid_legal_receipt_survive_same_tick_merge_then_dissolve() {
    let (mut world, source_accounts, shipment, arrears_contract, payment_account) =
        composed_logistics_legal_fixture();
    let before_economy = world.economy().clone();
    let before_receipt = world.case_cost_receipts()[0].clone();
    let mut expected_contract_labels: Vec<_> = world
        .assets()
        .contract_labels()
        .iter()
        .map(|binding| ContractLabelBinding::new(UNRELATED, binding.label(), binding.contract()))
        .collect();
    expected_contract_labels.sort_by(|left, right| left.label().cmp(right.label()));
    assert_eq!(
        before_economy.shipments[&shipment].status,
        ShipmentStatus::InTransit
    );
    assert_eq!(before_economy.shipments[&shipment].quantity, q(2));
    assert_eq!(before_economy.contracts[&arrears_contract].arrears, 1);
    assert!(before_economy.contracts[&arrears_contract].active);
    let escrow_id = before_economy.shipments[&shipment]
        .escrow_reservation
        .expect("dispatched remote-contract cargo retains its escrow reservation id");
    let escrow = &before_economy.reservations[&escrow_id];
    assert_eq!(escrow.account, payment_account);
    assert_eq!(escrow.resource, ResourceId(1));
    assert_eq!(escrow.quantity, q(3));
    assert_eq!(escrow.purpose, "remote_contract_escrow");
    assert_eq!(
        before_economy.contracts[&before_economy.shipments[&shipment].contract.unwrap()]
            .payment_reservation,
        Some(escrow_id)
    );
    let paid_ledger = before_economy
        .ledger
        .iter()
        .find(|entry| entry.id == before_receipt.ledger_id)
        .unwrap();
    assert!(paid_ledger.quantity > Quantity::ZERO);

    let mut expected_economy = before_economy.clone();
    let remaps = |old, new| {
        source_accounts
            .iter()
            .map(|account| OwnershipRemap {
                account: *account,
                expected_owner: AccountOwner::Organization(old),
                new_owner: AccountOwner::Organization(new),
            })
            .collect::<Vec<_>>()
    };
    expected_economy
        .remap_ownership_batch(&remaps(SOURCE, TARGET), world.tick(), "world_merge")
        .unwrap();
    expected_economy
        .remap_ownership_batch(&remaps(TARGET, UNRELATED), world.tick(), "world_dissolve")
        .unwrap();

    let mut merge_request = LifecycleRequest::merge(SOURCE, TARGET, PersonId(2), world.tick());
    merge_request.source_authorization.actor = PersonId(1);
    world.merge_organizations(merge_request).unwrap();
    let mut dissolve_request =
        LifecycleRequest::dissolve(TARGET, UNRELATED, PersonId(3), world.tick());
    dissolve_request.source_authorization.actor = PersonId(2);
    world.dissolve_organization(dissolve_request).unwrap();

    assert_eq!(world.economy(), &expected_economy);
    assert_eq!(
        world.economy().shipments[&shipment],
        before_economy.shipments[&shipment]
    );
    assert_eq!(
        world.economy().contracts[&arrears_contract],
        before_economy.contracts[&arrears_contract]
    );
    assert_eq!(world.case_cost_receipts()[0], before_receipt);
    assert_eq!(
        world
            .economy()
            .ledger
            .iter()
            .find(|entry| entry.id == before_receipt.ledger_id),
        before_economy
            .ledger
            .iter()
            .find(|entry| entry.id == before_receipt.ledger_id)
    );
    assert_eq!(world.assets().assets().len(), 1);
    assert_eq!(
        world.assets().assets().values().next().unwrap().owner(),
        UNRELATED
    );
    assert_eq!(world.assets().contract_labels(), expected_contract_labels);
    let restored: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
}

fn fixture(
    organizations: &[OrganizationId],
    bind_asset: bool,
    bind_contract: bool,
    include_asset: bool,
    target_collision: bool,
    contract_collision: bool,
) -> (World, fde_core::economy::AccountId) {
    let orgs: Vec<_> = organizations
        .iter()
        .enumerate()
        .map(|(index, id)| organization(*id, &format!("Organization {id:?}"), index as u64 + 1))
        .collect();
    let mut people = BTreeMap::from([
        (PersonId(1), Individual::new(PersonId(1), "Source member")),
        (PersonId(2), Individual::new(PersonId(2), "Target member")),
        (PersonId(3), Individual::new(PersonId(3), "Third member")),
        (PersonId(4), Individual::new(PersonId(4), "Fourth member")),
    ]);
    for (person, organization) in [
        (PersonId(1), SOURCE),
        (PersonId(2), TARGET),
        (PersonId(3), UNRELATED),
        (PersonId(4), FINAL),
    ] {
        if organizations.contains(&organization)
            && let Some(person) = people.get_mut(&person)
        {
            person.relations.membership = Some(organization);
        }
    }
    let mut catalogue = Catalogue::new(1);
    let mut credits = ResourceDefinition::stock(ResourceId(1), "credits", "currency", "credit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut food = ResourceDefinition::stock(ResourceId(2), "food", "provision", "unit");
    food.transferable = true;
    catalogue.insert(food).unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(SOURCE), Some(StockLocation(7)))
        .unwrap();
    economy
        .initialize(account, ResourceId(1), q(20), "seed credits")
        .unwrap();
    economy
        .initialize(account, ResourceId(2), q(4), "seed food")
        .unwrap();
    let supplier = economy
        .create_account(AccountOwner::Person(PersonId(1)), Some(StockLocation(7)))
        .unwrap();
    economy
        .initialize(supplier, ResourceId(2), q(4), "seed supplier food")
        .unwrap();
    let contract = if bind_contract || contract_collision {
        Some(
            economy
                .create_contract(
                    account,
                    supplier,
                    ResourceId(2),
                    ResourceId(1),
                    q(2),
                    q(3),
                    4,
                    Tick::ZERO,
                )
                .unwrap(),
        )
    } else {
        None
    };
    let shared_contract = if contract_collision {
        let target_account = economy
            .create_account(AccountOwner::Organization(TARGET), Some(StockLocation(7)))
            .unwrap();
        economy
            .initialize(target_account, ResourceId(1), q(5), "target credits")
            .unwrap();
        Some(
            economy
                .create_contract(
                    target_account,
                    account,
                    ResourceId(2),
                    ResourceId(1),
                    q(1),
                    q(1),
                    4,
                    Tick::ZERO,
                )
                .unwrap(),
        )
    } else {
        None
    };

    let known: BTreeSet<_> = organizations.iter().copied().collect();
    let mut registry = AssetRegistry::new();
    if include_asset {
        registry
            .declare_asset(
                AssetId::new(FARM_ASSET).unwrap(),
                SOURCE,
                Some(LocationId(7)),
                AssetDescription {
                    type_name: "farm".into(),
                    metadata: serde_json::json!({"capacity": 2}),
                },
                Tick::ZERO,
                "founding asset",
                0,
            )
            .unwrap();
    }
    if target_collision {
        registry
            .declare_asset(
                AssetId::new("asset-target-farm").unwrap(),
                TARGET,
                Some(LocationId(9)),
                AssetDescription {
                    type_name: "farm".into(),
                    metadata: serde_json::json!({"capacity": 1}),
                },
                Tick::ZERO,
                "target asset",
                0,
            )
            .unwrap();
        registry
            .bind_asset_label(
                AssetLabelBinding::new(
                    TARGET,
                    FARM_LABEL,
                    AssetId::new("asset-target-farm").unwrap(),
                ),
                &known,
                &economy,
            )
            .unwrap();
    }
    if bind_asset {
        registry
            .bind_asset_label(
                AssetLabelBinding::new(SOURCE, FARM_LABEL, AssetId::new(FARM_ASSET).unwrap()),
                &known,
                &economy,
            )
            .unwrap();
    }
    if bind_contract {
        registry
            .bind_contract_label(
                ContractLabelBinding::new(SOURCE, SUPPLY_LABEL, contract.unwrap()),
                &known,
                &economy,
            )
            .unwrap();
    }
    if let Some(contract) = shared_contract {
        registry
            .bind_contract_label(
                ContractLabelBinding::new(SOURCE, SHARED_CONTRACT_LABEL, contract),
                &known,
                &economy,
            )
            .unwrap();
        registry
            .bind_contract_label(
                ContractLabelBinding::new(TARGET, SHARED_CONTRACT_LABEL, contract),
                &known,
                &economy,
            )
            .unwrap();
    }
    if bind_asset && bind_contract {
        registry
            .bind(
                Binding::new(
                    SOURCE,
                    FARM_LABEL,
                    AssetId::new(FARM_ASSET).unwrap(),
                    contract.unwrap(),
                ),
                &known,
                &economy,
            )
            .unwrap();
    }
    let mut institutions = Institutions::new(orgs).unwrap();
    if target_collision {
        institutions
            .organizations
            .get_mut(&TARGET)
            .unwrap()
            .assets
            .push(FARM_LABEL.into());
    }
    if shared_contract.is_some() {
        institutions
            .organizations
            .get_mut(&SOURCE)
            .unwrap()
            .contracts
            .push(SHARED_CONTRACT_LABEL.into());
        institutions
            .organizations
            .get_mut(&TARGET)
            .unwrap()
            .contracts
            .push(SHARED_CONTRACT_LABEL.into());
    }
    if bind_asset {
        institutions
            .organizations
            .get_mut(&SOURCE)
            .unwrap()
            .assets
            .push(FARM_LABEL.into());
    }
    if bind_contract {
        institutions
            .organizations
            .get_mut(&SOURCE)
            .unwrap()
            .contracts
            .push(SUPPLY_LABEL.into());
    }
    let world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        institutions,
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        registry,
    )
    .unwrap();
    (world, account)
}

fn composed_logistics_legal_fixture() -> (
    World,
    Vec<fde_core::economy::AccountId>,
    fde_core::economy::ShipmentId,
    fde_core::economy::ContractId,
    fde_core::economy::AccountId,
) {
    let mut organizations = Vec::new();
    let mut people = BTreeMap::new();
    for (id, person, name) in [
        (SOURCE, PersonId(1), "Source"),
        (TARGET, PersonId(2), "Middle"),
        (UNRELATED, PersonId(3), "Successor"),
    ] {
        let mut organization = organization(id, name, person.0);
        organization.capacities.push(("legal_staff".into(), 1));
        organization.capacities.sort();
        let mut individual = Individual::new(person, name);
        individual.relations.membership = Some(id);
        people.insert(person, individual);
        organizations.push(organization);
    }

    let mut catalogue = Catalogue::new(1);
    let mut credits = ResourceDefinition::stock(ResourceId(1), "credits", "currency", "credit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut food = ResourceDefinition::stock(ResourceId(2), "food", "provision", "unit");
    food.transferable = true;
    catalogue.insert(food).unwrap();
    let mut economy = Economy::new(catalogue);

    let source_funds = economy
        .create_account(AccountOwner::Organization(SOURCE), Some(StockLocation(1)))
        .unwrap();
    economy
        .initialize(source_funds, ResourceId(1), q(30), "source credits")
        .unwrap();
    economy
        .initialize(source_funds, ResourceId(2), q(3), "source food")
        .unwrap();
    let source_provider = economy
        .create_account(AccountOwner::Organization(SOURCE), Some(StockLocation(1)))
        .unwrap();
    economy
        .initialize(source_provider, ResourceId(2), q(5), "remote cargo stock")
        .unwrap();
    let customer = economy
        .create_account(AccountOwner::Person(PersonId(2)), Some(StockLocation(2)))
        .unwrap();
    let payment_account = economy
        .create_account(AccountOwner::Person(PersonId(2)), Some(StockLocation(1)))
        .unwrap();
    economy
        .initialize(payment_account, ResourceId(1), q(10), "remote escrow funds")
        .unwrap();
    let local_provider = economy
        .create_account(AccountOwner::Person(PersonId(1)), Some(StockLocation(1)))
        .unwrap();
    economy
        .initialize(local_provider, ResourceId(2), q(3), "local contract stock")
        .unwrap();
    let route = RouteSummary {
        locations: vec![StockLocation(1), StockLocation(2)],
        duration: 4,
        capacity: q(5),
        risk: 0,
        maximum_accepted_risk: 10,
    };
    let transit_contract = economy
        .create_remote_contract(
            customer,
            source_provider,
            payment_account,
            ResourceId(2),
            ResourceId(1),
            q(2),
            q(3),
            1,
            route,
            Tick::ZERO,
        )
        .unwrap();
    let shipment = economy
        .dispatch_remote_contract_period(transit_contract, Tick::new(1))
        .unwrap();

    let arrears_contract = economy
        .create_contract(
            source_funds,
            local_provider,
            ResourceId(2),
            ResourceId(1),
            q(1),
            q(2),
            1,
            Tick::ZERO,
        )
        .unwrap();
    economy
        .defer_contract_period(arrears_contract, Tick::new(1), "unpaid_period")
        .unwrap();
    assert_eq!(economy.contracts[&arrears_contract].arrears, 1);
    assert_eq!(
        economy.shipments[&shipment].status,
        ShipmentStatus::InTransit
    );

    let known = BTreeSet::from([SOURCE, TARGET, UNRELATED]);
    let mut registry = AssetRegistry::new();
    let asset_id = AssetId::new("asset-logistics-yard").unwrap();
    registry
        .declare_asset(
            asset_id.clone(),
            SOURCE,
            Some(LocationId(1)),
            AssetDescription {
                type_name: "yard".into(),
                metadata: serde_json::json!({"berths": 1}),
            },
            Tick::ZERO,
            "founded",
            0,
        )
        .unwrap();
    registry
        .bind_asset_label(
            AssetLabelBinding::new(SOURCE, "yard", asset_id),
            &known,
            &economy,
        )
        .unwrap();
    registry
        .bind_contract_label(
            ContractLabelBinding::new(SOURCE, "remote", transit_contract),
            &known,
            &economy,
        )
        .unwrap();
    registry
        .bind_contract_label(
            ContractLabelBinding::new(SOURCE, "arrears", arrears_contract),
            &known,
            &economy,
        )
        .unwrap();
    let source = &mut organizations[0];
    source.assets.push("yard".into());
    source.contracts.extend(["remote".into(), "arrears".into()]);
    source.contracts.sort();

    let mut justice = Justice::new(LegalProfile {
        investigation_cost: LegalCost {
            resource: ResourceId(1),
            amount: q(10),
        },
        ..LegalProfile::default()
    })
    .unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: SOURCE,
            competencies: vec![Competency::Investigate],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let mut world = World::new_with_assets(
        Tick::new(1),
        people,
        economy,
        Institutions::new(organizations).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        registry,
    )
    .unwrap();
    world
        .bind_legal_account(
            SOURCE,
            CaseStage::Investigating,
            ResourceId(1),
            source_funds,
        )
        .unwrap();
    world
        .enqueue_case(LegalCase::new(
            "paid-before-novation",
            PersonId(2),
            "district",
            fde_core::justice::CaseStage::Observed,
            world.tick(),
        ))
        .unwrap();
    world
        .transition_case("paid-before-novation", CaseStage::Reported, SOURCE)
        .unwrap();
    world
        .transition_case("paid-before-novation", CaseStage::Investigating, SOURCE)
        .unwrap();

    let source_accounts = vec![source_funds, source_provider];
    assert_eq!(world.case_cost_receipts().len(), 1);
    assert!(
        world.economy().accounts[&source_provider].balances[&ResourceId(2)].in_transit
            > Quantity::ZERO
    );
    assert!(
        world.economy().accounts[&payment_account].balances[&ResourceId(1)].reserved
            > Quantity::ZERO
    );
    (
        world,
        source_accounts,
        shipment,
        arrears_contract,
        payment_account,
    )
}

fn organization(id: OrganizationId, name: &str, person: u64) -> Organization {
    let mut organization = Organization::new(
        id,
        name,
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    organization.set_lifecycle_mode(LifecycleMode::Dynamic);
    organization.capacities = vec![("operating".into(), 1)];
    organization
        .add_member(PersonId(person), Tick::ZERO)
        .unwrap();
    organization
}

fn merge(world: &mut World, source: OrganizationId, target: OrganizationId, actor: PersonId) {
    let mut request = LifecycleRequest::merge(source, target, actor, world.tick());
    request.source_authorization.actor = match source {
        SOURCE => PersonId(1),
        TARGET => PersonId(2),
        UNRELATED => PersonId(3),
        _ => actor,
    };
    request.source_authorization.tick = world.tick();
    request.successor_authorization.tick = world.tick();
    world.merge_organizations(request).unwrap();
}
