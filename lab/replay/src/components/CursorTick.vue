<script setup lang="ts">
/**
 * One tick label shared by the cursor-aware panels. A recorded tick is a button
 * that sets the presentation-only cursor; an unknown tick stays plain text and is
 * never marked. "at cursor" is visible text, not colour alone.
 */
import { computed } from 'vue'

import { isAtCursor } from '../model/tickCursor'

const props = defineProps<{
  tick: number | null
  cursorTick?: number | null
  /** Optional visible text before the tick label, kept inside the button. */
  prefix?: string
}>()
const emit = defineEmits<{ 'select-tick': [tick: number | null] }>()

const atCursor = computed(() => isAtCursor(props.tick, props.cursorTick ?? null))
</script>

<template>
  <span class="cursor-tick">
    <button v-if="tick !== null" type="button" class="tick-button" :data-cursor="atCursor" @click="emit('select-tick', tick)">{{ prefix ?? '' }}tick {{ tick }}</button>
    <span v-else class="cursor-tick__unknown">tick unknown</span>
    <span v-if="atCursor" class="at-cursor">at cursor</span>
  </span>
</template>

<style scoped>
.cursor-tick { display: inline-flex; flex-wrap: wrap; align-items: baseline; gap: 0.3rem; }
.tick-button {
  font: inherit;
  font-size: 0.72rem;
  padding: 0.05rem 0.35rem;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--navy-750);
  color: var(--teal-300);
  cursor: pointer;
}
.tick-button[data-cursor='true'] { border-color: var(--teal-400); }
.cursor-tick__unknown { font-size: 0.72rem; color: var(--ink-muted); }
.at-cursor {
  font-size: 0.63rem;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  padding: 0.03rem 0.32rem;
  border-radius: 999px;
  border: 1px dashed var(--teal-400);
  color: var(--teal-300);
  font-weight: 600;
}
</style>
