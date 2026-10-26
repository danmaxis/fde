//! G08-O2: strategic conflicts composed from real operations.
//! Spec: FDE-06 (strategic events and aggregate costs, not tactical combat).
//! Each party's power is the count of an operation it really executes, paid
//! from its own accounts; any failure on either side leaves the World
//! byte-equal.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    assets::{AssetDescription, AssetId, AssetLabelBinding, AssetRegistry},
    economy::{AccountId, AccountOwner, Economy},
    institutions::{GovernancePolicy, Institutions, LifecycleMode, Organization},
    justice::{
        AuthorityGrant, Competency, ConflictOutcome, ConflictType, Justice, LegalProfile,
        OpenConflictRequest,
    },
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ResourceDefinition},
    world::{
        AssetRole, Bottleneck, CapabilityObservation, CapabilityStatus, ConflictCommitment,
        ConflictReceipt, OperationAssessmentRequest, OperationRequest, OperationTemplate,
        OperationalConfig, ResolveStrategicConflict, World,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

const GUARD: OrganizationId = OrganizationId(10);
const OTHER: OrganizationId = OrganizationId(20);
const THIRD: OrganizationId = OrganizationId(30);
const FUEL: ResourceId = ResourceId(1);
const RADIO: &str = "radio";
const CONFLICT: &str = "c1";
const CONFLICT_RECEIPTS: &str = "conflict_receipts";

type Comps = Vec<Competency>;
type RoleSeed = (&'static str, AssetRole, u32);

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

struct Spec {
    guard_comps: Comps,
    other_comps: Comps,
    fuel_guard: i64,
    fuel_other: i64,
    roles: Vec<RoleSeed>,
    slots: Vec<(OrganizationId, u32)>,
}

impl Spec {
    fn standard() -> Self {
        Self {
            guard_comps: vec![Competency::ExecuteOrder, Competency::ResolveConflict],
            other_comps: vec![Competency::ExecuteOrder, Competency::ResolveConflict],
            fuel_guard: 20,
            fuel_other: 20,
            roles: vec![
                ("veh-g1", AssetRole::Vehicle, 10),
                ("veh-g2", AssetRole::Vehicle, 10),
                ("veh-o1", AssetRole::Vehicle, 10),
                ("veh-o2", AssetRole::Vehicle, 10),
            ],
            slots: vec![],
        }
    }
}

struct Fx {
    world: World,
    g: AccountId,
    o: AccountId,
}

fn org(
    id: OrganizationId,
    name: &str,
    members: &[u64],
    people: &mut BTreeMap<PersonId, Individual>,
) -> Organization {
    let mut o = Organization::new(
        id,
        name,
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    o.set_lifecycle_mode(LifecycleMode::Dynamic);
    o.capacities = vec![("operating".into(), 1)];
    for m in members {
        o.add_member(PersonId(*m), Tick::ZERO).unwrap();
        let mut person = Individual::new(PersonId(*m), format!("member{m}"));
        person.relations.membership = Some(id);
        people.insert(PersonId(*m), person);
    }
    o
}

fn template(id: u64, jurisdiction: &str, caps: &[&str]) -> OperationTemplate {
    OperationTemplate {
        id,
        name: format!("Patrol {id}"),
        competency: Competency::ExecuteOrder,
        jurisdiction: jurisdiction.into(),
        per_operation: vec![(FUEL, q(5))],
        personnel: 1,
        vehicles: 1,
        facilities: 0,
        duration: 3,
        required_capabilities: caps.iter().map(|c| (*c).to_string()).collect(),
    }
}

/// Template 1: plain district patrol. 2: coast patrol (another
/// jurisdiction). 3: district patrol requiring the `radio` capability.
fn config(spec: &Spec) -> OperationalConfig {
    OperationalConfig {
        templates: vec![
            template(1, "district", &[]),
            template(2, "coast", &[]),
            template(3, "district", &[RADIO]),
        ],
        asset_roles: spec
            .roles
            .iter()
            .map(|(n, r, c)| (AssetId::new(*n).unwrap(), *r, *c))
            .collect(),
        schedule_slots: spec.slots.clone(),
    }
}

fn build(spec: &Spec) -> Fx {
    let mut people = BTreeMap::new();
    let mut guard = org(GUARD, "Guard", &[1, 3, 4], &mut people);
    let mut other = org(OTHER, "Other", &[2, 5, 6], &mut people);
    let third = org(THIRD, "Third", &[], &mut people);
    people.insert(PersonId(99), Individual::new(PersonId(99), "outsider"));

    let mut catalogue = Catalogue::new(1);
    let mut fuel = ResourceDefinition::stock(FUEL, "fuel", "energy", "litre");
    fuel.transferable = true;
    catalogue.insert(fuel).unwrap();
    let mut economy = Economy::new(catalogue);
    let g = economy
        .create_account(AccountOwner::Organization(GUARD), None)
        .unwrap();
    let o = economy
        .create_account(AccountOwner::Organization(OTHER), None)
        .unwrap();
    economy
        .initialize(g, FUEL, q(spec.fuel_guard), "seed fuel")
        .unwrap();
    economy
        .initialize(o, FUEL, q(spec.fuel_other), "seed fuel")
        .unwrap();

    let known = BTreeSet::from([GUARD, OTHER, THIRD]);
    let mut registry = AssetRegistry::new();
    for (name, owner) in [
        ("veh-g1", GUARD),
        ("veh-g2", GUARD),
        ("veh-o1", OTHER),
        ("veh-o2", OTHER),
    ] {
        let id = AssetId::new(name).unwrap();
        registry
            .declare_asset(
                id.clone(),
                owner,
                None,
                AssetDescription {
                    type_name: "vehicle".into(),
                    metadata: serde_json::json!({}),
                },
                Tick::ZERO,
                "seed vehicle",
                0,
            )
            .unwrap();
        registry
            .bind_asset_label(AssetLabelBinding::new(owner, name, id), &known, &economy)
            .unwrap();
        if owner == GUARD {
            guard.assets.push(name.into());
        } else {
            other.assets.push(name.into());
        }
    }

    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    for (organization, competencies) in [
        (GUARD, spec.guard_comps.clone()),
        (OTHER, spec.other_comps.clone()),
        (THIRD, vec![Competency::ResolveConflict]),
    ] {
        justice
            .register_authority(AuthorityGrant {
                organization,
                competencies,
                jurisdictions: vec!["district".into(), "coast".into()],
            })
            .unwrap();
    }
    let mut world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([guard, other, third]).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
        registry,
    )
    .unwrap();
    world.configure_operations(config(spec)).unwrap();
    Fx { world, g, o }
}

fn open_request(kind: ConflictType) -> OpenConflictRequest {
    OpenConflictRequest {
        id: CONFLICT.into(),
        first: GUARD,
        second: OTHER,
        kind,
        jurisdiction: "district".into(),
        actor: GUARD,
        tick: Tick::ZERO,
    }
}

fn opened_with(spec: &Spec, kind: ConflictType) -> Fx {
    let mut fx = build(spec);
    fx.world
        .open_strategic_conflict(open_request(kind))
        .unwrap();
    fx
}

fn opened(kind: ConflictType) -> Fx {
    opened_with(&Spec::standard(), kind)
}

fn json(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

fn available(world: &World, account: AccountId) -> Quantity {
    world.economy().account(account).unwrap().balances[&FUEL].available
}

fn op(
    input_id: u64,
    template: u64,
    organization: OrganizationId,
    count: u32,
    account: AccountId,
    personnel: &[u64],
    asset: &str,
) -> OperationRequest {
    OperationRequest {
        input_id,
        template,
        organization,
        count,
        accounts: vec![account],
        personnel: personnel.iter().map(|p| PersonId(*p)).collect(),
        assets: vec![AssetId::new(asset).unwrap()],
        tick: Tick::ZERO,
    }
}

const GUARD_PEOPLE: [u64; 3] = [1, 3, 4];
const OTHER_PEOPLE: [u64; 3] = [2, 5, 6];

fn guard_op(fx: &Fx, input_id: u64, template: u64, count: u32) -> OperationRequest {
    op(
        input_id,
        template,
        GUARD,
        count,
        fx.g,
        &GUARD_PEOPLE[..count as usize],
        "veh-g1",
    )
}

fn other_op(fx: &Fx, input_id: u64, template: u64, count: u32) -> OperationRequest {
    op(
        input_id,
        template,
        OTHER,
        count,
        fx.o,
        &OTHER_PEOPLE[..count as usize],
        "veh-o1",
    )
}

fn commit(request: OperationRequest) -> ConflictCommitment {
    ConflictCommitment {
        operation: Some(request),
    }
}

fn nothing() -> ConflictCommitment {
    ConflictCommitment { operation: None }
}

fn resolve_request(
    first: ConflictCommitment,
    second: ConflictCommitment,
) -> ResolveStrategicConflict {
    ResolveStrategicConflict {
        conflict: CONFLICT.into(),
        actor: GUARD,
        tick: Tick::ZERO,
        first,
        second,
    }
}

fn assert_rejected(world: &World, request: ResolveStrategicConflict, why: &str) {
    let mut candidate = world.clone();
    let before = json(&candidate);
    assert!(
        candidate.resolve_strategic_conflict(request).is_err(),
        "{why}"
    );
    assert_eq!(json(&candidate), before, "byte-equal: {why}");
    assert_eq!(&candidate, world, "equal: {why}");
    assert!(
        candidate.conflict_receipts().is_empty(),
        "no receipt: {why}"
    );
}

fn personnel_limit(world: &World, organization: OrganizationId, account: AccountId) -> u32 {
    let a = world
        .assess_operation(&OperationAssessmentRequest {
            template: 1,
            organization,
            accounts: vec![account],
        })
        .unwrap();
    a.limits
        .iter()
        .find(|(b, _)| *b == Bottleneck::Personnel)
        .map(|(_, n)| *n)
        .unwrap()
}

fn observe(world: &mut World, id: &str, organization: OrganizationId, status: CapabilityStatus) {
    world
        .apply_capability_observation(CapabilityObservation {
            input_id: id.into(),
            organization,
            capability: RADIO.into(),
            status,
            schema_version: 1,
            observed_at: Tick::ZERO,
            expires_at: Tick::new(10),
            source: "native-host".into(),
            proof: format!("proof:{id}"),
        })
        .unwrap();
}

fn check_ledger(fx: &Fx, receipt: &ConflictReceipt) {
    let ops = fx.world.operation_receipts();
    for (seq, account) in [
        (receipt.first_operation, fx.g),
        (receipt.second_operation, fx.o),
    ] {
        let Some(seq) = seq else { continue };
        let operation = ops.iter().find(|r| r.sequence == seq).unwrap();
        assert!(!operation.ledger_ids.is_empty());
        for id in &operation.ledger_ids {
            let entry = fx
                .world
                .economy()
                .ledger
                .iter()
                .find(|e| e.id == *id)
                .unwrap();
            assert_eq!(
                entry.from,
                Some(account),
                "paid from the party's own account"
            );
            assert_eq!(entry.resource, FUEL);
            assert_eq!(entry.cause, format!("operation:{seq}"));
        }
    }
}

#[test]
fn resolution_executes_both_operations_and_pays_real_costs() {
    let mut fx = opened(ConflictType::Commercial);
    let ledger_before = fx.world.economy().ledger.len();
    let first = guard_op(&fx, 1, 1, 2);
    let second = other_op(&fx, 2, 1, 1);
    let request = resolve_request(commit(first.clone()), commit(second.clone()));
    let receipt = fx
        .world
        .resolve_strategic_conflict(request.clone())
        .unwrap();

    assert_eq!(receipt.sequence, 1);
    assert_eq!(receipt.request, request);
    assert_eq!(receipt.kind, ConflictType::Commercial);
    assert_eq!((receipt.first_power, receipt.second_power), (2, 1));
    assert_eq!(receipt.outcome, ConflictOutcome::FirstPrevails);
    assert_eq!(fx.world.conflict_receipts(), std::slice::from_ref(&receipt));

    let ops = fx.world.operation_receipts();
    assert_eq!(ops.len(), 2);
    assert_eq!(ops[0].request, first);
    assert_eq!(ops[1].request, second);
    assert_eq!(receipt.first_operation, Some(ops[0].sequence));
    assert_eq!(receipt.second_operation, Some(ops[1].sequence));

    // Each party paid exactly count * per_operation from its own account.
    assert_eq!(available(&fx.world, fx.g), q(10));
    assert_eq!(available(&fx.world, fx.o), q(15));
    assert_eq!(fx.world.economy().ledger.len() - ledger_before, 2);
    check_ledger(&fx, &receipt);

    // Personnel and vehicles are really occupied.
    assert_eq!(personnel_limit(&fx.world, GUARD, fx.g), 1);
    assert_eq!(personnel_limit(&fx.world, OTHER, fx.o), 2);

    let c = &fx.world.justice().conflicts[CONFLICT];
    assert_eq!(c.resolved_at, Some(Tick::ZERO));
    assert_eq!(c.outcome, Some(ConflictOutcome::FirstPrevails));
    fx.world.validate().unwrap();

    // Second party prevails.
    let mut fx = opened(ConflictType::Logistic);
    let r = resolve_request(
        commit(guard_op(&fx, 1, 1, 1)),
        commit(other_op(&fx, 2, 1, 2)),
    );
    let receipt = fx.world.resolve_strategic_conflict(r).unwrap();
    assert_eq!(receipt.outcome, ConflictOutcome::SecondPrevails);
    assert_eq!(receipt.kind, ConflictType::Logistic);
    assert_eq!(available(&fx.world, fx.g), q(15));
    assert_eq!(available(&fx.world, fx.o), q(10));
    check_ledger(&fx, &receipt);

    // Stalemate.
    let mut fx = opened(ConflictType::Territorial);
    let r = resolve_request(
        commit(guard_op(&fx, 1, 1, 1)),
        commit(other_op(&fx, 2, 1, 1)),
    );
    let receipt = fx.world.resolve_strategic_conflict(r).unwrap();
    assert_eq!(receipt.outcome, ConflictOutcome::Stalemate);
    assert_eq!(
        fx.world.justice().conflicts[CONFLICT].outcome,
        Some(ConflictOutcome::Stalemate)
    );

    // None commits nothing: power 0, no cost, no operation.
    let mut fx = opened(ConflictType::Institutional);
    let ledger_before = fx.world.economy().ledger.len();
    let r = resolve_request(nothing(), commit(other_op(&fx, 2, 1, 1)));
    let receipt = fx.world.resolve_strategic_conflict(r).unwrap();
    assert_eq!((receipt.first_power, receipt.second_power), (0, 1));
    assert_eq!(receipt.first_operation, None);
    assert!(receipt.second_operation.is_some());
    assert_eq!(receipt.outcome, ConflictOutcome::SecondPrevails);
    assert_eq!(available(&fx.world, fx.g), q(20));
    assert_eq!(available(&fx.world, fx.o), q(15));
    assert_eq!(fx.world.operation_receipts().len(), 1);
    assert_eq!(fx.world.economy().ledger.len() - ledger_before, 1);

    let mut fx = opened(ConflictType::Legal);
    let receipt = fx
        .world
        .resolve_strategic_conflict(resolve_request(nothing(), nothing()))
        .unwrap();
    assert_eq!((receipt.first_power, receipt.second_power), (0, 0));
    assert_eq!(receipt.outcome, ConflictOutcome::Stalemate);
    assert!(fx.world.operation_receipts().is_empty());
    assert_eq!(available(&fx.world, fx.g), q(20));
    fx.world.validate().unwrap();
}

#[test]
fn insufficient_funds_on_either_side_rolls_back() {
    // Second party has 5 fuel: 2 operations need 10.
    let spec = Spec {
        fuel_other: 5,
        ..Spec::standard()
    };
    let fx = opened_with(&spec, ConflictType::Commercial);
    let r = resolve_request(
        commit(guard_op(&fx, 1, 1, 1)),
        commit(other_op(&fx, 2, 1, 2)),
    );
    assert_rejected(&fx.world, r, "second party cannot pay");

    // First party has 5 fuel: 2 operations need 10.
    let spec = Spec {
        fuel_guard: 5,
        ..Spec::standard()
    };
    let fx = opened_with(&spec, ConflictType::Commercial);
    let r = resolve_request(
        commit(guard_op(&fx, 1, 1, 2)),
        commit(other_op(&fx, 2, 1, 1)),
    );
    assert_rejected(&fx.world, r, "first party cannot pay");

    // A valid retry on the same world succeeds.
    let mut fx = fx;
    let r = resolve_request(
        commit(guard_op(&fx, 1, 1, 1)),
        commit(other_op(&fx, 2, 1, 2)),
    );
    let receipt = fx.world.resolve_strategic_conflict(r).unwrap();
    assert_eq!(receipt.outcome, ConflictOutcome::SecondPrevails);
    assert_eq!(available(&fx.world, fx.g), q(0));
    assert_eq!(available(&fx.world, fx.o), q(10));
    fx.world.validate().unwrap();
}

#[test]
fn achievable_capacity_bounds_power() {
    // Personnel: the guard has three members.
    let fx = opened(ConflictType::Commercial);
    let too_many = op(1, 1, GUARD, 4, fx.g, &[1, 3, 4, 99], "veh-g1");
    assert_rejected(
        &fx.world,
        resolve_request(commit(too_many), nothing()),
        "more than the personnel potential",
    );

    // Vehicles: capacity 1 per vehicle bounds a single selected vehicle.
    let spec = Spec {
        roles: vec![
            ("veh-g1", AssetRole::Vehicle, 1),
            ("veh-g2", AssetRole::Vehicle, 1),
            ("veh-o1", AssetRole::Vehicle, 10),
            ("veh-o2", AssetRole::Vehicle, 10),
        ],
        ..Spec::standard()
    };
    let fx = opened_with(&spec, ConflictType::Commercial);
    assert_rejected(
        &fx.world,
        resolve_request(commit(guard_op(&fx, 1, 1, 2)), nothing()),
        "two operations on one capacity-1 vehicle",
    );

    // Schedule: one concurrent slot, already used by a running operation.
    let spec = Spec {
        slots: vec![(GUARD, 1)],
        ..Spec::standard()
    };
    let mut fx = opened_with(&spec, ConflictType::Commercial);
    fx.world
        .execute_operation(op(7, 1, GUARD, 1, fx.g, &[1], "veh-g1"))
        .unwrap();
    let second_slot = op(8, 1, GUARD, 1, fx.g, &[3], "veh-g2");
    assert_rejected(
        &fx.world,
        resolve_request(commit(second_slot), nothing()),
        "no schedule slot left",
    );

    // Occupied people: two of three guards are running an operation.
    let mut fx = opened(ConflictType::Commercial);
    fx.world
        .execute_operation(op(7, 1, GUARD, 2, fx.g, &[1, 3], "veh-g1"))
        .unwrap();
    assert_eq!(personnel_limit(&fx.world, GUARD, fx.g), 1);
    let busy = op(8, 1, GUARD, 2, fx.g, &[4, 1], "veh-g2");
    assert_rejected(
        &fx.world,
        resolve_request(commit(busy), nothing()),
        "occupied people",
    );
    let order_matters = op(9, 1, GUARD, 2, fx.g, &[1, 4], "veh-g2");
    assert_rejected(
        &fx.world,
        resolve_request(commit(order_matters), nothing()),
        "occupied person selected",
    );
    // Control: the free guard can still commit one operation.
    let free = op(10, 1, GUARD, 1, fx.g, &[4], "veh-g2");
    let receipt = fx
        .world
        .resolve_strategic_conflict(resolve_request(commit(free), nothing()))
        .unwrap();
    assert_eq!(receipt.first_power, 1);

    // Template authority: the second party may not execute orders.
    let spec = Spec {
        other_comps: vec![Competency::ResolveConflict],
        ..Spec::standard()
    };
    let mut fx = opened_with(&spec, ConflictType::Commercial);
    assert_rejected(
        &fx.world,
        resolve_request(
            commit(guard_op(&fx, 1, 1, 1)),
            commit(other_op(&fx, 2, 1, 1)),
        ),
        "second party lacks template authority",
    );
    // Committing nothing needs no template authority.
    let receipt = fx
        .world
        .resolve_strategic_conflict(resolve_request(commit(guard_op(&fx, 1, 1, 1)), nothing()))
        .unwrap();
    assert_eq!(receipt.outcome, ConflictOutcome::FirstPrevails);
}

#[test]
fn armed_conflicts_need_confirmed_capability() {
    // Armed with a template that requires no capability.
    let fx = opened(ConflictType::Armed);
    assert_rejected(
        &fx.world,
        resolve_request(commit(guard_op(&fx, 1, 1, 1)), nothing()),
        "armed template without required capabilities",
    );
    // Same for the second side.
    assert_rejected(
        &fx.world,
        resolve_request(nothing(), commit(other_op(&fx, 2, 1, 1))),
        "armed template without required capabilities (second)",
    );

    // Required capability not usable: missing, then every non-usable status.
    assert_rejected(
        &fx.world,
        resolve_request(commit(guard_op(&fx, 1, 3, 1)), nothing()),
        "capability missing",
    );
    for (i, status) in [
        CapabilityStatus::Unknown,
        CapabilityStatus::Unsupported,
        CapabilityStatus::TemporarilyUnavailable,
        CapabilityStatus::Stale,
        CapabilityStatus::Known { capacity: 0 },
    ]
    .into_iter()
    .enumerate()
    {
        let mut fx = opened(ConflictType::Armed);
        observe(&mut fx.world, &format!("cap-{i}"), GUARD, status);
        assert_rejected(
            &fx.world,
            resolve_request(commit(guard_op(&fx, 1, 3, 1)), nothing()),
            "capability not usable",
        );
    }

    // Known capacity insufficient for the committed count.
    let mut fx = opened(ConflictType::Armed);
    observe(
        &mut fx.world,
        "cap-g",
        GUARD,
        CapabilityStatus::Known { capacity: 1 },
    );
    assert_rejected(
        &fx.world,
        resolve_request(commit(guard_op(&fx, 1, 3, 2)), nothing()),
        "count above known capacity",
    );

    // Known and sufficient on both sides: succeeds and pins the inputs.
    observe(
        &mut fx.world,
        "cap-o",
        OTHER,
        CapabilityStatus::Known { capacity: 1 },
    );
    let receipt = fx
        .world
        .resolve_strategic_conflict(resolve_request(
            commit(guard_op(&fx, 1, 3, 1)),
            commit(other_op(&fx, 2, 3, 1)),
        ))
        .unwrap();
    assert_eq!(receipt.outcome, ConflictOutcome::Stalemate);
    let ops = fx.world.operation_receipts();
    assert_eq!(
        ops[0].capability_inputs,
        vec![(RADIO.to_string(), "cap-g".to_string())]
    );
    assert_eq!(
        ops[1].capability_inputs,
        vec![(RADIO.to_string(), "cap-o".to_string())]
    );
    fx.world.validate().unwrap();

    // Non-armed conflicts need no capability at all.
    let mut fx = opened(ConflictType::Commercial);
    fx.world
        .resolve_strategic_conflict(resolve_request(commit(guard_op(&fx, 1, 1, 1)), nothing()))
        .unwrap();
    // ... but a template that requires one still needs it to be usable.
    let fx = opened(ConflictType::Commercial);
    assert_rejected(
        &fx.world,
        resolve_request(commit(guard_op(&fx, 1, 3, 1)), nothing()),
        "required capability missing even for a non-armed conflict",
    );
}

#[test]
fn duplicate_resolution() {
    let mut fx = opened(ConflictType::Commercial);
    let request = resolve_request(
        commit(guard_op(&fx, 1, 1, 2)),
        commit(other_op(&fx, 2, 1, 1)),
    );
    let receipt = fx
        .world
        .resolve_strategic_conflict(request.clone())
        .unwrap();
    let before = json(&fx.world);

    // Identical replay returns the same receipt and changes nothing.
    let replay = fx.world.resolve_strategic_conflict(request).unwrap();
    assert_eq!(replay, receipt);
    assert_eq!(json(&fx.world), before);
    assert_eq!(fx.world.conflict_receipts().len(), 1);
    assert_eq!(fx.world.operation_receipts().len(), 2);

    // A different request for the resolved conflict is rejected.
    let different = resolve_request(
        commit(guard_op(&fx, 3, 1, 1)),
        commit(other_op(&fx, 4, 1, 1)),
    );
    let mut candidate = fx.world.clone();
    assert!(candidate.resolve_strategic_conflict(different).is_err());
    assert_eq!(json(&candidate), before);
    let mut candidate = fx.world.clone();
    assert!(
        candidate
            .resolve_strategic_conflict(resolve_request(nothing(), nothing()))
            .is_err()
    );
    assert_eq!(json(&candidate), before);

    // An existing operation input_id cannot be reused as conflict power,
    // even with the identical (idempotent) operation request.
    let mut fx = opened(ConflictType::Commercial);
    let existing = op(7, 1, GUARD, 1, fx.g, &[1], "veh-g1");
    fx.world.execute_operation(existing.clone()).unwrap();
    assert_rejected(
        &fx.world,
        resolve_request(commit(existing), nothing()),
        "reused operation input_id",
    );
    let clash = other_op(&fx, 7, 1, 1);
    assert_rejected(
        &fx.world,
        resolve_request(nothing(), commit(clash)),
        "reused operation input_id with another request",
    );
}

#[test]
fn open_and_resolve_validation() {
    let fx = build(&Spec::standard());
    let before = json(&fx.world);
    let cases: Vec<(&str, OpenConflictRequest)> = vec![
        ("tick differs from the World tick", {
            let mut r = open_request(ConflictType::Commercial);
            r.tick = Tick::new(1);
            r
        }),
        ("same parties", {
            let mut r = open_request(ConflictType::Commercial);
            r.second = GUARD;
            r
        }),
        ("unknown party", {
            let mut r = open_request(ConflictType::Commercial);
            r.second = OrganizationId(777);
            r
        }),
        ("actor is not a party", {
            let mut r = open_request(ConflictType::Commercial);
            r.actor = THIRD;
            r
        }),
        ("empty id", {
            let mut r = open_request(ConflictType::Commercial);
            r.id = String::new();
            r
        }),
        ("empty jurisdiction", {
            let mut r = open_request(ConflictType::Commercial);
            r.jurisdiction = String::new();
            r
        }),
    ];
    for (name, request) in cases {
        let mut candidate = fx.world.clone();
        assert!(
            candidate.open_strategic_conflict(request).is_err(),
            "{name}"
        );
        assert_eq!(json(&candidate), before, "byte-equal: {name}");
    }

    // Actor without ResolveConflict authority.
    let spec = Spec {
        other_comps: vec![Competency::ExecuteOrder],
        ..Spec::standard()
    };
    let no_authority = build(&spec);
    let before_na = json(&no_authority.world);
    let mut candidate = no_authority.world.clone();
    let mut r = open_request(ConflictType::Commercial);
    r.actor = OTHER;
    assert!(candidate.open_strategic_conflict(r).is_err());
    assert_eq!(json(&candidate), before_na);

    // Duplicate id.
    let mut fx = opened(ConflictType::Commercial);
    let before = json(&fx.world);
    assert!(
        fx.world
            .open_strategic_conflict(open_request(ConflictType::Legal))
            .is_err()
    );
    assert_eq!(json(&fx.world), before);

    // Resolve validation.
    let g = guard_op(&fx, 1, 1, 1);
    let o = other_op(&fx, 2, 1, 1);
    let ok = resolve_request(commit(g.clone()), commit(o.clone()));
    let mut cases: Vec<(&str, ResolveStrategicConflict)> = Vec::new();
    let mut r = ok.clone();
    r.conflict = "missing".into();
    cases.push(("unknown conflict", r));
    let mut r = ok.clone();
    r.actor = THIRD;
    cases.push(("actor is not a party", r));
    let mut r = ok.clone();
    r.tick = Tick::new(1);
    cases.push(("wrong resolve tick", r));
    let mut wrong_org = g.clone();
    wrong_org.organization = OTHER;
    cases.push((
        "first commitment names the other party",
        resolve_request(commit(wrong_org), commit(o.clone())),
    ));
    let mut wrong_org = o.clone();
    wrong_org.organization = GUARD;
    cases.push((
        "second commitment names the other party",
        resolve_request(commit(g.clone()), commit(wrong_org)),
    ));
    cases.push((
        "template of another jurisdiction",
        resolve_request(commit(guard_op(&fx, 1, 2, 1)), commit(o.clone())),
    ));
    let mut late = g.clone();
    late.tick = Tick::new(1);
    cases.push((
        "operation tick differs from the World tick",
        resolve_request(commit(late), commit(o.clone())),
    ));
    let mut zero = g.clone();
    zero.count = 0;
    zero.personnel = vec![];
    cases.push((
        "zero count",
        resolve_request(commit(zero), commit(o.clone())),
    ));
    for (name, request) in cases {
        let mut candidate = fx.world.clone();
        let before = json(&candidate);
        assert!(
            candidate.resolve_strategic_conflict(request).is_err(),
            "{name}"
        );
        assert_eq!(json(&candidate), before, "byte-equal: {name}");
        assert_eq!(candidate, fx.world, "equal: {name}");
    }
    // Control: the unmodified request resolves.
    fx.world.resolve_strategic_conflict(ok).unwrap();
}

fn set_json(value: &mut serde_json::Value, path: &[&str], new: serde_json::Value) {
    let mut cursor = value;
    for key in path {
        cursor = match key.parse::<usize>() {
            Ok(i) => &mut cursor[i],
            Err(_) => &mut cursor[*key],
        };
    }
    *cursor = new;
}

/// Two resolved conflicts plus one standalone operation of the first party.
fn ingress_world() -> World {
    let mut fx = opened(ConflictType::Commercial);
    fx.world
        .execute_operation(op(9, 1, GUARD, 1, fx.g, &[4], "veh-g2"))
        .unwrap();
    fx.world
        .resolve_strategic_conflict(resolve_request(
            commit(guard_op(&fx, 1, 1, 2)),
            commit(other_op(&fx, 2, 1, 1)),
        ))
        .unwrap();
    fx.world.set_tick(Tick::new(3)).unwrap();
    let mut second = open_request(ConflictType::Logistic);
    second.id = "c2".into();
    second.tick = Tick::new(3);
    fx.world.open_strategic_conflict(second).unwrap();
    let at = |mut r: OperationRequest| {
        r.tick = Tick::new(3);
        r
    };
    let mut request = resolve_request(
        commit(at(guard_op(&fx, 3, 1, 1))),
        commit(at(other_op(&fx, 4, 1, 2))),
    );
    request.conflict = "c2".into();
    request.tick = Tick::new(3);
    fx.world.resolve_strategic_conflict(request).unwrap();
    fx.world
}

#[test]
fn ingress() {
    let world = ingress_world();
    world.validate().unwrap();
    assert_eq!(world.conflict_receipts().len(), 2);
    assert_eq!(world.operation_receipts().len(), 5);
    let value = serde_json::to_value(&world).unwrap();
    assert!(
        value.get(CONFLICT_RECEIPTS).is_some_and(|v| v.is_array()),
        "World serializes receipts under `{CONFLICT_RECEIPTS}`"
    );
    let text = json(&world);
    let decoded: World = serde_json::from_str(&text).unwrap();
    assert_eq!(decoded, world);
    assert_eq!(json(&decoded), text);
    assert_eq!(decoded.conflict_receipts(), world.conflict_receipts());

    let load = |forged: serde_json::Value| serde_json::from_value::<World>(forged);
    assert!(load(value.clone()).is_ok(), "control loads");
    let reject = |name: &str, mutate: &dyn Fn(&mut serde_json::Value)| {
        let mut forged = value.clone();
        mutate(&mut forged);
        assert!(load(forged).is_err(), "must reject forged ingress: {name}");
    };
    let first_seq = world.conflict_receipts()[0].first_operation.unwrap();
    let second_seq = world.conflict_receipts()[0].second_operation.unwrap();
    assert_ne!(first_seq, second_seq);

    reject("first power changed", &|v| {
        set_json(
            v,
            &[CONFLICT_RECEIPTS, "0", "first_power"],
            serde_json::json!(5),
        );
    });
    reject("second power changed", &|v| {
        set_json(
            v,
            &[CONFLICT_RECEIPTS, "0", "second_power"],
            serde_json::json!(0),
        );
    });
    reject("outcome changed", &|v| {
        set_json(
            v,
            &[CONFLICT_RECEIPTS, "0", "outcome"],
            serde_json::json!("second_prevails"),
        );
    });
    reject("kind changed", &|v| {
        set_json(
            v,
            &[CONFLICT_RECEIPTS, "0", "kind"],
            serde_json::json!("armed"),
        );
    });
    reject("receipt sequence not dense", &|v| {
        set_json(
            v,
            &[CONFLICT_RECEIPTS, "1", "sequence"],
            serde_json::json!(5),
        );
    });
    reject("operation sequence missing", &|v| {
        set_json(
            v,
            &[CONFLICT_RECEIPTS, "0", "first_operation"],
            serde_json::json!(99),
        );
    });
    reject("operation of the other party", &|v| {
        set_json(
            v,
            &[CONFLICT_RECEIPTS, "0", "first_operation"],
            serde_json::json!(second_seq),
        );
    });
    reject("operation with a different request", &|v| {
        // Operation 9 is a real GUARD operation that is not the commitment.
        set_json(
            v,
            &[CONFLICT_RECEIPTS, "0", "first_operation"],
            serde_json::json!(1),
        );
    });
    reject("operation dropped but power kept", &|v| {
        set_json(
            v,
            &[CONFLICT_RECEIPTS, "0", "first_operation"],
            serde_json::Value::Null,
        );
    });
    reject("two conflict receipts share an operation", &|v| {
        let shared = v[CONFLICT_RECEIPTS][0]["first_operation"].clone();
        set_json(v, &[CONFLICT_RECEIPTS, "1", "first_operation"], shared);
    });
    reject("commitment request differs from the operation", &|v| {
        set_json(
            v,
            &[
                CONFLICT_RECEIPTS,
                "0",
                "request",
                "first",
                "operation",
                "input_id",
            ],
            serde_json::json!(1234),
        );
    });
    reject("receipt tick differs from the operation tick", &|v| {
        set_json(
            v,
            &[CONFLICT_RECEIPTS, "1", "request", "tick"],
            serde_json::json!(0),
        );
    });
    reject("justice outcome mismatch", &|v| {
        set_json(
            v,
            &["justice", "conflicts", CONFLICT, "outcome"],
            serde_json::json!("stalemate"),
        );
    });
    reject("justice conflict unresolved", &|v| {
        set_json(
            v,
            &["justice", "conflicts", CONFLICT, "resolved_at"],
            serde_json::Value::Null,
        );
    });
    reject("receipt for an unknown conflict", &|v| {
        set_json(
            v,
            &[CONFLICT_RECEIPTS, "1", "request", "conflict"],
            serde_json::json!("nope"),
        );
    });

    // Contract trust: a conflict resolved without a receipt is legacy
    // Justice state, and the operations stay valid ordinary receipts.
    let mut stripped = value.clone();
    stripped.as_object_mut().unwrap().remove(CONFLICT_RECEIPTS);
    assert!(
        load(stripped).is_ok(),
        "legacy worlds without `{CONFLICT_RECEIPTS}` load"
    );

    // Legacy world with an open conflict and no receipts.
    let fx = opened(ConflictType::Commercial);
    let mut legacy = serde_json::to_value(&fx.world).unwrap();
    legacy.as_object_mut().unwrap().remove(CONFLICT_RECEIPTS);
    let loaded: World = serde_json::from_value(legacy).unwrap();
    assert!(loaded.conflict_receipts().is_empty());
    assert_eq!(loaded, fx.world);
}

#[test]
fn dissolved_party_leaves_conflict_unresolvable() {
    // Known limit: no successor re-parenting. Resolution fails closed and the
    // conflict stays open; the World stays valid.
    for dissolve in [true, false] {
        let mut fx = opened(ConflictType::Commercial);
        let historical_conflict = fx.world.justice().conflicts[CONFLICT].clone();
        let ledger = fx.world.economy().ledger.clone();
        let receipts = fx.world.conflict_receipts().to_vec();
        let mut request = if dissolve {
            fde_core::world::LifecycleRequest::dissolve(OTHER, GUARD, PersonId(1), Tick::ZERO)
        } else {
            fde_core::world::LifecycleRequest::merge(OTHER, GUARD, PersonId(1), Tick::ZERO)
        };
        request.source_authorization.actor = PersonId(2);
        if dissolve {
            fx.world.dissolve_organization(request).unwrap();
        } else {
            fx.world.merge_organizations(request).unwrap();
        }
        let guard = guard_op(&fx, 1, 1, 1);
        assert_rejected(
            &fx.world,
            resolve_request(commit(guard), nothing()),
            "party gone",
        );
        assert!(fx.world.justice().conflicts[CONFLICT].resolved_at.is_none());
        assert_eq!(fx.world.justice().conflicts[CONFLICT], historical_conflict);
        assert_eq!(
            fx.world.economy().ledger,
            ledger,
            "no implicit conflict charge"
        );
        assert_eq!(fx.world.conflict_receipts(), receipts);
        fx.world.validate().unwrap();
        let restored: World =
            serde_json::from_value(serde_json::to_value(&fx.world).unwrap()).unwrap();
        assert_eq!(
            restored, fx.world,
            "unresolved history survives transformation"
        );
    }
}
#[test]
fn ingress_rejects_forged_justice_outcome_when_receipts_deleted() {
    let world = ingress_world();
    let receipt = &world.conflict_receipts()[0];
    assert_eq!(receipt.request.conflict, CONFLICT);
    assert_eq!((receipt.first_power, receipt.second_power), (2, 1));
    assert_eq!(receipt.outcome, ConflictOutcome::FirstPrevails);
    let original = serde_json::to_value(&world).unwrap();
    assert!(serde_json::from_value::<World>(original.clone()).is_ok());
    let mut forged = original.clone();
    assert!(
        forged
            .as_object_mut()
            .unwrap()
            .remove(CONFLICT_RECEIPTS)
            .is_some()
    );
    assert!(serde_json::from_value::<World>(forged.clone()).is_ok());
    forged["justice"]["conflicts"][CONFLICT]["outcome"] = serde_json::json!("second_prevails");
    for (history, old, new) in [(
        &mut forged["justice"]["conflicts"][CONFLICT]["history"],
        "resolved:0:FirstPrevails",
        "resolved:0:SecondPrevails",
    )] {
        let mut changed = 0;
        for event in history.as_array_mut().unwrap() {
            if event == old {
                *event = serde_json::json!(new);
                changed += 1;
            }
        }
        assert_eq!(changed, 1);
    }
    let mut changed = 0;
    for event in forged["justice"]["history"].as_array_mut().unwrap() {
        if event == "conflict_resolved:c1:FirstPrevails" {
            *event = serde_json::json!("conflict_resolved:c1:SecondPrevails");
            changed += 1;
        }
    }
    assert_eq!(changed, 1);
    assert_eq!(forged["operation_receipts"], original["operation_receipts"]);
    assert_eq!(forged["economy"], original["economy"]);
    assert!(serde_json::from_value::<Justice>(forged["justice"].clone()).is_ok());
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "forged outcome accepted after conflict receipts were deleted"
    );
}
#[test]
fn independent_conflict_audits_reject_duplicate_and_malformed_markers() {
    let world = ingress_world();
    let original = serde_json::to_value(&world).unwrap();
    let marker = world
        .justice()
        .history
        .iter()
        .find(|entry| entry.starts_with("world_conflict_resolution:"))
        .unwrap()
        .clone();
    for extra in [marker, "world_conflict_resolution:not-json".to_string()] {
        let mut forged = original.clone();
        forged["justice"]["history"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!(extra));
        assert!(serde_json::from_value::<World>(forged).is_err());
    }
}
#[test]
fn strategic_cost_indicator_is_audited_without_extra_charge() {
    // Justice's default scaling gives an indicator of 2 and 1, not a payment.
    let expected = serde_json::json!({ "first": 2, "second": 1 });
    let mut fx = opened(ConflictType::Commercial);
    let ledger_before = fx.world.economy().ledger.len();
    let first = guard_op(&fx, 1, 1, 2);
    let second = other_op(&fx, 2, 1, 1);
    let request = resolve_request(commit(first), commit(second));
    let receipt = fx
        .world
        .resolve_strategic_conflict(request.clone())
        .unwrap();
    assert_eq!((receipt.first_power, receipt.second_power), (2, 1));
    let receipt_json = serde_json::to_value(&receipt).unwrap();
    assert_eq!(
        receipt_json.get("strategic_cost").cloned(),
        Some(expected.clone()),
        "receipt JSON must carry the auditable strategic_cost indicator for powers (2,1)"
    );
    let payload = fx
        .world
        .justice()
        .history
        .iter()
        .find_map(|event| event.strip_prefix("world_conflict_resolution:"))
        .expect("resolution must leave an independent audit marker");
    let audit: serde_json::Value = serde_json::from_str(payload).unwrap();
    assert_eq!(audit.get("strategic_cost").cloned(), Some(expected.clone()));
    assert_eq!(
        audit.get("strategic_cost"),
        receipt_json.get("strategic_cost")
    );

    // Only the operations' real inputs are charged.
    assert_eq!(available(&fx.world, fx.g), q(10));
    assert_eq!(available(&fx.world, fx.o), q(15));
    let ops = fx.world.operation_receipts();
    assert_eq!(ops.len(), 2);
    assert_eq!(ops[0].costs, vec![(fx.g, FUEL, q(10))]);
    assert_eq!(ops[1].costs, vec![(fx.o, FUEL, q(5))]);
    assert_eq!(fx.world.economy().ledger.len() - ledger_before, 2);
    check_ledger(&fx, &receipt);
    fx.world.validate().unwrap();

    let before = json(&fx.world);
    let replay = fx.world.resolve_strategic_conflict(request).unwrap();
    assert_eq!(replay, receipt);
    assert_eq!(json(&fx.world), before, "replay must not mutate the World");
    assert_eq!(fx.world.conflict_receipts().len(), 1);
    assert_eq!(fx.world.operation_receipts().len(), 2);
    assert_eq!(fx.world.economy().ledger.len() - ledger_before, 2);

    let decoded: World = serde_json::from_str(&before).unwrap();
    assert_eq!(decoded, fx.world);
    assert_eq!(json(&decoded), before);
    let roundtripped = serde_json::to_value(&decoded.conflict_receipts()[0]).unwrap();
    assert_eq!(roundtripped.get("strategic_cost").cloned(), Some(expected));

    let mut stripped = serde_json::to_value(&fx.world).unwrap();
    stripped.as_object_mut().unwrap().remove(CONFLICT_RECEIPTS);
    let loaded: World = serde_json::from_value(stripped).unwrap();
    assert!(loaded.conflict_receipts().is_empty());
    assert!(
        loaded
            .justice()
            .history
            .iter()
            .any(|event| event.contains("\"strategic_cost\"")),
        "the audit marker must survive receipt removal as independent evidence"
    );
}
#[test]
fn fractional_per_power_truncates_to_a_known_zero_indicator() {
    let fx = opened(ConflictType::Commercial);
    let mut value = serde_json::to_value(&fx.world).unwrap();
    value["justice"]["profile"]["conflict_cost_per_power"] = serde_json::json!(1);
    let mut world: World = serde_json::from_value(value).unwrap();
    let ledger_before = world.economy().ledger.len();
    let first = op(1, 1, GUARD, 1, fx.g, &[1], "veh-g1");
    let second = op(2, 1, OTHER, 1, fx.o, &[2], "veh-o1");
    let receipt = world
        .resolve_strategic_conflict(resolve_request(commit(first), commit(second)))
        .unwrap();
    assert_eq!((receipt.first_power, receipt.second_power), (1, 1));
    let zero = serde_json::json!({ "first": 0, "second": 0 });
    let receipt_json = serde_json::to_value(&receipt).unwrap();
    assert_eq!(
        receipt_json.get("strategic_cost").cloned(),
        Some(zero.clone())
    );
    let payload = world
        .justice()
        .history
        .iter()
        .find_map(|event| event.strip_prefix("world_conflict_resolution:"))
        .unwrap();
    let audit: serde_json::Value = serde_json::from_str(payload).unwrap();
    assert_eq!(audit.get("strategic_cost").cloned(), Some(zero.clone()));
    assert_eq!(available(&world, fx.g), q(15));
    assert_eq!(available(&world, fx.o), q(15));
    assert_eq!(world.economy().ledger.len() - ledger_before, 2);
    world.validate().unwrap();
    assert_eq!(
        receipt.strategic_cost.as_ref().map(|c| c.first.scaled()),
        Some(0)
    );
    let decoded: World = serde_json::from_str(&json(&world)).unwrap();
    assert_eq!(decoded, world);
    let roundtripped = serde_json::to_value(&decoded.conflict_receipts()[0]).unwrap();
    assert_eq!(roundtripped.get("strategic_cost").cloned(), Some(zero));
}

#[test]
fn pre_indicator_receipts_and_markers_roundtrip_and_replay_none() {
    let mut fx = opened(ConflictType::Commercial);
    let first = guard_op(&fx, 1, 1, 2);
    let second = other_op(&fx, 2, 1, 1);
    let request = resolve_request(commit(first), commit(second));
    fx.world
        .resolve_strategic_conflict(request.clone())
        .unwrap();
    // Removing the trailing field preserves the old marker's canonical order.
    let suffix = ",\"strategic_cost\":{\"first\":2,\"second\":1}";
    let mut legacy = serde_json::to_value(&fx.world).unwrap();
    legacy[CONFLICT_RECEIPTS][0]
        .as_object_mut()
        .unwrap()
        .remove("strategic_cost");
    let mut changed = 0;
    for event in legacy["justice"]["history"].as_array_mut().unwrap() {
        if let Some(text) = event.as_str()
            && text.contains(suffix)
        {
            changed += 1;
            *event = serde_json::json!(text.replace(suffix, ""));
        }
    }
    assert_eq!(changed, 1);
    let expected_history = legacy["justice"]["history"].clone();
    let mut world: World = serde_json::from_value(legacy).unwrap();
    world.validate().unwrap();
    let receipt = &world.conflict_receipts()[0];
    assert_eq!(receipt.strategic_cost, None, "legacy value stays absent");
    assert!(
        serde_json::to_value(receipt)
            .unwrap()
            .get("strategic_cost")
            .is_none()
    );
    assert_eq!(
        serde_json::to_value(world.justice()).unwrap()["history"],
        expected_history
    );
    let text = json(&world);
    let decoded: World = serde_json::from_str(&text).unwrap();
    assert_eq!(decoded, world);
    assert_eq!(json(&decoded), text);
    let replay = world.resolve_strategic_conflict(request).unwrap();
    assert_eq!(replay.strategic_cost, None);
    assert_eq!(json(&world), text, "legacy replay must not mutate");
}

#[test]
fn forged_and_malformed_indicators_fail_closed() {
    let mut fx = opened(ConflictType::Commercial);
    let first = guard_op(&fx, 1, 1, 2);
    let second = other_op(&fx, 2, 1, 1);
    fx.world
        .resolve_strategic_conflict(resolve_request(commit(first), commit(second)))
        .unwrap();
    let original = serde_json::to_value(&fx.world).unwrap();
    let genuine = ",\"strategic_cost\":{\"first\":2,\"second\":1}";
    for (path, value) in [
        (
            vec![CONFLICT_RECEIPTS, "0", "strategic_cost", "first"],
            serde_json::json!(9),
        ),
        (
            vec![CONFLICT_RECEIPTS, "0", "strategic_cost"],
            serde_json::json!("nine"),
        ),
        (
            vec![CONFLICT_RECEIPTS, "0", "strategic_cost", "second"],
            serde_json::json!(-1),
        ),
    ] {
        let mut forged = original.clone();
        set_json(&mut forged, &path, value);
        assert!(serde_json::from_value::<World>(forged).is_err());
    }
    for replacement in [
        ",\"strategic_cost\":{\"first\":9,\"second\":1}",
        ",\"strategic_cost\":9",
    ] {
        let mut forged = original.clone();
        for event in forged["justice"]["history"].as_array_mut().unwrap() {
            if let Some(text) = event.as_str() {
                *event = serde_json::json!(text.replace(genuine, replacement));
            }
        }
        assert!(serde_json::from_value::<World>(forged).is_err());
    }
}

#[test]
fn receipt_stripped_marker_indicator_is_independently_bounded() {
    let mut fx = opened(ConflictType::Commercial);
    let first = guard_op(&fx, 1, 1, 2);
    let second = other_op(&fx, 2, 1, 1);
    fx.world
        .resolve_strategic_conflict(resolve_request(commit(first), commit(second)))
        .unwrap();
    let original = serde_json::to_value(&fx.world).unwrap();
    let genuine = ",\"strategic_cost\":{\"first\":2,\"second\":1}";
    let inflated = ",\"strategic_cost\":{\"first\":2,\"second\":9}";
    let mut stripped = original.clone();
    stripped.as_object_mut().unwrap().remove(CONFLICT_RECEIPTS);
    assert!(serde_json::from_value::<World>(stripped).is_ok());
    let mut forged = original;
    forged.as_object_mut().unwrap().remove(CONFLICT_RECEIPTS);
    for event in forged["justice"]["history"].as_array_mut().unwrap() {
        if let Some(text) = event.as_str() {
            *event = serde_json::json!(text.replace(genuine, inflated));
        }
    }
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "a present stripped-receipt marker must match the immutable profile"
    );
}
fn resolved_indicator_snapshot() -> serde_json::Value {
    let mut fx = opened(ConflictType::Commercial);
    let first = guard_op(&fx, 1, 1, 2);
    let second = other_op(&fx, 2, 1, 1);
    fx.world
        .resolve_strategic_conflict(resolve_request(commit(first), commit(second)))
        .unwrap();
    serde_json::to_value(&fx.world).unwrap()
}

const MARKER_PREFIX: &str = "world_conflict_resolution:";
const GENUINE_INDICATOR: &str = ",\"strategic_cost\":{\"first\":2,\"second\":1}";

#[test]
fn markerless_receipt_indicator_is_independently_bounded() {
    let mut snapshot = resolved_indicator_snapshot();
    let history = snapshot["justice"]["history"].as_array_mut().unwrap();
    let before = history.len();
    history.retain(|event| !event.as_str().is_some_and(|t| t.starts_with(MARKER_PREFIX)));
    assert_eq!(before - history.len(), 1, "exactly one marker removed");
    let control: World = serde_json::from_value(snapshot.clone()).unwrap();
    let stored = control.conflict_receipts()[0].strategic_cost.as_ref();
    assert_eq!(
        serde_json::to_value(stored).unwrap(),
        serde_json::json!({ "first": 2, "second": 1 }),
        "markerless control keeps the genuine receipt indicator"
    );
    assert!(stored.is_some());
    let mut forged = snapshot;
    forged[CONFLICT_RECEIPTS][0]["strategic_cost"]["first"] = serde_json::json!(9);
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "receipt indicator must be bounded by the profile even with no marker"
    );
}

#[test]
fn receipt_indicator_removed_or_null_with_marker_present_fails_closed() {
    let original = resolved_indicator_snapshot();
    assert!(serde_json::from_value::<World>(original.clone()).is_ok());
    let mut removed = original.clone();
    assert!(
        removed[CONFLICT_RECEIPTS][0]
            .as_object_mut()
            .unwrap()
            .remove("strategic_cost")
            .is_some()
    );
    assert!(
        serde_json::from_value::<World>(removed).is_err(),
        "marker carries an indicator the receipt omits"
    );
    let mut nulled = original;
    nulled[CONFLICT_RECEIPTS][0]["strategic_cost"] = serde_json::Value::Null;
    assert!(
        serde_json::from_value::<World>(nulled).is_err(),
        "null receipt indicator must not match a marker carrying one"
    );
}

#[test]
fn marker_indicator_suffix_removed_with_receipt_present_fails_closed() {
    let mut forged = resolved_indicator_snapshot();
    let mut changed = 0;
    for event in forged["justice"]["history"].as_array_mut().unwrap() {
        if let Some(text) = event.as_str()
            && text.starts_with(MARKER_PREFIX)
            && text.contains(GENUINE_INDICATOR)
        {
            changed += 1;
            *event = serde_json::json!(text.replace(GENUINE_INDICATOR, ""));
        }
    }
    assert_eq!(changed, 1, "exactly one marker modified");
    assert!(forged[CONFLICT_RECEIPTS][0]["strategic_cost"].is_object());
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "canonical legacy-shaped marker must not match a receipt that has an indicator"
    );
}
#[test]
fn changed_profile_cannot_reinterpret_existing_strategic_indicators() {
    let original = resolved_indicator_snapshot();
    assert!(serde_json::from_value::<World>(original.clone()).is_ok());
    let mut changed = original.clone();
    changed["justice"]["profile"]["conflict_cost_per_power"] = serde_json::json!(5_000);
    assert!(serde_json::from_value::<Justice>(changed["justice"].clone()).is_ok());
    assert_eq!(changed[CONFLICT_RECEIPTS], original[CONFLICT_RECEIPTS]);
    assert_eq!(
        changed["justice"]["history"],
        original["justice"]["history"]
    );
    assert!(
        serde_json::from_value::<World>(changed).is_err(),
        "profile edits require historical witnesses before they may reinterpret existing indicators"
    );
}

#[test]
fn zero_power_conflict_retains_a_present_zero_indicator_without_payments() {
    let mut fx = opened(ConflictType::Legal);
    let ledger_before = fx.world.economy().ledger.len();
    let request = resolve_request(nothing(), nothing());
    let receipt = fx
        .world
        .resolve_strategic_conflict(request.clone())
        .unwrap();
    let expected = serde_json::json!({ "first": 0, "second": 0 });
    let value = serde_json::to_value(&receipt).unwrap();
    assert_eq!(value.get("strategic_cost"), Some(&expected));
    let payload = fx
        .world
        .justice()
        .history
        .iter()
        .find_map(|event| event.strip_prefix(MARKER_PREFIX))
        .unwrap();
    let audit: serde_json::Value = serde_json::from_str(payload).unwrap();
    assert_eq!(audit.get("strategic_cost"), Some(&expected));
    assert_eq!(fx.world.economy().ledger.len(), ledger_before);
    assert!(fx.world.operation_receipts().is_empty());
    assert_eq!(available(&fx.world, fx.g), q(20));
    assert_eq!(available(&fx.world, fx.o), q(20));
    let before = json(&fx.world);
    assert_eq!(
        fx.world.resolve_strategic_conflict(request).unwrap(),
        receipt
    );
    assert_eq!(json(&fx.world), before);
    assert_eq!(serde_json::from_str::<World>(&before).unwrap(), fx.world);
}
