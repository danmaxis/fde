//! Split receipt validation: every receipt is re-derived against the state it
//! claims to have produced, including its governance verdict.

use super::*;

impl World {
    /// Cross-check every receipt against the actual state it claims to have
    /// produced, and every split artifact against a receipt.
    pub(in crate::world) fn validate_splits(&self) -> Result<(), WorldError> {
        let last_ledger = self.economy.ledger.last().map_or(0, |entry| entry.id.0);
        // Status observations record how many splits preceded them; the
        // witness must agree with the receipts' ticks and never decrease.
        let mut prior_witness = 0usize;
        for (observed_at, witness) in self.status_split_witnesses() {
            let count = witness.unwrap_or(0);
            check(
                count >= prior_witness
                    && count <= self.split_receipts.len()
                    && count
                        .checked_sub(1)
                        .is_none_or(|last| self.split_receipts[last].request.tick <= observed_at)
                    && self
                        .split_receipts
                        .get(count)
                        .is_none_or(|next| next.request.tick >= observed_at),
            )?;
            prior_witness = count;
        }
        let mut targets = BTreeSet::new();
        let mut downgraded_groups = BTreeSet::new();
        // Operating capacity tracked per organization touched by a receipt
        // that moved capacity.
        let mut tracked_capacity = BTreeMap::<OrganizationId, u64>::new();
        let mut corroborated_events = BTreeSet::<(AccountId, u64)>::new();
        let mut previous: Option<&SplitReceipt> = None;
        let mut next_entry = 0usize;
        for (index, receipt) in self.split_receipts.iter().enumerate() {
            let request = &receipt.request;
            // Journal entries at or before this receipt's lifecycle position
            // happened first; replay their capacity moves.
            while let Some(entry) = self.lifecycle_journal.get(next_entry)
                && entry.sequence <= receipt.lifecycle_sequence
            {
                self.replay_capacity_entry(entry, &mut tracked_capacity)?;
                next_entry = next_entry.saturating_add(1);
            }
            check(
                u64::try_from(index).ok().and_then(|i| i.checked_add(1)) == Some(receipt.sequence),
            )?;
            check(
                request_shape_is_valid(request)
                    && request.tick <= self.tick
                    && request.authorization.tick == request.tick
                    && request.authorization.local_scope
                    && request.authorization.amount == 0
                    && receipt.native_projection_pending
                    && receipt.support <= 100
                    && self
                        .reputation_at_split(index, request.leader, request.source)
                        .and_then(|score| u32::try_from((i32::from(score) + 100) / 2).ok())
                        == Some(receipt.support)
                    && receipt.authorization.allowed
                    && request
                        .members
                        .iter()
                        .all(|person| self.people.contains_key(person))
                    && self.people.contains_key(&request.authorization.actor),
            )?;
            if let Some(prior) = previous {
                check(
                    prior.request.tick <= request.tick
                        && prior.ledger_boundary <= receipt.ledger_boundary
                        && prior.lifecycle_sequence <= receipt.lifecycle_sequence
                        && prior.rules_revision <= receipt.rules_revision,
                )?;
            }
            previous = Some(receipt);

            // Rules, ledger and lifecycle position in force at the time.
            let snapshot = self
                .rule_snapshot(receipt.rules_revision)
                .map_err(|_| WorldError::InvalidReference)?;
            let next_snapshot = receipt.rules_revision.checked_add(1).and_then(|revision| {
                self.rules_history
                    .iter()
                    .find(|candidate| candidate.revision == revision)
            });
            check(
                snapshot.captured_at <= request.tick
                    && next_snapshot.is_none_or(|next| request.tick <= next.captured_at)
                    && snapshot.lifecycle_policy.minimum_support == receipt.minimum_support
                    && receipt.ledger_boundary >= snapshot.ledger_boundary
                    && receipt.ledger_boundary
                        <= next_snapshot.map_or(last_ledger, |next| next.ledger_boundary)
                    && (receipt.ledger_boundary == 0
                        || self
                            .economy
                            .ledger
                            .iter()
                            .any(|entry| entry.id.0 == receipt.ledger_boundary))
                    && self
                        .authority_sequence_matches_tick(receipt.lifecycle_sequence, request.tick)
                    && self.lifecycle_journal.iter().all(|entry| {
                        if entry.sequence <= receipt.lifecycle_sequence {
                            entry.rules_revision_after <= receipt.rules_revision
                        } else {
                            entry.rules_revision_before >= receipt.rules_revision
                        }
                    }),
            )?;

            let source = self
                .institutions
                .organizations
                .get(&request.source)
                .ok_or(WorldError::InvalidReference)?;
            check(request.members.iter().all(|person| {
                self.member_at_transformation_phase(
                    request.source,
                    *person,
                    request.tick,
                    receipt.lifecycle_sequence,
                    index,
                ) && self
                    .split_person_availability(*person, index, request.tick)
                    .is_some_and(|(alive, detained)| {
                        alive && (*person != request.leader || !detained)
                    })
            }))?;
            check(self.authorization_is_consistent(index, receipt, source))?;

            let refusal_cause = match &receipt.outcome {
                SplitOutcome::Denied(cause) | SplitOutcome::Downgraded { cause, .. } => {
                    Some(*cause)
                }
                SplitOutcome::Split => None,
            };
            if let Some(cause) = refusal_cause {
                // Each cause is re-derived from the source's immutable mode and
                // the support/minimum recorded under the rules snapshot.
                check(match cause {
                    SplitDenial::FixedMode => {
                        source.lifecycle_mode == LifecycleMode::Fixed
                            && matches!(receipt.outcome, SplitOutcome::Denied(_))
                    }
                    SplitDenial::InternalOnly => {
                        source.lifecycle_mode == LifecycleMode::InternalOnly
                    }
                    SplitDenial::InsufficientSupport => {
                        source.lifecycle_mode == LifecycleMode::Dynamic
                            && matches!(receipt.outcome, SplitOutcome::Denied(_))
                            && receipt.minimum_support > receipt.support
                    }
                    SplitDenial::InsufficientCapacity => {
                        let minimum = snapshot.lifecycle_policy.minimum_operating_capacity;
                        let before = receipt.source_capacity_before;
                        let requested = receipt.requested_capacity;
                        source.lifecycle_mode == LifecycleMode::Dynamic
                            && matches!(receipt.outcome, SplitOutcome::Denied(_))
                            && receipt.minimum_support <= receipt.support
                            && (before < minimum
                                || (requested > 0
                                    && before.checked_sub(requested).is_none_or(|remainder| {
                                        requested < minimum || remainder < minimum
                                    })))
                            && self.capacity_before_receipt(
                                request.source,
                                receipt.lifecycle_sequence,
                                index,
                            )? == Some(before)
                    }
                    SplitDenial::InsufficientResources => {
                        let minimum = snapshot.lifecycle_policy.minimum_operating_capacity;
                        let requested = receipt.requested_capacity;
                        source.lifecycle_mode == LifecycleMode::Dynamic
                            && matches!(receipt.outcome, SplitOutcome::Denied(_))
                            && receipt.minimum_support <= receipt.support
                            && receipt.source_capacity_before == 0
                            && !self.has_required_available(
                                &request.accounts,
                                receipt.ledger_boundary,
                                &snapshot.lifecycle_policy,
                            )?
                            && self
                                .capacity_before_receipt(
                                    request.source,
                                    receipt.lifecycle_sequence,
                                    index,
                                )?
                                .is_some_and(|actual| {
                                    actual >= minimum
                                        && (requested == 0
                                            || (requested >= minimum
                                                && actual
                                                    .checked_sub(requested)
                                                    .is_some_and(|remainder| remainder >= minimum)))
                                })
                    }
                })?;
                if let SplitOutcome::Downgraded { cause, group_id } = &receipt.outcome {
                    check(
                        *cause == SplitDenial::InternalOnly
                            && downgraded_groups.insert(*group_id)
                            && self.group_creation_receipt(*group_id).is_some_and(|group| {
                                group.created_at == request.tick
                                    && group.parent == request.source
                                    && group.leader == request.leader
                                    && group.members == request.members
                                    && group.authorization_request == request.authorization
                                    && group.authorization == receipt.authorization
                                    && group.lifecycle_sequence == receipt.lifecycle_sequence
                                    && group.rules_revision == receipt.rules_revision
                                    && usize::try_from(group.existing_split_receipts) == Ok(index)
                            }),
                    )?;
                }
                // Every named account existed and belonged to the source at
                // this receipt's position (later remaps undone, fail closed).
                for account in &request.accounts {
                    check(
                        self.owner_before_receipt(*account, receipt.lifecycle_sequence, index)?
                            == Some(AccountOwner::Organization(request.source)),
                    )?;
                }
                check(
                    receipt.moved_capacity == 0
                        && (receipt.source_capacity_before == 0
                            || receipt.outcome
                                == SplitOutcome::Denied(SplitDenial::InsufficientCapacity))
                        && receipt.moved_assets.is_empty()
                        && receipt.moved_asset_labels.is_empty()
                        && receipt.moved_contract_labels.is_empty()
                        && receipt.old_owners.is_empty()
                        && receipt.moved_resources.is_empty()
                        && receipt.moved_board_weights.is_empty()
                        && receipt.group_departures.is_empty()
                        && receipt.formation.is_none(),
                )?;
            } else {
                {
                    check(
                        source.lifecycle_mode == LifecycleMode::Dynamic
                            && receipt.minimum_support <= receipt.support
                            && targets.insert(request.target),
                    )?;
                    check(
                        strictly_ascending(&receipt.moved_assets)
                            && strictly_ascending(&receipt.moved_asset_labels)
                            && strictly_ascending(&receipt.moved_contract_labels),
                    )?;
                    check(receipt.requested_capacity == receipt.moved_capacity)?;
                    if receipt.moved_capacity == 0 {
                        check(receipt.source_capacity_before == 0)?;
                    } else {
                        let minimum = snapshot.lifecycle_policy.minimum_operating_capacity;
                        let remainder = receipt
                            .source_capacity_before
                            .checked_sub(receipt.moved_capacity)
                            .ok_or(WorldError::InvalidReference)?;
                        check(
                            receipt.moved_capacity >= minimum
                                && remainder >= minimum
                                && tracked_capacity.get(&request.source).is_none_or(|tracked| {
                                    *tracked == receipt.source_capacity_before
                                })
                                && !tracked_capacity.contains_key(&request.target),
                        )?;
                        tracked_capacity.insert(request.source, remainder);
                        tracked_capacity.insert(request.target, receipt.moved_capacity);
                    }
                    let policy = &snapshot.lifecycle_policy;
                    check(self.has_required_available(
                        &request.accounts,
                        receipt.ledger_boundary,
                        policy,
                    )?)?;
                    if let Some(formation) = &receipt.formation {
                        check(
                            valid_name(&formation.charter)
                                && formation.resource_support == receipt.moved_resources
                                && receipt.moved_capacity > 0
                                && receipt.moved_capacity >= policy.minimum_operating_capacity
                                && self
                                    .institutions
                                    .organizations
                                    .get(&request.target)
                                    .is_some_and(|target| {
                                        target.charter == [formation.charter.clone()]
                                    }),
                        )?;
                    }
                    self.validate_applied_split(
                        index,
                        receipt,
                        source,
                        snapshot.ownership_sequence,
                        next_snapshot.map(|next| next.ownership_sequence),
                        &mut corroborated_events,
                    )?;
                }
            }
        }

        for entry in &self.lifecycle_journal[next_entry.min(self.lifecycle_journal.len())..] {
            self.replay_capacity_entry(entry, &mut tracked_capacity)?;
        }
        for (organization, expected) in &tracked_capacity {
            let organization = self
                .institutions
                .organizations
                .get(organization)
                .ok_or(WorldError::InvalidReference)?;
            let actual = organization
                .capacities
                .iter()
                .filter(|(key, _)| key == "operating")
                .try_fold(0u64, |sum, (_, value)| sum.checked_add(*value))
                .ok_or(WorldError::Overflow)?;
            check(actual == *expected)?;
        }

        // No split artifact may exist without its receipt.
        for (account, events) in &self.economy.ownership_history {
            for event in events.iter().filter(|event| event.cause == SPLIT_CAUSE) {
                check(corroborated_events.contains(&(*account, event.sequence)))?;
            }
        }
        for organization in self.institutions.organizations.values() {
            for entry in &organization.history {
                let marker = |prefix: &str| -> Option<(OrganizationId, Tick)> {
                    let (other, tick) = entry.strip_prefix(prefix)?.split_once(':')?;
                    Some((
                        OrganizationId(other.parse().ok()?),
                        Tick::new(tick.parse().ok()?),
                    ))
                };
                let applied = |source: OrganizationId, target: OrganizationId, tick: Tick| {
                    self.split_receipts.iter().any(|receipt| {
                        receipt.outcome == SplitOutcome::Split
                            && receipt.request.source == source
                            && receipt.request.target == target
                            && receipt.request.tick == tick
                    })
                };
                if entry.starts_with("formed_from:") {
                    let (source, tick) =
                        marker("formed_from:").ok_or(WorldError::InvalidReference)?;
                    check(self.split_receipts.iter().any(|receipt| {
                        receipt.formation.is_some()
                            && receipt.outcome == SplitOutcome::Split
                            && receipt.request.source == source
                            && receipt.request.target == organization.id
                            && receipt.request.tick == tick
                    }))?;
                } else if entry.starts_with("split_from:") {
                    let (source, tick) =
                        marker("split_from:").ok_or(WorldError::InvalidReference)?;
                    check(applied(source, organization.id, tick))?;
                } else if entry.starts_with("split_to:") {
                    let (target, tick) = marker("split_to:").ok_or(WorldError::InvalidReference)?;
                    check(applied(organization.id, target, tick))?;
                }
            }
        }
        Ok(())
    }

    /// Replay one merge/dissolve on the tracked operating-capacity chain. The
    /// source's capacity must equal the recorded move, the dissolved source
    /// ends at zero and the successor gains exactly the moved amount. A legacy
    /// entry (nothing moved while the source still holds capacity) leaves the
    /// source untracked, as dissolved organizations were before L4b-7.
    pub(super) fn replay_capacity_entry(
        &self,
        entry: &LifecycleJournalEntry,
        tracked: &mut BTreeMap<OrganizationId, u64>,
    ) -> Result<(), WorldError> {
        let moved = entry.moved_capacity;
        // Legacy: nothing moved and no successor witness was recorded.
        if moved == 0 && entry.successor_capacity_before.is_none() {
            tracked.remove(&entry.source);
            return Ok(());
        }
        // A recorded move always carries the successor witness.
        check(entry.successor_capacity_before.is_some())?;
        check(
            tracked
                .get(&entry.source)
                .is_none_or(|value| *value == moved),
        )?;
        let base = match (
            tracked.get(&entry.successor).copied(),
            entry.successor_capacity_before,
        ) {
            (Some(known), Some(before)) => {
                check(known == before)?;
                Some(known)
            }
            (known, before) => known.or(before),
        };
        tracked.insert(entry.source, 0);
        if let Some(base) = base {
            tracked.insert(
                entry.successor,
                base.checked_add(moved).ok_or(WorldError::Overflow)?,
            );
        }
        Ok(())
    }

    pub(super) fn validate_applied_split(
        &self,
        index: usize,
        receipt: &SplitReceipt,
        source: &Organization,
        snapshot_sequence: u64,
        next_sequence: Option<u64>,
        corroborated_events: &mut BTreeSet<(AccountId, u64)>,
    ) -> Result<(), WorldError> {
        let request = &receipt.request;
        let tick = request.tick;
        let target = self
            .institutions
            .organizations
            .get(&request.target)
            .ok_or(WorldError::InvalidReference)?;
        let count = |organization: &Organization, marker: String| {
            organization
                .history
                .iter()
                .filter(|entry| **entry == marker)
                .count()
        };
        let formed_marker = format!("formed_from:{}:{}", request.source.0, tick.get());
        check(count(target, formed_marker) == usize::from(receipt.formation.is_some()))?;
        check(
            target.name == request.name
                && target.governance == request.target_governance
                && target.lifecycle_mode == LifecycleMode::Dynamic
                && count(
                    target,
                    format!("split_from:{}:{}", request.source.0, tick.get()),
                ) == 1
                && count(
                    source,
                    format!("split_to:{}:{}", request.target.0, tick.get()),
                ) == 1,
        )?;
        // Membership rows: left the source, joined the target, at the tick.
        for person in &request.members {
            check(
                source.members.iter().any(|row| {
                    row.person == *person && row.joined <= tick && row.left == Some(tick)
                }) && target
                    .members
                    .iter()
                    .any(|row| row.person == *person && row.joined == tick),
            )?;
        }
        // Offices keep their ids and are still reachable from the target.
        for office in &request.offices {
            check(
                !source
                    .offices
                    .iter()
                    .any(|candidate| candidate.id == *office),
            )?;
            let (organization, resolved) = self.office_location_after(
                request.target,
                *office,
                (receipt.lifecycle_sequence, index.saturating_add(1)),
            );
            check(
                self.institutions
                    .organizations
                    .get(&organization)
                    .is_some_and(|holder| {
                        holder
                            .offices
                            .iter()
                            .any(|candidate| candidate.id == resolved)
                    }),
            )?;
        }
        // Exactly one ownership event per moved account, in the right window.
        let expected_owners: Vec<_> = request
            .accounts
            .iter()
            .map(|account| (*account, AccountOwner::Organization(request.source)))
            .collect();
        check(receipt.old_owners == expected_owners)?;
        for account in &request.accounts {
            let history = self
                .economy
                .ownership_history(*account)
                .map_err(WorldError::Economy)?;
            let mut matching = history.iter().filter(|event| {
                event.cause == SPLIT_CAUSE
                    && event.tick == tick
                    && event.ledger_boundary.0 == receipt.ledger_boundary
                    && event.previous_owner == Some(AccountOwner::Organization(request.source))
                    && event.new_owner == AccountOwner::Organization(request.target)
            });
            let event = matching.next().ok_or(WorldError::InvalidReference)?;
            check(
                matching.next().is_none()
                    && event.sequence > snapshot_sequence
                    && next_sequence.is_none_or(|next| event.sequence <= next)
                    && corroborated_events.insert((*account, event.sequence)),
            )?;
        }
        let weights = self.board_weights_at_transformation_phase(
            request.source,
            receipt.lifecycle_sequence,
            index,
        )?;
        check(
            strictly_ascending(
                &receipt
                    .moved_board_weights
                    .iter()
                    .map(|(p, _)| *p)
                    .collect::<Vec<_>>(),
            ) && weights
                .into_iter()
                .filter(|(person, _)| request.members.contains(person))
                .eq(receipt.moved_board_weights.iter().copied()),
        )?;
        check(
            receipt.moved_resources
                == self.ledger_totals_at(&request.accounts, receipt.ledger_boundary)?,
        )
    }

    /// Owner of `account` just before the receipt at `index`: the current owner
    /// with every later remap (merge/dissolve/applied split) undone. `None`
    /// when the account does not exist.
    pub(super) fn owner_before_receipt(
        &self,
        account: AccountId,
        lifecycle_sequence: u64,
        index: usize,
    ) -> Result<Option<AccountOwner>, WorldError> {
        let Some(current) = self.economy.accounts.get(&account) else {
            return Ok(None);
        };
        let mut owner = current.owner;
        let floor = (lifecycle_sequence, index.saturating_add(1));
        for (key, hop) in self.lifecycle_timeline().into_iter().rev() {
            if key <= floor {
                break;
            }
            let old_owners = match hop {
                Hop::Journal(entry) => &entry.old_owners,
                Hop::Split(receipt) => &receipt.old_owners,
            };
            if let Some((_, previous)) = old_owners.iter().find(|(id, _)| *id == account) {
                owner = *previous;
            }
        }
        Ok(Some(owner))
    }

    /// The source's total operating capacity just before the receipt at
    /// `index`, re-derived by undoing every later capacity-moving hop from the
    /// current state. `None` when a later legacy journal entry hides it.
    pub(super) fn capacity_before_receipt(
        &self,
        organization: OrganizationId,
        lifecycle_sequence: u64,
        index: usize,
    ) -> Result<Option<u64>, WorldError> {
        let mut capacity = self
            .institutions
            .organizations
            .get(&organization)
            .ok_or(WorldError::InvalidReference)?
            .capacities
            .iter()
            .filter(|(key, _)| key == "operating")
            .try_fold(0u64, |sum, (_, value)| sum.checked_add(*value))
            .ok_or(WorldError::Overflow)?;
        let floor = (lifecycle_sequence, index.saturating_add(1));
        for (key, hop) in self.lifecycle_timeline().into_iter().rev() {
            if key <= floor {
                break;
            }
            match hop {
                Hop::Journal(entry) => {
                    if entry.source == organization {
                        if entry.moved_capacity == 0 && entry.successor_capacity_before.is_none() {
                            return Ok(None);
                        }
                        capacity = entry.moved_capacity;
                    } else if entry.successor == organization {
                        capacity = capacity
                            .checked_sub(entry.moved_capacity)
                            .ok_or(WorldError::InvalidReference)?;
                    }
                }
                Hop::Split(receipt) => {
                    if receipt.request.source == organization {
                        capacity = capacity
                            .checked_add(receipt.moved_capacity)
                            .ok_or(WorldError::Overflow)?;
                    } else if receipt.request.target == organization {
                        capacity = capacity
                            .checked_sub(receipt.moved_capacity)
                            .ok_or(WorldError::InvalidReference)?;
                    }
                }
            }
        }
        Ok(Some(capacity))
    }

    pub(super) fn has_required_available(
        &self,
        accounts: &[AccountId],
        boundary: u64,
        policy: &crate::world::LifecyclePolicy,
    ) -> Result<bool, WorldError> {
        if policy.required_available.is_empty() {
            return Ok(true);
        }
        let available = self.ledger_available_at(accounts, boundary)?;
        Ok(policy.required_available.iter().all(|(resource, need)| {
            available
                .iter()
                .find(|(held, _)| held == resource)
                .is_some_and(|(_, amount)| amount >= need)
        }))
    }

    /// Re-derive the governance verdict at the split phase: membership rows,
    /// historical availability from status witnesses, governing-office
    /// tenure, ballot eligibility and registered board weights.
    pub(super) fn authorization_is_consistent(
        &self,
        index: usize,
        receipt: &SplitReceipt,
        source: &Organization,
    ) -> bool {
        let request = &receipt.request.authorization;
        let tick = receipt.request.tick;
        let available_then = |person: PersonId| {
            self.split_person_availability(person, index, tick)
                .is_some_and(|(alive, detained)| alive && !detained)
        };
        let member_then = |person: PersonId| {
            available_then(person)
                && self.member_at_transformation_phase(
                    source.id,
                    person,
                    tick,
                    receipt.lifecycle_sequence,
                    index,
                )
        };
        let actor_ok = member_then(request.actor);
        let voters: BTreeSet<_> = request.votes.iter().map(|(person, _, _)| *person).collect();
        if voters.len() != request.votes.len()
            || !request
                .votes
                .iter()
                .all(|(person, _, _)| member_then(*person))
        {
            return false;
        }
        let tally = |weight_of: &dyn Fn(PersonId, u64) -> Option<u64>| {
            request
                .votes
                .iter()
                .try_fold((0u64, 0u64), |(yes, total), (person, vote, weight)| {
                    let weight = weight_of(*person, *weight)?;
                    Some((
                        if *vote { yes.checked_add(weight)? } else { yes },
                        total.checked_add(weight)?,
                    ))
                })
        };
        let unit = |_: PersonId, weight: u64| (weight == 1).then_some(1);
        let historical_weights = self
            .board_weights_at_transformation_phase(source.id, receipt.lifecycle_sequence, index)
            .ok();
        let registered = |person: PersonId, weight: u64| {
            let expected = *historical_weights.as_ref()?.get(&person)?;
            (expected > 0 && expected == weight).then_some(weight)
        };
        let (reason, yes, total, allowed) = match source.governance {
            GovernancePolicy::Hierarchical { office } => {
                let (holder, office) = self.office_location_after(
                    source.id,
                    office,
                    (receipt.lifecycle_sequence, index.saturating_add(1)),
                );
                let holds = self
                    .institutions
                    .organizations
                    .get(&holder)
                    .and_then(|organization| {
                        organization
                            .offices
                            .iter()
                            .find(|candidate| candidate.id == office)
                    })
                    .is_some_and(|office| {
                        office
                            .titular
                            .iter()
                            .chain(&office.acting)
                            .any(|assignment| {
                                assignment.person == request.actor
                                    && assignment.start <= tick
                                    && assignment.end.is_none_or(|end| end >= tick)
                            })
                    });
                ("hierarchical authority", 1, 1, actor_ok && holds)
            }
            GovernancePolicy::Council { quorum, majority } => {
                let Some((yes, total)) = tally(&unit) else {
                    return false;
                };
                (
                    "quorum/majority",
                    yes,
                    total,
                    actor_ok
                        && total >= u64::from(quorum)
                        && yes >= u64::from(majority)
                        && yes > total - yes,
                )
            }
            GovernancePolicy::Democracy {
                quorum,
                majority,
                period,
            } => {
                let Some((yes, total)) = tally(&unit) else {
                    return false;
                };
                (
                    "quorum/majority",
                    yes,
                    total,
                    actor_ok
                        && tick.get().is_multiple_of(period)
                        && total >= u64::from(quorum)
                        && yes >= u64::from(majority)
                        && yes > total - yes,
                )
            }
            GovernancePolicy::Board {
                quorum_weight,
                majority_weight,
            } => {
                let Some((yes, total)) = tally(&registered) else {
                    return false;
                };
                (
                    "weighted board vote",
                    yes,
                    total,
                    actor_ok
                        && total >= quorum_weight
                        && yes >= majority_weight
                        && yes > total - yes,
                )
            }
            GovernancePolicy::Charismatic {
                leader,
                minimum_support,
            } => (
                "eligible charismatic leader",
                1,
                1,
                actor_ok
                    && request.actor == leader
                    && self.people.get(&leader).is_some_and(|person| {
                        self.reputation_at_split(index, person.id, source.id)
                            .is_some_and(|score| (i32::from(score) + 100) / 2 >= minimum_support)
                    }),
            ),
            GovernancePolicy::Decentralized { local_limit } => (
                "bounded local authorization",
                1,
                1,
                actor_ok && request.local_scope && request.amount <= local_limit,
            ),
        };
        allowed
            && receipt.authorization
                == (Authorization {
                    allowed,
                    reason: reason.into(),
                    yes_weight: yes,
                    total_weight: total,
                })
    }
}
