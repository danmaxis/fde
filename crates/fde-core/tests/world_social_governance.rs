use fde_core::{
    economy::{AccountId, AccountOwner, Economy},
    institutions::{
        AuthorizationRequest, GovernancePolicy, Institutions, LifecycleMode, Organization,
    },
    justice::{Justice, LegalProfile},
    people::{ActionTemplateConfig, DecisionConfig, Individual, ReputationCause, ReputationChange},
    resources::{Catalogue, ResourceDefinition},
    world::{
        InternalGroupFormationRequest, OrganizationSplitRequest, SocialCommand, SocialInput,
        SplitHoldings, SplitOutcome, World,
    },
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use std::collections::BTreeMap;

const O: OrganizationId = OrganizationId(1);
const P: PersonId = PersonId(1);

fn fixture(charismatic: bool) -> (World, AccountId) {
    fixture_with_mode(charismatic, LifecycleMode::InternalOnly)
}

fn fixture_with_mode(charismatic: bool, mode: LifecycleMode) -> (World, AccountId) {
    let governance = if charismatic {
        GovernancePolicy::Charismatic {
            leader: P,
            minimum_support: 40,
        }
    } else {
        GovernancePolicy::Decentralized { local_limit: 1 }
    };
    let mut org = Organization::new(O, "parent", governance).unwrap();
    org.set_lifecycle_mode(mode);
    org.capacities.push(("operating".into(), 2));
    let mut people = BTreeMap::new();
    for n in 1..=3 {
        let id = PersonId(n);
        org.add_member(id, Tick::ZERO).unwrap();
        let mut p = Individual::new(id, format!("p{n}"));
        p.relations.membership = Some(O);
        people.insert(id, p);
    }
    let mut catalogue = Catalogue::new(1);
    let mut resource = ResourceDefinition::stock(ResourceId(1), "stock", "goods", "unit");
    resource.transferable = true;
    catalogue.insert(resource).unwrap();
    let mut economy = Economy::new(catalogue);
    let account = economy
        .create_account(AccountOwner::Organization(O), None)
        .unwrap();
    economy
        .initialize(
            account,
            ResourceId(1),
            Quantity::from_scaled(10).unwrap(),
            "seed",
        )
        .unwrap();
    (
        World::new(
            Tick::ZERO,
            people,
            economy,
            Institutions::new([org]).unwrap(),
            Justice::new(LegalProfile::default()).unwrap(),
            ActionTemplateConfig {
                version: 1,
                templates: vec![],
            },
            DecisionConfig::default(),
        )
        .unwrap(),
        account,
    )
}

fn adjust(w: &mut World, id: &str, delta: i16) {
    w.apply_social(SocialInput {
        input_id: id.into(),
        observed_at: w.tick(),
        source: "host".into(),
        proof: "perceived evidence".into(),
        command: SocialCommand::AdjustReputation {
            person: P,
            audience: O,
            delta,
            cause: ReputationCause::Evidence,
            source_person: PersonId(3),
            confidence: 80,
        },
    })
    .unwrap();
}

fn authorization(tick: Tick) -> AuthorizationRequest {
    AuthorizationRequest {
        actor: P,
        local_scope: true,
        amount: 0,
        tick,
        votes: vec![],
    }
}

fn group(w: &World, id: u64) -> InternalGroupFormationRequest {
    InternalGroupFormationRequest {
        parent: O,
        id,
        name: format!("group{id}"),
        leader: P,
        members: vec![P, PersonId(2)],
        authorization: authorization(w.tick()),
        tick: w.tick(),
    }
}

fn split(w: &World, account: AccountId) -> OrganizationSplitRequest {
    OrganizationSplitRequest {
        source: O,
        target: OrganizationId(2),
        name: "split".into(),
        target_governance: GovernancePolicy::Decentralized { local_limit: 1 },
        target_office_id: None,
        leader: P,
        members: vec![P, PersonId(2)],
        accounts: vec![account],
        offices: vec![],
        authorization: authorization(w.tick()),
        tick: w.tick(),
    }
}

#[test]
fn group_support_and_charismatic_authority_are_frozen_at_exact_phase() {
    for next_tick in [false, true] {
        for charismatic in [false, true] {
            let (mut w, _) = fixture(charismatic);
            let r = w.create_internal_group(group(&w, 1)).unwrap();
            assert_eq!(r.support, 50);
            if next_tick {
                w.set_tick(Tick::new(1)).unwrap();
            }
            adjust(&mut w, "lower", -80);
            w.validate().unwrap();
            assert_eq!(
                serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
                w
            );
            let new = w.create_internal_group(group(&w, 2));
            if charismatic {
                assert!(new.is_err());
            } else {
                assert_eq!(new.unwrap().support, 10);
            }
        }
    }
}

#[test]
fn older_group_cannot_borrow_future_support_even_with_resealed_receipt() {
    // Historical bootstrap entries are not mutation authority either: exact
    // imported score -20 means support 40, never its older neutral value 50.
    let (base, _) = fixture(false);
    let mut people = base.people().clone();
    people
        .get_mut(&P)
        .unwrap()
        .adjust_reputation(ReputationChange::new(
            O,
            -20,
            ReputationCause::Support,
            PersonId(3),
            100,
            Tick::ZERO,
        ))
        .unwrap();
    let mut historical = World::new(
        base.tick(),
        people,
        base.economy().clone(),
        base.institutions().clone(),
        base.justice().clone(),
        base.action_config().clone(),
        base.decision_config().clone(),
    )
    .unwrap();
    let mut r = historical
        .create_internal_group(group(&historical, 1))
        .unwrap();
    assert_eq!(r.support, 40);
    r.support = 50;
    let marker = format!(
        "world_internal_group_created:{}",
        serde_json::to_string(&r).unwrap()
    );
    let mut forged = serde_json::to_value(&historical).unwrap();
    for e in forged["institutions"]["history"].as_array_mut().unwrap() {
        if e.as_str()
            .is_some_and(|s| s.starts_with("world_internal_group_created:"))
        {
            *e = serde_json::json!(marker);
        }
    }
    forged["institutions"]["internal_groups"]["1"]["history"][1] = serde_json::json!(marker);
    assert!(serde_json::from_value::<World>(forged).is_err());
    let (mut w, _) = fixture(false);
    let mut r = w.create_internal_group(group(&w, 1)).unwrap();
    adjust(&mut w, "raise", 80);
    r.support = 90;
    let mut value = serde_json::to_value(&w).unwrap();
    let marker = format!(
        "world_internal_group_created:{}",
        serde_json::to_string(&r).unwrap()
    );
    for e in value["institutions"]["history"].as_array_mut().unwrap() {
        if e.as_str()
            .is_some_and(|s| s.starts_with("world_internal_group_created:"))
        {
            *e = serde_json::json!(marker);
        }
    }
    value["institutions"]["internal_groups"]["1"]["history"][1] = serde_json::json!(marker);
    assert!(serde_json::from_value::<World>(value).is_err());

    // A receipted value physically preceding a group still cannot come from
    // the future. Reseal the command, results and final projection coherently.
    let (mut w, _) = fixture(false);
    w.set_tick(Tick::new(1)).unwrap();
    adjust(&mut w, "raise", 80);
    w.create_internal_group(group(&w, 1)).unwrap();
    let mut value = serde_json::to_value(&w).unwrap();
    value["tick"] = serde_json::json!(2);
    value["people"]["1"]["last_event_tick"] = serde_json::json!(2);
    value["people"]["1"]["reputation_by_audience"]["1"]["tick"] = serde_json::json!(2);
    value["people"]["1"]["reputation_history"][0]["tick"] = serde_json::json!(2);
    let mut receipt = w.social_receipts()[0].clone();
    receipt.input.observed_at = Tick::new(2);
    receipt
        .result
        .reputation_by_audience
        .get_mut(&O)
        .unwrap()
        .tick = Tick::new(2);
    receipt.result.reputation_history[0].tick = Tick::new(2);
    value["social_journal"]["receipts"][0] = serde_json::to_value(&receipt).unwrap();
    value["institutions"]["history"][receipt.phase_history_index] = serde_json::json!(format!(
        "world_social_phase:{}",
        serde_json::to_string(&receipt).unwrap()
    ));
    assert!(
        serde_json::from_value::<World>(value).is_err(),
        "future social value authorized an earlier group"
    );
}

#[test]
fn split_and_denial_support_and_charismatic_authority_survive_later_adjustment() {
    for next_tick in [false, true] {
        for charismatic in [false, true] {
            let (mut w, account) = fixture(charismatic);
            let r = w
                .attempt_split(split(&w, account), SplitHoldings::default(), None)
                .unwrap();
            assert!(matches!(r.outcome, SplitOutcome::Denied(_)));
            assert_eq!(r.support, 50);
            if next_tick {
                w.set_tick(Tick::new(1)).unwrap();
            }
            adjust(&mut w, "lower", -80);
            w.validate().unwrap();
            assert_eq!(
                serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
                w
            );
            let new = w.attempt_split(split(&w, account), SplitHoldings::default(), None);
            if charismatic {
                assert!(new.is_err());
            } else {
                assert_eq!(new.unwrap().support, 10);
            }
            let (mut w, account) = fixture_with_mode(charismatic, LifecycleMode::Dynamic);
            let receipt = w
                .attempt_split(split(&w, account), SplitHoldings::default(), None)
                .unwrap();
            assert_eq!(receipt.outcome, SplitOutcome::Split);
            if next_tick {
                w.set_tick(Tick::new(1)).unwrap();
            }
            adjust(&mut w, "after split", -80);
            assert_eq!(w.people()[&P].relations.membership, Some(OrganizationId(2)));
            assert_eq!(w.people()[&P].reputation(O), -80);
            assert_eq!(
                serde_json::from_value::<World>(serde_json::to_value(&w).unwrap()).unwrap(),
                w
            );
        }
    }
}

#[test]
fn older_denied_split_cannot_borrow_future_support() {
    let (mut w, account) = fixture(false);
    w.attempt_split(split(&w, account), SplitHoldings::default(), None)
        .unwrap();
    adjust(&mut w, "raise", 80);
    let mut value = serde_json::to_value(&w).unwrap();
    value["split_receipts"][0]["support"] = serde_json::json!(90);
    assert!(serde_json::from_value::<World>(value).is_err());
}
