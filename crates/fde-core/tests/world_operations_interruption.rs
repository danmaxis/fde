use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    assets::{AssetDescription, AssetId, AssetLabelBinding, AssetRegistry},
    economy::{AccountId, AccountOwner, Economy, StockLocation},
    institutions::{
        AuthorizationRequest, Eligibility, GovernancePolicy, Institutions, LifecycleMode, Office,
        Organization,
    },
    justice::{AuthorityGrant, Competency, Justice, LegalProfile},
    people::{
        ActionCapability, ActionKind, ActionTemplate, ActionTemplateConfig, DecisionConfig,
        Individual, Need, NeedRelief,
    },
    resources::{Catalogue, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, AssetRole, Bottleneck, CurrentPosition, LifeChange,
        LifecycleRequest, OperationAssessmentRequest, OperationInterruption,
        OperationInterruptionRecord, OperationReceipt, OperationRequest, OperationTemplate,
        OperationalConfig, OrganizationSplitRequest, RelocationObservation, RouteAvailability,
        RouteObservation, StatusObservation, World, WorldError,
    },
};
use fde_types::{LocationId, OfficeId, OrganizationId, PersonId, Quantity, ResourceId, Tick};

const GUARD: OrganizationId = OrganizationId(10);
const OTHER: OrganizationId = OrganizationId(20);
const FUEL: ResourceId = ResourceId(1);
const HOME: LocationId = LocationId(1);
const AWAY: LocationId = LocationId(2);

type VehicleSeed = (&'static str, OrganizationId);
type PrepareFn = fn(&mut BTreeMap<PersonId, Individual>);
type RoleSeed = (&'static str, AssetRole, u32);
type Slots = Vec<(OrganizationId, u32)>;

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}

fn no_prepare(_: &mut BTreeMap<PersonId, Individual>) {}

struct Spec {
    /// Members of the guard organization (person 1 is the lifecycle actor).
    guards: Vec<u64>,
    fuel: i64,
    reserved: i64,
    extra_fuel: i64,
    assets: Vec<VehicleSeed>,
    busy: Vec<u64>,
    /// Guards bound for personal actions but not started.
    bound: Vec<u64>,
    /// Bound guards get a known position (for travel).
    located: bool,
    grant: bool,
    hierarchical: bool,
    prepare: PrepareFn,
    seed_cause: &'static str,
}

impl Spec {
    fn patrol() -> Self {
        Self {
            guards: vec![1, 3],
            fuel: 10,
            reserved: 0,
            extra_fuel: 0,
            assets: vec![("veh-1", GUARD)],
            busy: vec![],
            bound: vec![],
            located: false,
            grant: true,
            hierarchical: false,
            prepare: no_prepare,
            seed_cause: "seed fuel",
        }
    }
}

struct Fx {
    world: World,
    acct: AccountId,
    extra: AccountId,
}

fn build(spec: &Spec) -> Fx {
    let governance = if spec.hierarchical {
        GovernancePolicy::Hierarchical {
            office: OfficeId(1),
        }
    } else {
        GovernancePolicy::Decentralized { local_limit: 10 }
    };
    let mut guard = Organization::new(GUARD, "Guard", governance).unwrap();
    let mut other = Organization::new(
        OTHER,
        "Other",
        GovernancePolicy::Decentralized { local_limit: 10 },
    )
    .unwrap();
    if !spec.hierarchical {
        guard.set_lifecycle_mode(LifecycleMode::Dynamic);
    }
    other.set_lifecycle_mode(LifecycleMode::Dynamic);
    guard.capacities = vec![("operating".into(), 1)];
    other.capacities = vec![("operating".into(), 1)];
    let mut people = BTreeMap::new();
    for id in &spec.guards {
        guard.add_member(PersonId(*id), Tick::ZERO).unwrap();
        let mut person = Individual::new(PersonId(*id), format!("guard{id}"));
        person.relations.membership = Some(GUARD);
        people.insert(PersonId(*id), person);
    }
    other.add_member(PersonId(2), Tick::ZERO).unwrap();
    let mut two = Individual::new(PersonId(2), "other member");
    two.relations.membership = Some(OTHER);
    people.insert(PersonId(2), two);
    // A person who belongs to no organization at all.
    people.insert(PersonId(99), Individual::new(PersonId(99), "outsider"));
    if spec.hierarchical {
        guard
            .define_office(Office::new(OfficeId(1), "Commander", 1, vec![]))
            .unwrap();
        guard
            .assign(
                OfficeId(1),
                &Eligibility {
                    person: PersonId(spec.guards[0]),
                    alive: true,
                    in_custody: false,
                    skills: vec![],
                    support: 50,
                    member_of: vec![GUARD],
                },
                Tick::ZERO,
                false,
            )
            .unwrap();
    }
    (spec.prepare)(&mut people);

    let mut catalogue = Catalogue::new(1);
    let mut fuel = ResourceDefinition::stock(FUEL, "fuel", "energy", "litre");
    fuel.transferable = true;
    catalogue.insert(fuel).unwrap();
    let mut economy = Economy::new(catalogue);
    let acct = economy
        .create_account(AccountOwner::Organization(GUARD), None)
        .unwrap();
    if spec.fuel > 0 {
        economy
            .initialize(acct, FUEL, q(spec.fuel), spec.seed_cause)
            .unwrap();
    }
    if spec.reserved > 0 {
        economy
            .reserve(acct, FUEL, q(spec.reserved), "future patrol", Tick::ZERO)
            .unwrap();
    }
    let extra = economy
        .create_account(AccountOwner::Organization(GUARD), None)
        .unwrap();
    if spec.extra_fuel > 0 {
        economy
            .initialize(extra, FUEL, q(spec.extra_fuel), "seed extra fuel")
            .unwrap();
    }
    let other_org_acct = economy
        .create_account(AccountOwner::Organization(OTHER), None)
        .unwrap();
    economy
        .initialize(other_org_acct, FUEL, q(1000), "seed other fuel")
        .unwrap();
    let person_acct = economy
        .create_account(AccountOwner::Person(PersonId(99)), None)
        .unwrap();
    economy
        .initialize(person_acct, FUEL, q(1000), "seed person fuel")
        .unwrap();

    let wallets: Vec<(u64, AccountId)> = spec
        .busy
        .iter()
        .chain(spec.bound.iter())
        .map(|id| {
            (
                *id,
                economy
                    .create_account(
                        AccountOwner::Person(PersonId(*id)),
                        spec.located.then_some(StockLocation(HOME.0)),
                    )
                    .unwrap(),
            )
        })
        .collect();
    let known = BTreeSet::from([GUARD, OTHER]);
    let mut registry = AssetRegistry::new();
    for (name, owner) in &spec.assets {
        let id = AssetId::new(*name).unwrap();
        registry
            .declare_asset(
                id.clone(),
                *owner,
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
            .bind_asset_label(AssetLabelBinding::new(*owner, *name, id), &known, &economy)
            .unwrap();
        if *owner == GUARD {
            guard.assets.push((*name).into());
        } else {
            other.assets.push((*name).into());
        }
    }
    let mut justice = Justice::new(LegalProfile::default()).unwrap();
    if spec.grant {
        justice
            .register_authority(AuthorityGrant {
                organization: GUARD,
                competencies: vec![Competency::ExecuteOrder],
                jurisdictions: vec!["district".into()],
            })
            .unwrap();
    }
    let mut world = World::new_with_assets(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([guard, other]).unwrap(),
        justice,
        ActionTemplateConfig {
            version: 1,
            templates: vec![ActionTemplate {
                action_id: 12,
                kind: ActionKind::Rest,
                relief: NeedRelief::one(Need::Wellbeing, 5),
                costs: vec![],
                payouts: vec![],
                duration: 5,
                economic_value: 0,
                affinity: 0,
                perceived_risk: 0,
                principle_penalty: 0,
                requires_freedom: true,
                required_capabilities: vec![],
                required_skill: None,
                belief_subject: None,
            }],
        },
        DecisionConfig::default(),
        registry,
    )
    .unwrap();
    // A genuinely busy guard: a multi-tick Rest action started through the
    // real action API.
    for (id, wallet) in wallets {
        world
            .bind_actor(ActorBinding {
                person: PersonId(id),
                account: wallet,
                capabilities: vec![ActionCapability::Supplier],
                skills: BTreeMap::new(),
                location: spec.located.then_some(HOME),
            })
            .unwrap();
        if spec.located {
            world
                .apply_relocation(RelocationObservation {
                    input_id: format!("spawn-{id}"),
                    subject: PersonId(id),
                    observed_at: Tick::ZERO,
                    position: CurrentPosition::KnownAt(HOME),
                    source: "scenario".into(),
                    proof: "initial-placement".into(),
                })
                .unwrap();
        }
        world
            .bind_action(ActionBinding {
                actor: PersonId(id),
                action_id: 12,
                cost_destinations: vec![],
                provisions: vec![],
                payout_accounts: vec![],
            })
            .unwrap();
        if spec.busy.contains(&id) {
            let outcome = world.start_action(PersonId(id), 12).unwrap();
            assert!(!outcome.completed, "busy guard must still be mid-action");
        }
    }
    Fx { world, acct, extra }
}

fn patrol_template(duration: u32) -> OperationTemplate {
    OperationTemplate {
        id: 1,
        name: "Patrol".into(),
        competency: Competency::ExecuteOrder,
        jurisdiction: "district".into(),
        per_operation: vec![(FUEL, q(5))],
        personnel: 1,
        vehicles: 1,
        facilities: 0,
        duration,
        required_capabilities: vec![],
    }
}

fn config(roles: &[RoleSeed], duration: u32, slots: Slots) -> OperationalConfig {
    OperationalConfig {
        templates: vec![patrol_template(duration)],
        asset_roles: roles
            .iter()
            .map(|(name, role, cap)| (AssetId::new(*name).unwrap(), *role, *cap))
            .collect(),
        schedule_slots: slots,
    }
}

fn configured(spec: &Spec, roles: &[RoleSeed], duration: u32, slots: Slots) -> Fx {
    let mut fx = build(spec);
    fx.world
        .configure_operations(config(roles, duration, slots))
        .unwrap();
    fx
}

fn asset(name: &str) -> AssetId {
    AssetId::new(name).unwrap()
}

fn req(
    input_id: u64,
    count: u32,
    accounts: &[AccountId],
    personnel: &[u64],
    assets: &[&str],
    tick: u64,
) -> OperationRequest {
    OperationRequest {
        input_id,
        template: 1,
        organization: GUARD,
        count,
        accounts: accounts.to_vec(),
        personnel: personnel.iter().map(|p| PersonId(*p)).collect(),
        assets: assets.iter().map(|a| asset(a)).collect(),
        tick: Tick::new(tick),
    }
}

fn json(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

fn available(world: &World, account: AccountId) -> Quantity {
    world.economy().account(account).unwrap().balances[&FUEL].available
}

fn limit(world: &World, accounts: &[AccountId], which: Bottleneck) -> Option<u32> {
    world
        .assess_operation(&OperationAssessmentRequest {
            template: 1,
            organization: GUARD,
            accounts: accounts.to_vec(),
        })
        .unwrap()
        .limits
        .iter()
        .find(|(b, _)| *b == which)
        .map(|(_, n)| *n)
}

fn potential(world: &World, accounts: &[AccountId]) -> u32 {
    world
        .assess_operation(&OperationAssessmentRequest {
            template: 1,
            organization: GUARD,
            accounts: accounts.to_vec(),
        })
        .unwrap()
        .potential
}

fn two_vehicles() -> [RoleSeed; 2] {
    [
        ("veh-1", AssetRole::Vehicle, 1),
        ("veh-2", AssetRole::Vehicle, 1),
    ]
}

fn status(id: &str, subject: u64, at: u64, change: LifeChange) -> StatusObservation {
    StatusObservation {
        input_id: id.into(),
        subject: PersonId(subject),
        observed_at: Tick::new(at),
        change,
        source: "host/game".into(),
        proof: format!("confirmed:{id}"),
    }
}

fn apply(world: &mut World, id: &str, subject: u64, change: LifeChange) {
    let at = world.tick().get();
    assert_eq!(
        world.apply_status(status(id, subject, at, change)),
        Ok(true),
        "status {id} must change the world"
    );
}

fn interrupted(world: &World, index: usize) -> Option<OperationInterruptionRecord> {
    world.operation_receipts()[index].interrupted.clone()
}

/// The interruption record without its witness (the witness value is an
/// implementation choice; only its presence in the record is required).
fn cause_at(world: &World, index: usize) -> Option<(Tick, OperationInterruption)> {
    interrupted(world, index).map(|record| (record.at, record.cause))
}

fn died(person: u64) -> OperationInterruption {
    OperationInterruption::ParticipantDied {
        person: PersonId(person),
    }
}

fn detained(person: u64) -> OperationInterruption {
    OperationInterruption::ParticipantDetained {
        person: PersonId(person),
    }
}

/// Two guards and one vehicle of capacity 2, fuel for four operations,
/// duration 3, one operation of count 2 running from tick 0.
fn running(spec: Spec) -> (Fx, OperationReceipt) {
    let mut fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 2)], 3, vec![]);
    let receipt = fx
        .world
        .execute_operation(req(1, 2, &[fx.acct], &[1, 3], &["veh-1"], 0))
        .unwrap();
    (fx, receipt)
}

fn rich() -> Spec {
    Spec {
        guards: vec![1, 3],
        fuel: 20,
        ..Spec::patrol()
    }
}

/// Everything the interruption must NOT change.
fn assert_original_intact(world: &World, original: &OperationReceipt) {
    let now = &world.operation_receipts()[original.sequence as usize - 1];
    assert_eq!(now.sequence, original.sequence);
    assert_eq!(now.request, original.request);
    assert_eq!(now.template, original.template);
    assert_eq!(now.rules_revision, original.rules_revision);
    assert_eq!(now.ends_at, original.ends_at);
    assert_eq!(now.costs, original.costs);
    assert_eq!(now.ledger_ids, original.ledger_ids);
}

#[test]
fn death_interrupts_active_operation() {
    let (mut fx, original) = running(rich());
    let ledger_len = fx.world.economy().ledger.len();
    assert_eq!(potential(&fx.world, &[fx.acct]), 0);
    fx.world.set_tick(Tick::new(1)).unwrap();
    assert_eq!(cause_at(&fx.world, 0), None);
    apply(&mut fx.world, "d1", 3, LifeChange::Dead);

    assert_eq!(cause_at(&fx.world, 0), Some((Tick::new(1), died(3))));
    assert_original_intact(&fx.world, &original);
    // No refund, no minting: spent fuel stays spent and the ledger is untouched.
    assert_eq!(fx.world.economy().ledger.len(), ledger_len);
    assert_eq!(available(&fx.world, fx.acct), q(10));
    // Other participant and the asset are free at the interruption tick.
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Personnel), Some(1));
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Vehicles), Some(2));
    assert_eq!(potential(&fx.world, &[fx.acct]), 1);
    fx.world.validate().unwrap();

    // The freed survivor and vehicle can be used again immediately.
    let mut again = fx.world.clone();
    again
        .execute_operation(req(2, 1, &[fx.acct], &[1], &["veh-1"], 1))
        .unwrap();
    again.validate().unwrap();

    // Interruption is a recorded fact: it survives time and never resumes.
    fx.world.set_tick(Tick::new(2)).unwrap();
    assert_eq!(cause_at(&fx.world, 0), Some((Tick::new(1), died(3))));
    assert_eq!(potential(&fx.world, &[fx.acct]), 1);

    // First cause wins: a later detention of the other participant is not
    // recorded over the death.
    apply(&mut fx.world, "x1", 1, LifeChange::Detained);
    assert_eq!(cause_at(&fx.world, 0), Some((Tick::new(1), died(3))));
    fx.world.validate().unwrap();

    // Last occupied tick (ends_at - 1) still interrupts.
    let (mut late, _) = running(rich());
    late.world.set_tick(Tick::new(2)).unwrap();
    apply(&mut late.world, "d1", 1, LifeChange::Dead);
    assert_eq!(cause_at(&late.world, 0), Some((Tick::new(2), died(1))));
    late.world.validate().unwrap();

    // A death at or after ends_at does not interrupt a finished operation.
    let (mut after, _) = running(rich());
    after.world.set_tick(Tick::new(3)).unwrap();
    apply(&mut after.world, "d1", 3, LifeChange::Dead);
    assert_eq!(cause_at(&after.world, 0), None);
    after.world.validate().unwrap();
    after.world.set_tick(Tick::new(9)).unwrap();
    apply(&mut after.world, "d2", 1, LifeChange::Dead);
    assert_eq!(cause_at(&after.world, 0), None);

    // A person who is not a participant does not interrupt anything.
    let spec = Spec {
        guards: vec![1, 3, 4],
        ..rich()
    };
    let (mut other, _) = running(spec);
    other.world.set_tick(Tick::new(1)).unwrap();
    apply(&mut other.world, "d1", 4, LifeChange::Dead);
    assert_eq!(cause_at(&other.world, 0), None);
    assert_eq!(
        limit(&other.world, &[other.acct], Bottleneck::Personnel),
        Some(0)
    );
    other.world.validate().unwrap();
}

#[test]
fn detention_interrupts_active_operation() {
    let (mut fx, original) = running(rich());
    let ledger_len = fx.world.economy().ledger.len();
    fx.world.set_tick(Tick::new(1)).unwrap();
    apply(&mut fx.world, "t1", 3, LifeChange::Detained);

    assert_eq!(cause_at(&fx.world, 0), Some((Tick::new(1), detained(3))));
    assert_original_intact(&fx.world, &original);
    assert_eq!(fx.world.economy().ledger.len(), ledger_len);
    assert_eq!(available(&fx.world, fx.acct), q(10));
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Personnel), Some(1));
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Vehicles), Some(2));
    fx.world.validate().unwrap();

    // Release afterwards frees the person but does not resume the operation.
    fx.world.set_tick(Tick::new(2)).unwrap();
    apply(&mut fx.world, "t2", 3, LifeChange::Released);
    assert_eq!(cause_at(&fx.world, 0), Some((Tick::new(1), detained(3))));
    assert_original_intact(&fx.world, &original);
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Personnel), Some(2));
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Vehicles), Some(2));
    assert_eq!(available(&fx.world, fx.acct), q(10));
    fx.world.validate().unwrap();

    // Detention after ends_at does not interrupt.
    let (mut after, _) = running(rich());
    after.world.set_tick(Tick::new(3)).unwrap();
    apply(&mut after.world, "t1", 3, LifeChange::Detained);
    assert_eq!(cause_at(&after.world, 0), None);
    after.world.validate().unwrap();
}

fn transform(world: &mut World, dissolve: bool, source: OrganizationId, tick: u64) {
    let (target, actor, source_actor) = if source == GUARD {
        (OTHER, PersonId(2), PersonId(1))
    } else {
        (GUARD, PersonId(1), PersonId(2))
    };
    let mut request = if dissolve {
        LifecycleRequest::dissolve(source, target, actor, Tick::new(tick))
    } else {
        LifecycleRequest::merge(source, target, actor, Tick::new(tick))
    };
    request.source_authorization.actor = source_actor;
    if dissolve {
        world.dissolve_organization(request).unwrap();
    } else {
        world.merge_organizations(request).unwrap();
    }
}

#[test]
fn lifecycle_transform_interrupts() {
    let transformed = Some((Tick::new(1), OperationInterruption::OrganizationTransformed));
    // Merge of the operating organization into another, dissolve of it, and
    // merge of another organization into it: never refused, always interrupt.
    for (dissolve, source) in [(false, GUARD), (true, GUARD), (false, OTHER)] {
        let (mut fx, original) = running(rich());
        let ledger_len = fx.world.economy().ledger.len();
        fx.world.set_tick(Tick::new(1)).unwrap();
        transform(&mut fx.world, dissolve, source, 1);
        assert_eq!(
            cause_at(&fx.world, 0),
            transformed,
            "dissolve={dissolve} source={source:?}"
        );
        assert_original_intact(&fx.world, &original);
        assert_eq!(fx.world.economy().ledger.len(), ledger_len);
        fx.world.validate().unwrap();
        let text = json(&fx.world);
        let decoded: World = serde_json::from_str(&text).unwrap();
        assert_eq!(decoded, fx.world);
        assert_eq!(json(&decoded), text);
    }

    // After ends_at nothing is active: the transform leaves the receipt alone.
    let (mut after, _) = running(rich());
    after.world.set_tick(Tick::new(3)).unwrap();
    transform(&mut after.world, false, GUARD, 3);
    assert_eq!(cause_at(&after.world, 0), None);
    after.world.validate().unwrap();

    // The interruption is recorded in the same transaction: a first cause wins.
    let (mut fx, _) = running(rich());
    fx.world.set_tick(Tick::new(1)).unwrap();
    apply(&mut fx.world, "d1", 3, LifeChange::Dead);
    transform(&mut fx.world, false, GUARD, 1);
    assert_eq!(cause_at(&fx.world, 0), Some((Tick::new(1), died(3))));
    fx.world.validate().unwrap();
}

#[test]
fn cancel_operation_rules() {
    let (mut fx, original) = running(rich());
    fx.world.set_tick(Tick::new(1)).unwrap();
    let ledger_len = fx.world.economy().ledger.len();

    let failing = |world: &World, sequence: u64, tick: u64, why: &str| {
        let mut candidate = world.clone();
        let before = json(&candidate);
        assert!(
            candidate
                .cancel_operation(sequence, Tick::new(tick))
                .is_err(),
            "must reject cancel: {why}"
        );
        assert_eq!(json(&candidate), before, "byte-equal: {why}");
        assert_eq!(&candidate, world, "equal: {why}");
    };
    failing(&fx.world, 2, 1, "unknown sequence");
    failing(&fx.world, 0, 1, "sequence zero");
    failing(&fx.world, 1, 0, "stale tick");
    failing(&fx.world, 1, 2, "future tick");

    let cancelled = fx.world.cancel_operation(1, Tick::new(1)).unwrap();
    assert_eq!(
        cancelled
            .interrupted
            .as_ref()
            .map(|r| (r.at, r.cause.clone())),
        Some((Tick::new(1), OperationInterruption::Cancelled))
    );
    assert_eq!(cancelled, fx.world.operation_receipts()[0]);
    assert_eq!(
        cause_at(&fx.world, 0),
        Some((Tick::new(1), OperationInterruption::Cancelled))
    );
    assert_original_intact(&fx.world, &original);
    // No refund, ledger untouched, occupancy freed.
    assert_eq!(fx.world.economy().ledger.len(), ledger_len);
    assert_eq!(available(&fx.world, fx.acct), q(10));
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Personnel), Some(2));
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Vehicles), Some(2));
    assert_eq!(potential(&fx.world, &[fx.acct]), 2);
    fx.world.validate().unwrap();

    // Second cancel is an error and not idempotent.
    failing(&fx.world, 1, 1, "already cancelled");
    fx.world.set_tick(Tick::new(2)).unwrap();
    failing(&fx.world, 1, 2, "already cancelled, later tick");

    // Already interrupted by an event: cancel is rejected.
    let (mut hit, _) = running(rich());
    hit.world.set_tick(Tick::new(1)).unwrap();
    apply(&mut hit.world, "d1", 3, LifeChange::Dead);
    failing(&hit.world, 1, 1, "already interrupted by death");

    // Cancel at the start tick frees occupancy with zero further duration.
    let (mut start, _) = running(rich());
    start.world.cancel_operation(1, Tick::ZERO).unwrap();
    assert_eq!(
        cause_at(&start.world, 0),
        Some((Tick::ZERO, OperationInterruption::Cancelled))
    );
    assert_eq!(potential(&start.world, &[start.acct]), 2);
    start.world.validate().unwrap();

    // Cancel after ends_at is rejected; a finished operation is immutable.
    let (mut done, _) = running(rich());
    done.world.set_tick(Tick::new(3)).unwrap();
    failing(&done.world, 1, 3, "after ends_at");
    done.world.set_tick(Tick::new(7)).unwrap();
    failing(&done.world, 1, 7, "long after ends_at");
}

#[test]
fn personal_action_rejected_while_occupied() {
    let spec = Spec {
        bound: vec![1, 3],
        ..rich()
    };
    let mut fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 2)], 3, vec![]);
    fx.world
        .execute_operation(req(1, 1, &[fx.acct], &[3], &["veh-1"], 0))
        .unwrap();
    let busy_start = |world: &World, person: u64| {
        let mut candidate = world.clone();
        let before = json(&candidate);
        let result = candidate.start_action(PersonId(person), 12);
        (result, json(&candidate) == before)
    };

    let (result, unchanged) = busy_start(&fx.world, 3);
    assert_eq!(result.unwrap_err(), WorldError::Busy);
    assert!(unchanged, "byte-equal after Busy");
    // Control: the unoccupied guard can act.
    assert!(busy_start(&fx.world, 1).0.is_ok());
    fx.world.set_tick(Tick::new(2)).unwrap();
    assert_eq!(busy_start(&fx.world, 3).0.unwrap_err(), WorldError::Busy);

    // Allowed again at ends_at.
    let mut ended = fx.world.clone();
    ended.set_tick(Tick::new(3)).unwrap();
    assert!(busy_start(&ended, 3).0.is_ok());

    // Allowed again after the operation is cancelled.
    let mut cancelled = fx.world.clone();
    cancelled.cancel_operation(1, Tick::new(2)).unwrap();
    let outcome = cancelled.start_action(PersonId(3), 12).unwrap();
    assert!(!outcome.completed);
    cancelled.validate().unwrap();

    // Allowed again after an interruption by a merge into the operating
    // organization (the occupied person stays alive and free).
    let mut transformed = fx.world.clone();
    transform(&mut transformed, false, OTHER, 2);
    assert_eq!(
        cause_at(&transformed, 0),
        Some((Tick::new(2), OperationInterruption::OrganizationTransformed))
    );
    assert!(busy_start(&transformed, 3).0.is_ok());
}

#[test]
fn interruption_at_start_tick() {
    let (mut fx, original) = running(rich());
    // Same tick, after execution.
    apply(&mut fx.world, "d1", 3, LifeChange::Dead);
    assert_eq!(cause_at(&fx.world, 0), Some((Tick::ZERO, died(3))));
    assert_original_intact(&fx.world, &original);
    assert_eq!(available(&fx.world, fx.acct), q(10));
    // Zero further occupancy: survivor and vehicle are free at the same tick.
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Personnel), Some(1));
    assert_eq!(limit(&fx.world, &[fx.acct], Bottleneck::Vehicles), Some(2));
    fx.world.validate().unwrap();
    let mut again = fx.world.clone();
    again
        .execute_operation(req(2, 1, &[fx.acct], &[1], &["veh-1"], 0))
        .unwrap();
    again.validate().unwrap();

    let (mut det, _) = running(rich());
    apply(&mut det.world, "t1", 1, LifeChange::Detained);
    assert_eq!(cause_at(&det.world, 0), Some((Tick::ZERO, detained(1))));
    assert_eq!(
        limit(&det.world, &[det.acct], Bottleneck::Vehicles),
        Some(2)
    );
    det.world.validate().unwrap();

    let (mut transformed, _) = running(rich());
    transform(&mut transformed.world, true, GUARD, 0);
    assert_eq!(
        cause_at(&transformed.world, 0),
        Some((Tick::ZERO, OperationInterruption::OrganizationTransformed))
    );
    transformed.world.validate().unwrap();
}

/// Interrupted world: op 1 (person 1) cancelled at tick 2, op 2 (person 3)
/// interrupted by the death of person 3 at tick 1, guard 4 died at tick 1
/// without being a participant.
fn interrupted_world() -> World {
    let spec = Spec {
        guards: vec![1, 3, 4],
        fuel: 30,
        assets: vec![("veh-1", GUARD), ("veh-2", GUARD)],
        ..Spec::patrol()
    };
    let mut fx = configured(&spec, &two_vehicles(), 3, vec![]);
    let a = fx.acct;
    fx.world
        .execute_operation(req(1, 1, &[a], &[1], &["veh-1"], 0))
        .unwrap();
    fx.world
        .execute_operation(req(2, 1, &[a], &[3], &["veh-2"], 0))
        .unwrap();
    fx.world.set_tick(Tick::new(1)).unwrap();
    apply(&mut fx.world, "d3", 3, LifeChange::Dead);
    apply(&mut fx.world, "d4", 4, LifeChange::Dead);
    fx.world.set_tick(Tick::new(2)).unwrap();
    fx.world.cancel_operation(1, Tick::new(2)).unwrap();
    fx.world
}

const RECEIPTS: &str = "operation_receipts";
const INTERRUPTED: &str = "interrupted";

#[test]
fn ingress() {
    let world = interrupted_world();
    world.validate().unwrap();
    assert_eq!(
        cause_at(&world, 0),
        Some((Tick::new(2), OperationInterruption::Cancelled))
    );
    assert_eq!(cause_at(&world, 1), Some((Tick::new(1), died(3))));
    let value = serde_json::to_value(&world).unwrap();
    assert!(value[RECEIPTS][0][INTERRUPTED].is_object());

    // Roundtrip is equal and byte-stable.
    let text = json(&world);
    let decoded: World = serde_json::from_str(&text).unwrap();
    assert_eq!(decoded, world);
    assert_eq!(json(&decoded), text);
    assert_eq!(decoded.operation_receipts(), world.operation_receipts());

    let load = |forged: serde_json::Value| serde_json::from_value::<World>(forged);
    assert!(load(value.clone()).is_ok(), "control loads");
    let reject = |name: &str, mutate: &dyn Fn(&mut serde_json::Value)| {
        let mut forged = value.clone();
        mutate(&mut forged);
        assert!(load(forged).is_err(), "must reject forged ingress: {name}");
    };
    let cause = |c: OperationInterruption| serde_json::to_value(c).unwrap();

    reject("death cause with no matching status event", &|v| {
        v[RECEIPTS][0][INTERRUPTED]["cause"] = cause(died(1));
        v[RECEIPTS][0][INTERRUPTED]["at"] = serde_json::json!(1);
    });
    reject("detention cause but the person died", &|v| {
        v[RECEIPTS][1][INTERRUPTED]["cause"] = cause(detained(3));
    });
    reject("person who died is not a participant", &|v| {
        v[RECEIPTS][1][INTERRUPTED]["cause"] = cause(died(4));
    });
    reject("at does not match the status event tick", &|v| {
        v[RECEIPTS][1][INTERRUPTED]["at"] = serde_json::json!(2);
    });
    reject("at at or after ends_at", &|v| {
        v[RECEIPTS][1][INTERRUPTED]["at"] = serde_json::json!(3);
    });
    reject("cancel at outside the interval", &|v| {
        v[RECEIPTS][0][INTERRUPTED]["at"] = serde_json::json!(3);
    });
    reject("cancel in the future of the world", &|v| {
        v[RECEIPTS][0][INTERRUPTED]["at"] = serde_json::json!(9);
    });
    reject("transform cause without any transform", &|v| {
        v[RECEIPTS][0][INTERRUPTED]["cause"] =
            cause(OperationInterruption::OrganizationTransformed);
    });
    reject("transform cause replacing a real death", &|v| {
        v[RECEIPTS][1][INTERRUPTED]["cause"] =
            cause(OperationInterruption::OrganizationTransformed);
    });
    reject("participant died while active but no interruption", &|v| {
        v[RECEIPTS][1][INTERRUPTED] = serde_json::Value::Null;
    });
    reject("participant died while active, field removed", &|v| {
        v[RECEIPTS][1].as_object_mut().unwrap().remove(INTERRUPTED);
    });

    // A cancel is a trusted command: removing its record leaves a valid
    // (still active) operation.
    let mut uncancelled = value.clone();
    uncancelled[RECEIPTS][0][INTERRUPTED] = serde_json::Value::Null;
    assert!(load(uncancelled).is_ok(), "cancel record is optional");

    // Detention-interrupted world also roundtrips and rejects a missing record.
    let mut det = running(rich()).0;
    det.world.set_tick(Tick::new(1)).unwrap();
    apply(&mut det.world, "t1", 3, LifeChange::Detained);
    let detained_value = serde_json::to_value(&det.world).unwrap();
    assert!(load(detained_value.clone()).is_ok());
    let mut missing = detained_value;
    missing[RECEIPTS][0][INTERRUPTED] = serde_json::Value::Null;
    assert!(load(missing).is_err(), "detained while active, no record");

    // Transform-interrupted world roundtrips and rejects a missing record.
    let mut tr = running(rich()).0;
    tr.world.set_tick(Tick::new(1)).unwrap();
    transform(&mut tr.world, false, GUARD, 1);
    let transformed_value = serde_json::to_value(&tr.world).unwrap();
    let decoded: World = load(transformed_value.clone()).unwrap();
    assert_eq!(decoded, tr.world);
    assert_eq!(json(&decoded), json(&tr.world));
    let mut missing = transformed_value;
    missing[RECEIPTS][0][INTERRUPTED] = serde_json::Value::Null;
    assert!(
        load(missing).is_err(),
        "transformed while active, no record"
    );

    // Legacy receipts (no `interrupted` field) load as not interrupted.
    let plain = running(rich()).0.world;
    let mut legacy = serde_json::to_value(&plain).unwrap();
    legacy[RECEIPTS][0]
        .as_object_mut()
        .unwrap()
        .remove(INTERRUPTED);
    let loaded: World = serde_json::from_value(legacy).unwrap();
    assert_eq!(cause_at(&loaded, 0), None);
    assert_eq!(loaded, plain);
}

fn open_road() -> RouteObservation {
    RouteObservation {
        input_id: "open".into(),
        route_id: "road".into(),
        from: HOME,
        to: AWAY,
        path: vec![HOME, AWAY],
        duration: 2,
        costs: vec![],
        fees: vec![],
        status: RouteAvailability::Open,
        schema_version: 1,
        observed_at: Tick::ZERO,
        expires_at: Tick::new(50),
        source: "host-route-cache".into(),
        proof: "route-proof:open".into(),
    }
}

#[test]
fn travel_rejected_while_occupied() {
    let spec = Spec {
        bound: vec![1, 3],
        located: true,
        ..rich()
    };
    let mut fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 2)], 3, vec![]);
    fx.world.apply_route_observation(open_road()).unwrap();
    fx.world
        .execute_operation(req(1, 1, &[fx.acct], &[3], &["veh-1"], 0))
        .unwrap();
    let travel = |world: &World, person: u64| {
        let mut candidate = world.clone();
        let before = json(&candidate);
        let result = candidate.start_travel(PersonId(person), "road");
        (result, json(&candidate) == before, candidate)
    };

    let (result, unchanged, _) = travel(&fx.world, 3);
    assert_eq!(result.unwrap_err(), WorldError::Busy);
    assert!(unchanged, "byte-equal after Busy");
    // Control: the unoccupied guard can travel.
    assert!(travel(&fx.world, 1).0.is_ok());
    fx.world.set_tick(Tick::new(2)).unwrap();
    assert_eq!(travel(&fx.world, 3).0.unwrap_err(), WorldError::Busy);

    // Allowed again at ends_at.
    let mut ended = fx.world.clone();
    ended.set_tick(Tick::new(3)).unwrap();
    let (result, _, after) = travel(&ended, 3);
    assert!(result.is_ok());
    after.validate().unwrap();

    // Allowed again after the operation is cancelled.
    let mut cancelled = fx.world.clone();
    cancelled.cancel_operation(1, Tick::new(2)).unwrap();
    let (result, _, after) = travel(&cancelled, 3);
    assert!(result.is_ok());
    after.validate().unwrap();
}

fn split_request(
    members: &[u64],
    leader: u64,
    accounts: &[AccountId],
    tick: u64,
) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source: GUARD,
        target: OrganizationId(40),
        name: "Splinter".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 10 },
        target_office_id: None,
        leader: PersonId(leader),
        members: members.iter().map(|m| PersonId(*m)).collect(),
        accounts: accounts.to_vec(),
        offices: vec![],
        authorization: AuthorizationRequest {
            actor: PersonId(1),
            local_scope: true,
            amount: 0,
            tick: Tick::new(tick),
            votes: vec![],
        },
        tick: Tick::new(tick),
    }
}

/// Guards 1, 3 and 4; one operation of count 1 running from tick 0 with the
/// given participant on veh-1.
fn split_fixture(participant: u64) -> Fx {
    let spec = Spec {
        guards: vec![1, 3, 4],
        extra_fuel: 5,
        ..rich()
    };
    let mut fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 2)], 3, vec![]);
    fx.world
        .execute_operation(req(1, 1, &[fx.acct], &[participant], &["veh-1"], 0))
        .unwrap();
    fx
}

#[test]
fn split_interrupts_active_operation() {
    let transformed = Some((Tick::new(1), OperationInterruption::OrganizationTransformed));

    // (a) The split moves the occupied participant.
    let mut fx = split_fixture(3);
    let ledger_len = fx.world.economy().ledger.len();
    fx.world.set_tick(Tick::new(1)).unwrap();
    let original = fx.world.operation_receipts()[0].clone();
    fx.world
        .split_organization(split_request(&[3, 4], 4, &[fx.extra], 1))
        .unwrap();
    assert_eq!(cause_at(&fx.world, 0), transformed);
    assert_original_intact(&fx.world, &original);
    assert_eq!(fx.world.economy().ledger.len(), ledger_len);
    assert_eq!(available(&fx.world, fx.acct), q(15));
    fx.world.validate().unwrap();
    let text = json(&fx.world);
    let decoded: World = serde_json::from_str(&text).unwrap();
    assert_eq!(decoded, fx.world);
    assert_eq!(json(&decoded), text);

    // (b) The split moves nobody occupied, but the operating organization is
    // the split source: it still interrupts.
    let mut fx = split_fixture(1);
    fx.world.set_tick(Tick::new(1)).unwrap();
    fx.world
        .split_organization(split_request(&[3, 4], 4, &[fx.extra], 1))
        .unwrap();
    assert_eq!(cause_at(&fx.world, 0), transformed);
    fx.world.validate().unwrap();
    let text = json(&fx.world);
    assert_eq!(serde_json::from_str::<World>(&text).unwrap(), fx.world);

    // (c) At ends_at nothing is active any more.
    let mut fx = split_fixture(3);
    fx.world.set_tick(Tick::new(3)).unwrap();
    fx.world
        .split_organization(split_request(&[3, 4], 4, &[fx.extra], 3))
        .unwrap();
    assert_eq!(cause_at(&fx.world, 0), None);
    fx.world.validate().unwrap();
}

#[test]
fn travelling_member_cannot_join_or_count_for_an_operation() {
    let spec = Spec {
        bound: vec![1, 3],
        located: true,
        ..rich()
    };
    let mut fx = configured(&spec, &[("veh-1", AssetRole::Vehicle, 2)], 3, vec![]);
    fx.world.apply_route_observation(open_road()).unwrap();
    let before_travel = limit(&fx.world, &[fx.acct], Bottleneck::Personnel);
    fx.world.start_travel(PersonId(3), "road").unwrap();
    // A travelling member is not idle personnel.
    assert_eq!(
        limit(&fx.world, &[fx.acct], Bottleneck::Personnel),
        before_travel.map(|n| n - 1)
    );
    let before = json(&fx.world);
    assert!(
        fx.world
            .execute_operation(req(1, 1, &[fx.acct], &[3], &["veh-1"], 0))
            .is_err()
    );
    assert_eq!(json(&fx.world), before, "byte-equal after rejection");
    // Control: the member who stayed home can operate.
    fx.world
        .execute_operation(req(1, 1, &[fx.acct], &[1], &["veh-1"], 0))
        .unwrap();
    fx.world.validate().unwrap();
}

/// Set every `existing_operation_receipts` witness in the status events to 0.
fn zero_operation_witnesses(value: &mut serde_json::Value) -> usize {
    let mut changed = 0;
    match value {
        serde_json::Value::Object(map) => {
            if let Some(witness) = map.get_mut("existing_operation_receipts")
                && !witness.is_null()
            {
                *witness = serde_json::json!(0);
                changed += 1;
            }
            for child in map.values_mut() {
                changed += zero_operation_witnesses(child);
            }
        }
        serde_json::Value::Array(items) => {
            for child in items {
                changed += zero_operation_witnesses(child);
            }
        }
        _ => {}
    }
    changed
}

#[test]
fn same_tick_death_needs_no_trusted_witness() {
    let (mut fx, _) = running(rich());
    apply(&mut fx.world, "d1", 3, LifeChange::Dead);
    let mut forged = serde_json::to_value(&fx.world).unwrap();
    assert!(zero_operation_witnesses(&mut forged) > 0);
    forged["operation_receipts"][0]
        .as_object_mut()
        .unwrap()
        .remove("interrupted");
    // A participant must be alive to be selected, so a same-tick death always
    // follows the receipt: the missing interruption is a forgery.
    assert!(serde_json::from_value::<World>(forged).is_err());
}
