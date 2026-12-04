//! Households: who lives as one family. A scenario declares them; nothing in
//! core creates or changes one by itself. Kin liability reads them.

use fde_types::PersonId;
use serde::{Deserialize, Serialize};

use super::logistics::ensure;
use super::{World, WorldError};

/// One household: its members in ascending id. A person belongs to at most
/// one.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Household {
    pub id: u32,
    pub members: Vec<PersonId>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HouseholdStore {
    /// In ascending id.
    households: Vec<Household>,
    /// How many times the declaration was replaced.
    revision: u64,
}

impl HouseholdStore {
    pub(super) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl World {
    pub fn households(&self) -> &[Household] {
        &self.household_store.households
    }

    /// The household `person` belongs to.
    pub fn household_of(&self, person: PersonId) -> Option<&Household> {
        self.household_store
            .households
            .iter()
            .find(|household| household.members.binary_search(&person).is_ok())
    }

    /// Whether two different people share a household.
    pub fn are_kin(&self, a: PersonId, b: PersonId) -> bool {
        a != b
            && self
                .household_of(a)
                .is_some_and(|household| household.members.binary_search(&b).is_ok())
    }

    /// Replace the declared households. Ids and members ascend, every member
    /// is a known person, and nobody is in two households.
    pub fn declare_households(&mut self, households: Vec<Household>) -> Result<(), WorldError> {
        self.households_ok(&households)?;
        let revision = self
            .household_store
            .revision
            .checked_add(1)
            .ok_or(WorldError::Overflow)?;
        self.household_store = HouseholdStore {
            households,
            revision,
        };
        Ok(())
    }

    fn households_ok(&self, households: &[Household]) -> Result<(), WorldError> {
        let mut seen = std::collections::BTreeSet::new();
        let sound = households.windows(2).all(|pair| pair[0].id < pair[1].id)
            && households.iter().all(|household| {
                !household.members.is_empty()
                    && household.members.windows(2).all(|pair| pair[0] < pair[1])
                    && household
                        .members
                        .iter()
                        .all(|person| self.people.contains_key(person) && seen.insert(*person))
            });
        ensure(sound, WorldError::InvalidBinding)
    }

    pub(super) fn validate_households(&self) -> Result<(), WorldError> {
        let store = &self.household_store;
        ensure(
            store.revision > 0 || store.households.is_empty(),
            WorldError::InvalidReceipt,
        )?;
        self.households_ok(&store.households)
            .map_err(|_| WorldError::InvalidReceipt)
    }
}
