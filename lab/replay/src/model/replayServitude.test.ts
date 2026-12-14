import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

import { describe, expect, it } from 'vitest'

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
})
