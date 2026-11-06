import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it, vi } from 'vitest'

import EventsTab from './EventsTab.vue'

/**
 * The Events tab's history surface: the snapshot window plus pages read from
 * the retained log. Without a pager the control says so; with one it offers
 * "Load older events". The paging itself is covered in
 * `model/eventTimelineHistory.test.ts` and driven in the browser smoke.
 */
const window = [
  { id: 104, tick: 6, kind: 'needs_advanced', message: 'Recorded at six' },
  { id: 105, tick: 7, kind: 'decision', message: 'Recorded at seven' },
]

async function render(extra: Record<string, unknown> = {}): Promise<string> {
  const app = createSSRApp({
    render: () => h(EventsTab, { model: { events: window, people: [] }, cursorTick: null, ...extra }),
  })
  return renderToString(app)
}

describe('EventsTab older history', () => {
  it('offers a disabled control when this view has no history reader', async () => {
    const html = await render()
    expect(html).toContain('Older history')
    expect(html).toContain('Load older events')
    expect(html).toContain('History paging is unavailable in this view.')
    expect(html).toMatch(/data-history="older"[^>]*disabled/)
  })

  it('enables "Load older events" when the shell wires the read-only pager', async () => {
    const html = await render({ loadEvents: vi.fn(), historyBaseId: 104, instanceId: 'epoch-a' })
    expect(html).toContain('Load older events')
    expect(html).not.toContain('History paging is unavailable in this view.')
    expect(html).not.toMatch(/data-history="older"[^>]*disabled/)
  })

  it('counts the loaded window as the loaded set, not as complete history', async () => {
    const html = await render({ loadEvents: vi.fn(), historyBaseId: 104, instanceId: 'epoch-a' })
    expect(html).toContain('2 of 2 loaded events match')
    expect(html).toContain('not complete history')
  })

  it('renders older records the shell already read as real rows', async () => {
    const older = [{ id: 1, tick: 1, kind: 'production_completed', message: 'Recorded at one' }]
    const merged = [older[0], ...window]
    const html = await render({ model: { events: merged, people: [] }, loadEvents: vi.fn(),
      historyBaseId: 104, instanceId: 'epoch-a' })
    expect(html).toContain('Recorded at one')
    expect(html).toContain('3 of 3 loaded events match')
    expect(html).toContain('t1')
  })

  it('keeps the recorded-none wording honest for the loaded set', async () => {
    const html = await render({ model: { events: [], people: [] }, loadEvents: vi.fn(),
      historyBaseId: null, instanceId: 'epoch-a' })
    expect(html).toContain('No event in the returned window matches these filters (recorded none).')
  })
})
