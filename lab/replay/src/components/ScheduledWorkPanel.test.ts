import { readFileSync } from 'node:fs'

import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import { SCHEDULED_WORK_RULES } from '../model/projections'
import ScheduledWorkPanel from './ScheduledWorkPanel.vue'

/**
 * Server-rendered markup tests for the read-only panel. The Vitest environment
 * is `node` (no DOM and no @vue/test-utils), so these assert the rendered
 * branches rather than simulated clicks; causal resolution itself is covered by
 * the projection tests. The fixture is real runtime output and is never edited.
 */
interface MaintenanceFixture {
  readonly world: Record<string, unknown>
  readonly events: readonly Record<string, unknown>[]
}

function loadFixture(): MaintenanceFixture {
  const path = new URL('../model/maintenanceFixture.json', import.meta.url)
  return JSON.parse(readFileSync(path, 'utf8')) as MaintenanceFixture
}

function scheduledWorkOnly(fixture: MaintenanceFixture): readonly unknown[] {
  return fixture.events.filter((event) =>
    (SCHEDULED_WORK_RULES as readonly string[]).includes(String(event.rule_id)),
  )
}

async function render(events: readonly unknown[]): Promise<string> {
  const fixture = loadFixture()
  const app = createSSRApp({
    render: () =>
      h(ScheduledWorkPanel, {
        world: fixture.world,
        events,
        quantityScale: 1_000,
      }),
  })
  return renderToString(app)
}

describe('ScheduledWorkPanel rendering', () => {
  it('renders maintenance schedule, covers, quantity and typed reason legibly', async () => {
    const html = await render(loadFixture().events)

    expect(html).toContain('Maintenance schedule')
    expect(html).toContain('overhaul')
    expect(html).toContain('generator')
    // Typed maintenance block reason, distinct from the production-side
    // `maintenance: denied` availability reason.
    expect(html).toContain('insufficient_stock')
    expect(html).toContain('maintenance: denied')
    // Scaled quantities go through the canonical formatter.
    expect(html).toContain('2.000')
    expect(html).toContain('1.000')
  })

  it('renders an out-of-list command parent as an interactive causal link', async () => {
    const html = await render(loadFixture().events)
    expect(html).toContain('data-causal-status="external"')
    expect(html).toContain('event 62')
  })

  it('renders a parent missing from the supplied events as non-interactive with a reason', async () => {
    const html = await render(scheduledWorkOnly(loadFixture()))
    expect(html).toContain('data-causal-status="missing"')
    expect(html).toContain('not in the supplied event window')
    expect(html).toContain('event 62')
  })
})

describe('ScheduledWorkPanel tick cursor', () => {
  it('marks the receipt and event recorded at the cursor, with tick buttons', async () => {
    const fixture = loadFixture()
    const app = createSSRApp({
      render: () => h(ScheduledWorkPanel, {
        world: fixture.world,
        events: fixture.events,
        quantityScale: 1_000,
        cursorTick: 1,
      }),
    })
    const html = await renderToString(app)
    expect(html).toContain('at cursor')
    expect(html).toContain('data-cursor="true"')
    expect(html).toContain('>tick 1<')
    expect(html).toMatch(/<button[^>]*class="tick-button"[^>]*>tick 1<\/button>/)
  })
})

describe('ScheduledWorkPanel only-at-cursor filter', () => {
  const fixture = loadFixture()

  async function renderFiltered(
    events: readonly unknown[],
    cursorTick: number | null,
    onlyAtCursor: boolean,
  ): Promise<string> {
    const app = createSSRApp({
      render: () => h(ScheduledWorkPanel, {
        world: fixture.world,
        events,
        quantityScale: 1_000,
        cursorTick,
        onlyAtCursor,
      }),
    })
    return renderToString(app)
  }

  it('hides receipts and events recorded at another tick', async () => {
    const html = await renderFiltered(fixture.events, 1, true)
    // Every rendered row is at the cursor, so no tick control says "not at cursor".
    expect(html).toContain('data-cursor="true"')
    expect(html).not.toContain('data-cursor="false"')
    expect(html).toContain('Showing receipts and events recorded at tick 1')
  })

  it('keeps every recorded row while the filter is off', async () => {
    const html = await renderFiltered(fixture.events, 1, false)
    expect(html).toContain('data-cursor="false"')
    expect(html).not.toContain('with unknown tick hidden')
  })

  it('reports records whose tick the snapshot does not record', async () => {
    const events = [
      ...fixture.events,
      { id: 900, tick: null, kind: 'production_completed', rule_id: 'world.production.v1',
        message: 'production with no recorded tick', inputs: {} },
    ]
    const html = await renderFiltered(events, 1, true)
    expect(html).toContain('1 record with unknown tick hidden')
  })
})
