import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import TrendChart from './TrendChart.vue'
import type { LabCalendar } from '../model/calendar'
import type { TrendSeries } from '../model/projections'

const series: TrendSeries = {
  unit: 'units',
  known: true,
  points: [
    { frameId: 'f-0', tick: 0, value: 1 },
    { frameId: 'f-5', tick: 5, value: 3 },
  ],
}

const MVP: LabCalendar = {
  schema_version: 1,
  ticks_per_hour: 1,
  hours_per_day: 24,
  epoch_day: 1,
  epoch_hour: 0,
}

async function render(calendar: LabCalendar | null | undefined): Promise<string> {
  return renderToString(createSSRApp({
    render: () => h(TrendChart, { series, title: 'Fuel', scale: 1, chartKey: 'fuel', calendar }),
  }))
}

describe('TrendChart calendar tooltips', () => {
  it('names the day and hour beside the tick when a calendar is available', async () => {
    const html = await render(MVP)
    expect(html).toContain('at tick 5 · Day 1 · 05:00')
    expect(html).not.toContain('calendar not recorded')
  })

  it('says "calendar not recorded" for a recorded tick that carries none', async () => {
    const html = await render(undefined)
    expect(html).toContain('at tick 5 · calendar not recorded')
    expect(html).not.toContain('Day 1')
  })

  it('refuses an invalid calendar rather than deriving a day from it', async () => {
    const html = await render({ ...MVP, ticks_per_hour: 0 })
    expect(html).toContain('calendar not recorded')
    expect(html).not.toContain('Day 1')
  })
})
