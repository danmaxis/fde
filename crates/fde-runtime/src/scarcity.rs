//! Worlds of scarcity for the `simul` pipeline (node T2 of the simul-tick
//! plan): two shops that sell the same good and two employers that offer the
//! same work, each with fewer places in a tick than people who want one.
//!
//! Both are plain custom scenarios (`laboratory: false`, kind `Standard`):
//! no regime, planner, prices or travel, so they run under `sequential`,
//! `shuffled` and `simul` unchanged and the three can be compared on one
//! world. The engine already expresses what they need. A person's bound
//! actions include one template for each shop (or employer); the two score
//! the same, so every proposal holds both, the lower action id first, and
//! `simul` falls back to the second where the first ran out. What a bundle
//! claims is the seller's stock (`Balance` of the food a purchase takes) or
//! the employer's funds (`Balance` of the credits a wage reserves).
//!
//! Nothing here is configurable invariant: the numbers below are the
//! assumptions of the two worlds, declared once.

use crate::{LaboratoryOptions, ProductionSchedule, RuntimeError, Scenario};
use fde_core::{
    economy::{AccountOwner, Economy, OpeningAccount, OpeningStock},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionCapability, ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig,
        DecisionConfig, Individual, Need, NeedRelief, NeedValue, PaymentFlow,
    },
    resources::{Catalogue, ProductionAuthority, ResourceDefinition},
    world::{ActionBinding, ActorBinding, ProductionAvailability, Provision, World},
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use std::collections::BTreeMap;

/// People in a world of scarcity unless the host asks for another number.
pub const SCARCITY_POPULATION: usize = 30;

/// One unit of a good or of money, in scaled quantities.
const UNIT: i64 = 1_000;
const CREDITS: ResourceId = ResourceId(1);
const FOOD: ResourceId = ResourceId(2);
/// The sellers or employers, as organizations. The first is the first
/// alternative of every proposal (ties go to the lower action id).
const FIRST: OrganizationId = OrganizationId(1);
const SECOND: OrganizationId = OrganizationId(2);

/// Every person's opening credits, in units. A purchase costs one unit and a
/// person buys at most once a tick, so nobody runs out within 200 ticks.
const PERSON_CREDITS: i64 = 200;

// -- The world of two shops -------------------------------------------------
//
// Assumptions:
// - Everybody needs food in every tick. Satiety starts at `SHOPS_SATIETY`
//   and falls by `SHOPS_SATIETY_DECAY` a tick, which is what one purchase
//   gives back, so a person who buys every tick stays where they are and one
//   who is refused gets hungrier. Every other need is 100 and never decays,
//   so a purchase scores above zero (and is chosen) while Satiety is under
//   96, which it always is here.
// - Both shops sell the same good at the same price (one credit a unit) in
//   units of one. Each receives its stock at the start of every tick by
//   native production (a scheduled recipe with no inputs); what is not sold
//   stays. Stock a tick: 40% of the people for the first shop, 50% for the
//   second. Each alone serves fewer people than want to buy; together 90%,
//   a little short.
// - A person's only two actions are the two purchases. There is no rest, no
//   socializing and no eating: a person refused at both shops has nothing
//   else to fall back on, so the proposal that loses both alternatives is
//   visible in the arbitration, and food in hand changes nothing about what
//   a person wants.
// - Both templates have the same relief, the same cost and the same
//   requirements, so they score the same for everybody. The tie goes to the
//   lower action id: every proposal is [first shop, second shop].
//
// What still differs between people: their stable id and name. The id is
// the only input of the order in which the modes serve them (ascending under
// `sequential`, drawn under `shuffled` and `simul`). The accounts and opening
// money are the same.

/// Percent of the people the first shop can serve in a tick.
const SHOP_FIRST_PERCENT: u64 = 40;
/// Percent of the people the second shop can serve in a tick.
const SHOP_SECOND_PERCENT: u64 = 50;
const SHOPS_SATIETY: u16 = 50;
const SHOPS_SATIETY_DECAY: u16 = 25;
const SATIETY_RELIEF: i16 = 25;

/// Units each shop receives at the start of every tick, for `population`
/// people. At least one.
pub fn shop_stock_per_tick(population: usize) -> [u64; 2] {
    share(population, [SHOP_FIRST_PERCENT, SHOP_SECOND_PERCENT])
}

// -- The world of two employers ---------------------------------------------
//
// Assumptions:
// - Everybody wants paid work in every tick. Wellbeing starts at 0 and falls
//   by `EMPLOYERS_WELLBEING_DECAY` a tick, which is what one day's work gives
//   back, so it stays at 0 and work always scores above rest and
//   socializing, which are not offered at all in this world.
// - Both employers offer the same work (one tick, relief of 8, a wage of one
//   credit) and pay from their own account. A place is a wage the employer
//   can reserve: each receives its funds at the start of every tick by
//   native production, 40% of the people for each, so places a tick are
//   fewer than people for each and together (80%) short. What is not used
//   stays.
// - Work lasts one tick, so the people an employer holds in a tick are the
//   ones it took in that tick.
// - A person's only two actions are the two jobs: a person taken by neither
//   has nothing else to fall back on.
// - The two templates score the same, so every proposal is
//   [first employer, second employer].
//
// What still differs between people: their stable id and name, as above.
// Their opening credits are the same as in the shops' world.

/// Percent of the people each employer can take in a tick.
const EMPLOYER_PERCENT: u64 = 40;
const EMPLOYERS_WELLBEING_DECAY: u16 = 8;
const WELLBEING_RELIEF: i16 = 8;

/// Places each employer has in every tick, for `population` people. At
/// least one.
pub fn employer_places_per_tick(population: usize) -> [u64; 2] {
    share(population, [EMPLOYER_PERCENT, EMPLOYER_PERCENT])
}

fn share(population: usize, percent: [u64; 2]) -> [u64; 2] {
    let people = population as u64;
    percent.map(|percent| (people * percent / 100).max(1))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Shops,
    Employers,
}

/// The world of two shops, for `population` people and a `seed`. The seed
/// feeds only the order that `shuffled` and `simul` draw; the people do not
/// depend on it.
pub fn two_shops(seed: u64, population: usize) -> Result<Scenario, RuntimeError> {
    build(Kind::Shops, seed, population, None)
}

/// The world of two employers, for `population` people and a `seed`.
pub fn two_employers(seed: u64, population: usize) -> Result<Scenario, RuntimeError> {
    build(Kind::Employers, seed, population, None)
}

/// The world of two shops whose stock a tick is `percent` of the people for
/// each shop, instead of 40% and 50% (node T3, variant "the second is far").
/// [`two_shops`] is this with `[40, 50]`.
pub fn two_shops_with_supply(
    seed: u64,
    population: usize,
    percent: [u64; 2],
) -> Result<Scenario, RuntimeError> {
    build(Kind::Shops, seed, population, Some(percent))
}

/// The world of two employers whose places a tick are `percent` of the people
/// for each employer, instead of 40% each (node T3, variant "the second is
/// far"). [`two_employers`] is this with `[40, 40]`.
pub fn two_employers_with_supply(
    seed: u64,
    population: usize,
    percent: [u64; 2],
) -> Result<Scenario, RuntimeError> {
    build(Kind::Employers, seed, population, Some(percent))
}

fn quantity(units: i64) -> Result<Quantity, RuntimeError> {
    units
        .checked_mul(UNIT)
        .and_then(Quantity::from_scaled)
        .ok_or(RuntimeError::InvalidScenario)
}

fn build(
    kind: Kind,
    seed: u64,
    population: usize,
    percent: Option<[u64; 2]>,
) -> Result<Scenario, RuntimeError> {
    // The configuration of a plain laboratory of this size is the base: the
    // actors, the mapping of actions to activities, the budget of events.
    let mut scenario = Scenario::laboratory_with_options(
        seed,
        LaboratoryOptions {
            population,
            household_size: 0,
        },
    )?;
    let per_tick = match percent {
        Some(percent) => share(population, percent),
        None => match kind {
            Kind::Shops => shop_stock_per_tick(population),
            Kind::Employers => employer_places_per_tick(population),
        },
    };
    let supplied = match kind {
        Kind::Shops => FOOD,
        Kind::Employers => CREDITS,
    };

    let mut catalogue = Catalogue::new(1);
    for (id, name) in [(CREDITS, "credits"), (FOOD, "food")] {
        let mut definition = ResourceDefinition::stock(id, name, name, name);
        definition.transferable = true;
        catalogue
            .insert(definition)
            .map_err(|_| RuntimeError::InvalidScenario)?;
    }
    let mut people = BTreeMap::new();
    let mut openings = vec![
        OpeningAccount {
            owner: AccountOwner::Organization(FIRST),
            location: None,
            stock: vec![],
        },
        OpeningAccount {
            owner: AccountOwner::Organization(SECOND),
            location: None,
            stock: vec![],
        },
    ];
    for id in 1..=population as u64 {
        let actor = PersonId(id);
        let mut person = Individual::new(actor, format!("Person {id}"));
        for need in Need::ALL {
            let value = match (kind, need) {
                (Kind::Shops, Need::Satiety) => SHOPS_SATIETY,
                (Kind::Employers, Need::Wellbeing) => 0,
                _ => 100,
            };
            person.needs.insert(
                need,
                NeedValue::new(value).map_err(|_| RuntimeError::InvalidScenario)?,
            );
        }
        people.insert(actor, person);
        openings.push(OpeningAccount {
            owner: AccountOwner::Person(actor),
            location: None,
            stock: vec![OpeningStock {
                resource: CREDITS,
                quantity: quantity(PERSON_CREDITS)?,
                cause: "scarcity world: the same opening credits for everybody".into(),
            }],
        });
    }
    let (mut economy, accounts) = Economy::new(catalogue)
        .with_opening_accounts(openings)
        .map_err(|_| RuntimeError::InvalidScenario)?;
    let sellers = [accounts[0], accounts[1]];
    // The capacity of a recipe is what it can make in a tick in all, so each
    // seller has a recipe of its own.
    let mut recipes = Vec::new();
    for (index, per_tick) in per_tick.into_iter().enumerate() {
        let made = quantity(i64::try_from(per_tick).map_err(|_| RuntimeError::InvalidScenario)?)?;
        recipes.push(
            economy
                .register_recipe(
                    &format!("scarcity_supply_{}", index + 1),
                    supplied,
                    made,
                    // As much labor as it makes: the schedule declares that.
                    made,
                    vec![],
                    ProductionAuthority::Fde,
                )
                .map_err(|_| RuntimeError::InvalidScenario)?,
        );
    }

    let (first_name, second_name) = match kind {
        Kind::Shops => ("First shop", "Second shop"),
        Kind::Employers => ("First employer", "Second employer"),
    };
    let organization = |id, name: &str| {
        Organization::new(
            id,
            name,
            GovernancePolicy::Decentralized { local_limit: 10 },
        )
        .map_err(|_| RuntimeError::InvalidScenario)
    };
    let institutions = Institutions::new([
        organization(FIRST, first_name)?,
        organization(SECOND, second_name)?,
    ])
    .map_err(|_| RuntimeError::InvalidScenario)?;

    let template = |action_id, kind, relief| ActionTemplate {
        action_id,
        kind,
        relief,
        costs: vec![],
        payouts: vec![],
        duration: 1,
        economic_value: 0,
        affinity: 0,
        perceived_risk: 0,
        principle_penalty: 0,
        requires_freedom: true,
        required_capabilities: vec![],
        required_skill: None,
        belief_subject: None,
    };
    let mut templates = Vec::new();
    for (action_id, seller) in [(1, FIRST), (2, SECOND)] {
        templates.push(match kind {
            Kind::Shops => {
                let mut buy = template(
                    action_id,
                    ActionKind::PurchaseFood,
                    NeedRelief::one(Need::Satiety, SATIETY_RELIEF),
                );
                buy.costs.push(ActionCost {
                    resource: CREDITS,
                    amount: quantity(1)?,
                });
                buy.required_capabilities.push(ActionCapability::Supplier);
                buy
            }
            Kind::Employers => {
                let mut work = template(
                    action_id,
                    ActionKind::Work,
                    NeedRelief::one(Need::Wellbeing, WELLBEING_RELIEF),
                );
                work.payouts.push(PaymentFlow {
                    payer: seller,
                    resource: CREDITS,
                    amount: quantity(1)?,
                });
                work
            }
        });
    }
    let world = World::new(
        Tick::ZERO,
        people,
        economy,
        institutions,
        Justice::new(LegalProfile::default()).map_err(|_| RuntimeError::InvalidScenario)?,
        ActionTemplateConfig {
            version: 1,
            templates,
        },
        DecisionConfig::default(),
    )?;
    let mut actors = Vec::new();
    let mut bindings = Vec::new();
    for id in 1..=population as u64 {
        let actor = PersonId(id);
        actors.push(ActorBinding {
            person: actor,
            account: accounts[2 + (id as usize - 1)],
            capabilities: vec![
                ActionCapability::Supplier,
                ActionCapability::Employer,
                ActionCapability::SocialContact,
            ],
            skills: BTreeMap::new(),
            location: None,
        });
        for action_id in 1..=2u64 {
            let seller = sellers.get(action_id as usize - 1).copied();
            let (cost_destinations, provisions, payout_accounts) = match (kind, seller) {
                (Kind::Shops, Some(shop)) => (
                    vec![Some(shop)],
                    vec![Provision {
                        from: shop,
                        resource: FOOD,
                        amount: quantity(1)?,
                    }],
                    vec![],
                ),
                (Kind::Employers, Some(employer)) => (vec![], vec![], vec![employer]),
                _ => (vec![], vec![], vec![]),
            };
            bindings.push(ActionBinding {
                actor,
                action_id,
                cost_destinations,
                provisions,
                payout_accounts,
            });
        }
    }
    let world = world.with_bootstrap_bindings(actors, bindings)?;

    // Needs: only the one that drives the world decays, by what one action
    // gives back.
    let (driven, decay) = match kind {
        Kind::Shops => (Need::Satiety, SHOPS_SATIETY_DECAY),
        Kind::Employers => (Need::Wellbeing, EMPLOYERS_WELLBEING_DECAY),
    };
    for (need, value) in scenario.config.needs.base_decay.iter_mut() {
        *value = if *need == driven { decay } else { 0 };
    }
    scenario.config.production = [(FIRST, 0), (SECOND, 1)]
        .into_iter()
        .map(|(organization, index)| {
            let made = quantity(
                i64::try_from(per_tick[index]).map_err(|_| RuntimeError::InvalidScenario)?,
            )?;
            Ok(ProductionSchedule {
                id: format!("supply_{}", index + 1),
                by: AccountOwner::Organization(organization),
                account: sellers[index],
                recipe: recipes[index],
                quantity: made,
                labor: made,
                first_tick: 1,
                every: 1,
                access: ProductionAvailability::Granted,
                maintenance: ProductionAvailability::Granted,
            })
        })
        .collect::<Result<_, RuntimeError>>()?;

    scenario.world = world;
    scenario.accounts = accounts;
    scenario.laboratory = false;
    scenario.laboratory_options = None;
    scenario.assumptions = match kind {
        Kind::Shops => vec![
            format!("{population} people with the same needs, money and capabilities; only id and name differ"),
            format!("two shops sell the same food; stock a tick {:?}, by native production at the start of the tick", per_tick),
            "every person wants to buy in every tick; a person refused at the first shop can try the second".into(),
        ],
        Kind::Employers => vec![
            format!("{population} people with the same needs, money and capabilities; only id and name differ"),
            format!("two employers offer the same one-tick work; places a tick {:?}, funded by native production at the start of the tick", per_tick),
            "every person wants to work in every tick; a person not taken by the first employer can try the second".into(),
        ],
    };
    scenario.validate()?;
    Ok(scenario)
}
