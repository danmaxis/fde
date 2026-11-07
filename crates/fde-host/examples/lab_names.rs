//! Emit a verified naming manifest for the production/wages laboratory scenario.
//! The host owns generation; the core's opt-in exporter consumes labels as input.
use std::collections::BTreeMap;

use fde_host::naming::{
    NameForm, NameGenerator, NameKind, NamePack, NamePart, NameRequest, NameSubject, NamingError,
};
use fde_types::{OrganizationId, PersonId};
use serde_json::{Value, json};

fn manifest() -> Result<Value, NamingError> {
    let mut config = NameGenerator::built_in()?.config().clone();
    config.revision = "fde-lab-names-1".into();
    // Explicit scenario roles, not a deduction from generated faction strings.
    let places = config.packs["grounded_factions"].lexicons["place"].clone();
    for (id, ending) in [("lab_guard", " Watch"), ("lab_supplier", " Fuelworks")] {
        config.packs.insert(
            id.into(),
            NamePack {
                kind: NameKind::Faction,
                revision: 1,
                description: "Laboratory role-specific label; no geographic or governance fact"
                    .into(),
                lexicons: BTreeMap::from([("place".into(), places.clone())]),
                forms: vec![NameForm {
                    weight: 1,
                    parts: vec![
                        NamePart::Choice {
                            lexicon: "place".into(),
                        },
                        NamePart::Literal {
                            text: ending.into(),
                        },
                    ],
                }],
            },
        );
    }
    let generator = NameGenerator::new(config)?;
    let mut subjects: Vec<_> = (1..=12)
        .map(|id| {
            (
                NameSubject::Character(PersonId(id)),
                "grounded_fictional",
                "Guard member",
            )
        })
        .collect();
    subjects.extend([
        (
            NameSubject::Character(PersonId(20)),
            "grounded_fictional",
            "Supplier director",
        ),
        (
            NameSubject::Character(PersonId(21)),
            "grounded_fictional",
            "Acting deputy",
        ),
        (
            NameSubject::Character(PersonId(40)),
            "grounded_fictional",
            "Independent worker",
        ),
        (
            NameSubject::Faction(OrganizationId(1)),
            "lab_guard",
            "District guard",
        ),
        (
            NameSubject::Faction(OrganizationId(2)),
            "lab_supplier",
            "Fuel supplier",
        ),
    ]);
    let entries = subjects
        .into_iter()
        .map(|(subject, pack, role)| {
            let request = NameRequest {
                world_seed: 42011,
                namespace: "fde-lab-production-wages/epoch-1".into(),
                subject,
                pack: Some(pack.into()),
                native: None,
            };
            let resolved = generator.resolve(&request)?;
            generator.verify(&request, &resolved)?;
            Ok(json!({ "request": request, "resolved": resolved, "role": role }))
        })
        .collect::<Result<Vec<_>, NamingError>>()?;
    Ok(json!({
        "schema_version": 1,
        "scenario": "world_production_wages_scenario",
        "config": generator.config(),
        "entries": entries,
    }))
}

fn main() {
    let manifest = manifest().expect("valid laboratory name manifest");
    println!("{}", serde_json::to_string_pretty(&manifest).unwrap());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lab_manifest_is_complete_and_every_result_replays() {
        let saved = manifest().unwrap();
        assert_eq!(saved, manifest().unwrap());
        let generator =
            NameGenerator::new(serde_json::from_value(saved["config"].clone()).unwrap()).unwrap();
        let entries = saved["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 17);
        let mut people = 0;
        let mut factions = 0;
        for entry in entries {
            let request = serde_json::from_value(entry["request"].clone()).unwrap();
            let result = serde_json::from_value(entry["resolved"].clone()).unwrap();
            generator.verify(&request, &result).unwrap();
            match request.subject {
                NameSubject::Character(_) => people += 1,
                NameSubject::Faction(_) => factions += 1,
            }
            assert!(!entry["role"].as_str().unwrap().is_empty());
        }
        assert_eq!((people, factions), (15, 2));
    }
}
