use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, LifecycleMode, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{LifecycleRequest, World},
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

#[test]
fn merge_moves_real_owned_accounts_and_membership_atomically() {
    let (source, target) = (OrganizationId(10), OrganizationId(20));
    let mut src = Organization::new(
        source,
        "Source",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    let mut dst = Organization::new(
        target,
        "Target",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    src.set_lifecycle_mode(LifecycleMode::Dynamic);
    dst.set_lifecycle_mode(LifecycleMode::Dynamic);
    src.capacities = vec![("operating".into(), 1)];
    dst.capacities = vec![("operating".into(), 1)];
    src.add_member(PersonId(1), Tick::ZERO).unwrap();
    dst.add_member(PersonId(2), Tick::ZERO).unwrap();
    let mut people = BTreeMap::from([
        (PersonId(1), Individual::new(PersonId(1), "Source member")),
        (PersonId(2), Individual::new(PersonId(2), "Target member")),
    ]);
    people.get_mut(&PersonId(1)).unwrap().relations.membership = Some(source);
    people.get_mut(&PersonId(2)).unwrap().relations.membership = Some(target);
    let mut catalogue = Catalogue::new(1);
    catalogue
        .insert(ResourceDefinition::stock(
            ResourceId(1),
            "credit",
            "currency",
            "credit",
        ))
        .unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(source), None)
        .unwrap();
    economy
        .initialize(account, ResourceId(1), q(40), "seed")
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([src, dst]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    let mut request = LifecycleRequest::merge(source, target, PersonId(2), Tick::ZERO);
    request.source_authorization.actor = PersonId(1);
    world.merge_organizations(request).unwrap();
    assert_eq!(
        world.economy().account(account).unwrap().owner,
        AccountOwner::Organization(target)
    );
    assert_eq!(
        world.economy().account(account).unwrap().balances[&ResourceId(1)].available,
        q(40)
    );
    assert_eq!(
        world.people()[&PersonId(1)].relations.membership,
        Some(target)
    );
    assert!(world.institutions().organizations[&source].dissolved);
}

#[test]
fn lifecycle_merge_records_owner_history_and_roundtrips_a_nonempty_journal() {
    let (mut world, source, target, account) = fixture();
    let mut request = LifecycleRequest::merge(source, target, PersonId(2), Tick::ZERO);
    request.source_authorization.actor = PersonId(1);
    world.merge_organizations(request).unwrap();
    let journal = world.lifecycle_journal();
    assert_eq!(journal.len(), 1);
    assert_eq!(
        journal[0].old_owners,
        vec![(account, AccountOwner::Organization(source))]
    );
    let json = serde_json::to_string(&world).unwrap();
    let decoded: World = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, world);
}

#[test]
fn dissolution_transfers_real_accounts_and_retains_source_identity() {
    let (mut world, source, target, account) = fixture();
    let mut request = LifecycleRequest::dissolve(source, target, PersonId(2), Tick::ZERO);
    request.source_authorization.actor = PersonId(1);
    world.dissolve_organization(request).unwrap();
    assert_eq!(
        world.economy().account(account).unwrap().owner,
        AccountOwner::Organization(target)
    );
    assert!(world.institutions().organizations[&source].dissolved);
    assert!(
        world.lifecycle_journal()[0].operation == fde_core::world::LifecycleOperation::Dissolve
    );
}

#[test]
fn unavailable_resource_precondition_denies_merge_without_mutation() {
    let (mut world, source, target, _) = fixture();
    world
        .configure_lifecycle(fde_core::world::LifecyclePolicy {
            version: 1,
            minimum_support: 0,
            minimum_operating_capacity: 1,
            required_available: vec![(ResourceId(1), q(41))],
        })
        .unwrap();
    let mut request = LifecycleRequest::merge(source, target, PersonId(2), Tick::ZERO);
    request.source_authorization.actor = PersonId(1);
    let before = world.clone();
    assert!(world.merge_organizations(request).is_err());
    assert_eq!(world, before);
    let _ = source;
}

#[test]
fn governance_approvals_cannot_use_a_different_tick_from_the_world() {
    let (mut world, source, target, _) = fixture();
    world.set_tick(Tick::new(1)).unwrap();
    let mut request = LifecycleRequest::merge(source, target, PersonId(2), Tick::new(1));
    request.source_authorization.actor = PersonId(1);
    request.source_authorization.tick = Tick::ZERO;
    let before = world.clone();
    assert!(world.merge_organizations(request).is_err());
    assert_eq!(world, before);
}

fn fixture() -> (
    World,
    OrganizationId,
    OrganizationId,
    fde_core::economy::AccountId,
) {
    let source = OrganizationId(10);
    let target = OrganizationId(20);
    let mut src = Organization::new(
        source,
        "Source",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    let mut dst = Organization::new(
        target,
        "Target",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    src.set_lifecycle_mode(LifecycleMode::Dynamic);
    dst.set_lifecycle_mode(LifecycleMode::Dynamic);
    src.capacities = vec![("operating".into(), 1)];
    dst.capacities = vec![("operating".into(), 1)];
    src.add_member(PersonId(1), Tick::ZERO).unwrap();
    dst.add_member(PersonId(2), Tick::ZERO).unwrap();
    let mut people = BTreeMap::from([
        (PersonId(1), Individual::new(PersonId(1), "Source member")),
        (PersonId(2), Individual::new(PersonId(2), "Target member")),
    ]);
    people.get_mut(&PersonId(1)).unwrap().relations.membership = Some(source);
    people.get_mut(&PersonId(2)).unwrap().relations.membership = Some(target);
    let mut catalogue = Catalogue::new(1);
    catalogue
        .insert(ResourceDefinition::stock(
            ResourceId(1),
            "credit",
            "currency",
            "credit",
        ))
        .unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(source), None)
        .unwrap();
    economy
        .initialize(account, ResourceId(1), q(40), "seed")
        .unwrap();
    let world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([src, dst]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    (world, source, target, account)
}

fn merged_office_fixture() -> World {
    use fde_core::institutions::Office;
    use fde_types::OfficeId;

    let (base, source, target, _) = fixture();
    let mut institutions = base.institutions().clone();
    for (organization, office) in [(source, OfficeId(1)), (target, OfficeId(2))] {
        institutions
            .organizations
            .get_mut(&organization)
            .unwrap()
            .define_office(Office::new(office, "Local office", 1, vec![]))
            .unwrap();
    }
    let mut world = World::new(
        base.tick(),
        base.people().clone(),
        base.economy().clone(),
        institutions,
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    let mut request = LifecycleRequest::merge(source, target, PersonId(2), Tick::ZERO);
    request.source_authorization.actor = PersonId(1);
    world.merge_organizations(request).unwrap();
    let restored: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
    world
}

#[test]
fn lifecycle_ingress_rejects_erased_office_remaps_without_case_links() {
    let world = merged_office_fixture();
    let mut snapshot = serde_json::to_value(&world).unwrap();
    snapshot["lifecycle_journal"][0]["office_remaps"] = serde_json::json!([]);
    assert!(serde_json::from_value::<World>(snapshot).is_err());
}

#[test]
fn lifecycle_ingress_rejects_remap_to_unrelated_existing_office() {
    let world = merged_office_fixture();
    let mut snapshot = serde_json::to_value(&world).unwrap();
    snapshot["lifecycle_journal"][0]["office_remaps"][0][1] = serde_json::json!(2);
    assert!(serde_json::from_value::<World>(snapshot).is_err());
}

#[test]
fn lifecycle_ingress_rejects_duplicate_office_remap_rows() {
    let world = merged_office_fixture();
    let mut snapshot = serde_json::to_value(&world).unwrap();
    let remaps = snapshot["lifecycle_journal"][0]["office_remaps"]
        .as_array_mut()
        .unwrap();
    remaps.push(remaps[0].clone());
    assert!(serde_json::from_value::<World>(snapshot).is_err());
}

#[test]
fn lifecycle_ingress_rejects_replayed_source_transfer() {
    let world = merged_office_fixture();
    let mut snapshot = serde_json::to_value(&world).unwrap();
    let journal = snapshot["lifecycle_journal"].as_array_mut().unwrap();
    let mut repeated = journal[0].clone();
    repeated["sequence"] = serde_json::json!(2);
    journal.push(repeated);
    assert!(serde_json::from_value::<World>(snapshot).is_err());
}

#[test]
fn lifecycle_ingress_requires_remap_rules_revision_boundary() {
    let world = merged_office_fixture();
    let mut snapshot = serde_json::to_value(&world).unwrap();
    snapshot["lifecycle_journal"][0]["rules_revision_after"] =
        snapshot["lifecycle_journal"][0]["rules_revision_before"].clone();
    assert!(serde_json::from_value::<World>(snapshot).is_err());
}

#[test]
fn lifecycle_ingress_rejects_coordinated_remap_marker_redirection() {
    let world = merged_office_fixture();
    let mut snapshot = serde_json::to_value(&world).unwrap();
    snapshot["lifecycle_journal"][0]["office_remaps"][0][1] = serde_json::json!(2);
    let history = snapshot["institutions"]["organizations"]["20"]["history"]
        .as_array_mut()
        .unwrap();
    let received = history
        .iter_mut()
        .find(|event| event.as_str() == Some("office_received_from:10:1:3:0"))
        .unwrap();
    *received = serde_json::json!("office_received_from:10:1:2:0");
    assert!(serde_json::from_value::<World>(snapshot).is_err());
}

#[test]
fn lifecycle_ingress_rejects_nonexistent_but_consecutive_rule_revisions() {
    let world = merged_office_fixture();
    let mut snapshot = serde_json::to_value(&world).unwrap();
    snapshot["lifecycle_journal"][0]["rules_revision_before"] = serde_json::json!(99);
    snapshot["lifecycle_journal"][0]["rules_revision_after"] = serde_json::json!(100);
    assert!(serde_json::from_value::<World>(snapshot).is_err());
}

#[test]
fn lifecycle_ingress_rejects_erased_journal_with_transferred_offices() {
    let world = merged_office_fixture();
    let mut snapshot = serde_json::to_value(&world).unwrap();
    snapshot["lifecycle_journal"] = serde_json::json!([]);
    assert!(serde_json::from_value::<World>(snapshot).is_err());
}

/// Who founds an organization says whether it may take part in a merger.
/// One that says nothing may not, which is how every founding before was.
#[test]
fn a_founded_organization_takes_part_in_a_merger_only_where_its_founding_says_so() {
    use fde_core::world::{FoundInput, FoundOffice};
    let (base, source, _, account) = fixture();
    let mut people = base.people().clone();
    for id in [3, 4].map(PersonId) {
        people.insert(id, Individual::new(id, "Founder"));
    }
    let world = World::new(
        Tick::ZERO,
        people,
        base.economy().clone(),
        base.institutions().clone(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    let merged = |dynamic: bool| {
        let mut world = world.clone();
        let input = FoundInput {
            dynamic,
            input_id: "found:ring".into(),
            observed_at: Tick::ZERO,
            source: "host".into(),
            proof: "rule".into(),
            name: "Ring".into(),
            founders: vec![PersonId(3), PersonId(4)],
            rivals: vec![],
            offices: vec![FoundOffice {
                name: "leader".into(),
                holder: PersonId(3),
                held_in_custody: true,
            }],
        };
        // Only a founding that says so has it on its receipt.
        assert_eq!(
            serde_json::to_value(&input)
                .unwrap()
                .get("dynamic")
                .is_some(),
            dynamic
        );
        let ring = world.found_organization(input).unwrap().organization;
        let mut request = LifecycleRequest::merge(source, ring, PersonId(3), Tick::ZERO);
        request.source_authorization.actor = PersonId(1);
        request.successor_authorization.votes = vec![(PersonId(3), true, 1)];
        let done = world.merge_organizations(request);
        (world, ring, done)
    };
    let (_, _, refused) = merged(false);
    assert!(refused.is_err());
    let (world, ring, done) = merged(true);
    done.unwrap();
    assert_eq!(
        world.people()[&PersonId(1)].relations.membership,
        Some(ring)
    );
    assert_eq!(
        world.economy().account(account).unwrap().owner,
        AccountOwner::Organization(ring)
    );
    world.validate().unwrap();
    let saved = serde_json::to_string(&world).unwrap();
    assert_eq!(serde_json::from_str::<World>(&saved).unwrap(), world);
}
