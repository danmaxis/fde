//! Life inside a custody: what a recovery table may declare beyond the term.
//! Every rule here is optional, bounded and part of the versioned scenario
//! configuration; none of it is an invariant of the world.
use std::collections::BTreeMap;

use fde_core::economy::{AccountId, RecipeId};
use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

use crate::regime::{GrudgeHarm, LeaderGate};

const MAX_TICKS: u64 = 1_000_000;

fn is_zero(value: &u32) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// An injury of `severity` (1 to 100) that heals after `heal_ticks`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hurt {
    pub severity: u8,
    pub heal_ticks: u64,
}

impl Hurt {
    pub(crate) fn is_valid(&self) -> bool {
        (1..=100).contains(&self.severity) && (1..=MAX_TICKS).contains(&self.heal_ticks)
    }
}

/// Resisting is a draw from the run's seed. The chance of getting away is
/// `chance` percent less `per_officer` for each member of the executor fit
/// to take them. Getting away, they are not taken for the rule's delay and
/// then it is tried again, `tries` times at most; the time away is added
/// to the custody. Failing, they are taken at once and may be injured.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResistDraw {
    pub chance: u8,
    #[serde(default)]
    pub per_officer: u8,
    pub tries: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub injury: Option<Hurt>,
}

impl ResistDraw {
    pub(crate) fn is_valid(&self) -> bool {
        self.chance <= 100
            && self.per_officer <= 100
            && (1..=100).contains(&self.tries)
            && self.injury.is_none_or(|hurt| hurt.is_valid())
    }
}

/// What a prisoner makes of the officers, as hostility from 0 to 100 kept
/// in the world. Being taken in, brought back, punished or attacked by an
/// officer adds the declared amount toward that officer; each regime
/// period inside lowers it by `fades`. From `at` on it is a grudge.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grudges {
    pub at: u8,
    #[serde(default)]
    pub taken_in: u8,
    #[serde(default)]
    pub brought_back: u8,
    #[serde(default)]
    pub punished: u8,
    #[serde(default)]
    pub attacked: u8,
    #[serde(default)]
    pub fades: u8,
}

impl Grudges {
    pub(crate) fn is_valid(&self) -> bool {
        (1..=100).contains(&self.at)
            && [
                self.taken_in,
                self.brought_back,
                self.punished,
                self.attacked,
                self.fades,
            ]
            .iter()
            .all(|amount| *amount <= 100)
    }
}

/// In a breakout somebody within `who` takes a guard along. The guard
/// guards nobody meanwhile and whoever goes after the captor needs
/// `slows_pursuit` ticks more. It ends when the captor is brought back,
/// after `free_after` ticks where declared, or by a ransom. A captor with a
/// grudge against the guard does to them what the table's grudge says
/// instead of letting them go.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuardHostage {
    pub who: LeaderGate,
    #[serde(default)]
    pub slows_pursuit: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_after: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ransom: Option<Ransom>,
    /// What the guard does by their own character.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<HostageOwn>,
}

/// What a guard held hostage does by their own character.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostageOwn {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escape: Option<OwnEscape>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fight: Option<OwnFight>,
    /// The hostility a guard who comes free holds toward the captor.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub resents: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harder: Option<Harder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leaves: Option<Leaves>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turned: Option<Turned>,
}

fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}

/// A guard within `who` gets away by a draw each period: `chance` in a
/// hundred, `per_period` more for each period held.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnEscape {
    pub who: LeaderGate,
    pub chance: u8,
    #[serde(default)]
    pub per_period: u8,
}

/// A guard within `who` fights the captor once: at `chance` in a hundred
/// the captor is hurt and the guard free, otherwise the guard is hurt.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnFight {
    pub who: LeaderGate,
    pub chance: u8,
    pub hurt: Hurt,
}

/// Somebody held again while a guard whose hostility toward them is `at`
/// or more serves the jailer is held `added_ticks` longer and, where
/// `solitary_ticks` is not zero, put in solitary for so long. Once a case.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Harder {
    pub at: u8,
    #[serde(default)]
    pub added_ticks: u64,
    #[serde(default)]
    pub solitary_ticks: u64,
}

/// A guard within `who` held `held_at_least` ticks leaves the jailer's
/// organization once free.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Leaves {
    pub who: LeaderGate,
    pub held_at_least: u64,
}

/// A guard within `who` held `after_ticks` by a captor who belongs to an
/// organization is sent back belonging to it in secret, with `loyalty` for
/// it and `main_cut` less for their own. What such a guard then does is
/// the table's rule for insiders; how they are found out is the regime's
/// rule for people of several organizations.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turned {
    pub who: LeaderGate,
    pub after_ticks: u64,
    pub loyalty: u8,
    #[serde(default)]
    pub main_cut: u8,
}

impl HostageOwn {
    pub(crate) fn is_valid(&self) -> bool {
        let ticks = |ticks: u64| ticks <= MAX_TICKS;
        self.escape
            .is_none_or(|rule| rule.who.is_valid() && rule.chance <= 100 && rule.per_period <= 100)
            && self.fight.is_none_or(|rule| {
                rule.who.is_valid() && rule.chance <= 100 && rule.hurt.is_valid()
            })
            && self.resents <= 100
            && self.harder.is_none_or(|rule| {
                (1..=100).contains(&rule.at)
                    && ticks(rule.added_ticks)
                    && ticks(rule.solitary_ticks)
                    && (rule.added_ticks > 0 || rule.solitary_ticks > 0)
            })
            && self
                .leaves
                .is_none_or(|rule| rule.who.is_valid() && ticks(rule.held_at_least))
            && self.turned.is_none_or(|rule| {
                rule.who.is_valid()
                    && (1..=MAX_TICKS).contains(&rule.after_ticks)
                    && (1..=100).contains(&rule.loyalty)
                    && rule.main_cut <= 100
            })
    }
}

/// The captor's organization, where they have one, asks `amount` of
/// `resource` of the jailer, paid between accounts of the two at one site.
/// Paid, the guard goes free. Unpaid `within_ticks`, the guard is injured.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ransom {
    pub resource: ResourceId,
    pub amount: Quantity,
    pub within_ticks: u64,
}

impl GuardHostage {
    pub(crate) fn is_valid(&self) -> bool {
        self.who.is_valid()
            && self.slows_pursuit <= MAX_TICKS
            && self
                .free_after
                .is_none_or(|ticks| (1..=MAX_TICKS).contains(&ticks))
            && self.ransom.is_none_or(|ransom| {
                ransom.amount > Quantity::ZERO && (1..=MAX_TICKS).contains(&ransom.within_ticks)
            })
            && self.own.is_none_or(|own| own.is_valid())
    }
}

/// How closely somebody is held, by their record in this custody.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecurityClass {
    /// Nothing on the record of this custody.
    Low,
    /// An incident, a find, a fight, solitary or work refused.
    Normal,
    /// An escape or an attempt, an attack on record, or custody for life.
    High,
}

/// The rules of life inside one table's custody.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inside {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contraband: Option<Contraband>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solitary: Option<Solitary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<PrisonWork>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unrest: Option<Unrest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tunnel: Option<Tunnel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub security: Option<Security>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parole: Option<Parole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gangs: Option<Gangs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insiders: Option<Insiders>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub places: Option<Places>,
    /// The jail's own account: what a search takes goes there, and a riot
    /// destroys part of what it holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<AccountId>,
}

/// Somebody within `who` held `after_ticks` has got hold of a tool. With
/// it the chance they reckon with is `chance_bonus` higher. The officers
/// search on every tick that is a multiple of `search_every`; a tool is
/// found by a draw at `find_chance` percent, taken away, and the custody is
/// `added_ticks` longer for it. After a find the time starts again.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contraband {
    pub who: LeaderGate,
    pub after_ticks: u64,
    #[serde(default)]
    pub chance_bonus: u8,
    pub search_every: u64,
    pub find_chance: u8,
    #[serde(default)]
    pub added_ticks: u64,
    /// Contraband is goods somebody brings, where declared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goods: Option<Smuggling>,
}

/// So much of a resource.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Good {
    pub resource: ResourceId,
    pub amount: Quantity,
}

/// Contraband as goods. Somebody free of the prisoner's organization who
/// keeps the good where the jail's account is hands it over there, from
/// their own account to the prisoner's. The `tool` handed over is their
/// tool; nobody without somebody to bring it has one. A search that finds
/// takes it to the jail's account; whoever holds the `bribe` there gives
/// it to the first officer fit to guard instead, and that search finds
/// nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Smuggling {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<Good>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bribe: Option<Good>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon: Option<Weapon>,
}

/// A weapon brought in like the tool. Whoever holds it hurts `harm` more
/// in a fight and kills `kill_chance` times in a hundred; their own
/// attempt to get out is `escape_bonus` likelier; a search that finds it
/// takes it to the jail's account and adds `added_ticks` to the term.
/// Whoever beats its holder in a fight takes it, and its holder hands it
/// to a fellow member who meets them before their term ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weapon {
    pub good: Good,
    #[serde(default)]
    pub harm: u8,
    #[serde(default)]
    pub kill_chance: u8,
    #[serde(default)]
    pub escape_bonus: u8,
    #[serde(default)]
    pub added_ticks: u64,
}

/// Solitary for `ticks` after the declared kinds of trouble. In solitary
/// nobody attempts anything, digs, works, fights, takes part in a breakout
/// or counts among the crowd; having been there is not good conduct.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Solitary {
    pub ticks: u64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub for_misconduct: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub for_failed_escape: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub for_contraband: bool,
}

/// Somebody held over a debt for a term works inside: each regime period
/// the organization that owns `employer` pays `wage` into their wallet and
/// `share_ppm` of it goes on to the debt. Somebody within `refuses` will
/// not, which is not good conduct.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrisonWork {
    pub employer: AccountId,
    pub wage: Quantity,
    pub share_ppm: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refuses: Option<LeaderGate>,
    /// The work is production at the employer's account, where declared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workshop: Option<Workshop>,
}

/// Each period of work runs `recipe` once at the employer's account for
/// `quantity` of its output with `labor`: what it needs is used up there
/// and the goods come out there. Where it cannot run nobody works and
/// nobody is paid.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workshop {
    pub recipe: RecipeId,
    pub quantity: Quantity,
    pub labor: Quantity,
}

/// The unrest of a jail. Each regime period it rises by `per_over` for
/// each person held beyond `per_guard` for each officer fit to guard and
/// by `per_hungry` for each person held whose satiety is below
/// `hungry_below`, and falls by `calm`. Each punishment adds
/// `per_punishment`. At `riot_at` the jail riots: every officer fit to
/// guard is injured where the table declares violence, everybody held who
/// may still escape gets out, and the unrest starts again from nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unrest {
    pub per_guard: u32,
    #[serde(default)]
    pub per_over: u32,
    #[serde(default)]
    pub per_punishment: u32,
    #[serde(default)]
    pub per_hungry: u32,
    #[serde(default)]
    pub hungry_below: u16,
    #[serde(default)]
    pub calm: u32,
    pub riot_at: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage: Option<RiotDamage>,
}

/// What a riot does besides: `goods_ppm` of everything in the jail's
/// account is destroyed, `places` are wrecked (and count as missing when
/// the jail reckons how crowded it is) until repaired, the court's records
/// burn at `records_chance` in a hundred, and each one inside is killed at
/// `kill_chance` or else hurt at `hurt_chance` by somebody else inside.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RiotDamage {
    #[serde(default)]
    pub goods_ppm: u32,
    /// Of what is lost, the share the rioters carry off instead of
    /// destroying: it is in what they keep there until a search finds it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub looted_ppm: u32,
    #[serde(default)]
    pub places: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repair: Option<Repair>,
    #[serde(default)]
    pub records_chance: u8,
    #[serde(default)]
    pub hurt_chance: u8,
    #[serde(default)]
    pub kill_chance: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hurt: Option<Hurt>,
}

/// One wrecked place is mended for `amount` of `resource` from the jail's
/// account, used up when the work starts, `ticks` later.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repair {
    pub resource: ResourceId,
    pub amount: Quantity,
    pub ticks: u64,
}

/// Somebody with a tool digs. After `dig_ticks` of it they are out with no
/// draw, and up to `with` others held there who may still escape go with
/// them. A search finds a tunnel under way by a draw at `find_chance`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tunnel {
    pub dig_ticks: u64,
    pub find_chance: u8,
    #[serde(default)]
    pub with: u32,
}

/// What the class somebody is held in means: somebody of high security
/// counts as `high_counts` people among those held for each officer, and
/// work and parole are for the classes up to the declared one.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Security {
    pub high_counts: u32,
    pub work_up_to: SecurityClass,
    pub parole_up_to: SecurityClass,
}

/// After `after_ppm` of the term the court hears the prisoner once.
/// Nothing on the record of this custody, they go free early. Until the
/// term would have ended they are on parole: a new case against them or a
/// new offence of theirs on record brings them back for the rest.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parole {
    pub after_ppm: u32,
}

/// Members of one organization held together back each other: each other
/// member adds `chance_per_member` to the chance they reckon with, up to
/// `max_bonus`, and when one gets away the others who may still escape go
/// along. Members of organizations hostile to each other fight every
/// `fight_every` ticks: the one attacked is hurt as `fight` says and the
/// attacker's custody is `added_ticks` longer.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gangs {
    #[serde(default)]
    pub chance_per_member: u8,
    #[serde(default)]
    pub max_bonus: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fight_every: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fight: Option<Hurt>,
    #[serde(default)]
    pub added_ticks: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joins: Option<GangJoin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forms: Option<GangForm>,
    /// A member of one organization may come to belong to another held
    /// with them besides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<Second>,
}

/// Belonging to a second organization inside. Somebody within `who` who
/// is a member of one joins, besides, the other organization with most
/// members held with them, `at_least` so many: in secret where they are
/// within `secret`, or else openly, which is taken only `open_chance`
/// times in a hundred and makes those who work beside them think
/// `open_cost` less of them. They are `loyalty` loyal to it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Second {
    pub who: LeaderGate,
    pub at_least: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<LeaderGate>,
    pub open_chance: u8,
    #[serde(default)]
    pub open_cost: u8,
    pub loyalty: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recruit: Option<Recruit>,
}

/// A member of an organization hostile to theirs, held with them,
/// approaches somebody whose loyalty to their own is at most `below` or
/// whom one of their own attacked. Within `accepts` they take it up and
/// are that organization's in secret; otherwise they report it. Once a
/// custody.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recruit {
    pub below: u8,
    pub accepts: LeaderGate,
    /// What follows a report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reported: Option<Reported>,
}

/// What follows somebody reporting a rival's approach: those who work
/// beside them think `trusted` more of their loyalty; their organization
/// holds `hostility` more against the rival's; one of theirs held with
/// whoever approached beats them (`beaten`); and the jail puts whoever
/// approached in solitary for so many ticks, where there is room.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reported {
    #[serde(default)]
    pub trusted: u8,
    #[serde(default)]
    pub hostility: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beaten: Option<Hurt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solitary: Option<u64>,
}

/// Somebody held who belongs nowhere joins the organization with most
/// members held with them, where it has `at_least` of them there: by being
/// within `who`, or, where `attacked`, once somebody attacked them since
/// they were taken. The membership is real and lasts.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GangJoin {
    pub who: LeaderGate,
    #[serde(default)]
    pub attacked: bool,
    pub at_least: u32,
    /// What they feel for it from the start, 0 to 100; absent, the
    /// ordinary full.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loyalty: Option<u8>,
}

/// `at_least` people within `who` who belong nowhere, held together, found
/// an organization of their own.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GangForm {
    pub who: LeaderGate,
    pub at_least: u32,
    /// How hostile the new organization is, from the start, to each
    /// gang founded inside before it that still exists; 0 is not at all.
    #[serde(default)]
    pub rival: u8,
}

/// The inside of a jail: `blocks` of `block_places` each, a solitary block
/// of `solitary_places`, and the routine of the day. Somebody taken in is
/// given the emptier block. A search is of one block, in turn. People meet
/// only in their block or where the routine brings everybody together.
/// While the solitary block is full nobody else is put there.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Places {
    pub blocks: u32,
    pub block_places: u32,
    #[serde(default)]
    pub solitary_places: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine: Option<Routine>,
}

/// A day of `day_ticks`: the hours in the yard and the hours of work, each
/// from a tick of the day up to another; everybody is locked in otherwise.
/// In the yard and at work everybody meets. Work is for the hours of work
/// where there are any, and digging for when they are locked in.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Routine {
    pub day_ticks: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yard: Option<(u64, u64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<(u64, u64)>,
}

/// Where the routine has everybody at a tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Hour {
    Locked,
    Yard,
    Work,
}

impl Places {
    pub(crate) fn is_valid(&self) -> bool {
        (1..=64).contains(&self.blocks)
            && (1..=10_000).contains(&self.block_places)
            && self.solitary_places <= 10_000
            && self.routine.is_none_or(|routine| {
                let within = |hours: Option<(u64, u64)>| {
                    hours.is_none_or(|(from, until)| from < until && until <= routine.day_ticks)
                };
                (1..=MAX_TICKS).contains(&routine.day_ticks)
                    && within(routine.yard)
                    && within(routine.work)
                    && routine
                        .yard
                        .zip(routine.work)
                        .is_none_or(|(yard, work)| yard.1 <= work.0 || work.1 <= yard.0)
            })
    }

    /// The hour at `tick`; none where the jail keeps no routine.
    pub(crate) fn hour(&self, tick: Tick) -> Option<Hour> {
        let routine = self.routine?;
        let at = tick.get() % routine.day_ticks;
        let during = |hours: Option<(u64, u64)>| {
            hours.is_some_and(|(from, until)| (from..until).contains(&at))
        };
        Some(if during(routine.yard) {
            Hour::Yard
        } else if during(routine.work) {
            Hour::Work
        } else {
            Hour::Locked
        })
    }

    /// Whether everybody meets at `tick`.
    pub(crate) fn mixes(&self, tick: Tick) -> bool {
        matches!(self.hour(tick), Some(Hour::Yard | Hour::Work))
    }
}

impl Inside {
    pub(crate) fn is_valid(&self) -> bool {
        if !self.places.is_none_or(|places| places.is_valid()) {
            return false;
        }
        let good = |good: Option<Good>| good.is_none_or(|good| good.amount > Quantity::ZERO);
        // Goods have somewhere to go, and are something.
        if !self
            .contraband
            .and_then(|rule| rule.goods)
            .is_none_or(|goods| {
                self.store.is_some()
                    && (goods.tool.is_some() || goods.bribe.is_some() || goods.weapon.is_some())
                    && good(goods.tool)
                    && good(goods.bribe)
                    && goods.weapon.is_none_or(|weapon| {
                        good(Some(weapon.good))
                            && weapon.harm <= 100
                            && weapon.kill_chance <= 100
                            && weapon.escape_bonus <= 100
                            && weapon.added_ticks <= MAX_TICKS
                    })
            })
        {
            return false;
        }
        if !self
            .work
            .and_then(|rule| rule.workshop)
            .is_none_or(|shop| shop.quantity > Quantity::ZERO && shop.labor >= Quantity::ZERO)
        {
            return false;
        }
        if !self
            .unrest
            .and_then(|rule| rule.damage)
            .is_none_or(|damage| {
                damage.goods_ppm <= 1_000_000
                    && damage.looted_ppm <= 1_000_000
                    && damage.places <= 10_000
                    && damage.records_chance <= 100
                    && damage.hurt_chance <= 100
                    && damage.kill_chance <= 100
                    && damage.hurt.is_none_or(|hurt| hurt.is_valid())
                    && (damage.hurt_chance == 0 || damage.hurt.is_some())
                    && ((damage.goods_ppm == 0 && damage.repair.is_none()) || self.store.is_some())
                    && damage.repair.is_none_or(|repair| {
                        repair.amount > Quantity::ZERO && (1..=MAX_TICKS).contains(&repair.ticks)
                    })
            })
        {
            return false;
        }
        let percent = |value: u8| value <= 100;
        self.contraband.is_none_or(|rule| {
            rule.who.is_valid()
                && rule.after_ticks <= MAX_TICKS
                && percent(rule.chance_bonus)
                && (1..=MAX_TICKS).contains(&rule.search_every)
                && percent(rule.find_chance)
                && rule.added_ticks <= MAX_TICKS
        }) && self.solitary.is_none_or(|rule| {
            (1..=MAX_TICKS).contains(&rule.ticks)
                && (rule.for_misconduct || rule.for_failed_escape || rule.for_contraband)
        }) && self.work.is_none_or(|rule| {
            rule.wage > Quantity::ZERO
                && rule.share_ppm <= 1_000_000
                && rule.refuses.is_none_or(|who| who.is_valid())
        }) && self.unrest.is_none_or(|rule| {
            (1..=100_000).contains(&rule.per_guard)
                && (1..=1_000_000).contains(&rule.riot_at)
                && [
                    rule.per_over,
                    rule.per_punishment,
                    rule.per_hungry,
                    rule.calm,
                ]
                .iter()
                .all(|amount| *amount <= 1_000_000)
                && (rule.per_over > 0 || rule.per_punishment > 0 || rule.per_hungry > 0)
                && rule.hungry_below <= 100
        }) && self.tunnel.is_none_or(|rule| {
            // Nobody digs without a tool.
            self.contraband.is_some()
                && (1..=MAX_TICKS).contains(&rule.dig_ticks)
                && percent(rule.find_chance)
                && rule.with <= 1_000
        }) && self
            .security
            .is_none_or(|rule| (1..=1_000).contains(&rule.high_counts))
            && self
                .parole
                .is_none_or(|rule| (1..=999_999).contains(&rule.after_ppm))
            && self.gangs.is_none_or(|rule| {
                percent(rule.chance_per_member)
                    && percent(rule.max_bonus)
                    && rule.added_ticks <= MAX_TICKS
                    && rule
                        .fight_every
                        .is_none_or(|every| (1..=MAX_TICKS).contains(&every))
                    && rule.fight.is_none_or(|hurt| hurt.is_valid())
                    // A fight has a time and a harm, or there is none.
                    && rule.fight_every.is_some() == rule.fight.is_some()
                    && (rule.fight.is_some()
                        || rule.chance_per_member > 0
                        || rule.joins.is_some()
                        || rule.forms.is_some()
                        || rule.second.is_some())
                    && rule
                        .joins
                        .is_none_or(|rule| rule.who.is_valid() && (1..=1_000).contains(&rule.at_least))
                    && rule
                        .joins
                        .and_then(|rule| rule.loyalty)
                        .is_none_or(|loyalty| loyalty <= 100)
                    && rule
                        .forms
                        .is_none_or(|rule| {
                            rule.who.is_valid()
                                && (2..=1_000).contains(&rule.at_least)
                                && rule.rival <= 100
                        })
                    && rule.second.is_none_or(|rule| {
                        rule.who.is_valid()
                            && (1..=1_000).contains(&rule.at_least)
                            && rule.secret.is_none_or(|who| who.is_valid())
                            && rule.open_chance <= 100
                            && rule.open_cost <= 100
                            && rule.loyalty <= 100
                            && rule
                                .recruit
                                .is_none_or(|rule| {
                                    rule.below <= 100
                                        && rule.accepts.is_valid()
                                        && rule.reported.is_none_or(|rule| {
                                            rule.trusted <= 100
                                                && rule.hostility <= 100
                                                && rule.beaten.is_none_or(|hurt| hurt.is_valid())
                                                && rule
                                                    .solitary
                                                    .is_none_or(|ticks| (1..=MAX_TICKS).contains(&ticks))
                                                // It declares something.
                                                && (rule.trusted > 0
                                                    || rule.hostility > 0
                                                    || rule.beaten.is_some()
                                                    || rule.solitary.is_some())
                                        })
                                })
                    })
            })
    }
}

/// What a jail has been through. Kept while anything is on it.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Jail {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unrest: u32,
    /// The tick its unrest was last reckoned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reckoned_at: Option<Tick>,
    /// The tick of its latest riot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub riot_at: Option<Tick>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub riots: u32,
    /// Places a riot wrecked that are not mended yet.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub wrecked: u32,
    /// A place is being mended until then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repair_until: Option<Tick>,
    /// Ways out others may still follow by: a finished tunnel, or a member
    /// of an organization who got away.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<Opening>,
    /// What each of the held carried off in a riot and still has.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub loot: BTreeMap<PersonId, BTreeMap<ResourceId, Quantity>>,
}

impl Jail {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A way out of a jail made at `tick` by `by`. It is open until the next
/// regime period has passed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Opening {
    pub tick: Tick,
    pub by: PersonId,
    /// How many more may follow; `None` for no bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub places: Option<u32>,
    /// Only for members of this organization, where set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organization: Option<OrganizationId>,
}

/// Per jailer.
pub type Jails = BTreeMap<OrganizationId, Jail>;

/// A guard held by somebody who broke out.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Captive {
    pub by: PersonId,
    pub since: Tick,
    pub jailer: OrganizationId,
    /// The case of the custody the captor broke out of.
    pub case: String,
    /// The terms in force when the guard was taken.
    pub rule: GuardHostage,
    /// The injury the table's violence does.
    pub hurt: Hurt,
    /// What a captor with a grudge does, and from what hostility it is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grudge: Option<GrudgeHarm>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grudge_at: Option<u8>,
    /// The ransom was asked.
    #[serde(default, skip_serializing_if = "is_false")]
    pub asked: bool,
    /// The ransom went unpaid and the guard was harmed for it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub harmed: bool,
    /// The guard fought the captor and lost.
    #[serde(default, skip_serializing_if = "is_false")]
    pub fought: bool,
}

/// Somebody expelled for belonging to another organization, with a trial
/// to come.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expulsion {
    pub from: OrganizationId,
    pub tick: Tick,
    pub court: OrganizationId,
    pub jurisdiction: String,
    pub term: u64,
    /// What they are tried for where it is not an expulsion: `plotter` or
    /// `deposed`, after a coup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
}

/// Somebody told the court who took protection money from them.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Squeeze {
    pub tick: Tick,
    /// The organization it was taken for, and who asked for it.
    pub organization: OrganizationId,
    pub by: PersonId,
    /// Whoever paid and told of it.
    pub payer: PersonId,
}

/// In the order they were told; the first is number 1.
pub type Squeezes = Vec<Squeeze>;

/// Per person expelled.
pub type Expulsions = BTreeMap<PersonId, Expulsion>;

/// A guard who belongs to a prisoner's organization besides and is more
/// loyal to it than to their own helps its members: they are
/// `chance_bonus` likelier to get away and, where `blind`, searches find
/// nothing of theirs. Each time it shows, fellow guards trust the insider
/// less, by the regime's rule for people of several organizations.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Insiders {
    #[serde(default)]
    pub blind: bool,
    #[serde(default)]
    pub chance_bonus: u8,
}

/// Per guard held.
pub type Captives = BTreeMap<PersonId, Captive>;

/// Somebody let go early, until the term would have ended.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParoleRecord {
    pub person: PersonId,
    pub granted: Tick,
    /// When the term would have ended.
    pub until: Tick,
    pub court: OrganizationId,
    pub jurisdiction: String,
    /// Revoked with so many ticks of the term left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<u64>,
}

/// Per case of the custody they were let go from.
pub type Paroles = BTreeMap<String, ParoleRecord>;
