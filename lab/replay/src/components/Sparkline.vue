<script setup lang="ts">
/**
 * A compact series chart drawn against ticks. A missing value breaks the line,
 * and the figure always carries a text alternative listing every recorded value
 * per tick, so the chart is never the only way to read the data.
 */
import { computed } from 'vue'

import { sparklinePoints, type SparkPoint } from '../model/charts'

const props = withDefaults(defineProps<{
  title: string
  points: readonly SparkPoint[]
  unit?: string
  /** Formats a value for text output; defaults to the raw number. */
  format?: (value: number) => string
}>(), { unit: '', format: undefined })

const geometry = computed(() => sparklinePoints(props.points))
const descriptionId = computed(() => `spark-desc-${props.title.replace(/\W+/g, '-').toLowerCase()}`)
const formatter = computed(() => props.format ?? ((value: number) => String(value)))
const empty = computed(() => geometry.value.knownCount === 0)

/** Multiple segments are drawn as separate paths so a gap stays a gap. */
const paths = computed(() => geometry.value.segments.map((segment) => segment.path))
/** Single-point segments cannot be stroked, so they are drawn as dots. */
const singles = computed(() =>
  geometry.value.segments.flatMap((segment) => (segment.points.length === 1 ? segment.points : [])),
)
</script>

<template>
  <figure class="spark" :data-state="empty ? 'unknown' : 'known'">
    <figcaption>
      <span class="spark__title">{{ title }}</span>
      <span v-if="unit" class="spark__unit mono">{{ unit }}</span>
    </figcaption>
    <svg v-if="!empty" class="spark__svg" role="img" :aria-describedby="descriptionId"
      :viewBox="`0 0 ${geometry.width} ${geometry.height}`" preserveAspectRatio="none">
      <title>{{ title }} per recorded tick</title>
      <path v-for="(path, index) in paths" :key="index" :d="path" class="spark__line" />
      <!-- An isolated value has no line, so it is marked explicitly. -->
      <circle v-for="(point, index) in singles" :key="`single-${index}`"
        :cx="point.x" :cy="point.y" r="2" class="spark__dot" />
      <line :x1="6" :x2="geometry.width - 6" :y1="geometry.height - 6" :y2="geometry.height - 6"
        class="spark__axis" />
    </svg>
    <p v-else class="spark__empty">Unknown — no value was recorded for this series.</p>
    <p :id="descriptionId" class="visually-hidden">
      Recorded values per tick, plotted on the tick axis:
      <template v-for="(point, index) in points" :key="point.tick">
        <span v-if="index > 0">; </span>
        tick {{ point.tick }}: {{ point.value === null ? 'unknown' : formatter(point.value) }}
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
.spark__empty { font-size: 0.78rem; color: var(--state-unknown); border: 1px dashed var(--state-unknown-line);
  border-radius: var(--radius-sm); padding: 0.4rem 0.55rem; }
</style>
