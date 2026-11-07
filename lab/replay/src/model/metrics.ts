/**
 * Read-only per-tick metric series transport (doc 08 §6, doc 09 §3).
 *
 * `GET /api/v1/metrics` answers a tick window from the server's bounded ring of
 * aggregates. This module validates the wire shape strictly — a malformed page
 * is a visible failure, never an empty series — and projects a window in which a
 * tick outside retention is marked `retained: false`, never drawn as a zero.
 */
import type { HistoryResult } from './eventTimelineHistory'
import { isRecord, safeCount } from './live'

/** The server's constant retention; also the largest answerable window. */
export const METRIC_MAX_SAMPLES = 4096
/** Ticks the Overview asks for: a bounded window, not the whole ring. */
export const METRIC_WINDOW_TICKS = 200

export type MetricSeriesName =
  | 'population'
  | 'independents'
  | 'active_crises'
  | 'leaderless_institutions'
  | 'stocks'
  | 'needs'
  | `stock.${number}`

const SCALAR_SERIES: readonly MetricSeriesName[] = [
  'population',
  'independents',
  'active_crises',
  'leaderless_institutions',
]

export function isMetricSeriesName(value: unknown): value is MetricSeriesName {
  if (typeof value !== 'string') return false
  if ((SCALAR_SERIES as readonly string[]).includes(value) || value === 'stocks' || value === 'needs') return true
  const match = /^stock\.(\d+)$/.exec(value)
  return match !== null && Number.isSafeInteger(Number(match[1]))
}

export interface MetricQuery {
  readonly fromTick?: number | null
  readonly toTick?: number | null
  readonly series?: readonly MetricSeriesName[]
}

/** One tick the chart asks for; both bounds inclusive. */
export interface MetricWindow {
  readonly fromTick: number
  readonly toTick: number
}

function tickParameter(name: string, value: number | null | undefined): string {
  if (value === null || value === undefined) return ''
  if (!safeCount(value)) throw new Error(`${name} must be a nonnegative safe integer`)
  return String(value)
}

/**
 * The exact `GET /api/v1/metrics` query string. Absent bounds are omitted, so the
 * server never sees an invented zero, and invalid local values refuse before a
 * request is made.
 */
export function metricsQueryString(query: MetricQuery): string {
  const parts: string[] = []
  const from = tickParameter('from_tick', query.fromTick)
  const to = tickParameter('to_tick', query.toTick)
  if (from !== '') parts.push(`from_tick=${from}`)
  if (to !== '') parts.push(`to_tick=${to}`)
  if (from !== '' && to !== '' && Number(from) > Number(to)) {
    throw new Error('from_tick must not exceed to_tick')
  }
  if (query.series !== undefined) {
    if (query.series.length === 0) throw new Error('Choose at least one series')
    for (const series of query.series) {
      if (!isMetricSeriesName(series)) throw new Error(`unknown metric series: ${String(series)}`)
    }
    parts.push(`series=${encodeURIComponent(query.series.join(','))}`)
  }
  return `?${parts.join('&')}`
}

/** Available and total stock for one resource, in canonical scaled units. */
export interface MetricStockAggregate {
  readonly available: number | null
  readonly total: number | null
}

/** One need's sum and the number of people who recorded it. */
export interface MetricNeedAggregate {
  readonly sum: number | null
  readonly count: number
}

/**
 * One tick's aggregates. A member the response did not carry — because it was
 * not requested or because the World records none — is `null` (unknown), never
 * zero.
 */
export interface MetricSample {
  readonly tick: number
  readonly population: number | null
  readonly independents: number | null
  readonly activeCrises: number | null
  readonly leaderlessInstitutions: number | null
  readonly stocks: Readonly<Record<number, MetricStockAggregate>>
  readonly needs: Readonly<Record<string, MetricNeedAggregate>>
}

export interface MetricRetention {
  readonly fromTick: number | null
  readonly toTick: number | null
}

export interface MetricPage {
  readonly instanceId: string
  readonly stateVersion: number
  readonly tick: number
  readonly retained: MetricRetention
  readonly samples: readonly MetricSample[]
}

export type MetricFetcher = (query: MetricQuery) => Promise<HistoryResult<MetricPage>>

function fail<T>(error: string): HistoryResult<T> {
  return { ok: false, error }
}

/** A member that is absent or explicitly null is unknown. */
function optionalCount(value: unknown): number | null | undefined {
  if (value === null || value === undefined) return null
  return safeCount(value) ? value : undefined
}

function readStocks(value: unknown): Record<number, MetricStockAggregate> | null {
  if (!isRecord(value)) return null
  const stocks: Record<number, MetricStockAggregate> = {}
  for (const [resource, raw] of Object.entries(value)) {
    if (!/^\d+$/.test(resource) || !Number.isSafeInteger(Number(resource)) || !isRecord(raw)) return null
    const available = optionalCount(raw.available)
    const total = optionalCount(raw.total)
    if (available === undefined || total === undefined) return null
    stocks[Number(resource)] = { available, total }
  }
  return stocks
}

function readNeeds(value: unknown): Record<string, MetricNeedAggregate> | null {
  if (!isRecord(value)) return null
  const needs: Record<string, MetricNeedAggregate> = {}
  for (const [need, raw] of Object.entries(value)) {
    if (need.length === 0 || !isRecord(raw)) return null
    const sum = optionalCount(raw.sum)
    if (sum === undefined || !safeCount(raw.count)) return null
    needs[need] = { sum, count: raw.count }
  }
  return needs
}

function readSample(value: unknown): MetricSample | null {
  if (!isRecord(value) || !safeCount(value.tick)) return null
  const population = optionalCount(value.population)
  const independents = optionalCount(value.independents)
  const activeCrises = optionalCount(value.active_crises)
  const leaderlessInstitutions = optionalCount(value.leaderless_institutions)
  if (population === undefined || independents === undefined ||
    activeCrises === undefined || leaderlessInstitutions === undefined) return null
  const stocks = value.stocks === undefined || value.stocks === null ? {} : readStocks(value.stocks)
  const needs = value.needs === undefined || value.needs === null ? {} : readNeeds(value.needs)
  if (stocks === null || needs === null) return null
  return {
    tick: value.tick,
    population,
    independents,
    activeCrises,
    leaderlessInstitutions,
    stocks,
    needs,
  }
}

function readRetention(value: unknown): MetricRetention | null {
  if (!isRecord(value)) return null
  const from = value.from_tick === null || value.from_tick === undefined ? null : value.from_tick
  const to = value.to_tick === null || value.to_tick === undefined ? null : value.to_tick
  if (from !== null && !safeCount(from)) return null
  if (to !== null && !safeCount(to)) return null
  // A partial range cannot describe what the server holds: both or neither.
  if ((from === null) !== (to === null)) return null
  if (from !== null && to !== null && from > to) return null
  return { fromTick: from, toTick: to }
}

export function parseMetricPage(raw: unknown): HistoryResult<MetricPage> {
  if (!isRecord(raw) || raw.schema_version !== 1) return fail('The metrics response is not a readable schema-1 page')
  if (typeof raw.instance_id !== 'string' || raw.instance_id.trim().length === 0) {
    return fail('The metrics response records no instance identity')
  }
  if (!safeCount(raw.state_version) || !safeCount(raw.tick)) return fail('The metrics response has unreadable counters')
  const retained = readRetention(raw.retained)
  if (retained === null) return fail('The metrics response has an unreadable retained range')
  if (!Array.isArray(raw.samples)) return fail('The metrics response carries no sample list')
  const samples: MetricSample[] = []
  for (const entry of raw.samples) {
    const sample = readSample(entry)
    if (sample === null) return fail('The metrics response has an unreadable sample')
    const previous = samples.at(-1)
    if (previous !== undefined && sample.tick <= previous.tick) {
      return fail('The metrics response is not ascending by tick')
    }
    if (retained.fromTick !== null && retained.toTick !== null &&
      (sample.tick < retained.fromTick || sample.tick > retained.toTick)) {
      return fail('The metrics response carries a sample outside its own retained range')
    }
    samples.push(sample)
  }
  return {
    ok: true,
    value: {
      instanceId: raw.instance_id,
      stateVersion: raw.state_version,
      tick: raw.tick,
      retained,
      samples,
    },
  }
}

/**
 * The requested window: `size` ticks ending at `tick`, never before tick zero,
 * and never wider than the server's ring.
 */
export function metricWindow(tick: number, size: number = METRIC_WINDOW_TICKS): MetricWindow {
  if (!safeCount(tick)) throw new Error('tick must be a nonnegative safe integer')
  const width = Math.min(Math.max(size, 1), METRIC_MAX_SAMPLES)
  return { fromTick: Math.max(0, tick - width + 1), toTick: tick }
}

export interface MetricSeriesPoint {
  readonly tick: number
  readonly value: number | null
  /** False when the tick lies outside the server's retained range. */
  readonly retained: boolean
}

/** Reads one aggregate from a sample; `null` means unknown. */
export type MetricSelector = (sample: MetricSample) => number | null

/**
 * Project one aggregate over every tick of `window`. X is the tick, never wall
 * time: a tick outside retention is `retained: false` with no value (shown as
 * "not retained"), and a missing tick inside retention stays unknown.
 */
export function metricSeries(
  page: MetricPage,
  window: MetricWindow,
  select: MetricSelector,
): MetricSeriesPoint[] {
  if (!safeCount(window.fromTick) || !safeCount(window.toTick) || window.fromTick > window.toTick) {
    throw new Error('window must be an ascending nonnegative tick range')
  }
  if (window.toTick - window.fromTick + 1 > METRIC_MAX_SAMPLES) {
    throw new Error(`window must not exceed ${METRIC_MAX_SAMPLES} ticks`)
  }
  const byTick = new Map(page.samples.map((sample) => [sample.tick, sample]))
  const { fromTick, toTick } = page.retained
  const points: MetricSeriesPoint[] = []
  for (let tick = window.fromTick; tick <= window.toTick; tick += 1) {
    const retained = fromTick !== null && toTick !== null && tick >= fromTick && tick <= toTick
    const sample = retained ? byTick.get(tick) : undefined
    points.push({ tick, value: sample === undefined ? null : select(sample), retained })
  }
  return points
}

export function metricNeedMean(sample: MetricSample, need: string): number | null {
  const aggregate = sample.needs[need]
  if (aggregate === undefined || aggregate.sum === null || aggregate.count === 0) return null
  return aggregate.sum / aggregate.count
}

export function metricStockValue(
  sample: MetricSample,
  resource: number,
  bucket: 'available' | 'total',
): number | null {
  return sample.stocks[resource]?.[bucket] ?? null
}

export interface MetricReadState {
  readonly status: 'idle' | 'loading' | 'ready' | 'failed'
  readonly page: MetricPage | null
  readonly error: string | null
}

export function initialMetricRead(): MetricReadState {
  return { status: 'idle', page: null, error: null }
}

/** One read; a failure stays visible and never becomes an empty chart. */
export async function readMetrics(fetcher: MetricFetcher, query: MetricQuery): Promise<MetricReadState> {
  const result = await fetcher(query)
  if (!result.ok) return { status: 'failed', page: null, error: result.error }
  return { status: 'ready', page: result.value, error: null }
}
