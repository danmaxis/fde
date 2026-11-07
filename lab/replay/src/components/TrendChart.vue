<script setup lang="ts">
import { computed } from 'vue'

import { tickClockText, type LabCalendar } from '../model/calendar'
import { formatQuantity } from '../model/quantity'
import type { TrendSeries } from '../model/projections'

const props = defineProps<{
  series: TrendSeries
  title: string
  scale: number
  /** Optional id suffix so multiple charts get unique aria ids. */
  chartKey: string
  /**
   * Optional validated calendar. The replay document records ticks only, so a
   * chart without one names the clock as not recorded instead of guessing.
   */
  calendar?: LabCalendar | null
}>()

const WIDTH = 260
const HEIGHT = 64
const PAD_X = 4
const PAD_Y = 8

interface Point {
  x: number
  y: number
  value: number
  frameId: string
  tick: number
}

const knownPoints = computed<Point[]>(() => {
  const points = props.series.points
  const values = points.flatMap((point) => (point.value === null ? [] : [point.value]))
  if (values.length === 0) return []

  const max = Math.max(...values)
  const min = Math.min(...values, 0)
  const span = max - min === 0 ? 1 : max - min
  const stepX = points.length > 1 ? (WIDTH - PAD_X * 2) / (points.length - 1) : 0

  return points.flatMap((point, index) => {
    if (point.value === null) return []
    const x = PAD_X + stepX * index
    const ratio = (point.value - min) / span
    const y = HEIGHT - PAD_Y - ratio * (HEIGHT - PAD_Y * 2)
    return [{ x, y, value: point.value, frameId: point.frameId, tick: point.tick }]
  })
})

/**
 * Break the polyline wherever the export has no value: a gap must look like a
 * gap, not like a line through a fabricated zero.
 */
const segments = computed<Point[][]>(() => {
  const result: Point[][] = []
  let current: Point[] = []
  const points = props.series.points
  const values = points.flatMap((point) => (point.value === null ? [] : [point.value]))
  if (values.length === 0) return []
  const max = Math.max(...values)
  const min = Math.min(...values, 0)
  const span = max - min === 0 ? 1 : max - min
  const stepX = points.length > 1 ? (WIDTH - PAD_X * 2) / (points.length - 1) : 0

  points.forEach((point, index) => {
    if (point.value === null) {
      if (current.length > 1) result.push(current)
      current = []
      return
    }
    const x = PAD_X + stepX * index
    const ratio = (point.value - min) / span
    const y = HEIGHT - PAD_Y - ratio * (HEIGHT - PAD_Y * 2)
    current.push({ x, y, value: point.value, frameId: point.frameId, tick: point.tick })
  })
  if (current.length > 1) result.push(current)
  return result
})

const pathData = computed(() =>
  segments.value
    .map((segment) =>
      segment.map((point, index) => `${index === 0 ? 'M' : 'L'}${point.x.toFixed(2)} ${point.y.toFixed(2)}`).join(' '),
    )
    .join(' '),
)

const summary = computed(() => {
  if (!props.series.known) return 'No recorded values in this export'
  const values = props.series.points.flatMap((point) => (point.value === null ? [] : [point.value]))
  const last = values.at(-1)
  return last === undefined
    ? 'No recorded values'
    : `Latest ${formatQuantity(last, props.scale)} ${props.series.unit}`
})

const descriptionId = computed(() => `chart-desc-${props.chartKey}`)

/** One tooltip clock label; a missing calendar is stated, never fabricated. */
function pointClock(tick: number): string {
  return tickClockText(props.calendar ?? null, tick)
}
</script>

<template>
  <figure class="chart">
    <figcaption>
      <span class="chart__title">{{ title }}</span>
      <span class="chart__unit">{{ series.unit }}</span>
    </figcaption>

    <p class="chart__summary">{{ summary }}</p>

    <svg
      v-if="series.known"
      class="chart__svg"
      :viewBox="`0 0 ${WIDTH} ${HEIGHT}`"
      role="img"
      :aria-describedby="descriptionId"
      preserveAspectRatio="none"
    >
      <title>{{ title }} across recorded frames</title>
      <line
        :x1="PAD_X"
        :x2="WIDTH - PAD_X"
        :y1="HEIGHT - PAD_Y"
        :y2="HEIGHT - PAD_Y"
        class="axis"
      />
      <path v-if="pathData.length > 0" :d="pathData" class="line" />
      <circle
        v-for="point in knownPoints"
        :key="point.frameId"
        :cx="point.x"
        :cy="point.y"
        r="2"
        class="dot"
      >
        <title>frame {{ point.frameId }} at tick {{ point.tick }} · {{ pointClock(point.tick) }}: {{ formatQuantity(point.value, scale) }}</title>
      </circle>
    </svg>
    <p v-else class="chart__empty">Unknown — the export records no readable value.</p>

    <p :id="descriptionId" class="visually-hidden">
      Values per recorded frame:
      <template v-for="(point, index) in series.points" :key="point.frameId">
        <span v-if="index > 0">; </span>
        frame {{ point.frameId }} at tick {{ point.tick }} ({{ pointClock(point.tick) }}):
        {{ point.value === null ? 'unknown' : formatQuantity(point.value, scale) }}
      </template>
    </p>
  </figure>
</template>

<style scoped>
.chart {
  margin: 0;
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
  min-width: 0;
}

figcaption {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 0.5rem;
}

.chart__title {
  font-size: 0.74rem;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-muted);
}

.chart__unit {
  font-family: var(--mono);
  font-size: 0.68rem;
  color: var(--teal-300);
}

.chart__summary {
  font-family: var(--mono);
  font-size: 0.86rem;
  color: var(--ink);
}

.chart__svg {
  width: 100%;
  height: 64px;
  overflow: visible;
}

.axis {
  stroke: var(--line);
  stroke-width: 1;
}

.line {
  fill: none;
  stroke: var(--teal-400);
  stroke-width: 1.6;
  stroke-linejoin: round;
  stroke-linecap: round;
  vector-effect: non-scaling-stroke;
}

.dot {
  fill: var(--amber-400);
}

.chart__empty {
  font-size: 0.8rem;
  color: var(--amber-300);
  border: 1px dashed var(--amber-400);
  border-radius: var(--radius-sm);
  padding: 0.5rem 0.6rem;
}
</style>
