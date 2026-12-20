//! The resolver of bundles (contract K3 of `docs/simul-tick-contract.md`):
//! one pass in the order of the tick. Pure: no state, no input order, no
//! floats, hashing or I/O; arithmetic is checked.

use super::{
    ArbitrationError, Bundle, Member, Mode, Thing, Unit, UnitKey, divide_shares, has_duplicates,
    order_units, shares_enabled,
};
use fde_types::PersonId;
use serde::Serialize;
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
    /// Its own claims and requirements, which touch no other member's and
    /// not the thing the group divides. Its claims are not floored. It has
    /// no pools: a group with a private pool is refused, for now.
    pub private: Bundle,
}

/// A share group: its members divide the free lots of one thing. It has at
/// least one member. It is charged once, under the key of its unit.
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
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
        /// The units that took its candidates, in the order of the tick.
        by: Vec<UnitKey>,
        /// The candidates who were not taken and were made unable to act,
        /// each with the admission that made it so.
        unable: Vec<(PersonId, UnitKey)>,
    },
    /// The pool had enough at the start and nobody took them: candidates
    /// were made unable to act. Not contention.
    PoolUnable {
        /// The pool's place in the bundle.
        pool: usize,
        /// Who, each with the admission that made it so.
        unable: Vec<(PersonId, UnitKey)>,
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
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

/// The first part of a bundle that does not fit.
enum Miss {
    /// A required person, or a claimed person's time, cannot act.
    Unable(PersonId),
    /// A claimed thing, with its floor, is not there.
    Short(Thing),
    /// A pool has too few candidates.
    Pool(usize),
}

/// The amounts a bundle claims, summed per thing (two claims of one
/// alternative on one thing are summed). Checked.
fn claimed(bundle: &Bundle) -> Result<BTreeMap<&Thing, u64>, ArbitrationError> {
    let mut sums = BTreeMap::<&Thing, u64>::new();
    for claim in &bundle.claims {
        let total = sums.entry(&claim.thing).or_default();
        *total = total
            .checked_add(claim.amount)
            .ok_or(ArbitrationError::Overflow)?;
    }
    Ok(sums)
}

/// Whether `bundle` fits `free` when the people for whom `unable` is true
/// cannot act, with the bundle's own use of each thing counted: the claims
/// first, then each pool in turn, which takes the first candidates that are
/// still free and able, one use of each.
fn examine(
    bundle: &Bundle,
    floored: &[Thing],
    floors: &BTreeMap<Thing, u64>,
    free: &BTreeMap<Thing, u64>,
    unable: &dyn Fn(PersonId) -> bool,
) -> Result<Result<Take, Miss>, ArbitrationError> {
    for person in &bundle.requires {
        if unable(*person) {
            return Ok(Err(Miss::Unable(*person)));
        }
    }
    let mut taken = BTreeMap::<&Thing, u64>::new();
    for claim in &bundle.claims {
        if let Thing::PersonTime { person } = &claim.thing
            && unable(*person)
        {
            return Ok(Err(Miss::Unable(*person)));
        }
        let floor = if floored.contains(&claim.thing) {
            floors.get(&claim.thing).copied().unwrap_or(0)
        } else {
            0
        };
        let total = taken.entry(&claim.thing).or_default();
        *total = total
            .checked_add(claim.amount)
            .ok_or(ArbitrationError::Overflow)?;
        let needed = total.checked_add(floor).ok_or(ArbitrationError::Overflow)?;
        if free.get(&claim.thing).copied().unwrap_or(0) < needed {
            return Ok(Err(Miss::Short(claim.thing.clone())));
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
                && unable(*person)
            {
                continue;
            }
            let used = taken.get(candidate).copied().unwrap_or(0);
            if free.get(candidate).copied().unwrap_or(0) > used {
                *taken.entry(candidate).or_default() =
                    used.checked_add(1).ok_or(ArbitrationError::Overflow)?;
                picked.push(candidate.clone());
            }
        }
        if picked.len() < count {
            return Ok(Err(Miss::Pool(index)));
        }
        pools.push(picked);
    }
    Ok(Ok(Take {
        debits: taken
            .into_iter()
            .filter(|(_, amount)| *amount > 0)
            .map(|(thing, amount)| (thing.clone(), amount))
            .collect(),
        pools,
    }))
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
    /// The place of each unit in the order of the tick.
    position: BTreeMap<UnitKey, usize>,
}

impl Pass<'_> {
    /// Whether `bundle` fits what is free now, and what it would take.
    ///
    /// The whole bundle is judged against the start first, with its own use
    /// counted: only a bundle that fitted the start can have lost to what
    /// earlier units did.
    fn fit(
        &self,
        bundle: &Bundle,
        floored: &[Thing],
    ) -> Result<Result<Take, Reason>, ArbitrationError> {
        let at_start = |person| self.unable_at_start.contains(&person);
        if let Err(miss) = examine(bundle, floored, self.floors, self.start, &at_start)? {
            return Ok(Err(match miss {
                Miss::Unable(person) => Reason::RequirementFalse { person, by: None },
                Miss::Short(thing) => Reason::ShortFromStart { thing },
                Miss::Pool(pool) => Reason::PoolShortFromStart { pool },
            }));
        }
        let now = |person| self.unable.contains_key(&person);
        Ok(
            match examine(bundle, floored, self.floors, &self.free, &now)? {
                Ok(take) => Ok(take),
                Err(Miss::Unable(person)) => Err(Reason::RequirementFalse {
                    person,
                    by: self.unable.get(&person).cloned().flatten(),
                }),
                Err(Miss::Short(thing)) => Err(Reason::Contended {
                    by: self.takers.get(&thing).cloned().unwrap_or_default(),
                    thing,
                }),
                Err(Miss::Pool(pool)) => Err(self.pool_cause(bundle, pool)?),
            },
        )
    }

    /// Why the pool at `failed` has too few candidates now, when it had
    /// enough at the start. A candidate is lost when it was usable at the
    /// start (more free of it than the bundle's own claims use, and the
    /// person able) and is not now: taken, which names the units that took
    /// of it, or else its person made unable, which names that admission.
    /// One taken is not also blamed on who forbade the person afterwards.
    ///
    /// The losses of the failed pool are named. If it has none, its
    /// candidates went to the earlier pools of the same bundle, which lost
    /// theirs: then the losses of the pools up to it are named.
    fn pool_cause(&self, bundle: &Bundle, failed: usize) -> Result<Reason, ArbitrationError> {
        let claims = claimed(bundle)?;
        let losses = |pools: &[super::Pool]| {
            let mut by = Vec::<UnitKey>::new();
            let mut unable = Vec::<(PersonId, UnitKey)>::new();
            for candidate in pools.iter().flat_map(|pool| &pool.candidates) {
                let used = claims.get(candidate).copied().unwrap_or(0);
                let person = match candidate {
                    Thing::PersonTime { person } => Some(person),
                    _ => None,
                };
                let there_at_start = self.start.get(candidate).copied().unwrap_or(0) > used
                    && !person.is_some_and(|p| self.unable_at_start.contains(p));
                if !there_at_start {
                    continue;
                }
                if self.free.get(candidate).copied().unwrap_or(0) <= used {
                    by.extend(self.takers.get(candidate).into_iter().flatten().cloned());
                } else if let Some(person) = person
                    && let Some(Some(key)) = self.unable.get(person)
                {
                    unable.push((*person, key.clone()));
                }
            }
            by.sort_by_key(|key| self.position.get(key).copied());
            by.dedup();
            unable.sort();
            unable.dedup();
            (by, unable)
        };
        let (mut by, mut unable) = losses(&bundle.pools[failed..=failed]);
        if by.is_empty() && unable.is_empty() {
            (by, unable) = losses(&bundle.pools[..=failed]);
        }
        Ok(if by.is_empty() && !unable.is_empty() {
            Reason::PoolUnable {
                pool: failed,
                unable,
            }
        } else {
            Reason::PoolContended {
                pool: failed,
                by,
                unable,
            }
        })
    }

    /// Subtract what `key` takes. `debits` has one entry a thing.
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
            match self.fit(&alternative.bundle, &alternative.floored)? {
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

    /// A share group, charged once under the key of its unit. The detail per
    /// member stays in the outcome.
    fn group(
        &mut self,
        key: &UnitKey,
        seed: u64,
        tick: u64,
        group: &Group,
    ) -> Result<Outcome, ArbitrationError> {
        let mut members: Vec<&GroupMember> = group.members.iter().collect();
        members.sort_by(|a, b| a.key.cmp(&b.key));
        // Step 1: who is left out, each against what is free now. The private
        // claims of each who stays are evaluated here, once.
        let mut results: Vec<(UnitKey, Result<u64, Reason>)> = Vec::new();
        let mut dividing = Vec::new();
        let mut takes = Vec::new();
        for member in &members {
            match self.fit(&member.private, &[])? {
                Ok(take) => {
                    dividing.push(Member {
                        key: member.key.clone(),
                        demand_lots: member.demand_lots,
                    });
                    takes.push(take);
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
            // Below the floor nothing is above it: a clamp, never a wrong amount.
            .saturating_sub(floor)
            / group.lot;
        let grants = divide_shares(seed, tick, supply, &dividing)?;
        // Step 6: only members with a grant are charged, all together.
        let mut debits = BTreeMap::<Thing, u64>::new();
        let mut add = |thing: &Thing, amount: u64| -> Result<(), ArbitrationError> {
            let total = debits.entry(thing.clone()).or_default();
            *total = total
                .checked_add(amount)
                .ok_or(ArbitrationError::Overflow)?;
            Ok(())
        };
        let mut granted = grants.into_iter().zip(takes);
        for (_, result) in &mut results {
            if result.is_err() {
                continue;
            }
            let (lots, take) = granted.next().ok_or(ArbitrationError::Inconsistent)?;
            if lots == 0 {
                *result = Err(Reason::ZeroShare);
                continue;
            }
            for (thing, amount) in &take.debits {
                add(thing, *amount)?;
            }
            add(
                &group.thing,
                lots.checked_mul(group.lot)
                    .ok_or(ArbitrationError::Overflow)?,
            )?;
            *result = Ok(lots);
        }
        let debits: Vec<(Thing, u64)> = debits.into_iter().filter(|(_, a)| *a > 0).collect();
        self.charge(key, &debits)?;
        Ok(Outcome::Group { members: results })
    }
}

/// Refuse a bundle with a pool that names one candidate twice.
fn distinct_candidates(bundle: &Bundle) -> Result<(), ArbitrationError> {
    for pool in &bundle.pools {
        if has_duplicates(pool.candidates.iter().collect()) {
            return Err(ArbitrationError::RepeatedPoolCandidate);
        }
    }
    Ok(())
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
    let count =
        |total: usize, more: usize| total.checked_add(more).ok_or(ArbitrationError::Overflow);
    for entry in entries {
        keys.push(&entry.unit.key);
        match &entry.body {
            Body::Proposal(list) => {
                proposals = count(proposals, 1)?;
                alternatives = count(alternatives, list.len())?;
                for alternative in list {
                    distinct_candidates(&alternative.bundle)?;
                }
            }
            Body::Group(group) => {
                if !shares_enabled(mode) {
                    return Err(ArbitrationError::GroupNotAllowed { mode });
                }
                if group.lot == 0 {
                    return Err(ArbitrationError::Inconsistent);
                }
                if group.members.is_empty() {
                    return Err(ArbitrationError::EmptyGroup);
                }
                let mut owners = BTreeMap::<&Thing, &UnitKey>::new();
                for member in &group.members {
                    for claim in &member.private.claims {
                        if *owners.entry(&claim.thing).or_insert(&member.key) != &member.key {
                            return Err(ArbitrationError::GroupPrivateOverlap);
                        }
                    }
                    if !member.private.pools.is_empty() {
                        return Err(ArbitrationError::GroupPrivatePools);
                    }
                    if member
                        .private
                        .claims
                        .iter()
                        .any(|claim| claim.thing == group.thing)
                    {
                        return Err(ArbitrationError::GroupPrivateClaimOnSharedThing);
                    }
                }
                keys.extend(group.members.iter().map(|member| &member.key));
                proposals = count(proposals, group.members.len())?;
                alternatives = count(alternatives, group.members.len())?;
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
        position: order
            .iter()
            .enumerate()
            .map(|(place, &index)| (entries[index].unit.key.clone(), place))
            .collect(),
    };
    let mut outcomes: Vec<Option<Outcome>> = vec![None; entries.len()];
    for &index in &order {
        let entry = &entries[index];
        outcomes[index] = Some(match &entry.body {
            Body::Proposal(alternatives) => pass.proposal(&entry.unit.key, alternatives)?,
            Body::Group(group) => pass.group(&entry.unit.key, seed, tick, group)?,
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
