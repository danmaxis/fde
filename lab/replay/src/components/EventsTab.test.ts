import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import EventsTab from './EventsTab.vue'

/**
 * The Events tab's "Only records at cursor" filter. It runs on the timeline
 * rows the user's own filters produced, keeps the tick at the cursor, and
 * reports the unknown-tick rows it hid instead of counting them as tick zero.
 */
const events = [
  { id: 1, tick: 4, kind: 'decision', message: 'Ana decided at four' },
  { id: 2, tick: 5, kind: 'decision', message: 'Bruno decided at five' },
  { id: 3, tick: 5, kind: 'production_completed', message: 'Work completed at five' },
  { id: 4, tick: null, kind: 'decision', message: 'Someone decided at an unknown tick' },
]

async function render(cursorTick: number | null, onlyAtCursor: boolean): Promise<string> {
  const app = createSSRApp({
    render: () => h(EventsTab, {
      model: { events, people: [] },
      cursorTick,
      onlyAtCursor,
    }),
  })
  return renderToString(app)
}

describe('EventsTab only-at-cursor filter', () => {
  it('keeps the timeline rows recorded at the cursor', async () => {
    const html = await render(5, true)
    expect(html).toContain('Bruno decided at five')
    expect(html).toContain('Work completed at five')
    expect(html).not.toContain('Ana decided at four')
    expect(html).not.toContain('unknown tick</span>')
  })

  it('states the tick it shows and the unknown-tick rows it hid', async () => {
    const html = await render(5, true)
    expect(html).toContain('Showing events recorded at tick 5')
    expect(html).toContain('1 record with unknown tick hidden')
  })

  it('keeps every row while the filter is off', async () => {
    const html = await render(5, false)
    expect(html).toContain('Ana decided at four')
    expect(html).toContain('Someone decided at an unknown tick')
    expect(html).not.toContain('with unknown tick hidden')
  })

  it('says the cursor tick recorded nothing instead of claiming none exist', async () => {
    const app = createSSRApp({
      render: () => h(EventsTab, {
        model: { events: events.filter((event) => event.tick !== 5), people: [] },
        cursorTick: 5,
        onlyAtCursor: true,
      }),
    })
    const html = await renderToString(app)
    expect(html).toContain('No event is recorded at tick 5')
    expect(html).toContain('the filter hides the other ticks')
  })
})
