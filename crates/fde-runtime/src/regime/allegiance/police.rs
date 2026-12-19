//! What a controlled police does for its controller's own (A14, step 7.3).
use std::collections::BTreeMap;

use fde_core::justice::CaseStage;
use fde_types::{OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{hand, suspect};
use crate::Canonical;

/// Where whoever carries out a court's orders is controlled, and the person
/// is the controller's (a member, or of it besides), somebody who decides
/// for the police and is the controller's does this. A fault among
/// `relieves` is not brought to the court: no case is opened while that
/// lasts. With `hides`, somebody the court finds guilty is not taken, and
/// somebody who got out is not gone after: the sentence waits. Each is done
/// once for a case and shows to those beside whoever did it. Nobody already
/// held is let go by it.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BentPolice {
    #[serde(default)]
    pub relieves: Vec<String>,
    #[serde(default)]
    pub hides: bool,
}

/// What the police did about one case, for which organization and by whom,
/// and when it first did.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shield {
    pub by: PersonId,
    #[serde(rename = "for")]
    pub side: OrganizationId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relieved: Option<Tick>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<Tick>,
}

/// By case.
pub type Shields = BTreeMap<String, Shield>;

/// The rule of `police` for `person` now, with who does it and for whom.
fn standing(
    c: &Canonical,
    police: OrganizationId,
    person: PersonId,
) -> Option<(BentPolice, PersonId, OrganizationId)> {
    let rule = c
        .config
        .regime
        .as_ref()?
        .allegiance
        .as_ref()?
        .controlled_of(&c.world, police)?
        .police
        .clone()?;
    let side = c.world.controller_of(police)?;
    let theirs = c.world.people().get(&person)?.relations.membership == Some(side)
        || c.world
            .affiliation(person, side)
            .is_some_and(|row| row.ended.is_none());
    if !theirs {
        return None;
    }
    Some((rule, hand(&c.world, police, side)?, side))
}

/// Notes the act the first time it is done for the case.
fn note(
    c: &mut Canonical,
    tick: Tick,
    (case, person, court, police): (&str, PersonId, OrganizationId, OrganizationId),
    (by, side, act): (PersonId, OrganizationId, &str),
    entry: &Value,
    acts: &mut Vec<Value>,
) {
    let shield = c.shields.entry(case.to_string()).or_insert(Shield {
        by,
        side,
        relieved: None,
        hidden: None,
    });
    let done = if act == "relieved" {
        &mut shield.relieved
    } else {
        &mut shield.hidden
    };
    if done.is_some() {
        return;
    }
    *done = Some(tick);
    let mut row = entry.clone();
    row["case"] = json!(case);
    row["act"] = json!(act);
    row["tick"] = json!(tick);
    row["person"] = json!(person);
    row["court"] = json!(court);
    row["police"] = json!(police);
    row["for"] = json!(side);
    row["by"] = json!(by);
    acts.push(row);
    suspect(c, by);
}

/// Whether the fault behind `case`, not yet before the court, is kept from
/// it this turn.
pub(crate) fn relieves(
    c: &mut Canonical,
    tick: Tick,
    of: (&str, PersonId, OrganizationId, OrganizationId),
    allegation: &str,
    entry: &Value,
    acts: &mut Vec<Value>,
) -> bool {
    let (case, person, _, police) = of;
    if c.world.justice().cases.contains_key(case) {
        return false;
    }
    let Some((rule, by, side)) = standing(c, police, person) else {
        return false;
    };
    if !rule.relieves.iter().any(|name| name == allegation) {
        return false;
    }
    note(c, tick, of, (by, side, "relieved"), entry, acts);
    true
}

/// Whether nobody of the police takes `person`, who is at large, for `case`
/// this turn.
pub(crate) fn hides(
    c: &Canonical,
    (_, person, _, police): (&str, PersonId, OrganizationId, OrganizationId),
) -> bool {
    standing(c, police, person).is_some_and(|(rule, ..)| rule.hides)
}

/// Notes that nobody took them, once the court has found them guilty: only
/// then is there somebody to take.
pub(crate) fn hid(
    c: &mut Canonical,
    tick: Tick,
    of: (&str, PersonId, OrganizationId, OrganizationId),
    entry: &Value,
    acts: &mut Vec<Value>,
) {
    let (case, person, _, police) = of;
    let convicted = c
        .world
        .justice()
        .cases
        .get(case)
        .is_some_and(|row| row.stage == CaseStage::Convicted);
    if convicted && let Some((_, by, side)) = standing(c, police, person) {
        note(c, tick, of, (by, side, "hidden"), entry, acts);
    }
}
