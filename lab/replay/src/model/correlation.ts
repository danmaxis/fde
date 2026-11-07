/**
 * Correlation widgets (doc 09 §7 and the round-1 plan, milestone 8).
 *
 * These explain relationships that are **recorded**. Nothing here computes a
 * statistical correlation, infers a cause from co-occurrence, or fills a missing
 * rate with zero.
 *
 * - The needs × activity heatmap shows the tuning rate the runtime advertises per
 *   activity × need, next to the population actually recorded in that activity.
 * - The resource flow bars sum recorded ledger movements per organization and
 *   resource over a tick window. A native production row is counted once, and a
 *   transfer is attributed to both the sender and the receiver.
 */
import { readRawEvents } from './eventTimeline'
import type { TuningMetadata } from './live'
import { isRecord } from './live'
import { readActivityNeedGrid } from './tuningGrid'

// ---------------------------------------------------------------------------
// Needs x activity heatmap
// ---------------------------------------------------------------------------

export interface HeatRow {
  readonly activity: string
  /** Rate the runtime advertises, or null when this cell is not recorded. */
  readonly cells: readonly { readonly need: string; readonly rate: number | null; readonly changed: boolean }[]
  /** How many recorded people are currently in this activity. */
  readonly population: number
}

export interface Heatmap {
  readonly known: boolean
  readonly needs: readonly string[]
  readonly rows: readonly HeatRow[]
  readonly maxRate: number
  readonly notes: readonly string[]
}

function countActivities(world: Record<string, unknown>): Map<string, number> {
  const counts = new Map<string, number>()
  const people = isRecord(world.people) ? world.people : {}
  for (const [id, person] of Object.entries(people)) {
    if (!/^\d+$/.test(id) || !isRecord(person)) continue
    const activity = isRecord(person.activity) ? person.activity.kind : null
    const suspended = isRecord(person.suspended_activity)
    if (suspended) {
      counts.set('suspended', (counts.get('suspended') ?? 0) + 1)
      continue
    }
    const kind = typeof activity === 'string' && activity.length > 0 ? activity : 'idle'
    counts.set(kind, (counts.get(kind) ?? 0) + 1)
  }
  return counts
}

/**
 * The matrix covers every activity the runtime advertises plus every activity
 * the population is recorded in, so a person in an untuned activity still
 * appears — with an unknown rate, not a zero one.
 */
export function readNeedActivityHeatmap(worldSnapshot: unknown, tuning: TuningMetadata | undefined): Heatmap {
  const world = isRecord(worldSnapshot) ? worldSnapshot : {}
  const counts = countActivities(world)
  const grid = readActivityNeedGrid(tuning)
  if (!grid.known) {
    return { known: false, needs: [], rows: [], maxRate: 0,
      notes: ['No tuning metadata is available, so the recorded drain per activity and need is unknown.'] }
  }
  const activities = [...new Set([...grid.rows.map((row) => row.activity), ...counts.keys()])].sort()
  const rates: number[] = []
  const rows = activities.map((activity): HeatRow => {
    const recorded = grid.rows.find((row) => row.activity === activity)
    const cells = grid.needs.map((need) => {
      const cell = recorded?.cells.find((entry) => entry.need === need)
      if (cell === undefined) return { need, rate: null, changed: false }
      rates.push(cell.value)
      return { need, rate: cell.value, changed: cell.changed }
    })
    return { activity, cells, population: counts.get(activity) ?? 0 }
  })
  return {
    known: true,
    needs: grid.needs,
    rows,
    maxRate: rates.length === 0 ? 0 : Math.max(...rates),
    notes: [
      'Rates are the runtime-advertised tuning values. This is not a measured correlation.',
      'A cell with no recorded parameter is unknown, not a zero rate.',
    ],
  }
}

// ---------------------------------------------------------------------------
// Resource flows
// ---------------------------------------------------------------------------

export interface FlowWindow {
  readonly tickMin: number
  readonly tickMax: number
}

export interface ResourceFlow {
  readonly resourceId: number
  readonly resourceLabel: string
  readonly produced: number
  readonly consumed: number
  readonly transferredIn: number
  readonly transferredOut: number
}

export interface OrganizationFlow {
  readonly organizationId: number
  readonly organizationName: string | null
  readonly resources: readonly ResourceFlow[]
}

export interface ResourceFlows {
  readonly known: boolean
  readonly window: FlowWindow | null
  readonly organizations: readonly OrganizationFlow[]
  readonly totals: readonly ResourceFlow[]
  readonly notes: readonly string[]
}

const PRODUCTION_OPERATIONS = new Set(['production', 'native_production', 'produce'])
const CONSUMPTION_OPERATIONS = new Set(['consumption', 'consume', 'native_consumption'])

function movementOf(record: Record<string, unknown>): string | null {
  const movement = record.movement
  return typeof movement === 'string' ? movement : null
}

/**
 * Sum recorded ledger movements per organization and resource in a tick window.
 *
 * `source` rows are production and `sink` rows are consumption, but only when the
 * recorded operation names it; a `bucket_movement` is neither. A `transfer` is
 * attributed to the sending and the receiving organization exactly once, so a
 * transfer never inflates the production total.
 */
export function readResourceFlows(worldSnapshot: unknown, window: FlowWindow): ResourceFlows {
  const world = isRecord(worldSnapshot) ? worldSnapshot : {}
  const economy = isRecord(world.economy) ? world.economy : null
  if (economy === null) {
    return { known: false, window: null, organizations: [], totals: [],
      notes: ['This snapshot records no economy, so recorded resource flows are unknown.'] }
  }
  const ledger = Array.isArray(economy.ledger) ? economy.ledger : []
  const accounts = isRecord(economy.accounts) ? economy.accounts : {}
  const catalogue = isRecord(economy.catalogue) && Array.isArray(economy.catalogue.resources)
    ? economy.catalogue.resources : []
  const labels = new Map<number, string>()
  for (const entry of catalogue) {
    if (isRecord(entry) && typeof entry.id === 'number') {
      labels.set(entry.id, typeof entry.name === 'string' ? entry.name : `Resource ${entry.id}`)
    }
  }
  const institutions = isRecord(world.institutions) && isRecord(world.institutions.organizations)
    ? world.institutions.organizations : {}
  const accountOrganization = new Map<number, number>()
  for (const [key, entry] of Object.entries(accounts)) {
    if (!/^\d+$/.test(key) || !isRecord(entry)) continue
    const owner = isRecord(entry.owner) ? entry.owner : null
    if (owner !== null && owner.kind === 'organization' && typeof owner.id === 'number') {
      accountOrganization.set(Number(key), owner.id)
    }
  }

  interface Accumulator { produced: number, consumed: number, transferredIn: number, transferredOut: number }
  const perOrganization = new Map<number, Map<number, Accumulator>>()
  const totals = new Map<number, Accumulator>()
  const bump = (target: Map<number, Accumulator>, resourceId: number): Accumulator => {
    const existing = target.get(resourceId)
    if (existing !== undefined) return existing
    const created = { produced: 0, consumed: 0, transferredIn: 0, transferredOut: 0 }
    target.set(resourceId, created)
    return created
  }

  let matched = 0
  for (const entry of ledger) {
    if (!isRecord(entry)) continue
    const tick = typeof entry.tick === 'number' ? entry.tick : null
    if (tick === null || tick < window.tickMin || tick > window.tickMax) continue
    const resourceId = typeof entry.resource === 'number' ? entry.resource : null
    if (resourceId === null) continue
    const quantity = typeof entry.quantity === 'number' && Number.isSafeInteger(entry.quantity) ? entry.quantity : null
    if (quantity === null) continue
    const movement = movementOf(entry)
    const operation = typeof entry.operation === 'string' ? entry.operation : ''
    const from = typeof entry.from === 'number' ? accountOrganization.get(entry.from) ?? null : null
    const to = typeof entry.to === 'number' ? accountOrganization.get(entry.to) ?? null : null
    matched += 1
    const organization = from ?? to
    const scopes = organization === null ? [totals] : [totals, perOrganization.get(organization) ?? new Map<number, Accumulator>()]
    if (organization !== null && !perOrganization.has(organization)) {
      perOrganization.set(organization, scopes[1] as Map<number, Accumulator>)
    }
    if (movement === 'source' && PRODUCTION_OPERATIONS.has(operation)) {
      for (const scope of scopes) bump(scope, resourceId).produced += quantity
    } else if (movement === 'sink' && CONSUMPTION_OPERATIONS.has(operation)) {
      for (const scope of scopes) bump(scope, resourceId).consumed += quantity
    } else if (movement === 'transfer') {
      if (from !== null) {
        const sender = perOrganization.get(from) ?? new Map<number, Accumulator>()
        if (!perOrganization.has(from)) perOrganization.set(from, sender)
        bump(sender, resourceId).transferredOut += quantity
        bump(totals, resourceId).transferredOut += quantity
      }
      if (to !== null) {
        const receiver = perOrganization.get(to) ?? new Map<number, Accumulator>()
        if (!perOrganization.has(to)) perOrganization.set(to, receiver)
        bump(receiver, resourceId).transferredIn += quantity
        bump(totals, resourceId).transferredIn += quantity
      }
    }
  }

  const organizationName = (id: number): string | null => {
    const record = isRecord(institutions[String(id)]) ? institutions[String(id)] as Record<string, unknown> : null
    return record !== null && typeof record.name === 'string' ? record.name : null
  }
  const toFlows = (source: Map<number, Accumulator>): ResourceFlow[] => [...source.entries()]
    .sort(([left], [right]) => left - right)
    .map(([resourceId, value]) => ({
      resourceId,
      resourceLabel: labels.get(resourceId) ?? `Resource ${resourceId}`,
      ...value,
    }))

  return {
    known: true,
    window,
    organizations: [...perOrganization.entries()]
      .sort(([left], [right]) => left - right)
      .map(([organizationId, resources]) => ({
        organizationId,
        organizationName: organizationName(organizationId),
        resources: toFlows(resources),
      })),
    totals: toFlows(totals),
    notes: matched === 0
      ? ['No ledger movement is recorded in this tick window (recorded none), which is not a claim that nothing happened outside it.']
      : ['Flows are summed from recorded ledger rows in the selected tick window. Native production is counted once.'],
  }
}

export type { ResourceFlow as ResourceFlowView }
export { readRawEvents }
