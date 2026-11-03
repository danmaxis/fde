<script setup lang="ts">
/**
 * A labelled value-against-maximum bar. The track always begins at zero, the
 * number is printed next to it, and an unknown value renders as an unknown note
 * instead of an empty (which would read as zero). Colour is decorative only: the
 * label and the number carry the meaning.
 */
import { computed } from 'vue'

import { barGeometry } from '../model/charts'

const props = withDefaults(defineProps<{
  label: string
  /** Numeric value; null/undefined means unknown, not zero. */
  value: number | null | undefined
  /** Scale maximum; a non-positive maximum is unsupported. */
  max: number | null | undefined
  /** Formatted value text, e.g. `47 / 100`. */
  text?: string
  /** Optional unit appended to the accessible sentence. */
  unit?: string
  /** Compact layout for table cells. */
  compact?: boolean
}>(), { text: undefined, unit: '', compact: false })

const geometry = computed(() => barGeometry(props.value, props.max))
const text = computed(() => props.text ?? (props.value === null || props.value === undefined
  ? 'Unknown'
  : `${props.value} / ${props.max ?? 'unknown'}`))
const description = computed(() => `${props.label}: ${text.value}${props.unit ? ` ${props.unit}` : ''}`)
</script>

<template>
  <div class="bar" :class="{ 'bar--compact': compact, 'bar--unknown': geometry.state !== 'known' }"
    role="img" :aria-label="description" :data-state="geometry.state">
    <span v-if="!compact" class="bar__label">{{ label }}</span>
    <span class="bar__track" :data-zero="geometry.zero">
      <span v-if="geometry.ratio !== null" class="bar__fill" :data-ratio="geometry.ratio"
        :style="{ width: `${geometry.ratio}%` }"></span>
      <span v-else class="bar__missing">no bar — {{ geometry.state === 'unknown' ? 'value unknown' : 'maximum unsupported' }}</span>
    </span>
    <span class="bar__value mono">{{ text }}</span>
  </div>
</template>

<style scoped>
.bar {
  display: grid;
  grid-template-columns: minmax(4.5rem, 8rem) minmax(3rem, 1fr) auto;
  align-items: center;
  gap: 0.5rem;
  font-size: 0.82rem;
}

.bar--compact {
  grid-template-columns: minmax(2.5rem, 1fr) auto;
}

.bar__label {
  color: var(--ink-muted);
  font-size: 0.74rem;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}

.bar__track {
  position: relative;
  display: block;
  height: 0.62rem;
  border-radius: 999px;
  background: var(--track-bg);
  border: 1px inset var(--line-soft);
  overflow: hidden;
}

.bar__fill {
  display: block;
  height: 100%;
  background: var(--series-1);
  border-radius: 999px;
}

.bar--unknown .bar__track {
  background: transparent;
  border: 1px dashed var(--state-unknown-line);
}

.bar__missing {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  padding-inline: 0.4rem;
  font-size: 0.66rem;
  color: var(--state-unknown);
  white-space: nowrap;
}

.bar__value {
  color: var(--ink);
  font-size: 0.78rem;
  white-space: nowrap;
}
</style>
