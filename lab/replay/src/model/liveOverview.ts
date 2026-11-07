/**
 * Overview tab projections: key-number tiles and per-tick series.
 *
 * Every tile is either a recorded count or explicitly unknown. Stocks keep the
 * four balance buckets separate (reserved is never folded into available), and a
 * series is counted per tick from the returned event window — the snapshot has no
 * wall clock, so no axis other than ticks is ever produced.
 */
import { isRecord } from './live'
import { readBalance, type ScaledValue } from './quantity'
import { readRawEvents } from './eventTimeline'

export type TileState = 'known' | 'unknown' | 'zero'

export interface Tile {
  readonly key: string
  readonly label: string
  readonly value: number | null
  readonly state: TileState
  readonly hint: string
}

export interface StockTile {
  readonly resourceId: number
  readonly resourceLabel: string
  readonly available: ScaledValue
  readonly reserved: ScaledValue
  readonly inTransit: ScaledValue
  readonly inaccessible: ScaledValue
  readonly total: ScaledValue
  /** True when at least one account recorded this resource. */
  readonly known: boolean
}

/**
 * Bar geometry for one resource: available stock against that resource's own
 * total. Resources have different units, so one resource never sets the scale
 * of another. An unknown stock stays unknown; a known zero total is an empty bar.
 */
export function stockAvailabilityBar(stock: Pick<StockTile, 'available' | 'total'>): { value: number | null, max: number | null } {
  if (stock.available.kind !== 'known' || stock.total.kind !== 'known') return { value: null, max: null }
  return { value: stock.available.scaled, max: Math.max(stock.total.scaled, 1) }
}

export interface OverviewTiles {
  readonly population: Tile
  readonly independents: Tile
  readonly activeCrises: Tile
  readonly leaderlessInstitutions: Tile
  readonly stocks: readonly StockTile[]
  readonly notes: readonly string[]
}

/** Case stages that are finished; anything else recorded as a stage is active. */
const CLOSED_STAGES = new Set(['closed', 'dismissed', 'resolved', 'archived', 'finalized'])

function tile(key: string, label: string, value: number | null, hint: string): Tile {
  return { key, label, value, state: value === null ? 'unknown' : value === 0 ? 'zero' : 'known', hint }
}

function peopleRecord(world: Record<string, unknown>): Record<string, unknown> | null {
  return isRecord(world.people) ? world.people : null
}

function countsIndependents(people: Record<string, unknown>): number | null {
  let count = 0
  for (const [id, raw] of Object.entries(people)) {
    if (!/^\d+$/.test(id)) continue
    if (!isRecord(raw)) return null
    const relations = isRecord(raw.relations) ? raw.relations : {}
    if (relations.membership === null || relations.membership === undefined) count += 1
  }
  return count
}

function countActiveCrises(world: Record<string, unknown>): number | null {
  const justice = isRecord(world.justice) ? world.justice : null
  if (justice === null) return null
  const cases = justice.cases
  const entries = Array.isArray(cases)
    ? cases
    : isRecord(cases) ? Object.values(cases) : null
  if (entries === null) return null
  let active = 0
  for (const entry of entries) {
    if (!isRecord(entry)) return null
    const stage = typeof entry.stage === 'string' ? entry.stage : null
    if (stage === null) return null
    if (!CLOSED_STAGES.has(stage)) active += 1
  }
  return active
}

function countLeaderless(world: Record<string, unknown>): number | null {
  const institutions = isRecord(world.institutions) ? world.institutions : null
  if (institutions === null) return null
  const organizations = institutions.organizations
  const entries = Array.isArray(organizations)
    ? organizations
    : isRecord(organizations) ? Object.values(organizations) : null
  if (entries === null) return null
  let leaderless = 0
  for (const entry of entries) {
    if (!isRecord(entry)) return null
    if (entry.dissolved === true) continue
    const offices = entry.offices
    const officeList = Array.isArray(offices) ? offices : isRecord(offices) ? Object.values(offices) : []
    let holds = false
    for (const office of officeList) {
      if (!isRecord(office)) continue
      // The World records titular and acting assignments; `assignments` is a
      // legacy projection name kept readable, never a second source of truth.
      const assignments = ['titular', 'acting', 'assignments'].flatMap((field) => {
        const value = office[field]
        return Array.isArray(value) ? value : isRecord(value) ? Object.values(value) : []
      })
      if (assignments.some((assignment) => isRecord(assignment) && (assignment.end === null || assignment.end === undefined))) {
        holds = true
        break
      }
    }
    if (!holds && officeList.length > 0) leaderless += 1
  }
  return leaderless
}

function aggregateStocks(world: Record<string, unknown>): StockTile[] {
  const economy = isRecord(world.economy) ? world.economy : null
  if (economy === null) return []
  const accounts = economy.accounts
  const entries = Array.isArray(accounts)
    ? accounts
    : isRecord(accounts) ? Object.values(accounts) : []
  const catalogue = isRecord(economy.catalogue) && Array.isArray(economy.catalogue.resources)
    ? economy.catalogue.resources : []
  const labels = new Map<number, string>()
  for (const entry of catalogue) {
    if (isRecord(entry) && typeof entry.id === 'number') {
      labels.set(entry.id, typeof entry.name === 'string' ? entry.name : `Resource ${entry.id}`)
    }
  }

  const totals = new Map<number, { available: number, reserved: number, inTransit: number, inaccessible: number, known: boolean }>()
  for (const account of entries) {
    if (!isRecord(account)) continue
    const balances = isRecord(account.balances) ? account.balances : {}
    for (const [resourceKey, rawBalance] of Object.entries(balances)) {
      if (!/^\d+$/.test(resourceKey)) continue
      const resourceId = Number(resourceKey)
      const balance = readBalance(rawBalance)
      const current = totals.get(resourceId) ?? { available: 0, reserved: 0, inTransit: 0, inaccessible: 0, known: true }
      // A single unknown bucket makes that resource's total unknown rather than partial.
      if (balance.available.kind === 'known') current.available += balance.available.scaled
      else current.known = false
      if (balance.reserved.kind === 'known') current.reserved += balance.reserved.scaled
      else current.known = false
      if (balance.inTransit.kind === 'known') current.inTransit += balance.inTransit.scaled
      else current.known = false
      if (balance.inaccessible.kind === 'known') current.inaccessible += balance.inaccessible.scaled
      else current.known = false
      totals.set(resourceId, current)
    }
  }

  return [...totals.entries()]
    .sort(([left], [right]) => left - right)
    .map(([resourceId, total]) => {
      const known = (value: number): ScaledValue => (total.known ? { kind: 'known', scaled: value } : { kind: 'unknown' })
      return {
        resourceId,
        resourceLabel: labels.get(resourceId) ?? `Resource ${resourceId}`,
        available: known(total.available),
        reserved: known(total.reserved),
        inTransit: known(total.inTransit),
        inaccessible: known(total.inaccessible),
        total: known(total.available + total.reserved + total.inTransit + total.inaccessible),
        known: total.known,
      }
    })
}

export function readOverviewTiles(worldSnapshot: unknown, events: readonly unknown[] = []): OverviewTiles {
  void events
  const world = isRecord(worldSnapshot) ? worldSnapshot : {}
  const people = peopleRecord(world)
  const population = people === null ? null : Object.keys(people).filter((key) => /^\d+$/.test(key)).length
  const independents = people === null ? null : countsIndependents(people)
  const notes: string[] = []
  if (people === null) notes.push('This snapshot records no readable population; population and independents are unknown.')
  const activeCrises = countActiveCrises(world)
  if (activeCrises === null) notes.push('This snapshot records no readable justice cases; active crises are unknown.')
  const leaderless = countLeaderless(world)
  if (leaderless === null) notes.push('This snapshot records no readable institutions; leaderless organizations are unknown.')
  const stocks = aggregateStocks(world)
  if (stocks.length === 0) notes.push('This snapshot records no readable balances; aggregate stocks are unknown.')

  return {
    population: tile('population', 'Population', population, 'Recorded people in this World.'),
    independents: tile('independents', 'Independents', independents, 'People with no recorded membership.'),
    activeCrises: tile('activeCrises', 'Active crises', activeCrises, 'Recorded cases whose stage is not closed.'),
    leaderlessInstitutions: tile('leaderlessInstitutions', 'Institutions without a leader', leaderless,
      'Recorded organizations with offices and no current holder. Custody still counts as a holder.'),
    stocks,
    notes,
  }
}

export interface TickPoint {
  readonly tick: number
  readonly value: number | null
}

export interface TickSeries {
  readonly kind: string
  readonly points: readonly TickPoint[]
  readonly known: boolean
  readonly total: number
}

/**
 * Count recorded events of `kind` per tick. The window's own tick range bounds
 * the series: a tick inside the window with no such event is a recorded zero,
 * and a tick outside the window is never invented.
 */
export function readTickSeries(events: unknown, kind: string): TickSeries {
  const raw = readRawEvents(events)
  const matching = raw.filter((event) => event.kind === kind)
  if (matching.length === 0) return { kind, points: [], known: false, total: 0 }
  const ticks = raw.flatMap((event) => (event.tick === null ? [] : [event.tick]))
  if (ticks.length === 0) return { kind, points: [], known: false, total: 0 }
  const min = Math.min(...ticks)
  const max = Math.max(...ticks)
  const counts = new Map<number, number>()
  for (const event of matching) {
    if (event.tick === null) continue
    counts.set(event.tick, (counts.get(event.tick) ?? 0) + 1)
  }
  const points: TickPoint[] = []
  for (let tick = min; tick <= max; tick += 1) points.push({ tick, value: counts.get(tick) ?? 0 })
  return { kind, points, known: true, total: matching.length }
}
