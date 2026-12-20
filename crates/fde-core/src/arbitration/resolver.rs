//! The resolver of bundles (contract K3 of `docs/simul-tick-contract.md`):
//! one pass in the order of the tick. Pure: no state, no input order, no
//! floats, hashing or I/O; arithmetic is checked.

use super::{
    ArbitrationError, Bundle, Member, Mode, Thing, Unit, UnitKey, divide_shares, has_duplicates,
    order_units, shares_enabled,
};
use fde_types::PersonId;
use std::collections::{BTreeMap, BTreeSet};

/// One alternative of a proposal, as the resolver reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Alternative {
    /// What it needs.
    pub bundle: Bundle,
    /// The things of the bundle whose floor applies to this debit.
    pub floored: Vec<Thing>,
    /// The people who can no longer act once this is admitted.
    pub forbids: Vec<PersonId>,
}

/// A member of a share group, with what else it needs for itself alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupMember {
    /// The member's key.
    pub key: UnitKey,
    /// What it is owed, in lots.
    pub demand_lots: u64,
    /// Its own claims and requirements, which touch no other member's.
    pub private: Bundle,
}

/// A share group: its members divide the free lots of one thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// The thing divided. Its floor always applies.
    pub thing: Thing,
    /// The size of a lot, in the thing's unit.
    pub lot: u64,
    /// The members.
    pub members: Vec<GroupMember>,
}

/// What a unit is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// A proposal: its alternatives in its own ranking.
    Proposal(Vec<Alternative>),
    /// A share group.
    Group(Group),
}

/// One unit of the tick with what it asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its place in the order.
    pub unit: Unit,
    /// What it asks.
    pub body: Body,
}

/// The host's bound on the work of one tick. It refuses the tick and never
/// changes a result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most proposals, a group counting as its members.
    pub proposals: usize,
    /// The most alternatives, one a group member.
    pub alternatives: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            proposals: usize::MAX,
            alternatives: usize::MAX,
        }
    }
}

/// Why an alternative, or a group member, was not admitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// What was free at the start never covered the claim on this thing.
    ShortFromStart {
        /// The thing.
        thing: Thing,
    },
    /// What was free at the start covered it, and earlier units took it.
    Contended {
        /// The thing.
        thing: Thing,
        /// The units that took of it, in the order of the tick.
        by: Vec<UnitKey>,
    },
    /// The candidates free at the start were never enough for this pool.
    PoolShortFromStart {
        /// The pool's place in the bundle.
        pool: usize,
    },
    /// The pool had enough at the start, and earlier units took them.
    PoolContended {
        /// The pool's place in the bundle.
        pool: usize,
        /// The units that took its candidates or made them unable.
        by: Vec<UnitKey>,
    },
    /// Somebody the alternative needs cannot act.
    RequirementFalse {
        /// Who.
        person: PersonId,
        /// The admission that made it so; `None` if it was so from the start.
        by: Option<UnitKey>,
    },
    /// A group member whose share came to nothing.
    ZeroShare,
}

/// What became of one unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A proposal admitted with one alternative.
    Admitted {
        /// The alternative's place in the proposal's ranking.
        alternative: usize,
        /// For each pool of its bundle, the candidates taken.
        pools: Vec<Vec<Thing>>,
        /// The alternatives before it, each with why it was passed over.
        skipped: Vec<(usize, Reason)>,
    },
    /// A proposal none of whose alternatives passed.
    NotAdmitted {
        /// Every alternative, each with why it was passed over.
        skipped: Vec<(usize, Reason)>,
    },
    /// A share group: for each member in the order of the keys, the lots
    /// granted or why it has none.
    Group {
        /// The members.
        members: Vec<(UnitKey, Result<u64, Reason>)>,
    },
}

/// The result of arbitration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolution {
    /// The order of the tick, as indices of the entries.
    pub order: Vec<usize>,
    /// What became of each entry, in the order of the entries.
    pub outcomes: Vec<Outcome>,
    /// What is still free of every thing that was listed at the start.
    pub free: BTreeMap<Thing, u64>,
}

/// What admitting one bundle takes.
struct Take {
    debits: Vec<(Thing, u64)>,
    pools: Vec<Vec<Thing>>,
}

/// The state of one pass.
struct Pass<'a> {
    start: &'a BTreeMap<Thing, u64>,
    floors: &'a BTreeMap<Thing, u64>,
    unable_at_start: &'a BTreeSet<PersonId>,
    free: BTreeMap<Thing, u64>,
    /// Who cannot act, and the admission that made it so.
    unable: BTreeMap<PersonId, Option<UnitKey>>,
    /// The units that took of each thing, in the order of the tick.
    takers: BTreeMap<Thing, Vec<UnitKey>>,
}

impl Pass<'_> {
    fn unable(&self, person: PersonId) -> Option<Reason> {
        self.unable.get(&person).map(|by| Reason::RequirementFalse {
            person,
            by: by.clone(),
        })
    }

    /// Whether `bundle` fits what is free now, and what it would take.
    fn fit(&self, bundle: &Bundle, floored: &[Thing]) -> Result<Take, Reason> {
        for person in &bundle.requires {
            if let Some(reason) = self.unable(*person) {
                return Err(reason);
            }
        }
        let mut taken = BTreeMap::<&Thing, u64>::new();
        for claim in &bundle.claims {
            if let Thing::PersonTime { person } = &claim.thing
                && let Some(reason) = self.unable(*person)
            {
                return Err(reason);
            }
            let floor = if floored.contains(&claim.thing) {
                self.floors.get(&claim.thing).copied().unwrap_or(0)
            } else {
                0
            };
            let total = taken.entry(&claim.thing).or_default();
            *total = total.saturating_add(claim.amount);
            let needed = total.saturating_add(floor);
            if self.free.get(&claim.thing).copied().unwrap_or(0) < needed {
                let thing = claim.thing.clone();
                return Err(
                    if self.start.get(&claim.thing).copied().unwrap_or(0) < needed {
                        Reason::ShortFromStart { thing }
                    } else {
                        Reason::Contended {
                            by: self.takers.get(&thing).cloned().unwrap_or_default(),
                            thing,
                        }
                    },
                );
            }
        }
        let mut pools = Vec::new();
        for (index, pool) in bundle.pools.iter().enumerate() {
            let count = pool.count as usize;
            let mut picked = Vec::new();
            for candidate in &pool.candidates {
                if picked.len() == count {
                    break;
                }
                if let Thing::PersonTime { person } = candidate
                    && self.unable.contains_key(person)
                {
                    continue;
                }
                let used = taken.get(candidate).copied().unwrap_or(0);
                if self.free.get(candidate).copied().unwrap_or(0) > used {
                    *taken.entry(candidate).or_default() = used + 1;
                    picked.push(candidate.clone());
                }
            }
            if picked.len() < count {
                let at_start = pool
                    .candidates
                    .iter()
                    .filter(|candidate| {
                        self.start.get(*candidate).copied().unwrap_or(0) > 0
                            && !matches!(candidate, Thing::PersonTime { person }
                                if self.unable_at_start.contains(person))
                    })
                    .count();
                if at_start < count {
                    return Err(Reason::PoolShortFromStart { pool: index });
                }
                let mut by = Vec::<UnitKey>::new();
                for candidate in &pool.candidates {
                    let made_unable = match candidate {
                        Thing::PersonTime { person } => self.unable.get(person).cloned().flatten(),
                        _ => None,
                    };
                    for key in self
                        .takers
                        .get(candidate)
                        .into_iter()
                        .flatten()
                        .cloned()
                        .chain(made_unable)
                    {
                        if !by.contains(&key) {
                            by.push(key);
                        }
                    }
                }
                return Err(Reason::PoolContended { pool: index, by });
            }
            pools.push(picked);
        }
        Ok(Take {
            debits: taken
                .into_iter()
                .filter(|(_, amount)| *amount > 0)
                .map(|(thing, amount)| (thing.clone(), amount))
                .collect(),
            pools,
        })
    }

    /// Subtract what `key` takes.
    fn charge(&mut self, key: &UnitKey, debits: &[(Thing, u64)]) -> Result<(), ArbitrationError> {
        for (thing, amount) in debits {
            let free = self
                .free
                .get_mut(thing)
                .ok_or(ArbitrationError::Inconsistent)?;
            *free = free
                .checked_sub(*amount)
                .ok_or(ArbitrationError::Inconsistent)?;
            self.takers
                .entry(thing.clone())
                .or_default()
                .push(key.clone());
        }
        Ok(())
    }

    fn proposal(
        &mut self,
        key: &UnitKey,
        alternatives: &[Alternative],
    ) -> Result<Outcome, ArbitrationError> {
        let mut skipped = Vec::new();
        for (index, alternative) in alternatives.iter().enumerate() {
            match self.fit(&alternative.bundle, &alternative.floored) {
                Ok(take) => {
                    self.charge(key, &take.debits)?;
                    for person in &alternative.forbids {
                        self.unable
                            .entry(*person)
                            .or_insert_with(|| Some(key.clone()));
                    }
                    return Ok(Outcome::Admitted {
                        alternative: index,
                        pools: take.pools,
                        skipped,
                    });
                }
                Err(reason) => skipped.push((index, reason)),
            }
        }
        Ok(Outcome::NotAdmitted { skipped })
    }

    fn group(&mut self, seed: u64, tick: u64, group: &Group) -> Result<Outcome, ArbitrationError> {
        let mut members: Vec<&GroupMember> = group.members.iter().collect();
        members.sort_by(|a, b| a.key.cmp(&b.key));
        // Step 1: who is left out, each against what is free now.
        let mut results: Vec<(UnitKey, Result<u64, Reason>)> = Vec::new();
        let mut dividing = Vec::new();
        for member in &members {
            match self.fit(&member.private, &[]) {
                Ok(_) => {
                    dividing.push(Member {
                        key: member.key.clone(),
                        demand_lots: member.demand_lots,
                    });
                    results.push((member.key.clone(), Ok(0)));
                }
                Err(reason) => results.push((member.key.clone(), Err(reason))),
            }
        }
        // Steps 2 to 5: the free lots above the floor, by what each is owed.
        let floor = self.floors.get(&group.thing).copied().unwrap_or(0);
        let supply = self
            .free
            .get(&group.thing)
            .copied()
            .unwrap_or(0)
            .saturating_sub(floor)
            / group.lot;
        let grants = divide_shares(seed, tick, supply, &dividing)?;
        // Step 6: the grants and the private claims, deducted once.
        let mut grants = dividing.iter().zip(grants);
        for (member, (key, result)) in members.iter().zip(&mut results) {
            if result.is_err() {
                continue;
            }
            let (_, lots) = grants.next().ok_or(ArbitrationError::Inconsistent)?;
            if lots == 0 {
                *result = Err(Reason::ZeroShare);
                continue;
            }
            // The private claims may not have been taken by another member.
            let take = self
                .fit(&member.private, &[])
                .map_err(|_| ArbitrationError::Inconsistent)?;
            self.charge(key, &take.debits)?;
            let amount = lots
                .checked_mul(group.lot)
                .ok_or(ArbitrationError::Overflow)?;
            self.charge(key, &[(group.thing.clone(), amount)])?;
            *result = Ok(lots);
        }
        Ok(Outcome::Group { members: results })
    }
}

/// Arbitrate the units of a tick (contract K3): one pass in the order of the
/// tick. A proposal is admitted with the first alternative of its own ranking
/// whose requirement holds and whose whole bundle fits what the units before
/// it left; a share group divides what is free of its thing.
///
/// `start` is what is free of each thing when the pass begins (a thing not
/// listed has nothing free); `floors` what must stay of a thing after a debit
/// the floor applies to; `unable` who cannot act from the start. The result
/// is a function of these inputs alone: the order of `entries` does not
/// enter. Nothing is searched for and nothing is tried twice.
#[allow(clippy::too_many_arguments)]
pub fn resolve(
    mode: Mode,
    seed: u64,
    tick: u64,
    start: &BTreeMap<Thing, u64>,
    floors: &BTreeMap<Thing, u64>,
    unable: &BTreeSet<PersonId>,
    limits: Limits,
    entries: &[Entry],
) -> Result<Resolution, ArbitrationError> {
    let mut keys = Vec::new();
    let (mut proposals, mut alternatives) = (0usize, 0usize);
    for entry in entries {
        keys.push(&entry.unit.key);
        match &entry.body {
            Body::Proposal(list) => {
                proposals = proposals.saturating_add(1);
                alternatives = alternatives.saturating_add(list.len());
            }
            Body::Group(group) => {
                if !shares_enabled(mode) {
                    return Err(ArbitrationError::GroupNotAllowed { mode });
                }
                if group.lot == 0 {
                    return Err(ArbitrationError::Inconsistent);
                }
                keys.extend(group.members.iter().map(|member| &member.key));
                proposals = proposals.saturating_add(group.members.len());
                alternatives = alternatives.saturating_add(group.members.len());
            }
        }
    }
    if has_duplicates(keys) {
        return Err(ArbitrationError::DuplicateKey);
    }
    if proposals > limits.proposals || alternatives > limits.alternatives {
        return Err(ArbitrationError::OverLimit {
            proposals,
            alternatives,
        });
    }
    let units: Vec<Unit> = entries.iter().map(|entry| entry.unit.clone()).collect();
    let order = order_units(mode, seed, tick, &units)?;
    let mut pass = Pass {
        start,
        floors,
        unable_at_start: unable,
        free: start.clone(),
        unable: unable.iter().map(|person| (*person, None)).collect(),
        takers: BTreeMap::new(),
    };
    let mut outcomes: Vec<Option<Outcome>> = vec![None; entries.len()];
    for &index in &order {
        let entry = &entries[index];
        outcomes[index] = Some(match &entry.body {
            Body::Proposal(alternatives) => pass.proposal(&entry.unit.key, alternatives)?,
            Body::Group(group) => pass.group(seed, tick, group)?,
        });
    }
    Ok(Resolution {
        order,
        outcomes: outcomes
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or(ArbitrationError::Inconsistent)?,
        free: pass.free,
    })
}
