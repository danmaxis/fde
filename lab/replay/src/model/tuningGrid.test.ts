import { describe, expect, it } from 'vitest'

import type { TuningMetadata, TuningParameter } from './live'
import {
  NEED_KEYS,
  readActivityNeedGrid,
  readTuningDiff,
  readTuningPresets,
  tuningGridChanged,
} from './tuningGrid'

/**
 * The tuning grid is an activity × need matrix built from the metadata the
 * runtime advertises. Every cell keeps its advertised range, a changed cell is
 * visibly different from its default, a pending revision is shown as a diff
 * before queueing, and a preset is only offered when the data really carries one.
 */
function parameter(name: string, value: number, overrides: Partial<TuningParameter> = {}): TuningParameter {
  return { name, group: 'needs.activity_decay', type: 'integer', unit: 'need points per tick',
    min: 0, max: 100, value, default: 0, ...overrides }
}

const metadata: TuningMetadata = {
  schema_version: 1,
  revision: 3,
  parameters: [
    ...NEED_KEYS.map((need) => parameter(`needs.activity_decay.working.${need}`, need === 'energy' ? 4 : 0)),
    ...NEED_KEYS.map((need) => parameter(`needs.activity_decay.sleeping.${need}`, need === 'energy' ? 9 : 0)),
    ...NEED_KEYS.map((need) => parameter(`needs.base_decay.${need}`, 1, { group: 'needs.base_decay', default: 1 })),
  ],
}

describe('readActivityNeedGrid', () => {
  it('lays out one row per recorded activity and one column per need', () => {
    const grid = readActivityNeedGrid(metadata)
    expect(grid.activities.map((activity) => activity.activity)).toEqual(['sleeping', 'working'])
    expect(grid.needs).toEqual([...NEED_KEYS])
    expect(grid.rows[0]?.cells).toHaveLength(NEED_KEYS.length)
  })

  it('keeps each cell bound to its advertised range and never a guessed one', () => {
    const grid = readActivityNeedGrid(metadata)
    const cell = grid.rows.find((row) => row.activity === 'working')?.cells.find((entry) => entry.need === 'energy')
    expect(cell).toMatchObject({ name: 'needs.activity_decay.working.energy', min: 0, max: 100, value: 4, default: 0 })
  })

  it('flags a value that differs from its recorded default', () => {
    const grid = readActivityNeedGrid(metadata)
    const changed = grid.rows.find((row) => row.activity === 'working')?.cells.find((entry) => entry.need === 'energy')
    const unchanged = grid.rows.find((row) => row.activity === 'working')?.cells.find((entry) => entry.need === 'satiety')
    expect(changed?.changed).toBe(true)
    expect(unchanged?.changed).toBe(false)
  })

  it('keeps base decay separate from the activity matrix', () => {
    const grid = readActivityNeedGrid(metadata)
    expect(grid.baseDecay.map((entry) => entry.need)).toEqual([...NEED_KEYS])
  })

  it('reports an absent metadata block as unknown rather than an empty grid', () => {
    expect(readActivityNeedGrid(undefined).known).toBe(false)
    expect(readActivityNeedGrid(undefined).rows).toHaveLength(0)
  })

  it('ignores a parameter name that does not fit the activity x need shape', () => {
    const odd: TuningMetadata = { schema_version: 1, revision: 0, parameters: [
      parameter('needs.activity_decay.working.energy', 2),
      parameter('something.else', 5, { group: 'other' }),
    ] }
    const grid = readActivityNeedGrid(odd)
    expect(grid.rows).toHaveLength(1)
    expect(grid.unmappedParameters.map((entry) => entry.name)).toEqual(['something.else'])
  })
})

describe('readTuningDiff', () => {
  it('shows only the cells whose draft differs from the applied value', () => {
    const diff = readTuningDiff(metadata, {
      'needs.activity_decay.working.energy': '7',
      'needs.activity_decay.working.satiety': '0',
    })
    expect(diff.ok).toBe(true)
    if (!diff.ok) return
    expect(diff.entries).toEqual([
      { name: 'needs.activity_decay.working.energy', from: 4, to: 7 },
    ])
  })

  it('refuses the whole diff when one draft is outside its range', () => {
    const diff = readTuningDiff(metadata, { 'needs.activity_decay.working.energy': '101' })
    expect(diff.ok).toBe(false)
  })

  it('reports an empty diff as no pending revision', () => {
    const diff = readTuningDiff(metadata, {})
    expect(diff.ok).toBe(true)
    if (!diff.ok) return
    expect(diff.entries).toHaveLength(0)
  })

  it('names the next revision the runtime will apply', () => {
    const diff = readTuningDiff(metadata, { 'needs.activity_decay.working.energy': '2' })
    if (!diff.ok) throw new Error('expected a valid diff')
    expect(diff.revision).toBe(4)
    expect(diff.changed).toBe(true)
  })
})

describe('tuningGridChanged', () => {
  it('counts the cells that differ from their default', () => {
    const grid = readActivityNeedGrid(metadata)
    // working.energy (4 vs 0) and sleeping.energy (9 vs 0) differ; base decay equals its default.
    expect(tuningGridChanged(grid)).toBe(2)
  })
})

describe('readTuningPresets', () => {
  it('offers no preset when the metadata carries none', () => {
    expect(readTuningPresets(metadata)).toEqual([])
  })

  it('reads presets only from a recorded preset collection', () => {
    const withPresets = {
      ...metadata,
      presets: [{ id: 'harsh', label: 'Harsh winter', values: { 'needs.base_decay.satiety': 3 } }],
    } as unknown as TuningMetadata
    const presets = readTuningPresets(withPresets)
    expect(presets).toHaveLength(1)
    expect(presets[0]).toMatchObject({ id: 'harsh', label: 'Harsh winter' })
  })

  it('drops a preset that names a parameter the metadata does not advertise', () => {
    const invalid = {
      ...metadata,
      presets: [{ id: 'x', label: 'Invented', values: { 'not.a.parameter': 1 } }],
    } as unknown as TuningMetadata
    expect(readTuningPresets(invalid)).toEqual([])
  })

  it('drops a preset whose value leaves the advertised range', () => {
    const invalid = {
      ...metadata,
      presets: [{ id: 'x', label: 'Out of range', values: { 'needs.base_decay.satiety': 999 } }],
    } as unknown as TuningMetadata
    expect(readTuningPresets(invalid)).toEqual([])
  })
})
