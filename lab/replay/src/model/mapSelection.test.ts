import { describe, expect, it } from 'vitest'

import { parseTileWorld } from './tileWorld'
import {
  NO_SELECTION,
  TILE_SIZE,
  clearOnEscape,
  focusRegionForPerson,
  formatTile,
  parseTile,
  readTileInspector,
  selectPerson,
  selectTile,
  selectionIntentForPerson,
  selectionIntentForTile,
  tileAtWorldPoint,
  tileCenter,
  tileInMap,
  tileVisibleInView,
} from './mapSelection'

/**
 * Map selection is presentation state only: which person or tile the visitor
 * asked to inspect, and which region the map should show. Nothing here may
 * produce a host/runtime command, and nothing is inferred from colour,
 * adjacency or a missing field.
 */
function map() {
  return parseTileWorld({
    schema_version: 1, source: 'generated.v1', seed: 42,
    width: 2, height: 2, quadrant_size: 32,
    cells: ['plain', 'forest', 'river', 'urban'],
    facilities: [
      { id: 'depot-1', kind: 'depot', region: 2, x: 3, y: 4 },
      { id: 'farm-2', kind: 'farm', region: 2, x: 5, y: 5 },
      { id: 'well-4', kind: 'well', region: 4, x: 0, y: 0 },
    ],
    spawns: [{ person: 101, region: 2, x: 3, y: 4 }],
  })
}

function world() {
  return {
    tick: 9,
    people: {
      101: {
        name: 'Ada Recorded', life: 'alive', legal_status: 'free',
        relations: { membership: null },
      },
      102: { name: 'Bo Detained', life: 'alive', legal_status: { detained: { since: 3 } },
        relations: { membership: 2 } },
    },
    movement: { positions: { 101: { known_at: 2 }, 102: { known_at: 2 } } },
  }
}

describe('tile specification', () => {
  it('round-trips a region-level and a local tile through the hash syntax', () => {
    expect(formatTile({ region: 3, x: null, y: null })).toBe('3')
    expect(parseTile('3')).toEqual({ region: 3, x: null, y: null })
    expect(formatTile({ region: 3, x: 4, y: 5 })).toBe('3.4.5')
    expect(parseTile('3.4.5')).toEqual({ region: 3, x: 4, y: 5 })
    expect(parseTile('3.0.0')).toEqual({ region: 3, x: 0, y: 0 })
  })

  it('rejects malformed tile coordinates instead of coercing them', () => {
    for (const text of [null, undefined, '', '0', '-1', 'abc', '1.2', '1.2.3.4',
      '1.x.3', '1.2.x', '1..3', '1.3.', '1.99999999999999999999.0']) {
      expect(parseTile(text)).toBeNull()
    }
  })

  it('refuses to serialise half a local coordinate', () => {
    expect(() => formatTile({ region: 2, x: 4, y: null })).toThrow()
    expect(() => formatTile({ region: 2, x: null, y: 4 })).toThrow()
  })

  it('validates a tile against this map document, never guessing a region', () => {
    const parsed = map()
    expect(tileInMap(parsed, { region: 1, x: null, y: null })).toBe(true)
    expect(tileInMap(parsed, { region: 4, x: 31, y: 31 })).toBe(true)
    expect(tileInMap(parsed, { region: 5, x: null, y: null })).toBe(false)
    expect(tileInMap(parsed, { region: 2, x: 32, y: 0 })).toBe(false)
    expect(tileInMap(parsed, { region: 2, x: null, y: 4 })).toBe(false)
  })
})

describe('pointer to tile', () => {
  it('maps a world-view click to the region cell', () => {
    const parsed = map()
    expect(tileAtWorldPoint(parsed, 'world', 1, TILE_SIZE + 8, 8))
      .toEqual({ region: 2, x: null, y: null })
    expect(tileAtWorldPoint(parsed, 'world', 1, TILE_SIZE * 1 + 8, TILE_SIZE + 8))
      .toEqual({ region: 4, x: null, y: null })
  })

  it('maps a quadrant click to the region plus local coordinates', () => {
    const parsed = map()
    expect(tileAtWorldPoint(parsed, 'quadrant', 2, 3 * TILE_SIZE + 8, 4 * TILE_SIZE + 8))
      .toEqual({ region: 2, x: 3, y: 4 })
  })

  it('returns no tile for a click outside the rendered geometry', () => {
    const parsed = map()
    expect(tileAtWorldPoint(parsed, 'world', 1, -1, 4)).toBeNull()
    expect(tileAtWorldPoint(parsed, 'world', 1, 2 * TILE_SIZE, 4)).toBeNull()
    expect(tileAtWorldPoint(parsed, 'quadrant', 2, 32 * TILE_SIZE, 4)).toBeNull()
    expect(tileAtWorldPoint(parsed, 'quadrant', 9, 4, 4)).toBeNull()
  })

  it('draws a selected tile only in the view that actually shows its region', () => {
    expect(tileVisibleInView('world', 1, { region: 2, x: null, y: null })).toBe(true)
    expect(tileVisibleInView('quadrant', 1, { region: 1, x: 3, y: 4 })).toBe(true)
    expect(tileVisibleInView('quadrant', 1, { region: 2, x: 3, y: 4 })).toBe(false)
    expect(tileVisibleInView('quadrant', 1, { region: 2, x: null, y: null })).toBe(false)
  })

  it('centres a tile consistently for drawing and for text coordinates', () => {
    const parsed = map()
    expect(tileCenter(parsed, 'world', { region: 4, x: null, y: null })).toEqual({ x: 24, y: 24 })
    expect(tileCenter(parsed, 'quadrant', { region: 2, x: 3, y: 4 })).toEqual({ x: 56, y: 72 })
    expect(tileCenter(parsed, 'quadrant', { region: 2, x: null, y: null })).toBeNull()
  })
})

describe('tile inspector facts', () => {
  it('shows the recorded region, world cell, terrain, facilities and people', () => {
    const view = readTileInspector(map(), world(), { region: 2, x: 3, y: 4 })
    expect(view.kind).toBe('tile')
    if (view.kind !== 'tile') return
    expect(view).toMatchObject({
      region: 2, worldColumn: 1, worldRow: 0, x: 3, y: 4,
      terrain: 'forest', localTerrain: null, positionsRecorded: true,
      facilitiesState: 'known', peopleState: 'known',
    })
    expect(view.facilities).toEqual([{ id: 'depot-1', kind: 'depot', x: 3, y: 4 }])
    expect(view.tilePeople).toMatchObject([{ id: '101', name: 'Ada Recorded', membership: null, dead: false, detained: false }])
    expect(view.regionPeople.map((person) => person.id).sort()).toEqual(['101', '102'])
    expect(view.regionPeople.find((person) => person.id === '102')).toMatchObject({
      membership: 2, detained: true, dead: false,
    })
  })

  it('lists every facility recorded in the region when no local tile is selected', () => {
    const view = readTileInspector(map(), world(), { region: 2, x: null, y: null })
    if (view.kind !== 'tile') throw new Error('expected a tile')
    expect(view.x).toBeNull()
    expect(view.y).toBeNull()
    expect(view.facilities.map((facility) => facility.id).sort()).toEqual(['depot-1', 'farm-2'])
    expect(view.tilePeople).toEqual([])
    expect(view.regionPeople.map((person) => person.id).sort()).toEqual(['101', '102'])
  })

  it('never invents local terrain or a local person from an adjacency or a colour', () => {
    const view = readTileInspector(map(), world(), { region: 2, x: 7, y: 7 })
    if (view.kind !== 'tile') throw new Error('expected a tile')
    // The document records one terrain per region; it records no per-tile terrain.
    expect(view.terrain).toBe('forest')
    expect(view.localTerrain).toBeNull()
    expect(view.facilities).toEqual([])
    expect(view.facilitiesState).toBe('zero')
    expect(view.tilePeople).toEqual([])
    expect(view.regionPeople.length).toBe(2)
  })

  it('distinguishes a recorded empty tile from an unknown position registry', () => {
    const noPositions = { ...world(), movement: {} }
    const view = readTileInspector(map(), noPositions, { region: 2, x: 3, y: 4 })
    if (view.kind !== 'tile') throw new Error('expected a tile')
    expect(view.positionsRecorded).toBe(false)
    expect(view.peopleState).toBe('unknown')
    expect(view.regionPeople).toEqual([])
    expect(view.tilePeople).toEqual([])
  })

  it('reports an out-of-map or unrecorded map selection as unknown', () => {
    expect(readTileInspector(map(), world(), null)).toEqual({ kind: 'none' })
    expect(readTileInspector(map(), world(), { region: 9, x: null, y: null }).kind).toBe('unknown')
    expect(readTileInspector(map(), world(), { region: 2, x: 40, y: 40 }).kind).toBe('unknown')
    expect(readTileInspector(undefined, world(), { region: 2, x: null, y: null }).kind).toBe('unknown')
  })
})

describe('inspector to map focus', () => {
  it('focuses the recorded region of a selected person', () => {
    expect(focusRegionForPerson(map(), world(), 101)).toBe(2)
    expect(focusRegionForPerson(map(), world(), 102)).toBe(2)
  })

  it('declines to invent a location when the position is unknown', () => {
    const parsed = map()
    expect(focusRegionForPerson(parsed, { movement: { positions: { 101: 'unknown' } } }, 101)).toBeNull()
    expect(focusRegionForPerson(parsed, { movement: { positions: { 101: { in_transit: { journey_id: 1 } } } } }, 101)).toBeNull()
    expect(focusRegionForPerson(parsed, { movement: { positions: { 101: { known_at: 99 } } } }, 101)).toBeNull()
    expect(focusRegionForPerson(parsed, { movement: {} }, 101)).toBeNull()
    expect(focusRegionForPerson(parsed, world(), null)).toBeNull()
    expect(focusRegionForPerson(parsed, world(), 404)).toBeNull()
  })
})

describe('shared selection', () => {
  const tile = { region: 2, x: 3, y: 4 }

  it('keeps one selection kind at a time', () => {
    expect(selectPerson(4)).toEqual({ person: 4, tile: null })
    expect(selectTile(tile)).toEqual({ person: null, tile })
    expect(selectPerson(null)).toEqual(NO_SELECTION)
    expect(selectTile(null)).toEqual(NO_SELECTION)
  })

  it('clears the whole selection on Escape only', () => {
    const selected = selectPerson(4)
    expect(clearOnEscape('Escape', selected)).toEqual(NO_SELECTION)
    expect(clearOnEscape('Escape', selectTile(tile))).toEqual(NO_SELECTION)
    expect(clearOnEscape('1', selected)).toBe(selected)
    expect(clearOnEscape('Escape', NO_SELECTION)).toBe(NO_SELECTION)
  })

  it('turns map interactions into selection intents with no command payload', () => {
    const intents = [selectionIntentForPerson(4), selectionIntentForPerson(null), selectionIntentForTile(tile)]
    expect(intents).toEqual([
      { kind: 'select-person', person: 4 },
      { kind: 'clear' },
      { kind: 'select-tile', tile: { region: 2, x: 3, y: 4 } },
    ])
    for (const intent of intents) {
      const keys = Object.keys(intent).sort()
      expect(keys).toEqual(intent.kind === 'clear' ? ['kind']
        : intent.kind === 'select-person' ? ['kind', 'person'] : ['kind', 'tile'])
      // No host/runtime command field may be reachable from a map interaction.
      expect(JSON.stringify(intent)).not.toMatch(/operation|expected_state_version|ticks_per_second|payload|command/i)
    }
  })
})
