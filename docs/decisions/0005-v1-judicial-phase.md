# ADR-0005 — Sequential v1 judicial input phases

Status: accepted by the user on 2026-10-28 (local time).

Immediate judicial inputs without `due` apply in the ordered command phase
(step 1). Inputs explicitly scheduled for a later tick fire in step 8. Status
observations, including custody, release and death, continue to apply in step 1.

This preserves the existing pre-freeze sequential behavior: immediate facts
can affect later production, needs and admissions in that tick. Scheduled
judicial work runs after activities, journeys and operations; due institutions
run after due justice. Within each scheduled kind, canonical input-ID order
determines execution. The host supplies authority, evidence, verdicts and
ordering; the core validates domain invariants.

This decision selects option A from the Claude coordinator handoff. It does
not authorize a v1 byte-for-byte freeze or accept the remaining G07 scope.
No fixture or event timing change is required by this decision.
