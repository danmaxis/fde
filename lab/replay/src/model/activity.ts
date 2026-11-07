/**
 * Read-only daily-life projection: current activity, needs, cumulative
 * settlements, latest decision evidence and Stage 1 scheduled shortages.
 *
 * Everything here is derived from an already validated live snapshot or replay
 * frame. It never decides an action, resumes/retries anything, dispatches a
 * remote period or advances a tick. Three states stay distinct everywhere:
 * recorded (including a recorded zero), unknown/absent, and invalid. A busy or
 * unavailable actor is never labelled failed, and a work activity never becomes
 * movement: a journey exists only when the movement store records one.
 */
import { isRecord, safeCount } from './live'
import { personDisplayName } from './personNames'
import {
  readContracts,
  readEventView,
  readShipmentsFrom,
  type BlockedReasonView,
  type ContractStatus,
  type ContractView,
  type ShipmentStatus,
} from './projections'
import type { ScaledValue } from './quantity'
import type { ReplayLabels } from './replay'

const EMPTY_LABELS: ReplayLabels = {
  accounts: {},
  resources: {},
  people: {},
  organizations: {},
}

const NEEDS: ReadonlyArray<readonly [string, string]> = [
  ['satiety', 'Satiety'],
  ['energy', 'Energy'],
  ['safety', 'Safety'],
  ['sociability', 'Sociability'],
  ['comfort', 'Comfort'],
  ['wellbeing', 'Well-being'],
]

export const ACTIVITY_STATUSES = [
  'pending', 'suspended', 'journey', 'completed', 'idle', 'unknown',
] as const
export type ActivityStatus = (typeof ACTIVITY_STATUSES)[number]

export interface ActivityNeedView {
  readonly key: string
  readonly label: string
  /** Recorded 0–100 value, or null when the snapshot does not record one. */
  readonly value: number | null
  /** Recorded mapping (`synthetic`, `unsupported`, …), verbatim; null when absent. */
  readonly mapping: string | null
}

export interface ActionKindCountView {
  readonly kind: string
  readonly count: number
}

export interface CompletedActionsView {
  /** Completed settlements recorded in `world.receipts`; null when unknown. */
  readonly total: number | null
  readonly byKind: readonly ActionKindCountView[]
}

export interface SuspendedActivityView {
  readonly kind: string | null
  readonly remaining: number | null
  readonly startedTick: number | null
  readonly interruptedAt: number | null
  /** Reason exactly as recorded (`custody`, `resource_lost`, …). */
  readonly reason: string
  readonly reasonRaw: unknown
}

export interface JourneyView {
  readonly id: number | null
  readonly routeId: string | null
  readonly from: number | null
  readonly to: number | null
  readonly status: string | null
  readonly eta: number | null
  readonly remaining: number | null
  readonly startedAt: number | null
  readonly lastProgressAt: number | null
}

export interface DecisionBlockerView {
  readonly actionId: number | null
  /** Serialized rejection reason, verbatim. */
  readonly reason: string | null
  /** Human label, or the raw reason when this viewer does not name it. */
  readonly label: string
}

export type DecisionOutcome =
  | 'selected'
  | 'no_candidate'
  | 'busy'
  | 'unavailable'
  | 'unknown'

export interface LatestDecisionView {
  readonly eventId: number | null
  readonly tick: number | null
  /** Ticks between this decision and the snapshot tick; null when unknown. */
  readonly ageTicks: number | null
  /** True only when the decision is older than the snapshot tick. */
  readonly stale: boolean | null
  readonly outcome: DecisionOutcome
  readonly outcomeLabel: string
  readonly reasonCode: string | null
  readonly selectedActionId: number | null
  readonly blockers: readonly DecisionBlockerView[]
  /** Whether the event recorded a `rejected` array at all. */
  readonly rejectedRecorded: boolean
}

export interface PersonActivityView {
  readonly id: number
  readonly name: string
  readonly locationId: number | null
  readonly status: ActivityStatus
  readonly statusLabel: string
  /** Recorded life/legal status: false only for a recorded dead/custody state. */
  readonly available: boolean | null
  readonly availabilityLabel: string
  /** True when a recorded pending/suspended/journey/current activity exists. */
  readonly busy: boolean
  readonly activityKind: string | null
  readonly actionId: number | null
  readonly remaining: number | null
  readonly startedTick: number | null
  readonly progressedAt: number | null
  readonly suspended: SuspendedActivityView | null
  readonly journey: JourneyView | null
  readonly lastCompleted: { readonly kind: string | null; readonly tick: number | null; readonly actionId: number | null } | null
  readonly needs: readonly ActivityNeedView[]
  readonly completed: CompletedActionsView
  readonly latestDecision: LatestDecisionView | null
}

export interface ActivityShortageView {
  readonly kind: 'production' | 'maintenance'
  readonly eventId: number | null
  readonly tick: number | null
  /** Ticks between the block and the snapshot tick; null when unknown. */
  readonly ageTicks: number | null
  /** True when the block predates the snapshot tick; it may already be recovered. */
  readonly stale: boolean | null
  readonly scheduleId: string | null
  readonly inputId: string | null
  readonly reasonCode: string | null
  readonly message: string | null
  readonly reasons: readonly BlockedReasonView[]
  /**
   * A later successful event recorded for the same schedule, when present.
   * Its existence means the block is historical evidence, not a current outage.
   */
  readonly laterOutcome: {
    readonly kind: string
    readonly tick: number | null
    readonly eventId: number | null
  } | null
}

export type RemoteDispatch = 'host' | 'dispatched' | 'blocked' | 'none' | 'unknown'

export interface RemoteContractView {
  readonly id: number
  readonly status: ContractStatus
  readonly customerLabel: string
  readonly providerLabel: string
  readonly resourceId: number | null
  readonly resourceLabel: string
  readonly quantityPerPeriod: ScaledValue
  readonly wagePerPeriod: ScaledValue
  readonly nextPeriod: number | null
  readonly lastPaidPeriod: number | null
  readonly arrearsPeriods: number | null
  readonly route: readonly number[]
  /** Stable StockLocation IDs, never account labels: `Location N`. */
  readonly routeLocationLabels: readonly string[]
  readonly pendingShipmentId: number | null
  readonly shipmentStatus: ShipmentStatus | null
  readonly dispatch: RemoteDispatch
  readonly dispatchLabel: string
  /** True only for an outstanding, undispatched period the host still owes. */
  readonly outstanding: boolean
}

export interface ActivityView {
  readonly worldTick: number | null
  readonly people: readonly PersonActivityView[]
  readonly populationKnown: boolean
  readonly pendingKnown: boolean
  readonly movementKnown: boolean
  readonly receiptsKnown: boolean
  /** False when any receipt was malformed or the collection was not exported. */
  readonly receiptsComplete: boolean
  readonly receiptsMalformed: number
  readonly remoteContractsKnown: boolean
  /** Readable completed settlements; null when receipts are not exported. */
  readonly completedTotal: number | null
  readonly actionKinds: readonly ActionKindCountView[]
  readonly latestProductionShortage: ActivityShortageView | null
  readonly latestMaintenanceShortage: ActivityShortageView | null
  readonly remoteContracts: readonly RemoteContractView[]
  readonly eventsRecorded: number
  readonly notes: readonly string[]
}

const DECISION_REASON_LABELS: Readonly<Record<string, string>> = {
  over_budget: 'Over budget',
  invalid_candidate: 'Invalid candidate',
  custody: 'Custody',
  missing_capability: 'Missing capability',
  missing_skill: 'Missing skill',
  unknown_belief: 'Unknown belief',
  expired_belief: 'Expired belief',
  known_unavailable: 'Known unavailable',
  need_externally_managed: 'Need externally managed',
}

function decisionReasonLabel(reason: string): string {
  return DECISION_REASON_LABELS[reason] ?? reason
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return isRecord(value) ? value : null
}

function asArray(value: unknown): unknown[] {
  return Array.isArray(value) ? value : []
}

function asCount(value: unknown): number | null {
  return safeCount(value) ? value : null
}

function asString(value: unknown): string | null {
  return typeof value === 'string' ? value : null
}

function labelFor(map: Readonly<Record<string, string>>, id: number, fallback: string): string {
  return map[String(id)] ?? fallback
}

function byNumericKey(a: [string, unknown], b: [string, unknown]): number {
  const left = Number(a[0])
  const right = Number(b[0])
  if (Number.isFinite(left) && Number.isFinite(right)) return left - right
  return a[0].localeCompare(b[0])
}

function sortCounts(counts: ReadonlyMap<string, number>): ActionKindCountView[] {
  return [...counts.entries()]
    .map(([kind, count]) => ({ kind, count }))
    .sort((left, right) => right.count - left.count || left.kind.localeCompare(right.kind))
}

function bump(counts: Map<string, number>, kind: string): void {
  counts.set(kind, (counts.get(kind) ?? 0) + 1)
}

function readNeedsWithMappings(person: Record<string, unknown>): readonly ActivityNeedView[] {
  const needs = asRecord(person.needs) ?? {}
  const mappings = asRecord(person.mappings) ?? {}
  return NEEDS.map(([key, label]) => {
    const value = needs[key]
    return {
      key,
      label,
      value: safeCount(value) && value <= 100 ? value : null,
      mapping: asString(mappings[key]),
    }
  })
}

function readAvailability(person: Record<string, unknown>): {
  readonly available: boolean | null
  readonly label: string
} {
  const life = person.life
  if (life === 'dead') return { available: false, label: 'Unavailable — dead' }
  const dead = asRecord(life)?.dead
  if (dead !== undefined) {
    const at = asRecord(dead) ? asCount((dead as Record<string, unknown>).at) : null
    return { available: false, label: at === null ? 'Unavailable — dead' : `Unavailable — dead at tick ${at}` }
  }
  const detained = asRecord(person.legal_status)?.detained
  if (detained !== undefined) {
    const since = asRecord(detained) ? asCount((detained as Record<string, unknown>).since) : null
    return {
      available: false,
      label: since === null ? 'Unavailable — in custody' : `Unavailable — in custody since tick ${since}`,
    }
  }
  if (life === 'alive') return { available: true, label: 'Available' }
  return { available: null, label: 'Availability unknown' }
}

function readPending(raw: unknown): {
  readonly kind: string | null
  readonly actionId: number | null
  readonly remaining: number | null
  readonly progressedAt: number | null
  readonly startedTick: number | null
} | null {
  const pending = asRecord(raw)
  if (!pending) return null
  const intent = asRecord(pending.intent)
  const intentId = intent ? asRecord(intent.intent_id) : null
  return {
    kind: intent ? asString(intent.kind) : null,
    actionId: intent ? asCount(intent.action_id) : null,
    remaining: asCount(pending.remaining),
    progressedAt: asCount(pending.progressed_at),
    startedTick: intentId ? asCount(intentId.tick) : null,
  }
}

function readSuspended(raw: unknown): SuspendedActivityView | null {
  const suspended = asRecord(raw)
  if (!suspended) return null
  const activity = asRecord(suspended.activity)
  const reasonRaw = suspended.reason
  const reason = typeof reasonRaw === 'string'
    ? reasonRaw
    : reasonRaw === undefined
      ? 'unknown'
      : JSON.stringify(reasonRaw) ?? 'unknown'
  return {
    kind: activity ? asString(activity.kind) : null,
    remaining: activity ? asCount(activity.remaining) : null,
    startedTick: activity ? asCount(activity.started) : null,
    interruptedAt: asCount(suspended.interrupted_at),
    reason,
    reasonRaw,
  }
}

function readJourney(world: Record<string, unknown>, personId: number): JourneyView | null {
  const movement = asRecord(world.movement)
  if (!movement) return null
  const active = asRecord(movement.active_journeys)
  const journeys = asRecord(movement.journeys)
  if (!active || !journeys) return null
  const journeyId = asCount(active[String(personId)])
  if (journeyId === null) return null
  const journey = asRecord(journeys[String(journeyId)])
  if (!journey) return null
  const status = asString(journey.status)
  // Only an actually active journey is a current activity; arrived/interrupted
  // records stay history and never keep a person "in transit".
  if (status !== 'in_transit' && status !== 'paused') return null
  return {
    id: asCount(journey.id) ?? journeyId,
    routeId: asString(journey.route_id),
    from: asCount(journey.from),
    to: asCount(journey.to),
    status,
    eta: asCount(journey.eta),
    remaining: asCount(journey.remaining),
    startedAt: asCount(journey.started_at),
    lastProgressAt: asCount(journey.last_progress_at),
  }
}

function readLastActivityEvent(raw: unknown): {
  readonly eventKind: string | null
  readonly action: string | null
  readonly tick: number | null
  readonly actionId: number | null
} | null {
  const events = asArray(raw)
  for (let index = events.length - 1; index >= 0; index -= 1) {
    const event = asRecord(events[index])
    if (!event) continue
    return {
      eventKind: asString(event.kind),
      action: asString(event.action),
      tick: asCount(event.tick),
      actionId: null,
    }
  }
  return null
}

function readDecision(event: Record<string, unknown>, worldTick: number | null): LatestDecisionView {
  const kind = asString(event.kind)
  const reasonCode = asString(event.reason_code)
  const inputs = asRecord(event.inputs)
  const selected = inputs ? asRecord(inputs.selected) : null
  const rejectedRaw = inputs ? inputs.rejected : undefined
  const rejectedRecorded = Array.isArray(rejectedRaw)
  const blockers: DecisionBlockerView[] = rejectedRecorded
    ? asArray(rejectedRaw).flatMap((entry) => {
        const rejected = asRecord(entry)
        if (!rejected) return []
        const reason = asString(rejected.reason)
        return [{
          actionId: asCount(rejected.action_id),
          reason,
          label: reason === null ? 'Unrecorded rejection reason' : decisionReasonLabel(reason),
        }]
      })
    : []

  let outcome: DecisionOutcome = 'unknown'
  let outcomeLabel = 'Decision recorded with an unrecognised reason (unknown)'
  if (kind === 'decision_skipped' && reasonCode === 'busy') {
    outcome = 'busy'
    outcomeLabel = 'Busy — already engaged this tick (not a failure)'
  } else if (kind === 'decision_skipped' && reasonCode === 'ineligible') {
    outcome = 'unavailable'
    outcomeLabel = 'Unavailable — ineligible this tick (not a failure)'
  } else if (kind === 'decision' && reasonCode === 'selected') {
    outcome = 'selected'
    outcomeLabel = 'Selected an action (not a failure)'
  } else if (kind === 'decision' && reasonCode === 'no_candidate') {
    outcome = 'no_candidate'
    outcomeLabel = 'No feasible candidate selected (blocked, not a failure)'
  }

  const tick = asCount(event.tick)
  const ageTicks = tick === null || worldTick === null || tick > worldTick ? null : worldTick - tick
  return {
    eventId: asCount(event.id),
    tick,
    ageTicks,
    stale: ageTicks === null ? null : ageTicks > 0,
    outcome,
    outcomeLabel,
    reasonCode,
    selectedActionId: selected ? asCount(selected.action_id) : null,
    blockers,
    rejectedRecorded,
  }
}

function latestDecisions(
  events: readonly unknown[],
  worldTick: number | null,
): ReadonlyMap<number, LatestDecisionView> {
  const latest = new Map<number, { readonly tick: number; readonly id: number; readonly view: LatestDecisionView }>()
  for (const entry of events) {
    const event = asRecord(entry)
    if (!event) continue
    const kind = asString(event.kind)
    if (kind !== 'decision' && kind !== 'decision_skipped') continue
    const actor = asCount(event.actor)
    if (actor === null) continue
    const tick = asCount(event.tick) ?? -1
    const id = asCount(event.id) ?? -1
    const previous = latest.get(actor)
    if (previous && (previous.tick > tick || (previous.tick === tick && previous.id > id))) continue
    latest.set(actor, { tick, id, view: readDecision(event, worldTick) })
  }
  return new Map([...latest.entries()].map(([actor, entry]) => [actor, entry.view]))
}

function lastRecordedBlock(
  events: readonly unknown[],
  rawKind: 'production_blocked' | 'maintenance_blocked',
  worldTick: number | null,
): ActivityShortageView | null {
  let best: {
    readonly tick: number
    readonly id: number
    readonly scheduleId: string | null
    readonly view: Omit<ActivityShortageView, 'ageTicks' | 'stale' | 'laterOutcome'>
  } | null = null
  for (const entry of events) {
    const view = readEventView(entry)
    if (!view || view.rawKind !== rawKind) continue
    const tick = view.tick ?? -1
    const id = view.id ?? -1
    if (best && (best.tick > tick || (best.tick === tick && best.id > id))) continue
    best = {
      tick,
      id,
      scheduleId: view.scheduleId,
      view: {
        kind: rawKind === 'production_blocked' ? 'production' : 'maintenance',
        eventId: view.id,
        tick: view.tick,
        scheduleId: view.scheduleId,
        inputId: view.inputId,
        reasonCode: view.reasonCode,
        message: view.message,
        reasons: view.blocked,
      },
    }
  }
  if (!best) return null

  const successKind = rawKind === 'production_blocked' ? 'production_completed' : 'maintenance_completed'
  let later: ActivityShortageView['laterOutcome'] = null
  let laterTick = -1
  let laterId = -1
  if (best.scheduleId !== null) {
    for (const entry of events) {
      const view = readEventView(entry)
      if (!view || view.rawKind !== successKind || view.scheduleId !== best.scheduleId) continue
      const tick = view.tick ?? -1
      const id = view.id ?? -1
      // A success at the same tick only supersedes the block when it was
      // recorded later; otherwise the two events are independent evidence.
      if (tick < best.tick || (tick === best.tick && id <= best.id)) continue
      if (later && (laterTick > tick || (laterTick === tick && laterId > id))) continue
      laterTick = tick
      laterId = id
      later = { kind: view.rawKind, tick: view.tick, eventId: view.id }
    }
  }

  const tick = best.view.tick
  const ageTicks = tick === null || worldTick === null || tick > worldTick ? null : worldTick - tick
  return {
    ...best.view,
    ageTicks,
    stale: ageTicks === null ? null : ageTicks > 0,
    laterOutcome: later,
  }
}

function receiptCounts(world: Record<string, unknown>): {
  readonly known: boolean
  readonly total: number
  readonly malformed: number
  readonly byActor: ReadonlyMap<number, ReadonlyMap<string, number>>
  readonly overall: ReadonlyMap<string, number>
} {
  const receipts = world.receipts
  if (!Array.isArray(receipts)) {
    return { known: false, total: 0, malformed: 0, byActor: new Map(), overall: new Map() }
  }
  const byActor = new Map<number, Map<string, number>>()
  const overall = new Map<string, number>()
  let total = 0
  let malformed = 0
  for (const entry of receipts) {
    const receipt = asRecord(entry)
    const intent = receipt ? asRecord(receipt.intent) : null
    const actor = intent ? asCount(intent.actor) : null
    const kind = intent ? asString(intent.kind) : null
    if (!intent || actor === null || kind === null) {
      // A malformed row must not disappear silently: the readable total is
      // then partial evidence, never a complete known count.
      malformed += 1
      continue
    }
    const counts = byActor.get(actor) ?? new Map<string, number>()
    bump(counts, kind)
    byActor.set(actor, counts)
    bump(overall, kind)
    total += 1
  }
  return { known: true, total, malformed, byActor, overall }
}

function contractRoutes(world: Record<string, unknown>): ReadonlyMap<number, readonly number[]> {
  const economy = asRecord(world.economy)
  const contracts = economy ? asRecord(economy.contracts) : null
  const routes = new Map<number, readonly number[]>()
  if (!contracts) return routes
  for (const [key, rawContract] of Object.entries(contracts)) {
    const id = asCount(Number(key))
    const contract = asRecord(rawContract)
    if (id === null || !contract) continue
    const route = asRecord(contract.route)
    if (!route) continue
    const locations = asArray(route.locations).flatMap((entry) => {
      const location = asCount(entry)
      return location === null ? [] : [location]
    })
    if (locations.length >= 2) routes.set(id, locations)
  }
  return routes
}

function readRemoteContracts(
  world: Record<string, unknown>,
  labels: ReplayLabels,
  known: boolean,
): readonly RemoteContractView[] {
  if (!known) return []
  const contracts = readContracts(world, labels)
  const shipments = readShipmentsFrom(world, labels)
  const routes = contractRoutes(world)
  return contracts.flatMap((contract: ContractView) => {
    const route = routes.get(contract.id)
    if (!route) return []
    const shipment = contract.pendingShipmentId === null
      ? null
      : shipments.find((entry) => entry.id === contract.pendingShipmentId) ?? null
    let dispatch: RemoteDispatch
    let dispatchLabel: string
    let outstanding = false
    if (contract.pendingShipmentId !== null) {
      dispatch = 'dispatched'
      dispatchLabel = `Dispatched · shipment ${contract.pendingShipmentId} (${shipment?.status ?? 'status unknown'})`
    } else if (contract.status === 'failed' || contract.status === 'suspended') {
      dispatch = 'blocked'
      outstanding = true
      dispatchLabel = `Blocked (${contract.status}) — operator review is required before dispatch.`
    } else if (contract.status === 'active') {
      dispatch = 'host'
      outstanding = true
      dispatchLabel = 'HOST DISPATCH — awaiting an operator; this scenario does not arrange deliveries automatically.'
    } else if (contract.status === 'cancelled' || contract.status === 'inactive') {
      dispatch = 'none'
      dispatchLabel = `No dispatch outstanding (contract ${contract.status})`
    } else {
      dispatch = 'unknown'
      dispatchLabel = 'Dispatch state unknown: no pending shipment and no recognised contract status'
    }
    return [{
      id: contract.id,
      status: contract.status,
      customerLabel: contract.customerLabel,
      providerLabel: contract.providerLabel,
      resourceId: contract.resourceId,
      resourceLabel: contract.resourceLabel,
      quantityPerPeriod: contract.quantityPerPeriod,
      wagePerPeriod: contract.wagePerPeriod,
      nextPeriod: contract.nextPeriod,
      lastPaidPeriod: contract.lastPaidPeriod,
      arrearsPeriods: contract.arrearsPeriods,
      route,
      // A contract route is an ordered StockLocation path; account labels here
      // would silently mislabel a location that happens to share an account ID.
      routeLocationLabels: route.map((locationId) => `Location ${locationId}`),
      pendingShipmentId: contract.pendingShipmentId,
      shipmentStatus: shipment?.status ?? null,
      dispatch,
      dispatchLabel,
      outstanding,
    }]
  })
}

function personStatus(
  suspended: SuspendedActivityView | null,
  journey: JourneyView | null,
  pending: ReturnType<typeof readPending>,
  activity: Record<string, unknown> | null,
  lastCompleted: PersonActivityView['lastCompleted'],
  worldTick: number | null,
  stateKnown: boolean,
): ActivityStatus {
  if (suspended) return 'suspended'
  if (journey) return 'journey'
  if (pending || activity) return 'pending'
  if (lastCompleted && lastCompleted.tick !== null && (worldTick === null || lastCompleted.tick === worldTick)) {
    return 'completed'
  }
  return stateKnown ? 'idle' : 'unknown'
}

const STATUS_LABELS: Readonly<Record<ActivityStatus, string>> = {
  pending: 'Pending settlement',
  suspended: 'Suspended',
  journey: 'In transit journey',
  completed: 'Completed this tick',
  idle: 'Idle',
  unknown: 'Unknown activity state',
}

export function readActivity(
  worldSnapshot: unknown,
  events: readonly unknown[],
  labels: ReplayLabels = EMPTY_LABELS,
): ActivityView {
  const world = asRecord(worldSnapshot)
  const notes: string[] = []
  if (!world) {
    return {
      worldTick: null,
      people: [],
      populationKnown: false,
      pendingKnown: false,
      movementKnown: false,
      receiptsKnown: false,
      receiptsComplete: false,
      receiptsMalformed: 0,
      remoteContractsKnown: false,
      completedTotal: null,
      actionKinds: [],
      latestProductionShortage: null,
      latestMaintenanceShortage: null,
      remoteContracts: [],
      eventsRecorded: asArray(events).length,
      notes: ['The World snapshot is not readable; activity, needs, receipts and movement are unknown.'],
    }
  }

  const worldTick = asCount(world.tick)
  const populationKnown = isRecord(world.people)
  const pendingKnown = isRecord(world.pending)
  const movementKnown = isRecord(world.movement)
  const economy = asRecord(world.economy)
  const remoteContractsKnown = economy !== null && isRecord(economy.contracts)
  const receipts = receiptCounts(world)
  const decisions = latestDecisions(events, worldTick)
  const peopleRaw = asRecord(world.people) ?? {}
  const pendingRaw = asRecord(world.pending) ?? {}
  const actors = asRecord(world.actors) ?? {}

  const people: PersonActivityView[] = []
  for (const [key, rawPerson] of Object.entries(peopleRaw).sort(byNumericKey)) {
    const id = asCount(Number(key))
    if (id === null) continue
    const person = asRecord(rawPerson) ?? {}
    const name = labelFor(labels.people, id, personDisplayName(id, person.name))
    const activity = asRecord(person.activity)
    const suspended = readSuspended(person.suspended_activity)
    const pending = pendingKnown && id in pendingRaw ? readPending(pendingRaw[String(id)]) : null
    const journey = movementKnown ? readJourney(world, id) : null
    const lastActivityEvent = readLastActivityEvent(person.activity_history)
    const lastCompletedView = lastActivityEvent && lastActivityEvent.eventKind === 'completed'
      ? { kind: lastActivityEvent.action, tick: lastActivityEvent.tick, actionId: lastActivityEvent.actionId }
      : null
    const stateKnown = pendingKnown && movementKnown
    const status = personStatus(suspended, journey, pending, activity, lastCompletedView, worldTick, stateKnown)
    const availability = readAvailability(person)
    const actor = asRecord(actors[String(id)])
    const locationId = actor ? asCount(actor.location) : null
    const completedCounts = receipts.byActor.get(id) ?? new Map<string, number>()

    let activityKind: string | null = null
    if (status === 'suspended') activityKind = suspended?.kind ?? null
    else if (status === 'pending') activityKind = pending?.kind ?? (activity ? asString(activity.kind) : null)
    else if (status === 'completed') activityKind = lastCompletedView?.kind ?? null

    people.push({
      id,
      name,
      locationId,
      status,
      statusLabel: STATUS_LABELS[status],
      available: availability.available,
      availabilityLabel: availability.label,
      busy: status === 'pending' || status === 'suspended' || status === 'journey',
      activityKind,
      actionId: status === 'pending' ? pending?.actionId ?? null : null,
      remaining: journey?.remaining ?? pending?.remaining ?? suspended?.remaining ??
        (activity ? asCount(activity.remaining) : null),
      startedTick: pending?.startedTick ?? (activity ? asCount(activity.started) : null) ?? suspended?.startedTick ?? null,
      progressedAt: pending?.progressedAt ?? null,
      suspended,
      journey,
      lastCompleted: lastCompletedView
        ? { kind: lastCompletedView.kind, tick: lastCompletedView.tick, actionId: lastCompletedView.actionId }
        : null,
      needs: readNeedsWithMappings(person),
      completed: {
        total: receipts.known
          ? [...completedCounts.values()].reduce((sum, count) => sum + count, 0)
          : null,
        byKind: receipts.known ? sortCounts(completedCounts) : [],
      },
      latestDecision: decisions.get(id) ?? null,
    })
  }

  if (!populationKnown) notes.push('The World snapshot has no readable people collection; per-person activity and needs are unknown.')
  if (!pendingKnown) notes.push('The World snapshot has no readable pending-action collection; pending state is unknown where no current activity is recorded.')
  if (!movementKnown) notes.push('The World snapshot has no readable movement store; journey state is unknown, never assumed idle.')
  if (!receipts.known) notes.push('The World snapshot has no readable receipts collection; cumulative completed counts are unknown, not zero.')
  if (receipts.known && receipts.malformed > 0) {
    notes.push(`${receipts.malformed} receipt(s) could not be read; cumulative completed totals and distributions are partial.`)
  }
  if (!remoteContractsKnown) notes.push('The World snapshot has no readable economy contracts; remote dispatch state is unknown.')
  if (asArray(events).length === 0) notes.push('No events were returned; latest decisions and scheduled shortages are unknown, not absent facts.')

  return {
    worldTick,
    people,
    populationKnown,
    pendingKnown,
    movementKnown,
    receiptsKnown: receipts.known,
    receiptsComplete: receipts.known && receipts.malformed === 0,
    receiptsMalformed: receipts.malformed,
    remoteContractsKnown,
    completedTotal: receipts.known ? receipts.total : null,
    actionKinds: receipts.known ? sortCounts(receipts.overall) : [],
    latestProductionShortage: lastRecordedBlock(events, 'production_blocked', worldTick),
    latestMaintenanceShortage: lastRecordedBlock(events, 'maintenance_blocked', worldTick),
    remoteContracts: readRemoteContracts(world, labels, remoteContractsKnown),
    eventsRecorded: asArray(events).length,
    notes,
  }
}

export interface ActivityPage<T> {
  readonly total: number
  readonly page: number
  readonly pages: number
  readonly entries: readonly T[]
}

/**
 * Presentation-only page over the recorded population. It never filters the
 * population itself and never imposes a simulated cap; out-of-range requests
 * clamp to the last recorded page.
 */
export function pageActivityPeople(
  people: readonly PersonActivityView[],
  requestedPage: number,
  size = 10,
): ActivityPage<PersonActivityView> {
  if (!Number.isSafeInteger(size) || size < 1) throw new RangeError('Page size must be a positive safe integer')
  const pages = Math.max(1, Math.ceil(people.length / size))
  const requested = Number.isSafeInteger(requestedPage) && requestedPage >= 0 ? requestedPage : 0
  const page = Math.min(requested, pages - 1)
  return {
    total: people.length,
    page,
    pages,
    entries: people.slice(page * size, (page + 1) * size),
  }
}

