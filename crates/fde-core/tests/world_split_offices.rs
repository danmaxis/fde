//! G08-L4b-5: suspended and case-linked offices move with World splits and
//! their legal effects follow the split (also through merge chains).

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        Assignment, AssignmentEndReason, AuthorizationRequest, Eligibility, GovernancePolicy,
        Institutions, LifecycleMode, Office, Organization, RestorationConflictPolicy,
    },
    justice::{
        AuthorityGrant, CaseStage, Competency, DecisionPolicy, Evidence, EvidencePolarity, Finding,
        Justice, LegalCase, LegalProfile,
    },
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        LifeChange, LifecycleRequest, OrganizationSplitRequest, SplitReceipt, StatusObservation,
        World,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const SRC: OrganizationId = OrganizationId(10);
const COURT: OrganizationId = OrganizationId(30);
const TARGET: OrganizationId = OrganizationId(40);
const FOURTH: OrganizationId = OrganizationId(50);
const LEADER: PersonId = PersonId(1);
const SEL: PersonId = PersonId(2);
const RET: PersonId = PersonId(3);
const RET2: PersonId = PersonId(4);
const COURT_MEMBER: PersonId = PersonId(5);
const EXTRA: PersonId = PersonId(6);
const FOURTH_MEMBER: PersonId = PersonId(7);
const SEL_OFFICE: OfficeId = OfficeId(1);
const RET_OFFICE: OfficeId = OfficeId(2);
const CREDITS: ResourceId = ResourceId(1);

type ReceiptForgery = Box<dyn FnOnce(&mut Vec<SplitReceipt>)>;

fn t(n: u64) -> Tick {
    Tick::new(n)
}

fn eligibility(person: PersonId) -> Eligibility {
    Eligibility {
        person,
        alive: true,
        in_custody: false,
        skills: vec![],
        support: 0,
        member_of: vec![SRC],
    }
}

fn dynamic_org(id: OrganizationId, name: &str, members: &[PersonId]) -> Organization {
    let mut org = Organization::new(
        id,
        name,
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    org.set_lifecycle_mode(LifecycleMode::Dynamic);
    for person in members {
        org.add_member(*person, Tick::ZERO).unwrap();
    }
    org.capacities.push(("operating".into(), 1));
    org
}

/// SRC (leader, selected holder, two retained people) plus an independent
/// COURT holding every legal competency, and a spare FOURTH organization.
fn fixture() -> (World, AccountId) {
    let mut src = dynamic_org(SRC, "Source", &[LEADER, SEL, RET, RET2, EXTRA]);
    src.define_office(Office::new(SEL_OFFICE, "Selected office", 1, vec![]))
        .unwrap();
    src.define_office(Office::new(RET_OFFICE, "Retained office", 1, vec![]))
        .unwrap();
    src.assign(SEL_OFFICE, &eligibility(SEL), Tick::ZERO, false)
        .unwrap();
    src.assign(RET_OFFICE, &eligibility(RET2), Tick::ZERO, false)
        .unwrap();
    src.confirm_native_projection(true).unwrap();
    let mut court = dynamic_org(COURT, "Court", &[COURT_MEMBER]);
    court.capacities.insert(0, ("legal_staff".into(), 1));
    let fourth = dynamic_org(FOURTH, "Fourth", &[FOURTH_MEMBER]);

    let mut people = BTreeMap::new();
    for (id, name, membership) in [
        (LEADER, "Leader", SRC),
        (SEL, "Selected", SRC),
        (RET, "Retained chief", SRC),
        (RET2, "Retained officer", SRC),
        (EXTRA, "Extra", SRC),
        (COURT_MEMBER, "Court member", COURT),
        (FOURTH_MEMBER, "Fourth member", FOURTH),
    ] {
        let mut person = Individual::new(id, name);
        person.relations.membership = Some(membership);
        person.last_event_tick = Some(Tick::ZERO);
        people.insert(id, person);
    }

    let mut catalogue = Catalogue::new(1);
    let mut definition = ResourceDefinition::stock(CREDITS, "credits", "currency", "unit");
    definition.transferable = true;
    catalogue.insert(definition).unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(SRC), None)
        .unwrap();
    economy
        .initialize(
            account,
            CREDITS,
            Quantity::from_scaled(25).unwrap(),
            "fixture funds",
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
        Institutions::new([src, court, fourth]).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world.set_tick(t(5)).unwrap();
    (world, account)
}

fn observe(world: &mut World, subject: PersonId, change: LifeChange, id: &str) {
    let at = world.tick();
    world
        .apply_status(StatusObservation {
            input_id: id.into(),
            subject,
            observed_at: at,
            change,
            source: "host".into(),
            proof: format!("confirmed:{id}"),
        })
        .unwrap();
}

fn evidence(id: &str, allegation: &str) -> Evidence {
    Evidence {
        id: id.into(),
        allegation: allegation.into(),
        polarity: EvidencePolarity::Inculpatory,
        origin: "host-record".into(),
        source: None,
        reliability: 90,
        accessible: true,
        admissible: true,
        tick: Tick::ZERO,
    }
}

/// Detains SEL, links the case to (SRC, SEL_OFFICE) and brings it to hearing.
fn detained_case(world: &mut World, id: &str) {
    observe(world, SEL, LifeChange::Detained, &format!("detain:{id}"));
    world
        .enqueue_case(LegalCase::new(
            id,
            SEL,
            "district",
            CaseStage::Observed,
            Tick::ZERO,
        ))
        .unwrap();
    world
        .associate_case_offices(id, SRC, &[SEL_OFFICE])
        .unwrap();
    for stage in [CaseStage::Reported, CaseStage::Investigating] {
        world.transition_case(id, stage, COURT).unwrap();
    }
    world
        .add_case_evidence(id, evidence(&format!("proof:{id}"), id))
        .unwrap();
    for stage in [CaseStage::Accused, CaseStage::Hearing] {
        world.transition_case(id, stage, COURT).unwrap();
    }
}

fn office_in(world: &World, org: OrganizationId, office: OfficeId) -> Option<&Office> {
    world
        .institutions()
        .organizations
        .get(&org)?
        .offices
        .iter()
        .find(|row| row.id == office)
}

fn all_assignments(world: &World, org: OrganizationId, office: OfficeId) -> Vec<&Assignment> {
    office_in(world, org, office)
        .map(|row| row.titular.iter().chain(row.acting.iter()).collect())
        .unwrap_or_default()
}

fn temp_holder(world: &World, org: OrganizationId, office: OfficeId) -> Option<PersonId> {
    office_in(world, org, office)?
        .acting
        .iter()
        .find(|row| row.temporary && row.end.is_none())
        .map(|row| row.person)
}

/// Organizations/offices where `person` has an assignment ended by `reason`.
fn ended_by(
    world: &World,
    person: PersonId,
    reason: AssignmentEndReason,
) -> Vec<(OrganizationId, OfficeId)> {
    let mut found = Vec::new();
    for (org_id, org) in &world.institutions().organizations {
        for office in &org.offices {
            if office
                .titular
                .iter()
                .chain(office.acting.iter())
                .any(|row| row.person == person && row.end_reason == Some(reason))
            {
                found.push((*org_id, office.id));
            }
        }
    }
    found
}

fn split_request(members: Vec<PersonId>) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source: SRC,
        target: TARGET,
        name: "Splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: LEADER,
        members,
        accounts: vec![],
        offices: vec![SEL_OFFICE],
        authorization: AuthorizationRequest {
            actor: RET,
            local_scope: true,
            amount: 0,
            tick: t(5),
            votes: vec![],
        },
        tick: t(5),
    }
}

fn json(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

#[test]
fn original_case_key_cannot_claim_an_existing_but_later_office_owner() {
    let (mut world, _) = split_detained("original-owner");
    world.set_tick(t(6)).unwrap();
    let mut request = LifecycleRequest::merge(TARGET, FOURTH, FOURTH_MEMBER, t(6));
    request.source_authorization.actor = LEADER;
    world.merge_organizations(request).unwrap();
    let current_office = world
        .lifecycle_journal()
        .last()
        .unwrap()
        .office_remaps
        .iter()
        .find(|(old, _)| *old == SEL_OFFICE)
        .unwrap()
        .1;
    let original = serde_json::to_value(&world).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(original.clone()).unwrap(),
        world
    );
    let mut forged = original;
    forged["cases"]["assignments"][0]["organization"] = serde_json::json!(FOURTH.0);
    forged["cases"]["assignments"][0]["office"] = serde_json::json!(current_office.0);
    let mut markers = 0;
    for event in forged["justice"]["history"].as_array_mut().unwrap() {
        let Some(payload) = event
            .as_str()
            .and_then(|text| text.strip_prefix("world_case_office_associated:"))
        else {
            continue;
        };
        let mut key: serde_json::Value = serde_json::from_str(payload).unwrap();
        key["organization"] = serde_json::json!(FOURTH.0);
        key["office"] = serde_json::json!(current_office.0);
        *event = serde_json::json!(format!("world_case_office_associated:{key}"));
        markers += 1;
    }
    assert_eq!(markers, 1);
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "existing organization identity is not proof of office ownership at association"
    );
}

/// Detained SEL with a linked hearing-stage case, split at tick 5.
/// Returns the world after the split plus the temporary appointee.
fn split_detained(case_id: &str) -> (World, PersonId) {
    let (mut world, account) = fixture();
    detained_case(&mut world, case_id);
    let temp = temp_holder(&world, SRC, SEL_OFFICE).expect("temporary cover for detained holder");
    let mut members = vec![LEADER, SEL, temp];
    members.sort();
    members.dedup();
    let mut request = split_request(members);
    request.accounts = vec![account];
    world.split_organization(request).unwrap();
    world.validate().unwrap();
    (world, temp)
}

#[test]
fn case_linked_office_moves_and_guilty_finding_applies_in_target() {
    let (mut world, _) = split_detained("guilty");
    // The office moved with its suspended holder; the source keeps the rest.
    assert!(office_in(&world, SRC, SEL_OFFICE).is_none());
    assert!(
        all_assignments(&world, TARGET, SEL_OFFICE)
            .iter()
            .any(|row| row.person == SEL && row.suspended && row.end.is_none())
    );
    assert!(office_in(&world, SRC, RET_OFFICE).is_some());

    world.set_tick(t(6)).unwrap();
    world
        .record_case_finding("guilty", COURT, Finding::Guilty)
        .unwrap();
    assert_eq!(
        ended_by(&world, SEL, AssignmentEndReason::GuiltyFinding),
        vec![(TARGET, SEL_OFFICE)],
        "the guilty finding must end the assignment in the target office"
    );
    assert!(office_in(&world, SRC, RET_OFFICE).is_some());
    assert_eq!(
        world.institutions().organizations[&SRC].active_holder(RET_OFFICE),
        Some(RET2),
        "source office is unaffected"
    );
    world.validate().unwrap();
}

#[test]
fn suspended_holder_office_moves_and_innocence_restores_in_target() {
    let (mut world, temp) = split_detained("innocent");
    let moved = office_in(&world, TARGET, SEL_OFFICE).unwrap();
    assert!(
        moved
            .titular
            .iter()
            .any(|row| row.person == SEL && row.suspended && row.end.is_none()),
        "suspended flag retained after the move"
    );
    assert_eq!(temp_holder(&world, TARGET, SEL_OFFICE), Some(temp));

    world.set_tick(t(6)).unwrap();
    world
        .record_case_finding("innocent", COURT, Finding::Innocent)
        .unwrap();
    world.set_tick(t(7)).unwrap();
    observe(&mut world, SEL, LifeChange::Released, "release");
    assert_eq!(
        world.institutions().organizations[&TARGET].active_holder(SEL_OFFICE),
        Some(SEL),
        "proven innocence restores the holder in the target"
    );
    assert!(
        all_assignments(&world, TARGET, SEL_OFFICE)
            .iter()
            .filter(|row| row.temporary)
            .all(|row| row.end.is_some()),
        "temporary service ends in the target"
    );
    assert!(ended_by(&world, SEL, AssignmentEndReason::GuiltyFinding).is_empty());
    world.validate().unwrap();
}

#[test]
fn appeal_restoration_after_split() {
    let (mut world, _) = split_detained("appeal");
    world.set_tick(t(6)).unwrap();
    world
        .record_case_finding("appeal", COURT, Finding::Guilty)
        .unwrap();
    assert_eq!(
        ended_by(&world, SEL, AssignmentEndReason::GuiltyFinding),
        vec![(TARGET, SEL_OFFICE)]
    );
    world.set_tick(t(7)).unwrap();
    observe(&mut world, SEL, LifeChange::Released, "release");
    world.set_tick(t(8)).unwrap();
    world
        .transition_case("appeal", CaseStage::Appeal, COURT)
        .unwrap();
    world.set_tick(t(10)).unwrap();
    world
        .transition_case("appeal", CaseStage::Hearing, COURT)
        .unwrap();
    world.set_tick(t(11)).unwrap();
    world
        .record_case_finding("appeal", COURT, Finding::Innocent)
        .unwrap();
    world
        .restore_case_after_appeal(
            "appeal",
            RestorationConflictPolicy::DenyIfCardinalityExceeded,
        )
        .unwrap();
    assert_eq!(
        world.institutions().organizations[&TARGET].active_holder(SEL_OFFICE),
        Some(SEL),
        "appeal reversal restores the holder in the target"
    );
    assert!(office_in(&world, SRC, SEL_OFFICE).is_none());
    world.validate().unwrap();
}

#[test]
fn unselected_suspended_or_temporary_holder_rejected() {
    let (mut world, account) = fixture();
    detained_case(&mut world, "unselected");
    // The cover for the detained holder is the (unretained) leader candidate.
    assert_eq!(temp_holder(&world, SRC, SEL_OFFICE), Some(LEADER));

    // Suspended titular holder SEL not selected; temporary LEADER selected.
    let mut no_holder = split_request(vec![LEADER, EXTRA]);
    no_holder.accounts = vec![account];
    // Temporary appointee LEADER not selected; suspended SEL selected.
    let mut no_temp = split_request(vec![SEL, EXTRA]);
    no_temp.leader = EXTRA;
    no_temp.accounts = vec![account];
    for (name, request) in [("holder", no_holder), ("temporary", no_temp)] {
        let before = json(&world);
        assert!(
            world.split_organization(request).is_err(),
            "unselected {name} accepted"
        );
        assert_eq!(json(&world), before, "rejection must not mutate ({name})");
        assert!(world.split_receipts().is_empty());
    }

    // Control: selecting both holder and cover is accepted, so the rejections
    // above are specifically about the unselected holders.
    let mut ok = split_request(vec![LEADER, SEL]);
    ok.accounts = vec![account];
    world.split_organization(ok).unwrap();
    world.validate().unwrap();
}

#[test]
fn split_then_merge_then_finding_resolves_through_chain() {
    let (mut world, _) = split_detained("chain-a");
    let mut merge = LifecycleRequest::merge(TARGET, FOURTH, FOURTH_MEMBER, t(5));
    merge.source_authorization.actor = LEADER;
    world.merge_organizations(merge).unwrap();
    world.validate().unwrap();
    world.set_tick(t(6)).unwrap();
    world
        .record_case_finding("chain-a", COURT, Finding::Guilty)
        .unwrap();
    let ended = ended_by(&world, SEL, AssignmentEndReason::GuiltyFinding);
    assert_eq!(ended.len(), 1, "exactly one ended assignment: {ended:?}");
    assert_eq!(ended[0].0, FOURTH, "link resolves SRC -> TARGET -> FOURTH");
    assert!(office_in(&world, SRC, SEL_OFFICE).is_none());
    world.validate().unwrap();
}

#[test]
fn merge_then_split_chain_resolves_to_final_office() {
    let (mut world, account) = fixture();
    detained_case(&mut world, "chain-b");
    let temp = temp_holder(&world, SRC, SEL_OFFICE).expect("temporary cover");
    let mut merge = LifecycleRequest::merge(SRC, FOURTH, FOURTH_MEMBER, t(5));
    merge.source_authorization.actor = LEADER;
    world.merge_organizations(merge).unwrap();
    world.validate().unwrap();
    // Find the merged office that now carries SEL's suspended assignment.
    let merged = world.institutions().organizations[&FOURTH]
        .offices
        .iter()
        .find(|office| office.titular.iter().any(|row| row.person == SEL))
        .map(|office| office.id)
        .expect("merged office with SEL");
    let mut members = vec![LEADER, SEL, temp];
    members.sort();
    members.dedup();
    let mut request = split_request(members);
    request.source = FOURTH;
    // Pre-existing split shape rules require at least one selected account.
    request.accounts = vec![account];
    request.offices = vec![merged];
    request.authorization.actor = FOURTH_MEMBER;
    world.split_organization(request).unwrap();
    world.validate().unwrap();
    world.set_tick(t(6)).unwrap();
    world
        .record_case_finding("chain-b", COURT, Finding::Guilty)
        .unwrap();
    assert_eq!(
        ended_by(&world, SEL, AssignmentEndReason::GuiltyFinding),
        vec![(TARGET, merged)],
        "link resolves SRC -> FOURTH -> TARGET"
    );
}

fn forged_split_world(mutate: impl FnOnce(&mut serde_json::Value)) -> Result<World, String> {
    let (world, _) = split_detained("forged");
    let mut value = serde_json::to_value(&world).unwrap();
    mutate(&mut value);
    serde_json::from_value(value).map_err(|error| error.to_string())
}

fn forge_receipts(value: &mut serde_json::Value, mutate: ReceiptForgery) {
    let mut receipts: Vec<SplitReceipt> =
        serde_json::from_value(value["split_receipts"].clone()).unwrap();
    mutate(&mut receipts);
    value["split_receipts"] = serde_json::to_value(receipts).unwrap();
}

#[test]
fn ingress_rejects_forged_office_location() {
    assert!(
        forged_split_world(|_| {}).is_ok(),
        "unmodified control must load"
    );

    let receipt_forgeries: Vec<(&str, ReceiptForgery)> = vec![
        (
            "retained office claimed moved",
            Box::new(|r| r[0].request.offices = vec![SEL_OFFICE, RET_OFFICE]),
        ),
        (
            "moved office dropped from receipt",
            Box::new(|r| r[0].request.offices = vec![]),
        ),
        (
            "moved office swapped for retained one",
            Box::new(|r| r[0].request.offices = vec![RET_OFFICE]),
        ),
    ];
    for (name, mutate) in receipt_forgeries {
        let result = forged_split_world(|value| forge_receipts(value, mutate));
        assert!(result.is_err(), "receipt forgery accepted: {name}");
    }

    // The moved office is forged back into the source organization JSON.
    let result = forged_split_world(|value| {
        let organizations = &mut value["institutions"]["organizations"];
        let target_offices = organizations[TARGET.0.to_string()]["offices"].clone();
        organizations[SRC.0.to_string()]["offices"]
            .as_array_mut()
            .unwrap()
            .push(target_offices[0].clone());
    });
    assert!(
        result.is_err(),
        "office duplicated back into source accepted"
    );

    // Moved office and its holder forged entirely back to the source.
    let result = forged_split_world(|value| {
        let organizations = &mut value["institutions"]["organizations"];
        let moved = organizations[TARGET.0.to_string()]["offices"]
            .as_array_mut()
            .unwrap()
            .remove(0);
        organizations[SRC.0.to_string()]["offices"]
            .as_array_mut()
            .unwrap()
            .push(moved);
    });
    assert!(result.is_err(), "office relocated back to source accepted");
}

#[test]
fn json_roundtrip_after_case_linked_split() {
    let (mut world, _) = split_detained("roundtrip");
    let encoded = json(&world);
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored, world);
    assert_eq!(json(&restored), encoded);
    // Still round-trips after a later legal effect in the target.
    world.set_tick(t(6)).unwrap();
    world
        .record_case_finding("roundtrip", COURT, Finding::Guilty)
        .unwrap();
    let later: World = serde_json::from_str(&json(&world)).unwrap();
    assert_eq!(later, world);
}
