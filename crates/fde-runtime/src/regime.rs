//! The regime phase (pipeline v2). Runtime-owned policy: core only validates
//! each act (a wage deferral, an issue, a transfer, a payment) as its own
//! receipted input.
//!
//! A regime is nothing but its table. Every `period_ticks`, after prices and
//! before the actors decide, each declared employer compares what it holds
//! with its declared payroll need. In distress it applies the first measure of
//! its table that is allowed and within its limits; out of distress it ends
//! its wage deferral and pays its open wage debts, oldest first, with what it
//! holds above the payroll need.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    economy::{AccountId, AccountOwner},
    justice::{CaseStage, Evidence, EvidencePolarity, Finding, LegalCase, OrderAction},
    people::{LegalStatus, LifeState},
    world::{
        ArrearsTerms, DissolutionWarrant, InterestRule, IssuerChannel, IssuerCommand, IssuerInput,
        LifecycleRequest, ObligationCommand, ObligationId, ObligationInput, ObligationKind,
        ObligationOutcome, ObligationStatus, OfferCommand, OfferInput, ProductionAvailability,
        ProductionCommand, ProductionEvidence, ProductionInput, ProductionOutcome, WageAllowance,
        WageAllowanceInput, WageDeferral, WageDeferralInput, World, WorldError,
    },
    world::{AssaultHarm, AssaultInput, WorldConfirmation},
};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};

use crate::prison::{
    Captive, Captives, Expulsion, Grudges, GuardHostage, Hurt, Inside, Opening, ParoleRecord,
    ResistDraw, Security, SecurityClass, Unrest,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::justice::JusticeCommand;
use crate::{
    ALLEGIANCE_PIPELINE_VERSION, Canonical, EventSpec, ReasonCode, RuntimeError,
    TRAVEL_PIPELINE_VERSION, emit, is_fatal_scheduled,
};

pub const REGIME_VERSION: u32 = 1;
pub const MAX_REGIME_PERIOD: u64 = 64;
pub const MAX_REGIME_EMPLOYERS: usize = 16;
pub const MAX_REGIME_MEASURES: usize = 8;
pub const MAX_REGIME_DUE_TICKS: u64 = 10_000;
pub const MAX_REGIME_POSITIONS: u32 = 10_000;
/// Wage debts one employer pays per period.
pub const MAX_REGIME_REPAYMENTS: usize = 16;
pub(crate) const REGIME_RULE: &str = "runtime.regime.v1";
const SOURCE: &str = "runtime.regime";

/// Validated, versioned regime table.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegimeConfig {
    pub version: u32,
    pub period_ticks: u64,
    /// Sorted and unique by `id`; each account appears once.
    pub employers: Vec<Employer>,
    /// The authority's levy on wages. Omitted while there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax: Option<TaxRule>,
    /// Who lends to residents short of money. Sorted and unique by `id`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lenders: Vec<Lender>,
    /// What may be done about a late debt. Sorted and unique by `id`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recovery: Vec<RecoveryProfile>,
    /// Who prosecutes a taking by force. Omitted while nobody does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offences: Option<OffenceRule>,
    /// The factions that declare no regard for the human condition, each
    /// with whom it has none for. Only a court of one of them may hold a
    /// debtor for life, and only such a debtor. Sorted and unique by
    /// `faction`, at most 16.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disregard: Vec<Disregard>,
    /// What follows from people belonging to several organizations.
    /// Omitted while nothing does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allegiance: Option<allegiance::Allegiance>,
    /// Who investigates for which court, by the skill of each. Sorted and
    /// unique by `court`. The unnamed staff of a court with none declared
    /// investigate at once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub investigators: Vec<court::Investigators>,
}

pub mod allegiance;
pub mod court;

/// One faction's declared disregard for the human condition: of the people
/// in `of` (everybody when empty), each relation read from the faction's
/// own side and its own record of members, friends and enemies.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Disregard {
    pub faction: OrganizationId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub of: Vec<Relation>,
}

/// The court that prosecutes takings without legal authority: the person
/// who did each one is tried on the offence record and, found guilty, held
/// for `term_ticks`. Core checks that `court` and `executor` hold the
/// authority in `jurisdiction`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OffenceRule {
    pub court: OrganizationId,
    pub executor: OrganizationId,
    pub jurisdiction: String,
    pub term_ticks: u64,
    /// Whether the court orders what a convicted robber holds returned to
    /// the account robbed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restitution: Option<Restitution>,
    /// How the people this court holds behave in custody, by their own
    /// character.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conduct: Option<Conduct>,
    /// Whether beatings and killings over loyalty are tried too: those of
    /// whoever is expelled, hunted, avenged or silenced.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub assaults: bool,
}

/// Restitution after a robbery: each offences turn the executor returns what
/// the convicted robber holds above `protected`, until all of it is back.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Restitution {
    pub protected: Quantity,
}

impl OffenceRule {
    fn is_valid(&self, world: &World) -> bool {
        let organizations = &world.institutions().organizations;
        organizations.contains_key(&self.court)
            && organizations.contains_key(&self.executor)
            && !self.jurisdiction.trim().is_empty()
            && self.jurisdiction.len() <= 64
            && (1..=1_000_000).contains(&self.term_ticks)
            && self
                .restitution
                .is_none_or(|restitution| restitution.protected >= Quantity::ZERO)
            && self
                .conduct
                .is_none_or(|conduct| conduct.is_valid() && placed(world, &conduct))
    }
}

/// Whether the accounts a jail's rules name are accounts the world has: its
/// store and its workshop's. What they hold at any time is another matter.
fn placed(world: &World, conduct: &Conduct) -> bool {
    let accounts = &world.economy().accounts;
    conduct.inside.is_none_or(|inside| {
        inside
            .store
            .is_none_or(|store| accounts.contains_key(&store))
            && inside
                .work
                .is_none_or(|work| accounts.contains_key(&work.employer))
    })
}

pub const MAX_REGIME_RECOVERY_PROFILES: usize = 8;
pub const MAX_REGIME_RECOVERY_STEPS: usize = 8;

/// The steps a creditor that names this profile may have taken against a
/// debtor, each once the debt is `after_ticks` past its due tick and grace.
/// `issuer` issues the legal orders and `executor` carries them out, in
/// `jurisdiction`; core checks that they hold the authority.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryProfile {
    pub id: String,
    pub issuer: OrganizationId,
    pub executor: OrganizationId,
    pub jurisdiction: String,
    /// Employers of the table whose late wage debts this profile recovers
    /// for their workers. Only the steps that take money or goods apply to
    /// an organization. Sorted and unique.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub employers: Vec<String>,
    /// Private enforcement: the creditor takes by force, with no legal order
    /// and no authority, and core records each taking as an offence.
    /// `issuer`, `executor` and `jurisdiction` are then unused. For now such
    /// a profile only takes money (garnish steps) for lenders.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// Who does the taking for a private profile: a member of the lender's
    /// organization, or the lender in person. Required exactly when
    /// `private`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collector: Option<PersonId>,
    /// Private profiles only: what the lender does about a collector who
    /// withholds the steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discipline: Option<Discipline>,
    /// Kin liability, private profiles only: what a garnish step does not
    /// get from the borrower it takes from the living members of the
    /// borrower's household, on the same share and protected balance.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kin: bool,
    /// Lawful profiles only: voluntary servitude is offered to the debtors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indenture: Option<Indenture>,
    /// Private profiles with a hostage step only: what a hostage held long
    /// enough works the debt off on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hostage_work: Option<HostageWork>,
    /// Whether a servitude under this profile also holds the debt at the
    /// price level it was entered at. Interest stands still either way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub servitude_fixes_prices: bool,
    /// Lawful profiles only: the orders an executor of this table will not
    /// carry out. At most 16.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refusals: Vec<Refusal>,
    /// Lawful profiles only: who the table appoints, in this order, when
    /// `executor` refuses an order. Each needs the authority to execute in
    /// `jurisdiction`. With none willing the order stands unexecuted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub substitutes: Vec<OrganizationId>,
    /// Lawful profiles only: what the table does about a servant who flees
    /// a servitude it ordered. Without it a fugitive stays at large.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pursuit: Option<Pursuit>,
    /// Lawful profiles only: which servants walk out of a servitude this
    /// table ordered, by their own character. Without it nobody flees
    /// unless a host says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flight: Option<Flight>,
    /// Lawful profiles only: how the people its court holds behave in
    /// custody, by their own character. Without it everybody is taken at
    /// once and serves the plain term.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conduct: Option<Conduct>,
    /// In ascending `after_ticks`.
    pub steps: Vec<RecoveryStep>,
}

/// Behaviour in custody. Each applies to a convict whose own recorded trait
/// is within the bounds of its `who`; `leader_trait` there names the trait
/// of the convict.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conduct {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resistance: Option<Resistance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub misconduct: Option<Misconduct>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escape: Option<Escape>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub good: Option<GoodConduct>,
    /// What a prisoner outside the bounds of character makes of the
    /// numbers and of what they stand to lose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reckoning: Option<Reckoning>,
    /// What a prisoner makes of the officers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grudges: Option<Grudges>,
    /// The rules of life inside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inside: Option<Inside>,
}

/// A prisoner's own reckoning. The chance they perceive of getting away,
/// in percent, is `base_chance` plus `chance_per_step` for each whole
/// `per_guard` people held for each guard (a living member of the
/// executor who is free). They try, to escape or to resist being taken,
/// when that chance is at least `dare_at`, plus `per_punishment_tick` for
/// each tick the table adds for it, plus `caution` scaled by their own
/// aversion to risk (all of it at 100, its opposite at -100). With
/// `breakout_at` people or more held for each guard, everybody held who
/// may still escape gets out at once.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reckoning {
    pub per_guard: u32,
    pub base_chance: u8,
    pub chance_per_step: u8,
    pub dare_at: u8,
    pub per_punishment_tick: u8,
    pub caution: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breakout_at: Option<u32>,
    /// Ticks added to the custody of somebody whose attempt to escape
    /// failed. An attempt succeeds by a draw from the run's seed at the
    /// chance above; a breakout needs no draw.
    #[serde(default, skip_serializing_if = "is_zero_ticks")]
    pub failed_ticks: u64,
    /// What a breakout does to the guards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub violence: Option<Violence>,
}

fn is_zero_ticks(ticks: &u64) -> bool {
    *ticks == 0
}

/// What the people breaking out do to the free guards. Most only run. With
/// `injure_at` people or more held for each guard the crowd injures every
/// guard, at `severity` for `heal_ticks`; with `kill_at` or more it kills
/// them. Whatever the numbers, somebody with a grudge against a guard (their
/// own organization and the guards' are hostile to each other, or the guard
/// is on record as having attacked them) settles it then, as `grudge` says.
/// An injured guard guards nobody until healed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Violence {
    pub severity: u8,
    pub heal_ticks: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub injure_at: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kill_at: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grudge: Option<GrudgeHarm>,
    /// The court tries each attack on a guard once the attacker is held
    /// again: found guilty of an injury, they are held this long more; of a
    /// killing or of taking a guard along, for life where the table has
    /// that step and this long otherwise. `None`: not tried.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tried: Option<u64>,
    /// Somebody takes a guard along.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hostage: Option<GuardHostage>,
}

/// What somebody does to a guard they have a grudge against.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrudgeHarm {
    Injure,
    Kill,
}

/// Good conduct: a convict within the bounds who has no incident and no
/// escape in this custody is let off `off_ppm` of the term. Never of
/// custody for life.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoodConduct {
    pub who: LeaderGate,
    pub off_ppm: u32,
}

/// Resisting being taken: the executor gets them only `delay_ticks` after
/// the order, and the custody is `added_ticks` longer for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resistance {
    pub who: LeaderGate,
    pub delay_ticks: u64,
    pub added_ticks: u64,
    /// Whether it works is a draw. `None`: it always delays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw: Option<ResistDraw>,
}

/// Misconduct inside: one incident each `every_ticks` held, `at_most` of
/// them in one custody, each making it `added_ticks` longer.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Misconduct {
    pub who: LeaderGate,
    pub every_ticks: u64,
    pub added_ticks: u64,
    pub at_most: u32,
}

/// Escape: out once `after_ticks` held, `at_most` times in one custody;
/// after that they give up and serve. The time away does not count and
/// each escape makes the custody `added_ticks` longer. The executor brings
/// them back once they are `recaptured_after` ticks away; with `None`
/// nobody goes after them.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Escape {
    pub who: LeaderGate,
    pub after_ticks: u64,
    pub added_ticks: u64,
    pub at_most: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recaptured_after: Option<u64>,
    /// The court tries each escape as its own offence once they are back:
    /// found guilty, they are held this long after the first custody ends.
    /// `None`: an escape only makes the custody `added_ticks` longer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tried: Option<u64>,
}

impl Conduct {
    fn is_valid(&self) -> bool {
        const MAX_ADDED: u64 = 1_000_000;
        self.resistance.is_none_or(|rule| {
            rule.who.is_valid()
                && rule.delay_ticks <= MAX_REGIME_DUE_TICKS
                && rule.added_ticks <= MAX_ADDED
                && rule.draw.is_none_or(|draw| draw.is_valid())
        }) && self.grudges.is_none_or(|rule| rule.is_valid())
            && self.inside.is_none_or(|rule| rule.is_valid())
            && self
                .inside
                .and_then(|rule| rule.gangs)
                .is_none_or(|rule| rule.chance_per_member == 0 || self.reckoning.is_some())
            && self.misconduct.is_none_or(|rule| {
                rule.who.is_valid()
                    && (1..=MAX_REGIME_DUE_TICKS).contains(&rule.every_ticks)
                    && rule.added_ticks <= MAX_ADDED
                    && (1..=1_000).contains(&rule.at_most)
            })
            && self.escape.is_none_or(|rule| {
                rule.who.is_valid()
                && rule.after_ticks <= MAX_REGIME_DUE_TICKS
                && rule.added_ticks <= MAX_ADDED
                && (1..=1_000).contains(&rule.at_most)
                && rule
                    .recaptured_after
                    .is_none_or(|after| after <= MAX_REGIME_DUE_TICKS)
                && rule
                    .tried
                    .is_none_or(|term| (1..=1_000_000).contains(&term))
                // The flat time or a trial, never both.
                && (rule.tried.is_none() || rule.added_ticks == 0)
            })
            && self
                .good
                .is_none_or(|rule| rule.who.is_valid() && (1..=1_000_000).contains(&rule.off_ppm))
            && self.reckoning.is_none_or(|rule| {
                (self.escape.is_some() || self.resistance.is_some())
                    && (1..=1_000).contains(&rule.per_guard)
                    && [
                        rule.base_chance,
                        rule.chance_per_step,
                        rule.dare_at,
                        rule.per_punishment_tick,
                        rule.caution,
                    ]
                    .iter()
                    .all(|percent| *percent <= 100)
                    && rule
                        .breakout_at
                        .is_none_or(|held| (1..=100_000).contains(&held))
                    && rule.failed_ticks <= 1_000_000
                    && rule.violence.is_none_or(|harm| {
                        rule.breakout_at.is_some()
                            && (1..=100).contains(&harm.severity)
                            && (1..=1_000_000).contains(&harm.heal_ticks)
                            && [harm.injure_at, harm.kill_at]
                                .iter()
                                .all(|at| at.is_none_or(|held| (1..=100_000).contains(&held)))
                            && (harm.injure_at.is_some()
                                || harm.kill_at.is_some()
                                || harm.grudge.is_some()
                                || harm.hostage.is_some())
                            && harm
                                .tried
                                .is_none_or(|term| (1..=1_000_000).contains(&term))
                            && harm.hostage.is_none_or(|rule| rule.is_valid())
                    })
            })
    }
}

impl Reckoning {
    /// The chance of getting away, in percent, that somebody perceives
    /// with `held` people held by `guards` guards.
    fn chance(&self, held: u64, guards: u64) -> u64 {
        let steps = match guards.checked_mul(u64::from(self.per_guard)) {
            Some(0) | None => u64::MAX,
            Some(per_step) => held / per_step,
        };
        u64::from(self.base_chance)
            .saturating_add(steps.saturating_mul(u64::from(self.chance_per_step)))
            .min(100)
    }

    /// Whether somebody of this aversion to risk tries, at `punishment`
    /// ticks added for it, with `held` held by `guards`.
    fn dares(
        &self,
        risk_aversion: i16,
        punishment: u64,
        (held, guards): (u64, u64),
        bonus: u64,
    ) -> bool {
        let weight = punishment
            .saturating_mul(u64::from(self.per_punishment_tick))
            .min(1_000);
        let need = i64::from(self.dare_at)
            + i64::try_from(weight).unwrap_or(1_000)
            + i64::from(self.caution) * i64::from(risk_aversion.clamp(-100, 100)) / 100;
        let chance = self.chance(held, guards).saturating_add(bonus).min(100);
        i64::try_from(chance).unwrap_or(100) >= need
    }

    /// Whether the attempt of `person` at `tick` succeeds: a draw from the
    /// run's seed at the chance with `held` held by `guards`.
    fn succeeds(
        &self,
        seed: u64,
        person: PersonId,
        tick: Tick,
        (held, guards): (u64, u64),
        bonus: u64,
    ) -> bool {
        let mix = |value: u64| {
            let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        mix(mix(mix(seed) ^ person.0) ^ tick.get()) % 100
            < self.chance(held, guards).saturating_add(bonus).min(100)
    }

    /// Whether so many are held for each guard that all get out at once.
    fn breaks_out(&self, held: u64, guards: u64) -> bool {
        self.breakout_at.is_some_and(|per_guard| {
            held > 0 && held >= guards.saturating_mul(u64::from(per_guard))
        })
    }
}

/// How many `jailer` holds, and how many of its living members are free
/// to guard them.
/// Somebody in solitary is not among the crowd, and somebody of high
/// security counts for as many as the table says.
fn crowd(
    c: &Canonical,
    jailer: OrganizationId,
    security: Option<Security>,
    tick: Tick,
) -> (u64, u64) {
    let held = crowd_held(&c.world, jailer)
        .into_iter()
        .filter(|person| !in_solitary(c, *person, tick))
        .map(|person| match security {
            Some(rule) if class_of(c, person) == SecurityClass::High => u64::from(rule.high_counts),
            _ => 1,
        })
        .sum();
    (held, guards(&c.world, &c.captives, jailer).len() as u64)
}

/// The first account of `owner` where `beside` is.
fn account_beside(world: &World, owner: AccountOwner, beside: AccountId) -> Option<AccountId> {
    let accounts = &world.economy().accounts;
    let site = accounts.get(&beside)?.location;
    accounts
        .values()
        .find(|account| account.owner == owner && account.location == site)
        .map(|account| account.id)
}

/// How much of `resource` is in `account`.
fn holds(world: &World, account: AccountId, resource: ResourceId) -> Quantity {
    world
        .economy()
        .accounts
        .get(&account)
        .and_then(|account| account.balances.get(&resource))
        .map_or(Quantity::ZERO, |balance| balance.available)
}

/// Who brings `good` to `person` held where `store` is: the guard who is
/// secretly theirs, or else the first free living member of an
/// organization they belong to or of their household, who keeps that much
/// there. The good goes
/// from the bringer's account to the prisoner's own there.
fn smuggle(
    c: &mut Canonical,
    person: PersonId,
    store: AccountId,
    good: crate::prison::Good,
    insider: Option<PersonId>,
) -> Result<Option<PersonId>, RuntimeError> {
    let Some(cell) = account_beside(&c.world, AccountOwner::Person(person), store) else {
        return Ok(None);
    };
    let mut bringers: Vec<PersonId> = insider.into_iter().collect();
    if let Some(prisoner) = c.world.people().get(&person) {
        let own = prisoner.relations.membership.into_iter().chain(
            prisoner
                .relations
                .affiliations
                .iter()
                .filter(|row| row.ended.is_none())
                .map(|row| row.organization),
        );
        for organization in own {
            if let Some(organization) = c.world.institutions().organizations.get(&organization) {
                bringers.extend(
                    organization
                        .members
                        .iter()
                        .filter(|row| row.left.is_none())
                        .map(|row| row.person),
                );
            }
        }
    }
    // And whoever is of their household.
    if let Some(household) = c.world.household_of(person) {
        bringers.extend(household.members.iter().copied());
    }
    for bringer in bringers {
        let free = bringer != person
            && !c.captives.contains_key(&bringer)
            && c.world.people().get(&bringer).is_some_and(|other| {
                other.life == LifeState::Alive
                    && !matches!(other.legal_status, LegalStatus::Detained { .. })
            });
        let Some(from) = free
            .then(|| account_beside(&c.world, AccountOwner::Person(bringer), store))
            .flatten()
        else {
            continue;
        };
        if holds(&c.world, from, good.resource) < good.amount {
            continue;
        }
        match c
            .world
            .transfer_resource(from, cell, good.resource, good.amount)
        {
            Ok(_) => return Ok(Some(bringer)),
            Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
            Err(_) => {}
        }
    }
    Ok(None)
}

/// One run of the workshop's recipe at `account` for somebody's period of
/// work. Whether it was made.
fn produced(
    c: &mut Canonical,
    account: AccountId,
    shop: crate::prison::Workshop,
    (case, tick): (&str, Tick),
) -> Result<bool, RuntimeError> {
    // Nothing is made at a place destroyed.
    if crate::is_razed(c, account) {
        return Ok(false);
    }
    let Some(by) = c
        .world
        .economy()
        .accounts
        .get(&account)
        .map(|account| account.owner)
    else {
        return Ok(false);
    };
    let granted = ProductionAvailability::Granted;
    let receipt = c.world.apply_production(ProductionInput {
        input_id: format!("regime:prison:{case}:{}:shop", tick.get()),
        observed_at: tick,
        source: SOURCE.into(),
        proof: REGIME_RULE.into(),
        command: ProductionCommand::Produce {
            by,
            plan: fde_core::economy::ProductionPlan {
                account,
                recipe: shop.recipe,
                quantity: shop.quantity,
                labor: shop.labor,
                access_granted: true,
                maintenance_current: true,
            },
            evidence: ProductionEvidence {
                access: granted,
                maintenance: granted,
                expires_at: tick,
            },
        },
    });
    match receipt {
        Ok(receipt) => Ok(receipt.outcome == ProductionOutcome::Completed),
        Err(error) if is_fatal_scheduled(&error) => Err(RuntimeError::World(error)),
        Err(_) => Ok(false),
    }
}

/// A jail's wrecked places and the repair under way.
trait RepairState {
    fn copied_state(self) -> (u32, Option<Tick>);
}

impl RepairState for Option<&crate::prison::Jail> {
    fn copied_state(self) -> (u32, Option<Tick>) {
        self.map_or((0, None), |jail| (jail.wrecked, jail.repair_until))
    }
}

/// A row of `person`'s own for what a riot told with `row` did to them or
/// had them do: the case they are held under and its debt, not those of
/// the case the riot is told with, which is kept as `told_with`.
fn own_row(
    c: &Canonical,
    (jailer, tick): (OrganizationId, Tick),
    person: PersonId,
    row: &Value,
) -> Value {
    let own = c
        .custody
        .iter()
        .filter(|(case, record)| {
            record.order.is_some()
                && record.escaped_at.is_none()
                && c.world
                    .justice()
                    .cases
                    .get(*case)
                    .is_some_and(|case| case.subject == person)
        })
        .map(|(case, _)| case.clone())
        .next()
        .unwrap_or_else(|| format!("riot:{}:{}", jailer.0, tick.get()));
    let mut entry = json!({
        "tick": tick, "debtor": person, "case": own, "jail": jailer,
        "told_with": row["case"].clone(),
    });
    if let Some((debt, _, _)) = debt_of_case(&c.world, &own) {
        entry["obligation"] = json!(debt);
    }
    entry
}

/// What a riot that began at `tick` does to `jailer`'s jail: goods
/// destroyed, places wrecked, records burned, people inside hurt or
/// killed by somebody else inside. Each is a row made from `row`.
fn riot_damage(
    c: &mut Canonical,
    (jailer, tick): (OrganizationId, Tick),
    (damage, store, places): (
        crate::prison::RiotDamage,
        Option<AccountId>,
        Option<crate::prison::Places>,
    ),
    row: &Value,
    rows: &mut Vec<Value>,
    blocked: &mut u64,
) -> Result<(), RuntimeError> {
    let fatal = |error: WorldError| RuntimeError::World(error);
    if let Some(store) = store.filter(|_| damage.goods_ppm > 0) {
        let kept: Vec<(ResourceId, Quantity)> =
            c.world
                .economy()
                .accounts
                .get(&store)
                .map_or_else(Vec::new, |account| {
                    account
                        .balances
                        .iter()
                        .map(|(resource, balance)| (*resource, balance.available))
                        .collect()
                });
        // Who is there to carry anything off, in turn: another one each
        // riot and each kind of good.
        let turn = c
            .jails
            .get(&jailer)
            .map_or(0, |jail| usize::try_from(jail.riots).unwrap_or(0));
        let rioters: Vec<PersonId> = crowd_held(&c.world, jailer)
            .into_iter()
            .filter(|person| !in_solitary(c, *person, tick))
            .collect();
        if let Some(jail) = c.jails.get_mut(&jailer) {
            jail.loot.retain(|person, _| rioters.contains(person));
        }
        let share = |of: Quantity, ppm: u32| {
            Quantity::from_scaled(
                i64::try_from(i128::from(of.scaled()) * i128::from(ppm) / 1_000_000).unwrap_or(0),
            )
            .unwrap_or(Quantity::ZERO)
        };
        for (index, (resource, available)) in kept.into_iter().enumerate() {
            let all = share(available, damage.goods_ppm);
            if all <= Quantity::ZERO {
                continue;
            }
            // Part of it is carried off by one of them.
            let mut carried = Quantity::ZERO;
            let wanted = share(all, damage.looted_ppm);
            if wanted > Quantity::ZERO
                && !rioters.is_empty()
                && let taker = rioters[(index + turn) % rioters.len()]
                && let Some(cell) = account_beside(&c.world, AccountOwner::Person(taker), store)
            {
                match c.world.transfer_resource(store, cell, resource, wanted) {
                    Ok(_) => {
                        carried = wanted;
                        let kept = c
                            .jails
                            .entry(jailer)
                            .or_default()
                            .loot
                            .entry(taker)
                            .or_default()
                            .entry(resource)
                            .or_insert(Quantity::ZERO);
                        *kept = add(*kept, wanted)?;
                        let mut entry = own_row(c, (jailer, tick), taker, row);
                        entry["act"] = json!("riot_looted");
                        entry["resource"] = json!(resource);
                        entry["amount"] = json!(wanted);
                        rows.push(entry);
                    }
                    Err(error) if is_fatal_scheduled(&error) => return Err(fatal(error)),
                    Err(_) => {}
                }
            }
            let lost =
                Quantity::from_scaled(all.scaled() - carried.scaled()).unwrap_or(Quantity::ZERO);
            if lost <= Quantity::ZERO {
                continue;
            }
            match c.world.destroy_stock(store, resource, lost, "riot") {
                Ok(_) => {
                    let mut entry = row.clone();
                    entry["act"] = json!("riot_damage");
                    entry["resource"] = json!(resource);
                    entry["amount"] = json!(lost);
                    rows.push(entry);
                }
                Err(error) if is_fatal_scheduled(&error) => return Err(fatal(error)),
                Err(_) => *blocked += 1,
            }
        }
    }
    if damage.places > 0 {
        let all = places.map_or(u32::MAX, |places| {
            places.blocks.saturating_mul(places.block_places)
        });
        let jail = c.jails.entry(jailer).or_default();
        let before = jail.wrecked;
        jail.wrecked = jail.wrecked.saturating_add(damage.places).min(all);
        if jail.wrecked > before {
            let mut entry = row.clone();
            entry["act"] = json!("places_wrecked");
            entry["places"] = json!(jail.wrecked - before);
            rows.push(entry);
        }
    }
    let of_jail = PersonId(jailer.0);
    if damage.records_chance > 0
        && roll(c.seed, of_jail, tick, 30) < u64::from(damage.records_chance)
    {
        // What a jail keeps is the sentences served in it: the records of
        // each court that issued one are lost, whoever runs the jail.
        let held: BTreeSet<PersonId> = crowd_held(&c.world, jailer).into_iter().collect();
        let courts: BTreeSet<OrganizationId> = c
            .world
            .justice()
            .orders
            .iter()
            .filter(|order| {
                order.action == OrderAction::Custody
                    && order.executed
                    && order.executor == Some(jailer)
                    && held.contains(&order.target)
            })
            .map(|order| order.issuer)
            .collect();
        for court in &courts {
            c.court_records_lost.insert(*court, tick);
        }
        if !courts.is_empty() {
            let mut entry = row.clone();
            entry["act"] = json!("records_burned");
            entry["courts"] = json!(courts);
            rows.push(entry);
        }
    }
    if damage.kill_chance == 0 && damage.hurt_chance == 0 {
        return Ok(());
    }
    let inside: Vec<PersonId> = crowd_held(&c.world, jailer)
        .into_iter()
        .filter(|person| !in_solitary(c, *person, tick))
        .collect();
    for (at, victim) in inside.iter().enumerate() {
        let standing = |c: &Canonical, person: &PersonId| {
            c.world
                .people()
                .get(person)
                .is_some_and(|person| person.life == LifeState::Alive)
        };
        if !standing(c, victim) {
            continue;
        }
        // Whoever holds most against them, or else the next one along.
        let others: Vec<PersonId> = inside
            .iter()
            .cycle()
            .skip(at + 1)
            .take(inside.len().saturating_sub(1))
            .copied()
            .filter(|other| standing(c, other))
            .collect();
        let Some(by) = others
            .iter()
            .copied()
            .enumerate()
            .max_by_key(|(order, other)| {
                (
                    c.world.regard(*other, *victim).hostility,
                    std::cmp::Reverse(*order),
                )
            })
            .map(|(_, other)| other)
        else {
            continue;
        };
        let (harm, act) = if roll(c.seed, *victim, tick, 31) < u64::from(damage.kill_chance) {
            (AssaultHarm::Kill, "riot_killed")
        } else if let Some(hurt) = damage
            .hurt
            .filter(|_| roll(c.seed, *victim, tick, 32) < u64::from(damage.hurt_chance))
        {
            (
                AssaultHarm::Injure {
                    severity: u16::from(hurt.severity),
                    heal_ticks: hurt.heal_ticks,
                },
                "riot_hurt",
            )
        } else {
            continue;
        };
        match allegiance::assault(
            c,
            AssaultInput {
                input_id: format!("regime:riot:{}:{}:{}", jailer.0, tick.get(), victim.0),
                observed_at: tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
                attacker: by,
                victim: *victim,
                harm,
            },
        ) {
            Ok(_) => {
                let mut entry = own_row(c, (jailer, tick), *victim, row);
                entry["act"] = json!(act);
                entry["by"] = json!(by);
                rows.push(entry);
            }
            Err(error) if is_fatal_scheduled(&error) => return Err(fatal(error)),
            Err(_) => *blocked += 1,
        }
    }
    Ok(())
}

/// What the input of a gang founded inside begins with.
const GANG_FOUNDED: &str = "regime:gang-founded:";

/// How somebody gets out.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Way {
    /// On their own, by the draw.
    Attempt,
    /// With everybody, in a breakout or a riot.
    Breakout,
    /// By a tunnel of their own, with so many others let through.
    Tunnel(u32),
    /// After somebody else.
    Follow(PersonId),
}

/// The turn of a jail at `tick`: ways out that are too old close, and once
/// a tick its unrest is reckoned where the table has it. Whether it riots
/// at this tick, and whether the riot began just now.
fn jail_turn(
    c: &mut Canonical,
    jailer: OrganizationId,
    rule: Option<Unrest>,
    (tick, period): (Tick, u64),
) -> (bool, bool) {
    if let Some(jail) = c.jails.get_mut(&jailer) {
        jail.openings
            .retain(|opening| tick.get() <= opening.tick.get().saturating_add(period));
        if jail.is_empty() {
            c.jails.remove(&jailer);
        }
    }
    let Some(rule) = rule else {
        return (false, false);
    };
    let mut began = false;
    if c.jails.get(&jailer).and_then(|jail| jail.reckoned_at) != Some(tick) {
        let held: Vec<PersonId> = crowd_held(&c.world, jailer)
            .into_iter()
            .filter(|person| !in_solitary(c, *person, tick))
            .collect();
        let officers = guards(&c.world, &c.captives, jailer).len() as u64;
        let wrecked = c
            .jails
            .get(&jailer)
            .map_or(0, |jail| u64::from(jail.wrecked));
        let over = (held.len() as u64)
            .saturating_add(wrecked)
            .saturating_sub(officers.saturating_mul(u64::from(rule.per_guard)));
        let hungry = held
            .iter()
            .filter(|person| {
                c.world.people().get(person).is_some_and(|person| {
                    person
                        .needs
                        .get(&fde_core::people::Need::Satiety)
                        .is_some_and(|satiety| satiety.get() < rule.hungry_below)
                })
            })
            .count() as u64;
        let rise = over
            .saturating_mul(u64::from(rule.per_over))
            .saturating_add(hungry.saturating_mul(u64::from(rule.per_hungry)));
        let jail = c.jails.entry(jailer).or_default();
        jail.unrest = jail
            .unrest
            .saturating_add(u32::try_from(rise).unwrap_or(u32::MAX))
            .saturating_sub(rule.calm);
        jail.reckoned_at = Some(tick);
        if jail.unrest >= rule.riot_at {
            jail.unrest = 0;
            jail.riot_at = Some(tick);
            jail.riots = jail.riots.saturating_add(1);
            began = true;
        }
    }
    (
        c.jails
            .get(&jailer)
            .is_some_and(|jail| jail.riot_at == Some(tick)),
        began,
    )
}

/// So many punishments of `person` by `jailer`: the jail is that much more
/// restless and they resent the officer who dealt with them.
fn punish(
    c: &mut Canonical,
    jailer: OrganizationId,
    (unrest, grudges): (Option<Unrest>, Option<Grudges>),
    person: PersonId,
    tick: Tick,
    times: u32,
) {
    if times == 0 {
        return;
    }
    if let Some(rule) = unrest.filter(|rule| rule.per_punishment > 0) {
        let jail = c.jails.entry(jailer).or_default();
        jail.unrest = jail
            .unrest
            .saturating_add(rule.per_punishment.saturating_mul(times));
    }
    if let Some(rule) = grudges {
        let officer = officer_for(c, jailer, person, tick);
        for _ in 0..times {
            resent(c, person, officer, rule.punished);
        }
    }
}

/// Whoever left a way out of `jailer` that `person` may take now.
fn opening_for(
    c: &Canonical,
    jailer: OrganizationId,
    person: PersonId,
    membership: Option<OrganizationId>,
    (tick, period): (Tick, u64),
    (places, own): (Option<crate::prison::Places>, Option<u32>),
) -> Option<PersonId> {
    c.jails.get(&jailer)?.openings.iter().find_map(|opening| {
        // A tunnel is from one block; a gang goes with whom it meets.
        let near = match opening.organization {
            None => places.is_none() || own == block_of(c, opening.by),
            Some(_) => meets(c, places, tick, own, opening.by),
        };
        (near
            && opening.by != person
            && tick.get() <= opening.tick.get().saturating_add(period)
            && opening.places != Some(0)
            && opening
                .organization
                .is_none_or(|organization| membership == Some(organization)))
        .then_some(opening.by)
    })
}

/// Somebody went out after `by`: one place less where they are counted.
fn follow_through(c: &mut Canonical, jailer: OrganizationId, by: PersonId) {
    if let Some(opening) = c.jails.get_mut(&jailer).and_then(|jail| {
        jail.openings
            .iter_mut()
            .find(|opening| opening.by == by && opening.places != Some(0))
    }) && let Some(places) = opening.places.as_mut()
    {
        *places -= 1;
    }
}

/// Somebody held by `jailer` whose organization and `own` are hostile to
/// each other: the first of them, by id.
fn rival_of(
    c: &Canonical,
    jailer: OrganizationId,
    (person, own): (PersonId, OrganizationId),
    tick: Tick,
    (places, block): (Option<crate::prison::Places>, Option<u32>),
) -> Option<PersonId> {
    let organizations = &c.world.institutions().organizations;
    let hostile = |from: OrganizationId, to: OrganizationId| {
        organizations.get(&from).is_some_and(|organization| {
            organization
                .relations
                .iter()
                .any(|relation| relation.target == to && relation.hostility > relation.trust)
        })
    };
    crowd_held(&c.world, jailer).into_iter().find(|other| {
        *other != person
            && !in_solitary(c, *other, tick)
            && meets(c, places, tick, block, *other)
            && c.world
                .people()
                .get(other)
                .and_then(|other| other.relations.membership)
                .is_some_and(|theirs| {
                    theirs != own && (hostile(own, theirs) || hostile(theirs, own))
                })
            && allegiance::stance(c, person, *other) != allegiance::Stance::Spare
    })
}

/// The debt a custody case goes back to, the wallet it is owed from and
/// its resource: for a case of an unpaid debt or of what followed from it.
fn debt_of_case(world: &World, case_id: &str) -> Option<(ObligationId, AccountId, ResourceId)> {
    // `debt:{id}`, or `flight:{id}:{tick}` for walking out of working it off.
    let sentence = sentence_of(case_id);
    let id: u64 = match sentence.strip_prefix("debt:") {
        Some(id) => id.parse().ok()?,
        None => sentence
            .strip_prefix("flight:")?
            .split(':')
            .next()?
            .parse()
            .ok()?,
    };
    world
        .obligations()
        .iter()
        .find(|debt| {
            debt.id.0 == id
                && matches!(
                    debt.status,
                    ObligationStatus::Open | ObligationStatus::Defaulted
                )
        })
        .map(|debt| (debt.id, debt.terms.debtor, debt.terms.resource))
}

/// The records of the custodies of `person` under way.
fn records_of(c: &Canonical, person: PersonId) -> impl Iterator<Item = &CustodyRecord> {
    let cases = &c.world.justice().cases;
    c.custody
        .iter()
        .filter(move |(case, _)| cases.get(*case).is_some_and(|case| case.subject == person))
        .map(|(_, record)| record)
}

/// How closely `person` is held: high for an escape or an attempt, an
/// attack of theirs on record or custody for life; normal for anything
/// else on the record of a custody under way; low otherwise.
pub(crate) fn class_of(c: &Canonical, person: PersonId) -> SecurityClass {
    if records_of(c, person).any(|record| record.escapes > 0 || record.failed > 0)
        || c.world
            .assaults()
            .iter()
            .any(|receipt| receipt.input.attacker == person)
        || held_for_life(&c.world, person)
    {
        SecurityClass::High
    } else if records_of(c, person).any(|record| {
        record.incidents > 0
            || record.finds > 0
            || record.fights > 0
            || record.solitary > 0
            || record.refused_work
    }) {
        SecurityClass::Normal
    } else {
        SecurityClass::Low
    }
}

/// The block `person` is kept in.
fn block_of(c: &Canonical, person: PersonId) -> Option<u32> {
    records_of(c, person).find_map(|record| record.block)
}

/// Whether somebody of block `own` meets `other` at `tick`: always where
/// the jail has no blocks, otherwise in one block or where the routine
/// brings everybody together.
fn meets(
    c: &Canonical,
    places: Option<crate::prison::Places>,
    tick: Tick,
    own: Option<u32>,
    other: PersonId,
) -> bool {
    places.is_none_or(|places| places.mixes(tick) || own == block_of(c, other))
}

/// How many `jailer` keeps in solitary at `tick`.
fn in_solitary_count(c: &Canonical, jailer: OrganizationId, tick: Tick) -> u32 {
    crowd_held(&c.world, jailer)
        .into_iter()
        .filter(|person| in_solitary(c, *person, tick))
        .count() as u32
}

/// Whether `person`, held where `store` is, holds the weapon: a custody
/// of theirs under way says so and the good is in what they keep there.
fn armed(c: &Canonical, person: PersonId, store: AccountId, weapon: crate::prison::Weapon) -> bool {
    records_of(c, person).any(|record| record.weapon)
        && account_beside(&c.world, AccountOwner::Person(person), store)
            .is_some_and(|cell| holds(&c.world, cell, weapon.good.resource) >= weapon.good.amount)
}

/// The weapon goes from what `from` keeps where `store` is to what `to`
/// keeps there, and the custody of each says so. `to` is the person whose
/// turn it is: their record is the caller's to mark.
fn hand_weapon(
    c: &mut Canonical,
    (from, to): (PersonId, PersonId),
    store: AccountId,
    weapon: crate::prison::Weapon,
) -> Result<bool, RuntimeError> {
    let cells = account_beside(&c.world, AccountOwner::Person(from), store).zip(account_beside(
        &c.world,
        AccountOwner::Person(to),
        store,
    ));
    let Some((theirs, own)) = cells else {
        return Ok(false);
    };
    match c
        .world
        .transfer_resource(theirs, own, weapon.good.resource, weapon.good.amount)
    {
        Ok(_) => Ok(true),
        Err(error) if is_fatal_scheduled(&error) => Err(RuntimeError::World(error)),
        Err(_) => Ok(false),
    }
}

/// The custodies of `person` under way say whether they hold the weapon.
fn mark_weapon(c: &mut Canonical, person: PersonId, holds: bool) {
    let cases: Vec<String> = c
        .custody
        .keys()
        .filter(|case| {
            c.world
                .justice()
                .cases
                .get(*case)
                .is_some_and(|case| case.subject == person)
        })
        .cloned()
        .collect();
    for (index, case) in cases.iter().enumerate() {
        if let Some(record) = c.custody.get_mut(case) {
            record.weapon = holds && index == 0;
        }
    }
}

/// Whether the jail has a place in solitary left at `tick`: always, where
/// it declares no places. Every way into solitary goes by this.
fn solitary_room(
    c: &Canonical,
    places: Option<crate::prison::Places>,
    jailer: Option<OrganizationId>,
    tick: Tick,
) -> bool {
    places
        .zip(jailer)
        .is_none_or(|(places, jailer)| in_solitary_count(c, jailer, tick) < places.solitary_places)
}

/// Whether `person` is in solitary at `tick`.
fn in_solitary(c: &Canonical, person: PersonId, tick: Tick) -> bool {
    records_of(c, person).any(|record| record.solitary_until.is_some_and(|until| tick < until))
}

/// A draw from the run's seed for `person` at `tick`, from 0 to 99. `salt`
/// tells the draws of one person at one tick apart.
fn roll(seed: u64, person: PersonId, tick: Tick, salt: u64) -> u64 {
    let mix = |value: u64| {
        let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    mix(mix(mix(mix(seed) ^ person.0) ^ tick.get()) ^ salt) % 100
}

/// The officer of `jailer` who deals with `person` at `tick`: one of those
/// fit to guard, by turns.
fn officer_for(
    c: &Canonical,
    jailer: OrganizationId,
    person: PersonId,
    tick: Tick,
) -> Option<PersonId> {
    let fit = guards(&c.world, &c.captives, jailer);
    let turn =
        usize::try_from(person.0.wrapping_add(tick.get()) % (fit.len().max(1) as u64)).unwrap_or(0);
    fit.get(turn).copied()
}

/// `person` resents `officer` by so much more, where the table keeps
/// grudges.
fn resent(c: &mut Canonical, person: PersonId, officer: Option<PersonId>, amount: u8) {
    if amount > 0
        && let Some(officer) = officer
    {
        // Somebody unknown or the same person is nobody to resent.
        let _ = c.world.shift_regard(person, officer, 0, i16::from(amount));
    }
}

/// Whether `person` holds a grudge against `guard`: their organization and
/// the jailer's are hostile to each other, the guard attacked them before,
/// or their hostility toward the guard is at the level the table declares.
fn has_grudge(
    world: &World,
    grudge_at: Option<u8>,
    jailer: OrganizationId,
    person: PersonId,
    guard: PersonId,
) -> bool {
    let organizations = &world.institutions().organizations;
    let own = world
        .people()
        .get(&person)
        .and_then(|person| person.relations.membership);
    let hostile = |from: OrganizationId, to: OrganizationId| {
        organizations.get(&from).is_some_and(|organization| {
            organization
                .relations
                .iter()
                .any(|relation| relation.target == to && relation.hostility > relation.trust)
        })
    };
    own.is_some_and(|own| own != jailer && (hostile(own, jailer) || hostile(jailer, own)))
        || world
            .assaults()
            .iter()
            .any(|receipt| receipt.input.attacker == guard && receipt.input.victim == person)
        || grudge_at.is_some_and(|at| world.regard(person, guard).hostility >= i16::from(at))
}

/// The living members of `jailer` who are free and fit to guard: not
/// injured, not held by a court and not taken along by somebody.
fn guards(world: &World, taken: &Captives, jailer: OrganizationId) -> Vec<PersonId> {
    world
        .institutions()
        .organizations
        .get(&jailer)
        .map_or_else(Vec::new, |organization| {
            organization
                .members
                .iter()
                .filter(|row| row.left.is_none())
                .map(|row| row.person)
                .filter(|person| !taken.contains_key(person))
                .filter(|person| {
                    world.people().get(person).is_some_and(|person| {
                        person.life == LifeState::Alive
                            && person.injured_until.is_none()
                            && !matches!(person.legal_status, LegalStatus::Detained { .. })
                    })
                })
                .collect()
        })
}

/// What `person`, breaking out of the custody of `jailer`, does to each
/// guard fit to guard: the worst of what the crowd does and what a grudge of
/// their own asks. Somebody who takes a guard along takes the first one the
/// crowd leaves alone; what their grudge asks of that one waits.
fn breakout_harm(
    c: &Canonical,
    violence: Violence,
    ((held, guards_then), riot): ((u64, u64), bool),
    (jailer, grudge_at): (OrganizationId, Option<u8>),
    (person, takes): (PersonId, bool),
) -> Vec<(PersonId, AssaultHarm)> {
    let injure = AssaultHarm::Injure {
        severity: u16::from(violence.severity),
        heal_ticks: violence.heal_ticks,
    };
    let reached = |at: Option<u32>| {
        at.is_some_and(|per_guard| held >= guards_then.saturating_mul(u64::from(per_guard)))
    };
    let crowd = if reached(violence.kill_at) {
        Some(AssaultHarm::Kill)
    } else if riot || reached(violence.injure_at) {
        // A riot hurts the officers whatever the numbers.
        Some(injure)
    } else {
        None
    };
    let mut takes = takes && crowd.is_none();
    guards(&c.world, &c.captives, jailer)
        .into_iter()
        .filter_map(|guard| {
            if takes {
                takes = false;
                return Some((guard, AssaultHarm::Seize));
            }
            let grudge = violence
                .grudge
                .filter(|_| has_grudge(&c.world, grudge_at, jailer, person, guard))
                .map(|harm| match harm {
                    GrudgeHarm::Kill => AssaultHarm::Kill,
                    GrudgeHarm::Injure => injure,
                });
            let harm = match (crowd, grudge) {
                (Some(AssaultHarm::Kill), _) | (_, Some(AssaultHarm::Kill)) => AssaultHarm::Kill,
                (Some(harm), _) | (None, Some(harm)) => harm,
                (None, None) => return None,
            };
            Some((guard, harm))
        })
        .collect()
}

/// Everybody `jailer` holds.
fn crowd_held(world: &World, jailer: OrganizationId) -> BTreeSet<PersonId> {
    let detained = |person: PersonId| {
        world.people().get(&person).is_some_and(|person| {
            person.life == LifeState::Alive
                && matches!(person.legal_status, LegalStatus::Detained { .. })
        })
    };
    world
        .justice()
        .orders
        .iter()
        .filter(|order| {
            order.action == OrderAction::Custody
                && order.executed
                && order.executor == Some(jailer)
                && detained(order.target)
        })
        .map(|order| order.target)
        .collect()
}

/// What a custody under way has been through, by case. Kept while the case
/// is open.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustodyRecord {
    /// At large since this tick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escaped_at: Option<Tick>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub escapes: u32,
    /// The latest custody order this case issued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<u64>,
    /// An order to bring them back is out.
    #[serde(default, skip_serializing_if = "is_false")]
    pub returning: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub incidents: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_incident: Option<Tick>,
    /// Attempts to escape that failed, and the tick of the latest.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub failed: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_attempt: Option<Tick>,
    /// Times they got away from being taken, until when they are away
    /// for the latest, and the ticks away so far.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub evasions: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evading_until: Option<Tick>,
    #[serde(default, skip_serializing_if = "is_zero_ticks")]
    pub away: u64,
    /// They hold a tool; since when the time to get one runs.
    #[serde(default, skip_serializing_if = "is_false")]
    pub tool: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_since: Option<Tick>,
    /// They hold a weapon; how many were found on them.
    #[serde(default, skip_serializing_if = "is_false")]
    pub weapon: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub weapon_finds: u32,
    /// Tools and tunnels found on them.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub finds: u32,
    /// Ticks dug.
    #[serde(default, skip_serializing_if = "is_zero_ticks")]
    pub dug: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solitary_until: Option<Tick>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub solitary: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fights: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_fight: Option<Tick>,
    /// Regime periods worked inside, and whether they refused to.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub worked: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub refused_work: bool,
    /// A rival's member approached them in this custody.
    #[serde(default, skip_serializing_if = "is_false")]
    pub approached: bool,
    /// The parole hearing was held.
    #[serde(default, skip_serializing_if = "is_false")]
    pub parole_heard: bool,
    /// A guard with a grudge of their own treats them harder.
    #[serde(default, skip_serializing_if = "is_false")]
    pub harder: bool,
    /// The block they are kept in, where the jail has blocks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<u32>,
}

/// Per case id.
pub type Custodies = BTreeMap<String, CustodyRecord>;

/// Everybody who has escaped custody as often as a table allowed.
pub type Escapers = BTreeSet<PersonId>;

/// A hostage held for `after_ticks` offers to work off the debt for the
/// organization that owns `employer`, on the holder's `terms`. The offer is
/// the hostage's own act and no offence; the debtor owes them nothing.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostageWork {
    pub after_ticks: u64,
    pub employer: AccountId,
    /// The terms where no entry of `relations` applies.
    pub terms: HostageTerms,
    /// Who puts the hostage to work.
    #[serde(default, skip_serializing_if = "HostageWorkBy::is_offer")]
    pub by: HostageWorkBy,
    /// Terms by who the debtor is to the holder; the first that applies.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<RelationTerms>,
    /// With `by: offer`: the hostage offers only while the debtor holds
    /// less than the debt.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unless_debtor_can_pay: bool,
}

/// Who puts a hostage held long enough to work.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum HostageWorkBy {
    /// The hostage, by offering. No offence.
    #[default]
    Offer,
    /// The holder's collector, with no order: the bondage of the hostage,
    /// a second offence, and each taking from them one more. The debt keeps
    /// growing. Bondage terms only.
    Force,
    /// The court of the holder's faction, where it makes servitude lawful:
    /// `issuer` orders the hostage into servitude and `executor` carries it
    /// out and takes what they hold. Harsh terms only. A holder who is a
    /// person alone has no court: they force.
    Court {
        issuer: OrganizationId,
        executor: OrganizationId,
        jurisdiction: String,
    },
}

impl HostageWorkBy {
    fn is_offer(&self) -> bool {
        *self == Self::Offer
    }
}

/// The terms for one kind of debtor.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelationTerms {
    pub who: Relation,
    pub terms: HostageTerms,
}

/// Who a debtor is to the holder of the hostage.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Relation {
    /// A member of the holder's own organization.
    OwnFaction,
    /// Somebody who left the holder's organization.
    FormerMember,
    /// Somebody on record as having robbed the holder.
    Robber,
    /// A member of an organization the holder's trusts more than it is
    /// hostile to.
    Ally,
    /// A member of an organization the holder's is more hostile to than it
    /// trusts.
    Enemy,
    /// A member of the named organization.
    Faction { organization: OrganizationId },
    /// The named person.
    Person { person: PersonId },
    /// A member of no organization.
    Unaffiliated,
    /// Somebody who has escaped custody as often as a table allowed. Read
    /// only where a faction declares whom it has no regard for.
    Escaper,
}

impl HostageWork {
    /// The terms for a hostage held over a debt of `debtor`.
    pub fn terms_for(&self, world: &World, holder: AccountOwner, debtor: PersonId) -> HostageTerms {
        self.relations
            .iter()
            .find(|entry| related(world, holder, entry.who, debtor))
            .map_or(self.terms, |entry| entry.terms)
    }
}

/// Pursuit of a servant who fled a court-ordered servitude.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pursuit {
    /// The fugitive is found and brought back once this long away.
    pub after_ticks: u64,
    /// The court tries the flight once they are back; found guilty, they
    /// are held this long. `None`: the flight is not tried.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custody_ticks: Option<u64>,
}

/// Who flees a court-ordered servitude: a servant whose own recorded
/// `servant_trait` is within the bounds walks out once they have served
/// `after_ticks`, and again that long after being brought back. A servant
/// outside the bounds serves the term.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flight {
    pub servant_trait: LeaderTrait,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most: Option<i16>,
    pub after_ticks: u64,
}

impl Flight {
    fn gate(&self) -> LeaderGate {
        LeaderGate {
            leader_trait: self.servant_trait,
            at_least: self.at_least,
            at_most: self.at_most,
        }
    }
}

/// The allegation of every case the regime opens for a flight.
const FLIGHT: &str = "flight_from_servitude";
/// The allegation of every case the regime opens for an escape from custody.
const ESCAPE: &str = "escape_from_custody";

/// A kind of order an executor carries out against a person.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderKind {
    Garnish,
    Seize,
    Servitude,
    Custody,
    Exile,
    Death,
}

impl OrderKind {
    fn name(self) -> &'static str {
        match self {
            Self::Garnish => "garnish",
            Self::Seize => "seize",
            Self::Servitude => "servitude",
            Self::Custody => "custody",
            Self::Exile => "exile",
            Self::Death => "death",
        }
    }
}

/// An executor's declared stance: it carries out no order of the kinds in
/// `orders` (every kind when empty) against the people in `against`
/// (anybody when empty), each relation read from the executor's side.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refusal {
    pub executor: OrganizationId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orders: Vec<OrderKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub against: Vec<Relation>,
}

/// Whether `person` stands in relation `who` to `holder`.
fn related(world: &World, holder: AccountOwner, who: Relation, person: PersonId) -> bool {
    let membership = world
        .people()
        .get(&person)
        .and_then(|person| person.relations.membership);
    let own = match holder {
        AccountOwner::Organization(id) => world.institutions().organizations.get(&id),
        AccountOwner::Person(_) => None,
    };
    let stance = |ally: bool| {
        own.zip(membership).is_some_and(|(own, other)| {
            own.relations.iter().any(|relation| {
                relation.target == other
                    && if ally {
                        relation.trust > relation.hostility
                    } else {
                        relation.hostility > relation.trust
                    }
            })
        })
    };
    match who {
        Relation::OwnFaction => own.is_some_and(|own| Some(own.id) == membership),
        Relation::FormerMember => own.is_some_and(|own| {
            Some(own.id) != membership
                && own
                    .members
                    .iter()
                    .any(|row| row.person == person && row.left.is_some())
        }),
        Relation::Robber => world
            .robberies()
            .iter()
            .any(|robbery| robbery.input.robber == person && robbery.victim == holder),
        Relation::Ally => stance(true),
        Relation::Enemy => stance(false),
        Relation::Faction { organization } => membership == Some(organization),
        Relation::Person { person: named } => named == person,
        Relation::Unaffiliated => membership.is_none(),
        // The runtime's own record, read where a court asks.
        Relation::Escaper => false,
    }
}

/// Who carries out an order of `kind` against `person` over `obligation`:
/// the profile's executor, or the first substitute that does not refuse it.
/// A refusal goes on `refused`, with whoever was appointed instead.
fn appoint(
    c: &Canonical,
    profile: &RecoveryProfile,
    kind: OrderKind,
    (obligation, person, tick): (ObligationId, PersonId, Tick),
    refused: &mut Vec<Value>,
) -> Option<OrganizationId> {
    let world = &c.world;
    // An order is carried out by somebody: an executor with nobody alive,
    // free and unhurt is passed over like one that refuses. Custody is
    // carried out act by act in `pursue`, which asks for an officer where
    // the act needs one.
    let staffed = |executor: OrganizationId| {
        kind == OrderKind::Custody || !guards(world, &c.captives, executor).is_empty()
    };
    if profile.refusals.is_empty() && staffed(profile.executor) {
        return Some(profile.executor);
    }
    let refuses = |executor: OrganizationId| {
        profile.refusals.iter().any(|stance| {
            stance.executor == executor
                && (stance.orders.is_empty() || stance.orders.contains(&kind))
                && (stance.against.is_empty()
                    || stance.against.iter().any(|who| {
                        related(world, AccountOwner::Organization(executor), *who, person)
                    }))
        })
    };
    let mut refused_by = Vec::new();
    let mut nobody_at = Vec::new();
    let mut acting = None;
    for executor in std::iter::once(profile.executor).chain(profile.substitutes.iter().copied()) {
        if refuses(executor) {
            refused_by.push(executor);
        } else if !staffed(executor) {
            nobody_at.push(executor);
        } else {
            acting = Some(executor);
            break;
        }
    }
    if !refused_by.is_empty() || !nobody_at.is_empty() {
        let mut row = json!({
            "obligation": obligation.0,
            "debtor": person,
            "order": kind.name(),
            "refused_by": refused_by,
            "executor": acting,
            "tick": tick,
        });
        if !nobody_at.is_empty() {
            row["nobody_at"] = json!(nobody_at);
        }
        refused.push(row);
    }
    acting
}

/// The terms a holder gives a hostage who works off the debt.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum HostageTerms {
    /// A volunteer's: the debt stands still, no other step runs, they pay
    /// `share_ppm` of what they hold each turn, and the term ends the debt.
    Voluntary { term_ticks: u64, share_ppm: u32 },
    /// The debt stands still, no other step runs and the term ends the
    /// debt, but each turn they pay all they hold above `protected`.
    Harsh {
        term_ticks: u64,
        protected: Quantity,
    },
    /// None: they pay all they hold above `protected` until the debt is
    /// paid; it keeps growing and every other step goes on.
    Bondage { protected: Quantity },
}

impl HostageTerms {
    fn name(self) -> &'static str {
        match self {
            Self::Voluntary { .. } => "voluntary",
            Self::Harsh { .. } => "harsh",
            Self::Bondage { .. } => "bondage",
        }
    }
}

/// Voluntary servitude offered by a lawful table. A late debtor whose next
/// step ahead is a prosecution, an exile, a death or a forced servitude
/// binds themself to the organization that owns `employer` for `term_ticks`
/// instead, while fewer than `places` volunteers serve that employer. The
/// debt stands still, no other step runs, the debtor pays
/// `share_ppm` of what they hold each recovery turn, and what is left when
/// the term is served is written off. It is no offence.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Indenture {
    pub employer: AccountId,
    pub term_ticks: u64,
    pub share_ppm: u32,
    pub places: u32,
    /// What a volunteer keeps to live on: only what they hold above it
    /// counts towards paying the debt off and leaving. Nothing by default.
    #[serde(default, skip_serializing_if = "keeps_nothing")]
    pub keeps: Quantity,
}

fn keeps_nothing(keeps: &Quantity) -> bool {
    *keeps == Quantity::ZERO
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryStep {
    pub after_ticks: u64,
    pub kind: RecoveryKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RecoveryKind {
    /// Private profiles only: the collector binds the debtor to work for the
    /// declared employer whose account is `employer`. While the debt is open the bound take no
    /// other paid work, cannot travel, and are offered that employer's
    /// positions before anyone else. Nothing is paid by it; a garnish step
    /// of the same profile takes the wage. Runs beside the taking of money.
    Bond { employer: AccountId },
    /// Private profiles only: the collector injures the debtor at `severity`
    /// (1..=100). The injured do no work for `heal_ticks`. Nothing is paid by
    /// it, and nobody is injured again before healing. Runs beside the
    /// taking of money.
    Injure { severity: u16, heal_ticks: u64 },
    /// Each period, `share_ppm` of what the debtor holds above `protected`
    /// pays the debt, under a seizure order.
    Garnish { share_ppm: u32, protected: Quantity },
    /// The debtor's `good` is taken into the executor's `custody` account,
    /// as much as covers the debt at `unit_price`, and sold at that price to
    /// `buyer` if it can pay. The proceeds pay the debt; what is left over
    /// returns to the debtor. Nothing is taken that cannot be sold.
    Seize {
        good: ResourceId,
        buyer: AccountId,
        unit_price: Quantity,
        custody: AccountId,
    },
    /// The issuer opens a case for the unpaid debt, with the ledger as
    /// evidence, and takes it to a hearing. If the debt is still owed at the
    /// finding the debtor is found guilty and held in custody for
    /// `term_ticks`; otherwise innocent. Release ends the custody, not the
    /// debt, and money is still taken by the other steps meanwhile.
    Prosecute { term_ticks: u64 },
    /// As `Prosecute`, but whoever is found guilty is never released.
    /// Lawful profiles only, and only where the issuer is ruled by one
    /// office or one leader. Not together with `Prosecute`.
    LifeCustody,
    /// The debtor is killed under a death order the issuer issues and the
    /// executor carries out. What they held pays the debt as far as it goes
    /// and the creditor writes off the rest.
    Kill,
    /// Private profiles only: the collector takes a living member of the
    /// debtor's household hostage and holds them, one for a debt at a time.
    /// A hostage does not work or travel and is free when the debt is
    /// closed, the lender is gone, or a court frees them. Nothing is paid
    /// by it; each taking is an offence.
    Hostage,
    /// Lawful profiles only: forced servitude. The issuer orders it and the
    /// executor, the police of the table, carries it out: the debtor works
    /// for the organization that owns `employer` for `term_ticks`. The debt
    /// stands still, no other step runs, the executor takes each recovery
    /// turn what the servant holds above `protected`, and what is left when
    /// the term is served is written off.
    Servitude {
        employer: AccountId,
        term_ticks: u64,
        protected: Quantity,
    },
    /// Private profiles only: the collector kills over the debt, with no
    /// order: a living member of the debtor's household first where the
    /// profile reaches it, then the debtor. One killing a turn for a debtor.
    /// Nothing is settled; each killing is an offence.
    Slay,
    /// The debtor is expelled from the organization they belong to, under an
    /// exile order. They stay in the world, unfactioned, and still owe. A
    /// debtor with no organization is left alone. Money is still taken by
    /// the other steps.
    Exile,
    /// For an organization only. Under a court's dissolution order what it
    /// holds pays the wages it owes, oldest first, the workers write off the
    /// rest, and the organization is dissolved into `successor`, with
    /// `receiver`, a member of the successor, accepting it. All of it or
    /// none: core refuses to dissolve an organization the scenario has not
    /// marked as dissolvable.
    Dissolve {
        successor: OrganizationId,
        receiver: PersonId,
    },
}

impl RecoveryKind {
    /// A step against the person that does not replace the taking of money.
    fn prosecutes(&self) -> bool {
        matches!(
            self,
            Self::Prosecute { .. }
                | Self::LifeCustody
                | Self::Exile
                | Self::Injure { .. }
                | Self::Bond { .. }
                | Self::Slay
                | Self::Hostage
        )
    }

    /// A step a debtor would enter servitude to avoid.
    fn harsh(&self) -> bool {
        matches!(
            self,
            Self::Prosecute { .. }
                | Self::LifeCustody
                | Self::Kill
                | Self::Exile
                | Self::Servitude { .. }
        )
    }
}

/// After `dismiss_after_turns` recovery turns in which the collector
/// withheld steps that were due, the lender dismisses them and the next
/// living, free member of its organization takes the role.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Discipline {
    pub dismiss_after_turns: u32,
}

/// What the collector of a private profile does with the steps that are due.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CollectorStance {
    CarryOut,
    /// Nothing is carried out before `until`.
    Delay {
        until: Tick,
    },
    Refuse,
}

impl CollectorStance {
    fn withholds(self, tick: Tick) -> bool {
        match self {
            CollectorStance::CarryOut => false,
            CollectorStance::Delay { until } => tick < until,
            CollectorStance::Refuse => true,
        }
    }

    fn name(self) -> &'static str {
        match self {
            CollectorStance::CarryOut => "carry_out",
            CollectorStance::Delay { .. } => "delay",
            CollectorStance::Refuse => "refuse",
        }
    }
}

/// Who holds a private profile's collector role now, and how.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectorState {
    pub acting: PersonId,
    pub stance: CollectorStance,
    pub withheld_turns: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dismissed: Vec<PersonId>,
}

/// Per private profile id; absent while the declared collector carries out
/// every step.
pub type CollectorStates = BTreeMap<String, CollectorState>;

/// The host command: the acting collector of a private profile takes a
/// stance. Anybody else decides nothing.
pub(super) fn set_stance(
    states: &CollectorStates,
    config: Option<&RegimeConfig>,
    tick: Tick,
    profile: &str,
    collector: PersonId,
    stance: CollectorStance,
) -> Result<CollectorState, RuntimeError> {
    let declared = config
        .and_then(|config| config.recovery.iter().find(|entry| entry.id == profile))
        .filter(|entry| entry.private)
        .and_then(|entry| entry.collector)
        .ok_or(RuntimeError::InvalidCommand)?;
    let mut state = states.get(profile).cloned().unwrap_or(CollectorState {
        acting: declared,
        stance: CollectorStance::CarryOut,
        withheld_turns: 0,
        dismissed: vec![],
    });
    let sound = match stance {
        CollectorStance::Delay { until } => until > tick,
        _ => true,
    };
    if state.acting != collector || !sound {
        return Err(RuntimeError::InvalidCommand);
    }
    state.stance = stance;
    Ok(state)
}

impl RecoveryProfile {
    fn is_valid(&self, world: &World) -> bool {
        let organizations = &world.institutions().organizations;
        valid_id(&self.id)
            && organizations.contains_key(&self.issuer)
            && organizations.contains_key(&self.executor)
            && !self.jurisdiction.trim().is_empty()
            && self.jurisdiction.len() <= 64
            && self.private == self.collector.is_some()
            && (self.private || !self.kin)
            && (!self.private || (self.refusals.is_empty() && self.substitutes.is_empty()))
            && self.flight.is_none_or(|rule| {
                !self.private && rule.gate().is_valid() && rule.after_ticks <= MAX_REGIME_DUE_TICKS
            })
            && self.conduct.is_none_or(|conduct| {
                !self.private && conduct.is_valid() && placed(world, &conduct)
            })
            && self.pursuit.is_none_or(|rule| {
                !self.private
                    && rule.after_ticks <= MAX_REGIME_DUE_TICKS
                    && rule
                        .custody_ticks
                        .is_none_or(|term| (1..=1_000_000).contains(&term))
            })
            && self.refusals.len() <= 16
            && self.substitutes.len() <= 4
            && self.substitutes.iter().enumerate().all(|(index, id)| {
                *id != self.executor
                    && organizations.contains_key(id)
                    && !self.substitutes[..index].contains(id)
            })
            && self.refusals.iter().all(|stance| {
                (stance.executor == self.executor || self.substitutes.contains(&stance.executor))
                    && stance.orders.len() <= 6
                    && stance.against.len() <= 16
                    // Who escaped is the court's record, not an executor's.
                    && !stance.against.contains(&Relation::Escaper)
            })
            && self.hostage_work.as_ref().is_none_or(|work| {
                let every = || {
                    std::iter::once(work.terms).chain(work.relations.iter().map(|row| row.terms))
                };
                self.private
                    && self
                        .steps
                        .iter()
                        .any(|step| matches!(step.kind, RecoveryKind::Hostage))
                    && work.after_ticks <= MAX_REGIME_DUE_TICKS
                    && work.relations.len() <= 16
                    && work
                        .relations
                        .iter()
                        .all(|row| row.who != Relation::Escaper)
                    && (!work.unless_debtor_can_pay || work.by == HostageWorkBy::Offer)
                    && every().all(|terms| match terms {
                        HostageTerms::Voluntary {
                            term_ticks,
                            share_ppm,
                        } => {
                            (1..=1_000_000).contains(&term_ticks)
                                && (1..=1_000_000).contains(&share_ppm)
                        }
                        HostageTerms::Harsh { term_ticks, .. } => {
                            (1..=1_000_000).contains(&term_ticks)
                        }
                        HostageTerms::Bondage { .. } => true,
                    })
                    && match &work.by {
                        HostageWorkBy::Offer => true,
                        HostageWorkBy::Force => {
                            every().all(|terms| matches!(terms, HostageTerms::Bondage { .. }))
                        }
                        HostageWorkBy::Court {
                            issuer,
                            executor,
                            jurisdiction,
                        } => {
                            every().all(|terms| matches!(terms, HostageTerms::Harsh { .. }))
                                && organizations.contains_key(issuer)
                                && organizations.contains_key(executor)
                                && !jurisdiction.trim().is_empty()
                                && jurisdiction.len() <= 64
                        }
                    }
            })
            && self.indenture.is_none_or(|rule| {
                !self.private
                    && (1..=1_000_000).contains(&rule.term_ticks)
                    && (1..=1_000_000).contains(&rule.share_ppm)
                    && (1..=1_000_000).contains(&rule.places)
                    && rule.keeps >= Quantity::ZERO
            })
            && self.discipline.is_none_or(|discipline| {
                self.private && (1..=1_000).contains(&discipline.dismiss_after_turns)
            })
            && self
                .collector
                .is_none_or(|person| world.people().contains_key(&person))
            && (!self.private
                || (self.employers.is_empty()
                    && self.steps.iter().all(|step| {
                        matches!(
                            step.kind,
                            RecoveryKind::Garnish { .. }
                                | RecoveryKind::Injure { .. }
                                | RecoveryKind::Bond { .. }
                                | RecoveryKind::Slay
                                | RecoveryKind::Hostage
                        )
                    })))
            && (self.private
                || self
                    .steps
                    .iter()
                    .all(|step| !matches!(step.kind, RecoveryKind::Slay | RecoveryKind::Hostage)))
            && (1..=MAX_REGIME_RECOVERY_STEPS).contains(&self.steps.len())
            && self
                .steps
                .windows(2)
                .all(|pair| pair[0].after_ticks < pair[1].after_ticks)
            && self.steps.iter().all(|step| {
                step.after_ticks <= MAX_REGIME_DUE_TICKS
                    && match step.kind {
                        RecoveryKind::Garnish { share_ppm, .. } => {
                            (1..=1_000_000).contains(&share_ppm)
                        }
                        RecoveryKind::Prosecute { term_ticks } => {
                            (1..=1_000_000).contains(&term_ticks)
                        }
                        RecoveryKind::LifeCustody => {
                            !self.private
                                && organizations.get(&self.issuer).is_some_and(|court| {
                                    matches!(
                                court.governance,
                                fde_core::institutions::GovernancePolicy::Hierarchical { .. }
                                    | fde_core::institutions::GovernancePolicy::Charismatic { .. }
                            )
                                })
                        }
                        RecoveryKind::Injure {
                            severity,
                            heal_ticks,
                        } => {
                            self.private
                                && (1..=100).contains(&severity)
                                && (1..=1_000_000).contains(&heal_ticks)
                        }
                        RecoveryKind::Bond { .. } => self.private,
                        RecoveryKind::Slay | RecoveryKind::Hostage => self.private,
                        RecoveryKind::Servitude { term_ticks, .. } => {
                            !self.private && (1..=1_000_000).contains(&term_ticks)
                        }
                        RecoveryKind::Kill | RecoveryKind::Exile => true,
                        RecoveryKind::Dissolve {
                            successor,
                            receiver,
                        } => {
                            organizations.contains_key(&successor)
                                && world.people().contains_key(&receiver)
                        }
                        RecoveryKind::Seize {
                            good,
                            buyer,
                            unit_price,
                            custody,
                        } => {
                            let economy = world.economy();
                            unit_price > Quantity::ZERO
                                && economy
                                    .catalogue
                                    .get(good)
                                    .is_some_and(|definition| definition.transferable)
                                && economy.accounts.contains_key(&buyer)
                                && buyer != custody
                                && economy.accounts.get(&custody).is_some_and(|account| {
                                    account.owner == AccountOwner::Organization(self.executor)
                                })
                        }
                    }
            })
    }
}

pub const MAX_REGIME_LENDERS: usize = 8;
/// Loans one lender makes, and due loans it is repaid, per period.
pub const MAX_REGIME_LOANS: usize = 64;

/// An organization account that lends `loan` to each living resident at its
/// site who holds less than `below`, while the lender keeps `reserve` and the
/// resident has fewer than `max_open` of its loans open. The terms of the
/// debt are the lender's own. A borrower repays a due loan from what it holds
/// above `below`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lender {
    pub id: String,
    pub account: AccountId,
    pub resource: ResourceId,
    pub loan: Quantity,
    pub below: Quantity,
    pub due_after_ticks: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interest: Option<InterestRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrears: Option<ArrearsTerms>,
    /// The account whose published price level the loans follow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<AccountId>,
    pub max_open: u32,
    pub reserve: Quantity,
    /// The recovery profile used for its late loans, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<String>,
    /// How the lender collects while it is short of cash itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strain: Option<Strain>,
    /// Who remembers its loans if the records are lost. Nobody without.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<Memory>,
}

/// Human memory behind a lender's books: each keeper, in the declared
/// order, recalls `per_person` debts, the biggest first and of equal ones
/// the most recent. A keeper acts for the lender: the person who lends
/// alone, or members of the lending organization.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Memory {
    pub per_person: u32,
    pub keepers: Vec<PersonId>,
}

/// A lender's credit records were lost at `at`. Loans made later are on new
/// books. Of the earlier ones the lender knows only what a living keeper
/// remembers; the rest are still owed and no longer asked for.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordLoss {
    pub at: Tick,
    /// Debt ids each keeper recalls.
    pub remembered: BTreeMap<PersonId, Vec<u64>>,
}

/// Per lender id; absent while the records are whole.
pub type LostRecords = BTreeMap<String, RecordLoss>;

/// Per court whose records were lost, the tick of the latest loss.
pub type CourtLosses = BTreeMap<OrganizationId, Tick>;

/// Whether `court` issues the orders of a recovery profile of the table or
/// tries its offences.
pub(super) fn is_court(config: Option<&RegimeConfig>, court: OrganizationId) -> bool {
    config.is_some_and(|config| {
        config
            .recovery
            .iter()
            .any(|profile| !profile.private && profile.issuer == court)
            || config
                .offences
                .as_ref()
                .is_some_and(|rule| rule.court == court)
    })
}

fn living(world: &World, person: PersonId) -> bool {
    world
        .people()
        .get(&person)
        .is_some_and(|person| person.life == LifeState::Alive)
}

/// Whether the lender still knows of `debt`.
fn on_record(world: &World, loss: Option<&RecordLoss>, debt: &fde_core::world::Obligation) -> bool {
    loss.is_none_or(|loss| {
        debt.created_at > loss.at
            || loss
                .remembered
                .iter()
                .any(|(keeper, ids)| ids.contains(&debt.id.0) && living(world, *keeper))
    })
}

/// Whether the lender's books, or a living keeper of its, still show the
/// debt `id`.
fn books_show(c: &Canonical, lender: &Lender, id: u64) -> bool {
    c.world
        .obligations()
        .iter()
        .find(|debt| debt.id.0 == id)
        .is_some_and(|debt| on_record(&c.world, c.lost_records.get(&lender.id), debt))
}

/// The host command: the lender `id` loses its credit records now.
pub(super) fn lose_records(
    world: &World,
    config: Option<&RegimeConfig>,
    lost: &LostRecords,
    id: &str,
) -> Result<RecordLoss, RuntimeError> {
    let lender = config
        .and_then(|config| config.lenders.iter().find(|lender| lender.id == id))
        .ok_or(RuntimeError::InvalidCommand)?;
    let tick = world.tick();
    // What it knew until now, biggest first, then most recent.
    let mut known = Vec::new();
    for debt in world.obligations() {
        if debt.terms.kind == ObligationKind::Loan
            && debt.terms.creditor == lender.account
            && debt.terms.resource == lender.resource
            && matches!(
                debt.status,
                ObligationStatus::Open | ObligationStatus::Defaulted
            )
            && on_record(world, lost.get(id), debt)
        {
            let owed = world.obligation_owed(debt.id, tick)?;
            known.push((
                add(owed.principal, owed.interest)?,
                debt.created_at,
                debt.id.0,
            ));
        }
    }
    known.sort_by(|a, b| b.cmp(a));
    let mut ids = known.into_iter().map(|(_, _, id)| id);
    let mut remembered = BTreeMap::new();
    if let Some(memory) = &lender.memory {
        for keeper in &memory.keepers {
            if !living(world, *keeper) {
                continue;
            }
            let recalled: Vec<u64> = ids.by_ref().take(memory.per_person as usize).collect();
            if !recalled.is_empty() {
                remembered.insert(*keeper, recalled);
            }
        }
    }
    Ok(RecordLoss {
        at: tick,
        remembered,
    })
}

/// While the lender holds less than `below`, each step of its recovery
/// profile is reached `advance_ticks` earlier for a debt already late. A
/// debt that is not late is never touched.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strain {
    pub below: Quantity,
    pub advance_ticks: u64,
}

impl Lender {
    fn is_valid(&self, world: &World) -> bool {
        let economy = world.economy();
        let transferable = |amount: Quantity| {
            amount == Quantity::ZERO
                || economy
                    .catalogue
                    .validate_transfer(self.resource, amount)
                    .is_ok()
        };
        valid_id(&self.id)
            // An organization's account, or the purse of a person who lends
            // alone.
            && economy
                .accounts
                .get(&self.account)
                .is_some_and(|account| account.location.is_some())
            && self.loan > Quantity::ZERO
            && [self.loan, self.below, self.reserve]
                .into_iter()
                .all(transferable)
            && self.due_after_ticks <= MAX_REGIME_DUE_TICKS
            && interest_ok(self.interest)
            && self.arrears.is_none_or(|arrears| {
                (!arrears.compound || self.interest.is_some()) && transferable(arrears.late_fee)
            })
            && self
                .index
                .is_none_or(|index| economy.accounts.contains_key(&index))
            && (1..=MAX_REGIME_LOANS as u32).contains(&self.max_open)
            && self.memory.as_ref().is_none_or(|memory| {
                (1..=MAX_REGIME_LOANS as u32).contains(&memory.per_person)
                    && (1..=16).contains(&memory.keepers.len())
                    && memory
                        .keepers
                        .iter()
                        .enumerate()
                        .all(|(index, keeper)| {
                            !memory.keepers[..index].contains(keeper)
                                && acts_for(world, self.account, *keeper)
                        })
            })
            && self.strain.is_none_or(|strain| {
                strain.below > Quantity::ZERO
                    && transferable(strain.below)
                    && (1..=MAX_REGIME_DUE_TICKS).contains(&strain.advance_ticks)
                    && self.recovery.is_some()
            })
    }
}

/// Each period every resident owes the authority `rate_ppm` of the cash the
/// table's employers paid them since the last turn, as a tax debt due
/// `due_after_ticks` later. Residents pay what they hold, oldest debt first.
///
/// Only accounts at one site can pay each other, so the authority collects
/// and spends site by site, through its `offices`. Wages paid at a site
/// without an office are not taxed.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaxRule {
    pub resource: ResourceId,
    /// Accounts of the owner of the resource's declared issuer, sorted, one
    /// per site: each is the creditor of the tax levied at its site.
    pub offices: Vec<AccountId>,
    pub rate_ppm: u32,
    pub due_after_ticks: u64,
    /// Late interest on unpaid tax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interest: Option<InterestRule>,
    pub spending: TaxSpending,
}

/// What the authority does with the tax collected in a turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaxSpending {
    /// It stays with the authority.
    Hold,
    /// Paid to the table's employers in proportion to their payroll need; a
    /// bounded employer counts it as revenue of the period.
    WageSubsidy,
    /// Paid to the living residents in equal parts.
    ResidentTransfer,
}

impl TaxRule {
    fn is_valid(&self, world: &World) -> bool {
        let economy = world.economy();
        let Some(authority) = world
            .issuer(self.resource)
            .and_then(|issuer| economy.accounts.get(&issuer))
            .map(|issuer| issuer.owner)
        else {
            return false;
        };
        let mut sites = BTreeSet::new();
        (1..=1_000_000).contains(&self.rate_ppm)
            && self.due_after_ticks <= MAX_REGIME_DUE_TICKS
            && interest_ok(self.interest)
            && (1..=MAX_TAX_OFFICES).contains(&self.offices.len())
            && self.offices.windows(2).all(|pair| pair[0] < pair[1])
            && self.offices.iter().all(|office| {
                economy.accounts.get(office).is_some_and(|account| {
                    account.owner == authority
                        && account.location.is_some_and(|site| sites.insert(site))
                })
            })
    }
}

pub const MAX_TAX_OFFICES: usize = 16;
/// Key of the tax turn's ledger mark among the employers' marks; not a valid
/// employer id.
pub(crate) const TAX_MARK: &str = "~tax";
/// Tax debts one resident pays per period.
pub const MAX_TAX_REPAYMENTS: usize = 16;

/// One paying account and what it may do when it cannot meet its payroll.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Employer {
    pub id: String,
    /// The organization account wages are paid from.
    pub account: AccountId,
    pub resource: ResourceId,
    /// Holding less than this is distress.
    pub payroll_per_period: Quantity,
    /// Whose traits the measures' leader gates read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader: Option<PersonId>,
    /// Tried in order while in distress; the first that applies ends the turn.
    pub measures: Vec<Measure>,
    /// How much work the employer buys per period. Omitted while unbounded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_bound: Option<WorkBound>,
}

/// Each period the employer commits to at most `positions` wages, totalling
/// at most what people paid it in the previous period plus a draw of up to
/// `reserve_draw_per_period` from what it holds above `reserve_floor`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkBound {
    pub positions: u32,
    pub reserve_draw_per_period: Quantity,
    pub reserve_floor: Quantity,
    pub over_limit: OverLimit,
    /// Who is offered the bounded positions first.
    #[serde(default, skip_serializing_if = "Vacancies::is_stable")]
    pub vacancies: Vacancies,
    /// The share of a period's revenue kept out of the wage allowance while
    /// the employer holds less than its payroll and its open wage debt
    /// together. Omitted while nothing is kept.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub retained_share_ppm: u32,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// The order in which an employer's workers are offered its paid positions.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Vacancies {
    /// Ascending person id every tick.
    #[default]
    StableOrder,
    /// The workers after the one hired last, in ascending id, then the rest:
    /// whoever was hired longest ago is asked first.
    LongestWaiting,
}

impl Vacancies {
    fn is_stable(&self) -> bool {
        *self == Vacancies::StableOrder
    }
}

/// What happens to work beyond the bound.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OverLimit {
    /// No vacancy until the next period.
    Refuse,
    /// The work is done and the wage is owed, while the employer's open wage
    /// debt is below `max_owed`.
    Defer {
        max_owed: Quantity,
        due_after_ticks: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interest: Option<InterestRule>,
        /// Only while the employer holds at least its reserve floor.
        #[serde(default, skip_serializing_if = "is_false")]
        above_floor_only: bool,
    },
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl WorkBound {
    fn is_valid(&self) -> bool {
        self.positions <= MAX_REGIME_POSITIONS
            && self.retained_share_ppm <= 1_000_000
            && self.reserve_draw_per_period >= Quantity::ZERO
            && self.reserve_floor >= Quantity::ZERO
            && match self.over_limit {
                OverLimit::Refuse => true,
                OverLimit::Defer {
                    max_owed,
                    due_after_ticks,
                    interest,
                    ..
                } => {
                    max_owed > Quantity::ZERO
                        && due_after_ticks <= MAX_REGIME_DUE_TICKS
                        && interest_ok(interest)
                }
            }
    }

    fn defers(&self) -> bool {
        matches!(self.over_limit, OverLimit::Defer { .. })
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Measure {
    /// The declared issuer creates the shortfall and passes it on.
    Rescue {
        /// The declared issuer account of the resource, at the employer's site.
        issuer: AccountId,
        channel: IssuerChannel,
        max_per_period: Quantity,
        max_total: Quantity,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        leader_gate: Option<LeaderGate>,
    },
    /// Unfunded wages become debts on these terms while the employer's open
    /// wage debt is below `max_owed`.
    DeferWages {
        max_owed: Quantity,
        due_after_ticks: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interest: Option<InterestRule>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        leader_gate: Option<LeaderGate>,
    },
}

impl Measure {
    fn name(&self) -> &'static str {
        match self {
            Self::Rescue { .. } => "rescue",
            Self::DeferWages { .. } => "defer_wages",
        }
    }

    fn gate(&self) -> Option<LeaderGate> {
        match self {
            Self::Rescue { leader_gate, .. } | Self::DeferWages { leader_gate, .. } => *leader_gate,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeaderTrait {
    RiskAversion,
    Altruism,
    Discipline,
    Opportunism,
}

impl LeaderTrait {
    fn name(self) -> &'static str {
        match self {
            Self::RiskAversion => "risk_aversion",
            Self::Altruism => "altruism",
            Self::Discipline => "discipline",
            Self::Opportunism => "opportunism",
        }
    }
}

/// The measure applies only while the employer's living leader has the trait
/// within the declared bounds. An employer without one fails every gate.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeaderGate {
    pub leader_trait: LeaderTrait,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most: Option<i16>,
}

impl LeaderGate {
    pub(crate) fn is_valid(&self) -> bool {
        let bound = |value: Option<i16>| value.is_none_or(|v| (-100..=100).contains(&v));
        (self.at_least.is_some() || self.at_most.is_some())
            && bound(self.at_least)
            && bound(self.at_most)
            && self
                .at_least
                .zip(self.at_most)
                .is_none_or(|(low, high)| low <= high)
    }

    fn admits(&self, world: &World, leader: Option<PersonId>) -> bool {
        let Some(person) = leader.and_then(|id| world.people().get(&id)) else {
            return false;
        };
        if person.life != fde_core::people::LifeState::Alive {
            return false;
        }
        self.holds(self.value(person))
    }

    pub(crate) fn value(&self, person: &fde_core::people::Individual) -> i16 {
        match self.leader_trait {
            LeaderTrait::RiskAversion => person.traits.risk_aversion,
            LeaderTrait::Altruism => person.traits.altruism,
            LeaderTrait::Discipline => person.traits.discipline,
            LeaderTrait::Opportunism => person.traits.opportunism,
        }
    }

    pub(crate) fn holds(&self, value: i16) -> bool {
        self.at_least.is_none_or(|low| value >= low)
            && self.at_most.is_none_or(|high| value <= high)
    }
}

/// Canonical regime journal: what each employer has been rescued with so far.
/// Omitted from saves and hashes while empty.
pub(crate) type RegimeState = BTreeMap<String, Quantity>;
/// Per bounded employer, the last ledger row its revenue was counted through.
pub(crate) type RegimeMarks = BTreeMap<String, u64>;
/// Per employer with a declared queue, the worker it hired last.
pub(crate) type RegimeQueue = BTreeMap<String, PersonId>;

/// The employers that declare a queue, by the account their wages come from.
fn queues(c: &Canonical) -> BTreeMap<AccountId, &str> {
    c.config
        .regime
        .iter()
        .flat_map(|regime| &regime.employers)
        .filter(|employer| {
            employer
                .work_bound
                .is_some_and(|bound| bound.vacancies == Vacancies::LongestWaiting)
        })
        .map(|employer| (employer.account, employer.id.as_str()))
        .collect()
}

/// The employer with a declared queue that pays `actor`'s work, if any.
fn queue_of<'a>(
    world: &World,
    queues: &BTreeMap<AccountId, &'a str>,
    actor: PersonId,
    action: Option<u64>,
) -> Option<&'a str> {
    world
        .action_bindings()
        .iter()
        .filter(|binding| binding.actor == actor && action.is_none_or(|id| id == binding.action_id))
        .flat_map(|binding| &binding.payout_accounts)
        .find_map(|account| queues.get(account).copied())
}

/// Split the tick's deciding actors into those asked first and those asked
/// after them, each in the order given (ascending id, or the tick's drawn
/// order). Without a declared queue everyone is in the first part. "After
/// the last hired" is by id, or by place in the drawn order when there is one.
pub(crate) fn admission_order(
    c: &Canonical,
    eligible: &[PersonId],
    places: Option<&crate::DrawnPlaces>,
) -> (Vec<PersonId>, Vec<PersonId>) {
    let queues = queues(c);
    if queues.is_empty() {
        return (eligible.to_vec(), Vec::new());
    }
    eligible.iter().partition(|actor| {
        queue_of(&c.world, &queues, **actor, None)
            .and_then(|employer| c.regime_queue.get(employer))
            .is_none_or(|last| match places {
                None => **actor > *last,
                // The last hired keeps a place even when not deciding now.
                Some(places) => places.get(*actor) > places.get(last),
            })
    })
}

/// Record the workers hired this tick, in the order they were asked, and
/// forget the place of an employer that no longer declares a queue.
pub(crate) fn note_hired(c: &mut Canonical, hired: &[(PersonId, u64)]) {
    let queues = queues(c);
    let mut places = c.regime_queue.clone();
    places.retain(|employer, _| queues.values().any(|id| id == employer));
    for (actor, action) in hired {
        if let Some(employer) = queue_of(&c.world, &queues, *actor, Some(*action)) {
            places.insert(employer.to_owned(), *actor);
        }
    }
    c.regime_queue = places;
}

fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

fn interest_ok(rule: Option<InterestRule>) -> bool {
    rule.is_none_or(|rule| (1..=1_000_000).contains(&rule.rate_ppm) && rule.period_ticks > 0)
}

impl Employer {
    fn is_valid(&self, world: &World) -> bool {
        let economy = world.economy();
        let Some(account) = economy.accounts.get(&self.account) else {
            return false;
        };
        valid_id(&self.id)
            && matches!(account.owner, AccountOwner::Organization(_))
            && economy
                .catalogue
                .validate_transfer(self.resource, self.payroll_per_period)
                .is_ok()
            && self.payroll_per_period > Quantity::ZERO
            && self
                .leader
                .is_none_or(|id| world.people().contains_key(&id))
            && self.measures.len() <= MAX_REGIME_MEASURES
            && (self.work_bound.is_some() || !self.measures.is_empty())
            && self.work_bound.is_none_or(|bound| {
                bound.is_valid()
                    // One source of wage deferral per employer.
                    && !(bound.defers()
                        && self
                            .measures
                            .iter()
                            .any(|measure| matches!(measure, Measure::DeferWages { .. })))
            })
            && self.measures.iter().all(|measure| {
                measure.gate().is_none_or(|gate| gate.is_valid())
                    && match measure {
                        Measure::Rescue {
                            issuer,
                            max_per_period,
                            max_total,
                            ..
                        } => {
                            *issuer != self.account
                                && world.issuer(self.resource) == Some(*issuer)
                                && economy
                                    .accounts
                                    .get(issuer)
                                    .is_some_and(|held| held.location == account.location)
                                && *max_per_period > Quantity::ZERO
                                && max_total >= max_per_period
                                && [max_per_period, max_total].into_iter().all(|amount| {
                                    economy
                                        .catalogue
                                        .validate_transfer(self.resource, *amount)
                                        .is_ok()
                                })
                        }
                        Measure::DeferWages {
                            max_owed,
                            due_after_ticks,
                            interest,
                            ..
                        } => {
                            *max_owed > Quantity::ZERO
                                && *due_after_ticks <= MAX_REGIME_DUE_TICKS
                                && interest_ok(*interest)
                        }
                    }
            })
    }
}

/// Check a revised table against the declared one. What was rescued, the
/// revenue marks and standing deferrals carry over; the phase reconciles
/// them with the revised table at each employer's next turn.
pub(crate) fn revise(
    c: &Canonical,
    world: &World,
    revised: &RegimeConfig,
) -> Result<(), RuntimeError> {
    let current = c
        .config
        .regime
        .as_ref()
        .ok_or(RuntimeError::InvalidCommand)?;
    let identity = |employer: &Employer| (employer.id.clone(), employer.account, employer.resource);
    if !revised.is_valid(world)
        || !revised
            .employers
            .iter()
            .map(identity)
            .eq(current.employers.iter().map(identity))
    {
        return Err(RuntimeError::InvalidCommand);
    }
    Ok(())
}

impl RegimeConfig {
    /// Structurally valid and consistent with the world's accounts and issuer.
    pub(crate) fn is_valid(&self, world: &World) -> bool {
        let mut accounts = BTreeSet::new();
        self.version == REGIME_VERSION
            && (1..=MAX_REGIME_PERIOD).contains(&self.period_ticks)
            && (1..=MAX_REGIME_EMPLOYERS).contains(&self.employers.len())
            && self
                .employers
                .windows(2)
                .all(|pair| pair[0].id < pair[1].id)
            && self
                .employers
                .iter()
                .all(|employer| employer.is_valid(world) && accounts.insert(employer.account))
            && self.tax.as_ref().is_none_or(|rule| {
                rule.is_valid(world) && rule.offices.iter().all(|office| !accounts.contains(office))
            })
            && self.lenders.len() <= MAX_REGIME_LENDERS
            && self.lenders.windows(2).all(|pair| pair[0].id < pair[1].id)
            && self.lenders.iter().all(|lender| {
                lender.is_valid(world)
                    && lender.recovery.as_ref().is_none_or(|id| {
                        self.recovery.iter().any(|profile| {
                            profile.id == *id
                                && profile
                                    .collector
                                    .is_none_or(|person| acts_for(world, lender.account, person))
                        })
                    })
            })
            && self
                .offences
                .as_ref()
                .is_none_or(|rule| rule.is_valid(world))
            && self
                .allegiance
                .as_ref()
                .is_none_or(|rule| rule.is_valid(world))
            && self.investigators.len() <= court::MAX_REGIME_INVESTIGATORS
            && self
                .investigators
                .windows(2)
                .all(|pair| pair[0].court < pair[1].court)
            && self.investigators.iter().all(|row| row.is_valid(world))
            && self.disregard.len() <= 16
            && self
                .disregard
                .windows(2)
                .all(|pair| pair[0].faction < pair[1].faction)
            && self.disregard.iter().all(|entry| {
                world
                    .institutions()
                    .organizations
                    .contains_key(&entry.faction)
            })
            && self.disregard.iter().all(|entry| entry.of.len() <= 16)
            // Custody for life needs the court's faction to declare its
            // disregard; a term beside it is for the people it has regard
            // for, so there must be some.
            && self.recovery.iter().all(|profile| {
                let has = |life: bool| {
                    profile.steps.iter().any(|step| match step.kind {
                        RecoveryKind::LifeCustody => life,
                        RecoveryKind::Prosecute { .. } => !life,
                        _ => false,
                    })
                };
                !has(true)
                    || self
                        .disregard
                        .iter()
                        .find(|entry| entry.faction == profile.issuer)
                        .is_some_and(|entry| !has(false) || !entry.of.is_empty())
            })
            && self.recovery.len() <= MAX_REGIME_RECOVERY_PROFILES
            && self.recovery.windows(2).all(|pair| pair[0].id < pair[1].id)
            && self.recovery.iter().all(|profile| {
                profile.is_valid(world)
                    && profile.steps.iter().all(|step| match &step.kind {
                        RecoveryKind::Bond { employer } => self
                            .employers
                            .iter()
                            .any(|entry| entry.account == *employer),
                        _ => true,
                    })
                    && profile.employers.windows(2).all(|pair| pair[0] < pair[1])
                    && profile
                        .employers
                        .iter()
                        .all(|id| self.employers.iter().any(|employer| employer.id == *id))
            })
    }
}

/// `person` owns `account`, or is a present member of the organization that
/// does.
fn acts_for(world: &World, account: AccountId, person: PersonId) -> bool {
    match world
        .economy()
        .accounts
        .get(&account)
        .map(|account| account.owner)
    {
        Some(AccountOwner::Person(owner)) => owner == person,
        Some(AccountOwner::Organization(id)) => world
            .institutions()
            .organizations
            .get(&id)
            .is_some_and(|organization| {
                organization
                    .members
                    .iter()
                    .any(|member| member.person == person && member.left.is_none())
            }),
        None => false,
    }
}

/// The open wage debts of `account` in `resource`, oldest first.
fn open_wage_debts(world: &World, account: AccountId, resource: ResourceId) -> Vec<ObligationId> {
    world
        .obligations()
        .iter()
        .filter(|debt| {
            debt.terms.debtor == account
                && debt.terms.resource == resource
                && debt.terms.kind == ObligationKind::Wage
                && matches!(
                    debt.status,
                    ObligationStatus::Open | ObligationStatus::Defaulted
                )
        })
        .map(|debt| debt.id)
        .collect()
}

fn active_deferral(world: &World, account: AccountId) -> Option<WageDeferral> {
    world
        .wage_deferrals()
        .iter()
        .rfind(|record| record.input.account == account)
        .and_then(|record| record.input.terms)
}

fn add(a: Quantity, b: Quantity) -> Result<Quantity, RuntimeError> {
    a.checked_add(b).ok_or(RuntimeError::Overflow)
}

struct Turn<'a> {
    employer: &'a Employer,
    by: AccountOwner,
    tick: Tick,
    inputs: Value,
}

impl Turn<'_> {
    fn input_id(&self, what: &str) -> String {
        format!("regime:{}:{}:{what}", self.employer.id, self.tick.get())
    }

    fn event(
        &self,
        c: &mut Canonical,
        kind: &'static str,
        extra: Value,
        reason: ReasonCode,
        message: String,
    ) -> Result<(), RuntimeError> {
        let mut inputs = self.inputs.clone();
        if let (Value::Object(base), Value::Object(extra)) = (&mut inputs, extra) {
            base.extend(extra);
        }
        emit(
            c,
            EventSpec {
                kind,
                actor: None,
                causes: vec![],
                rule: REGIME_RULE,
                inputs,
                effects: vec![],
                reason,
                message,
            },
        )?;
        Ok(())
    }

    /// Declare (`Some`) or withdraw (`None`) the employer's wage deferral.
    fn set_deferral(
        &self,
        c: &mut Canonical,
        what: &str,
        terms: Option<WageDeferral>,
    ) -> Result<(), WorldError> {
        c.world
            .set_wage_deferral(WageDeferralInput {
                input_id: self.input_id(what),
                observed_at: self.tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
                by: self.by,
                account: self.employer.account,
                terms,
            })
            .map(|_| ())
    }

    fn withdraw(
        &self,
        c: &mut Canonical,
        reason: &str,
        owed: Quantity,
    ) -> Result<(), RuntimeError> {
        match self.set_deferral(c, "withdraw", None) {
            Ok(()) => self.event(
                c,
                "regime_deferral",
                json!({"action": "withdrawn", "reason": reason, "owed": owed}),
                ReasonCode::Applied,
                format!(
                    "Employer {} stops deferring wages: {reason}",
                    self.employer.id
                ),
            ),
            Err(error) if is_fatal_scheduled(&error) => Err(RuntimeError::World(error)),
            Err(error) => self.event(
                c,
                "regime_blocked",
                json!({"blocked": "withdrawal_refused", "error": format!("{error:?}")}),
                ReasonCode::DomainRejected,
                format!("Employer {} could not end its deferral", self.employer.id),
            ),
        }
    }
}

/// Run the regime phase if this tick is due. Returns the employers examined.
pub(crate) fn run(c: &mut Canonical, tick: Tick) -> Result<u64, RuntimeError> {
    let Some(config) = c.config.regime.clone() else {
        return Ok(0);
    };
    if c.pipeline_version < TRAVEL_PIPELINE_VERSION {
        return Err(RuntimeError::InvalidSnapshot);
    }
    if tick.get() == 0 || !tick.get().is_multiple_of(config.period_ticks) {
        return Ok(0);
    }
    // The tax turn comes first: a subsidy it pays is revenue of this period.
    let subsidies = match &config.tax {
        Some(rule) => run_tax(c, tick, &config, rule)?,
        None => {
            c.regime_marks.remove(TAX_MARK);
            BTreeMap::new()
        }
    };
    for employer in &config.employers {
        // An employer at a destroyed place pays and hires no more.
        if crate::is_razed(c, employer.account) {
            continue;
        }
        let account = c
            .world
            .economy()
            .accounts
            .get(&employer.account)
            .ok_or(RuntimeError::InvalidSnapshot)?;
        let by = account.owner;
        let available = account
            .balances
            .get(&employer.resource)
            .map_or(Quantity::ZERO, |balance| balance.available);
        let debts = open_wage_debts(&c.world, employer.account, employer.resource);
        let mut owed = Quantity::ZERO;
        for id in &debts {
            let debt = c.world.obligation_owed(*id, tick)?;
            owed = add(owed, add(debt.principal, debt.interest)?)?;
        }
        let deferring = active_deferral(&c.world, employer.account);
        let turn = Turn {
            employer,
            by,
            tick,
            inputs: json!({
                "employer": employer.id,
                "config_version": config.version,
                "available": available,
                "payroll_per_period": employer.payroll_per_period,
                "owed": owed,
            }),
        };
        let bound_defers = employer.work_bound.is_some_and(|bound| bound.defers());
        if let Some(bound) = employer.work_bound {
            let subsidy = subsidies
                .get(&employer.id)
                .copied()
                .unwrap_or(Quantity::ZERO);
            apply_bound(c, &turn, bound, available, owed, deferring, subsidy)?;
        }
        if available >= employer.payroll_per_period {
            if deferring.is_some() && !bound_defers {
                turn.withdraw(c, "recovered", owed)?;
            }
            repay(c, &turn, &debts, available)?;
            continue;
        }
        let mut skipped = Vec::new();
        let mut applied = false;
        for measure in &employer.measures {
            if measure
                .gate()
                .is_some_and(|gate| !gate.admits(&c.world, employer.leader))
            {
                skipped.push(json!({"measure": measure.name(), "reason": "leader_gate"}));
                continue;
            }
            match measure {
                Measure::Rescue {
                    issuer,
                    channel,
                    max_per_period,
                    max_total,
                    ..
                } => {
                    let rescued = c
                        .regime
                        .get(&employer.id)
                        .copied()
                        .unwrap_or(Quantity::ZERO);
                    let amount = employer
                        .payroll_per_period
                        .checked_sub(available)
                        .zip(max_total.checked_sub(rescued))
                        .map(|(shortfall, left)| shortfall.min(*max_per_period).min(left))
                        .ok_or(RuntimeError::Overflow)?;
                    if amount <= Quantity::ZERO {
                        skipped.push(json!({"measure": "rescue", "reason": "limit_reached"}));
                        continue;
                    }
                    let issuer_owner = c
                        .world
                        .economy()
                        .accounts
                        .get(issuer)
                        .ok_or(RuntimeError::InvalidSnapshot)?
                        .owner;
                    let snapshot = c.world.clone();
                    let issued = c
                        .world
                        .apply_issuer(IssuerInput {
                            input_id: turn.input_id("issue"),
                            observed_at: tick,
                            source: SOURCE.into(),
                            proof: REGIME_RULE.into(),
                            by: issuer_owner,
                            command: IssuerCommand::Issue {
                                resource: employer.resource,
                                amount,
                                channel: *channel,
                            },
                        })
                        .and_then(|_| {
                            c.world.transfer_resource(
                                *issuer,
                                employer.account,
                                employer.resource,
                                amount,
                            )
                        });
                    match issued {
                        Ok(_) => {
                            let total = add(rescued, amount)?;
                            c.regime.insert(employer.id.clone(), total);
                            turn.event(
                                c,
                                "regime_rescue",
                                json!({
                                    "issued": amount,
                                    "issuer": issuer,
                                    "channel": channel,
                                    "rescued_total": total,
                                    "skipped": skipped,
                                }),
                                ReasonCode::Applied,
                                format!("Employer {} was rescued by the issuer", employer.id),
                            )?;
                            applied = true;
                            break;
                        }
                        Err(error) if is_fatal_scheduled(&error) => {
                            return Err(RuntimeError::World(error));
                        }
                        Err(error) => {
                            c.world = snapshot;
                            skipped.push(json!({
                                "measure": "rescue",
                                "reason": "refused",
                                "error": format!("{error:?}"),
                            }));
                        }
                    }
                }
                Measure::DeferWages {
                    max_owed,
                    due_after_ticks,
                    interest,
                    ..
                } => {
                    if owed >= *max_owed {
                        skipped.push(json!({"measure": "defer_wages", "reason": "debt_ceiling"}));
                        continue;
                    }
                    let terms = WageDeferral {
                        due_after_ticks: *due_after_ticks,
                        interest: *interest,
                    };
                    if deferring == Some(terms) {
                        applied = true;
                        break;
                    }
                    match turn.set_deferral(c, "defer", Some(terms)) {
                        Ok(()) => {
                            turn.event(
                                c,
                                "regime_deferral",
                                json!({
                                    "action": "declared",
                                    "max_owed": max_owed,
                                    "due_after_ticks": due_after_ticks,
                                    "interest": interest,
                                    "skipped": skipped,
                                }),
                                ReasonCode::Applied,
                                format!("Employer {} defers the wages it cannot pay", employer.id),
                            )?;
                            applied = true;
                            break;
                        }
                        Err(error) if is_fatal_scheduled(&error) => {
                            return Err(RuntimeError::World(error));
                        }
                        Err(error) => skipped.push(json!({
                            "measure": "defer_wages",
                            "reason": "refused",
                            "error": format!("{error:?}"),
                        })),
                    }
                }
            }
        }
        if applied {
            continue;
        }
        // No measure stands behind a deferral any more: it ends.
        if !bound_defers && active_deferral(&c.world, employer.account).is_some() {
            let reason = if skipped
                .iter()
                .any(|entry| entry["reason"] == "debt_ceiling")
            {
                "debt_ceiling"
            } else {
                "no_measure_applies"
            };
            turn.withdraw(c, reason, owed)?;
        }
        turn.event(
            c,
            "regime_blocked",
            json!({"blocked": "no_measure_applies", "skipped": skipped}),
            ReasonCode::InsufficientResources,
            format!(
                "Employer {} is in distress and no measure applies",
                employer.id
            ),
        )?;
    }
    for lender in &config.lenders {
        run_lender(c, tick, &config, lender)?;
    }
    if let Some(rule) = &config.offences {
        run_offences(c, tick, rule)?;
    }
    if let Some(rule) = &config.allegiance {
        allegiance::run(c, tick, rule)?;
    }
    for profile in &config.recovery {
        for id in &profile.employers {
            if let Some(employer) = config
                .employers
                .iter()
                .find(|employer| employer.id == *id && !crate::is_razed(c, employer.account))
            {
                recover_wages(c, tick, employer, profile)?;
            }
        }
    }
    Ok(config.employers.len() as u64)
}

/// One wallet per living resident at `site`: the first account there that
/// holds the resource.
fn wallets(
    world: &World,
    site: Option<fde_core::economy::StockLocation>,
    resource: ResourceId,
) -> BTreeMap<PersonId, AccountId> {
    let mut wallets = BTreeMap::new();
    for account in world.economy().accounts.values() {
        if let AccountOwner::Person(person) = account.owner
            && account.location == site
            && account.balances.contains_key(&resource)
            && world
                .people()
                .get(&person)
                .is_some_and(|resident| resident.life == fde_core::people::LifeState::Alive)
        {
            wallets.entry(person).or_insert(account.id);
        }
    }
    wallets
}

/// The profile's standing seizure order against `organization`, issued now
/// and served on its first living member if there is none. `None` when there
/// is nobody to serve it on or core refuses to issue it.
fn standing_order_against(
    c: &mut Canonical,
    profile: &RecoveryProfile,
    organization: OrganizationId,
) -> Result<Option<u64>, RuntimeError> {
    let standing = c
        .world
        .justice()
        .orders
        .iter()
        .find(|order| {
            order.action == OrderAction::Seizure
                && order.against == Some(organization)
                && order.issuer == profile.issuer
                && order.jurisdiction == profile.jurisdiction
                && order.expiry.is_none()
        })
        .map(|order| order.id);
    if standing.is_some() {
        return Ok(standing);
    }
    let people = c.world.people();
    let Some(served_on) = c
        .world
        .institutions()
        .organizations
        .get(&organization)
        .and_then(|organization| {
            organization
                .members
                .iter()
                .filter(|row| row.left.is_none())
                .map(|row| row.person)
                .filter(|person| {
                    people
                        .get(person)
                        .is_some_and(|p| p.life == fde_core::people::LifeState::Alive)
                })
                .min()
        })
    else {
        return Ok(None);
    };
    match c.world.issue_seizure_order_against(
        profile.issuer,
        organization,
        served_on,
        &profile.jurisdiction,
        None,
    ) {
        Ok(order) => Ok(Some(order)),
        Err(error) if is_fatal_scheduled(&error) => Err(RuntimeError::World(error)),
        Err(_) => Ok(None),
    }
}

struct Heir {
    organization: OrganizationId,
    successor: OrganizationId,
    receiver: PersonId,
}

/// Pay the employer's wage debts from what it holds, oldest first, have the
/// workers write off the rest, and dissolve its organization into the
/// successor under a court's dissolution order. `None`, with the world as it
/// was, when core refuses any part.
fn liquidate_and_dissolve(
    c: &mut Canonical,
    tick: Tick,
    employer: &Employer,
    profile: &RecoveryProfile,
    heir: &Heir,
    input_id: &dyn Fn(&str) -> String,
) -> Result<Option<Value>, RuntimeError> {
    let snapshot = c.world.clone();
    let organization = heir.organization;
    let done = (|| -> Result<Option<Value>, RuntimeError> {
        let Some(seizure) = standing_order_against(c, profile, organization)? else {
            return Ok(None);
        };
        let served_on = c
            .world
            .justice()
            .orders
            .iter()
            .find(|order| order.id == seizure)
            .map(|order| order.target)
            .ok_or(RuntimeError::InvalidSnapshot)?;
        let order = match c.world.issue_dissolution_order(
            profile.issuer,
            organization,
            served_on,
            &profile.jurisdiction,
            None,
        ) {
            Ok(order) => order,
            Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
            Err(_) => return Ok(None),
        };
        let apply = |world: &mut World, what: &str, command: ObligationCommand| {
            world.apply_obligation(ObligationInput {
                input_id: input_id(what),
                observed_at: tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
                command,
            })
        };
        let refused = |error: WorldError| {
            if is_fatal_scheduled(&error) {
                Err(RuntimeError::World(error))
            } else {
                Ok(None)
            }
        };
        let (mut collected, mut written_off, mut debts) = (Quantity::ZERO, Quantity::ZERO, 0u64);
        for id in open_wage_debts(&c.world, employer.account, employer.resource) {
            let owed = c.world.obligation_owed(id, tick)?;
            let owed = add(owed.principal, owed.interest)?;
            let has = held(&c.world, employer.account, employer.resource);
            let late =
                c.world.obligations().iter().any(|debt| {
                    debt.id == id
                        && tick.get()
                            > debt.terms.due_at.get().saturating_add(
                                debt.terms.arrears.map_or(0, |terms| terms.grace_ticks),
                            )
                });
            let mut left = owed;
            // Only a late debt can be taken by force; the rest is forgiven.
            if late && has > Quantity::ZERO && owed > Quantity::ZERO {
                let receipt = match apply(
                    &mut c.world,
                    &format!("liquidate:{}", id.0),
                    ObligationCommand::Garnish {
                        executor: profile.executor,
                        order: seizure,
                        obligation: id,
                        amount: owed.min(has),
                        protected: Quantity::ZERO,
                    },
                ) {
                    Ok(receipt) => receipt,
                    Err(error) => return refused(error),
                };
                if let ObligationOutcome::Paid {
                    principal,
                    interest,
                } = receipt.outcome
                {
                    let paid = add(principal, interest)?;
                    collected = add(collected, paid)?;
                    left = owed.checked_sub(paid).ok_or(RuntimeError::Overflow)?;
                }
            }
            if left > Quantity::ZERO {
                let Some(by) = c
                    .world
                    .obligations()
                    .iter()
                    .find(|debt| debt.id == id)
                    .and_then(|debt| c.world.economy().accounts.get(&debt.terms.creditor))
                    .map(|account| account.owner)
                else {
                    return Ok(None);
                };
                match apply(
                    &mut c.world,
                    &format!("forgive:{}", id.0),
                    ObligationCommand::WriteOff { by, obligation: id },
                ) {
                    Ok(_) => written_off = add(written_off, left)?,
                    Err(error) => return refused(error),
                }
            }
            debts += 1;
        }
        let mut request =
            LifecycleRequest::dissolve(organization, heir.successor, heir.receiver, tick);
        request.warrant = Some(DissolutionWarrant {
            order,
            executor: profile.executor,
        });
        match c.world.dissolve_organization(request) {
            Ok(()) => {}
            Err(error) => return refused(error),
        }
        Ok(Some(json!({
            "organization": organization,
            "successor": heir.successor,
            "receiver": heir.receiver,
            "order": order,
            "debts": debts,
            "collected": collected,
            "written_off": written_off,
            "tick": tick,
        })))
    })();
    match done {
        Ok(Some(entry)) => Ok(Some(entry)),
        Ok(None) => {
            c.world = snapshot;
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// Recover an employer's late wage debts for its workers, oldest first, with
/// the profile's latest reached step that takes money or goods.
fn recover_wages(
    c: &mut Canonical,
    tick: Tick,
    employer: &Employer,
    profile: &RecoveryProfile,
) -> Result<(), RuntimeError> {
    let Some(AccountOwner::Organization(organization)) = c
        .world
        .economy()
        .accounts
        .get(&employer.account)
        .map(|account| account.owner)
    else {
        return Ok(());
    };
    let resource = employer.resource;
    let input_id = |what: &str| {
        format!(
            "regime:recovery:wages:{}:{}:{what}",
            employer.id,
            tick.get()
        )
    };
    let mut garnished = Vec::new();
    let mut seized = Vec::new();
    let mut dissolved = Vec::new();
    let mut blocked = 0u64;
    for id in open_wage_debts(&c.world, employer.account, resource) {
        if garnished.len() + seized.len() >= MAX_REGIME_LOANS {
            break;
        }
        let Some(debt) = c.world.obligations().iter().find(|debt| debt.id == id) else {
            continue;
        };
        let grace = debt.terms.arrears.map_or(0, |terms| terms.grace_ticks);
        let late = tick
            .get()
            .saturating_sub(debt.terms.due_at.get().saturating_add(grace));
        let creditor = debt.terms.creditor;
        let Some(step) = profile.steps.iter().rfind(|step| {
            late > 0
                && step.after_ticks <= late
                && matches!(
                    step.kind,
                    RecoveryKind::Garnish { .. }
                        | RecoveryKind::Seize { .. }
                        | RecoveryKind::Dissolve { .. }
                )
        }) else {
            continue;
        };
        // An order against the employer is carried out by somebody too:
        // one of the executor's own who is alive, free and unhurt.
        let Some(officer) = guards(&c.world, &c.captives, profile.executor)
            .first()
            .copied()
        else {
            blocked += 1;
            break;
        };
        if let RecoveryKind::Dissolve {
            successor,
            receiver,
        } = step.kind
        {
            let heir = Heir {
                organization,
                successor,
                receiver,
            };
            match liquidate_and_dissolve(c, tick, employer, profile, &heir, &input_id)? {
                Some(mut entry) => {
                    entry["officer"] = json!(officer);
                    dissolved.push(entry);
                }
                None => blocked += 1,
            }
            break;
        }
        let Some(order) = standing_order_against(c, profile, organization)? else {
            blocked += 1;
            break;
        };
        match step.kind {
            RecoveryKind::Garnish {
                share_ppm,
                protected,
            } => {
                let has = held(&c.world, employer.account, resource);
                let Some(free) = has.checked_sub(protected).filter(|q| *q > Quantity::ZERO) else {
                    break;
                };
                let owed = c.world.obligation_owed(id, tick)?;
                let share = floored(
                    &c.world,
                    resource,
                    i128::from(free.scaled()) * i128::from(share_ppm) / 1_000_000,
                )?;
                let amount = add(owed.principal, owed.interest)?.min(share);
                if amount <= Quantity::ZERO {
                    break;
                }
                let receipt = c.world.apply_obligation(ObligationInput {
                    input_id: input_id(&format!("garnish:{}", id.0)),
                    observed_at: tick,
                    source: SOURCE.into(),
                    proof: REGIME_RULE.into(),
                    command: ObligationCommand::Garnish {
                        executor: profile.executor,
                        order,
                        obligation: id,
                        amount,
                        protected,
                    },
                });
                match receipt {
                    Ok(receipt) => {
                        if let ObligationOutcome::Paid {
                            principal,
                            interest,
                        } = receipt.outcome
                        {
                            garnished.push(json!({
                                "obligation": id.0,
                                "creditor": creditor,
                                "order": order,
                                "officer": officer,
                                "held": has,
                                "taken": add(principal, interest)?,
                                "tick": tick,
                            }));
                        }
                    }
                    Err(error) if is_fatal_scheduled(&error) => {
                        return Err(RuntimeError::World(error));
                    }
                    Err(_) => blocked += 1,
                }
            }
            RecoveryKind::Seize {
                good,
                buyer,
                unit_price,
                custody,
            } => {
                let sale = Sale {
                    executor: profile.executor,
                    order,
                    obligation: id,
                    wallet: employer.account,
                    resource,
                    good,
                    buyer,
                    unit_price,
                    custody,
                };
                match seize_and_sell(c, tick, &sale, &input_id)? {
                    Some(Ok(mut entry)) => {
                        entry["officer"] = json!(officer);
                        seized.push(entry);
                    }
                    Some(Err(())) => blocked += 1,
                    None => {}
                }
            }
            RecoveryKind::Prosecute { .. }
            | RecoveryKind::LifeCustody
            | RecoveryKind::Kill
            | RecoveryKind::Slay
            | RecoveryKind::Hostage
            | RecoveryKind::Servitude { .. }
            | RecoveryKind::Exile
            | RecoveryKind::Injure { .. }
            | RecoveryKind::Bond { .. }
            | RecoveryKind::Dissolve { .. } => {}
        }
    }
    if garnished.is_empty() && seized.is_empty() && dissolved.is_empty() && blocked == 0 {
        return Ok(());
    }
    emit(
        c,
        EventSpec {
            kind: "regime_recovery",
            actor: None,
            causes: vec![],
            rule: REGIME_RULE,
            inputs: json!({
                "employer": employer.id,
                "organization": organization,
                "profile": profile.id,
                "issuer": profile.issuer,
                "executor": profile.executor,
                "garnished": garnished,
                "seized": seized,
                "dissolved": dissolved,
                "blocked": blocked,
            }),
            effects: vec![],
            reason: ReasonCode::Applied,
            message: format!(
                "Late wages of employer {} are recovered under profile {}",
                employer.id, profile.id
            ),
        },
    )?;
    Ok(())
}

/// The profile's standing seizure order against `person`, issued now if there
/// is none. `None` when core refuses to issue it.
fn standing_order(
    c: &mut Canonical,
    profile: &RecoveryProfile,
    person: PersonId,
) -> Result<Option<u64>, RuntimeError> {
    standing_order_of(c, profile.issuer, &profile.jurisdiction, person)
}

/// The issuer's standing seizure order against `person` in `jurisdiction`,
/// issued now if there is none. `None` when core refuses to issue it.
fn standing_order_of(
    c: &mut Canonical,
    issuer: OrganizationId,
    jurisdiction: &str,
    person: PersonId,
) -> Result<Option<u64>, RuntimeError> {
    standing_order_for(c, issuer, jurisdiction, person, OrderAction::Seizure)
}

/// The issuer's standing order of kind `action` against `person` in
/// `jurisdiction`, issued now if there is none. `None` when core refuses.
fn standing_order_for(
    c: &mut Canonical,
    issuer: OrganizationId,
    jurisdiction: &str,
    person: PersonId,
    action: OrderAction,
) -> Result<Option<u64>, RuntimeError> {
    let standing = c
        .world
        .justice()
        .orders
        .iter()
        .find(|order| {
            order.action == action
                && order.target == person
                && order.issuer == issuer
                && order.jurisdiction == jurisdiction
                && order.expiry.is_none()
        })
        .map(|order| order.id);
    if standing.is_some() {
        return Ok(standing);
    }
    match c
        .world
        .issue_legal_order(issuer, person, action, jurisdiction, None)
    {
        Ok(order) => Ok(Some(order)),
        Err(error) if is_fatal_scheduled(&error) => Err(RuntimeError::World(error)),
        Err(_) => Ok(None),
    }
}

struct Sale {
    executor: OrganizationId,
    order: u64,
    obligation: ObligationId,
    wallet: AccountId,
    resource: ResourceId,
    good: ResourceId,
    buyer: AccountId,
    unit_price: Quantity,
    custody: AccountId,
}

/// Seize as much of the debtor's good as covers the debt, sell it to the
/// declared buyer, pay the debt with the proceeds and return the rest. All
/// of it or none: `Some(Err)` when a step was refused and nothing changed,
/// `None` when there was nothing to take or nobody able to buy.
fn seize_and_sell(
    c: &mut Canonical,
    tick: Tick,
    sale: &Sale,
    input_id: &dyn Fn(&str) -> String,
) -> Result<Option<Result<Value, ()>>, RuntimeError> {
    let has = held(&c.world, sale.wallet, sale.good);
    if has <= Quantity::ZERO {
        return Ok(None);
    }
    let owed = c.world.obligation_owed(sale.obligation, tick)?;
    let owed = i128::from(add(owed.principal, owed.interest)?.scaled());
    let price = i128::from(sale.unit_price.scaled());
    // Whole steps of the good, rounded up so that the proceeds cover the debt.
    let step = step_of(&c.world, sale.good)?;
    let needed = (owed * 1_000 + price - 1) / price;
    let needed = (needed + step - 1) / step * step;
    let units = floored(&c.world, sale.good, needed.min(i128::from(has.scaled())))?;
    let proceeds = floored(
        &c.world,
        sale.resource,
        i128::from(units.scaled()) * price / 1_000,
    )?;
    if units <= Quantity::ZERO
        || proceeds <= Quantity::ZERO
        || held(&c.world, sale.buyer, sale.resource) < proceeds
    {
        return Ok(None);
    }
    let buyer_owner = c
        .world
        .economy()
        .accounts
        .get(&sale.buyer)
        .ok_or(RuntimeError::InvalidSnapshot)?
        .owner;
    let snapshot = c.world.clone();
    let id = sale.obligation.0;
    let forced = |world: &mut World, what: &str, command: ObligationCommand| {
        world.apply_obligation(ObligationInput {
            input_id: input_id(&format!("{what}:{id}")),
            observed_at: tick,
            source: SOURCE.into(),
            proof: REGIME_RULE.into(),
            command,
        })
    };
    let offer = |world: &mut World, what: &str, command: OfferCommand| {
        world.apply_offer(OfferInput {
            input_id: input_id(&format!("{what}:{id}")),
            observed_at: tick,
            source: SOURCE.into(),
            proof: REGIME_RULE.into(),
            command,
        })
    };
    let done = (|| -> Result<Option<(Quantity, Quantity)>, WorldError> {
        let taken = forced(
            &mut c.world,
            "seize",
            ObligationCommand::Seize {
                executor: sale.executor,
                order: sale.order,
                obligation: sale.obligation,
                from: sale.wallet,
                custody: sale.custody,
                good: sale.good,
                amount: units,
            },
        )?;
        if taken.outcome != (ObligationOutcome::Seized { amount: units }) {
            return Ok(None);
        }
        let made = offer(
            &mut c.world,
            "offer",
            OfferCommand::Make {
                seller_by: AccountOwner::Organization(sale.executor),
                seller: sale.custody,
                buyer: sale.buyer,
                good: sale.good,
                amount: units,
                payment: sale.resource,
                price: proceeds,
                expires: tick,
            },
        )?;
        offer(
            &mut c.world,
            "accept",
            OfferCommand::Accept {
                buyer_by: buyer_owner,
                offer: made.offer,
            },
        )?;
        let remitted = forced(
            &mut c.world,
            "remit",
            ObligationCommand::Remit {
                executor: sale.executor,
                order: sale.order,
                obligation: sale.obligation,
                custody: sale.custody,
                amount: proceeds,
            },
        )?;
        let ObligationOutcome::Paid {
            principal,
            interest,
        } = remitted.outcome
        else {
            return Ok(None);
        };
        let paid = principal
            .checked_add(interest)
            .ok_or(WorldError::Overflow)?;
        let returned = proceeds.checked_sub(paid).ok_or(WorldError::Overflow)?;
        if returned > Quantity::ZERO {
            c.world
                .transfer_resource(sale.custody, sale.wallet, sale.resource, returned)?;
        }
        Ok(Some((paid, returned)))
    })();
    match done {
        Ok(Some((paid, returned))) => Ok(Some(Ok(json!({
            "obligation": id,
            "wallet": sale.wallet,
            "order": sale.order,
            "good": sale.good,
            "units": units,
            "buyer": sale.buyer,
            "proceeds": proceeds,
            "paid": paid,
            "returned": returned,
            "tick": tick,
        })))),
        Err(error) if is_fatal_scheduled(&error) => Err(RuntimeError::World(error)),
        Ok(None) | Err(_) => {
            c.world = snapshot;
            Ok(Some(Err(())))
        }
    }
}

/// Apply the lender's recovery profile to its loans that are late enough:
/// the step reached is the last one whose delay has passed.
fn recover(
    c: &mut Canonical,
    tick: Tick,
    lender: &Lender,
    profile: &RecoveryProfile,
    open: &BTreeMap<AccountId, Vec<(ObligationId, Tick)>>,
) -> Result<(), RuntimeError> {
    let resource = lender.resource;
    let lender_owner = c
        .world
        .economy()
        .accounts
        .get(&lender.account)
        .ok_or(RuntimeError::InvalidSnapshot)?
        .owner;
    // Who holds the collector's role now, and whether they withhold.
    let acting: RecoveryProfile;
    let state = c.collectors.get(&profile.id).cloned();
    let profile = match &state {
        Some(state) if profile.private => {
            acting = RecoveryProfile {
                collector: Some(state.acting),
                ..profile.clone()
            };
            &acting
        }
        _ => profile,
    };
    if let Some(mut state) = state.filter(|state| profile.private && state.stance.withholds(tick)) {
        let first = profile
            .steps
            .first()
            .map_or(u64::MAX, |step| step.after_ticks);
        let due = open
            .values()
            .flatten()
            .filter(|(id, due_at)| {
                c.world
                    .obligations()
                    .iter()
                    .find(|debt| debt.id == *id)
                    .is_some_and(|debt| {
                        let grace = debt.terms.arrears.map_or(0, |terms| terms.grace_ticks);
                        let late = tick
                            .get()
                            .saturating_sub(due_at.get().saturating_add(grace));
                        matches!(
                            debt.status,
                            ObligationStatus::Open | ObligationStatus::Defaulted
                        ) && late > 0
                            && first <= late
                    })
            })
            .count();
        if due == 0 {
            return Ok(());
        }
        state.withheld_turns = state.withheld_turns.saturating_add(1);
        let mut inputs = json!({
            "lender": lender.id,
            "private": true,
            "profile": profile.id,
            "withheld": {
                "collector": state.acting,
                "stance": state.stance.name(),
                "debts": due,
                "turns": state.withheld_turns,
            },
        });
        if profile
            .discipline
            .is_some_and(|rule| state.withheld_turns >= rule.dismiss_after_turns)
        {
            let old = state.acting;
            let people = c.world.people();
            let successor = match lender_owner {
                AccountOwner::Organization(id) => c
                    .world
                    .institutions()
                    .organizations
                    .get(&id)
                    .and_then(|organization| {
                        organization
                            .members
                            .iter()
                            .filter(|row| row.left.is_none())
                            .map(|row| row.person)
                            .filter(|person| *person != old && !state.dismissed.contains(person))
                            .filter(|person| {
                                people.get(person).is_some_and(|p| {
                                    p.life == LifeState::Alive
                                        && !matches!(p.legal_status, LegalStatus::Detained { .. })
                                })
                            })
                            .min()
                    }),
                AccountOwner::Person(_) => None,
            };
            // With nobody to take the role, the collector stays in it.
            inputs["withheld"]["no_successor"] = json!(successor.is_none());
            if let Some(successor) = successor {
                inputs["dismissed"] = json!({"collector": old, "replaced_by": successor});
                state.dismissed.push(old);
                state.acting = successor;
                state.stance = CollectorStance::CarryOut;
                state.withheld_turns = 0;
            }
        }
        c.collectors.insert(profile.id.clone(), state);
        emit(
            c,
            EventSpec {
                kind: "regime_recovery",
                actor: None,
                causes: vec![],
                rule: REGIME_RULE,
                inputs,
                effects: vec![],
                reason: ReasonCode::Applied,
                message: format!(
                    "The collector of profile {} withholds the steps due",
                    profile.id
                ),
            },
        )?;
        return Ok(());
    }
    // Short of cash, the lender counts a late debt as later than it is.
    let advance = match lender.strain {
        Some(strain)
            if c.world
                .economy()
                .try_available(lender.account, resource)
                .is_ok_and(|held| held < strain.below) =>
        {
            strain.advance_ticks
        }
        _ => 0,
    };
    let pressed: BTreeMap<AccountId, Vec<(ObligationId, Tick)>>;
    let open = if advance == 0 {
        open
    } else {
        pressed = open
            .iter()
            .map(|(wallet, debts)| {
                let debts = debts
                    .iter()
                    .map(|(id, due_at)| {
                        let grace = c
                            .world
                            .obligations()
                            .iter()
                            .find(|debt| debt.id == *id)
                            .and_then(|debt| debt.terms.arrears)
                            .map_or(0, |terms| terms.grace_ticks);
                        let late = tick.get() > due_at.get().saturating_add(grace);
                        let due_at = if late {
                            Tick::new(due_at.get().saturating_sub(advance))
                        } else {
                            *due_at
                        };
                        (*id, due_at)
                    })
                    .collect();
                (*wallet, debts)
            })
            .collect();
        &pressed
    };
    let input_id = |what: &str| format!("regime:recovery:{}:{}:{what}", lender.id, tick.get());
    let mut garnished = Vec::new();
    let mut seized = Vec::new();
    let mut killed = Vec::new();
    let mut refused = Vec::new();
    let mut blocked = 0u64;
    // Servitude first: the debts of those who serve are out of every other
    // step.
    let mut servitude = Servitudes::default();
    let unserved = serve(
        c,
        tick,
        lender,
        profile,
        open,
        &input_id,
        &mut servitude,
        &mut blocked,
    )?;
    let open = &unserved;
    for (wallet, debts) in open {
        let Some(AccountOwner::Person(person)) = c
            .world
            .economy()
            .accounts
            .get(wallet)
            .map(|account| account.owner)
        else {
            continue;
        };
        // Nothing is taken from somebody held for life: the debt stays open.
        if held_for_life(&c.world, person) {
            continue;
        }
        for (id, due_at) in debts {
            if garnished.len() + seized.len() + killed.len() >= MAX_REGIME_LOANS {
                break;
            }
            let Some(debt) = c.world.obligations().iter().find(|debt| debt.id == *id) else {
                continue;
            };
            if !matches!(
                debt.status,
                ObligationStatus::Open | ObligationStatus::Defaulted
            ) {
                continue;
            }
            let grace = debt.terms.arrears.map_or(0, |terms| terms.grace_ticks);
            let late = tick
                .get()
                .saturating_sub(due_at.get().saturating_add(grace));
            let Some(step) = profile.steps.iter().rfind(|step| {
                late > 0
                    && step.after_ticks <= late
                    && !step.kind.prosecutes()
                    && !matches!(
                        step.kind,
                        RecoveryKind::Dissolve { .. } | RecoveryKind::Servitude { .. }
                    )
            }) else {
                continue;
            };
            // A private profile asks no court: there is no order.
            let order = if profile.private {
                0
            } else {
                match standing_order(c, profile, person)? {
                    Some(order) => order,
                    None => {
                        blocked += 1;
                        break;
                    }
                }
            };
            let (share_ppm, protected) = match step.kind {
                RecoveryKind::Garnish {
                    share_ppm,
                    protected,
                } => (share_ppm, protected),
                RecoveryKind::Prosecute { .. }
                | RecoveryKind::LifeCustody
                | RecoveryKind::Exile
                | RecoveryKind::Injure { .. }
                | RecoveryKind::Bond { .. }
                | RecoveryKind::Slay
                | RecoveryKind::Hostage
                | RecoveryKind::Servitude { .. }
                | RecoveryKind::Dissolve { .. } => continue,
                RecoveryKind::Kill => {
                    let target = Target {
                        person,
                        wallet: *wallet,
                        obligation: *id,
                        order,
                    };
                    let who = (*id, person, tick);
                    let Some(executor) = appoint(c, profile, OrderKind::Death, who, &mut refused)
                    else {
                        continue;
                    };
                    let appointed = RecoveryProfile {
                        executor,
                        ..profile.clone()
                    };
                    let profile = &appointed;
                    // Whoever of the executor was to do it, named before
                    // the killing changes who is fit.
                    let officer = officer_for(c, executor, person, tick);
                    match kill_and_settle(c, tick, lender, profile, &target, &input_id)? {
                        Some(mut entry) => {
                            entry["officer"] = json!(officer);
                            killed.push(entry);
                        }
                        None => blocked += 1,
                    }
                    continue;
                }
                RecoveryKind::Seize {
                    good,
                    buyer,
                    unit_price,
                    custody,
                } => {
                    let who = (*id, person, tick);
                    let Some(executor) = appoint(c, profile, OrderKind::Seize, who, &mut refused)
                    else {
                        continue;
                    };
                    let sale = Sale {
                        executor,
                        order,
                        obligation: *id,
                        wallet: *wallet,
                        resource,
                        good,
                        buyer,
                        unit_price,
                        custody,
                    };
                    match seize_and_sell(c, tick, &sale, &input_id)? {
                        Some(Ok(mut entry)) => {
                            entry["officer"] = json!(officer_for(c, executor, person, tick));
                            seized.push(entry);
                        }
                        Some(Err(())) => blocked += 1,
                        None => {}
                    }
                    continue;
                }
            };
            let has = held(&c.world, *wallet, resource);
            let Some(free) = has.checked_sub(protected).filter(|q| *q > Quantity::ZERO) else {
                continue;
            };
            let owed = c.world.obligation_owed(*id, tick)?;
            let share = floored(
                &c.world,
                resource,
                i128::from(free.scaled()) * i128::from(share_ppm) / 1_000_000,
            )?;
            let amount = add(owed.principal, owed.interest)?.min(share);
            if amount <= Quantity::ZERO {
                continue;
            }
            let who = (*id, person, tick);
            let Some(executor) = appoint(c, profile, OrderKind::Garnish, who, &mut refused) else {
                continue;
            };
            let receipt = c.world.apply_obligation(ObligationInput {
                input_id: input_id(&format!("garnish:{}", id.0)),
                observed_at: tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
                command: if profile.private {
                    ObligationCommand::Take {
                        taker: lender_owner,
                        hand: profile.collector.ok_or(RuntimeError::InvalidConfig)?,
                        from: None,
                        obligation: *id,
                        amount,
                        protected,
                    }
                } else {
                    ObligationCommand::Garnish {
                        executor,
                        order,
                        obligation: *id,
                        amount,
                        protected,
                    }
                },
            });
            match receipt {
                Ok(receipt) => {
                    if let ObligationOutcome::Paid {
                        principal,
                        interest,
                    } = receipt.outcome
                    {
                        let mut entry = json!({
                            "obligation": id.0,
                            "wallet": wallet,
                            "debtor": person,
                            "held": has,
                            "taken": add(principal, interest)?,
                            "tick": tick,
                        });
                        if !profile.private {
                            entry["officer"] = json!(officer_for(c, executor, person, tick));
                        }
                        if profile.private {
                            // The taking core has just recorded as an offence.
                            entry["offence"] = json!(
                                c.world
                                    .offences()
                                    .last()
                                    .filter(|offence| offence.receipt == receipt.sequence)
                                    .map(|offence| offence.sequence)
                            );
                        } else {
                            entry["order"] = json!(order);
                        }
                        garnished.push(entry);
                    }
                }
                Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
                Err(_) => blocked += 1,
            }
        }
    }
    if profile.private && profile.kin {
        let hand = profile.collector.ok_or(RuntimeError::InvalidConfig)?;
        for (wallet, debts) in open {
            let Some(AccountOwner::Person(person)) = c
                .world
                .economy()
                .accounts
                .get(wallet)
                .map(|account| account.owner)
            else {
                continue;
            };
            let Some(household) = c.world.household_of(person).cloned() else {
                continue;
            };
            for (id, due_at) in debts {
                let Some(debt) = c.world.obligations().iter().find(|debt| debt.id == *id) else {
                    continue;
                };
                if !matches!(
                    debt.status,
                    ObligationStatus::Open | ObligationStatus::Defaulted
                ) {
                    continue;
                }
                let grace = debt.terms.arrears.map_or(0, |terms| terms.grace_ticks);
                let late = tick
                    .get()
                    .saturating_sub(due_at.get().saturating_add(grace));
                let reached = profile.steps.iter().rev().find_map(|step| match step.kind {
                    RecoveryKind::Garnish {
                        share_ppm,
                        protected,
                    } if late > 0 && step.after_ticks <= late => Some((share_ppm, protected)),
                    _ => None,
                });
                let Some((share_ppm, protected)) = reached else {
                    continue;
                };
                for kin in &household.members {
                    if garnished.len() >= MAX_REGIME_LOANS {
                        break;
                    }
                    let alive = c
                        .world
                        .people()
                        .get(kin)
                        .is_some_and(|person| person.life == LifeState::Alive);
                    if *kin == person || *kin == hand || !alive {
                        continue;
                    }
                    let owed = c.world.obligation_owed(*id, tick)?;
                    let owed = add(owed.principal, owed.interest)?;
                    if owed <= Quantity::ZERO {
                        break;
                    }
                    // The relative's wallet where the borrower's is.
                    let site = c.world.economy().accounts.get(wallet).map(|a| a.location);
                    let Some(source) = c
                        .world
                        .economy()
                        .accounts
                        .values()
                        .find(|account| {
                            account.owner == AccountOwner::Person(*kin)
                                && Some(account.location) == site
                                && account.balances.contains_key(&resource)
                        })
                        .map(|account| account.id)
                    else {
                        continue;
                    };
                    let has = held(&c.world, source, resource);
                    let Some(free) = has.checked_sub(protected).filter(|q| *q > Quantity::ZERO)
                    else {
                        continue;
                    };
                    let share = floored(
                        &c.world,
                        resource,
                        i128::from(free.scaled()) * i128::from(share_ppm) / 1_000_000,
                    )?;
                    let amount = owed.min(share);
                    if amount <= Quantity::ZERO {
                        continue;
                    }
                    let receipt = c.world.apply_obligation(ObligationInput {
                        input_id: input_id(&format!("kin:{}:{}", id.0, kin.0)),
                        observed_at: tick,
                        source: SOURCE.into(),
                        proof: REGIME_RULE.into(),
                        command: ObligationCommand::Take {
                            taker: lender_owner,
                            hand,
                            from: Some(source),
                            obligation: *id,
                            amount,
                            protected,
                        },
                    });
                    match receipt {
                        Ok(receipt) => {
                            if let ObligationOutcome::Paid {
                                principal,
                                interest,
                            } = receipt.outcome
                            {
                                garnished.push(json!({
                                    "obligation": id.0,
                                    "wallet": source,
                                    "debtor": person,
                                    "kin": kin,
                                    "held": has,
                                    "taken": add(principal, interest)?,
                                    "offence": c
                                        .world
                                        .offences()
                                        .last()
                                        .filter(|offence| offence.receipt == receipt.sequence)
                                        .map(|offence| offence.sequence),
                                    "tick": tick,
                                }));
                            }
                        }
                        Err(error) if is_fatal_scheduled(&error) => {
                            return Err(RuntimeError::World(error));
                        }
                        Err(_) => blocked += 1,
                    }
                }
            }
        }
    }
    let mut prosecuted = Vec::new();
    prosecute(
        c,
        tick,
        lender,
        profile,
        open,
        &mut prosecuted,
        (&mut blocked, &mut refused),
    )?;
    aftermath(
        c,
        tick,
        profile,
        &mut prosecuted,
        (&mut blocked, &mut refused),
    )?;
    let mut exiled = Vec::new();
    exile(
        c,
        tick,
        profile,
        open,
        &mut exiled,
        (&mut blocked, &mut refused),
    )?;
    let mut injured = Vec::new();
    let violence = profile.steps.iter().rev().find_map(|step| match step.kind {
        RecoveryKind::Injure {
            severity,
            heal_ticks,
        } => Some((step.after_ticks, severity, heal_ticks)),
        _ => None,
    });
    if let Some((after, severity, heal_ticks)) = violence {
        let hand = profile.collector.ok_or(RuntimeError::InvalidConfig)?;
        for (wallet, debts) in open {
            if injured.len() >= MAX_REGIME_LOANS {
                break;
            }
            let Some(AccountOwner::Person(person)) = c
                .world
                .economy()
                .accounts
                .get(wallet)
                .map(|account| account.owner)
            else {
                continue;
            };
            // The living and unhurt only: nobody is injured twice at once,
            // and the collector does not turn on himself. With kin
            // liability a relative stands in for a borrower who cannot be
            // hurt now.
            let can_be_hurt = |id: PersonId| {
                id != hand
                    && c.world.people().get(&id).is_some_and(|person| {
                        person.life == LifeState::Alive && person.injured_until.is_none()
                    })
            };
            let relative = if can_be_hurt(person) {
                None
            } else if profile.kin {
                let stand_in = c.world.household_of(person).and_then(|household| {
                    household
                        .members
                        .iter()
                        .copied()
                        .find(|kin| *kin != person && can_be_hurt(*kin))
                });
                match stand_in {
                    Some(kin) => Some(kin),
                    None => continue,
                }
            } else {
                continue;
            };
            let reached = debts.iter().find(|(id, due_at)| {
                c.world
                    .obligations()
                    .iter()
                    .find(|debt| debt.id == *id)
                    .is_some_and(|debt| {
                        let grace = debt.terms.arrears.map_or(0, |terms| terms.grace_ticks);
                        let late = tick
                            .get()
                            .saturating_sub(due_at.get().saturating_add(grace));
                        late > 0
                            && after <= late
                            && matches!(
                                debt.status,
                                ObligationStatus::Open | ObligationStatus::Defaulted
                            )
                    })
            });
            let Some((id, _)) = reached else {
                continue;
            };
            let receipt = allegiance::obligation(
                c,
                ObligationInput {
                    input_id: input_id(&format!("injure:{}", id.0)),
                    observed_at: tick,
                    source: SOURCE.into(),
                    proof: REGIME_RULE.into(),
                    command: ObligationCommand::Harm {
                        taker: lender_owner,
                        hand,
                        victim: relative,
                        obligation: *id,
                        severity,
                        heal_ticks,
                    },
                },
            );
            match receipt {
                Ok(receipt) => injured.push(json!({
                    "obligation": id.0,
                    "debtor": person,
                    "kin": relative,
                    "offence": c
                        .world
                        .offences()
                        .last()
                        .filter(|offence| offence.receipt == receipt.sequence)
                        .map(|offence| offence.sequence),
                    "severity": severity,
                    "heals_at": tick.get().saturating_add(heal_ticks),
                    "tick": tick,
                })),
                Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
                Err(_) => blocked += 1,
            }
        }
    }
    let mut slain = Vec::new();
    let killing = profile
        .steps
        .iter()
        .rev()
        .find(|step| matches!(step.kind, RecoveryKind::Slay))
        .map(|step| step.after_ticks);
    if let Some(after) = killing {
        let hand = profile.collector.ok_or(RuntimeError::InvalidConfig)?;
        for (wallet, debts) in open {
            if slain.len() >= MAX_REGIME_LOANS {
                break;
            }
            let Some(AccountOwner::Person(person)) = c
                .world
                .economy()
                .accounts
                .get(wallet)
                .map(|account| account.owner)
            else {
                continue;
            };
            let alive = |id: PersonId| {
                id != hand
                    && c.world
                        .people()
                        .get(&id)
                        .is_some_and(|person| person.life == LifeState::Alive)
            };
            // One killing a turn for a debtor: a relative first where the
            // profile reaches the household, then the debtor.
            let relative = if profile.kin {
                c.world.household_of(person).and_then(|household| {
                    household
                        .members
                        .iter()
                        .copied()
                        .find(|kin| *kin != person && alive(*kin))
                })
            } else {
                None
            };
            // Nobody is killed for the debt of somebody already dead.
            let debtor_alive = c
                .world
                .people()
                .get(&person)
                .is_some_and(|person| person.life == LifeState::Alive);
            if !debtor_alive || (relative.is_none() && !alive(person)) {
                continue;
            }
            let reached = debts.iter().find(|(id, due_at)| {
                c.world
                    .obligations()
                    .iter()
                    .find(|debt| debt.id == *id)
                    .is_some_and(|debt| {
                        let grace = debt.terms.arrears.map_or(0, |terms| terms.grace_ticks);
                        let late = tick
                            .get()
                            .saturating_sub(due_at.get().saturating_add(grace));
                        late > 0
                            && after <= late
                            && matches!(
                                debt.status,
                                ObligationStatus::Open | ObligationStatus::Defaulted
                            )
                    })
            });
            let Some((id, _)) = reached else {
                continue;
            };
            let receipt = allegiance::obligation(
                c,
                ObligationInput {
                    input_id: input_id(&format!("slay:{}", id.0)),
                    observed_at: tick,
                    source: SOURCE.into(),
                    proof: REGIME_RULE.into(),
                    command: ObligationCommand::Slay {
                        taker: lender_owner,
                        hand,
                        victim: relative,
                        obligation: *id,
                    },
                },
            );
            match receipt {
                Ok(receipt) => slain.push(json!({
                    "obligation": id.0,
                    "debtor": person,
                    "kin": relative,
                    "offence": c
                        .world
                        .offences()
                        .last()
                        .filter(|offence| offence.receipt == receipt.sequence)
                        .map(|offence| offence.sequence),
                    "tick": tick,
                })),
                Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
                Err(_) => blocked += 1,
            }
        }
    }
    let mut abducted = Vec::new();
    let taking = profile
        .steps
        .iter()
        .rev()
        .find(|step| matches!(step.kind, RecoveryKind::Hostage))
        .map(|step| step.after_ticks);
    if let Some(after) = taking {
        let hand = profile.collector.ok_or(RuntimeError::InvalidConfig)?;
        for (wallet, debts) in open {
            if abducted.len() >= MAX_REGIME_LOANS {
                break;
            }
            let Some(AccountOwner::Person(person)) = c
                .world
                .economy()
                .accounts
                .get(wallet)
                .map(|account| account.owner)
            else {
                continue;
            };
            let alive = |id: PersonId| {
                c.world
                    .people()
                    .get(&id)
                    .is_some_and(|person| person.life == LifeState::Alive)
            };
            if !alive(person) {
                continue;
            }
            // One hostage for a debt at a time.
            let reached = debts.iter().find(|(id, due_at)| {
                c.world
                    .obligations()
                    .iter()
                    .find(|debt| debt.id == *id)
                    .is_some_and(|debt| {
                        let grace = debt.terms.arrears.map_or(0, |terms| terms.grace_ticks);
                        let late = tick
                            .get()
                            .saturating_sub(due_at.get().saturating_add(grace));
                        late > 0
                            && after <= late
                            && debt.hostages.is_empty()
                            && matches!(
                                debt.status,
                                ObligationStatus::Open | ObligationStatus::Defaulted
                            )
                    })
            });
            let Some((id, _)) = reached else {
                continue;
            };
            let Some(hostage) = c.world.household_of(person).and_then(|household| {
                household.members.iter().copied().find(|kin| {
                    *kin != person
                        && *kin != hand
                        && alive(*kin)
                        && c.world.hostage_of(*kin).is_none()
                })
            }) else {
                continue;
            };
            let receipt = allegiance::obligation(
                c,
                ObligationInput {
                    input_id: input_id(&format!("abduct:{}", id.0)),
                    observed_at: tick,
                    source: SOURCE.into(),
                    proof: REGIME_RULE.into(),
                    command: ObligationCommand::Abduct {
                        taker: lender_owner,
                        hand,
                        victim: hostage,
                        obligation: *id,
                    },
                },
            );
            match receipt {
                Ok(receipt) => abducted.push(json!({
                    "obligation": id.0,
                    "debtor": person,
                    "hostage": hostage,
                    "offence": c
                        .world
                        .offences()
                        .last()
                        .filter(|offence| offence.receipt == receipt.sequence)
                        .map(|offence| offence.sequence),
                    "tick": tick,
                })),
                Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
                Err(_) => blocked += 1,
            }
        }
    }
    let mut bonded = Vec::new();
    let bondage = profile.steps.iter().rev().find_map(|step| match step.kind {
        RecoveryKind::Bond { employer } => Some((step.after_ticks, employer)),
        _ => None,
    });
    if let Some((after, employer)) = bondage {
        let hand = profile.collector.ok_or(RuntimeError::InvalidConfig)?;
        for (wallet, debts) in open {
            if bonded.len() >= MAX_REGIME_LOANS {
                break;
            }
            let Some(AccountOwner::Person(person)) = c
                .world
                .economy()
                .accounts
                .get(wallet)
                .map(|account| account.owner)
            else {
                continue;
            };
            // The living and unbound only, and never the collector.
            let alive = c
                .world
                .people()
                .get(&person)
                .is_some_and(|person| person.life == LifeState::Alive);
            if person == hand || !alive || c.world.bound_employer(person).is_some() {
                continue;
            }
            let reached = debts.iter().find(|(id, due_at)| {
                c.world
                    .obligations()
                    .iter()
                    .find(|debt| debt.id == *id)
                    .is_some_and(|debt| {
                        let grace = debt.terms.arrears.map_or(0, |terms| terms.grace_ticks);
                        let late = tick
                            .get()
                            .saturating_sub(due_at.get().saturating_add(grace));
                        late > 0
                            && after <= late
                            && matches!(
                                debt.status,
                                ObligationStatus::Open | ObligationStatus::Defaulted
                            )
                    })
            });
            let Some((id, _)) = reached else {
                continue;
            };
            let receipt = allegiance::obligation(
                c,
                ObligationInput {
                    input_id: input_id(&format!("bond:{}", id.0)),
                    observed_at: tick,
                    source: SOURCE.into(),
                    proof: REGIME_RULE.into(),
                    command: ObligationCommand::Bind {
                        taker: lender_owner,
                        hand,
                        obligation: *id,
                        employer,
                    },
                },
            );
            match receipt {
                Ok(receipt) => bonded.push(json!({
                    "obligation": id.0,
                    "debtor": person,
                    "employer": employer,
                    "offence": c
                        .world
                        .offences()
                        .last()
                        .filter(|offence| offence.receipt == receipt.sequence)
                        .map(|offence| offence.sequence),
                    "tick": tick,
                })),
                Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
                Err(_) => blocked += 1,
            }
        }
    }
    if garnished.is_empty()
        && bonded.is_empty()
        && injured.is_empty()
        && slain.is_empty()
        && abducted.is_empty()
        && seized.is_empty()
        && killed.is_empty()
        && prosecuted.is_empty()
        && exiled.is_empty()
        && servitude.is_empty()
        && refused.is_empty()
        && servitude.refused.is_empty()
        && blocked == 0
    {
        return Ok(());
    }
    emit(
        c,
        EventSpec {
            kind: "regime_recovery",
            actor: None,
            causes: vec![],
            rule: REGIME_RULE,
            inputs: inputs_with_advance(
                json!({
                    "lender": lender.id,
                    "private": profile.private,
                    "profile": profile.id,
                    "issuer": profile.issuer,
                    "executor": profile.executor,
                    "collector": profile.collector.filter(|_| profile.private),
                    "garnished": garnished,
                    "seized": seized,
                    "prosecuted": prosecuted,
                    "killed": killed,
                    "exiled": exiled,
                    "injured": injured,
                    "bonded": bonded,
                    "blocked": blocked,
                }),
                advance,
                [
                    ("slain", slain),
                    ("abducted", abducted),
                    ("offered", servitude.offered),
                    ("pressed", servitude.pressed),
                    ("sentenced", servitude.sentenced),
                    ("indentured", servitude.indentured),
                    ("served", servitude.served),
                    ("discharged", servitude.discharged),
                    ("expired", servitude.expired),
                    ("left", servitude.left),
                    ("fled", servitude.fled),
                    ("recaptured", std::mem::take(&mut servitude.recaptured)),
                    ("flight", std::mem::take(&mut servitude.flight)),
                    ("refused", {
                        // Servitude runs first.
                        let mut all = servitude.refused;
                        all.append(&mut refused);
                        all
                    }),
                ],
            ),
            effects: vec![],
            reason: ReasonCode::Applied,
            message: format!(
                "Late loans of lender {} are recovered under profile {}",
                lender.id, profile.id
            ),
        },
    )?;
    Ok(())
}

/// Expel from their organization each debtor with a late loan whose exile
/// step is reached.
/// The event names the advance only when the lender was under strain.
fn inputs_with_advance<const N: usize>(
    mut inputs: Value,
    advance: u64,
    lists: [(&str, Vec<Value>); N],
) -> Value {
    if advance > 0 {
        inputs["advance_ticks"] = json!(advance);
    }
    // Named only on the turns they happened: a killing without an order,
    // and each act of a servitude.
    for (name, list) in lists {
        if !list.is_empty() {
            inputs[name] = json!(list);
        }
    }
    inputs
}

/// What a recovery turn did about servitude.
#[derive(Default)]
struct Servitudes {
    offered: Vec<Value>,
    pressed: Vec<Value>,
    sentenced: Vec<Value>,
    indentured: Vec<Value>,
    served: Vec<Value>,
    discharged: Vec<Value>,
    expired: Vec<Value>,
    left: Vec<Value>,
    refused: Vec<Value>,
    recaptured: Vec<Value>,
    flight: Vec<Value>,
    fled: Vec<Value>,
}

impl Servitudes {
    fn is_empty(&self) -> bool {
        self.sentenced.is_empty()
            && self.offered.is_empty()
            && self.pressed.is_empty()
            && self.indentured.is_empty()
            && self.served.is_empty()
            && self.discharged.is_empty()
            && self.expired.is_empty()
            && self.left.is_empty()
            && self.recaptured.is_empty()
            && self.flight.is_empty()
            && self.fled.is_empty()
    }
}

/// Hostages working off the late loans of a private lender. For a debt a
/// hostage serves for: they pay on the terms in force, the executor takes
/// under the order where a court sentenced them, or, the term served, what
/// is left is written off. From a hostage the holder forced to work, the
/// collector takes what they hold. Otherwise a hostage held for the declared
/// time is put to work as the profile says: by their own offer, by force,
/// or by order. Returns the debts left to the other steps: none that is
/// served for on terms.
#[allow(clippy::too_many_arguments)]
fn serve_hostages(
    c: &mut Canonical,
    tick: Tick,
    lender: &Lender,
    profile: &RecoveryProfile,
    open: &BTreeMap<AccountId, Vec<(ObligationId, Tick)>>,
    input_id: &dyn Fn(&str) -> String,
    done: &mut Servitudes,
    blocked: &mut u64,
) -> Result<BTreeMap<AccountId, Vec<(ObligationId, Tick)>>, RuntimeError> {
    let Some(work) = profile.hostage_work.as_ref() else {
        return Ok(open.clone());
    };
    let resource = lender.resource;
    let holder = c
        .world
        .economy()
        .accounts
        .get(&lender.account)
        .ok_or(RuntimeError::InvalidSnapshot)?
        .owner;
    let hand = profile.collector.ok_or(RuntimeError::InvalidConfig)?;
    // A person alone has no court: they force.
    let court = match (&work.by, holder) {
        (
            HostageWorkBy::Court {
                issuer,
                executor,
                jurisdiction,
            },
            AccountOwner::Organization(_),
        ) => Some((*issuer, *executor, jurisdiction.as_str())),
        _ => None,
    };
    let offers = work.by == HostageWorkBy::Offer;
    let apply =
        |c: &mut Canonical, what: String, command: ObligationCommand| match allegiance::obligation(
            c,
            ObligationInput {
                input_id: input_id(&what),
                observed_at: tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
                command,
            },
        ) {
            Ok(receipt) => Ok(Some(receipt)),
            Err(error) if is_fatal_scheduled(&error) => Err(RuntimeError::World(error)),
            Err(_) => Ok(None),
        };
    // The first account of a person that holds the resource.
    let purse_of = |world: &World, person: PersonId| {
        world
            .economy()
            .accounts
            .values()
            .find(|account| {
                account.owner == AccountOwner::Person(person)
                    && account.balances.contains_key(&resource)
            })
            .map(|account| account.id)
    };
    let mut rest = BTreeMap::new();
    for (wallet, debts) in open {
        let Some(AccountOwner::Person(debtor)) = c
            .world
            .economy()
            .accounts
            .get(wallet)
            .map(|account| account.owner)
        else {
            rest.insert(*wallet, debts.clone());
            continue;
        };
        let terms = work.terms_for(&c.world, holder, debtor);
        let protected = match terms {
            HostageTerms::Harsh { protected, .. } | HostageTerms::Bondage { protected } => {
                protected
            }
            HostageTerms::Voluntary { .. } => Quantity::ZERO,
        };
        let mut left = Vec::new();
        for (id, due_at) in debts {
            let Some(debt) = c.world.obligations().iter().find(|debt| debt.id == *id) else {
                continue;
            };
            if !matches!(
                debt.status,
                ObligationStatus::Open | ObligationStatus::Defaulted
            ) {
                continue;
            }
            let owed = c.world.obligation_owed(*id, tick)?;
            let owed = add(owed.principal, owed.interest)?;
            let above = |world: &World, purse: AccountId| {
                let has = held(world, purse, resource);
                (
                    has,
                    (i128::from(has.scaled()) - i128::from(protected.scaled())).max(0),
                )
            };
            if let Some((served, servant)) = debt
                .servitude
                .and_then(|served| Some((served, served.servant?)))
            {
                if served.unending {
                    left.push((*id, *due_at));
                }
                if !served.unending && tick >= served.until {
                    let command = ObligationCommand::Discharge { obligation: *id };
                    match apply(c, format!("discharge:{}", id.0), command)? {
                        Some(receipt) => {
                            if let ObligationOutcome::WrittenOff {
                                principal,
                                interest,
                            } = receipt.outcome
                            {
                                done.discharged.push(json!({
                                    "obligation": id.0,
                                    "servant": servant,
                                    "forced": served.forced,
                                    "written_off": add(principal, interest)?,
                                    "tick": tick,
                                }));
                            }
                        }
                        None => *blocked += 1,
                    }
                    continue;
                }
                let Some(purse) = purse_of(&c.world, servant) else {
                    continue;
                };
                let (has, free) = above(&c.world, purse);
                let scaled = match terms {
                    HostageTerms::Voluntary { share_ppm, .. } => {
                        i128::from(has.scaled()) * i128::from(share_ppm) / 1_000_000
                    }
                    HostageTerms::Harsh { .. } | HostageTerms::Bondage { .. } => free,
                };
                let amount = floored(&c.world, resource, scaled)?.min(owed);
                if amount <= Quantity::ZERO {
                    continue;
                }
                // Sentenced, the executor takes; otherwise the servant pays.
                let command = match (served.order, court) {
                    (Some(order), Some((_, executor, _))) => ObligationCommand::GarnishServant {
                        executor,
                        order,
                        obligation: *id,
                        from: purse,
                        amount,
                        protected,
                    },
                    (Some(_), None) => continue,
                    (None, _) => ObligationCommand::Contribute {
                        by: AccountOwner::Person(servant),
                        from: purse,
                        obligation: *id,
                        amount,
                    },
                };
                match apply(c, format!("serve:{}", id.0), command)? {
                    Some(receipt) => {
                        if let ObligationOutcome::Paid {
                            principal,
                            interest,
                        } = receipt.outcome
                        {
                            done.served.push(json!({
                                "obligation": id.0,
                                "servant": servant,
                                "forced": served.forced,
                                "held": has,
                                "taken": add(principal, interest)?,
                                "tick": tick,
                            }));
                        }
                    }
                    None => *blocked += 1,
                }
                continue;
            }
            // Nobody serves on terms: the debt stays with the other steps
            // unless somebody starts to now.
            let held_now: Vec<(PersonId, Tick)> = debt
                .hostages
                .iter()
                .filter(|held| {
                    c.world
                        .hostage_of(held.person)
                        .is_some_and(|now| now.obligation == *id)
                })
                .map(|held| (held.person, held.since))
                .collect();
            let mut on_terms = false;
            for (hostage, since) in held_now {
                // Forced to work already: the collector takes what they hold.
                if c.world
                    .bond_of(hostage)
                    .is_some_and(|bond| bond.obligation == *id)
                {
                    let Some(purse) = purse_of(&c.world, hostage) else {
                        continue;
                    };
                    let (has, free) = above(&c.world, purse);
                    let amount = floored(&c.world, resource, free)?.min(owed);
                    if amount <= Quantity::ZERO {
                        continue;
                    }
                    let command = ObligationCommand::Take {
                        taker: holder,
                        hand,
                        from: Some(purse),
                        obligation: *id,
                        amount,
                        protected,
                    };
                    match apply(c, format!("press-take:{}:{}", id.0, hostage.0), command)? {
                        Some(receipt) => {
                            if let ObligationOutcome::Paid {
                                principal,
                                interest,
                            } = receipt.outcome
                            {
                                done.served.push(json!({
                                    "obligation": id.0,
                                    "servant": hostage,
                                    "forced": true,
                                    "held": has,
                                    "taken": add(principal, interest)?,
                                    "offence": c
                                        .world
                                        .offences()
                                        .last()
                                        .filter(|offence| offence.receipt == receipt.sequence)
                                        .map(|offence| offence.sequence),
                                    "tick": tick,
                                }));
                            }
                        }
                        None => *blocked += 1,
                    }
                    continue;
                }
                if tick.get() < since.get().saturating_add(work.after_ticks) {
                    continue;
                }
                if offers {
                    let debtor_holds = held(&c.world, *wallet, resource);
                    if work.unless_debtor_can_pay && debtor_holds >= owed {
                        continue;
                    }
                    let offer = match terms {
                        HostageTerms::Voluntary { term_ticks, .. } => {
                            fde_core::world::OfferTerms::Free { term_ticks }
                        }
                        HostageTerms::Harsh { term_ticks, .. } => {
                            fde_core::world::OfferTerms::Bound { term_ticks }
                        }
                        HostageTerms::Bondage { .. } => fde_core::world::OfferTerms::Unending,
                    };
                    let command = ObligationCommand::Offer {
                        by: AccountOwner::Person(hostage),
                        obligation: *id,
                        employer: work.employer,
                        terms: offer,
                        index_frozen: profile.servitude_fixes_prices
                            && !matches!(terms, HostageTerms::Bondage { .. }),
                    };
                    match apply(c, format!("offer:{}", id.0), command)? {
                        Some(_) => {
                            done.offered.push(json!({
                                "obligation": id.0,
                                "debtor": debtor,
                                "hostage": hostage,
                                "employer": work.employer,
                                "terms": terms.name(),
                                "debtor_holds": debtor_holds,
                                "owed": owed,
                                "tick": tick,
                            }));
                            on_terms = !matches!(terms, HostageTerms::Bondage { .. });
                        }
                        None => *blocked += 1,
                    }
                    break;
                }
                if let (
                    Some((issuer, executor, jurisdiction)),
                    HostageTerms::Harsh { term_ticks, .. },
                ) = (court, terms)
                {
                    let order = standing_order_for(
                        c,
                        issuer,
                        jurisdiction,
                        hostage,
                        OrderAction::Servitude,
                    )?;
                    let receipt = match order {
                        Some(order) => apply(
                            c,
                            format!("sentence-kin:{}", id.0),
                            ObligationCommand::SentenceKin {
                                executor,
                                order,
                                obligation: *id,
                                servant: hostage,
                                employer: work.employer,
                                term_ticks,
                                index_frozen: profile.servitude_fixes_prices,
                            },
                        )?,
                        None => None,
                    };
                    match (order, receipt) {
                        (Some(order), Some(_)) => {
                            done.sentenced.push(json!({
                                "obligation": id.0,
                                "debtor": debtor,
                                "servant": hostage,
                                "employer": work.employer,
                                "order": order,
                                "owed": owed,
                                "until": tick.get().saturating_add(term_ticks),
                                "tick": tick,
                            }));
                            on_terms = true;
                        }
                        _ => *blocked += 1,
                    }
                    break;
                }
                let command = ObligationCommand::Press {
                    taker: holder,
                    hand,
                    victim: hostage,
                    obligation: *id,
                    employer: work.employer,
                };
                match apply(c, format!("press:{}:{}", id.0, hostage.0), command)? {
                    Some(receipt) => done.pressed.push(json!({
                        "obligation": id.0,
                        "debtor": debtor,
                        "hostage": hostage,
                        "employer": work.employer,
                        "offence": c
                            .world
                            .offences()
                            .last()
                            .filter(|offence| offence.receipt == receipt.sequence)
                            .map(|offence| offence.sequence),
                        "tick": tick,
                    })),
                    None => *blocked += 1,
                }
            }
            if !on_terms {
                left.push((*id, *due_at));
            }
        }
        if !left.is_empty() {
            rest.insert(*wallet, left);
        }
    }
    Ok(rest)
}

/// Lawful servitude for the late loans of a lender. For a debt already
/// served for: the servant pays (a voluntary one a share of what they hold,
/// a sentenced one everything above the protected balance, taken by the
/// executor under the servitude order), or, the term served, what is left
/// is written off. Otherwise a debtor is sentenced where the forced step is
/// reached, or enters on their own where the table offers it and the next
/// step ahead is harsh. Returns the debts left to the other steps: none of
/// anybody who serves.
#[allow(clippy::too_many_arguments)]
fn serve(
    c: &mut Canonical,
    tick: Tick,
    lender: &Lender,
    profile: &RecoveryProfile,
    open: &BTreeMap<AccountId, Vec<(ObligationId, Tick)>>,
    input_id: &dyn Fn(&str) -> String,
    done: &mut Servitudes,
    blocked: &mut u64,
) -> Result<BTreeMap<AccountId, Vec<(ObligationId, Tick)>>, RuntimeError> {
    if profile.private {
        return serve_hostages(c, tick, lender, profile, open, input_id, done, blocked);
    }
    let resource = lender.resource;
    let forced_step = profile.steps.iter().find_map(|step| match step.kind {
        RecoveryKind::Servitude {
            employer,
            term_ticks,
            protected,
        } => Some((step.after_ticks, employer, term_ticks, protected)),
        _ => None,
    });
    let apply =
        |c: &mut Canonical, what: String, command: ObligationCommand| match allegiance::obligation(
            c,
            ObligationInput {
                input_id: input_id(&what),
                observed_at: tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
                command,
            },
        ) {
            Ok(receipt) => Ok(Some(receipt)),
            Err(error) if is_fatal_scheduled(&error) => Err(RuntimeError::World(error)),
            Err(_) => Ok(None),
        };
    let mut rest = BTreeMap::new();
    // Fugitives brought back this turn: debt, tick of the flight, person.
    let mut back = Vec::<(u64, u64, PersonId)>::new();
    for (wallet, debts) in open {
        let Some(AccountOwner::Person(person)) = c
            .world
            .economy()
            .accounts
            .get(wallet)
            .map(|account| account.owner)
        else {
            rest.insert(*wallet, debts.clone());
            continue;
        };
        for (id, _) in debts {
            let Some(debt) = c.world.obligations().iter().find(|debt| debt.id == *id) else {
                continue;
            };
            let Some(served) = debt.servitude.filter(|_| {
                matches!(
                    debt.status,
                    ObligationStatus::Open | ObligationStatus::Defaulted
                )
            }) else {
                continue;
            };
            // Somebody a court holds neither walks out of a servitude nor
            // is brought back to it, and nothing is taken from somebody
            // held for life.
            let jailed =
                c.world.people().get(&person).is_some_and(|person| {
                    matches!(person.legal_status, LegalStatus::Detained { .. })
                });
            if held_for_life(&c.world, person) {
                continue;
            }
            // A fugitive is out of reach: nothing is taken and the term
            // does not end. A table that pursues brings them back.
            if let Some(fled) = served.fled_at {
                if jailed {
                    continue;
                }
                let away = tick.get().saturating_sub(fled.get());
                let (Some(_), Some(order)) = (
                    profile.pursuit.filter(|rule| away >= rule.after_ticks),
                    served.order,
                ) else {
                    continue;
                };
                let who = (*id, person, tick);
                let Some(executor) =
                    appoint(c, profile, OrderKind::Servitude, who, &mut done.refused)
                else {
                    continue;
                };
                let command = ObligationCommand::Recapture {
                    executor,
                    order,
                    obligation: *id,
                };
                match apply(c, format!("recapture:{}", id.0), command)? {
                    Some(_) => {
                        done.recaptured.push(json!({
                            "obligation": id.0,
                            "debtor": person,
                            "executor": executor,
                            "officer": officer_for(c, executor, person, tick),
                            "fled": fled,
                            "away": away,
                            "until": c.world.servitude_of(person).map(|served| served.until),
                            "tick": tick,
                        }));
                        back.push((id.0, fled.get(), person));
                    }
                    None => *blocked += 1,
                }
                continue;
            }
            // Whoever will not bear it walks out, the term not yet served.
            if let (Some(rule), Some(_), true, false) =
                (profile.flight, served.order, served.forced, jailed)
                && tick < served.until
                && tick.get().saturating_sub(served.since.get()) >= rule.after_ticks
                && let Some(value) = c
                    .world
                    .people()
                    .get(&person)
                    .map(|servant| rule.gate().value(servant))
                && rule.gate().holds(value)
            {
                let command = ObligationCommand::Flee {
                    by: AccountOwner::Person(person),
                    obligation: *id,
                };
                match apply(c, format!("flee:{}", id.0), command)? {
                    Some(_) => {
                        let mut entry = json!({
                            "obligation": id.0,
                            "debtor": person,
                            "served": tick.get().saturating_sub(served.since.get()),
                            "tick": tick,
                        });
                        entry[rule.servant_trait.name()] = json!(value);
                        done.fled.push(entry);
                    }
                    None => *blocked += 1,
                }
                continue;
            }
            // Somebody the court has no regard for, on a table with the step
            // of custody for life, serves the term and still owes the rest.
            if tick >= served.until
                && served.servant.is_none()
                && life_step(c, profile, person).is_some()
            {
                let owed = c.world.obligation_owed(*id, tick)?;
                let owed = add(owed.principal, owed.interest)?;
                let command = ObligationCommand::Expire {
                    by: debt.creditor_owner,
                    obligation: *id,
                };
                match apply(c, format!("expire:{}", id.0), command)? {
                    Some(_) => done.expired.push(json!({
                        "obligation": id.0,
                        "debtor": person,
                        "forced": served.forced,
                        "owed": owed,
                        "tick": tick,
                    })),
                    None => *blocked += 1,
                }
                continue;
            }
            if tick >= served.until {
                let command = ObligationCommand::Discharge { obligation: *id };
                match apply(c, format!("discharge:{}", id.0), command)? {
                    Some(receipt) => {
                        if let ObligationOutcome::WrittenOff {
                            principal,
                            interest,
                        } = receipt.outcome
                        {
                            done.discharged.push(json!({
                                "obligation": id.0,
                                "debtor": person,
                                "forced": served.forced,
                                "written_off": add(principal, interest)?,
                                "tick": tick,
                            }));
                        }
                    }
                    None => *blocked += 1,
                }
                continue;
            }
            let has = held(&c.world, *wallet, resource);
            let owed = c.world.obligation_owed(*id, tick)?;
            let owed = add(owed.principal, owed.interest)?;
            let command = match (served.forced, served.order, profile.indenture) {
                (true, Some(order), _) => {
                    let protected = forced_step.map_or(Quantity::ZERO, |step| step.3);
                    let free = has.checked_sub(protected).unwrap_or(Quantity::ZERO);
                    let amount = floored(&c.world, resource, i128::from(free.scaled()))?.min(owed);
                    let who = (*id, person, tick);
                    (amount > Quantity::ZERO)
                        .then(|| appoint(c, profile, OrderKind::Garnish, who, &mut done.refused))
                        .flatten()
                        .map(|executor| ObligationCommand::Garnish {
                            executor,
                            order,
                            obligation: *id,
                            amount,
                            protected,
                        })
                }
                (false, _, Some(rule)) => {
                    let share = floored(
                        &c.world,
                        resource,
                        i128::from(has.scaled()) * i128::from(rule.share_ppm) / 1_000_000,
                    )?;
                    // Whoever can pay the debt off pays it and leaves.
                    let spare = has.checked_sub(rule.keeps).unwrap_or(Quantity::ZERO);
                    let amount = if spare >= owed { owed } else { share.min(owed) };
                    (amount > Quantity::ZERO).then_some(ObligationCommand::Pay {
                        by: AccountOwner::Person(person),
                        obligation: *id,
                        amount,
                    })
                }
                _ => None,
            };
            let Some(command) = command else {
                continue;
            };
            match apply(c, format!("serve:{}", id.0), command)? {
                Some(receipt) => {
                    if let ObligationOutcome::Paid {
                        principal,
                        interest,
                    } = receipt.outcome
                    {
                        let taken = add(principal, interest)?;
                        done.served.push(json!({
                            "obligation": id.0,
                            "debtor": person,
                            "forced": served.forced,
                            "held": has,
                            "taken": taken,
                            "tick": tick,
                        }));
                        if !served.forced && taken >= owed {
                            done.left.push(json!({
                                "obligation": id.0,
                                "debtor": person,
                                "paid": taken,
                                "tick": tick,
                            }));
                        }
                    }
                }
                None => *blocked += 1,
            }
        }
        if c.world.servitude_of(person).is_some() {
            continue;
        }
        let alive = c
            .world
            .people()
            .get(&person)
            .is_some_and(|person| person.life == LifeState::Alive);
        let mut entered = false;
        // Somebody the court has no regard for is held for life where the
        // table says so. Servitude is not offered to them; the court still
        // orders it while the step of custody for life is ahead.
        let life = life_step(c, profile, person);
        if alive && c.world.bound_employer(person).is_none() {
            for (id, due_at) in debts {
                let Some(debt) = c.world.obligations().iter().find(|debt| debt.id == *id) else {
                    continue;
                };
                if !matches!(
                    debt.status,
                    ObligationStatus::Open | ObligationStatus::Defaulted
                ) {
                    continue;
                }
                let grace = debt.terms.arrears.map_or(0, |terms| terms.grace_ticks);
                let late = tick
                    .get()
                    .saturating_sub(due_at.get().saturating_add(grace));
                if late == 0 {
                    continue;
                }
                // The sum the debt stands still at.
                let owed = c.world.obligation_owed(*id, tick)?;
                let owed = add(owed.principal, owed.interest)?;
                if let Some((_, employer, term_ticks, _)) =
                    forced_step.filter(|step| step.0 <= late && life.is_none_or(|at| late < at))
                {
                    let order = standing_order_for(
                        c,
                        profile.issuer,
                        &profile.jurisdiction,
                        person,
                        OrderAction::Servitude,
                    )?;
                    let who = (*id, person, tick);
                    let Some(executor) = order.and_then(|_| {
                        appoint(c, profile, OrderKind::Servitude, who, &mut done.refused)
                    }) else {
                        // Issued and refused, the order stands unexecuted.
                        if order.is_none() {
                            *blocked += 1;
                        }
                        break;
                    };
                    let receipt = match order {
                        Some(order) => apply(
                            c,
                            format!("sentence:{}", id.0),
                            ObligationCommand::Sentence {
                                executor,
                                order,
                                obligation: *id,
                                employer,
                                term_ticks,
                                index_frozen: profile.servitude_fixes_prices,
                            },
                        )?,
                        None => None,
                    };
                    match (order, receipt) {
                        (Some(order), Some(_)) => {
                            done.sentenced.push(json!({
                                "obligation": id.0,
                                "debtor": person,
                                "employer": employer,
                                "order": order,
                                "owed": owed,
                                "until": tick.get().saturating_add(term_ticks),
                                "tick": tick,
                            }));
                            entered = true;
                        }
                        _ => *blocked += 1,
                    }
                    break;
                }
                let ahead = profile.steps.iter().find(|step| step.after_ticks > late);
                // No more volunteers at a time than the offer has places.
                let room = |rule: &Indenture| {
                    let serving = c
                        .world
                        .obligations()
                        .iter()
                        .filter(|debt| {
                            matches!(
                                debt.status,
                                ObligationStatus::Open | ObligationStatus::Defaulted
                            ) && debt.servitude.is_some_and(|served| {
                                !served.forced && served.employer == rule.employer
                            })
                        })
                        .count();
                    u32::try_from(serving).is_ok_and(|serving| serving < rule.places)
                };
                // Whoever left it once is not offered it again for that debt.
                let walked = c.world.obligation_receipts().iter().any(|receipt| {
                    receipt.obligation == *id && receipt.outcome == ObligationOutcome::Left
                });
                if let Some(rule) = profile.indenture.filter(|rule| {
                    life.is_none()
                        && !walked
                        && ahead.is_some_and(|step| step.kind.harsh())
                        && room(rule)
                }) {
                    let command = ObligationCommand::Indenture {
                        by: AccountOwner::Person(person),
                        obligation: *id,
                        employer: rule.employer,
                        term_ticks: rule.term_ticks,
                        index_frozen: profile.servitude_fixes_prices,
                    };
                    if apply(c, format!("indenture:{}", id.0), command)?.is_some() {
                        done.indentured.push(json!({
                            "obligation": id.0,
                            "debtor": person,
                            "employer": rule.employer,
                            "late": late,
                            "owed": owed,
                            "until": tick.get().saturating_add(rule.term_ticks),
                            "tick": tick,
                        }));
                        entered = true;
                    } else {
                        *blocked += 1;
                    }
                    break;
                }
            }
        }
        if !entered {
            rest.insert(*wallet, debts.clone());
        }
    }
    try_flights(c, tick, lender, profile, &back, done, blocked)?;
    Ok(rest)
}

/// The court's turn on flights from this lender's servitudes: cases under
/// way go on, and each fugitive brought back this turn gets one. The
/// receipt of the flight is the evidence and the finding is guilty.
fn try_flights(
    c: &mut Canonical,
    tick: Tick,
    lender: &Lender,
    profile: &RecoveryProfile,
    back: &[(u64, u64, PersonId)],
    done: &mut Servitudes,
    blocked: &mut u64,
) -> Result<(), RuntimeError> {
    let Some(term) = profile.pursuit.and_then(|rule| rule.custody_ticks) else {
        return Ok(());
    };
    let ours = |world: &World, id: u64| {
        world
            .obligations()
            .iter()
            .any(|debt| debt.id.0 == id && debt.terms.creditor == lender.account)
    };
    let mut work = BTreeMap::<(u64, u64), PersonId>::new();
    for case in c.world.justice().cases.values() {
        if case.allegation == FLIGHT
            && case.jurisdiction == profile.jurisdiction
            && !matches!(case.stage, CaseStage::Finalized | CaseStage::Lapsed)
            && let Some((id, fled)) = case
                .id
                .strip_prefix("flight:")
                .and_then(|rest| rest.split_once(':'))
            && let (Ok(id), Ok(fled)) = (id.parse(), fled.parse())
            && ours(&c.world, id)
        {
            work.insert((id, fled), case.subject);
        }
    }
    for (id, fled, person) in back {
        work.insert((*id, *fled), *person);
    }
    for ((id, fled), person) in work {
        let who = (ObligationId(id), person, tick);
        let executor = appoint(c, profile, OrderKind::Custody, who, &mut done.refused);
        // Somebody the court has no regard for who walked out of a
        // sentence is held for life where the table has that step.
        let term = life_step(c, profile, person).map_or(term, |_| u64::MAX);
        let charge = Charge {
            case_id: format!("flight:{id}:{fled}"),
            person,
            court: profile.issuer,
            executor,
            jurisdiction: &profile.jurisdiction,
            term,
            allegation: FLIGHT,
            evidence: format!("obligation:{id}:fled:{fled}"),
            origin: "obligations_ledger",
            entry: json!({"obligation": id, "debtor": person, "fled": fled}),
            known: books_show(c, lender, id),
            conduct: profile.conduct,
        };
        pursue(c, tick, &charge, &|_| Ok(true), &mut done.flight, blocked)?;
    }
    Ok(())
}

fn exile(
    c: &mut Canonical,
    tick: Tick,
    profile: &RecoveryProfile,
    open: &BTreeMap<AccountId, Vec<(ObligationId, Tick)>>,
    acts: &mut Vec<Value>,
    (blocked, refused): (&mut u64, &mut Vec<Value>),
) -> Result<(), RuntimeError> {
    let Some(after) = profile
        .steps
        .iter()
        .rev()
        .find(|step| matches!(step.kind, RecoveryKind::Exile))
        .map(|step| step.after_ticks)
    else {
        return Ok(());
    };
    for (wallet, debts) in open {
        let Some(AccountOwner::Person(person)) = c
            .world
            .economy()
            .accounts
            .get(wallet)
            .map(|account| account.owner)
        else {
            continue;
        };
        // The first late debt that reached the step is the one named.
        let reached = debts.iter().find(|(id, due_at)| {
            c.world
                .obligations()
                .iter()
                .find(|debt| debt.id == *id)
                .is_some_and(|debt| {
                    let grace = debt.terms.arrears.map_or(0, |terms| terms.grace_ticks);
                    let late = tick
                        .get()
                        .saturating_sub(due_at.get().saturating_add(grace));
                    late > 0
                        && after <= late
                        && matches!(
                            debt.status,
                            ObligationStatus::Open | ObligationStatus::Defaulted
                        )
                })
        });
        let Some((id, _)) = reached else {
            continue;
        };
        let member = c.world.people().get(&person).and_then(|p| {
            (p.life == fde_core::people::LifeState::Alive)
                .then_some(p.relations.membership)
                .flatten()
        });
        let Some(organization) = member else {
            continue;
        };
        if acts.len() >= MAX_REGIME_LOANS {
            break;
        }
        let pending = |world: &World| {
            world
                .justice()
                .orders
                .iter()
                .rev()
                .find(|order| {
                    order.action == OrderAction::Exile
                        && order.target == person
                        && order.issuer == profile.issuer
                        && order.jurisdiction == profile.jurisdiction
                        && !order.executed
                })
                .map(|order| order.id)
        };
        let act = format!("exile:{}", id.0);
        if pending(&c.world).is_none()
            && !super::justice::apply_for_regime(
                c,
                &act,
                &JusticeCommand::IssueOrder {
                    issuer: profile.issuer,
                    target: person,
                    action: OrderAction::Exile,
                    jurisdiction: profile.jurisdiction.clone(),
                    expiry: None,
                },
                tick,
            )?
        {
            *blocked += 1;
            continue;
        }
        let Some(order_id) = pending(&c.world) else {
            *blocked += 1;
            continue;
        };
        let who = (*id, person, tick);
        let Some(executor) = appoint(c, profile, OrderKind::Exile, who, refused) else {
            continue;
        };
        if !super::justice::apply_for_regime(
            c,
            &act,
            &JusticeCommand::ExecuteOrder {
                order_id,
                target: person,
                action: OrderAction::Exile,
                executor,
                confirmation: WorldConfirmation::Confirmed,
            },
            tick,
        )? {
            *blocked += 1;
            continue;
        }
        acts.push(json!({
            "obligation": id.0,
            "wallet": wallet,
            "debtor": person,
            "organization": organization,
            "order": order_id,
            "officer": officer_for(c, executor, person, tick),
            "tick": tick,
        }));
    }
    Ok(())
}

/// One debtor and one of their late debts, with the standing seizure order.
struct Target {
    person: PersonId,
    wallet: AccountId,
    obligation: ObligationId,
    order: u64,
}

/// Kill the debtor under a death order, pay the debt from what they held and
/// write off the rest. `None` when core refused a part of it; a debtor already
/// dead is only collected from.
fn kill_and_settle(
    c: &mut Canonical,
    tick: Tick,
    lender: &Lender,
    profile: &RecoveryProfile,
    target: &Target,
    input_id: &dyn Fn(&str) -> String,
) -> Result<Option<Value>, RuntimeError> {
    let person = target.person;
    let id = target.obligation;
    let alive = |world: &World| {
        world
            .people()
            .get(&person)
            .is_some_and(|p| p.life == fde_core::people::LifeState::Alive)
    };
    let death_order = |world: &World, executed: bool| {
        world
            .justice()
            .orders
            .iter()
            .rev()
            .find(|order| {
                order.action == OrderAction::Death
                    && order.target == person
                    && order.issuer == profile.issuer
                    && order.jurisdiction == profile.jurisdiction
                    && order.executed == executed
            })
            .map(|order| order.id)
    };
    if alive(&c.world) {
        let act = format!("kill:{}", id.0);
        if death_order(&c.world, false).is_none()
            && !super::justice::apply_for_regime(
                c,
                &act,
                &JusticeCommand::IssueOrder {
                    issuer: profile.issuer,
                    target: person,
                    action: OrderAction::Death,
                    jurisdiction: profile.jurisdiction.clone(),
                    expiry: None,
                },
                tick,
            )?
        {
            return Ok(None);
        }
        let Some(order_id) = death_order(&c.world, false) else {
            return Ok(None);
        };
        if !super::justice::apply_for_regime(
            c,
            &act,
            &JusticeCommand::ExecuteOrder {
                order_id,
                target: person,
                action: OrderAction::Death,
                executor: profile.executor,
                confirmation: WorldConfirmation::Confirmed,
            },
            tick,
        )? || alive(&c.world)
        {
            return Ok(None);
        }
    }
    let Some(order) = death_order(&c.world, true) else {
        // Dead of something else: nothing here killed them.
        return Ok(None);
    };
    let owed = c.world.obligation_owed(id, tick)?;
    let owed = add(owed.principal, owed.interest)?;
    let has = held(&c.world, target.wallet, lender.resource);
    let mut collected = Quantity::ZERO;
    let snapshot = c.world.clone();
    let apply = |world: &mut World, what: &str, command: ObligationCommand| {
        world.apply_obligation(ObligationInput {
            input_id: input_id(&format!("{what}:{}", id.0)),
            observed_at: tick,
            source: SOURCE.into(),
            proof: REGIME_RULE.into(),
            command,
        })
    };
    let done = (|| -> Result<bool, WorldError> {
        let amount = owed.min(has);
        if amount > Quantity::ZERO {
            let receipt = apply(
                &mut c.world,
                "estate",
                ObligationCommand::Garnish {
                    executor: profile.executor,
                    order: target.order,
                    obligation: id,
                    amount,
                    protected: Quantity::ZERO,
                },
            )?;
            if let ObligationOutcome::Paid {
                principal,
                interest,
            } = receipt.outcome
            {
                collected = principal
                    .checked_add(interest)
                    .ok_or(WorldError::Overflow)?;
            }
        }
        if collected < owed {
            let by = c
                .world
                .economy()
                .accounts
                .get(&lender.account)
                .ok_or(WorldError::InvalidBinding)?
                .owner;
            let receipt = apply(
                &mut c.world,
                "write-off",
                ObligationCommand::WriteOff { by, obligation: id },
            )?;
            return Ok(matches!(
                receipt.outcome,
                ObligationOutcome::WrittenOff { .. }
            ));
        }
        Ok(true)
    })();
    match done {
        Ok(true) => Ok(Some(json!({
            "obligation": id.0,
            "wallet": target.wallet,
            "debtor": person,
            "death_order": order,
            "owed": owed,
            "held": has,
            "collected": collected,
            "written_off": owed.checked_sub(collected).ok_or(RuntimeError::Overflow)?,
            "tick": tick,
        }))),
        Err(error) if is_fatal_scheduled(&error) => Err(RuntimeError::World(error)),
        Ok(false) | Err(_) => {
            c.world = snapshot;
            Ok(None)
        }
    }
}

/// The allegation of every case the regime opens for a late debt.
const UNPAID_DEBT: &str = "unpaid_debt";

/// Open a case for each late loan whose prosecution step is reached, and
/// move every case of this lender's loans one stage on where core allows:
/// report, investigation with the ledger as evidence, accusation, hearing,
/// finding, custody for the term, release, close.
fn prosecute(
    c: &mut Canonical,
    tick: Tick,
    lender: &Lender,
    profile: &RecoveryProfile,
    open: &BTreeMap<AccountId, Vec<(ObligationId, Tick)>>,
    acts: &mut Vec<Value>,
    (blocked, refused): (&mut u64, &mut Vec<Value>),
) -> Result<(), RuntimeError> {
    // Custody for life is for the people the court's faction declares no
    // regard for; anybody else gets the term, where one is declared.
    let step_for = |c: &Canonical, person: PersonId| {
        let disregarded = disregarded(c, profile.issuer, person);
        let life = profile
            .steps
            .iter()
            .find(|step| disregarded && matches!(step.kind, RecoveryKind::LifeCustody))
            // No tick is ever late enough to release.
            .map(|step| (step.after_ticks, u64::MAX));
        life.or_else(|| {
            profile.steps.iter().find_map(|step| match step.kind {
                RecoveryKind::Prosecute { term_ticks } => Some((step.after_ticks, term_ticks)),
                _ => None,
            })
        })
    };
    let loan_of = |world: &World, id: u64| {
        world
            .obligations()
            .iter()
            .find(|debt| debt.id.0 == id)
            .filter(|debt| {
                debt.terms.kind == ObligationKind::Loan
                    && debt.terms.creditor == lender.account
                    && debt.terms.resource == lender.resource
            })
            .map(|debt| (debt.id, debt.terms.debtor))
    };
    // Cases already under way, then late loans without one, by debt id.
    let mut work = BTreeMap::<u64, PersonId>::new();
    for case in c.world.justice().cases.values() {
        if case.allegation == UNPAID_DEBT
            && case.jurisdiction == profile.jurisdiction
            && !matches!(case.stage, CaseStage::Finalized | CaseStage::Lapsed)
            && let Some(id) = case.id.strip_prefix("debt:").and_then(|id| id.parse().ok())
            && loan_of(&c.world, id).is_some()
        {
            work.insert(id, case.subject);
        }
    }
    {
        for (wallet, debts) in open {
            let Some(AccountOwner::Person(person)) = c
                .world
                .economy()
                .accounts
                .get(wallet)
                .map(|account| account.owner)
            else {
                continue;
            };
            let Some((after, _)) = step_for(c, person) else {
                continue;
            };
            for (id, due_at) in debts {
                let Some(debt) = c.world.obligations().iter().find(|debt| debt.id == *id) else {
                    continue;
                };
                let grace = debt.terms.arrears.map_or(0, |terms| terms.grace_ticks);
                let late = tick
                    .get()
                    .saturating_sub(due_at.get().saturating_add(grace));
                if late > 0
                    && after <= late
                    && matches!(
                        debt.status,
                        ObligationStatus::Open | ObligationStatus::Defaulted
                    )
                    && !c
                        .world
                        .justice()
                        .cases
                        .contains_key(&format!("debt:{}", id.0))
                {
                    work.insert(id.0, person);
                }
            }
        }
    }
    let court = profile.issuer;
    for (id, person) in work {
        if acts.len() >= MAX_REGIME_LOANS {
            break;
        }
        let term = step_for(c, person).map_or(0, |(_, term)| term);
        // With nobody to take the debtor into custody the case is tried
        // all the same and the sentence waits.
        let who = (ObligationId(id), person, tick);
        let executor = appoint(c, profile, OrderKind::Custody, who, refused);
        let charge = Charge {
            case_id: format!("debt:{id}"),
            person,
            court,
            executor,
            jurisdiction: &profile.jurisdiction,
            term,
            allegation: UNPAID_DEBT,
            evidence: format!("obligation:{id}"),
            origin: "obligations_ledger",
            entry: json!({"obligation": id, "debtor": person}),
            known: books_show(c, lender, id),
            conduct: profile.conduct,
        };
        // Guilty only of a debt still owed.
        let owing = |c: &Canonical| -> Result<bool, RuntimeError> {
            Ok(match loan_of(&c.world, id) {
                Some((debt, _)) => {
                    let owed = c.world.obligation_owed(debt, tick)?;
                    c.world.obligations().iter().any(|record| {
                        record.id == debt
                            && matches!(
                                record.status,
                                ObligationStatus::Open | ObligationStatus::Defaulted
                            )
                    }) && add(owed.principal, owed.interest)? > Quantity::ZERO
                }
                None => false,
            })
        };
        pursue(c, tick, &charge, &owing, acts, blocked)?;
    }
    // Escapes from the custody of these cases, where the table tries them:
    // trials under way, then each escape somebody was brought back from.
    let Some(term) = profile
        .conduct
        .and_then(|conduct| conduct.escape)
        .and_then(|rule| rule.tried)
    else {
        return Ok(());
    };
    let debt_of = |case_id: &str| -> Option<u64> {
        case_id.strip_prefix("debt:").and_then(|id| id.parse().ok())
    };
    let mut trials = BTreeMap::<String, (u64, PersonId)>::new();
    for case in c.world.justice().cases.values() {
        if case.allegation == ESCAPE
            && case.jurisdiction == profile.jurisdiction
            && !matches!(case.stage, CaseStage::Finalized | CaseStage::Lapsed)
            && let Some(id) = case
                .id
                .strip_prefix("escape:")
                .and_then(|_| debt_of(sentence_of(&case.id)))
            && loan_of(&c.world, id).is_some()
        {
            trials.insert(case.id.clone(), (id, case.subject));
        }
    }
    for (case_id, record) in &c.custody {
        let trial = format!("escape:{case_id}:{}", record.escapes);
        if record.escapes > 0
            && record.escaped_at.is_none()
            && !record.returning
            && !c.world.justice().cases.contains_key(&trial)
            && let Some(id) = debt_of(sentence_of(case_id))
            && let Some((_, wallet)) = loan_of(&c.world, id)
            && let Some(AccountOwner::Person(person)) = c
                .world
                .economy()
                .accounts
                .get(&wallet)
                .map(|account| account.owner)
        {
            trials.insert(trial, (id, person));
        }
    }
    // The custody for an escape may be escaped from too, while the
    // sentence it began with has escapes left.
    let conduct = profile.conduct;
    for (case_id, (id, person)) in trials {
        if acts.len() >= MAX_REGIME_LOANS {
            break;
        }
        let who = (ObligationId(id), person, tick);
        let executor = appoint(c, profile, OrderKind::Custody, who, refused);
        let charge = Charge {
            evidence: format!("custody:{case_id}"),
            case_id,
            person,
            court,
            executor,
            jurisdiction: &profile.jurisdiction,
            term,
            allegation: ESCAPE,
            origin: "custody_record",
            entry: json!({"obligation": id, "debtor": person}),
            known: books_show(c, lender, id),
            conduct,
        };
        pursue(c, tick, &charge, &|_| Ok(true), acts, blocked)?;
    }
    Ok(())
}

const ASSAULT: &str = "assault_on_a_guard";
const PAROLE: &str = "parole_broken";
const TREASON: &str = "served_another_organization";

/// A guard held hostage comes free: they resent the captor, and may leave
/// the jailer's organization for good.
fn hostage_free(
    c: &mut Canonical,
    tick: Tick,
    guard: PersonId,
    held: &Captive,
    since: u64,
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let Some(own) = held.rule.own else {
        return Ok(());
    };
    if !living(&c.world, guard) {
        return Ok(());
    }
    if own.resents > 0 {
        let _ = c
            .world
            .shift_regard(guard, held.by, 0, i16::from(own.resents));
    }
    if let Some(rule) = own.leaves
        && since >= rule.held_at_least
        && c.world
            .people()
            .get(&guard)
            .is_some_and(|person| rule.who.holds(rule.who.value(person)))
        && allegiance::quit(c, tick, guard, held.jailer)?
    {
        acts.push(json!({
            "act": "guard_left", "tick": tick, "guard": guard, "by": held.by,
            "debtor": held.by, "case": held.case,
        }));
    }
    Ok(())
}

/// The custody case an attack recorded by this regime goes back to, and
/// the guard: `regime:breakout:<case>:<guard>` or
/// `regime:hostage-<why>:<case>:<guard>`.
fn attack_case(input_id: &str) -> Option<&str> {
    let (kind, rest) = input_id.strip_prefix("regime:")?.split_once(':')?;
    (kind == "breakout" || kind.starts_with("hostage-"))
        .then(|| rest.rsplit_once(':'))
        .flatten()
        .map(|(case, _)| case)
}

/// What follows a breakout under this table: each guard taken along is let
/// go, ransomed or harmed, and each attack on a guard is tried once the
/// attacker is held again, where the table tries them.
fn aftermath(
    c: &mut Canonical,
    tick: Tick,
    profile: &RecoveryProfile,
    acts: &mut Vec<Value>,
    (blocked, refused): (&mut u64, &mut Vec<Value>),
) -> Result<(), RuntimeError> {
    let ours = |c: &Canonical, case_id: &str| {
        c.world
            .justice()
            .cases
            .get(case_id)
            .is_some_and(|case| case.jurisdiction == profile.jurisdiction)
    };
    let detained = |c: &Canonical, person: PersonId| {
        c.world
            .people()
            .get(&person)
            .is_some_and(|person| matches!(person.legal_status, LegalStatus::Detained { .. }))
    };
    let held: Vec<(PersonId, Captive)> = c
        .captives
        .iter()
        .filter(|(_, held)| ours(c, &held.case))
        .map(|(guard, held)| (*guard, held.clone()))
        .collect();
    for (guard, mut held) in held {
        let row = |act: &str, why: &str| {
            json!({
                "act": act, "why": why, "tick": tick, "guard": guard, "by": held.by,
                "debtor": held.by, "case": held.case,
            })
        };
        if !living(&c.world, guard) {
            c.captives.remove(&guard);
            continue;
        }
        let attack = |c: &mut Canonical, harm: AssaultHarm, why: &str| {
            allegiance::assault(
                c,
                AssaultInput {
                    input_id: format!("regime:hostage-{why}:{}:{}", held.case, guard.0),
                    observed_at: tick,
                    source: SOURCE.into(),
                    proof: REGIME_RULE.into(),
                    attacker: held.by,
                    victim: guard,
                    harm,
                },
            )
        };
        let injure = AssaultHarm::Injure {
            severity: u16::from(held.hurt.severity),
            heal_ticks: held.hurt.heal_ticks,
        };
        let since = tick.get().saturating_sub(held.since.get());
        // What the guard does by their own character.
        let own = held.rule.own.unwrap_or_default();
        let is = |c: &Canonical, who: &LeaderGate| {
            c.world
                .people()
                .get(&guard)
                .is_some_and(|person| who.holds(who.value(person)))
        };
        let captor_at_large = living(&c.world, held.by) && !detained(c, held.by);
        if captor_at_large
            && let Some(turn) = own.turned
            && since >= turn.after_ticks
            && is(c, &turn.who)
            && let Some(organization) = c
                .world
                .people()
                .get(&held.by)
                .and_then(|person| person.relations.membership)
            && organization != held.jailer
            && c.world.affiliation(guard, organization).is_none()
        {
            let sent = allegiance::affiliate(
                c,
                fde_core::world::AffiliateInput {
                    subject: guard,
                    organization,
                    secret: true,
                    loyalty: turn.loyalty,
                },
                "regime:hostage-turned",
            );
            match sent {
                Ok(()) => {
                    let _ = c
                        .world
                        .shift_loyalty(guard, None, -i16::from(turn.main_cut));
                    let mut turned = row("hostage_turned", "turned");
                    turned["organization"] = json!(organization);
                    acts.push(turned);
                    c.captives.remove(&guard);
                    continue;
                }
                Err(error) if is_fatal_scheduled(&error) => {
                    return Err(RuntimeError::World(error));
                }
                Err(_) => {}
            }
        }
        if captor_at_large
            && since > 0
            && let Some(rule) = own.escape
            && is(c, &rule.who)
        {
            let periods = since
                / c.config
                    .regime
                    .as_ref()
                    .map_or(1, |r| r.period_ticks)
                    .max(1);
            let chance = u64::from(rule.chance)
                .saturating_add(u64::from(rule.per_period).saturating_mul(periods))
                .min(100);
            if roll(c.seed, guard, tick, 10) < chance {
                acts.push(row("hostage_escaped", "escaped"));
                hostage_free(c, tick, guard, &held, since, acts)?;
                c.captives.remove(&guard);
                continue;
            }
        }
        if captor_at_large
            && since > 0
            && !held.fought
            && let Some(rule) = own.fight
            && is(c, &rule.who)
        {
            let won = roll(c.seed, guard, tick, 11) < u64::from(rule.chance);
            let (attacker, victim) = if won {
                (guard, held.by)
            } else {
                (held.by, guard)
            };
            let fought = allegiance::assault(
                c,
                AssaultInput {
                    input_id: format!("regime:hostage-fought:{}:{}", held.case, guard.0),
                    observed_at: tick,
                    source: SOURCE.into(),
                    proof: REGIME_RULE.into(),
                    attacker,
                    victim,
                    harm: AssaultHarm::Injure {
                        severity: u16::from(rule.hurt.severity),
                        heal_ticks: rule.hurt.heal_ticks,
                    },
                },
            );
            match fought {
                Ok(_) => {
                    let mut entry = row("hostage_fought", if won { "won" } else { "lost" });
                    entry["won"] = json!(won);
                    acts.push(entry);
                    if won {
                        hostage_free(c, tick, guard, &held, since, acts)?;
                        c.captives.remove(&guard);
                        continue;
                    }
                    held.fought = true;
                }
                Err(error) if is_fatal_scheduled(&error) => {
                    return Err(RuntimeError::World(error));
                }
                Err(_) => {}
            }
        }
        // How it ends, if it ends now.
        let why = if !living(&c.world, held.by) {
            Some("captor_dead")
        } else if detained(c, held.by) {
            Some("recaptured")
        } else if held.rule.free_after.is_some_and(|after| since >= after) {
            Some("let_go")
        } else {
            None
        };
        if let Some(why) = why {
            // A captor with a grudge does not simply let them go. Brought
            // back, the captor is in custody and does nothing to them.
            let grudge = held.grudge.filter(|_| {
                why == "let_go" && has_grudge(&c.world, held.grudge_at, held.jailer, held.by, guard)
            });
            match grudge {
                Some(harm) => {
                    let (harm, act) = match harm {
                        GrudgeHarm::Kill => (AssaultHarm::Kill, "hostage_killed"),
                        GrudgeHarm::Injure => (injure, "hostage_harmed"),
                    };
                    match attack(c, harm, "grudge") {
                        Ok(_) => acts.push(row(act, "grudge")),
                        Err(error) if is_fatal_scheduled(&error) => {
                            return Err(RuntimeError::World(error));
                        }
                        Err(_) => acts.push(row("hostage_freed", why)),
                    }
                }
                None => acts.push(row("hostage_freed", why)),
            }
            hostage_free(c, tick, guard, &held, since, acts)?;
            c.captives.remove(&guard);
            continue;
        }
        // A ransom: asked by the captor's organization of the jailer, paid
        // between accounts of the two at one site.
        let asking = held.rule.ransom.zip(
            c.world
                .people()
                .get(&held.by)
                .and_then(|person| person.relations.membership),
        );
        if let Some((ransom, organization)) = asking {
            if !held.asked {
                held.asked = true;
                let mut asked = row("ransom_asked", "ransom");
                asked["organization"] = json!(organization);
                asked["amount"] = json!(ransom.amount);
                acts.push(asked);
            }
            let accounts = &c.world.economy().accounts;
            let of = |owner: OrganizationId| {
                accounts
                    .values()
                    .filter(move |account| account.owner == AccountOwner::Organization(owner))
            };
            let pair = of(held.jailer)
                .filter(|from| {
                    from.balances
                        .get(&ransom.resource)
                        .is_some_and(|balance| balance.available >= ransom.amount)
                })
                .find_map(|from| {
                    of(organization)
                        .find(|to| to.location == from.location)
                        .map(|to| (from.id, to.id))
                });
            if let Some((from, to)) = pair
                && !held.harmed
            {
                match c
                    .world
                    .transfer_resource(from, to, ransom.resource, ransom.amount)
                {
                    Ok(_) => {
                        let mut paid = row("hostage_freed", "ransomed");
                        paid["amount"] = json!(ransom.amount);
                        acts.push(paid);
                        hostage_free(c, tick, guard, &held, since, acts)?;
                        c.captives.remove(&guard);
                        continue;
                    }
                    Err(error) if is_fatal_scheduled(&error) => {
                        return Err(RuntimeError::World(error));
                    }
                    Err(_) => *blocked += 1,
                }
            }
            if !held.harmed && since >= ransom.within_ticks {
                match attack(c, injure, "unpaid") {
                    Ok(_) => {
                        held.harmed = true;
                        acts.push(row("hostage_harmed", "unpaid"));
                    }
                    Err(error) if is_fatal_scheduled(&error) => {
                        return Err(RuntimeError::World(error));
                    }
                    Err(_) => *blocked += 1,
                }
            }
        }
        c.captives.insert(guard, held);
    }

    // Somebody expelled for belonging to another organization is tried.
    let expelled: Vec<(PersonId, Expulsion)> = c
        .expelled
        .iter()
        .filter(|(_, expulsion)| {
            expulsion.court == profile.issuer && expulsion.jurisdiction == profile.jurisdiction
        })
        .map(|(person, expulsion)| (*person, expulsion.clone()))
        .collect();
    for (person, expulsion) in expelled {
        if acts.len() >= MAX_REGIME_LOANS {
            break;
        }
        let case_id = format!("treason:{}:{}", person.0, expulsion.tick.get());
        let stage = c.world.justice().cases.get(&case_id).map(|case| case.stage);
        if matches!(stage, Some(CaseStage::Finalized | CaseStage::Lapsed))
            || !living(&c.world, person)
        {
            c.expelled.remove(&person);
            continue;
        }
        let who = (ObligationId(0), person, tick);
        let executor = appoint(c, profile, OrderKind::Custody, who, refused);
        let charge = Charge {
            evidence: format!(
                "{}:{}:{}",
                expulsion.cause.as_deref().unwrap_or("expelled"),
                expulsion.from.0,
                person.0
            ),
            case_id,
            person,
            court: profile.issuer,
            executor,
            jurisdiction: &profile.jurisdiction,
            term: expulsion.term,
            allegation: TREASON,
            origin: "organization_record",
            entry: json!({"debtor": person}),
            known: can_tell(&c.world, AccountOwner::Organization(profile.issuer)),
            conduct: profile.conduct,
        };
        pursue(c, tick, &charge, &|_| Ok(true), acts, blocked)?;
    }

    // Parole: it ends when the term would have, and a new case against
    // them or a new offence of theirs on record brings them back for the
    // rest of it.
    let paroles: Vec<(String, ParoleRecord)> = c
        .paroles
        .iter()
        .filter(|(_, parole)| {
            parole.court == profile.issuer && parole.jurisdiction == profile.jurisdiction
        })
        .map(|(origin, parole)| (origin.clone(), parole.clone()))
        .collect();
    for (origin, mut parole) in paroles {
        if acts.len() >= MAX_REGIME_LOANS {
            break;
        }
        let person = parole.person;
        let case_id = format!("parole:{origin}");
        let stage = c.world.justice().cases.get(&case_id).map(|case| case.stage);
        if matches!(stage, Some(CaseStage::Finalized | CaseStage::Lapsed)) {
            c.paroles.remove(&origin);
            continue;
        }
        let rest = match parole.rest {
            Some(rest) => rest,
            None => {
                if tick >= parole.until || !living(&c.world, person) {
                    c.paroles.remove(&origin);
                    acts.push(json!({
                        "act": "parole_ended", "tick": tick, "debtor": person, "case": origin,
                    }));
                    continue;
                }
                let since = parole.granted;
                let why = if c.world.justice().cases.values().any(|case| {
                    case.subject == person
                        && case.opened > since
                        && case.id != origin
                        && !case.id.starts_with("parole:")
                }) {
                    "new_case"
                } else if c
                    .world
                    .robberies()
                    .iter()
                    .any(|robbery| robbery.input.robber == person && robbery.tick > since)
                {
                    "robbery"
                } else if c
                    .world
                    .assaults()
                    .iter()
                    .any(|receipt| receipt.input.attacker == person && receipt.tick > since)
                {
                    "assault"
                } else {
                    continue;
                };
                let rest = parole.until.get().saturating_sub(tick.get()).max(1);
                parole.rest = Some(rest);
                c.paroles.insert(origin.clone(), parole);
                acts.push(json!({
                    "act": "parole_revoked", "why": why, "tick": tick, "debtor": person,
                    "case": origin, "rest": rest,
                }));
                rest
            }
        };
        let debt = origin
            .rsplit(':')
            .find_map(|part| part.parse::<u64>().ok())
            .unwrap_or(0);
        let who = (ObligationId(debt), person, tick);
        let executor = appoint(c, profile, OrderKind::Custody, who, refused);
        let charge = Charge {
            evidence: format!("parole:{origin}"),
            case_id,
            person,
            court: profile.issuer,
            executor,
            jurisdiction: &profile.jurisdiction,
            term: rest,
            allegation: PAROLE,
            origin: "parole_record",
            entry: json!({"debtor": person}),
            known: can_tell(&c.world, AccountOwner::Organization(profile.issuer)),
            conduct: profile.conduct,
        };
        pursue(c, tick, &charge, &|_| Ok(true), acts, blocked)?;
    }

    // Attacks on guards, where the table tries them: trials under way,
    // then each attack whose attacker is held again.
    let Some(term) = profile
        .conduct
        .and_then(|conduct| conduct.reckoning)
        .and_then(|rule| rule.violence)
        .and_then(|rule| rule.tried)
    else {
        return Ok(());
    };
    let for_life = profile
        .steps
        .iter()
        .any(|step| matches!(step.kind, RecoveryKind::LifeCustody));
    let attacks: Vec<_> = c
        .world
        .assaults()
        .iter()
        .filter_map(|receipt| {
            let case = attack_case(&receipt.input.input_id)?;
            ours(c, case).then(|| {
                (
                    receipt.sequence,
                    receipt.input.attacker,
                    receipt.input.victim,
                    receipt.input.harm,
                    case.to_owned(),
                )
            })
        })
        .collect();
    for (sequence, attacker, guard, harm, origin) in attacks {
        if acts.len() >= MAX_REGIME_LOANS {
            break;
        }
        let case_id = format!("assault:{sequence}");
        let stage = c.world.justice().cases.get(&case_id).map(|case| case.stage);
        match stage {
            Some(CaseStage::Finalized | CaseStage::Lapsed) => continue,
            None if !detained(c, attacker) => continue,
            _ => {}
        }
        let debt = origin
            .rsplit(':')
            .find_map(|part| part.parse::<u64>().ok())
            .unwrap_or(0);
        let who = (ObligationId(debt), attacker, tick);
        let executor = appoint(c, profile, OrderKind::Custody, who, refused);
        let term = match harm {
            AssaultHarm::Injure { .. } => term,
            AssaultHarm::Kill | AssaultHarm::Seize if for_life => u64::MAX,
            AssaultHarm::Kill | AssaultHarm::Seize => term,
        };
        let charge = Charge {
            evidence: format!("assault:{sequence}"),
            case_id,
            person: attacker,
            court: profile.issuer,
            executor,
            jurisdiction: &profile.jurisdiction,
            term,
            allegation: ASSAULT,
            origin: "assault_record",
            entry: json!({"debtor": attacker, "guard": guard, "attack": sequence}),
            known: can_tell(&c.world, AccountOwner::Person(guard))
                || can_tell(&c.world, AccountOwner::Organization(profile.executor)),
            conduct: profile.conduct,
        };
        pursue(c, tick, &charge, &|_| Ok(true), acts, blocked)?;
    }
    Ok(())
}

/// The protection money told of as number `sequence`.
fn squeeze(c: &Canonical, sequence: u64) -> Option<&crate::prison::Squeeze> {
    let index = usize::try_from(sequence.checked_sub(1)?).ok()?;
    c.squeezes.get(index)
}

/// Who the act on record `prefix:sequence` was done to.
fn victim_of(c: &Canonical, prefix: &str, sequence: u64) -> Option<AccountOwner> {
    let world = &c.world;
    if prefix == "offence" {
        world
            .offences()
            .iter()
            .find(|offence| offence.sequence == sequence)
            .map(|offence| offence.victim)
    } else if prefix == "extortion" {
        squeeze(c, sequence).map(|squeeze| AccountOwner::Person(squeeze.payer))
    } else if prefix == "assault" {
        // Whoever was killed is spoken for by their organization.
        let victim = world
            .assaults()
            .iter()
            .find(|receipt| receipt.sequence == sequence)?
            .input
            .victim;
        let main = world.people().get(&victim)?.relations.membership;
        match main {
            Some(main) if !living(world, victim) => Some(AccountOwner::Organization(main)),
            _ => Some(AccountOwner::Person(victim)),
        }
    } else {
        world
            .robberies()
            .iter()
            .find(|robbery| robbery.sequence == sequence)
            .map(|robbery| robbery.victim)
    }
}

const TAKING_BY_FORCE: &str = "taking_by_force";
const ROBBERY: &str = "robbery";
const BEATING: &str = "assault";
const EXTORTION: &str = "extortion";

/// Whether an attack on record was done over loyalty, outside any custody.
fn over_loyalty(input_id: &str) -> bool {
    ["regime:allegiance:", "regime:silence:"]
        .iter()
        .any(|prefix| input_id.starts_with(prefix))
}

/// The court's turn on takings by force: cases under way go on, and each
/// offence without a case gets one against the person who did it. A person
/// answers one case at a time, in offence order; the offence record is the
/// evidence and the finding is guilty.
fn run_offences(c: &mut Canonical, tick: Tick, rule: &OffenceRule) -> Result<(), RuntimeError> {
    // Every act on record without legal authority, with who did it: takings,
    // injuries and bonds first, then robberies.
    let acts_on_record: Vec<(&str, &str, u64, PersonId)> = c
        .world
        .offences()
        .iter()
        .map(|offence| ("offence", TAKING_BY_FORCE, offence.sequence, offence.hand))
        .chain(
            c.world
                .robberies()
                .iter()
                .map(|robbery| ("robbery", ROBBERY, robbery.sequence, robbery.input.robber)),
        )
        .chain(
            c.world
                .assaults()
                .iter()
                .filter(|receipt| rule.assaults && over_loyalty(&receipt.input.input_id))
                .map(|receipt| ("assault", BEATING, receipt.sequence, receipt.input.attacker)),
        )
        .chain(
            (1..)
                .zip(&c.squeezes)
                .map(|(sequence, squeeze)| ("extortion", EXTORTION, sequence, squeeze.by)),
        )
        .collect();
    let mut busy = BTreeSet::new();
    let mut work = Vec::new();
    let mut waiting = Vec::new();
    for (prefix, allegation, sequence, hand) in acts_on_record {
        match c.world.justice().cases.get(&format!("{prefix}:{sequence}")) {
            Some(case) if matches!(case.stage, CaseStage::Finalized | CaseStage::Lapsed) => {}
            Some(case) => {
                busy.insert(case.subject);
                work.push((prefix, allegation, sequence, case.subject));
            }
            None => waiting.push((prefix, allegation, sequence, hand)),
        }
    }
    // A taking whose hostage is still held is tried before anything else
    // that waits.
    let urgent = |prefix: &str, sequence: u64| {
        prefix == "offence"
            && c.world
                .offences()
                .iter()
                .find(|offence| offence.sequence == sequence)
                .is_some_and(|offence| {
                    let AccountOwner::Person(hostage) = offence.victim else {
                        return false;
                    };
                    offence.held
                        && c.world.hostage_of(hostage).is_some_and(|held| {
                            held.obligation == offence.obligation && held.since == offence.tick
                        })
                })
    };
    waiting.sort_by_key(|(prefix, _, sequence, _)| !urgent(prefix, *sequence));
    // What the police keeps from the court takes nobody's turn before it.
    let mut acts = Vec::new();
    let mut kept_back = BTreeSet::new();
    for (prefix, allegation, sequence, hand) in &waiting {
        let entry = json!({"offence": sequence, "offender": hand, "kind": prefix});
        let case = format!("{prefix}:{sequence}");
        let of = (case.as_str(), *hand, rule.court, rule.executor);
        if allegiance::police::relieves(c, tick, of, allegation, &entry, &mut acts) {
            kept_back.insert((*prefix, *sequence));
        }
    }
    for (prefix, allegation, sequence, hand) in waiting {
        let alive = c
            .world
            .people()
            .get(&hand)
            .is_some_and(|person| person.life == LifeState::Alive);
        if alive && !kept_back.contains(&(prefix, sequence)) && busy.insert(hand) {
            work.push((prefix, allegation, sequence, hand));
        }
    }
    let mut blocked = 0u64;
    for (prefix, allegation, sequence, person) in work.into_iter().take(MAX_REGIME_LOANS) {
        let victim = victim_of(c, prefix, sequence);
        let charge = Charge {
            case_id: format!("{prefix}:{sequence}"),
            person,
            court: rule.court,
            executor: Some(rule.executor),
            jurisdiction: &rule.jurisdiction,
            term: rule.term_ticks,
            allegation,
            evidence: format!("{prefix}:{sequence}"),
            origin: "offence_record",
            entry: json!({"offence": sequence, "offender": person, "kind": prefix}),
            known: victim.is_some_and(|victim| can_tell(&c.world, victim)),
            conduct: rule.conduct,
        };
        pursue(c, tick, &charge, &|_| Ok(true), &mut acts, &mut blocked)?;
    }
    // Escapes from the custody of these cases, where the rule tries them:
    // trials under way, then each escape somebody was brought back from.
    if let Some(term) = rule
        .conduct
        .and_then(|conduct| conduct.escape)
        .and_then(|escape| escape.tried)
    {
        // The act on record a sentence of this court was for.
        let act_of = |case_id: &str| -> Option<(&'static str, u64)> {
            let (prefix, sequence) = sentence_of(case_id).split_once(':')?;
            let prefix = ["offence", "robbery", "assault", "extortion"]
                .into_iter()
                .find(|known| *known == prefix)?;
            Some((prefix, sequence.parse().ok()?))
        };
        let mut trials = BTreeMap::<String, PersonId>::new();
        for case in c.world.justice().cases.values() {
            if case.allegation == ESCAPE
                && case.jurisdiction == rule.jurisdiction
                && !matches!(case.stage, CaseStage::Finalized | CaseStage::Lapsed)
                && case.id.starts_with("escape:")
                && act_of(&case.id).is_some()
            {
                trials.insert(case.id.clone(), case.subject);
            }
        }
        for (case_id, record) in &c.custody {
            let trial = format!("escape:{case_id}:{}", record.escapes);
            if record.escapes > 0
                && record.escaped_at.is_none()
                && !record.returning
                && !c.world.justice().cases.contains_key(&trial)
                && act_of(case_id).is_some()
                && let Some(case) = c.world.justice().cases.get(case_id)
            {
                trials.insert(trial, case.subject);
            }
        }
        for (case_id, person) in trials {
            if acts.len() >= MAX_REGIME_LOANS {
                break;
            }
            let Some((prefix, sequence)) = act_of(&case_id) else {
                continue;
            };
            let victim = victim_of(c, prefix, sequence);
            let charge = Charge {
                evidence: format!("custody:{case_id}"),
                case_id,
                person,
                court: rule.court,
                executor: Some(rule.executor),
                jurisdiction: &rule.jurisdiction,
                term,
                allegation: ESCAPE,
                origin: "custody_record",
                entry: json!({"offence": sequence, "offender": person, "kind": prefix}),
                known: victim.is_some_and(|victim| can_tell(&c.world, victim)),
                conduct: rule.conduct,
            };
            pursue(c, tick, &charge, &|_| Ok(true), &mut acts, &mut blocked)?;
        }
    }
    let mut restored = Vec::new();
    if let Some(restitution) = rule.restitution {
        restore_robberies(c, tick, rule, restitution, &mut restored, &mut blocked)?;
    }
    let mut freed = Vec::new();
    free_hostages(c, tick, rule, &mut freed, &mut blocked)?;
    if acts.is_empty() && restored.is_empty() && freed.is_empty() && blocked == 0 {
        return Ok(());
    }
    let mut inputs = json!({
        "court": rule.court,
        "executor": rule.executor,
        "prosecuted": acts,
        "restored": restored,
        "blocked": blocked,
    });
    // Named only on the turns somebody was freed.
    if !freed.is_empty() {
        inputs["freed"] = json!(freed);
    }
    emit(
        c,
        EventSpec {
            kind: "regime_offences",
            actor: None,
            causes: vec![],
            rule: REGIME_RULE,
            inputs,
            effects: vec![],
            reason: ReasonCode::Applied,
            message: "Takings by force are prosecuted".into(),
        },
    )?;
    Ok(())
}

/// For every hostage whose taking the court has found guilty and who is
/// still held: the court's protection order naming the hostage, and the
/// executor freeing them under it.
fn free_hostages(
    c: &mut Canonical,
    tick: Tick,
    rule: &OffenceRule,
    freed: &mut Vec<Value>,
    blocked: &mut u64,
) -> Result<(), RuntimeError> {
    let due: Vec<(u64, PersonId, ObligationId)> = c
        .world
        .offences()
        .iter()
        .filter_map(|offence| {
            let AccountOwner::Person(hostage) = offence.victim else {
                return None;
            };
            let guilty = c
                .world
                .justice()
                .cases
                .get(&format!("offence:{}", offence.sequence))
                .is_some_and(|case| case.outcome == Some(Finding::Guilty));
            // Still held under this very taking.
            let held = c.world.hostage_of(hostage).is_some_and(|held| {
                held.obligation == offence.obligation && held.since == offence.tick
            });
            (offence.held && guilty && held).then_some((
                offence.sequence,
                hostage,
                offence.obligation,
            ))
        })
        .take(MAX_REGIME_LOANS)
        .collect();
    for (sequence, hostage, obligation) in due {
        let Some(order) = standing_order_for(
            c,
            rule.court,
            &rule.jurisdiction,
            hostage,
            OrderAction::Protection,
        )?
        else {
            *blocked += 1;
            continue;
        };
        match c.world.apply_obligation(ObligationInput {
            input_id: format!("regime:offences:{}:free:{sequence}", tick.get()),
            observed_at: tick,
            source: SOURCE.into(),
            proof: REGIME_RULE.into(),
            command: ObligationCommand::Free {
                executor: rule.executor,
                order,
                obligation,
                victim: hostage,
            },
        }) {
            Ok(_) => freed.push(json!({
                "offence": sequence,
                "hostage": hostage,
                "obligation": obligation.0,
                "order": order,
                "tick": tick,
            })),
            Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
            Err(_) => *blocked += 1,
        }
    }
    Ok(())
}

/// One accusation the court pursues to its end.
/// For every robbery found guilty and not yet made good: the court's standing
/// seizure order against the robber, and the executor returning what the
/// robber's accounts hold above the protected balance.
fn restore_robberies(
    c: &mut Canonical,
    tick: Tick,
    rule: &OffenceRule,
    restitution: Restitution,
    restored: &mut Vec<Value>,
    blocked: &mut u64,
) -> Result<(), RuntimeError> {
    let due: Vec<(u64, PersonId, ResourceId)> = c
        .world
        .robberies()
        .iter()
        .filter(|robbery| {
            c.world
                .justice()
                .cases
                .get(&format!("robbery:{}", robbery.sequence))
                .is_some_and(|case| case.outcome == Some(Finding::Guilty))
                && c.world
                    .robbery_outstanding(robbery.sequence)
                    .is_some_and(|left| left > Quantity::ZERO)
        })
        .map(|robbery| {
            (
                robbery.sequence,
                robbery.input.robber,
                robbery.input.resource,
            )
        })
        .take(MAX_REGIME_LOANS)
        .collect();
    for (sequence, robber, resource) in due {
        let Some(order) = standing_order_of(c, rule.court, &rule.jurisdiction, robber)? else {
            *blocked += 1;
            continue;
        };
        let wallets: Vec<AccountId> = c
            .world
            .economy()
            .accounts
            .values()
            .filter(|account| {
                account.owner == AccountOwner::Person(robber)
                    && account
                        .balances
                        .get(&resource)
                        .is_some_and(|balance| balance.available > restitution.protected)
            })
            .map(|account| account.id)
            .collect();
        for wallet in wallets {
            let Some(left) = c
                .world
                .robbery_outstanding(sequence)
                .filter(|left| *left > Quantity::ZERO)
            else {
                break;
            };
            let id = format!("regime:restitution:{sequence}:{}:{}", tick.get(), wallet.0);
            match c.world.restore_robbery(fde_core::world::RestitutionInput {
                input_id: id.clone(),
                observed_at: tick,
                source: "regime".into(),
                proof: id,
                robbery: sequence,
                executor: rule.executor,
                order,
                from: wallet,
                amount: left,
                protected: restitution.protected,
            }) {
                Ok(receipt) => restored.push(json!({
                    "robbery": sequence,
                    "robber": robber,
                    "from": wallet,
                    "returned": receipt.returned,
                    "order": order,
                })),
                Err(error) if is_fatal_scheduled(&error) => {
                    return Err(RuntimeError::World(error));
                }
                Err(_) => *blocked += 1,
            }
        }
    }
    Ok(())
}

struct Charge<'a> {
    case_id: String,
    person: PersonId,
    court: OrganizationId,
    /// Who takes the guilty into custody. With nobody willing the case is
    /// tried all the same and the sentence waits for somebody who is.
    executor: Option<OrganizationId>,
    jurisdiction: &'a str,
    /// Custody after a guilty finding, in ticks, from the tick the order
    /// for it is issued.
    term: u64,
    allegation: &'a str,
    evidence: String,
    origin: &'a str,
    /// What every recorded act of this case carries.
    entry: Value,
    /// Whether the process exists outside the court: in the creditor's
    /// books, or in a living person on the wronged side.
    known: bool,
    /// How the convict behaves in custody, where the table says.
    conduct: Option<Conduct>,
}

/// Whether a sentence of `court` passed at `since` and not yet carried out
/// is gone: the court's records were lost after it, nobody outside the
/// court knows of the process, and no living member of the court was there.
fn sentence_forgotten(c: &Canonical, court: OrganizationId, since: Tick, known: bool) -> bool {
    !known
        && c.court_records_lost
            .get(&court)
            .is_some_and(|lost| since <= *lost)
        && c.world
            .institutions()
            .organizations
            .get(&court)
            .is_none_or(|court| {
                !court.members.iter().any(|row| {
                    row.left.is_none() && row.joined <= since && living(&c.world, row.person)
                })
            })
}

/// Whether the wronged `owner` is still there to tell of it: a living
/// person, or an organization with a living member.
fn can_tell(world: &World, owner: AccountOwner) -> bool {
    match owner {
        AccountOwner::Person(person) => living(world, person),
        AccountOwner::Organization(id) => {
            world
                .institutions()
                .organizations
                .get(&id)
                .is_some_and(|organization| {
                    organization
                        .members
                        .iter()
                        .any(|row| row.left.is_none() && living(world, row.person))
                })
        }
    }
}

/// Advance one case as far as it goes this turn, unless a controlled police
/// keeps it from the court; where that police takes nobody of its
/// controller's, the case goes on with nobody to carry its orders out.
fn pursue(
    c: &mut Canonical,
    tick: Tick,
    charge: &Charge,
    guilty: &dyn Fn(&Canonical) -> Result<bool, RuntimeError>,
    acts: &mut Vec<Value>,
    blocked: &mut u64,
) -> Result<(), RuntimeError> {
    let at_large = c
        .world
        .people()
        .get(&charge.person)
        .is_some_and(|person| !matches!(person.legal_status, LegalStatus::Detained { .. }));
    let Some(police) = charge.executor.filter(|_| at_large) else {
        return pursue_openly(c, tick, charge, guilty, acts, blocked);
    };
    let of = (charge.case_id.as_str(), charge.person, charge.court, police);
    if allegiance::police::relieves(c, tick, of, charge.allegation, &charge.entry, acts) {
        return Ok(());
    }
    if !allegiance::police::hides(c, of) {
        return pursue_openly(c, tick, charge, guilty, acts, blocked);
    }
    let unserved = Charge {
        executor: None,
        case_id: charge.case_id.clone(),
        evidence: charge.evidence.clone(),
        entry: charge.entry.clone(),
        ..*charge
    };
    pursue_openly(c, tick, &unserved, guilty, acts, blocked)?;
    allegiance::police::hid(c, tick, of, &charge.entry, acts);
    Ok(())
}

/// Advance one case as far as it goes this turn: opened, investigated on its
/// evidence, heard, found guilty or innocent as `guilty` says at the hearing,
/// custody for the term, release and closure.
fn pursue_openly(
    c: &mut Canonical,
    tick: Tick,
    charge: &Charge,
    guilty: &dyn Fn(&Canonical) -> Result<bool, RuntimeError>,
    acts: &mut Vec<Value>,
    blocked: &mut u64,
) -> Result<(), RuntimeError> {
    let Charge {
        case_id,
        person,
        court,
        executor,
        jurisdiction,
        term,
        allegation,
        evidence,
        origin,
        entry,
        known,
        conduct,
    } = charge;
    let (person, court, term) = (*person, *court, *term);
    // What the court's controller did to this case, if anything.
    let bent = allegiance::bend(
        c,
        tick,
        (case_id, person, court),
        (allegation, term),
        entry,
        acts,
    );
    let term = bent.as_ref().and_then(|bent| bent.term).unwrap_or(term);
    let (held_back, destroyed) = bent
        .as_ref()
        .map_or((0, false), |bent| (bent.held.unwrap_or(0), bent.destroyed));
    // What was done to guards in a breakout, told after the other acts.
    let mut harmed = Vec::<Value>::new();
    // The officer who does the next act noted, where one does.
    let acting = std::cell::Cell::new(None::<PersonId>);
    // Whoever investigates, where the table names who does, and until when.
    let named = c
        .config
        .regime
        .as_ref()
        .and_then(|regime| regime.investigators_of(court))
        .cloned();
    let at_work = std::cell::Cell::new(None::<(PersonId, Option<Tick>)>);
    let mut note = |act: &str| {
        let mut entry = entry.clone();
        entry["case"] = json!(case_id);
        entry["act"] = json!(act);
        entry["tick"] = json!(tick);
        if let Some(officer) = acting.take() {
            entry["officer"] = json!(officer);
        }
        if let Some((by, until)) = at_work.take() {
            entry["by"] = json!(by);
            if let Some(until) = until {
                entry["until"] = json!(until);
            }
        }
        acts.push(entry);
    };
    let transition = |to: CaseStage| JusticeCommand::Transition {
        case_id: case_id.clone(),
        to,
        authority: court,
    };
    // Each pass applies one act; a refusal stops this case for the turn.
    for _ in 0..12 {
        let case = c.world.justice().cases.get(case_id).cloned();
        let stage = case.as_ref().map(|case| case.stage);
        let since = case.as_ref().map_or(tick, |case| case.stage_since);
        let convict = c.world.people().get(&person);
        let held_since = convict.and_then(|person| match person.legal_status {
            LegalStatus::Detained { since } => Some(since),
            _ => None,
        });
        let detained = held_since.is_some();
        // What this custody has been through, and what the convict's own
        // character makes of it where the table says.
        let mut record = c.custody.get(case_id).cloned().unwrap_or_default();
        let within = |who: &LeaderGate| convict.is_some_and(|person| who.holds(who.value(person)));
        // Somebody outside the bounds still tries where the table has them
        // reckon: by how many are held for each guard, what being caught
        // adds, and their own aversion to risk.
        let inside = conduct
            .and_then(|conduct| conduct.inside)
            .unwrap_or_default();
        let membership = convict.and_then(|person| person.relations.membership);
        let gets_tool = inside.contraband.is_some_and(|rule| within(&rule.who));
        let joins_gang = inside
            .gangs
            .and_then(|rule| rule.joins)
            .is_some_and(|rule| within(&rule.who));
        let forms_gang = inside
            .gangs
            .and_then(|rule| rule.forms)
            .is_some_and(|rule| within(&rule.who));
        // What a guard who was a hostage of theirs does to them.
        let harder = conduct
            .and_then(|conduct| conduct.reckoning)
            .and_then(|rule| rule.violence)
            .and_then(|rule| rule.hostage)
            .and_then(|rule| rule.own)
            .and_then(|own| own.harder);
        // A guard who serves their organization from inside.
        let friend =
            inside
                .insiders
                .zip(*executor)
                .zip(membership)
                .and_then(|((rule, jailer), own)| {
                    allegiance::insider(c, jailer, own).map(|guard| (rule, guard))
                });
        let refuses_work = inside
            .work
            .and_then(|rule| rule.refuses)
            .is_some_and(|who| within(&who));
        let reckoning = conduct
            .and_then(|conduct| conduct.reckoning)
            .zip(*executor)
            .map(|(rule, jailer)| (rule, crowd(c, jailer, inside.security, tick)));
        // A tool, fellow members held with them and a guard of theirs
        // make it likelier.
        let weapon_bonus = inside
            .contraband
            .and_then(|rule| rule.goods)
            .and_then(|goods| goods.weapon)
            .filter(|_| record.weapon)
            .map_or(0, |weapon| u64::from(weapon.escape_bonus));
        let bonus = weapon_bonus
            .saturating_add(u64::from(friend.map_or(0, |(rule, _)| rule.chance_bonus)))
            .saturating_add(
                u64::from(
                    inside
                        .contraband
                        .filter(|_| record.tool)
                        .map_or(0, |rule| rule.chance_bonus),
                )
                .saturating_add(
                    inside.gangs.zip(*executor).zip(membership).map_or(
                        0,
                        |((rule, jailer), own)| {
                            let fellows = crowd_held(&c.world, jailer)
                                .into_iter()
                                .filter(|other| {
                                    *other != person
                                        && !in_solitary(c, *other, tick)
                                        && meets(c, inside.places, tick, record.block, *other)
                                        && c.world.people().get(other).is_some_and(|other| {
                                            other.relations.membership == Some(own)
                                        })
                                })
                                .count() as u64;
                            fellows
                                .saturating_mul(u64::from(rule.chance_per_member))
                                .min(u64::from(rule.max_bonus))
                        },
                    ),
                ),
            );
        let grudges = conduct.and_then(|conduct| conduct.grudges);
        // Whether they take a guard along in a breakout.
        let takes = reckoning
            .and_then(|(rule, _)| rule.violence)
            .and_then(|violence| violence.hostage)
            .filter(|rule| within(&rule.who) && !c.captives.values().any(|held| held.by == person));
        let dares = |punishment: u64| {
            reckoning
                .zip(convict)
                .is_some_and(|((rule, (held, guards)), person)| {
                    rule.dares(
                        person.traits.risk_aversion,
                        punishment,
                        (held, guards),
                        bonus,
                    )
                })
        };
        let breakout =
            reckoning.is_some_and(|(rule, (held, guards))| rule.breaks_out(held, guards));
        let resists = conduct
            .and_then(|conduct| conduct.resistance)
            .filter(|rule| within(&rule.who) || dares(rule.added_ticks));
        let misbehaves = conduct
            .and_then(|conduct| conduct.misconduct)
            .filter(|rule| within(&rule.who));
        let escapes = conduct.and_then(|conduct| conduct.escape).filter(|rule| {
            breakout || within(&rule.who) || dares(rule.tried.unwrap_or(rule.added_ticks))
        });
        // The custody order of this conviction is the one this case issued
        // (the latest, where they were brought back from an escape). A
        // case never takes up an order by its looks: another case of the
        // same person may have issued one for the same court and term.
        let orders = &c.world.justice().orders;
        let due = Tick::new(since.get().saturating_add(term));
        let custody = record.order.and_then(|id| {
            orders.iter().find(|order| {
                order.id == id && order.action == OrderAction::Custody && order.target == person
            })
        });
        let custody_order = custody.map(|order| order.id);
        // Held, but not under the order of this case: for something else.
        let held_elsewhere = detained && !custody.is_some_and(|order| order.executed);
        let issued = custody.map_or(tick, |order| order.issued);
        let expiry = custody.and_then(|order| order.expiry).unwrap_or(due);
        // Each incident inside made it longer; a clean custody of somebody
        // of good conduct is shorter by the declared share of the term.
        let longer = misbehaves
            .map_or(0, |rule| {
                rule.added_ticks.saturating_mul(u64::from(record.incidents))
            })
            .saturating_add(reckoning.map_or(0, |(rule, _)| {
                rule.failed_ticks.saturating_mul(u64::from(record.failed))
            }))
            // Time away from being taken is not time served.
            .saturating_add(record.away)
            .saturating_add(inside.contraband.map_or(0, |rule| {
                rule.added_ticks.saturating_mul(u64::from(record.finds))
            }))
            .saturating_add(inside.gangs.map_or(0, |rule| {
                rule.added_ticks.saturating_mul(u64::from(record.fights))
            }))
            .saturating_add(
                inside
                    .contraband
                    .and_then(|rule| rule.goods)
                    .and_then(|goods| goods.weapon)
                    .map_or(0, |weapon| {
                        weapon
                            .added_ticks
                            .saturating_mul(u64::from(record.weapon_finds))
                    }),
            )
            .saturating_add(
                harder
                    .filter(|_| record.harder)
                    .map_or(0, |rule| rule.added_ticks),
            );
        let off = conduct
            .and_then(|conduct| conduct.good)
            .filter(|rule| {
                within(&rule.who)
                    && term != u64::MAX
                    && record.incidents == 0
                    && record.escapes == 0
                    && record.solitary == 0
                    && record.finds == 0
                    && record.fights == 0
                    && !record.refused_work
            })
            .map_or(0, |rule| {
                u64::try_from(u128::from(term) * u128::from(rule.off_ppm) / 1_000_000)
                    .unwrap_or(u64::MAX)
            });
        let release_at = Tick::new(
            expiry
                .get()
                .saturating_add(longer)
                .saturating_sub(off)
                .max(since.get()),
        );
        // Whoever holds them, and whether anybody at all still knows why.
        let jailer = custody.and_then(|order| order.executor);
        let opened = case.as_ref().map_or(tick, |case| case.opened);
        let trial_forgotten = sentence_forgotten(c, court, opened, *known);
        let walks = detained
            && custody_order.is_some()
            && sentence_forgotten(c, court, since, *known)
            && jailer.is_none_or(|jailer| !can_tell(&c.world, AccountOwner::Organization(jailer)));
        let mut keep = None;
        let mut last = false;
        // Taken by this executor on this pass, and hurt for resisting.
        let mut taken = None::<(OrganizationId, Option<Hurt>)>;
        // The hold is from the report on, and once.
        let held_yet = held_back > 0
            && case
                .as_ref()
                .and_then(|case| {
                    case.filings
                        .iter()
                        .find(|filing| filing.stage == CaseStage::Reported)
                })
                .is_some_and(|filing| tick.get().saturating_sub(filing.tick.get()) < held_back);
        if held_back > 0
            && stage == Some(CaseStage::Reported)
            && !held_yet
            && let Some(bent) = c.bent.get_mut(case_id)
        {
            bent.asked = Some(tick);
        }
        let (command, act) = match stage {
            None => {
                let mut case = LegalCase::new(
                    case_id.clone(),
                    person,
                    jurisdiction.to_string(),
                    CaseStage::Observed,
                    tick,
                );
                case.allegation = allegation.to_string();
                (JusticeCommand::EnqueueCase { case }, Some("opened"))
            }
            // A trial nobody is left to know of is closed as lapsed, with
            // no verdict: a court with nobody alive cannot decide it.
            Some(
                CaseStage::Observed
                | CaseStage::Reported
                | CaseStage::Investigating
                | CaseStage::Accused
                | CaseStage::Hearing,
            ) if trial_forgotten => {
                last = true;
                (transition(CaseStage::Lapsed), Some("lapsed"))
            }
            Some(CaseStage::Lapsed) => break,
            Some(CaseStage::Observed) => (transition(CaseStage::Reported), None),
            Some(CaseStage::Archived) => {
                last = true;
                (transition(CaseStage::Finalized), Some("closed"))
            }
            // The evidence is held back by somebody in the court: nobody
            // takes the case up meanwhile, and others go ahead of it.
            Some(CaseStage::Reported) if held_yet => {
                break;
            }
            Some(CaseStage::Reported) if allegiance::gives_way(c, court, case_id, tick) => {
                break;
            }
            // Somebody able takes it up, or takes over from somebody who no
            // longer is; with nobody free it waits.
            Some(CaseStage::Reported | CaseStage::Investigating)
                if named.is_some()
                    && (stage == Some(CaseStage::Reported)
                        || !c.world.investigator_able(case_id)) =>
            {
                let Some(put) = named
                    .as_ref()
                    .and_then(|rule| rule.appoint(&c.world, case_id, person, tick))
                else {
                    break;
                };
                at_work.set(Some((put.person, Some(put.until))));
                (
                    JusticeCommand::AssignInvestigator { input: put },
                    Some("investigating"),
                )
            }
            Some(CaseStage::Reported) => (transition(CaseStage::Investigating), None),
            Some(CaseStage::Investigating)
                if c.world
                    .justice()
                    .investigator_of(case_id)
                    .is_some_and(|row| tick < row.until) =>
            {
                break;
            }
            // Held back in a run saved before it was held at the door.
            Some(CaseStage::Investigating)
                if case.as_ref().is_some_and(|case| case.evidence.is_empty()) && held_yet =>
            {
                break;
            }
            // Evidence that cannot be used carries no case.
            Some(CaseStage::Investigating)
                if destroyed && case.as_ref().is_some_and(|case| !case.evidence.is_empty()) =>
            {
                last = true;
                (transition(CaseStage::Lapsed), Some("lapsed_unproven"))
            }
            Some(CaseStage::Investigating)
                if case.as_ref().is_some_and(|case| case.evidence.is_empty()) =>
            {
                (
                    JusticeCommand::AddEvidence {
                        case_id: case_id.clone(),
                        evidence: Evidence {
                            id: evidence.clone(),
                            allegation: allegation.to_string(),
                            polarity: EvidencePolarity::Inculpatory,
                            origin: origin.to_string(),
                            source: None,
                            reliability: 100,
                            accessible: !destroyed,
                            admissible: true,
                            tick,
                        },
                    },
                    None,
                )
            }
            Some(CaseStage::Investigating) => {
                let by = c
                    .world
                    .justice()
                    .investigator_of(case_id)
                    .map(|row| row.person);
                at_work.set(by.map(|by| (by, None)));
                (transition(CaseStage::Accused), by.map(|_| "investigated"))
            }
            Some(CaseStage::Accused) => {
                last = true;
                (transition(CaseStage::Hearing), Some("hearing"))
            }
            Some(CaseStage::Hearing) => {
                if tick.get().saturating_sub(since.get())
                    < c.world.justice().profile.hearing_duration
                {
                    break;
                }
                let owing = guilty(c)?;
                let (finding, act) = if owing {
                    (Finding::Guilty, "convicted")
                } else {
                    (Finding::Innocent, "acquitted")
                };
                (
                    JusticeCommand::RecordFinding {
                        case_id: case_id.clone(),
                        authority: court,
                        finding,
                    },
                    Some(act),
                )
            }
            // Nobody is held twice at once: this custody follows the other.
            Some(CaseStage::Convicted) if held_elsewhere => break,
            Some(CaseStage::Convicted)
                if record.escaped_at.is_none()
                    && (tick >= release_at || walks)
                    && (custody_order.is_some() || term == 0) =>
            {
                if detained && custody_order.is_some() {
                    if !super::justice::release_for_regime(c, case_id, person, tick)? {
                        *blocked += 1;
                        break;
                    }
                    note(if walks { "walked_free" } else { "released" });
                }
                last = true;
                (transition(CaseStage::Finalized), Some("closed"))
            }
            Some(CaseStage::Convicted) => match custody_order {
                // At large: the executor brings them back once they are
                // long enough away, where the table has anybody go after
                // them. The time away does not count and the escape adds.
                Some(_) if record.escaped_at.is_some() => {
                    let away = record
                        .escaped_at
                        .map_or(0, |at| tick.get().saturating_sub(at.get()));
                    let rule = conduct.and_then(|conduct| conduct.escape);
                    // Whoever holds a guard is harder to go after.
                    let slower = c
                        .captives
                        .values()
                        .find(|held| held.by == person)
                        .map_or(0, |held| held.rule.slows_pursuit);
                    let after = rule
                        .and_then(|rule| rule.recaptured_after)
                        .map(|after| after.saturating_add(slower));
                    if executor.is_none() || after.is_none_or(|after| away < after) {
                        break;
                    }
                    let longer = away.saturating_add(rule.map_or(0, |rule| rule.added_ticks));
                    record.escaped_at = None;
                    record.returning = true;
                    keep = Some(record.clone());
                    (
                        JusticeCommand::IssueOrder {
                            issuer: court,
                            target: person,
                            action: OrderAction::Custody,
                            jurisdiction: jurisdiction.to_string(),
                            expiry: Some(Tick::new(expiry.get().saturating_add(longer))),
                        },
                        None,
                    )
                }
                Some(_) if detained => {
                    let held = held_since.map_or(0, |since| tick.get().saturating_sub(since.get()));
                    // What they hold against the officers fades with time.
                    if let (Some(rule), Some(jailer)) =
                        (grudges.filter(|rule| rule.fades > 0), jailer)
                    {
                        for officer in guards(&c.world, &Captives::new(), jailer) {
                            if c.world.regard(person, officer).hostility > 0 {
                                let _ = c.world.shift_regard(
                                    person,
                                    officer,
                                    0,
                                    -i16::from(rule.fades),
                                );
                            }
                        }
                    }
                    let period = c
                        .config
                        .regime
                        .as_ref()
                        .map_or(1, |regime| regime.period_ticks);
                    let alone = record.solitary_until.is_some_and(|until| tick < until);
                    let class = class_of(c, person);
                    // What they are said to hold they hold: a tool or a
                    // weapon spent, taken or gone is no longer theirs.
                    let goods = inside
                        .contraband
                        .and_then(|rule| rule.goods)
                        .zip(inside.store);
                    let weapon =
                        goods.and_then(|(goods, store)| goods.weapon.map(|weapon| (weapon, store)));
                    if let Some((goods, store)) = goods {
                        let kept = |good: crate::prison::Good| {
                            account_beside(&c.world, AccountOwner::Person(person), store)
                                .is_some_and(|cell| {
                                    holds(&c.world, cell, good.resource) >= good.amount
                                })
                        };
                        if record.tool && goods.tool.is_some_and(|good| !kept(good)) {
                            record.tool = false;
                            record.tool_since = Some(tick);
                        }
                        if record.weapon && goods.weapon.is_some_and(|weapon| !kept(weapon.good)) {
                            record.weapon = false;
                        }
                    }
                    // The jail's own turn: its unrest, and the ways out
                    // others left open.
                    let (riot, riot_began) = match jailer {
                        Some(jailer) => jail_turn(c, jailer, inside.unrest, (tick, period)),
                        None => (false, false),
                    };
                    if riot_began {
                        note("riot");
                    }
                    if let Some((damage, jailer)) =
                        inside.unrest.and_then(|rule| rule.damage).zip(jailer)
                    {
                        let mut row = entry.clone();
                        row["case"] = json!(case_id);
                        row["tick"] = json!(tick);
                        if riot_began {
                            riot_damage(
                                c,
                                (jailer, tick),
                                (damage, inside.store, inside.places),
                                &row,
                                &mut harmed,
                                blocked,
                            )?;
                        }
                        if let Some((repair, store)) = damage.repair.zip(inside.store) {
                            let jail = c.jails.get(&jailer).copied_state();
                            match jail {
                                (wrecked, Some(until)) if wrecked > 0 && tick >= until => {
                                    if let Some(jail) = c.jails.get_mut(&jailer) {
                                        jail.wrecked -= 1;
                                        jail.repair_until = None;
                                    }
                                    row["act"] = json!("repaired");
                                    harmed.push(row);
                                }
                                (wrecked, None) if wrecked > 0 && !riot => {
                                    match c.world.consume_resource(
                                        store,
                                        repair.resource,
                                        repair.amount,
                                    ) {
                                        Ok(_) => {
                                            if let Some(jail) = c.jails.get_mut(&jailer) {
                                                jail.repair_until = Some(Tick::new(
                                                    tick.get().saturating_add(repair.ticks),
                                                ));
                                            }
                                        }
                                        Err(error) if is_fatal_scheduled(&error) => {
                                            return Err(RuntimeError::World(error));
                                        }
                                        // Nothing to mend it with.
                                        Err(_) => {}
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    let mut changed = false;
                    let mut punished = 0u32;
                    let mut lock = false;
                    // Taken in, they are given the emptier block.
                    if record.block.is_none()
                        && let Some((places, jailer)) = inside.places.zip(jailer)
                    {
                        let mut kept = vec![0u32; places.blocks as usize];
                        for other in crowd_held(&c.world, jailer) {
                            if other != person
                                && let Some(block) = block_of(c, other)
                                && let Some(count) = kept.get_mut(block as usize)
                            {
                                *count += 1;
                            }
                        }
                        let block = (0..places.blocks)
                            .min_by_key(|block| (kept[*block as usize], *block))
                            .unwrap_or(0);
                        record.block = Some(block);
                        changed = true;
                        // Who is in which block counts from this tick on.
                        if c.pipeline_version >= ALLEGIANCE_PIPELINE_VERSION {
                            c.custody.entry(case_id.clone()).or_default().block = Some(block);
                        }
                        let mut row = entry.clone();
                        row["case"] = json!(case_id);
                        row["tick"] = json!(tick);
                        row["act"] = json!("housed");
                        row["block"] = json!(block);
                        harmed.push(row);
                    }
                    let hour = inside.places.and_then(|places| places.hour(tick));
                    // The block searched at this tick, where there are blocks.
                    // The blocks take turns by the searches in fact made: one
                    // every so many ticks as both the interval and the
                    // regime's period divide.
                    let searched = |every: u64| {
                        inside
                            .places
                            .zip(record.block)
                            .is_none_or(|(places, block)| {
                                let (mut a, mut b) = (every.max(1), period.max(1));
                                while b != 0 {
                                    (a, b) = (b, a % b);
                                }
                                let step = (every.max(1) / a).saturating_mul(period.max(1));
                                (tick.get() / step) % u64::from(places.blocks) == u64::from(block)
                            })
                    };
                    if !record.harder
                        && let Some((rule, jailer)) = harder.zip(jailer)
                        && let Some(guard) =
                            guards(&c.world, &c.captives, jailer)
                                .into_iter()
                                .find(|guard| {
                                    c.world.regard(*guard, person).hostility >= i16::from(rule.at)
                                })
                    {
                        record.harder = true;
                        changed = true;
                        let mut row = entry.clone();
                        row["case"] = json!(case_id);
                        row["tick"] = json!(tick);
                        row["act"] = json!("treated_harder");
                        row["guard"] = json!(guard);
                        harmed.push(row);
                        if rule.solitary_ticks > 0 {
                            // The guard who treats them harder locks them up.
                            if solitary_room(c, inside.places, Some(jailer), tick) {
                                record.solitary_until =
                                    Some(Tick::new(tick.get().saturating_add(rule.solitary_ticks)));
                                record.solitary += 1;
                                acting.set(Some(guard));
                                note("solitary");
                            } else {
                                note("solitary_full");
                            }
                        }
                    }
                    // Nobody digs in the period they got the tool.
                    let had_tool = record.tool;
                    let locks = |pick: fn(&crate::prison::Solitary) -> bool| {
                        inside.solitary.as_ref().is_some_and(pick)
                    };
                    // A tool, got with time and lost to a search.
                    if let Some(rule) = inside.contraband {
                        let since = record.tool_since.or(held_since).unwrap_or(tick);
                        let due = gets_tool
                            && !alone
                            && tick.get().saturating_sub(since.get()) >= rule.after_ticks;
                        let insider = friend.map(|(_, guard)| guard);
                        match rule.goods.zip(inside.store) {
                            None => {
                                if due && !record.tool {
                                    record.tool = true;
                                    changed = true;
                                    note("contraband");
                                }
                            }
                            // Goods: somebody has to bring them.
                            Some((goods, store)) if due => {
                                let cell =
                                    account_beside(&c.world, AccountOwner::Person(person), store);
                                let wanted = [
                                    (
                                        "weapon",
                                        goods
                                            .weapon
                                            .map(|weapon| weapon.good)
                                            .filter(|_| !record.weapon),
                                    ),
                                    ("tool", goods.tool.filter(|_| !record.tool)),
                                    (
                                        "bribe",
                                        goods.bribe.filter(|good| {
                                            cell.is_some_and(|cell| {
                                                holds(&c.world, cell, good.resource) < good.amount
                                            })
                                        }),
                                    ),
                                ];
                                for (kind, good) in wanted {
                                    let Some(good) = good else { continue };
                                    if let Some(from) = smuggle(c, person, store, good, insider)? {
                                        if kind == "tool" {
                                            record.tool = true;
                                        }
                                        if kind == "weapon" {
                                            record.weapon = true;
                                        }
                                        changed = true;
                                        let mut row = entry.clone();
                                        row["case"] = json!(case_id);
                                        row["tick"] = json!(tick);
                                        row["act"] = json!(if kind == "bribe" {
                                            "bribe_brought"
                                        } else {
                                            "contraband"
                                        });
                                        row["kind"] = json!(kind);
                                        row["from"] = json!(from);
                                        harmed.push(row);
                                    }
                                }
                            }
                            Some(_) => {}
                        }
                        // Something to give the officer who searches.
                        let bribe = rule.goods.and_then(|goods| goods.bribe).zip(inside.store);
                        let mut bought = false;
                        if let Some((good, store)) = bribe
                            && friend.is_none_or(|(rule, _)| !rule.blind)
                            && tick.get().is_multiple_of(rule.search_every)
                            && searched(rule.search_every)
                            && (record.tool || record.dug > 0)
                            && let Some(officer) = jailer.and_then(|jailer| {
                                guards(&c.world, &c.captives, jailer).into_iter().next()
                            })
                            && let Some((cell, pocket)) =
                                account_beside(&c.world, AccountOwner::Person(person), store).zip(
                                    account_beside(&c.world, AccountOwner::Person(officer), store),
                                )
                            && holds(&c.world, cell, good.resource) >= good.amount
                        {
                            match c.world.transfer_resource(
                                cell,
                                pocket,
                                good.resource,
                                good.amount,
                            ) {
                                Ok(_) => {
                                    bought = true;
                                    allegiance::suspect(c, officer);
                                    let mut row = entry.clone();
                                    row["case"] = json!(case_id);
                                    row["tick"] = json!(tick);
                                    row["act"] = json!("bribed");
                                    row["officer"] = json!(officer);
                                    harmed.push(row);
                                }
                                Err(error) if is_fatal_scheduled(&error) => {
                                    return Err(RuntimeError::World(error));
                                }
                                Err(_) => *blocked += 1,
                            }
                        }
                        // What a find takes goes to the jail's account.
                        let taken = |c: &mut Canonical| -> Result<(), RuntimeError> {
                            let Some(((good, store), cell)) = rule
                                .goods
                                .and_then(|goods| goods.tool)
                                .zip(inside.store)
                                .and_then(|(good, store)| {
                                    account_beside(&c.world, AccountOwner::Person(person), store)
                                        .map(|cell| ((good, store), cell))
                                })
                            else {
                                return Ok(());
                            };
                            let amount = good.amount.min(holds(&c.world, cell, good.resource));
                            if amount <= Quantity::ZERO {
                                return Ok(());
                            }
                            match c
                                .world
                                .transfer_resource(cell, store, good.resource, amount)
                            {
                                Err(error) if is_fatal_scheduled(&error) => {
                                    Err(RuntimeError::World(error))
                                }
                                _ => Ok(()),
                            }
                        };
                        let blind = friend
                            .filter(|(rule, _)| rule.blind)
                            .map(|(_, guard)| guard);
                        if let Some(guard) = blind {
                            // The search is theirs to make, and finds nothing.
                            if tick.get().is_multiple_of(rule.search_every)
                                && (record.tool || record.dug > 0)
                            {
                                allegiance::suspect(c, guard);
                            }
                        } else if !bought
                            && tick.get().is_multiple_of(rule.search_every)
                            && searched(rule.search_every)
                            // An officer fit to serve makes the search.
                            && let Some(officer) =
                                jailer.and_then(|jailer| officer_for(c, jailer, person, tick))
                        {
                            if record.tool
                                && roll(c.seed, person, tick, 2) < u64::from(rule.find_chance)
                            {
                                taken(c)?;
                                acting.set(Some(officer));
                                record.tool = false;
                                record.tool_since = Some(tick);
                                record.finds += 1;
                                changed = true;
                                punished += 1;
                                lock |= locks(|rule| rule.for_contraband);
                                note("contraband_found");
                            }
                            // What they carried off in a riot.
                            let loot = jailer
                                .and_then(|jailer| c.jails.get(&jailer))
                                .and_then(|jail| jail.loot.get(&person))
                                .cloned();
                            if let Some(((loot, store), jailer)) =
                                loot.zip(inside.store).zip(jailer)
                                && roll(c.seed, person, tick, 6) < u64::from(rule.find_chance)
                                && let Some(cell) =
                                    account_beside(&c.world, AccountOwner::Person(person), store)
                            {
                                for (resource, amount) in loot {
                                    let amount = amount.min(holds(&c.world, cell, resource));
                                    if amount <= Quantity::ZERO {
                                        continue;
                                    }
                                    match c.world.transfer_resource(cell, store, resource, amount) {
                                        Ok(_) => {
                                            let mut row = entry.clone();
                                            row["case"] = json!(case_id);
                                            row["tick"] = json!(tick);
                                            row["act"] = json!("loot_found");
                                            row["officer"] = json!(officer);
                                            row["resource"] = json!(resource);
                                            row["amount"] = json!(amount);
                                            harmed.push(row);
                                        }
                                        Err(error) if is_fatal_scheduled(&error) => {
                                            return Err(RuntimeError::World(error));
                                        }
                                        Err(_) => {}
                                    }
                                }
                                if let Some(jail) = c.jails.get_mut(&jailer) {
                                    jail.loot.remove(&person);
                                }
                                record.finds += 1;
                                changed = true;
                                punished += 1;
                                lock |= locks(|rule| rule.for_contraband);
                            }
                            if record.weapon
                                && let Some((weapon, store)) = weapon
                                && roll(c.seed, person, tick, 4) < u64::from(rule.find_chance)
                                && let Some(cell) =
                                    account_beside(&c.world, AccountOwner::Person(person), store)
                            {
                                match c.world.transfer_resource(
                                    cell,
                                    store,
                                    weapon.good.resource,
                                    weapon.good.amount,
                                ) {
                                    Err(error) if is_fatal_scheduled(&error) => {
                                        return Err(RuntimeError::World(error));
                                    }
                                    _ => {}
                                }
                                record.weapon = false;
                                record.weapon_finds += 1;
                                record.finds += 1;
                                changed = true;
                                punished += 1;
                                lock |= locks(|rule| rule.for_contraband);
                                acting.set(Some(officer));
                                note("weapon_found");
                            }
                            if record.dug > 0
                                && inside.tunnel.is_some_and(|tunnel| {
                                    roll(c.seed, person, tick, 3) < u64::from(tunnel.find_chance)
                                })
                            {
                                if record.tool {
                                    taken(c)?;
                                }
                                record.dug = 0;
                                record.tool = false;
                                record.tool_since = Some(tick);
                                record.finds += 1;
                                changed = true;
                                punished += 1;
                                lock |= locks(|rule| rule.for_contraband);
                                acting.set(Some(officer));
                                note("tunnel_found");
                            }
                        }
                    }
                    // The ways out, for whoever may still escape: a
                    // breakout or a riot, somebody to follow, a tunnel of
                    // their own, an attempt.
                    let may = conduct.and_then(|conduct| conduct.escape).filter(|rule| {
                        !alone
                            && escapes_of_sentence(c, case_id).saturating_add(record.failed)
                                < rule.at_most
                    });
                    let mut way = None;
                    if let Some(rule) = may {
                        let follow = jailer.and_then(|jailer| {
                            opening_for(
                                c,
                                jailer,
                                person,
                                membership,
                                (tick, period),
                                (inside.places, record.block),
                            )
                        });
                        if breakout || riot {
                            way = Some(Way::Breakout);
                        } else if let Some(by) = follow {
                            way = Some(Way::Follow(by));
                        } else {
                            if had_tool
                                && record.tool
                                && hour.is_none_or(|hour| hour == crate::prison::Hour::Locked)
                                && let Some(tunnel) = inside.tunnel
                            {
                                record.dug = record.dug.saturating_add(period);
                                changed = true;
                                if record.dug >= tunnel.dig_ticks {
                                    way = Some(Way::Tunnel(tunnel.with));
                                }
                            }
                            if way.is_none() && escapes.is_some() && held >= rule.after_ticks {
                                way = Some(Way::Attempt);
                            }
                        }
                    }
                    if let Some((way, rule)) = way.zip(may) {
                        // An attempt of their own is a draw at the chance
                        // the numbers give.
                        if way == Way::Attempt
                            && let Some((reckoning, (held, guards))) = reckoning
                            && !reckoning.succeeds(c.seed, person, tick, (held, guards), bonus)
                        {
                            record.failed += 1;
                            record.last_attempt = Some(tick);
                            note("escape_failed");
                            // Locked alone by an officer; by nobody where
                            // none is fit to serve.
                            if locks(|rule| rule.for_failed_escape)
                                && let Some(rule) = inside.solitary
                                && let Some(officer) =
                                    jailer.and_then(|jailer| officer_for(c, jailer, person, tick))
                            {
                                if solitary_room(c, inside.places, jailer, tick) {
                                    record.solitary_until =
                                        Some(Tick::new(tick.get().saturating_add(rule.ticks)));
                                    record.solitary += 1;
                                    acting.set(Some(officer));
                                    note("solitary");
                                } else {
                                    note("solitary_full");
                                }
                            }
                            c.custody.insert(case_id.clone(), record);
                            if let Some(jailer) = jailer {
                                punish(
                                    c,
                                    jailer,
                                    (inside.unrest, grudges),
                                    person,
                                    tick,
                                    punished + 1,
                                );
                            }
                            break;
                        }
                        if !super::justice::escape_for_regime(c, case_id, person, tick)? {
                            *blocked += 1;
                            if changed {
                                c.custody.insert(case_id.clone(), record);
                            }
                            break;
                        }
                        record.escaped_at = Some(tick);
                        record.escapes += 1;
                        record.dug = 0;
                        c.custody.insert(case_id.clone(), record);
                        // Out as often as the table allows: on record.
                        if escapes_of_sentence(c, case_id) >= rule.at_most {
                            c.escapers.insert(person);
                        }
                        let opened = |places, organization| Opening {
                            tick,
                            by: person,
                            places,
                            organization,
                        };
                        let backed = inside
                            .gangs
                            .filter(|rule| rule.chance_per_member > 0)
                            .and(membership);
                        match (way, jailer) {
                            (Way::Tunnel(with), Some(jailer)) => {
                                note("tunnelled");
                                c.jails
                                    .entry(jailer)
                                    .or_default()
                                    .openings
                                    .push(opened(Some(with), None));
                            }
                            (Way::Follow(by), Some(jailer)) => {
                                note("followed");
                                follow_through(c, jailer, by);
                            }
                            (Way::Attempt, Some(jailer)) if backed.is_some() => {
                                c.jails
                                    .entry(jailer)
                                    .or_default()
                                    .openings
                                    .push(opened(None, backed));
                            }
                            _ => {}
                        }
                        note("escaped");
                        if let Some(((rule, crowd), jailer)) =
                            reckoning.filter(|_| way == Way::Breakout).zip(*executor)
                            && let Some(violence) = rule.violence
                        {
                            let grudge_at = grudges.map(|rule| rule.at);
                            let harms = breakout_harm(
                                c,
                                violence,
                                (crowd, riot),
                                (jailer, grudge_at),
                                (person, takes.is_some()),
                            );
                            for (guard, harm) in harms {
                                let done = allegiance::assault(
                                    c,
                                    AssaultInput {
                                        input_id: format!("regime:breakout:{case_id}:{}", guard.0),
                                        observed_at: tick,
                                        source: SOURCE.into(),
                                        proof: REGIME_RULE.into(),
                                        attacker: person,
                                        victim: guard,
                                        harm,
                                    },
                                );
                                match done {
                                    Ok(_) => {
                                        if let (AssaultHarm::Seize, Some(rule)) = (harm, takes) {
                                            c.captives.insert(
                                                guard,
                                                Captive {
                                                    by: person,
                                                    since: tick,
                                                    jailer,
                                                    case: case_id.clone(),
                                                    rule,
                                                    hurt: Hurt {
                                                        severity: violence.severity,
                                                        heal_ticks: violence.heal_ticks,
                                                    },
                                                    grudge: violence.grudge,
                                                    grudge_at,
                                                    asked: false,
                                                    harmed: false,
                                                    fought: false,
                                                },
                                            );
                                        }
                                        let mut row = entry.clone();
                                        row["case"] = json!(case_id);
                                        row["tick"] = json!(tick);
                                        row["guard"] = json!(guard);
                                        row["by"] = json!(person);
                                        row["act"] = json!(match harm {
                                            AssaultHarm::Seize => "guard_seized",
                                            AssaultHarm::Kill => "guard_killed",
                                            AssaultHarm::Injure { .. } => {
                                                row["severity"] = json!(violence.severity);
                                                "guard_injured"
                                            }
                                        });
                                        harmed.push(row);
                                    }
                                    Err(error) if is_fatal_scheduled(&error) => {
                                        return Err(RuntimeError::World(error));
                                    }
                                    Err(_) => {}
                                }
                            }
                        }
                        break;
                    }
                    let quiet = record
                        .last_incident
                        .max(held_since)
                        .map_or(0, |since| tick.get().saturating_sub(since.get()));
                    if !alone
                        && let Some(rule) = misbehaves
                        && record.incidents < rule.at_most
                        && quiet >= rule.every_ticks
                    {
                        record.incidents += 1;
                        record.last_incident = Some(tick);
                        changed = true;
                        punished += 1;
                        lock |= locks(|rule| rule.for_misconduct);
                        note("misconduct");
                    }
                    // Somebody who belongs nowhere joins the biggest
                    // organization held with them, or founds one with
                    // others like them.
                    if !alone
                        && let Some((rule, jailer)) = inside.gangs.zip(jailer)
                        && c.world
                            .people()
                            .get(&person)
                            .is_some_and(|person| person.relations.membership.is_none())
                    {
                        let company: Vec<PersonId> = crowd_held(&c.world, jailer)
                            .into_iter()
                            .filter(|other| {
                                *other != person
                                    && !in_solitary(c, *other, tick)
                                    && meets(c, inside.places, tick, record.block, *other)
                            })
                            .collect();
                        let of = |c: &Canonical, other: &PersonId| {
                            c.world
                                .people()
                                .get(other)
                                .and_then(|other| other.relations.membership)
                        };
                        // An organization they are of already, openly or in
                        // secret, is not one to join besides.
                        let theirs: Vec<OrganizationId> =
                            c.world.people().get(&person).map_or_else(Vec::new, |own| {
                                own.relations
                                    .affiliations
                                    .iter()
                                    .filter(|row| row.ended.is_none())
                                    .map(|row| row.organization)
                                    .collect()
                            });
                        let mut sizes = BTreeMap::<OrganizationId, u32>::new();
                        for other in &company {
                            if let Some(organization) =
                                of(c, other).filter(|id| *id != jailer && !theirs.contains(id))
                            {
                                *sizes.entry(organization).or_default() += 1;
                            }
                        }
                        let attacked = held_since.is_some_and(|since| {
                            c.world.assaults().iter().any(|receipt| {
                                receipt.input.victim == person && receipt.tick >= since
                            })
                        });
                        let biggest = sizes
                            .iter()
                            .max_by_key(|(id, size)| (**size, std::cmp::Reverse(**id)))
                            .map(|(id, size)| (*id, *size));
                        let join = rule.joins.zip(biggest).filter(|(rule, (_, size))| {
                            *size >= rule.at_least && (joins_gang || (rule.attacked && attacked))
                        });
                        let found = rule.forms.filter(|_| forms_gang).map(|rule| {
                            let mut founders: Vec<PersonId> = company
                                .iter()
                                .copied()
                                .filter(|other| {
                                    of(c, other).is_none()
                                        && c.world.people().get(other).is_some_and(|other| {
                                            rule.who.holds(rule.who.value(other))
                                        })
                                })
                                .collect();
                            founders.push(person);
                            // Whoever may not belong to it does not found it.
                            if founders.len() >= rule.at_least as usize {
                                founders.retain(|founder| {
                                    !allegiance::stops(
                                        c,
                                        (*founder, allegiance::Bar::Affiliation),
                                        "regime:gang-founded",
                                        None,
                                    )
                                });
                            }
                            founders.sort();
                            (rule, founders)
                        });
                        if let Some((joining, (organization, _))) = join {
                            let done = allegiance::join(
                                c,
                                fde_core::world::JoinInput {
                                    input_id: format!("regime:gang:{case_id}:{}", tick.get()),
                                    subject: person,
                                    organization,
                                    observed_at: tick,
                                    source: SOURCE.into(),
                                    proof: REGIME_RULE.into(),
                                    loyalty: joining.loyalty.filter(|loyalty| *loyalty < 100),
                                },
                            );
                            match done {
                                Ok(_) => {
                                    let mut row = entry.clone();
                                    row["case"] = json!(case_id);
                                    row["tick"] = json!(tick);
                                    row["act"] = json!("joined_gang");
                                    row["organization"] = json!(organization);
                                    harmed.push(row);
                                }
                                Err(error) if is_fatal_scheduled(&error) => {
                                    return Err(RuntimeError::World(error));
                                }
                                Err(_) => {}
                            }
                        } else if let Some((rule, founders)) = found
                            && founders.len() >= rule.at_least as usize
                            && founders.contains(&person)
                        {
                            // Against the gangs founded inside before it
                            // that are still there to be against.
                            let rivals: Vec<(OrganizationId, u8)> = if rule.rival == 0 {
                                vec![]
                            } else {
                                c.world
                                    .foundings()
                                    .iter()
                                    .filter(|receipt| {
                                        receipt.input.input_id.starts_with(GANG_FOUNDED)
                                    })
                                    .map(|receipt| receipt.organization)
                                    .filter(|organization| {
                                        c.world
                                            .institutions()
                                            .organizations
                                            .get(organization)
                                            .is_some_and(|organization| !organization.dissolved)
                                    })
                                    .collect::<BTreeSet<_>>()
                                    .into_iter()
                                    .map(|organization| (organization, rule.rival))
                                    .collect()
                            };
                            let done = c.world.found_organization(fde_core::world::FoundInput {
                                dynamic: false,
                                input_id: format!("{GANG_FOUNDED}{case_id}:{}", tick.get()),
                                observed_at: tick,
                                source: SOURCE.into(),
                                proof: REGIME_RULE.into(),
                                name: format!("Gang founded inside at tick {}", tick.get()),
                                founders: founders.clone(),
                                rivals,
                                // All of them join it now: the lower id leads.
                                offices: allegiance::seats::first(c, founders[0]),
                            });
                            match done {
                                Ok(receipt) => {
                                    let mut row = entry.clone();
                                    row["case"] = json!(case_id);
                                    row["tick"] = json!(tick);
                                    row["act"] = json!("gang_formed");
                                    row["organization"] = json!(receipt.organization);
                                    row["founders"] = json!(founders);
                                    harmed.push(row);
                                }
                                Err(error) if is_fatal_scheduled(&error) => {
                                    return Err(RuntimeError::World(error));
                                }
                                Err(_) => {}
                            }
                        }
                    }
                    // A member of one organization comes to belong to
                    // another held with them besides.
                    if !alone
                        && let Some((rule, jailer)) =
                            inside.gangs.and_then(|rule| rule.second).zip(jailer)
                        && let Some(own) = c
                            .world
                            .people()
                            .get(&person)
                            .and_then(|person| person.relations.membership)
                    {
                        let within = |c: &Canonical, who: &LeaderGate| {
                            c.world
                                .people()
                                .get(&person)
                                .is_some_and(|person| who.holds(who.value(person)))
                        };
                        let company: Vec<(PersonId, OrganizationId)> = crowd_held(&c.world, jailer)
                            .into_iter()
                            .filter(|other| {
                                *other != person
                                    && !in_solitary(c, *other, tick)
                                    && meets(c, inside.places, tick, record.block, *other)
                            })
                            .filter_map(|other| {
                                let theirs = c.world.people().get(&other)?.relations.membership?;
                                (theirs != own
                                    && theirs != jailer
                                    && c.world.affiliation(person, theirs).is_none())
                                .then_some((other, theirs))
                            })
                            .collect();
                        let mut sizes = BTreeMap::<OrganizationId, u32>::new();
                        for (_, theirs) in &company {
                            *sizes.entry(*theirs).or_default() += 1;
                        }
                        let biggest = sizes
                            .iter()
                            .max_by_key(|(id, size)| (**size, std::cmp::Reverse(**id)))
                            .map(|(id, size)| (*id, *size))
                            .filter(|(_, size)| *size >= rule.at_least);
                        let affiliate = |c: &mut Canonical, organization, secret| {
                            allegiance::affiliate(
                                c,
                                fde_core::world::AffiliateInput {
                                    subject: person,
                                    organization,
                                    secret,
                                    loyalty: rule.loyalty,
                                },
                                "regime:gang-second",
                            )
                        };
                        let mut row = entry.clone();
                        row["case"] = json!(case_id);
                        row["tick"] = json!(tick);
                        // Approached by a rival's member.
                        let approach =
                            rule.recruit
                                .filter(|_| !record.approached)
                                .and_then(|recruit| {
                                    let wronged = c.world.assaults().iter().any(|receipt| {
                                        receipt.input.victim == person
                                            && c.world
                                                .people()
                                                .get(&receipt.input.attacker)
                                                .is_some_and(|other| {
                                                    other.relations.membership == Some(own)
                                                })
                                    });
                                    (c.world.loyalty(person, None) <= recruit.below || wronged)
                                        .then(|| {
                                            company.iter().copied().find(|(_, theirs)| {
                                                allegiance::hostile(&c.world, own, *theirs)
                                            })
                                        })
                                        .flatten()
                                        .map(|found| (recruit, found))
                                });
                        if let Some((recruit, (by, theirs))) = approach {
                            record.approached = true;
                            changed = true;
                            row["by"] = json!(by);
                            row["organization"] = json!(theirs);
                            if within(c, &recruit.accepts) {
                                match affiliate(c, theirs, true) {
                                    Ok(()) => {
                                        if c.pipeline_version >= ALLEGIANCE_PIPELINE_VERSION {
                                            allegiance::acquaint(c, (by, person), theirs)?;
                                        }
                                        row["act"] = json!("recruited");
                                        harmed.push(row);
                                    }
                                    Err(error) if is_fatal_scheduled(&error) => {
                                        return Err(RuntimeError::World(error));
                                    }
                                    Err(_) => {}
                                }
                            } else {
                                row["act"] = json!("approach_reported");
                                harmed.push(row.clone());
                                if let Some(after) = recruit.reported {
                                    for fellow in allegiance::fellows(c, own, person) {
                                        let _ = c.world.shift_seen_loyalty(
                                            fellow,
                                            person,
                                            i16::from(after.trusted),
                                        );
                                    }
                                    allegiance::inflame(c, tick, (own, theirs), after.hostility);
                                    row["against"] = json!(by);
                                    // One of theirs who meets whoever
                                    // approached beats them.
                                    let beater = crowd_held(&c.world, jailer)
                                        .into_iter()
                                        .filter(|other| {
                                            *other != by
                                                && (*other == person
                                                    || (!in_solitary(c, *other, tick)
                                                        && meets(
                                                            c,
                                                            inside.places,
                                                            tick,
                                                            block_of(c, by),
                                                            *other,
                                                        )))
                                                && c.world.people().get(other).is_some_and(
                                                    |other| other.relations.membership == Some(own),
                                                )
                                        })
                                        .min();
                                    if let Some((hurt, beater)) = after.beaten.zip(beater) {
                                        let struck = allegiance::assault(
                                            c,
                                            fde_core::world::AssaultInput {
                                                input_id: format!(
                                                    "regime:recruiter:{case_id}:{}:{}",
                                                    by.0,
                                                    tick.get()
                                                ),
                                                observed_at: tick,
                                                source: SOURCE.into(),
                                                proof: REGIME_RULE.into(),
                                                attacker: beater,
                                                victim: by,
                                                harm: fde_core::world::AssaultHarm::Injure {
                                                    severity: u16::from(hurt.severity),
                                                    heal_ticks: hurt.heal_ticks,
                                                },
                                            },
                                        );
                                        match struck {
                                            Ok(_) => {
                                                let mut beaten = row.clone();
                                                beaten["act"] = json!("recruiter_beaten");
                                                beaten["by"] = json!(beater);
                                                harmed.push(beaten);
                                            }
                                            Err(error) if is_fatal_scheduled(&error) => {
                                                return Err(RuntimeError::World(error));
                                            }
                                            Err(_) => {}
                                        }
                                    }
                                    // The jail isolates them, where there is room.
                                    let room = solitary_room(c, inside.places, Some(jailer), tick);
                                    let theirs_case = c
                                        .custody
                                        .keys()
                                        .find(|case| {
                                            c.world
                                                .justice()
                                                .cases
                                                .get(*case)
                                                .is_some_and(|case| case.subject == by)
                                        })
                                        .cloned();
                                    let officer = officer_for(c, jailer, by, tick);
                                    if let Some((ticks, case)) = after.solitary.zip(theirs_case)
                                        && room
                                        && let Some(officer) = officer
                                        && let Some(record) = c.custody.get_mut(&case)
                                    {
                                        record.solitary_until =
                                            Some(Tick::new(tick.get().saturating_add(ticks)));
                                        record.solitary += 1;
                                        let mut isolated = row.clone();
                                        isolated["officer"] = json!(officer);
                                        isolated["act"] = json!("recruiter_isolated");
                                        isolated["until"] = json!(tick.get().saturating_add(ticks));
                                        isolated.as_object_mut().map(|row| row.remove("by"));
                                        harmed.push(isolated);
                                    }
                                }
                            }
                        } else if let Some((organization, _)) = biggest
                            && within(c, &rule.who)
                        {
                            let secret = rule.secret.is_some_and(|who| within(c, &who));
                            // Openly is harder.
                            let taken = secret
                                || roll(c.seed, person, tick, 50u64.wrapping_add(organization.0))
                                    < u64::from(rule.open_chance);
                            if taken {
                                match affiliate(c, organization, secret) {
                                    Ok(()) => {
                                        if !secret && rule.open_cost > 0 {
                                            for fellow in allegiance::fellows(c, own, person) {
                                                let _ = allegiance::doubt(
                                                    c,
                                                    fellow,
                                                    person,
                                                    rule.open_cost,
                                                );
                                            }
                                        }
                                        changed = true;
                                        row["act"] = json!("joined_gang");
                                        row["organization"] = json!(organization);
                                        row["second"] = json!(true);
                                        row["secret"] = json!(secret);
                                        harmed.push(row);
                                    }
                                    Err(error) if is_fatal_scheduled(&error) => {
                                        return Err(RuntimeError::World(error));
                                    }
                                    Err(_) => {}
                                }
                            }
                        }
                    }
                    // Members of organizations hostile to each other fight.
                    let since_fight = record
                        .last_fight
                        .or(held_since)
                        .map_or(0, |since| tick.get().saturating_sub(since.get()));
                    if !alone
                        && let Some((every, hurt)) = inside
                            .gangs
                            .and_then(|rule| rule.fight_every.zip(rule.fight))
                        && since_fight >= every
                        && let Some((jailer, own)) = jailer.zip(membership)
                        && let Some(rival) = rival_of(
                            c,
                            jailer,
                            (person, own),
                            tick,
                            (inside.places, record.block),
                        )
                    {
                        let stance = allegiance::stance(c, person, rival);
                        if stance == allegiance::Stance::HoldBack {
                            // It shows to those who work beside them.
                            allegiance::suspect(c, person);
                            record.last_fight = Some(tick);
                            changed = true;
                            let mut row = entry.clone();
                            row["case"] = json!(case_id);
                            row["tick"] = json!(tick);
                            row["act"] = json!("held_back");
                            row["against"] = json!(rival);
                            harmed.push(row);
                        }
                        // With a weapon in hand it is worse, and may kill.
                        let with = weapon.map(|(weapon, _)| weapon).filter(|_| record.weapon);
                        let kills = with.is_some_and(|weapon| {
                            roll(c.seed, person, tick, 5) < u64::from(weapon.kill_chance)
                        });
                        let done = if stance == allegiance::Stance::HoldBack {
                            Err(WorldError::InvalidBinding)
                        } else {
                            allegiance::assault(
                                c,
                                AssaultInput {
                                    input_id: format!("regime:fight:{case_id}:{}", tick.get()),
                                    observed_at: tick,
                                    source: SOURCE.into(),
                                    proof: REGIME_RULE.into(),
                                    attacker: person,
                                    victim: rival,
                                    harm: if kills {
                                        AssaultHarm::Kill
                                    } else {
                                        AssaultHarm::Injure {
                                            severity: u16::from(hurt.severity)
                                                .saturating_add(u16::from(
                                                    with.map_or(0, |w| w.harm),
                                                ))
                                                .min(100),
                                            heal_ticks: hurt.heal_ticks,
                                        }
                                    },
                                },
                            )
                        };
                        match done {
                            Ok(_) => {
                                if let allegiance::Stance::Cover(theirs, cost) = stance {
                                    let _ = c.world.shift_loyalty(
                                        person,
                                        Some(theirs),
                                        -i16::from(cost),
                                    );
                                }
                                record.fights += 1;
                                record.last_fight = Some(tick);
                                changed = true;
                                punished += 1;
                                lock |= locks(|rule| rule.for_misconduct);
                                let mut row = entry.clone();
                                row["case"] = json!(case_id);
                                row["tick"] = json!(tick);
                                row["act"] = json!("fight");
                                row["against"] = json!(rival);
                                if kills {
                                    row["killed"] = json!(true);
                                }
                                harmed.push(row.clone());
                                // Whoever beats the one who holds it takes it.
                                if let Some((weapon, store)) = weapon
                                    && !record.weapon
                                    && armed(c, rival, store, weapon)
                                    && hand_weapon(c, (rival, person), store, weapon)?
                                {
                                    mark_weapon(c, rival, false);
                                    record.weapon = true;
                                    row["act"] = json!("weapon_taken");
                                    row.as_object_mut().map(|row| row.remove("killed"));
                                    harmed.push(row);
                                }
                            }
                            Err(error) if is_fatal_scheduled(&error) => {
                                return Err(RuntimeError::World(error));
                            }
                            Err(_) => {}
                        }
                    }
                    // Work inside, for whoever is held for a term over a
                    // debt and is of a class that may.
                    let may_work = inside.security.is_none_or(|rule| class <= rule.work_up_to);
                    if !alone
                        && term != u64::MAX
                        && may_work
                        // In the hours of work, where the routine has any.
                        && inside
                            .places
                            .and_then(|places| places.routine)
                            .is_none_or(|routine| {
                                routine.work.is_none() || hour == Some(crate::prison::Hour::Work)
                            })
                        && let Some(rule) = inside.work
                        && let Some((debt, wallet, resource)) = debt_of_case(&c.world, case_id)
                    {
                        if refuses_work {
                            if !record.refused_work {
                                record.refused_work = true;
                                changed = true;
                                note("work_refused");
                            }
                        } else if rule.workshop.is_some()
                            && holds(&c.world, rule.employer, resource) < rule.wage
                        {
                            // The workshop cannot pay: nobody works for
                            // nothing, and nothing is used up.
                            note("work_unpaid");
                        } else if let Some(shop) = rule.workshop
                            && !produced(c, rule.employer, shop, (case_id, tick))?
                        {
                            // Nothing to work with: no work and no wage.
                            note("work_idle");
                        } else {
                            match c.world.transfer_resource(
                                rule.employer,
                                wallet,
                                resource,
                                rule.wage,
                            ) {
                                Ok(_) => {
                                    let share = Quantity::from_scaled(
                                        i64::try_from(
                                            i128::from(rule.wage.scaled())
                                                * i128::from(rule.share_ppm)
                                                / 1_000_000,
                                        )
                                        .unwrap_or(0),
                                    )
                                    .unwrap_or(Quantity::ZERO);
                                    let owed = c.world.obligation_owed(debt, tick)?;
                                    let amount = share.min(add(owed.principal, owed.interest)?);
                                    let mut paid = Quantity::ZERO;
                                    if amount > Quantity::ZERO {
                                        let receipt = c.world.apply_obligation(ObligationInput {
                                            input_id: format!(
                                                "regime:prison:{case_id}:{}:work",
                                                tick.get()
                                            ),
                                            observed_at: tick,
                                            source: SOURCE.into(),
                                            proof: REGIME_RULE.into(),
                                            command: ObligationCommand::Pay {
                                                by: AccountOwner::Person(person),
                                                obligation: debt,
                                                amount,
                                            },
                                        });
                                        match receipt {
                                            Ok(receipt) => {
                                                if let ObligationOutcome::Paid {
                                                    principal,
                                                    interest,
                                                } = receipt.outcome
                                                {
                                                    paid = add(principal, interest)?;
                                                }
                                            }
                                            Err(error) if is_fatal_scheduled(&error) => {
                                                return Err(RuntimeError::World(error));
                                            }
                                            Err(_) => *blocked += 1,
                                        }
                                    }
                                    record.worked += 1;
                                    changed = true;
                                    let mut row = entry.clone();
                                    row["case"] = json!(case_id);
                                    row["tick"] = json!(tick);
                                    row["act"] = json!("worked");
                                    if let Some(shop) = rule.workshop {
                                        row["made"] = json!(shop.quantity);
                                    }
                                    row["wage"] = json!(rule.wage);
                                    row["paid"] = json!(paid);
                                    harmed.push(row);
                                }
                                Err(error) if is_fatal_scheduled(&error) => {
                                    return Err(RuntimeError::World(error));
                                }
                                Err(_) => *blocked += 1,
                            }
                        }
                    }
                    // Before their term ends they hand the weapon to a
                    // fellow member who meets them.
                    if !alone
                        && record.weapon
                        && tick.get().saturating_add(period) >= release_at.get()
                        && let Some((weapon, store)) = weapon
                        && let Some((jailer, own)) = jailer.zip(membership)
                        && let Some(fellow) =
                            crowd_held(&c.world, jailer).into_iter().find(|other| {
                                *other != person
                                    && !in_solitary(c, *other, tick)
                                    && meets(c, inside.places, tick, record.block, *other)
                                    && !armed(c, *other, store, weapon)
                                    && c.world.people().get(other).is_some_and(|other| {
                                        other.relations.membership == Some(own)
                                    })
                            })
                        && hand_weapon(c, (person, fellow), store, weapon)?
                    {
                        record.weapon = false;
                        changed = true;
                        mark_weapon(c, fellow, true);
                        let mut row = entry.clone();
                        row["case"] = json!(case_id);
                        row["tick"] = json!(tick);
                        row["act"] = json!("weapon_passed");
                        row["to"] = json!(fellow);
                        harmed.push(row);
                    }
                    // The parole hearing, once, for a class that is heard.
                    let heard = inside
                        .security
                        .is_none_or(|rule| class <= rule.parole_up_to);
                    let mut paroled = false;
                    if !alone
                        && term != u64::MAX
                        && heard
                        && !record.parole_heard
                        && let Some(rule) = inside.parole
                        && u128::from(held) * 1_000_000
                            >= u128::from(term) * u128::from(rule.after_ppm)
                    {
                        record.parole_heard = true;
                        changed = true;
                        paroled = punished == 0
                            && record.incidents == 0
                            && record.escapes == 0
                            && record.failed == 0
                            && record.solitary == 0
                            && record.finds == 0
                            && record.fights == 0
                            && !record.refused_work;
                        if !paroled {
                            note("parole_denied");
                        }
                    }
                    let room = solitary_room(c, inside.places, jailer, tick);
                    if lock
                        && let Some(rule) = inside.solitary
                        && let Some(officer) =
                            jailer.and_then(|jailer| officer_for(c, jailer, person, tick))
                    {
                        if room {
                            record.solitary_until =
                                Some(Tick::new(tick.get().saturating_add(rule.ticks)));
                            record.solitary += 1;
                            changed = true;
                            acting.set(Some(officer));
                            note("solitary");
                        } else {
                            note("solitary_full");
                        }
                    }
                    if changed {
                        c.custody.insert(case_id.clone(), record);
                    }
                    if let Some(jailer) = jailer {
                        punish(c, jailer, (inside.unrest, grudges), person, tick, punished);
                    }
                    if !paroled {
                        break;
                    }
                    if !super::justice::release_for_regime(c, case_id, person, tick)? {
                        *blocked += 1;
                        break;
                    }
                    note("paroled");
                    c.paroles.insert(
                        case_id.clone(),
                        ParoleRecord {
                            person,
                            granted: tick,
                            until: release_at,
                            court,
                            jurisdiction: jurisdiction.to_string(),
                            rest: None,
                        },
                    );
                    last = true;
                    (transition(CaseStage::Finalized), Some("closed"))
                }
                Some(order_id) => {
                    let Some(executor) = *executor else {
                        break;
                    };
                    // One of the executor's fit to serve takes them in: with
                    // none, the order waits. Bringing back somebody who
                    // got out is the executor's as a whole, as it was.
                    if !record.returning && officer_for(c, executor, person, tick).is_none() {
                        break;
                    }
                    // Somebody who resists is not taken at once: for the
                    // declared delay, or by a draw where the table has one.
                    let mut hurt = None;
                    if !record.returning
                        && let Some(rule) = resists
                    {
                        match rule.draw {
                            None => {
                                if tick.get() < issued.get().saturating_add(rule.delay_ticks) {
                                    break;
                                }
                            }
                            Some(draw) => {
                                if record.evading_until.is_some_and(|until| tick < until) {
                                    break;
                                }
                                let officers = guards(&c.world, &c.captives, executor).len() as u64;
                                let chance = u64::from(draw.chance).saturating_sub(
                                    u64::from(draw.per_officer).saturating_mul(officers),
                                );
                                let tries_left = record.evasions < draw.tries;
                                if tries_left && roll(c.seed, person, tick, 1) < chance {
                                    let away = rule.delay_ticks.max(1);
                                    record.evasions += 1;
                                    record.evading_until =
                                        Some(Tick::new(tick.get().saturating_add(away)));
                                    record.away = record.away.saturating_add(away);
                                    c.custody.insert(case_id.clone(), record);
                                    note("got_away");
                                    break;
                                }
                                // Caught trying, not for having no try left.
                                if tries_left {
                                    hurt = draw.injury;
                                }
                            }
                        }
                    }
                    taken = Some((executor, hurt));
                    last = true;
                    let act = if record.returning {
                        record.returning = false;
                        keep = Some(record.clone());
                        "recaptured"
                    } else {
                        "detained"
                    };
                    (
                        JusticeCommand::ExecuteOrder {
                            order_id,
                            target: person,
                            action: OrderAction::Custody,
                            executor,
                            confirmation: WorldConfirmation::Confirmed,
                        },
                        Some(act),
                    )
                }
                // The records are gone and nobody is left who knew of it:
                // the sentence is gone too.
                None if sentence_forgotten(c, court, since, *known) => {
                    last = true;
                    (transition(CaseStage::Finalized), Some("lapsed"))
                }
                // Nobody will carry it out: the sentence waits, unexecuted.
                None if executor.is_none() => {
                    if since == tick {
                        note("unexecuted");
                    }
                    break;
                }
                // Resisting makes it later and longer.
                None => {
                    // Where it is a draw the delay is only for who gets away.
                    let longer = resists.map_or(0, |rule| match rule.draw {
                        Some(_) => rule.added_ticks,
                        None => rule.delay_ticks.saturating_add(rule.added_ticks),
                    });
                    (
                        JusticeCommand::IssueOrder {
                            issuer: court,
                            target: person,
                            action: OrderAction::Custody,
                            jurisdiction: jurisdiction.to_string(),
                            expiry: Some(Tick::new(
                                tick.get().saturating_add(term).saturating_add(longer),
                            )),
                        },
                        resists.map(|_| "resisted"),
                    )
                }
            },
            Some(CaseStage::Acquitted) => {
                last = true;
                (transition(CaseStage::Finalized), Some("closed"))
            }
            Some(_) => break,
        };
        if !super::justice::apply_for_regime(c, case_id, &command, tick)? {
            *blocked += 1;
            break;
        }
        if let Some(record) = keep {
            c.custody.insert(case_id.clone(), record);
        }
        if let JusticeCommand::IssueOrder { .. } = command {
            let issued = c
                .world
                .justice()
                .orders
                .iter()
                .filter(|order| {
                    order.action == OrderAction::Custody
                        && order.target == person
                        && order.issuer == court
                        && order.jurisdiction == *jurisdiction
                })
                .map(|order| order.id)
                .max();
            c.custody.entry(case_id.clone()).or_default().order = issued;
        }
        if matches!(act, Some("closed" | "lapsed")) {
            c.custody.remove(case_id);
        }
        if let Some(act) = act {
            if let Some((jailer, _)) = taken {
                acting.set(officer_for(c, jailer, person, tick));
            }
            note(act);
        }
        if act == Some("acquitted") {
            let people = allegiance::found_innocent(c, person, court)?;
            if !people.is_empty() {
                let mut row = entry.clone();
                row["case"] = json!(case_id);
                row["tick"] = json!(tick);
                row["act"] = json!("trusted_again");
                row["people"] = json!(people);
                harmed.push(row);
            }
        }
        // Taken in or brought back: resented, and hurt where they resisted
        // and the draw went against them.
        if let Some((jailer, hurt)) = taken {
            let officer = officer_for(c, jailer, person, tick);
            if let Some(rule) = grudges {
                let amount = if act == Some("recaptured") {
                    rule.brought_back
                } else {
                    rule.taken_in
                };
                resent(c, person, officer, amount);
            }
            if let (Some(hurt), Some(officer)) = (hurt, officer) {
                let done = allegiance::assault(
                    c,
                    AssaultInput {
                        input_id: format!("regime:resisted:{case_id}:{}", tick.get()),
                        observed_at: tick,
                        source: SOURCE.into(),
                        proof: REGIME_RULE.into(),
                        attacker: officer,
                        victim: person,
                        harm: AssaultHarm::Injure {
                            severity: u16::from(hurt.severity),
                            heal_ticks: hurt.heal_ticks,
                        },
                    },
                );
                match done {
                    Ok(_) => {
                        let mut row = entry.clone();
                        row["case"] = json!(case_id);
                        row["tick"] = json!(tick);
                        row["act"] = json!("hurt_resisting");
                        row["officer"] = json!(officer);
                        row["severity"] = json!(hurt.severity);
                        harmed.push(row);
                        if let Some(rule) = grudges {
                            resent(c, person, Some(officer), rule.attacked);
                        }
                    }
                    Err(error) if is_fatal_scheduled(&error) => {
                        return Err(RuntimeError::World(error));
                    }
                    Err(_) => {}
                }
            }
        }
        if last {
            break;
        }
    }
    acts.extend(harmed);
    Ok(())
}

/// Whether the faction of `court` declares no regard for `person`.
fn disregarded(c: &Canonical, court: OrganizationId, person: PersonId) -> bool {
    c.config
        .regime
        .as_ref()
        .and_then(|table| table.disregard.iter().find(|entry| entry.faction == court))
        .is_some_and(|entry| {
            entry.of.is_empty()
                || entry.of.iter().any(|who| match who {
                    Relation::Escaper => c.escapers.contains(&person),
                    who => related(
                        &c.world,
                        AccountOwner::Organization(entry.faction),
                        *who,
                        person,
                    ),
                })
        })
}

/// How late a debt of this debtor is when the table holds them for life:
/// it declares the step and the court's faction declares no regard for them.
fn life_step(c: &Canonical, profile: &RecoveryProfile, person: PersonId) -> Option<u64> {
    profile
        .steps
        .iter()
        .find(|step| matches!(step.kind, RecoveryKind::LifeCustody))
        .filter(|_| disregarded(c, profile.issuer, person))
        .map(|step| step.after_ticks)
}

/// Whether `person` is held under an order of custody for life.
fn held_for_life(world: &World, person: PersonId) -> bool {
    world
        .people()
        .get(&person)
        .is_some_and(|convict| matches!(convict.legal_status, LegalStatus::Detained { .. }))
        && world.justice().orders.iter().any(|order| {
            order.action == OrderAction::Custody
                && order.target == person
                && order.executed
                && order.expiry == Some(Tick::new(u64::MAX))
        })
}

/// The case of the sentence an escape trial goes back to: itself for any
/// other case. An escape from `<case>` is tried as `escape:<case>:<n>`.
fn sentence_of(case_id: &str) -> &str {
    let mut id = case_id;
    while let Some((first, _)) = id
        .strip_prefix("escape:")
        .and_then(|rest| rest.rsplit_once(':'))
    {
        id = first;
    }
    id
}

/// Escapes so far from every custody that goes back to the sentence of
/// this case: those on the custody records still kept, and for a custody
/// that is over, those it was tried for.
fn escapes_of_sentence(c: &Canonical, case_id: &str) -> u32 {
    let sentence = sentence_of(case_id);
    let cases = &c.world.justice().cases;
    let mut family: BTreeSet<&str> = cases
        .keys()
        .map(String::as_str)
        .filter(|id| sentence_of(id) == sentence)
        .collect();
    family.extend(
        c.custody
            .keys()
            .map(String::as_str)
            .filter(|id| sentence_of(id) == sentence),
    );
    family
        .iter()
        .map(|id| match c.custody.get(*id) {
            Some(record) => record.escapes,
            None => (1..)
                .take_while(|n| cases.contains_key(&format!("escape:{id}:{n}")))
                .count() as u32,
        })
        .fold(0, u32::saturating_add)
}

/// A lender's turn: borrowers repay due loans from what they hold above the
/// threshold, then residents short of money borrow.
fn run_lender(
    c: &mut Canonical,
    tick: Tick,
    config: &RegimeConfig,
    lender: &Lender,
) -> Result<(), RuntimeError> {
    let resource = lender.resource;
    let site = c
        .world
        .economy()
        .accounts
        .get(&lender.account)
        .ok_or(RuntimeError::InvalidSnapshot)?
        .location;
    let residents = wallets(&c.world, site, resource);
    let owner_of: BTreeMap<AccountId, PersonId> = residents
        .iter()
        .map(|(person, wallet)| (*wallet, *person))
        .collect();
    // This lender's open loans, oldest first, by borrower wallet: those it
    // still knows of, where its records were lost.
    let loss = c.lost_records.get(&lender.id);
    let mut open = BTreeMap::<AccountId, Vec<(ObligationId, Tick)>>::new();
    for debt in c.world.obligations() {
        if debt.terms.kind == ObligationKind::Loan
            && debt.terms.creditor == lender.account
            && debt.terms.resource == resource
            && matches!(
                debt.status,
                ObligationStatus::Open | ObligationStatus::Defaulted
            )
            && on_record(&c.world, loss, debt)
        {
            open.entry(debt.terms.debtor)
                .or_default()
                .push((debt.id, debt.terms.due_at));
        }
    }
    let input_id = |what: &str| format!("regime:lender:{}:{}:{what}", lender.id, tick.get());
    let mut repaid = Vec::new();
    let mut blocked = 0u64;
    'borrowers: for (wallet, debts) in &open {
        let Some(person) = owner_of.get(wallet) else {
            continue;
        };
        for (id, due_at) in debts {
            if repaid.len() >= MAX_REGIME_LOANS {
                break 'borrowers;
            }
            if *due_at > tick {
                continue;
            }
            let has = held(&c.world, *wallet, resource);
            let Some(spare) = has
                .checked_sub(lender.below)
                .filter(|q| *q > Quantity::ZERO)
            else {
                break;
            };
            let debt = c.world.obligation_owed(*id, tick)?;
            let amount = add(debt.principal, debt.interest)?.min(spare);
            let receipt = c.world.apply_obligation(ObligationInput {
                input_id: input_id(&format!("pay:{}", id.0)),
                observed_at: tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
                command: ObligationCommand::Pay {
                    by: AccountOwner::Person(*person),
                    obligation: *id,
                    amount,
                },
            });
            match receipt {
                Ok(receipt) => {
                    let ObligationOutcome::Paid {
                        principal,
                        interest,
                    } = receipt.outcome
                    else {
                        break;
                    };
                    repaid.push(json!({
                        "obligation": id.0,
                        "wallet": wallet,
                        "held": has,
                        "paid": add(principal, interest)?,
                        "tick_due": due_at,
                        "tick": tick,
                    }));
                }
                Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
                Err(_) => {
                    blocked += 1;
                    break;
                }
            }
        }
    }
    if let Some(profile) = lender
        .recovery
        .as_ref()
        .and_then(|id| config.recovery.iter().find(|profile| profile.id == *id))
    {
        recover(c, tick, lender, profile, &open)?;
    }
    // A lender lends to its own members, but never to whoever collects
    // for it.
    let collector = lender
        .recovery
        .as_ref()
        .and_then(|id| config.recovery.iter().find(|profile| profile.id == *id))
        .filter(|profile| profile.private)
        .and_then(|profile| {
            c.collectors
                .get(&profile.id)
                .map(|state| state.acting)
                .or(profile.collector)
        });
    let mut lent = Vec::new();
    // A lender at a destroyed place lends no more. What it is owed stays on
    // the books, and what was under way for it runs its course.
    let razed = crate::is_razed(c, lender.account);
    for (person, wallet) in &residents {
        if razed || lent.len() >= MAX_REGIME_LOANS {
            break;
        }
        if Some(*person) == collector {
            continue;
        }
        let still_open = open.get(wallet).map_or(0, |debts| {
            debts
                .iter()
                .filter(|(id, _)| {
                    c.world.obligations().iter().any(|debt| {
                        debt.id == *id
                            && matches!(
                                debt.status,
                                ObligationStatus::Open | ObligationStatus::Defaulted
                            )
                    })
                })
                .count()
        });
        let room = held(&c.world, lender.account, resource)
            .checked_sub(lender.loan)
            .is_some_and(|left| left >= lender.reserve);
        if !room {
            break;
        }
        if held(&c.world, *wallet, resource) >= lender.below
            || still_open >= lender.max_open as usize
        {
            continue;
        }
        let snapshot = c.world.clone();
        let made = c
            .world
            .apply_obligation(ObligationInput {
                input_id: input_id(&format!("lend:{}", wallet.0)),
                observed_at: tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
                command: ObligationCommand::Create {
                    by: AccountOwner::Person(*person),
                    terms: fde_core::world::ObligationTerms {
                        kind: ObligationKind::Loan,
                        debtor: *wallet,
                        creditor: lender.account,
                        resource,
                        principal: lender.loan,
                        due_at: Tick::new(
                            tick.get()
                                .checked_add(lender.due_after_ticks)
                                .ok_or(RuntimeError::Overflow)?,
                        ),
                        interest: lender.interest,
                        index: lender.index,
                        arrears: lender.arrears,
                        cause: format!("loan from {}", lender.id),
                    },
                },
            })
            .and_then(|receipt| {
                c.world
                    .transfer_resource(lender.account, *wallet, resource, lender.loan)
                    .map(|_| receipt.obligation)
            });
        match made {
            Ok(obligation) => lent.push(json!({"obligation": obligation.0, "wallet": wallet})),
            Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
            Err(_) => {
                // A debt without its money is no loan.
                c.world = snapshot;
                blocked += 1;
            }
        }
    }
    if lent.is_empty() && repaid.is_empty() && blocked == 0 {
        return Ok(());
    }
    emit(
        c,
        EventSpec {
            kind: "regime_loan",
            actor: None,
            causes: vec![],
            rule: REGIME_RULE,
            inputs: json!({
                "lender": lender.id,
                "config_version": config.version,
                "lent": lent,
                "repaid": repaid,
                "blocked": blocked,
            }),
            effects: vec![],
            reason: ReasonCode::Applied,
            message: format!("Lender {} lends and is repaid", lender.id),
        },
    )?;
    Ok(())
}

/// Declare the period's wage allowance and keep the bound's standing deferral.
fn apply_bound(
    c: &mut Canonical,
    turn: &Turn<'_>,
    bound: WorkBound,
    available: Quantity,
    owed: Quantity,
    deferring: Option<WageDeferral>,
    subsidy: Quantity,
) -> Result<(), RuntimeError> {
    let employer = turn.employer;
    // Revenue: what people paid into the account since the last turn.
    let mark = c.regime_marks.get(&employer.id).copied().unwrap_or(0);
    let economy = c.world.economy();
    let ledger = &economy.ledger;
    let in_order = ledger.windows(2).all(|pair| pair[0].id < pair[1].id);
    let start = if in_order {
        ledger.partition_point(|row| row.id.0 <= mark)
    } else {
        0
    };
    // What the authority paid it this turn counts with what people paid.
    let mut revenue = subsidy;
    let mut seen = mark;
    for row in &ledger[start..] {
        if row.id.0 <= mark {
            continue;
        }
        seen = seen.max(row.id.0);
        let from_person = row.from.is_some_and(|from| {
            economy
                .accounts
                .get(&from)
                .is_some_and(|account| matches!(account.owner, AccountOwner::Person(_)))
        });
        if row.to == Some(employer.account) && row.resource == employer.resource && from_person {
            revenue = add(revenue, row.quantity)?;
        }
    }
    // Below the floor nothing is drawn; a quantity cannot go negative.
    let draw = if available > bound.reserve_floor {
        available
            .checked_sub(bound.reserve_floor)
            .ok_or(RuntimeError::Overflow)?
            .min(bound.reserve_draw_per_period)
    } else {
        Quantity::ZERO
    };
    // In distress the declared share of revenue stays in the account.
    let target = add(employer.payroll_per_period, owed)?;
    let retained = if bound.retained_share_ppm > 0 && available < target {
        floored(
            &c.world,
            employer.resource,
            i128::from(revenue.scaled()) * i128::from(bound.retained_share_ppm) / 1_000_000,
        )?
    } else {
        Quantity::ZERO
    };
    let amount = add(
        revenue
            .checked_sub(retained)
            .ok_or(RuntimeError::Overflow)?,
        draw,
    )?;
    let declared = c.world.set_wage_allowance(WageAllowanceInput {
        input_id: turn.input_id("allowance"),
        observed_at: turn.tick,
        source: SOURCE.into(),
        proof: REGIME_RULE.into(),
        by: turn.by,
        account: employer.account,
        resource: employer.resource,
        terms: Some(WageAllowance {
            amount,
            payouts: bound.positions,
        }),
    });
    match declared {
        Ok(_) => {
            c.regime_marks.insert(employer.id.clone(), seen);
            let mut inputs = json!({
                "revenue": revenue,
                "reserve_draw": draw,
                "reserve_floor": bound.reserve_floor,
                "amount": amount,
                "positions": bound.positions,
                "ledger_mark": seen,
            });
            if bound.retained_share_ppm > 0 {
                inputs["retained"] = json!(retained);
            }
            turn.event(
                c,
                "regime_allowance",
                inputs,
                ReasonCode::Applied,
                format!("Employer {} sets its wage allowance", employer.id),
            )?;
        }
        Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
        Err(error) => turn.event(
            c,
            "regime_blocked",
            json!({"blocked": "allowance_refused", "error": format!("{error:?}")}),
            ReasonCode::DomainRejected,
            format!("Employer {} could not set its wage allowance", employer.id),
        )?,
    }
    // Work over the limit is owed while the debt is under the ceiling.
    let OverLimit::Defer {
        max_owed,
        due_after_ticks,
        interest,
        above_floor_only,
    } = bound.over_limit
    else {
        return Ok(());
    };
    let unbacked = above_floor_only && available < bound.reserve_floor;
    let wanted = (owed < max_owed && !unbacked).then_some(WageDeferral {
        due_after_ticks,
        interest,
    });
    if wanted == deferring {
        return Ok(());
    }
    let reason = if owed < max_owed {
        "below_reserve_floor"
    } else {
        "debt_ceiling"
    };
    match wanted {
        None => turn.withdraw(c, reason, owed),
        Some(terms) => match turn.set_deferral(c, "defer", Some(terms)) {
            Ok(()) => turn.event(
                c,
                "regime_deferral",
                json!({
                    "action": "declared",
                    "reason": "work_bound",
                    "max_owed": max_owed,
                    "due_after_ticks": due_after_ticks,
                    "interest": interest,
                }),
                ReasonCode::Applied,
                format!("Employer {} owes the work beyond its bound", employer.id),
            ),
            Err(error) if is_fatal_scheduled(&error) => Err(RuntimeError::World(error)),
            Err(error) => turn.event(
                c,
                "regime_blocked",
                json!({"blocked": "deferral_refused", "error": format!("{error:?}")}),
                ReasonCode::DomainRejected,
                format!("Employer {} could not defer wages", employer.id),
            ),
        },
    }
}

/// Pay open wage debts, oldest first, with what is held above the payroll need.
fn repay(
    c: &mut Canonical,
    turn: &Turn<'_>,
    debts: &[ObligationId],
    available: Quantity,
) -> Result<(), RuntimeError> {
    let mut spare = available
        .checked_sub(turn.employer.payroll_per_period)
        .ok_or(RuntimeError::Overflow)?;
    let mut paid = Vec::new();
    for id in debts.iter().take(MAX_REGIME_REPAYMENTS) {
        if spare <= Quantity::ZERO {
            break;
        }
        let debt = c.world.obligation_owed(*id, turn.tick)?;
        let amount = add(debt.principal, debt.interest)?.min(spare);
        let receipt = c.world.apply_obligation(ObligationInput {
            input_id: turn.input_id(&format!("pay:{}", id.0)),
            observed_at: turn.tick,
            source: SOURCE.into(),
            proof: REGIME_RULE.into(),
            command: ObligationCommand::Pay {
                by: turn.by,
                obligation: *id,
                amount,
            },
        });
        match receipt {
            Ok(receipt) => {
                if let ObligationOutcome::Paid {
                    principal,
                    interest,
                } = receipt.outcome
                {
                    spare = spare
                        .checked_sub(add(principal, interest)?)
                        .ok_or(RuntimeError::Overflow)?;
                    paid.push(json!({
                        "obligation": id.0,
                        "principal": principal,
                        "interest": interest,
                    }));
                } else {
                    break;
                }
            }
            Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
            Err(_) => break,
        }
    }
    if paid.is_empty() {
        return Ok(());
    }
    turn.event(
        c,
        "regime_repayment",
        json!({"paid": paid}),
        ReasonCode::Applied,
        format!("Employer {} pays wage debts", turn.employer.id),
    )
}

/// The smallest amount `resource` can express, in scaled units.
fn step_of(world: &World, resource: ResourceId) -> Result<i128, RuntimeError> {
    let precision = world
        .economy()
        .catalogue
        .get(resource)
        .ok_or(RuntimeError::InvalidSnapshot)?
        .precision;
    3u32.checked_sub(u32::from(precision))
        .and_then(|exponent| 10i128.checked_pow(exponent))
        .ok_or(RuntimeError::InvalidSnapshot)
}

/// `amount` rounded down to what `resource` can express.
fn floored(world: &World, resource: ResourceId, amount: i128) -> Result<Quantity, RuntimeError> {
    let step = step_of(world, resource)?;
    i64::try_from(amount - amount.rem_euclid(step))
        .ok()
        .and_then(Quantity::from_scaled)
        .ok_or(RuntimeError::Overflow)
}

fn held(world: &World, account: AccountId, resource: ResourceId) -> Quantity {
    world
        .economy()
        .accounts
        .get(&account)
        .and_then(|account| account.balances.get(&resource))
        .map_or(Quantity::ZERO, |balance| balance.available)
}

/// What one office did in a tax turn.
#[derive(Default)]
struct Collected {
    wages: Quantity,
    levied: Quantity,
    collected: Quantity,
    spent: Quantity,
    taxpayers: u64,
    blocked: u64,
}

/// The tax turn. Returns what each employer was paid as a subsidy.
fn run_tax(
    c: &mut Canonical,
    tick: Tick,
    config: &RegimeConfig,
    rule: &TaxRule,
) -> Result<BTreeMap<String, Quantity>, RuntimeError> {
    let resource = rule.resource;
    // Wages: what the table's employers paid residents since the last turn,
    // per site. The first turn of a newly declared tax reads its own period.
    let mark = c.regime_marks.get(TAX_MARK).copied();
    let since = tick.get().saturating_sub(config.period_ticks);
    let mut seen = mark.unwrap_or(0);
    let mut wages = BTreeMap::<AccountId, Quantity>::new();
    {
        let economy = c.world.economy();
        let payers: BTreeSet<AccountId> = config
            .employers
            .iter()
            .filter(|employer| employer.resource == resource)
            .map(|employer| employer.account)
            .collect();
        for row in &economy.ledger {
            if mark.is_some_and(|mark| row.id.0 <= mark) {
                continue;
            }
            seen = seen.max(row.id.0);
            if mark.is_none() && row.tick.get() <= since {
                continue;
            }
            if let (Some(from), Some(to)) = (row.from, row.to)
                && row.resource == resource
                && payers.contains(&from)
                && economy
                    .accounts
                    .get(&to)
                    .is_some_and(|account| matches!(account.owner, AccountOwner::Person(_)))
            {
                let paid = wages.entry(to).or_insert(Quantity::ZERO);
                *paid = add(*paid, row.quantity)?;
            }
        }
    }
    c.regime_marks.insert(TAX_MARK.into(), seen);
    let mut subsidies = BTreeMap::new();
    let mut total = Collected::default();
    let mut offices = Vec::new();
    let mut active = false;
    for office in &rule.offices {
        let (did, done) = run_office(c, tick, config, rule, *office, &wages, &mut subsidies)?;
        active |= did;
        total.wages = add(total.wages, done.wages)?;
        total.levied = add(total.levied, done.levied)?;
        total.collected = add(total.collected, done.collected)?;
        total.spent = add(total.spent, done.spent)?;
        total.taxpayers += done.taxpayers;
        total.blocked += done.blocked;
        offices.push(json!({
            "office": office,
            "wages": done.wages,
            "levied": done.levied,
            "collected": done.collected,
            "spent": done.spent,
        }));
    }
    if !active {
        return Ok(subsidies);
    }
    let mut owed = Quantity::ZERO;
    for debt in c.world.obligations() {
        if debt.terms.kind == ObligationKind::Tax
            && rule.offices.contains(&debt.terms.creditor)
            && matches!(
                debt.status,
                ObligationStatus::Open | ObligationStatus::Defaulted
            )
        {
            let now = c.world.obligation_owed(debt.id, tick)?;
            owed = add(owed, add(now.principal, now.interest)?)?;
        }
    }
    emit(
        c,
        EventSpec {
            kind: "regime_tax",
            actor: None,
            causes: vec![],
            rule: REGIME_RULE,
            inputs: json!({
                "config_version": config.version,
                "rate_ppm": rule.rate_ppm,
                "wages": total.wages,
                "levied": total.levied,
                "taxpayers": total.taxpayers,
                "collected": total.collected,
                "owed": owed,
                "spending": rule.spending,
                "spent": total.spent,
                "blocked": total.blocked,
                "offices": offices,
                "ledger_mark": seen,
            }),
            effects: vec![],
            reason: ReasonCode::Applied,
            message: "The authority levies the tax on wages".into(),
        },
    )?;
    Ok(subsidies)
}

/// One office's part of the turn: impose on the wages paid at its site,
/// collect, and spend there. Returns whether it had anyone to deal with.
fn run_office(
    c: &mut Canonical,
    tick: Tick,
    config: &RegimeConfig,
    rule: &TaxRule,
    office: AccountId,
    wages: &BTreeMap<AccountId, Quantity>,
    subsidies: &mut BTreeMap<String, Quantity>,
) -> Result<(bool, Collected), RuntimeError> {
    let resource = rule.resource;
    let mut done = Collected::default();
    let (authority, site) = {
        let account = c
            .world
            .economy()
            .accounts
            .get(&office)
            .ok_or(RuntimeError::InvalidSnapshot)?;
        (account.owner, account.location)
    };
    let beside = |world: &World, account: AccountId| {
        world
            .economy()
            .accounts
            .get(&account)
            .filter(|held| held.location == site)
            .map(|held| held.owner)
    };
    // Open tax debts to this office, per debtor, oldest first.
    let mut debts = BTreeMap::<AccountId, Vec<ObligationId>>::new();
    for debt in c.world.obligations() {
        if debt.terms.kind == ObligationKind::Tax
            && debt.terms.creditor == office
            && debt.terms.resource == resource
            && matches!(
                debt.status,
                ObligationStatus::Open | ObligationStatus::Defaulted
            )
        {
            debts.entry(debt.terms.debtor).or_default().push(debt.id);
        }
    }
    let owners: BTreeMap<AccountId, AccountOwner> = wages
        .keys()
        .chain(debts.keys())
        .filter_map(|account| Some((*account, beside(&c.world, *account)?)))
        .collect();
    if owners.is_empty() {
        return Ok((false, done));
    }
    let input_id = |what: &str| format!("regime:tax:{}:{what}", tick.get());
    for (account, by) in &owners {
        // This period's levy joins the debts behind the older ones.
        if let Some(wage) = wages.get(account) {
            done.wages = add(done.wages, *wage)?;
            let due = i128::from(wage.scaled()) * i128::from(rule.rate_ppm) / 1_000_000;
            let due = floored(&c.world, resource, due)?;
            if due > Quantity::ZERO {
                let imposed = c.world.apply_obligation(ObligationInput {
                    input_id: input_id(&format!("impose:{}", account.0)),
                    observed_at: tick,
                    source: SOURCE.into(),
                    proof: REGIME_RULE.into(),
                    command: ObligationCommand::Impose {
                        by: authority,
                        terms: fde_core::world::ObligationTerms {
                            kind: ObligationKind::Tax,
                            debtor: *account,
                            creditor: office,
                            resource,
                            principal: due,
                            due_at: Tick::new(
                                tick.get()
                                    .checked_add(rule.due_after_ticks)
                                    .ok_or(RuntimeError::Overflow)?,
                            ),
                            interest: rule.interest,
                            index: None,
                            arrears: None,
                            cause: "tax on wages".into(),
                        },
                    },
                });
                match imposed {
                    Ok(receipt) => {
                        done.levied = add(done.levied, due)?;
                        done.taxpayers += 1;
                        debts.entry(*account).or_default().push(receipt.obligation);
                    }
                    Err(error) if is_fatal_scheduled(&error) => {
                        return Err(RuntimeError::World(error));
                    }
                    Err(_) => done.blocked += 1,
                }
            }
        }
        for id in debts
            .get(account)
            .into_iter()
            .flatten()
            .take(MAX_TAX_REPAYMENTS)
        {
            let available = held(&c.world, *account, resource);
            if available <= Quantity::ZERO {
                break;
            }
            let debt = c.world.obligation_owed(*id, tick)?;
            let amount = add(debt.principal, debt.interest)?.min(available);
            let receipt = c.world.apply_obligation(ObligationInput {
                input_id: input_id(&format!("pay:{}", id.0)),
                observed_at: tick,
                source: SOURCE.into(),
                proof: REGIME_RULE.into(),
                command: ObligationCommand::Pay {
                    by: *by,
                    obligation: *id,
                    amount,
                },
            });
            match receipt {
                Ok(receipt) => {
                    if let ObligationOutcome::Paid {
                        principal,
                        interest,
                    } = receipt.outcome
                    {
                        done.collected = add(done.collected, add(principal, interest)?)?;
                    } else {
                        break;
                    }
                }
                Err(error) if is_fatal_scheduled(&error) => {
                    return Err(RuntimeError::World(error));
                }
                Err(_) => {
                    done.blocked += 1;
                    break;
                }
            }
        }
    }
    // Spend what this turn collected, at this site; what cannot be divided
    // stays with the office.
    let mut shares: Vec<(AccountId, Quantity, Option<String>)> = Vec::new();
    match rule.spending {
        TaxSpending::Hold => {}
        TaxSpending::WageSubsidy => {
            let employers: Vec<&Employer> = config
                .employers
                .iter()
                .filter(|employer| {
                    employer.resource == resource && beside(&c.world, employer.account).is_some()
                })
                .collect();
            let payroll: i128 = employers
                .iter()
                .map(|employer| i128::from(employer.payroll_per_period.scaled()))
                .sum();
            for employer in employers {
                let share = i128::from(done.collected.scaled())
                    * i128::from(employer.payroll_per_period.scaled())
                    / payroll.max(1);
                shares.push((
                    employer.account,
                    floored(&c.world, resource, share)?,
                    Some(employer.id.clone()),
                ));
            }
        }
        TaxSpending::ResidentTransfer => {
            // One wallet per living resident: the first at this site that
            // holds the resource.
            let mut wallets = BTreeMap::<PersonId, AccountId>::new();
            for account in c.world.economy().accounts.values() {
                if let AccountOwner::Person(person) = account.owner
                    && account.location == site
                    && account.balances.contains_key(&resource)
                    && c.world
                        .people()
                        .get(&person)
                        .is_some_and(|resident| resident.life == fde_core::people::LifeState::Alive)
                {
                    wallets.entry(person).or_insert(account.id);
                }
            }
            let each = i128::from(done.collected.scaled()) / (wallets.len() as i128).max(1);
            let each = floored(&c.world, resource, each)?;
            shares.extend(wallets.into_values().map(|wallet| (wallet, each, None)));
        }
    }
    for (to, share, employer) in shares {
        if share <= Quantity::ZERO {
            continue;
        }
        match c.world.transfer_resource(office, to, resource, share) {
            Ok(_) => {
                done.spent = add(done.spent, share)?;
                if let Some(id) = employer {
                    subsidies.insert(id, share);
                }
            }
            Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
            Err(_) => done.blocked += 1,
        }
    }
    Ok((true, done))
}
