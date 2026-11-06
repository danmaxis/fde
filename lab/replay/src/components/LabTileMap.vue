<script setup lang="ts">
/**
 * Laboratory tile map (Phaser).
 *
 * The renderer is deliberately thin: it draws the recorded geometry and emits
 * a `SelectionIntent` when the visitor clicks a person or a tile. Pure model
 * functions (`tileAtWorldPoint`, `tileCenter`, `focusRegionForPerson`) decide
 * what a click means, so the browser never makes a domain decision and never
 * produces a host/runtime command.
 */
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { isRecord } from '../model/live'
import { personDisplayName } from '../model/personNames'
import {
  TILE_SIZE,
  focusRegionForPerson,
  selectionIntentForPerson,
  selectionIntentForTile,
  tileAtWorldPoint,
  tileCenter,
  tileVisibleInView,
  type MapSelection,
  type SelectionIntent,
} from '../model/mapSelection'
import { placedPeople, regionalPeople, terrains, type TileWorld } from '../model/tileWorld'

const props = defineProps<{
  map: TileWorld
  world: Record<string, unknown>
  selection: MapSelection
  /** Region the shell asked the map to show, or null when there is no focus. */
  focusRegion: number | null
}>()
const emit = defineEmits<{ intent: [SelectionIntent] }>()
const container = ref<HTMLDivElement>()
const mode = ref<'world' | 'quadrant'>('world')
const region = ref(1)
const error = ref<string | null>(null)
const people = computed(() => placedPeople(props.map, props.world))
const knownPeople = computed(() => regionalPeople(props.map, props.world))
const totalPeople = computed(() => isRecord(props.world.people) ? Object.keys(props.world.people).length : undefined)
const validRegion = computed(() => Number.isSafeInteger(region.value) && region.value >= 1 && region.value <= props.map.cells.length)
const selectedPersonRegion = computed(() => focusRegionForPerson(props.map, props.world, props.selection.person))
const selectedPersonName = computed(() => {
  const id = props.selection.person
  if (id === null || !isRecord(props.world.people)) return null
  const person = props.world.people[String(id)]
  return personDisplayName(String(id), isRecord(person) ? person.name : undefined)
})
/** The recorded local placement of the selected person, when this view has one. */
const selectedPlacement = computed(() => {
  const id = props.selection.person
  if (id === null) return null
  return people.value.find((person) => Number(person.id) === id) ?? null
})
const selectionText = computed(() => {
  if (props.selection.tile) {
    const tile = props.selection.tile
    const where = tile.x === null || tile.y === null ? `region ${tile.region}` : `region ${tile.region} · x ${tile.x} · y ${tile.y}`
    return `Selected tile ${where}.`
  }
  if (props.selection.person !== null) {
    const where = selectedPersonRegion.value === null
      ? 'recorded position unknown; the map shows no invented location'
      : selectedPlacement.value === null
        ? `known at region ${selectedPersonRegion.value}; no local placement is recorded`
        : `known at region ${selectedPersonRegion.value}`
    return `Selected person ${props.selection.person}${selectedPersonName.value === null ? '' : ` (${selectedPersonName.value})`} · ${where}.`
  }
  return 'No person or tile selected. Select a person marker, or a tile in a quadrant, or use the inspector controls.'
})
let game: import('phaser').Game | undefined
let repaint: (() => void) | undefined
let detachScroll: (() => void) | undefined
let disposed = false

/**
 * Phaser paints on its own canvas, so it cannot use CSS variables directly.
 * The map palette is read once from the theme tokens: the canvas then belongs to
 * the same theme as the panels around it instead of staying a dark island. A
 * missing token is an error rather than an invented colour, so the panel says
 * the renderer is unavailable instead of painting a palette the theme lacks.
 */
function tokenText(name: string): string {
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim()
  if (value.length === 0) throw new Error(`Theme token ${name} is missing`)
  return value
}

function tokenColour(name: string): number {
  const text = tokenText(name).replace('#', '')
  const six = text.length === 3 ? text.split('').map((digit) => digit + digit).join('') : text.slice(0, 6)
  return Number.parseInt(six, 16)
}

const TERRAIN_TOKENS = [
  '--map-terrain-plain', '--map-terrain-forest', '--map-terrain-mountain',
  '--map-terrain-river', '--map-terrain-rural', '--map-terrain-urban',
] as const

function mapPalette() {
  return {
    ground: tokenText('--map-ground'),
    grid: tokenText('--map-tile-grid'),
    terrains: TERRAIN_TOKENS.map((name) => tokenColour(name)),
    facility: tokenColour('--map-facility'),
    facilityStroke: tokenColour('--map-facility-stroke'),
    labelInk: tokenText('--map-label-ink'),
    labelGround: tokenText('--map-label-ground'),
    markerIndependent: tokenColour('--map-marker-independent'),
    markerUnknown: tokenColour('--map-marker-unknown'),
    markerDead: tokenColour('--map-marker-dead'),
    markerStroke: tokenColour('--map-marker-stroke'),
    selection: tokenColour('--map-selection'),
  }
}

// The shell's focus is a presentation request: switch to the recorded region
// when it changes, but never override a deliberate "World map" afterwards.
watch(() => props.focusRegion, (next) => {
  if (next === null || !Number.isSafeInteger(next) || next < 1 || next > props.map.cells.length) return
  if (mode.value === 'quadrant' && region.value === next) return
  region.value = next
  mode.value = 'quadrant'
}, { immediate: true })
watch(() => [props.map, props.world, props.selection, mode.value, region.value], () => repaint?.())
onUnmounted(() => { disposed = true; detachScroll?.(); game?.destroy(true); repaint = undefined })
onMounted(async () => {
  try {
    const Phaser = (await import('phaser')).default
    if (disposed || !container.value) return
    const colors = mapPalette()
    class MapScene extends Phaser.Scene {
      private tilemap?: import('phaser').Tilemaps.Tilemap
      private viewKey = ''
      private hits: { id: number; x: number; y: number }[] = []
      private geometryKey = ''
      create() {
        const texture = this.textures.createCanvas('lab-terrain', 16 * colors.terrains.length, 16)
        if (!texture) throw new Error('Cannot create laboratory tile palette')
        const context = texture.getContext()
        colors.terrains.forEach((color, index) => {
          context.fillStyle = `#${color.toString(16).padStart(6, '0')}`
          context.fillRect(index * 16, 0, 16, 16)
          context.strokeStyle = colors.grid
          context.strokeRect(index * 16 + 0.5, 0.5, 15, 15)
        })
        texture.refresh()
        repaint = () => this.paint()
        this.input.on('pointerdown', (pointer: { worldX: number; worldY: number }) => {
          // A person marker wins over the tile under it: selecting a person must
          // not silently turn into a tile selection.
          const hit = this.hits.find((person) =>
            (person.x - pointer.worldX) ** 2 + (person.y - pointer.worldY) ** 2 <= (TILE_SIZE * 0.75) ** 2)
          if (hit !== undefined) {
            emit('intent', selectionIntentForPerson(hit.id))
            return
          }
          const tile = tileAtWorldPoint(props.map, mode.value, region.value, pointer.worldX, pointer.worldY)
          if (tile === null) return
          if (mode.value === 'world') {
            // Doc 09 §4: a world-view region click opens that quadrant, as today.
            region.value = tile.region
            mode.value = 'quadrant'
            return
          }
          emit('intent', selectionIntentForTile(tile))
        })
        this.input.on('wheel', (_pointer: unknown, _objects: unknown, _dx: number, dy: number) => {
          this.cameras.main.setZoom(Phaser.Math.Clamp(this.cameras.main.zoom * (dy > 0 ? 0.9 : 1.1), 0.25, 5))
        })
        // Phaser caches the canvas bounds and only refreshes them on its own
        // interval. After a page scroll the cached top is stale, so a click for
        // up to half a second would land on the wrong tile. Bounds are purely
        // presentational input geometry; refreshing them changes no state.
        const refreshBounds = () => { if (!disposed) this.scale.updateBounds() }
        window.addEventListener('scroll', refreshBounds, { passive: true })
        detachScroll = () => window.removeEventListener('scroll', refreshBounds)
        this.events.once(Phaser.Scenes.Events.SHUTDOWN, () => detachScroll?.())
        this.paint()
      }
      /** Read-only geometry for browser tests; it cannot change state. */
      publishGeometry() {
        if (disposed || !container.value) return
        const camera = this.cameras.main
        const view = camera.worldView
        const geometry = JSON.stringify({
          mode: mode.value, region: region.value, tileSize: TILE_SIZE,
          worldView: { x: view.x, y: view.y, width: view.width, height: view.height },
          camera: { width: camera.width, height: camera.height },
          game: { width: this.scale.width, height: this.scale.height },
        })
        if (geometry === this.geometryKey) return
        this.geometryKey = geometry
        container.value.setAttribute('data-map-geometry', geometry)
      }
      override update() { this.publishGeometry() }
      paint() {
        if (disposed || !validRegion.value) return
        this.tilemap?.destroy()
        this.children.removeAll(true)
        this.hits = []
        const width = mode.value === 'world' ? props.map.width : props.map.quadrant_size
        const height = mode.value === 'world' ? props.map.height : props.map.quadrant_size
        const data = Array.from({ length: height }, (_, y) => Array.from({ length: width }, (_, x) =>
          terrains.indexOf(mode.value === 'world' ? props.map.cells[y * width + x]! : props.map.cells[region.value - 1]!)))
        this.tilemap = this.make.tilemap({ data, tileWidth: TILE_SIZE, tileHeight: TILE_SIZE })
        const tileset = this.tilemap.addTilesetImage('lab-terrain', 'lab-terrain', TILE_SIZE, TILE_SIZE, 0, 0, 0)
        if (!tileset) throw new Error('Cannot construct laboratory tileset')
        this.tilemap.createLayer(0, tileset, 0, 0)
        const key = `${mode.value}:${width}:${height}:${region.value}`
        if (key !== this.viewKey) {
          this.cameras.main.setZoom(Math.min(640 / (width * TILE_SIZE), 480 / (height * TILE_SIZE)) * 0.94)
          this.cameras.main.centerOn(width * TILE_SIZE / 2, height * TILE_SIZE / 2)
          this.viewKey = key
        }
        for (const facility of props.map.facilities) {
          if (mode.value === 'quadrant' && facility.region !== region.value) continue
          const x = mode.value === 'world' ? ((facility.region - 1) % props.map.width) * TILE_SIZE + TILE_SIZE / 2 : facility.x * TILE_SIZE + TILE_SIZE / 2
          const y = mode.value === 'world' ? Math.floor((facility.region - 1) / props.map.width) * TILE_SIZE + TILE_SIZE / 2 : facility.y * TILE_SIZE + TILE_SIZE / 2
          this.add.rectangle(x, y, 12, 12, colors.facility).setStrokeStyle(2, colors.facilityStroke)
          if (mode.value === 'quadrant') this.add.text(x + 8, y - 8, facility.kind, { fontSize: '11px', color: colors.labelInk, backgroundColor: colors.labelGround })
        }
        for (const person of mode.value === 'world' ? knownPeople.value : people.value) {
          if (mode.value === 'quadrant' && person.region !== region.value) continue
          const local = person as typeof person & { x?: number; y?: number }
          if (mode.value === 'quadrant' && (local.x === undefined || local.y === undefined)) continue
          const x = mode.value === 'world' ? ((person.region - 1) % props.map.width) * TILE_SIZE + TILE_SIZE / 2 : local.x! * TILE_SIZE + TILE_SIZE / 2
          const y = mode.value === 'world' ? Math.floor((person.region - 1) / props.map.width) * TILE_SIZE + TILE_SIZE / 2 : local.y! * TILE_SIZE + TILE_SIZE / 2
          const color = person.membership === null ? colors.markerIndependent : typeof person.membership === 'number' ? colors.terrains[person.membership % colors.terrains.length]! : colors.markerUnknown
          this.add.circle(x, y, 4, color).setStrokeStyle(person.detained ? 2 : 1, person.dead ? colors.markerDead : colors.markerStroke)
          this.hits.push({ id: Number(person.id), x, y })
          // Thirty labels on adjacent tiles overlap into an unreadable band, so
          // the quadrant labels only the selected person; the inspector keeps
          // every recorded ID available as text.
          if (mode.value === 'quadrant' && Number(person.id) === props.selection.person) {
            this.add.text(x + 8, y - 8, `${person.dead ? 'X' : person.detained ? 'D' : person.membership === null ? 'I' : ''}${person.id}`,
              { fontSize: '10px', color: colors.labelInk, backgroundColor: colors.labelGround })
          }
        }
        this.paintSelection()
        this.publishGeometry()
      }
      /** A ring/outline, never colour alone, marks the shared selection. */
      paintSelection() {
        const tile = props.selection.tile
        if (tile !== null) {
          if (!tileVisibleInView(mode.value, region.value, tile)) return
          const centre = tileCenter(props.map, mode.value, tile)
          if (centre === null) {
            // A region-level selection in quadrant view marks the whole region.
            if (mode.value === 'quadrant' && tile.region === region.value) {
              const size = props.map.quadrant_size * TILE_SIZE
              this.add.rectangle(size / 2, size / 2, size - 2, size - 2)
                .setStrokeStyle(3, colors.selection)
            }
            return
          }
          const size = tile.x === null || tile.y === null
            ? (mode.value === 'world' ? TILE_SIZE : props.map.quadrant_size * TILE_SIZE)
            : TILE_SIZE
          this.add.rectangle(centre.x, centre.y, size - 1, size - 1).setStrokeStyle(3, colors.selection)
          this.add.rectangle(centre.x, centre.y, size - 5, size - 5).setStrokeStyle(1, colors.markerStroke)
          return
        }
        const personId = props.selection.person
        if (personId === null) return
        const placement = this.hits.find((person) => person.id === personId)
        if (placement !== undefined) {
          this.add.circle(placement.x, placement.y, 9).setStrokeStyle(3, colors.selection)
          this.add.circle(placement.x, placement.y, 6).setStrokeStyle(1, colors.markerStroke)
          this.add.triangle(placement.x, placement.y - 13, 0, 6, 6, 0, 12, 6, colors.selection)
          return
        }
        // Known at this region, but no local placement: mark the region rather
        // than invent a local tile for the person.
        if (mode.value === 'quadrant' && selectedPersonRegion.value === region.value) {
          const size = props.map.quadrant_size * TILE_SIZE
          this.add.rectangle(size / 2, size / 2, size - 2, size - 2).setStrokeStyle(2, colors.selection)
        }
      }
    }
    game = new Phaser.Game({
      type: Phaser.CANVAS, width: 640, height: 480, parent: container.value,
      backgroundColor: colors.ground, pixelArt: true, banner: false,
      scale: { mode: Phaser.Scale.FIT, autoCenter: Phaser.Scale.CENTER_BOTH },
      fps: { target: 30 }, scene: MapScene,
    })
  } catch (cause) { error.value = cause instanceof Error ? cause.message : String(cause) }
})
</script>

<template>
  <section aria-labelledby="tile-map-title">
    <h2 id="tile-map-title">Laboratory tile maps</h2>
    <p>{{ map.width }}×{{ map.height }} world · {{ map.quadrant_size }}×{{ map.quadrant_size }} quadrant · {{ map.source }}. Map navigation changes presentation only.</p>
    <p>{{ knownPeople.length }} confirmed regional positions / {{ totalPeople ?? 'unknown' }} recorded people. The quadrant shows {{ people.length }} matching initial local placements; regional moves do not imply a local tile.</p>
    <div class="controls">
      <button @click="mode = 'world'">World map</button>
      <button :disabled="!validRegion" @click="mode = 'quadrant'">Quadrant</button>
      <label>Map region <input v-model.number="region" type="number" min="1" :max="map.cells.length" step="1"></label>
      <span>{{ mode }} · region {{ region }} · wheel to zoom</span>
    </div>
    <p class="map-hint">Click a person marker to inspect them. In world view, click a region to open its quadrant; in a quadrant, click a tile to inspect it. Escape clears the selection.</p>
    <p class="map-status" role="status">{{ selectionText }}</p>
    <p v-if="error" role="alert">Map renderer unavailable: {{ error }}</p>
    <div ref="container" class="lab-map-canvas" role="img" :aria-label="`${mode} tile map, region ${region}`"></div>
    <p>Terrain: plain · forest · mountain · river · rural · urban. Markers: I independent, D detained, X dead; membership colors retain separate status labels. In a quadrant only the selected person carries an ID label; the inspector lists everyone recorded at the region. A white ring marks the selected person and a white outline marks the selected tile; neither depends on color alone.</p>
    <p>Activities update at logical locations; map markers move when a journey is confirmed. Generated names are display labels; original names and IDs remain in the recorded state.</p>
  </section>
</template>

<style scoped>
.lab-map-canvas { width: 100%; aspect-ratio: 4 / 3; background: var(--surface-panel); overflow: hidden; }
.lab-map-canvas :deep(canvas) { display: block; }
.map-hint, .map-status { font-size: 0.78rem; color: var(--ink-muted); }
.map-status { color: var(--ink-soft); }
</style>
