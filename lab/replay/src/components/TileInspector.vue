<script setup lang="ts">
/**
 * Tile inspector: the recorded facts for one region or local tile.
 *
 * Region terrain comes from the map document. A local tile's terrain,
 * walkability, traversal cost and place come only from a validated on-demand
 * local grid; while it is loading, failed or absent (replay) the tile says so
 * and nothing is inferred from the region terrain or a neighbour.
 */
import { computed } from 'vue'

import StateChip from './StateChip.vue'
import { localTileAt, type LocalTerrainState } from '../model/localMap'
import type { TileInspectorView } from '../model/mapSelection'

const props = defineProps<{ view: TileInspectorView, local?: LocalTerrainState | null }>()

const localTile = computed(() => {
  const view = props.view
  if (view.kind !== 'tile' || view.x === null || view.y === null) return null
  const local = props.local
  if (local === null || local === undefined || local.status !== 'loaded' || local.localMap === null ||
    local.localMap.region !== view.region) return null
  return localTileAt(local.localMap, view.x, view.y)
})
const localMessage = computed(() => props.local?.message ?? 'local terrain not loaded')
/** Where the loaded grid's terrain came from, or null when none is loaded. */
const localTerrainSource = computed(() => {
  const view = props.view
  const local = props.local
  if (view.kind !== 'tile' || local === null || local === undefined || local.status !== 'loaded' ||
    local.localMap === null || local.localMap.region !== view.region) return null
  return local.localMap.terrainSource
})

function terrainLabel(terrain: string): string {
  return terrain.length > 0 ? terrain[0]!.toUpperCase() + terrain.slice(1) : terrain
}
</script>

<template>
  <div v-if="view.kind === 'none'" class="tile-inspector tile-inspector--empty">
    <p>Select a person or a tile to inspect. A tile can be chosen on the map or through the tile coordinate control.</p>
  </div>
  <div v-else-if="view.kind === 'unknown'" class="tile-inspector tile-inspector--empty" role="status">
    <h3>Tile</h3>
    <p>Unknown: {{ view.message }}</p>
  </div>
  <div v-else class="tile-inspector" role="region" aria-label="Tile inspector">
    <header class="tile-inspector__head">
      <h3>Tile · region {{ view.region }}<template v-if="view.x !== null"> · x {{ view.x }}, y {{ view.y }}</template></h3>
      <p class="mono">{{ view.facilities.length }} recorded facility(ies) · {{ view.regionPeople.length }} person(s) recorded at this region</p>
    </header>

    <dl class="rows">
      <div>
        <dt>Region</dt>
        <dd class="mono">{{ view.region }}</dd>
      </div>
      <div>
        <dt>World cell</dt>
        <dd class="mono">column {{ view.worldColumn }} · row {{ view.worldRow }}</dd>
      </div>
      <div>
        <dt>Local coordinates</dt>
        <dd v-if="view.x === null" class="mono">not recorded (region-level selection)</dd>
        <dd v-else class="mono">x {{ view.x }} · y {{ view.y }} of 0–{{ view.quadrantSize - 1 }}</dd>
      </div>
      <div>
        <dt>Terrain (region)</dt>
        <dd class="mono">{{ terrainLabel(view.terrain) }}</dd>
      </div>
      <div>
        <dt>Terrain (local tile)</dt>
        <dd v-if="view.x === null || view.y === null">
          <span class="mono">not applicable (region-level selection)</span>
        </dd>
        <dd v-else-if="localTile !== null">
          <span class="mono">{{ terrainLabel(localTile.terrain) }}{{ localTile.crossing ? ' (ford or bridge)' : '' }}</span>
        </dd>
        <dd v-else>
          <span class="mono">not loaded</span>
          <StateChip state="unknown" />
        </dd>
      </div>
      <div v-if="localTerrainSource !== null">
        <dt>Terrain source</dt>
        <dd class="mono">{{ localTerrainSource === 'authored' ? 'authored (Tiled local layer)' : 'generated (seeded)' }}</dd>
      </div>
      <div v-if="localTile !== null">
        <dt>Walkable</dt>
        <dd class="mono">{{ localTile.walkable ? 'yes' : 'no (river water)' }}</dd>
      </div>
      <div v-if="localTile !== null">
        <dt>Traversal cost</dt>
        <dd class="mono">{{ localTile.walkable ? localTile.traversalCost : 'not walkable' }}</dd>
      </div>
      <div v-if="localTile !== null">
        <dt>Place</dt>
        <dd v-if="localTile.place !== null" class="mono">{{ localTile.place.kind }} · {{ localTile.place.id }}</dd>
        <dd v-else class="mono">none on this tile</dd>
      </div>
    </dl>
    <p v-if="view.x !== null && view.y !== null && localTile === null" class="tile-inspector__hint" role="status">
      {{ localMessage }}. This tile’s local terrain is unknown; nothing is inferred from the
      region terrain or a neighbour.
    </p>
    <p v-else-if="localTile !== null" class="tile-inspector__hint">
      Local terrain is a presentation projection of the validated world map. The traversal
      cost comes from the versioned local cost table and is not a canonical route input.
    </p>

    <section class="tile-inspector__group" aria-labelledby="tile-facilities-heading">
      <h4 id="tile-facilities-heading">Facilities</h4>
      <ul v-if="view.facilities.length > 0" role="list" class="tile-inspector__list">
        <li v-for="facility in view.facilities" :key="facility.id" class="mono">
          {{ facility.kind }} · {{ facility.id }} at x {{ facility.x }}, y {{ facility.y }}
        </li>
      </ul>
      <p v-else class="tile-inspector__none">
        None recorded on this tile.
        <StateChip :state="view.facilitiesState" :text="view.facilitiesState === 'zero' ? 'none' : undefined" />
      </p>
    </section>

    <section class="tile-inspector__group" aria-labelledby="tile-people-heading">
      <h4 id="tile-people-heading">People</h4>
      <p v-if="!view.positionsRecorded" class="tile-inspector__none" role="status">
        Unknown: this snapshot records no movement positions, so presence is not asserted
        for this tile. <StateChip state="unknown" />
      </p>
      <template v-else>
        <template v-if="view.x !== null && view.y !== null">
          <h5>Recorded on this local tile</h5>
          <ul v-if="view.tilePeople.length > 0" role="list" class="tile-inspector__list">
            <li v-for="person in view.tilePeople" :key="`tile-${person.id}`">
              <span class="mono">#{{ person.id }}</span> {{ person.name }}
              <span v-if="person.detained" class="tile-inspector__tag">detained</span>
              <span v-if="person.dead" class="tile-inspector__tag">dead</span>
              <span v-if="person.membership === null" class="tile-inspector__tag">independent</span>
              <span v-else class="tile-inspector__tag">organization {{ person.membership }}</span>
            </li>
          </ul>
          <p v-else class="tile-inspector__none">
            None recorded at these local coordinates.
            <StateChip state="zero" text="none" />
          </p>
        </template>
        <h5>Recorded at this region</h5>
        <ul v-if="view.regionPeople.length > 0" role="list" class="tile-inspector__list">
          <li v-for="person in view.regionPeople" :key="`region-${person.id}`">
            <span class="mono">#{{ person.id }}</span> {{ person.name }}
            <span v-if="person.detained" class="tile-inspector__tag">detained</span>
            <span v-if="person.dead" class="tile-inspector__tag">dead</span>
            <span v-if="person.membership === null" class="tile-inspector__tag">independent</span>
            <span v-else class="tile-inspector__tag">organization {{ person.membership }}</span>
          </li>
        </ul>
        <p v-else class="tile-inspector__none">
          No person is recorded at this region in this snapshot.
          <StateChip state="zero" text="none" />
        </p>
        <p class="tile-inspector__hint">
          A regional fact is not a local tile: only a recorded placement puts a person on
          a local coordinate.
        </p>
      </template>
    </section>
  </div>
</template>

<style scoped>
.tile-inspector { display: grid; gap: 0.9rem; }
.tile-inspector--empty { color: var(--ink-muted); font-size: 0.86rem; }
.tile-inspector__head { display: grid; gap: 0.15rem; }
.tile-inspector__head h3 { font-size: 0.98rem; }
.tile-inspector__head .mono { font-size: 0.78rem; color: var(--ink-soft); }
.tile-inspector__group { display: grid; gap: 0.4rem; }
h4 { font-size: 0.72rem; letter-spacing: 0.1em; text-transform: uppercase; color: var(--teal-300); }
h5 { font-size: 0.74rem; color: var(--ink-muted); }
.tile-inspector__hint, .tile-inspector__none { font-size: 0.74rem; color: var(--ink-muted); }
.tile-inspector__list { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.25rem; font-size: 0.78rem; }
.tile-inspector__tag { font-size: 0.68rem; color: var(--ink-muted); border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm); padding: 0 0.3rem; margin-left: 0.2rem; }
.rows { margin: 0; display: grid; gap: 0.3rem; }
.rows > div { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 0.2rem 0.6rem;
  border-bottom: 1px dotted var(--line-soft); padding-bottom: 0.2rem; }
.rows dt { font-size: 0.75rem; color: var(--ink-muted); }
.rows dd { margin: 0; display: inline-flex; flex-wrap: wrap; gap: 0.3rem; align-items: baseline;
  font-size: 0.78rem; min-width: 0; overflow-wrap: anywhere; }
</style>
