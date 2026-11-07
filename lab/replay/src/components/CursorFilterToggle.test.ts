import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import CursorFilterToggle from './CursorFilterToggle.vue'

/**
 * The "Only records at cursor" switch: unusable without a cursor, honest about
 * what it filters (tick-stamped records only) and clear that unknown ticks are
 * hidden rather than dropped silently.
 */
async function render(props: Record<string, unknown> = {}): Promise<string> {
  const app = createSSRApp({
    render: () => h(CursorFilterToggle, { modelValue: false, cursor: null, ...props }),
  })
  return renderToString(app)
}

describe('CursorFilterToggle', () => {
  it('is disabled and explicit while no cursor is set', async () => {
    const html = await render()
    expect(html).toMatch(/<input[^>]*type="checkbox"[^>]*disabled/)
    expect(html).toContain('Only records at cursor')
    expect(html).toContain('No tick cursor is set')
    expect(html).not.toMatch(/<input[^>]*checked/)
  })

  it('mirrors the filter state and names the cursor tick', async () => {
    const html = await render({ modelValue: true, cursor: 12 })
    expect(html).toMatch(/<input[^>]*checked/)
    expect(html).not.toMatch(/<input[^>]*disabled/)
    expect(html).toContain('Tick 12')
    expect(html).toContain('unknown tick')
    expect(html).toContain('current-state')
  })

  it('stays unchecked when the filter is off at a set cursor', async () => {
    const html = await render({ modelValue: false, cursor: 12 })
    expect(html).not.toMatch(/<input[^>]*checked/)
  })

  it('reports the returned-window boundary instead of a filter hint it cannot honour', async () => {
    const notice = 'Tick 3 is older than the returned event window (oldest 10)'
    const html = await render({ modelValue: true, cursor: 3, cursorNotice: notice })
    expect(html).toContain(notice)
    expect(html).not.toContain('Tick 3 · records with an unknown tick')
  })
})
