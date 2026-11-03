import { describe, expect, it } from 'vitest'

import {
  DEFAULT_PERSON_SORT,
  PEOPLE_COLUMNS,
  nextPersonSort,
  readPeopleTable,
  statusDiffersFromDefault,
} from './peopleTable'

/**
 * The People tab is a sortable table built from the recorded activity view.
 * Sorting is presentation-only and stable: it never filters the population, and
 * a person with an unknown value sorts last instead of pretending to be zero.
 */
const world = {
  tick: 5,
  // A realistic World: without these collections the activity projection must
  // report "unknown activity state" rather than "idle", so they are present.
  pending: {},
  movement: { positions: {}, active_journeys: {} },
  people: {
    '1': { id: 1, name: 'Ana', needs: { satiety: 40, energy: 90, safety: 10, sociability: 5, comfort: 5, wellbeing: 5 },
      activity: { kind: 'working', remaining: 2 }, legal_status: 'free', life: 'alive',
      relations: { membership: null, employment: { organization: 1 } }, mappings: {} },
    '2': { id: 2, name: 'Beto', needs: { satiety: 80, energy: 20, safety: 90, sociability: 90, comfort: 90, wellbeing: 90 },
      activity: null, legal_status: 'free', life: 'alive',
      relations: { membership: 1, employment: null }, mappings: {} },
    '3': { id: 3, name: 'Caio', needs: { satiety: 55 },
      activity: { kind: 'sleeping' }, legal_status: { detained: { since: 4 } }, life: 'alive',
      relations: { membership: 1, employment: null }, mappings: {} },
  },
}

describe('people table columns', () => {
  it('offers an identity column, six needs and a status column', () => {
    expect(PEOPLE_COLUMNS.map((column) => column.key)).toEqual([
      'person', 'satiety', 'energy', 'safety', 'sociability', 'comfort', 'wellbeing', 'status',
    ])
    expect(PEOPLE_COLUMNS.every((column) => column.label.length > 0)).toBe(true)
  })

  it('marks every need column as numeric so it can be sorted and bar-drawn', () => {
    const needs = PEOPLE_COLUMNS.filter((column) => column.numeric)
    expect(needs.map((column) => column.key)).toEqual([
      'satiety', 'energy', 'safety', 'sociability', 'comfort', 'wellbeing',
    ])
  })
})

describe('readPeopleTable', () => {
  it('returns one row per recorded person with all six needs', () => {
    const table = readPeopleTable(world)
    expect(table.rows).toHaveLength(3)
    expect(table.rows[0]?.needs).toHaveLength(6)
    expect(table.total).toBe(3)
  })

  it('keeps an unrecorded need as unknown rather than zero', () => {
    const table = readPeopleTable(world)
    const caio = table.rows.find((row) => row.id === 3)
    expect(caio?.needs.find((need) => need.key === 'energy')?.value).toBeNull()
    expect(caio?.needs.find((need) => need.key === 'energy')?.state).toBe('unknown')
    const satiety = caio?.needs.find((need) => need.key === 'satiety')
    expect(satiety?.value).toBe(55)
  })

  it('records the default status text so a default can be hidden', () => {
    const table = readPeopleTable(world)
    const beto = table.rows.find((row) => row.id === 2)
    // Beto idles with no activity and a free legal status: the quiet default.
    expect(beto?.status.default).toBe(true)
    expect(beto?.status.nonDefault).toHaveLength(0)
    const caio = table.rows.find((row) => row.id === 3)
    expect(caio?.status.default).toBe(false)
    expect(caio?.status.nonDefault).toContain('Detained')
  })

  it('carries the recorded activity label for the row', () => {
    const table = readPeopleTable(world)
    // Person 1 records a pending activity with two ticks remaining.
    expect(table.rows.find((row) => row.id === 1)?.activity).toContain('Working')
    expect(table.rows.find((row) => row.id === 1)?.activity).toContain('2 tick(s) remaining')
    expect(table.rows.find((row) => row.id === 2)?.activity).toContain('Idle')
  })

  it('reports an unreadable world as unknown instead of an empty table', () => {
    const table = readPeopleTable(null)
    expect(table.rows).toHaveLength(0)
    expect(table.known).toBe(false)
    expect(table.notes.length).toBeGreaterThan(0)
  })
})

describe('sorting', () => {
  it('defaults to person id ascending', () => {
    expect(DEFAULT_PERSON_SORT).toEqual({ key: 'person', direction: 'asc' })
    const table = readPeopleTable(world)
    expect(table.rows.map((row) => row.id)).toEqual([1, 2, 3])
  })

  it('sorts a need column ascending and descending, unknown last either way', () => {
    const ascending = readPeopleTable(world, { key: 'energy', direction: 'asc' })
    expect(ascending.rows.map((row) => row.id)).toEqual([2, 1, 3])
    const descending = readPeopleTable(world, { key: 'energy', direction: 'desc' })
    expect(descending.rows.map((row) => row.id)).toEqual([1, 2, 3])
  })

  it('breaks ties by person id so the order is stable', () => {
    const tie = readPeopleTable(world, { key: 'sociability', direction: 'asc' })
    // 1 has 5, 2 has 90, 3 is unknown (last).
    expect(tie.rows.map((row) => row.id)).toEqual([1, 2, 3])
  })

  it('cycles a column through ascending, descending and back to default', () => {
    expect(nextPersonSort(DEFAULT_PERSON_SORT, 'energy')).toEqual({ key: 'energy', direction: 'desc' })
    expect(nextPersonSort({ key: 'energy', direction: 'desc' }, 'energy')).toBeNull()
    expect(nextPersonSort({ key: 'energy', direction: 'asc' }, 'energy')).toEqual({ key: 'energy', direction: 'desc' })
  })

  it('never sorts by a column that is not offered', () => {
    const table = readPeopleTable(world, { key: 'nonsense' as never, direction: 'asc' })
    expect(table.rows.map((row) => row.id)).toEqual([1, 2, 3])
  })
})

describe('statusDiffersFromDefault', () => {
  it('treats free, alive, idle as the quiet default', () => {
    expect(statusDiffersFromDefault({ legal: 'free', life: 'alive', busy: false, suspended: false })).toBe(false)
  })

  it('treats custody, death, suspension and a current activity as notable', () => {
    expect(statusDiffersFromDefault({ legal: 'detained', life: 'alive', busy: false, suspended: false })).toBe(true)
    expect(statusDiffersFromDefault({ legal: 'free', life: 'dead', busy: false, suspended: false })).toBe(true)
    expect(statusDiffersFromDefault({ legal: 'free', life: 'alive', busy: false, suspended: true })).toBe(true)
    expect(statusDiffersFromDefault({ legal: 'free', life: 'alive', busy: true, suspended: false })).toBe(true)
  })
})
