//! The arbitration rules as pure functions: the order of the units of a tick
//! and the division of a share group (contract K2 and K3 of
//! `docs/simul-tick-contract.md`).
//!
//! Nothing here holds state, reads input order, uses floats, hashing or I/O.
//! Arithmetic is checked; an overflow is a typed [`ArbitrationError`].

use crate::assets::AssetId;
use crate::draw::{DrawKey, domain, draw};
use crate::economy::AccountId;
use crate::world::ServiceId;
use fde_types::{PersonId, ResourceId};

mod resolver;
pub use resolver::{
    Alternative, Body, Entry, Group, GroupMember, Limits, Outcome, Reason, Resolution, resolve,
};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// How part 4 of the order is chosen for the whole tick (ADR-0003).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// The draw everywhere; no share groups.
    SeededPriority,
    /// No draw; the key decides, its subjects before its origin.
    StableIdOrder,
    /// The host's rank where given, the draw elsewhere.
    HostPriority,
    /// Share groups on; the draw everywhere.
    ProRata,
    /// The host's rank where given, share groups on, the draw elsewhere.
    #[default]
    ByKindOfResource,
}

/// Whether share groups are formed in `mode`.
pub fn shares_enabled(mode: Mode) -> bool {
    matches!(mode, Mode::ProRata | Mode::ByKindOfResource)
}

/// The unique key of a unit: (rule, origin, subjects, occurrence).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct UnitKey {
    /// The rule that made the unit.
    pub rule: u32,
    /// The origin of the unit.
    pub origin: u64,
    /// The subjects, in the rule's canonical order.
    pub subjects: Vec<u64>,
    /// The occurrence, from canonical records.
    pub occurrence: u64,
}

/// A unit of the tick to be ordered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit {
    /// The phase.
    pub phase: u16,
    /// The subphase inside the phase.
    pub subphase: u16,
    /// A follow-up comes before a regular unit.
    pub follow_up: bool,
    /// The rule's own priority, lexicographic, lower first; empty for most.
    pub priority: Vec<i64>,
    /// The host's rank, if the host gives one for this unit.
    pub host_rank: Option<u64>,
    /// The unit's unique key.
    pub key: UnitKey,
}

/// A member of a share group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    /// The member's key.
    pub key: UnitKey,
    /// What it is owed, in lots.
    pub demand_lots: u64,
}

/// One scarce thing that can be claimed (the table of contract K2). Only the
/// things an action needs are here yet; the regime's are added with its
/// families.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Thing {
    /// Balance of a resource in an account, in scaled units.
    Balance {
        /// The account debited.
        account: AccountId,
        /// The resource.
        resource: ResourceId,
    },
    /// The amount left of a payer's declared wage allowance, in scaled units.
    WageAmount {
        /// The payer's account.
        payer: AccountId,
        /// The resource.
        resource: ResourceId,
    },
    /// The payouts left of a payer's declared wage allowance.
    WagePayouts {
        /// The payer's account.
        payer: AccountId,
        /// The resource.
        resource: ResourceId,
    },
    /// A named person's time from this tick on: one use.
    PersonTime {
        /// The person.
        person: PersonId,
    },
    /// The one personal action a person has in a tick.
    PersonalAction {
        /// The person.
        person: PersonId,
    },
    /// One use of a service's quota of the tick.
    ServiceUse {
        /// The service.
        service: ServiceId,
    },
    /// One of the places a service has at the same time.
    ServiceConcurrent {
        /// The service.
        service: ServiceId,
    },
    /// One place of a facility, shared by the services that use it.
    FacilityPlace {
        /// The facility.
        facility: AssetId,
    },
}

/// An amount of one thing an alternative needs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Claim {
    /// The thing.
    pub thing: Thing,
    /// How much of it, in the thing's own unit.
    pub amount: u64,
}

/// A claim on any `count` of the candidates that are free, taken in the
/// order given. Which were taken is part of the admission. The candidates are
/// distinct binary things (a person's time, a place): each is taken at most
/// once, one use of each, and a pool that repeats a candidate is refused. The
/// greedy choice in the configured order is the rule; nothing is searched.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pool {
    /// The things that may serve, in the order of preference.
    pub candidates: Vec<Thing>,
    /// How many are needed, one use of each.
    pub count: u32,
}

/// All that one alternative needs. It is admitted with the whole of it or
/// not at all.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bundle {
    /// The claims, one a thing, in the order of the things.
    pub claims: Vec<Claim>,
    /// The pools.
    pub pools: Vec<Pool>,
    /// The people who must still be able to act when the unit is reached.
    pub requires: Vec<PersonId>,
}

/// A reason arbitration could not produce a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArbitrationError {
    /// Two units (or members) have the same key.
    DuplicateKey,
    /// In one phase some units have a host rank and some do not, whatever
    /// their class or subphase.
    MixedHostRank {
        /// The phase.
        phase: u16,
        /// The subphase of the first unit without a rank.
        subphase: u16,
    },
    /// Two units of one phase have the same host rank, in whatever class or
    /// subphase.
    RepeatedHostRank {
        /// The phase.
        phase: u16,
        /// The subphase of the second unit with this rank.
        subphase: u16,
        /// The repeated rank.
        rank: u64,
    },
    /// A host rank was given under a mode that uses none.
    HostRankNotUsed {
        /// The mode.
        mode: Mode,
    },
    /// Checked arithmetic overflowed.
    Overflow,
    /// The division of a share group left lots that nobody could take. This
    /// cannot happen for valid input; it is reported rather than hidden.
    /// Also a share group whose lot is nothing, or whose members' private
    /// claims touch each other.
    Inconsistent,
    /// A share group was given under a mode that forms none.
    GroupNotAllowed {
        /// The mode.
        mode: Mode,
    },
    /// A share group has no member. It would count for nothing against the
    /// host's limits, so it is refused.
    EmptyGroup,
    /// A member of a share group has a private claim on the thing the group
    /// divides. Not supported: the group alone spends that thing.
    GroupPrivateClaimOnSharedThing,
    /// Two members of a share group have a private claim on one thing. Not
    /// supported: units that take of one thing belong in the order of the
    /// tick, each on its own.
    GroupPrivateOverlap,
    /// A member of a share group has a private pool. Not supported yet.
    GroupPrivatePools,
    /// A pool names one candidate twice. A pool's candidates are distinct
    /// binary things, each taken at most once.
    RepeatedPoolCandidate,
    /// The tick has more proposals or alternatives than the host's limit.
    /// Nothing is cut short: the tick is refused.
    OverLimit {
        /// The proposals of the tick, a group counting as its members.
        proposals: usize,
        /// The alternatives of the tick, one a group member.
        alternatives: usize,
    },
}

impl std::fmt::Display for ArbitrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ArbitrationError {}

/// Version of the construction of [`unit_entity`]. Changing it changes every
/// drawn order.
pub const ENTITY_VERSION: u64 = 1;

const GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

/// The 64-bit finalizer (splitmix64), the same function the draw uses.
fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The 64-bit entity number the draws use for a unit's key.
///
/// State starts at `mix64(GAMMA ^ ENTITY_VERSION)`; each field is absorbed as
/// `state = mix64(state + GAMMA ^ field)` (wrapping, as in the draw), in this
/// order: rule, origin, the number of subjects, each subject in order,
/// occurrence. The length prefix keeps (subjects, occurrence) boundaries
/// apart.
pub fn unit_entity(key: &UnitKey) -> u64 {
    let mut state = mix64(GAMMA ^ ENTITY_VERSION);
    let mut absorb = |field: u64| {
        state = mix64(state.wrapping_add(GAMMA) ^ field);
    };
    absorb(u64::from(key.rule));
    absorb(key.origin);
    absorb(key.subjects.len() as u64);
    for s in &key.subjects {
        absorb(*s);
    }
    absorb(key.occurrence);
    state
}

/// The one number holding phase and subphase: `phase * 65536 + subphase`.
/// It is the draw's "alternative" for part 4.
pub fn phase_alternative(phase: u16, subphase: u16) -> u64 {
    (u64::from(phase) << 16) | u64::from(subphase)
}

fn arbitration_draw(seed: u64, tick: u64, unit: &Unit) -> u64 {
    draw(DrawKey {
        seed,
        tick,
        domain: domain::ARBITRATION,
        entity: unit_entity(&unit.key),
        alternative: phase_alternative(unit.phase, unit.subphase),
        round: 0,
        draw: 0,
        attempt: 0,
    })
}

fn has_duplicates<T: Ord>(mut v: Vec<T>) -> bool {
    v.sort_unstable();
    v.windows(2).any(|w| w[0] == w[1])
}

/// The indices of `units` in the order of the tick.
///
/// Parts, in turn: phase and subphase; class (follow-up first); the rule's
/// priority (lexicographic, lower first); part 4 by `mode`; the key
/// (rule, origin, subjects, occurrence). Part 4 under `StableIdOrder`
/// compares subjects, then origin; under `HostPriority` and `ByKindOfResource`
/// the host rank where every unit of the phase has one and the draw where none
/// has; under the other modes the draw. Equal draws fall
/// to the key. The result does not depend on the order of `units`.
pub fn order_units(
    mode: Mode,
    seed: u64,
    tick: u64,
    units: &[Unit],
) -> Result<Vec<usize>, ArbitrationError> {
    if has_duplicates(units.iter().map(|u| &u.key).collect()) {
        return Err(ArbitrationError::DuplicateKey);
    }
    let uses_rank = matches!(mode, Mode::HostPriority | Mode::ByKindOfResource);
    if !uses_rank && units.iter().any(|u| u.host_rank.is_some()) {
        return Err(ArbitrationError::HostRankNotUsed { mode });
    }
    if uses_rank {
        // Contract K2: the rank is required for every unit of the phases it
        // names, complete and without repeats, across classes, subphases
        // and priorities. A phase where no unit has a rank is drawn.
        let mut rows: Vec<(u16, u16, Option<u64>)> = units
            .iter()
            .map(|u| (u.phase, u.subphase, u.host_rank))
            .collect();
        rows.sort_unstable();
        for phase_rows in rows.chunk_by(|a, b| a.0 == b.0) {
            let given = phase_rows.iter().filter(|r| r.2.is_some()).count();
            if given != 0 && given != phase_rows.len() {
                // The first unit without a rank names the subphase.
                let subphase = phase_rows
                    .iter()
                    .find(|r| r.2.is_none())
                    .map_or(phase_rows[0].1, |r| r.1);
                return Err(ArbitrationError::MixedHostRank {
                    phase: phase_rows[0].0,
                    subphase,
                });
            }
        }
        let mut ranked: Vec<(u16, u64, u16)> = rows
            .iter()
            .filter_map(|r| r.2.map(|rank| (r.0, rank, r.1)))
            .collect();
        ranked.sort_unstable();
        for w in ranked.windows(2) {
            if (w[0].0, w[0].1) == (w[1].0, w[1].1) {
                return Err(ArbitrationError::RepeatedHostRank {
                    phase: w[1].0,
                    subphase: w[1].2,
                    rank: w[1].1,
                });
            }
        }
    }
    let draws: Vec<u64> = units
        .iter()
        .map(|u| match mode {
            Mode::StableIdOrder => 0,
            _ => arbitration_draw(seed, tick, u),
        })
        .collect();
    let mut order: Vec<usize> = (0..units.len()).collect();
    order.sort_by(|&a, &b| {
        let (ua, ub) = (&units[a], &units[b]);
        ua.phase
            .cmp(&ub.phase)
            .then(ua.subphase.cmp(&ub.subphase))
            // `true` (follow-up) first.
            .then(ub.follow_up.cmp(&ua.follow_up))
            .then_with(|| ua.priority.cmp(&ub.priority))
            .then_with(|| part4(mode, ua, ub, draws[a], draws[b]))
            .then_with(|| ua.key.cmp(&ub.key))
    });
    Ok(order)
}

fn part4(mode: Mode, a: &Unit, b: &Unit, da: u64, db: u64) -> Ordering {
    match mode {
        Mode::StableIdOrder => a
            .key
            .subjects
            .cmp(&b.key.subjects)
            .then(a.key.origin.cmp(&b.key.origin)),
        Mode::HostPriority | Mode::ByKindOfResource => match (a.host_rank, b.host_rank) {
            (Some(x), Some(y)) => x.cmp(&y),
            // Validated: a mix cannot occur inside one phase.
            _ => da.cmp(&db),
        },
        Mode::SeededPriority | Mode::ProRata => da.cmp(&db),
    }
}

/// Divide `supply_lots` among `members` (steps 2 to 5 of "How a group
/// divides"). Grants come back in the order of `members`.
///
/// The amount to grant is `min(supply, total demand)`; each member first gets
/// `floor(amount * demand / total)`; the lots left go one each to members not
/// yet satisfied by largest remainder, ties by the draw (domain `REMAINDER`,
/// entity from [`unit_entity`], alternative 0, round 0), then by key.
pub fn divide_shares(
    seed: u64,
    tick: u64,
    supply_lots: u64,
    members: &[Member],
) -> Result<Vec<u64>, ArbitrationError> {
    if has_duplicates(members.iter().map(|m| &m.key).collect()) {
        return Err(ArbitrationError::DuplicateKey);
    }
    let mut total: u128 = 0;
    for m in members {
        total = total
            .checked_add(u128::from(m.demand_lots))
            .ok_or(ArbitrationError::Overflow)?;
    }
    if total == 0 {
        return Ok(vec![0; members.len()]);
    }
    let amount = u128::from(supply_lots).min(total);
    let mut grants = vec![0u64; members.len()];
    let mut remainders = vec![0u128; members.len()];
    let mut granted: u128 = 0;
    for (i, m) in members.iter().enumerate() {
        let product = amount
            .checked_mul(u128::from(m.demand_lots))
            .ok_or(ArbitrationError::Overflow)?;
        let whole = product / total;
        // whole <= demand <= u64::MAX because amount <= total.
        grants[i] = u64::try_from(whole).map_err(|_| ArbitrationError::Overflow)?;
        remainders[i] = product % total;
        granted = granted
            .checked_add(whole)
            .ok_or(ArbitrationError::Overflow)?;
    }
    let mut left = amount
        .checked_sub(granted)
        .ok_or(ArbitrationError::Inconsistent)?;
    if left > 0 {
        let draws: Vec<u64> = members
            .iter()
            .map(|m| {
                draw(DrawKey {
                    seed,
                    tick,
                    domain: domain::REMAINDER,
                    entity: unit_entity(&m.key),
                    alternative: 0,
                    round: 0,
                    draw: 0,
                    attempt: 0,
                })
            })
            .collect();
        let mut candidates: Vec<usize> = (0..members.len())
            .filter(|&i| grants[i] < members[i].demand_lots)
            .collect();
        candidates.sort_by(|&a, &b| {
            remainders[b]
                .cmp(&remainders[a])
                .then(draws[a].cmp(&draws[b]))
                .then_with(|| members[a].key.cmp(&members[b].key))
        });
        for i in candidates {
            if left == 0 {
                break;
            }
            grants[i] = grants[i].checked_add(1).ok_or(ArbitrationError::Overflow)?;
            left -= 1;
        }
        if left != 0 {
            return Err(ArbitrationError::Inconsistent);
        }
    }
    Ok(grants)
}
