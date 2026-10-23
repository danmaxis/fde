use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountOwner, Economy},
    institutions::{
        AuthorizationRequest, GovernancePolicy, Institutions, InternalGroupRequest, LifecycleMode,
        Organization,
    },
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        InternalGroupFormationRequest, InternalGroupReceipt, LifecyclePolicy, LifecycleRequest,
        World,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

fn fixture() -> World {
    let mut source = Organization::new(
        OrganizationId(1),
        "Source",
        GovernancePolicy::Decentralized { local_limit: 1 },
    )
    .unwrap();
    source.set_lifecycle_mode(LifecycleMode::Dynamic);
    source.capacities = vec![("operating".into(), 1)];
    source.add_member(PersonId(1), Tick::ZERO).unwrap();
    source.add_member(PersonId(2), Tick::ZERO).unwrap();
    let mut target = Organization::new(
        OrganizationId(2),
        "Target",
        GovernancePolicy::Decentralized { local_limit: 1 },
    )
    .unwrap();
    target.set_lifecycle_mode(LifecycleMode::Dynamic);
    target.capacities = vec![("operating".into(), 1)];
    target.add_member(PersonId(3), Tick::ZERO).unwrap();
    let mut people = BTreeMap::new();
    for (id, organization) in [(1, 1), (2, 1), (3, 2)] {
        let mut person = Individual::new(PersonId(id), format!("person-{id}"));
        person.relations.membership = Some(OrganizationId(organization));
        people.insert(person.id, person);
    }
    let mut catalogue = Catalogue::new(1);
    catalogue
        .insert(ResourceDefinition::stock(
            ResourceId(1),
            "provisions",
            "food",
            "unit",
        ))
        .unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(OrganizationId(1)), None)
        .unwrap();
    economy
        .initialize(
            account,
            ResourceId(1),
            Quantity::from_scaled(100).unwrap(),
            "seed",
        )
        .unwrap();
    World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([source, target]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap()
}

fn request(parent: u64, actor: u64) -> InternalGroupFormationRequest {
    InternalGroupFormationRequest {
        parent: OrganizationId(parent),
        id: 7,
        name: "Local coalition".into(),
        leader: PersonId(1),
        members: vec![PersonId(1), PersonId(2)],
        authorization: AuthorizationRequest {
            actor: PersonId(actor),
            local_scope: true,
            amount: 0,
            tick: Tick::ZERO,
            votes: vec![],
        },
        tick: Tick::ZERO,
    }
}

fn merge(world: &mut World) {
    let mut request = LifecycleRequest::merge(
        OrganizationId(1),
        OrganizationId(2),
        PersonId(3),
        Tick::ZERO,
    );
    request.source_authorization.actor = PersonId(1);
    world.merge_organizations(request).unwrap();
}

#[test]
fn world_group_receipt_cannot_be_erased_from_just_one_audit_history() {
    let mut world = fixture();
    world.create_internal_group(request(1, 1)).unwrap();
    let original = serde_json::to_value(&world).unwrap();
    for local in [true, false] {
        let mut erased = original.clone();
        let history = if local {
            &mut erased["institutions"]["internal_groups"]["7"]["history"]
        } else {
            &mut erased["institutions"]["history"]
        };
        let history = history.as_array_mut().unwrap();
        let old_length = history.len();
        history.retain(|entry| {
            !entry
                .as_str()
                .unwrap()
                .starts_with("world_internal_group_created:")
        });
        assert_eq!(history.len() + 1, old_length);
        assert!(serde_json::from_value::<World>(erased).is_err());
    }
}

#[test]
fn same_tick_group_creation_cannot_be_reattributed_before_the_parent_merger() {
    let mut world = fixture();
    merge(&mut world);
    world.create_internal_group(request(2, 3)).unwrap();
    let mut forged = serde_json::to_value(&world).unwrap();
    for local in [true, false] {
        let history = if local {
            &mut forged["institutions"]["internal_groups"]["7"]["history"]
        } else {
            &mut forged["institutions"]["history"]
        };
        let mut count = 0;
        for entry in history.as_array_mut().unwrap() {
            let Some(payload) = entry
                .as_str()
                .unwrap()
                .strip_prefix("world_internal_group_created:")
            else {
                continue;
            };
            let mut receipt: InternalGroupReceipt = serde_json::from_str(payload).unwrap();
            receipt.parent = OrganizationId(1);
            receipt.lifecycle_sequence = 0;
            receipt.authorization_request.actor = PersonId(1);
            *entry = serde_json::json!(format!(
                "world_internal_group_created:{}",
                serde_json::to_string(&receipt).unwrap()
            ));
            count += 1;
        }
        assert_eq!(count, 1);
    }
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn a_group_created_before_same_tick_merger_retains_its_original_receipt() {
    let mut world = fixture();
    let receipt = world.create_internal_group(request(1, 1)).unwrap();
    assert_eq!(receipt.lifecycle_sequence, 0);
    merge(&mut world);
    assert_eq!(
        world.institutions().internal_groups[&7].parent,
        OrganizationId(2)
    );
    assert!(
        world.lifecycle_journal()[0]
            .existing_internal_group_ids
            .contains(&7)
    );
    let restored: World = serde_json::from_value(serde_json::to_value(&world).unwrap()).unwrap();
    assert_eq!(restored, world);
}

#[test]
fn world_group_members_cannot_depart_using_an_unbacked_history_string() {
    let mut world = fixture();
    world.create_internal_group(request(1, 1)).unwrap();
    let mut forged = serde_json::to_value(&world).unwrap();
    forged["institutions"]["internal_groups"]["7"]["members"] = serde_json::json!([1]);
    forged["institutions"]["internal_groups"]["7"]["history"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!("member_left:2"));
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "a history string is not a World membership-departure operation"
    );
}

#[test]
fn mirrored_group_receipts_must_keep_their_canonical_leader_and_member_invariants() {
    let mut world = fixture();
    world.create_internal_group(request(1, 1)).unwrap();
    let original = serde_json::to_value(&world).unwrap();
    let mut accepted = Vec::new();
    for corruption in [
        "leader",
        "members",
        "authorizer",
        "foreign_authorizer",
        "name",
        "threshold",
        "decision",
    ] {
        let mut forged = original.clone();
        if corruption == "name" {
            forged["institutions"]["internal_groups"]["7"]["name"] =
                serde_json::json!(" Local coalition");
        }
        for local in [true, false] {
            let history = if local {
                &mut forged["institutions"]["internal_groups"]["7"]["history"]
            } else {
                &mut forged["institutions"]["history"]
            };
            let mut count = 0;
            for entry in history.as_array_mut().unwrap() {
                let Some(payload) = entry
                    .as_str()
                    .unwrap()
                    .strip_prefix("world_internal_group_created:")
                else {
                    continue;
                };
                let mut receipt: InternalGroupReceipt = serde_json::from_str(payload).unwrap();
                match corruption {
                    "members" => receipt.members = vec![PersonId(1), PersonId(1), PersonId(2)],
                    "leader" => receipt.leader = PersonId(999),
                    "authorizer" => receipt.authorization_request.actor = PersonId(999),
                    "foreign_authorizer" => receipt.authorization_request.actor = PersonId(3),
                    "name" => receipt.name = " Local coalition".into(),
                    "threshold" => receipt.minimum_support = 35,
                    "decision" => receipt.authorization.reason.clear(),
                    _ => unreachable!(),
                }
                *entry = serde_json::json!(format!(
                    "world_internal_group_created:{}",
                    serde_json::to_string(&receipt).unwrap()
                ));
                count += 1;
            }
            assert_eq!(count, 1);
        }
        if serde_json::from_value::<World>(forged).is_ok() {
            accepted.push(corruption);
        }
    }
    assert!(
        accepted.is_empty(),
        "matching canonical audit copies accepted invalid fields: {accepted:?}"
    );
}

#[test]
fn group_creation_history_must_agree_with_the_world_receipt_tick() {
    let mut world = fixture();
    world.create_internal_group(request(1, 1)).unwrap();
    let mut forged = serde_json::to_value(&world).unwrap();
    assert_eq!(
        forged["institutions"]["internal_groups"]["7"]["history"][0],
        "created:0"
    );
    forged["institutions"]["internal_groups"]["7"]["history"][0] = serde_json::json!("created:999");
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "the group cannot predate or postdate its exact World creation receipt"
    );
}

#[test]
fn same_tick_policy_changes_cannot_reattribute_a_group_to_a_later_rules_revision() {
    let mut world = fixture();
    world
        .configure_lifecycle(LifecyclePolicy {
            minimum_support: 40,
            ..LifecyclePolicy::default()
        })
        .unwrap();
    let receipt = world.create_internal_group(request(1, 1)).unwrap();
    assert_eq!(receipt.minimum_support, 40);
    let creation_revision = receipt.rules_revision;
    world
        .configure_lifecycle(LifecyclePolicy {
            minimum_support: 20,
            ..LifecyclePolicy::default()
        })
        .unwrap();
    world.validate().unwrap();
    let original = serde_json::to_value(&world).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(original.clone()).unwrap(),
        world
    );
    let later_revision = original["rules_revision"].as_u64().unwrap();
    assert!(later_revision > creation_revision);
    let mut forged = original;
    for local in [true, false] {
        let history = if local {
            &mut forged["institutions"]["internal_groups"]["7"]["history"]
        } else {
            &mut forged["institutions"]["history"]
        };
        let mut count = 0;
        for entry in history.as_array_mut().unwrap() {
            let Some(payload) = entry
                .as_str()
                .unwrap()
                .strip_prefix("world_internal_group_created:")
            else {
                continue;
            };
            let mut receipt: InternalGroupReceipt = serde_json::from_str(payload).unwrap();
            receipt.rules_revision = later_revision;
            receipt.minimum_support = 20;
            *entry = serde_json::json!(format!(
                "world_internal_group_created:{}",
                serde_json::to_string(&receipt).unwrap()
            ));
            count += 1;
        }
        assert_eq!(count, 1);
    }
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn markerless_bootstrap_groups_accept_legacy_watermark_defaults_without_fake_receipts() {
    let base = fixture();
    let mut institutions = base.institutions().clone();
    institutions
        .create_internal_group(InternalGroupRequest {
            parent: OrganizationId(1),
            id: 8,
            name: "Bootstrap group".into(),
            members: vec![PersonId(1), PersonId(2)],
            minimum_support: 0,
            support: 50,
            tick: Tick::ZERO,
        })
        .unwrap();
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
    merge(&mut world);
    let mut legacy = serde_json::to_value(&world).unwrap();
    for entry in legacy["lifecycle_journal"].as_array_mut().unwrap() {
        entry
            .as_object_mut()
            .unwrap()
            .remove("existing_internal_group_ids");
    }
    for entry in legacy["rules_history"].as_array_mut().unwrap() {
        entry
            .as_object_mut()
            .unwrap()
            .remove("existing_internal_group_ids");
    }
    let mut restored: World = serde_json::from_value(legacy).unwrap();
    assert_eq!(restored.institutions(), world.institutions());
    assert_eq!(restored.people(), world.people());
    assert_eq!(restored.economy(), world.economy());
    assert_eq!(restored.assets(), world.assets());
    assert!(
        restored
            .institutions()
            .history
            .iter()
            .all(|entry| !entry.starts_with("world_internal_group_created:"))
    );
    restored.create_internal_group(request(2, 3)).unwrap();
    assert_eq!(restored.institutions().internal_groups.len(), 2);
    restored.validate().unwrap();
    assert_eq!(
        serde_json::from_value::<World>(serde_json::to_value(&restored).unwrap()).unwrap(),
        restored
    );
}

#[test]
fn world_group_receipts_cannot_claim_legacy_missing_phase_witnesses() {
    let mut world = fixture();
    merge(&mut world);
    world.create_internal_group(request(2, 3)).unwrap();
    let mut incomplete = serde_json::to_value(&world).unwrap();
    for field in ["rules_history", "lifecycle_journal"] {
        for entry in incomplete[field].as_array_mut().unwrap() {
            entry
                .as_object_mut()
                .unwrap()
                .remove("existing_internal_group_ids");
        }
    }
    assert!(serde_json::from_value::<World>(incomplete).is_err());
}

#[test]
fn group_receipt_cannot_include_a_member_dead_since_bootstrap() {
    let mut world = fixture();
    world.create_internal_group(request(1, 1)).unwrap();
    let mut forged = serde_json::to_value(&world).unwrap();
    let mut already_dead = world.people()[&PersonId(2)].clone();
    already_dead.die(Tick::ZERO).unwrap();
    already_dead.validate().unwrap();
    forged["people"]["2"] = serde_json::to_value(already_dead).unwrap();
    assert!(serde_json::from_value::<World>(forged).is_err());
}

#[test]
fn same_tick_later_death_requires_its_original_group_presence_witness() {
    let mut world = fixture();
    world.create_internal_group(request(1, 1)).unwrap();
    world
        .apply_status(fde_core::world::StatusObservation {
            input_id: "later-death".into(),
            subject: PersonId(2),
            observed_at: Tick::ZERO,
            change: fde_core::world::LifeChange::Dead,
            source: "host".into(),
            proof: "confirmed".into(),
        })
        .unwrap();
    let original = serde_json::to_value(&world).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(original.clone()).unwrap(),
        world
    );
    for erase_field in [false, true] {
        let mut forged = original.clone();
        if erase_field {
            forged["status"]["events"][0]
                .as_object_mut()
                .unwrap()
                .remove("existing_internal_group_ids");
        } else {
            forged["status"]["events"][0]["existing_internal_group_ids"] = serde_json::json!([]);
        }
        assert!(serde_json::from_value::<World>(forged).is_err());
    }
}
