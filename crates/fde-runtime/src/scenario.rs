use std::collections::BTreeMap;

use fde_core::{
    economy::{AccountId, AccountOwner, Economy, OpeningAccount, OpeningStock, StockLocation},
    institutions::{GovernancePolicy, Institutions, Organization},
    justice::{Justice, LegalProfile},
    people::{
        ActionCapability, ActionCost, ActionKind, ActionTemplate, ActionTemplateConfig,
        ActivityKind, DecisionConfig, Individual, Need, NeedConfig, NeedRelief, NeedValue,
        PaymentFlow,
    },
    resources::{Catalogue, ProductionAuthority, ResourceDefinition},
    world::{
        ActionBinding, ActorBinding, CurrentPosition, ProductionAvailability, Provision,
        RelocationObservation, World,
    },
};
use fde_types::{LocationId, OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{MaintenanceSchedule, ProductionSchedule, RuntimeConfig, RuntimeError, SCHEMA_VERSION};

/// Canonical generation options, preserved across resets and input replay.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaboratoryOptions {
    pub population: usize,
}

impl Default for LaboratoryOptions {
    fn default() -> Self {
        Self { population: 30 }
    }
}

/// Host-resolved initial logical places; geometry remains outside runtime/core.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaboratorySpace {
    pub source: String,
    pub market: Option<LocationId>,
    pub locations: BTreeMap<PersonId, LocationId>,
}

impl LaboratorySpace {
    fn validate(&self, population: usize) -> Result<(), RuntimeError> {
        let count = u64::try_from(population).map_err(|_| RuntimeError::InvalidScenario)?;
        if self.source.trim().is_empty()
            || self.market.is_some_and(|id| id.0 == 0)
            || self
                .locations
                .iter()
                .any(|(actor, location)| actor.0 == 0 || actor.0 > count || location.0 == 0)
        {
            return Err(RuntimeError::InvalidScenario);
        }
        Ok(())
    }
}

/// Immutable initial World plus declared tuning. Custom JSON is accepted via
/// serde then validated by Runtime::new; the library never opens file paths.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Scenario {
    pub schema_version: u32,
    pub seed: u64,
    pub world: World,
    pub config: RuntimeConfig,
    pub accounts: Vec<AccountId>,
    pub assumptions: Vec<String>,
    /// A custom scenario must set false. Only the built-in fixture is rebuilt
    /// from a changed seed; custom worlds otherwise retain their exact template.
    pub laboratory: bool,
    pub laboratory_options: Option<LaboratoryOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub laboratory_space: Option<LaboratorySpace>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub actor_selection_explicit: bool,
}

impl Scenario {
    fn explicit_actor_selection(&self) -> bool {
        self.actor_selection_explicit
            || !self
                .config
                .actors
                .iter()
                .copied()
                .eq(self.world.people().keys().copied())
    }

    pub(crate) fn automated_count_at(&self, population: usize) -> Result<usize, RuntimeError> {
        if !self.laboratory {
            return Err(RuntimeError::InvalidScenario);
        }
        let count = u64::try_from(population).map_err(|_| RuntimeError::InvalidScenario)?;
        Ok(if self.explicit_actor_selection() {
            self.config
                .actors
                .iter()
                .filter(|actor| actor.0 <= count)
                .count()
        } else {
            population
        })
    }
    pub(crate) fn validate(&self) -> Result<(), RuntimeError> {
        if self.schema_version != SCHEMA_VERSION
            || self.world.tick() != Tick::ZERO
            || (self.laboratory && self.laboratory_options.is_none())
            || self.laboratory_options.is_some_and(|options| {
                options.population == 0 || options.population != self.world.people().len()
            })
            || self
                .world
                .people()
                .values()
                .any(|p| p.activity.is_some() || p.suspended_activity.is_some())
            // Like activities, journeys need a runtime start event as cause.
            || self.world.people().keys().any(|person| {
                matches!(
                    self.world.current_position(*person),
                    Some(CurrentPosition::InTransit { .. })
                )
            })
            || !self.world.receipts().is_empty()
        {
            return Err(RuntimeError::InvalidScenario);
        }
        self.world.validate()?;
        if let Some(space) = &self.laboratory_space {
            if !self.laboratory {
                return Err(RuntimeError::InvalidScenario);
            }
            space.validate(self.world.people().len())?;
            for person in self.world.people().keys() {
                let expected = space
                    .locations
                    .get(person)
                    .copied()
                    .map(CurrentPosition::KnownAt)
                    .unwrap_or(CurrentPosition::Unknown);
                if self.world.current_position(*person) != Some(expected) {
                    return Err(RuntimeError::InvalidScenario);
                }
            }
            let market = self
                .accounts
                .first()
                .and_then(|id| self.world.economy().accounts.get(id));
            if market.is_none_or(|account| {
                account.location != space.market.map(|id| StockLocation(id.0))
            }) {
                return Err(RuntimeError::InvalidScenario);
            }
        }
        self.config.validate(&self.world)
    }

    pub(crate) fn reseed(&self, seed: u64) -> Result<Self, RuntimeError> {
        if self.laboratory {
            // Keep original scenario tuning, never the runtime's edited rules.
            let mut scenario = Self::build_laboratory(
                seed,
                self.laboratory_options
                    .ok_or(RuntimeError::InvalidScenario)?,
                self.laboratory_space.clone(),
                false,
            )?;
            scenario.config = self.config.clone();
            scenario.actor_selection_explicit = self.explicit_actor_selection();
            Ok(scenario)
        } else {
            let mut scenario = self.clone();
            scenario.seed = seed;
            Ok(scenario)
        }
    }

    pub(crate) fn resize(&self, seed: u64, population: usize) -> Result<Self, RuntimeError> {
        let count = u64::try_from(population).map_err(|_| RuntimeError::InvalidScenario)?;
        let space = self.laboratory_space.clone().map(|mut space| {
            space.locations.retain(|actor, _| actor.0 <= count);
            space
        });
        self.resize_with_space(seed, population, space)
    }

    pub(crate) fn resize_with_space(
        &self,
        seed: u64,
        population: usize,
        space: Option<LaboratorySpace>,
    ) -> Result<Self, RuntimeError> {
        if !self.laboratory {
            return Err(RuntimeError::InvalidScenario);
        }
        let options = self
            .laboratory_options
            .ok_or(RuntimeError::InvalidScenario)?;
        let mut rebuilt =
            Self::build_laboratory(seed, LaboratoryOptions { population }, space, false)?;
        let generated_actors = rebuilt.config.actors.clone();
        let generated_budget = rebuilt.config.max_events;
        let original_default_budget = options
            .population
            .checked_mul(240)
            .and_then(|n| n.checked_mul(8))
            .and_then(|n| n.checked_add(100_000))
            .ok_or(RuntimeError::InvalidScenario)?;
        rebuilt.config = self.config.clone();
        rebuilt.actor_selection_explicit = self.explicit_actor_selection();
        rebuilt.config.actors = if rebuilt.actor_selection_explicit {
            self.config
                .actors
                .iter()
                .copied()
                .filter(|actor| rebuilt.world.people().contains_key(actor))
                .collect()
        } else {
            generated_actors
        };
        if self.config.max_events == original_default_budget {
            rebuilt.config.max_events = generated_budget;
        }
        rebuilt.validate()?;
        Ok(rebuilt)
    }

    /// Thirty real people share a finite shop/employer. Opening food is consumed
    /// once; wages transfer finite credits. No implicit production or money mint.
    /// Identity-derived SHA256(seed, person ID) selects initial needs, not RNG.
    pub fn laboratory(seed: u64) -> Result<Self, RuntimeError> {
        Self::laboratory_with_options(seed, LaboratoryOptions::default())
    }

    pub fn laboratory_with_options(
        seed: u64,
        options: LaboratoryOptions,
    ) -> Result<Self, RuntimeError> {
        Self::build_laboratory(seed, options, None, false)
    }

    pub fn laboratory_with_space(
        seed: u64,
        options: LaboratoryOptions,
        space: LaboratorySpace,
    ) -> Result<Self, RuntimeError> {
        Self::build_laboratory(seed, options, Some(space), false)
    }

    /// Opt-in scarcity fixture. It declares a generator that consumes fuel, a
    /// maintenance job that issues spare parts, and deliberately finite opening
    /// stocks for both, so a run shows fuel exhaustion, production blocked by
    /// stock, maintenance blocked and production denied by maintenance. Supplies
    /// are absolute and never scaled with population (plan §2). The default
    /// laboratory, its options and its frozen hash are untouched.
    ///
    /// Account layout: `accounts[0]` is the cooperative shop (payer and
    /// producer), `accounts[1]` is its workshop (maintenance provider), and
    /// `accounts[2..]` are person accounts in `PersonId` order. Reseeding or
    /// resizing this fixture is not supported yet: the scenario carries no
    /// fixture-kind marker, so those calls fail closed instead of silently
    /// substituting the standard laboratory.
    pub fn fuel_shortage_laboratory(
        seed: u64,
        options: LaboratoryOptions,
    ) -> Result<Self, RuntimeError> {
        Self::build_laboratory(seed, options, None, true)
    }

    fn build_laboratory(
        seed: u64,
        options: LaboratoryOptions,
        space: Option<LaboratorySpace>,
        fuel_shortage: bool,
    ) -> Result<Self, RuntimeError> {
        if let Some(space) = &space {
            space.validate(options.population)?;
        }
        let population = u64::try_from(options.population)
            .ok()
            .filter(|n| *n > 0)
            .ok_or(RuntimeError::InvalidScenario)?;
        let opening_supply = i64::try_from(population)
            .ok()
            .and_then(|n| n.checked_mul(100_000))
            .ok_or(RuntimeError::InvalidScenario)?;
        // A finite diagnostic/audit budget, scaled for the required 240-tick
        // laboratory experiment. Exhaustion still stops explicitly.
        let max_events = options
            .population
            .checked_mul(240)
            .and_then(|n| n.checked_mul(8))
            .and_then(|n| n.checked_add(100_000))
            .ok_or(RuntimeError::InvalidScenario)?;
        let quantity = |n| Quantity::from_scaled(n).ok_or(RuntimeError::InvalidScenario);
        let org = OrganizationId(1);
        let credits = ResourceId(1);
        let food = ResourceId(2);
        // Opt-in scarcity resources. They exist only in the fuel-shortage
        // fixture, so the default laboratory keeps its exact catalogue.
        let fuel = ResourceId(3);
        let spare_parts = ResourceId(4);
        let power = ResourceId(5);
        let mut catalogue = Catalogue::new(1);
        for (id, name) in [(credits, "credits"), (food, "food")] {
            let mut definition = ResourceDefinition::stock(id, name, name, name);
            definition.transferable = true;
            catalogue
                .insert(definition)
                .map_err(|_| RuntimeError::InvalidScenario)?;
        }
        if fuel_shortage {
            for (id, name) in [
                (fuel, "fuel"),
                (spare_parts, "spare parts"),
                (power, "power"),
            ] {
                let mut definition = ResourceDefinition::stock(id, name, name, name);
                definition.transferable = true;
                catalogue
                    .insert(definition)
                    .map_err(|_| RuntimeError::InvalidScenario)?;
            }
        }
        let mut shop_stock = vec![
            OpeningStock {
                resource: credits,
                quantity: quantity(opening_supply)?,
                cause: "finite lab employer opening funds".into(),
            },
            OpeningStock {
                resource: food,
                quantity: quantity(opening_supply)?,
                cause: "finite lab food opening stock".into(),
            },
        ];
        if fuel_shortage {
            // Absolute scarcity: three generator runs of fuel and one
            // maintenance job plus change of spare parts.
            shop_stock.push(OpeningStock {
                resource: fuel,
                quantity: quantity(3_000)?,
                cause: "finite lab fuel opening stock".into(),
            });
            shop_stock.push(OpeningStock {
                resource: spare_parts,
                quantity: quantity(3_000)?,
                cause: "finite lab spare parts opening stock".into(),
            });
        }
        let market_location = space
            .as_ref()
            .and_then(|space| space.market)
            .map(|id| StockLocation(id.0));
        let mut openings = vec![OpeningAccount {
            owner: AccountOwner::Organization(org),
            location: market_location,
            stock: shop_stock,
        }];
        if fuel_shortage {
            // Maintenance provider store; it receives issued parts and starts
            // empty, so it cannot mask a shortage in the paying account.
            openings.push(OpeningAccount {
                owner: AccountOwner::Organization(org),
                location: market_location,
                stock: vec![],
            });
        }
        let first_person_account = openings.len();
        let mut people = BTreeMap::new();
        let mut actors = Vec::new();
        for id in 1..=population {
            let actor = PersonId(id);
            let mut person = Individual::new(actor, format!("Person {id}"));
            let digest = Sha256::digest([seed.to_le_bytes(), id.to_le_bytes()].concat());
            for (i, need) in Need::ALL.into_iter().enumerate() {
                person.needs.insert(
                    need,
                    NeedValue::new(35 + u16::from(digest[i] % 30))
                        .map_err(|_| RuntimeError::InvalidScenario)?,
                );
            }
            openings.push(OpeningAccount {
                owner: AccountOwner::Person(actor),
                location: space
                    .as_ref()
                    .and_then(|space| space.locations.get(&actor))
                    .map(|id| StockLocation(id.0)),
                stock: vec![
                    OpeningStock {
                        resource: credits,
                        quantity: quantity(10_000)?,
                        cause: "finite lab personal opening funds".into(),
                    },
                    OpeningStock {
                        resource: food,
                        quantity: quantity(2_000)?,
                        cause: "finite lab personal opening food".into(),
                    },
                ],
            });
            people.insert(actor, person);
            actors.push(actor);
        }
        let (mut economy, accounts) = Economy::new(catalogue)
            .with_opening_accounts(openings)
            .map_err(|_| RuntimeError::InvalidScenario)?;
        let shop = accounts[0];
        let workshop = fuel_shortage.then(|| accounts[1]);
        // The scarcity fixture registers its generator recipe at tick 0, before
        // the World snapshots the recipe map. It consumes fuel and yields power.
        let generator = if fuel_shortage {
            Some(
                economy
                    .register_recipe(
                        "lab_generator",
                        power,
                        quantity(5_000)?,
                        quantity(5_000)?,
                        vec![(fuel, quantity(5_000)?)],
                        ProductionAuthority::Fde,
                    )
                    .map_err(|_| RuntimeError::InvalidScenario)?,
            )
        } else {
            None
        };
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
        let mut eat = template(1, ActionKind::Eat, NeedRelief::one(Need::Satiety, 25));
        eat.costs.push(ActionCost {
            resource: food,
            amount: quantity(1_000)?,
        });
        let mut buy = template(
            2,
            ActionKind::PurchaseFood,
            NeedRelief::one(Need::Satiety, 25),
        );
        buy.costs.push(ActionCost {
            resource: credits,
            amount: quantity(1_000)?,
        });
        buy.required_capabilities.push(ActionCapability::Supplier);
        let mut work = template(3, ActionKind::Work, NeedRelief::one(Need::Wellbeing, 8));
        work.payouts.push(PaymentFlow {
            payer: org,
            resource: credits,
            amount: quantity(1_000)?,
        });
        work.duration = 2;
        let rest = template(4, ActionKind::Rest, NeedRelief::one(Need::Energy, 20));
        let social = template(
            5,
            ActionKind::Socialize,
            NeedRelief::one(Need::Sociability, 20),
        );
        let world = World::new(
            Tick::ZERO,
            people,
            economy,
            Institutions::new([Organization::new(
                org,
                "Lab cooperative",
                GovernancePolicy::Decentralized { local_limit: 10 },
            )
            .map_err(|_| RuntimeError::InvalidScenario)?])
            .map_err(|_| RuntimeError::InvalidScenario)?,
            Justice::new(LegalProfile::default()).map_err(|_| RuntimeError::InvalidScenario)?,
            ActionTemplateConfig {
                version: 1,
                templates: vec![eat, buy, work, rest, social],
            },
            DecisionConfig::default(),
        )?;
        let world = if let Some(space) = &space {
            world.with_initial_positions(
                space
                    .locations
                    .iter()
                    .map(|(&subject, &location)| RelocationObservation {
                        input_id: format!("lab:spawn:{}", subject.0),
                        subject,
                        observed_at: Tick::ZERO,
                        position: CurrentPosition::KnownAt(location),
                        source: space.source.clone(),
                        proof: format!("{}:initial-location:{}", space.source, location.0),
                    })
                    .collect(),
            )?
        } else {
            world
        };
        let mut actor_bindings = Vec::new();
        let mut action_bindings = Vec::new();
        for (offset, &actor) in actors.iter().enumerate() {
            actor_bindings.push(ActorBinding {
                person: actor,
                account: accounts[offset + first_person_account],
                capabilities: vec![
                    ActionCapability::Supplier,
                    ActionCapability::Employer,
                    ActionCapability::SocialContact,
                ],
                skills: BTreeMap::new(),
                location: space
                    .as_ref()
                    .and_then(|space| space.locations.get(&actor))
                    .copied(),
            });
            for action_id in 1..=5 {
                action_bindings.push(ActionBinding {
                    actor,
                    action_id,
                    cost_destinations: match action_id {
                        1 => vec![None],
                        2 => vec![Some(shop)],
                        _ => vec![],
                    },
                    provisions: if action_id == 2 {
                        vec![Provision {
                            from: shop,
                            resource: food,
                            amount: quantity(1_000)?,
                        }]
                    } else {
                        vec![]
                    },
                    payout_accounts: if action_id == 3 { vec![shop] } else { vec![] },
                });
            }
        }
        let world = world.with_bootstrap_bindings(actor_bindings, action_bindings)?;
        let (production, maintenance) = match (fuel_shortage, generator) {
            (true, Some(recipe)) => (
                vec![ProductionSchedule {
                    id: "generator".into(),
                    by: AccountOwner::Organization(org),
                    account: shop,
                    recipe,
                    quantity: quantity(1_000)?,
                    labor: quantity(1_000)?,
                    first_tick: 1,
                    every: 1,
                    access: ProductionAvailability::Granted,
                    // Covered by "overhaul": the runtime derives the state.
                    maintenance: ProductionAvailability::Granted,
                }],
                vec![MaintenanceSchedule {
                    id: "overhaul".into(),
                    by: AccountOwner::Organization(org),
                    account: shop,
                    provider: workshop.ok_or(RuntimeError::InvalidScenario)?,
                    covers: vec!["generator".into()],
                    resource: spare_parts,
                    quantity: quantity(2_000)?,
                    first_tick: 4,
                    every: 4,
                }],
            ),
            (false, None) => (vec![], vec![]),
            _ => return Err(RuntimeError::InvalidScenario),
        };
        let config = RuntimeConfig {
            version: 1,
            needs: NeedConfig::default(),
            activity_mapping: BTreeMap::from([
                (ActionKind::Eat, ActivityKind::Idle),
                (ActionKind::PurchaseFood, ActivityKind::Idle),
                (ActionKind::Work, ActivityKind::Working),
                (ActionKind::Rest, ActivityKind::Sleeping),
                (ActionKind::Socialize, ActivityKind::Socializing),
            ]),
            actors,
            max_commands: 10_000,
            max_events,
            max_pending: 128,
            max_step_n: 1_000,
            max_ticks: 10_000,
            production,
            maintenance,
        };
        let assumptions = if fuel_shortage {
            vec![
                if space.is_some() {
                    format!("{population} synthetic people; host-declared logical locations; no native game")
                } else {
                    format!("{population} synthetic people; no native environment or map")
                },
                "Absolute scarce fuel and spare parts; a generator recipe consumes fuel and a scheduled overhaul issues spare parts".into(),
                "Finite opening food and employer/personal credits; failure and recovery stay auditable events".into(),
                "Seed strategy v1: SHA256 little-endian seed and person ID; initial needs 35..64".into(),
            ]
        } else {
            vec![
                if space.is_some() {
                    format!("{population} synthetic people; host-declared logical locations; no native game")
                } else {
                    format!("{population} synthetic people; no native environment or map")
                },
                "Finite opening food and employer/personal credits; no scheduled production or recurring contracts in pipeline v1".into(),
                "Purchase consumes real seller food; work reserves and transfers employer funds; rest/social have finite need relief".into(),
                "Seed strategy v1: SHA256 little-endian seed and person ID; initial needs 35..64".into(),
            ]
        };
        let scenario = Self {
            schema_version: SCHEMA_VERSION,
            seed,
            world,
            config,
            accounts,
            assumptions,
            laboratory: true,
            laboratory_options: Some(options),
            laboratory_space: space,
            actor_selection_explicit: false,
        };
        scenario.validate()?;
        Ok(scenario)
    }
}
