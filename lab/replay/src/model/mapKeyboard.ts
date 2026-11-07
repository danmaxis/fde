/**
 * Map pan, camera clamping, keyboard focus and announcements.
 *
 * Doc 09 §4–§5 and §10: the camera and the focus cursor are presentation
 * state. They are not in the URL hash, they send no request, and they never
 * produce a host/runtime command. The pure helpers here decide what a drag, an
 * arrow key or Enter means *for the renderer only*; the component renders what
 * they return.
 *
 * An unknown fact stays unknown: a world smaller than the viewport is centred
 * instead of pretending it has a pannable origin, and a snapshot without a
 * movement registry announces presence as unknown rather than zero.
 */
import { TILE_SIZE, readTileInspector, tileCenter, type MapTile } from './mapSelection'
import { readPersonInspector } from './personInspector'
import { placedPeople, regionalPeople, type TileWorld } from './tileWorld'
import type { LocalPositionsPage } from './localPositions'

/** World units moved by one arrow-key pan. Two recorded tiles, no invented rate. */
export const PAN_STEP = 32

/**
 * Screen pixels a pointer may travel before a press becomes a pan. Four pixels
 * separates a shaky click from a deliberate drag; below it the click selects.
 */
export const DRAG_THRESHOLD = 4

export interface CameraState {
  /** Top-left of the visible world rectangle, in world units. */
  readonly scrollX: number
  readonly scrollY: number
  readonly zoom: number
  /** Camera size in CSS pixels (Phaser's `camera.width`/`height`). */
  readonly viewportWidth: number
  readonly viewportHeight: number
  /** Rendered map size in world units. */
  readonly worldWidth: number
  readonly worldHeight: number
}

export interface CameraScroll {
  readonly scrollX: number
  readonly scrollY: number
}

function finite(value: number): boolean {
  return Number.isFinite(value)
}

function clamp(value: number, minimum: number, maximum: number): number {
  return Math.min(Math.max(value, minimum), maximum)
}

function safeZoom(zoom: number): number {
  return finite(zoom) && zoom > 0 ? zoom : 1
}

/** A view larger than the world is centred, never pinned to a zero origin. */
function clampAxis(scroll: number, view: number, world: number): number {
  if (!finite(scroll) || !finite(view) || !finite(world) || world < 0) return 0
  if (view >= world) return (world - view) / 2
  return clamp(scroll, 0, world - view)
}

/** Keep the visible world rectangle inside the rendered map. */
export function clampCameraScroll(state: CameraState): CameraScroll {
  const zoom = safeZoom(state.zoom)
  const viewWidth = state.viewportWidth / zoom
  const viewHeight = state.viewportHeight / zoom
  return {
    scrollX: clampAxis(state.scrollX, viewWidth, state.worldWidth),
    scrollY: clampAxis(state.scrollY, viewHeight, state.worldHeight),
  }
}

/** Pan by a world-unit delta, then clamp to the map bounds. */
export function panCamera(state: CameraState, dx: number, dy: number): CameraScroll {
  return clampCameraScroll({
    ...state,
    scrollX: state.scrollX + (finite(dx) ? dx : 0),
    scrollY: state.scrollY + (finite(dy) ? dy : 0),
  })
}

/** Put a world point in the centre of the view, then clamp. */
export function centerCameraOn(state: CameraState, x: number, y: number): CameraScroll {
  const zoom = safeZoom(state.zoom)
  return clampCameraScroll({
    ...state,
    scrollX: x - state.viewportWidth / (2 * zoom),
    scrollY: y - state.viewportHeight / (2 * zoom),
  })
}

/**
 * Scroll the minimum distance that brings a point into the view with `margin`
 * world units to spare. Used to make the camera follow the focus cursor.
 */
export function revealPoint(state: CameraState, x: number, y: number, margin = 0): CameraScroll {
  const zoom = safeZoom(state.zoom)
  const viewWidth = state.viewportWidth / zoom
  const viewHeight = state.viewportHeight / zoom
  const safeMargin = finite(margin) && margin > 0 ? margin : 0
  let scrollX = state.scrollX
  let scrollY = state.scrollY
  if (finite(x)) {
    if (x - safeMargin < scrollX) scrollX = x - safeMargin
    else if (x + safeMargin > scrollX + viewWidth) scrollX = x + safeMargin - viewWidth
  }
  if (finite(y)) {
    if (y - safeMargin < scrollY) scrollY = y - safeMargin
    else if (y + safeMargin > scrollY + viewHeight) scrollY = y + safeMargin - viewHeight
  }
  return clampCameraScroll({ ...state, scrollX, scrollY })
}

export interface Point {
  readonly x: number
  readonly y: number
}

/** A press that travels further than the threshold is a pan, not a click. */
export function dragExceeded(start: Point, end: Point, threshold = DRAG_THRESHOLD): boolean {
  if (!finite(start.x) || !finite(start.y) || !finite(end.x) || !finite(end.y)) return false
  return Math.hypot(end.x - start.x, end.y - start.y) > threshold
}

export type ArrowMode = 'pan' | 'cursor'

export type MapKeyAction =
  | { readonly kind: 'pan'; readonly dx: number; readonly dy: number }
  | { readonly kind: 'focus'; readonly dx: number; readonly dy: number }
  | { readonly kind: 'activate' }
  | { readonly kind: 'person'; readonly direction: 'next' | 'previous' }
  | { readonly kind: 'clear-focus' }

export interface MapKeyEvent {
  readonly key: string
  readonly shiftKey?: boolean
  readonly ctrlKey?: boolean
  readonly metaKey?: boolean
  readonly altKey?: boolean
  readonly target?: { readonly tagName?: string; readonly isContentEditable?: boolean } | null
}

const ARROWS: Readonly<Record<string, Point>> = {
  ArrowLeft: { x: -1, y: 0 },
  ArrowRight: { x: 1, y: 0 },
  ArrowUp: { x: 0, y: -1 },
  ArrowDown: { x: 0, y: 1 },
}

const FIELD_TAGS = new Set(['INPUT', 'TEXTAREA', 'SELECT'])

/**
 * Resolve one key event for the map. Arrows pan by default; a visible mode or
 * Shift turns them into tile-focus movement. A modified key belongs to the
 * browser, and typing in a field always wins.
 */
export function resolveMapKey(event: MapKeyEvent, options: { readonly arrowMode: ArrowMode }): MapKeyAction | null {
  if (event.ctrlKey === true || event.metaKey === true || event.altKey === true) return null
  const target = event.target
  if (target) {
    if (target.isContentEditable === true) return null
    const tag = target.tagName?.toUpperCase()
    if (tag !== undefined && FIELD_TAGS.has(tag)) return null
  }
  if (event.key === 'Escape') return { kind: 'clear-focus' }
  if (event.key === 'Enter' || event.key === ' ') return { kind: 'activate' }
  const arrow = ARROWS[event.key]
  if (arrow !== undefined) {
    return event.shiftKey === true || options.arrowMode === 'cursor'
      ? { kind: 'focus', dx: arrow.x, dy: arrow.y }
      : { kind: 'pan', dx: arrow.x, dy: arrow.y }
  }
  const letter = event.key.toLowerCase()
  if (letter === 'n') return { kind: 'person', direction: 'next' }
  if (letter === 'p') return { kind: 'person', direction: 'previous' }
  return null
}

function safeRegion(map: TileWorld, region: number): number {
  const rounded = Number.isFinite(region) ? Math.trunc(region) : 1
  return clamp(rounded, 1, map.cells.length)
}

/** Starting tile focus: the region cell in world view, the quadrant centre locally. */
export function initialTileFocus(map: TileWorld, mode: 'world' | 'quadrant', region: number): MapTile {
  const safe = safeRegion(map, region)
  if (mode === 'world') return { region: safe, x: null, y: null }
  const half = Math.floor(map.quadrant_size / 2)
  return { region: safe, x: half, y: half }
}

/**
 * Move the tile focus cursor one step inside the current view. Crossings are
 * clamped, never wrapped, so focus cannot silently jump to another row or
 * region. A focus left over from another view is normalised first.
 */
export function moveTileFocus(
  map: TileWorld,
  mode: 'world' | 'quadrant',
  region: number,
  current: MapTile | null,
  dx: number,
  dy: number,
): MapTile {
  const stepX = Number.isFinite(dx) ? Math.trunc(dx) : 0
  const stepY = Number.isFinite(dy) ? Math.trunc(dy) : 0
  if (mode === 'world') {
    const valid = current !== null && current.x === null && current.y === null &&
      current.region >= 1 && current.region <= map.cells.length
    const base = valid && current !== null ? current : initialTileFocus(map, 'world', region)
    const column = (base.region - 1) % map.width
    const row = Math.floor((base.region - 1) / map.width)
    const nextColumn = clamp(column + stepX, 0, map.width - 1)
    const nextRow = clamp(row + stepY, 0, map.height - 1)
    return { region: nextRow * map.width + nextColumn + 1, x: null, y: null }
  }
  const safe = safeRegion(map, region)
  const valid = current !== null && current.region === safe &&
    current.x !== null && current.y !== null
  const base = valid && current !== null ? current : initialTileFocus(map, 'quadrant', safe)
  return {
    region: safe,
    x: clamp((base.x ?? 0) + stepX, 0, map.quadrant_size - 1),
    y: clamp((base.y ?? 0) + stepY, 0, map.quadrant_size - 1),
  }
}

export interface FocusMarker {
  readonly id: number
  readonly region: number
  readonly x: number | null
  readonly y: number | null
}

/**
 * Person markers in the current view, in stable numeric ID order. The world
 * view lists confirmed regional positions; the quadrant lists only recorded
 * local placements, exactly as the renderer draws them.
 */
export function markerOrder(
  map: TileWorld,
  world: unknown,
  mode: 'world' | 'quadrant',
  region: number,
  positions?: LocalPositionsPage | null,
): FocusMarker[] {
  const source = mode === 'world'
    ? regionalPeople(map, world)
    : placedPeople(map, world, positions).filter((person) => person.region === region)
  return source.flatMap((person) => {
    const id = Number(person.id)
    if (!Number.isSafeInteger(id) || id < 1) return []
    const local = person as typeof person & { x?: number; y?: number }
    return [{
      id,
      region: person.region,
      x: typeof local.x === 'number' ? local.x : null,
      y: typeof local.y === 'number' ? local.y : null,
    }]
  }).sort((left, right) => left.id - right.id)
}

/** Next/previous marker with wrap-around; an unknown current id starts at an end. */
export function stepMarker(
  order: readonly number[],
  current: number | null,
  direction: 'next' | 'previous',
): number | null {
  if (order.length === 0) return null
  const index = current === null ? -1 : order.indexOf(current)
  if (index === -1) return direction === 'next' ? order[0]! : order[order.length - 1]!
  const offset = direction === 'next' ? 1 : -1
  return order[(index + offset + order.length) % order.length]!
}

export type MapFocus =
  | { readonly kind: 'tile'; readonly tile: MapTile }
  | { readonly kind: 'person'; readonly person: number }

/** World point the camera should follow for the current focus, or null when unknown. */
export function focusPoint(
  map: TileWorld,
  world: unknown,
  mode: 'world' | 'quadrant',
  region: number,
  focus: MapFocus | null,
  positions?: LocalPositionsPage | null,
): Point | null {
  if (focus === null) return null
  if (focus.kind === 'tile') return tileCenter(map, mode, focus.tile)
  if (mode === 'world') {
    const marker = regionalPeople(map, world).find((person) => Number(person.id) === focus.person)
    if (marker === undefined) return null
    const column = (marker.region - 1) % map.width
    const row = Math.floor((marker.region - 1) / map.width)
    return { x: column * TILE_SIZE + TILE_SIZE / 2, y: row * TILE_SIZE + TILE_SIZE / 2 }
  }
  const placed = placedPeople(map, world, positions)
    .find((person) => Number(person.id) === focus.person && person.region === region)
  if (placed !== undefined && placed.x !== undefined && placed.y !== undefined) {
    return tileCenter(map, 'quadrant', { region, x: placed.x, y: placed.y })
  }
  // The person is recorded in this region but has no local placement: the
  // region itself is the honest target.
  const regional = regionalPeople(map, world)
    .find((person) => Number(person.id) === focus.person && person.region === region)
  if (regional === undefined) return null
  const size = map.quadrant_size * TILE_SIZE
  return { x: size / 2, y: size / 2 }
}

function terrainLabel(terrain: string): string {
  return terrain.length > 0 ? terrain[0]!.toUpperCase() + terrain.slice(1) : terrain
}

/**
 * Announcement for a focused tile, built from the tile inspector's recorded
 * facts. A missing movement registry is stated as unknown, never as zero.
 */
export function tileAnnouncement(map: TileWorld | undefined, world: unknown, tile: MapTile): string {
  const view = readTileInspector(map, world, tile)
  if (view.kind === 'none') return 'No tile focused.'
  if (view.kind === 'unknown') return `Tile focus: unknown. ${view.message}`
  const where = view.x === null
    ? `region ${view.region}`
    : `region ${view.region}, x ${view.x}, y ${view.y}`
  const facilities: string = view.facilities.length === 0
    ? 'none recorded'
    : `${view.facilities.length} recorded (${view.facilities.map((facility) =>
      `${facility.kind} ${facility.id}`).join(', ')})`
  const people: string = !view.positionsRecorded
    ? 'unknown; this snapshot records no movement positions'
    : view.x === null
      ? `${view.regionPeople.length} recorded at this region`
      : `${view.tilePeople.length} recorded on this local tile, ${view.regionPeople.length} at this region`
  return `Tile focus: ${where}. Terrain ${terrainLabel(view.terrain)}. ` +
    `Facilities: ${facilities}. People: ${people}.`
}

const ANNOUNCED_FACTS = ['Life', 'Health', 'Legal status', 'Employment', 'Regional position'] as const

/**
 * Announcement for a focused person, using the same fact rows the person
 * inspector renders. A fact the snapshot lacks is announced as "not recorded".
 */
export function personAnnouncement(world: unknown, personId: number): string {
  const view = readPersonInspector(world, personId)
  if (view.kind === 'none') return 'No person marker focused.'
  if (view.kind === 'missing') return `Person focus: #${personId} is not recorded in this snapshot.`
  const rows = view.groups.find((group) => group.key === 'fact')?.rows ?? []
  const facts = ANNOUNCED_FACTS.flatMap((label) => {
    const row = rows.find((candidate) => candidate.label === label)
    return row === undefined ? [] : [`${label}: ${row.value}`]
  })
  const membership = view.membership === null
    ? 'independent'
    : view.organizationName ?? `organization ${view.membership}`
  return `Person focus: #${view.personId} ${view.name} · Membership: ${membership} · ${facts.join(' · ')}.`
}
