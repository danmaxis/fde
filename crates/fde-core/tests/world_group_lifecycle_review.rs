//! Historical group membership and governance across composed transformations.

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        AuthorizationRequest, Eligibility, GovernancePolicy, Institutions, LifecycleMode, Office,
        Organization,
    },
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        InternalGroupFormationRequest, InternalGroupReceipt, LifeChange, LifecycleRequest,
        OrganizationSplitRequest, StatusObservation, World,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const SOURCE: OrganizationId = OrganizationId(10);
const THIRD: OrganizationId = OrganizationId(30);
const TARGET: OrganizationId = OrganizationId(40);
const GROUP: u64 = 71;
const ORIGINAL_OFFICE: OfficeId = OfficeId(10);
const GROUP_PREFIX: &str = "world_internal_group_created:";

fn tick(value: u64) -> Tick {
    Tick::new(value)
}

fn authorization(actor: u64, at: u64) -> AuthorizationRequest {
    AuthorizationRequest {
        actor: PersonId(actor),
        local_scope: true,
        amount: 0,
        tick: tick(at),
        votes: vec![],
    }
}

fn fixture(hierarchical: bool) -> (World, AccountId) {
    let mut organizations = Vec::new();
    let mut people = BTreeMap::new();
    for (id, members) in [(SOURCE, vec![1, 2, 3, 4]), (THIRD, vec![5, 6])] {
        let governance = if hierarchical && id == SOURCE {
            GovernancePolicy::Hierarchical {
                office: ORIGINAL_OFFICE,
            }
        } else {
            GovernancePolicy::Decentralized { local_limit: 10 }
        };
        let mut organization = Organization::new(id, "Organization", governance).unwrap();
        organization.set_lifecycle_mode(LifecycleMode::Dynamic);
        organization.capacities.push(("operating".into(), 2));
        for member in members {
            organization
                .add_member(PersonId(member), Tick::ZERO)
                .unwrap();
            let mut person = Individual::new(PersonId(member), "Person");
            person.relations.membership = Some(id);
            people.insert(PersonId(member), person);
        }
        if hierarchical && id == SOURCE {
            organization
                .define_office(Office::new(
                    ORIGINAL_OFFICE,
                    "Historical governor",
                    1,
                    vec![],
                ))
                .unwrap();
            organization
                .assign(
                    ORIGINAL_OFFICE,
                    &Eligibility {
                        person: PersonId(3),
                        alive: true,
                        in_custody: false,
                        skills: vec![],
                        support: 50,
                        member_of: vec![SOURCE],
                    },
                    Tick::ZERO,
                    false,
                )
                .unwrap();
        }
        organizations.push(organization);
    }
    let mut catalogue = Catalogue::new(1);
    let mut resource = ResourceDefinition::stock(ResourceId(1), "credits", "currency", "unit");
    resource.transferable = true;
    catalogue.insert(resource).unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(SOURCE), None)
        .unwrap();
    economy
        .initialize(
            account,
            ResourceId(1),
            Quantity::from_scaled(50).unwrap(),
            "fixture funds",
        )
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new(organizations).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world.set_tick(tick(5)).unwrap();
    (world, account)
}

fn roundtrip(world: &World) -> World {
    world.validate().unwrap();
    let encoded = serde_json::to_string(world).unwrap();
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(&restored, world);
    assert_eq!(serde_json::to_string(&restored).unwrap(), encoded);
    restored
}

fn split_target(world: &mut World, account: AccountId) {
    split_target_with_governance(
        world,
        account,
        GovernancePolicy::Decentralized { local_limit: 10 },
    );
}

fn split_target_with_governance(
    world: &mut World,
    account: AccountId,
    target_governance: GovernancePolicy,
) {
    world
        .split_organization_with_capacity(
            OrganizationSplitRequest {
                source: SOURCE,
                target: TARGET,
                name: "Target".into(),
                target_governance,
                target_office_id: None,
                leader: PersonId(1),
                members: vec![PersonId(1), PersonId(2)],
                accounts: vec![account],
                offices: vec![],
                authorization: authorization(3, 5),
                tick: tick(5),
            },
            1,
        )
        .unwrap();
}

fn create_target_group(world: &mut World) -> InternalGroupReceipt {
    world
        .create_internal_group(InternalGroupFormationRequest {
            parent: TARGET,
            id: GROUP,
            name: "New target group".into(),
            leader: PersonId(1),
            members: vec![PersonId(1), PersonId(2)],
            authorization: authorization(1, 5),
            tick: tick(5),
        })
        .unwrap()
}

fn incoming_merge(world: &mut World, at: u64) {
    world.set_tick(tick(at)).unwrap();
    let mut request = LifecycleRequest::merge(THIRD, TARGET, PersonId(1), tick(at));
    request.source_authorization.actor = PersonId(5);
    if matches!(
        world.institutions().organizations[&TARGET].governance,
        GovernancePolicy::Council { .. }
    ) {
        request.successor_authorization.votes =
            vec![(PersonId(1), true, 1), (PersonId(2), true, 1)];
    }
    let before = world.clone();
    let result = world.merge_organizations(request);
    if result.is_err() {
        assert_eq!(*world, before, "failed transformation must be atomic");
    }
    result.expect("incoming members must not invalidate preexisting group membership");
}

fn recorded_group(world: &World) -> InternalGroupReceipt {
    world.institutions().internal_groups[&GROUP]
        .history
        .iter()
        .find_map(|entry| entry.strip_prefix(GROUP_PREFIX))
        .map(|json| serde_json::from_str(json).unwrap())
        .unwrap()
}

#[test]
fn split_target_group_survives_same_tick_incoming_merge() {
    let (mut world, account) = fixture(false);
    split_target(&mut world, account);
    let original = create_target_group(&mut world);
    world = roundtrip(&world);
    incoming_merge(&mut world, 5);
    world = roundtrip(&world);
    assert_eq!(recorded_group(&world), original);
    assert_eq!(
        world.institutions().internal_groups[&GROUP].members,
        original.members
    );
}

#[test]
fn split_target_group_survives_next_tick_incoming_merge() {
    let (mut world, account) = fixture(false);
    split_target(&mut world, account);
    let original = create_target_group(&mut world);
    incoming_merge(&mut world, 6);
    assert_eq!(recorded_group(&roundtrip(&world)), original);
}

#[test]
fn same_tick_incoming_merge_without_group_is_valid() {
    let (mut world, account) = fixture(false);
    split_target(&mut world, account);
    incoming_merge(&mut world, 5);
    roundtrip(&world);
}

fn office_split_world() -> (World, InternalGroupReceipt) {
    let (mut world, account) = fixture(true);
    let original = world
        .create_internal_group(InternalGroupFormationRequest {
            parent: SOURCE,
            id: GROUP,
            name: "Historical group".into(),
            leader: PersonId(4),
            members: vec![PersonId(3), PersonId(4)],
            authorization: authorization(3, 5),
            tick: tick(5),
        })
        .unwrap();
    let mut merge = LifecycleRequest::merge(SOURCE, THIRD, PersonId(5), tick(5));
    merge.source_authorization.actor = PersonId(3);
    world.merge_organizations(merge).unwrap();
    world
        .apply_status(StatusObservation {
            input_id: "original-governor-died".into(),
            subject: PersonId(3),
            observed_at: tick(5),
            change: LifeChange::Dead,
            source: "canonical host".into(),
            proof: "confirmed death".into(),
        })
        .unwrap();
    let office = world.institutions().organizations[&THIRD].offices[0].id;
    world
        .split_organization(OrganizationSplitRequest {
            source: THIRD,
            target: TARGET,
            name: "Office holder splinter".into(),
            target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
            target_office_id: None,
            leader: PersonId(1),
            members: vec![PersonId(1), PersonId(2)],
            accounts: vec![account],
            offices: vec![office],
            authorization: authorization(5, 5),
            tick: tick(5),
        })
        .unwrap();
    assert_eq!(recorded_group(&world), original);
    (roundtrip(&world), original)
}

fn merge_office_back(at: u64) {
    let (mut world, original) = office_split_world();
    world.set_tick(tick(at)).unwrap();
    let mut request = LifecycleRequest::merge(TARGET, THIRD, PersonId(5), tick(at));
    request.source_authorization.actor = PersonId(1);
    let before = world.clone();
    let result = world.merge_organizations(request);
    if result.is_err() {
        assert_eq!(world, before, "failed transformation must be atomic");
    }
    result.expect("office split/merge must preserve original group authorization");
    assert_eq!(recorded_group(&roundtrip(&world)), original);
}

#[test]
fn historical_group_governance_survives_same_tick_office_split_merge() {
    merge_office_back(5);
}

#[test]
fn historical_group_governance_survives_next_tick_office_split_merge() {
    merge_office_back(6);
}

fn rewrite_receipt(snapshot: &mut serde_json::Value, edit: impl Fn(&mut InternalGroupReceipt)) {
    let rewrite = |entry: &mut serde_json::Value| {
        let Some(json) = entry.as_str().unwrap().strip_prefix(GROUP_PREFIX) else {
            return;
        };
        let mut receipt: InternalGroupReceipt = serde_json::from_str(json).unwrap();
        edit(&mut receipt);
        *entry = serde_json::json!(format!(
            "{GROUP_PREFIX}{}",
            serde_json::to_string(&receipt).unwrap()
        ));
    };
    for entry in snapshot["institutions"]["history"].as_array_mut().unwrap() {
        rewrite(entry);
    }
    for entry in snapshot["institutions"]["internal_groups"][GROUP.to_string()]["history"]
        .as_array_mut()
        .unwrap()
    {
        rewrite(entry);
    }
}

fn reject_new_arrival_as_original_member_or_authorizer(at: u64) {
    let (mut world, account) = fixture(false);
    split_target(&mut world, account);
    create_target_group(&mut world);
    incoming_merge(&mut world, at);
    let world = roundtrip(&world);

    // Person 5 is now a member, but arrived after the original group receipt.
    let mut member_forgery = serde_json::to_value(&world).unwrap();
    rewrite_receipt(&mut member_forgery, |receipt| {
        receipt.members.push(PersonId(5))
    });
    member_forgery["institutions"]["internal_groups"][GROUP.to_string()]["members"] =
        serde_json::json!([1, 2, 5]);
    assert!(serde_json::from_value::<World>(member_forgery).is_err());

    let mut authorizer_forgery = serde_json::to_value(&world).unwrap();
    rewrite_receipt(&mut authorizer_forgery, |receipt| {
        receipt.authorization_request.actor = PersonId(5);
    });
    assert!(serde_json::from_value::<World>(authorizer_forgery).is_err());
}

#[test]
fn same_tick_new_arrival_cannot_rewrite_original_group_members_or_authorizer() {
    reject_new_arrival_as_original_member_or_authorizer(5);
}

#[test]
fn next_tick_new_arrival_cannot_rewrite_original_group_members_or_authorizer() {
    reject_new_arrival_as_original_member_or_authorizer(6);
}

#[test]
fn newly_arrived_council_voter_cannot_authorize_an_older_group() {
    for at in [5, 6] {
        let (mut world, account) = fixture(false);
        split_target_with_governance(
            &mut world,
            account,
            GovernancePolicy::Council {
                quorum: 2,
                majority: 2,
            },
        );
        let mut request = InternalGroupFormationRequest {
            parent: TARGET,
            id: GROUP,
            name: "Original council group".into(),
            leader: PersonId(1),
            members: vec![PersonId(1), PersonId(2)],
            authorization: authorization(1, 5),
            tick: tick(5),
        };
        request.authorization.votes = vec![(PersonId(1), true, 1), (PersonId(2), true, 1)];
        let original = world.create_internal_group(request).unwrap();
        incoming_merge(&mut world, at);
        let world = roundtrip(&world);
        assert_eq!(recorded_group(&world), original);
        let mut forged = serde_json::to_value(&world).unwrap();
        rewrite_receipt(&mut forged, |receipt| {
            receipt.authorization_request.votes[1].0 = PersonId(5);
        });
        assert!(
            serde_json::from_value::<World>(forged).is_err(),
            "arrival at tick {at} cannot authorize a group created before it"
        );
    }
}
