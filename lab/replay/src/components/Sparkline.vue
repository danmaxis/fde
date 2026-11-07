<script setup lang="ts">
/**
 * A compact series chart drawn against ticks. A missing value breaks the line,
 * every point carries its own tick and calendar tooltip, and the figure always
 * carries a text alternative listing every recorded value per tick, so the chart
 * is never the only way to read the data.
 */
import { computed, ref } from 'vue'

import { tickClockText, type LabCalendar } from '../model/calendar'
import { sparklinePoints, type SparkPoint } from '../model/charts'

const props = withDefaults(defineProps<{
  title: string
  points: readonly SparkPoint[]
  unit?: string
  /** Formats a value for text output; defaults to the raw number. */
  format?: (value: number) => string
  /**
   * Optional validated calendar. A point label without one names the clock as
   * not recorded instead of guessing a day length.
   */
  calendar?: LabCalendar | null
}>(), { unit: '', format: undefined, calendar: null })

const geometry = computed(() => sparklinePoints(props.points))
const descriptionId = computed(() => `spark-desc-${props.title.replace(/\W+/g, '-').toLowerCase()}`)
const formatter = computed(() => props.format ?? ((value: number) => String(value)))
const retained = computed(() => props.points.filter((point) => point.retained !== false))
const empty = computed(() => geometry.value.knownCount === 0)
/** No plotted value and no retained tick: the server held no sample here. */
const nothingRetained = computed(() => empty.value && props.points.length > 0 && retained.value.length === 0)

/** Multiple segments are drawn as separate paths so a gap stays a gap. */
const paths = computed(() => geometry.value.segments.map((segment) => segment.path))
/** Single-point segments cannot be stroked, so they are drawn as dots. */
const singles = computed(() =>
  geometry.value.segments.flatMap((segment) => (segment.points.length === 1 ? segment.points : [])),
)

const hovered = ref<{ text: string; percent: number } | null>(null)

/** Keep the tooltip inside the figure at either edge of the plot. */
const tooltipStyle = computed(() => {
  const percent = hovered.value?.percent ?? 0
  const translate = percent < 15 ? '0' : percent > 85 ? '-100%' : '-50%'
  return { left: `${percent}%`, transform: `translateX(${translate})` }
})

/**
 * One point's label: the tick, its day/hour from the recorded calendar, and the
 * value. Outside retention the point says so and never names a value.
 */
function pointLabel(tick: number, value: number | null, isRetained: boolean): string {
  if (!isRetained) return `tick ${tick} · not retained`
  const clock = tickClockText(props.calendar ?? null, tick)
  const text = value === null ? 'unknown' : formatter.value(value)
  return `tick ${tick} · ${clock}: ${text}`
}

function hover(tick: number, value: number | null, isRetained: boolean, x: number): void {
  hovered.value = {
    text: pointLabel(tick, value, isRetained),
    percent: geometry.value.width === 0 ? 0 : Math.min(96, Math.max(0, (x / geometry.value.width) * 100)),
  }
}
</script>

<template>
  <figure class="spark" :data-state="nothingRetained ? 'not-retained' : empty ? 'unknown' : 'known'">
    <figcaption>
      <span class="spark__title">{{ title }}</span>
      <span v-if="unit" class="spark__unit mono">{{ unit }}</span>
    </figcaption>
    <div class="spark__plot">
      <svg v-if="!empty" class="spark__svg" role="img" :aria-describedby="descriptionId"
        :viewBox="`0 0 ${geometry.width} ${geometry.height}`" preserveAspectRatio="none">
        <title>{{ title }} per recorded tick</title>
        <path v-for="(path, index) in paths" :key="index" :d="path" class="spark__line" />
        <!-- An isolated value has no line, so it is marked explicitly. -->
        <circle v-for="(point, index) in singles" :key="`single-${index}`"
          :cx="point.x" :cy="point.y" r="2" class="spark__dot" />
        <line :x1="6" :x2="geometry.width - 6" :y1="geometry.height - 6" :y2="geometry.height - 6"
          class="spark__axis" />
        <!-- Every recorded value is a labelled hover/focus target. -->
        <circle v-for="point in geometry.points" :key="`value-${point.tick}`" :cx="point.x" :cy="point.y"
          r="5" class="spark__hit" tabindex="0" :aria-label="pointLabel(point.tick, point.value, point.retained)"
          @mouseenter="hover(point.tick, point.value, point.retained, point.x)"
          @mouseleave="hovered = null" @focus="hover(point.tick, point.value, point.retained, point.x)"
          @blur="hovered = null">
          <title>{{ pointLabel(point.tick, point.value, point.retained) }}</title>
        </circle>
        <!-- A gap keeps its tick: unknown inside retention, or not retained. -->
        <circle v-for="gap in geometry.gaps" :key="`gap-${gap.tick}`" :cx="gap.x" :cy="geometry.height - 6"
          r="3" class="spark__gap" :data-retained="gap.retained" tabindex="0"
          :aria-label="pointLabel(gap.tick, null, gap.retained)"
          @mouseenter="hover(gap.tick, null, gap.retained, gap.x)"
          @mouseleave="hovered = null" @focus="hover(gap.tick, null, gap.retained, gap.x)"
          @blur="hovered = null">
          <title>{{ pointLabel(gap.tick, null, gap.retained) }}</title>
        </circle>
      </svg>
      <p v-else-if="nothingRetained" class="spark__empty" data-role="spark-not-retained">
        Not retained — the server holds no sample for any tick in this window.
      </p>
      <p v-else class="spark__empty">Unknown — no value was recorded for this series.</p>
      <p v-if="hovered !== null" class="spark__tip mono" role="tooltip" data-role="spark-tooltip"
        :style="tooltipStyle">{{ hovered.text }}</p>
    </div>
    <p :id="descriptionId" class="visually-hidden">
      Recorded values per tick, plotted on the tick axis:
      <template v-for="(point, index) in points" :key="point.tick">
        <span v-if="index > 0">; </span>
        tick {{ point.tick }}: {{ point.value === null ? (point.retained === false ? 'not retained' : 'unknown') : formatter(point.value) }}
      </template>
      <template v-if="points.length === 0">no tick was recorded.</template>
    </p>
  </figure>
</template>

<style scoped>
.spark { margin: 0; display: grid; gap: 0.25rem; min-width: 0; }
figcaption { display: flex; align-items: baseline; justify-content: space-between; gap: 0.5rem; }
.spark__title { font-size: 0.74rem; letter-spacing: 0.08em; text-transform: uppercase; color: var(--ink-muted); }
.spark__unit { font-size: 0.68rem; color: var(--teal-300); }
.spark__plot { position: relative; }
.spark__svg { width: 100%; height: 56px; display: block; }
.spark__line {
  fill: none;
  stroke: var(--series-1);
  stroke-width: 1.6;
  stroke-linejoin: round;
  stroke-linecap: round;
  vector-effect: non-scaling-stroke;
}
.spark__axis { stroke: var(--line); stroke-width: 1; vector-effect: non-scaling-stroke; }
.spark__dot { fill: var(--series-1); }
/* A transparent hit target: the visible point is the line/dot itself. */
.spark__hit { fill: transparent; pointer-events: all; cursor: crosshair; }
.spark__gap { fill: var(--surface-page); pointer-events: all; stroke: var(--state-unknown-line); stroke-width: 1.2; cursor: help; }
.spark__gap[data-retained='false'] { stroke: var(--state-stale-line); stroke-dasharray: 2 2; }
.spark__tip {
  position: absolute;
  bottom: 0.1rem;
  transform: translateX(-50%);
  padding: 0.2rem 0.4rem;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--surface-overlay);
  color: var(--ink);
  font-size: 0.68rem;
  white-space: nowrap;
  pointer-events: none;
  z-index: 2;
}
.spark__empty { font-size: 0.78rem; color: var(--state-unknown); border: 1px dashed var(--state-unknown-line);
  border-radius: var(--radius-sm); padding: 0.4rem 0.55rem; }
</style>
