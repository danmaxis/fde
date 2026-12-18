# World execution integration contract

Status: written as the implementation target for gates 08/07. The composed World
and the runtime now exist (see the notes below); this document is not evidence
of gate acceptance.

> Note (2026-12-14): a composed `World` (`crates/fde-core/src/world.rs`) and a runtime crate (`crates/fde-runtime`) are in the tree at this revision. This note records only that the code exists; gate acceptance is tracked in the ledgers, not here. The operations added in December 2026 are described under "World operations added in December 2026" below.

> Note (2026-12-17): the phase order below is the original target. The runtime
> adds phases and selects a pipeline version by configuration: 1 is the base; 2
> is used when travel, planner, prices, regime or retention is declared; 3 when
> the regime declares `allegiance`. `Runtime::step` in
> `crates/fde-runtime/src/lib.rs` is the authority on the actual order.

## Ownership

One composed core World owns one tick, people, economy, institutions, justice, rule configuration and causal events. Subsystem state must not contain independent clocks that can advance separately. The host supplies resolved canonical observations, route/capability summaries and explicit authority outcomes; no live provider/game query occurs while resolving a tick.

People produce costed action intents and feasibility explanations. Economy alone owns inventory/reservations. Institutions receive eligibility summaries derived from the same people state. Justice supplies findings/custody outcomes; cross-store suspension/restoration happens transactionally in World, never by assuming arrest means guilt.

## Atomicity

Every cross-store operation validates against a candidate state and commits only if all dependent effects and invariant checks succeed. This includes food purchase plus need relief, wages plus employment effects, shipment reservation plus dispatch, custody plus suspension/temporary appointment, and organizational transforms plus remapping assets/contracts/offices/relationships.

If an individual command is rejected, that command changes no domain data. Other accepted operations and ordinary tick progression can still occur in the same tick. Rejection records are audit results, not false domain facts. Unexpected tick/invariant failure rolls back the complete candidate tick and its staged events.

## Versioned phase order

1. Validate ordered canonical inputs, optimistic versions, message IDs and required capabilities.
2. Apply authoritative life/custody/location observations before any decisions, preserving unknown/stale states.
3. Update deliveries and availability.
4. Apply declared production and maintenance without duplicating native flows.
5. Apply consumption, contract settlement, wages and arrears.
6. Update needs and eligibility.
7. Generate and explain feasible actions, then select according to configured policies.
8. Resolve costed activities and operational events.
9. Process legal findings, suspension/vacancy, governance and lifecycle; revalidate any affected activities.
10. Validate all references, balances, assignment/cardinality and life/custody invariants.
11. Commit events/diffs and calculate canonical domain hash.

Within each phase use stable IDs. External authority and world-specific precedence were resolved by the host, not reinterpreted here. New same-tick follow-up work is bounded and explicitly queued; event handlers do not recursively trigger an unbounded cascade.

## Persistence and control

Record scenario/schema/rules/engine versions, seed and random strategy, ordered external observations/commands/configuration edits, acceptance order, deduplication results, pending effects and save/epoch identity. Snapshots continue from a tick; replay reconstructs from the same inputs. Do not treat the explanatory event log as a substitute for the input log.

Canonical hashes exclude presentation, wall-clock performance, pacing, diagnostics and browser connection state. Domain facts, rule configuration and pending domain commitments are included. Internal random outcomes must derive from a versioned seed/identity/system/tick strategy or persist sequential RNG state.

Pause/resume/speed affect pacing only. Explicit step advances exactly the validated requested count within a bounded batch. Read-only inspectors and configuration metadata queries do not mutate World. Actual parameter changes are explicit audited inputs; reset uses a retained immutable scenario, not the already-mutated current state.

## World operations added in December 2026

Added 2026-12-14. This section describes what the committed code does at this revision (`crates/fde-core/src/world/{obligations,assault,allegiance,founding}.rs`, `crates/fde-core/src/people.rs`; tests in `crates/fde-core/tests/world_status.rs`, `world_garnish.rs` and `world_disruption_recovery.rs`). It adds to the text above and replaces none of it.

Two kinds of operation appear below:

- **Receipted inputs** carry `input_id`, `observed_at`, `source` and `proof`, run inside a World transaction (a rejected input changes nothing) and append a receipt to a journal that World validation checks on load.
- **Plain state operations** carry no input id, source or proof and leave no receipt or journal row. They change the person's stored relations directly. They are not replay-deduplicated: the host must not resend them.

### Obligation commands `Deliver` and `Expire`

Both are `ObligationCommand` variants applied through `World::apply_obligation` and share its rules:

- An identical resend (same `input_id`, same payload) returns the stored `ObligationReceipt` and changes nothing. A different payload under a known `input_id` is `ConflictingInput`.
- A new input whose `observed_at` is not after the checkpoint boundary, whose `source`/`input_id` is reserved for the scheduler, or whose `input_id` is already used by a wage deferral, wage allowance or price level record is `ConflictingInput`.
- `observed_at` must equal the World tick and the input shape must be valid, otherwise `InvalidObservation`.
- A closed obligation is `InvalidReference`.
- Each accepted command appends one `ObligationReceipt` (`sequence`, `input`, `tick`, `obligation`, `outcome`, `ledger_ids`, `ledger_before`, `ownership_sequence`, optional `authority_sequence`). Validation replays every receipt from the terms and requires the stored records, outcomes and payment rows to match.

`Deliver { by, from, obligation, amount }` — the debtor pays from another account of its own.

| Aspect | Behaviour |
|---|---|
| Validates | `by` owns both the obligation's debtor account and `from`, and is present (a living person or an undissolved organization), else `InvalidBinding`. `amount` is positive and a multiple of the resource step, else `InvalidBinding`. |
| Does | Pays `min(amount, owed)` in the obligation's resource from `from` to the creditor account, interest first, then principal. It is not held back until the grace period has passed and no protected balance applies. The obligation becomes `Settled` when everything owed is paid. |
| Records | Outcome `Paid { principal, interest }` with exactly one ledger transfer id in `ledger_ids`. When `from` holds less than the amount to pay, the outcome is `Short { available }`, nothing moves and the receipt is still recorded. No offence record is written. |
| Left to the host | Getting the goods or money into `from` (for example a shipment to the creditor's site; the command's own documentation states that only accounts at one site can pay each other), and when and how much to deliver. |

`Expire { by, obligation }` — the term of a servitude is served and the creditor writes nothing off.

| Aspect | Behaviour |
|---|---|
| Validates | `by` owns the creditor account and is present, else `InvalidBinding`. The obligation has a servitude on record that is not unending, has not been fled, and whose `until` is reached (`tick >= until`), else `InvalidReference`. |
| Does | Ends the servitude (`servitude` cleared), adds 1 to `terms_served`, and adds the ticks served to `frozen_ticks`, so the time served is never charged as late. What was served under a frozen price level stays at that level. The status and the amount owed are unchanged: the servant goes, still owing. |
| Records | Outcome `Expired`, no ledger row. A later `Discharge` of the same obligation is `InvalidReference` (no servitude is left). |
| Left to the host | Whether a served term ends by `Expire` (debt stands) or by `Discharge` (the rest is written off), and when to ask. |

### Assault: `World::assault`, `World::assaults()`

`AssaultInput { input_id, observed_at, source, proof, attacker, victim, harm }` is a receipted input. `harm` is one of `Injure { severity, heal_ticks }`, `Kill` or `Seize` (wire tag `kind`, snake case).

| Aspect | Behaviour |
|---|---|
| Retry | Checked first: an input whose `input_id` matches a stored assault receipt returns that receipt when the whole input is equal, otherwise `ConflictingInput`. |
| Validates | `observed_at` equals the World tick and `input_id`, `source`, `proof` are non-blank, else `InvalidObservation`. Attacker and victim differ and both are known and alive; for `Injure`, `severity` is 1..=100 and `heal_ticks` is 1..=1,000,000; else `InvalidBinding`. |
| `Injure` | The victim's health becomes `Injured(severity)` until `tick + heal_ticks`. A lighter or shorter injury never softens one already there (the higher severity and the later heal tick are kept; `Critical` health is left as it is). While `injured_until` is set the person is refused `Work` actions with reason `Injured`. |
| `Kill` | Applied as a status observation `Dead` for the victim under the input id `assault:<input_id>`, with the same `source` and `proof`. It is a death like any other: offices are vacated and succession runs as for any death. |
| `Seize` | No bodily harm and no other state change; only the receipt. |
| Records | `AssaultReceipt { sequence, input, tick }` appended to the assault journal; `assaults()` returns every receipt in order. The journal is not folded. It is serialized only when non-empty. Validation requires sequential receipts, non-decreasing ticks, unique input ids, two different known people, valid harm, and a dead victim for every `Kill`. |
| Left to the host | Where the two people are, whether the attack can happen, who holds a seized person and until when, and what answers the act (justice). Core records no debt, order or offence for an assault. |

### Regard between two people: `regard`, `shift_regard`

Plain state. `Regard { trust, hostility }`, each 0..=100, is kept with the person who holds it (`relations.regard`, keyed by the other person) and is one-sided.

- `regard(from, toward)` returns the stored value, or the default (nothing) where none is kept.
- `shift_regard(from, toward, trust, hostility)` adds the signed amounts, clamps each to 0..=100 and returns the new value. A value back at the default is removed, so nothing is serialized for it. `from == toward` or an unknown `toward` is `InvalidBinding`; an unknown `from` is `MissingPerson`.
- No receipt and no idempotency: each call shifts again.
- Validation refuses a stored value about oneself, about an unknown person, out of bounds, or equal to the default.
- Left to the host: what moves regard and by how much.

### People of several organizations

Plain state. Besides the main membership (`relations.membership`), a person has `relations.affiliations`: rows `{ organization, since, ended?, secret, loyalty, known_to }`, with ended rows kept. The person also has `relations.loyalty` (toward the main organization, 0..=100, full = 100 unless moved) and `relations.seen` (per observer, how loyal that observer takes them to be, stored only where it is not 100). The organization's own member rows are not changed by these operations.

| Operation | Validates | Records |
|---|---|---|
| `affiliate(AffiliateInput { subject, organization, secret, loyalty })` | `loyalty <= 100`; the organization exists and is not dissolved; the subject has no affiliation under way with it; the subject is alive and it is not their main organization. Else `InvalidBinding` (`MissingPerson` for an unknown subject). | A new row with `since` = current tick. A repeat is refused (`InvalidBinding`), not deduplicated. |
| `end_affiliation(subject, organization)` | An affiliation under way exists, else `InvalidBinding`. | `ended` = current tick; the row stays. A new affiliation with the same organization may begin afterwards. |
| `disclose_affiliation(subject, organization)` | An affiliation under way exists. | `secret = false`. Repeating it changes nothing. |
| `learn_affiliation(observer, subject, organization)` | `observer != subject`, the observer is alive, an affiliation under way exists. | `known_to[observer]` = current tick, kept at the first tick on a repeat. |
| `knows_affiliation(observer, subject, organization)` | Read only. | True when the observer is alive and the affiliation under way is open, or secret and the observer is in `known_to`. |
| `affiliation(subject, organization)` | Read only. | The row under way, if any. |
| `loyalty(subject, organization?)` | Read only. | With `None`: loyalty to the main organization (0 for an unknown person). With an organization: that affiliation's loyalty, 0 where there is none under way. |
| `shift_loyalty(subject, organization?, by)` | The person exists; with an organization, an affiliation under way exists. | The value moved by `by`, clamped to 0..=100; returns the new value. |
| `seen_loyalty(observer, subject)` | Read only. | The observer's view, 100 where nothing is stored. |
| `shift_seen_loyalty(observer, subject, by)` | `observer != subject` and the observer is known, else `InvalidBinding`; an unknown subject is `MissingPerson`. | The view moved by `by`, clamped to 0..=100; a view back at 100 is removed. |
| `controller_of(organization)` | Read only. | The organization that controls this one from inside: among the living main members who hold one of its offices now, more than half have an affiliation under way with that other organization with a loyalty higher than their loyalty to their own. `None` where nobody holds an office or no such organization exists. |

None of these has a receipt, an input id or a journal. Validation checks that rows name known organizations other than the main one, at most one under way per organization, in order of beginning, with ticks and loyalties in bounds, and that whoever knows a secret or holds a view is another known person.

Left to the host: who may join what, what moves loyalty or an observer's view, and what follows from a secret found out.

### Founding: `World::found_organization`, `World::foundings()`

`FoundInput { input_id, observed_at, source, proof, name, founders }` is a receipted input.

| Aspect | Behaviour |
|---|---|
| Retry | An input whose `input_id` matches a stored founding receipt returns that receipt when the whole input is equal, otherwise `ConflictingInput`. |
| Validates | `observed_at` equals the World tick and `input_id`, `source`, `proof` are non-blank, else `InvalidObservation`. `founders` has at least two entries in strictly ascending order (so no repeats), each a living person with no main membership, and `name` is accepted by `Organization::new`; else `InvalidReference`. |
| Does | Creates an organization with the next id after the highest existing one (1 where there is none), governed as `Council { quorum: 1, majority: 1 }`, adds each founder as a member from this tick and sets each founder's main membership to it. |
| Records | `FoundReceipt { sequence, input, organization }` appended to the founding journal; `foundings()` returns them in order. Validation requires sequential receipts with unique input ids, non-decreasing `observed_at`, and a known organization for each. |
| Left to the host | Who may found an organization and why; core assumes this is already resolved. |

### Additions from 2026-12-14 to 2026-12-17

These add to the tables above and replace them where they differ. The source is
`crates/fde-core/src/world/{founding,appointment,deposition,allegiance}.rs`.

- **Founding:** `FoundInput` also takes `rivals` (existing organizations, each
  with a hostility of 1 to 100) and `offices` (seats held by founders).
  It takes `dynamic` too: whether what is founded may be merged, split or
  dissolved by its own decision. Absent it is false and not written, so every
  earlier founding reads as it did.
- **`bridge_internal_group`** (2026-12-17) ties an internal group that has no
  bridge to a new organization. That organization has no members and no
  offices, and its lifecycle is fixed. Each living member of the group who is
  still of its parent is of it besides from that tick, in secret, as loyal as
  the input says, and knows of the others. At least two, or it is refused. It
  is a receipted input (`bridges()`); `bridge_of` gives a group's organization
  and `bound_to` gives the parent an organization is hidden in. Nobody can
  have a bound organization as their own, and a saved world where somebody
  does is not read. The journal is not written while empty.
- **`open_office`** adds a seat to an organization that was founded. It is a
  receipted input. A seat may be marked `held_in_custody`: its holder keeps it
  while in custody. Only seats made by a founding or by `open_office` can carry
  that mark. A court's finding leaves such a seat as it is, like custody
  does: whoever holds it can be convicted, and only their own organization
  takes it from them (2026-12-17; before, a guilty finding on them was
  refused).
- **`open_account`** opens one empty account at a place for a founded
  organization that still stands. It takes no input id, so it is not
  deduplicated; a second account at the same place is refused.
- **`record_appointment`** and **`record_deposition`** are receipted inputs that
  fill a vacant office and remove a holder, with or without a successor.
- **Office chain:** `Office.answers_to` may name another office of the same
  organization. Circles are refused.
- **Loyalty belongs to a membership:** when a departure ends a membership, the
  row keeps what the person felt as `felt`. A joining may state the loyalty it
  starts from; absent means full.
- **`controller_of`** now counts whoever exercises an office: holders who are not
  suspended, and those covering for one who is. Where several organizations
  qualify, the one with the greater total loyalty controls; a tie means none.
- **`shift_hostility`** and **`forget_seen_loyalty`** are plain state operations
  with no receipt.
- **`assign_investigator`** (2026-12-17,
  `crates/fde-core/src/world/investigation.rs`) puts one person on one case:
  `case_id`, `authority`, `office`, `person`, `until`. A reported case is taken
  up by it; a case already under investigation goes to somebody else only where
  whoever was on it can no longer do it. Like the other case operations it has
  no receipt; `Justice.investigations` keeps, by case, everybody who was on it.
  - Refused (`InvalidCase`): somebody dead, in custody, not exercising that
    office of that authority, at work on another case, occupied by an
    operation, or accused in this one; and an `until` that is not after now.
  - The case goes to no accusation before `until`, nor while whoever worked on
    it can no longer do it. Closing it without an accusation ends the work.
  - From `until` on the person is free for another case, this one brought or
    not.
  - `legal_staff` and `investigation_capacity` still bound how many cases are
    open. Somebody named to a case is not counted among the unnamed staff the
    other cases draw on, and no operation may take them.
  - A case opened by `transition_case` is investigated by unnamed staff, as
    before. Core does not know which courts name theirs: that is the host's.
