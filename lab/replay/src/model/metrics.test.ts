import { describe, expect, it, vi } from 'vitest'

import type { HistoryResult } from './eventTimelineHistory'
import { LiveClient } from './liveClient'
import {
  METRIC_MAX_SAMPLES,
  METRIC_WINDOW_TICKS,
  initialMetricRead,
  metricNeedMean,
  metricSeries,
  metricStockValue,
  metricWindow,
  metricsQueryString,
  parseMetricPage,
  readMetrics,
  type MetricPage,
  type MetricSample,
} from './metrics'

/**
 * The metric series transport: a request outside the server's retention is an
 * explicit absence, never a zero, and a malformed page is a visible failure
 * rather than an empty series.
 */
const sample = (tick: number, population: number | null = 10): MetricSample => ({
  tick,
  population,
  independents: null,
  activeCrises: null,
  leaderlessInstitutions: null,
  stocks: {},
  needs: {},
})

const page = (overrides: Partial<MetricPage> = {}): MetricPage => ({
  instanceId: 'instance-1',
  stateVersion: 3,
  tick: 3,
  retained: { fromTick: 1, toTick: 3 },
  samples: [sample(1), sample(2), sample(3)],
  ...overrides,
})

describe('metricsQueryString', () => {
  it('sends only the bounds and series the caller chose', () => {
    expect(metricsQueryString({ fromTick: 3, toTick: 7 })).toBe('?from_tick=3&to_tick=7')
    expect(metricsQueryString({ fromTick: 0, toTick: 2, series: ['population', 'needs'] }))
      .toBe('?from_tick=0&to_tick=2&series=population%2Cneeds')
    expect(metricsQueryString({})).toBe('?')
  })

  it('refuses an invalid window or an unknown series before any request', () => {
    expect(() => metricsQueryString({ fromTick: 5, toTick: 2 })).toThrow('from_tick must not exceed to_tick')
    expect(() => metricsQueryString({ fromTick: -1 })).toThrow('from_tick')
    expect(() => metricsQueryString({ fromTick: 1.5 })).toThrow('from_tick')
    expect(() => metricsQueryString({ series: ['invented'] as never })).toThrow('unknown metric series')
    expect(() => metricsQueryString({ series: [] })).toThrow('at least one series')
  })
})

describe('parseMetricPage', () => {
  const wire = {
    schema_version: 1,
    instance_id: 'instance-1',
    state_version: 3,
    tick: 3,
    retained: { from_tick: 1, to_tick: 3 },
    samples: [
      {
        tick: 1,
        population: 10,
        stocks: { '1': { available: 5000, total: 6000 } },
        needs: { satiety: { sum: 900, count: 10 } },
      },
      { tick: 2, population: 10 },
      { tick: 3, population: 9 },
    ],
  }

  it('reads the retained range, the requested members and the explicit nulls', () => {
    const result = parseMetricPage(wire)
    expect(result.ok).toBe(true)
    if (!result.ok) throw new Error(result.error)
    expect(result.value.retained).toEqual({ fromTick: 1, toTick: 3 })
    expect(result.value.samples.map((entry) => entry.tick)).toEqual([1, 2, 3])
    // A member the sample did not carry is unknown, not zero.
    expect(result.value.samples[1]?.independents).toBeNull()
    expect(result.value.samples[0]?.stocks).toEqual({ 1: { available: 5000, total: 6000 } })
    expect(result.value.samples[0]?.needs).toEqual({ satiety: { sum: 900, count: 10 } })
  })

  it('accepts an empty retention as a known absence', () => {
    const empty = parseMetricPage({
      ...wire,
      retained: { from_tick: null, to_tick: null },
      samples: [],
    })
    expect(empty.ok).toBe(true)
    if (!empty.ok) throw new Error(empty.error)
    expect(empty.value.retained).toEqual({ fromTick: null, toTick: null })
    expect(empty.value.samples).toEqual([])
  })

  it('refuses a malformed envelope instead of reporting an empty series', () => {
    for (const broken of [
      { ...wire, schema_version: 2 },
      { ...wire, instance_id: '' },
      { ...wire, state_version: -1 },
      { ...wire, retained: { from_tick: 4, to_tick: 1 } },
      { ...wire, retained: { from_tick: null, to_tick: 3 } },
      { ...wire, samples: [{ tick: 2 }, { tick: 1 }] },
      { ...wire, samples: [{ tick: 1 }, { tick: 1 }] },
      { ...wire, samples: [{ tick: 1, population: -1 }] },
      { ...wire, samples: [{ tick: 1, population: 1.5 }] },
      { ...wire, samples: [{ tick: 1, stocks: { '1': { available: 'many' } } }] },
      { ...wire, samples: [{ tick: 1, needs: { satiety: { sum: 1 } } }] },
    ]) {
      expect(parseMetricPage(broken).ok, JSON.stringify(broken)).toBe(false)
    }
  })
})

describe('metricSeries', () => {
  it('marks a tick outside retention as not retained, never as a zero', () => {
    const points = metricSeries(page(), metricWindow(3, 5), (entry) => entry.population)
    expect(points).toEqual([
      { tick: 0, value: null, retained: false },
      { tick: 1, value: 10, retained: true },
      { tick: 2, value: 10, retained: true },
      { tick: 3, value: 10, retained: true },
    ])
  })

  it('keeps a missing tick inside retention unknown rather than zero', () => {
    const points = metricSeries(page({ samples: [sample(1), sample(3)] }), metricWindow(3, 3), (entry) => entry.population)
    expect(points).toEqual([
      { tick: 1, value: 10, retained: true },
      { tick: 2, value: null, retained: true },
      { tick: 3, value: 10, retained: true },
    ])
  })

  it('reports every tick as not retained when the server retains nothing', () => {
    const empty = page({ retained: { fromTick: null, toTick: null }, samples: [] })
    const points = metricSeries(empty, { fromTick: 2, toTick: 3 }, (entry) => entry.population)
    expect(points).toEqual([
      { tick: 2, value: null, retained: false },
      { tick: 3, value: null, retained: false },
    ])
  })
})

describe('metric aggregates', () => {
  it('divides a need sum by its recorded holder count, and never by zero', () => {
    const entry: MetricSample = {
      ...sample(1),
      needs: { satiety: { sum: 900, count: 10 }, energy: { sum: 0, count: 0 } },
    }
    expect(metricNeedMean(entry, 'satiety')).toBe(90)
    expect(metricNeedMean(entry, 'energy')).toBeNull()
    expect(metricNeedMean(entry, 'comfort')).toBeNull()
  })

  it('reads one stock bucket for one resource', () => {
    const entry: MetricSample = { ...sample(1), stocks: { 2: { available: 40, total: 90 } } }
    expect(metricStockValue(entry, 2, 'available')).toBe(40)
    expect(metricStockValue(entry, 2, 'total')).toBe(90)
    expect(metricStockValue(entry, 3, 'available')).toBeNull()
    expect(metricStockValue({ ...sample(1), stocks: { 2: { available: null, total: null } } }, 2, 'total')).toBeNull()
  })

  it('bounds the requested window to a positive tick range and the ring size', () => {
    expect(metricWindow(24, METRIC_WINDOW_TICKS)).toEqual({ fromTick: 0, toTick: 24 })
    expect(metricWindow(500, 200)).toEqual({ fromTick: 301, toTick: 500 })
    expect(metricWindow(0, METRIC_WINDOW_TICKS)).toEqual({ fromTick: 0, toTick: 0 })
    expect(metricWindow(10_000, METRIC_MAX_SAMPLES + 10)).toEqual({ fromTick: 10_000 - METRIC_MAX_SAMPLES + 1, toTick: 10_000 })
  })
})

describe('readMetrics', () => {
  it('reports a validated page as ready', async () => {
    const fetcher = vi.fn(async (): Promise<HistoryResult<MetricPage>> => ({ ok: true, value: page() }))
    const state = await readMetrics(fetcher, { fromTick: 1, toTick: 3 })
    expect(state.status).toBe('ready')
    expect(state.page?.samples).toHaveLength(3)
    expect(state.error).toBeNull()
    expect(fetcher).toHaveBeenCalledWith({ fromTick: 1, toTick: 3 })
  })

  it('keeps a failed read visible instead of showing an empty chart', async () => {
    const fetcher = async (): Promise<HistoryResult<MetricPage>> => ({ ok: false, error: 'Metrics HTTP 503' })
    const state = await readMetrics(fetcher, {})
    expect(state).toEqual({ status: 'failed', page: null, error: 'Metrics HTTP 503' })
    expect(initialMetricRead()).toEqual({ status: 'idle', page: null, error: null })
  })
})

describe('LiveClient metric reads', () => {
  const json = (body: unknown, status = 200): Response => new Response(JSON.stringify(body), { status })
  const wirePage = {
    schema_version: 1,
    instance_id: 'instance-1',
    state_version: 3,
    tick: 3,
    retained: { from_tick: 1, to_tick: 3 },
    samples: [
      { tick: 1, population: 10 },
      { tick: 2, population: 10 },
      { tick: 3, population: 10 },
    ],
  }

  it('reads the metric window with GET only and never gates controls', async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(json(wirePage))
    const client = new LiveClient({ fetch: fetcher })
    const result = await client.metrics({ fromTick: 1, toTick: 3, series: ['population'] })
    expect(result.ok).toBe(true)
    const [url, init] = fetcher.mock.calls[0] ?? []
    expect(String(url)).toBe('/api/v1/metrics?from_tick=1&to_tick=3&series=population')
    expect(init?.method).toBeUndefined()
    expect(init?.cache).toBe('no-store')
    expect(client.error).toBeNull()
    expect(client.pending).toBe(false)
    client.dispose()
  })

  it('reports a failed metric read without claiming an empty series', async () => {
    const fetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(json({ error: { code: 'METRICS_UNAVAILABLE' } }, 501))
      .mockRejectedValueOnce(new Error('network down'))
    const client = new LiveClient({ fetch: fetcher })
    const unavailable = await client.metrics()
    expect(unavailable.ok).toBe(false)
    if (!unavailable.ok) expect(unavailable.error).toContain('501: METRICS_UNAVAILABLE')
    const broken = await client.metrics({ fromTick: 0, toTick: 1 })
    expect(broken.ok).toBe(false)
    if (!broken.ok) expect(broken.error).toContain('network down')
    expect(client.error).toBeNull()
    client.dispose()
  })
})
