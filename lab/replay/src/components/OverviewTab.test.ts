import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import OverviewTab from './OverviewTab.vue'
import type { LiveSnapshot } from '../model/live'

const calendar = {
  schema_version: 1,
  ticks_per_hour: 1,
  hours_per_day: 24,
  epoch_day: 1,
  epoch_hour: 0,
}

const world = {
  schema_version: 12,
  tick: 30,
  people: {},
  economy: { accounts: {}, catalogue: { resources: {} } },
  institutions: { organizations: {} },
  justice: { cases: {} },
}

function snapshot(calendarValue: unknown): LiveSnapshot {
  return {
    tick: 30,
    scenario: { id: 'laboratory', title: 'FDE Simulation Lab', calendar: calendarValue },
  } as unknown as LiveSnapshot
}

async function render(value: LiveSnapshot): Promise<string> {
  return renderToString(createSSRApp({
    render: () => h(OverviewTab, {
      world,
      events: [],
      quantityScale: 1_000,
      snapshot: value,
      commands: [],
      cursorTick: null,
    }),
  }))
}

describe('OverviewTab clock', () => {
  it('names the current day and hour beside the trend tick axis', async () => {
    const html = await render(snapshot(calendar))
    expect(html).toContain('data-role="overview-clock"')
    expect(html).toContain('Current tick 30: Day 2 · 06:00')
  })

  it('says "calendar not recorded" when the snapshot carries none', async () => {
    const html = await render(snapshot(undefined))
    expect(html).toContain('Current tick 30: calendar not recorded')
    expect(html).not.toContain('Day 2')
  })
})
