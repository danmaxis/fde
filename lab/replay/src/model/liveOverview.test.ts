import { describe, expect, it } from 'vitest'

import { readOverviewTiles, readTickSeries, stockAvailabilityBar } from './liveOverview'

/**
 * Overview key numbers come from the recorded World only. A missing collection
 * is unknown, never zero, and a trend is plotted against ticks — the snapshot
 * carries no wall clock, so none is invented.
 */
const world = {
  tick: 6,
  people: {
    '1': { id: 1, relations: { membership: null } },
    '2': { id: 2, relations: { membership: 1 } },
    '3': { id: 3, relations: { membership: 1 } },
  },
  institutions: { organizations: {
    '1': { id: 1, name: 'Coop', offices: [{ id: 1, assignments: [] }], dissolved: false },
    '2': { id: 2, name: 'Court', offices: [{ id: 2, assignments: [{ person: 3, start: 0, end: null }] }], dissolved: true },
  } },
  justice: { cases: {
    'c1': { id: 'c1', stage: 'hearing', outcome: null },
    'c2': { id: 'c2', stage: 'closed', outcome: 'innocent' },
  }, orders: [] },
  economy: {
    accounts: {
      '1': { id: 1, owner: { kind: 'organization', id: 1 }, balances: { '1': { available: 5000, reserved: 1000, in_transit: 0, inaccessible: 0 } } },
      '2': { id: 2, owner: { kind: 'person', id: 1 }, balances: { '1': { available: 250, reserved: 0, in_transit: 0, inaccessible: 0 } } },
    },
    catalogue: { resources: [{ id: 1, name: 'credits' }] },
  },
}

describe('readOverviewTiles', () => {
  it('counts the recorded population and independents', () => {
    const tiles = readOverviewTiles(world, [])
    expect(tiles.population).toMatchObject({ value: 3, state: 'known' })
    expect(tiles.independents).toMatchObject({ value: 1, state: 'known' })
  })

  it('counts active crises from recorded case stages only', () => {
    const tiles = readOverviewTiles(world, [])
    // A closed case is not an active crisis; an open stage is.
    expect(tiles.activeCrises).toMatchObject({ value: 1, state: 'known' })
  })

  it('counts institutions with a recorded office but no current holder', () => {
    const tiles = readOverviewTiles(world, [])
    expect(tiles.leaderlessInstitutions).toMatchObject({ value: 1, state: 'known' })
  })

  it('aggregates stocks per resource bucket without folding reserved into available', () => {
    const tiles = readOverviewTiles(world, [])
    const credits = tiles.stocks.find((stock) => stock.resourceId === 1)
    expect(credits?.available).toMatchObject({ kind: 'known', scaled: 5250 })
    expect(credits?.reserved).toMatchObject({ kind: 'known', scaled: 1000 })
  })

  it('reports an absent collection as unknown rather than zero', () => {
    const tiles = readOverviewTiles({ tick: 0 }, [])
    expect(tiles.population.state).toBe('unknown')
    expect(tiles.leaderlessInstitutions.state).toBe('unknown')
    expect(tiles.stocks).toHaveLength(0)
  })

  it('reads the recorded case stages, not only the legacy closed names', () => {
    const tiles = readOverviewTiles({
      ...world,
      justice: { cases: {
        'c1': { id: 'c1', stage: 'archived', outcome: 'innocent' },
        'c2': { id: 'c2', stage: 'finalized', outcome: 'guilty' },
        'c3': { id: 'c3', stage: 'hearing', outcome: null },
      } },
    }, [])
    // Archived and finalized are finished; a case still at a hearing is active.
    expect(tiles.activeCrises).toMatchObject({ value: 1, state: 'known' })
  })

  it('reads the recorded titular and acting office assignments', () => {
    const tiles = readOverviewTiles({
      ...world,
      institutions: { organizations: {
        // A titular holder whose assignment is still in force.
        '1': { id: 1, name: 'Coop', dissolved: false, offices: [
          { id: 1, titular: [{ person: 1, start: 0, end: null, temporary: false, suspended: false }], acting: [] },
        ] },
        // A titular assignment that ended, with no acting holder.
        '2': { id: 2, name: 'Court', dissolved: false, offices: [
          { id: 2, titular: [{ person: 2, start: 0, end: 3, temporary: false, suspended: false }], acting: [] },
        ] },
        // A dissolved organization is never leaderless.
        '3': { id: 3, name: 'Guild', dissolved: true, offices: [{ id: 3, titular: [], acting: [] }] },
      } },
    }, [])
    expect(tiles.leaderlessInstitutions).toMatchObject({ value: 1, state: 'known' })
  })
})

describe('readTickSeries', () => {
  const events = [
    { id: 1, tick: 2, kind: 'production_blocked', rule_id: 'r', actor: null, inputs: {}, caused_by: [], effects: [] },
    { id: 2, tick: 2, kind: 'production_blocked', rule_id: 'r', actor: null, inputs: {}, caused_by: [], effects: [] },
    { id: 3, tick: 3, kind: 'production_completed', rule_id: 'r', actor: null, inputs: {}, caused_by: [], effects: [] },
  ]

  it('counts recorded events per tick, filling an unrecorded tick with zero only inside the window', () => {
    const series = readTickSeries(events, 'production_blocked')
    expect(series.points).toEqual([
      { tick: 2, value: 2 },
      { tick: 3, value: 0 },
    ])
  })

  it('marks an event kind absent from the window as unknown, not a flat zero', () => {
    const series = readTickSeries(events, 'maintenance_blocked')
    expect(series.known).toBe(false)
    expect(series.points).toHaveLength(0)
  })

  it('never invents a tick outside the recorded window', () => {
    const series = readTickSeries(events, 'production_blocked')
    expect(series.points.every((point) => point.tick >= 2 && point.tick <= 3)).toBe(true)
  })
})

describe('stockAvailabilityBar', () => {
  it('scales each resource against its own total, never against another resource', () => {
    const food = { kind: 'known', scaled: 2994 } as const
    expect(stockAvailabilityBar({ available: food, total: food })).toEqual({ value: 2994, max: 2994 })
    expect(stockAvailabilityBar({ available: { kind: 'known', scaled: 3287 }, total: { kind: 'known', scaled: 3300 } }))
      .toEqual({ value: 3287, max: 3300 })
  })

  it('keeps an unknown stock unknown and a known zero total as an empty bar', () => {
    expect(stockAvailabilityBar({ available: { kind: 'unknown' }, total: { kind: 'unknown' } })).toEqual({ value: null, max: null })
    expect(stockAvailabilityBar({ available: { kind: 'known', scaled: 0 }, total: { kind: 'known', scaled: 0 } }))
      .toEqual({ value: 0, max: 1 })
  })
})
