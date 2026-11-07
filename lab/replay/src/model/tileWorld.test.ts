import { expect, it } from 'vitest'
import { parseLocalPositions } from './localPositions'
import { parseTileWorld, placedPeople, regionalPeople } from './tileWorld'

const map = () => ({
  schema_version: 1, source: 'generated.v1', seed: 42,
  width: 2, height: 2, quadrant_size: 32,
  cells: ['plain', 'forest', 'river', 'urban'], facilities: [],
  spawns: [{ person: 101, region: 1, x: 2, y: 3 }],
})

it('gives generated people stable readable names while preserving recorded custom names and IDs', () => {
  const world = { people: { 1: { name: 'Person 1' }, 2: { name: 'Bruno recorded' } },
    movement: { positions: { 1: { known_at: 1 }, 2: { known_at: 1 } } } }
  const before = JSON.stringify(world)
  expect(regionalPeople(parseTileWorld(map()), world)).toMatchObject([
    { id: '1', name: 'Ana Silva' }, { id: '2', name: 'Bruno recorded' },
  ])
  expect(JSON.stringify(world)).toBe(before)
})

it('tracks confirmed regional moves without inventing local tiles or requiring a spawn', () => {
  const parsed = parseTileWorld(map())
  const world = { people: { 101: { name: 'Ada' }, 102: { name: 'Bo' }, 103: {}, 104: {}, 105: {} },
    movement: { positions: { 101: { known_at: 2 }, 102: { known_at: 3 }, 103: 'unknown',
      104: { in_transit: { journey_id: 1 } }, 105: { known_at: 99 }, 999: { known_at: 1 } } } }
  expect(regionalPeople(parsed, world)).toMatchObject([{ id: '101', region: 2 }, { id: '102', region: 3 }])
  expect(regionalPeople(parsed, world).every(person => !('x' in person) && !('y' in person))).toBe(true)
  expect(placedPeople(parsed, world)).toEqual([])
})

it('validates the addon map without inventing missing geometry', () => {
  expect(parseTileWorld(map())).toMatchObject({ width: 2, height: 2 })
  for (const invalid of [undefined, { ...map(), cells: [] }, { ...map(), schema_version: 2 }, { ...map(), quadrant_size: 0 }]) {
    expect(() => parseTileWorld(invalid)).toThrow()
  }
  expect(() => parseTileWorld({ ...map(), spawns: [map().spawns[0], map().spawns[0]] })).toThrow()
  expect(() => parseTileWorld({ ...map(), spawns: [{ person: 101, region: 1, x: 32, y: 0 }] })).toThrow()
  expect(() => parseTileWorld({ ...map(), quadrant_size: 1_000_000 })).toThrow()
  const many = { ...map(), spawns: Array.from({ length: 3000 }, (_, id) => ({ person: id + 1, region: 1, x: id % 32, y: Math.floor(id / 32) % 32 })) }
  expect(parseTileWorld(many).spawns).toHaveLength(3000)
})

it('only places real people whose current known region matches the declared placement', () => {
  const parsed = parseTileWorld(map())
  const world = { people: { 101: { name: 'Ada', life: 'alive', legal_status: 'free', relations: { membership: null } } }, movement: { positions: { 101: 'unknown' } } }
  expect(placedPeople(parsed, world)).toEqual([])
  const known = structuredClone(world)
  Object.assign(known.movement.positions, { 101: { known_at: 1 } })
  expect(placedPeople(parsed, known)).toMatchObject([{ id: '101', name: 'Ada', region: 1, x: 2, y: 3 }])
  Object.assign(known.movement.positions, { 101: { known_at: 2 } })
  expect(placedPeople(parsed, known)).toEqual([])
  expect(placedPeople(parsed, { people: {}, movement: { positions: { 101: { known_at: 1 } } } })).toEqual([])
})

it('uses derived local positions when the route records them, keeping the spawn fallback', () => {
  const parsedMap = parseTileWorld(map())
  const world = {
    people: {
      101: { name: 'Ada', life: 'alive', legal_status: 'free', relations: { membership: null } },
      102: { name: 'Bo', life: 'alive', legal_status: 'free', relations: { membership: 7 } },
      103: { name: 'Cy', life: 'alive', legal_status: 'free', relations: { membership: null } },
    },
    movement: { positions: {
      101: { known_at: 1 }, 102: { in_transit: { journey_id: 1 } }, 103: 'unknown',
    } },
  }
  const page = (body: Record<string, unknown>) => {
    const result = parseLocalPositions({
      schema_version: 1, instance_id: 'i', epoch: 1, region: 1, tick: 4,
      retained: { from: 1, to: 4 },
      occupancy: [{ x: 5, y: 6, count: 1 }, { x: 7, y: 8, count: 1 }],
      unknown: [103], in_transit_unknown: [],
      ...body,
    }, parsedMap, 1)
    if (!result.ok) throw new Error(result.error)
    return result.value
  }

  const derived = page({ people: [
    { person: 101, x: 5, y: 6, anchor: 'place:market', path: [[4, 6], [5, 6]] },
    { person: 102, x: 7, y: 8, anchor: 'edge', path: [] },
  ] })
  expect(placedPeople(parsedMap, world, derived)).toMatchObject([
    { id: '101', region: 1, x: 5, y: 6, anchor: 'place:market', path: [[4, 6], [5, 6]] },
    { id: '102', region: 1, x: 7, y: 8, anchor: 'edge', path: [] },
  ])

  // A non-retained tick falls back to the stable spawn placement, never an
  // invented derived tile.
  const unavailable = page({ people: null, occupancy: null, unknown: null, in_transit_unknown: null })
  expect(placedPeople(parsedMap, world, unavailable)).toMatchObject([
    { id: '101', region: 1, x: 2, y: 3 },
  ])

  // A retained tick that records nobody in this region really is empty.
  expect(placedPeople(parsedMap, world, page({ people: [], occupancy: [], unknown: [103] }))).toEqual([])
  // No derived page at all (a replay) keeps the spawn fallback.
  expect(placedPeople(parsedMap, world, null)).toMatchObject([
    { id: '101', region: 1, x: 2, y: 3 },
  ])
})
