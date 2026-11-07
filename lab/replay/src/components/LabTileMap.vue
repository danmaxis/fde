<script setup lang="ts">
/**
 * Laboratory tile map (Phaser).
 *
 * The renderer is deliberately thin: it draws the recorded geometry and emits
 * a `SelectionIntent` when the visitor clicks a person or a tile. Pure model
 * functions (`tileAtWorldPoint`, `tileCenter`, `focusRegionForPerson`,
 * `moveTileFocus`, `clampCameraScroll`) decide what a click, a drag or a key
 * means, so the browser never makes a domain decision and never produces a
 * host/runtime command.
 *
 * Pan, zoom, the tile focus cursor and the camera that follows it are
 * presentation state only: they are not in the URL hash and they send no
 * request. The focused tile or person is announced from the same recorded
 * facts the inspector shows; an unknown position stays unknown.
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
  tileInMap,
  tileVisibleInView,
  type MapSelection,
  type SelectionIntent,
} from '../model/mapSelection'
import {
  PAN_STEP,
  centerCameraOn,
  clampCameraScroll,
  dragExceeded,
  focusPoint,
  initialTileFocus,
  markerOrder,
  moveTileFocus,
  panCamera,
  personAnnouncement,
  resolveMapKey,
  revealPoint,
  stepMarker,
  tileAnnouncement,
  type ArrowMode,
  type CameraState,
  type MapFocus,
} from '../model/mapKeyboard'
import { pathStrokes } from '../model/localPaths'
import { placedPeople, regionalPeople, terrains, type TileWorld } from '../model/tileWorld'
import type {
  LocalFetcher,
  LocalMap,
  LocalTerrainState,
  LocalTerrainStatus,
} from '../model/localMap'
import type {
  LocalPositionsFetcher,
  LocalPositionsPage,
  LocalPositionsState,
  LocalPositionsStatus,
} from '../model/localPositions'

const props = defineProps<{
  map: TileWorld
  world: Record<string, unknown>
  selection: MapSelection
  /** Region the shell asked the map to show, or null when there is no focus. */
  focusRegion: number | null
  /**
   * Read-only on-demand local grid. Absent means this view has no server (a
   * replay): the quadrant keeps the uniform paint and says so, never inventing
   * a local terrain.
   */
  loadLocal?: LocalFetcher
  /** Read-only derived local positions; absent means a replay with none. */
  loadPositions?: LocalPositionsFetcher
  /** The committed snapshot tick, used when the cursor is live. */
  currentTick?: number
  /** A cursor tick, or null when the view follows the live tick. */
  cursorTick?: number | null
  /** Whether the runtime is running, which turns paths into tick tweens. */
  running?: boolean
  speedTicksPerSecond?: number
  /** Instance identity; a new instance invalidates the positions read. */
  instanceId?: string
}>()
const emit = defineEmits<{
  intent: [SelectionIntent]
  local: [state: LocalTerrainState]
  positions: [state: LocalPositionsState]
}>()
const container = ref<HTMLDivElement>()
const mode = ref<'world' | 'quadrant'>('world')
const region = ref(1)
const error = ref<string | null>(null)
/**
 * The on-demand local grid for the visible quadrant. `null` while loading or
 * after a failure keeps the uniform paint; only a fully validated grid replaces
 * it, and the note below says why when it does not.
 */
const localMap = ref<LocalMap | null>(null)
const localStatus = ref<LocalTerrainStatus>('idle')
const localError = ref<string | null>(null)
const localCache = new Map<number, LocalMap>()
let localGeneration = 0
let mounted = false
/** Arrow keys pan the camera until the visible toggle (or Shift) says otherwise. */
const arrowMode = ref<ArrowMode>('pan')
/** Keyboard focus cursor: a tile or a person marker, never the shared selection. */
const focus = ref<MapFocus | null>(null)
/** The live region is also visible, so a sighted keyboard user gets the same fact. */
const focusStatus = ref('')
/**
 * Derived local positions for the visible tick. `null` while loading, after a
 * failure or for a tick outside the ring; the marker then keeps the stable spawn
 * fallback and the note below says why. The page is re-read only when the tick,
 * the region or the instance changes, never on every repaint.
 */
const positions = ref<LocalPositionsPage | null>(null)
const positionsStatus = ref<LocalPositionsStatus>('idle')
const positionsError = ref<string | null>(null)
let positionsKey = ''
let positionsGeneration = 0
/** The tick the quadrant should show: the cursor when set, otherwise live. */
const requestedTick = computed(() => props.cursorTick ?? props.currentTick ?? null)
/** Only a page validated for this exact region may place a marker. */
const activePositions = computed(() => (mode.value === 'quadrant' &&
  positions.value !== null && positions.value.region === region.value
  ? positions.value
  : null))
const people = computed(() => placedPeople(props.map, props.world, activePositions.value))
const knownPeople = computed(() => regionalPeople(props.map, props.world))
const totalPeople = computed(() => isRecord(props.world.people) ? Object.keys(props.world.people).length : undefined)
const validRegion = computed(() => Number.isSafeInteger(region.value) && region.value >= 1 && region.value <= props.map.cells.length)
/** The snapshot parser returns a fresh map object every tick; only content changes invalidate a read. */
const mapContentKey = computed(() =>
  `${props.map.source}|${props.map.seed}|${props.map.width}x${props.map.height}|${props.map.quadrant_size}`)
/**
 * Why the quadrant is still uniform. It is visible text, never a silent
 * fallback: replay has no route, loading is an explicit wait and a failure names
 * its cause. A loaded grid has no note.
 */
const localNote = computed<string | null>(() => {
  if (mode.value !== 'quadrant') return null
  if (!props.loadLocal) return 'local terrain not recorded in this replay'
  if (localStatus.value === 'loaded') return null
  if (localStatus.value === 'error') {
    return `local terrain not loaded: ${localError.value ?? 'the read failed'}`
  }
  if (localStatus.value === 'loading') return 'local terrain not loaded yet (loading)'
  return 'local terrain not loaded'
})

function publishLocal(): void {
  emit('local', {
    region: region.value,
    status: localStatus.value,
    localMap: localMap.value,
    message: localNote.value,
  })
}

/**
 * Why markers are not on derived tiles. A replay has no route, a live read is an
 * explicit wait or failure, and a cursor tick outside the retained ring is
 * named with its tick instead of pretending nobody is there.
 */
const positionsNote = computed<string | null>(() => {
  if (mode.value !== 'quadrant') return null
  if (!props.loadPositions) return 'local positions not recorded in this replay'
  if (positionsStatus.value === 'loaded') {
    return positions.value?.positions.people === null
      ? `local positions not retained for tick ${positions.value.positions.tick}`
      : null
  }
  if (positionsStatus.value === 'error') {
    return `local positions not loaded: ${positionsError.value ?? 'the read failed'}`
  }
  if (positionsStatus.value === 'loading') return 'local positions not loaded yet (loading)'
  return 'local positions not loaded'
})

function publishPositions(): void {
  emit('positions', {
    region: mode.value === 'quadrant' ? region.value : null,
    tick: activePositions.value?.positions.tick ?? requestedTick.value,
    status: positionsStatus.value,
    page: activePositions.value,
    message: positionsNote.value,
  })
}

/**
 * Read positions once per `(region, tick, instance)`. A stale answer is dropped
 * instead of overwriting a newer tick, and a failure keeps the spawn fallback.
 */
async function ensurePositions(target: number, tick: number | null): Promise<void> {
  if (!mounted) return
  if (!Number.isSafeInteger(target) || target < 1 || target > props.map.cells.length) return
  const fetcher = props.loadPositions
  if (fetcher === undefined) {
    positions.value = null
    positionsStatus.value = 'unavailable'
    positionsError.value = null
    publishPositions()
    return
  }
  if (tick === null) {
    positions.value = null
    positionsStatus.value = 'idle'
    publishPositions()
    return
  }
  const key = `${target}:${tick}:${props.instanceId ?? ''}`
  if (key === positionsKey) {
    publishPositions()
    return
  }
  positionsKey = key
  const generation = ++positionsGeneration
  positions.value = null
  positionsStatus.value = 'loading'
  positionsError.value = null
  publishPositions()
  const result = await fetcher(target, tick)
  if (!mounted || generation !== positionsGeneration || region.value !== target ||
    requestedTick.value !== tick) return
  if (result.ok && result.value.region === target) {
    positions.value = result.value
    positionsStatus.value = 'loaded'
    positionsError.value = null
  } else {
    positions.value = null
    positionsStatus.value = 'error'
    positionsError.value = result.ok
      ? `the response records region ${result.value.region}, not ${target}`
      : result.error
  }
  publishPositions()
}

/** Read one region's grid once per mounted map; a failed read keeps the uniform paint. */
async function ensureLocal(target: number): Promise<void> {
  if (!mounted) return
  if (!Number.isSafeInteger(target) || target < 1 || target > props.map.cells.length) return
  const fetcher = props.loadLocal
  if (fetcher === undefined) {
    localMap.value = null
    localStatus.value = 'unavailable'
    localError.value = null
    publishLocal()
    return
  }
  const cached = localCache.get(target)
  if (cached !== undefined) {
    localMap.value = cached
    localStatus.value = 'loaded'
    localError.value = null
    publishLocal()
    return
  }
  const generation = ++localGeneration
  localMap.value = null
  localStatus.value = 'loading'
  localError.value = null
  publishLocal()
  const result = await fetcher(target)
  if (!mounted || generation !== localGeneration || region.value !== target) return
  if (result.ok && result.value.localMap.region === target) {
    localCache.set(target, result.value.localMap)
    localMap.value = result.value.localMap
    localStatus.value = 'loaded'
    localError.value = null
  } else {
    localMap.value = null
    localStatus.value = 'error'
    localError.value = result.ok
      ? `the response records region ${result.value.localMap.region}, not ${target}`
      : result.error
  }
  publishLocal()
}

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
let recenterView: (() => void) | undefined
let panView: ((dx: number, dy: number) => void) | undefined
let followView: (() => void) | undefined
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
/** A walkable river tile (ford or bridge) is a separate, visible swatch. */
const FORD_INDEX = terrains.length

function mapPalette() {
  return {
    ground: tokenText('--map-ground'),
    grid: tokenText('--map-tile-grid'),
    terrains: TERRAIN_TOKENS.map((name) => tokenColour(name)),
    ford: tokenColour('--map-terrain-ford'),
    facility: tokenColour('--map-facility'),
    facilityStroke: tokenColour('--map-facility-stroke'),
    labelInk: tokenText('--map-label-ink'),
    labelGround: tokenText('--map-label-ground'),
    markerIndependent: tokenColour('--map-marker-independent'),
    markerUnknown: tokenColour('--map-marker-unknown'),
    markerDead: tokenColour('--map-marker-dead'),
    markerStroke: tokenColour('--map-marker-stroke'),
    selection: tokenColour('--map-selection'),
    // Unselected derived paths: a muted hue the categorical terrain palette
    // does not use, so a thin 45% line stays legible on every terrain.
    path: tokenColour('--map-path'),
    // Keyboard focus is presentation, not data: a theme token keeps it legible
    // in both schemes and distinct from the white selection ring.
    focus: tokenColour('--amber-300'),
  }
}

const FOCUS_DESCRIPTION = 'Map keyboard focus: use the arrow keys, n and p, then Enter or Space to select. Escape clears the focus cursor first, then the selection.'

function announceFocus(): void {
  const current = focus.value
  if (current === null) {
    focusStatus.value = ''
    return
  }
  focusStatus.value = current.kind === 'tile'
    ? tileAnnouncement(props.map, props.world, current.tile)
    : personAnnouncement(props.world, current.person)
}

/** The tile the arrow keys should move from, when the focus is already local. */
function focusedTile(): ReturnType<typeof moveTileFocus> | null {
  const current = focus.value
  if (current === null) return null
  if (current.kind === 'tile') return current.tile
  const marker = markerOrder(props.map, props.world, mode.value, region.value, activePositions.value)
    .find((candidate) => candidate.id === current.person)
  if (marker === undefined || marker.x === null || marker.y === null) return null
  return { region: marker.region, x: marker.x, y: marker.y }
}

/** Move focus to the next/previous person marker in the current view. */
function movePersonFocus(direction: 'next' | 'previous'): void {
  const markers = markerOrder(props.map, props.world, mode.value, region.value, activePositions.value)
  const current = focus.value?.kind === 'person' ? focus.value.person : null
  const next = stepMarker(markers.map((marker) => marker.id), current, direction)
  if (next === null) {
    focusStatus.value = mode.value === 'world'
      ? 'No person marker is recorded in this world view.'
      : `No person marker is recorded in the region ${region.value} view.`
    return
  }
  focus.value = { kind: 'person', person: next }
  announceFocus()
}

/**
 * Enter/Space on the focused item. In the world view a region activation opens
 * its quadrant, exactly as a click does; in a quadrant it emits the same
 * selection intent as a click. Nothing here submits a command.
 */
function activateFocus(): void {
  const current = focus.value
  if (current === null) {
    focusStatus.value = 'No tile or person is focused. Use the arrow keys, or n and p, before pressing Enter.'
    return
  }
  if (current.kind === 'person') {
    emit('intent', selectionIntentForPerson(current.person))
    return
  }
  if (!tileInMap(props.map, current.tile)) return
  if (mode.value === 'world') {
    region.value = current.tile.region
    mode.value = 'quadrant'
    const tile = initialTileFocus(props.map, 'quadrant', region.value)
    focus.value = { kind: 'tile', tile }
    announceFocus()
    return
  }
  emit('intent', selectionIntentForTile(current.tile))
}

function onMapKeydown(event: KeyboardEvent): void {
  // With no focus cursor, Escape belongs to the shell and clears the selection
  // "as today". Once a cursor exists, the first Escape clears only the cursor.
  if (event.key === 'Escape' && focus.value === null) return
  const target = event.target instanceof HTMLElement
    ? { tagName: event.target.tagName, isContentEditable: event.target.isContentEditable }
    : null
  const action = resolveMapKey({
    key: event.key,
    shiftKey: event.shiftKey,
    ctrlKey: event.ctrlKey,
    metaKey: event.metaKey,
    altKey: event.altKey,
    target,
  }, { arrowMode: arrowMode.value })
  if (action === null) return
  event.preventDefault()
  // Space would otherwise toggle the simulation, and arrows would scroll the page.
  event.stopPropagation()
  if (action.kind === 'pan') {
    panView?.(action.dx * PAN_STEP, action.dy * PAN_STEP)
    return
  }
  if (action.kind === 'clear-focus') {
    focus.value = null
    focusStatus.value = 'Focus cursor cleared. The selection is unchanged; press Escape again to clear it.'
    return
  }
  if (action.kind === 'person') {
    movePersonFocus(action.direction)
    return
  }
  if (action.kind === 'activate') {
    activateFocus()
    return
  }
  focus.value = {
    kind: 'tile',
    tile: moveTileFocus(props.map, mode.value, region.value, focusedTile(), action.dx, action.dy),
  }
  announceFocus()
}

function toggleArrowMode(): void {
  arrowMode.value = arrowMode.value === 'pan' ? 'cursor' : 'pan'
  focusStatus.value = arrowMode.value === 'cursor'
    ? 'Arrow keys now move the tile focus cursor. Shift+Arrow always moves the cursor.'
    : 'Arrow keys now pan the camera. Shift+Arrow moves the tile focus cursor.'
}

function recentreMap(): void {
  recenterView?.()
  focusStatus.value = 'Camera recentred. Focus and selection are unchanged.'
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
watch(focus, () => { repaint?.(); followView?.() })
// A region or view change is a new read (or a cache hit) and a new published
// state; the quadrant repaints only when a validated grid arrives.
watch([mode, region], () => {
  if (mode.value === 'quadrant') void ensureLocal(region.value)
  else publishLocal()
})
watch(mapContentKey, () => {
  localCache.clear()
  localGeneration++
  localMap.value = null
  localStatus.value = 'idle'
  localError.value = null
  if (mode.value === 'quadrant') void ensureLocal(region.value)
  else publishLocal()
})
watch([localMap, localStatus], () => repaint?.())
// Positions are re-read on a tick or instance change only, like the metric
// reads; a region change is a new read too. No repaint triggers a request.
watch([mode, region, requestedTick, () => props.instanceId], () => {
  if (mode.value === 'quadrant') void ensurePositions(region.value, requestedTick.value)
  else publishPositions()
})
watch([positions, positionsStatus], () => { publishPositions(); repaint?.() })
// A region or view change can leave a focus cursor in another view: re-announce
// what it now points at instead of keeping a stale sentence.
watch([mode, region], () => { if (focus.value !== null) announceFocus() })
onUnmounted(() => {
  disposed = true
  mounted = false
  localGeneration++
  positionsGeneration++
  detachScroll?.()
  game?.destroy(true)
  repaint = undefined
  recenterView = undefined
  panView = undefined
  followView = undefined
})
onMounted(async () => {
  mounted = true
  if (mode.value === 'quadrant') {
    void ensureLocal(region.value)
    void ensurePositions(region.value, requestedTick.value)
  }
  try {
    const Phaser = (await import('phaser')).default
    if (disposed || !container.value) return
    const colors = mapPalette()
    class MapScene extends Phaser.Scene {
      private tilemap?: import('phaser').Tilemaps.Tilemap
      private viewKey = ''
      private hits: { id: number; x: number; y: number }[] = []
      private geometryKey = ''
      /** Path strokes actually painted in the last frame, for the read-only geometry. */
      private pathsDrawn = 0
      private pathsSelected: number | null = null
      /** Pointer press that may become a pan; a short one stays a click. */
      private drag: { x: number; y: number; scrollX: number; scrollY: number; panning: boolean } | null = null
      create() {
        const swatches = [...colors.terrains, colors.ford]
        const texture = this.textures.createCanvas('lab-terrain', 16 * swatches.length, 16)
        if (!texture) throw new Error('Cannot create laboratory tile palette')
        const context = texture.getContext()
        swatches.forEach((color, index) => {
          context.fillStyle = `#${color.toString(16).padStart(6, '0')}`
          context.fillRect(index * 16, 0, 16, 16)
          context.strokeStyle = colors.grid
          context.strokeRect(index * 16 + 0.5, 0.5, 15, 15)
        })
        texture.refresh()
        repaint = () => this.paint()
        recenterView = () => this.recenter()
        panView = (dx, dy) => this.pan(dx, dy)
        followView = () => this.follow()
        this.input.on('pointerdown', (pointer: { x: number; y: number }) => {
          // Selecting now would make every drag also select. Record the press;
          // pointerup decides between a pan and a click.
          const state = this.cameraState()
          this.drag = {
            x: pointer.x, y: pointer.y,
            scrollX: state.scrollX, scrollY: state.scrollY,
            panning: false,
          }
        })
        this.input.on('pointermove', (pointer: { x: number; y: number; isDown: boolean }) => {
          const drag = this.drag
          if (drag === null || pointer.isDown !== true) return
          if (!drag.panning && !dragExceeded({ x: drag.x, y: drag.y }, { x: pointer.x, y: pointer.y })) return
          drag.panning = true
          const zoom = this.cameras.main.zoom
          // Drag right reveals the world to the left: the camera scrolls back.
          const dx = -(pointer.x - drag.x) / zoom
          const dy = -(pointer.y - drag.y) / zoom
          const scroll = panCamera({ ...this.cameraState(), scrollX: drag.scrollX, scrollY: drag.scrollY }, dx, dy)
          this.applyScroll(scroll)
        })
        this.input.on('pointerup', (pointer: { x: number; y: number; worldX: number; worldY: number }) => {
          const drag = this.drag
          this.drag = null
          if (drag === null) return
          if (drag.panning || dragExceeded({ x: drag.x, y: drag.y }, { x: pointer.x, y: pointer.y })) return
          this.activatePoint(pointer.worldX, pointer.worldY)
        })
        this.input.on('wheel', (_pointer: unknown, _objects: unknown, _dx: number, dy: number) => {
          const camera = this.cameras.main
          camera.setZoom(Phaser.Math.Clamp(camera.zoom * (dy > 0 ? 0.9 : 1.1), 0.25, 5))
          this.applyScroll(clampCameraScroll(this.cameraState()))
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
      /** Camera size and rendered world size for the current view. */
      cameraState(): CameraState {
        const width = mode.value === 'world' ? props.map.width : props.map.quadrant_size
        const height = mode.value === 'world' ? props.map.height : props.map.quadrant_size
        const camera = this.cameras.main
        // Phaser's `scrollX` is not the visible world edge once zoomed: the
        // world view is `scrollX + (width - width/zoom) / 2`. The pure camera
        // model speaks in visible-world coordinates, so convert here.
        return {
          scrollX: camera.scrollX + (camera.width - camera.width / camera.zoom) / 2,
          scrollY: camera.scrollY + (camera.height - camera.height / camera.zoom) / 2,
          zoom: camera.zoom,
          viewportWidth: camera.width, viewportHeight: camera.height,
          worldWidth: width * TILE_SIZE, worldHeight: height * TILE_SIZE,
        }
      }
      applyScroll(scroll: { scrollX: number; scrollY: number }): void {
        const camera = this.cameras.main
        camera.scrollX = scroll.scrollX - (camera.width - camera.width / camera.zoom) / 2
        camera.scrollY = scroll.scrollY - (camera.height - camera.height / camera.zoom) / 2
        this.publishGeometry()
      }
      /** Fit the whole view, then centre it inside the recorded bounds. */
      fitView(width: number, height: number): void {
        const camera = this.cameras.main
        camera.setZoom(Math.min(640 / (width * TILE_SIZE), 480 / (height * TILE_SIZE)) * 0.94)
        this.applyScroll(centerCameraOn(this.cameraState(), width * TILE_SIZE / 2, height * TILE_SIZE / 2))
      }
      /** Reset zoom and scroll to the fitted view; local, like every pan. */
      recenter(): void {
        const width = mode.value === 'world' ? props.map.width : props.map.quadrant_size
        const height = mode.value === 'world' ? props.map.height : props.map.quadrant_size
        this.fitView(width, height)
        this.viewKey = `${mode.value}:${width}:${height}:${region.value}`
      }
      pan(dx: number, dy: number): void {
        this.applyScroll(panCamera(this.cameraState(), dx, dy))
      }
      /** Scroll the minimum distance that brings the focus cursor into view. */
      follow(): void {
        const point = focusPoint(props.map, props.world, mode.value, region.value, focus.value, activePositions.value)
        if (point === null) return
        this.applyScroll(revealPoint(this.cameraState(), point.x, point.y, TILE_SIZE * 2))
      }
      /** What a click on the canvas means: person marker first, then tile. */
      activatePoint(worldX: number, worldY: number): void {
        const hit = this.hits.find((person) =>
          (person.x - worldX) ** 2 + (person.y - worldY) ** 2 <= (TILE_SIZE * 0.75) ** 2)
        if (hit !== undefined) {
          emit('intent', selectionIntentForPerson(hit.id))
          return
        }
        const tile = tileAtWorldPoint(props.map, mode.value, region.value, worldX, worldY)
        if (tile === null) return
        if (mode.value === 'world') {
          // Doc 09 §4: a world-view region click opens that quadrant, as today.
          region.value = tile.region
          mode.value = 'quadrant'
          return
        }
        emit('intent', selectionIntentForTile(tile))
      }
      /** Read-only geometry for browser tests; it cannot change state. */
      publishGeometry() {
        if (disposed || !container.value) return
        const camera = this.cameras.main
        const view = camera.worldView
        // Read-only projection of what the quadrant actually painted, so a
        // browser test can assert mixed local terrain without reading pixels.
        const activeLocal = mode.value === 'quadrant' &&
          localMap.value !== null && localMap.value.region === region.value
          ? localMap.value
          : null
        const local = {
          status: localStatus.value,
          region: activeLocal?.region ?? null,
          distinct_terrains: activeLocal === null
            ? 0
            : new Set(activeLocal.tiles.map((index) => activeLocal.legend[index])).size,
          crossings: activeLocal === null
            ? 0
            : activeLocal.walkable.filter((walkable, index) =>
              walkable && activeLocal.legend[activeLocal.tiles[index]!] === 'river').length,
          places: activeLocal?.places.length ?? 0,
        }
        const activePage = activePositions.value
        // Read-only projection of the derived positions so a browser smoke can
        // assert a marker moved along a walkable path without reading pixels.
        const positionsView = {
          status: positionsStatus.value,
          requested_tick: requestedTick.value,
          region: activePage?.region ?? null,
          tick: activePage?.positions.tick ?? null,
          retained: activePage?.positions.retained ?? null,
          people: activePage?.positions.people?.map((person) => ({
            person: person.person,
            x: person.x,
            y: person.y,
            anchor: person.anchor,
            path: person.path,
          })) ?? null,
          occupancy: activePage?.positions.occupancy ?? null,
          unknown: activePage?.positions.unknown ?? null,
          in_transit_unknown: activePage?.positions.inTransitUnknown ?? null,
        }
        const geometry = JSON.stringify({
          mode: mode.value, region: region.value, tileSize: TILE_SIZE,
          worldView: { x: view.x, y: view.y, width: view.width, height: view.height },
          camera: { width: camera.width, height: camera.height },
          game: { width: this.scale.width, height: this.scale.height },
          zoom: camera.zoom,
          focus: focus.value,
          // Read-only projection of the path strokes actually painted, so a
          // browser smoke can assert all paths are drawn without reading pixels.
          paths: { drawn: this.pathsDrawn, selected: this.pathsSelected },
          local,
          positions: positionsView,
        })
        if (geometry === this.geometryKey) return
        this.geometryKey = geometry
        container.value.setAttribute('data-map-geometry', geometry)
      }
      override update() { this.publishGeometry() }
      paint() {
        this.pathsDrawn = 0
        this.pathsSelected = null
        if (disposed || !validRegion.value) return
        this.tweens.killAll()
        this.tilemap?.destroy()
        this.children.removeAll(true)
        this.hits = []
        const width = mode.value === 'world' ? props.map.width : props.map.quadrant_size
        const height = mode.value === 'world' ? props.map.height : props.map.quadrant_size
        // Only a grid validated for this exact region replaces the uniform
        // paint; a loading or failed read keeps rendering the region terrain.
        const activeLocal = mode.value === 'quadrant' &&
          localMap.value !== null && localMap.value.region === region.value
          ? localMap.value
          : null
        const data = Array.from({ length: height }, (_, y) => Array.from({ length: width }, (_, x) => {
          if (mode.value === 'world') return terrains.indexOf(props.map.cells[y * width + x]!)
          if (activeLocal !== null) {
            const index = y * activeLocal.width + x
            const terrain = activeLocal.legend[activeLocal.tiles[index]!]!
            const crossing = terrain === 'river' && activeLocal.walkable[index] === true
            return crossing ? FORD_INDEX : terrains.indexOf(terrain)
          }
          return terrains.indexOf(props.map.cells[region.value - 1]!)
        }))
        this.tilemap = this.make.tilemap({ data, tileWidth: TILE_SIZE, tileHeight: TILE_SIZE })
        const tileset = this.tilemap.addTilesetImage('lab-terrain', 'lab-terrain', TILE_SIZE, TILE_SIZE, 0, 0, 0)
        if (!tileset) throw new Error('Cannot construct laboratory tileset')
        this.tilemap.createLayer(0, tileset, 0, 0)
        const key = `${mode.value}:${width}:${height}:${region.value}`
        if (key !== this.viewKey) {
          this.fitView(width, height)
          this.viewKey = key
        }
        for (const facility of props.map.facilities) {
          if (mode.value === 'quadrant' && facility.region !== region.value) continue
          const x = mode.value === 'world' ? ((facility.region - 1) % props.map.width) * TILE_SIZE + TILE_SIZE / 2 : facility.x * TILE_SIZE + TILE_SIZE / 2
          const y = mode.value === 'world' ? Math.floor((facility.region - 1) / props.map.width) * TILE_SIZE + TILE_SIZE / 2 : facility.y * TILE_SIZE + TILE_SIZE / 2
          this.add.rectangle(x, y, 12, 12, colors.facility).setStrokeStyle(2, colors.facilityStroke)
          if (mode.value === 'quadrant') this.add.text(x + 8, y - 8, facility.kind, { fontSize: '11px', color: colors.labelInk, backgroundColor: colors.labelGround })
        }
        // Every person whose derived path walks at least two tiles is drawn,
        // not only the selected one, so the quadrant shows the traffic that the
        // markers move through. The helper orders by person id and moves the
        // selected stroke last, so its thicker style sits on top. This is a
        // drawing of the same derived path, never a decision input.
        const strokes = mode.value === 'quadrant'
          ? pathStrokes(people.value, region.value, props.selection.person)
          : []
        this.pathsDrawn = strokes.length
        this.pathsSelected = strokes.find((stroke) => stroke.selected)?.person ?? null
        for (const stroke of strokes) {
          const line = this.add.graphics()
          line.lineStyle(
            stroke.selected ? 3 : 2,
            stroke.selected ? colors.selection : colors.path,
            stroke.selected ? 0.7 : 0.45,
          )
          line.strokePoints(stroke.points.map(([tileX, tileY]) => new Phaser.Geom.Point(
            tileX * TILE_SIZE + TILE_SIZE / 2,
            tileY * TILE_SIZE + TILE_SIZE / 2,
          )), false, false)
        }
        for (const person of mode.value === 'world' ? knownPeople.value : people.value) {
          if (mode.value === 'quadrant' && person.region !== region.value) continue
          const local = person as typeof person & {
            x?: number
            y?: number
            path?: readonly (readonly [number, number])[]
          }
          if (mode.value === 'quadrant' && (local.x === undefined || local.y === undefined)) continue
          const endX = mode.value === 'world'
            ? ((person.region - 1) % props.map.width) * TILE_SIZE + TILE_SIZE / 2
            : local.x! * TILE_SIZE + TILE_SIZE / 2
          const endY = mode.value === 'world'
            ? Math.floor((person.region - 1) / props.map.width) * TILE_SIZE + TILE_SIZE / 2
            : local.y! * TILE_SIZE + TILE_SIZE / 2
          // While running, the marker interpolates the recorded presentation
          // path during the tick interval. Paused and stepped views show the
          // confirmed end tile. The path is never used for a decision.
          const path = local.path ?? []
          const tween = mode.value === 'quadrant' && props.running === true && path.length >= 2
          const start = tween ? path[0]! : null
          const x = start === null ? endX : start[0] * TILE_SIZE + TILE_SIZE / 2
          const y = start === null ? endY : start[1] * TILE_SIZE + TILE_SIZE / 2
          const color = person.membership === null ? colors.markerIndependent : typeof person.membership === 'number' ? colors.terrains[person.membership % colors.terrains.length]! : colors.markerUnknown
          const marker = this.add.circle(x, y, 4, color)
            .setStrokeStyle(person.detained ? 2 : 1, person.dead ? colors.markerDead : colors.markerStroke)
          if (tween && (x !== endX || y !== endY)) {
            this.tweens.add({
              targets: marker,
              x: endX,
              y: endY,
              duration: Math.max(16, Math.round(1000 / Math.max(1, props.speedTicksPerSecond ?? 1))),
              ease: 'Linear',
            })
          }
          this.hits.push({ id: Number(person.id), x: endX, y: endY })
          // Thirty labels on adjacent tiles overlap into an unreadable band, so
          // the quadrant labels only the selected person; the inspector keeps
          // every recorded ID available as text.
          if (mode.value === 'quadrant' && Number(person.id) === props.selection.person) {
            this.add.text(endX + 8, endY - 8, `${person.dead ? 'X' : person.detained ? 'D' : person.membership === null ? 'I' : ''}${person.id}`,
              { fontSize: '10px', color: colors.labelInk, backgroundColor: colors.labelGround })
          }
        }
        this.paintSelection()
        this.paintFocus()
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
      /**
       * The keyboard focus cursor is a separate amber outline. It is drawn
       * after the selection so both are visible, and never relies on colour
       * alone: it is an outline around the focused tile or marker.
       */
      paintFocus() {
        const current = focus.value
        if (current === null) return
        if (current.kind === 'tile') {
          if (!tileVisibleInView(mode.value, region.value, current.tile)) return
          const centre = tileCenter(props.map, mode.value, current.tile)
          if (centre === null) return
          const size = current.tile.x === null || current.tile.y === null
            ? (mode.value === 'world' ? TILE_SIZE : props.map.quadrant_size * TILE_SIZE)
            : TILE_SIZE
          this.add.rectangle(centre.x, centre.y, size + 2, size + 2).setStrokeStyle(2, colors.focus)
          return
        }
        const placement = this.hits.find((person) => person.id === current.person)
        if (placement !== undefined) {
          this.add.circle(placement.x, placement.y, 12).setStrokeStyle(2, colors.focus)
          return
        }
        // Regional person without a recorded local placement: outline the region.
        const marker = regionalPeople(props.map, props.world)
          .find((person) => Number(person.id) === current.person)
        if (marker !== undefined && mode.value === 'quadrant' && marker.region === region.value) {
          const size = props.map.quadrant_size * TILE_SIZE
          this.add.rectangle(size / 2, size / 2, size - 6, size - 6).setStrokeStyle(2, colors.focus)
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
    <p>{{ knownPeople.length }} confirmed regional positions / {{ totalPeople ?? 'unknown' }} recorded people. The quadrant shows {{ people.length }} local placements: derived anchors when the server records them, otherwise the stable spawn placement. Regional moves do not imply a local tile.</p>
    <div class="controls">
      <button @click="mode = 'world'">World map</button>
      <button :disabled="!validRegion" @click="mode = 'quadrant'">Quadrant</button>
      <label>Map region <input v-model.number="region" type="number" min="1" :max="map.cells.length" step="1"></label>
      <button type="button" :aria-pressed="arrowMode === 'cursor'" @click="toggleArrowMode">
        Arrow keys: {{ arrowMode === 'pan' ? 'pan' : 'move tile cursor' }}
      </button>
      <button type="button" @click="recentreMap">Recentre</button>
      <span>{{ mode }} · region {{ region }} · wheel to zoom</span>
    </div>
    <p class="map-hint">Click a person marker to inspect them. In world view, click a region to open its quadrant; in a quadrant, click a tile to inspect it. Escape clears the selection.</p>
    <p id="tile-map-keyboard-hint" class="map-hint">
      Keyboard: focus the map, then arrow keys pan the camera; Shift+Arrow or the
      arrow-mode button moves the tile focus cursor. n and p move between the
      region’s person markers in ID order. Enter or Space selects what is focused;
      Escape clears the focus cursor first, then the selection. A drag pans the
      camera; a press shorter than a few pixels stays a click.
    </p>
    <p class="map-focus" aria-live="polite" aria-atomic="true" data-map-focus-status>{{ focusStatus }}</p>
    <p class="map-status" role="status">{{ selectionText }}</p>
    <p v-if="localNote !== null" class="map-local-note" role="status" data-local-map-status>{{ localNote }}</p>
    <p v-if="positionsNote !== null" class="map-positions-note" role="status" data-local-positions-status>{{ positionsNote }}</p>
    <p v-if="error" role="alert">Map renderer unavailable: {{ error }}</p>
    <div ref="container" class="lab-map-canvas" role="img"
      :aria-label="`${mode} tile map, region ${region}. ${FOCUS_DESCRIPTION}`"
      tabindex="0" aria-describedby="tile-map-keyboard-hint"
      aria-keyshortcuts="ArrowLeft ArrowRight ArrowUp ArrowDown Enter Space n p Escape"
      @keydown="onMapKeydown"></div>
    <p>Terrain: plain · forest · mountain · river · rural · urban; a walkable river tile is a ford or bridge. Markers: I independent, D detained, X dead; membership colors retain separate status labels. In a quadrant only the selected person carries an ID label; the inspector lists everyone recorded at the region. In a quadrant every person whose recorded path walks at least two tiles is drawn as a thin tinted line, and the selected person keeps the thicker line in the selection colour; width and colour both separate them. The selection colour is white on the dark theme, dark ink on the light theme: a ring in it marks the selected person and an outline in it marks the selected tile; an amber outline marks the keyboard focus cursor. None depends on color alone.</p>
    <p>Activities update at logical locations; map markers move when a journey is confirmed. Generated names are display labels; original names and IDs remain in the recorded state.</p>
  </section>
</template>

<style scoped>
.lab-map-canvas { width: 100%; aspect-ratio: 4 / 3; background: var(--surface-panel); overflow: hidden; touch-action: none; }
.lab-map-canvas :deep(canvas) { display: block; }
/* A visible focus ring on the map region itself, not on the internal canvas. */
.lab-map-canvas:focus-visible { box-shadow: var(--focus-ring); outline: 2px solid var(--teal-400); outline-offset: 2px; }
.map-hint, .map-status, .map-focus { font-size: 0.78rem; color: var(--ink-muted); }
.map-status { color: var(--ink-soft); }
.map-focus { color: var(--amber-300); }
.map-local-note { font-size: 0.78rem; color: var(--state-unknown); }
.map-positions-note { font-size: 0.78rem; color: var(--state-unknown); }
</style>
