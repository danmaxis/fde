<script setup lang="ts">
/**
 * Overview tab: key-number tiles plus per-tick trends. Every number is a
 * recorded count or explicitly unknown; the trend series come from the server's
 * bounded per-tick ring, and their axis is the tick, because the snapshot
 * carries no wall clock.
 */
import { computed } from 'vue'

import Bar from './Bar.vue'
import Sparkline from './Sparkline.vue'
import StateChip from './StateChip.vue'
import { CALENDAR_NOT_RECORDED, clockText, readCalendar, readClock } from '../model/calendar'
import { formatQuantity } from '../model/quantity'
import { readOverviewTiles, stockAvailabilityBar } from '../model/liveOverview'
import {
  METRIC_WINDOW_TICKS,
  metricNeedMean,
  metricSeries,
  metricWindow,
  type MetricReadState,
  type MetricSeriesPoint,
} from '../model/metrics'
import { readNeedActivityHeatmap, readResourceFlows } from '../model/correlation'
import type { LiveSnapshot } from '../model/live'
import NeedActivityHeatmap from './NeedActivityHeatmap.vue'
import ResourceFlowBars from './ResourceFlowBars.vue'

const props = defineProps<{
  world: Record<string, unknown>
  events: readonly unknown[]
  quantityScale: number
  snapshot: LiveSnapshot
  commands: readonly unknown[]
  cursorTick: number | null
  /** The server's retained metric window; absent means it was not read yet. */
  metrics?: MetricReadState | null
}>()
const emit = defineEmits<{ 'select-tick': [tick: number | null] }>()

const tiles = computed(() => readOverviewTiles(props.world, props.events))
const heatmap = computed(() => readNeedActivityHeatmap(props.world, props.snapshot.tuning))
const flowWindow = computed(() => ({
  tickMin: Math.max(0, props.snapshot.tick - 50),
  tickMax: props.snapshot.tick,
}))
const flows = computed(() => readResourceFlows(props.world, flowWindow.value))
/** The snapshot's validated calendar, or null when the runtime recorded none. */
const clock = computed(() => readClock(props.snapshot.scenario, props.snapshot.tick))
const calendar = computed(() => readCalendar(props.snapshot.scenario))
const clockLabel = computed(() => (clock.value === null ? CALENDAR_NOT_RECORDED : clockText(clock.value)))

const tileList = computed(() => [
  tiles.value.population,
  tiles.value.independents,
  tiles.value.activeCrises,
  tiles.value.leaderlessInstitutions,
])

const readout = computed<MetricReadState>(() => props.metrics ?? { status: 'idle', page: null, error: null })
const metricPage = computed(() => readout.value.page)
const window = computed(() => metricWindow(props.snapshot.tick, METRIC_WINDOW_TICKS))

interface OverviewTrend {
  readonly key: string
  readonly title: string
  readonly unit: string
  readonly points: readonly MetricSeriesPoint[]
  readonly format?: (value: number) => string
}

const oneDecimal = (value: number): string => value.toFixed(1)

/**
 * The trends are the server's recorded aggregates, projected over the requested
 * window. A tick outside the server's retention keeps its place on the axis and
 * is named not retained; it is never drawn as a zero.
 */
const trends = computed<OverviewTrend[]>(() => {
  const page = metricPage.value
  if (page === null) return []
  const points = (select: Parameters<typeof metricSeries>[2]): MetricSeriesPoint[] =>
    metricSeries(page, window.value, select)
  return [
    { key: 'population', title: 'Population per tick', unit: 'people', points: points((sample) => sample.population) },
    { key: 'independents', title: 'Independents per tick', unit: 'people', points: points((sample) => sample.independents) },
    { key: 'active-crises', title: 'Active crises per tick', unit: 'cases', points: points((sample) => sample.activeCrises) },
    {
      key: 'leaderless', title: 'Institutions without a leader per tick', unit: 'institutions',
      points: points((sample) => sample.leaderlessInstitutions),
    },
    {
      key: 'mean-satiety', title: 'Mean satiety per tick', unit: 'need points', format: oneDecimal,
      points: points((sample) => metricNeedMean(sample, 'satiety')),
    },
  ]
})

/** Contiguous tick ranges, e.g. `[[0, 1], [9, 9]]` as "0–1" and "9". */
function rangeText(ticks: readonly number[]): string {
  const sorted = [...new Set(ticks)].sort((left, right) => left - right)
  const ranges: string[] = []
  let start: number | null = null
  let previous: number | null = null
  for (const tick of sorted) {
    if (start === null || previous === null) { start = tick; previous = tick; continue }
    if (tick === previous + 1) { previous = tick; continue }
    ranges.push(start === previous ? `${start}` : `${start}–${previous}`)
    start = tick
    previous = tick
  }
  if (start !== null && previous !== null) ranges.push(start === previous ? `${start}` : `${start}–${previous}`)
  return ranges.join(', ')
}

/** The notice naming what the server did not retain in this window. */
const retention = computed<string | null>(() => {
  const page = metricPage.value
  if (page === null) return null
  const outside = trends.value[0]?.points.filter((point) => !point.retained).map((point) => point.tick) ?? []
  if (page.retained.fromTick === null || page.retained.toTick === null) {
    return 'The server retains no tick of this session yet; every tick in the window is shown as not retained, never as zero.'
  }
  if (outside.length === 0) return null
  const range = rangeText(outside)
  const subject = outside.length === 1 ? `Tick ${range} is` : `Ticks ${range} are`
  const pronoun = outside.length === 1 ? 'it is' : 'they are'
  return `${subject} outside the server's retention `
    + `(retained ${page.retained.fromTick}–${page.retained.toTick}); ${pronoun} shown as not retained, never as zero.`
})

function stockTotalText(value: { kind: string, scaled?: number }): string {
  return value.kind === 'known' && typeof value.scaled === 'number'
    ? formatQuantity(value.scaled, props.quantityScale)
    : 'unknown'
}
</script>

<template>
  <div class="overview">
    <ul class="tiles" role="list" aria-label="Key numbers">
      <li v-for="tile in tileList" :key="tile.key" class="tile" :data-state="tile.state">
        <p class="tile__label">{{ tile.label }}</p>
        <p class="tile__value mono">
          <template v-if="tile.value !== null">{{ tile.value }}</template>
          <StateChip v-else state="unknown" />
        </p>
        <p class="tile__hint">{{ tile.hint }}</p>
      </li>
    </ul>

    <p v-for="note in tiles.notes" :key="note" class="unknown-note" role="status">{{ note }}</p>

    <section class="group" aria-labelledby="overview-stocks-heading">
      <h2 id="overview-stocks-heading">Aggregate stocks</h2>
      <p class="hint">
        Available, reserved, in transit and inaccessible stay separate: reserved stock is not
        available stock, and a resource with no readable balance is unknown, not zero.
      </p>
      <p v-if="tiles.stocks.length === 0" class="unknown-note">
        No readable balance is recorded, so aggregate stocks are unknown.
      </p>
      <table v-else class="stock-table">
        <caption class="visually-hidden">Aggregate recorded stock per resource and bucket</caption>
        <thead>
          <tr>
            <th scope="col">Resource</th>
            <th scope="col">Available</th>
            <th scope="col">Reserved</th>
            <th scope="col">In transit</th>
            <th scope="col">Inaccessible</th>
            <th scope="col">Total</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="stock in tiles.stocks" :key="stock.resourceId" :data-stock-resource="stock.resourceId">
            <th scope="row">{{ stock.resourceLabel }}</th>
            <td class="mono">{{ stockTotalText(stock.available) }}</td>
            <td class="mono">{{ stockTotalText(stock.reserved) }}</td>
            <td class="mono">{{ stockTotalText(stock.inTransit) }}</td>
            <td class="mono">{{ stockTotalText(stock.inaccessible) }}</td>
            <td class="mono">{{ stockTotalText(stock.total) }}</td>
          </tr>
        </tbody>
      </table>
      <div v-if="tiles.stocks.length > 0" class="stock-bars">
        <Bar v-for="stock in tiles.stocks" :key="stock.resourceId" :label="stock.resourceLabel"
          :value="stockAvailabilityBar(stock).value"
          :max="stockAvailabilityBar(stock).max"
          :text="`${stockTotalText(stock.available)} available · ${stockTotalText(stock.total)} total`" />
      </div>
    </section>

    <section class="group" aria-labelledby="overview-trends-heading">
      <h2 id="overview-trends-heading">Trends against ticks</h2>
      <p class="hint">
        Recorded per-tick aggregates from the server's bounded series, read-only. The axis is the
        tick, never wall time; a tick outside the server's retention is named not retained, and
        is never drawn as a zero.
      </p>
      <p class="hint" data-role="overview-clock">
        Current tick {{ snapshot.tick }}: {{ clockLabel }}. Day and hour are derived from the
        snapshot's calendar; without one they are not recorded, never assumed.
      </p>
      <p v-if="readout.status === 'failed'" class="unknown-note" role="status">
        The metric series could not be read ({{ readout.error ?? 'unknown error' }}). No trend is drawn.
      </p>
      <p v-else-if="metricPage === null" class="unknown-note" role="status">
        Reading the metric series from the server; no trend is drawn until it arrives.
      </p>
      <div v-else class="trends">
        <Sparkline v-for="trend in trends" :key="trend.key" :title="trend.title" :points="trend.points"
          :unit="trend.unit" :format="trend.format" :calendar="calendar" />
      </div>
      <p v-if="retention !== null" class="unknown-note" data-role="overview-retention" role="status">
        {{ retention }}
      </p>
    </section>

    <section class="group" aria-labelledby="overview-correlation-heading">
      <h2 id="overview-correlation-heading">Recorded relationships</h2>
      <p class="hint">
        These widgets explain recorded relationships. They never infer statistical correlation.
      </p>
      <NeedActivityHeatmap :heatmap="heatmap" />
      <ResourceFlowBars :flows="flows" :quantity-scale="quantityScale" @select-tick="emit('select-tick', $event)" />
    </section>
  </div>
</template>

<style scoped>
.overview { display: grid; gap: 1.1rem; }
.tiles {
  list-style: none;
  margin: 0;
  padding: 0;
  display: grid;
  gap: 0.7rem;
  grid-template-columns: repeat(auto-fit, minmax(min(12rem, 100%), 1fr));
}
.tile {
  display: grid;
  gap: 0.2rem;
  padding: 0.7rem 0.8rem;
  border: 1px solid var(--line);
  border-radius: var(--radius);
  background: var(--navy-800);
  min-width: 0;
}
.tile__label { font-size: 0.7rem; letter-spacing: 0.08em; text-transform: uppercase; color: var(--ink-muted); }
.tile__value { font-size: 1.55rem; font-weight: 620; line-height: 1.1; }
.tile__hint { font-size: 0.72rem; color: var(--ink-muted); }
.group { display: grid; gap: 0.5rem; border-top: 1px solid var(--line); padding-top: 0.8rem; }
h2 { font-size: 0.8rem; letter-spacing: 0.12em; text-transform: uppercase; color: var(--teal-300); }
.hint { font-size: 0.78rem; color: var(--ink-muted); }
.unknown-note { font-size: 0.8rem; color: var(--state-unknown); border-left: 2px solid var(--state-unknown-line); padding-left: 0.5rem; }
.stock-table { width: 100%; border-collapse: collapse; font-size: 0.8rem; }
.stock-table th, .stock-table td { text-align: left; padding: 0.3rem 0.5rem; border-bottom: 1px solid var(--line-soft); }
.stock-table thead th { font-size: 0.68rem; letter-spacing: 0.06em; text-transform: uppercase; color: var(--ink-muted); }
.stock-table td { text-align: right; }
.stock-bars { display: grid; gap: 0.35rem; }
.trends { display: grid; gap: 0.8rem; grid-template-columns: repeat(auto-fit, minmax(min(15rem, 100%), 1fr)); }
</style>
