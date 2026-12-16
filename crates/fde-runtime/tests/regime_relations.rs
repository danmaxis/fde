//! Which terms a holder gives a hostage, by who the debtor is to the holder.
use fde_core::economy::{AccountId, AccountOwner};
use fde_core::world::{DepartureInput, JoinInput, RobberyInput, World};
use fde_runtime::{
    HostageTerms, HostageWork, HostageWorkBy, LaboratoryKind, LaboratoryOptions, Relation,
    RelationTerms, Scenario,
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId};
use serde_json::{Value, json};

const DEFAULT: HostageTerms = HostageTerms::Harsh {
    term_ticks: 7,
    protected: Quantity::ZERO,
};
const CHOSEN: HostageTerms = HostageTerms::Voluntary {
    term_ticks: 9,
    share_ppm: 500_000,
};

/// The market's account, its organization, and the world.
fn base() -> (World, AccountId, OrganizationId) {
    let scenario = Scenario::laboratory_of_kind(
        LaboratoryKind::DailyLifeRegional,
        1517,
        LaboratoryOptions {
            population: 8,
            household_size: 0,
        },
        None,
    )
    .unwrap();
    let prices = scenario.config.prices.as_ref().unwrap();
    let market = prices
        .markets
        .iter()
        .find(|market| market.id == "market")
        .unwrap()
        .stock;
    let AccountOwner::Organization(owner) = scenario.world.economy().accounts[&market].owner else {
        panic!("the market account belongs to an organization")
    };
    (scenario.world, market, owner)
}

/// The world with its serialized form edited.
fn edited(world: &World, edit: impl FnOnce(&mut Value)) -> World {
    let mut value = serde_json::to_value(world).unwrap();
    edit(&mut value);
    let world: World = serde_json::from_value(value).unwrap();
    world.validate().unwrap();
    world
}

fn join(value: &mut Value, organization: OrganizationId, person: u64) {
    let key = organization.0.to_string();
    value["institutions"]["organizations"][&key]["members"]
        .as_array_mut()
        .unwrap()
        .push(json!({"person": person, "joined": 0, "left": null}));
    value["people"][person.to_string()]["relations"]["membership"] = json!(organization.0);
}

fn terms(world: &World, holder: OrganizationId, who: Relation, debtor: u64) -> HostageTerms {
    HostageWork {
        after_ticks: 4,
        employer: AccountId(1),
        terms: DEFAULT,
        by: HostageWorkBy::Offer,
        relations: vec![RelationTerms { who, terms: CHOSEN }],
        unless_debtor_can_pay: false,
    }
    .terms_for(world, AccountOwner::Organization(holder), PersonId(debtor))
}

#[test]
fn a_member_and_a_former_member_of_the_holder_s_organization_get_their_own_terms() {
    let (mut world, _, holder) = base();
    let tick = world.tick();
    for subject in [5, 6] {
        world
            .record_joining(JoinInput {
                input_id: format!("join-{subject}"),
                subject: PersonId(subject),
                organization: holder,
                observed_at: tick,
                source: "test".into(),
                proof: "test".into(),
                loyalty: None,
            })
            .unwrap();
    }
    world
        .record_departure(DepartureInput {
            input_id: "leave-6".into(),
            subject: PersonId(6),
            organization: holder,
            observed_at: tick,
            source: "test".into(),
            proof: "test".into(),
        })
        .unwrap();
    assert_eq!(terms(&world, holder, Relation::OwnFaction, 5), CHOSEN);
    assert_eq!(terms(&world, holder, Relation::OwnFaction, 6), DEFAULT);
    assert_eq!(terms(&world, holder, Relation::OwnFaction, 7), DEFAULT);
    assert_eq!(terms(&world, holder, Relation::FormerMember, 6), CHOSEN);
    // A member now is no former member; nor is somebody who never joined.
    assert_eq!(terms(&world, holder, Relation::FormerMember, 5), DEFAULT);
    assert_eq!(terms(&world, holder, Relation::FormerMember, 7), DEFAULT);
    assert_eq!(terms(&world, holder, Relation::Unaffiliated, 6), CHOSEN);
    assert_eq!(terms(&world, holder, Relation::Unaffiliated, 5), DEFAULT);
}

#[test]
fn members_of_an_allied_an_enemy_or_a_named_organization_get_their_own_terms() {
    let (world, _, holder) = base();
    let other = OrganizationId(1);
    assert_ne!(holder, other);
    let toward = |trust: i32, hostility: i32| {
        edited(&world, |value| {
            join(value, other, 5);
            value["institutions"]["organizations"][holder.0.to_string()]["relations"] = json!([{
                "target": other.0, "trust": trust, "hostility": hostility,
                "dependence": 0, "legal_cooperation": 0,
            }]);
        })
    };
    let (ally, enemy, even) = (toward(60, 10), toward(10, 60), toward(30, 30));
    assert_eq!(terms(&ally, holder, Relation::Ally, 5), CHOSEN);
    assert_eq!(terms(&ally, holder, Relation::Enemy, 5), DEFAULT);
    assert_eq!(terms(&enemy, holder, Relation::Enemy, 5), CHOSEN);
    assert_eq!(terms(&enemy, holder, Relation::Ally, 5), DEFAULT);
    // Neither where trust and hostility are level, nor with no record.
    for who in [Relation::Ally, Relation::Enemy] {
        assert_eq!(terms(&even, holder, who, 5), DEFAULT);
        assert_eq!(terms(&ally, holder, who, 6), DEFAULT);
        assert_eq!(terms(&world, holder, who, 1), DEFAULT);
    }
    let named = Relation::Faction {
        organization: other,
    };
    assert_eq!(terms(&ally, holder, named, 5), CHOSEN);
    assert_eq!(terms(&ally, holder, named, 6), DEFAULT);
    assert_eq!(
        terms(
            &ally,
            holder,
            Relation::Faction {
                organization: holder
            },
            5
        ),
        DEFAULT
    );
}

#[test]
fn somebody_who_robbed_the_holder_gets_their_own_terms() {
    let (mut world, market, holder) = base();
    let resource = ResourceId(1);
    let purse = world
        .economy()
        .accounts
        .values()
        .find(|account| {
            account.owner == AccountOwner::Person(PersonId(5))
                && account.balances.contains_key(&resource)
        })
        .unwrap()
        .id;
    let tick = world.tick();
    world
        .rob(RobberyInput {
            input_id: "rob".into(),
            observed_at: tick,
            source: "test".into(),
            proof: "test".into(),
            robber: PersonId(5),
            from: market,
            to: purse,
            resource,
            amount: Quantity::from_scaled(1_000).unwrap(),
        })
        .unwrap();
    assert_eq!(terms(&world, holder, Relation::Robber, 5), CHOSEN);
    assert_eq!(terms(&world, holder, Relation::Robber, 6), DEFAULT);
    // Robbing somebody else is nothing to this holder.
    assert_eq!(
        terms(&world, OrganizationId(1), Relation::Robber, 5),
        DEFAULT
    );
}

/// The first entry that applies decides; the default where none does.
#[test]
fn the_first_matching_relation_decides() {
    let (world, _, holder) = base();
    let world = edited(&world, |value| join(value, holder, 5));
    let bondage = HostageTerms::Bondage {
        protected: Quantity::ZERO,
    };
    let work = HostageWork {
        after_ticks: 4,
        employer: AccountId(1),
        terms: DEFAULT,
        by: HostageWorkBy::Offer,
        relations: vec![
            RelationTerms {
                who: Relation::Person {
                    person: PersonId(5),
                },
                terms: bondage,
            },
            RelationTerms {
                who: Relation::OwnFaction,
                terms: CHOSEN,
            },
        ],
        unless_debtor_can_pay: false,
    };
    let holder = AccountOwner::Organization(holder);
    assert_eq!(work.terms_for(&world, holder, PersonId(5)), bondage);
    assert_eq!(work.terms_for(&world, holder, PersonId(6)), DEFAULT);
    // A holder who is a person alone has no faction of their own.
    assert_eq!(
        work.terms_for(&world, AccountOwner::Person(PersonId(1)), PersonId(6)),
        DEFAULT
    );
}
