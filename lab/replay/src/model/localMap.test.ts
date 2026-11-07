import { describe, expect, it } from 'vitest'

import {
  LOCAL_MAP_COST_TABLE_VERSION,
  LOCAL_MAP_SOURCE,
  localMapPage,
  localTileAt,
  parseLocalMap,
  type LocalMap,
} from './localMap'
import { parseTileWorld, type TileWorld } from './tileWorld'

const world: TileWorld = parseTileWorld({
  schema_version: 1, source: 'generated.v1', seed: 42,
  width: 2, height: 2, quadrant_size: 4,
  cells: ['plain', 'forest', 'river', 'urban'],
  facilities: [{ id: 'market', kind: 'market', region: 1, x: 1, y: 2 }],
  spawns: [],
})

function raw(overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    schema_version: 1,
    region: 1,
    width: 4,
    height: 4,
    source: LOCAL_MAP_SOURCE,
    legend: ['plain', 'forest', 'mountain', 'river', 'rural', 'urban'],
    tiles: [
      0, 0, 1, 1,
      0, 3, 3, 1,
      0, 3, 0, 0,
      4, 4, 0, 0,
    ],
    walkable: [
      true, true, true, true,
      true, true, true, true,
      true, true, true, true,
      true, true, true, true,
    ],
    traversal_cost: [
      1, 1, 2, 2,
      1, 3, 3, 2,
      1, 3, 1, 1,
      1, 1, 1, 1,
    ],
    places: [{ id: 'market', kind: 'market', x: 1, y: 2 }],
    gathering: { x: 2, y: 2 },
    cost_table_version: LOCAL_MAP_COST_TABLE_VERSION,
    ...overrides,
  }
}

function parsed(overrides: Record<string, unknown> = {}): LocalMap {
  return parseLocalMap(raw(overrides), world, 1)
}

describe('local map parsing', () => {
  it('accepts a schema-1 grid that matches the recorded quadrant', () => {
    const local = parsed()
    expect(local.region).toBe(1)
    expect(local.width).toBe(4)
    expect(local.height).toBe(4)
    expect(local.source).toBe(LOCAL_MAP_SOURCE)
    expect(local.costTableVersion).toBe(1)
    expect(local.tiles).toHaveLength(16)
  })

  it('refuses a grid whose geometry is not the recorded quadrant', () => {
    expect(() => parsed({ width: 5 })).toThrow(/geometry/i)
    expect(() => parsed({ height: 3, tiles: [], walkable: [], traversal_cost: [] })).toThrow(/geometry/i)
  })

  it('refuses an unknown source, schema or cost table', () => {
    expect(() => parsed({ source: 'uniform.v1' })).toThrow(/source/i)
    expect(() => parsed({ schema_version: 2 })).toThrow(/schema/i)
    expect(() => parsed({ cost_table_version: 2 })).toThrow(/cost table/i)
  })

  it('reads the terrain source and defaults an older server to generated', () => {
    expect(parsed().terrainSource).toBe('generated')
    expect(parsed({ terrain_source: 'generated' }).terrainSource).toBe('generated')
    expect(parsed({ terrain_source: 'authored' }).terrainSource).toBe('authored')
    expect(() => parsed({ terrain_source: 'blended' })).toThrow(/terrain source/i)
    expect(() => parsed({ terrain_source: null })).toThrow(/terrain source/i)
  })

  it('refuses a legend with unknown or repeated terrain, and an out-of-legend tile', () => {
    expect(() => parsed({ legend: ['plain', 'swamp'] })).toThrow(/legend/i)
    expect(() => parsed({ legend: ['plain', 'plain'] })).toThrow(/legend/i)
    expect(() => parsed({ tiles: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9] })).toThrow(/tile index/i)
  })

  it('refuses an inconsistent walkable/cost pair and a non-boolean walkable flag', () => {
    expect(() => parsed({ traversal_cost: [0, 1, 2, 2, 1, 3, 3, 2, 1, 3, 1, 1, 1, 1, 1, 1] })).toThrow(/cost/i)
    expect(() => parsed({ walkable: [1, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true] })).toThrow(/walkable/i)
  })

  it('refuses a place outside the grid or on an impassable tile', () => {
    expect(() => parsed({ places: [{ id: 'market', kind: 'market', x: 4, y: 0 }] })).toThrow(/place/i)
    expect(() => parsed({
      walkable: [true, true, true, true, true, true, true, true, true, false, true, true, true, true, true, true],
      traversal_cost: [1, 1, 2, 2, 1, 3, 3, 2, 1, 0, 1, 1, 1, 1, 1, 1],
    })).toThrow(/place/i)
  })

  it('refuses a region that does not match the requested one', () => {
    expect(() => parseLocalMap(raw(), world, 2)).toThrow(/region/i)
  })

  it('accepts an optional gathering spot and reads an absent one as null', () => {
    expect(parsed().gathering).toEqual({ x: 2, y: 2 })
    expect(parsed({ gathering: null }).gathering).toBeNull()
    expect(parsed({ gathering: undefined }).gathering).toBeNull()
  })

  it('refuses a malformed gathering spot instead of guessing one', () => {
    expect(() => parsed({ gathering: [2, 2] })).toThrow(/gathering/i)
    expect(() => parsed({ gathering: { x: 9, y: 0 } })).toThrow(/gathering/i)
    expect(() => parsed({ gathering: { x: 2, y: -1 } })).toThrow(/gathering/i)
    expect(() => parsed({ gathering: { x: 2 } })).toThrow(/gathering/i)
    expect(() => parsed({ gathering: { x: '2', y: 2 } })).toThrow(/gathering/i)
    expect(() => parsed({
      gathering: { x: 0, y: 0 },
      walkable: [false, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true],
      traversal_cost: [0, 1, 2, 2, 1, 3, 3, 2, 1, 3, 1, 1, 1, 1, 1, 1],
    })).toThrow(/gathering/i)
  })
})

describe('local tile projection', () => {
  it('projects terrain, walkability, cost and place from the parsed grid', () => {
    const local = parsed()
    expect(localTileAt(local, 2, 0)).toEqual({
      terrain: 'forest', walkable: true, traversalCost: 2, crossing: false, place: null,
    })
    expect(localTileAt(local, 2, 1)).toEqual({
      terrain: 'river', walkable: true, traversalCost: 3, crossing: true, place: null,
    })
    expect(localTileAt(local, 1, 2)).toEqual({
      terrain: 'river', walkable: true, traversalCost: 3, crossing: true, place: { id: 'market', kind: 'market', x: 1, y: 2 },
    })
    expect(localTileAt(local, 2, 2)).toEqual({
      terrain: 'plain', walkable: true, traversalCost: 1, crossing: false, place: null,
    })
    expect(localTileAt(local, 4, 0)).toBeNull()
  })
})

describe('local map page envelope', () => {
  const page = {
    schema_version: 1,
    instance_id: 'local-test',
    epoch: 3,
    region: 1,
    local_map: raw(),
  }

  it('reads the envelope and its local grid', () => {
    expect(localMapPage(page, world)).toEqual({
      ok: true,
      value: { schemaVersion: 1, instanceId: 'local-test', epoch: 3, region: 1, localMap: parsed() },
    })
  })

  it('reports a malformed envelope instead of inventing a grid', () => {
    expect(localMapPage({ ...page, schema_version: 2 }, world).ok).toBe(false)
    expect(localMapPage({ ...page, instance_id: '' }, world).ok).toBe(false)
    expect(localMapPage({ ...page, epoch: -1 }, world).ok).toBe(false)
    expect(localMapPage({ ...page, region: 4 }, world).ok).toBe(false)
    expect(localMapPage({ ...page, local_map: null }, world).ok).toBe(false)
    expect(localMapPage(null, world).ok).toBe(false)
  })
})
