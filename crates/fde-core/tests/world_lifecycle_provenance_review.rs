//! Independent lifecycle provenance regressions; fixtures use public World APIs.
use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        AuthorizationRequest, Eligibility, GovernancePolicy, Institutions, LifecycleMode, Office,
        Organization, RestorationConflictPolicy,
    },
    justice::{
        AuthorityGrant, CaseStage, Competency, DecisionPolicy, Evidence, EvidencePolarity, Finding,
        Justice, LegalCase, LegalProfile,
    },
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{LifeChange, LifecycleRequest, OrganizationSplitRequest, StatusObservation, World},
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const SOURCE: OrganizationId = OrganizationId(10);
const COURT: OrganizationId = OrganizationId(30);
const TARGET: OrganizationId = OrganizationId(40);
const LEADER: PersonId = PersonId(1);
const HOLDER: PersonId = PersonId(2);
const RETAINED: PersonId = PersonId(3);
const COURT_MEMBER: PersonId = PersonId(5);
const OFFICE: OfficeId = OfficeId(1);
const CREDITS: ResourceId = ResourceId(1);

fn tick(value: u64) -> Tick {
    Tick::new(value)
}

fn fixture(source_capacity: u64, court_capacity: u64) -> (World, AccountId) {
    let mut source = Organization::new(
        SOURCE,
        "Source",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    source.set_lifecycle_mode(LifecycleMode::Dynamic);
    for person in [LEADER, HOLDER, RETAINED, PersonId(4), PersonId(6)] {
        source.add_member(person, Tick::ZERO).unwrap();
    }
    source
        .capacities
        .push(("operating".into(), source_capacity));
    source
        .define_office(Office::new(OFFICE, "Selected", 1, vec![]))
        .unwrap();
    source
        .assign(
            OFFICE,
            &Eligibility {
                person: HOLDER,
                alive: true,
                in_custody: false,
                skills: vec![],
                support: 0,
                member_of: vec![SOURCE],
            },
            Tick::ZERO,
            false,
        )
        .unwrap();
    let mut court = Organization::new(
        COURT,
        "Court",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    court.set_lifecycle_mode(LifecycleMode::Dynamic);
    court.add_member(COURT_MEMBER, Tick::ZERO).unwrap();
    court.capacities = vec![
        ("legal_staff".into(), 1),
        ("operating".into(), court_capacity),
    ];
    let mut people = BTreeMap::new();
    for id in 1..=6 {
        let id = PersonId(id);
        let mut person = Individual::new(id, format!("person{}", id.0));
        person.relations.membership = Some(if id == COURT_MEMBER { COURT } else { SOURCE });
        person.last_event_tick = Some(Tick::ZERO);
        people.insert(id, person);
    }
    let mut catalogue = Catalogue::new(1);
    let mut resource = ResourceDefinition::stock(CREDITS, "credits", "currency", "unit");
    resource.transferable = true;
    catalogue.insert(resource).unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(SOURCE), None)
        .unwrap();
    economy
        .initialize(
            account,
            CREDITS,
            Quantity::from_scaled(25).unwrap(),
            "funds",
        )
        .unwrap();
    let mut justice = Justice::new(LegalProfile {
        decision: DecisionPolicy::Preponderance,
        investigation_capacity: 1,
        ..LegalProfile::default()
    })
    .unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: COURT,
            competencies: vec![
                Competency::Investigate,
                Competency::Prosecute,
                Competency::Judge,
                Competency::Appeal,
            ],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    let mut world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([source, court]).unwrap(),
        justice,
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

fn merge(world: &mut World, source: OrganizationId, successor: OrganizationId, actor: PersonId) {
    let mut request = LifecycleRequest::merge(source, successor, RETAINED, world.tick());
    request.source_authorization.actor = actor;
    world.merge_organizations(request).unwrap();
}

fn split_request(world: &World, account: AccountId) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source: SOURCE,
        target: TARGET,
        name: "Splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: LEADER,
        members: vec![LEADER, HOLDER],
        accounts: vec![account],
        offices: vec![OFFICE],
        authorization: AuthorizationRequest {
            actor: RETAINED,
            local_scope: true,
            amount: 0,
            tick: world.tick(),
            votes: vec![],
        },
        tick: world.tick(),
    }
}

fn roundtrip(world: &World) {
    world.validate().unwrap();
    let encoded = serde_json::to_string(world).unwrap();
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(&restored, world);
    assert_eq!(serde_json::to_string(&restored).unwrap(), encoded);
}

fn capacity(value: &mut serde_json::Value, organization: OrganizationId, amount: u64) {
    value["institutions"]["organizations"][organization.0.to_string()]["capacities"] =
        serde_json::json!([["operating", amount]]);
}

#[test]
fn explicit_null_zero_move_cannot_disable_capacity_witness() {
    let (mut world, _) = fixture(10, 0);
    merge(&mut world, COURT, SOURCE, COURT_MEMBER);
    roundtrip(&world);
    let mut value = serde_json::to_value(&world).unwrap();
    value["lifecycle_journal"][0]["successor_capacity_before"] = serde_json::Value::Null;
    capacity(&mut value, SOURCE, 99);
    assert!(serde_json::from_value::<World>(value).is_err());
}

#[test]
fn explicit_zero_null_cannot_erase_retained_split_capacity_anchor() {
    let (mut world, account) = fixture(10, 0);
    world
        .split_organization_with_capacity(split_request(&world, account), 2)
        .unwrap();
    merge(&mut world, TARGET, SOURCE, LEADER);
    let mut value = serde_json::to_value(&world).unwrap();
    value["lifecycle_journal"][0]["moved_capacity"] = serde_json::json!(0);
    value["lifecycle_journal"][0]["successor_capacity_before"] = serde_json::Value::Null;
    capacity(&mut value, SOURCE, 8);
    capacity(&mut value, TARGET, 99);
    assert!(serde_json::from_value::<World>(value).is_err());
}

fn observe(world: &mut World, change: LifeChange, id: &str) {
    world
        .apply_status(StatusObservation {
            input_id: id.into(),
            subject: HOLDER,
            observed_at: world.tick(),
            change,
            source: "host".into(),
            proof: id.into(),
        })
        .unwrap();
}

fn associate(world: &mut World, id: &str, organization: OrganizationId) {
    world
        .enqueue_case(LegalCase::new(
            id,
            HOLDER,
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    world
        .associate_case_offices(id, organization, &[OFFICE])
        .unwrap();
}

fn rewrite_association_organization(value: &mut serde_json::Value, organization: OrganizationId) {
    value["cases"]["assignments"][0]["organization"] = serde_json::json!(organization.0);
    for event in value["justice"]["history"].as_array_mut().unwrap() {
        if let Some(payload) = event
            .as_str()
            .and_then(|text| text.strip_prefix("world_case_office_associated:"))
        {
            let mut key: serde_json::Value = serde_json::from_str(payload).unwrap();
            key["organization"] = serde_json::json!(organization.0);
            *event = serde_json::json!(format!(
                "world_case_office_associated:{}",
                serde_json::to_string(&key).unwrap()
            ));
        }
    }
}

#[test]
fn case_key_cannot_claim_future_split_target() {
    let (mut world, account) = fixture(10, 1);
    observe(&mut world, LifeChange::Detained, "detain");
    associate(&mut world, "case", SOURCE);
    world.set_tick(tick(6)).unwrap();
    world
        .split_organization(split_request(&world, account))
        .unwrap();
    roundtrip(&world);
    let mut value = serde_json::to_value(&world).unwrap();
    rewrite_association_organization(&mut value, TARGET);
    assert!(serde_json::from_value::<World>(value).is_err());
}

#[test]
fn case_key_must_name_office_owner_not_merely_existing_organization() {
    for associated_at in [6, 7] {
        let (mut world, account) = fixture(10, 1);
        observe(&mut world, LifeChange::Detained, "detain");
        world.set_tick(tick(6)).unwrap();
        world
            .split_organization(split_request(&world, account))
            .unwrap();
        world.set_tick(tick(associated_at)).unwrap();
        associate(&mut world, "case", TARGET);
        roundtrip(&world);
        let mut value = serde_json::to_value(&world).unwrap();
        rewrite_association_organization(&mut value, SOURCE);
        assert!(
            serde_json::from_value::<World>(value).is_err(),
            "wrong owner accepted at {associated_at}"
        );
    }
}

fn legacy_capacity_world(anchored: bool, forged: bool) -> Result<World, serde_json::Error> {
    let (mut world, account) = fixture(10, 3);
    let (source, source_actor, retained) = if anchored {
        world
            .split_organization_with_capacity(split_request(&world, account), 2)
            .unwrap();
        (TARGET, LEADER, 2)
    } else {
        (COURT, COURT_MEMBER, 3)
    };
    merge(&mut world, source, SOURCE, source_actor);
    let mut value = serde_json::to_value(world).unwrap();
    let entry = value["lifecycle_journal"][0].as_object_mut().unwrap();
    entry.remove("moved_capacity");
    entry.remove("successor_capacity_before");
    capacity(&mut value, source, if forged { 99 } else { retained });
    capacity(&mut value, SOURCE, if anchored { 8 } else { 10 });
    serde_json::from_value(value)
}

#[test]
fn absent_both_legacy_capacity_fields_load_and_roundtrip_with_anchors() {
    for anchored in [false, true] {
        roundtrip(&legacy_capacity_world(anchored, false).unwrap());
    }
}

#[test]
fn absent_both_legacy_fields_do_not_discard_a_prior_split_capacity_anchor() {
    assert!(legacy_capacity_world(true, true).is_err());
}

#[test]
fn zero_capacity_source_merge_remains_current_and_roundtrips() {
    let (mut world, _) = fixture(10, 0);
    merge(&mut world, COURT, SOURCE, COURT_MEMBER);
    let value = serde_json::to_value(&world).unwrap();
    assert_eq!(value["lifecycle_journal"][0]["moved_capacity"], 0);
    assert_eq!(
        value["lifecycle_journal"][0]["successor_capacity_before"],
        10
    );
    roundtrip(&world);
}

#[test]
fn typed_lifecycle_capacity_wire_rejects_nulls_duplicates_and_partial_legacy() {
    let (mut world, _) = fixture(10, 0);
    merge(&mut world, COURT, SOURCE, COURT_MEMBER);
    for field in ["moved_capacity", "successor_capacity_before"] {
        let mut value = serde_json::to_value(&world).unwrap();
        value["lifecycle_journal"][0][field] = serde_json::Value::Null;
        assert!(
            serde_json::from_value::<World>(value).is_err(),
            "null {field}"
        );
    }
    let mut value = serde_json::to_value(&world).unwrap();
    value["lifecycle_journal"][0]
        .as_object_mut()
        .unwrap()
        .remove("successor_capacity_before");
    assert!(serde_json::from_value::<World>(value).is_err());
    let encoded = serde_json::to_string(&world).unwrap();
    let (prefix, tail) = encoded.split_once("\"lifecycle_journal\":").unwrap();
    let (journal, suffix) = tail.split_once(",\"rules_history\":").unwrap();
    for (needle, replacement) in [
        (
            "\"moved_capacity\":0",
            "\"moved_capacity\":0,\"moved_capacity\":0",
        ),
        (
            "\"successor_capacity_before\":10",
            "\"successor_capacity_before\":10,\"successor_capacity_before\":10",
        ),
        (
            "\"existing_internal_group_ids\":[]",
            "\"existing_internal_group_ids\":[],\"existing_internal_group_ids\":[]",
        ),
        (
            "\"existing_internal_group_ids\":[]",
            "\"existing_internal_group_ids\":null",
        ),
        ("\"sequence\":1", "\"sequence\":1,\"sequence\":1"),
    ] {
        assert!(journal.contains(needle));
        let malformed = format!(
            "{prefix}\"lifecycle_journal\":{},\"rules_history\":{suffix}",
            journal.replacen(needle, replacement, 1)
        );
        assert!(serde_json::from_str::<World>(&malformed).is_err());
    }
}

#[test]
fn legacy_case_links_without_phase_keep_tick_bounded_roundtrip_compatibility() {
    for before_split in [true, false] {
        let (mut world, account) = fixture(10, 1);
        observe(&mut world, LifeChange::Detained, "detain");
        if before_split {
            associate(&mut world, "case", SOURCE);
        }
        world.set_tick(tick(6)).unwrap();
        world
            .split_organization(split_request(&world, account))
            .unwrap();
        if !before_split {
            associate(&mut world, "case", TARGET);
        }
        let mut value = serde_json::to_value(&world).unwrap();
        value["cases"]["assignments"][0]
            .as_object_mut()
            .unwrap()
            .remove("association_phase");
        for event in value["justice"]["history"].as_array_mut().unwrap() {
            if let Some(payload) = event
                .as_str()
                .and_then(|text| text.strip_prefix("world_case_office_associated:"))
            {
                let mut key: serde_json::Value = serde_json::from_str(payload).unwrap();
                key.as_object_mut().unwrap().remove("association_phase");
                *event = serde_json::json!(format!(
                    "world_case_office_associated:{}",
                    serde_json::to_string(&key).unwrap()
                ));
            }
        }
        let legacy: World = serde_json::from_value(value.clone()).unwrap();
        roundtrip(&legacy);
        // Missing an old phase does not excuse an impossible original owner at
        // a strictly earlier/later tick.
        if before_split {
            rewrite_association_organization(&mut value, TARGET);
        } else {
            rewrite_association_organization(&mut value, SOURCE);
            value["cases"]["assignments"][0]["associated_at"] = serde_json::json!(7);
            for event in value["justice"]["history"].as_array_mut().unwrap() {
                if let Some(payload) = event
                    .as_str()
                    .and_then(|text| text.strip_prefix("world_case_office_associated:"))
                {
                    let mut key: serde_json::Value = serde_json::from_str(payload).unwrap();
                    key["associated_at"] = serde_json::json!(7);
                    *event = serde_json::json!(format!(
                        "world_case_office_associated:{}",
                        serde_json::to_string(&key).unwrap()
                    ));
                }
            }
            // Advance via the public API, keeping all stores valid.
            let mut later = legacy;
            later.set_tick(tick(7)).unwrap();
            value["tick"] = serde_json::json!(later.tick().get());
        }
        assert!(serde_json::from_value::<World>(value).is_err());
    }
}

#[test]
fn historical_case_key_and_post_split_guilt_appeal_restoration_survive() {
    let (mut world, account) = fixture(10, 1);
    observe(&mut world, LifeChange::Detained, "detain");
    associate(&mut world, "case", SOURCE);
    for stage in [CaseStage::Reported, CaseStage::Investigating] {
        world.transition_case("case", stage, COURT).unwrap();
    }
    world
        .add_case_evidence(
            "case",
            Evidence {
                id: "proof".into(),
                allegation: "case".into(),
                polarity: EvidencePolarity::Inculpatory,
                origin: "host".into(),
                source: None,
                reliability: 90,
                accessible: true,
                admissible: true,
                tick: Tick::ZERO,
            },
        )
        .unwrap();
    for stage in [CaseStage::Accused, CaseStage::Hearing] {
        world.transition_case("case", stage, COURT).unwrap();
    }
    world
        .split_organization(split_request(&world, account))
        .unwrap();
    world.set_tick(tick(6)).unwrap();
    world
        .record_case_finding("case", COURT, Finding::Guilty)
        .unwrap();
    observe(&mut world, LifeChange::Released, "release");
    world
        .transition_case("case", CaseStage::Appeal, COURT)
        .unwrap();
    world.set_tick(tick(8)).unwrap();
    world
        .transition_case("case", CaseStage::Hearing, COURT)
        .unwrap();
    world.set_tick(tick(9)).unwrap();
    world
        .record_case_finding("case", COURT, Finding::Innocent)
        .unwrap();
    world
        .restore_case_after_appeal("case", RestorationConflictPolicy::DenyIfCardinalityExceeded)
        .unwrap();
    let value = serde_json::to_value(&world).unwrap();
    assert_eq!(value["cases"]["assignments"][0]["organization"], SOURCE.0);
    assert_eq!(
        world.institutions().organizations[&TARGET].active_holder(OFFICE),
        Some(HOLDER)
    );
    roundtrip(&world);
}
