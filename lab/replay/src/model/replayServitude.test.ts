import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

import { describe, expect, it } from 'vitest'

import { describeAllegianceAct, readAllegianceActs, readBeliefs } from './allegiance'
import { parseReplayDocument } from './replay'

describe('the recorded servitude run', () => {
  it('is a document the viewer reads, with the regime kept at each frame', () => {
    const path = fileURLToPath(new URL('../../public/replay-servitude.json', import.meta.url))
    const parsed = parseReplayDocument(JSON.parse(readFileSync(path, 'utf8')))
    if (!parsed.ok) throw new Error(parsed.errors.join('; '))
    const frames = parsed.document.frames
    expect(frames.map((frame) => frame.tick)).toEqual([0, 120, 240])
    const last = frames[2]
    expect(last?.regimeState).toBeDefined()
    const kinds = (last?.events ?? []).map((event) => (event as { kind?: unknown }).kind)
    expect(kinds).toContain('regime_recovery')
  })

  it('tells of people of several organizations, and who knows what at its last frame', () => {
    const path = fileURLToPath(new URL('../../public/replay-servitude.json', import.meta.url))
    const parsed = parseReplayDocument(JSON.parse(readFileSync(path, 'utf8')))
    if (!parsed.ok) throw new Error(parsed.errors.join('; '))
    const frames = parsed.document.frames
    const acts = readAllegianceActs(frames.flatMap((frame) => frame.events ?? []))
    expect(acts.recorded).toBe(true)
    expect(acts.skipped).toBe(0)
    // Every act saved is one the viewer has words for.
    const name = (id: number | null) => `Organization ${id}`
    for (const row of acts.acts)
      expect(describeAllegianceAct(row, name, String), row.act).not.toMatch(new RegExp(`^${row.act}(:|$)`))
    // Somebody is of a further organization at the end, and the world tells who knows.
    const last = frames[frames.length - 1]!
    const people = Object.keys((last.world as { people: Record<string, unknown> }).people).map(Number)
    const beliefs = people.map((id) => readBeliefs(last.world, id))
    expect(beliefs.every((view) => view.recorded && view.observer !== null && view.skipped === 0)).toBe(true)
    expect(beliefs.some((view) => view.rows.some((row) => row.known.length + row.hidden.length > 0))).toBe(true)
  })
})
