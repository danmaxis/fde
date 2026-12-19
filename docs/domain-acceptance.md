# Full-domain acceptance catalogue

Source: FDE-03 through FDE-06, FDE-07/11/12/14/17, and current user overrides.
This is a requirements checklist, not a claim that listed behavior is implemented.

> Note (2026-12-17): later work went beyond some limits written here. Loans and
> lenders (E06) and a browser viewer (`lab/replay`, under "Explicit nonclaims")
> now exist. The gate 08 acceptance is recorded at the end of
> [the G08 ledger](progress/g08-ledger.md); later work is recorded in
> [the Stage 2 ledger](progress/stage2-ledger.md). The list itself is unchanged.

## People (P)

- P01: optional membership is independent from employment, residence, supplies, protection and jurisdiction; preserve identity/history after death.
- P02: six bounded needs (satiety, energy, perceived safety, sociability, comfort, wellbeing), separate health, configurable decay and action relief; native/synthetic/aggregate/unsupported mappings avoid duplicate native consumption.
- P03: feasible actions are filtered before scoring by needs, economic value, commitments, traits, costs, perceived risk and principles; deterministic tie resolution of internal action IDs, recorded candidates/rejections and weights.
- P04: interruptible routines and commitments; custody/death/resource loss interrupt physical actions and correctly release reservations.
- P05: facts differ from beliefs; beliefs have subject, source, reliability, age/expiry and scope; false information can yield a coherent but suboptimal decision.
- P06: reputation is audience-specific with provenance; custody, conviction, acquittal and desmoralization have separate effects. Acquittal does not automatically repair reputation.
- P07: food purchase, work/wages, rest, conversation/information, comfort, safety and wellbeing actions actually modify needs and state without creating free resources.
- P08: death, detention, release and desertion are different transitions; membership departure preserves other relationships.

## Economy (E)

- E01: scenario-defined catalogue distinguishes fungible/stock/service/attribute; quantities/dimensions/conversions validate; assets and labor are not inventory.
- E02: atomic transfers/consumption/reservations and ledger causes; no negatives, double spend, implicit minting or partial failure.
- E03: available, reserved, in-transit and inaccessible stock are distinct; conservation includes explicit sources/sinks/losses.
- E04: production requires declared source, labor, input, access and capacity; native-authoritative flows never also produce FDE stock. Features alone never produce inventory.
- E05: operational capacity is limited by all input/personnel/vehicle/facility/schedule/authority bottlenecks; capacity differs from executed operations.
- E06: offers, acceptance, reservations, trade, cancellation/failure and settlement; wages/arrears; deterministic scarcity pricing; loans/advanced markets are not promised.
- E07: shipments have geography, route, ETA, capacity/risk/tariff/status; cargo unavailable until delivery; block/delay/loss/diversion explicit; no route invented without configured abstraction.
- E08: directed dependence and influence, delivery trust, alternatives and shared-risk externalities do not imply membership/hostility.

## Institutions (I)

- I01: persistent organizations, members, assets, resources, charters, competencies and multidimensional capacity/legitimacy/cohesion/dependence.
- I02: office definition, titular assignment, history and acting delegation are separate; singular cardinality and eligibility invariants.
- I03: command, council, democracy, board, charismatic and decentralized policies have finite implemented selection/authorization rules, not enum-only stubs. Detailed parliamentary simulation is excluded.
- I04: leader death -> vacancy -> eligible succession or explicit lack of authority; organization and assets remain.
- I05: custody -> suspension retaining titular history -> active co-holder or temporary appointment; guilty finding removes, innocence restores/ends temporary service. Dead people never restored.
- I06: fixed/internal-only/dynamic policies; formation/split/merge/dissolve preserve members, stock, contracts, offices, relations and history. Leadership/member/resource/support/infrastructure preconditions; denial/downgrade explicit; native materialization requires confirmation.
- I07: directed trust/hostility/legal-cooperation/resource-dependence can coexist; no inference from UI color.

## Justice (J)

- J01: distinct institutional competencies and jurisdiction; legal authority differs from execution capacity.
- J02: observed/reported/investigating/insufficient-evidence/archived/accused/hearing/convicted/acquitted/appeal/finalized lifecycle, with validated actor/preconditions and preserved filings/deadlines/outcome history.
- J03: evidence has origin, reliability, admissibility, accessibility and tick; scenario profile defines minimum admissible evidence and decision policy, rather than universal score-based guilt.
- J04: order issued is not executed; physical native custody requires confirmation; detention is not conviction; virtual restrictions explicitly labeled.
- J05: capacity limits queue processing; shortage does not revoke jurisdiction; reputational and legal outcomes remain distinct.
- J06: commercial/institutional/legal/territorial/logistic/armed conflict types; strategic aggregate conflict resolution and costs, not tactical combat.

## Host, runtime and portability (H)

- H01: host resolves external authority/precedence/ties and protects native entities before effect requests; core validates resolved inputs and invariants. Never hide a known death.
- H02: known zero, unknown, unsupported, temporarily unavailable and expired observations stay distinct; declared capability degradation before ticks.
- H03: validated/versioned tuning metadata with slider/select/button hints and presets; runtime changes audited and replayable; invariant controls unavailable.
- H04: single writer; deterministic phases/IDs/RNG/arithmetic; external observations collected before tick; bounded causal cascades; structured explanations.
- H05: snapshots include versions, seed/strategy, ordered inputs/offsets/deduplication and pending effects; replay equals uninterrupted execution; wrong save/epoch fails atomically.
- H06: core alone and partial/semantic providers; duplicate death idempotent; native production not duplicated; unsupported projection never falsely confirmed.
- H07: fake adapter roundtrip, apply/verify interruption recovery, rejected/deferred/partial effects and reconciliation; native and virtual organizations distinct.

## Explicit nonclaims

The full domain above does not imply detailed tactical combat, universal real-world law, viral rumor networks, romance/genealogy, plant-level agriculture, advanced banking/inflation, complete parliamentary process, a game-specific adapter, terrain extraction, or a browser frontend. Any missing acceptance item must remain visibly incomplete rather than marked accepted by an interface or enum existing.
