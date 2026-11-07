import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

import {
  countAtCursor,
  cursorCountText,
  cursorGroupEmptyText,
  cursorWindowNotice,
  filterAtCursor,
  filterRecordsAtCursor,
  hiddenUnknownText,
  isAtCursor,
  moveCursor,
  personEventsAtCursor,
  recordedTicks,
  stepCursor,
  tabCursorCounts,
} from './tickCursor'

/**
 * The tick cursor is presentation-only: it lives in the URL hash and never
 * becomes a host or runtime command. These tests pin the pure rules the shell
 * and the panels share — matching, adjacency for `[` / `]`, unknown ticks and
 * the per-tab counts. `fde15Fixture.json` is real runtime output and is never
 * edited; the expected counts were derived from its recorded ticks directly.
 */
const events: readonly unknown[] = [
  { id: 1, tick: 4, kind: 'recorded', actor: 7 },
  { id: 2, tick: 1, kind: 'recorded', actor: null },
  { id: 3, tick: 4, kind: 'recorded', actor: 7 },
  { id: 4, tick: null, kind: 'recorded-unknown-tick', actor: 7 },
  { id: 5, kind: 'recorded-unknown-tick', actor: 7 },
]

interface Fixture {
  readonly tick: number
  readonly world: Record<string, unknown>
  readonly events: readonly unknown[]
}

function loadFixture(): Fixture {
  const path = new URL('./fde15Fixture.json', import.meta.url)
  return JSON.parse(readFileSync(path, 'utf8')) as Fixture
}

describe('recorded ticks and adjacency', () => {
  it('lists only known ticks, sorted and deduplicated', () => {
    expect(recordedTicks(events)).toEqual([1, 4])
    expect(recordedTicks([])).toEqual([])
    expect(recordedTicks(null)).toEqual([])
  })

  it('starts at the nearest recorded edge when no cursor is selected', () => {
    expect(moveCursor(null, [1, 4], 'next')).toBe(1)
    expect(moveCursor(null, [1, 4], 'previous')).toBe(4)
  })

  it('moves to the adjacent recorded tick in both directions', () => {
    expect(moveCursor(1, [1, 4], 'next')).toBe(4)
    expect(moveCursor(4, [1, 4], 'previous')).toBe(1)
  })

  it('stays put at an edge instead of wrapping around', () => {
    expect(moveCursor(1, [1, 4], 'previous')).toBe(1)
    expect(moveCursor(4, [1, 4], 'next')).toBe(4)
  })

  it('moves from an unrecorded cursor to the nearest recorded tick in that direction', () => {
    expect(moveCursor(3, [1, 4], 'next')).toBe(4)
    expect(moveCursor(3, [1, 4], 'previous')).toBe(1)
    expect(moveCursor(0, [1, 4], 'previous')).toBe(0)
    expect(moveCursor(5, [1, 4], 'next')).toBe(5)
  })

  it('does nothing when the window records no tick', () => {
    expect(moveCursor(null, [], 'next')).toBeNull()
    expect(moveCursor(3, [], 'previous')).toBe(3)
  })
})

describe('unknown ticks are never zero', () => {
  it('only matches a known tick exactly', () => {
    expect(isAtCursor(4, 4)).toBe(true)
    expect(isAtCursor(0, 0)).toBe(true)
    expect(isAtCursor(null, 0)).toBe(false)
    expect(isAtCursor(null, null)).toBe(false)
    expect(isAtCursor(4, null)).toBe(false)
    expect(isAtCursor(4, 5)).toBe(false)
  })

  it('never counts an unknown tick as tick zero or as the cursor', () => {
    expect(countAtCursor([1, 4, 4, null], 4)).toBe(2)
    expect(countAtCursor([1, 4, 4, null], 0)).toBe(0)
    expect(countAtCursor([1, 4, 4, null], null)).toBe(0)
  })

  it('omits the count phrase when no tick is selected', () => {
    expect(cursorCountText(0, null)).toBe('No tick selected')
    expect(cursorCountText(1, 4)).toBe('1 record at tick 4')
    expect(cursorCountText(0, 4)).toBe('0 records at tick 4')
    expect(cursorCountText(2, 4)).toBe('2 records at tick 4')
  })
})

/**
 * Shift+`[` / Shift+`]` step the cursor by exactly one tick instead of jumping
 * to the next recorded tick. The step stays inside `0..current tick`, is
 * presentation-only and never invents a tick the snapshot does not have.
 */
describe('stepping the cursor by one tick', () => {
  it('steps exactly one tick in both directions', () => {
    expect(stepCursor(4, 1, 12)).toBe(5)
    expect(stepCursor(4, -1, 12)).toBe(3)
  })

  it('clamps to zero and to the current tick instead of leaving the range', () => {
    expect(stepCursor(0, -1, 12)).toBe(0)
    expect(stepCursor(12, 1, 12)).toBe(12)
    expect(stepCursor(30, 1, 12)).toBe(12)
    expect(stepCursor(30, -1, 12)).toBe(12)
  })

  it('starts from the edges of the range when no cursor is selected yet', () => {
    expect(stepCursor(null, 1, 12)).toBe(0)
    expect(stepCursor(null, -1, 12)).toBe(12)
  })

  it('never invents a tick when the snapshot reports no current tick', () => {
    expect(stepCursor(3, 1, null)).toBe(3)
    expect(stepCursor(null, 1, null)).toBeNull()
    expect(stepCursor(3, 1, -1)).toBe(3)
  })

  it('ignores a zero or non-integer step', () => {
    expect(stepCursor(4, 0, 12)).toBe(4)
    expect(stepCursor(4, 1.5, 12)).toBe(4)
    expect(stepCursor(4, Number.NaN, 12)).toBe(4)
  })
})

/**
 * The snapshot carries a bounded event window, so a cursor before the oldest
 * returned event has no older records here. That is unknown, not zero records.
 */
describe('the returned-window boundary notice', () => {
  it('names the oldest returned tick instead of reporting zero records', () => {
    expect(cursorWindowNotice(3, 10)).toBe(
      'Tick 3 is older than the returned event window (oldest 10)',
    )
    expect(cursorCountText(0, 3, 10)).toBe(
      'Tick 3 is older than the returned event window (oldest 10)',
    )
  })

  it('keeps the plain count when the cursor is inside or after the window', () => {
    expect(cursorWindowNotice(10, 10)).toBeNull()
    expect(cursorWindowNotice(12, 10)).toBeNull()
    expect(cursorCountText(0, 12, 10)).toBe('0 records at tick 12')
    expect(cursorCountText(4, 4, 1)).toBe('4 records at tick 4')
  })

  it('has no notice without a cursor or without a readable window', () => {
    expect(cursorWindowNotice(null, 10)).toBeNull()
    expect(cursorWindowNotice(3, null)).toBeNull()
    expect(cursorWindowNotice(3, -1)).toBeNull()
    expect(cursorCountText(0, null, 10)).toBe('No tick selected')
  })

  it('reports the boundary on the selected person as well', () => {
    const older = personEventsAtCursor(events, 7, 0)
    expect(older.olderThanWindow).toBe(true)
    expect(older.inWindow).toBe(false)
    expect(personEventsAtCursor(events, 7, 1).olderThanWindow).toBe(false)
    expect(personEventsAtCursor(events, 7, 9).olderThanWindow).toBe(false)
    expect(personEventsAtCursor([], 7, 0).olderThanWindow).toBe(false)
    expect(personEventsAtCursor(events, 7, null).olderThanWindow).toBe(false)
  })
})

describe('person events at the cursor', () => {
  it('lists only events recorded at the cursor for that person', () => {
    const view = personEventsAtCursor(events, 7, 4)
    expect(view.events.map((event) => event.id)).toEqual([1, 3])
    expect(view.windowKnown).toBe(true)
    expect(view.inWindow).toBe(true)
    expect(view.windowMin).toBe(1)
    expect(view.windowMax).toBe(4)
  })

  it('reports a cursor outside the recorded window instead of inventing events', () => {
    expect(personEventsAtCursor(events, 7, 0).inWindow).toBe(false)
    expect(personEventsAtCursor(events, 7, 9).inWindow).toBe(false)
    expect(personEventsAtCursor(events, 7, 9).events).toEqual([])
    expect(personEventsAtCursor(events, 7, null).inWindow).toBe(false)
    expect(personEventsAtCursor([], 7, 4).windowKnown).toBe(false)
  })

  it('keeps a tick with no event for that person a recorded none', () => {
    const view = personEventsAtCursor(events, 7, 1)
    expect(view.inWindow).toBe(true)
    expect(view.events).toEqual([])
  })
})

describe('per-tab cursor counts', () => {
  it('counts every tab from the same recorded window and projections', () => {
    const fixture = loadFixture()
    expect(tabCursorCounts(fixture.world, fixture.events, 12)).toEqual({
      overview: 33,
      map: 23,
      people: 23,
      economy: 16,
      institutions: 15,
      events: 33,
      debug: 33,
    })
  })

  it('counts orders and assignment changes on the tick that recorded them', () => {
    const fixture = loadFixture()
    // 9 distinct recorded events (8 institution events plus one
    // scheduled-work-only event; a justice event in both lists counts once)
    // + one assignment change + one order executed at 11 = 11 records.
    const at11 = tabCursorCounts(fixture.world, fixture.events, 11)
    expect(at11.economy).toBe(14)
    expect(at11.institutions).toBe(11)
    // At 9 the same order was issued, next to 3 recorded events = 4 records.
    const at9 = tabCursorCounts(fixture.world, fixture.events, 9)
    expect(at9.institutions).toBe(4)
  })

  it('returns zero for every tab when no tick is selected', () => {
    const fixture = loadFixture()
    expect(tabCursorCounts(fixture.world, fixture.events, null)).toEqual({
      overview: 0,
      map: 0,
      people: 0,
      economy: 0,
      institutions: 0,
      events: 0,
      debug: 0,
    })
  })
})


/**
 * The "Only records at cursor" filter. It runs on the recorded rows *before*
 * pagination, and an unknown tick is hidden and reported, never silently
 * counted as tick zero.
 */
describe('filtering records at the cursor', () => {
  const ledger = [
    { id: 1, tick: 12 },
    { id: 2, tick: 11 },
    { id: 3, tick: null },
    { id: 4, tick: 12 },
    { id: 5, tick: null },
  ]
  const tickOf = (row: { tick: number | null }) => row.tick

  it('keeps every record when no cursor is set, and says the filter is off', () => {
    const result = filterAtCursor(ledger, tickOf, null)
    expect(result.rows.map((row) => row.id)).toEqual([1, 2, 3, 4, 5])
    expect(result.active).toBe(false)
    expect(result.hiddenUnknown).toBe(0)
    expect(result.hiddenElsewhere).toBe(0)
  })

  it('keeps only records recorded at the cursor and reports hidden unknown ticks', () => {
    const result = filterAtCursor(ledger, tickOf, 12)
    expect(result.rows.map((row) => row.id)).toEqual([1, 4])
    expect(result.active).toBe(true)
    expect(result.hiddenUnknown).toBe(2)
    expect(result.hiddenElsewhere).toBe(1)
  })

  it('never treats an unknown tick as tick zero', () => {
    const withZero = [{ id: 1, tick: 0 }, { id: 2, tick: null }]
    const result = filterAtCursor(withZero, tickOf, 0)
    expect(result.rows.map((row) => row.id)).toEqual([1])
    expect(result.hiddenUnknown).toBe(1)
  })

  it('matches a record that carries the cursor on any of its ticks', () => {
    const orders = [
      { id: 1, ticks: [9, null, null] },
      { id: 2, ticks: [null, 12] },
      { id: 3, ticks: [null, null] },
      { id: 4, ticks: [8, 9] },
    ]
    const ticksOf = (order: { ticks: (number | null)[] }) => order.ticks
    const result = filterRecordsAtCursor(orders, ticksOf, 9)
    expect(result.rows.map((order) => order.id)).toEqual([1, 4])
    // Only a record with no recorded tick at all counts as unknown.
    expect(result.hiddenUnknown).toBe(1)
    expect(result.hiddenElsewhere).toBe(1)
  })

  it('words the hidden count honestly, with a correct plural', () => {
    expect(hiddenUnknownText(3)).toBe('3 records with unknown tick hidden')
    expect(hiddenUnknownText(1)).toBe('1 record with unknown tick hidden')
    expect(hiddenUnknownText(0)).toBe('0 records with unknown tick hidden')
  })
})

/**
 * The per-group line under a filtered list. The snapshot returns a bounded
 * event window, so "no record at T" is only knowable inside it; when the cursor
 * predates the window the group is unknown, not empty.
 */
describe('the per-group empty line at the cursor', () => {
  it('keeps the known-none wording while the cursor is inside the window', () => {
    expect(cursorGroupEmptyText('membership record', 5, null))
      .toBe('No membership record at tick 5; the filter hides the other ticks.')
  })

  it('says the group is unknown, not none, when the cursor predates the window', () => {
    const notice = 'Tick 2 is older than the returned event window (oldest 5)'
    const text = cursorGroupEmptyText('membership record', 2, notice)
    expect(text).toContain('unknown, not none')
    expect(text).toContain('older than the returned event window')
    // The unknown line never claims the group recorded no record at that tick.
    expect(text).not.toMatch(/^No /)
    expect(text).not.toContain('No membership record at tick 2')
  })
})
