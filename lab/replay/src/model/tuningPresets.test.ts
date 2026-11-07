import { describe, expect, it } from 'vitest'

import type { TuningMetadata, TuningParameter } from './live'
import { presetDrafts, presetMatchesDrafts, presetOriginLabel, readTuningPresets } from './tuningPresets'
import { readTuningDiff } from './tuningGrid'

/**
 * Presets are runtime metadata, not browser guesses. A preset is offered only
 * when the snapshot really carries one, every value names an advertised
 * parameter and stays inside its advertised inclusive range. Choosing one
 * produces a pending diff; it never applies anything by itself.
 */
function parameter(name: string, value: number, overrides: Partial<TuningParameter> = {}): TuningParameter {
  return { name, group: 'needs.base_decay', type: 'integer', unit: 'need points per tick',
    min: 0, max: 100, value, default: value, ...overrides }
}

const metadata: TuningMetadata = {
  schema_version: 1,
  revision: 3,
  parameters: [
    parameter('needs.base_decay.satiety', 1),
    parameter('needs.base_decay.energy', 1),
    parameter('needs.activity_decay.working.energy', 0, { group: 'needs.activity_decay' }),
  ],
}

const defaults = {
  id: 'defaults', version: 1, title: 'Defaults', origin: 'built-in',
  description: 'Every tunable value back to the runtime default.',
  changes: {
    'needs.base_decay.satiety': 1,
    'needs.base_decay.energy': 1,
    'needs.activity_decay.working.energy': 0,
  },
}

const demanding = {
  id: 'demanding-work', version: 1, title: 'Demanding work', origin: 'laboratory-draft',
  description: 'Working burns energy faster than the passive baseline.',
  changes: { 'needs.activity_decay.working.energy': 4 },
}

const withPresets = (presets: unknown): TuningMetadata =>
  ({ ...metadata, presets } as unknown as TuningMetadata)

describe('readTuningPresets', () => {
  it('reads the recorded title, origin, version, description and changes', () => {
    const presets = readTuningPresets(withPresets([defaults, demanding]))
    expect(presets).toHaveLength(2)
    expect(presets[0]).toMatchObject({
      id: 'defaults', version: 1, title: 'Defaults', origin: 'built-in',
      description: 'Every tunable value back to the runtime default.',
      changes: defaults.changes,
    })
    expect(presets[1]).toMatchObject({ id: 'demanding-work', origin: 'laboratory-draft' })
  })

  it('offers nothing when the snapshot or the preset collection is absent', () => {
    expect(readTuningPresets(undefined)).toEqual([])
    expect(readTuningPresets(metadata)).toEqual([])
    expect(readTuningPresets(withPresets('nope'))).toEqual([])
  })

  it('drops a preset that names a parameter the metadata does not advertise', () => {
    expect(readTuningPresets(withPresets([
      { ...demanding, changes: { 'not.a.parameter': 1 } },
    ]))).toEqual([])
  })

  it('drops a preset whose value leaves the advertised range', () => {
    expect(readTuningPresets(withPresets([
      { ...demanding, changes: { 'needs.base_decay.satiety': 101 } },
    ]))).toEqual([])
  })

  it('drops malformed entries rather than repairing them', () => {
    expect(readTuningPresets(withPresets([
      { ...demanding, origin: 'invented' },
      { ...demanding, version: 0 },
      { ...demanding, title: '   ' },
      { ...demanding, changes: [1, 2] },
      null,
      'demanding',
    ]))).toEqual([])
  })

  it('labels each origin, and says so when an older fixture records none', () => {
    expect(presetOriginLabel('built-in')).toBe('Built-in')
    expect(presetOriginLabel('laboratory-draft')).toBe('Laboratory draft')
    expect(presetOriginLabel(null)).toBe('Origin not recorded')
  })
})

describe('presetDrafts', () => {
  it('lays the preset changes over the applied values', () => {
    const presets = readTuningPresets(withPresets([demanding]))
    const preset = presets[0]
    if (preset === undefined) throw new Error('expected the draft')
    expect(presetDrafts(metadata, preset)).toEqual({
      'needs.base_decay.satiety': '1',
      'needs.base_decay.energy': '1',
      'needs.activity_decay.working.energy': '4',
    })
  })

  it('builds a pending revision with only the values that differ from the current ones', () => {
    const presets = readTuningPresets(withPresets([defaults, demanding]))
    const draft = presets.find((preset) => preset.id === 'demanding-work')
    if (draft === undefined) throw new Error('expected the draft')
    expect(readTuningDiff(metadata, presetDrafts(metadata, draft))).toEqual({
      ok: true,
      entries: [{ name: 'needs.activity_decay.working.energy', from: 0, to: 4 }],
      revision: 4,
      changed: true,
    })
  })

  it('is a no-op for the built-in defaults when they already equal the applied values', () => {
    const preset = readTuningPresets(withPresets([defaults]))[0]
    if (preset === undefined) throw new Error('expected defaults')
    const diff = readTuningDiff(metadata, presetDrafts(metadata, preset))
    expect(diff.ok).toBe(true)
    if (!diff.ok) return
    expect(diff.entries).toEqual([])
    expect(diff.changed).toBe(false)
  })

  it('marks only the preset whose target exactly equals the drafts', () => {
    const presets = readTuningPresets(withPresets([defaults, demanding]))
    const defaultsPreset = presets.find((preset) => preset.id === 'defaults')
    const draft = presets.find((preset) => preset.id === 'demanding-work')
    if (defaultsPreset === undefined || draft === undefined) throw new Error('expected both presets')
    const defaultsDrafts = presetDrafts(metadata, defaultsPreset)
    const draftDrafts = presetDrafts(metadata, draft)
    expect(presetMatchesDrafts(metadata, defaultsPreset, defaultsDrafts)).toBe(true)
    expect(presetMatchesDrafts(metadata, draft, defaultsDrafts)).toBe(false)
    expect(presetMatchesDrafts(metadata, draft, draftDrafts)).toBe(true)
    expect(presetMatchesDrafts(metadata, defaultsPreset, draftDrafts)).toBe(false)
  })
})
