<script setup lang="ts">
/**
 * Map tab: the laboratory tile map is the main element and a side inspector
 * shows the selected person or tile. Fact, perception and intention are
 * labelled separately (doc 09 §6) because the snapshot records them separately.
 *
 * A map click emits a `SelectionIntent`; this panel and the shell only decide
 * which projection to show. The map itself can never submit a command.
 */
import { computed, onMounted, ref, watch } from 'vue'

import LabTileMap from './LabTileMap.vue'
import PersonInspector from './PersonInspector.vue'
import TileInspector from './TileInspector.vue'
import { isRecord } from '../model/live'
import {
  focusRegionForPerson,
  focusRegionForTile,
  formatTile,
  parseTile,
  readTileInspector,
  selectionIntentForPerson,
  selectionIntentForTile,
  type MapSelection,
  type SelectionIntent,
} from '../model/mapSelection'
import { readPersonInspector } from '../model/personInspector'
import type { LocalFetcher, LocalTerrainState } from '../model/localMap'
import {
  localPositionText,
  type LocalPositionsFetcher,
  type LocalPositionsState,
} from '../model/localPositions'
import {
  initialPersonHistory,
  loadPersonHistory,
  newestEventId,
  type EventFetcher,
  type PersonHistoryState,
} from '../model/eventTimelineHistory'
import type { TileWorld } from '../model/tileWorld'

const props = defineProps<{
  map: TileWorld | undefined
  mapError: string | undefined
  world: Record<string, unknown>
  events: readonly unknown[]
  quantityScale: number
  instanceId: string
  selectedPerson: number | null
  selectedTile: MapSelection['tile']
  cursorTick: number | null
  /** Read-only pager for the person's retained history; absent disables it. */
  loadEvents?: EventFetcher
  /** Read-only on-demand local grid; absent means a replay with none recorded. */
  loadLocal?: LocalFetcher
  /** Read-only derived local positions; absent means a replay with none recorded. */
  loadPositions?: LocalPositionsFetcher
  /** The committed tick, so a live quadrant can follow the snapshot. */
  currentTick?: number
  /** Whether the runtime is running; paths then tween during the tick interval. */
  running?: boolean
  speedTicksPerSecond?: number
}>()
const emit = defineEmits<{ intent: [SelectionIntent] }>()

/** The quadrant publishes the grid it painted; the inspector reads the same facts. */
const localState = ref<LocalTerrainState | null>(null)
/** The quadrant publishes the positions page it drew; the inspector reads it too. */
const positionsState = ref<LocalPositionsState | null>(null)

const selection = computed<MapSelection>(() => ({ person: props.selectedPerson, tile: props.selectedTile }))
const inspector = computed(() => readPersonInspector(props.world, props.selectedPerson, props.events))
const tileInspector = computed(() => readTileInspector(props.map, props.world, props.selectedTile))
const focusRegion = computed(() => {
  if (props.map === undefined) return null
  return focusRegionForPerson(props.map, props.world, props.selectedPerson) ??
    focusRegionForTile(props.map, props.selectedTile)
})
/** The selected person's local line; null when this view has no positions reader. */
const localPositionLine = computed(() => {
  if (props.map === undefined || props.selectedPerson === null) return null
  return localPositionText(
    positionsState.value,
    props.selectedPerson,
    focusRegionForPerson(props.map, props.world, props.selectedPerson),
  )
})
const people = computed(() => {
  const record = isRecord(props.world.people) ? props.world.people : {}
  return Object.keys(record).filter((key) => /^\d+$/.test(key)).map(Number).sort((left, right) => left - right)
})
const tileSpec = ref('')
const tileSyntax = computed(() => parseTile(tileSpec.value))

/**
 * The selected person's recorded history (doc 09 §6). It is read with GET only,
 * newest page first, and a reset (new event-id space) clears it instead of
 * mixing two instances' records.
 */
const personHistory = ref<PersonHistoryState>(initialPersonHistory())
const historyStart = computed(() => {
  const newest = newestEventId(props.events)
  return newest === null ? null : newest + 1
})

async function loadHistory(): Promise<void> {
  const fetcher = props.loadEvents
  const person = props.selectedPerson
  if (fetcher === undefined || person === null) return
  if (personHistory.value.status === 'loading') return
  personHistory.value = { ...personHistory.value, personId: person, status: 'loading', error: null }
  const next = await loadPersonHistory(fetcher, person, historyStart.value, personHistory.value)
  if (props.selectedPerson !== person) return
  personHistory.value = next
}

// A new selection starts a new read; the previous person's rows never carry over.
watch(() => props.selectedPerson, (person) => {
  personHistory.value = initialPersonHistory(person)
  if (person !== null) void loadHistory()
})
watch(() => props.instanceId, () => {
  personHistory.value = initialPersonHistory(props.selectedPerson)
  if (props.selectedPerson !== null) void loadHistory()
})
// A deep link can open the inspector with a person already selected; that is a
// real read too, so it is loaded once the panel is mounted (never during SSR).
onMounted(() => { if (props.selectedPerson !== null) void loadHistory() })

// Keep the coordinate control honest about the current tile selection.
watch(() => props.selectedTile, (tile) => { tileSpec.value = tile === null ? '' : formatTile(tile) }, { immediate: true })

function choosePerson(id: number | null): void {
  emit('intent', selectionIntentForPerson(id))
}

function inspectTile(): void {
  const tile = tileSyntax.value
  if (tile === null) return
  emit('intent', selectionIntentForTile(tile))
}

function clearSelection(): void {
  emit('intent', { kind: 'clear' })
}
</script>

<template>
  <div class="map-tab">
    <div class="map-tab__main">
      <LabTileMap v-if="map" :key="instanceId" :map="map" :world="world"
        :selection="selection" :focus-region="focusRegion" :load-local="loadLocal"
        :load-positions="loadPositions" :current-tick="currentTick" :cursor-tick="cursorTick"
        :running="running" :speed-ticks-per-second="speedTicksPerSecond"
        :instance-id="instanceId"
        @intent="emit('intent', $event)" @local="localState = $event"
        @positions="positionsState = $event" />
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
          @change="choosePerson(($event.target as HTMLSelectElement).value === ''
            ? null : Number(($event.target as HTMLSelectElement).value))">
          <option value="">Nothing selected</option>
          <option v-for="id in people" :key="id" :value="String(id)">Person {{ id }}</option>
        </select>
      </label>
      <div class="map-tab__tile-control">
        <label>Inspect tile (region or region.x.y)
          <input v-model="tileSpec" type="text" placeholder="e.g. 3 or 3.4.5"
            @keydown.enter="inspectTile">
        </label>
        <button type="button" :disabled="tileSyntax === null" @click="inspectTile">Inspect tile</button>
        <button type="button" :disabled="selectedPerson === null && selectedTile === null"
          @click="clearSelection">Clear selection</button>
      </div>
      <p v-if="tileSpec.trim() !== '' && tileSyntax === null" class="map-tab__error" role="status">
        Use a region number, or region.x.y with both local coordinates.
      </p>
      <TileInspector v-if="selectedTile !== null" :view="tileInspector" :local="localState" />
      <PersonInspector v-else :view="inspector" :quantity-scale="quantityScale" :cursor-tick="cursorTick"
        :events="events" :history="personHistory" :local-position="localPositionLine"
        @load-history="loadHistory" @load-older="loadHistory" />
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
.map-tab__tile-control { display: flex; flex-wrap: wrap; gap: 0.4rem; align-items: flex-end; }
.map-tab__tile-control label { flex: 1 1 12rem; }
.map-tab__error { font-size: 0.74rem; color: var(--amber-300); }
label { display: inline-flex; flex-direction: column; gap: 0.25rem; font-size: 0.8rem; }
select, input { font: inherit; color: var(--ink); background: var(--navy-750); border: 1px solid var(--line);
  border-radius: var(--radius-sm); padding: 0.35rem 0.55rem; min-width: 0; }
</style>
