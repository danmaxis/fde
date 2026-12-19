import { describe, expect, it } from 'vitest'

import { parseReplayDocument, type ReplayDocument } from './replay'
import { clone, createFixture, replayMapFixture } from './testFixture'

function expectOk(raw: unknown): ReplayDocument {
  const parsed = parseReplayDocument(raw)
  if (!parsed.ok) {
    throw new Error('expected a valid document, got: ' + parsed.errors.join('; '))
  }
  return parsed.document
}

function expectErrors(raw: unknown): readonly string[] {
  const parsed = parseReplayDocument(raw)
  if (parsed.ok) {
    throw new Error('expected the document to be rejected')
  }
  expect(parsed.errors.length).toBeGreaterThan(0)
  return parsed.errors
}

describe('parseReplayDocument — accepted export shape', () => {
  it('accepts the fixed contract and keeps every frame', () => {
    const document = expectOk(createFixture())
    expect(document.schemaVersion).toBe(1)
    expect(document.quantityScale).toBe(1_000)
    expect(document.source.mode).toBe('scripted_replay')
    expect(document.source.scenario).toBe('world_production_wages_scenario')
    expect(document.frames.map((frame) => frame.id)).toEqual([
      'frame-0000',
      'frame-0001',
      'frame-0002',
      'frame-0003',
    ])
    expect(document.frames.map((frame) => frame.tick)).toEqual([0, 5, 5, 12])
  })

  it('allows duplicate ticks but requires nondecreasing ticks', () => {
    const document = expectOk(createFixture())
    const ticks = document.frames.map((frame) => frame.tick)
    for (let index = 1; index < ticks.length; index += 1) {
      expect(ticks[index]!).toBeGreaterThanOrEqual(ticks[index - 1]!)
    }
    expect(new Set(ticks).size).toBeLessThan(ticks.length)
  })

  it('preserves labels supplied by the export', () => {
    const document = expectOk(createFixture())
    expect(document.labels.accounts['2']).toBe('Guard depot')
    expect(document.labels.resources['2']).toBe('Fuel')
    expect(document.labels.people['40']).toBe('Independent worker')
    expect(document.labels.organizations['2']).toBe('Fuel supplier')
  })

  it('keeps an unknown optional label map honest instead of inventing names', () => {
    const raw = createFixture() as Record<string, unknown>
    const labels = raw.labels as Record<string, unknown>
    delete labels.organizations
    const document = expectOk(raw)
    expect(document.labels.organizations).toEqual({})
    expect(document.labels.organizations['1']).toBeUndefined()
  })

  it('accepts numeric or string map keys as serde writes them', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const labels = raw.labels as Record<string, Record<string, string>>
    labels.accounts = { 2: 'Guard depot' }
    const document = expectOk(raw)
    expect(document.labels.accounts['2']).toBe('Guard depot')
  })

  it('accepts an optional recorded map parsed by the shared tile-world parser', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    raw.map = replayMapFixture()
    const document = expectOk(raw)
    expect(document.map?.width).toBe(2)
    expect(document.map?.quadrant_size).toBe(8)
    expect(document.map?.cells).toEqual(['plain', 'forest', 'river', 'urban'])
  })

  it('keeps an absent map absent instead of inventing geometry', () => {
    const document = expectOk(createFixture())
    expect(document.map).toBeUndefined()
  })

  it('carries what the regime kept beside the world where a frame saved it', () => {
    const raw = clone(createFixture()) as { frames: Record<string, unknown>[] }
    const state = { custody: { 'debt:4': { taken_at: 9 } }, escapers: [7], razed: [] }
    raw.frames[1]!.regime_state = state
    const document = expectOk(raw)
    expect(document.frames[1]!.regimeState).toEqual(state)
    // An older file saved none: unknown, to be read from the events.
    expect(document.frames[0]!.regimeState).toBeUndefined()
    raw.frames[2]!.regime_state = null
    expect(expectOk(raw).frames[2]!.regimeState).toBeUndefined()
  })

  it('carries the runtime events a frame saved', () => {
    const raw = clone(createFixture()) as { frames: Record<string, unknown>[] }
    const events = [{ id: 4, tick: 8, kind: 'regime_recovery', inputs: { prosecuted: [] } }]
    raw.frames[1]!.events = events
    const document = expectOk(raw)
    expect(document.frames[1]!.events).toEqual(events)
    // A frame that saved none: unknown, not an empty window.
    expect(document.frames[0]!.events).toBeUndefined()
    raw.frames[2]!.events = null
    expect(expectOk(raw).frames[2]!.events).toBeUndefined()
  })

  it('accepts an explicit null map as no recorded map', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    raw.map = null
    const document = expectOk(raw)
    expect(document.map).toBeUndefined()
  })
})

describe('parseReplayDocument — rejected documents', () => {
  it('rejects a non-object payload without throwing', () => {
    for (const value of [null, undefined, 42, 'replay', [], true]) {
      expectErrors(value)
    }
  })

  it('rejects a document without frames', () => {
    const raw = createFixture() as Record<string, unknown>
    delete raw.frames
    expect(expectErrors(raw).join(' ')).toMatch(/frames/)
  })

  it('rejects an empty frame list', () => {
    const raw = createFixture() as Record<string, unknown>
    raw.frames = []
    expect(expectErrors(raw).join(' ')).toMatch(/frames/)
  })

  it('rejects a missing or unusable quantity scale', () => {
    for (const scale of [undefined, null, 0, -1_000, 1.5, '1000', 2 ** 60]) {
      const raw = createFixture() as Record<string, unknown>
      raw.quantity_scale = scale
      expect(expectErrors(raw).join(' ')).toMatch(/quantity_scale/)
    }
  })

  it('rejects a frame with a decreasing tick', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    frames[2]!.tick = 4
    expect(expectErrors(raw).join(' ')).toMatch(/tick/)
  })

  it('rejects conflicting duplicate frame ids', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    frames[1]!.id = frames[0]!.id
    expect(expectErrors(raw).join(' ')).toMatch(/duplicate/i)
  })

  it('rejects missing frame ids and non-string ids', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    delete frames[0]!.id
    expect(expectErrors(raw).join(' ')).toMatch(/id/)
    const raw2 = clone(createFixture()) as Record<string, unknown>
    const frames2 = raw2.frames as Array<Record<string, unknown>>
    frames2[0]!.id = 5
    expect(expectErrors(raw2).join(' ')).toMatch(/id/)
  })

  it('rejects unsafe or fractional ticks and quantities', () => {
    const unsafeRaw = clone(createFixture()) as Record<string, unknown>
    const unsafeFrames = unsafeRaw.frames as Array<Record<string, unknown>>
    unsafeFrames[3]!.tick = 2 ** 60
    expect(expectErrors(unsafeRaw).join(' ')).toMatch(/tick/)

    const fractionalRaw = clone(createFixture()) as Record<string, unknown>
    const fractionalFrames = fractionalRaw.frames as Array<Record<string, unknown>>
    fractionalFrames[3]!.tick = 12.5
    expect(expectErrors(fractionalRaw).join(' ')).toMatch(/tick/)
  })

  it('rejects a saved regime state that is not an object', () => {
    const raw = clone(createFixture()) as { frames: Record<string, unknown>[] }
    raw.frames[1]!.regime_state = [1, 2]
    expect(expectErrors(raw).join(' ')).toContain('regime_state')
    raw.frames[1]!.regime_state = 'held'
    expect(expectErrors(raw).join(' ')).toContain('regime_state')
  })

  it('rejects saved events that are not a list', () => {
    const raw = clone(createFixture()) as { frames: Record<string, unknown>[] }
    raw.frames[1]!.events = { id: 4 }
    expect(expectErrors(raw).join(' ')).toContain('events')
  })

  it('rejects a frame without a world snapshot', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    delete frames[0]!.world
    expect(expectErrors(raw).join(' ')).toMatch(/world/)
  })

  it('rejects a malformed map with an error naming the map field', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    raw.map = { ...replayMapFixture(), cells: [] }
    expect(expectErrors(raw).join(' ')).toMatch(/map/)
  })

  it('rejects a map that is not an object without throwing', () => {
    for (const map of ['generated.v1', 42, [replayMapFixture()]]) {
      const raw = clone(createFixture()) as Record<string, unknown>
      raw.map = map
      expect(expectErrors(raw).join(' ')).toMatch(/map/)
    }
  })

  it('rejects malformed evidence instead of silently dropping it', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    const evidence = frames[1]!.evidence as Record<string, unknown>
    evidence.receipts = [{ store: 'invented-store', id: 'x' }]
    expect(expectErrors(raw).join(' ')).toMatch(/receipt/)

    const raw2 = clone(createFixture()) as Record<string, unknown>
    const frames2 = raw2.frames as Array<Record<string, unknown>>
    const evidence2 = frames2[1]!.evidence as Record<string, unknown>
    evidence2.ledger_ids = ['101']
    expect(expectErrors(raw2).join(' ')).toMatch(/ledger/)

    const raw3 = clone(createFixture()) as Record<string, unknown>
    const frames3 = raw3.frames as Array<Record<string, unknown>>
    delete (frames3[0] as Record<string, unknown>).evidence
    expect(expectErrors(raw3).join(' ')).toMatch(/evidence/)
  })

  it('rejects an unsupported schema version and a non-scripted mode', () => {
    const versioned = createFixture() as Record<string, unknown>
    versioned.schema_version = 2
    expect(expectErrors(versioned).join(' ')).toMatch(/schema_version/)

    const live = createFixture() as Record<string, unknown>
    ;(live.source as Record<string, unknown>).mode = 'live_simulation'
    expect(expectErrors(live).join(' ')).toMatch(/mode/)
  })

  it('rejects a malformed assessment without inventing a potential', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    const assessment = frames[0]!.assessment as Record<string, unknown>
    assessment.potential = -2
    expect(expectErrors(raw).join(' ')).toMatch(/potential/)

    const raw2 = clone(createFixture()) as Record<string, unknown>
    const frames2 = raw2.frames as Array<Record<string, unknown>>
    ;(frames2[0]!.assessment as Record<string, unknown>).binding = 'personnel'
    expect(expectErrors(raw2).join(' ')).toMatch(/binding/)
  })

  it('never mutates the input document', () => {
    const raw = createFixture()
    const before = JSON.stringify(raw)
    parseReplayDocument(raw)
    expect(JSON.stringify(raw)).toBe(before)
  })
})
