import { existsSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

import { describe, expect, it } from 'vitest'

import { describeAllegianceAct, readAllegianceActs } from './allegiance'
import { parseReplayDocument } from './replay'
import { STORY_REPLAY_FILES } from './replaySource'

describe('the recorded worlds told around one dynamic', () => {
  it.each(Object.values(STORY_REPLAY_FILES))('%s is read, with words for every act', (file) => {
    const path = fileURLToPath(new URL(`../../public/${file}`, import.meta.url))
    expect(existsSync(path)).toBe(true)
    const parsed = parseReplayDocument(JSON.parse(readFileSync(path, 'utf8')))
    if (!parsed.ok) throw new Error(parsed.errors.join('; '))
    const acts = readAllegianceActs(parsed.document.frames.flatMap((frame) => frame.events ?? []))
    expect(acts.skipped).toBe(0)
    expect(acts.acts.length).toBeGreaterThan(0)
    const name = (id: number | null) => `Organization ${id}`
    for (const row of acts.acts)
      expect(describeAllegianceAct(row, name, String), row.act).not.toMatch(new RegExp(`^${row.act}(:|$)`))
  })
})
