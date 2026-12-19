//! Who of a court investigates and how long they need (A14, step 6).
//!
//! Each living, free holder of the declared office takes one case at a
//! time. Their time is the declared base scaled by how their level in the
//! declared skill compares with the base level. With nobody able, a case
//! waits. Core holds that whoever is named can do it; which office, which
//! skill and who goes first are this table's.
use fde_core::world::{AssignInvestigator, World};
use fde_types::{OfficeId, OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::{MAX_REGIME_DUE_TICKS, RegimeConfig};

/// Courts whose investigators one table names.
pub const MAX_REGIME_INVESTIGATORS: usize = 16;

/// Who investigates for one court.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Investigators {
    pub court: OrganizationId,
    /// The office whose holders investigate.
    pub office: OfficeId,
    /// The skill read. Somebody with none of it cannot investigate.
    pub skill: String,
    /// What somebody of `base_level` needs for one case, in ticks; twice
    /// the level, half the time, rounded up.
    pub base_level: u16,
    pub base_ticks: u64,
}

impl Investigators {
    pub(super) fn is_valid(&self, world: &World) -> bool {
        world
            .institutions()
            .organizations
            .get(&self.court)
            .is_some_and(|court| court.offices.iter().any(|office| office.id == self.office))
            && !self.skill.trim().is_empty()
            && self.base_level > 0
            && (1..=MAX_REGIME_DUE_TICKS).contains(&self.base_ticks)
    }

    /// How long `person` needs, where they have the skill at all.
    fn needs(&self, world: &World, person: PersonId) -> Option<u64> {
        let level = *world.actor_binding_of(person)?.skills.get(&self.skill)?;
        // At most 10 000 ticks by 65 535: no overflow.
        (level > 0)
            .then(|| (self.base_ticks * u64::from(self.base_level)).div_ceil(u64::from(level)))
    }

    /// Whoever takes `case` up now: of those able and on no other case, the
    /// quickest, then the lower id; never the accused.
    pub(super) fn appoint(
        &self,
        world: &World,
        case: &str,
        accused: PersonId,
        tick: Tick,
    ) -> Option<AssignInvestigator> {
        let office = world
            .institutions()
            .organizations
            .get(&self.court)?
            .offices
            .iter()
            .find(|office| office.id == self.office)?;
        let (needs, person) = office
            .titular
            .iter()
            .chain(office.acting.iter())
            .map(|seat| seat.person)
            .filter(|person| {
                *person != accused
                    && world.can_investigate(self.court, self.office, *person)
                    && world.justice().case_of(*person, tick).is_none()
            })
            .filter_map(|person| Some((self.needs(world, person)?, person)))
            .min()?;
        Some(AssignInvestigator {
            case_id: case.to_string(),
            authority: self.court,
            office: self.office,
            person,
            until: Tick::new(tick.get().saturating_add(needs)),
        })
    }
}

impl RegimeConfig {
    pub(super) fn investigators_of(&self, court: OrganizationId) -> Option<&Investigators> {
        self.investigators.iter().find(|row| row.court == court)
    }
}
