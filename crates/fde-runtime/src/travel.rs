//! Stage 2 travel policy: validated, versioned runtime configuration.
//!
//! The runtime owns destination policy; core only validates the decisions it
//! emits. Declaring a policy selects pipeline v2 for the whole run. Its numbers
//! are tunable within the bounds below; the bounds themselves are invariants.

use serde::{Deserialize, Serialize};

/// Version of the [`TravelPolicy`] wire form.
pub const TRAVEL_POLICY_VERSION: u32 = 1;
/// Upper bound on the voluntary destination-change cooldown, in ticks.
pub const MAX_DESTINATION_COOLDOWN: u16 = 64;

/// Need values are 0 (unmet) to 100 (fully met). A need below
/// `urgency_threshold` selects travel; reaching `recovery_target` ends it. A
/// need below `emergency_threshold` ignores the cooldown, and only the
/// cooldown, when `emergency_override` is on.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TravelPolicy {
    pub version: u32,
    pub urgency_threshold: u16,
    pub recovery_target: u16,
    pub destination_cooldown_ticks: u16,
    pub emergency_threshold: u16,
    pub emergency_override: bool,
}

impl Default for TravelPolicy {
    /// The approved profile defaults: urgency 30, recovery 60, cooldown 4 and
    /// emergency 10 (approved by the user on 2026-11-19).
    fn default() -> Self {
        Self {
            version: TRAVEL_POLICY_VERSION,
            urgency_threshold: 30,
            recovery_target: 60,
            destination_cooldown_ticks: 4,
            emergency_threshold: 10,
            emergency_override: true,
        }
    }
}

/// An explicitly selected, actor-owned wallet at one site. On arrival there
/// the runtime rebinds the actor to it; nothing is ever inferred from "the
/// first account at the site", and the wallet itself never moves.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TravelWallet {
    pub actor: fde_types::PersonId,
    pub site: fde_types::LocationId,
    pub account: fde_core::economy::AccountId,
}

/// One trip away from home, opened by the first outward decision and closed
/// on arrival home. The need that opened it decides when to return.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct TravelEpisode {
    pub home_site: fde_types::LocationId,
    pub home_wallet: fde_core::economy::AccountId,
    pub need: fde_core::people::Need,
    pub opened_at: fde_types::Tick,
}

/// Declared wallets must be sorted by `(actor, site)`, unique, belong to
/// automated actors, and be owned by that actor at that site. They need a
/// travel policy.
pub(crate) fn wallets_are_valid(
    wallets: &[TravelWallet],
    policy: Option<TravelPolicy>,
    actors: &[fde_types::PersonId],
    world: &fde_core::world::World,
) -> bool {
    if wallets.is_empty() {
        return true;
    }
    policy.is_some()
        && wallets
            .windows(2)
            .all(|pair| (pair[0].actor, pair[0].site) < (pair[1].actor, pair[1].site))
        && wallets.iter().all(|wallet| {
            actors.binary_search(&wallet.actor).is_ok()
                && world
                    .economy()
                    .accounts
                    .get(&wallet.account)
                    .is_some_and(|account| {
                        account.owner == fde_core::economy::AccountOwner::Person(wallet.actor)
                            && account.location
                                == Some(fde_core::economy::StockLocation(wallet.site.0))
                    })
        })
}

impl TravelPolicy {
    pub fn is_valid(&self) -> bool {
        self.version == TRAVEL_POLICY_VERSION
            && 0 < self.emergency_threshold
            && self.emergency_threshold < self.urgency_threshold
            && self.urgency_threshold < self.recovery_target
            && self.recovery_target <= 100
            && (1..=MAX_DESTINATION_COOLDOWN).contains(&self.destination_cooldown_ticks)
    }
}

// ---------------------------------------------------------------------------
// Pipeline v2 destination phase (slice 5b).
//
// Runs after decisions and admissions, before prior activities. For each idle,
// free automated actor at a known site who admitted no action this tick, in
// PersonId order: take the lowest need (ties in `Need::ALL` order). Below the
// urgency threshold, candidates are the actor's bound site-specific actions at
// other sites that relieve that need and that the actor has a current, positive
// recorded opportunity for, each paired with a current, positive route record
// for an open observed route from the actor's site. Rank by relief (high
// first), route duration (short first), then `(site, route_id)` ascending, and
// submit a `DestinationDecision` paid from the actor's bound wallet. Core
// validates it and departs in the same transaction; a refused candidate falls
// through to the next. Blocked reasons are recorded distinctly.

use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    economy::AccountId,
    people::Need,
    world::{
        ActionBinding, CurrentPosition, DestinationDecision, DestinationReason, OpportunityKind,
        OpportunityKnowledge, RecordedAvailability, RouteAvailability, World, WorldError,
    },
};
use fde_types::{LocationId, PersonId, Tick};
use serde_json::{Value, json};

use crate::{
    Canonical, EventSpec, ReasonCode, RuntimeError, TRAVEL_PIPELINE_VERSION, changes, emit,
    is_fatal_scheduled,
};

pub(crate) const POLICY_RULE: &str = "runtime.travel_policy.v1";

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Candidate {
    /// Sort key: higher relief first, then shorter route, then site and route.
    neg_relief: i32,
    duration: u64,
    site: LocationId,
    route_id: String,
    action_id: u64,
}

fn candidate_json(candidate: &Candidate) -> Value {
    json!({
        "site": candidate.site,
        "route_id": candidate.route_id,
        "action_id": candidate.action_id,
        "relief": -candidate.neg_relief,
        "duration": candidate.duration,
    })
}

fn known_positive(
    world: &World,
    actor: PersonId,
    site: LocationId,
    kind: OpportunityKind,
    subject: &str,
) -> bool {
    matches!(
        world.opportunity_knowledge(actor, site, kind, subject),
        OpportunityKnowledge::Current(record)
            if matches!(record.availability, RecordedAvailability::Known { capacity } if capacity > 0)
    )
}

/// Where a bound action can be performed, and how the opportunity is recorded:
/// its service's site, or the one site all its counterparty accounts share.
/// Actions with no counterparty belong to no site and are never destinations.
fn action_site(
    world: &World,
    binding: &ActionBinding,
) -> Option<(LocationId, OpportunityKind, String)> {
    if let Some(service) = world
        .service_bindings()
        .iter()
        .find(|s| s.actor == binding.actor && s.action_id == binding.action_id)
    {
        let site = world
            .service_definitions()
            .iter()
            .find(|definition| definition.id == service.service_id)?
            .site;
        return Some((
            site,
            OpportunityKind::Service,
            service.service_id.0.to_string(),
        ));
    }
    let accounts: BTreeSet<AccountId> = binding
        .cost_destinations
        .iter()
        .flatten()
        .copied()
        .chain(binding.provisions.iter().map(|p| p.from))
        .chain(binding.payout_accounts.iter().copied())
        .collect();
    let mut sites = accounts.iter().map(|id| {
        world
            .economy()
            .accounts
            .get(id)
            .and_then(|account| account.location)
            .map(|location| LocationId(location.0))
    });
    let first = sites.next()??;
    if !sites.all(|site| site == Some(first)) {
        return None;
    }
    let kind =
        if binding.provisions.is_empty() && binding.cost_destinations.iter().all(Option::is_none) {
            OpportunityKind::Job
        } else {
            OpportunityKind::Market
        };
    Some((first, kind, binding.action_id.to_string()))
}

enum Search {
    Candidates(Vec<Candidate>),
    Blocked(&'static str),
}

fn search(world: &World, actor: PersonId, origin: LocationId, need: Need, tick: Tick) -> Search {
    let templates = &world.action_config().templates;
    let mut known_sites = BTreeMap::<LocationId, Vec<(u64, i16)>>::new();
    for binding in world.action_bindings().iter().filter(|b| b.actor == actor) {
        let Some(template) = templates.iter().find(|t| t.action_id == binding.action_id) else {
            continue;
        };
        let relief = template.relief.amount(need);
        if relief <= 0 {
            continue;
        }
        let Some((site, kind, subject)) = action_site(world, binding) else {
            continue;
        };
        if site != origin && known_positive(world, actor, site, kind, &subject) {
            known_sites
                .entry(site)
                .or_default()
                .push((binding.action_id, relief));
        }
    }
    if known_sites.is_empty() {
        return Search::Blocked("no_known_opportunity");
    }
    let mut candidates = Vec::new();
    for (site, actions) in known_sites {
        for record in world.known_opportunities(actor, site) {
            if record.kind != OpportunityKind::Route
                || !matches!(record.availability, RecordedAvailability::Known { capacity } if capacity > 0)
            {
                continue;
            }
            let Some(route) = world.route_observation(&record.subject) else {
                continue;
            };
            if route.from != origin
                || route.to != site
                || route.status != RouteAvailability::Open
                || tick > route.expires_at
            {
                continue;
            }
            for &(action_id, relief) in &actions {
                candidates.push(Candidate {
                    neg_relief: -i32::from(relief),
                    duration: route.duration,
                    site,
                    route_id: route.route_id.clone(),
                    action_id,
                });
            }
        }
    }
    if candidates.is_empty() {
        return Search::Blocked("unreachable");
    }
    candidates.sort();
    // One attempt per (site, route): the best action there names the leg.
    candidates.dedup_by(|b, a| a.site == b.site && a.route_id == b.route_id);
    Search::Candidates(candidates)
}

fn lowest_need(world: &World, actor: PersonId) -> Option<(Need, u16)> {
    let person = world.people().get(&actor)?;
    Need::ALL
        .into_iter()
        .filter_map(|need| person.needs.get(&need).map(|value| (need, value.get())))
        .min_by_key(|(_, value)| *value)
}

/// Run the v2 destination phase for `idle` actors (in the tick's order as
/// given: ascending, or drawn under `shuffled`; already free, alive and
/// without an admission this tick). Returns the number considered.
pub(crate) fn run_policy(
    c: &mut Canonical,
    idle: &[PersonId],
    need_causes: &BTreeMap<PersonId, u64>,
) -> Result<u64, RuntimeError> {
    let Some(policy) = c.config.travel else {
        return Ok(0);
    };
    if c.pipeline_version < TRAVEL_PIPELINE_VERSION {
        return Err(RuntimeError::InvalidSnapshot);
    }
    let tick = c.world.tick();
    let mut considered = 0;
    for &actor in idle {
        let Some(CurrentPosition::KnownAt(origin)) = c.world.current_position(actor) else {
            continue;
        };
        let Some((lowest, lowest_value)) = lowest_need(&c.world, actor) else {
            continue;
        };
        // Away from home with the trip's need recovered: the leg home.
        let episode = c.travel_episodes.get(&actor).copied();
        let returning = episode.and_then(|episode| {
            let value = c.world.people()[&actor].needs.get(&episode.need)?.get();
            (episode.home_site != origin && value >= policy.recovery_target)
                .then_some((episode, value))
        });
        let (need, value) = match returning {
            Some((episode, value)) => (episode.need, value),
            None => (lowest, lowest_value),
        };
        if returning.is_none() && value >= policy.urgency_threshold {
            continue;
        }
        considered += 1;
        let emergency = returning.is_none() && value < policy.emergency_threshold;
        let bypass = emergency && policy.emergency_override;
        let reason = if returning.is_some() {
            DestinationReason::Return
        } else if emergency {
            DestinationReason::Emergency
        } else {
            DestinationReason::Urgency
        };
        let causes: Vec<u64> = need_causes.get(&actor).copied().into_iter().collect();
        let base = json!({"need": need, "value": value, "reason": reason, "origin": origin});
        let locked = c.travel_decided_at.get(&actor).is_some_and(|last| {
            last.get()
                .checked_add(u64::from(policy.destination_cooldown_ticks))
                .is_some_and(|until| tick.get() < until)
        });
        // The bound wallet pays the leg and is never inferred; a wallet away
        // from the actor's site needs an explicit rebind first (slice 5c).
        let wallet_here = c
            .world
            .actor_binding_of(actor)
            .and_then(|binding| c.world.economy().accounts.get(&binding.account))
            .and_then(|account| account.location)
            .is_some_and(|location| location.0 == origin.0);
        let outcome = if locked && !bypass {
            Err(("cooldown_locked", Vec::new()))
        } else if !wallet_here {
            Err(("no_local_wallet", Vec::new()))
        } else if let Some((episode, _)) = returning {
            let candidates = return_candidates(&c.world, actor, origin, episode.home_site, tick);
            if candidates.is_empty() {
                Err(("return_unreachable", Vec::new()))
            } else {
                attempt(c, actor, reason, &candidates, tick)?
            }
        } else {
            match search(&c.world, actor, origin, need, tick) {
                Search::Blocked(why) => Err((why, Vec::new())),
                Search::Candidates(candidates) => attempt(c, actor, reason, &candidates, tick)?,
            }
        };
        match outcome {
            Ok((chosen, tried, effects)) => {
                let mut inputs = base;
                inputs["chosen"] = candidate_json(&chosen);
                inputs["candidates"] = Value::Array(tried);
                let id = emit(
                    c,
                    EventSpec {
                        kind: "destination_decided",
                        actor: Some(actor),
                        causes,
                        rule: POLICY_RULE,
                        inputs,
                        effects,
                        reason: ReasonCode::Selected,
                        message: "Runtime policy chose a recorded destination; core validated it and departed".into(),
                    },
                )?;
                c.travel_causes.insert(actor, id);
                c.travel_decided_at.insert(actor, tick);
                // The first outward leg opens the trip from the actor's site.
                if !c.travel_episodes.contains_key(&actor) {
                    let home_wallet = c
                        .world
                        .actor_binding_of(actor)
                        .map(|binding| binding.account)
                        .ok_or(RuntimeError::InvalidSnapshot)?;
                    c.travel_episodes.insert(
                        actor,
                        TravelEpisode {
                            home_site: origin,
                            home_wallet,
                            need,
                            opened_at: tick,
                        },
                    );
                }
            }
            Err((blocked, tried)) => {
                let mut inputs = base;
                inputs["blocked"] = blocked.into();
                inputs["candidates"] = Value::Array(tried);
                emit(
                    c,
                    EventSpec {
                        kind: "destination_blocked",
                        actor: Some(actor),
                        causes,
                        rule: POLICY_RULE,
                        inputs,
                        effects: vec![],
                        reason: match blocked {
                            "cooldown_locked" => ReasonCode::Busy,
                            "unfunded" => ReasonCode::InsufficientResources,
                            _ => ReasonCode::NoCandidate,
                        },
                        message: "Urgent need without an admissible recorded destination".into(),
                    },
                )?;
            }
        }
    }
    Ok(considered)
}

/// The actor's recorded way home: current positive route records for open,
/// unexpired observed routes from `origin` to `home`, shortest first, then by
/// route id.
fn return_candidates(
    world: &World,
    actor: PersonId,
    origin: LocationId,
    home: LocationId,
    tick: Tick,
) -> Vec<Candidate> {
    let mut candidates: Vec<Candidate> = world
        .known_opportunities(actor, home)
        .into_iter()
        .filter(|record| {
            record.kind == OpportunityKind::Route
                && matches!(record.availability, RecordedAvailability::Known { capacity } if capacity > 0)
        })
        .filter_map(|record| world.route_observation(&record.subject))
        .filter(|route| {
            route.from == origin
                && route.to == home
                && route.status == RouteAvailability::Open
                && tick <= route.expires_at
        })
        .map(|route| Candidate {
            neg_relief: 0,
            duration: route.duration,
            site: home,
            route_id: route.route_id.clone(),
            action_id: 0,
        })
        .collect();
    candidates.sort();
    candidates
}

/// After a confirmed arrival: rebind the actor to the explicitly selected
/// wallet at that site (the trip's home wallet when arriving home, otherwise
/// the declared travel wallet), and close the trip on arrival home. No wallet
/// is ever inferred; without a declaration the binding is left alone.
pub(crate) fn after_arrival(
    c: &mut Canonical,
    actor: PersonId,
    site: LocationId,
    arrival_event: u64,
) -> Result<(), RuntimeError> {
    let episode = c.travel_episodes.get(&actor).copied();
    let home = episode.is_some_and(|episode| episode.home_site == site);
    let target = match episode {
        Some(episode) if home => Some(episode.home_wallet),
        _ => c
            .config
            .travel_wallets
            .iter()
            .find(|wallet| wallet.actor == actor && wallet.site == site)
            .map(|wallet| wallet.account),
    };
    if home {
        c.travel_episodes.remove(&actor);
    }
    let Some(account) = target else {
        return Ok(());
    };
    let before = c
        .world
        .actor_binding_of(actor)
        .map(|binding| binding.account)
        .ok_or(RuntimeError::InvalidSnapshot)?;
    if before == account {
        return Ok(());
    }
    let (kind, reason, inputs) = match c.world.rebind_actor_account(actor, account) {
        Ok(_) => (
            "wallet_rebound",
            ReasonCode::Applied,
            json!({"site": site, "before": before, "after": account}),
        ),
        Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
        Err(error) => (
            "wallet_rebind_refused",
            ReasonCode::DomainRejected,
            json!({"site": site, "before": before, "after": account, "error": format!("{error:?}")}),
        ),
    };
    emit(
        c,
        EventSpec {
            kind,
            actor: Some(actor),
            causes: vec![arrival_event],
            rule: POLICY_RULE,
            inputs,
            effects: vec![],
            reason,
            message: "Arrival rebinds the explicitly selected local wallet; no wallet moves".into(),
        },
    )?;
    Ok(())
}

type Attempt = Result<(Candidate, Vec<Value>, Vec<crate::StateChange>), (&'static str, Vec<Value>)>;

fn attempt(
    c: &mut Canonical,
    actor: PersonId,
    reason: DestinationReason,
    candidates: &[Candidate],
    tick: Tick,
) -> Result<Attempt, RuntimeError> {
    let purse = c
        .world
        .actor_binding_of(actor)
        .map(|binding| binding.account)
        .ok_or(RuntimeError::InvalidSnapshot)?;
    let mut tried = Vec::new();
    let mut first_failure = None;
    for candidate in candidates {
        let input_id = format!("runtime:travel:{}:{}", tick.get(), actor.0);
        let before = serde_json::to_value(&c.world)?;
        let result = c.world.apply_destination_decision(DestinationDecision {
            schema_version: World::DESTINATION_DECISION_SCHEMA_VERSION,
            input_id,
            actor,
            site: candidate.site,
            route_id: candidate.route_id.clone(),
            purse,
            cargo: None,
            chosen_at: tick,
            reason,
            source: POLICY_RULE.into(),
            proof: format!("pipeline.v{TRAVEL_PIPELINE_VERSION}"),
        });
        let mut entry = candidate_json(candidate);
        match result {
            Ok(_) => {
                entry["outcome"] = "accepted".into();
                tried.push(entry);
                let effects = changes("", &before, &serde_json::to_value(&c.world)?);
                return Ok(Ok((candidate.clone(), tried, effects)));
            }
            Err(error) if is_fatal_scheduled(&error) => return Err(RuntimeError::World(error)),
            Err(error) => {
                let why = match error {
                    WorldError::Economy(_) => "unfunded",
                    WorldError::Busy => "custody_blocked",
                    WorldError::InvalidRoute => "route_blocked",
                    _ => "refused",
                };
                entry["outcome"] = why.into();
                entry["error"] = format!("{error:?}").into();
                tried.push(entry);
                first_failure.get_or_insert(why);
            }
        }
    }
    Ok(Err((first_failure.unwrap_or("refused"), tried)))
}
