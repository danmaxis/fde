/**
 * Map selection and tile inspection.
 *
 * Doc 09 §4–§6: a selected region or tile shows only what the map document and
 * the snapshot record. Nothing is inferred from colour, from a neighbouring
 * tile or from a missing field: a terrain that is not recorded stays unknown,
 * and an absent position registry is unknown rather than an empty tile.
 *
 * The module is pure. A map interaction produces a `SelectionIntent` — a
 * presentation selection — and never a host/runtime command payload.
 */
import { boundedInteger, isRecord, safeCount } from './live'
import { personDisplayName } from './personNames'
import type { ChipState } from './stateChip'
import {
  placedPeople,
  regionalPeople,
  terrains,
  type Terrain,
  type TileWorld,
} from './tileWorld'

/** Renderer cell size in world units; the map document records no other unit. */
export const TILE_SIZE = 16

export interface MapTile {
  /** Region id, 1-based, exactly as the map document records it. */
  readonly region: number
  /** Local quadrant coordinates; both null for a region-level selection. */
  readonly x: number | null
  readonly y: number | null
}

export interface MapSelection {
  readonly person: number | null
  readonly tile: MapTile | null
}

export const NO_SELECTION: MapSelection = { person: null, tile: null }

export interface TileFacilityFact {
  readonly id: string
  readonly kind: string
  readonly x: number
  readonly y: number
}

export interface TilePersonFact {
  readonly id: string
  readonly name: string
  readonly membership: number | null
  readonly dead: boolean
  readonly detained: boolean
}

export type TileInspectorView =
  | { readonly kind: 'none' }
  | { readonly kind: 'unknown', readonly message: string }
  | {
    readonly kind: 'tile'
    readonly region: number
    /** The region's column/row in the world grid, from the recorded width. */
    readonly worldColumn: number
    readonly worldRow: number
    readonly x: number | null
    readonly y: number | null
    readonly quadrantSize: number
    /** The terrain the map document records for this region. */
    readonly terrain: Terrain
    /** No per-tile terrain is recorded; null is the honest value. */
    readonly localTerrain: null
    readonly facilities: readonly TileFacilityFact[]
    readonly facilitiesState: ChipState
    readonly regionPeople: readonly TilePersonFact[]
    readonly tilePeople: readonly TilePersonFact[]
    readonly positionsRecorded: boolean
    readonly peopleState: ChipState
  }

/**
 * Read a tile specification from the URL hash. Syntax only: whether the region
 * exists is a question for the map document (`tileInMap`).
 */
export function parseTile(value: unknown): MapTile | null {
  if (typeof value !== 'string') return null
  const match = /^([1-9]\d*)(?:\.(\d+)\.(\d+))?$/.exec(value.trim())
  if (!match) return null
  const region = Number(match[1])
  if (!safeCount(region) || region < 1) return null
  if (match[2] === undefined || match[3] === undefined) return { region, x: null, y: null }
  const x = Number(match[2])
  const y = Number(match[3])
  if (!safeCount(x) || !safeCount(y)) return null
  return { region, x, y }
}

/** Serialise a tile for the URL hash; half a local coordinate is a bug. */
export function formatTile(tile: MapTile): string {
  if (tile.x === null && tile.y === null) return String(tile.region)
  if (tile.x === null || tile.y === null) throw new Error('A tile selects both local coordinates or neither')
  return `${tile.region}.${tile.x}.${tile.y}`
}

/** Validate a tile against the recorded map geometry. */
export function tileInMap(map: TileWorld, tile: MapTile): boolean {
  if (!boundedInteger(tile.region, 1, map.cells.length)) return false
  if (tile.x === null && tile.y === null) return true
  if (tile.x === null || tile.y === null) return false
  return boundedInteger(tile.x, 0, map.quadrant_size - 1) &&
    boundedInteger(tile.y, 0, map.quadrant_size - 1)
}

/** Convert a click in Phaser world units into the tile the map rendered there. */
export function tileAtWorldPoint(
  map: TileWorld,
  mode: 'world' | 'quadrant',
  region: number,
  worldX: number,
  worldY: number,
): MapTile | null {
  if (!Number.isFinite(worldX) || !Number.isFinite(worldY)) return null
  const x = Math.floor(worldX / TILE_SIZE)
  const y = Math.floor(worldY / TILE_SIZE)
  if (mode === 'world') {
    if (x < 0 || y < 0 || x >= map.width || y >= map.height) return null
    return { region: y * map.width + x + 1, x: null, y: null }
  }
  if (!tileInMap(map, { region, x: 0, y: 0 })) return null
  if (x < 0 || y < 0 || x >= map.quadrant_size || y >= map.quadrant_size) return null
  return { region, x, y }
}

/** A tile outside the visible region must not be drawn onto another region. */
export function tileVisibleInView(
  mode: 'world' | 'quadrant',
  region: number,
  tile: MapTile,
): boolean {
  return mode === 'world' || tile.region === region
}

/** Centre of a tile in its rendered world units; null when not drawable. */
export function tileCenter(
  map: TileWorld,
  mode: 'world' | 'quadrant',
  tile: MapTile,
): { x: number; y: number } | null {
  if (!tileInMap(map, tile)) return null
  if (mode === 'world') {
    const column = (tile.region - 1) % map.width
    const row = Math.floor((tile.region - 1) / map.width)
    return { x: column * TILE_SIZE + TILE_SIZE / 2, y: row * TILE_SIZE + TILE_SIZE / 2 }
  }
  if (tile.x === null || tile.y === null) return null
  return { x: tile.x * TILE_SIZE + TILE_SIZE / 2, y: tile.y * TILE_SIZE + TILE_SIZE / 2 }
}

function personFacts(people: ReturnType<typeof regionalPeople>): TilePersonFact[] {
  return people.map((person) => ({
    id: person.id,
    name: person.name,
    membership: typeof person.membership === 'number' ? person.membership : null,
    dead: person.dead,
    detained: person.detained,
  }))
}

/**
 * Project one tile. `map === undefined` means the snapshot records no map at
 * all, which is different from a region the map does not contain.
 */
export function readTileInspector(
  map: TileWorld | undefined,
  world: unknown,
  tile: MapTile | null,
): TileInspectorView {
  if (tile === null) return { kind: 'none' }
  if (map === undefined) {
    return { kind: 'unknown', message: 'This snapshot records no map document, so no tile can be read.' }
  }
  if (!tileInMap(map, tile)) {
    return {
      kind: 'unknown',
      message: `This map document records no tile ${formatTile(tile)}. Nothing is invented for it.`,
    }
  }
  const region = tile.region
  const facilities = map.facilities
    .filter((facility) => facility.region === region &&
      (tile.x === null || (facility.x === tile.x && facility.y === tile.y)))
    .map((facility) => ({ id: facility.id, kind: facility.kind, x: facility.x, y: facility.y }))
  const worldRecord = isRecord(world) ? world : {}
  const peopleRecorded = isRecord(worldRecord.people)
  const positions = isRecord(worldRecord.movement) && isRecord(worldRecord.movement.positions)
    ? worldRecord.movement.positions
    : null
  const positionsRecorded = peopleRecorded && positions !== null
  const regional = positionsRecorded ? regionalPeople(map, world) : []
  const regionPeople = personFacts(regional.filter((person) => person.region === region))
  const tilePeople = tile.x === null || tile.y === null
    ? []
    : personFacts(placedPeople(map, world).filter((person) =>
      person.region === region && person.x === tile.x && person.y === tile.y))
  const peopleState: ChipState = !positionsRecorded
    ? 'unknown'
    : regionPeople.length + tilePeople.length > 0 ? 'known' : 'zero'
  return {
    kind: 'tile',
    region,
    worldColumn: (region - 1) % map.width,
    worldRow: Math.floor((region - 1) / map.width),
    x: tile.x,
    y: tile.y,
    quadrantSize: map.quadrant_size,
    terrain: map.cells[region - 1]!,
    localTerrain: null,
    facilities,
    facilitiesState: facilities.length > 0 ? 'known' : 'zero',
    regionPeople,
    tilePeople,
    positionsRecorded,
    peopleState,
  }
}

/** The recorded region of a person, or null when the snapshot does not know it. */
export function focusRegionForPerson(
  map: TileWorld,
  world: unknown,
  personId: number | null,
): number | null {
  if (personId === null || !isRecord(world)) return null
  const movement = isRecord(world.movement) ? world.movement : null
  const positions = movement !== null && isRecord(movement.positions) ? movement.positions : null
  if (positions === null) return null
  const position = positions[String(personId)]
  if (!isRecord(position)) return null
  return boundedInteger(position.known_at, 1, map.cells.length) ? position.known_at : null
}

/** Selecting a tile asks the map for that tile's region, when it exists. */
export function focusRegionForTile(map: TileWorld, tile: MapTile | null): number | null {
  return tile !== null && tileInMap(map, tile) ? tile.region : null
}

export function selectPerson(person: number | null): MapSelection {
  return person !== null && Number.isSafeInteger(person) && person >= 1
    ? { person, tile: null }
    : NO_SELECTION
}

export function selectTile(tile: MapTile | null): MapSelection {
  return tile === null ? NO_SELECTION : { person: null, tile }
}

/** Escape clears the whole selection; any other key leaves it untouched. */
export function clearOnEscape(key: string, current: MapSelection): MapSelection {
  if (key !== 'Escape') return current
  return current.person === null && current.tile === null ? current : NO_SELECTION
}

/**
 * The only thing a map interaction may produce. Deliberately a closed union:
 * there is no field for an operation, an expected version or a command payload.
 */
export type SelectionIntent =
  | { readonly kind: 'select-person'; readonly person: number }
  | { readonly kind: 'select-tile'; readonly tile: MapTile }
  | { readonly kind: 'clear' }

export function selectionIntentForPerson(person: number | null): SelectionIntent {
  return person !== null && Number.isSafeInteger(person) && person >= 1
    ? { kind: 'select-person', person }
    : { kind: 'clear' }
}

export function selectionIntentForTile(tile: MapTile): SelectionIntent {
  return { kind: 'select-tile', tile }
}
