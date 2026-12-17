//! A leader listens to the lieutenant he trusts most.
use super::*;

/// What the character of a leader settles is settled by that of the
/// lieutenant he trusts most, if he trusts them `trust` or more. Where what
/// they advised turns out well he trusts them `right` more, and where it
/// does not `wrong` less.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ear {
    pub trust: u8,
    #[serde(default)]
    pub right: u8,
    #[serde(default)]
    pub wrong: u8,
}

impl Ear {
    pub(super) fn is_valid(&self) -> bool {
        [self.trust, self.right, self.wrong]
            .iter()
            .all(|value| *value <= 100)
    }
}

/// Whose character settles what an organization does: its leader's, or that
/// of whoever has his ear.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Voice {
    pub decides: PersonId,
    pub adviser: Option<PersonId>,
}

impl Voice {
    /// Whether whoever decides is within `who`.
    pub(super) fn fits(&self, world: &World, who: LeaderGate) -> bool {
        world
            .people()
            .get(&self.decides)
            .is_some_and(|person| who.holds(who.value(person)))
    }
}

/// Names on `row` whoever swayed the leader, if somebody did.
pub(super) fn swayed(row: &mut Value, adviser: Option<PersonId>) {
    if let Some(adviser) = adviser {
        row["swayed_by"] = json!(adviser);
    }
}

/// Who settles what `organization` does, where somebody leads it.
pub(super) fn voice(
    world: &World,
    rule: Option<Ear>,
    organization: OrganizationId,
) -> Option<Voice> {
    let head = leader(world, organization)?;
    let adviser = rule.and_then(|rule| {
        world
            .institutions()
            .organizations
            .get(&organization)?
            .offices
            .iter()
            .flat_map(|office| &office.titular)
            .filter(|seat| seat.end.is_none() && seat.person != head)
            .map(|seat| seat.person)
            .filter(|person| living(world, *person))
            .map(|person| (world.regard(head, person).trust, person))
            .filter(|(trust, _)| *trust >= i16::from(rule.trust))
            .max_by_key(|(trust, person)| {
                (
                    *trust,
                    std::cmp::Reverse(standing(world, *person, organization)),
                )
            })
            .map(|(_, person)| person)
    });
    Some(Voice {
        decides: adviser.unwrap_or(head),
        adviser,
    })
}

/// `adviser` answers to `head`, who still leads, for how it turned out.
pub(super) fn answer(
    c: &mut Canonical,
    tick: Tick,
    rule: Option<Ear>,
    (organization, head, adviser): (OrganizationId, PersonId, Option<PersonId>),
    (cause, well): (&str, bool),
    acts: &mut Vec<Value>,
) -> Result<(), RuntimeError> {
    let Some((rule, adviser)) = rule.zip(adviser) else {
        return Ok(());
    };
    let change = if well {
        i16::from(rule.right)
    } else {
        -i16::from(rule.wrong)
    };
    if change == 0
        || adviser == head
        || !members(&c.world, organization, head).contains(&adviser)
        || soft(c.world.shift_regard(head, adviser, change, 0))?.is_none()
    {
        return Ok(());
    }
    acts.push(json!({
        "act": "adviser_answers", "tick": tick, "person": adviser,
        "organization": organization, "leader": head, "cause": cause, "change": change,
    }));
    Ok(())
}
