use std::collections::BTreeSet;

use fde_host::naming::{
    NameGenerator, NameOrigin, NameRequest, NameSubject, NamingConfig, NativeName,
};
use fde_types::{OrganizationId, PersonId};
use serde_json::{Value, json};

fn config() -> Value {
    json!({
        "schema_version": 1, "revision": "test-1",
        "packs": {
            "river": {
                "kind": "character", "revision": 1, "description": "Invented test names",
                "lexicons": {
                    "given": [{"text":"Mara","weight":3},{"text":"Iven","weight":1}],
                    "family": [{"text":"Reed","weight":1},{"text":"Vale","weight":1}]
                },
                "forms": [{"weight":1,"parts":[
                    {"kind":"choice","lexicon":"given"},
                    {"kind":"literal","text":" "},
                    {"kind":"choice","lexicon":"family"}
                ]}]
            },
            "mononym": {
                "kind": "character", "revision": 1, "description": "Single-name test",
                "lexicons": {"name":[{"text":"Éloi","weight":1}]},
                "forms": [{"weight":1,"parts":[{"kind":"choice","lexicon":"name"}]}]
            }
        }
    })
}

fn generator() -> NameGenerator {
    NameGenerator::from_json(&config().to_string()).unwrap()
}

fn request(id: u64, pack: &str) -> NameRequest {
    NameRequest {
        world_seed: 42011,
        namespace: "save-a/epoch-1".into(),
        subject: NameSubject::Character(PersonId(id)),
        pack: Some(pack.into()),
        native: None,
    }
}

#[test]
fn generation_is_stable_across_calls_order_and_configuration_roundtrips() {
    let generator = generator();
    let requests: Vec<_> = (1..=50).map(|id| request(id, "river")).collect();
    let before: Vec<_> = requests
        .iter()
        .map(|r| generator.resolve(r).unwrap())
        .collect();
    for (r, expected) in requests.iter().zip(&before).rev() {
        assert_eq!(generator.resolve(r).unwrap(), *expected);
        generator.verify(r, expected).unwrap();
    }
    let decoded: NamingConfig = serde_json::from_value(config()).unwrap();
    let restored = NameGenerator::new(decoded).unwrap();
    for (r, expected) in requests.iter().zip(before) {
        assert_eq!(restored.resolve(r).unwrap(), expected);
    }
}

#[test]
fn native_names_are_exact_and_do_not_require_a_generated_pack() {
    for name in [
        "李小龍",
        "Björk Guðmundsdóttir",
        "  V. S. Achuthanandan  ",
        "D’Ávila",
        "نور",
    ] {
        let mut r = request(7, "a-pack-the-game-does-not-need");
        r.native = Some(NativeName {
            display: name.into(),
            source: "game-adapter".into(),
            reference: "actor:42".into(),
        });
        let resolved = generator().resolve(&r).unwrap();
        assert_eq!(resolved.display, name);
        assert_eq!(resolved.subject, NameSubject::Character(PersonId(7)));
        assert!(matches!(resolved.origin, NameOrigin::Native { .. }));
        generator().verify(&r, &resolved).unwrap();
    }
    let mut r = request(7, "river");
    r.pack = None;
    r.native = Some(NativeName {
        display: "Ada".into(),
        source: "game".into(),
        reference: "42".into(),
    });
    assert!(generator().resolve(&r).is_ok());
    for invalid in ["", "  ", "Ada\nAdmin", "Ada\0"] {
        r.native.as_mut().unwrap().display = invalid.into();
        assert!(
            generator().resolve(&r).is_err(),
            "must not silently replace {invalid:?}"
        );
    }
}

#[test]
fn renames_change_labels_not_identity_and_do_not_fall_back_on_missing_packs() {
    let mut r = request(9, "river");
    let generated = generator().resolve(&r).unwrap();
    r.native = Some(NativeName {
        display: "Game Renamed Me".into(),
        source: "game".into(),
        reference: "npc:9".into(),
    });
    let renamed = generator().resolve(&r).unwrap();
    assert_eq!(generated.subject, renamed.subject);
    assert_eq!(renamed.display, "Game Renamed Me");
    assert!(generator().verify(&r, &generated).is_err());
    r.native = None;
    r.pack = Some("unknown".into());
    assert!(generator().resolve(&r).is_err());
    r.pack = None;
    assert!(generator().resolve(&r).is_err());
}

#[test]
fn unicode_mononyms_family_first_and_explicit_aliases_need_no_first_last_parser() {
    assert_eq!(
        generator().resolve(&request(1, "mononym")).unwrap().display,
        "Éloi"
    );
    let mut c = config();
    c["packs"]["river"]["forms"][0]["parts"] = json!([
        {"kind":"choice","lexicon":"family"},
        {"kind":"literal","text":"・"},
        {"kind":"choice","lexicon":"given"},
        {"kind":"literal","text":" ‘Ember’"}
    ]);
    let g = NameGenerator::from_json(&c.to_string()).unwrap();
    let name = g.resolve(&request(1, "river")).unwrap().display;
    assert!(name.starts_with("Reed・") || name.starts_with("Vale・"));
    assert!(name.ends_with(" ‘Ember’"));
}

#[test]
fn malformed_configuration_is_refused_before_any_name_can_be_generated() {
    let invalid = [
        ("/schema_version", json!(2)),
        ("/revision", json!("")),
        ("/packs/river/revision", json!(0)),
        ("/packs/river/forms", json!([])),
        ("/packs/river/forms/0/weight", json!(0)),
        ("/packs/river/forms/0/parts", json!([])),
        ("/packs/river/forms/0/parts/0/lexicon", json!("absent")),
        ("/packs/river/lexicons/given", json!([])),
        ("/packs/river/lexicons/given/0/weight", json!(0)),
        ("/packs/river/lexicons/given/0/text", json!(" ")),
        ("/packs/river/lexicons/given/0/text", json!("a\nb")),
        ("/packs/river/lexicons/given/0/text", json!("a".repeat(65))),
        ("/packs/river/forms/0/parts/1/text", json!("x".repeat(65))),
    ];
    for (path, value) in invalid {
        let mut c = config();
        *c.pointer_mut(path).unwrap() = value;
        assert!(
            NameGenerator::from_json(&c.to_string()).is_err(),
            "accepted {path}"
        );
    }
    let mut c = config();
    c["packs"]["river"]["lexicons"]["given"][1]["text"] = json!("Mara");
    assert!(NameGenerator::from_json(&c.to_string()).is_err());
    c = config();
    c["packs"]["river"]["unknown_option"] = json!(true);
    assert!(NameGenerator::from_json(&c.to_string()).is_err());
    c = config();
    c["packs"]["river"]["forms"][0]["parts"] = json!([
        {"kind":"literal","text":" ",}, {"kind":"choice","lexicon":"given"}
    ]);
    assert!(NameGenerator::from_json(&c.to_string()).is_err());
    c = config();
    c["packs"]["river"]["forms"][0]["parts"] =
        json!(vec![json!({"kind":"literal","text":"a".repeat(64)}); 5]);
    assert!(NameGenerator::from_json(&c.to_string()).is_err());
}

#[test]
fn requests_and_provenance_are_checked_without_changing_existing_results() {
    let g = generator();
    let r = request(3, "river");
    let original = g.resolve(&r).unwrap();
    let mut invalid = r.clone();
    invalid.namespace.clear();
    assert!(g.resolve(&invalid).is_err());
    let mut forged = original.clone();
    forged.display.push('!');
    assert!(g.verify(&r, &forged).is_err());
    forged = original.clone();
    forged.subject = NameSubject::Character(PersonId(99));
    assert!(g.verify(&r, &forged).is_err());
    let persisted = serde_json::to_string(&original).unwrap();
    g.verify(&r, &serde_json::from_str(&persisted).unwrap())
        .unwrap();
    let mut changed = r.clone();
    changed.namespace = "other-save".into();
    // Scope is stored on the resolved label, shared by native/generated origins.
    assert_ne!(original.namespace, g.resolve(&changed).unwrap().namespace);
    assert!(g.verify(&changed, &original).is_err());
    let mut c = config();
    c["packs"]["river"]["lexicons"]["given"][0]["weight"] = json!(4);
    let changed_pack = NameGenerator::from_json(&c.to_string()).unwrap();
    assert!(
        changed_pack.verify(&r, &original).is_err(),
        "same revision must not conceal changed pack data"
    );
    c = config();
    c["packs"]["mononym"]["description"] = json!("Unrelated pack edit");
    assert_eq!(
        original,
        NameGenerator::from_json(&c.to_string())
            .unwrap()
            .resolve(&r)
            .unwrap()
    );
    assert_eq!(original, g.resolve(&r).unwrap());
}

#[test]
fn weights_are_effective_without_requiring_unique_person_names() {
    let g = generator();
    let names: Vec<_> = (0..2000)
        .map(|id| g.resolve(&request(id, "river")).unwrap().display)
        .collect();
    let mara = names
        .iter()
        .filter(|name| name.starts_with("Mara "))
        .count();
    assert!(
        (1350..1650).contains(&mara),
        "weighted sample was {mara}/2000"
    );
    assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), 4);
    // Real people can share a display name; PersonId, never a generated string,
    // is the identity. No unbounded uniqueness retry or order-dependent suffix.
}

#[test]
fn factions_share_the_mechanism_but_not_character_packs_or_identity() {
    let mut c = config();
    c["packs"]["factions"] = json!({
        "kind":"faction", "revision":1, "description":"Institution labels only",
        "lexicons":{
            "place":[{"text":"Northbank","weight":1}],
            "group":[{"text":"Civic Union","weight":1}]
        },
        "forms":[{"weight":1,"parts":[
            {"kind":"choice","lexicon":"place"},
            {"kind":"literal","text":" "},
            {"kind":"choice","lexicon":"group"}
        ]}]
    });
    let g = NameGenerator::from_json(&c.to_string()).unwrap();
    let mut r = request(7, "factions");
    assert!(
        g.resolve(&r).is_err(),
        "must not name a person using a faction pack"
    );
    r.subject = NameSubject::Faction(OrganizationId(7));
    let named = g.resolve(&r).unwrap();
    assert_eq!(named.display, "Northbank Civic Union");
    assert_eq!(named.subject, NameSubject::Faction(OrganizationId(7)));
    g.verify(&r, &named).unwrap();
    r.pack = Some("river".into());
    assert!(g.resolve(&r).is_err());
    r.native = Some(NativeName {
        display: "既存の組織".into(),
        source: "native-game".into(),
        reference: "faction:7".into(),
    });
    assert_eq!(g.resolve(&r).unwrap().display, "既存の組織");
    assert_eq!(g.resolve(&r).unwrap().subject, named.subject);
}

#[test]
fn all_builtin_packs_are_valid_varied_and_replayable() {
    let g = NameGenerator::built_in().unwrap();
    assert_eq!(g.config().packs.len(), 10);
    for (id, pack) in &g.config().packs {
        let mut names = BTreeSet::new();
        for number in 0..1000 {
            let mut r = request(number, id);
            if pack.kind == fde_host::naming::NameKind::Faction {
                r.subject = NameSubject::Faction(OrganizationId(number));
            }
            let resolved = g.resolve(&r).unwrap();
            assert_eq!(resolved.display.trim(), resolved.display);
            assert!(!resolved.display.contains("  "));
            assert!(resolved.display.chars().count() <= 256);
            assert!(!resolved.display.chars().any(char::is_control));
            g.verify(&r, &resolved).unwrap();
            names.insert(resolved.display);
        }
        assert!(
            names.len() > 200,
            "{id} has only {} observed names",
            names.len()
        );
    }
    let restored = NameGenerator::new(g.config().clone()).unwrap();
    assert_eq!(
        g.resolve(&request(23, "wasteland")),
        restored.resolve(&request(23, "wasteland"))
    );
}

#[test]
fn invalid_native_provenance_and_oversized_inputs_never_trigger_fallback() {
    let mut r = request(1, "river");
    for native in [
        NativeName {
            display: "Ada".into(),
            source: "".into(),
            reference: "42".into(),
        },
        NativeName {
            display: "Ada".into(),
            source: "game".into(),
            reference: "".into(),
        },
        NativeName {
            display: "a".repeat(1025),
            source: "game".into(),
            reference: "42".into(),
        },
    ] {
        r.native = Some(native);
        assert!(generator().resolve(&r).is_err());
    }
    assert!(NameGenerator::from_json(&" ".repeat(1_048_577)).is_err());
}

#[test]
fn algorithm_v1_pins_the_complete_generated_result() {
    let result = generator().resolve(&request(3, "river")).unwrap();
    assert_eq!(
        serde_json::to_value(result).unwrap(),
        json!({
            "namespace":"save-a/epoch-1",
            "subject":{"character":3},
            "display":"Mara Reed",
            "origin":{
                "kind":"generated", "algorithm_version":1,
                "config_revision":"test-1", "pack":"river", "pack_revision":1,
                "pack_fingerprint":"b0a340437abe5455", "world_seed":42011, "form_index":0
            }
        })
    );
}

#[test]
fn forms_are_weighted_and_maximum_integer_weights_do_not_overflow() {
    let mut c = config();
    let mut titled = c["packs"]["river"]["forms"][0].clone();
    titled["weight"] = json!(3);
    titled["parts"]
        .as_array_mut()
        .unwrap()
        .insert(0, json!({"kind":"literal","text":"Captain "}));
    c["packs"]["river"]["forms"]
        .as_array_mut()
        .unwrap()
        .push(titled);
    let g = NameGenerator::from_json(&c.to_string()).unwrap();
    let titled_count = (0..2000)
        .filter(|id| {
            g.resolve(&request(*id, "river"))
                .unwrap()
                .display
                .starts_with("Captain ")
        })
        .count();
    assert!(
        (1350..1650).contains(&titled_count),
        "weighted forms: {titled_count}/2000"
    );
    for form in c["packs"]["river"]["forms"].as_array_mut().unwrap() {
        form["weight"] = json!(u32::MAX);
    }
    for entries in c["packs"]["river"]["lexicons"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        for entry in entries.as_array_mut().unwrap() {
            entry["weight"] = json!(u32::MAX);
        }
    }
    let g = NameGenerator::from_json(&c.to_string()).unwrap();
    for id in 0..200 {
        let r = request(id, "river");
        g.verify(&r, &g.resolve(&r).unwrap()).unwrap();
    }
}

#[test]
fn configuration_collection_and_generated_length_limits_are_enforced() {
    let mut c = config();
    let pack = c["packs"]["river"].clone();
    c["packs"] = json!({});
    for number in 0..65 {
        c["packs"][format!("pack-{number}")] = pack.clone();
    }
    assert!(NameGenerator::from_json(&c.to_string()).is_err());
    c = config();
    let form = c["packs"]["river"]["forms"][0].clone();
    c["packs"]["river"]["forms"] = json!(vec![form; 65]);
    assert!(NameGenerator::from_json(&c.to_string()).is_err());
    c = config();
    c["packs"]["river"]["forms"][0]["parts"] =
        json!(vec![json!({"kind":"choice","lexicon":"given"}); 17]);
    assert!(NameGenerator::from_json(&c.to_string()).is_err());
    c = config();
    c["packs"]["river"]["lexicons"]["given"] = json!(
        (0..4097)
            .map(|id| { json!({"text":format!("Name{id}"), "weight":1}) })
            .collect::<Vec<_>>()
    );
    assert!(NameGenerator::from_json(&c.to_string()).is_err());
    c = config();
    c["packs"]["river"]["lexicons"] = json!({});
    c["packs"]["river"]["forms"][0]["parts"] =
        json!(vec![json!({"kind":"literal","text":"a".repeat(64)}); 4]);
    let g = NameGenerator::from_json(&c.to_string()).unwrap();
    assert_eq!(g.resolve(&request(1, "river")).unwrap().display.len(), 256);
    c["packs"]["river"]["forms"][0]["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"literal","text":"x"}));
    assert!(NameGenerator::from_json(&c.to_string()).is_err());
}
