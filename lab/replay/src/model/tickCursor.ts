/**
 * Shared tick cursor: matching, `[` / `]` adjacency and per-tab counts.
 *
 * The cursor is presentation-only. It lives in the URL hash, never in canonical
 * state, and changing it emits no host or runtime command payload. Every
 * function here is pure so the shell and the panels cannot disagree about which
 * record is "at cursor".
 *
 * An unknown tick is never tick zero: a record whose tick the snapshot does not
 * carry is never marked, and a null cursor matches nothing.
 */
import { readEconomy } from './economy'
import { readRawEvents, type RawEvent } from './eventTimeline'
import { readInstitutions } from './institutions'
import { readScheduledWork } from './projections'

export type CursorDirection = 'previous' | 'next'

export interface TabCursorCounts {
  readonly overview: number
  readonly map: number
  readonly people: number
  readonly economy: number
  readonly institutions: number
  readonly events: number
  readonly debug: number
}

export interface PersonCursorEvents {
  readonly events: readonly RawEvent[]
  readonly cursor: number | null
  readonly windowKnown: boolean
  /** False when the cursor is before the first or after the last recorded tick. */
  readonly inWindow: boolean
  /** True when the cursor predates the oldest event the snapshot returned. */
  readonly olderThanWindow: boolean
  readonly windowMin: number | null
  readonly windowMax: number | null
}

function knownTick(value: unknown): number | null {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 ? value : null
}

function sortedTicks(raw: readonly RawEvent[]): number[] {
  const ticks = new Set<number>()
  for (const event of raw) if (event.tick !== null) ticks.add(event.tick)
  return [...ticks].sort((left, right) => left - right)
}

/** Recorded ticks in the snapshot's event window, sorted and deduplicated. */
export function recordedTicks(events: unknown): number[] {
  return sortedTicks(readRawEvents(events))
}

/**
 * Move the cursor to the adjacent tick that has a recorded event. With no
 * cursor, `next` starts at the first recorded tick and `previous` at the last.
 * An unrecorded cursor moves to the nearest tick in that direction; at either
 * edge, or with no recorded ticks, the cursor does not move.
 */
export function moveCursor(
  current: number | null,
  ticks: readonly number[],
  direction: CursorDirection,
): number | null {
  if (ticks.length === 0) return current
  if (current === null) return direction === 'next' ? ticks[0]! : ticks[ticks.length - 1]!
  const index = ticks.indexOf(current)
  if (index >= 0) {
    const nextIndex = direction === 'next' ? index + 1 : index - 1
    return nextIndex >= 0 && nextIndex < ticks.length ? ticks[nextIndex]! : current
  }
  if (direction === 'next') {
    const next = ticks.find((tick) => tick > current)
    return next ?? current
  }
  let previous: number | null = null
  for (const tick of ticks) if (tick < current) previous = tick
  return previous ?? current
}

/** True only when both ticks are known and equal; a null tick is never zero. */
export function isAtCursor(tick: number | null, cursor: number | null): boolean {
  return tick !== null && cursor !== null && tick === cursor
}

/**
 * Move the presentation-only cursor by exactly one tick, inside `0..latest`.
 * With no cursor selected, `forward` starts at 0 and `backward` at the current
 * tick, the same convention `moveCursor` uses for the recorded edges. An
 * unknown latest tick, a zero step or a non-integer step leaves the cursor
 * alone: the shell never invents a tick the snapshot does not have.
 */
export function stepCursor(
  current: number | null,
  delta: number,
  latest: number | null,
): number | null {
  if (latest === null || !Number.isSafeInteger(latest) || latest < 0) return current
  if (!Number.isSafeInteger(delta) || delta === 0) return current
  if (current === null) return delta > 0 ? 0 : latest
  const next = current + delta
  return Math.min(latest, Math.max(0, next))
}

/**
 * The snapshot returns a bounded event window, so a cursor older than its
 * oldest record has no records *here* — that is unknown, not zero. Returns the
 * notice the count phrases and the top bar show, or null when the cursor is
 * inside (or after) the window, or when no window is readable.
 */
export function cursorWindowNotice(cursor: number | null, windowMin: number | null): string | null {
  if (cursor === null || windowMin === null) return null
  if (!Number.isSafeInteger(windowMin) || windowMin < 0) return null
  if (cursor >= windowMin) return null
  return `Tick ${cursor} is older than the returned event window (oldest ${windowMin})`
}

/** Count record ticks equal to the cursor, ignoring unknown ticks. */
export function countAtCursor(ticks: Iterable<number | null>, cursor: number | null): number {
  if (cursor === null) return 0
  let count = 0
  for (const tick of ticks) if (isAtCursor(tick, cursor)) count += 1
  return count
}

/**
 * The visible per-tab phrase; unknown/absent cursors say so instead of "0".
 * When the cursor predates the oldest tick the window returned, the phrase
 * reports that boundary rather than a zero the snapshot cannot justify.
 */
export function cursorCountText(
  count: number,
  cursor: number | null,
  windowMin: number | null = null,
): string {
  if (cursor === null) return 'No tick selected'
  const notice = cursorWindowNotice(cursor, windowMin)
  if (notice !== null) return notice
  return `${count} record${count === 1 ? '' : 's'} at tick ${cursor}`
}

/**
 * The per-group line under a list the cursor filter emptied. Inside the
 * returned window an empty list is a known "recorded none"; when the cursor
 * predates the window the snapshot cannot know, so the line says the group is
 * unknown, not empty, exactly like the tab-level notice.
 */
export function cursorGroupEmptyText(
  subject: string,
  cursor: number | null,
  notice: string | null | undefined,
): string {
  const tick = cursor === null ? 'unknown' : String(cursor)
  if (notice !== null && notice !== undefined) {
    return `The ${subject} at tick ${tick} is unknown, not none: the tick is older than the returned event window, so an empty list here is not evidence of absence.`
  }
  return `No ${subject} at tick ${tick}; the filter hides the other ticks.`
}

/**
 * The selected person's recorded events at the cursor, from the snapshot's
 * event window. The window carries no per-person history, so this never
 * reconstructs a person's state at an earlier tick.
 */
export function personEventsAtCursor(
  events: unknown,
  personId: number,
  cursor: number | null,
): PersonCursorEvents {
  const raw = readRawEvents(events)
  const ticks = sortedTicks(raw)
  const windowMin = ticks.length === 0 ? null : ticks[0]!
  const windowMax = ticks.length === 0 ? null : ticks[ticks.length - 1]!
  const windowKnown = windowMin !== null && windowMax !== null
  const inWindow = cursor !== null && windowKnown && cursor >= windowMin && cursor <= windowMax
  return {
    events: cursor === null
      ? []
      : raw.filter((event) => event.actor === personId && event.tick === cursor),
    cursor,
    windowKnown,
    inWindow,
    olderThanWindow: cursor !== null && windowKnown && cursor < windowMin,
    windowMin,
    windowMax,
  }
}

/**
 * Tick-stamped record counts for every tab, so the user can see where the
 * cursor matters without scrolling. Events are counted from the recorded window
 * (and actor-bearing events for Map/People). Economy and Institutions count the
 * distinct rows their projections display, using stable keys so a ledger row
 * attached to two accounts, or a finding shown on both a person and a case, is
 * counted once.
 */
export function tabCursorCounts(
  world: unknown,
  events: unknown,
  cursor: number | null,
): TabCursorCounts {
  // No cursor means nothing to count; skip every projection on the hot path.
  if (cursor === null) {
    return { overview: 0, map: 0, people: 0, economy: 0, institutions: 0, events: 0, debug: 0 }
  }
  const raw = readRawEvents(events)
  const eventCount = countAtCursor(raw.map((event) => event.tick), cursor)
  const personEventCount = countAtCursor(
    raw.filter((event) => event.actor !== null).map((event) => event.tick),
    cursor,
  )

  const economy = readEconomy(world, undefined, events)
  const economyKeys = new Set<string>()
  for (const group of economy.groups) {
    for (const account of group.accounts) {
      for (const row of account.ledger) {
        if (isAtCursor(row.tick, cursor)) economyKeys.add(`ledger:${row.id}`)
      }
    }
  }
  for (const recipe of economy.recipes) {
    for (const usage of recipe.usage) {
      if (isAtCursor(usage.tick, cursor)) economyKeys.add(`usage:${recipe.id}:${usage.tick}`)
    }
  }
  for (const contractEvent of economy.contractEvents) {
    if (isAtCursor(contractEvent.tick, cursor)) economyKeys.add(`contract-event:${contractEvent.index}`)
  }

  const work = readScheduledWork(world, undefined, events)
  work.receipts.forEach((receipt, index) => {
    if (isAtCursor(receipt.tick, cursor)) economyKeys.add(`receipt:${index}`)
  })
  work.events.forEach((event, index) => {
    if (isAtCursor(event.tick, cursor)) economyKeys.add(`scheduled:${event.id ?? `index-${index}`}`)
  })

  const institutions = readInstitutions(world, undefined, events)
  const institutionKeys = new Set<string>()
  for (const faction of institutions.factions) {
    faction.members.forEach((member, index) => {
      if (isAtCursor(member.joined, cursor) || isAtCursor(member.left, cursor)) {
        institutionKeys.add(`member:${faction.organizationId}:${member.personId}:${index}`)
      }
    })
    for (const office of faction.offices) {
      office.recordedAssignments.forEach((assignment, index) => {
        if (isAtCursor(assignment.start, cursor) || isAtCursor(assignment.end, cursor)) {
          institutionKeys.add(
            `assignment:${faction.organizationId}:${office.officeId}:${assignment.personId}:${index}`,
          )
        }
      })
    }
  }
  for (const legalCase of institutions.cases) {
    legalCase.filings.forEach((filing, index) => {
      if (isAtCursor(filing.tick, cursor)) institutionKeys.add(`filing:${legalCase.id}:${index}`)
    })
    legalCase.evidence.forEach((evidence, index) => {
      if (isAtCursor(evidence.tick, cursor)) {
        institutionKeys.add(`evidence:${legalCase.id}:${evidence.id ?? index}`)
      }
    })
    for (const finding of legalCase.findings) {
      // The same recorded finding is shown on the person too; one key counts it once.
      if (isAtCursor(finding.tick, cursor)) {
        institutionKeys.add(`finding:${finding.caseId}:${finding.finding}:${finding.tick}`)
      }
    }
  }
  for (const person of institutions.people) {
    for (const finding of person.findings) {
      if (isAtCursor(finding.tick, cursor)) {
        institutionKeys.add(`finding:${finding.caseId}:${finding.finding}:${finding.tick}`)
      }
    }
  }
  for (const order of institutions.orders) {
    if (isAtCursor(order.issued, cursor) ||
      isAtCursor(order.expiry, cursor) ||
      isAtCursor(order.executedAt, cursor)) {
      institutionKeys.add(`order:${order.id}`)
    }
  }
  institutions.events.forEach((entry, index) => {
    if (isAtCursor(entry.event.tick, cursor)) {
      institutionKeys.add(`event:${entry.event.id ?? `index-${index}`}`)
    }
  })
  work.events.forEach((event, index) => {
    // A justice event is listed both as an institution event and as a
    // scheduled-work entry; the shared key counts the recorded event once.
    if (isAtCursor(event.tick, cursor)) institutionKeys.add(`event:${event.id ?? `index-${index}`}`)
  })

  return {
    overview: eventCount,
    map: personEventCount,
    people: personEventCount,
    economy: economyKeys.size,
    institutions: institutionKeys.size,
    events: eventCount,
    debug: eventCount,
  }
}

/** Exposed for callers that already hold raw counts instead of a projection. */
export function countKnownTicks(values: readonly unknown[], cursor: number | null): number {
  return countAtCursor(values.map((value) => knownTick(value)), cursor)
}

/**
 * The result of "Only records at cursor" on one list: the rows that stay, and
 * what the filter removed. `hiddenUnknown` counts rows whose tick the snapshot
 * does not record (the tab reports them instead of hiding them silently);
 * `hiddenElsewhere` counts rows recorded at another tick. Either way a null
 * cursor means the filter is off and nothing is hidden.
 */
export interface CursorRecordFilter<T> {
  readonly rows: readonly T[]
  readonly active: boolean
  readonly hiddenUnknown: number
  readonly hiddenElsewhere: number
}

function inactive<T>(records: readonly T[]): CursorRecordFilter<T> {
  return { rows: [...records], active: false, hiddenUnknown: 0, hiddenElsewhere: 0 }
}

/**
 * Filter tick-stamped rows to the cursor. Callers apply this before pagination,
 * so page one is the first page *of the filtered set*, not of the whole list.
 */
export function filterAtCursor<T>(
  records: readonly T[],
  tickOf: (record: T) => number | null,
  cursor: number | null,
): CursorRecordFilter<T> {
  if (cursor === null) return inactive(records)
  const rows: T[] = []
  let hiddenUnknown = 0
  let hiddenElsewhere = 0
  for (const record of records) {
    const tick = tickOf(record)
    if (tick === null) hiddenUnknown += 1
    else if (tick === cursor) rows.push(record)
    else hiddenElsewhere += 1
  }
  return { rows, active: true, hiddenUnknown, hiddenElsewhere }
}

/**
 * Filter records that carry several recorded ticks (an order has issued,
 * expiry and execution ticks; an assignment has start and end). A record stays
 * when any of its ticks is the cursor, and counts as unknown only when it
 * records no tick at all.
 */
export function filterRecordsAtCursor<T>(
  records: readonly T[],
  ticksOf: (record: T) => readonly (number | null)[],
  cursor: number | null,
): CursorRecordFilter<T> {
  if (cursor === null) return inactive(records)
  const rows: T[] = []
  let hiddenUnknown = 0
  let hiddenElsewhere = 0
  for (const record of records) {
    const ticks = ticksOf(record)
    if (ticks.some((tick) => isAtCursor(tick, cursor))) rows.push(record)
    else if (ticks.every((tick) => tick === null)) hiddenUnknown += 1
    else hiddenElsewhere += 1
  }
  return { rows, active: true, hiddenUnknown, hiddenElsewhere }
}

/** The visible sentence a filtered tab shows, e.g. `3 records with unknown tick hidden`. */
export function hiddenUnknownText(count: number): string {
  return `${count} record${count === 1 ? '' : 's'} with unknown tick hidden`
}
