//! What counts as word from one's organization beside living together and
//! being paid: a meeting and a delivery, read from core's records.
use super::*;
use fde_core::economy::ShipmentEventKind;
use fde_core::world::CurrentPosition;
use fde_types::LocationId;

/// Where `person` has been, as the record has it: from when until before
/// when, and where. On the road or of unknown whereabouts they are nowhere.
fn stays(world: &World, person: PersonId) -> Vec<(u64, u64, LocationId)> {
    let mut stays = Vec::<(u64, u64, LocationId)>::new();
    let mut open = false;
    for event in world
        .position_history()
        .iter()
        .filter(|event| event.actor == person)
    {
        if open && let Some(last) = stays.last_mut() {
            last.1 = event.at.get();
        }
        open = false;
        if let CurrentPosition::KnownAt(place) = event.position {
            stays.push((event.at.get(), u64::MAX, place));
            open = true;
        }
    }
    stays
}

/// Whether `subject` was in one place with one of `holders` at a tick after
/// `since` and up to `now`.
pub(super) fn met(
    world: &World,
    subject: PersonId,
    holders: &[PersonId],
    (since, now): (u64, u64),
) -> bool {
    let recent = |person: PersonId| -> Vec<(u64, u64, LocationId)> {
        stays(world, person)
            .into_iter()
            .map(|(from, until, place)| {
                (
                    from.max(since.saturating_add(1)),
                    until.min(now.saturating_add(1)),
                    place,
                )
            })
            .filter(|(from, until, _)| from < until)
            .collect()
    };
    let theirs = recent(subject);
    !theirs.is_empty()
        && holders.iter().any(|holder| {
            recent(*holder).iter().any(|(from, until, place)| {
                theirs
                    .iter()
                    .any(|(came, left, at)| at == place && came.max(from) < left.min(until))
            })
        })
}

/// Whether a shipment from an account of `main` arrived after `since` and up
/// to `now`: to `subject`, or to a store of `main` at `home`.
pub(super) fn delivered(
    world: &World,
    (subject, main): (PersonId, OrganizationId),
    home: Option<LocationId>,
    (since, now): (u64, u64),
) -> bool {
    let economy = world.economy();
    let own = AccountOwner::Organization(main);
    economy
        .shipment_events
        .iter()
        .rev()
        .take_while(|event| event.tick.get() > since)
        .filter(|event| event.kind == ShipmentEventKind::Arrived && event.tick.get() <= now)
        .filter_map(|event| economy.shipments.get(&event.shipment))
        .any(|sent| {
            let from = economy.accounts.get(&sent.from).map(|row| row.owner);
            from == Some(own)
                && economy.accounts.get(&sent.to).is_some_and(|to| {
                    to.owner == AccountOwner::Person(subject)
                        || (to.owner == own
                            && home.is_some_and(|home| to.location == Some(home.into())))
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LaboratoryKind, LaboratoryOptions, Scenario};
    use fde_core::economy::{RouteSummary, TariffSettlement};
    use fde_core::world::{LogisticsCommand, LogisticsInput, RouteAvailability, RouteEvidence};

    const FIRM: OrganizationId = OrganizationId(1);

    #[test]
    fn a_delivery_to_them_is_word_from_it() {
        let mut scenario = Scenario::laboratory_of_kind(
            LaboratoryKind::DailyLifeLendingServitude,
            1517,
            LaboratoryOptions {
                population: 16,
                household_size: 0,
            },
            None,
        )
        .unwrap();
        let people: Vec<PersonId> = scenario.world.people().keys().copied().take(2).collect();
        let one = Quantity::from_scaled(1).unwrap();
        let economy = scenario.world.economy();
        let account = |owner: AccountOwner| {
            economy
                .accounts
                .values()
                .filter(|row| row.owner == owner)
                .map(|row| (row.id, row.location))
                .collect::<Vec<_>>()
        };
        let (to, there) = account(AccountOwner::Person(people[0]))[0];
        let there = there.expect("what they own is somewhere");
        let firm = AccountOwner::Organization(FIRM);
        let (from, resource) = account(firm)
            .iter()
            .find_map(|(id, _)| {
                economy
                    .catalogue
                    .resources
                    .iter()
                    .map(|row| row.id)
                    .find(|resource| {
                        economy
                            .try_available(*id, *resource)
                            .is_ok_and(|held| held >= one)
                    })
                    .map(|resource| (*id, resource))
            })
            .expect("the firm has something to send");
        let here = economy.accounts[&from].location.unwrap();
        let dispatched = scenario.world.tick();
        scenario
            .world
            .apply_logistics(LogisticsInput {
                input_id: "parcel".into(),
                observed_at: dispatched,
                source: "test".into(),
                proof: "parcel".into(),
                command: LogisticsCommand::Dispatch {
                    by: firm,
                    from,
                    to,
                    resource,
                    quantity: one,
                    evidence: RouteEvidence {
                        route: RouteSummary {
                            locations: vec![here, there],
                            duration: 10,
                            capacity: one,
                            risk: 0,
                            maximum_accepted_risk: 0,
                        },
                        claims: vec![],
                        availability: RouteAvailability::Open,
                        expires_at: dispatched,
                    },
                    tariff: TariffSettlement {
                        payer: from,
                        recipient: from,
                        resource,
                        amount: Quantity::ZERO,
                    },
                },
            })
            .unwrap();
        let shipment = scenario.world.logistics_receipts()[0].shipment;
        scenario.world.set_tick(Tick::new(10)).unwrap();
        scenario
            .world
            .apply_logistics(LogisticsInput {
                input_id: "parcel-lands".into(),
                observed_at: Tick::new(10),
                source: "test".into(),
                proof: "parcel-lands".into(),
                command: LogisticsCommand::Arrive { shipment },
            })
            .unwrap();
        let world = &scenario.world;
        let to_whom = |person, since, now| delivered(world, (person, FIRM), None, (since, now));
        assert!(to_whom(people[0], 9, 12));
        // Nobody else's, not from anybody else, and not for ever.
        assert!(!to_whom(people[1], 9, 12));
        assert!(!delivered(
            world,
            (people[0], OrganizationId(2)),
            None,
            (9, 12)
        ));
        assert!(!to_whom(people[0], 10, 12));
        assert!(!to_whom(people[0], 5, 9));
    }
}
