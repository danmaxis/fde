/**
 * On-demand local tile map transport (data wave 3, D5a).
 *
 * `GET /api/v1/lab/regions/{id}/local` answers one region's derived grid. This
 * module validates the wire shape strictly against the recorded map document: a
 * grid whose geometry, legend, cost table or places do not agree is a visible
 * failure, never a silently uniform fallback. The grid is presentation only and
 * carries no canonical authority.
 */
import type { HistoryResult } from './eventTimelineHistory'
import { boundedInteger, isRecord, safeCount } from './live'
import { terrains, type Terrain, type TileWorld } from './tileWorld'

export const LOCAL_MAP_SOURCE = 'generated-local.v1' as const
/** Version of the accepted traversal cost table (1/2/4, ford 3, water none). */
export const LOCAL_MAP_COST_TABLE_VERSION = 1 as const

/** Where the local grid's terrain came from; neither source is canonical. */
export type TerrainSource = 'generated' | 'authored'

export interface LocalPlace {
  readonly id: string
  readonly kind: string
  readonly x: number
  readonly y: number
}

/** The region's deterministic social gathering spot, when one is walkable. */
export interface LocalGathering {
  readonly x: number
  readonly y: number
}

export interface LocalMap {
  readonly schemaVersion: 1
  readonly region: number
  readonly width: number
  readonly height: number
  readonly source: typeof LOCAL_MAP_SOURCE
  /** `generated` for the seeded derivation, `authored` for a Tiled layer. */
  readonly terrainSource: TerrainSource
  readonly legend: readonly Terrain[]
  readonly tiles: readonly number[]
  readonly walkable: readonly boolean[]
  readonly traversalCost: readonly number[]
  readonly places: readonly LocalPlace[]
  readonly gathering: LocalGathering | null
  readonly costTableVersion: typeof LOCAL_MAP_COST_TABLE_VERSION
}

export interface LocalMapPage {
  readonly schemaVersion: 1
  readonly instanceId: string
  readonly epoch: number
  readonly region: number
  readonly localMap: LocalMap
}

/** One tile projected for painting and inspection. */
export interface LocalTile {
  readonly terrain: Terrain
  readonly walkable: boolean
  readonly traversalCost: number
  /** A walkable river tile is a ford or bridge. */
  readonly crossing: boolean
  readonly place: LocalPlace | null
}

export type LocalTerrainStatus = 'idle' | 'loading' | 'loaded' | 'error' | 'unavailable'

/** The state one mounted quadrant publishes to its inspector. */
export interface LocalTerrainState {
  readonly region: number
  readonly status: LocalTerrainStatus
  readonly localMap: LocalMap | null
  readonly message: string | null
}

export type LocalFetcher = (region: number) => Promise<HistoryResult<LocalMapPage>>

const KNOWN_TERRAIN = new Set<string>(terrains)

function fail(message: string): never {
  throw new Error(message)
}

/**
 * Validate one local grid against the map document that owns the region. The
 * expected region is explicit so a response for another region cannot paint.
 */
export function parseLocalMap(value: unknown, map: TileWorld, expectedRegion: number): LocalMap {
  if (!isRecord(value)) fail('The local map is not a readable object')
  if (value.schema_version !== 1) fail('Unsupported local map schema')
  if (value.cost_table_version !== LOCAL_MAP_COST_TABLE_VERSION) {
    fail('Unsupported local map cost table')
  }
  if (value.source !== LOCAL_MAP_SOURCE) {
    fail(`Unsupported local map source: ${String(value.source)}`)
  }
  // Older servers predate the member; their grids are always generated.
  let terrainSource: TerrainSource = 'generated'
  if (value.terrain_source !== undefined) {
    if (value.terrain_source !== 'generated' && value.terrain_source !== 'authored') {
      fail(`Unsupported local map terrain source: ${String(value.terrain_source)}`)
    }
    terrainSource = value.terrain_source
  }
  if (!boundedInteger(value.region, 1, map.cells.length)) {
    fail('Invalid local map region')
  }
  if (value.region !== expectedRegion) {
    fail(`The local map records region ${value.region}, not ${expectedRegion}`)
  }
  if (!boundedInteger(value.width, 1, map.quadrant_size) ||
    !boundedInteger(value.height, 1, map.quadrant_size) ||
    value.width !== map.quadrant_size || value.height !== map.quadrant_size) {
    fail('Local map geometry does not match the recorded quadrant')
  }
  const width = map.quadrant_size
  const height = map.quadrant_size
  const count = width * height
  if (!Number.isSafeInteger(count) || count <= 0) fail('Local map geometry is not a safe tile count')

  if (!Array.isArray(value.legend) || value.legend.length === 0 ||
    !value.legend.every((entry: unknown) => typeof entry === 'string' && KNOWN_TERRAIN.has(entry))) {
    fail('Local map legend names an unknown terrain')
  }
  const legend = value.legend as Terrain[]
  if (new Set(legend).size !== legend.length) fail('Local map legend repeats a terrain')

  if (!Array.isArray(value.tiles) || value.tiles.length !== count) {
    fail('Local map tile list does not match the quadrant')
  }
  for (const tile of value.tiles) {
    if (!boundedInteger(tile, 0, legend.length - 1)) {
      fail('Local map tile index is outside the legend')
    }
  }
  if (!Array.isArray(value.walkable) || value.walkable.length !== count ||
    !value.walkable.every((entry: unknown) => typeof entry === 'boolean')) {
    fail('Local map walkable flags do not match the quadrant')
  }
  if (!Array.isArray(value.traversal_cost) || value.traversal_cost.length !== count) {
    fail('Local map traversal costs do not match the quadrant')
  }
  for (let index = 0; index < count; index += 1) {
    const walkable = value.walkable[index] as boolean
    const cost = value.traversal_cost[index]
    if (!boundedInteger(cost, 0, 4)) fail('Local map traversal cost is outside the accepted table')
    if (walkable ? cost < 1 : cost !== 0) {
      fail('Local map traversal cost disagrees with walkability')
    }
  }

  if (!Array.isArray(value.places)) fail('Local map places are not a list')
  const places: LocalPlace[] = []
  const seen = new Set<string>()
  for (const entry of value.places) {
    if (!isRecord(entry) || typeof entry.id !== 'string' || entry.id.trim().length === 0 ||
      typeof entry.kind !== 'string' || entry.kind.trim().length === 0 ||
      !boundedInteger(entry.x, 0, width - 1) || !boundedInteger(entry.y, 0, height - 1)) {
      fail('Local map place is outside the grid or lacks an identity')
    }
    if (seen.has(entry.id)) fail(`Local map place ${entry.id} is repeated`)
    seen.add(entry.id)
    if (value.walkable[entry.y * width + entry.x] !== true) {
      fail(`Local map place ${entry.id} is not walkable`)
    }
    places.push({ id: entry.id, kind: entry.kind, x: entry.x, y: entry.y })
  }

  let gathering: LocalGathering | null = null
  const rawGathering = value.gathering
  if (rawGathering !== undefined && rawGathering !== null) {
    if (!isRecord(rawGathering) ||
      !boundedInteger(rawGathering.x, 0, width - 1) ||
      !boundedInteger(rawGathering.y, 0, height - 1) ||
      value.walkable[rawGathering.y * width + rawGathering.x] !== true) {
      fail('Local map gathering is outside the grid or not walkable')
    }
    gathering = { x: rawGathering.x, y: rawGathering.y }
  }

  return {
    schemaVersion: 1,
    region: value.region,
    width,
    height,
    source: LOCAL_MAP_SOURCE,
    terrainSource,
    legend,
    tiles: value.tiles as number[],
    walkable: value.walkable as boolean[],
    traversalCost: value.traversal_cost as number[],
    places,
    gathering,
    costTableVersion: LOCAL_MAP_COST_TABLE_VERSION,
  }
}

/** Project one tile for painting and the inspector; null outside the grid. */
export function localTileAt(local: LocalMap, x: number, y: number): LocalTile | null {
  if (!boundedInteger(x, 0, local.width - 1) || !boundedInteger(y, 0, local.height - 1)) return null
  const index = y * local.width + x
  const terrain = local.legend[local.tiles[index]!]
  if (terrain === undefined) return null
  const walkable = local.walkable[index] === true
  return {
    terrain,
    walkable,
    traversalCost: local.traversalCost[index] ?? 0,
    crossing: terrain === 'river' && walkable,
    place: local.places.find((place) => place.x === x && place.y === y) ?? null,
  }
}

/** Validate the route envelope; a malformed page is a visible read failure. */
export function localMapPage(value: unknown, map: TileWorld): HistoryResult<LocalMapPage> {
  if (!isRecord(value) || value.schema_version !== 1) {
    return { ok: false, error: 'The local map response is not a readable schema-1 page' }
  }
  if (typeof value.instance_id !== 'string' || value.instance_id.trim().length === 0) {
    return { ok: false, error: 'The local map response records no instance identity' }
  }
  if (!safeCount(value.epoch)) {
    return { ok: false, error: 'The local map response records no readable epoch' }
  }
  if (!boundedInteger(value.region, 1, map.cells.length)) {
    return { ok: false, error: 'The local map response records no readable region' }
  }
  try {
    const localMap = parseLocalMap(value.local_map, map, value.region)
    return {
      ok: true,
      value: {
        schemaVersion: 1,
        instanceId: value.instance_id,
        epoch: value.epoch,
        region: value.region,
        localMap,
      },
    }
  } catch (error) {
    return { ok: false, error: error instanceof Error ? error.message : String(error) }
  }
}
