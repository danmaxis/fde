use std::collections::BTreeMap;

use fde_types::{OrganizationId, PersonId, Quantity, ResourceId, Tick};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub id: PersonId,
    pub name: String,
    pub organization: Option<OrganizationId>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Organization {
    pub id: OrganizationId,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TransferEvent {
    pub tick: Tick,
    pub from: OrganizationId,
    pub to: OrganizationId,
    pub resource: ResourceId,
    pub amount: Quantity,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TickEvent {
    pub tick: Tick,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum DomainEvent {
    Transfer(TransferEvent),
    TickAdvanced(TickEvent),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransferError {
    UnknownAccount,
    SameAccount,
    InsufficientFunds,
    ArithmeticOverflow,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SocietyError {
    DuplicatePerson,
    DuplicateOrganization,
    InvalidQuantity,
    TickOverflow,
    BatchTooLarge,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Society {
    tick: Tick,
    people: BTreeMap<PersonId, Person>,
    organizations: BTreeMap<OrganizationId, Organization>,
    balances: BTreeMap<OrganizationId, BTreeMap<ResourceId, Quantity>>,
    events: Vec<DomainEvent>,
}

impl Society {
    pub const MAX_ADVANCE_BATCH: u64 = 10_000;

    pub fn new<P, O, B>(people: P, organizations: O, balances: B) -> Result<Self, SocietyError>
    where
        P: IntoIterator<Item = Person>,
        O: IntoIterator<Item = OrganizationId>,
        B: IntoIterator<Item = (OrganizationId, ResourceId, Quantity)>,
    {
        let mut state = Self {
            tick: Tick::ZERO,
            people: BTreeMap::new(),
            organizations: BTreeMap::new(),
            balances: BTreeMap::new(),
            events: Vec::new(),
        };
        for p in people {
            state.add_person(p)?;
        }
        for id in organizations {
            if state
                .organizations
                .insert(id, Organization { id })
                .is_some()
            {
                return Err(SocietyError::DuplicateOrganization);
            }
        }
        for (org, resource, amount) in balances {
            state
                .organizations
                .entry(org)
                .or_insert(Organization { id: org });
            state
                .balances
                .entry(org)
                .or_default()
                .insert(resource, amount);
        }
        Ok(state)
    }

    pub fn add_person(&mut self, person: Person) -> Result<(), SocietyError> {
        if self.people.contains_key(&person.id) {
            return Err(SocietyError::DuplicatePerson);
        }
        self.people.insert(person.id, person);
        Ok(())
    }

    pub fn people(&self) -> &BTreeMap<PersonId, Person> {
        &self.people
    }
    pub fn organizations(&self) -> &BTreeMap<OrganizationId, Organization> {
        &self.organizations
    }
    pub fn tick(&self) -> Tick {
        self.tick
    }
    pub fn events(&self) -> &[DomainEvent] {
        &self.events
    }
    pub fn balance(&self, organization: OrganizationId, resource: ResourceId) -> Option<Quantity> {
        self.balances.get(&organization)?.get(&resource).copied()
    }

    /// Transfers are atomic: both accounts are validated and arithmetic checked before mutation.
    pub fn transfer(
        &mut self,
        from: OrganizationId,
        to: OrganizationId,
        resource: ResourceId,
        amount: Quantity,
    ) -> Result<(), TransferError> {
        if from == to {
            return Err(TransferError::SameAccount);
        }
        let source = self
            .balance(from, resource)
            .ok_or(TransferError::UnknownAccount)?;
        let target = self
            .balance(to, resource)
            .ok_or(TransferError::UnknownAccount)?;
        let new_source = source
            .checked_sub(amount)
            .ok_or(TransferError::InsufficientFunds)?;
        let new_target = target
            .checked_add(amount)
            .ok_or(TransferError::ArithmeticOverflow)?;
        self.balances
            .entry(from)
            .or_default()
            .insert(resource, new_source);
        self.balances
            .entry(to)
            .or_default()
            .insert(resource, new_target);
        self.events.push(DomainEvent::Transfer(TransferEvent {
            tick: self.tick,
            from,
            to,
            resource,
            amount,
        }));
        Ok(())
    }

    /// Advance exactly `count` integer ticks and return the canonical event sequence.
    pub fn advance(&mut self, count: u64) -> Result<Vec<DomainEvent>, SocietyError> {
        if count > Self::MAX_ADVANCE_BATCH {
            return Err(SocietyError::BatchTooLarge);
        }
        let final_tick = self
            .tick
            .checked_add(count)
            .ok_or(SocietyError::TickOverflow)?;
        let mut emitted = Vec::with_capacity(count.min(usize::MAX as u64) as usize);
        while self.tick < final_tick {
            self.tick = self.tick.checked_add(1).expect("prevalidated tick range");
            let event = DomainEvent::TickAdvanced(TickEvent { tick: self.tick });
            self.events.push(event.clone());
            emitted.push(event);
        }
        Ok(emitted)
    }
}
