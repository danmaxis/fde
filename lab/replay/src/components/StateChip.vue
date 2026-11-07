<script setup lang="ts">
/**
 * One state chip. The label, the `data-state` and a distinct glyph all carry the
 * meaning, so colour is never the only signal and no state renders as a bare
 * `0`. `text` is the already formatted value, if any.
 */
import { computed } from 'vue'

import { CHIP_GLYPHS, CHIP_LABELS, type ChipState } from '../model/stateChip'

const props = defineProps<{ state: ChipState; text?: string }>()

const glyph = computed(() => CHIP_GLYPHS[props.state])
const label = computed(() => CHIP_LABELS[props.state])
const shown = computed(() => props.text ?? (props.state === 'zero' ? '0' : ''))
/** One accessible sentence: the value first, then what its state means. */
const description = computed(() =>
  shown.value.length > 0 ? `${shown.value}, ${label.value.toLowerCase()}` : label.value,
)
</script>

<template>
  <span class="chip" :data-state="state" :data-glyph="glyph" :aria-label="description">
    <span class="chip__glyph" aria-hidden="true">{{ glyph }}</span>
    <span v-if="shown" class="chip__value mono">{{ shown }}</span>
    <span class="chip__label" aria-hidden="true">{{ label }}</span>
  </span>
</template>

<style scoped>
.chip {
  display: inline-flex;
  align-items: baseline;
  gap: 0.28rem;
  padding: 0.05rem 0.45rem;
  border: 1px solid var(--line);
  border-radius: 999px;
  font-size: 0.74rem;
  line-height: 1.5;
  background: var(--surface-panel);
  color: var(--ink-soft);
  white-space: nowrap;
}

.chip__glyph {
  font-family: var(--mono);
}

.chip__value {
  color: var(--ink);
  font-weight: 600;
}

.chip__label {
  color: var(--ink-muted);
}

.chip[data-state='zero'] {
  border-color: var(--state-zero-line);
  color: var(--state-zero);
}

.chip[data-state='zero'] .chip__label {
  color: var(--state-zero);
}

.chip[data-state='unknown'] {
  border-style: dashed;
  border-color: var(--state-unknown-line);
  color: var(--state-unknown);
}

.chip[data-state='unknown'] .chip__label {
  color: var(--state-unknown);
}

.chip[data-state='unsupported'],
.chip[data-state='unavailable'] {
  border-color: var(--state-blocked-line);
  color: var(--state-blocked);
}

.chip[data-state='unsupported'] .chip__label,
.chip[data-state='unavailable'] .chip__label {
  color: var(--state-blocked);
}

.chip[data-state='stale'] {
  border-color: var(--state-stale-line);
  color: var(--state-stale);
}

.chip[data-state='stale'] .chip__label {
  color: var(--state-stale);
}
</style>
