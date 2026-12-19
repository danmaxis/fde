//! People the host protects: what the world bars about each of them. Core
//! is not asked to do it, so nothing is taken to have happened; that it was
//! tried is on record.
use super::*;
use fde_core::justice::OrderAction;
use fde_core::world::{AffiliateInput, AssaultReceipt, ObligationReceipt};

/// What a world may bar about somebody (FDE-06 § 10).
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bar {
    /// Taken or held against their will: custody, a guard seized, a
    /// hostage, bondage, a servitude they did not choose.
    Arrest,
    Kill,
    Hurt,
    /// What organizations they belong to changes.
    Affiliation,
    /// Put out of an office by others.
    Office,
}

/// Somebody the host protects, and from what: ascending and unique.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Protected {
    pub person: PersonId,
    pub barred: Vec<Bar>,
}

/// Something barred about somebody that was tried: what, by which rule, by
/// whom the first time where one person would have done it, and how often.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Barred {
    pub what: Bar,
    pub why: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<PersonId>,
    pub since: Tick,
    pub last: Tick,
    pub times: u64,
}

/// By person, then in the order first tried.
pub type Bars = BTreeMap<PersonId, Vec<Barred>>;

pub(super) fn are_valid(protected: &[Protected], world: &World) -> bool {
    protected.len() <= 64
        && protected
            .windows(2)
            .all(|pair| pair[0].person < pair[1].person)
        && protected.iter().all(|row| {
            world.people().contains_key(&row.person)
                && !row.barred.is_empty()
                && row.barred.windows(2).all(|pair| pair[0] < pair[1])
        })
}

/// Whether the world bars `what` about `person`.
pub(super) fn barred(c: &Canonical, person: PersonId, what: Bar) -> bool {
    c.config
        .regime
        .as_ref()
        .and_then(|regime| regime.allegiance.as_ref())
        .is_some_and(|rule| {
            rule.protected
                .iter()
                .any(|row| row.person == person && row.barred.contains(&what))
        })
}

/// As `barred`, for something about to be done: where it is barred, that it
/// was tried is kept.
pub(crate) fn stops(
    c: &mut Canonical,
    (person, what): (PersonId, Bar),
    why: &str,
    by: Option<PersonId>,
) -> bool {
    if !barred(c, person, what) {
        return false;
    }
    let tick = c.world.tick();
    let rows = c.bars.entry(person).or_default();
    match rows
        .iter_mut()
        .find(|row| row.what == what && row.why == why)
    {
        Some(row) => {
            row.last = tick;
            row.times += 1;
        }
        None => rows.push(Barred {
            what,
            why: why.into(),
            by,
            since: tick,
            last: tick,
            times: 1,
        }),
    }
    true
}

/// The rule an input is of: its id up to the first number.
fn rule_of(input_id: &str) -> String {
    input_id
        .split(':')
        .take_while(|part| part.parse::<u64>().is_err())
        .collect::<Vec<_>>()
        .join(":")
}

/// Core's refusal stands for the host's: whoever calls already knows what
/// to do where an act is not accepted.
const REFUSED: WorldError = WorldError::InvalidBinding;

pub(crate) fn assault(
    c: &mut Canonical,
    input: AssaultInput,
) -> Result<AssaultReceipt, WorldError> {
    let what = match input.harm {
        AssaultHarm::Kill => Bar::Kill,
        AssaultHarm::Injure { .. } => Bar::Hurt,
        AssaultHarm::Seize => Bar::Arrest,
    };
    if stops(
        c,
        (input.victim, what),
        &rule_of(&input.input_id),
        Some(input.attacker),
    ) {
        return Err(REFUSED);
    }
    c.world.assault(input)
}

pub(crate) fn affiliate(
    c: &mut Canonical,
    input: AffiliateInput,
    why: &str,
) -> Result<(), WorldError> {
    if stops(c, (input.subject, Bar::Affiliation), why, None) {
        return Err(REFUSED);
    }
    c.world.affiliate(input)
}

pub(crate) fn join(c: &mut Canonical, input: JoinInput) -> Result<(), WorldError> {
    if stops(
        c,
        (input.subject, Bar::Affiliation),
        &rule_of(&input.input_id),
        None,
    ) {
        return Err(REFUSED);
    }
    c.world.record_joining(input).map(|_| ())
}

/// What a creditor or a court does about a debt, where it is done to a
/// person by force.
pub(crate) fn obligation(
    c: &mut Canonical,
    input: ObligationInput,
) -> Result<ObligationReceipt, WorldError> {
    use ObligationCommand as Command;
    let debtor = |id: &ObligationId| {
        c.world
            .obligations()
            .iter()
            .find(|debt| debt.id == *id)
            .and_then(|debt| match debt.debtor_owner {
                AccountOwner::Person(person) => Some(person),
                AccountOwner::Organization(_) => None,
            })
    };
    let aimed = match &input.command {
        Command::Harm {
            hand,
            victim,
            obligation,
            ..
        } => Some((
            victim.or_else(|| debtor(obligation)),
            Bar::Hurt,
            "injure",
            Some(*hand),
        )),
        Command::Slay {
            hand,
            victim,
            obligation,
            ..
        } => Some((
            victim.or_else(|| debtor(obligation)),
            Bar::Kill,
            "slay",
            Some(*hand),
        )),
        Command::Bind {
            hand, obligation, ..
        } => Some((debtor(obligation), Bar::Arrest, "bond", Some(*hand))),
        Command::Abduct { hand, victim, .. } => {
            Some((Some(*victim), Bar::Arrest, "abduct", Some(*hand)))
        }
        Command::Press { hand, victim, .. } => {
            Some((Some(*victim), Bar::Arrest, "press", Some(*hand)))
        }
        Command::SentenceKin { servant, .. } => {
            Some((Some(*servant), Bar::Arrest, "servitude", None))
        }
        Command::Sentence { obligation, .. } => {
            Some((debtor(obligation), Bar::Arrest, "servitude", None))
        }
        Command::Recapture { obligation, .. } => {
            Some((debtor(obligation), Bar::Arrest, "recapture", None))
        }
        _ => None,
    };
    if let Some((Some(person), what, why, by)) = aimed
        && stops(c, (person, what), why, by)
    {
        return Err(REFUSED);
    }
    c.world.apply_obligation(input)
}

/// Whether carrying out a court's order is barred. The order stands.
pub(crate) fn stops_order(c: &mut Canonical, person: PersonId, action: OrderAction) -> bool {
    let (what, why) = match action {
        OrderAction::Custody => (Bar::Arrest, "custody"),
        OrderAction::Death => (Bar::Kill, "death_order"),
        OrderAction::Exile => (Bar::Affiliation, "exile"),
        _ => return false,
    };
    stops(c, (person, what), why, None)
}

/// What was barred for the first time this tick, told once each.
pub(crate) fn tell(c: &mut Canonical, tick: Tick) -> Result<(), RuntimeError> {
    let acts: Vec<Value> = c
        .bars
        .iter()
        .flat_map(|(person, rows)| rows.iter().map(move |row| (person, row)))
        .filter(|(_, row)| row.since == tick)
        .map(|(person, row)| {
            json!({
                "act": "barred", "tick": tick, "person": person, "what": row.what,
                "why": row.why, "by": row.by,
            })
        })
        .collect();
    if acts.is_empty() {
        return Ok(());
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
            message: "What the world bars about somebody was tried and not done".into(),
        },
    )?;
    Ok(())
}
