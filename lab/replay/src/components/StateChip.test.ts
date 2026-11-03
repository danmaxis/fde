import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import StateChip from './StateChip.vue'
import { stateChipFor, type ChipState } from '../model/stateChip'

/**
 * `StateChip` must make five states visibly different **and** readable as text,
 * because AGENTS.md forbids collapsing "unknown" into zero. These tests assert
 * the label, the machine-readable `data-state`, and that colour is never the
 * only signal (every chip carries a glyph and words).
 */
async function chip(state: ChipState, value?: string): Promise<string> {
  const app = createSSRApp({ render: () => h(StateChip, { state, text: value }) })
  return renderToString(app)
}

describe('StateChip states', () => {
  it('renders a known zero as a real value, not as a missing state', async () => {
    const html = await chip('zero', '0.000')
    expect(html).toContain('data-state="zero"')
    expect(html).toContain('0.000')
    expect(html).toContain('known zero')
  })

  it('keeps unknown, unsupported, unavailable and stale distinct', async () => {
    const states: ChipState[] = ['unknown', 'unsupported', 'unavailable', 'stale']
    const html = await Promise.all(states.map((state) => chip(state)))
    states.forEach((state, index) => {
      expect(html[index]).toContain(`data-state="${state}"`)
    })
    expect(html[0]).toContain('Unknown')
    expect(html[1]).toContain('Unsupported')
    expect(html[2]).toContain('Temporarily unavailable')
    expect(html[3]).toContain('Stale')
    // Each state's words are different, so the labels alone distinguish them.
    expect(new Set(html).size).toBe(states.length)
  })

  it('never renders a missing state as a bare zero', async () => {
    for (const state of ['unknown', 'unsupported', 'unavailable', 'stale'] as ChipState[]) {
      const html = await chip(state)
      expect(html).toContain('aria-label=')
      expect(html).toContain('<span')
      expect(html).not.toMatch(/>\s*0\s*</)
    }
  })

  it('gives every state a distinct non-colour glyph', async () => {
    const states: ChipState[] = ['known', 'zero', 'unknown', 'unsupported', 'unavailable', 'stale']
    const glyphs = await Promise.all(states.map(async (state) => {
      const html = await chip(state)
      return html.match(/data-glyph="([^"]+)"/)?.[1] ?? ''
    }))
    expect(glyphs.every((glyph) => glyph.length > 0)).toBe(true)
    expect(new Set(glyphs).size).toBe(states.length)
  })

  it('renders a known value with its text and no warning wording', async () => {
    const html = await chip('known', '12.500')
    expect(html).toContain('data-state="known"')
    expect(html).toContain('12.500')
    expect(html).not.toContain('unknown')
  })
})

describe('stateChipFor', () => {
  it('maps a scaled quantity to the right chip state', () => {
    expect(stateChipFor({ kind: 'known', scaled: 0 })).toBe('zero')
    expect(stateChipFor({ kind: 'known', scaled: 5 })).toBe('known')
    expect(stateChipFor({ kind: 'unknown' })).toBe('unknown')
    expect(stateChipFor({ kind: 'invalid' })).toBe('unsupported')
  })

  it('maps tri-state flags without treating null as false', () => {
    expect(stateChipFor(true)).toBe('known')
    expect(stateChipFor(false)).toBe('zero')
    expect(stateChipFor(null)).toBe('unknown')
    expect(stateChipFor(undefined)).toBe('unknown')
  })

  it('distinguishes a stale observation from an absent one', () => {
    expect(stateChipFor({ kind: 'known', scaled: 1 }, { stale: true })).toBe('stale')
    expect(stateChipFor({ kind: 'known', scaled: 1 }, { stale: false })).toBe('known')
    expect(stateChipFor({ kind: 'unknown' }, { stale: true })).toBe('unknown')
  })

  it('honours an explicit unsupported or unavailable marker', () => {
    expect(stateChipFor({ kind: 'known', scaled: 1 }, { marker: 'unsupported' })).toBe('unsupported')
    expect(stateChipFor({ kind: 'known', scaled: 1 }, { marker: 'unavailable' })).toBe('unavailable')
  })
})
