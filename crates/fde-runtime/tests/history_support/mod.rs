//! Shared by the ADR-0007 checkpoint tests: undo a fold on a World's JSON.
use fde_core::world::HistorySegment;
use serde_json::{Value, json};

/// `world[path]` with `folded` in front; a store the World does not carry
/// stays absent.
fn prepend(world: &mut Value, path: &[&str], folded: &Value) {
    let mut rows = folded.as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        return;
    }
    let mut kept = world;
    for key in path {
        kept = &mut kept[*key];
    }
    rows.extend(kept.as_array().cloned().unwrap_or_default());
    *kept = Value::Array(rows);
}

/// Put a segment's rows back in front of the kept ones. Undo the newest
/// segment first.
pub fn prepend_segment(world: &mut Value, segment: &HistorySegment) {
    let segment = serde_json::to_value(segment).unwrap();
    for (path, rows) in [
        (&["economy", "ledger"][..], "ledger"),
        (&["receipts"], "receipts"),
        (&["service_store", "events"], "service_events"),
        (&["production_journal", "receipts"], "production_receipts"),
        (&["obligation_journal", "receipts"], "obligation_receipts"),
        (&["issuer_journal"], "issuer_receipts"),
        (&["contract_journal", "receipts"], "contract_receipts"),
        (&["logistics", "receipts"], "logistics_receipts"),
    ] {
        prepend(world, path, &segment[rows]);
    }
    // A fold of these two stores moved their baselines; the segment carries
    // the ones it replaced.
    for (store, baseline) in [
        ("contract_journal", "contract_bootstrap"),
        ("logistics", "logistics_bootstrap"),
    ] {
        if !segment[baseline].is_null() {
            world[store]["bootstrap"] = segment[baseline].clone();
        }
    }
    for field in ["committed_intents", "activity_history"] {
        for (person, rows) in segment[field].as_object().unwrap() {
            prepend(world, &["people", person, field], rows);
        }
    }
}

/// Drop the summaries: with every segment put back, what is left is the
/// World that never folded.
pub fn drop_summaries(world: &mut Value) {
    world.as_object_mut().unwrap().remove("checkpoint");
    world["economy"].as_object_mut().unwrap().remove("opening");
    world["production_journal"]
        .as_object_mut()
        .unwrap()
        .remove("opening");
    for store in ["contract_journal", "logistics"] {
        world[store].as_object_mut().unwrap().remove("folded");
    }
    world["logistics"]
        .as_object_mut()
        .unwrap()
        .remove("last_phase");
    world["schema_version"] = json!(12);
}

/// One segment put back and the summaries dropped.
#[allow(dead_code)]
pub fn rejoin(mut world: Value, segment: &HistorySegment) -> Value {
    prepend_segment(&mut world, segment);
    drop_summaries(&mut world);
    world
}
