# Creating factions

**Status:** decided 2026-12-03. No code yet. Starts after the arrears phase's
extralegal slice.

## What exists (read 2026-12-03)

- **Breakaway** (`World::split_organization*`, `attempt_split`): at least two members
  leave a source organization with some of its accounts and offices. The source's
  governance must authorize it and the source must be marked dynamic.
- **Chartered formation** (`World::form_organization`): the same request plus a
  charter; it still starts from a source organization.
- **Internal group**: a sub-group inside an organization, not a new one.
- **Founding from nothing**: `Institutions::form` exists (a founder who is a member, a
  support threshold, an operating-capacity threshold, no holdings created), but no
  `World` command reaches it.
- **Joining** (`World::record_joining`, 2026-12-03) and **exile** (an executed exile
  order ends a membership).
- Every organization in the shipped scenarios is `Fixed`, so none of them can split,
  merge or be dissolved, and nobody in the simulation decides any of it: these are
  host commands only.

## User decisions, 2026-12-03 (verbatim)

1. **Who can create one:** "Breakaways (with or without consent applying some kind of
   measures on each kind) and out of nothing. All this has to be tied to
   game/simulation ability to do this."
2. **What triggers it:** "Player and declared rule": a host or player command at any
   time, and a rule the regime table declares (enough unfactioned people at one site
   sharing a declared condition found a faction).
3. **What it starts with:** "All these options apply, pool share, an external sponsor
   and nothing."
4. **Which shipped factions are changeable:** "Everything dynamic, also there could be
   more than one legal authority (maybe we could have some cap so there isnt one per
   npc or something unfeasible like that)."

## What follows from them

- **Three ways in, each with its own conditions ("measures"):**
  - consented breakaway: as today, with the source's authorization;
  - breakaway without consent: no authorization from the source, so it needs its own
    declared conditions and its own consequences. To be designed: what the leavers may
    take (nothing of the source's by default), and what the source may do in return
    (the departure is an offence under its table, hostility, the recovery ladder for
    anything taken);
  - founding from nothing by unfactioned people.
- **Tied to what the host can do** (my reading of decision 1): creating a faction is
  allowed only where the host declares it can represent one. A game that cannot show a
  new faction declares that, and core refuses the creation as unsupported, which is
  distinct from refused on its merits. To confirm with the user.
- **Endowment is declared per creation:** nothing, a pooled share of each founder's
  money, or a transfer from a named sponsor. An account for the new faction is opened
  at the founders' site. Nothing is created.
- **Every shipped organization becomes dynamic**, the court included, so a world can
  lose a legal authority. New organizations are always dynamic already.
- **More than one legal authority, with a cap:** legal authority can be granted to a
  new faction, and the world declares a maximum number of organizations holding
  authority in a jurisdiction. The cap is validated configuration; who grants the
  authority (the regime table, an existing authority, or seizure of it) is to be
  designed.
- **Triggers:** a host command, and a declared regime rule evaluated at the regime
  turn, deterministic and replayable.

## Open points for the design

- The conditions and consequences of a breakaway without consent.
- How the host declares what it can represent, and at what granularity.
- Who grants legal authority to a new faction, and what the cap counts.
- What losing the only court does to open cases, standing orders and custody.
- Which declared conditions the founding rule may test (exiled, unpaid wages, late
  debt, no faction), and the minimum number of founders.
