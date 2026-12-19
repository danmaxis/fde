//! Slice 17c (ADR-0007): the checkpoint in the worlds that owe wages and issue
//! money. Obligation and issuer receipts fold at the same boundary as every
//! other store; debts still owed, the declared issuers and the wage allowance
//! already used are carried by the summary.
use fde_core::world::{HistorySegment, World};
use fde_runtime::{LaboratoryKind, LaboratoryOptions, Runtime, Scenario};
use fde_types::Tick;
use serde_json::{Value, json};

mod history_support;
use history_support::rejoin;

const TICKS: u32 = 96;
const THROUGH: u64 = 60;

fn world_after(kind: LaboratoryKind, ticks: u32) -> World {
    let scenario = Scenario::laboratory_of_kind(
        kind,
        1517,
        LaboratoryOptions {
            population: 12,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime.step_n(ticks).unwrap();
    runtime.world().clone()
}

fn value(world: &World) -> Value {
    serde_json::to_value(world).unwrap()
}

fn folds_and_rejoins(kind: LaboratoryKind) -> (World, HistorySegment) {
    let before = world_after(kind, TICKS);
    let mut world = before.clone();
    let segment = world.checkpoint(Tick::new(THROUGH)).unwrap();
    let folded = value(&world);
    assert_eq!(rejoin(folded.clone(), &segment), value(&before));
    world.validate().unwrap();
    let loaded: World = serde_json::from_value(folded).expect("the folded world loads");
    assert_eq!(loaded, world);

    // Two folds leave what one fold leaves.
    let mut twice = before.clone();
    let first = twice.checkpoint(Tick::new(THROUGH / 2)).unwrap();
    let second = twice.checkpoint(Tick::new(THROUGH)).unwrap();
    let mut a = value(&twice);
    a["checkpoint"]["sequence"] = json!(1);
    assert_eq!(a, value(&world));
    assert_eq!(
        rejoin(rejoin(value(&twice), &second), &first),
        value(&before)
    );
    (world, segment)
}

fn rejects(world: &World, name: &str, forge: impl FnOnce(&mut Value)) {
    let good = value(world);
    let mut forged = good.clone();
    forge(&mut forged);
    assert_ne!(forged, good, "{name}: the forgery changed nothing");
    assert!(
        serde_json::from_value::<World>(forged).is_err(),
        "{name} was accepted"
    );
}

#[test]
fn a_world_that_defers_wages_checkpoints_its_debts() {
    let (world, segment) = folds_and_rejoins(LaboratoryKind::DailyLifeCirculationFlexible);
    assert!(!segment.obligation_receipts.is_empty());
    assert!(!world.obligation_receipts().is_empty());
    let folded = value(&world);
    let opening = &folded["checkpoint"]["obligations"];
    assert!(
        !opening["open"].as_object().unwrap().is_empty(),
        "some wages are still owed at the boundary"
    );
    assert!(
        opening["open"].as_object().unwrap().len()
            < opening["obligations"].as_u64().unwrap() as usize,
        "and some were paid by then"
    );

    rejects(&world, "a debt dropped from the summary", |w| {
        let open = w["checkpoint"]["obligations"]["open"]
            .as_object_mut()
            .unwrap();
        let id = open.keys().next().unwrap().clone();
        open.remove(&id);
    });
    rejects(&world, "a debt made smaller at the boundary", |w| {
        let open = w["checkpoint"]["obligations"]["open"]
            .as_object_mut()
            .unwrap();
        let id = open.keys().next().unwrap().clone();
        let owed = open[&id]["principal_outstanding"].as_i64().unwrap();
        open[&id]["principal_outstanding"] = json!(owed / 2);
    });
    rejects(&world, "an obligation receipt count that skips", |w| {
        let count = w["checkpoint"]["obligations"]["receipts"].as_u64().unwrap();
        w["checkpoint"]["obligations"]["receipts"] = json!(count + 1);
    });
    rejects(&world, "a folded obligation receipt put back", |w| {
        let row = serde_json::to_value(segment.obligation_receipts.last().unwrap()).unwrap();
        w["obligation_journal"]["receipts"]
            .as_array_mut()
            .unwrap()
            .insert(0, row);
    });
}

#[test]
fn a_world_with_an_issuer_and_wage_allowances_checkpoints_them() {
    let (world, segment) = folds_and_rejoins(LaboratoryKind::DailyLifeCirculationResolute);
    assert!(!segment.issuer_receipts.is_empty());
    let folded = value(&world);
    assert!(
        !folded["checkpoint"]["issuers"]["declared"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    assert!(!world.wage_allowances().is_empty());

    rejects(&world, "an issuer forgotten", |w| {
        w["checkpoint"]["issuers"]["declared"] = json!({})
    });
}

/// An allowance declared before the boundary and still in force has used
/// wages whose receipts were folded; the summary carries that use.
#[test]
fn a_wage_allowance_in_force_across_the_boundary_keeps_its_use() {
    // Allowances are redeclared every few ticks, so stop between two
    // declarations and fold up to the tick before the present.
    let before = world_after(LaboratoryKind::DailyLifeCirculationResolute, TICKS - 1);
    let record = before
        .wage_allowances()
        .iter()
        .rev()
        .find(|record| record.used_payouts > 1)
        .expect("an allowance that was used");
    assert!(
        before.wage_allowances().iter().all(|later| {
            later.sequence <= record.sequence
                || later.input.account != record.input.account
                || later.input.resource != record.input.resource
        }),
        "and is still in force"
    );
    let mut world = before.clone();
    let through = Tick::new(world.tick().get() - 1);
    assert!(record.tick < through);
    let segment = world.checkpoint(through).unwrap();
    let folded = value(&world);
    assert_eq!(rejoin(folded.clone(), &segment), value(&before));
    let sequence = record.sequence.to_string();
    let used = &folded["checkpoint"]["obligations"]["allowance_use"][&sequence];
    assert!(
        used["payouts"].as_u64().unwrap() > 0,
        "the boundary splits the allowance's use: {used}"
    );
    serde_json::from_value::<World>(folded).expect("the folded world loads");

    rejects(&world, "folded allowance use dropped", |w| {
        w["checkpoint"]["obligations"]["allowance_use"]
            .as_object_mut()
            .unwrap()
            .remove(&sequence);
    });
    rejects(&world, "folded allowance use inflated", |w| {
        let used = &mut w["checkpoint"]["obligations"]["allowance_use"][&sequence];
        used["payouts"] = json!(used["payouts"].as_u64().unwrap() + 1);
    });
    let superseded = before
        .wage_allowances()
        .iter()
        .find(|earlier| {
            earlier.sequence < record.sequence
                && earlier.input.account == record.input.account
                && earlier.input.resource == record.input.resource
        })
        .expect("an earlier allowance of the same account")
        .sequence
        .to_string();
    rejects(&world, "use of a superseded allowance", |w| {
        w["checkpoint"]["obligations"]["allowance_use"][&superseded] =
            json!({"amount": 1000, "payouts": 1});
    });
    rejects(&world, "use of an allowance that is not in force", |w| {
        w["checkpoint"]["obligations"]["allowance_use"]["999999"] =
            json!({"amount": 1000, "payouts": 1});
    });

    // Another allowance may replace this one after the fold; the folded use
    // of the replaced record then has no reader and leaves the summary.
    let mut input = record.input.clone();
    input.input_id = "test:replacement".into();
    input.proof = "test:replacement".into();
    input.observed_at = world.tick();
    world.set_wage_allowance(input).unwrap();
    let replaced = value(&world);
    assert!(replaced["checkpoint"]["obligations"]["allowance_use"][&sequence].is_null());
    serde_json::from_value::<World>(replaced).expect("the world loads after the replacement");
    let next = Tick::new(world.tick().get() + 1);
    world.set_tick(next).unwrap();
    world.checkpoint(Tick::new(next.get() - 1)).unwrap();
    let later = value(&world);
    assert!(later["checkpoint"]["obligations"]["allowance_use"][&sequence].is_null());
    serde_json::from_value::<World>(later).expect("the folded world loads");
}
