<script setup lang="ts">
/**
 * The Runtime menu: speed presets live on the bar, but the destructive reset
 * keeps its own disclosure and its existing confirmation. The parent owns the
 * values and the submitted fields; this component never sends anything itself.
 */
import { ref, watch } from 'vue'

import { LAB_KINDS } from '../model/hostCommands'

const props = withDefaults(defineProps<{
  canControl: boolean
  seed: string
  population: string
  kind: string
  open?: boolean
  confirming?: boolean
}>(), { open: false, confirming: false })
const emit = defineEmits<{
  'update:seed': [value: string]
  'update:population': [value: string]
  'update:kind': [value: string]
  'update:open': [value: boolean]
  'update:confirming': [value: boolean]
  confirm: []
}>()

const expanded = ref(props.open)
watch(() => props.open, (value) => { expanded.value = value })
const confirming = ref(props.confirming)
watch(() => props.confirming, (value) => { confirming.value = value })

function toggle(): void {
  expanded.value = !expanded.value
  emit('update:open', expanded.value)
  if (!expanded.value) {
    confirming.value = false
    emit('update:confirming', false)
  }
}

function ask(): void {
  confirming.value = true
  emit('update:confirming', true)
}

function cancel(): void {
  confirming.value = false
  emit('update:confirming', false)
}
</script>

<template>
  <section aria-labelledby="runtime-title" class="runtime">
    <h2 id="runtime-title">Runtime</h2>
    <button type="button" :aria-expanded="expanded" aria-controls="runtime-body" @click="toggle">
      Runtime options {{ expanded ? '▾' : '▸' }}
    </button>
    <div v-if="expanded" id="runtime-body" class="runtime__body">
      <p class="runtime__hint">
        A reset establishes a new instance at tick zero. Playback and the map do not change it.
      </p>
      <div class="runtime__fields">
        <label>Reset seed (0–4294967295)
          <input :value="seed" type="number" min="0" max="4294967295" step="1"
            :disabled="!canControl" @input="emit('update:seed', ($event.target as HTMLInputElement).value)">
        </label>
        <label>Reset population
          <input :value="population" type="number" min="1" step="1"
            :disabled="!canControl" @input="emit('update:population', ($event.target as HTMLInputElement).value)">
        </label>
        <label>Reset laboratory kind
          <select :value="kind" :disabled="!canControl"
            @change="emit('update:kind', ($event.target as HTMLSelectElement).value)">
            <option value="">Keep current</option>
            <option v-for="entry in LAB_KINDS" :key="entry" :value="entry">{{ entry }}</option>
          </select>
        </label>
        <button type="button" :disabled="!canControl" @click="ask">Reset…</button>
      </div>

      <div v-if="confirming" class="runtime__confirm" role="group" aria-label="Confirm destructive reset">
        <p>
          Discard the current runtime and restart the laboratory{{ kind ? ` as ${kind}` : '' }}
          with seed {{ seed }} and {{ population }} people? This is not a replay seek.
        </p>
        <button type="button" :disabled="!canControl" @click="emit('confirm')">Confirm reset</button>
        <button type="button" @click="cancel">Cancel</button>
      </div>
    </div>
  </section>
</template>

<style scoped>
.runtime { display: grid; gap: 0.5rem; }
.runtime__body { display: grid; gap: 0.6rem; }
.runtime__fields { display: flex; flex-wrap: wrap; gap: 0.6rem; align-items: end; }
.runtime__hint { font-size: 0.8rem; color: var(--ink-muted); }
label { display: inline-flex; flex-direction: column; gap: 0.25rem; }
.runtime__confirm {
  display: grid;
  gap: 0.5rem;
  padding: 0.7rem;
  border: 1px solid var(--amber-400);
  border-radius: var(--radius);
  color: var(--amber-300);
}
button, input, select { font: inherit; color: var(--ink); background: var(--navy-750);
  border: 1px solid var(--line); border-radius: var(--radius-sm); padding: 0.35rem 0.6rem; }
button { cursor: pointer; }
button:disabled { cursor: not-allowed; opacity: 0.5; }
</style>
