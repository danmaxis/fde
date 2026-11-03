import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import Bar from './Bar.vue'
import Sparkline from './Sparkline.vue'
import { barGeometry, sparklinePoints } from '../model/charts'

async function renderBar(props: Record<string, unknown>): Promise<string> {
  // The label is fixed here; every case varies value/max/text only.
  const merged = { label: 'Satiety', value: null, max: 100, ...props } as never
  const app = createSSRApp({ render: () => h(Bar, merged) })
  return renderToString(app)
}

describe('Bar', () => {
  it('carries a label, a number and a value-against-maximeter', async () => {
    const html = await renderBar({ value: 47, max: 100, text: '47 / 100' })
    expect(html).toContain('Satiety')
    expect(html).toContain('47 / 100')
    expect(html).toContain('role="img"')
    expect(html).toContain('aria-label="Satiety: 47 / 100"')
    expect(html).toContain('data-ratio="47"')
  })

  it('starts the bar at zero rather than cropping the visible range', async () => {
    const geometry = barGeometry(30, 100)
    expect(geometry.ratio).toBe(30)
    expect(geometry.zero).toBe(true)
    expect(barGeometry(0, 100).ratio).toBe(0)
    expect(barGeometry(100, 100).ratio).toBe(100)
  })

  it('never invents a bar for an unknown value', async () => {
    const html = await renderBar({ value: null, max: 100 })
    expect(html).toContain('data-state="unknown"')
    expect(html).not.toContain('data-ratio=')
    expect(html).toContain('Unknown')
  })

  it('distinguishes a known zero from unknown', async () => {
    const html = await renderBar({ value: 0, max: 100, text: '0 / 100' })
    expect(html).toContain('data-state="known"')
    expect(html).toContain('data-ratio="0"')
    expect(html).toContain('0 / 100')
  })

  it('clamps a value beyond its maximum instead of drawing past the track', async () => {
    expect(barGeometry(150, 100).ratio).toBe(100)
    expect(barGeometry(150, 100).clamped).toBe(true)
  })

  it('reports an unusable maximum rather than dividing by zero', async () => {
    expect(barGeometry(10, 0)).toMatchObject({ ratio: null, zero: true })
    const html = await renderBar({ value: 10, max: 0, text: '10 / 0' })
    expect(html).toContain('data-state="unsupported"')
  })

  it('offers the numeric value in text even when the fill cannot be drawn', async () => {
    const html = await renderBar({ value: 10, max: 0, text: '10 of an unrecorded maximum' })
    expect(html).toContain('10 of an unrecorded maximum')
  })
})

describe('Sparkline', () => {
  it('plots points against ticks and names the axis as ticks', async () => {
    const html = await renderSparkline([
      { tick: 0, value: 10 }, { tick: 1, value: 12 }, { tick: 2, value: null }, { tick: 3, value: 9 },
    ])
    expect(html).toContain('role="img"')
    expect(html).toContain('tick')
    expect(html).toContain('aria-describedby')
    expect(html).not.toContain('second')
    expect(html).not.toContain('wall')
  })

  it('breaks the line at an unknown value instead of drawing through zero', async () => {
    const points = sparklinePoints([
      { tick: 0, value: 10 }, { tick: 1, value: 12 }, { tick: 2, value: null }, { tick: 3, value: 9 },
    ])
    expect(points.segments.length).toBe(2)
    expect(points.segments.every((segment) => segment.points.length >= 1)).toBe(true)
    expect(points.knownCount).toBe(3)
    // The gap must not be bridged: the first segment ends before the null tick.
    expect(points.segments[0]!.points.length).toBe(2)
  })

  it('gives every chart a text alternative listing the recorded values', async () => {
    const html = await renderSparkline([
      { tick: 0, value: 10 }, { tick: 1, value: null }, { tick: 2, value: 12 },
    ])
    expect(html).toContain('Recorded values per tick')
    expect(html).toContain('tick 0: 10')
    expect(html).toContain('tick 2: 12')
    expect(html).toContain('tick 1: unknown')
  })

  it('lists every recorded value without a gap', async () => {
    const html = await renderSparkline([{ tick: 4, value: 10 }, { tick: 5, value: 12 }])
    expect(html).toContain('tick 4: 10')
    expect(html).toContain('tick 5: 12')
  })

  it('says unknown rather than empty when no value was recorded', async () => {
    const html = await renderSparkline([])
    expect(html).toContain('data-state="unknown"')
  })

  it('says so when every recorded value is a known zero', async () => {
    const points = sparklinePoints([{ tick: 0, value: 0 }, { tick: 1, value: 0 }])
    expect(points.flat).toBe(true)
    expect(points.max).toBe(0)
  })
})

async function renderSparkline(points: readonly { tick: number, value: number | null }[]): Promise<string> {
  const app = createSSRApp({
    render: () => h(Sparkline, { title: 'Depot fuel', points, unit: 'fuel' }),
  })
  return renderToString(app)
}
