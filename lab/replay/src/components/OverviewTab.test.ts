import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import OverviewTab from './OverviewTab.vue'
import type { LiveSnapshot } from '../model/live'
import type { MetricPage, MetricReadState } from '../model/metrics'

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

function snapshot(calendarValue: unknown, tick = 30): LiveSnapshot {
  return {
    tick,
    scenario: { id: 'laboratory', title: 'FDE Simulation Lab', calendar: calendarValue },
  } as unknown as LiveSnapshot
}

const metricPage: MetricPage = {
  instanceId: 'instance-1',
  stateVersion: 6,
  tick: 5,
  retained: { fromTick: 2, toTick: 5 },
  samples: [2, 3, 4, 5].map((tick) => ({
    tick,
    population: 10 + tick,
    independents: 1,
    activeCrises: 0,
    leaderlessInstitutions: 0,
    stocks: {},
    needs: { satiety: { sum: 700, count: 10 } },
  })),
}

async function render(value: LiveSnapshot, metrics?: MetricReadState): Promise<string> {
  return renderToString(createSSRApp({
    render: () => h(OverviewTab, {
      world,
      events: [],
      quantityScale: 1_000,
      snapshot: value,
      commands: [],
      cursorTick: null,
      metrics,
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

describe('OverviewTab metric trends', () => {
  const ready: MetricReadState = { status: 'ready', page: metricPage, error: null }

  it('draws the retained metric series with per-point tick and day/hour tooltips', async () => {
    const html = await render(snapshot(calendar, 5), ready)
    expect(html).toContain('Population per tick')
    expect(html).toContain('Independents per tick')
    expect(html).toContain('Active crises per tick')
    expect(html).toContain('Mean satiety')
    // Every known point carries its own tick and clock label.
    expect(html).toContain('tick 5 · Day 1 · 05:00')
    expect(html).toContain('tick 2 · Day 1 · 02:00')
  })

  it('marks a tick outside retention as not retained instead of zero', async () => {
    const html = await render(snapshot(calendar, 5), ready)
    expect(html).toContain('data-role="overview-retention"')
    expect(html).toContain('Ticks 0–1 are outside')
    expect(html).toContain('not retained')
    // A tick outside retention is never drawn as a recorded zero.
    expect(html).not.toContain('tick 0 · Day 1 · 00:00: 0')
  })

  it('names a failed metric read instead of drawing an empty series', async () => {
    const html = await render(snapshot(calendar, 5), {
      status: 'failed', page: null, error: 'Metrics HTTP 503',
    })
    expect(html).toContain('The metric series could not be read (Metrics HTTP 503)')
    expect(html).not.toContain('Population per tick')
  })
})
