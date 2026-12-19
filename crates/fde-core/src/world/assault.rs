//! Assault: one person injures or kills another, with no debt and no order.
//! Core lets it happen and keeps the record: who did what to whom. Where the
//! two are and what answers it belong to the host and its justice.
use fde_types::{PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::logistics::ensure;
use super::{LifeChange, StatusObservation, World, WorldError};
use crate::people::{LifeState, Regard};

/// What the attacker does to the victim.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AssaultHarm {
    /// An injury of `severity` (1..=100) that heals after `heal_ticks`.
    Injure {
        severity: u16,
        heal_ticks: u64,
    },
    Kill,
    /// Taken along by force. No bodily harm; who holds whom, and until
    /// when, is the host's to keep.
    Seize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssaultInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub attacker: PersonId,
    pub victim: PersonId,
    pub harm: AssaultHarm,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssaultReceipt {
    pub sequence: u64,
    pub input: AssaultInput,
    pub tick: Tick,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AssaultStore {
    receipts: Vec<AssaultReceipt>,
}

impl AssaultStore {
    pub(super) fn is_empty(&self) -> bool {
        self.receipts.is_empty()
    }
}

fn harm_ok(harm: AssaultHarm) -> bool {
    match harm {
        AssaultHarm::Injure {
            severity,
            heal_ticks,
        } => (1..=100).contains(&severity) && (1..=1_000_000).contains(&heal_ticks),
        AssaultHarm::Kill | AssaultHarm::Seize => true,
    }
}

/// The status input a killing is recorded under.
fn death_input(input_id: &str) -> String {
    format!("assault:{input_id}")
}

impl World {
    /// Every assault, in order. Never folded.
    pub fn assaults(&self) -> &[AssaultReceipt] {
        &self.assault_journal.receipts
    }

    /// The living `attacker` injures or kills the living `victim`. A killing
    /// is a death like any other. An exact retry returns the first receipt.
    pub fn assault(&mut self, input: AssaultInput) -> Result<AssaultReceipt, WorldError> {
        if let Some(receipt) = self
            .assaults()
            .iter()
            .find(|receipt| receipt.input.input_id == input.input_id)
        {
            return if receipt.input == input {
                Ok(receipt.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| {
            if input.observed_at != world.tick
                || input.input_id.trim().is_empty()
                || input.source.trim().is_empty()
                || input.proof.trim().is_empty()
            {
                return Err(WorldError::InvalidObservation);
            }
            let alive = |person: PersonId| {
                world
                    .people
                    .get(&person)
                    .is_some_and(|person| person.life == LifeState::Alive)
            };
            ensure(
                input.attacker != input.victim
                    && alive(input.attacker)
                    && alive(input.victim)
                    && harm_ok(input.harm),
                WorldError::InvalidBinding,
            )?;
            match input.harm {
                AssaultHarm::Injure {
                    severity,
                    heal_ticks,
                } => {
                    let until = world
                        .tick
                        .get()
                        .checked_add(heal_ticks)
                        .map(Tick::new)
                        .ok_or(WorldError::Overflow)?;
                    world
                        .people
                        .get_mut(&input.victim)
                        .ok_or(WorldError::MissingPerson(input.victim))?
                        .injure(severity, until)
                        .map_err(WorldError::People)?;
                }
                AssaultHarm::Seize => {}
                AssaultHarm::Kill => {
                    world.apply_status_inner(StatusObservation {
                        input_id: death_input(&input.input_id),
                        subject: input.victim,
                        observed_at: world.tick,
                        change: LifeChange::Dead,
                        source: input.source.clone(),
                        proof: input.proof.clone(),
                    })?;
                }
            }
            let sequence = u64::try_from(world.assault_journal.receipts.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(WorldError::Overflow)?;
            let receipt = AssaultReceipt {
                sequence,
                tick: world.tick,
                input,
            };
            world.assault_journal.receipts.push(receipt.clone());
            Ok(receipt)
        })
    }

    /// What `from` makes of `toward`: nothing where nothing is kept.
    pub fn regard(&self, from: PersonId, toward: PersonId) -> Regard {
        self.people
            .get(&from)
            .and_then(|person| person.relations.regard.get(&toward))
            .copied()
            .unwrap_or_default()
    }

    /// Move what `from` makes of `toward` by so much, each kept within 0 to
    /// 100. What moves it, and by how much, is the host's to say.
    pub fn shift_regard(
        &mut self,
        from: PersonId,
        toward: PersonId,
        trust: i16,
        hostility: i16,
    ) -> Result<Regard, WorldError> {
        ensure(
            from != toward && self.people.contains_key(&toward),
            WorldError::InvalidBinding,
        )?;
        let person = self
            .people
            .get_mut(&from)
            .ok_or(WorldError::MissingPerson(from))?;
        let now = person
            .relations
            .regard
            .get(&toward)
            .copied()
            .unwrap_or_default();
        let next = Regard {
            trust: now.trust.saturating_add(trust).clamp(0, 100),
            hostility: now.hostility.saturating_add(hostility).clamp(0, 100),
        };
        if next == Regard::default() {
            person.relations.regard.remove(&toward);
        } else {
            person.relations.regard.insert(toward, next);
        }
        Ok(next)
    }

    /// Each record is in order and names two different known people; the
    /// victim of a killing is dead since then. What people make of each
    /// other is about somebody else who is known, within bounds, and kept
    /// only where it is anything.
    pub(super) fn validate_assaults(&self) -> Result<(), WorldError> {
        let invalid = WorldError::InvalidReceipt;
        for person in self.people.values() {
            for (toward, regard) in &person.relations.regard {
                ensure(
                    *toward != person.id
                        && self.people.contains_key(toward)
                        && (0..=100).contains(&regard.trust)
                        && (0..=100).contains(&regard.hostility)
                        && *regard != Regard::default(),
                    WorldError::InvalidBinding,
                )?;
            }
        }
        let mut last = Tick::ZERO;
        let mut inputs = std::collections::BTreeSet::new();
        for (index, receipt) in self.assault_journal.receipts.iter().enumerate() {
            let input = &receipt.input;
            ensure(
                u64::try_from(index).ok().and_then(|n| n.checked_add(1)) == Some(receipt.sequence)
                    && (last..=self.tick).contains(&receipt.tick)
                    && input.observed_at == receipt.tick
                    && inputs.insert(input.input_id.as_str())
                    && input.attacker != input.victim
                    && self.people.contains_key(&input.attacker)
                    && harm_ok(input.harm)
                    && self.people.get(&input.victim).is_some_and(|victim| {
                        input.harm != AssaultHarm::Kill
                            || matches!(victim.life, LifeState::Dead { .. })
                    }),
                invalid.clone(),
            )?;
            last = receipt.tick;
        }
        Ok(())
    }
}
