/**
 * Read-only local positions transport (data wave 3, D5b).
 *
 * `GET /api/v1/lab/regions/{id}/positions?tick=T` answers the derived anchors and
 * presentation A* paths for one retained tick. This module validates the wire
 * shape strictly: a malformed page is a visible read failure, and a tick outside
 * the ring is the explicit `people: null` with its retained range, never an
 * empty list pretending nobody is there.
 *
 * Positions are presentation only. They carry no canonical authority and are
 * never used for a domain decision.
 */
import type { HistoryResult } from './eventTimelineHistory'
import { boundedInteger, isRecord, safeCount } from './live'
import type { TileWorld } from './tileWorld'

export type LocalPositionsStatus = 'idle' | 'loading' | 'loaded' | 'error' | 'unavailable'

export interface LocalPersonPosition {
  readonly person: number
  readonly x: number
  readonly y: number
  readonly anchor: string
  /** Presentation path from the previous anchor to this one; `[]` when none. */
  readonly path: readonly (readonly [number, number])[]
}

export interface LocalOccupancy {
  readonly x: number
  readonly y: number
  readonly count: number
}

export interface LocalRetention {
  readonly from: number | null
  readonly to: number | null
}

/** Where an answer came from: the 64-tick ring or the compact history. */
export type LocalPositionsSource = 'ring' | 'history'
/** Why a tick has no positions. */
export type LocalPositionsRefusal = 'not_retained' | 'future_tick'

/** One tick's answer. `null` members are the explicit "not retained" state. */
export interface LocalPositions {
  readonly tick: number
  readonly retained: LocalRetention
  /** Absent for an older server that sends neither member. */
  readonly source?: LocalPositionsSource | null
  /** Absent for an older server that sends neither member. */
  readonly reason?: LocalPositionsRefusal | null
  readonly people: readonly LocalPersonPosition[] | null
  readonly occupancy: readonly LocalOccupancy[] | null
  readonly unknown: readonly number[] | null
  readonly inTransitUnknown: readonly number[] | null
}

export interface LocalPositionsPage {
  readonly schemaVersion: 1
  readonly instanceId: string
  readonly epoch: number
  readonly region: number
  readonly positions: LocalPositions
}

/** The state one mounted quadrant publishes to its inspector. */
export interface LocalPositionsState {
  readonly region: number | null
  readonly tick: number | null
  readonly status: LocalPositionsStatus
  readonly page: LocalPositionsPage | null
  readonly message: string | null
}

export type LocalPositionsFetcher = (
  region: number,
  tick: number,
) => Promise<HistoryResult<LocalPositionsPage>>

function fail(message: string): never {
  throw new Error(message)
}

function personId(value: unknown): number | null {
  return boundedInteger(value, 1, Number.MAX_SAFE_INTEGER) ? value : null
}

function readRetention(value: unknown): LocalRetention {
  if (!isRecord(value)) fail('The local positions response records no retained range')
  let from: number | null = null
  let to: number | null = null
  if (value.from !== null && value.from !== undefined) {
    if (!safeCount(value.from)) fail('The retained range has no readable start')
    from = value.from
  }
  if (value.to !== null && value.to !== undefined) {
    if (!safeCount(value.to)) fail('The retained range has no readable end')
    to = value.to
  }
  if ((from === null) !== (to === null)) fail('The retained range is only partly recorded')
  if (from !== null && to !== null && from > to) fail('The retained range ends before it starts')
  return { from, to }
}

/**
 * The optional source member. `undefined` is an older server that predates it;
 * `null` is a refusal. Any other value is a parse error, never a guess.
 */
function readSource(value: unknown): LocalPositionsSource | null | undefined {
  if (value === undefined) return undefined
  if (value === null) return null
  if (value === 'ring' || value === 'history') return value
  fail('The local positions response records an unknown source')
}

/** The optional refusal reason, validated with the same strictness. */
function readReason(value: unknown): LocalPositionsRefusal | null | undefined {
  if (value === undefined) return undefined
  if (value === null) return null
  if (value === 'not_retained' || value === 'future_tick') return value
  fail('The local positions response records an unknown refusal reason')
}

function readPeople(value: unknown, quadrant: number): readonly LocalPersonPosition[] | null {
  if (value === null) return null
  if (!Array.isArray(value)) fail('Local positions people are not a list')
  const people: LocalPersonPosition[] = []
  const seen = new Set<number>()
  for (const entry of value) {
    if (!isRecord(entry)) fail('A local position is not a readable object')
    const person = personId(entry.person)
    if (person === null) fail('A local position has no readable person identity')
    if (seen.has(person)) fail(`Local position ${person} is repeated`)
    seen.add(person)
    const x = entry.x
    const y = entry.y
    if (!boundedInteger(x, 0, quadrant - 1) || !boundedInteger(y, 0, quadrant - 1)) {
      fail(`Local position ${person} is outside the quadrant`)
    }
    const anchor = entry.anchor
    if (typeof anchor !== 'string' || anchor.trim().length === 0) {
      fail(`Local position ${person} records no anchor`)
    }
    if (!Array.isArray(entry.path)) fail(`Local position ${person} has no path list`)
    const path: [number, number][] = []
    for (const step of entry.path) {
      if (!Array.isArray(step) || step.length !== 2) {
        fail(`Local position ${person} has a malformed path step`)
      }
      const stepX = step[0]
      const stepY = step[1]
      if (!boundedInteger(stepX, 0, quadrant - 1) || !boundedInteger(stepY, 0, quadrant - 1)) {
        fail(`Local position ${person} has a path step outside the quadrant`)
      }
      path.push([stepX, stepY])
    }
    if (path.length > 0) {
      const last = path[path.length - 1]!
      if (last[0] !== x || last[1] !== y) {
        fail(`Local position ${person} does not end on its own tile`)
      }
      for (let index = 1; index < path.length; index += 1) {
        const previous = path[index - 1]!
        const step = path[index]!
        if (Math.abs(step[0] - previous[0]) + Math.abs(step[1] - previous[1]) !== 1) {
          fail(`Local position ${person} has a path that does not walk between adjacent tiles`)
        }
      }
    }
    people.push({ person, x, y, anchor, path })
  }
  return people
}

function readOccupancy(
  value: unknown,
  quadrant: number,
  peopleCount: number | null,
): readonly LocalOccupancy[] | null {
  if (value === null) return null
  if (!Array.isArray(value)) fail('Local positions occupancy is not a list')
  const occupancy: LocalOccupancy[] = []
  const seen = new Set<string>()
  let total = 0
  for (const entry of value) {
    if (!isRecord(entry)) fail('A local occupancy tile is not a readable object')
    const x = entry.x
    const y = entry.y
    const count = entry.count
    if (!boundedInteger(x, 0, quadrant - 1) || !boundedInteger(y, 0, quadrant - 1) ||
      !boundedInteger(count, 1, Number.MAX_SAFE_INTEGER)) {
      fail('A local occupancy tile is outside the quadrant or has no readable count')
    }
    const key = `${x}:${y}`
    if (seen.has(key)) fail(`Local occupancy repeats tile ${key}`)
    seen.add(key)
    total += count
    occupancy.push({ x, y, count })
  }
  if (peopleCount !== null && total !== peopleCount) {
    fail('Local occupancy does not count the listed people')
  }
  return occupancy
}

function readPeopleList(value: unknown, what: string): readonly number[] | null {
  if (value === null) return null
  if (!Array.isArray(value)) fail(`Local positions ${what} are not a list`)
  const people: number[] = []
  const seen = new Set<number>()
  for (const entry of value) {
    const id = personId(entry)
    if (id === null) fail(`Local positions ${what} name an unreadable person`)
    if (seen.has(id)) fail(`Local positions ${what} repeat person ${id}`)
    seen.add(id)
    people.push(id)
  }
  return people
}

/**
 * Validate one positions page against the map document that owns the region.
 * The expected region is explicit so a response for another region cannot be
 * drawn in this quadrant.
 */
export function parseLocalPositions(
  value: unknown,
  map: TileWorld,
  expectedRegion: number,
): HistoryResult<LocalPositionsPage> {
  try {
    if (!isRecord(value)) fail('The local positions response is not a readable object')
    if (value.schema_version !== 1) fail('Unsupported local positions schema')
    if (typeof value.instance_id !== 'string' || value.instance_id.trim().length === 0) {
      fail('The local positions response records no instance identity')
    }
    if (!safeCount(value.epoch)) fail('The local positions response records no readable epoch')
    if (!boundedInteger(value.region, 1, map.cells.length)) {
      fail('The local positions response records no readable region')
    }
    if (value.region !== expectedRegion) {
      fail(`The local positions response records region ${value.region}, not ${expectedRegion}`)
    }
    if (!safeCount(value.tick)) fail('The local positions response records no readable tick')

    const retained = readRetention(value.retained)
    const source = readSource(value.source)
    const reason = readReason(value.reason)
    if ((source === undefined) !== (reason === undefined)) {
      fail('The source and reason members must be present together')
    }
    const people = readPeople(value.people, map.quadrant_size)
    const occupancy = readOccupancy(value.occupancy, map.quadrant_size, people?.length ?? null)
    const unknown = readPeopleList(value.unknown, 'unknown')
    const inTransitUnknown = readPeopleList(value.in_transit_unknown, 'in-transit unknown')
    if ((people === null) !== (occupancy === null) ||
      (people === null) !== (unknown === null) ||
      (people === null) !== (inTransitUnknown === null)) {
      fail('A not-retained tick must answer every position list as null')
    }
    if (source !== undefined && reason !== undefined) {
      // A new-server answer names exactly one of source or reason, and the
      // positions agree with it: a ring or history page has people, a refusal
      // has none.
      if ((source === null) !== (reason !== null)) {
        fail('A local positions answer names either a source or a refusal reason')
      }
      if ((source !== null) !== (people !== null)) {
        fail('The local positions source does not match the position lists')
      }
    }
    if (people !== null) {
      const listed = new Set(people.map((entry) => entry.person))
      for (const id of [...(unknown ?? []), ...(inTransitUnknown ?? [])]) {
        if (listed.has(id)) fail(`Person ${id} is both placed and unknown`)
      }
      for (const id of unknown ?? []) {
        if (inTransitUnknown?.includes(id)) fail(`Person ${id} is both unknown and in-transit unknown`)
      }
    }

    return {
      ok: true,
      value: {
        schemaVersion: 1,
        instanceId: value.instance_id,
        epoch: value.epoch,
        region: value.region,
        positions: {
          tick: value.tick,
          retained,
          source,
          reason,
          people,
          occupancy,
          unknown,
          inTransitUnknown,
        },
      },
    }
  } catch (error) {
    return { ok: false, error: error instanceof Error ? error.message : String(error) }
  }
}

/**
 * The inspector's local position line for one person, or `null` when this view
 * has no positions reader at all (a replay). Every explicit state is named;
 * nothing is guessed.
 */
export function localPositionText(
  state: LocalPositionsState | null,
  person: number,
  canonicalRegion: number | null,
): string | null {
  if (state === null || state.status === 'unavailable') return null
  if (state.status === 'idle') return null
  if (state.status === 'loading') return 'Local position is loading.'
  if (state.status === 'error') {
    return `Local position is unknown: ${state.message ?? 'the read failed'}.`
  }
  const page = state.page
  if (page === null) return 'Local position is unknown: no answer was recorded.'
  const positions = page.positions
  if (positions.people === null) {
    return `Local positions not retained for tick ${positions.tick}.`
  }
  const placed = positions.people.find((entry) => entry.person === person)
  if (placed !== undefined) {
    return `Local position: region ${page.region} · x ${placed.x}, y ${placed.y} · anchor ${placed.anchor}.`
  }
  if (positions.unknown?.includes(person)) return 'Local position: position unknown.'
  if (positions.inTransitUnknown?.includes(person)) {
    return 'Local position: in transit, local position unknown.'
  }
  if (canonicalRegion !== null && canonicalRegion !== page.region) {
    return `Local position not shown: the person is in region ${canonicalRegion}; this map shows region ${page.region}.`
  }
  return 'Local position not recorded for this person.'
}
