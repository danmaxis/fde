> Read-only inventory for node I0 of [the simul-tick plan](../plans/2026-12-19-simul-tick.md), by a Claude Sonnet 5.5 reader on 2026-12-19, at commit `e864fed`. Line numbers are of that commit. The reader says what it did not read; nothing here was re-verified line by line by the coordinator.

# Inventory I0: offences, court, custody, prison

**Scope.** Paths are in `crates/fde-runtime/src/` unless they start with `fde-core`. **Read** means I saw it in the code. **Inferred** means I did not read the code that settles it.

**Not read, or read only in part:**
- The bodies of `allegiance::*` (I recorded the call sites only).
- Core's `transition_case`, `advance_case` and `apply_status_inner` (so I don't know where office suspension begins).
- `recover`, `serve`, `serve_hostages`, `try_flights` and `exile` in the debt ladder. I saw only their calls into `pursue`.
- `prison.rs` is almost all configuration types. I read the state types (`Jail`, `Opening`, `Captive`, `ParoleRecord`, lines 848–994) and `Places::hour` (651–667).
- The planner, prices and travel.

## Frame: where this family sits in one tick

- **Order of a tick (read).**
  - Host commands run first, status commands before the rest (`lib.rs:1636-1650`).
  - Then production and scheduled work, then `planner::run` (1695) and `prices::run` (1704).
  - Then `regime::run` followed by `allegiance::tell` (1714-1715).
  - Then the `busy` snapshot (1721), needs, and decisions.
  - Host-scheduled justice (`justice::run_due`) and `institutions::run_due` run last (2080-2081), after the decisions.
- **Regime period (read).** `regime::run` does nothing unless `tick % period_ticks == 0` (`regime.rs:3198`).
- **Order inside the regime (read).**
  - Tax, then employers, then the lenders (3430).
  - Each lender calls `recover` (9855), which includes `prosecute` (6351), `aftermath` (6609), parole and `exile`.
  - Then `run_offences` (3433), then `allegiance::run`, then `recover_wages`.
- **How custody blocks a person (read).**
  - Decisions skip anyone `Detained` (`lib.rs:1815-1819`, `1835-1839`).
  - Because the regime runs before the `busy` snapshot, a person detained this tick never acts this tick. A person released this tick does act this tick.
  - Planner and prices ran earlier, so they saw the person as free.
  - Core custody also interrupts a journey in transit (`justice.rs`, `prior_travel` in `apply_now`).

## Rules

### 1. `run_offences`: choosing the cases (`regime.rs:7148-7230`)

- **Who acts.** Acts on record are listed in fixed groups:
  - offences by sequence, then robberies, then assaults over loyalty, then extortions (7154-7176);
  - cases under way first, then waiting ones, with hostage-holding takings moved first by a stable sort (7206).
- **Reads.** `c.world` offences, robberies, assaults, `c.squeezes` and the case map. Under N, all of it could be read from N. The one same-tick dependency is `busy`, which is built within this pass.
- **Writes.** Only the `work` list. Later steps write the world.
- **Contention (read).**
  - A person answers one case at a time. The first act on record to claim an offender wins, through `busy.insert(hand)` (7224). Case order is the sequence order above.
  - At most 64 cases per turn (`take(MAX_REGIME_LOANS)`, 7229; limit at 2273). Cases beyond 64 starve in list order.
  - Debt and parole cases in `recover` do not share `busy`, so one person can have two case sources in a tick. The second, `Convicted` case then breaks on `held_elsewhere` (8037).
- **Hand-over.** `allegiance::police::relieves` (7214, 7594) can keep a case back, and `hides` and `hid` (7597, 7608) can strip the executor.
- **Next tick.** Choosing the cases could read N. Delay costs nothing but speed.

### 2. `pursue_openly`: the case's state machine (`7577-9620`)

**Who acts.** One case per call, up to 12 acts per call (`for _ in 0..12`, 7685). Cases come in the order of rule 1. Cases from `recover` call the same code earlier in the tick (6049, 6480, 6549, 6927, 7017, 7088).

**Reads.** At each pass it re-reads the case, the person's status, `c.custody[case]`, orders, jails and captives. Most of these are written by the pass before.

**Writes.**
- The case, orders, custody and legal status through `apply_for_regime` (9565).
- `c.custody`, `c.jails`, `c.captives`, `c.paroles` and `c.escapers`.
- One event per act, plus the closing `regime_offences` event (7335-7360).

**Same-tick chains (read).**
- **Conviction chain.** Opened, reported, investigator assigned, then `Accused`. `Accused` sets `last` and stops the case (8017). `Hearing` runs in a later period once `hearing_duration` has passed (8021). A guilty finding then continues in the same call: the custody order is issued (9539), then executed, and the case sets `last` (9457-9512). So **verdict, order and detention all happen in one tick**. Housing, work and parole come in later periods.
- **Escape.** `escape_for_regime` releases the person at once (8614), so they act this tick. Recapture is a later period (8063).
- **Release and parole.** Release and `Finalized` are in the same pass (8044). Parole is the same (9438-9456).

**Atomic with.**
- Each core call (`apply_now`, `justice.rs`) clones the world, validates it and swaps it in. A refusal is `blocked` and ends the case for the turn.
- `c.custody` is saved outside core. Order matters here. The case-level custody record is inserted after the order is issued (the `issued … max()` lookup, about 9566-9590). The state-machine step and its custody record are not atomic together.

**Contention.**
- **Court slots.** `require_legal_staff` caps cases at `Investigating` or `Hearing` by declared `legal_staff` (`fde-core cases.rs:2171-2201`, called from `record_case_finding` at 1979). The first case to advance takes a slot. Later ones get `InvalidCase` and are `blocked`.
- **Order lookup.** `issued = max order id` for the same target, issuer and jurisdiction (about 9566-9590). Two cases of one person in one tick can pick the wrong order. Order IDs are allocated in core as orders are issued.

**Could move to the next tick.**
- Housing, work, contraband, gangs and fights could wait one period.
- Detention could not simply wait. A convicted person would act freely one more tick, and the plan's own rule says detention stops decisions.

### 3. The court's staff (`regime/court.rs:57-89`, called at `regime.rs:7948-7964`)

- **Who acts.** One call per case that is `Reported`, or `Investigating` with an unable investigator.
- **Reads.** Office seats (`titular` plus `acting`), `can_investigate` (alive, not detained, not suspended) and `case_of(person, tick)`. All of these must be this-tick state for correctness today.
- **Writes.** `AssignInvestigator`, which moves the case to `Investigating`.
- **Contention (read).**
  - The choice is `min((needs, person_id))` over free staff (court.rs, the `.min()` after the filters).
  - A person already on a case earlier this tick is excluded through `case_of`. Core re-checks this in `assign_investigator` (`investigation.rs:59-80`).
  - Under N, two cases in the same tick would both choose the same best investigator. Core would refuse the second.
- **Chain.**
  - A guilty finding or suspension earlier in the tick removes someone from the pool.
  - Detention of staff (rule 2) shrinks it too.
  - The temporary holder appointed after a suspension joins via `acting`.
  - Core applies office removal inside the same call as `RecordFinding` (`cases.rs:2324-2380`). The same call restores offices on an innocent finding or a lapse.
- **Next tick.** Assignment could wait. Staff changes made by this tick's verdicts would be seen one tick late.

### 4. Hearing and verdict (`regime.rs:8021-8043`)

- **Reads.** `guilty(c)`. For debt cases it reads the amount owed now (`prosecute` closure `owing`, 6452-6475). That reads payments made earlier in this tick by the lender and collection rules.
- **Writes.** `RecordFinding`. Guilt removes offices and innocence restores them, atomically inside core.
- **Hand-over.** `allegiance::found_innocent` (9598) restores trust after an acquittal.
- **Chain across families.** A debtor who pays this tick is found innocent this tick. Under N, the verdict would use last tick's debt.

### 5. Detention and recapture (`regime.rs:9457-9520`, 8063-8094)

- **Reads.** `officer_for` (1320) picks a guard by `(person.0 + tick) % number of fit guards`. `guards` (1376) excludes injured, detained and captive members. Detention is refused if `allegiance::stops_order` says so (`justice.rs`, `apply_for_regime`).
- **Writes.** Core custody status, order `executed`, `c.custody`, `c.escapers`, and grudge shifts (`resent`).
- **Contention.** None for officers: `officer_for` is a pure function of N-state plus rotation, with no claim. But a breakout injuring guards earlier in the tick (8675, `breakout_harm`) changes the guard count for everyone processed after.
- **Atomic with.** The `ExecuteOrder` call and the custody record update.
- **Next tick.** Not movable. See rule 2.

### 6. Jail turn and riot (`regime.rs:982-1048`, `739-975`, called at 8145 and 8158)

- **Who acts.** `jail_turn` is idempotent per tick through `reckoned_at` (1004). **The first detained inmate processed for a jail triggers the reckoning and the riot damage.** Everyone after that sees `riot` as true.
- **Reads.** `crowd_held`, `guards`, wrecked places and hunger at the moment of the first inmate's turn. Today this is after earlier same-tick releases, escapes and guard injuries.
- **Writes.** `c.jails` (unrest, riots, riot tick, openings, loot), goods destroyed or looted from the store account, places wrecked, `c.court_records_lost`, assaults and kills.
- **Contention (read).**
  - The loot taker is `rioters[(index + turn) % len]` over an ascending-ID set (770-790).
  - Riot hurt or kills run in ascending victim order. The attacker is the most hostile still standing, so a person killed earlier cannot attack later (830-870).
- **Next tick.** Unrest could be computed from N once per tick (separately from the inmates). Riot damage and the breakout it triggers are the same-tick chain.

### 7. Housing, solitary, contraband, tunnels, searches (`8205-8530`)

- **Housing (8205-8225).** The emptier block by `(count, block id)`. The count reads `block_of` of everyone else this tick, and `custody.block` is written at once (`ALLEGIANCE_PIPELINE_VERSION`). So the first inmate processed gets block 0, then 1. I saw no capacity check against `block_places`.
- **Solitary (1290, 1302).** Scarce places (`solitary_places`). The first inmate to be locked up takes it. Later ones get `solitary_full`.
- **Contraband (576-640).** `smuggle` takes from the first bringer with enough stock. The order is insider, then organization members, then household. Two prisoners can drain the same bringer in one tick. The first processed gets it.
- **Searches (8434-8515).** Rolls are `roll(seed, person, tick, salt)` (1308), a pure hash, so they do not depend on order. What they compare against does.
- **Work (about 9260-9340).**
  - Wages are paid from one `rule.employer` account. Early workers drain it, and later ones hit `work_unpaid` (9279). Workshop inputs are consumed the same way (`produced`, 642), giving `work_idle` (9284).
  - Each wage is also paid as a debt payment (`ObligationCommand::Pay`). The **debt changes for the lender and collection family** in the same tick.
- **Weapons (1234-1290, 9355-9385).** Hand-over to the first fellow member by ID who is not armed.
- **Next tick.** All of this could wait a period except where it touches the shared accounts or places above. Those need a claim.

### 8. Gangs and fights (`8800-9250`)

- **Join or found.**
  - `max_by_key((size, Reverse(org id)))` picks the biggest organization (8800, 8953).
  - Founders are sorted, and `founders[0]` leads (8896).
  - A gang founded by one inmate changes `membership` for the others, so **a later inmate in the same tick sees it and may join** (8832).
- **Fight.** `rival_of` takes the first rival by ID (1114). Weapon handover follows a fight win.
- **Hand-over.** These call `allegiance::{join, affiliate, assault, stance, suspect, stops, seats::first, acquaint, fellows, doubt, inflame, hostile}`.
- **Order dependence.** A kill by an earlier fight removes the target from later `crowd_held`.

### 9. Ways out: tunnels, following, breakout (`8530-8700`, 1075-1112)

- `opening_for` takes the first matching opening (1075). `follow_through` decrements the `places` counter (1101).
- An opening created by a lower-ordered inmate this tick can be followed this tick (`opening.by != person`, `tick <= opening.tick + period`).
- The escaper is released through `escape_for_regime`, so they are free and eligible for decisions this tick.
- **Contention.** Followers compete for limited `places`. The first processed wins.
- **Cross-family.** The released escaper can work, travel and trade this same tick.

### 10. Debt-side case calls (`prosecute` 6351, `aftermath` 6609, parole 6930-7090, `exile`, `try_flights`)

- All end in `pursue`. Order is by debt ID (a `BTreeMap`), then escapes, captives by guard ID, expelled by person ID, paroles by case ID, then attacks.
- **Captives (6630-6890).** Ransom is paid from the jailer's account to the captor's organization (`transfer_resource`). The first captive processed wins when funds are short. Escape rolls use `roll(seed, guard, tick, 10)`.
- **Parole revoke.** A new case or act since `granted` triggers it. It reads other cases created earlier this tick.
- I did not read these in depth. They belong mostly to the collection family.

### 11. `free_hostages` and `restore_robberies` (7360-7500)

- Both are capped at 64 (`take`). Both run after the cases are pursued.
- `free_hostages` reads `guilty` from the finding of this tick. It issues a protection order and frees the hostage, and the freed person acts this tick.
- `restore_robberies` seizes the robber's balances above the protected amount, wallet by wallet in account ID order. It stops when the robbery is made whole, so wallet order decides which wallets pay. Its debits race with the lender's seizures earlier in the tick.

## Summary lists

### 1. Places where ascending ID or a fixed order decides who gets something

- Case order: offences, robberies, assaults, extortions, by sequence (`regime.rs:7154-7176`).
- One case per offender: `busy.insert` (7182, 7224).
- The cap of 64 cases (7229, 7286), also 7380, 7453.
- Investigator: lowest `(needs, id)` (court.rs, `.min()`).
- Court hearing and investigation slots: first case to advance (`cases.rs:2171-2201`).
- Block: lowest `(count, block)` (`regime.rs:8219`).
- Solitary places: first inmate locked (1290).
- Contraband bringer: first with stock (576-640).
- Workshop wage and inputs: first worker processed (9260-9290; 642).
- Weapon hand-over: first unarmed fellow by ID (9364).
- Rival to fight: first by ID (1114).
- Gang to join: biggest, ties to the lowest org ID (8800, 8953).
- Opening to follow, and its places counter (1075, 1101).
- Riot loot taker, victims and attackers (739-870).
- Executor: first non-refusing substitute (`appoint`, 1777-1830).
- Captive and parole order: `BTreeMap` order (6630, 6930).
- Restitution wallets in account ID order (7453-7500).

### 2. Chains into other families

- **Detention against work and decisions.** `regime::run` precedes decisions, so a detained person is skipped the same tick (`lib.rs:1815-1839`). Planner and prices ran before and saw them free (1695, 1704). This is the one-tick edge the plan needs to define.
- **Release against work.** Release or escape in the regime makes the person eligible this tick.
- **Prison work against collection.** Wage and debt payment in the same tick as the lender's turn, which ran earlier (3430).
- **Verdict against the debt.** `guilty` reads the amount owed after the lender's payments this tick.
- **Verdict against offices.** Guilt removes and innocence restores offices inside the same core call (`cases.rs:2324-2380`). A removed investigator or judge changes the next case's staff and slots. Core refuses a transition when staff are missing.
- **Gang founding.** Allegiance state (membership) changes for later inmates in the same tick.
- **Allegiance gates.** `relieves`, `hides`, `bend`, `gives_way`, `stops_order` (called in `justice.rs`). These read bent-police state that other readers cover.
- **Host-scheduled justice.** `justice::run_due` runs after decisions (`lib.rs:2080`). A scheduled custody order takes effect after the person acted that tick.
- **Travel.** Custody changes a journey's position and cause chain (`justice.rs`, `apply_now`).

### 3. Order-dependent effects other than ID

- `jail_turn` is computed by the first detained inmate processed, then cached by `reckoned_at` (982-1048).
- `custody.block` is written at once, so later inmates count it.
- The `issued … max()` order lookup (about 9566-9590).
- Event IDs and case input IDs depend on the order of acts. Input IDs include `tick` and `case_id`, so a clash would refuse an act.
- Order IDs are allocated in core as issued.
- `acts.len() >= 64` checks inside loops (7286, 6410, 7005) depend on how many earlier rules pushed rows.
- `mark_weapon` sets the weapon on `index == 0` of the person's custody cases (1268).
- `harmed` rows are appended after the case's own acts (`acts.extend(harmed)`).
- Rolls are pure hashes of `(seed, person, tick, salt)`, so they are not order-dependent. The state they are compared with is.

Case IDs themselves come from record sequences (`format!("{prefix}:{sequence}")`, 7229). They are allocated when the act is recorded, not in this family.
