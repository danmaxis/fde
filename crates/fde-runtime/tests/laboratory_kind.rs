//! The laboratory-kind marker: a validated record of which built-in fixture a
//! scenario was generated as. Reset, reseed and resize rebuild the SAME kind
//! (population and tuning preserved, derived fields rebuilt), never silently
//! substituting the standard laboratory. The standard laboratory and custom
//! scenarios keep their exact wire form.
use std::collections::BTreeMap;

use fde_core::economy::AccountId;
use fde_runtime::{
    LaboratoryKind, LaboratoryOptions, LaboratorySpace, Runtime, RuntimeError, Scenario,
};
use fde_types::{LocationId, PersonId, Quantity, ResourceId, Tick};

const POPULATION: usize = 6;

fn options(population: usize) -> LaboratoryOptions {
    LaboratoryOptions {
        population,
        household_size: 0,
    }
}

fn fuel_shortage(seed: u64, population: usize) -> Scenario {
    Scenario::fuel_shortage_laboratory(seed, options(population)).unwrap()
}

fn fde15(seed: u64, population: usize) -> Scenario {
    Scenario::fde15_laboratory(seed, options(population)).unwrap()
}

fn runtime_of(scenario: Scenario) -> Runtime {
    Runtime::new(scenario).unwrap()
}

fn stock(runtime: &Runtime, account: AccountId, resource: u64) -> Quantity {
    runtime.world().economy().accounts[&account]
        .balances
        .get(&ResourceId(resource))
        .map_or(Quantity::ZERO, |balance| balance.available)
}

/// Everything a reseed must preserve: factions by name and ID, their
/// memberships, and the absolute scarcity stocks of the first account.
#[derive(Debug, PartialEq)]
struct Shape {
    kind: LaboratoryKind,
    organizations: Vec<(u64, String)>,
    memberships: BTreeMap<PersonId, Option<fde_types::OrganizationId>>,
    fuel: Quantity,
    parts: Quantity,
    power: Quantity,
    population: usize,
}

fn shape(runtime: &Runtime) -> Shape {
    let account = runtime.scenario().accounts[0];
    Shape {
        kind: runtime.scenario().laboratory_kind,
        organizations: runtime
            .world()
            .institutions()
            .organizations
            .values()
            .map(|organization| (organization.id.0, organization.name.clone()))
            .collect(),
        memberships: runtime
            .world()
            .people()
            .iter()
            .map(|(id, person)| (*id, person.relations.membership))
            .collect(),
        fuel: stock(runtime, account, 3),
        parts: stock(runtime, account, 4),
        power: stock(runtime, account, 5),
        population: runtime.world().people().len(),
    }
}

#[test]
fn the_standard_laboratory_keeps_its_exact_wire_form() {
    let scenario = Scenario::laboratory(7).unwrap();
    assert_eq!(scenario.laboratory_kind, LaboratoryKind::Standard);
    let json = serde_json::to_string(&scenario).unwrap();
    assert!(
        !json.contains("laboratory_kind"),
        "the standard kind must not appear on the wire"
    );
    let back: Scenario = serde_json::from_str(&json).unwrap();
    assert_eq!(back, scenario);
    // A scenario saved before the marker existed has no such key.
    assert_eq!(back.laboratory_kind, LaboratoryKind::default());
}

#[test]
fn scarcity_kinds_are_recorded_on_the_wire_and_round_trip() {
    for (scenario, name) in [
        (fuel_shortage(3, POPULATION), "fuel_shortage"),
        (fde15(3, POPULATION), "fde15"),
    ] {
        let json = serde_json::to_string(&scenario).unwrap();
        assert!(
            json.contains(&format!("\"laboratory_kind\":\"{name}\"")),
            "{name} missing from {}",
            &json[json.len().saturating_sub(300)..]
        );
        let back: Scenario = serde_json::from_str(&json).unwrap();
        assert_eq!(back, scenario);
    }
}

#[test]
fn the_constructors_record_their_kind() {
    assert_eq!(
        Scenario::laboratory(1).unwrap().laboratory_kind,
        LaboratoryKind::Standard
    );
    assert_eq!(
        fuel_shortage(1, 3).laboratory_kind,
        LaboratoryKind::FuelShortage
    );
    assert_eq!(fde15(1, 5).laboratory_kind, LaboratoryKind::Fde15);
}

#[test]
fn a_kind_that_does_not_match_what_was_generated_is_rejected() {
    let claims = |mut scenario: Scenario, kind| {
        scenario.laboratory_kind = kind;
        Runtime::new(scenario).err()
    };
    let invalid = Some(RuntimeError::InvalidScenario);
    // A scarcity fixture relabelled as another kind, or as standard.
    assert_eq!(
        claims(fuel_shortage(1, 5), LaboratoryKind::Standard),
        invalid
    );
    assert_eq!(claims(fuel_shortage(1, 5), LaboratoryKind::Fde15), invalid);
    assert_eq!(claims(fde15(1, 5), LaboratoryKind::Standard), invalid);
    assert_eq!(claims(fde15(1, 5), LaboratoryKind::FuelShortage), invalid);
    // The standard laboratory claiming a scarcity kind.
    assert_eq!(
        claims(
            Scenario::laboratory(1).unwrap(),
            LaboratoryKind::FuelShortage
        ),
        invalid
    );
    assert_eq!(
        claims(Scenario::laboratory(1).unwrap(), LaboratoryKind::Fde15),
        invalid
    );
}

#[test]
fn a_custom_scenario_cannot_claim_a_scarcity_kind() {
    for kind in [LaboratoryKind::FuelShortage, LaboratoryKind::Fde15] {
        let mut custom = fuel_shortage(1, 5);
        custom.laboratory = false;
        custom.laboratory_options = None;
        custom.laboratory_kind = kind;
        assert_eq!(
            Runtime::new(custom).err(),
            Some(RuntimeError::InvalidScenario)
        );
    }
}

#[test]
fn an_integrated_scenario_accepts_only_its_declared_logical_places() {
    // The connected form is accepted and round-trips through the runtime.
    let spatial =
        Scenario::laboratory_of_kind(LaboratoryKind::Fde15, 1, options(5), Some(fde15_space(5)))
            .unwrap();
    assert!(spatial.laboratory_space.is_some());
    Runtime::new(spatial).unwrap();
    for foreign in [
        LaboratorySpace {
            source: "host".into(),
            market: None,
            locations: BTreeMap::new(),
        },
        LaboratorySpace {
            source: "host".into(),
            market: Some(LocationId(900)),
            locations: fde15_space(5).locations,
        },
        LaboratorySpace {
            source: "host".into(),
            market: Some(LocationId(2)),
            locations: BTreeMap::from([(PersonId(1), LocationId(99))]),
        },
    ] {
        assert_eq!(
            Scenario::laboratory_of_kind(LaboratoryKind::Fde15, 1, options(5), Some(foreign)).err(),
            Some(RuntimeError::InvalidScenario)
        );
    }
}

fn assert_reset_rebuilds_the_same_kind(scenario: Scenario, kind: LaboratoryKind) {
    let mut runtime = runtime_of(scenario);
    let before = shape(&runtime);
    runtime.step_n(2).unwrap();
    assert_ne!(shape(&runtime), before, "the run consumed absolute stock");
    let epoch = runtime.epoch();
    let seed = runtime.scenario().seed;
    assert_eq!(before.kind, kind);

    runtime.reset(seed + 1).unwrap();

    let after = shape(&runtime);
    assert_eq!(
        after, before,
        "same kind, factions, cast and absolute stocks"
    );
    assert_eq!(runtime.scenario().seed, seed + 1);
    assert_eq!(runtime.epoch(), epoch + 1, "a fresh epoch");
    assert_eq!(runtime.world().tick(), Tick::ZERO, "a fresh world");

    // Save/load and continuation after the reset are equal.
    let saved = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&saved).unwrap();
    assert_eq!(loaded.save_json().unwrap(), saved);
    assert_eq!(loaded.scenario().laboratory_kind, kind);
    let from_runtime = runtime.step_n(5).unwrap();
    let from_loaded = loaded.step_n(5).unwrap();
    assert_eq!(from_runtime, from_loaded);
    assert_eq!(runtime.state_hash().unwrap(), loaded.state_hash().unwrap());
}

#[test]
fn a_fuel_shortage_reset_with_another_seed_rebuilds_the_same_kind() {
    assert_reset_rebuilds_the_same_kind(
        fuel_shortage(19, POPULATION),
        LaboratoryKind::FuelShortage,
    );
}

#[test]
fn an_integrated_reset_with_another_seed_rebuilds_the_same_kind() {
    assert_reset_rebuilds_the_same_kind(fde15(1517, POPULATION), LaboratoryKind::Fde15);
}

#[test]
fn the_standard_reset_is_still_the_standard_laboratory() {
    let mut runtime = runtime_of(Scenario::laboratory_with_options(5, options(4)).unwrap());
    runtime.reset(6).unwrap();
    assert_eq!(runtime.scenario().laboratory_kind, LaboratoryKind::Standard);
    assert_eq!(runtime.world().people().len(), 4);
}

#[test]
fn a_reset_preserves_declared_tuning() {
    for scenario in [fuel_shortage(2, POPULATION), fde15(2, POPULATION)] {
        let mut tuned = scenario;
        tuned.config.max_step_n = 77;
        let mut runtime = runtime_of(tuned);
        runtime.reset(3).unwrap();
        assert_eq!(runtime.scenario().config.max_step_n, 77);
        assert_eq!(runtime.scenario().config.production.len(), 1);
        assert_eq!(runtime.scenario().config.maintenance.len(), 1);
    }
}

#[test]
fn a_resize_rebuilds_the_same_kind_with_absolute_stocks_and_scaled_derived_fields() {
    for (scenario, kind, larger) in [
        (fuel_shortage(2, 4), LaboratoryKind::FuelShortage, 9usize),
        (fde15(2, 6), LaboratoryKind::Fde15, 11usize),
    ] {
        let mut runtime = runtime_of(scenario);
        let before = shape(&runtime);
        runtime.reset_laboratory(9, larger).unwrap();
        let after = shape(&runtime);
        assert_eq!(after.kind, kind);
        assert_eq!(after.population, larger);
        assert_eq!(runtime.scenario().config.actors.len(), larger);
        assert_eq!(after.organizations, before.organizations);
        assert_eq!(
            (after.fuel, after.parts, after.power),
            (before.fuel, before.parts, before.power),
            "scarcity stocks are absolute and never scaled with population"
        );
        let saved = runtime.save_json().unwrap();
        let mut loaded = Runtime::load_json(&saved).unwrap();
        assert_eq!(runtime.step_n(4).unwrap(), loaded.step_n(4).unwrap());
    }
}

#[test]
fn an_integrated_resize_below_its_cast_is_a_typed_error_and_changes_nothing() {
    let mut runtime = runtime_of(fde15(4, 8));
    let before = runtime.save_json().unwrap();
    for population in [1usize, 4] {
        assert_eq!(
            runtime.reset_laboratory(5, population),
            Err(RuntimeError::InvalidScenario)
        );
    }
    assert_eq!(runtime.save_json().unwrap(), before);
    // The minimum itself is accepted.
    runtime.reset_laboratory(5, 5).unwrap();
    assert_eq!(runtime.scenario().laboratory_kind, LaboratoryKind::Fde15);
}

fn space(population: u64) -> LaboratorySpace {
    LaboratorySpace {
        source: "host".into(),
        market: Some(LocationId(900)),
        locations: (1..=population)
            .map(|id| (PersonId(id), LocationId(100 + id)))
            .collect(),
    }
}

fn fde15_space(population: u64) -> LaboratorySpace {
    LaboratorySpace {
        source: "generated.v1".into(),
        market: Some(LocationId(2)),
        locations: (1..=population)
            .map(|id| {
                let site = match id {
                    1 | 2 => 1,
                    4 => 3,
                    _ => 2,
                };
                (PersonId(id), LocationId(site))
            })
            .collect(),
    }
}

#[test]
fn an_integrated_spatial_resize_keeps_its_places_or_refuses_a_foreign_space() {
    let mut scenario = fde15(4, 8);
    scenario.config.activity_mapping.insert(
        fde_core::people::ActionKind::Work,
        fde_core::people::ActivityKind::Sheltered,
    );
    let mut runtime = runtime_of(scenario);
    runtime
        .reset_laboratory_with_space(5, 8, fde15_space(8))
        .unwrap();
    assert_eq!(runtime.scenario().laboratory_kind, LaboratoryKind::Fde15);
    assert_eq!(runtime.scenario().laboratory_space, Some(fde15_space(8)));
    assert_eq!(
        runtime.scenario().config.activity_mapping[&fde_core::people::ActionKind::Work],
        fde_core::people::ActivityKind::Sheltered
    );
    for kind in [
        fde_core::people::ActionKind::SeekSafety,
        fde_core::people::ActionKind::Comfort,
        fde_core::people::ActionKind::Wellbeing,
    ] {
        assert!(
            runtime
                .scenario()
                .config
                .activity_mapping
                .contains_key(&kind)
        );
    }
    let before = runtime.save_json().unwrap();
    assert_eq!(
        runtime.reset_laboratory_with_space(6, 8, space(8)),
        Err(RuntimeError::InvalidScenario)
    );
    assert_eq!(runtime.save_json().unwrap(), before);
    assert_eq!(runtime.scenario().laboratory_kind, LaboratoryKind::Fde15);
}

#[test]
fn a_fuel_shortage_keeps_its_kind_in_a_spatial_resize() {
    let mut runtime = runtime_of(fuel_shortage(4, 3));
    runtime.reset_laboratory_with_space(5, 5, space(5)).unwrap();
    assert_eq!(
        runtime.scenario().laboratory_kind,
        LaboratoryKind::FuelShortage
    );
    assert!(runtime.scenario().laboratory_space.is_some());
    assert_eq!(runtime.scenario().config.production.len(), 1);
    let saved = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&saved).unwrap();
    assert_eq!(runtime.step_n(4).unwrap(), loaded.step_n(4).unwrap());
}
