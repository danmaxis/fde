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
