//! G08-L4b-8: governed organization formation without minting.

#![allow(dead_code)] // fixtures copied from world_lifecycle_consistency.rs

use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        AuthorizationRequest, Eligibility, GovernancePolicy, Institutions, LifecycleMode, Office,
        Organization,
    },
    justice::{AuthorityGrant, Competency, Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        FormationEvidence, LifecyclePolicy, NativeConfirmationInput, OrganizationSplitRequest,
        SplitDenial, SplitHoldings, SplitOutcome, World, WorldConfirmation, WorldError,
    },
};
use fde_types::{OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const SRC: OrganizationId = OrganizationId(10);
const THIRD: OrganizationId = OrganizationId(30);
const TARGET: OrganizationId = OrganizationId(40);
const LEADER: PersonId = PersonId(1);
const SEL: PersonId = PersonId(2);
const RET: PersonId = PersonId(3);
const RET2: PersonId = PersonId(4);
const THIRD_MEMBER: PersonId = PersonId(5);
const EXTRA: PersonId = PersonId(6);
const SEL_OFFICE: OfficeId = OfficeId(1);
const RET_OFFICE: OfficeId = OfficeId(2);
const GOV_OFFICE: OfficeId = OfficeId(3);
const CREDITS: ResourceId = ResourceId(1);
const GOODS: ResourceId = ResourceId(2);

fn t() -> Tick {
    Tick::new(5)
}

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

struct Fx {
    world: World,
    a_sel: AccountId,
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

fn fixture(mode: LifecycleMode) -> Fx {
    fixture_governed(mode, false, 1)
}

fn fixture_governed(mode: LifecycleMode, hierarchical: bool, cap: u64) -> Fx {
    fixture_full(mode, hierarchical, cap, 0)
}

/// `reserved` > 0 reserves that scaled credits amount on `a_sel`.
fn fixture_full(mode: LifecycleMode, hierarchical: bool, cap: u64, reserved: i64) -> Fx {
    let governance = if hierarchical {
        GovernancePolicy::Hierarchical { office: GOV_OFFICE }
    } else {
        GovernancePolicy::Decentralized { local_limit: 10 }
    };
    let mut src = Organization::new(SRC, "Source", governance).unwrap();
    src.set_lifecycle_mode(mode);
    for person in [LEADER, SEL, RET, RET2, EXTRA] {
        src.add_member(person, Tick::ZERO).unwrap();
    }
    src.capacities.push(("operating".into(), cap));
    src.define_office(Office::new(SEL_OFFICE, "Selected office", 1, vec![]))
        .unwrap();
    src.define_office(Office::new(RET_OFFICE, "Retained office", 1, vec![]))
        .unwrap();
    src.assign(SEL_OFFICE, &eligibility(SEL), Tick::ZERO, false)
        .unwrap();
    src.assign(RET_OFFICE, &eligibility(RET2), Tick::ZERO, false)
        .unwrap();
    if hierarchical {
        src.define_office(Office::new(GOV_OFFICE, "Governing office", 1, vec![]))
            .unwrap();
        src.assign(GOV_OFFICE, &eligibility(RET), Tick::ZERO, false)
            .unwrap();
    }
    src.confirm_native_projection(true).unwrap();

    let mut third = Organization::new(
        THIRD,
        "Third",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    third.set_lifecycle_mode(LifecycleMode::Dynamic);
    third.add_member(THIRD_MEMBER, Tick::ZERO).unwrap();
    third.capacities.push(("operating".into(), 1));

    let mut people = BTreeMap::new();
    for (id, name, membership) in [
        (LEADER, "Leader", SRC),
        (SEL, "Selected", SRC),
        (RET, "Retained chief", SRC),
        (RET2, "Retained officer", SRC),
        (EXTRA, "Extra", SRC),
        (THIRD_MEMBER, "Third member", THIRD),
    ] {
        let mut person = Individual::new(id, name);
        person.relations.membership = Some(membership);
        person.last_event_tick = Some(Tick::ZERO);
        people.insert(id, person);
    }

    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (GOODS, "goods")] {
        let mut definition = ResourceDefinition::stock(id, name, "currency", "unit");
        definition.transferable = true;
        catalogue.insert(definition).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let a_sel = economy
        .create_account(AccountOwner::Organization(SRC), None)
        .unwrap();
    let a_ret = economy
        .create_account(AccountOwner::Organization(SRC), None)
        .unwrap();
    let a_person = economy
        .create_account(AccountOwner::Person(LEADER), None)
        .unwrap();
    let a_third = economy
        .create_account(AccountOwner::Organization(THIRD), None)
        .unwrap();
    for (account, resource, amount) in [
        (a_sel, CREDITS, 25),
        (a_sel, GOODS, 4),
        (a_ret, CREDITS, 11),
        (a_person, CREDITS, 7),
        (a_third, CREDITS, 13),
    ] {
        economy
            .initialize(account, resource, q(amount), "fixture funds")
            .unwrap();
    }
    if reserved > 0 {
        economy
            .reserve(
                a_sel,
                CREDITS,
                q(reserved),
                "fixture reservation",
                Tick::ZERO,
            )
            .unwrap();
    }

    let mut world = World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([src, third]).unwrap(),
        justice(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    world.set_tick(t()).unwrap();
    Fx { world, a_sel }
}

fn justice() -> Justice {
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    justice
        .register_authority(AuthorityGrant {
            organization: THIRD,
            competencies: vec![Competency::IssueOrder, Competency::ExecuteOrder],
            jurisdictions: vec!["district".into()],
        })
        .unwrap();
    justice
}

fn dynamic() -> Fx {
    fixture(LifecycleMode::Dynamic)
}

fn dynamic_cap(cap: u64) -> Fx {
    fixture_governed(LifecycleMode::Dynamic, false, cap)
}

fn request(fx: &Fx) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source: SRC,
        target: TARGET,
        name: "Splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: LEADER,
        members: vec![LEADER, SEL],
        accounts: vec![fx.a_sel],
        offices: vec![SEL_OFFICE],
        authorization: AuthorizationRequest {
            actor: RET,
            local_scope: true,
            amount: 0,
            tick: t(),
            votes: vec![],
        },
        tick: t(),
    }
}

type JsonForgery = Box<dyn Fn(&mut serde_json::Value)>;

const TARGET2: OrganizationId = OrganizationId(41);
fn json(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

const CHARTER: &str = "Charter of the Splinter";

fn policy(minimum_operating_capacity: u64) -> LifecyclePolicy {
    LifecyclePolicy {
        minimum_operating_capacity,
        ..LifecyclePolicy::default()
    }
}

fn op_cap(world: &World, org: OrganizationId) -> u64 {
    world.institutions().organizations[&org]
        .capacities
        .iter()
        .filter(|(key, _)| key == "operating")
        .map(|(_, value)| *value)
        .sum()
}

fn formation_world(mode: LifecycleMode, min: u64) -> Fx {
    let mut fx = fixture_governed(mode, false, 10);
    fx.world.configure_lifecycle(policy(min)).unwrap();
    fx
}

fn dynamic_world() -> Fx {
    formation_world(LifecycleMode::Dynamic, 2)
}

fn holdings(k: u64) -> SplitHoldings {
    SplitHoldings {
        operating_capacity: k,
        ..SplitHoldings::default()
    }
}

fn totals(world: &World) -> BTreeMap<ResourceId, Quantity> {
    let mut sums: BTreeMap<ResourceId, Quantity> = BTreeMap::new();
    for account in world.economy().accounts.values() {
        for (resource, balance) in &account.balances {
            for part in [
                balance.available,
                balance.reserved,
                balance.in_transit,
                balance.inaccessible,
            ] {
                let entry = sums.entry(*resource).or_insert(Quantity::ZERO);
                *entry = entry.checked_add(part).unwrap();
            }
        }
    }
    sums
}

fn roundtrip(world: &World) {
    world.validate().unwrap();
    let encoded = json(world);
    let restored: World = serde_json::from_str(&encoded).unwrap();
    assert_eq!(&restored, world);
    assert_eq!(json(&restored), encoded);
}

fn formed_world() -> World {
    let mut fx = dynamic_world();
    let req = request(&fx);
    fx.world
        .form_organization(req, holdings(4), CHARTER.into())
        .unwrap();
    fx.world
}

fn plain_split_world() -> World {
    let mut fx = dynamic_world();
    let req = request(&fx);
    fx.world
        .split_organization_with_holdings(req, holdings(4))
        .unwrap();
    fx.world
}

fn native(id: &str) -> NativeConfirmationInput {
    NativeConfirmationInput {
        input_id: id.into(),
        organization: TARGET,
        split_sequence: 1,
        observed_at: t(),
        confirmation: WorldConfirmation::Confirmed,
        capability: "native-faction".into(),
        source: "host".into(),
        proof: "native projection exists".into(),
    }
}

fn forge_world(
    world: &World,
    mutate: impl FnOnce(&mut serde_json::Value),
) -> Result<World, serde_json::Error> {
    let mut value = serde_json::to_value(world).unwrap();
    mutate(&mut value);
    serde_json::from_value(value)
}

#[test]
fn formation_moves_holdings_and_records_evidence() {
    let mut fx = dynamic_world();
    let before_totals = totals(&fx.world);
    let source_cap = op_cap(&fx.world, SRC);
    let req = request(&fx);
    let receipt = fx
        .world
        .form_organization(req, holdings(4), CHARTER.into())
        .unwrap();
    assert_eq!(receipt.outcome, SplitOutcome::Split);
    let target = &fx.world.institutions().organizations[&TARGET];
    assert_eq!(target.lifecycle_mode, LifecycleMode::Dynamic);
    assert!(!target.native_confirmed);
    assert_eq!(target.charter, vec![CHARTER.to_string()]);
    assert_eq!(target.capacities, vec![("operating".to_string(), 4)]);
    assert_eq!(op_cap(&fx.world, SRC), source_cap - 4);
    assert!(target.history.contains(&format!("formed_from:{}:5", SRC.0)));
    assert!(target.history.iter().any(|h| h.starts_with("split_from:")));
    let source = &fx.world.institutions().organizations[&SRC];
    assert!(source.history.iter().any(|h| h.starts_with("split_to:")));
    assert!(!receipt.moved_resources.is_empty());
    assert_eq!(
        receipt.formation,
        Some(FormationEvidence {
            charter: CHARTER.into(),
            resource_support: receipt.moved_resources.clone(),
        })
    );
    assert_eq!(fx.world.split_receipts(), std::slice::from_ref(&receipt));
    assert_eq!(totals(&fx.world), before_totals, "nothing is minted");
    roundtrip(&fx.world);
}

#[test]
fn formation_attributes_never_from_caller() {
    let mut formed = dynamic_world();
    let mut plain = dynamic_world();
    let req_a = request(&formed);
    let req_b = request(&plain);
    let receipt_a = formed
        .world
        .form_organization(req_a, holdings(4), CHARTER.into())
        .unwrap();
    let mut receipt_b = plain
        .world
        .split_organization_with_holdings(req_b, holdings(4))
        .unwrap();
    assert!(receipt_b.formation.is_none());
    receipt_b.formation = receipt_a.formation.clone();
    assert_eq!(receipt_a, receipt_b);

    let mut orgs_a = formed.world.institutions().organizations.clone();
    let orgs_b = plain.world.institutions().organizations.clone();
    let target_a = orgs_a.get_mut(&TARGET).unwrap();
    let target_b = &orgs_b[&TARGET];
    assert_eq!(target_a.legitimacy, target_b.legitimacy);
    assert_eq!(target_a.cohesion, target_b.cohesion);
    assert_eq!(target_a.resilience, target_b.resilience);
    assert_eq!(target_a.relations, target_b.relations);
    assert_eq!(target_a.charter, vec![CHARTER.to_string()]);
    assert!(target_b.charter.is_empty());
    target_a.charter = target_b.charter.clone();
    let marker = format!("formed_from:{}:5", SRC.0);
    let before = target_a.history.len();
    target_a.history.retain(|entry| entry != &marker);
    assert_eq!(target_a.history.len() + 1, before);
    assert_eq!(orgs_a, orgs_b);
}

#[test]
fn formation_requires_operating_capacity() {
    for (name, k, min) in [
        ("zero", 0, 2),
        ("below minimum", 1, 2),
        ("zero, min one", 0, 1),
    ] {
        let mut fx = formation_world(LifecycleMode::Dynamic, min);
        let before = json(&fx.world);
        let req = request(&fx);
        let error = fx
            .world
            .form_organization(req, holdings(k), CHARTER.into())
            .expect_err(name);
        assert_eq!(error, WorldError::InvalidConfiguration, "{name}");
        assert_eq!(json(&fx.world), before, "{name}: byte-equal");
        assert!(fx.world.split_receipts().is_empty(), "{name}");
    }
    // Exactly the minimum passes.
    let mut fx = dynamic_world();
    let req = request(&fx);
    fx.world
        .form_organization(req, holdings(2), CHARTER.into())
        .unwrap();
    assert_eq!(op_cap(&fx.world, TARGET), 2);
    fx.world.validate().unwrap();
}

fn required(entries: &[(ResourceId, i64)]) -> LifecyclePolicy {
    LifecyclePolicy {
        minimum_operating_capacity: 2,
        required_available: entries.iter().map(|(r, n)| (*r, q(*n))).collect(),
        ..LifecyclePolicy::default()
    }
}

#[test]
fn formation_requires_required_available_resources() {
    // a_sel holds credits 25 and goods 4 (all available).
    for (name, entries) in [
        ("credits above moved", vec![(CREDITS, 26)]),
        ("goods above moved", vec![(GOODS, 5)]),
        ("one of two unmet", vec![(CREDITS, 25), (GOODS, 5)]),
    ] {
        let mut fx = dynamic_world();
        fx.world.configure_lifecycle(required(&entries)).unwrap();
        let before = json(&fx.world);
        let req = request(&fx);
        let error = fx
            .world
            .form_organization(req, holdings(4), CHARTER.into())
            .expect_err(name);
        assert_eq!(error, WorldError::InvalidConfiguration, "{name}");
        assert_eq!(json(&fx.world), before, "{name}: byte-equal");
        assert!(fx.world.split_receipts().is_empty(), "{name}");
    }

    // Exact thresholds pass.
    let mut fx = dynamic_world();
    fx.world
        .configure_lifecycle(required(&[(CREDITS, 25), (GOODS, 4)]))
        .unwrap();
    let req = request(&fx);
    fx.world
        .form_organization(req, holdings(4), CHARTER.into())
        .unwrap();
    fx.world.validate().unwrap();

    // Reserved balances do not count as available: a_sel holds 25 credits in
    // total, 10 of them reserved, so 15 are available.
    let reserved_world = |entries: &[(ResourceId, i64)]| {
        let mut fx = formation_world_reserved(10);
        fx.world.configure_lifecycle(required(entries)).unwrap();
        fx
    };
    let mut fx = reserved_world(&[(CREDITS, 20)]);
    let before = json(&fx.world);
    let req = request(&fx);
    let error = fx
        .world
        .form_organization(req, holdings(4), CHARTER.into())
        .expect_err("reserved credits are not available");
    assert_eq!(error, WorldError::InvalidConfiguration);
    assert_eq!(json(&fx.world), before);

    let mut fx = reserved_world(&[(CREDITS, 15)]);
    let req = request(&fx);
    let receipt = fx
        .world
        .form_organization(req, holdings(4), CHARTER.into())
        .unwrap();
    assert!(receipt.formation.is_some());
    fx.world.validate().unwrap();
    // in_transit-only balances need shipments; not constructed here.
}

fn formation_world_reserved(reserved: i64) -> Fx {
    fixture_full(LifecycleMode::Dynamic, false, 10, reserved)
}

#[test]
fn invalid_charter_rejected() {
    for (name, charter) in [
        ("empty", ""),
        ("blank", "   "),
        ("leading space", " Charter"),
        ("trailing space", "Charter "),
        ("newline", "Charter\ntext"),
        ("control", "Char\u{7}ter"),
    ] {
        let mut fx = dynamic_world();
        let before = json(&fx.world);
        let req = request(&fx);
        let error = fx
            .world
            .form_organization(req, holdings(4), charter.into())
            .expect_err(name);
        assert!(
            matches!(
                error,
                WorldError::InvalidReference | WorldError::InvalidObservation
            ),
            "{name}: {error:?}"
        );
        assert_eq!(json(&fx.world), before, "{name}: byte-equal");
        assert!(fx.world.split_receipts().is_empty(), "{name}");
    }
}

#[test]
fn fixed_rejected_internal_only_denied() {
    let mut fixed = formation_world(LifecycleMode::Fixed, 2);
    let before = json(&fixed.world);
    let req = request(&fixed);
    let error = fixed
        .world
        .form_organization(req, holdings(4), CHARTER.into())
        .expect_err("fixed");
    assert_eq!(error, WorldError::InvalidConfiguration);
    assert_eq!(json(&fixed.world), before);
    assert!(fixed.world.split_receipts().is_empty());

    let mut internal = formation_world(LifecycleMode::InternalOnly, 2);
    let before_orgs = internal.world.institutions().clone();
    let totals_before = totals(&internal.world);
    let req = request(&internal);
    let receipt = internal
        .world
        .form_organization(req, holdings(4), CHARTER.into())
        .unwrap();
    assert_eq!(
        receipt.outcome,
        SplitOutcome::Denied(SplitDenial::InternalOnly)
    );
    assert!(receipt.formation.is_none());
    assert!(receipt.moved_resources.is_empty());
    assert_eq!(receipt.moved_capacity, 0);
    // A recorded denial adds exactly its receipt-bound phase marker, but no
    // institutional domain state changes. The rejected Fixed command above
    // still requires the entire World to remain unchanged.
    let marker = format!(
        "world_split_phase:{}:{}:{}:{}:{}",
        receipt.sequence,
        receipt.lifecycle_sequence,
        receipt.request.source.0,
        receipt.request.target.0,
        receipt.request.tick.get()
    );
    let mut expected_history = before_orgs.history.clone();
    expected_history.push(marker.clone());
    assert_eq!(internal.world.institutions().history, expected_history);
    let mut institutions_without_audit = internal.world.institutions().clone();
    assert_eq!(institutions_without_audit.history.pop(), Some(marker));
    assert_eq!(institutions_without_audit, before_orgs);
    assert_eq!(totals(&internal.world), totals_before);
    assert_eq!(op_cap(&internal.world, SRC), 10);
    assert!(
        !internal
            .world
            .institutions()
            .organizations
            .contains_key(&TARGET)
    );
    roundtrip(&internal.world);
}

#[test]
fn formed_organization_can_be_natively_confirmed_and_split_again() {
    let mut fx = dynamic_world();
    let mut req = request(&fx);
    req.members = vec![LEADER, SEL, EXTRA];
    fx.world
        .form_organization(req, holdings(4), CHARTER.into())
        .unwrap();
    fx.world.record_native_confirmation(native("n1")).unwrap();
    assert!(fx.world.institutions().organizations[&TARGET].native_confirmed);
    fx.world.validate().unwrap();

    let second = OrganizationSplitRequest {
        source: TARGET,
        target: TARGET2,
        name: "Second splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: SEL,
        members: vec![SEL, EXTRA],
        accounts: vec![fx.a_sel],
        offices: vec![SEL_OFFICE],
        authorization: AuthorizationRequest {
            actor: LEADER,
            local_scope: true,
            amount: 0,
            tick: t(),
            votes: vec![],
        },
        tick: t(),
    };
    let receipt = fx
        .world
        .split_organization_with_holdings(second, holdings(2))
        .unwrap();
    assert_eq!(receipt.outcome, SplitOutcome::Split);
    assert!(receipt.formation.is_none());
    assert_eq!(op_cap(&fx.world, TARGET), 2);
    assert_eq!(op_cap(&fx.world, TARGET2), 2);
    assert_eq!(op_cap(&fx.world, SRC), 6);
    assert_eq!(fx.world.split_receipts().len(), 2);
    assert!(fx.world.split_receipts()[0].formation.is_some());
    roundtrip(&fx.world);
}

#[test]
fn ingress_rejects_forged_formation() {
    let world = formed_world();
    assert_eq!(
        forge_world(&world, |_| {}).unwrap(),
        world,
        "unmodified control must load"
    );
    let forgeries: Vec<(&str, JsonForgery)> = vec![
        (
            "receipt charter altered",
            Box::new(|v| {
                v["split_receipts"][0]["formation"]["charter"] = serde_json::json!("Other");
            }),
        ),
        (
            "target charter altered",
            Box::new(|v| {
                v["institutions"]["organizations"]["40"]["charter"] = serde_json::json!(["Other"]);
            }),
        ),
        (
            "consistent but invalid charter",
            Box::new(|v| {
                v["split_receipts"][0]["formation"]["charter"] = serde_json::json!(" padded ");
                v["institutions"]["organizations"]["40"]["charter"] =
                    serde_json::json!([" padded "]);
            }),
        ),
        (
            "resource support emptied",
            Box::new(|v| {
                v["split_receipts"][0]["formation"]["resource_support"] = serde_json::json!([]);
            }),
        ),
        (
            "resource support truncated",
            Box::new(|v| {
                v["split_receipts"][0]["formation"]["resource_support"]
                    .as_array_mut()
                    .unwrap()
                    .pop();
            }),
        ),
        (
            "formation nulled while marker remains",
            Box::new(|v| v["split_receipts"][0]["formation"] = serde_json::Value::Null),
        ),
        (
            "formation key removed while marker remains",
            Box::new(|v| {
                v["split_receipts"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("formation");
            }),
        ),
        (
            "formed_from marker removed while formation remains",
            Box::new(|v| {
                v["institutions"]["organizations"]["40"]["history"]
                    .as_array_mut()
                    .unwrap()
                    .retain(|h| !h.as_str().unwrap().starts_with("formed_from:"));
            }),
        ),
    ];
    for (name, edit) in forgeries {
        assert!(
            forge_world(&world, &*edit).is_err(),
            "forgery accepted: {name}"
        );
    }

    let plain = plain_split_world();
    assert!(forge_world(&plain, |_| {}).is_ok());
    let plain_forgeries: Vec<(&str, JsonForgery)> = vec![
        (
            "formation added to plain split receipt",
            Box::new(|v| {
                let support = v["split_receipts"][0]["moved_resources"].clone();
                v["split_receipts"][0]["formation"] =
                    serde_json::json!({"charter": "Fake", "resource_support": support});
            }),
        ),
        (
            "formation and charter added to plain split",
            Box::new(|v| {
                let support = v["split_receipts"][0]["moved_resources"].clone();
                v["split_receipts"][0]["formation"] =
                    serde_json::json!({"charter": "Fake", "resource_support": support});
                v["institutions"]["organizations"]["40"]["charter"] = serde_json::json!(["Fake"]);
            }),
        ),
        (
            "formed_from marker added to plain split target",
            Box::new(|v| {
                v["institutions"]["organizations"]["40"]["history"]
                    .as_array_mut()
                    .unwrap()
                    .push(serde_json::json!("formed_from:10:5"));
            }),
        ),
    ];
    for (name, edit) in plain_forgeries {
        assert!(
            forge_world(&plain, &*edit).is_err(),
            "forgery accepted: {name}"
        );
    }

    // Denied receipts have no formation.
    let mut denied = formation_world(LifecycleMode::InternalOnly, 2);
    let req = request(&denied);
    denied
        .world
        .form_organization(req, holdings(4), CHARTER.into())
        .unwrap();
    assert!(forge_world(&denied.world, |_| {}).is_ok());
    assert!(
        forge_world(&denied.world, |v| {
            v["split_receipts"][0]["formation"] =
                serde_json::json!({"charter": CHARTER, "resource_support": []});
        })
        .is_err(),
        "formation on a denied receipt accepted"
    );
}

#[test]
fn legacy_split_receipts_without_formation_load() {
    let world = plain_split_world();
    let mut value = serde_json::to_value(&world).unwrap();
    for receipt in value["split_receipts"].as_array_mut().unwrap() {
        assert!(
            receipt
                .as_object_mut()
                .unwrap()
                .remove("formation")
                .is_some()
        );
    }
    let restored: World = serde_json::from_value(value).unwrap();
    assert_eq!(restored, world);
    assert!(restored.split_receipts()[0].formation.is_none());
}

#[test]
fn formation_ingress_cannot_count_reserved_stock_as_available_support() {
    let mut fx = formation_world_reserved(20);
    fx.world
        .configure_lifecycle(required(&[(CREDITS, 10)]))
        .unwrap();
    assert_eq!(
        fx.world.economy().accounts[&fx.a_sel].balances[&CREDITS].available,
        q(5)
    );
    let req = request(&fx);
    let before = fx.world.clone();
    assert!(
        fx.world
            .form_organization(req.clone(), holdings(2), CHARTER.into())
            .is_err()
    );
    assert_eq!(fx.world, before);

    // Plain splits now enforce the same maintenance requirement. Build a
    // permitted control without that minimum, then forge the stricter rule
    // alongside the claimed formation without changing its actual stock.
    fx.world.configure_lifecycle(policy(2)).unwrap();
    fx.world
        .split_organization_with_holdings(req, holdings(2))
        .unwrap();
    let original = serde_json::to_value(&fx.world).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(original.clone()).unwrap(),
        fx.world
    );
    let mut forged = original;
    forge_maintenance_policy(&mut forged);
    let support = forged["split_receipts"][0]["moved_resources"].clone();
    forged["split_receipts"][0]["formation"] =
        serde_json::json!({"charter": CHARTER, "resource_support": support});
    forged["institutions"]["organizations"]["40"]["charter"] = serde_json::json!([CHARTER]);
    forged["institutions"]["organizations"]["40"]["history"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!("formed_from:10:5"));
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "formation ingress must enforce the same AVAILABLE requirement as execution"
    );
}

#[test]
fn formation_ingress_cannot_count_inaccessible_stock_as_available_support() {
    let mut fx = dynamic_world();
    let mut economy = fx.world.economy().clone();
    economy
        .set_inaccessible(fx.a_sel, CREDITS, q(20), true, t(), "blocked funds")
        .unwrap();
    fx.world = World::new(
        t(),
        fx.world.people().clone(),
        economy,
        fx.world.institutions().clone(),
        fx.world.justice().clone(),
        fx.world.action_config().clone(),
        fx.world.decision_config().clone(),
    )
    .unwrap();
    fx.world
        .configure_lifecycle(required(&[(CREDITS, 10)]))
        .unwrap();
    let req = request(&fx);
    let before = fx.world.clone();
    assert!(
        fx.world
            .form_organization(req.clone(), holdings(2), CHARTER.into())
            .is_err()
    );
    assert_eq!(fx.world, before);
    fx.world.configure_lifecycle(policy(2)).unwrap();
    fx.world
        .split_organization_with_holdings(req, holdings(2))
        .unwrap();
    let original = serde_json::to_value(&fx.world).unwrap();
    assert_eq!(
        serde_json::from_value::<World>(original.clone()).unwrap(),
        fx.world
    );
    let mut forged = original;
    forge_maintenance_policy(&mut forged);
    let support = forged["split_receipts"][0]["moved_resources"].clone();
    forged["split_receipts"][0]["formation"] =
        serde_json::json!({"charter": CHARTER, "resource_support": support});
    forged["institutions"]["organizations"]["40"]["charter"] = serde_json::json!([CHARTER]);
    forged["institutions"]["organizations"]["40"]["history"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!("formed_from:10:5"));
    assert!(serde_json::from_value::<World>(forged).is_err());
}

fn forge_maintenance_policy(snapshot: &mut serde_json::Value) {
    let revision = snapshot["split_receipts"][0]["rules_revision"].clone();
    let rules = snapshot["rules_history"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap();
    assert_eq!(rules["revision"], revision);
    let policy = serde_json::to_value(required(&[(CREDITS, 10)])).unwrap();
    rules["lifecycle_policy"] = policy.clone();
    snapshot["lifecycle_policy"] = policy;
}

#[test]
fn later_same_tick_reservations_do_not_rewrite_formation_viability() {
    let mut fx = dynamic_world();
    fx.world
        .configure_lifecycle(required(&[(CREDITS, 25)]))
        .unwrap();
    let req = request(&fx);
    let receipt = fx
        .world
        .form_organization(req, holdings(2), CHARTER.into())
        .unwrap();
    let mut economy = fx.world.economy().clone();
    economy
        .reserve(fx.a_sel, CREDITS, q(25), "later commitment", t())
        .unwrap();
    assert_eq!(
        economy.accounts[&fx.a_sel].balances[&CREDITS].available,
        q(0)
    );
    assert!(economy.ledger.last().unwrap().id.0 > receipt.ledger_boundary);
    let mut snapshot = serde_json::to_value(&fx.world).unwrap();
    snapshot["economy"] = serde_json::to_value(economy).unwrap();
    let restored: World = serde_json::from_value(snapshot).unwrap();
    assert_eq!(restored.split_receipts(), fx.world.split_receipts());
    restored.validate().unwrap();
}
