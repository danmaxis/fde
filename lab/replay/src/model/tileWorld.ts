import { boundedInteger, isRecord, safeCount } from './live'
import { personDisplayName } from './personNames'
import type { LocalPositionsPage } from './localPositions'

export const terrains = ['plain', 'forest', 'mountain', 'river', 'rural', 'urban'] as const
export type Terrain = typeof terrains[number]
export interface Placement { readonly region: number; readonly x: number; readonly y: number }
export interface TileWorld {
  readonly schema_version: 1
  readonly source: 'generated.v1' | 'tiled-json.v1'
  readonly seed: number | null
  readonly width: number
  readonly height: number
  readonly quadrant_size: number
  readonly cells: readonly Terrain[]
  readonly facilities: readonly (Placement & { readonly id: string; readonly kind: string })[]
  readonly spawns: readonly (Placement & { readonly person: number })[]
}

export function parseTileWorld(value: unknown): TileWorld {
  if (!isRecord(value) || value.schema_version !== 1 ||
    !['generated.v1', 'tiled-json.v1'].includes(String(value.source)) ||
    !boundedInteger(value.width, 1, Number.MAX_SAFE_INTEGER) ||
    !boundedInteger(value.height, 1, Number.MAX_SAFE_INTEGER) ||
    !boundedInteger(value.quadrant_size, 1, Number.MAX_SAFE_INTEGER) ||
    (value.seed !== null && !safeCount(value.seed))) throw new Error('Unsupported laboratory map or dimensions')
  const count = value.width * value.height
  // Presentation allocation budget, independent of the engine population.
  // Unsupported geometry remains available through the raw state inspector.
  if (count > 65_536 || value.quadrant_size * value.quadrant_size > 65_536) {
    throw new Error('Map exceeds this renderer’s 65536-tile view budget')
  }
  if (!Number.isSafeInteger(count) || !Array.isArray(value.cells) || value.cells.length !== count ||
    !value.cells.every((cell: unknown) => terrains.includes(cell as Terrain)) ||
    !Array.isArray(value.facilities) || !Array.isArray(value.spawns)) throw new Error('Invalid map geometry or terrain')
  const placed = (entry: unknown) => isRecord(entry) && boundedInteger(entry.region, 1, count) &&
    boundedInteger(entry.x, 0, Number(value.quadrant_size) - 1) && boundedInteger(entry.y, 0, Number(value.quadrant_size) - 1)
  const actors = new Set<number>()
  for (const entry of value.spawns) {
    if (!placed(entry) || !isRecord(entry) || !boundedInteger(entry.person, 1, Number.MAX_SAFE_INTEGER) || actors.has(entry.person)) {
      throw new Error('Invalid or duplicate map spawn')
    }
    actors.add(entry.person)
  }
  const ids = new Set<string>()
  for (const entry of value.facilities) {
    if (!placed(entry) || !isRecord(entry) || typeof entry.id !== 'string' || !entry.id.trim() ||
      typeof entry.kind !== 'string' || !entry.kind.trim() || ids.has(entry.id)) throw new Error('Invalid or duplicate facility')
    ids.add(entry.id)
  }
  return value as unknown as TileWorld
}

/** Regional facts remain displayable after a move, even without local geometry. */
export function regionalPeople(map: TileWorld, world: unknown) {
  if (!isRecord(world) || !isRecord(world.people) || !isRecord(world.movement) || !isRecord(world.movement.positions)) return []
  const people = world.people
  const positions = world.movement.positions
  return Object.entries(people).flatMap(([id, person]) => {
    const position = positions[id]
    if (!isRecord(person) || !isRecord(position) || !boundedInteger(position.known_at, 1, map.cells.length)) return []
    return [personFact(id, person, position.known_at)]
  })
}

/** Display facts shared by the regional projection and a derived local page. */
function personFact(id: string, person: Record<string, unknown>, region: number) {
  const relations = isRecord(person.relations) ? person.relations : undefined
  const membership = relations?.membership
  return {
    id,
    region,
    name: personDisplayName(id, person.name),
    dead: isRecord(person.life) && 'dead' in person.life,
    detained: isRecord(person.legal_status) && 'detained' in person.legal_status,
    membership: membership === null || safeCount(membership) ? membership : undefined,
  }
}

/**
 * Local marker positions for the visible quadrant.
 *
 * A derived positions page is the authority when it records people: it follows
 * the canonical region and includes in-transit walkers at their edge tile. A
 * page that explicitly records no people (`people: null`, a tick outside the
 * ring) or no page at all (a replay) keeps the stable spawn placement, which the
 * design calls the simplified position. Regional moves never invent a tile.
 */
export function placedPeople(
  map: TileWorld,
  world: unknown,
  page?: LocalPositionsPage | null,
) {
  if (page !== undefined && page !== null) {
    if (page.positions.people === null) return spawnFallback(map, world)
    if (!isRecord(world)) return []
    const peopleRecord = world.people
    if (!isRecord(peopleRecord)) return []
    return page.positions.people.flatMap((placement) => {
      const person = peopleRecord[String(placement.person)]
      if (!isRecord(person)) return []
      return [{
        ...personFact(String(placement.person), person, page.region),
        x: placement.x,
        y: placement.y,
        anchor: placement.anchor,
        path: placement.path,
      }]
    })
  }
  return spawnFallback(map, world)
}

/** The stable simplified position: a declared spawn in its own region. */
function spawnFallback(map: TileWorld, world: unknown) {
  const people = new Map(regionalPeople(map, world).map(person => [person.id, person]))
  return map.spawns.flatMap(spawn => {
    const person = people.get(String(spawn.person))
    return person?.region === spawn.region ? [{ ...person, x: spawn.x, y: spawn.y }] : []
  })
}
