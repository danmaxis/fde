//! What a controlled organization buys and whom it hires (A14, step 7.2).
use std::collections::{BTreeMap, BTreeSet};

use fde_core::{
    economy::{AccountId, AccountOwner},
    people::ActionKind,
    world::{BoundActionResult, World},
};
use fde_types::{OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{hand, suspect};
use crate::{
    Canonical, EventSpec, ReasonCode, RuntimeError, SupplyLane, emit, regime::REGIME_RULE,
};

/// Whoever decides for the organization and is its controller's prefers
/// the controller's. Where an employer of it buys a bounded amount of work,
/// the controller's people (members, or of it besides) are asked before
/// everybody else. Where it buys goods, an offer of the controller's, or
/// of one of its people, is planned before others for the same goods at
/// the same place, and while the controller supplies, no new order goes to
/// the others, however much better their terms. Each time somebody goes
/// without for it is an act that shows.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Favours {
    #[serde(default)]
    pub hires: bool,
    #[serde(default)]
    pub contracts: bool,
}

/// `by` decides for `main` and is `other`'s.
#[derive(Clone, Copy, Debug)]
struct Favour {
    main: OrganizationId,
    other: OrganizationId,
    by: PersonId,
}

/// The organizations that favour somebody now, of those whose rule `wants`
/// it.
fn standing(c: &Canonical, wants: impl Fn(&Favours) -> bool) -> Vec<Favour> {
    let Some(table) = c
        .config
        .regime
        .as_ref()
        .and_then(|regime| regime.allegiance.as_ref())
    else {
        return Vec::new();
    };
    c.world
        .institutions()
        .organizations
        .values()
        .filter(|organization| !organization.dissolved)
        .map(|organization| organization.id)
        .filter(|main| {
            table
                .controlled_of(&c.world, *main)
                .and_then(|rule| rule.favours)
                .is_some_and(|rule| wants(&rule))
        })
        .filter_map(|main| {
            let other = c.world.controller_of(main)?;
            let by = hand(&c.world, main, other)?;
            Some(Favour { main, other, by })
        })
        .collect()
}

/// Whether `person` is of `organization`, as a member or besides.
fn is_of(world: &World, person: PersonId, organization: OrganizationId) -> bool {
    world
        .people()
        .get(&person)
        .is_some_and(|person| person.relations.membership == Some(organization))
        || world
            .affiliation(person, organization)
            .is_some_and(|row| row.ended.is_none())
}

/// Who is paid at once for work by each of `accounts`, of those admitted.
fn paid(
    world: &World,
    accounts: &BTreeMap<AccountId, Favour>,
    admitted: &[BoundActionResult],
) -> BTreeSet<(AccountId, PersonId)> {
    admitted
        .iter()
        .filter(|record| {
            record
                .transition
                .as_ref()
                .is_some_and(|done| !done.deferred)
        })
        .filter_map(|record| record.decision.selected.as_ref())
        .filter(|intent| intent.kind == ActionKind::Work)
        .flat_map(|intent| {
            payers(world, intent.actor, Some(intent.action_id))
                .filter(|account| accounts.contains_key(account))
                .map(|account| (account, intent.actor))
        })
        .collect()
}

/// The accounts `actor`'s actions are paid from, or that one action is.
fn payers(
    world: &World,
    actor: PersonId,
    action: Option<u64>,
) -> impl Iterator<Item = AccountId> + '_ {
    world
        .action_bindings()
        .iter()
        .filter(move |binding| {
            binding.actor == actor && action.is_none_or(|id| id == binding.action_id)
        })
        .flat_map(|binding| binding.payout_accounts.iter().copied())
}

/// Admits the actions of those deciding, in the order given: each part in
/// ascending id, or in the tick's drawn order when `places` holds one. Where an employer favours its controller's people they come
/// first, and whoever is not paid at once for that is passed over: the same
/// tick is tried in the ordinary order to tell who that is.
pub(crate) fn admit(
    c: &mut Canonical,
    tick: Tick,
    order: [Vec<PersonId>; 2],
    places: Option<&crate::DrawnPlaces>,
) -> Result<Vec<BoundActionResult>, RuntimeError> {
    let in_order = |world: &mut World, parts: &[Vec<PersonId>]| {
        let mut admitted = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            if index == 0 || !part.is_empty() {
                admitted.extend(crate::admit_part(world, part, places.is_some())?);
            }
        }
        Ok::<_, RuntimeError>(admitted)
    };
    let standing = standing(c, |rule| rule.hires);
    let mut accounts = BTreeMap::new();
    for employer in c.config.regime.iter().flat_map(|regime| &regime.employers) {
        let owner = c
            .world
            .economy()
            .accounts
            .get(&employer.account)
            .map(|account| account.owner);
        if employer.work_bound.is_some()
            && let Some(favour) = standing
                .iter()
                .find(|favour| owner == Some(AccountOwner::Organization(favour.main)))
        {
            accounts.insert(employer.account, *favour);
        }
    }
    let favoured: Vec<PersonId> = order
        .iter()
        .flatten()
        .copied()
        .filter(|person| {
            payers(&c.world, *person, None).any(|account| {
                accounts
                    .get(&account)
                    .is_some_and(|favour| is_of(&c.world, *person, favour.other))
            })
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let among = |person: &PersonId| favoured.binary_search(person).is_ok();
    if favoured.is_empty() {
        return in_order(&mut c.world, &order);
    }
    let mut trial = c.world.clone();
    let usual = in_order(&mut trial, &order)?;
    let usual = paid(&trial, &accounts, &usual);
    // Who is favoured is looked up by id; they are asked in the tick's order.
    let mut parts = vec![crate::in_tick_order(places, favoured.clone())];
    parts.extend(order.map(|part| part.into_iter().filter(|person| !among(person)).collect()));
    let admitted = in_order(&mut c.world, &parts)?;
    let now = paid(&c.world, &accounts, &admitted);
    let mut acts = Vec::new();
    for (account, favour) in &accounts {
        let only = |these: &BTreeSet<(AccountId, PersonId)>,
                    those: &BTreeSet<(AccountId, PersonId)>| {
            these
                .difference(those)
                .filter(|(payer, _)| payer == account)
                .map(|(_, person)| *person)
                .collect::<Vec<_>>()
        };
        let people: Vec<PersonId> = only(&now, &usual)
            .into_iter()
            .filter(|person| is_of(&c.world, *person, favour.other))
            .collect();
        let passed: Vec<PersonId> = only(&usual, &now)
            .into_iter()
            .filter(|person| !is_of(&c.world, *person, favour.other))
            .collect();
        if people.is_empty() || passed.is_empty() {
            continue;
        }
        acts.push((
            *favour,
            json!({
                "act": "favoured", "what": "hire", "tick": tick,
                "organization": favour.main, "for": favour.other, "by": favour.by,
                "account": account, "people": people, "passed_over": passed,
            }),
        ));
    }
    show(c, acts)?;
    Ok(admitted)
}

/// An offer its customer prefers because it is the controller's.
#[derive(Clone, Debug)]
pub(crate) struct Favoured {
    pub lane: SupplyLane,
    favour: Favour,
}

impl Favoured {
    /// Whether `lane` offers the same goods at the same place.
    pub fn over(&self, lane: &SupplyLane) -> bool {
        self.lane.id != lane.id
            && self.lane.customer == lane.customer
            && self.lane.resource == lane.resource
    }
}

/// The offers among `lanes` that are favoured now and have another to
/// compete with.
pub(crate) fn lanes(c: &Canonical, lanes: &[SupplyLane]) -> Vec<Favoured> {
    let standing = standing(c, |rule| rule.contracts);
    if standing.is_empty() {
        return Vec::new();
    }
    let owner = |account: AccountId| {
        c.world
            .economy()
            .accounts
            .get(&account)
            .map(|account| account.owner)
    };
    let theirs = |lane: &SupplyLane, other: OrganizationId| match owner(lane.provider) {
        Some(AccountOwner::Organization(provider)) => provider == other,
        Some(AccountOwner::Person(person)) => is_of(&c.world, person, other),
        _ => false,
    };
    lanes
        .iter()
        .filter_map(|lane| {
            let favour = standing.iter().find(|favour| {
                owner(lane.customer) == Some(AccountOwner::Organization(favour.main))
            })?;
            let row = Favoured {
                lane: lane.clone(),
                favour: *favour,
            };
            (theirs(lane, favour.other)
                && lanes
                    .iter()
                    .any(|rival| row.over(rival) && !theirs(rival, favour.other)))
            .then_some(row)
        })
        .collect()
}

/// Whose offer was passed over this run, and for which.
pub(crate) fn tell(
    c: &mut Canonical,
    tick: Tick,
    passed: &[(Favoured, SupplyLane)],
) -> Result<(), RuntimeError> {
    let acts = passed
        .iter()
        .map(|(favoured, rival)| {
            let Favoured { lane, favour } = favoured;
            (
                *favour,
                json!({
                    "act": "favoured", "what": "contract", "tick": tick,
                    "organization": favour.main, "for": favour.other, "by": favour.by,
                    "lane": lane.id, "instead_of": rival.id, "resource": lane.resource,
                    "quantity": lane.quantity_per_period.scaled(),
                    "price": lane.price_per_period.scaled(),
                    "other_quantity": rival.quantity_per_period.scaled(),
                    "other_price": rival.price_per_period.scaled(),
                }),
            )
        })
        .collect();
    show(c, acts)
}

/// Records the acts; each shows once to those beside whoever did it.
fn show(c: &mut Canonical, acts: Vec<(Favour, Value)>) -> Result<(), RuntimeError> {
    if acts.is_empty() {
        return Ok(());
    }
    let by: BTreeSet<PersonId> = acts.iter().map(|(favour, _)| favour.by).collect();
    let acts: Vec<Value> = acts.into_iter().map(|(_, act)| act).collect();
    for person in by {
        suspect(c, person);
    }
    emit(
        c,
        EventSpec {
            kind: "regime_allegiance",
            actor: None,
            causes: vec![],
            rule: REGIME_RULE,
            inputs: json!({"acts": acts}),
            effects: vec![],
            reason: ReasonCode::Applied,
            message: "A controlled organization preferred its controller's".into(),
        },
    )?;
    Ok(())
}
