<script setup lang="ts">
/**
 * Map tab: the laboratory tile map is the main element and a side inspector
 * shows the selected person. Fact, perception and intention are labelled
 * separately (doc 09 §6) because the snapshot records them separately.
 */
import { computed, ref } from 'vue'

import LabTileMap from './LabTileMap.vue'
import PersonInspector from './PersonInspector.vue'
import { isRecord } from '../model/live'
import { readPersonInspector } from '../model/personInspector'
import type { TileWorld } from '../model/tileWorld'

const props = defineProps<{
  map: TileWorld | undefined
  mapError: string | undefined
  world: Record<string, unknown>
  events: readonly unknown[]
  quantityScale: number
  instanceId: string
  selectedPerson: number | null
  cursorTick: number | null
}>()
const emit = defineEmits<{ 'select-person': [id: number | null] }>()

const inspector = computed(() => readPersonInspector(props.world, props.selectedPerson, props.events))
const people = computed(() => {
  const record = isRecord(props.world.people) ? props.world.people : {}
  return Object.keys(record).filter((key) => /^\d+$/.test(key)).map(Number).sort((left, right) => left - right)
})
const pick = ref('')
</script>

<template>
  <div class="map-tab">
    <div class="map-tab__main">
      <LabTileMap v-if="map" :key="instanceId" :map="map" :world="world" />
      <p v-else-if="mapError" role="alert">Laboratory map unavailable: {{ mapError }}</p>
      <p v-else class="map-tab__none">
        This snapshot records no map. A map unavailable state is normal for a compatible
        adapter; nothing is invented to fill it.
      </p>
    </div>

    <aside class="map-tab__side" aria-label="Inspector">
      <h2 id="map-inspector-heading">Inspector</h2>
      <label>Inspect person
        <select :value="selectedPerson === null ? '' : String(selectedPerson)"
          @change="emit('select-person', ($event.target as HTMLSelectElement).value === ''
            ? null : Number(($event.target as HTMLSelectElement).value))">
          <option value="">Nothing selected</option>
          <option v-for="id in people" :key="id" :value="String(id)">Person {{ id }}</option>
        </select>
      </label>
      <PersonInspector :view="inspector" :quantity-scale="quantityScale" :cursor-tick="cursorTick" />
    </aside>
  </div>
</template>

<style scoped>
.map-tab {
  display: grid;
  gap: 1rem;
  grid-template-columns: minmax(0, 1fr);
}

@media (min-width: 1000px) {
  .map-tab { grid-template-columns: minmax(0, 2.1fr) minmax(19rem, 1fr); align-items: start; }
  .map-tab__side { position: sticky; top: 6rem; }
}

.map-tab__main { min-width: 0; }
.map-tab__side { display: grid; gap: 0.6rem; min-width: 0; }
.map-tab__side h2 { font-size: 0.78rem; letter-spacing: 0.12em; text-transform: uppercase; color: var(--teal-300); }
.map-tab__none { color: var(--state-unknown); border: 1px dashed var(--state-unknown-line);
  border-radius: var(--radius-sm); padding: 0.7rem; }
label { display: inline-flex; flex-direction: column; gap: 0.25rem; font-size: 0.8rem; }
select { font: inherit; color: var(--ink); background: var(--navy-750); border: 1px solid var(--line);
  border-radius: var(--radius-sm); padding: 0.35rem 0.55rem; }
</style>
