//! Explicit canonical information delivery and audience-specific perception.
//! Provenance is an audit assertion, not authentication or a rumor scheduler.
use std::collections::{BTreeMap, BTreeSet};

use fde_types::{OrganizationId, PersonId, Tick};
use serde::{Deserialize, Serialize};

use super::{World, WorldError};
use crate::{
    institutions::Institutions,
    people::{
        Belief, Individual, ReputationCause, ReputationChange, ReputationEvent, ReputationRecord,
        SocialChange, SocialStanding, WorldFact,
    },
};

const BOOTSTRAP: &str = "world_social_bootstrap:";
const PHASE: &str = "world_social_phase:";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SocialInput {
    pub input_id: String,
    pub observed_at: Tick,
    pub source: String,
    pub proof: String,
    pub command: SocialCommand,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum SocialCommand {
    ObserveFact {
        person: PersonId,
        fact: WorldFact,
    },
    /// An explicit delivered message, not a physical conversation action.
    TransferBelief {
        from: PersonId,
        to: PersonId,
        subject: String,
    },
    AdjustReputation {
        person: PersonId,
        audience: OrganizationId,
        delta: i16,
        cause: ReputationCause,
        source_person: PersonId,
        confidence: u8,
    },
    AdjustSocialStanding {
        person: PersonId,
        audience: OrganizationId,
        trust_delta: i16,
        fear_delta: i16,
        cause: ReputationCause,
        source_person: PersonId,
        confidence: u8,
    },
}

impl SocialCommand {
    fn target(&self) -> PersonId {
        match *self {
            Self::ObserveFact { person, .. }
            | Self::AdjustReputation { person, .. }
            | Self::AdjustSocialStanding { person, .. } => person,
            Self::TransferBelief { to, .. } => to,
        }
    }
}

/// Only the social projection is journaled; legal/activity/location state has
/// its own authorities and must not be frozen into this bootstrap.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SocialState {
    pub beliefs: BTreeMap<String, Belief>,
    pub reputation_by_audience: BTreeMap<OrganizationId, ReputationRecord>,
    pub social_by_audience: BTreeMap<OrganizationId, SocialStanding>,
    pub reputation_history: Vec<ReputationEvent>,
}

impl SocialState {
    fn capture(p: &Individual) -> Self {
        Self {
            beliefs: p.beliefs.clone(),
            reputation_by_audience: p.reputation_by_audience.clone(),
            social_by_audience: p.social_by_audience.clone(),
            reputation_history: p.reputation_history.clone(),
        }
    }

    fn install(&self, p: &mut Individual) {
        p.beliefs = self.beliefs.clone();
        p.reputation_by_audience = self.reputation_by_audience.clone();
        p.social_by_audience = self.social_by_audience.clone();
        p.reputation_history = self.reputation_history.clone();
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SocialReceipt {
    pub version: u32,
    pub sequence: u64,
    pub input: SocialInput,
    pub phase_history_index: usize,
    pub lifecycle_entries_before: usize,
    pub split_receipts_before: usize,
    pub result: SocialState,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SocialStore {
    version: u32,
    bootstrap_tick: Tick,
    bootstrap_history_index: Option<usize>,
    bootstrap_split_receipts: usize,
    bootstrap: BTreeMap<PersonId, SocialState>,
    receipts: Vec<SocialReceipt>,
}

fn encode<T: Serialize>(prefix: &str, value: &T) -> Result<String, WorldError> {
    Ok(format!(
        "{prefix}{}",
        serde_json::to_string(value).map_err(|_| WorldError::InvalidReceipt)?
    ))
}

impl SocialStore {
    pub(super) fn bootstrap(
        people: &BTreeMap<PersonId, Individual>,
        tick: Tick,
        splits: usize,
    ) -> Self {
        Self {
            version: 1,
            bootstrap_tick: tick,
            bootstrap_history_index: None,
            bootstrap_split_receipts: splits,
            bootstrap: people
                .iter()
                .map(|(id, p)| (*id, SocialState::capture(p)))
                .collect(),
            receipts: vec![],
        }
    }

    fn bootstrap_marker(&self) -> Result<String, WorldError> {
        encode(
            BOOTSTRAP,
            &(
                self.version,
                self.bootstrap_tick,
                self.bootstrap_history_index,
                self.bootstrap_split_receipts,
                &self.bootstrap,
            ),
        )
    }
}

fn apply(
    people: &mut BTreeMap<PersonId, Individual>,
    input: &SocialInput,
    institutions: &Institutions,
) -> Result<(), WorldError> {
    let target = input.command.target();
    if !people.contains_key(&target) {
        return Err(WorldError::MissingPerson(target));
    }
    match &input.command {
        SocialCommand::ObserveFact { fact, .. } => {
            people
                .get_mut(&target)
                .expect("checked target")
                .observe(fact, input.observed_at)
                .map_err(WorldError::People)?;
        }
        SocialCommand::TransferBelief { from, subject, .. } => {
            let sender = people
                .get(from)
                .ok_or(WorldError::MissingPerson(*from))?
                .clone();
            sender
                .transfer_belief(
                    people.get_mut(&target).expect("checked target"),
                    subject,
                    input.observed_at,
                )
                .map_err(WorldError::People)?;
        }
        SocialCommand::AdjustReputation {
            audience,
            delta,
            cause,
            source_person,
            confidence,
            ..
        } => {
            check_provenance(people, institutions, *audience, *source_person)?;
            people
                .get_mut(&target)
                .expect("checked target")
                .adjust_reputation(ReputationChange::new(
                    *audience,
                    *delta,
                    *cause,
                    *source_person,
                    *confidence,
                    input.observed_at,
                ))
                .map_err(WorldError::People)?;
        }
        SocialCommand::AdjustSocialStanding {
            audience,
            trust_delta,
            fear_delta,
            cause,
            source_person,
            confidence,
            ..
        } => {
            check_provenance(people, institutions, *audience, *source_person)?;
            people
                .get_mut(&target)
                .expect("checked target")
                .adjust_social_standing(SocialChange {
                    audience: *audience,
                    trust_delta: *trust_delta,
                    fear_delta: *fear_delta,
                    source: *source_person,
                    confidence: *confidence,
                    cause: *cause,
                    tick: input.observed_at,
                })
                .map_err(WorldError::People)?;
        }
    }
    Ok(())
}

fn check_provenance(
    people: &BTreeMap<PersonId, Individual>,
    institutions: &Institutions,
    audience: OrganizationId,
    source: PersonId,
) -> Result<(), WorldError> {
    if !people.contains_key(&source) {
        return Err(WorldError::MissingPerson(source));
    }
    if !institutions.organizations.contains_key(&audience) {
        return Err(WorldError::MissingOrganization(audience));
    }
    Ok(())
}

fn valid_input(input: &SocialInput) -> bool {
    [&input.input_id, &input.source, &input.proof]
        .iter()
        .all(|s| !s.trim().is_empty() && s.trim() == s.as_str() && !s.chars().any(char::is_control))
}

impl World {
    /// Apply one already host-ordered observation/message. No automatic legal
    /// or membership consequences, propagation, resource service or truth edit.
    pub fn apply_social(&mut self, input: SocialInput) -> Result<SocialReceipt, WorldError> {
        if let Some(receipt) = self
            .social_journal
            .receipts
            .iter()
            .find(|r| r.input.input_id == input.input_id)
        {
            return if receipt.input == input {
                Ok(receipt.clone())
            } else {
                Err(WorldError::ConflictingInput)
            };
        }
        self.transaction(|world| {
            if input.observed_at != world.tick {
                return Err(WorldError::RetrogradeTick);
            }
            if !valid_input(&input) {
                return Err(WorldError::InvalidObservation);
            }
            // Empty journals add no event to unrelated institutional replay.
            // The first actual social mutation anchors the original projection
            // before applying anything; a failed transaction publishes neither.
            if world.social_journal.bootstrap_history_index.is_none() {
                world.social_journal.bootstrap_history_index =
                    Some(world.institutions.history.len());
                world
                    .institutions
                    .history
                    .push(world.social_journal.bootstrap_marker()?);
            }
            apply(&mut world.people, &input, &world.institutions)?;
            let receipt = SocialReceipt {
                version: 1,
                sequence: u64::try_from(world.social_journal.receipts.len())
                    .map_err(|_| WorldError::Overflow)?
                    .checked_add(1)
                    .ok_or(WorldError::Overflow)?,
                result: SocialState::capture(&world.people[&input.command.target()]),
                input,
                phase_history_index: world.institutions.history.len(),
                lifecycle_entries_before: world.lifecycle_journal.len(),
                split_receipts_before: world.split_receipts.len(),
            };
            world.institutions.history.push(encode(PHASE, &receipt)?);
            world.social_journal.receipts.push(receipt.clone());
            Ok(receipt)
        })
    }

    pub fn social_receipts(&self) -> &[SocialReceipt] {
        &self.social_journal.receipts
    }

    pub(super) fn validate_social(&self) -> Result<(), WorldError> {
        let s = &self.social_journal;
        let invalid = || WorldError::InvalidReceipt;
        if s.version != 1
            || s.bootstrap_tick > self.tick
            || s.bootstrap_split_receipts > self.split_receipts.len()
            || s.bootstrap.keys().ne(self.people.keys())
            || s.bootstrap_history_index.is_none() != s.receipts.is_empty()
            || self
                .institutions
                .history
                .iter()
                .filter(|e| e.starts_with(BOOTSTRAP))
                .count()
                != usize::from(s.bootstrap_history_index.is_some())
            || self
                .institutions
                .history
                .iter()
                .filter(|e| e.starts_with(PHASE))
                .count()
                != s.receipts.len()
        {
            return Err(invalid());
        }
        if let Some(phase) = s.bootstrap_history_index
            && self.institutions.history.get(phase) != Some(&s.bootstrap_marker()?)
        {
            return Err(invalid());
        }
        let mut replay = BTreeMap::new();
        for (id, state) in &s.bootstrap {
            let mut p = Individual::new(*id, "social replay");
            state.install(&mut p);
            p.last_event_tick = Some(s.bootstrap_tick);
            p.validate().map_err(|_| invalid())?;
            for b in p.beliefs.values() {
                if b.observed_at > s.bootstrap_tick
                    || b.source.is_some_and(|id| !self.people.contains_key(&id))
                {
                    return Err(invalid());
                }
            }
            for (audience, source) in p
                .reputation_by_audience
                .iter()
                .map(|(a, r)| (*a, r.source))
                .chain(p.social_by_audience.iter().map(|(a, r)| (*a, r.source)))
                .chain(p.reputation_history.iter().map(|r| (r.audience, r.source)))
            {
                check_provenance(&self.people, &self.institutions, audience, source)?;
            }
            replay.insert(*id, p);
        }
        let mut previous_phase = s.bootstrap_history_index.unwrap_or(0);
        let mut previous_tick = s.bootstrap_tick;
        let mut ids = BTreeSet::new();
        for (index, r) in s.receipts.iter().enumerate() {
            if r.version != 1
                || u64::try_from(index).ok().and_then(|i| i.checked_add(1)) != Some(r.sequence)
                || !valid_input(&r.input)
                || !ids.insert(&r.input.input_id)
                || r.input.observed_at < previous_tick
                || r.input.observed_at > self.tick
                || r.phase_history_index <= previous_phase
                || self.institutions.history.get(r.phase_history_index) != Some(&encode(PHASE, r)?)
            {
                return Err(invalid());
            }
            self.validate_history_position(
                r.phase_history_index,
                u64::try_from(r.lifecycle_entries_before).map_err(|_| invalid())?,
                r.split_receipts_before,
                r.input.observed_at,
            )?;
            self.validate_social_phase_time(r)?;
            apply(&mut replay, &r.input, &self.institutions)?;
            if SocialState::capture(&replay[&r.input.command.target()]) != r.result {
                return Err(invalid());
            }
            previous_phase = r.phase_history_index;
            previous_tick = r.input.observed_at;
        }
        for (id, p) in &self.people {
            if SocialState::capture(p) != SocialState::capture(&replay[id]) {
                return Err(invalid());
            }
        }
        Ok(())
    }

    fn validate_social_phase_time(&self, receipt: &SocialReceipt) -> Result<(), WorldError> {
        let ordered = |phase: usize, tick: Tick| {
            if phase < receipt.phase_history_index {
                tick <= receipt.input.observed_at
            } else {
                tick >= receipt.input.observed_at
            }
        };
        for id in self.institutions.internal_groups.keys() {
            if let Some(group) = self.group_creation_receipt(*id) {
                let phase = self
                    .group_phase_index(*id)
                    .ok_or(WorldError::InvalidReceipt)?;
                if !ordered(phase, group.created_at) {
                    return Err(WorldError::InvalidReceipt);
                }
            }
        }
        for departure in self.departure_receipts() {
            if !ordered(departure.phase_history_index, departure.input.observed_at) {
                return Err(WorldError::InvalidReceipt);
            }
        }
        for operation in &self.operation_receipts {
            if let Some(phase) = operation.phase_history_index
                && !ordered(phase, operation.request.tick)
            {
                return Err(WorldError::InvalidReceipt);
            }
        }
        #[derive(Deserialize)]
        struct StatusTick {
            at: Tick,
        }
        for (phase, marker) in self.institutions.history.iter().enumerate() {
            if let Some(json) = marker.strip_prefix(super::legal::STATUS_PHASE_PREFIX) {
                let status: StatusTick =
                    serde_json::from_str(json).map_err(|_| WorldError::InvalidReceipt)?;
                if !ordered(phase, status.at) {
                    return Err(WorldError::InvalidReceipt);
                }
            }
        }
        Ok(())
    }

    /// Exact ordered projection, never a search through reputation_history.
    /// Pre-bootstrap decisions use the imported immutable score. Every later
    /// decision sees exactly the commands preceding its shared-history marker.
    pub(super) fn reputation_at_social_phase(
        &self,
        person: PersonId,
        audience: OrganizationId,
        phase: usize,
    ) -> Option<i16> {
        let mut state = self.social_journal.bootstrap.get(&person)?;
        for receipt in &self.social_journal.receipts {
            if receipt.phase_history_index >= phase {
                break;
            }
            if receipt.input.command.target() == person {
                state = &receipt.result;
            }
        }
        Some(
            state
                .reputation_by_audience
                .get(&audience)
                .map_or(0, |r| r.score),
        )
    }

    pub(super) fn reputation_at_split(
        &self,
        index: usize,
        person: PersonId,
        audience: OrganizationId,
    ) -> Option<i16> {
        match self.split_history_index(index).ok()? {
            Some(phase) => self.reputation_at_social_phase(person, audience, phase),
            None if index < self.social_journal.bootstrap_split_receipts => {
                self.social_journal.bootstrap.get(&person).map(|p| {
                    p.reputation_by_audience
                        .get(&audience)
                        .map_or(0, |r| r.score)
                })
            }
            None => None,
        }
    }
}
