//! Runtime-owned laboratory-kind reset: a validated switch between the built-in
//! fixtures that behaves like any other reset (epoch increments, profiler
//! window and execution limits kept, history rebuilt) and never half-applies a
//! rejected kind. The runtime, not the host, decides whether a kind can carry
//! the host's space.
use std::collections::BTreeSet;

use fde_profiler::ProfilerConfig;
use fde_runtime::{
    ExecutionLimits, LaboratoryKind, LaboratoryOptions, LaboratorySpace, Runtime, RuntimeError,
    Scenario,
};
use fde_types::{LocationId, PersonId};
use serde_json::Value;

const SEED: u64 = 42011;
const POPULATION: usize = 6;

fn options(population: usize) -> LaboratoryOptions {
    LaboratoryOptions {
        population,
        household_size: 0,
    }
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

/// Every leaf path whose value differs, so a test can name the exact fields
/// instead of asserting a blanket inequality.
fn differing_paths(left: &Value, right: &Value) -> Vec<String> {
    fn walk(path: &str, left: &Value, right: &Value, out: &mut Vec<String>) {
        match (left, right) {
            (Value::Object(left), Value::Object(right)) => {
                let keys: BTreeSet<&String> = left.keys().chain(right.keys()).collect();
                for key in keys {
                    walk(
                        &format!("{path}/{}", key.replace('~', "~0").replace('/', "~1")),
                        left.get(key).unwrap_or(&Value::Null),
                        right.get(key).unwrap_or(&Value::Null),
                        out,
                    );
                }
            }
            (Value::Array(left), Value::Array(right)) => {
                for index in 0..left.len().max(right.len()) {
                    walk(
                        &format!("{path}/{index}"),
                        left.get(index).unwrap_or(&Value::Null),
                        right.get(index).unwrap_or(&Value::Null),
                        out,
                    );
                }
            }
            _ if left != right => out.push(path.into()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk("", left, right, &mut out);
    out
}

fn save(runtime: &Runtime) -> Value {
    serde_json::from_str(&runtime.save_json().unwrap()).unwrap()
}

#[test]
fn the_epoch_is_monotonic_across_standard_fde15_fuel_shortage_and_back() {
    let mut runtime =
        Runtime::new(Scenario::laboratory_with_options(SEED, options(POPULATION)).unwrap())
            .unwrap();
    assert_eq!(runtime.epoch(), 0);
    assert_eq!(
        runtime.scenario().laboratory_kind,
        LaboratoryKind::Standard,
        "the standard laboratory starts the sequence"
    );
    let sequence = [
        (LaboratoryKind::Fde15, 1),
        (LaboratoryKind::FuelShortage, 2),
        (LaboratoryKind::Standard, 3),
    ];
    for (kind, expected_epoch) in sequence {
        runtime
            .reset_laboratory_kind(kind, SEED + expected_epoch, POPULATION, None)
            .unwrap();
        assert_eq!(runtime.epoch(), expected_epoch, "{kind:?} switch");
        assert_eq!(runtime.scenario().laboratory_kind, kind);
        assert_eq!(runtime.world().tick().get(), 0, "{kind:?} starts at zero");
    }
    // A switch increments the epoch exactly once, exactly like a same-kind reset.
    runtime.reset(SEED).unwrap();
    assert_eq!(runtime.epoch(), 4);
    // Returning to the standard kind really rebuilt the standard laboratory.
    assert_eq!(runtime.scenario().laboratory_kind, LaboratoryKind::Standard);
    assert!(
        !runtime
            .scenario()
            .world
            .economy()
            .catalogue
            .resources
            .iter()
            .any(|resource| resource.id.0 == 3),
        "the standard laboratory has no scarcity catalogue"
    );
}

#[test]
fn a_kind_switch_equals_a_fresh_fixture_except_the_epoch() {
    let mut runtime =
        Runtime::new(Scenario::laboratory_with_options(7, options(8)).unwrap()).unwrap();
    runtime.step_n(2).unwrap();
    assert!(
        !runtime.events().is_empty(),
        "history exists before the switch"
    );
    // Non-spatial standard to the integrated fixture.
    runtime
        .reset_laboratory_kind(LaboratoryKind::Fde15, 11, 8, None)
        .unwrap();
    assert_eq!(runtime.epoch(), 1);
    let fresh = Runtime::new(
        Scenario::laboratory_of_kind(LaboratoryKind::Fde15, 11, options(8), None).unwrap(),
    )
    .unwrap();
    assert_eq!(
        fresh.epoch(),
        0,
        "a fresh runtime starts at the initial epoch"
    );
    // The switch cleared the old kind's history and derived fields.
    assert!(runtime.events().is_empty());
    assert!(runtime.input_log().is_empty());
    assert_eq!(runtime.state_version(), 0);
    // The domain state and every non-identity field equal a freshly built
    // fixture of that kind: only the epoch differs, and the hash excludes it.
    assert_eq!(
        differing_paths(&save(&runtime), &save(&fresh)),
        vec!["/canonical/epoch".to_string()],
        "the exact fields that differ from a fresh fixture"
    );
    assert_eq!(runtime.state_hash().unwrap(), fresh.state_hash().unwrap());

    // A spatial standard laboratory switches to a spatial scarcity fixture, and
    // the same comparison holds: only the epoch differs.
    let mut spatial = Runtime::new(
        Scenario::laboratory_with_space(21, options(POPULATION), space(POPULATION as u64)).unwrap(),
    )
    .unwrap();
    spatial.step().unwrap();
    spatial
        .reset_laboratory_kind(
            LaboratoryKind::FuelShortage,
            22,
            POPULATION,
            Some(space(POPULATION as u64)),
        )
        .unwrap();
    assert_eq!(spatial.epoch(), 1);
    assert!(spatial.scenario().laboratory_space.is_some());
    let fresh = Runtime::new(
        Scenario::laboratory_of_kind(
            LaboratoryKind::FuelShortage,
            22,
            options(POPULATION),
            Some(space(POPULATION as u64)),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        differing_paths(&save(&spatial), &save(&fresh)),
        vec!["/canonical/epoch".to_string()]
    );
}

#[test]
fn rejected_kind_switches_are_byte_identical() {
    let mut runtime =
        Runtime::new(Scenario::laboratory_with_options(SEED, options(POPULATION)).unwrap())
            .unwrap();
    runtime.step_n(2).unwrap();
    // FDE-15 declares no host space: the runtime, not the host, refuses it.
    let before = runtime.save_json().unwrap();
    assert_eq!(
        runtime
            .reset_laboratory_kind(
                LaboratoryKind::Fde15,
                SEED,
                POPULATION,
                Some(space(POPULATION as u64)),
            )
            .err(),
        Some(RuntimeError::InvalidScenario)
    );
    // FDE-15 below its minimum cast.
    assert_eq!(
        runtime
            .reset_laboratory_kind(LaboratoryKind::Fde15, SEED, 4, None)
            .err(),
        Some(RuntimeError::InvalidScenario)
    );
    // A space that names a person outside the requested population.
    assert_eq!(
        runtime
            .reset_laboratory_kind(
                LaboratoryKind::FuelShortage,
                SEED,
                POPULATION,
                Some(space(POPULATION as u64 + 1)),
            )
            .err(),
        Some(RuntimeError::InvalidScenario)
    );
    assert_eq!(runtime.save_json().unwrap(), before);
    assert_eq!(runtime.epoch(), 0);

    // Execution limits survive a kind reset, so a population above the ceiling
    // is refused with the same state intact, even when a matching space is
    // supplied.
    let mut limited = Runtime::new_with_limits(
        Scenario::laboratory_with_options(SEED, options(POPULATION)).unwrap(),
        ExecutionLimits {
            max_people: Some(POPULATION),
            max_automated_actors: None,
        },
    )
    .unwrap();
    limited.step().unwrap();
    let before = limited.save_json().unwrap();
    assert_eq!(
        limited
            .reset_laboratory_kind(
                LaboratoryKind::FuelShortage,
                SEED,
                POPULATION + 1,
                Some(space(POPULATION as u64 + 1)),
            )
            .err(),
        Some(RuntimeError::LimitExceeded)
    );
    assert_eq!(limited.save_json().unwrap(), before);
    // The same ceiling still admits the switch at its maximum population.
    limited
        .reset_laboratory_kind(LaboratoryKind::FuelShortage, SEED, POPULATION, None)
        .unwrap();
    assert_eq!(limited.epoch(), 1);
}

#[test]
fn a_save_after_a_kind_switch_loads_and_continues_equally() {
    let mut runtime =
        Runtime::new(Scenario::laboratory_with_options(31, options(POPULATION)).unwrap()).unwrap();
    runtime.step_n(2).unwrap();
    runtime
        .reset_laboratory_kind(LaboratoryKind::DailyLife, 32, POPULATION, None)
        .unwrap();
    runtime.step_n(2).unwrap();
    let saved = runtime.save_json().unwrap();
    let mut loaded = Runtime::load_json(&saved).unwrap();
    assert_eq!(loaded.epoch(), runtime.epoch());
    assert_eq!(loaded.scenario().laboratory_kind, LaboratoryKind::DailyLife);
    assert_eq!(loaded.save_json().unwrap(), saved);
    for _ in 0..3 {
        assert_eq!(runtime.step().unwrap(), loaded.step().unwrap());
    }
    assert_eq!(runtime.save_json().unwrap(), loaded.save_json().unwrap());
    assert_eq!(runtime.state_hash().unwrap(), loaded.state_hash().unwrap());
    // A loaded runtime continues the same epoch sequence.
    runtime.reset(33).unwrap();
    assert_eq!(runtime.epoch(), 2);
}

#[test]
fn a_kind_switch_keeps_the_profiler_configuration_and_its_samples() {
    let mut runtime =
        Runtime::new(Scenario::laboratory_with_options(SEED, options(POPULATION)).unwrap())
            .unwrap();
    runtime
        .configure_profiler(ProfilerConfig {
            enabled: true,
            capacity: 32,
            process_metrics: false,
        })
        .unwrap();
    runtime.step_n(2).unwrap();
    let before = runtime.profile_snapshot();
    assert!(before.enabled && !before.process_metrics);
    assert!(before.retained > 0, "samples collected before the switch");
    runtime
        .reset_laboratory_kind(LaboratoryKind::DailyLife, SEED + 1, POPULATION, None)
        .unwrap();
    let after = runtime.profile_snapshot();
    assert!(after.enabled && !after.process_metrics);
    assert!(after.process.is_none(), "sampling stays opt-in");
    assert_eq!(
        after.retained, before.retained,
        "a kind switch keeps the profiler window, like a same-kind reset"
    );
    // The profiler is diagnostic only: it never enters canonical state.
    assert_eq!(runtime.epoch(), 1);
    assert_eq!(
        Runtime::load_json(&runtime.save_json().unwrap())
            .unwrap()
            .epoch(),
        1
    );
}

#[test]
fn the_kind_constructor_reuses_the_runtime_validation() {
    // Success for the kinds the runtime can build, with and without a space.
    for kind in [
        LaboratoryKind::Standard,
        LaboratoryKind::FuelShortage,
        LaboratoryKind::Fde15,
        LaboratoryKind::DailyLife,
    ] {
        let scenario = Scenario::laboratory_of_kind(kind, SEED, options(POPULATION), None).unwrap();
        assert_eq!(scenario.laboratory_kind, kind);
        Runtime::new(scenario).unwrap();
    }
    for kind in [LaboratoryKind::Standard, LaboratoryKind::FuelShortage] {
        let scenario = Scenario::laboratory_of_kind(
            kind,
            SEED,
            options(POPULATION),
            Some(space(POPULATION as u64)),
        )
        .unwrap();
        assert!(scenario.laboratory_space.is_some());
        assert_eq!(scenario.laboratory_kind, kind);
    }
    // An unsupported space is the runtime's typed error, not a host pre-check.
    assert_eq!(
        Scenario::laboratory_of_kind(
            LaboratoryKind::Fde15,
            SEED,
            options(POPULATION),
            Some(space(POPULATION as u64)),
        )
        .err(),
        Some(RuntimeError::InvalidScenario)
    );
    // A space describing more people than the population is invalid too.
    assert_eq!(
        Scenario::laboratory_of_kind(
            LaboratoryKind::Standard,
            SEED,
            options(POPULATION),
            Some(space(POPULATION as u64 + 1)),
        )
        .err(),
        Some(RuntimeError::InvalidScenario)
    );
    // A non-laboratory runtime cannot be reset to a laboratory kind.
    let custom = {
        let mut scenario = Scenario::laboratory(SEED).unwrap();
        scenario.laboratory = false;
        scenario.laboratory_options = None;
        scenario
    };
    let mut custom = Runtime::new(custom).unwrap();
    let before = custom.save_json().unwrap();
    assert_eq!(
        custom
            .reset_laboratory_kind(LaboratoryKind::Standard, SEED, POPULATION, None)
            .err(),
        Some(RuntimeError::InvalidScenario)
    );
    assert_eq!(custom.save_json().unwrap(), before);
}

#[test]
fn daily_life_has_a_stable_wire_kind_and_rebuilds_as_daily_life() {
    assert_eq!(
        serde_json::to_string(&LaboratoryKind::DailyLife).unwrap(),
        "\"daily_life\""
    );
    let scenario =
        Scenario::laboratory_of_kind(LaboratoryKind::DailyLife, SEED, options(POPULATION), None)
            .unwrap();
    let mut runtime = Runtime::new(scenario).unwrap();
    runtime
        .reset_laboratory_kind(LaboratoryKind::DailyLife, SEED + 1, POPULATION, None)
        .unwrap();
    assert_eq!(
        runtime.scenario().laboratory_kind,
        LaboratoryKind::DailyLife
    );
}

#[test]
fn daily_life_keeps_legacy_account_ids_and_redistributes_openings_without_minting() {
    use fde_core::economy::{AccountOwner, StockLocation};
    use fde_types::{OrganizationId, ResourceId};

    let locations = (1..=u64::try_from(POPULATION).unwrap())
        .map(|person| {
            let site = match person {
                1 | 2 => 1,
                4 => 3,
                _ => 2,
            };
            (PersonId(person), LocationId(site))
        })
        .collect();
    let space = LaboratorySpace {
        source: "daily-life-test".into(),
        market: Some(LocationId(2)),
        locations,
    };
    let daily = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLife,
        SEED,
        options(POPULATION),
        Some(space.clone()),
    )
    .unwrap();
    let old = Scenario::fde15_laboratory_with_space(SEED, options(POPULATION), space).unwrap();
    let nonspatial = Scenario::fde15_laboratory(SEED, options(POPULATION)).unwrap();
    assert_eq!(daily.accounts[0].0, 1);
    assert_eq!(daily.accounts[1].0, 2);
    assert_eq!(daily.accounts[2].0, 3);
    for (offset, person) in daily.world.people().keys().enumerate() {
        assert_eq!(
            daily.accounts[3 + offset].0,
            u64::try_from(offset + 4).unwrap()
        );
        assert_eq!(daily.accounts[3 + offset], old.accounts[3 + offset]);
        assert_eq!(
            daily.world.current_position(*person),
            old.world.current_position(*person)
        );
    }
    let escrow_index = 3 + POPULATION;
    assert_eq!(
        daily.accounts[escrow_index].0,
        u64::try_from(POPULATION + 4).unwrap(),
        "the escrow keeps its historical ID n + 4"
    );
    let legacy_prefix = 3 + POPULATION + 1 + 2 * POPULATION;
    assert_eq!(
        &daily.accounts[..legacy_prefix],
        &old.accounts[..legacy_prefix],
        "existing faction, person, escrow and travel-wallet account IDs stay fixed"
    );
    assert_eq!(
        daily.world.economy().accounts[&daily.accounts[legacy_prefix]].location,
        Some(StockLocation(1)),
        "the generator-site account is appended after legacy accounts"
    );
    assert_eq!(
        daily.world.economy().accounts[&daily.accounts[legacy_prefix + 1]].location,
        Some(StockLocation(3)),
        "the court-site account is appended after legacy accounts"
    );
    for resource in [ResourceId(1), ResourceId(2)] {
        let total = |scenario: &Scenario| {
            scenario
                .world
                .economy()
                .accounts
                .values()
                .map(|account| {
                    account.balances.get(&resource).map_or(0, |balance| {
                        balance.available.scaled()
                            + balance.reserved.scaled()
                            + balance.in_transit.scaled()
                            + balance.inaccessible.scaled()
                    })
                })
                .sum::<i64>()
        };
        let spatial_escrow = if resource == ResourceId(1) { 16_000 } else { 0 };
        assert_eq!(
            total(&daily),
            total(&nonspatial) + spatial_escrow,
            "resource {resource:?} preserves all original opening quantities"
        );
        assert_eq!(total(&daily), total(&old), "resource {resource:?}");
    }
    for site in [1, 2, 3] {
        assert!(
            daily.world.economy().accounts.values().any(|account| {
                account.owner == AccountOwner::Organization(OrganizationId(2))
                    && account.location == Some(StockLocation(site))
                    && (site == 2 || account.id != daily.accounts[1])
                    && account
                        .balances
                        .get(&ResourceId(1))
                        .is_some_and(|b| b.available > fde_types::Quantity::ZERO)
                    && account
                        .balances
                        .get(&ResourceId(2))
                        .is_some_and(|b| b.available > fde_types::Quantity::ZERO)
            }),
            "site {site} needs an explicitly stocked local seller/employer"
        );
    }
    let mut runtime = Runtime::new(daily.clone()).unwrap();
    runtime
        .reset_laboratory_kind(
            LaboratoryKind::DailyLife,
            SEED + 4,
            POPULATION,
            Some(LaboratorySpace {
                source: "daily-life-test".into(),
                market: Some(LocationId(2)),
                locations: (1..=u64::try_from(POPULATION).unwrap())
                    .map(|person| {
                        let site = match person {
                            1 | 2 => 1,
                            4 => 3,
                            _ => 2,
                        };
                        (PersonId(person), LocationId(site))
                    })
                    .collect(),
            }),
        )
        .unwrap();
    assert_eq!(
        runtime.scenario().laboratory_kind,
        LaboratoryKind::DailyLife
    );
    let loaded = Runtime::load_json(&runtime.save_json().unwrap()).unwrap();
    assert_eq!(loaded.state_hash(), runtime.state_hash());
}
