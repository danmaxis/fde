import { describe, expect, it } from 'vitest'

import { parseTileWorld } from './tileWorld'
import {
  DRAG_THRESHOLD,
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
  type CameraState,
} from './mapKeyboard'

/**
 * Map pan, camera clamping, keyboard focus and announcement text are pure
 * presentation helpers. They never produce a host/runtime command, and an
 * unknown fact (an uncovered camera axis, a missing position registry) stays
 * unknown instead of being coerced to zero.
 */
function map() {
  return parseTileWorld({
    schema_version: 1, source: 'generated.v1', seed: 42,
    width: 4, height: 3, quadrant_size: 4,
    cells: [
      'plain', 'forest', 'river', 'urban',
      'rural', 'mountain', 'plain', 'forest',
      'urban', 'river', 'rural', 'plain',
    ],
    facilities: [{ id: 'depot-1', kind: 'depot', region: 2, x: 1, y: 1 }],
    spawns: [
      { person: 7, region: 2, x: 1, y: 1 },
      { person: 3, region: 2, x: 2, y: 2 },
      { person: 9, region: 1, x: 0, y: 0 },
    ],
  })
}

function world() {
  return {
    tick: 9,
    people: {
      '7': {
        name: 'Bo Detained', life: 'alive', health: 'healthy',
        legal_status: { detained: { since: 3 } }, relations: { membership: 2 },
      },
      '3': { name: 'Ada Recorded', life: 'alive', health: 'healthy', legal_status: 'free',
        relations: { membership: null } },
      '9': { name: 'Caio Unknown', life: 'alive', legal_status: 'free', relations: { membership: null } },
    },
    movement: { positions: { '7': { known_at: 2 }, '3': { known_at: 2 }, '9': { known_at: 1 } } },
  }
}

function camera(over: Partial<CameraState> = {}): CameraState {
  return {
    scrollX: 0, scrollY: 0, zoom: 1,
    viewportWidth: 640, viewportHeight: 480,
    worldWidth: 512, worldHeight: 512,
    ...over,
  }
}

describe('camera clamping and pan', () => {
  it('keeps the visible rectangle inside the world bounds', () => {
    expect(clampCameraScroll(camera({ zoom: 2, scrollX: 999, scrollY: -50 })))
      .toEqual({ scrollX: 192, scrollY: 0 })
    expect(clampCameraScroll(camera({ zoom: 2, scrollX: 40, scrollY: 60 })))
      .toEqual({ scrollX: 40, scrollY: 60 })
  })

  it('centres a world smaller than the viewport instead of pinning it to zero', () => {
    // 640/0.5 = 1280 and 480/0.5 = 960 are wider and taller than the 512 world.
    expect(clampCameraScroll(camera({ zoom: 0.5, scrollX: 99, scrollY: -99 })))
      .toEqual({ scrollX: -384, scrollY: -224 })
  })

  it('pans by a world delta and clamps at the edge', () => {
    expect(panCamera(camera({ zoom: 2 }), PAN_STEP, PAN_STEP)).toEqual({ scrollX: 32, scrollY: 32 })
    expect(panCamera(camera({ zoom: 2, scrollX: 0 }), -PAN_STEP, 0)).toEqual({ scrollX: 0, scrollY: 0 })
    expect(panCamera(camera({ zoom: 2, scrollX: 190, scrollY: 270 }), PAN_STEP, PAN_STEP))
      .toEqual({ scrollX: 192, scrollY: 272 })
    expect(PAN_STEP).toBeGreaterThan(0)
  })

  it('centres and reveals a point without inventing a camera origin', () => {
    expect(centerCameraOn(camera({ zoom: 2 }), 256, 256)).toEqual({ scrollX: 96, scrollY: 136 })
    expect(revealPoint(camera({ zoom: 2 }), 400, 300)).toEqual({ scrollX: 80, scrollY: 60 })
    expect(revealPoint(camera({ zoom: 2 }), 400, 300, 16)).toEqual({ scrollX: 96, scrollY: 76 })
    expect(revealPoint(camera({ zoom: 2, scrollX: 100, scrollY: 100 }), 150, 150))
      .toEqual({ scrollX: 100, scrollY: 100 })
  })

  it('treats a drag past a few pixels as a pan and a shorter one as a click', () => {
    expect(DRAG_THRESHOLD).toBe(4)
    expect(dragExceeded({ x: 0, y: 0 }, { x: 4, y: 0 })).toBe(false)
    expect(dragExceeded({ x: 0, y: 0 }, { x: 0, y: 4 })).toBe(false)
    expect(dragExceeded({ x: 0, y: 0 }, { x: 5, y: 0 })).toBe(true)
    expect(dragExceeded({ x: 0, y: 0 }, { x: 3, y: 3 })).toBe(true)
    expect(dragExceeded({ x: 0, y: 0 }, { x: 3, y: 3 }, 6)).toBe(false)
  })
})

describe('map key resolution', () => {
  it('pans with arrows by default and moves the focus cursor when asked', () => {
    expect(resolveMapKey({ key: 'ArrowRight' }, { arrowMode: 'pan' }))
      .toEqual({ kind: 'pan', dx: 1, dy: 0 })
    expect(resolveMapKey({ key: 'ArrowUp' }, { arrowMode: 'pan' }))
      .toEqual({ kind: 'pan', dx: 0, dy: -1 })
    expect(resolveMapKey({ key: 'ArrowRight' }, { arrowMode: 'cursor' }))
      .toEqual({ kind: 'focus', dx: 1, dy: 0 })
    expect(resolveMapKey({ key: 'ArrowLeft', shiftKey: true }, { arrowMode: 'pan' }))
      .toEqual({ kind: 'focus', dx: -1, dy: 0 })
  })

  it('maps activation, marker movement and focus clearing', () => {
    expect(resolveMapKey({ key: 'Enter' }, { arrowMode: 'pan' })).toEqual({ kind: 'activate' })
    expect(resolveMapKey({ key: ' ' }, { arrowMode: 'pan' })).toEqual({ kind: 'activate' })
    expect(resolveMapKey({ key: 'n' }, { arrowMode: 'pan' }))
      .toEqual({ kind: 'person', direction: 'next' })
    expect(resolveMapKey({ key: 'P' }, { arrowMode: 'pan' }))
      .toEqual({ kind: 'person', direction: 'previous' })
    expect(resolveMapKey({ key: 'Escape' }, { arrowMode: 'pan' })).toEqual({ kind: 'clear-focus' })
  })

  it('ignores modified keys, other keys and typing in a field', () => {
    expect(resolveMapKey({ key: 'ArrowRight', ctrlKey: true }, { arrowMode: 'pan' })).toBeNull()
    expect(resolveMapKey({ key: 'ArrowRight', metaKey: true }, { arrowMode: 'pan' })).toBeNull()
    expect(resolveMapKey({ key: 'ArrowRight', altKey: true }, { arrowMode: 'pan' })).toBeNull()
    expect(resolveMapKey({ key: 'x' }, { arrowMode: 'pan' })).toBeNull()
    expect(resolveMapKey({ key: 'ArrowRight', target: { tagName: 'INPUT' } }, { arrowMode: 'pan' })).toBeNull()
    expect(resolveMapKey({ key: 'n', target: { isContentEditable: true } }, { arrowMode: 'pan' })).toBeNull()
  })
})

describe('tile focus movement', () => {
  it('starts at the centre of the quadrant and clamps at its edge', () => {
    const parsed = map()
    expect(initialTileFocus(parsed, 'quadrant', 2)).toEqual({ region: 2, x: 2, y: 2 })
    expect(initialTileFocus(parsed, 'world', 6)).toEqual({ region: 6, x: null, y: null })
    let tile = initialTileFocus(parsed, 'quadrant', 2)
    tile = moveTileFocus(parsed, 'quadrant', 2, tile, 1, 0)
    expect(tile).toEqual({ region: 2, x: 3, y: 2 })
    expect(moveTileFocus(parsed, 'quadrant', 2, tile, 1, 0)).toEqual({ region: 2, x: 3, y: 2 })
    expect(moveTileFocus(parsed, 'quadrant', 2, tile, 0, -9)).toEqual({ region: 2, x: 3, y: 0 })
  })

  it('moves region cells in the world view without wrapping across rows', () => {
    const parsed = map()
    expect(moveTileFocus(parsed, 'world', 1, { region: 1, x: null, y: null }, 1, 0))
      .toEqual({ region: 2, x: null, y: null })
    expect(moveTileFocus(parsed, 'world', 1, { region: 4, x: null, y: null }, 1, 0))
      .toEqual({ region: 4, x: null, y: null })
    expect(moveTileFocus(parsed, 'world', 1, { region: 4, x: null, y: null }, 0, 1))
      .toEqual({ region: 8, x: null, y: null })
    expect(moveTileFocus(parsed, 'world', 1, { region: 1, x: null, y: null }, -1, -1))
      .toEqual({ region: 1, x: null, y: null })
  })

  it('normalises a stale focus from another region instead of carrying its coordinates', () => {
    const parsed = map()
    expect(moveTileFocus(parsed, 'quadrant', 2, { region: 3, x: 3, y: 3 }, 0, 0))
      .toEqual({ region: 2, x: 2, y: 2 })
  })
})

describe('person marker order', () => {
  it('lists the markers in the current view sorted by stable numeric ID', () => {
    const parsed = map()
    expect(markerOrder(parsed, world(), 'quadrant', 2).map((marker) => marker.id)).toEqual([3, 7])
    expect(markerOrder(parsed, world(), 'world', 1).map((marker) => marker.id)).toEqual([3, 7, 9])
    expect(markerOrder(parsed, world(), 'quadrant', 2)[1]).toEqual({ id: 7, region: 2, x: 1, y: 1 })
  })

  it('returns no marker when the snapshot records no positions', () => {
    expect(markerOrder(map(), { people: { 7: { name: 'Bo' } }, movement: {} }, 'world', 1)).toEqual([])
  })

  it('steps with wrap-around and starts at either end', () => {
    expect(stepMarker([3, 7], 3, 'next')).toBe(7)
    expect(stepMarker([3, 7], 7, 'next')).toBe(3)
    expect(stepMarker([3, 7], 3, 'previous')).toBe(7)
    expect(stepMarker([3, 7], null, 'next')).toBe(3)
    expect(stepMarker([3, 7], null, 'previous')).toBe(7)
    expect(stepMarker([3, 7], 99, 'next')).toBe(3)
    expect(stepMarker([], 3, 'next')).toBeNull()
  })
})

describe('camera follows the focus cursor', () => {
  it('points at the focused tile, then at the focused person placement or region', () => {
    const parsed = map()
    const world9 = world()
    expect(focusPoint(parsed, world9, 'quadrant', 2, { kind: 'tile', tile: { region: 2, x: 1, y: 1 } }))
      .toEqual({ x: 24, y: 24 })
    expect(focusPoint(parsed, world9, 'quadrant', 2, { kind: 'person', person: 7 }))
      .toEqual({ x: 24, y: 24 })
    expect(focusPoint(parsed, world9, 'world', 1, { kind: 'person', person: 7 }))
      .toEqual({ x: 24, y: 8 })
    // Region 3 has no local placement for person 9; the region centre is honest.
    const regionalOnly = { ...world9, movement: { positions: { ...world9.movement.positions, '9': { known_at: 3 } } } }
    expect(focusPoint(parsed, regionalOnly, 'quadrant', 3, { kind: 'person', person: 9 }))
      .toEqual({ x: 32, y: 32 })
    expect(focusPoint(parsed, { ...world9, movement: { positions: { '7': 'unknown' } } }, 'world', 1,
      { kind: 'person', person: 7 })).toBeNull()
  })
})

describe('aria-live announcements', () => {
  it('announces a focused tile from the same recorded facts as the inspector', () => {
    const text = tileAnnouncement(map(), world(), { region: 2, x: 1, y: 1 })
    expect(text).toBe('Tile focus: region 2, x 1, y 1. Terrain Forest. ' +
      'Facilities: 1 recorded (depot depot-1). People: 1 recorded on this local tile, 2 at this region.')
  })

  it('keeps an unknown position registry unknown instead of announcing zero', () => {
    const text = tileAnnouncement(map(), { ...world(), movement: {} }, { region: 2, x: 1, y: 1 })
    expect(text).toContain('People: unknown; this snapshot records no movement positions')
    expect(text).not.toMatch(/People: 0\b/)
  })

  it('announces a tile the map does not record as unknown', () => {
    expect(tileAnnouncement(map(), world(), { region: 99, x: null, y: null }))
      .toBe('Tile focus: unknown. This map document records no tile 99. Nothing is invented for it.')
    expect(tileAnnouncement(undefined, world(), { region: 2, x: null, y: null }))
      .toContain('Tile focus: unknown. This snapshot records no map document')
  })

  it('announces a focused person from the inspector fact rows, unknown included', () => {
    expect(personAnnouncement(world(), 7)).toBe(
      'Person focus: #7 Bo Detained · Membership: organization 2 · Life: Alive · Health: Healthy · ' +
      'Legal status: In custody since tick 3 · Employment: none recorded · Regional position: region 2.')
    expect(personAnnouncement({ people: { 3: { name: 'Ada' } }, movement: {} }, 3))
      .toContain('Regional position: not recorded')
    expect(personAnnouncement(world(), 999))
      .toBe('Person focus: #999 is not recorded in this snapshot.')
    expect(personAnnouncement(world(), 3)).toContain('Membership: independent')
  })
})
