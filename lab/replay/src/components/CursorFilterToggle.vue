<script setup lang="ts">
/**
 * The shared "Only records at cursor" switch used by Economy, Institutions and
 * Events. It is presentation-only: the parent keeps the state in the URL hash
 * and the panels filter their own rows before pagination. The switch is unusable
 * without a cursor, and its hint says exactly what it does to unknown-tick
 * records and to current-state fields.
 */
import { computed } from 'vue'

const props = defineProps<{
  modelValue: boolean
  cursor: number | null
  /** The returned-window boundary notice, when the cursor predates the window. */
  cursorNotice?: string | null
}>()
const emit = defineEmits<{ 'update:modelValue': [value: boolean] }>()

const checked = computed(() => props.cursor !== null && props.modelValue)
const hint = computed(() => {
  if (props.cursor === null) {
    return 'No tick cursor is set; choose a tick first. Clearing the cursor turns this filter off.'
  }
  // A cursor the window cannot cover would hide every tick-stamped row, which
  // reads as zero. Say the boundary instead of promising a filter it cannot honour.
  if (props.cursorNotice) return props.cursorNotice
  return `Tick ${props.cursor} · records with an unknown tick are hidden and counted; current-state fields stay at the latest snapshot.`
})

function change(event: Event): void {
  emit('update:modelValue', (event.target as HTMLInputElement).checked)
}
</script>

<template>
  <label class="cursor-filter">
    <input type="checkbox" aria-label="Only records at cursor" :checked="checked"
      :disabled="cursor === null" @change="change">
    <span class="cursor-filter__label">Only records at cursor</span>
    <span class="cursor-filter__hint">{{ hint }}</span>
  </label>
</template>

<style scoped>
.cursor-filter {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.35rem 0.6rem;
  padding: 0.4rem 0.6rem;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--surface-panel);
}
.cursor-filter input[type='checkbox'] { accent-color: var(--teal-400); }
.cursor-filter__label { font-size: 0.8rem; font-weight: 620; color: var(--ink); }
.cursor-filter__hint { font-size: 0.72rem; color: var(--ink-muted); }
</style>
