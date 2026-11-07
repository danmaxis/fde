import { describe, expect, it } from 'vitest'
import {
  localPositionText,
  parseLocalPositions,
  type LocalPositionsPage,
  type LocalPositionsState,
} from './localPositions'
import { parseTileWorld } from './tileWorld'

const map = parseTileWorld({
  schema_version: 1, source: 'generated.v1', seed: 42,
  width: 2, height: 2, quadrant_size: 8,
  cells: ['plain', 'forest', 'river', 'urban'],
  facilities: [], spawns: [],
})

const page = () => ({
  schema_version: 1, instance_id: 'instance-1', epoch: 3, region: 1, tick: 5,
  retained: { from: 1, to: 5 },
  people: [{ person: 1, x: 2, y: 3, anchor: 'place:market', path: [[2, 2], [2, 3]] }],
  occupancy: [{ x: 2, y: 3, count: 1 }],
  unknown: [2],
  in_transit_unknown: [3],
})

const parsed = (value: unknown = page()): LocalPositionsPage => {
  const result = parseLocalPositions(value, map, 1)
  if (!result.ok) throw new Error(result.error)
  return result.value
}

describe('local positions transport', () => {
  it('parses a retained page with anchors, paths and occupancy', () => {
    const value = parsed()
    expect(value.region).toBe(1)
    expect(value.positions.tick).toBe(5)
    expect(value.positions.retained).toEqual({ from: 1, to: 5 })
    expect(value.positions.people).toEqual([
      { person: 1, x: 2, y: 3, anchor: 'place:market', path: [[2, 2], [2, 3]] },
    ])
    expect(value.positions.occupancy).toEqual([{ x: 2, y: 3, count: 1 }])
    expect(value.positions.unknown).toEqual([2])
    expect(value.positions.inTransitUnknown).toEqual([3])
  })

  it('accepts a tick outside retention only as explicit nulls', () => {
    const value = parsed({
      ...page(),
      people: null, occupancy: null, unknown: null, in_transit_unknown: null,
    })
    expect(value.positions.people).toBeNull()
    expect(value.positions.occupancy).toBeNull()
    expect(value.positions.unknown).toBeNull()
    expect(value.positions.inTransitUnknown).toBeNull()
  })

  it('refuses a region other than the one asked for', () => {
    const result = parseLocalPositions(page(), map, 2)
    expect(result.ok).toBe(false)
    if (!result.ok) expect(result.error).toMatch(/records region 1, not 2/)
  })

  it('refuses a partial retention answer instead of inventing an empty list', () => {
    for (const broken of [
      { ...page(), people: null },
      { ...page(), occupancy: null },
      { ...page(), unknown: null },
      { ...page(), in_transit_unknown: null },
      { ...page(), people: null, occupancy: null, unknown: null, in_transit_unknown: null, retained: { from: null, to: 5 } },
      { ...page(), retained: { from: 6, to: 5 } },
    ]) {
      expect(parseLocalPositions(broken, map, 1).ok, JSON.stringify(broken)).toBe(false)
    }
  })

  it('refuses malformed people, paths, occupancy and unknown lists', () => {
    const person = page().people[0]!
    for (const broken of [
      { ...page(), people: [person, person] },
      { ...page(), people: [{ ...person, x: 9 }] },
      { ...page(), people: [{ ...person, anchor: '' }] },
      { ...page(), people: [{ ...person, path: [[2, 2]] }] },
      { ...page(), people: [{ ...person, path: [[2, 2], [9, 3]] }] },
      { ...page(), people: [{ ...person, path: [[2, 2], [2, 3], [2, 3]] }] },
      { ...page(), occupancy: [{ x: 2, y: 3, count: 2 }] },
      { ...page(), occupancy: [{ x: 2, y: 3, count: 0 }] },
      { ...page(), occupancy: [{ x: 2, y: 3, count: 1 }, { x: 2, y: 3, count: 1 }] },
      { ...page(), unknown: [1] },
      { ...page(), unknown: [2, 2] },
      { ...page(), in_transit_unknown: [3, 3] },
      { ...page(), tick: -1 },
      { ...page(), epoch: -1 },
      { ...page(), schema_version: 2 },
      { ...page(), instance_id: '' },
    ]) {
      expect(parseLocalPositions(broken, map, 1).ok, JSON.stringify(broken)).toBe(false)
    }
  })

  it('parses the source and reason of ring, history and refused answers', () => {
    expect(parsed({ ...page(), source: 'ring', reason: null }).positions.source).toBe('ring')
    const history = parsed({ ...page(), source: 'history', reason: null })
    expect(history.positions.source).toBe('history')
    expect(history.positions.people).toEqual(page().people)

    const refused = {
      ...page(), people: null, occupancy: null, unknown: null, in_transit_unknown: null,
    }
    const older = parsed({ ...refused, source: null, reason: 'not_retained' })
    expect(older.positions).toMatchObject({ source: null, reason: 'not_retained', people: null })
    const future = parsed({ ...refused, source: null, reason: 'future_tick', tick: 9 })
    expect(future.positions).toMatchObject({ source: null, reason: 'future_tick', tick: 9 })

    // An older server sends neither member; absence is not an error.
    expect(parsed().positions.source).toBeUndefined()
    expect(parsed().positions.reason).toBeUndefined()
  })

  it('refuses unknown or contradictory source and reason members', () => {
    const refused = {
      ...page(), people: null, occupancy: null, unknown: null, in_transit_unknown: null,
    }
    for (const broken of [
      { ...page(), source: 'cache' },
      { ...page(), source: 1 },
      { ...page(), source: 'ring', reason: 'future_tick' },
      { ...page(), source: null, reason: null },
      { ...refused, source: null, reason: 'unknown' },
      { ...refused, source: null, reason: null },
      { ...refused, source: 'history', reason: null },
      { ...page(), source: null, reason: 'not_retained' },
      { ...page(), source: 'history', reason: null, people: null,
        occupancy: null, unknown: null, in_transit_unknown: null },
    ]) {
      expect(parseLocalPositions(broken, map, 1).ok, JSON.stringify(broken)).toBe(false)
    }
  })

  it('draws a history page exactly like a ring page', () => {
    const ring: LocalPositionsState = {
      region: 1, tick: 5, status: 'loaded',
      page: parsed({ ...page(), source: 'ring', reason: null }), message: null,
    }
    const history: LocalPositionsState = {
      region: 1, tick: 5, status: 'loaded',
      page: parsed({ ...page(), source: 'history', reason: null }), message: null,
    }
    expect(localPositionText(history, 1, 1)).toBe(localPositionText(ring, 1, 1))
    expect(localPositionText(history, 1, 1)).toBe(
      'Local position: region 1 · x 2, y 3 · anchor place:market.',
    )
  })

  it('describes the inspector line without inventing a tile', () => {
    const state: LocalPositionsState = {
      region: 1, tick: 5, status: 'loaded', page: parsed(), message: null,
    }
    expect(localPositionText(state, 1, 1)).toBe(
      'Local position: region 1 · x 2, y 3 · anchor place:market.',
    )
    expect(localPositionText(state, 2, null)).toMatch(/position unknown/)
    expect(localPositionText(state, 3, null)).toMatch(/in transit, local position unknown/)
    expect(localPositionText(state, 4, 2)).toMatch(/in region 2; this map shows region 1/)
    expect(localPositionText(state, 5, 1)).toMatch(/not recorded for this person/)
    const outside: LocalPositionsState = {
      region: 1, tick: 5, status: 'loaded',
      page: parsed({ ...page(), people: null, occupancy: null, unknown: null, in_transit_unknown: null }),
      message: null,
    }
    expect(localPositionText(outside, 1, 1)).toBe('Local positions not retained for tick 5.')
    expect(localPositionText(null, 1, 1)).toBeNull()
    expect(localPositionText({ ...state, status: 'unavailable', page: null }, 1, 1)).toBeNull()
    expect(localPositionText({ ...state, status: 'loading', page: null }, 1, 1)).toMatch(/loading/)
    expect(localPositionText({ ...state, status: 'error', page: null, message: 'HTTP 500' }, 1, 1))
      .toMatch(/HTTP 500/)
  })
})
