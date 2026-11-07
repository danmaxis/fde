<script setup lang="ts">
/**
 * Replay Map tab: the recorded map only.
 *
 * The shell reuses `MapTab.vue` and `LabTileMap.vue` without handing them a
 * single fetcher. A replay has no server, so:
 *
 * - a quadrant keeps the uniform region paint and the existing "local terrain
 *   not recorded in this replay" note;
 * - a person is drawn on their spawn tile only while the selected frame's
 *   canonical position is that spawn's region, and the existing "local
 *   positions not recorded in this replay" note says why nobody else appears;
 * - `running` stays false, so no motion is invented between frames;
 * - a replay without a recorded map shows the absence instead of an empty
 *   canvas.
 *
 * Selection is presentation only. This component forwards the `SelectionIntent`
 * the map emits and never produces a command.
 */
import { computed } from 'vue'

import MapTab from './MapTab.vue'
import { isRecord } from '../model/live'
import type { SelectionIntent } from '../model/mapSelection'
import type { MapSelection } from '../model/mapSelection'
import type { Frame, ReplayDocument } from '../model/replay'

const props = defineProps<{
  document: ReplayDocument
  frame: Frame
  selectedPerson: number | null
  selectedTile: MapSelection['tile']
}>()
const emit = defineEmits<{ intent: [SelectionIntent] }>()

/** The recorded map, or undefined when this export carries none. */
const map = computed(() => props.document.map)
/**
 * The frame `world` is opaque JSON in the replay contract. The map reads people
 * and positions out of it; an unreadable snapshot is passed through as an empty
 * record so the map reports unknown counts instead of guessing a population.
 */
const world = computed<Record<string, unknown>>(() =>
  isRecord(props.frame.world) ? props.frame.world : {},
)
/** A scripted export records no runtime event window; the inspector is told so. */
const noEvents: readonly unknown[] = []
</script>

<template>
  <section class="replay-map" aria-labelledby="replay-map-heading">
    <h2 id="replay-map-heading">Recorded map</h2>
    <MapTab v-if="map !== undefined" :map="map" :map-error="undefined" :world="world"
      :events="noEvents" :quantity-scale="document.quantityScale" instance-id="replay"
      :selected-person="selectedPerson" :selected-tile="selectedTile" :cursor-tick="frame.tick"
      @intent="emit('intent', $event)" />
    <p v-else class="replay-map__none" role="status" data-replay-map-status>
      no map recorded in this replay
    </p>
  </section>
</template>

<style scoped>
.replay-map { display: grid; gap: 0.8rem; min-width: 0; }
.replay-map > h2 { font-size: 0.78rem; letter-spacing: 0.12em; text-transform: uppercase; color: var(--teal-300); }
.replay-map__none { color: var(--state-unknown); border: 1px dashed var(--state-unknown-line);
  border-radius: var(--radius-sm); padding: 0.7rem; }
</style>
