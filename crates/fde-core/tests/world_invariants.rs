use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountOwner, Economy, OwnershipRemap, StockLocation},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{AuthorityGrant, CaseStage, Competency, Justice, LegalCase, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::Catalogue,
    world::{
        ActorBinding, CurrentPosition, RelocationObservation, RouteAvailability, RouteObservation,
        World, WorldError,
    },
};
use fde_types::{LocationId, OrganizationId, PersonId, Tick};

fn organization(id: u64) -> Organization {
    Organization::new(
        OrganizationId(id),
        format!("organization{id}"),
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap()
}

fn compose(
    economy: Economy,
    people: BTreeMap<PersonId, Individual>,
    organizations: Vec<Organization>,
    tick: Tick,
) -> Result<World, WorldError> {
    World::new(
        tick,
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
}

#[test]
fn ownership_events_cannot_be_in_the_future_of_the_world_clock() {
    let mut economy = Economy::new(Catalogue::new(1));
    let account = economy
        .create_account(AccountOwner::Person(PersonId(1)), None)
        .unwrap();
    economy
        .remap_ownership_batch(
            &[OwnershipRemap {
                account,
                expected_owner: AccountOwner::Person(PersonId(1)),
                new_owner: AccountOwner::Organization(OrganizationId(2)),
            }],
            Tick::new(5),
            "transfer",
        )
        .unwrap();
    let people = BTreeMap::from([(PersonId(1), Individual::new(PersonId(1), "former owner"))]);
    assert!(
        compose(
            economy.clone(),
            people.clone(),
            vec![organization(2)],
            Tick::ZERO
        )
        .is_err()
    );
    let world = compose(economy, people, vec![organization(2)], Tick::new(5)).unwrap();
    let mut encoded = serde_json::to_value(&world).unwrap();
    encoded["tick"] = serde_json::json!(0);
    assert!(serde_json::from_value::<World>(encoded).is_err());
}

#[test]
fn historical_owners_must_remain_real_entities_after_remapping() {
    for old in [
        AccountOwner::Person(PersonId(99)),
        AccountOwner::Organization(OrganizationId(99)),
    ] {
        let mut economy = Economy::new(Catalogue::new(1));
        let account = economy.create_account(old, None).unwrap();
        economy
            .remap_ownership_batch(
                &[OwnershipRemap {
                    account,
                    expected_owner: old,
                    new_owner: AccountOwner::Organization(OrganizationId(2)),
                }],
                Tick::ZERO,
                "transfer",
            )
            .unwrap();
        assert!(
            compose(economy, BTreeMap::new(), vec![organization(2)], Tick::ZERO).is_err(),
            "retaining only the current owner loses historical identity"
        );
    }
}

#[test]
fn in_transit_staff_cannot_investigate_but_can_work_after_arrival() {
    let subject = PersonId(1);
    let staff = PersonId(2);
    let authority = OrganizationId(3);
    let mut court = organization(authority.0);
    court.add_member(staff, Tick::ZERO).unwrap();
    court.capacities = vec![("legal_staff".into(), 1)];
    let mut worker = Individual::new(staff, "investigator");
    worker.relations.membership = Some(authority);
    let people = BTreeMap::from([
        (subject, Individual::new(subject, "subject")),
        (staff, worker),
    ]);
    let mut economy = Economy::new(Catalogue::new(1));
    let account = economy
        .create_account(AccountOwner::Person(staff), Some(StockLocation(1)))
        .unwrap();
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: authority,
            competencies: vec![
                Competency::Investigate,
                Competency::Prosecute,
                Competency::Judge,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([court]).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world
        .bind_actor(ActorBinding {
            person: staff,
            account,
            capabilities: vec![],
            skills: BTreeMap::new(),
            location: Some(LocationId(1)),
        })
        .unwrap();
    world
        .apply_relocation(RelocationObservation {
            input_id: "initial".into(),
            subject: staff,
            observed_at: Tick::ZERO,
            position: CurrentPosition::KnownAt(LocationId(1)),
            source: "host".into(),
            proof: "placed".into(),
        })
        .unwrap();
    world
        .apply_route_observation(RouteObservation {
            input_id: "route-input".into(),
            route_id: "route".into(),
            from: LocationId(1),
            to: LocationId(2),
            path: vec![LocationId(1), LocationId(2)],
            duration: 2,
            costs: vec![],
            fees: vec![],
            status: RouteAvailability::Open,
            schema_version: 1,
            observed_at: Tick::ZERO,
            expires_at: Tick::new(10),
            source: "host".into(),
            proof: "route-confirmed".into(),
        })
        .unwrap();
    world.start_travel(staff, "route").unwrap();
    world
        .enqueue_case(LegalCase::new(
            "case",
            subject,
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    world
        .transition_case("case", CaseStage::Reported, authority)
        .unwrap();
    let before = world.clone();
    assert!(
        world
            .transition_case("case", CaseStage::Investigating, authority)
            .is_err()
    );
    assert_eq!(world, before);
    assert_eq!(world.queued_cases(), &["case".to_string()]);
    world.set_tick(Tick::new(2)).unwrap();
    world.progress_travel(staff).unwrap();
    world
        .transition_case("case", CaseStage::Investigating, authority)
        .unwrap();
    world.validate().unwrap();
}
