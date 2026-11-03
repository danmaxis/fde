import { describe, expect, it } from 'vitest'

import {
  readNeedActivityHeatmap,
  readResourceFlows,
} from './correlation'

/**
 * Correlation widgets explain recorded relationships and never infer statistical
 * correlation. The heatmap shows the recorded tuning drain/restore per
 * activity × need with the population actually in that activity; the flow bars
 * sum recorded ledger movements per organization and resource, counting native
 * production once.
 */
const world = {
  tick: 8,
  people: {
    '1': { id: 1, activity: { kind: 'working' }, relations: { membership: 1 } },
    '2': { id: 2, activity: { kind: 'working' }, relations: { membership: 1 } },
    '3': { id: 3, activity: { kind: 'sleeping' }, relations: { membership: null } },
  },
  economy: {
    accounts: {
      '1': { id: 1, owner: { kind: 'organization', id: 1 }, location: 1, balances: {} },
      '2': { id: 2, owner: { kind: 'organization', id: 2 }, location: 2, balances: {} },
    },
    catalogue: { resources: [{ id: 3, name: 'fuel' }, { id: 4, name: 'credits' }] },
    ledger: [
      { id: 1, tick: 6, movement: 'source', operation: 'production', cause: 'native production', resource: 3, quantity: 5000, from: null, to: 1 },
      { id: 2, tick: 6, movement: 'sink', operation: 'production', cause: 'native production input', resource: 4, quantity: 1000, from: 1, to: null },
      { id: 3, tick: 7, movement: 'transfer', operation: 'trade', cause: 'sale', resource: 3, quantity: 2000, from: 1, to: 2 },
      { id: 4, tick: 7, movement: 'sink', operation: 'consumption', cause: 'fuel burn', resource: 3, quantity: 500, from: 2, to: null },
    ],
  },
}

describe('readNeedActivityHeatmap', () => {
  const tuning = {
    schema_version: 1 as const,
    revision: 0,
    parameters: [
      { name: 'needs.activity_decay.working.energy', group: 'needs.activity_decay', type: 'integer' as const,
        unit: 'need points per tick', min: 0, max: 100, value: 4, default: 0 },
      { name: 'needs.activity_decay.working.satiety', group: 'needs.activity_decay', type: 'integer' as const,
        unit: 'need points per tick', min: 0, max: 100, value: 0, default: 0 },
      { name: 'needs.activity_decay.sleeping.energy', group: 'needs.activity_decay', type: 'integer' as const,
        unit: 'need points per tick', min: 0, max: 100, value: 2, default: 0 },
    ],
  }

  it('shows the recorded rate per activity x need cell', () => {
    const heatmap = readNeedActivityHeatmap(world, tuning)
    const working = heatmap.rows.find((row) => row.activity === 'working')
    expect(working?.cells.find((entry) => entry.need === 'energy')).toMatchObject({ rate: 4 })
    expect(working?.cells.find((entry) => entry.need === 'satiety')).toMatchObject({ rate: 0 })
  })

  it('adds the population actually recorded in each activity', () => {
    const heatmap = readNeedActivityHeatmap(world, tuning)
    expect(heatmap.rows.find((row) => row.activity === 'working')?.population).toBe(2)
    expect(heatmap.rows.find((row) => row.activity === 'sleeping')?.population).toBe(1)
  })

  it('marks an activity with no recorded tuning as unknown rather than a zero rate', () => {
    const untuned = {
      tick: 8,
      people: {
        ...world.people,
        '4': { id: 4, activity: { kind: 'traveling' }, relations: { membership: null } },
      },
    }
    const heatmap = readNeedActivityHeatmap(untuned, tuning)
    const traveling = heatmap.rows.find((row) => row.activity === 'traveling')
    expect(traveling?.cells.every((entry) => entry.rate === null)).toBe(true)
    expect(traveling?.population).toBe(1)
  })

  it('lists every advertised activity even when nobody is in it', () => {
    const heatmap = readNeedActivityHeatmap(world, tuning)
    // Only working and sleeping are advertised; nobody needs to be idle.
    expect(heatmap.rows.map((row) => row.activity)).toEqual(['sleeping', 'working'])
    expect(heatmap.rows.find((row) => row.activity === 'sleeping')?.population).toBe(1)
  })

  it('says unknown when the snapshot carries no tuning at all', () => {
    const heatmap = readNeedActivityHeatmap(world, undefined)
    expect(heatmap.known).toBe(false)
  })
})

describe('readResourceFlows', () => {
  it('reports production, consumption and transfers per organization and resource', () => {
    const flows = readResourceFlows(world, { tickMin: 6, tickMax: 7 })
    const org1Fuel = flows.organizations.find((row) => row.organizationId === 1)?.resources.find((entry) => entry.resourceId === 3)
    // Org 1 produced 5000 fuel natively and transferred 2000 to org 2.
    expect(org1Fuel).toMatchObject({ produced: 5000, consumed: 0, transferredOut: 2000, transferredIn: 0 })
  })

  it('counts a native production row exactly once', () => {
    const flows = readResourceFlows(world, { tickMin: 6, tickMax: 7 })
    const production = flows.totals.find((entry) => entry.resourceId === 3)
    // Only ledger row 1 is native production for fuel: 5000, not 10000.
    expect(production?.produced).toBe(5000)
  })

  it('attributes a transfer to both the sender and the receiver', () => {
    const flows = readResourceFlows(world, { tickMin: 6, tickMax: 7 })
    const org2Fuel = flows.organizations.find((row) => row.organizationId === 2)?.resources.find((entry) => entry.resourceId === 3)
    expect(org2Fuel).toMatchObject({ transferredIn: 2000, consumed: 500 })
  })

  it('respects the tick window', () => {
    const flows = readResourceFlows(world, { tickMin: 7, tickMax: 7 })
    const org1Fuel = flows.organizations.find((row) => row.organizationId === 1)?.resources.find((entry) => entry.resourceId === 3)
    expect(org1Fuel).toMatchObject({ produced: 0, transferredOut: 2000 })
  })

  it('reports no recorded ledger row as none recorded in the window, not as zero activity worldwide', () => {
    const flows = readResourceFlows(
      { tick: 1, economy: { accounts: {}, catalogue: {}, ledger: [] } },
      { tickMin: 1, tickMax: 1 },
    )
    expect(flows.known).toBe(true)
    expect(flows.organizations).toHaveLength(0)
    expect(flows.notes.some((note) => note.includes('No ledger movement'))).toBe(true)
  })

  it('says unknown when the economy is absent', () => {
    expect(readResourceFlows({ tick: 1 }, { tickMin: 0, tickMax: 1 }).known).toBe(false)
  })
})
