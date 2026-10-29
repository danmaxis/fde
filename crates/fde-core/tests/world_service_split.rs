//! Services must not prevent authorized, funded organizational splits.
use std::collections::BTreeMap;

use fde_core::{
    assets::{AssetDescription, AssetId, AssetRegistry},
    economy::{AccountId, AccountOwner, Economy, StockLocation},
    institutions::{
        AuthorizationRequest, GovernancePolicy, Institutions, LifecycleMode, Organization,
    },
    justice::{Justice, LegalProfile},
    people::{
        ActionKind, ActionTemplate, ActionTemplateConfig, DecisionConfig, Individual, Need,
        NeedRelief,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, AssetRole, CurrentPosition, OperationalConfig,
        OrganizationSplitRequest, RelocationObservation, ServiceBinding, ServiceCapacity,
        ServiceDefinition, ServiceId, ServiceStaffing, SplitHoldings, SplitOutcome, World,
        WorldError,
    },
};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const SOURCE: OrganizationId = OrganizationId(1);
const TARGET: OrganizationId = OrganizationId(2);
const SITE: LocationId = LocationId(9);

struct Fixture {
    world: World,
    moved_account: AccountId,
}

fn asset(name: &str) -> AssetId {
    AssetId::new(name).unwrap()
}

fn fixture(requires_freedom: bool) -> Result<Fixture, WorldError> {
    let mut organization = Organization::new(
        SOURCE,
        "Source",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    organization.set_lifecycle_mode(LifecycleMode::Dynamic);
    organization.capacities.push(("operating".into(), 2));
    let mut people = BTreeMap::new();
    for id in 1..=4 {
        let id = PersonId(id);
        organization.add_member(id, Tick::ZERO).unwrap();
        let mut person = Individual::new(id, format!("Service participant {}", id.0));
        person.relations.membership = Some(SOURCE);
        people.insert(id, person);
    }
    let mut catalogue = Catalogue::new(1);
    let mut credits = ResourceDefinition::stock(ResourceId(1), "credits", "currency", "unit");
    credits.transferable = true;
    catalogue.insert(credits).unwrap();
    let mut economy = Economy::new(catalogue);
    let mut organizational_accounts = Vec::new();
    for _ in 0..2 {
        let account = economy
            .create_account(
                AccountOwner::Organization(SOURCE),
                Some(StockLocation(SITE.0)),
            )
            .unwrap();
        economy
            .initialize(
                account,
                ResourceId(1),
                Quantity::from_scaled(1_000).unwrap(),
                "finite source funds",
            )
            .unwrap();
        organizational_accounts.push(account);
    }
    let mut actors = Vec::new();
    let mut bindings = Vec::new();
    let mut service_bindings = Vec::new();
    let mut definitions = Vec::new();
    let mut assets = AssetRegistry::new();
    let mut roles = Vec::new();
    for (id, name) in [(1, "moved-clinic"), (2, "retained-clinic")] {
        let person = PersonId(id);
        let account = economy
            .create_account(AccountOwner::Person(person), Some(StockLocation(SITE.0)))
            .unwrap();
        let facility = asset(name);
        assets
            .declare_asset(
                facility.clone(),
                SOURCE,
                Some(SITE),
                AssetDescription {
                    type_name: "facility".into(),
                    metadata: serde_json::json!({"facility_kind":"shelter"}),
                },
                Tick::ZERO,
                "scenario facility",
                0,
            )
            .unwrap();
        roles.push((facility.clone(), AssetRole::Facility, 1));
        actors.push(ActorBinding {
            person,
            account,
            capabilities: vec![],
            skills: BTreeMap::new(),
            location: Some(SITE),
        });
        bindings.push(ActionBinding {
            actor: person,
            action_id: 10,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: vec![],
        });
        bindings.push(ActionBinding {
            actor: person,
            action_id: 11,
            cost_destinations: vec![],
            provisions: vec![],
            payout_accounts: vec![],
        });
        service_bindings.push(ServiceBinding {
            version: 1,
            actor: person,
            action_id: 10,
            service_id: ServiceId(id),
        });
        definitions.push(ServiceDefinition {
            version: 1,
            id: ServiceId(id),
            facility,
            owner: SOURCE,
            site: SITE,
            allowed_action_ids: vec![10],
            allowed_action_kinds: vec![ActionKind::SeekSafety],
            capacity: ServiceCapacity {
                concurrent: 1,
                per_tick: 4,
            },
            staffing: ServiceStaffing {
                minimum: 0,
                eligible_staff: vec![],
            },
        });
    }
    let world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([organization]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![
                ActionTemplate {
                    action_id: 10,
                    kind: ActionKind::SeekSafety,
                    relief: NeedRelief::one(Need::Safety, 10),
                    costs: vec![],
                    payouts: vec![],
                    duration: 4,
                    economic_value: 0,
                    affinity: 0,
                    perceived_risk: 0,
                    principle_penalty: 0,
                    requires_freedom,
                    required_capabilities: vec![],
                    required_skill: None,
                    belief_subject: None,
                },
                ActionTemplate {
                    action_id: 11,
                    kind: ActionKind::Rest,
                    relief: NeedRelief::one(Need::Energy, 1),
                    costs: vec![],
                    payouts: vec![],
                    duration: 1,
                    economic_value: 0,
                    affinity: 0,
                    perceived_risk: 0,
                    principle_penalty: 0,
                    requires_freedom: true,
                    required_capabilities: vec![],
                    required_skill: None,
                    belief_subject: None,
                },
            ],
        },
        DecisionConfig::default(),
        assets,
    )
    .unwrap();
    let mut world = world
        .with_initial_positions(
            (1..=4)
                .map(|id| RelocationObservation {
                    input_id: format!("spawn:{id}"),
                    subject: PersonId(id),
                    observed_at: Tick::ZERO,
                    position: CurrentPosition::KnownAt(SITE),
                    source: "scenario".into(),
                    proof: "initial site".into(),
                })
                .collect(),
        )
        .unwrap()
        .with_bootstrap_bindings(actors, bindings)
        .unwrap();
    world
        .configure_operations(OperationalConfig {
            templates: vec![],
            asset_roles: roles,
            schedule_slots: vec![],
        })
        .unwrap();
    let world = world.with_bootstrap_services(definitions, service_bindings)?;
    Ok(Fixture {
        world,
        moved_account: organizational_accounts[0],
    })
}

fn request(account: AccountId) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source: SOURCE,
        target: TARGET,
        name: "Split shelter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: PersonId(1),
        members: vec![PersonId(1), PersonId(4)],
        accounts: vec![account],
        offices: vec![],
        authorization: AuthorizationRequest {
            actor: PersonId(3),
            local_scope: true,
            amount: 0,
            tick: Tick::new(1),
            votes: vec![],
        },
        tick: Tick::new(1),
    }
}

fn holdings() -> SplitHoldings {
    SplitHoldings {
        operating_capacity: 1,
        assets: vec![asset("moved-clinic")],
        contract_labels: vec![],
    }
}

#[test]
fn builder_rejects_nonphysical_facility_service_declarations() {
    assert!(fixture(true).is_ok(), "physical control must construct");
    assert!(matches!(
        fixture(false),
        Err(WorldError::InvalidConfiguration)
    ));
}

#[test]
fn funded_split_suspends_only_moved_service_and_preserves_history() {
    let Fixture {
        mut world,
        moved_account,
    } = fixture(true).unwrap();
    let moved_intent = world.start_action(PersonId(1), 10).unwrap().intent_id;
    let retained_intent = world.start_action(PersonId(2), 10).unwrap().intent_id;
    world.set_tick(Tick::new(1)).unwrap();
    let before = world.clone();
    let mut denied = request(moved_account);
    denied.authorization.actor = PersonId(999);
    assert!(
        world
            .split_organization_with_holdings(denied, holdings())
            .is_err()
    );
    assert_eq!(
        world, before,
        "failed authorization must preserve both services"
    );
    let receipt = world
        .split_organization_with_holdings(request(moved_account), holdings())
        .unwrap();
    assert_eq!(receipt.outcome, SplitOutcome::Split);
    assert_eq!(
        world
            .assets()
            .asset(&asset("moved-clinic"))
            .unwrap()
            .owner(),
        TARGET
    );
    assert_eq!(
        world
            .assets()
            .asset(&asset("retained-clinic"))
            .unwrap()
            .owner(),
        SOURCE
    );
    assert!(world.people()[&PersonId(1)].suspended_activity.is_some());
    assert!(world.people()[&PersonId(2)].activity.is_some());
    assert!(world.people()[&PersonId(2)].suspended_activity.is_none());
    assert!(
        world.receipts().is_empty(),
        "split must grant no service relief"
    );
    let state = serde_json::to_value(&world).unwrap();
    assert_eq!(state["service_store"]["claims"]["1"]["active"], false);
    assert_eq!(state["service_store"]["claims"]["2"]["active"], true);
    assert_eq!(
        state["service_store"]["claims"]["1"]["intent_id"],
        serde_json::to_value(moved_intent).unwrap()
    );
    assert_eq!(
        state["service_store"]["claims"]["2"]["intent_id"],
        serde_json::to_value(retained_intent).unwrap()
    );
    assert_eq!(
        world.economy().accounts[&moved_account].owner,
        AccountOwner::Organization(TARGET)
    );
    for (account, initial) in &before.economy().accounts {
        assert_eq!(world.economy().accounts[account].balances, initial.balances);
    }
    let encoded = serde_json::to_string(&world).unwrap();
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored, world);
    assert_eq!(serde_json::to_string(&restored).unwrap(), encoded);
    assert!(world.cancel_suspended_action(PersonId(1)).unwrap());
    assert!(
        world.receipts().is_empty(),
        "cancellation grants no benefits"
    );
    world.set_tick(Tick::new(2)).unwrap();
    assert!(world.start_action(PersonId(1), 11).unwrap().completed);
    let restored: World = serde_json::from_str(&serde_json::to_string(&world).unwrap()).unwrap();
    assert_eq!(
        restored, world,
        "another feasible action must remain usable"
    );
}

#[test]
fn ingress_validates_physical_services_in_earlier_rules_revisions() {
    let mut world = fixture(true).unwrap().world;
    world
        .configure_lifecycle(fde_core::world::LifecyclePolicy::default())
        .unwrap();
    let mut forged = serde_json::to_value(&world).unwrap();
    assert!(serde_json::from_value::<World>(forged.clone()).is_ok());
    let history = forged["rules_history"].as_array_mut().unwrap();
    let last_revision = history.last().unwrap()["revision"].clone();
    let declaration = history
        .iter_mut()
        .find(|snapshot| {
            snapshot["service_definitions"]
                .as_array()
                .is_some_and(|definitions| !definitions.is_empty())
        })
        .unwrap();
    assert_ne!(declaration["revision"], last_revision);
    declaration["actions"]["templates"][0]["requires_freedom"] = serde_json::json!(false);
    assert!(serde_json::from_value::<World>(forged).is_err());
}
