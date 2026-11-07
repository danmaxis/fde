import { readFileSync } from 'node:fs'

import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import InstitutionsPanel from './InstitutionsPanel.vue'

/**
 * The per-group line under a filtered list. Inside the returned window it says
 * the group recorded no record at the cursor; when the cursor predates the
 * window the group is unknown, not empty. The fixture is real runtime output
 * and is never edited.
 */
interface Fde15Fixture {
  readonly tick: number
  readonly world: Record<string, unknown>
  readonly events: readonly unknown[]
}

function loadFixture(): Fde15Fixture {
  const path = new URL('../model/fde15Fixture.json', import.meta.url)
  return JSON.parse(readFileSync(path, 'utf8')) as Fde15Fixture
}

const NOTICE = 'Tick 0 is older than the returned event window (oldest 1)'

async function render(cursorNotice: string | null): Promise<string> {
  const fixture = loadFixture()
  const app = createSSRApp({
    render: () => h(InstitutionsPanel, {
      world: fixture.world,
      events: fixture.events,
      cursorTick: 0,
      onlyAtCursor: true,
      cursorNotice,
    }),
  })
  return renderToString(app)
}

describe('InstitutionsPanel per-group line at an unknown cursor', () => {
  it('words an empty group as unknown, not none, when the cursor predates the window', async () => {
    const html = await render(NOTICE)
    // At least one group records rows outside tick 0, so the line is reachable.
    expect(html).toMatch(/<p class="unknown-note"[^>]*>The [^<]+ at tick 0 is unknown, not none:/)
    expect(html).toContain('older than the returned event window')
    // No per-group line claims the group recorded nothing at that tick.
    expect(html).not.toMatch(/No [^<]+ at tick 0; the filter hides/)
  })

  it('keeps the known-none wording inside the window', async () => {
    const html = await render(null)
    expect(html).toMatch(/No [^<]+ at tick 0; the filter hides the other ticks\./)
    expect(html).not.toContain('unknown, not none:')
  })
})
