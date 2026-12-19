//! O3: the state hash must not change when the hash view stops converting the
//! World `Value` a second time. The expected digests below were recorded by
//! running this test once on the code BEFORE the change.
use fde_runtime::{LaboratoryKind, LaboratoryOptions, Runtime, Scenario, TravelPolicy};

fn worlds() -> Vec<(&'static str, Scenario)> {
    let plain = Scenario::laboratory(42).unwrap();
    let mut travel = plain.clone();
    travel.config.travel = Some(TravelPolicy::default());
    let factions = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeFactions,
        42,
        LaboratoryOptions::default(),
        None,
    )
    .unwrap();
    vec![("plain", plain), ("travel", travel), ("factions", factions)]
}

const EXPECTED: [(&str, &str, &str); 3] = [
    (
        "plain",
        "a7d50318c57c9eb41279ad8785a3d35b79b3dffec4c48622572ae1bd93e3c777",
        "f3cc90f81a458396e1e7d7692f4b6aac0d7d462fdafd29d20d52524bb26d6eea",
    ),
    (
        "travel",
        "15dd3e68752e9c9f8a6708e610cec331060f007109d6726120743e10c214d538",
        "39252325f762766f372c6e2b7466ea52f871565b9608f8902a09b8b6b5cd2212",
    ),
    (
        "factions",
        "dce076bef2c9038031020a16a5b390a08ed9f81f3af34c9fbc5e3d621380ebc5",
        "b071872d7a802ec9e07709a7b14373cea0f823468573348447249eceaeef22e5",
    ),
];

#[test]
fn state_hashes_are_the_ones_recorded_before_the_change() {
    for ((name, scenario), (expected_name, at_zero, after)) in worlds().into_iter().zip(EXPECTED) {
        assert_eq!(name, expected_name);
        let mut runtime = Runtime::new(scenario).unwrap();
        assert_eq!(runtime.state_hash().unwrap(), at_zero, "{name} at tick 0");
        let last = runtime.step_n(6).unwrap();
        assert_eq!(runtime.state_hash().unwrap(), after, "{name} after 6 ticks");
        // The streaming per-tick hash is the same digest.
        assert_eq!(last.last().unwrap().state_hash, after, "{name} streamed");
    }
}
