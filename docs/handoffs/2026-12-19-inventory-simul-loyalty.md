> Read-only inventory for node I0 of [the simul-tick plan](../plans/2026-12-19-simul-tick.md), by a Claude Sonnet 5.5 reader on 2026-12-19, at commit `e864fed`. Line numbers are of that commit. The reader says what it did not read; nothing here was re-verified line by line by the coordinator.

# I0 inventory: allegiance family

Paths are under `crates/fde-runtime/src/regime/`. `A` is `allegiance.rs`, `S/x` is `allegiance/x.rs`. I read nearly all of it. The list of what I did not read is at the end.

## Where it sits in the tick (read)
- The tick order is arrivals, production and contracts, then planner, prices and `regime::run`. After that come needs, and then the core decision and admission phase. (`lib.rs:1660–1860`)
- `regime::run` does nothing unless the tick is a multiple of `period_ticks`. (`regime.rs:3191–3202`)
- Inside it: tax, employers, lenders, `run_offences` (the court), `allegiance::run`, then `recover_wages`. (`regime.rs:3436`)
- `bars::tell` is called right after `regime::run` (`lib.rs:1713`). `favours::admit` is called in the admission phase (`lib.rs:1834`).
- So allegiance sees this tick's arrivals, wages, positions and court results, and the admission phase sees allegiance's results. (inferred from the order)

## Order inside `run` (A:3849)
Each rule re-reads the live `c.world`. Most take a list of IDs up front, then mutate while walking it.

1. `marks_turn` (A:3851, def A:3756)
2. `recover_turn` (A:3854), `cool` (A:3857)
3. `plants_turn` (A:3860)
4. `moves_turn` (A:3862)
5. `breakaway_turn` (A:3863), which runs `remerge_turn` first
6. `takeover_turn` (A:3864): `recruit_turn`, `capture_turn`, `coup_turn`, `merger_turn`
7. `seats::turn` (A:3868)
8. `controlled_turn` (A:3870): leak, then relations
9. `inquiry::tell` (A:3874), `extract::turn` (A:3877), `inquiry::turn` (A:3882)
10. The per-subject loop (A:3904–4256)
11. `gain::turn` (A:4260), `inquiry::suspect` (A:4264), `credit::turn` (A:4267)
12. One event, emitted at A:4272.

## Rules

**marks_turn (A:3756).**
- Who acts: `c.death_marks` by ascending subject ID.
- Reads: the live world. The marked person's debt is read and a `Pay` obligation is applied from their account (debt-recovery handover). The kill uses `at_hand(...).first()`, the member with the most standing at the same place (A:3837).
- Writes: obligations, a kill through `bars::assault`, the `death_marks` map, and `punish` (beating and marks).
- Contention: none between actors. A killer can be used repeatedly (inferred).
- Chain: a death changes `living()` for every later rule.
- Atomic: no.
- Could wait: yes, as a marks pass.

**recover_turn (A:1487).**
- Who acts: persons by ID, then their observers by ID.
- Reads: `c.doubts` timestamps. A missing timestamp counts as "now", so nothing is due.
- Writes: `seen` loyalty up by `rule.by`. It rebuilds `c.doubts` wholesale (A:1536).
- Chain: it runs before this tick's `suspect` and `doubt` calls on purpose (comment A:3852). With only N, "recovery before new suspicion" would be the natural result anyway.
- Could wait: yes.

**plants_turn (A:3632).**
- Who acts: sender organizations by ascending ID. For each, targets by ascending ID, and at most one plant per sender (`break` at A:3730).
- Agent choice: `unseated` members, sorted by `standing`, skipping protected ones. Other senders' agents are separate people, so no direct clash.
- Reads: `leader` and `voice`, which are live. `placed` scans all people.
- Writes: `leave` from the sender, then `record_joining` into the target with a `PLANTED` input id, then a secret affiliation to the sender, then `acquaint`.
- Atomic: it is not. If the join fails after `leave`, the agent stays out of the sender (A:3700–3722, inferred). This needs the same all-or-nothing as extract.
- Chain: the planted join receipt is read at once by `credit::sent_by`, `extract` and `inquiry::tell`. The planted person can also be a recruiter or a capture candidate in this same tick.
- Could wait: the whole rule is period-based.

**moves_turn (A:1942).**
- Who acts: living members by ascending ID.
- Reads wage obligations (employer family) and `titular.suspended` (court and prison suspension). It also reads `no_word` (A:3544).
- `no_word` reads the position history (`contact.rs:met`), shipment arrivals up to the current tick (`delivered`), and ledger transfers from the organization to the person (`paid`).
- All of that can include this tick's planner, arrival and payroll effects. At N it would lag one tick, which only shifts the window.
- Writes: `shift_loyalty` down.
- Chain: a lowered loyalty feeds the breakaway cause "low" and the loyalty comparisons for recruit, capture and coup in the same tick.

**breakaway_turn and found_breakaway (A:2925, A:3263).**
- Who acts: origin organizations by ascending ID. Within one origin: place groups by location ID, then "figure" groups by target ID, then "purged" groups by location.
- `leader` is `people[0]`. That is the order from `members()`, which is the membership vector order, not ID order (A:1705, inferred).
- Contention: a person can follow several figures. The lowest target ID wins, because `staying` is recomputed per target (A:3043). Place groups run first and exclude those who left.
- Reads: `fellows` and `seen_loyalty` for "suspected", `no_word`, `owed_wage`, and `regard.trust`.
- Writes: it works on a world clone (A:3340), then swaps `c.world = trial`. Inside the clone: departures, `found_organization` with `seats::first`, `shift_loyalty +100`, and `forget_seen_loyalty`. Outside: `c.breakaways`, `c.breakaway_denials`, and `inner::form`.
- New organization ID: core takes max+1 (`fde-core/src/world/founding.rs:340–390`, inferred). So IDs depend on the order of foundings.
- The `defects` receiver is the highest hostility, ties to the lower ID (A:3384).
- Atomic: yes, all or none, through the trial clone.
- Chain: the organization list is taken at the start, so a new organization is not a breakaway origin this tick. It is visible to `takeover`, `seats` and `controlled` later in the same run. Expulsion receipts feed "purged" groups only next period, because expulsion happens later in the run.

**remerge_turn (A:3127).**
- Who acts: open breakaways by ascending founded ID.
- Writes: a clone with departures, joinings, `+100` loyalty and `forget_seen`, then a world swap.
- Contention: none. Chain: it runs before new breakaways, so a breakaway cannot merge back in the tick it was founded (the age gate, `after_ticks`).

**inner::form (S/inner.rs:~30–158).**
- Who acts: called from `found_breakaway` when the origin is `InternalOnly`.
- Voters or the hierarchical holder: by `standing` for a hierarchy, ascending ID for votes.
- Group ID: `internal_groups` last key + 1, taken on the clone. That is an allocation by order.
- Writes: a trial world with the group and a hidden bridge organization. Atomic.

**recruit_turn (A:2818).**
- Who acts: recruiters by ascending ID, collected once at the start, with live re-checks.
- Target: members at the same residence, sorted by (loyalty, newest first, ID). The first one not barred is taken.
- Contention: two recruiters can pick the same target. The later one sees `knows_affiliation` or an existing affiliation and gets "recognized" (A:2891), or the target ends up with two affiliations. A recruiter is not "used up".
- Writes: `affiliate` (secret) and `acquaint`.

**capture_turn (A:2636).**
- Who acts: organizations by ascending ID, one office per organization per period: the lowest vacant office ID (A:2655).
- Candidate: the best (lowest) `standing` towards the other, so the highest loyalty to it, the longest affiliation, then the lowest ID. A holder who knows the secret and is not the other's blocks the choice (A:2706).
- Writes: `record_appointment`, then `shift_loyalty` for "promoted" and "passed_over". It returns `captured`.
- Contention: this is the vacant-seat contention. Capture goes first. `seats::fill` takes whatever is still vacant (comment A:3865).
- Chain: capture affects `controller_of`, which is derived live. It also affects the `coup` skip (A:2501), `merger`, `controlled`, `favours` and `police`.
- At N: both capture and `fill` would read the same vacancy. That needs an explicit order or an arbiter.

**coup_turn (A:2379).**
- Who acts: organizations by ascending ID. At most one coup in an organization's whole history (`c.coups`, A:2398). A coup is skipped if capture is declared and a seat is vacant or just captured.
- Side choice: the rival with the most plotters, ties to the lower rival ID (A:2441).
- Leader and succession: plotters sorted by `standing`. The seat list is a snapshot (A:2527). Successors rotate through the plotters, skipping anyone already in that office.
- Writes, in order: `disclose_affiliation`, `c.coups.insert`, one `record_deposition` per seat, loser departures through `leave`, and `c.expelled` for the court (next period).
- Atomic: no. A protected holder is skipped, which can leave a partial result.
- Chain: a coup that wins marks plotters public, so the later exposure loop sees them as open. A coup that fails removes plotters from the main organization. The subject loop then lets them "defect" to the other organization at once (A:4206, inferred).

**merger_turn (A:2194).**
- Who acts: organizations by ascending ID. `c.holds` is cleared when there is no controller.
- Writes: it asks each `asker` in standing order, with a full world clone each time, and keeps the first success. It swaps `c.world = trial`.
- Atomic: yes, including disclose and end of affiliations, the loyalty reset and `forget_seen`.
- Chain: depends on a controller that may have just been created in this tick by capture or coup.
- A world swap built on a mid-tick clone would overwrite any parallel writes if the base were N (my inference).

**seats::turn (S/seats.rs:179).**
- Who acts: founded organizations in a `BTreeSet`, so by ID. Per organization: `trusts`, `contest`, `fill`, `open`.
- `contest`: `against` is in `by_standing` order. The lowest-standing rival is `next`. Clique fallback is `behind`.
- `fill`: one seat at a time, leader first then office ID (S/seats.rs:~95). The `next` person comes from `by_standing`, excluding those who already sit and those deposed from the leader office. `sits` is recomputed after each seat.
- `open` creates new offices, which are filled in a later period.
- Atomic: a deposition plus its successor. Vacating in `fill` then fails silently if `vacate` does.
- Chain: takeover runs first.

**controlled_turn (A:2008).**
- Who acts: organizations by ascending ID. `controller_of` is derived live.
- `leak_turn`: `transfer_resource` between organization accounts. `follow_turn`: `shift_hostility` by `step`. Both call `suspect`.
- Reads: balances after tax, wages and loans of this tick. A chain `A→B→C` is order-dependent by ID.
- Hand: `hand()` picks by `standing` (A:2042).

**inquiry::tell, extract::turn, inquiry::turn (S/inquiry.rs:88, S/extract.rs:84, S/inquiry.rs:149).**
- Who acts: people by ID (agents), organizations by ID (tests).
- `tell`: "order_betrayed" writes `learn_affiliation`.
- `extract`: for each agent with `roll < word`: `leave` main, `end_affiliation`, `record_joining` into the sender. `leave` and the join are not atomic. A "slip" instead calls `disclose_affiliation` and records the pair in `slipped`.
- `inquiry::turn`: it can disclose a rival (`found`). `c.loyalty_tests` is kept per organization.
- Chain: `slipped` and `found` pass directly to the subject loop (A:3882). The `acts` log is itself a channel: `inquiry::suspect` and `credit::turn` read it later in the same call (S/inquiry.rs:272, S/credit.rs:160).
- Next-tick option: exposure effects can wait, but `slipped` is returned within the call.

**Subject loop (A:3904–4256).**
- Who acts: living people with an open affiliation, by ascending ID, each with its affiliations in vector order.
- Inside, per person and affiliation:
  - Exposure: `reported` by the teller with the lowest `standing` among those who know, after `report_ticks` (A:3980). Or `found_out` by fellows (A:3999).
  - `silenced` kill (A:3943), which uses `together`.
  - `distrusted`: `doubt` for the fellows.
  - `expelled`: `leave`, then purge loyalty moves for fellows, then price or beating or mark, then `c.expelled.insert` (A:4087).
  - Terms of the other organization: drop, retaliate or silence, then `inflame`.
  - Defection: `leave`, `end_affiliation`, `record_joining`, again non-atomic.
- Contention: the expeller (`its_own`, the leader or the first by standing, A:1313). The beater (`at_hand().first()`, A:1765). Defection destinations are per person, so no clash.
- Reads: ones killed or moved earlier in the loop by lower-ID subjects.
- Hands to other families: `demand` creates an obligation (debt). `c.expelled` is tried by the court next period (`regime.rs:6885`). `bars::assault` goes to core.

**gain::turn (S/gain.rs:167).**
- Who acts: organizations that run for gain, by ascending ID.
- Contention: this is the real scarce resource. Bystanders' stock is taxed in ID order, with `leave` as a floor, so the lower organization ID takes first (S/gain.rs:~290).
- Writes: `purse` can open an account (new account ID). `c.squeezes.push` makes the case number `extortion:{index}` (S/gain.rs:~335, `regime.rs:7171`).
- Court handover: `answer_for_convicted` reads `stage_since == tick`, so it reads a conviction made earlier this same tick in `run_offences` (S/gain.rs:216).

**credit and ear (S/credit.rs:160, S/ear.rs:86).** They read the `acts` log, then `shift_regard`. `credit::turn` applies outcomes in log order.

**favours (S/favours.rs).**
- `admit` (line 128): builds `favoured` as a `BTreeSet`, so ascending ID. It runs a full ordinary admission on a world clone, `usual`, to compute who would have been hired. Then it runs the real one with the favoured first. It compares the paid sets and emits a "favoured hire" event.
- The clone is the cloned admission: it consumes the same admission code twice, and the result of the clone is thrown away.
- Contention: job vacancies, decided by admission order (inside core).
- `lanes` (line 239): called from the planner (`planner.rs:955`). It ranks supply lanes using the controller state from the previous period. `tell` calls `suspect`.

**police (S/police.rs:111–161).**
- `relieves`: it acts only if the case does not yet exist in justice (line 116). It writes `c.shields`, and the keyed-once `relieved`.
- `hides` / `hid`: `hid` acts only on a convicted case.
- Call sites: the `kept_back` set in `run_offences` (`regime.rs:7209–7226`) and `pursue` (`regime.rs:7577–7610`). A kept-back case does not take the offender's one slot (`busy.insert`, `regime.rs:7224`), so the offender's next waiting case goes instead.

**bend and gives_way (A:263, A:235).**
- `bend` decides once, as a case opens (`regime.rs:7639`). It writes `c.bent`.
- `bent.asked = Some(tick)` is written at `regime.rs:7906`. `gives_way` reads it for other cases (`regime.rs:7943`). So a case processed earlier in the same tick can block later ones in the court, depending on the work order. The work order is the order of offence, robbery, assault, extortion by sequence, cut by `MAX_REGIME_LOANS`.

**Protected people (bars).**
- `stops` is called before every protected act (assault, join, affiliate, obligation, order). It writes `c.bars`, with a `times` counter, even when refused. `times` and `last` depend on how often a rule tries.

## Other call sites in `regime.rs` (read)
- Jail guards: `quit` (6585), `affiliate` (6686), `assault` (938, 6647, 6746).
- Gangs: `join`, `stops`, `seats::first` at the jail gang founding (8820–8896).
- Gang fights: `stance`, `suspect`, `assault` (9165–9186), and `acquaint`, `fellows`, `doubt`, `inflame` (9003–9124).
- Acquittal: `found_innocent` (9598).
- Case bars: `justice.rs:362` calls `stops_order`.

## Summary lists

**1. Places where a fixed order decides who gets something**
- Plants: sender then target ascending, A:3649–3732.
- Recruit: recruiters by ID, A:2818.
- Capture: lowest office ID, A:2655. Best `standing` towards the other, A:2686.
- Coup: rival with most plotters then lower ID, A:2441. One coup ever, A:2398. Seats and successor rotation, A:2527–2570.
- Breakaway: place then figure then purged; lowest target ID wins a follower, A:3043. Receiver: highest hostility, ties to the lower ID, A:3384.
- Merger: `askers` by standing, first success, A:2300.
- Seats: leader first then office ID; persons by `standing`, S/seats.rs:281.
- Gain: bystanders taxed in organization ID order, S/gain.rs:248.
- Subject loop: ascending subject ID, A:3904. Teller `min_by_key(standing)`, A:3980. Expeller, A:1313. Beater, A:1765.
- Extraction: `sent_for` by trust then `standing`, S/extract.rs:~50.
- `leader()`, A:1780. `hand()`, A:2042. `exercising()`, A:3521.
- Favoured hire part is in ascending ID, S/favours.rs:~150.
- `regime.rs:7209–7226`: kept-back and `busy.insert`.

**2. Chains into other families**
- Planner and prices: they run before regime. `no_word` reads this tick's arrivals, positions and shipments (contact). `favours::lanes` reads controllers from earlier. In N-mode the tick's own arrivals would be missed by one tick.
- Employers and lenders: wage obligations and ledger transfers (`moves_turn`, `no_word`, `owed_wage`). Leak transfers read balances after wages. `demand` creates debts. `marks_turn` pays them.
- Court and prison: `c.expelled` is tried next period. `answer_for_convicted` reads convictions of this tick. `bend`/`asked`/`gives_way` and `kept_back` change a case in progress. Suspension flags are read in `exercising`, `fellows`, `hand` and `moves_turn`. Seats, `controller_of` and `coup` vacancy count suspended titular holders as filling the seat.
- Core decision and admission: the takeover result and `controller_of` are what `favours::admit` reads right after, in the same tick. Detention and death from this run decide `eligible`.
- Takeover against a vacancy: capture then coup skip then `seats::fill`. This is the key N-versus-N+1 conflict. Controlled court or police against a case in progress: `bend`, `relieves`, `hid`, `gives_way`.

**3. Other order-dependence**
- IDs allocated by max+1: organizations (founding), internal groups (`inner.rs`), accounts (`purse`), squeeze case numbers (`squeezes` index).
- `c.bars` counters, `c.doubts`, `c.breakaway_denials` ("first denial" wins), `c.coups`, `c.holds`, `c.feuds`.
- Clamped additions to loyalty and `seen` may not commute with sets to full (`found_innocent`). Inferred, core not read.
- The `acts` log as a channel (credit, `inquiry::suspect`).
- The cloned admission in `favours.rs`. Whole-world swaps (`c.world = trial`) in merger, remerge, breakaway and inner group.
- `members()` order is vector order (inferred).
- Pipeline gate: `fellows` has an old and a new definition (A:1386).
- Rolls are pure in seed, ID, tick and salt, so they are order-independent.

## Not read
- Config structs and validity code (A:60–1150 except the parts above).
- Core `World` methods (`shift_*`, `record_*`, `merge_organizations`), including whether clamping makes them non-commutative.
- The body of `pursue_openly` apart from the cited lines, `run_offences` beyond 7148–7260, `prison.rs`, `justice.rs`.
- The tests in each file.
- The planner's use of `Favoured`.
- Whether "could wait" holds for each rule in practice. I judged that from structure only.
