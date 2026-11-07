import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import EventsTab from './EventsTab.vue'

/**
 * Timeline rows carry the day and hour of their tick when the snapshot records
 * a validated calendar, and the tick alone when it does not: the row never
 * guesses a 24-hour day.
 */
const events = [
  { id: 1, tick: 6, kind: 'needs_advanced', message: 'Recorded at six' },
  { id: 2, tick: 30, kind: 'decision', message: 'Recorded at thirty' },
]
const calendar = { schema_version: 1, ticks_per_hour: 1, hours_per_day: 24, epoch_day: 1, epoch_hour: 0 }

async function render(extra: Record<string, unknown> = {}): Promise<string> {
  const app = createSSRApp({
    render: () => h(EventsTab, { model: { events, people: [] }, cursorTick: null, ...extra }),
  })
  return renderToString(app)
}

describe('EventsTab calendar', () => {
  it('shows the day and hour of each row tick from the recorded calendar', async () => {
    const html = await render({ calendar })
    expect(html).toContain('Day 1 · 06:00')
    expect(html).toContain('Day 2 · 06:00')
  })

  it('shows only the tick when no calendar is recorded', async () => {
    const html = await render()
    expect(html).not.toMatch(/Day \d+ · \d{2}:00/)
    expect(html).toContain('t6')
  })
})
