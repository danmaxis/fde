import { describe, expect, it } from 'vitest'

import { readPersonInspector } from './personInspector'

/**
 * The person inspector separates **fact** (recorded state), **perception**
 * (recorded belief/mapping) and **intention** (recorded committed intent or
 * activity). It never upgrades one to another and never invents a need value.
 */
const world = {
  tick: 9,
  people: {
    '4': {
      id: 4,
      name: 'Ana Silva',
      life: 'alive',
      health: 'healthy',
      legal_status: 'free',
      activity: { kind: 'working', action: 12, started: 8, remaining: 2, location: 3 },
      suspended_activity: null,
      needs: { satiety: 47, energy: 0, safety: 63, sociability: 37, comfort: 38, wellbeing: 36 },
      mappings: { satiety: 'synthetic', energy: 'synthetic' },
      relations: { employment: { organization: 1, tenure: 3 }, membership: null, residence: 2, protection: null, supplied_by: [1] },
      beliefs: { 'org:1:trust': 71 },
      committed_intents: [{ kind: 'go_to', target: 2, expires: 12 }],
      traits: { altruism: 3 },
      aggregate_need_observed_at: { satiety: 7, energy: 4 },
    },
  },
}

describe('readPersonInspector', () => {
  it('reports no selection rather than an empty person', () => {
    const view = readPersonInspector(world, null, [])
    expect(view.kind).toBe('none')
    expect(view.personId).toBeNull()
  })

  it('reports an unrecorded person instead of fabricating one', () => {
    const view = readPersonInspector(world, 99, [])
    expect(view.kind).toBe('missing')
    expect(view.personId).toBe(99)
  })

  it('keeps fact, perception and intention in separate labelled groups', () => {
    const view = readPersonInspector(world, 4, [])
    expect(view.kind).toBe('person')
    if (view.kind !== 'person') return
    expect(view.groups.map((group) => group.key)).toEqual(['fact', 'perception', 'intention'])
    for (const group of view.groups) {
      expect(group.label.length).toBeGreaterThan(0)
      expect(group.hint.length).toBeGreaterThan(0)
      expect(group.rows.every((row) => row.label.length > 0)).toBe(true)
    }
  })

  it('plots every recorded need against 100 and keeps a known zero distinct', () => {
    const view = readPersonInspector(world, 4, [])
    if (view.kind !== 'person') throw new Error('expected a person')
    expect(view.needs.map((need) => need.key)).toEqual([
      'satiety', 'energy', 'safety', 'sociability', 'comfort', 'wellbeing',
    ])
    // A recorded zero stays a known zero, never an unknown.
    const energy = view.needs.find((need) => need.key === 'energy')
    expect(energy).toMatchObject({ value: 0, max: 100, state: 'zero' })
    // Satiety was observed at tick 7 and the World is at tick 9, so the
    // recorded number is shown but marked stale rather than current.
    const satiety = view.needs.find((need) => need.key === 'satiety')
    expect(satiety).toMatchObject({ value: 47, max: 100, state: 'stale', stale: true })
  })

  it('keeps a fresh recorded need as a plain known value', () => {
    const fresh = { tick: 9, people: { '4': { id: 4, needs: { satiety: 47 },
      aggregate_need_observed_at: { satiety: 9 } } } }
    const view = readPersonInspector(fresh, 4, [])
    if (view.kind !== 'person') throw new Error('expected a person')
    expect(view.needs.find((need) => need.key === 'satiety'))
      .toMatchObject({ value: 47, state: 'known', stale: false })
  })

  it('marks a need absent from the snapshot as unknown, not zero', () => {
    const partial = { tick: 9, people: { '4': { id: 4, needs: { satiety: 47 } } } }
    const view = readPersonInspector(partial, 4, [])
    if (view.kind !== 'person') throw new Error('expected a person')
    const energy = view.needs.find((need) => need.key === 'energy')
    expect(energy).toMatchObject({ value: null, state: 'unknown' })
    expect(view.needs).toHaveLength(6)
  })

  it('flags a need observed at an older tick as stale', () => {
    const view = readPersonInspector(world, 4, [])
    if (view.kind !== 'person') throw new Error('expected a person')
    const satiety = view.needs.find((need) => need.key === 'satiety')
    const energy = view.needs.find((need) => need.key === 'energy')
    // World tick 9; satiety was observed at tick 7, energy at tick 4.
    expect(satiety?.observedAt).toBe(7)
    expect(satiety?.stale).toBe(true)
    expect(energy?.stale).toBe(true)
  })

  it('exposes recorded activity as fact and committed intents as intention', () => {
    const view = readPersonInspector(world, 4, [])
    if (view.kind !== 'person') throw new Error('expected a person')
    const fact = view.groups.find((group) => group.key === 'fact')
    const intention = view.groups.find((group) => group.key === 'intention')
    expect(fact?.rows.some((row) => row.label === 'Activity' && row.value.includes('working'))).toBe(true)
    expect(intention?.rows.some((row) => row.label === 'Committed intent 1')).toBe(true)
  })

  it('exposes recorded beliefs as perception, separate from traits', () => {
    const view = readPersonInspector(world, 4, [])
    if (view.kind !== 'person') throw new Error('expected a person')
    const perception = view.groups.find((group) => group.key === 'perception')
    expect(perception?.rows.some((row) => row.label.startsWith('Belief'))).toBe(true)
  })

  it('reports membership and position from the recorded relations', () => {
    const view = readPersonInspector(world, 4, [])
    if (view.kind !== 'person') throw new Error('expected a person')
    expect(view.membership).toBeNull()
    expect(view.location).toBe(3)
    expect(view.organizationName).toBeNull()
  })

  it('shows the recorded regional position and says unknown when the snapshot has none', () => {
    const rowOf = (view: ReturnType<typeof readPersonInspector>) => {
      if (view.kind !== 'person') throw new Error('expected a person')
      const fact = view.groups.find((group) => group.key === 'fact')
      return fact?.rows.find((row) => row.label === 'Regional position')
    }
    const withRegion = { ...world, movement: { positions: { '4': { known_at: 2 } } } }
    expect(rowOf(readPersonInspector(withRegion, 4, []))).toMatchObject({ value: 'region 2', state: 'known' })
    for (const positions of [{}, { '4': 'unknown' }, { '4': { in_transit: { journey_id: 1 } } }, { '4': { known_at: 0 } }]) {
      expect(rowOf(readPersonInspector({ ...world, movement: { positions } }, 4, [])))
        .toMatchObject({ value: 'not recorded', state: 'unknown' })
    }
    expect(rowOf(readPersonInspector(world, 4, []))).toMatchObject({ value: 'not recorded', state: 'unknown' })
  })

  it('marks fields the snapshot does not record as unknown', () => {
    const sparse = { tick: 3, people: { '1': { id: 1 } } }
    const view = readPersonInspector(sparse, 1, [])
    if (view.kind !== 'person') throw new Error('expected a person')
    const fact = view.groups.find((group) => group.key === 'fact')
    expect(fact?.rows.some((row) => row.state === 'unknown')).toBe(true)
  })
  it('reads a structured legal status as the recorded fact, never as not recorded', () => {
    const legalRow = (status: unknown) => {
      const person = { ...world.people['4'], legal_status: status }
      const view = readPersonInspector({ ...world, people: { '4': person } }, 4, [])
      if (view.kind !== 'person') throw new Error('expected a recorded person')
      return view.groups.find((group) => group.key === 'fact')?.rows.find((row) => row.label === 'Legal status')
    }
    expect(legalRow({ detained: { since: 6 } })).toEqual({ label: 'Legal status', value: 'In custody since tick 6', state: 'known' })
    expect(legalRow({ detained: {} })).toEqual({ label: 'Legal status', value: 'In custody (since tick unknown)', state: 'known' })
    expect(legalRow('free')).toEqual({ label: 'Legal status', value: 'Free', state: 'known' })
    expect(legalRow(undefined)).toEqual({ label: 'Legal status', value: 'not recorded', state: 'unknown' })
  })
})
