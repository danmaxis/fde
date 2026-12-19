use std::collections::BTreeMap;

use fde_core::{
    economy::{
        AccountId, AccountOwner, CapacityPoolId, Economy, EconomyError, LedgerMovement,
        ProductionPlan, RecipeId, StockLocation,
    },
    institutions::{GovernancePolicy, Institutions, LifecycleMode, Organization},
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual},
    resources::{Catalogue, ProductionAuthority, ResourceDefinition},
    world::{
        LifecycleRequest, ProductionAvailability as Av, ProductionBottleneck, ProductionCommand,
        ProductionEvidence, ProductionInput, ProductionOutcome, ProductionReceipt, World,
        WorldError,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde_json::{Value, json};

const A: AccountId = AccountId(1);
const B: AccountId = AccountId(2);
const GRAIN: ResourceId = ResourceId(1);
const FLOUR: ResourceId = ResourceId(2);
const ADVICE: ResourceId = ResourceId(3);
const ARTISAN: PersonId = PersonId(9);
const DEAD: PersonId = PersonId(10);
const FDE: ProductionAuthority = ProductionAuthority::Fde;

fn q(n: i64) -> Quantity {
    Quantity::from_scaled(n).unwrap()
}
fn owner(id: u64) -> AccountOwner {
    AccountOwner::Organization(OrganizationId(id))
}

/// `baseline` pre-loads the Economy with a recipe, a native-to-World
/// production entry and a capacity pool, as a pre-schema-9 save would.
/// `saturated` seeds B with a full-scale output balance for overflow coverage.
fn fixture_with(baseline: bool, saturated: bool) -> World {
    let mut catalogue = Catalogue::new(1);
    for id in [GRAIN, FLOUR] {
        let mut resource =
            ResourceDefinition::stock(id, format!("goods-{}", id.0), "stock", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    catalogue
        .insert(ResourceDefinition::service(
            ADVICE, "advice", "service", "unit",
        ))
        .unwrap();
    let mut economy = Economy::new(catalogue);
    for (org, at) in [(1, 1), (2, 2)] {
        economy
            .create_account(owner(org), Some(StockLocation(at)))
            .unwrap();
    }
    let artisan = economy
        .create_account(AccountOwner::Person(ARTISAN), None)
        .unwrap();
    let dead = economy
        .create_account(AccountOwner::Person(DEAD), None)
        .unwrap();
    economy.initialize(A, GRAIN, q(20_000), "seed").unwrap();
    economy
        .initialize(artisan, GRAIN, q(5_000), "seed")
        .unwrap();
    economy.initialize(dead, GRAIN, q(5_000), "seed").unwrap();
    if saturated {
        economy.initialize(B, GRAIN, q(1_000), "seed").unwrap();
        economy
            .initialize(B, FLOUR, Quantity::from_scaled(i64::MAX).unwrap(), "seed")
            .unwrap();
    }
    if baseline {
        let recipe = economy
            .register_recipe("mill", FLOUR, q(3000), q(3000), vec![(GRAIN, q(1000))], FDE)
            .unwrap();
        economy
            .produce(&plan(A, recipe, 1000, 1000), Tick::ZERO)
            .unwrap();
        economy
            .register_capacity_pool(CapacityPoolId(7), q(3), "load")
            .unwrap();
    }
    let mut dead_person = Individual::new(DEAD, "dead");
    dead_person.die(Tick::ZERO).expect("valid death record");
    let people = BTreeMap::from([
        (ARTISAN, Individual::new(ARTISAN, "artisan")),
        (DEAD, dead_person),
    ]);
    let organizations = [1, 2].map(|id| {
        Organization::new(
            OrganizationId(id),
            "organization",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap()
    });
    World::new(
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
    .unwrap()
}
fn fixture(baseline: bool) -> World {
    fixture_with(baseline, false)
}

/// Same baseline, but part of A's grain is already reserved, so only the
/// available bucket can pay for inputs.
fn fixture_with_reserved_grain(reserved: i64) -> World {
    let mut catalogue = Catalogue::new(1);
    for id in [GRAIN, FLOUR] {
        let mut resource =
            ResourceDefinition::stock(id, format!("goods-{}", id.0), "stock", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    economy
        .create_account(owner(1), Some(StockLocation(1)))
        .unwrap();
    economy
        .create_account(owner(2), Some(StockLocation(2)))
        .unwrap();
    economy.initialize(A, GRAIN, q(20_000), "seed").unwrap();
    economy
        .reserve(A, GRAIN, q(reserved), "held", Tick::ZERO)
        .unwrap();
    World::new(
        Tick::ZERO,
        BTreeMap::new(),
        economy,
        Institutions::new([1, 2].map(|id| {
            Organization::new(
                OrganizationId(id),
                "organization",
                GovernancePolicy::Decentralized { local_limit: 1 },
            )
            .unwrap()
        }))
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap()
}

/// World whose only recipe is imported (pre-schema-9 baseline) with the exact
/// declared input rows, so duplicate and zero-capacity rows can be exercised
/// without relying on `register_recipe`, which always imports `q>0` rows.
fn imported_recipe_world(inputs: Vec<(ResourceId, Quantity)>, grain: i64) -> World {
    let mut catalogue = Catalogue::new(1);
    for id in [GRAIN, FLOUR] {
        let mut resource =
            ResourceDefinition::stock(id, format!("goods-{}", id.0), "stock", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    economy
        .create_account(owner(1), Some(StockLocation(1)))
        .unwrap();
    economy
        .create_account(owner(2), Some(StockLocation(2)))
        .unwrap();
    economy.initialize(A, GRAIN, q(grain), "seed").unwrap();
    economy
        .register_recipe("mill", FLOUR, q(3000), q(3000), inputs, FDE)
        .unwrap();
    World::new(
        Tick::ZERO,
        BTreeMap::new(),
        economy,
        Institutions::new([1, 2].map(|id| {
            Organization::new(
                OrganizationId(id),
                "organization",
                GovernancePolicy::Decentralized { local_limit: 1 },
            )
            .unwrap()
        }))
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap()
}

const SOURCE_ORG: OrganizationId = OrganizationId(10);
const SUCCESSOR_ORG: OrganizationId = OrganizationId(20);
const SOURCE_MEMBER: PersonId = PersonId(31);
const SUCCESSOR_MEMBER: PersonId = PersonId(32);

/// A source-owned stocked account plus two dynamic organizations, so a real
/// `World::merge_organizations` remaps the owner of `A`.
fn mergeable_fixture() -> World {
    let mut catalogue = Catalogue::new(1);
    for id in [GRAIN, FLOUR] {
        let mut resource =
            ResourceDefinition::stock(id, format!("goods-{}", id.0), "stock", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    economy
        .create_account(AccountOwner::Organization(SOURCE_ORG), None)
        .unwrap();
    economy
        .create_account(AccountOwner::Organization(SUCCESSOR_ORG), None)
        .unwrap();
    economy.initialize(A, GRAIN, q(20_000), "seed").unwrap();
    let policy = GovernancePolicy::Decentralized { local_limit: 10 };
    let mut source = Organization::new(SOURCE_ORG, "source", policy.clone()).unwrap();
    let mut successor = Organization::new(SUCCESSOR_ORG, "successor", policy).unwrap();
    for organization in [&mut source, &mut successor] {
        organization.set_lifecycle_mode(LifecycleMode::Dynamic);
        organization.capacities = vec![("operating".into(), 1)];
    }
    source.add_member(SOURCE_MEMBER, Tick::ZERO).unwrap();
    successor.add_member(SUCCESSOR_MEMBER, Tick::ZERO).unwrap();
    let mut people = BTreeMap::from([
        (
            SOURCE_MEMBER,
            Individual::new(SOURCE_MEMBER, "source member"),
        ),
        (
            SUCCESSOR_MEMBER,
            Individual::new(SUCCESSOR_MEMBER, "successor member"),
        ),
    ]);
    people.get_mut(&SOURCE_MEMBER).unwrap().relations.membership = Some(SOURCE_ORG);
    people
        .get_mut(&SUCCESSOR_MEMBER)
        .unwrap()
        .relations
        .membership = Some(SUCCESSOR_ORG);
    World::new(
        Tick::ZERO,
        people,
        economy,
        Institutions::new([source, successor]).unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![],
        },
        DecisionConfig::default(),
    )
    .unwrap()
}

/// Imported baseline recipe with explicit legacy flags, so requirement
/// enablement can be exercised without a new registration. Both the Economy
/// recipe and its frozen bootstrap copy must agree.
fn with_imported_flags(world: &World, access_required: bool, maintained: bool) -> World {
    let mut s = snapshot(world);
    let mutate = |recipe: &mut Value| {
        recipe["access_required"] = json!(access_required);
        recipe["maintained"] = json!(maintained);
    };
    mutate(&mut s["economy"]["recipes"]["1"]);
    mutate(&mut s["production_journal"]["bootstrap"]["recipes"]["1"]);
    serde_json::from_value(s).expect("imported flags stay a valid World")
}

fn pin(id: &str, at: u64, command: ProductionCommand) -> ProductionInput {
    ProductionInput {
        input_id: id.into(),
        observed_at: Tick::new(at),
        source: "host".into(),
        proof: format!("proof-{id}"),
        command,
    }
}
fn recipe_cmd(
    source: &str,
    output: ResourceId,
    authority: ProductionAuthority,
) -> ProductionCommand {
    ProductionCommand::RegisterRecipe {
        source: source.into(),
        output,
        output_capacity: q(3000),
        labor_capacity: q(3000),
        inputs: vec![(GRAIN, q(1000))],
        authority,
    }
}
fn mill(w: &mut World, id: &str, source: &str) -> RecipeId {
    match w
        .apply_production(pin(id, 0, recipe_cmd(source, FLOUR, FDE)))
        .unwrap()
        .outcome
    {
        ProductionOutcome::Registered(recipe) => recipe,
        other => panic!("{other:?}"),
    }
}
fn plan(account: AccountId, recipe: RecipeId, quantity: i64, labor: i64) -> ProductionPlan {
    ProductionPlan {
        account,
        recipe,
        quantity: q(quantity),
        labor: q(labor),
        access_granted: true,
        maintenance_current: true,
    }
}
fn granted() -> ProductionEvidence {
    ProductionEvidence {
        access: Av::Granted,
        maintenance: Av::Granted,
        expires_at: Tick::new(100),
    }
}
fn produce_ev(
    id: &str,
    at: u64,
    by: AccountOwner,
    plan: ProductionPlan,
    evidence: ProductionEvidence,
) -> ProductionInput {
    pin(id, at, ProductionCommand::Produce { by, plan, evidence })
}
fn produce(id: &str, at: u64, by: AccountOwner, plan: ProductionPlan) -> ProductionInput {
    produce_ev(id, at, by, plan, granted())
}
/// Account A, quantity 1000, plan booleans derived from `access`/`maintenance`.
fn gated(id: &str, recipe: RecipeId, access: Av, maintenance: Av) -> ProductionInput {
    let mut p = plan(A, recipe, 1000, 1000);
    p.access_granted = matches!(access, Av::Granted);
    p.maintenance_current = matches!(maintenance, Av::Granted);
    let evidence = ProductionEvidence {
        access,
        maintenance,
        expires_at: Tick::new(100),
    };
    produce_ev(id, 0, owner(1), p, evidence)
}
fn state(i: usize) -> Av {
    [
        Av::Unknown,
        Av::Unsupported,
        Av::TemporarilyUnavailable,
        Av::Denied,
    ][i]
}
fn blocked(r: &ProductionReceipt) -> &[ProductionBottleneck] {
    match &r.outcome {
        ProductionOutcome::Blocked(b) => b,
        other => panic!("expected Blocked, got {other:?}"),
    }
}
fn tail(w: &World) -> u64 {
    w.economy().ledger.iter().map(|e| e.id.0).max().unwrap_or(0)
}
fn account_of(w: &World, owner: AccountOwner) -> AccountId {
    *w.economy()
        .accounts
        .iter()
        .find(|(_, account)| account.owner == owner)
        .map(|(id, _)| id)
        .expect("owned account")
}
fn snapshot(w: &World) -> Value {
    serde_json::to_value(w).unwrap()
}
fn roundtrip(w: &World) {
    assert_eq!(serde_json::from_value::<World>(snapshot(w)).unwrap(), *w);
}

fn artisan_death(id: &str, at: u64) -> fde_core::world::StatusObservation {
    fde_core::world::StatusObservation {
        input_id: id.into(),
        subject: ARTISAN,
        observed_at: Tick::new(at),
        change: fde_core::world::LifeChange::Dead,
        source: "host".into(),
        proof: "confirmed".into(),
    }
}

#[test]
fn production_before_same_tick_death_survives_with_retry_and_atomic_refusal() {
    let mut control = fixture(false);
    assert_eq!(control.apply_status(artisan_death("dead", 0)), Ok(true));
    roundtrip(&control);
    // Registration declares a recipe, not a person-owned action: no owner or
    // signer exists on that command, so death must not gate registration.
    mill(&mut control, "register-after-death", "mill");
    roundtrip(&control);

    let mut w = fixture(false);
    let recipe = mill(&mut w, "register", "mill");
    let by = AccountOwner::Person(ARTISAN);
    let account = account_of(&w, by);
    let input = produce("batch", 0, by, plan(account, recipe, 1000, 1000));
    let receipt = w.apply_production(input.clone()).unwrap();
    assert_eq!(receipt.outcome, ProductionOutcome::Completed);
    assert_eq!(w.apply_status(artisan_death("dead", 0)), Ok(true));
    roundtrip(&w);
    let frozen = w.clone();
    assert_eq!(w.apply_production(input.clone()), Ok(receipt.clone()));
    assert_eq!(w, frozen);
    assert_eq!(
        w.apply_production(produce("new", 0, by, plan(account, recipe, 1000, 1000))),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(w, frozen, "a new post-death batch is atomic");
    w.set_tick(Tick::new(2)).unwrap();
    let frozen = w.clone();
    assert_eq!(w.apply_production(input), Ok(receipt));
    assert_eq!(w, frozen);
    roundtrip(&w);
}

#[test]
fn production_spliced_after_same_tick_death_rejects_despite_canonical_economy_and_marker() {
    let mut base = fixture(false);
    let recipe = mill(&mut base, "register", "mill");
    let by = AccountOwner::Person(ARTISAN);
    let account = account_of(&base, by);
    let input = produce("batch", 0, by, plan(account, recipe, 1000, 1000));
    let mut alive = base.clone();
    let receipt = alive.apply_production(input.clone()).unwrap();
    assert_eq!(receipt.outcome, ProductionOutcome::Completed);
    roundtrip(&alive);

    let mut dead = base;
    assert_eq!(dead.apply_status(artisan_death("dead", 0)), Ok(true));
    let frozen = dead.clone();
    assert_eq!(
        dead.apply_production(input),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(dead, frozen, "funded death-first production is refused");
    roundtrip(&dead);

    let mut forged = snapshot(&dead);
    forged["economy"] = snapshot(&alive)["economy"].clone();
    let mut spliced = receipt;
    spliced.phase_history_index = forged["institutions"]["history"].as_array().unwrap().len();
    let status_phase = forged["status"]["events"][0]["phase_history_index"]
        .as_u64()
        .unwrap();
    assert!(spliced.phase_history_index as u64 > status_phase);
    forged["production_journal"]["receipts"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::to_value(&spliced).unwrap());
    let marker = format!(
        "world_production_phase:{}",
        serde_json::to_string(&spliced).unwrap()
    );
    forged["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .push(json!(marker));
    assert_eq!(
        forged["institutions"]["history"][spliced.phase_history_index],
        json!(marker)
    );
    serde_json::from_value::<Economy>(forged["economy"].clone())
        .expect("real canonical ledger and recipes");
    // The identical receipt, ledger, allocator and marker slot load if the
    // subject is alive: rejection cannot be blamed on a missing marker or id.
    let mut live_counterfactual = forged.clone();
    live_counterfactual["people"] = snapshot(&alive)["people"].clone();
    live_counterfactual["status"] = snapshot(&alive)["status"].clone();
    live_counterfactual["institutions"]["history"][status_phase as usize] =
        json!("counterfactual: no death");
    let live: World =
        serde_json::from_value(live_counterfactual).expect("live counterfactual loads");
    roundtrip(&live);
    reject(
        &snapshot(&dead),
        forged,
        "real receipt ordered after same-tick death",
    );
}

#[test]
fn production_same_tick_legacy_unmarked_death_is_not_a_liveness_witness() {
    let mut w = fixture(false);
    let recipe = mill(&mut w, "register", "mill");
    let mut person = Individual::new(ARTISAN, "artisan");
    person.die(Tick::ZERO).unwrap();
    let mut control = snapshot(&w);
    control["people"][ARTISAN.0.to_string()] = serde_json::to_value(&person).unwrap();
    let imported: World =
        serde_json::from_value(control).expect("unmarked legacy death alone loads");
    roundtrip(&imported);
    let by = AccountOwner::Person(ARTISAN);
    let account = account_of(&w, by);
    w.apply_production(produce("batch", 0, by, plan(account, recipe, 1000, 1000)))
        .unwrap();
    let mut legacy = snapshot(&w);
    legacy["people"][ARTISAN.0.to_string()] = serde_json::to_value(person).unwrap();
    // A legacy imported life state has no status event or phase proof.
    assert_eq!(legacy["status"], snapshot(&w)["status"]);
    reject(
        &snapshot(&w),
        legacy,
        "unmarked same-tick death fails closed",
    );
}

#[test]
fn production_cannot_borrow_later_tick_death_witness() {
    let mut initial = snapshot(&fixture(false));
    initial["people"][DEAD.0.to_string()] =
        serde_json::to_value(Individual::new(DEAD, "neighbour")).unwrap();
    let mut w: World = serde_json::from_value(initial).unwrap();
    let recipe = mill(&mut w, "register", "mill");
    let by = AccountOwner::Person(ARTISAN);
    let account = account_of(&w, by);
    w.apply_production(produce("batch", 0, by, plan(account, recipe, 1000, 1000)))
        .unwrap();
    assert_eq!(w.apply_status(artisan_death("dead-earlier", 0)), Ok(true));
    w.set_tick(Tick::new(1)).unwrap();
    let mut later = artisan_death("dead-later", 1);
    later.subject = DEAD;
    assert_eq!(w.apply_status(later), Ok(true));
    roundtrip(&w);
    let original = snapshot(&w);
    // Both deaths are real. The earlier death cannot borrow the later tick's
    // genuine marker (even though both positions follow the batch).
    let mut forged = original.clone();
    let earlier_phase = original["status"]["events"][0]["phase_history_index"]
        .as_u64()
        .unwrap();
    let later_phase = original["status"]["events"][1]["phase_history_index"]
        .as_u64()
        .unwrap();
    assert!(earlier_phase < later_phase);
    forged["status"]["events"][0]["phase_history_index"] = json!(later_phase);
    reject(
        &original,
        forged,
        "later-tick witness cannot prove earlier death order",
    );
}
fn reject(original: &Value, forged: Value, name: &str) {
    assert_ne!(original, &forged, "{name}: unchanged forgery");
    assert!(serde_json::from_value::<World>(forged).is_err(), "{name}");
}
/// Edit one receipt and re-seal its history marker, keeping whatever prefix the
/// implementation chose, so only the semantic forgery can cause rejection.
fn forge(w: &World, index: usize, edit: impl FnOnce(&mut ProductionReceipt)) -> Value {
    let mut s = snapshot(w);
    let mut r: ProductionReceipt =
        serde_json::from_value(s["production_journal"]["receipts"][index].clone()).unwrap();
    edit(&mut r);
    s["production_journal"]["receipts"][index] = serde_json::to_value(&r).unwrap();
    let at = r.phase_history_index;
    let marker = s["institutions"]["history"][at]
        .as_str()
        .unwrap()
        .to_owned();
    let prefix = &marker[..marker.find('{').unwrap()];
    let body = serde_json::to_string(&r).unwrap();
    s["institutions"]["history"][at] = json!(format!("{prefix}{body}"));
    s
}

#[test]
fn completed_rounds_inputs_up_and_matches_the_ledger_window() {
    let mut w = fixture(false);
    let recipe = mill(&mut w, "register", "mill");
    let (len, ledger_tail) = (w.economy().ledger.len(), tail(&w));
    let r = w
        .apply_production(produce("p1", 0, owner(1), plan(A, recipe, 1000, 1000)))
        .unwrap();
    assert_eq!(r.outcome, ProductionOutcome::Completed);
    assert_eq!((r.ledger_before, r.owner), (ledger_tail, Some(owner(1))));
    let added = &w.economy().ledger[len..];
    assert_eq!(added.len(), 2, "one consume per input plus one production");
    let consume = &added[0];
    assert_eq!(
        (consume.resource, consume.quantity, consume.from, consume.to),
        (GRAIN, q(334), Some(A), None)
    );
    assert_eq!(
        (
            consume.movement,
            consume.operation.as_str(),
            consume.cause.as_str()
        ),
        (LedgerMovement::Sink, "consume", "consumption")
    );
    let source = &added[1];
    assert_eq!(
        (source.resource, source.quantity, source.from, source.to),
        (FLOUR, q(1000), None, Some(A))
    );
    assert_eq!(
        (
            source.movement,
            source.operation.as_str(),
            source.cause.as_str()
        ),
        (LedgerMovement::Source, "production", "mill")
    );
    assert_eq!(r.ledger_ids, added.iter().map(|e| e.id).collect::<Vec<_>>());
    let grain = &w.economy().accounts[&A].balances[&GRAIN];
    assert_eq!(grain.available, q(20_000 - 334));
    assert_eq!(
        (grain.reserved, grain.in_transit, grain.inaccessible),
        (Quantity::ZERO, Quantity::ZERO, Quantity::ZERO)
    );
    assert_eq!(w.economy().accounts[&A].balances[&FLOUR].available, q(1000));
    assert_eq!(w.production_usage(recipe, Tick::ZERO), (q(1000), q(1000)));
    // The smallest positive output still costs a positive input.
    let len = w.economy().ledger.len();
    w.apply_production(produce("tiny", 0, owner(1), plan(A, recipe, 1, 1)))
        .unwrap();
    assert_eq!(w.economy().ledger[len].quantity, q(1));
    roundtrip(&w);
}

#[test]
fn registration_is_receipted_retry_safe_and_rejects_collisions() {
    let mut w = fixture(false);
    let input = pin("reg", 0, recipe_cmd("mill", FLOUR, FDE));
    let r = w.apply_production(input.clone()).unwrap();
    assert_eq!(r.outcome, ProductionOutcome::Registered(RecipeId(1)));
    assert_eq!(r.recipe_snapshot, w.economy().recipes[&RecipeId(1)]);
    assert_eq!((r.owner, r.ledger_ids.len()), (None, 0));
    assert_eq!(w.production_receipts(), std::slice::from_ref(&r));
    w.set_tick(Tick::new(4)).unwrap();
    let before = w.clone();
    assert_eq!(w.apply_production(input.clone()), Ok(r));
    assert_eq!(w, before);
    let mut other_proof = input.clone();
    other_proof.proof = "other".into();
    for edit in [other_proof, pin("reg", 0, recipe_cmd("other", FLOUR, FDE))] {
        assert_eq!(w.apply_production(edit), Err(WorldError::ConflictingInput));
        assert_eq!(w, before);
    }
    let bad = [
        ("same source/output, FDE", recipe_cmd("mill", FLOUR, FDE)),
        (
            "same source/output, native",
            recipe_cmd("mill", FLOUR, ProductionAuthority::Game),
        ),
        ("shipment_ prefix", recipe_cmd("shipment_x", FLOUR, FDE)),
        (
            "remote_contract_ prefix",
            recipe_cmd("remote_contract_x", FLOUR, FDE),
        ),
        ("operation: prefix", recipe_cmd("operation:x", FLOUR, FDE)),
        ("service output", recipe_cmd("svc", ADVICE, FDE)),
        ("oversized source", recipe_cmd(&"s".repeat(257), FLOUR, FDE)),
        ("empty source", recipe_cmd("", FLOUR, FDE)),
    ];
    for (name, command) in bad {
        assert!(
            w.apply_production(pin("new", 4, command)).is_err(),
            "{name}"
        );
        assert_eq!(w, before, "{name}");
    }
    let mut no_proof = pin("new", 4, recipe_cmd("mill-b", FLOUR, FDE));
    no_proof.proof.clear();
    assert_eq!(
        w.apply_production(no_proof),
        Err(WorldError::InvalidObservation)
    );
    assert_eq!(w, before);
    assert_eq!(
        w.apply_production(pin("new", 3, recipe_cmd("mill-b", FLOUR, FDE))),
        Err(WorldError::InvalidObservation),
        "stale observation"
    );
    assert_eq!(w, before);
    // A different source for the same output is not a collision.
    let second = w.apply_production(pin("new", 4, recipe_cmd("mill-b", FLOUR, FDE)));
    assert_eq!(
        second.unwrap().outcome,
        ProductionOutcome::Registered(RecipeId(2))
    );
    roundtrip(&w);
}

#[test]
fn blocked_attempts_keep_typed_evidence_and_old_retries_stay_immutable() {
    let mut w = fixture(false);
    let recipe = mill(&mut w, "reg", "mill");
    let economy = w.economy().clone();
    let mut first = None;
    for i in 0..4 {
        let r = w
            .apply_production(gated(&format!("access-{i}"), recipe, state(i), Av::Granted))
            .unwrap();
        assert_eq!(blocked(&r), [ProductionBottleneck::Access(state(i))], "{i}");
        assert!(r.ledger_ids.is_empty());
        assert_eq!(w.economy(), &economy, "blocked attempts change no stock");
        first.get_or_insert((gated("access-0", recipe, state(0), Av::Granted), r));
    }
    let r = w
        .apply_production(gated("maint", recipe, Av::Granted, Av::Unknown))
        .unwrap();
    assert_eq!(
        blocked(&r),
        [ProductionBottleneck::Maintenance(Av::Unknown)]
    );
    let both = w
        .apply_production(gated("both", recipe, Av::Denied, Av::Unsupported))
        .unwrap();
    assert!(blocked(&both).contains(&ProductionBottleneck::Access(Av::Denied)));
    assert!(blocked(&both).contains(&ProductionBottleneck::Maintenance(Av::Unsupported)));
    // Known zero stock is a shortage with a concrete number, not "unknown".
    let short = w
        .apply_production(produce("short", 0, owner(2), plan(B, recipe, 1000, 1000)))
        .unwrap();
    assert_eq!(
        blocked(&short),
        [ProductionBottleneck::InputShortage {
            resource: GRAIN,
            needed: q(334),
            available: Quantity::ZERO,
        }]
    );
    assert_eq!(w.production_receipts().len(), 1 + 4 + 1 + 1 + 1);
    assert_eq!(w.economy(), &economy);
    // Reserved stock exists but is not spendable input, and the shortage
    // reports only the available part, never the reserved bucket.
    let mut held = fixture_with_reserved_grain(19_800);
    let recipe = mill(&mut held, "reg", "mill");
    let economy = held.economy().clone();
    let r = held
        .apply_production(produce("held", 0, owner(1), plan(A, recipe, 1000, 1000)))
        .unwrap();
    let held_total = Quantity::from_scaled(200).unwrap();
    assert_eq!(
        blocked(&r),
        [ProductionBottleneck::InputShortage {
            resource: GRAIN,
            needed: q(334),
            available: held_total,
        }]
    );
    assert_eq!(held.economy(), &economy, "the blocked call keeps the hold");
    // Plan booleans must agree with the evidence states exactly.
    let before = w.clone();
    let mut denied_but_true = gated("incoherent-a", recipe, Av::Denied, Av::Granted);
    if let ProductionCommand::Produce { plan, .. } = &mut denied_but_true.command {
        plan.access_granted = true;
    }
    let mut granted_but_false = gated("incoherent-b", recipe, Av::Granted, Av::Granted);
    if let ProductionCommand::Produce { plan, .. } = &mut granted_but_false.command {
        plan.maintenance_current = false;
    }
    for input in [denied_but_true, granted_but_false] {
        assert_eq!(
            w.apply_production(input),
            Err(WorldError::InvalidObservation)
        );
        assert_eq!(w, before);
    }
    let (old_input, old_receipt) = first.unwrap();
    w.apply_production(produce("later", 0, owner(1), plan(A, recipe, 1000, 1000)))
        .unwrap();
    let after = w.clone();
    assert_eq!(w.apply_production(old_input.clone()), Ok(old_receipt));
    assert_eq!(w, after, "retry of a blocked attempt is immutable");
    let mut changed = old_input;
    changed.proof = "other".into();
    assert_eq!(
        w.apply_production(changed),
        Err(WorldError::ConflictingInput)
    );
    assert_eq!(w, after);
    roundtrip(&w);
}

#[test]
fn invalid_inputs_are_atomic_do_not_consume_ids_and_native_never_produces() {
    let mut w = fixture(false);
    let recipe = mill(&mut w, "reg", "mill");
    let native = match w
        .apply_production(pin(
            "native",
            0,
            recipe_cmd("native mill", FLOUR, ProductionAuthority::Game),
        ))
        .unwrap()
        .outcome
    {
        ProductionOutcome::Registered(id) => id,
        other => panic!("{other:?}"),
    };
    w.set_tick(Tick::new(2)).unwrap();
    let before = w.clone();
    let ok = plan(A, recipe, 1000, 1000);
    let edit = |f: fn(&mut ProductionPlan)| {
        let mut p = ok.clone();
        f(&mut p);
        p
    };
    let max = Quantity::from_scaled(i64::MAX).unwrap();
    let mut expired = granted();
    expired.expires_at = Tick::new(1);
    let cases = vec![
        (
            "zero",
            produce(
                "bad",
                2,
                owner(1),
                edit(|p| (p.quantity, p.labor) = (Quantity::ZERO, Quantity::ZERO)),
            ),
        ),
        (
            "absurd quantity",
            produce(
                "bad",
                2,
                owner(1),
                edit(|p| {
                    let x = Quantity::from_scaled(i64::MAX).unwrap();
                    (p.quantity, p.labor) = (x, x);
                }),
            ),
        ),
        (
            "over output cap",
            produce("bad", 2, owner(1), plan(A, recipe, 4000, 4000)),
        ),
        (
            "labor below output",
            produce("bad", 2, owner(1), plan(A, recipe, 1000, 999)),
        ),
        (
            "labor over cap",
            produce("bad", 2, owner(1), plan(A, recipe, 1000, 3001)),
        ),
        (
            "unknown recipe",
            produce("bad", 2, owner(1), plan(A, RecipeId(99), 1000, 1000)),
        ),
        (
            "unknown account",
            produce("bad", 2, owner(1), plan(AccountId(99), recipe, 1000, 1000)),
        ),
        ("cross owner", produce("bad", 2, owner(2), ok.clone())),
        ("stale observed_at", produce("bad", 1, owner(1), ok.clone())),
        (
            "stale evidence",
            produce_ev("bad", 2, owner(1), ok.clone(), expired),
        ),
    ];
    assert!(max > q(3000));
    for (name, input) in cases {
        assert!(w.apply_production(input).is_err(), "{name}");
        assert_eq!(w, before, "{name}");
    }
    assert_eq!(
        w.apply_production(produce("bad", 2, owner(1), plan(A, native, 1000, 1000))),
        Err(WorldError::Economy(EconomyError::NativeAuthority))
    );
    assert_eq!(w, before, "native output is observed, never minted, by FDE");
    // None of the failures consumed the input id.
    let done = w.apply_production(produce("bad", 2, owner(1), ok)).unwrap();
    assert_eq!(done.outcome, ProductionOutcome::Completed);
    roundtrip(&w);
    // An overflow after the input debit rolls back the whole World.
    let mut full = fixture_with(false, true);
    let recipe = mill(&mut full, "reg", "mill");
    full.set_tick(Tick::new(1)).unwrap();
    let before = full.clone();
    let input = produce("overflow", 1, owner(2), plan(B, recipe, 1000, 1000));
    assert_eq!(
        full.apply_production(input),
        Err(WorldError::Economy(EconomyError::Overflow))
    );
    assert_eq!(
        full, before,
        "consumed input and output source both roll back"
    );
}

#[test]
fn output_and_labor_are_cumulative_per_recipe_and_tick() {
    let mut w = fixture(false);
    let recipe = mill(&mut w, "reg", "mill");
    w.apply_production(produce("a", 0, owner(1), plan(A, recipe, 2000, 2000)))
        .unwrap();
    let economy = w.economy().clone();
    let r = w
        .apply_production(produce("b", 0, owner(1), plan(A, recipe, 2000, 2000)))
        .unwrap();
    let remaining = q(1000);
    assert!(blocked(&r).contains(&ProductionBottleneck::OutputExhausted { remaining }));
    assert!(blocked(&r).contains(&ProductionBottleneck::LaborExhausted { remaining }));
    assert_eq!(
        (r.output_used_before, r.labor_used_before),
        (q(2000), q(2000))
    );
    assert_eq!(w.economy(), &economy);
    assert_eq!(w.production_usage(recipe, Tick::ZERO), (q(2000), q(2000)));
    w.set_tick(Tick::new(1)).unwrap();
    let next = w
        .apply_production(produce("c", 1, owner(1), plan(A, recipe, 2000, 2000)))
        .unwrap();
    assert_eq!(next.outcome, ProductionOutcome::Completed);
    assert_eq!(w.production_usage(recipe, Tick::new(1)), (q(2000), q(2000)));
    assert_eq!(w.production_usage(recipe, Tick::ZERO), (q(2000), q(2000)));
    // Characterization: Economy::produce alone tracks no cumulative use, which
    // is why the World journal owns the per-(recipe, tick) buckets.
    let mut bare = w.economy().clone();
    let full = plan(A, recipe, 3000, 3000);
    bare.produce(&full, Tick::new(1)).unwrap();
    bare.produce(&full, Tick::new(1)).unwrap();
    roundtrip(&w);
}

#[test]
fn aggregate_labor_claims_are_not_shared_crew_exclusivity() {
    // Characterization only. `labor` is a host-declared aggregate capacity
    // number per recipe and tick. Core holds no worker identities, so two
    // independent recipes may each claim the full host aggregate in one tick.
    // This is NOT a guarantee that one crew cannot be booked twice, and it is
    // not named-worker occupancy: it is a declared abstraction (doc 05 §2/§4).
    let mut w = fixture(false);
    let first = mill(&mut w, "reg-a", "mill-a");
    let second = mill(&mut w, "reg-b", "mill-b");
    for (id, recipe) in [("a", first), ("b", second)] {
        let r = w
            .apply_production(produce(id, 0, owner(1), plan(A, recipe, 3000, 3000)))
            .unwrap();
        assert_eq!(r.outcome, ProductionOutcome::Completed, "{id}");
    }
    for recipe in [first, second] {
        assert_eq!(w.production_usage(recipe, Tick::ZERO), (q(3000), q(3000)));
    }
    // Phase markers are ordered: moving the second registration before the
    // first while keeping both markers re-sealed is rejected.
    let ordered = snapshot(&w);
    let (a, b) = (
        w.production_receipts()[0].phase_history_index,
        w.production_receipts()[1].phase_history_index,
    );
    let mut swapped = ordered.clone();
    swapped["institutions"]["history"]
        .as_array_mut()
        .unwrap()
        .swap(a, b);
    for (index, at) in [(0, b), (1, a)] {
        let mut r = w.production_receipts()[index].clone();
        r.phase_history_index = at;
        swapped["production_journal"]["receipts"][index] = serde_json::to_value(&r).unwrap();
        let marker = serde_json::to_string(&r).unwrap();
        swapped["institutions"]["history"][at] = json!(format!("world_production_phase:{marker}"));
    }
    reject(&ordered, swapped, "reordered phase markers");
    // Person-owned production is allowed while the person is alive; the exact
    // owner at the receipt must be that person, and a dead person cannot start.
    let artisan = account_of(&w, AccountOwner::Person(ARTISAN));
    let dead = account_of(&w, AccountOwner::Person(DEAD));
    w.set_tick(Tick::new(1)).unwrap();
    let by = AccountOwner::Person(ARTISAN);
    let done = w
        .apply_production(produce("artisan", 1, by, plan(artisan, first, 1000, 1000)))
        .unwrap();
    assert_eq!(
        (done.outcome, done.owner),
        (ProductionOutcome::Completed, Some(by))
    );
    let before = w.clone();
    assert_eq!(
        w.apply_production(produce(
            "dead",
            1,
            AccountOwner::Person(DEAD),
            plan(dead, first, 1000, 1000)
        )),
        Err(WorldError::InvalidReference)
    );
    assert_eq!(w, before);
    roundtrip(&w);
}

#[test]
fn forged_receipts_fail_closed_even_with_coherent_markers() {
    let mut w = fixture(false);
    let recipe = mill(&mut w, "reg", "mill");
    for id in ["p1", "p2"] {
        w.apply_production(produce(id, 0, owner(1), plan(A, recipe, 1000, 1000)))
            .unwrap();
    }
    w.apply_production(gated("unknown", recipe, Av::Unknown, Av::Granted))
        .unwrap();
    w.apply_production(produce("short", 0, owner(2), plan(B, recipe, 1000, 1000)))
        .unwrap();
    roundtrip(&w);
    let original = snapshot(&w);
    // Receipts: 0 registration, 1-2 completed, 3 blocked(access), 4 blocked(shortage).
    let control = forge(&w, 2, |_| {});
    assert_eq!(
        serde_json::from_value::<World>(control).unwrap(),
        w,
        "re-sealing alone is valid"
    );
    let shortage = ProductionBottleneck::InputShortage {
        resource: GRAIN,
        needed: q(334),
        available: q(100),
    };
    let cases: Vec<(&str, Value)> = vec![
        (
            "lower output usage",
            forge(&w, 2, |r| r.output_used_before = Quantity::ZERO),
        ),
        (
            "lower labor usage",
            forge(&w, 2, |r| r.labor_used_before = Quantity::ZERO),
        ),
        (
            "reversed ledger ids",
            forge(&w, 1, |r| r.ledger_ids.reverse()),
        ),
        ("dropped ledger ids", forge(&w, 1, |r| r.ledger_ids.clear())),
        (
            "edited snapshot",
            forge(&w, 1, |r| r.recipe_snapshot.output_capacity = q(6000)),
        ),
        (
            "forged shortage",
            forge(&w, 4, |r| {
                r.outcome = ProductionOutcome::Blocked(vec![shortage])
            }),
        ),
        (
            "completed rewritten as blocked",
            forge(&w, 1, |r| {
                r.outcome =
                    ProductionOutcome::Blocked(vec![ProductionBottleneck::Access(Av::Unknown)]);
                r.ledger_ids.clear();
            }),
        ),
        (
            "blocked rewritten as completed",
            forge(&w, 3, |r| r.outcome = ProductionOutcome::Completed),
        ),
        ("deleted receipts", {
            let mut s = original.clone();
            s["production_journal"]["receipts"] = json!([]);
            s
        }),
        ("null journal", {
            let mut s = original.clone();
            s["production_journal"] = Value::Null;
            s
        }),
        ("missing journal", {
            let mut s = original.clone();
            s.as_object_mut().unwrap().remove("production_journal");
            s
        }),
        // Removing a receipt *and* its marker leaves a real post-bootstrap
        // production Source row unclaimed. The last completed receipt is the
        // one removed so a later cumulative-usage check cannot mask it.
        ("unclaimed output source", {
            let mut s = original.clone();
            let at = w.production_receipts()[2].phase_history_index;
            s["institutions"]["history"]
                .as_array_mut()
                .unwrap()
                .remove(at);
            s["production_journal"]["receipts"]
                .as_array_mut()
                .unwrap()
                .remove(2);
            s
        }),
        // An orphan marker is rejected even when it is the only one and even
        // with every receipt already gone.
        ("orphan marker with receipts", {
            let mut s = original.clone();
            s["institutions"]["history"]
                .as_array_mut()
                .unwrap()
                .push(json!("world_production_phase:{}"));
            s
        }),
        ("orphan marker alone", {
            let mut s = snapshot(&fixture(false));
            s["institutions"]["history"]
                .as_array_mut()
                .unwrap()
                .push(json!("world_production_phase:{}"));
            s
        }),
        ("reordered receipts", {
            let mut s = original.clone();
            s["production_journal"]["receipts"]
                .as_array_mut()
                .unwrap()
                .swap(1, 2);
            s
        }),
        ("usage carried across ticks", {
            let mut s = snapshot(&w);
            s["production_journal"]["receipts"][1]["tick"] = json!(1);
            s
        }),
    ];
    for (name, forged) in cases {
        reject(&original, forged, name);
    }
}

#[test]
fn schema_eight_migrates_to_nine_and_journal_presence_is_enforced() {
    assert_eq!(
        World::SCHEMA_VERSION,
        12,
        "the social slice is the current schema; production stays mandatory from 9"
    );
    let w = fixture(true);
    let original = snapshot(&w);
    let mut legacy = original.clone();
    legacy["schema_version"] = json!(8);
    legacy.as_object_mut().unwrap().remove("production_journal");
    legacy.as_object_mut().unwrap().remove("offer_journal");
    let mut upgraded: World = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(upgraded, w);
    assert_eq!(
        snapshot(&upgraded)["schema_version"],
        json!(World::SCHEMA_VERSION)
    );
    assert!(upgraded.production_receipts().is_empty());
    roundtrip(&upgraded);
    // The pre-existing recipe and its production ledger entry are baseline.
    let baseline = RecipeId(1);
    assert!(
        upgraded
            .apply_production(pin("dup", 0, recipe_cmd("mill", FLOUR, FDE)))
            .is_err()
    );
    let done = upgraded
        .apply_production(produce("new", 0, owner(1), plan(A, baseline, 1000, 1000)))
        .unwrap();
    assert_eq!(done.outcome, ProductionOutcome::Completed);
    roundtrip(&upgraded);
    // Capacity's schema-8 guards are unchanged by the migration.
    let mut no_capacity = legacy.clone();
    no_capacity
        .as_object_mut()
        .unwrap()
        .remove("capacity_journal");
    reject(&legacy, no_capacity, "schema 8 without capacity journal");
    let mut null_capacity = legacy.clone();
    null_capacity["capacity_journal"] = Value::Null;
    reject(
        &legacy,
        null_capacity,
        "schema 8 with null capacity journal",
    );
    // An explicit schema-9 save is the production-era format: the production
    // journal is required there and only the later offer journal may be absent.
    let mut schema_nine = original.clone();
    schema_nine["schema_version"] = json!(9);
    schema_nine.as_object_mut().unwrap().remove("offer_journal");
    assert_eq!(
        serde_json::from_value::<World>(schema_nine.clone()).unwrap(),
        w,
        "schema 9 still loads without the later offer journal"
    );
    let mut absent_nine = schema_nine.clone();
    absent_nine
        .as_object_mut()
        .unwrap()
        .remove("production_journal");
    reject(
        &schema_nine,
        absent_nine,
        "schema 9 missing production journal",
    );
    let mut null_nine = schema_nine.clone();
    null_nine["production_journal"] = Value::Null;
    reject(&schema_nine, null_nine, "schema 9 null production journal");
    // The current schema requires an explicit non-null production journal too.
    let mut absent = original.clone();
    absent.as_object_mut().unwrap().remove("production_journal");
    reject(&original, absent, "schema 10 missing production journal");
    let mut null = original.clone();
    null["production_journal"] = Value::Null;
    reject(&original, null, "schema 10 null production journal");
    // A supplied journal in an older schema still receives full validation
    // (the capacity precedent): coherent receipts stay valid, but deleting the
    // receipts while their phase markers remain is rejected.
    let present = snapshot(&upgraded);
    let mut older = present.clone();
    older["schema_version"] = json!(8);
    assert_eq!(
        serde_json::from_value::<World>(older.clone()).unwrap(),
        upgraded
    );
    older["production_journal"]["receipts"] = json!([]);
    reject(&present, older, "schema 8 notices without receipts");
    // ...but an explicit empty journal in the older schema still validates. A
    // legacy import bootstraps the offer journal at the ledger tail current at
    // import, so the economic state and phase history must match exactly and
    // the only difference from the constructed fixture is that watermark.
    let mut empty8 = snapshot(&w);
    empty8["schema_version"] = json!(8);
    empty8.as_object_mut().unwrap().remove("offer_journal");
    let reimported: World = serde_json::from_value(empty8).unwrap();
    assert_eq!(reimported.economy(), w.economy());
    assert_eq!(reimported.institutions(), w.institutions());
    assert!(reimported.offer_receipts().is_empty());
    assert!(reimported.production_receipts().is_empty());
    let tail = w
        .economy()
        .ledger
        .iter()
        .map(|entry| entry.id.0)
        .max()
        .unwrap_or(0);
    let mut expected = snapshot(&reimported);
    expected["offer_journal"]["bootstrap"]["ledger_boundary"] = json!(tail);
    assert_eq!(expected, snapshot(&w), "only the offer watermark differs");
    roundtrip(&reimported);
    // The imported bootstrap recipe is frozen: an edited baseline copy is
    // rejected, and so is an unreceipted extra Economy recipe.
    let clean = snapshot(&w);
    let mut edited_baseline = clean.clone();
    edited_baseline["production_journal"]["bootstrap"]["recipes"]["1"]["source"] = json!("quarry");
    reject(&clean, edited_baseline, "edited bootstrap recipe");
    let mut extra_recipe = clean.clone();
    let mut recipe: serde_json::Value =
        extra_recipe["production_journal"]["bootstrap"]["recipes"]["1"].clone();
    recipe["id"] = json!(2);
    recipe["source"] = json!("quarry");
    extra_recipe["economy"]["recipes"]["2"] = recipe;
    extra_recipe["economy"]["next_recipe"] = json!(3);
    assert!(
        serde_json::from_value::<fde_core::economy::Economy>(extra_recipe["economy"].clone())
            .is_ok(),
        "the injected recipe is a valid Economy definition"
    );
    reject(&clean, extra_recipe, "unreceipted extra recipe");
    // A bootstrap recipe shadowing another store's cause namespace is rejected
    // at World ingress although Economy alone accepts it.
    let mut reserved = clean.clone();
    reserved["production_journal"]["bootstrap"]["recipes"]["1"]["source"] =
        json!("shipment_harvest");
    reserved["economy"]["recipes"]["1"]["source"] = json!("shipment_harvest");
    assert!(
        serde_json::from_value::<fde_core::economy::Economy>(reserved["economy"].clone()).is_ok(),
        "Economy knows nothing of World cause namespaces"
    );
    reject(
        &clean,
        reserved,
        "bootstrap recipe in a reserved cause namespace",
    );
}

/// A paid-action consume row is byte-identical in shape to a production input
/// row here: same tick, resource, quantity, account, cause `consumption` and
/// operation `consume`. The genuine production rows must still be disjoint from
/// it, and a receipt whose window is re-based to borrow it is rejected.
///
/// Note on strength: the exact contiguous window plus per-row matching is what
/// rejects this forgery today. Production additionally keeps an explicit
/// cross-store disjointness set (paid actions, travel, operations, funding,
/// budgets, case costs, logistics, contracts) as defence in depth, so a future
/// window relaxation cannot silently start borrowing another store's rows.
#[test]
fn production_ledger_rows_stay_disjoint_from_paid_action_consumption() {
    use fde_core::people::{
        ActionCapability, ActionCost, ActionKind, ActionTemplate, Need, NeedRelief, NeedValue,
    };
    use fde_core::world::{ActionBinding, ActorBinding};

    const WORKER: PersonId = PersonId(1);
    const COOP: OrganizationId = OrganizationId(1);
    let mut catalogue = Catalogue::new(1);
    for id in [GRAIN, FLOUR] {
        let mut resource =
            ResourceDefinition::stock(id, format!("goods-{}", id.0), "stock", "unit");
        resource.transferable = true;
        catalogue.insert(resource).unwrap();
    }
    let mut economy = Economy::new(catalogue);
    let wallet = economy
        .create_account(AccountOwner::Person(WORKER), None)
        .unwrap();
    let shop = economy
        .create_account(AccountOwner::Organization(COOP), None)
        .unwrap();
    economy.initialize(wallet, GRAIN, q(5_000), "seed").unwrap();
    economy.initialize(shop, GRAIN, q(5_000), "seed").unwrap();
    let mut worker = Individual::new(WORKER, "worker");
    worker
        .needs
        .insert(Need::Satiety, NeedValue::new(40).unwrap());
    let eat = ActionTemplate {
        action_id: 5,
        kind: ActionKind::Eat,
        relief: NeedRelief::one(Need::Satiety, 20),
        // Exactly the grain a 1000-unit batch of the mill recipe consumes.
        costs: vec![ActionCost {
            resource: GRAIN,
            amount: q(334),
        }],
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
    };
    let mut w = World::new(
        Tick::ZERO,
        BTreeMap::from([(WORKER, worker)]),
        economy,
        Institutions::new([Organization::new(
            COOP,
            "cooperative",
            GovernancePolicy::Decentralized { local_limit: 1 },
        )
        .unwrap()])
        .unwrap(),
        Justice::new(LegalProfile::default()).unwrap(),
        ActionTemplateConfig {
            version: 1,
            templates: vec![eat],
        },
        DecisionConfig::default(),
    )
    .unwrap();
    w.bind_actor(ActorBinding {
        person: WORKER,
        account: wallet,
        capabilities: vec![ActionCapability::Supplier],
        skills: BTreeMap::new(),
        location: None,
    })
    .unwrap();
    w.bind_action(ActionBinding {
        actor: WORKER,
        action_id: 5,
        cost_destinations: vec![None],
        provisions: vec![],
        payout_accounts: vec![],
    })
    .unwrap();
    // A real paid action consumes 334 grain at tick 0 from the same wallet.
    w.start_action(WORKER, 5).unwrap();
    let action = w.receipts()[0].ledger_ids[0];
    let recipe = mill(&mut w, "reg", "mill");
    let by = AccountOwner::Person(WORKER);
    let real = w
        .apply_production(produce("ok", 0, by, plan(wallet, recipe, 1000, 1000)))
        .unwrap();
    assert_eq!(real.outcome, ProductionOutcome::Completed);
    assert!(!real.ledger_ids.contains(&action));
    let original = snapshot(&w);
    // Borrow the paid-action row as production's consume row. The forged window
    // is shape- and tick-identical to the genuine one...
    let forged = forge(&w, 1, |r| {
        r.ledger_ids = vec![action, *r.ledger_ids.last().unwrap()];
        r.ledger_before = action.0 - 1;
    });
    let borrowed = &forged["economy"]["ledger"];
    let row = |id: u64| {
        borrowed
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["id"] == json!(id))
            .cloned()
            .unwrap()
    };
    for field in [
        "tick",
        "resource",
        "quantity",
        "from",
        "to",
        "cause",
        "operation",
    ] {
        assert_eq!(
            row(action.0)[field],
            row(real.ledger_ids[0].0)[field],
            "the two consume rows agree on {field}"
        );
    }
    reject(
        &original,
        forged,
        "production rejected a receipt re-based onto a paid-action row",
    );
    roundtrip(&w);
}

/// Reviewer case 1: duplicate `recipe.inputs` rows must aggregate their
/// per-row rounded requirements per resource before the availability check.
/// The consume ledger keeps one row per recipe row, in original order, because
/// Economy rounds each row independently — so aggregation is a check, never a
/// rewrite of the recipe or of the debit rows.
#[test]
fn duplicate_recipe_input_rows_aggregate_per_resource() {
    // Row-level ceil is 334 each; the combined need is 668.
    let inputs = vec![(GRAIN, q(1000)), (GRAIN, q(1000))];
    assert_ne!(q(334), q(668));
    let mut w = imported_recipe_world(inputs.clone(), 667);
    let recipe = RecipeId(1);
    let economy = w.economy().clone();
    // 667 grain covers each row alone but not their 668 total.
    let r = w
        .apply_production(produce(
            "dup-short",
            0,
            owner(1),
            plan(A, recipe, 1000, 1000),
        ))
        .unwrap();
    assert_eq!(
        blocked(&r),
        [ProductionBottleneck::InputShortage {
            resource: GRAIN,
            needed: q(668),
            available: q(667),
        }]
    );
    assert!(r.ledger_ids.is_empty(), "blocked leaves no ledger effects");
    assert_eq!(w.economy(), &economy, "blocked leaves stock untouched");
    // Funded duplicates succeed and keep two consume rows in recipe order.
    let mut w = imported_recipe_world(inputs, 668);
    let len = w.economy().ledger.len();
    let r = w
        .apply_production(produce("dup-ok", 0, owner(1), plan(A, recipe, 1000, 1000)))
        .unwrap();
    assert_eq!(r.outcome, ProductionOutcome::Completed);
    let added = &w.economy().ledger[len..];
    assert_eq!(
        added
            .iter()
            .map(|e| (e.resource, e.quantity))
            .collect::<Vec<_>>(),
        [(GRAIN, q(334)), (GRAIN, q(334)), (FLOUR, q(1000))]
    );
    assert_eq!(
        w.economy().accounts[&A].balances[&GRAIN].available,
        Quantity::ZERO
    );
    assert_eq!(r.ledger_ids.len(), 3);
    roundtrip(&w);
    // Same duplicate recipe imported into the journal bootstrap replays too.
    let restored: World = serde_json::from_value(snapshot(&w)).unwrap();
    assert_eq!(restored, w);
    let mut replayed = w.clone();
    replayed.set_tick(Tick::new(1)).unwrap();
    let again = replayed
        .apply_production(produce("dup-next", 1, owner(1), plan(A, recipe, 300, 300)))
        .unwrap();
    assert_eq!(
        again.outcome,
        ProductionOutcome::Blocked(vec![ProductionBottleneck::InputShortage {
            resource: GRAIN,
            needed: q(200),
            available: Quantity::ZERO,
        }]),
        "aggregation also applies on the next tick"
    );
}

/// Reviewer case 2: an imported recipe that disables a requirement must not
/// report the corresponding evidence state as a bottleneck, while new
/// registrations keep the existing `true` defaults. The evidence/plan boolean
/// coherence rule is unchanged and the recipe flags are never rewritten.
#[test]
fn disabled_imported_requirements_ignore_their_evidence() {
    let mut w = fixture(false);
    let bridge = mill(&mut w, "reg", "mill");
    // A new registration always declares both requirements.
    assert!(w.economy().recipes[&bridge].access_required);
    assert!(w.economy().recipes[&bridge].maintained);
    let w = with_imported_flags(&fixture(true), false, false);
    let recipe = RecipeId(1);
    assert!(!w.economy().recipes[&recipe].access_required);
    assert!(!w.economy().recipes[&recipe].maintained);
    assert_eq!(
        w.production_receipts().len(),
        0,
        "the imported baseline recipe is untouched"
    );
    let mut w = w;
    // Non-granted evidence on both disabled requirements is not a bottleneck.
    for (name, access, maintenance) in [
        ("both", Av::Denied, Av::Unknown),
        ("unsupported", Av::Unsupported, Av::TemporarilyUnavailable),
    ] {
        let mut p = plan(A, recipe, 1000, 1000);
        p.access_granted = false;
        p.maintenance_current = false;
        let evidence = ProductionEvidence {
            access,
            maintenance,
            expires_at: Tick::new(100),
        };
        let r = w
            .apply_production(produce_ev(name, 0, owner(1), p, evidence))
            .unwrap();
        assert_eq!(r.outcome, ProductionOutcome::Completed, "{name}");
    }
    roundtrip(&w);
    // Historical replay/JSON of those receipts accepts the disabled flags.
    let restored: World = serde_json::from_value(snapshot(&w)).unwrap();
    assert_eq!(restored, w);
    // One enabled requirement still blocks with exactly that bottleneck while
    // the disabled one stays silent.
    let mut w = with_imported_flags(&fixture(true), true, false);
    let r = w
        .apply_production(gated("enabled-only", recipe, Av::Unknown, Av::Denied))
        .unwrap();
    assert_eq!(blocked(&r), [ProductionBottleneck::Access(Av::Unknown)]);
    assert_eq!(r.ledger_ids.len(), 0);
    roundtrip(&w);
    // Plan booleans must still match the typed evidence exactly.
    let before = w.clone();
    let mut incoherent = gated("incoherent", recipe, Av::Granted, Av::Denied);
    if let ProductionCommand::Produce { plan, .. } = &mut incoherent.command {
        plan.maintenance_current = true;
    }
    assert_eq!(
        w.apply_production(incoherent),
        Err(WorldError::InvalidObservation)
    );
    assert_eq!(w, before);
}

/// Reviewer case 3: `owner_at_sequence` picks the *latest* event at or before
/// the receipt's sequence, so it cannot hand a pre-remap owner a post-remap
/// receipt (reviewer's exact direction — verified unreachable below). The
/// reachable defect is the inverse: a receipt may declare a *future* ownership
/// sequence and thereby be signed by an owner installed only after the
/// receipt's tick. This exercises a real `World::merge_organizations` remap.
#[test]
fn ownership_replay_rejects_future_owner_on_earlier_receipt() {
    let mut w = mergeable_fixture();
    let source_account = account_of(&w, AccountOwner::Organization(SOURCE_ORG));
    let source_owner = AccountOwner::Organization(SOURCE_ORG);
    let successor_owner = AccountOwner::Organization(SUCCESSOR_ORG);
    let recipe = match w
        .apply_production(pin("reg", 0, recipe_cmd("mill", FLOUR, FDE)))
        .unwrap()
        .outcome
    {
        ProductionOutcome::Registered(recipe) => recipe,
        other => panic!("{other:?}"),
    };
    // Production by the source before the remap is legitimate.
    let before = w
        .apply_production(produce(
            "pre",
            0,
            source_owner,
            plan(source_account, recipe, 300, 300),
        ))
        .unwrap();
    assert_eq!(before.outcome, ProductionOutcome::Completed);
    assert_eq!(before.owner, Some(source_owner));
    // Real World merge remaps the account owner and bumps the ownership
    // sequence at tick 1; the source and successor share the same account.
    let mut request =
        LifecycleRequest::merge(SOURCE_ORG, SUCCESSOR_ORG, SUCCESSOR_MEMBER, Tick::ZERO);
    request.source_authorization.actor = SOURCE_MEMBER;
    w.merge_organizations(request).unwrap();
    w.set_tick(Tick::new(1)).unwrap();
    assert_eq!(
        w.economy().account(source_account).unwrap().owner,
        successor_owner
    );
    let history = w.economy().ownership_history(source_account).unwrap();
    let merge_sequence = history.last().unwrap().sequence;
    assert!(w.production_receipts()[0].ownership_sequence < merge_sequence);
    // Post-remap production by the new owner is legitimate and roundtrips.
    let after = w
        .apply_production(produce(
            "post",
            1,
            successor_owner,
            plan(source_account, recipe, 300, 300),
        ))
        .unwrap();
    assert_eq!(after.outcome, ProductionOutcome::Completed);
    assert_eq!(after.owner, Some(successor_owner));
    roundtrip(&w);
    let original = snapshot(&w);
    // Reviewer's exact direction: keep the post-remap sequence, claim the
    // pre-remap owner. `owner_at_sequence` resolves the current owner, so this
    // is already rejected — no new rule is needed for it.
    let forged = forge(&w, 2, |r| {
        r.owner = Some(source_owner);
        r.input.command = ProductionCommand::Produce {
            by: source_owner,
            plan: plan(source_account, recipe, 300, 300),
            evidence: granted(),
        };
    });
    reject(
        &original,
        forged,
        "post-remap receipt keeping the pre-remap owner",
    );
    // Reachable defect: the *tick-0* receipt claims the post-remap sequence so
    // its owner/by become the successor, whose ownership only begins at tick 1.
    // Only the ownership-window check can reject this; sequence monotonicity
    // still permits the duplicate (equal) sequence on the neighbour.
    let forged = forge(&w, 1, |r| {
        r.ownership_sequence = merge_sequence;
        r.owner = Some(successor_owner);
        r.input.command = ProductionCommand::Produce {
            by: successor_owner,
            plan: plan(source_account, recipe, 300, 300),
            evidence: granted(),
        };
    });
    reject(
        &original,
        forged,
        "pre-remap receipt signed by an owner from a later ownership epoch",
    );
    // The unmodified, valid history still roundtrips.
    roundtrip(&w);
}

/// Reviewer case 4: every new structured production type must reject unknown
/// keys. These three injections each flip one unknown key while re-sealing the
/// receipt's phase marker, so only the strict shape check can reject them.
#[test]
fn structured_production_types_reject_unknown_keys() {
    let mut w = fixture(false);
    let recipe = mill(&mut w, "reg", "mill");
    w.apply_production(produce("p1", 0, owner(1), plan(A, recipe, 1000, 1000)))
        .unwrap();
    roundtrip(&w);
    let original = snapshot(&w);
    // Direct serde checks: nested variants, not just the outer struct.
    let evidence = json!({
        "access": "granted",
        "maintenance": "granted",
        "expires_at": 100,
        "injected": true,
    });
    assert!(
        serde_json::from_value::<ProductionEvidence>(evidence).is_err(),
        "ProductionEvidence accepts an unknown key"
    );
    let command = json!({
        "kind": "produce",
        "by": {"organization": 1},
        "plan": serde_json::to_value(plan(A, recipe, 1000, 1000)).unwrap(),
        "evidence": serde_json::to_value(granted()).unwrap(),
        "injected": true,
    });
    assert!(
        serde_json::from_value::<ProductionCommand>(command).is_err(),
        "ProductionCommand accepts an unknown key"
    );
    // The bottleneck's *inner* variant struct is the reachable injection point:
    // without strictness serde silently drops an unknown key inside
    // `input_shortage` while the outer enum tag still matches.
    let bottleneck = json!({
        "input_shortage": {"resource": 1, "needed": 334, "available": 0, "injected": true},
    });
    assert!(
        serde_json::from_value::<ProductionBottleneck>(bottleneck).is_err(),
        "ProductionBottleneck accepts an unknown key in a variant struct"
    );
    let outcome = json!({"blocked": [{"access": "denied"}], "injected": true});
    assert!(
        serde_json::from_value::<ProductionOutcome>(outcome).is_err(),
        "ProductionOutcome accepts an unknown sibling key"
    );
    let receipt: ProductionReceipt =
        serde_json::from_value(serde_json::to_value(&w.production_receipts()[1]).unwrap()).unwrap();
    let mut injected = serde_json::to_value(&receipt).unwrap();
    injected["injected"] = json!(true);
    assert!(
        serde_json::from_value::<ProductionReceipt>(injected).is_err(),
        "ProductionReceipt accepts an unknown key"
    );
    // World ingress: unknown key in a receipt with an unchanged marker.
    let mut s = original.clone();
    s["production_journal"]["receipts"][1]["injected"] = json!(true);
    reject(&original, s, "receipt accepts an unknown key");
    // ...in the evidence nested inside the receipt command.
    let mut s = original.clone();
    s["production_journal"]["receipts"][1]["input"]["command"]["evidence"]["injected"] =
        json!(true);
    reject(&original, s, "receipt evidence accepts an unknown key");
    // ...and in the command itself.
    let mut s = original.clone();
    s["production_journal"]["receipts"][1]["input"]["command"]["injected"] = json!(true);
    reject(&original, s, "receipt command accepts an unknown key");
}

/// Reviewer exploration: a zero-capacity row imported from a legacy recipe.
/// Economy accepts `inputs: [(r, 0)]` and still writes a zero-quantity consume
/// row for it, so an imported zero row must not be rejected and the World
/// consume ledger must mirror Economy row-for-row. Neither side is banned and
/// no recipe is rewritten.
#[test]
fn imported_zero_input_rows_match_economy_legality() {
    let mut w = imported_recipe_world(vec![(GRAIN, q(1000)), (FLOUR, Quantity::ZERO)], 20_000);
    let recipe = RecipeId(1);
    // Economy itself declares the imported zero row legal and writes it.
    let mut bare = w.economy().clone();
    bare.produce(&plan(A, recipe, 1000, 1000), Tick::ZERO)
        .unwrap();
    let economy_rows: Vec<_> = bare
        .ledger
        .iter()
        .filter(|e| e.operation == "consume")
        .map(|e| (e.resource, e.quantity))
        .collect();
    assert_eq!(
        economy_rows,
        [(GRAIN, q(334)), (FLOUR, Quantity::ZERO)],
        "Economy keeps a zero row for a zero-capacity input"
    );
    let len = w.economy().ledger.len();
    let r = w
        .apply_production(produce("zero", 0, owner(1), plan(A, recipe, 1000, 1000)))
        .unwrap();
    assert_eq!(r.outcome, ProductionOutcome::Completed);
    let added = &w.economy().ledger[len..];
    assert_eq!(
        added
            .iter()
            .filter(|e| e.operation == "consume")
            .map(|e| (e.resource, e.quantity))
            .collect::<Vec<_>>(),
        economy_rows,
        "World consume rows match Economy for the imported zero row"
    );
    roundtrip(&w);
    // The runtime registration path keeps Economy's existing `q > 0` rule.
    assert!(
        w.apply_production(pin(
            "zero-reg",
            0,
            ProductionCommand::RegisterRecipe {
                source: "zero-input".into(),
                output: FLOUR,
                output_capacity: q(3000),
                labor_capacity: q(3000),
                inputs: vec![(GRAIN, Quantity::ZERO)],
                authority: FDE,
            },
        ))
        .is_err()
    );
}

/// Reviewer followup 1: `Economy` allocates recipe ids from its own private
/// `next_recipe` counter, which a genuine imported save may legally hold far
/// above `max(id)+1` (ids 2..=4 were allocated and their recipes removed).
/// Replay must bind registration identity to that allocator, not to the highest
/// surviving id: otherwise a valid import cannot register at all. The forged
/// controls below plant a matching Economy recipe so only the allocator rule
/// can reject them.
#[test]
fn imported_recipe_allocator_gap_registers_repeatedly_and_replays() {
    let base = fixture(true);
    assert_eq!(
        base.economy().recipes.keys().copied().collect::<Vec<_>>(),
        [RecipeId(1)]
    );
    let mut raw = snapshot(&base);
    raw["economy"]["next_recipe"] = json!(5);
    let mut w: World = serde_json::from_value(raw).expect("a legal imported allocator gap");
    // Economy alone allocates 5 for the next registration.
    let mut bare = w.economy().clone();
    assert_eq!(
        bare.register_recipe(
            "probe",
            FLOUR,
            q(3000),
            q(3000),
            vec![(GRAIN, q(1000))],
            FDE
        )
        .unwrap(),
        RecipeId(5),
        "Economy's allocator is authoritative, not max+1"
    );
    // Repeated registrations follow the allocator exactly and replay after each.
    let mut ids = Vec::new();
    for (i, source) in ["gap-a", "gap-b", "gap-c"].into_iter().enumerate() {
        let r = w
            .apply_production(pin(&format!("reg-{i}"), 0, recipe_cmd(source, FLOUR, FDE)))
            .expect("a genuine imported gap still registers");
        let ProductionOutcome::Registered(id) = r.outcome else {
            panic!("expected Registered")
        };
        assert_eq!(r.recipe_snapshot.id, id);
        assert_eq!(r.recipe_snapshot, w.economy().recipes[&id]);
        ids.push(id);
        roundtrip(&w);
    }
    assert_eq!(ids, [RecipeId(5), RecipeId(6), RecipeId(7)]);
    w.validate().expect("whole-journal replay accepts the gap");
    // The allocator-derived recipes really produce.
    let done = w
        .apply_production(produce("gap-use", 0, owner(1), plan(A, ids[0], 1000, 1000)))
        .unwrap();
    assert_eq!(done.outcome, ProductionOutcome::Completed);
    roundtrip(&w);
    let original = snapshot(&w);
    // Control: re-sealing alone is still valid.
    assert_eq!(
        serde_json::from_value::<World>(forge(&w, 0, |_| {})).unwrap(),
        w
    );
    // Forgery A: the old max+1 identity (2). A matching Economy recipe is
    // planted and Economy itself still validates, so only the allocator rule
    // and recipe coverage can reject it.
    let mut old_heuristic = forge(&w, 0, |r| {
        r.outcome = ProductionOutcome::Registered(RecipeId(2));
        r.recipe_snapshot.id = RecipeId(2);
    });
    let mut planted = old_heuristic["economy"]["recipes"]["5"].clone();
    planted["id"] = json!(2);
    old_heuristic["economy"]
        .as_object_mut()
        .unwrap()
        .get_mut("recipes")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("5");
    old_heuristic["economy"]["recipes"]["2"] = planted;
    assert!(
        serde_json::from_value::<Economy>(old_heuristic["economy"].clone()).is_ok(),
        "the forged economy is self-consistent"
    );
    reject(
        &original,
        old_heuristic,
        "registration at max+1 instead of the allocator",
    );
    // Forgery B: skip ahead of the allocator inside one journal. Renumber only
    // the first registration to 9 while the allocator can only yield 7 there
    // (next_recipe 10 minus three registrations), and keep Economy valid by
    // planting recipe 9 and raising next_recipe to 10.
    let mut skipped = forge(&w, 0, |r| {
        r.outcome = ProductionOutcome::Registered(RecipeId(9));
        r.recipe_snapshot.id = RecipeId(9);
    });
    let mut planted = skipped["economy"]["recipes"]["5"].clone();
    planted["id"] = json!(9);
    skipped["economy"]["recipes"]["9"] = planted;
    skipped["economy"]["next_recipe"] = json!(10);
    assert!(
        serde_json::from_value::<Economy>(skipped["economy"].clone()).is_ok(),
        "the forged economy is self-consistent"
    );
    reject(&original, skipped, "registration ahead of the allocator");
    // Forgery C: claim an already registered id twice. The duplicate recipe
    // cannot exist twice, and the allocator never repeats an id.
    let mut duplicate = forge(&w, 1, |r| {
        r.outcome = ProductionOutcome::Registered(RecipeId(5));
        r.recipe_snapshot.id = RecipeId(5);
    });
    duplicate["economy"]
        .as_object_mut()
        .unwrap()
        .get_mut("recipes")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("6");
    assert!(
        serde_json::from_value::<Economy>(duplicate["economy"].clone()).is_ok(),
        "the forged economy is self-consistent"
    );
    reject(&original, duplicate, "duplicate allocator id");
    roundtrip(&w);
}

/// Reviewer followup 2: `input_id` is the retry key, so the journal must hold
/// each one once. Two different resealed receipts sharing one id make a retry
/// ambiguous even though every marker is coherent.
#[test]
fn duplicate_input_ids_are_rejected_although_retry_stays_idempotent() {
    let mut w = fixture(false);
    let recipe = mill(&mut w, "reg", "mill");
    for id in ["a", "b"] {
        w.apply_production(produce(id, 0, owner(1), plan(A, recipe, 1000, 1000)))
            .unwrap();
    }
    roundtrip(&w);
    let original = snapshot(&w);
    // Exact retry is idempotent and a changed retry conflicts, unchanged.
    let retry = produce("a", 0, owner(1), plan(A, recipe, 1000, 1000));
    assert_eq!(
        w.apply_production(retry.clone()),
        Ok(w.production_receipts()[1].clone())
    );
    let mut conflict = retry;
    conflict.proof = "other".into();
    assert_eq!(
        w.apply_production(conflict),
        Err(WorldError::ConflictingInput)
    );
    let after = w.clone();
    // Canonical-marker-coherent duplicate: only the input id changes.
    let duplicate = forge(&w, 2, |r| r.input.input_id = "a".into());
    assert_ne!(
        duplicate["production_journal"]["receipts"][2]["input"]["input_id"],
        original["production_journal"]["receipts"][2]["input"]["input_id"]
    );
    reject(&original, duplicate, "duplicate input id across receipts");
    // A duplicate that also changes the command is equally ambiguous.
    let rewritten = forge(&w, 2, |r| {
        r.input.input_id = "b".into();
        r.input.command = ProductionCommand::Produce {
            by: owner(1),
            plan: plan(A, recipe, 300, 300),
            evidence: granted(),
        };
    });
    reject(
        &original,
        rewritten,
        "duplicate input id with a different command",
    );
    // Duplicate registration ids are covered as well.
    let mut second = w.clone();
    second
        .apply_production(pin("reg-2", 0, recipe_cmd("mill-b", FLOUR, FDE)))
        .unwrap();
    let second_original = snapshot(&second);
    let dup_registration = forge(&second, 3, |r| r.input.input_id = "reg".into());
    reject(
        &second_original,
        dup_registration,
        "duplicate input id on registrations",
    );
    assert_eq!(w, after);
    roundtrip(&w);
}

/// Reviewer followup 3: `ProductionPlan`/`ProductionRecipe` are Economy value
/// types without `deny_unknown_fields`, and production embeds them in
/// `input.plan`, `recipe_snapshot` and the bootstrap recipe map. Unknown keys
/// there used to be dropped before the canonical marker was re-derived, so a
/// matching marker could not catch them; the production-local decoders must
/// reject the raw shape instead.
#[test]
fn nested_plan_and_recipe_reject_unknown_keys_everywhere() {
    let mut w = fixture(false);
    let recipe = mill(&mut w, "reg", "mill");
    w.apply_production(produce("p1", 0, owner(1), plan(A, recipe, 1000, 1000)))
        .unwrap();
    roundtrip(&w);
    let original = snapshot(&w);
    // Direct serde checks at every production-owned nesting point.
    let mut input = serde_json::to_value(&w.production_receipts()[1].input).unwrap();
    input["command"]["plan"]["injected"] = json!(true);
    assert!(
        serde_json::from_value::<ProductionInput>(input).is_err(),
        "ProductionInput accepts an unknown key in plan"
    );
    let mut receipt = serde_json::to_value(&w.production_receipts()[1]).unwrap();
    receipt["recipe_snapshot"]["injected"] = json!(true);
    assert!(
        serde_json::from_value::<ProductionReceipt>(receipt).is_err(),
        "ProductionReceipt accepts an unknown key in recipe_snapshot"
    );
    // Production adds strictness only inside its own contract: the Economy
    // value types keep their existing shape (no shared type was changed).
    let mut economy_plan = serde_json::to_value(plan(A, recipe, 1, 1)).unwrap();
    economy_plan["injected"] = json!(true);
    assert!(
        serde_json::from_value::<ProductionPlan>(economy_plan).is_ok(),
        "ProductionPlan stays Economy-owned and permissive"
    );
    // World ingress, marker left byte-identical: the parsed receipt would be
    // equal to the genuine one, so only strict decoding can reject.
    let mut s = original.clone();
    s["production_journal"]["receipts"][1]["input"]["command"]["plan"]["injected"] = json!(true);
    reject(&original, s, "receipt plan accepts an unknown key");
    let mut s = original.clone();
    s["production_journal"]["receipts"][1]["recipe_snapshot"]["injected"] = json!(true);
    reject(
        &original,
        s,
        "receipt recipe snapshot accepts an unknown key",
    );
    // Bootstrap recipe map: Economy still accepts its own copy, yet the frozen
    // production bootstrap copy must reject the extra key.
    let mut s = original.clone();
    s["production_journal"]["bootstrap"]["recipes"]["1"]["injected"] = json!(true);
    s["economy"]["recipes"]["1"]["injected"] = json!(true);
    assert!(
        serde_json::from_value::<Economy>(s["economy"].clone()).is_ok(),
        "Economy still accepts its own recipe shape"
    );
    reject(&original, s, "bootstrap recipe accepts an unknown key");
    // The genuine world still roundtrips after all of that.
    roundtrip(&w);
}

/// Validation re-derives the input stock every production receipt saw. The
/// receipts are in ledger order, so that is one pass over the ledger, not one
/// whole-ledger pass per receipt (which made validation quadratic in history).
#[test]
fn validation_reads_the_ledger_once_for_all_production_receipts() {
    let mut w = fixture(false);
    let recipe = mill(&mut w, "register", "mill");
    for (index, id) in ["p1", "p2", "p3"].into_iter().enumerate() {
        let r = w
            .apply_production(produce(id, 0, owner(1), plan(A, recipe, 1000, 1000)))
            .unwrap();
        assert_eq!(r.outcome, ProductionOutcome::Completed, "produce {index}");
    }
    // A fourth attempt in the same tick is refused for capacity and still receipted.
    let refused = w
        .apply_production(produce("p4", 0, owner(1), plan(A, recipe, 1000, 1000)))
        .unwrap();
    assert!(!blocked(&refused).is_empty());
    let rows = w.economy().ledger.len() as u64;
    fde_core::cost::reset();
    w.validate().unwrap();
    let scanned = fde_core::cost::snapshot().availability_rows_scanned;
    assert!(
        scanned <= rows,
        "four production receipts read {scanned} ledger rows of {rows}"
    );
}

/// ADR-0007: a checkpoint folds the old production receipts; the recipes they
/// registered and the place the replay resumes are carried by the summary.
#[test]
fn a_checkpoint_folds_production_receipts_and_carries_the_recipes() {
    let mut w = fixture(false);
    let recipe = mill(&mut w, "register", "mill");
    w.apply_production(produce("p1", 0, owner(1), plan(A, recipe, 1000, 1000)))
        .unwrap();
    w.set_tick(Tick::new(3)).unwrap();
    let kept = w
        .apply_production(produce("p2", 3, owner(1), plan(A, recipe, 1000, 1000)))
        .unwrap();
    w.set_tick(Tick::new(5)).unwrap();
    let plain = w.clone();

    let segment = w.checkpoint(Tick::new(2)).unwrap();
    assert_eq!(
        segment.production_receipts,
        plain.production_receipts()[..2]
    );
    assert_eq!(w.production_receipts(), &plain.production_receipts()[2..]);
    roundtrip(&w);

    // The folded World goes on exactly as the plain one.
    let (mut a, mut b) = (w.clone(), plain.clone());
    for input in [
        produce("p3", 5, owner(1), plan(A, recipe, 1000, 1000)),
        pin("register-2", 5, recipe_cmd("press", FLOUR, FDE)),
    ] {
        assert_eq!(
            a.apply_production(input.clone()).unwrap(),
            b.apply_production(input).unwrap()
        );
    }
    assert_eq!(a.economy().accounts, b.economy().accounts);
    assert_eq!(a.economy().recipes, b.economy().recipes);
    roundtrip(&a);
    // A kept receipt still answers its resend; a folded one no longer can.
    let before = a.clone();
    assert_eq!(
        a.apply_production(produce("p2", 3, owner(1), plan(A, recipe, 1000, 1000))),
        Ok(kept)
    );
    for input in [
        pin("register", 0, recipe_cmd("mill", FLOUR, FDE)),
        produce("p1", 0, owner(1), plan(A, recipe, 1000, 1000)),
        produce("never-sent", 2, owner(1), plan(A, recipe, 1000, 1000)),
    ] {
        assert_eq!(a.apply_production(input), Err(WorldError::ConflictingInput));
    }
    assert_eq!(a, before);
    // Folding every receipt keeps both recipes usable.
    for world in [&mut a, &mut b] {
        world.set_tick(Tick::new(9)).unwrap();
    }
    assert_eq!(
        a.checkpoint(Tick::new(8))
            .unwrap()
            .production_receipts
            .len(),
        3
    );
    assert!(a.production_receipts().is_empty());
    roundtrip(&a);
    let next = produce("p4", 9, owner(1), plan(A, RecipeId(2), 1000, 1000));
    let receipt = a.apply_production(next.clone()).unwrap();
    assert_eq!(receipt.outcome, ProductionOutcome::Completed);
    assert_eq!(receipt, b.apply_production(next).unwrap());
    roundtrip(&a);

    let original = snapshot(&w);
    let forged = |edit: &dyn Fn(&mut Value)| {
        let mut value = original.clone();
        edit(&mut value);
        value
    };
    reject(
        &original,
        forged(&|v| v["production_journal"]["opening"]["recipes"] = json!({})),
        "the registered recipe forgotten",
    );
    reject(
        &original,
        forged(&|v| v["production_journal"]["opening"]["receipts"] = json!(1)),
        "a sequence that repeats",
    );
    reject(
        &original,
        forged(&|v| v["checkpoint"]["through_tick"] = json!(3)),
        "a boundary moved over a kept receipt",
    );
    reject(
        &original,
        forged(&|v| v["production_journal"]["opening"]["tick"] = json!(3)),
        "a resume point after the boundary",
    );
}
