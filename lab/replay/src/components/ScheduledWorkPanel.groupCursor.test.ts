import { readFileSync } from 'node:fs'

import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import ScheduledWorkPanel from './ScheduledWorkPanel.vue'

/**
 * The per-group line under a filtered list. Inside the returned window it says
 * the group recorded no record at the cursor; when the cursor predates the
 * window the group is unknown, not empty. The fixture is real runtime output
 * and is never edited.
 */
interface MaintenanceFixture {
  readonly world: Record<string, unknown>
  readonly events: readonly Record<string, unknown>[]
}

function loadFixture(): MaintenanceFixture {
  const path = new URL('../model/maintenanceFixture.json', import.meta.url)
  return JSON.parse(readFileSync(path, 'utf8')) as MaintenanceFixture
}

const NOTICE = 'Tick 0 is older than the returned event window (oldest 1)'

async function render(cursorNotice: string | null): Promise<string> {
  const fixture = loadFixture()
  const app = createSSRApp({
    render: () => h(ScheduledWorkPanel, {
      world: fixture.world,
      events: fixture.events,
      quantityScale: 1_000,
      cursorTick: 0,
      onlyAtCursor: true,
      cursorNotice,
    }),
  })
  return renderToString(app)
}

describe('ScheduledWorkPanel per-group line at an unknown cursor', () => {
  it('words an empty group as unknown, not none, when the cursor predates the window', async () => {
    const html = await render(NOTICE)
    expect(html).toMatch(/<p class="unknown-note"[^>]*>The (?:production receipt|scheduled-work event) at tick 0 is unknown, not none:/)
    expect(html).toContain('older than the returned event window')
    expect(html).not.toMatch(/No [^<]+ at tick 0; the filter hides/)
  })

  it('keeps the known-none wording inside the window', async () => {
    const html = await render(null)
    expect(html).toMatch(/No [^<]+ at tick 0; the filter hides the other/)
    expect(html).not.toContain('unknown, not none:')
  })
})
