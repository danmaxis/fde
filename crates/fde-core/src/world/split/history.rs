//! Historical replay for split validation: the ordered lifecycle timeline,
//! membership and office positions at an operation phase, board standing and
//! ledger-derived holdings at a ledger boundary.

use super::*;

impl World {
    /// Ordered journal entries and applied splits. A split with journal
    /// length `k` sits after entry `k` and before entry `k + 1`.
    pub(super) fn lifecycle_timeline(&self) -> Vec<((u64, usize), Hop<'_>)> {
        let mut hops: Vec<_> = self
            .lifecycle_journal
            .iter()
            .map(|entry| ((entry.sequence, 0), Hop::Journal(entry)))
            .collect();
        hops.extend(
            self.split_receipts
                .iter()
                .enumerate()
                .filter(|(_, receipt)| receipt.outcome == SplitOutcome::Split)
                .map(|(index, receipt)| {
                    (
                        (receipt.lifecycle_sequence, index.saturating_add(1)),
                        Hop::Split(receipt),
                    )
                }),
        );
        hops.sort_by_key(|(key, _)| *key);
        hops
    }

    /// Membership immediately before an operation: journal entries through
    /// `lifecycle_sequence` and split receipts before `split_floor` have run.
    /// Replay each possible bootstrap tenure against the actual membership rows;
    /// zero-length rows alone cannot tell a split from a same-tick merge-back.
    pub(in crate::world) fn member_at_transformation_phase(
        &self,
        organization: OrganizationId,
        person: PersonId,
        tick: Tick,
        lifecycle_sequence: u64,
        split_floor: usize,
    ) -> bool {
        let departure_floor = self
            .departure_receipts()
            .iter()
            .take_while(|r| {
                (r.lifecycle_entries_before as u64, r.split_receipts_before)
                    <= (lifecycle_sequence, split_floor)
            })
            .count();
        self.member_at_departure_phase(
            organization,
            person,
            tick,
            lifecycle_sequence,
            split_floor,
            departure_floor,
        )
    }

    pub(in crate::world) fn member_at_departure_phase(
        &self,
        organization: OrganizationId,
        person: PersonId,
        tick: Tick,
        lifecycle_sequence: u64,
        split_floor: usize,
        departure_floor: usize,
    ) -> bool {
        self.membership_replay_at_phase(
            organization,
            person,
            tick,
            lifecycle_sequence,
            split_floor,
            departure_floor,
        )
        .is_some_and(|replay| replay.matches)
    }

    /// Each emitted row is owned by one L/S hop in the same exact per-person
    /// chain used by historical authorization. Identical tuples are retained
    /// as separate occurrences, with distinct journal/split positions.
    pub(in crate::world) fn transformation_membership_endings_after(
        &self,
        lifecycle_floor: usize,
        split_floor: usize,
        bootstrap: &[MembershipEnding],
    ) -> Result<Vec<MembershipEnding>, WorldError> {
        let mut endings = Vec::new();
        for person in self.people.keys() {
            let mut imported: Vec<_> = bootstrap
                .iter()
                .filter(|row| row.1 == *person)
                .copied()
                .collect();
            let mut relevant = self
                .departure_receipts()
                .iter()
                .any(|r| r.input.subject == *person)
                || self.split_receipts.iter().skip(split_floor).any(|r| {
                    r.outcome == SplitOutcome::Split && r.request.members.contains(person)
                });
            for org in self.institutions.organizations.values() {
                for row in org.members.iter().filter(|m| m.person == *person) {
                    if let Some(left) = row.left {
                        let ending = (org.id, *person, row.joined, left);
                        if let Some(index) = imported.iter().position(|r| *r == ending) {
                            imported.remove(index);
                        } else {
                            relevant = true;
                        }
                    }
                }
            }
            let Some(owner) = self
                .institutions
                .organizations
                .values()
                .find(|org| org.members.iter().any(|m| m.person == *person))
                .map(|org| org.id)
            else {
                if relevant {
                    return Err(WorldError::InvalidReceipt);
                }
                continue;
            };
            let Some(replay) = self.membership_replay_at_phase(
                owner,
                *person,
                self.tick,
                self.current_authority_sequence(),
                self.split_receipts.len(),
                self.departure_receipts().len(),
            ) else {
                if relevant {
                    return Err(WorldError::InvalidReceipt);
                }
                continue;
            };
            endings.extend(replay.endings.into_iter().filter_map(|(key, row)| {
                let imported = if key.1 == 0 {
                    key.0 <= lifecycle_floor as u64
                } else {
                    key.1 <= split_floor
                };
                (!imported).then_some(row)
            }));
        }
        Ok(endings)
    }

    pub(super) fn membership_replay_at_phase(
        &self,
        organization: OrganizationId,
        person: PersonId,
        tick: Tick,
        lifecycle_sequence: u64,
        split_floor: usize,
        departure_floor: usize,
    ) -> Option<MembershipReplay> {
        // Departure ends a membership and a joining begins one; neither is an
        // office relocation. At equal L/S positions the departure journal
        // sequence orders them: departure `n` sits at `2n`, and a joining made
        // after `n` departures at `2n + 1`.
        let mut timeline: Vec<_> = self
            .lifecycle_timeline()
            .into_iter()
            .map(|(key, hop)| ((key.0, key.1, 0), Some(hop), None, None))
            .collect();
        timeline.extend(
            self.departure_receipts()
                .iter()
                .enumerate()
                .map(|(index, r)| {
                    (
                        (
                            r.lifecycle_entries_before as u64,
                            r.split_receipts_before,
                            2 * (index + 1),
                        ),
                        None,
                        Some(r),
                        None,
                    )
                }),
        );
        timeline.extend(
            self.join_receipts()
                .iter()
                .filter(|r| r.input.subject == person)
                .map(|r| {
                    (
                        (
                            r.lifecycle_entries_before as u64,
                            r.split_receipts_before,
                            2 * r.departures_before + 1,
                        ),
                        None,
                        None,
                        Some((r.input.organization, r.input.observed_at)),
                    )
                }),
        );
        // A founding begins its founders' memberships as a joining does.
        timeline.extend(
            self.foundings()
                .iter()
                .filter(|r| r.input.founders.contains(&person))
                .map(|r| {
                    (
                        (
                            r.lifecycle_entries_before as u64,
                            r.split_receipts_before,
                            2 * r.departures_before + 1,
                        ),
                        None,
                        None,
                        Some((r.organization, r.input.observed_at)),
                    )
                }),
        );
        timeline.sort_by_key(|(key, _, _, _)| *key);
        let Some((_, first, departure, joining)) = timeline.first() else {
            let matches = self
                .institutions
                .organizations
                .get(&organization)
                .is_some_and(|org| {
                    org.members.iter().any(|row| {
                        row.person == person
                            && row.joined <= tick
                            && row.left.is_none_or(|left| left >= tick)
                    })
                });
            return Some(MembershipReplay {
                matches,
                endings: vec![],
                ambiguous_endings: false,
            });
        };
        let first_tick = match first {
            Some(Hop::Journal(entry)) => entry.tick,
            Some(Hop::Split(receipt)) => receipt.request.tick,
            None => match (departure, joining) {
                (Some(departure), _) => departure.input.observed_at,
                (None, Some((_, began))) => *began,
                (None, None) => return None,
            },
        };
        let rows: Vec<_> = self
            .institutions
            .organizations
            .iter()
            .flat_map(|(id, org)| {
                org.members
                    .iter()
                    .filter(move |row| row.person == person)
                    .map(move |row| (*id, row.joined, row.left))
            })
            .collect();
        let phase = (lifecycle_sequence, split_floor, 2 * departure_floor + 1);
        let mut best: Option<(usize, MembershipReplay)> = None;
        // Someone who joined may have begun with no organization at all.
        let unfactioned = timeline
            .iter()
            .any(|(_, _, _, joining)| joining.is_some())
            .then_some(None);
        for initial in rows.iter().copied().map(Some).chain(unfactioned) {
            if let Some((_, joined, left)) = initial
                && (joined > first_tick || left.is_some_and(|left| left < first_tick))
            {
                continue;
            }
            let mut remaining = rows.clone();
            let mut current = initial.map(|(organization, _, _)| organization);
            let mut start = initial.map_or(Tick::ZERO, |(_, joined, _)| joined);
            let mut at_phase = current.filter(|_| start <= tick);
            let mut consumed = 0usize;
            let mut endings = Vec::new();
            let mut valid = true;
            for (key, hop, departure, joining) in &timeline {
                if let Some((joined, began)) = joining {
                    if current.is_some() {
                        valid = false;
                        break;
                    }
                    current = Some(*joined);
                    start = *began;
                    if *key <= phase && start <= tick {
                        at_phase = current;
                    }
                    continue;
                }
                if let Some(departure) = departure {
                    if departure.input.subject != person {
                        continue;
                    }
                    if current != Some(departure.input.organization) || start != departure.joined_at
                    {
                        valid = false;
                        break;
                    }
                    let Some(index) = remaining.iter().position(|row| {
                        *row == (
                            departure.input.organization,
                            start,
                            Some(departure.input.observed_at),
                        )
                    }) else {
                        valid = false;
                        break;
                    };
                    remaining.remove(index);
                    consumed += 1;
                    current = None;
                    if *key <= phase && departure.input.observed_at <= tick {
                        at_phase = None;
                    }
                    continue;
                }
                let hop = hop.as_ref().expect("transformation hop");
                let (source, target, at, selected) = match hop {
                    Hop::Journal(entry) => (entry.source, entry.successor, entry.tick, false),
                    Hop::Split(receipt) => (
                        receipt.request.source,
                        receipt.request.target,
                        receipt.request.tick,
                        receipt.request.members.contains(&person),
                    ),
                };
                if selected && current != Some(source) {
                    valid = false;
                    break;
                }
                if current == Some(source) && (selected || matches!(hop, Hop::Journal(_))) {
                    let Some(index) = remaining
                        .iter()
                        .position(|row| *row == (source, start, Some(at)))
                    else {
                        valid = false;
                        break;
                    };
                    remaining.remove(index);
                    consumed += 1;
                    endings.push(((key.0, key.1), (source, person, start, at)));
                    current = Some(target);
                    start = at;
                }
                if *key <= phase && at <= tick {
                    at_phase = current;
                }
            }
            if !valid
                || self
                    .people
                    .get(&person)
                    .and_then(|p| p.relations.membership)
                    != current
            {
                continue;
            }
            if let Some(current) = current {
                let Some(index) = remaining
                    .iter()
                    .position(|row| *row == (current, start, None))
                else {
                    continue;
                };
                remaining.remove(index);
                consumed += 1;
            }
            if remaining
                .iter()
                .any(|(_, _, left)| left.is_none_or(|left| left > first_tick))
            {
                continue;
            }
            let matches = at_phase == Some(organization);
            match &mut best {
                Some((score, replay)) if *score == consumed => {
                    replay.matches &= matches;
                    replay.ambiguous_endings |= replay.endings != endings;
                }
                Some((score, _)) if *score > consumed => {}
                _ => {
                    best = Some((
                        consumed,
                        MembershipReplay {
                            matches,
                            endings,
                            ambiguous_endings: false,
                        },
                    ))
                }
            }
        }
        best.and_then(|(_, replay)| (!replay.ambiguous_endings).then_some(replay))
    }

    /// Where an office ends up after the lifecycle position `after`, following
    /// merge/dissolution remaps and split moves in order. `after` is
    /// `(journal sequence, 0)` for a journal entry.
    pub(in crate::world) fn office_location_after(
        &self,
        mut organization: OrganizationId,
        mut office: OfficeId,
        after: (u64, usize),
    ) -> (OrganizationId, OfficeId) {
        for (key, hop) in self.lifecycle_timeline() {
            if key <= after {
                continue;
            }
            match hop {
                Hop::Journal(entry) if entry.source == organization => {
                    if let Some((_, mapped)) =
                        entry.office_remaps.iter().find(|(old, _)| *old == office)
                    {
                        organization = entry.successor;
                        office = *mapped;
                    }
                }
                Hop::Split(receipt)
                    if receipt.request.source == organization
                        && receipt.request.offices.contains(&office) =>
                {
                    organization = receipt.request.target;
                }
                _ => {}
            }
        }
        (organization, office)
    }

    /// Bounded view of the same office-only remap chain. Departure does not
    /// relocate an office; its bootstrap projection follows only these hops.
    pub(in crate::world) fn office_location_between(
        &self,
        mut organization: OrganizationId,
        mut office: OfficeId,
        after: (u64, usize),
        through: (u64, usize),
    ) -> (OrganizationId, OfficeId) {
        for (key, hop) in self.lifecycle_timeline() {
            if key <= after || key > through {
                continue;
            }
            match hop {
                Hop::Journal(entry) if entry.source == organization => {
                    if let Some((_, mapped)) =
                        entry.office_remaps.iter().find(|(old, _)| *old == office)
                    {
                        organization = entry.successor;
                        office = *mapped;
                    }
                }
                Hop::Split(receipt)
                    if receipt.request.source == organization
                        && receipt.request.offices.contains(&office) =>
                {
                    organization = receipt.request.target;
                }
                _ => {}
            }
        }
        (organization, office)
    }

    /// Undo, on an office-id map, every applied split positioned after the
    /// journal entry `sequence` that has not yet been undone. Used while
    /// replaying the journal backward.
    pub(in crate::world) fn unwind_splits_after(
        &self,
        offices: &mut BTreeMap<OrganizationId, BTreeSet<OfficeId>>,
        remaining: &mut Vec<&SplitReceipt>,
        sequence: u64,
    ) -> Result<(), WorldError> {
        while remaining
            .last()
            .is_some_and(|receipt| receipt.lifecycle_sequence >= sequence)
        {
            let receipt = remaining.pop().expect("checked above");
            let request = &receipt.request;
            let target = offices
                .get_mut(&request.target)
                .ok_or(WorldError::InvalidReference)?;
            if let Some(clone) = request.target_office_id
                && !target.remove(&clone)
            {
                return Err(WorldError::InvalidReference);
            }
            for office in &request.offices {
                if !target.remove(office) {
                    return Err(WorldError::InvalidReference);
                }
            }
            offices
                .get_mut(&request.source)
                .ok_or(WorldError::InvalidReference)?
                .extend(request.offices.iter().copied());
        }
        Ok(())
    }

    /// Applied splits, newest last.
    pub(in crate::world) fn applied_splits(&self) -> Vec<&SplitReceipt> {
        self.split_receipts
            .iter()
            .filter(|receipt| receipt.outcome == SplitOutcome::Split)
            .collect()
    }

    /// Undo later weight transfers, including the current split when validating
    /// its pre-operation state. Mergers retain source weights as history but
    /// copy them to the successor; splits remove them from the source.
    pub(super) fn board_weights_at_transformation_phase(
        &self,
        organization: OrganizationId,
        lifecycle_sequence: u64,
        split_floor: usize,
    ) -> Result<BTreeMap<PersonId, u64>, WorldError> {
        let departures = self
            .departure_receipts()
            .iter()
            .take_while(|r| {
                (r.lifecycle_entries_before as u64, r.split_receipts_before)
                    <= (lifecycle_sequence, split_floor)
            })
            .count();
        self.board_weights_at_departure_phase(
            organization,
            lifecycle_sequence,
            split_floor,
            departures,
        )
    }

    pub(in crate::world) fn board_weights_at_departure_phase(
        &self,
        organization: OrganizationId,
        lifecycle_sequence: u64,
        split_floor: usize,
        departure_floor: usize,
    ) -> Result<BTreeMap<PersonId, u64>, WorldError> {
        self.board_standing_at_phase(lifecycle_sequence, split_floor, departure_floor)?
            .remove(&organization)
            .ok_or(WorldError::InvalidReference)
    }

    /// L/S keys already bind to shared-history markers; the departure floor is
    /// obtained from that same log. Undo each actual standing ending at its
    /// position, before undoing the preceding copy/removal transformations.
    pub(in crate::world) fn board_standing_at_phase(
        &self,
        lifecycle_sequence: u64,
        split_floor: usize,
        departure_floor: usize,
    ) -> Result<BoardStanding, WorldError> {
        let mut weights: BoardStanding = self
            .institutions
            .organizations
            .iter()
            .map(|(id, org)| (*id, org.board_weights.iter().copied().collect()))
            .collect();
        let mut timeline: Vec<_> = self
            .lifecycle_timeline()
            .into_iter()
            .map(|(key, hop)| ((key.0, key.1, 0), Some(hop), None))
            .collect();
        timeline.extend(
            self.departure_receipts()
                .iter()
                .enumerate()
                .map(|(index, receipt)| {
                    (
                        (
                            receipt.lifecycle_entries_before as u64,
                            receipt.split_receipts_before,
                            index + 1,
                        ),
                        None,
                        Some(receipt),
                    )
                }),
        );
        timeline.sort_by_key(|(key, _, _)| *key);
        for (key, hop, departure) in timeline.into_iter().rev() {
            if key <= (lifecycle_sequence, split_floor, departure_floor) {
                break;
            }
            if let Some(receipt) = departure {
                if let Some(weight) = receipt.ended_board_weight {
                    check(
                        weight > 0
                            && weights
                                .get_mut(&receipt.input.organization)
                                .ok_or(WorldError::InvalidReference)?
                                .insert(receipt.input.subject, weight)
                                .is_none(),
                    )?;
                }
                continue;
            }
            match hop.expect("board transformation hop") {
                Hop::Journal(entry) => {
                    let moved = weights
                        .get(&entry.source)
                        .ok_or(WorldError::InvalidReference)?
                        .clone();
                    let successor = weights
                        .get_mut(&entry.successor)
                        .ok_or(WorldError::InvalidReference)?;
                    for (person, weight) in moved {
                        check(successor.remove(&person) == Some(weight))?;
                    }
                }
                Hop::Split(receipt) => {
                    let target = weights
                        .get_mut(&receipt.request.target)
                        .ok_or(WorldError::InvalidReference)?;
                    check(
                        target
                            .iter()
                            .map(|(p, w)| (*p, *w))
                            .eq(receipt.moved_board_weights.iter().copied()),
                    )?;
                    target.clear();
                    let source = weights
                        .get_mut(&receipt.request.source)
                        .ok_or(WorldError::InvalidReference)?;
                    for (person, weight) in &receipt.moved_board_weights {
                        check(
                            *weight > 0
                                && receipt.request.members.contains(person)
                                && source.insert(*person, *weight).is_none(),
                        )?;
                    }
                }
            }
        }
        Ok(weights)
    }

    /// Only spendable stock at the exact operation boundary. Reservation
    /// settlement and shipment loss do not debit available stock a second time.
    pub(in crate::world) fn ledger_available_at(
        &self,
        accounts: &[AccountId],
        boundary: u64,
    ) -> Result<Vec<(ResourceId, Quantity)>, WorldError> {
        crate::cost::record_availability_rows(self.economy.ledger.len() as u64);
        let mut totals = BTreeMap::<ResourceId, i128>::new();
        // Folded rows are answered by the opening; a boundary inside them is
        // no longer answerable.
        if let Some(opening) = self.economy.opening() {
            if boundary < opening.through.0 {
                return Err(WorldError::InvalidReference);
            }
            for account in accounts {
                for (resource, balance) in opening.balances.get(account).into_iter().flatten() {
                    let total = totals.entry(*resource).or_default();
                    *total = total
                        .checked_add(i128::from(balance.available.scaled()))
                        .ok_or(WorldError::Overflow)?;
                }
            }
        }
        for entry in self
            .economy
            .ledger
            .iter()
            .filter(|entry| entry.id.0 <= boundary)
        {
            let (debit, credit) = available_effect(&entry.operation)?;
            let selected = |account: Option<AccountId>| {
                account.is_some_and(|account| accounts.binary_search(&account).is_ok())
            };
            let sign = i128::from(credit && selected(entry.to))
                - i128::from(debit && selected(entry.from));
            let total = totals.entry(entry.resource).or_default();
            *total = total
                .checked_add(sign * i128::from(entry.quantity.scaled()))
                .ok_or(WorldError::Overflow)?;
        }
        totals
            .into_iter()
            .filter(|(_, amount)| *amount != 0)
            .map(|(resource, amount)| available_quantity(resource, amount))
            .collect()
    }

    /// Per-resource totals of `accounts` at a ledger watermark, re-derived from
    /// the canonical ledger rather than from current balances.
    pub(super) fn ledger_totals_at(
        &self,
        accounts: &[AccountId],
        boundary: u64,
    ) -> Result<Vec<(ResourceId, Quantity)>, WorldError> {
        let mut totals = BTreeMap::<ResourceId, i128>::new();
        let mut apply = |resource: ResourceId, quantity: Quantity, sign: i128| {
            let total = totals.entry(resource).or_insert(0);
            *total = total
                .checked_add(sign * i128::from(quantity.scaled()))
                .ok_or(WorldError::Overflow)?;
            Ok::<(), WorldError>(())
        };
        if let Some(opening) = self.economy.opening() {
            if boundary < opening.through.0 {
                return Err(WorldError::InvalidReference);
            }
            for account in accounts {
                for (resource, balance) in opening.balances.get(account).into_iter().flatten() {
                    apply(*resource, balance.total, 1)?;
                }
            }
        }
        for entry in self
            .economy
            .ledger
            .iter()
            .filter(|entry| entry.id.0 <= boundary)
        {
            let tracked =
                |account: Option<AccountId>| account.is_some_and(|id| accounts.contains(&id));
            match entry.movement {
                LedgerMovement::Source if tracked(entry.to) => {
                    apply(entry.resource, entry.quantity, 1)?
                }
                LedgerMovement::Sink if tracked(entry.from) => {
                    apply(entry.resource, entry.quantity, -1)?
                }
                LedgerMovement::Transfer => {
                    if tracked(entry.to) {
                        apply(entry.resource, entry.quantity, 1)?;
                    }
                    if tracked(entry.from) {
                        apply(entry.resource, entry.quantity, -1)?;
                    }
                }
                _ => {}
            }
        }
        totals
            .into_iter()
            .filter(|(_, total)| *total != 0)
            .map(|(resource, total)| {
                let scaled = i64::try_from(total).map_err(|_| WorldError::Overflow)?;
                Ok((
                    resource,
                    Quantity::from_scaled(scaled).ok_or(WorldError::Overflow)?,
                ))
            })
            .collect()
    }
}

fn available_effect(operation: &str) -> Result<(bool, bool), WorldError> {
    crate::economy::available_effect(operation).ok_or(WorldError::InvalidReference)
}

fn available_quantity(
    resource: ResourceId,
    amount: i128,
) -> Result<(ResourceId, Quantity), WorldError> {
    let amount = i64::try_from(amount).map_err(|_| WorldError::Overflow)?;
    let quantity = Quantity::from_scaled(amount).ok_or(WorldError::InvalidReference)?;
    Ok((resource, quantity))
}

/// [`World::ledger_available_at`] for one account at boundaries that only move
/// forward: the ledger is read once in total instead of once per question.
/// Every answer and error equals the per-question derivation; a ledger out of
/// id order or a boundary that moves back is answered by that derivation.
pub(in crate::world) struct AvailableSweep {
    in_order: bool,
    next: usize,
    boundary: u64,
    /// Rows at or before this id were folded into the opening.
    floor: u64,
    totals: BTreeMap<(AccountId, ResourceId), i128>,
}

impl AvailableSweep {
    pub(in crate::world) fn new(world: &World) -> Self {
        let ledger = &world.economy.ledger;
        Self {
            in_order: ledger.windows(2).all(|pair| pair[0].id < pair[1].id),
            next: 0,
            boundary: 0,
            floor: world.economy.opening().map_or(0, |o| o.through.0),
            totals: world
                .economy
                .opening()
                .into_iter()
                .flat_map(|opening| &opening.balances)
                .flat_map(|(account, held)| {
                    held.iter().map(|(resource, balance)| {
                        (
                            (*account, *resource),
                            i128::from(balance.available.scaled()),
                        )
                    })
                })
                .collect(),
        }
    }

    pub(in crate::world) fn available_at(
        &mut self,
        world: &World,
        account: AccountId,
        boundary: u64,
    ) -> Result<Vec<(ResourceId, Quantity)>, WorldError> {
        if !self.in_order || boundary < self.boundary || boundary < self.floor {
            return world.ledger_available_at(&[account], boundary);
        }
        self.boundary = boundary;
        let ledger = &world.economy.ledger;
        let start = self.next;
        while let Some(entry) = ledger.get(self.next).filter(|e| e.id.0 <= boundary) {
            let (debit, credit) = available_effect(&entry.operation)?;
            let amount = i128::from(entry.quantity.scaled());
            for (applies, holder, sign) in [(debit, entry.from, -1), (credit, entry.to, 1)] {
                if let Some(holder) = holder.filter(|_| applies) {
                    let total = self.totals.entry((holder, entry.resource)).or_default();
                    *total = total
                        .checked_add(sign * amount)
                        .ok_or(WorldError::Overflow)?;
                }
            }
            self.next += 1;
        }
        crate::cost::record_availability_rows((self.next - start) as u64);
        self.totals
            .range((account, ResourceId(0))..=(account, ResourceId(u64::MAX)))
            .filter(|(_, amount)| **amount != 0)
            .map(|((_, resource), amount)| available_quantity(*resource, *amount))
            .collect()
    }
}
