<script setup lang="ts">
/**
 * Overview tab: key-number tiles plus per-tick trends. Every number is a
 * recorded count or explicitly unknown; the series axis is ticks, because the
 * snapshot carries no wall clock.
 */
import { computed } from 'vue'

import Bar from './Bar.vue'
import Sparkline from './Sparkline.vue'
import StateChip from './StateChip.vue'
import { CALENDAR_NOT_RECORDED, clockText, readClock } from '../model/calendar'
import { formatQuantity } from '../model/quantity'
import { readOverviewTiles, readTickSeries, stockAvailabilityBar } from '../model/liveOverview'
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
}>()
const emit = defineEmits<{ 'select-tick': [tick: number | null] }>()

const tiles = computed(() => readOverviewTiles(props.world, props.events))
const heatmap = computed(() => readNeedActivityHeatmap(props.world, props.snapshot.tuning))
const flowWindow = computed(() => ({
  tickMin: Math.max(0, props.snapshot.tick - 50),
  tickMax: props.snapshot.tick,
}))
const flows = computed(() => readResourceFlows(props.world, flowWindow.value))
const shortages = computed(() => readTickSeries(props.events, 'production_blocked'))
const decisions = computed(() => readTickSeries(props.events, 'decision'))
/** The snapshot's validated calendar, or null when the runtime recorded none. */
const clock = computed(() => readClock(props.snapshot.scenario, props.snapshot.tick))
const clockLabel = computed(() => (clock.value === null ? CALENDAR_NOT_RECORDED : clockText(clock.value)))

const tileList = computed(() => [
  tiles.value.population,
  tiles.value.independents,
  tiles.value.activeCrises,
  tiles.value.leaderlessInstitutions,
])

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
        Counts of recorded events per tick in the returned window. The axis is the tick, never
        wall time, and a tick with no such event is a recorded zero inside the window.
      </p>
      <p class="hint" data-role="overview-clock">
        Current tick {{ snapshot.tick }}: {{ clockLabel }}. Day and hour are derived from the
        snapshot's calendar; without one they are not recorded, never assumed.
      </p>
      <div class="trends">
        <Sparkline title="Production blocks per tick" :points="shortages.points" unit="blocks" />
        <Sparkline title="Decisions per tick" :points="decisions.points" unit="decisions" />
      </div>
      <p v-if="!shortages.known && !decisions.known" class="unknown-note">
        The returned window records neither production blocks nor decisions, so no trend is drawn.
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
