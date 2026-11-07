import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import TileInspector from './TileInspector.vue'
import { LOCAL_MAP_COST_TABLE_VERSION, LOCAL_MAP_SOURCE, parseLocalMap, type LocalTerrainState } from '../model/localMap'
import { readTileInspector } from '../model/mapSelection'
import { parseTileWorld } from '../model/tileWorld'

/**
 * The tile inspector shows where the local terrain came from: a seeded
 * derivation or an authored Tiled `local:<region>` layer. An older server omits
 * the member, and the inspector must say `generated` rather than invent a third
 * source or leave the row blank.
 */
const map = parseTileWorld({
  schema_version: 1, source: 'generated.v1', seed: 42,
  width: 2, height: 2, quadrant_size: 4,
  cells: ['plain', 'forest', 'river', 'urban'],
  facilities: [],
  spawns: [],
})

function raw(terrainSource?: 'generated' | 'authored'): Record<string, unknown> {
  return {
    schema_version: 1,
    region: 1,
    width: 4,
    height: 4,
    source: LOCAL_MAP_SOURCE,
    ...(terrainSource === undefined ? {} : { terrain_source: terrainSource }),
    legend: ['plain', 'forest', 'mountain', 'river', 'rural', 'urban'],
    tiles: [
      0, 0, 1, 1,
      0, 0, 0, 1,
      0, 0, 0, 0,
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
      1, 1, 1, 2,
      1, 1, 1, 1,
      1, 1, 1, 1,
    ],
    places: [],
    gathering: { x: 2, y: 2 },
    cost_table_version: LOCAL_MAP_COST_TABLE_VERSION,
  }
}

function localState(terrainSource?: 'generated' | 'authored'): LocalTerrainState {
  return {
    region: 1,
    status: 'loaded',
    localMap: parseLocalMap(raw(terrainSource), map, 1),
    message: null,
  }
}

async function render(terrainSource?: 'generated' | 'authored'): Promise<string> {
  const view = readTileInspector(map, {}, { region: 1, x: 2, y: 0 })
  const app = createSSRApp({
    render: () => h(TileInspector, { view, local: localState(terrainSource) }),
  })
  return renderToString(app)
}

describe('tile inspector terrain source', () => {
  it('labels an authored local layer as authored', async () => {
    const html = await render('authored')
    expect(html).toContain('Terrain source')
    expect(html).toContain('authored (Tiled local layer)')
    expect(html).not.toContain('generated (seeded)')
  })

  it('labels a seeded derivation as generated', async () => {
    const html = await render('generated')
    expect(html).toContain('Terrain source')
    expect(html).toContain('generated (seeded)')
  })

  it('treats an older server that omits the member as generated', async () => {
    const html = await render()
    expect(html).toContain('generated (seeded)')
  })
})
