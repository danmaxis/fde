//! Slice 17c (ADR-0007): core history checkpoints. A checkpoint folds every
//! row at or before a past tick out of the World, at one boundary for all the
//! stores that read the ledger, and leaves a checked summary each validator
//! starts from. Nothing is dropped: the rows are handed back for the archive.
use fde_core::world::{HistorySegment, World, WorldError};
use fde_runtime::{LaboratoryKind, LaboratoryOptions, Runtime, Scenario};
use fde_types::Tick;
use serde_json::{Value, json};

fn scenario(kind: LaboratoryKind) -> Scenario {
    Scenario::laboratory_of_kind(kind, 1517, LaboratoryOptions { population: 8 }, None).unwrap()
}

/// The regional world after `ticks` ticks of a plain run.
fn world_after(ticks: u32) -> World {
    let mut runtime = Runtime::new(scenario(LaboratoryKind::DailyLifeRegional)).unwrap();
    runtime.step_n(ticks).unwrap();
    runtime.world().clone()
}

fn value(world: &World) -> Value {
    serde_json::to_value(world).unwrap()
}

fn load(world: &Value) -> Result<World, serde_json::Error> {
    serde_json::from_value(world.clone())
}

fn prepend(kept: &mut Value, folded: &Value) {
    let mut rows = folded.as_array().cloned().unwrap_or_default();
    rows.extend(kept.as_array().cloned().unwrap_or_default());
    *kept = Value::Array(rows);
}

/// Put a segment's rows back in front of the kept ones and drop the
/// summaries: what the World would be had it never folded.
fn rejoin(mut world: Value, segment: &HistorySegment) -> Value {
    let segment = serde_json::to_value(segment).unwrap();
    prepend(&mut world["economy"]["ledger"], &segment["ledger"]);
    prepend(&mut world["receipts"], &segment["receipts"]);
    prepend(
        &mut world["service_store"]["events"],
        &segment["service_events"],
    );
    prepend(
        &mut world["production_journal"]["receipts"],
        &segment["production_receipts"],
    );
    for (field, rows) in [
        ("committed_intents", &segment["committed_intents"]),
        ("activity_history", &segment["activity_history"]),
    ] {
        for (person, rows) in rows.as_object().unwrap() {
            prepend(&mut world["people"][person][field], rows);
        }
    }
    world.as_object_mut().unwrap().remove("checkpoint");
    world["economy"].as_object_mut().unwrap().remove("opening");
    world["production_journal"]
        .as_object_mut()
        .unwrap()
        .remove("opening");
    world["schema_version"] = json!(12);
    world
}

fn rows(value: &Value) -> usize {
    value.as_array().map_or(0, Vec::len)
}

#[test]
fn a_world_that_never_checkpointed_is_unchanged() {
    let world = world_after(8);
    let json = value(&world);
    assert_eq!(json["schema_version"], 12);
    assert!(json.get("checkpoint").is_none());
    assert!(json["economy"].get("opening").is_none());
    assert!(json["production_journal"].get("opening").is_none());
    assert!(world.history_checkpoint().is_none());
    // The checkpoint schema belongs to worlds that took one.
    let mut claimed = json.clone();
    claimed["schema_version"] = json!(13);
    assert!(load(&claimed).is_err());
    load(&json).unwrap();
}

/// Close to the present most people have no kept receipt left, so what the
/// summary states about them is all there is.
#[test]
fn a_checkpoint_just_behind_the_present_is_valid() {
    let before = world_after(40);
    let mut world = before.clone();
    let segment = world.checkpoint(Tick::new(39)).unwrap();
    let folded = value(&world);
    assert!(rows(&folded["receipts"]) < before.people().len());
    assert_eq!(rejoin(folded.clone(), &segment), value(&before));
    world.validate().unwrap();
    assert_eq!(load(&folded).unwrap(), world);
}

#[test]
fn a_checkpoint_moves_old_rows_out_and_keeps_everything_else() {
    let before = world_after(40);
    let mut world = before.clone();
    let segment = world.checkpoint(Tick::new(24)).unwrap();

    assert_eq!(segment.sequence, 1);
    assert_eq!(segment.through_tick, Tick::new(24));
    // Every store that grows gave up its old rows, and only those.
    assert!(!segment.ledger.is_empty());
    assert!(!segment.receipts.is_empty());
    assert!(!segment.service_events.is_empty());
    assert!(!segment.production_receipts.is_empty());
    assert!(!segment.committed_intents.is_empty());
    assert!(!segment.activity_history.is_empty());
    assert!(segment.ledger.iter().all(|row| row.tick.get() <= 24));
    assert!(
        segment
            .receipts
            .iter()
            .all(|row| row.settled_at.get() <= 24)
    );
    assert!(
        segment
            .production_receipts
            .iter()
            .all(|row| row.tick.get() <= 24)
    );

    let folded = value(&world);
    let plain = value(&before);
    assert_eq!(folded["schema_version"], 13);
    assert_eq!(folded["checkpoint"]["sequence"], 1);
    assert_eq!(folded["checkpoint"]["through_tick"], 24);
    for (kept, whole) in [
        (&folded["economy"]["ledger"], &plain["economy"]["ledger"]),
        (&folded["receipts"], &plain["receipts"]),
        (
            &folded["service_store"]["events"],
            &plain["service_store"]["events"],
        ),
        (
            &folded["production_journal"]["receipts"],
            &plain["production_journal"]["receipts"],
        ),
    ] {
        assert!(rows(kept) > 0, "the recent rows stay");
        assert!(rows(kept) < rows(whole) / 2, "most rows left");
    }
    assert!(
        folded["economy"]["ledger"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["tick"].as_u64().unwrap() > 24)
    );

    // Nothing was dropped and nothing else changed.
    assert_eq!(rejoin(folded.clone(), &segment), plain);

    // The folded World is valid as it stands, and after a save and a load.
    world.validate().unwrap();
    let loaded = load(&folded).expect("the folded world loads");
    assert_eq!(loaded, world);
    assert_eq!(world.history_checkpoint().unwrap().through_tick.get(), 24);
}

#[test]
fn a_second_checkpoint_continues_the_first() {
    let before = world_after(40);
    let mut twice = before.clone();
    let first = twice.checkpoint(Tick::new(12)).unwrap();
    let second = twice.checkpoint(Tick::new(24)).unwrap();
    let mut once = before.clone();
    let both = once.checkpoint(Tick::new(24)).unwrap();

    assert_eq!((first.sequence, second.sequence), (1, 2));
    assert!(!second.ledger.is_empty());
    assert!(second.ledger.iter().all(|row| row.tick.get() > 12));
    // Two folds leave the same World as one fold to the same tick, apart from
    // the count of checkpoints taken.
    let mut a = value(&twice);
    let b = value(&once);
    assert_eq!(a["checkpoint"]["sequence"], 2);
    a["checkpoint"]["sequence"] = json!(1);
    assert_eq!(a, b);
    // And the two segments together are the one.
    let plain = value(&before);
    assert_eq!(
        rejoin(rejoin(value(&twice), &second), &first),
        rejoin(b, &both)
    );
    assert_eq!(rejoin(rejoin(value(&twice), &second), &first), plain);
    twice.validate().unwrap();
}

#[test]
fn a_checkpoint_is_refused_at_or_after_the_present_and_never_moves_back() {
    let mut world = world_after(40);
    let before = world.clone();
    for through in [40, 41, 1_000] {
        assert_eq!(
            world.checkpoint(Tick::new(through)).unwrap_err(),
            WorldError::InvalidObservation,
            "through {through}"
        );
    }
    assert_eq!(world, before);
    world.checkpoint(Tick::new(24)).unwrap();
    let folded = world.clone();
    for through in [24, 23, 0] {
        assert_eq!(
            world.checkpoint(Tick::new(through)).unwrap_err(),
            WorldError::RetrogradeTick,
            "through {through}"
        );
    }
    assert_eq!(world, folded);
}

/// Each forgery must make the folded World unloadable.
#[test]
fn a_forged_summary_or_a_moved_row_is_rejected() {
    let mut world = world_after(40);
    let segment = world.checkpoint(Tick::new(24)).unwrap();
    let good = value(&world);
    load(&good).expect("the honest state loads");
    let reject = |name: &str, forge: &dyn Fn(&mut Value)| {
        let mut forged = good.clone();
        forge(&mut forged);
        assert_ne!(forged, good, "{name}: the forgery changed nothing");
        assert!(load(&forged).is_err(), "{name} was accepted");
    };
    let bump = |value: &mut Value, by: i64| {
        *value = json!(value.as_i64().expect("a number") + by);
    };

    // The versions and the summary must agree.
    reject("summary under schema 12", &|w| {
        w["schema_version"] = json!(12)
    });
    reject("schema 13 without a summary", &|w| {
        w.as_object_mut().unwrap().remove("checkpoint");
    });
    reject("a boundary in the future", &|w| {
        w["checkpoint"]["through_tick"] = w["tick"].clone()
    });
    reject("no checkpoint taken", &|w| {
        w["checkpoint"]["sequence"] = json!(0)
    });
    reject("an unknown summary field", &|w| {
        w["checkpoint"]["extra"] = json!(1)
    });

    // Action receipts.
    reject("a later last transaction", &|w| {
        bump(&mut w["checkpoint"]["actions"]["through_transaction"], 1)
    });
    reject("an earlier last transaction", &|w| {
        bump(&mut w["checkpoint"]["actions"]["through_transaction"], -1)
    });
    reject("a receipt count that is not the boundary", &|w| {
        bump(&mut w["checkpoint"]["actions"]["receipts"], 1)
    });
    reject("one more receipt folded than left", &|w| {
        bump(&mut w["checkpoint"]["actions"]["receipts"], 1);
        bump(&mut w["checkpoint"]["actions"]["through_transaction"], 1);
        let people = w["checkpoint"]["people"].as_object_mut().unwrap();
        let person = people.keys().next().unwrap().clone();
        bump(&mut people[&person]["intents"], 1);
    });
    reject("a settlement after the boundary", &|w| {
        let last = w["checkpoint"]["actions"]["last_settlement"]
            .as_object_mut()
            .unwrap();
        let actor = last.keys().next().unwrap().clone();
        last.insert(actor, json!(25));
    });
    reject("a settlement by nobody", &|w| {
        w["checkpoint"]["actions"]["last_settlement"]["9999"] = json!(3)
    });
    reject("a kept receipt passed off as folded", &|w| {
        w["receipts"].as_array_mut().unwrap().remove(0);
    });
    reject("a folded receipt put back", &|w| {
        let row = serde_json::to_value(segment.receipts.last().unwrap()).unwrap();
        w["receipts"].as_array_mut().unwrap().insert(0, row);
    });

    // Per-person histories.
    reject("committed intents that do not add up", &|w| {
        let people = w["checkpoint"]["people"].as_object_mut().unwrap();
        let person = people.keys().next().unwrap().clone();
        bump(&mut people[&person]["intents"], 1);
    });
    reject("history of a person who does not exist", &|w| {
        w["checkpoint"]["people"]["9999"] = json!({"intents": 0, "activity": 1})
    });

    // The ledger.
    reject("a folded ledger row put back", &|w| {
        let row = serde_json::to_value(segment.ledger.last().unwrap()).unwrap();
        w["economy"]["ledger"]
            .as_array_mut()
            .unwrap()
            .insert(0, row);
    });
    reject("a kept ledger row passed off as folded", &|w| {
        w["economy"]["ledger"].as_array_mut().unwrap().remove(0);
    });
    reject("money that appears at the boundary", &|w| {
        let balances = w["economy"]["opening"]["balances"].as_object_mut().unwrap();
        let holder = balances.keys().next().unwrap().clone();
        let held = balances[&holder].as_object_mut().unwrap();
        let resource = held.keys().next().unwrap().clone();
        bump(&mut held[&resource]["total"], 1_000);
    });

    // Services: the claims open at the boundary.
    reject("a service claim that was never open", &|w| {
        let claim = json!({
            "service_id": 1, "action_id": 1,
            "intent_id": {"actor": 9, "tick": 1, "action_id": 1},
            "rules_revision": 1, "started_at": 1, "staff": [], "active": false
        });
        w["checkpoint"]["services"]["open"]["9"] = claim;
    });
    reject("a folded service event put back", &|w| {
        let row = serde_json::to_value(segment.service_events.last().unwrap()).unwrap();
        w["service_store"]["events"]
            .as_array_mut()
            .unwrap()
            .insert(0, row);
    });

    // Production: sequence, phase markers and recipes at the boundary.
    reject("a production sequence that skips", &|w| {
        bump(&mut w["production_journal"]["opening"]["receipts"], 1)
    });
    reject("a production marker left unexplained", &|w| {
        bump(&mut w["production_journal"]["opening"]["last_phase"], -1)
    });
    reject("a production opening without its recipes", &|w| {
        w["production_journal"]["opening"]["recipes"] = json!({})
    });
    reject("a kept production receipt passed off as folded", &|w| {
        w["production_journal"]["receipts"]
            .as_array_mut()
            .unwrap()
            .remove(0);
    });
    reject("a production opening removed", &|w| {
        w["production_journal"]
            .as_object_mut()
            .unwrap()
            .remove("opening");
    });
}
