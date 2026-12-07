/**
 * Read-only projections over an already validated replay document.
 *
 * Everything here is pure: it takes the export as data and derives display
 * views. Nothing simulates, advances, mutates or guesses. When the export does
 * not contain a fact, the projection reports `unknown` instead of zero; when
 * the embedded `world` cannot be read, the projection degrades to empty/unknown
 * views rather than throwing.
 */

import {
  INVALID,
  UNKNOWN,
  knownScaled,
  readBalance,
  readScaledQuantity,
  type BalanceView,
  type ScaledValue,
} from './quantity'
import type { Frame, ReplayDocument, ReplayLabels } from './replay'
import { personDisplayName } from './personNames'

/**
 * Scenario account ids declared by the export's `labels.accounts`.
 * `2` is the guard depot (patrol fuel), `5` is the independent worker's wallet.
 * If a different export names different ids, these values simply read as
 * unknown and the overview states that explicitly.
 */
export const DEPOT_ACCOUNT_ID = 2
export const INDEPENDENT_ACCOUNT_ID = 5
export const FUEL_RESOURCE_ID = 2
export const CREDITS_RESOURCE_ID = 3
export const WAGE_CAUSES = ['contract_wage_payment'] as const

/** Labels an export without a `labels` block (a live snapshot) carries. */
const EMPTY_LABELS: ReplayLabels = {
  accounts: {},
  resources: {},
  people: {},
  organizations: {},
}

export type CountValue =
  | { readonly kind: 'known'; readonly value: number }
  | { readonly kind: 'unknown' }

export type NumericValue =
  | { readonly kind: 'known'; readonly value: number }
  | { readonly kind: 'unknown' }

export interface FrameSelection {
  readonly frame: Frame
  /** 1-based position in the exported step order. */
  readonly position: number
  readonly total: number
  readonly isFirst: boolean
  readonly isLast: boolean
}

function asRecord(value: unknown): Record<string, unknown> | null {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return null
  return value as Record<string, unknown>
}

function asArray(value: unknown): unknown[] {
  return Array.isArray(value) ? value : []
}

function asCount(value: unknown): number | null {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 ? value : null
}

function asString(value: unknown): string | null {
  return typeof value === 'string' ? value : null
}

/** Stable numeric ordering for serde map keys that arrive as strings. */
function byNumericKey(a: [string, unknown], b: [string, unknown]): number {
  const left = Number(a[0])
  const right = Number(b[0])
  if (Number.isFinite(left) && Number.isFinite(right)) return left - right
  return a[0].localeCompare(b[0])
}

function labelFor(map: Readonly<Record<string, string>>, id: number | string, fallback: string): string {
  return map[String(id)] ?? fallback
}

interface WorldView {
  readonly record: Record<string, unknown>
  readonly tick: number | null
  readonly people: Record<string, unknown>
  readonly economy: Record<string, unknown> | null
  readonly institutions: Record<string, unknown> | null
  readonly accounts: Record<string, unknown>
  readonly resources: Record<string, unknown>
}

function readWorldSnapshot(value: unknown): WorldView | null {
  const record = asRecord(value)
  if (!record) return null
  const economy = asRecord(record.economy)
  const institutions = asRecord(record.institutions)
  return {
    record,
    tick: asCount(record.tick),
    people: asRecord(record.people) ?? {},
    economy,
    institutions,
    accounts: economy ? asRecord(economy.accounts) ?? {} : {},
    resources: economy ? asRecord(economy.catalogue) ?? {} : {},
  }
}

function readWorld(frame: Frame): WorldView | null {
  return readWorldSnapshot(frame.world)
}

// ---------------------------------------------------------------------------
// Step order
// ---------------------------------------------------------------------------

/** Clamp a requested step position so navigation can never break the view. */
export function clampFrameIndex(index: number, total: number): number {
  if (!Number.isFinite(index) || total <= 0) return 0
  const floored = Math.trunc(index)
  if (floored < 0) return 0
  if (floored > total - 1) return total - 1
  return floored
}

export function stepFrameIndex(index: number, delta: number, total: number): number {
  return clampFrameIndex(clampFrameIndex(index, total) + delta, total)
}

export function selectFrame(replay: ReplayDocument, index: number): FrameSelection {
  const total = replay.frames.length
  const clamped = clampFrameIndex(index, total)
  const frame = replay.frames[clamped]!
  return {
    frame,
    position: clamped + 1,
    total,
    isFirst: clamped === 0,
    isLast: clamped === total - 1,
  }
}

// ---------------------------------------------------------------------------
// Accounts
// ---------------------------------------------------------------------------

export interface ResourceBalanceView {
  readonly resourceId: number
  readonly resourceLabel: string
  readonly balance: BalanceView
}

export interface AccountView {
  readonly id: number
  readonly label: string
  readonly ownerKind: 'person' | 'organization' | 'unknown'
  readonly ownerId: number | null
  readonly ownerLabel: string
  readonly affiliation: 'independent' | 'affiliated' | 'unknown'
  readonly location: number | null
  readonly resources: readonly ResourceBalanceView[]
}

function personAffiliation(
  world: WorldView,
  personId: number,
): 'independent' | 'affiliated' | 'unknown' {
  const person = asRecord(world.people[String(personId)])
  if (!person) return 'unknown'
  const relations = asRecord(person.relations)
  if (!relations) return 'unknown'
  const membership = relations.membership
  const employment = relations.employment
  if (membership === null && employment === null) return 'independent'
  if (membership != null || employment != null) return 'affiliated'
  return 'unknown'
}

export function readAccounts(frame: Frame, document: ReplayDocument): readonly AccountView[] {
  const world = readWorld(frame)
  if (!world) return []
  const labels = document.labels
  const accounts = Object.entries(world.accounts).sort(byNumericKey)

  const views: AccountView[] = []
  for (const [key, rawAccount] of accounts) {
    const accountId = asCount(Number(key))
    const account = asRecord(rawAccount)
    if (accountId === null || !account) continue

    const owner = asRecord(account.owner)
    const ownerKindRaw = owner ? asString(owner.kind) : null
    const ownerKind: AccountView['ownerKind'] =
      ownerKindRaw === 'person' || ownerKindRaw === 'organization' ? ownerKindRaw : 'unknown'
    const ownerId = owner ? asCount(owner.id) : null

    let ownerLabel = `Owner ${ownerKindRaw ?? 'unknown'}`
    if (ownerKind === 'organization' && ownerId !== null) {
      ownerLabel = labelFor(labels.organizations, ownerId, `Organization ${ownerId}`)
    } else if (ownerKind === 'person' && ownerId !== null) {
      ownerLabel = labelFor(labels.people, ownerId, `Person ${ownerId}`)
    }

    let affiliation: AccountView['affiliation'] = 'unknown'
    if (ownerKind === 'organization') affiliation = 'affiliated'
    else if (ownerKind === 'person' && ownerId !== null) {
      affiliation = personAffiliation(world, ownerId)
    }

    const balances = asRecord(account.balances) ?? {}
    const resources: ResourceBalanceView[] = Object.entries(balances)
      .sort(byNumericKey)
      .flatMap(([resourceKey, rawBalance]) => {
        const resourceId = asCount(Number(resourceKey))
        if (resourceId === null) return []
        return [
          {
            resourceId,
            resourceLabel: labelFor(labels.resources, resourceId, `Resource ${resourceId}`),
            balance: readBalance(rawBalance),
          },
        ]
      })

    views.push({
      id: accountId,
      label: labelFor(labels.accounts, accountId, `Account ${accountId}`),
      ownerKind,
      ownerId,
      ownerLabel,
      affiliation,
      location: asCount(account.location),
      resources,
    })
  }
  return views
}

function findResourceBalance(
  accounts: readonly AccountView[],
  accountId: number,
  resourceId: number,
): BalanceView | null {
  const account = accounts.find((entry) => entry.id === accountId)
  if (!account) return null
  const resource = account.resources.find((entry) => entry.resourceId === resourceId)
  return resource ? resource.balance : null
}

// ---------------------------------------------------------------------------
// Bottlenecks and assessment
// ---------------------------------------------------------------------------

export interface BottleneckView {
  readonly label: string
  readonly raw: unknown
}

export function describeBottleneck(raw: unknown, labels: ReplayLabels): BottleneckView {
  if (typeof raw === 'string') {
    const label = raw.length > 0 ? raw[0]!.toUpperCase() + raw.slice(1) : 'Unrecognised bottleneck'
    return { label, raw }
  }
  const record = asRecord(raw)
  if (record) {
    if ('resource' in record) {
      const resourceId = asCount(record.resource)
      return {
        label:
          resourceId === null
            ? 'Resource bottleneck'
            : `${labelFor(labels.resources, resourceId, `Resource ${resourceId}`)} (resource ${resourceId})`,
        raw,
      }
    }
    if (typeof record.capability === 'string') {
      return { label: `Capability: ${record.capability}`, raw }
    }
    if ('personnel' in record) return { label: 'Personnel', raw }
  }
  return { label: 'Unrecognised bottleneck', raw }
}

export interface AssessmentView {
  readonly potential: NumericValue
  readonly bottlenecks: readonly BottleneckView[]
  readonly bindingKnown: boolean
}

export function readAssessment(frame: Frame, labels: ReplayLabels): AssessmentView {
  const potential = asCount(frame.assessment.potential)
  return {
    potential: potential === null ? UNKNOWN : { kind: 'known', value: potential },
    bottlenecks: frame.assessment.binding.map((raw) => describeBottleneck(raw, labels)),
    bindingKnown: Array.isArray(frame.assessment.binding),
  }
}

// ---------------------------------------------------------------------------
// People, custody and offices
// ---------------------------------------------------------------------------

export interface NeedView {
  readonly key: string
  readonly label: string
  readonly value: number | null
}

export interface PersonView {
  readonly id: number
  readonly name: string
  readonly affiliation: 'independent' | 'affiliated' | 'unknown'
  readonly organizationId: number | null
  readonly organizationLabel: string | null
  readonly life: 'alive' | 'dead' | 'unknown'
  readonly legalStatus: LegalStateView
  readonly needs: readonly NeedView[]
  readonly activity: { readonly kind: string; readonly remaining: number | null } | null
}

export type LegalStatusKind = 'free' | 'detained' | 'convicted' | 'acquitted' | 'unknown'
export type GuiltState = 'not_established' | 'established' | 'unknown'

export interface LegalStateView {
  readonly personId: number
  readonly name: string
  readonly legalStatus: LegalStatusKind
  readonly guilt: GuiltState
  readonly sinceTick: number | null
  readonly label: string
}

const NEED_LABELS: ReadonlyArray<readonly [string, string]> = [
  ['satiety', 'Satiety'],
  ['energy', 'Energy'],
  ['safety', 'Safety'],
  ['sociability', 'Sociability'],
  ['comfort', 'Comfort'],
  ['wellbeing', 'Well-being'],
]

function readLegalState(personId: number, name: string, raw: unknown): LegalStateView {
  const status = asRecord(raw)
  if (status === null) {
    if (raw === 'free') {
      return { personId, name, legalStatus: 'free', guilt: 'not_established', sinceTick: null, label: 'Free' }
    }
    return {
      personId,
      name,
      legalStatus: 'unknown',
      guilt: 'unknown',
      sinceTick: null,
      label: 'Unknown legal status',
    }
  }
  const detained = asRecord(status.detained)
  if (detained) {
    const since = asCount(detained.since)
    return {
      personId,
      name,
      legalStatus: 'detained',
      guilt: 'not_established',
      sinceTick: since,
      label: since === null ? 'In custody (since tick unknown)' : `In custody since tick ${since}`,
    }
  }
  const convicted = asRecord(status.convicted)
  if (convicted) {
    const at = asCount(convicted.at)
    return {
      personId,
      name,
      legalStatus: 'convicted',
      guilt: 'established',
      sinceTick: at,
      label: at === null ? 'Convicted' : `Convicted at tick ${at}`,
    }
  }
  const acquitted = asRecord(status.acquitted)
  if (acquitted) {
    const at = asCount(acquitted.at)
    return {
      personId,
      name,
      legalStatus: 'acquitted',
      guilt: 'not_established',
      sinceTick: at,
      label: at === null ? 'Acquitted' : `Acquitted at tick ${at}`,
    }
  }
  return {
    personId,
    name,
    legalStatus: 'unknown',
    guilt: 'unknown',
    sinceTick: null,
    label: 'Unknown legal status',
  }
}

function readLife(raw: unknown): 'alive' | 'dead' | 'unknown' {
  if (raw === 'alive') return 'alive'
  if (asRecord(raw) && 'dead' in (raw as Record<string, unknown>)) return 'dead'
  if (raw === 'dead') return 'dead'
  return 'unknown'
}

export function readPeople(frame: Frame, document: ReplayDocument): readonly PersonView[] {
  const world = readWorld(frame)
  if (!world) return []
  const labels = document.labels
  const people = Object.entries(world.people).sort(byNumericKey)

  const views: PersonView[] = []
  for (const [key, rawPerson] of people) {
    const personId = asCount(Number(key))
    const person = asRecord(rawPerson)
    if (personId === null || !person) continue

    const name = labelFor(labels.people, personId, personDisplayName(personId, person.name))
    const relations = asRecord(person.relations)
    const membership = relations ? asCount(relations.membership) : null
    const employment = relations ? asCount(relations.employment) : null
    const affiliation: PersonView['affiliation'] =
      membership === null && employment === null
        ? relations
          ? 'independent'
          : 'unknown'
        : 'affiliated'
    const organizationId = employment ?? membership

    const needsRaw = asRecord(person.needs) ?? {}
    const needs: NeedView[] = NEED_LABELS.map(([needKey, needLabel]) => {
      const raw = needsRaw[needKey]
      const value =
        typeof raw === 'number' && Number.isSafeInteger(raw) && raw >= 0 && raw <= 100 ? raw : null
      return { key: needKey, label: needLabel, value }
    })

    const activityRaw = asRecord(person.activity)
    const activity = activityRaw
      ? {
          kind: asString(activityRaw.kind) ?? 'unknown',
          remaining: asCount(activityRaw.remaining),
        }
      : null

    views.push({
      id: personId,
      name,
      affiliation,
      organizationId,
      organizationLabel:
        organizationId === null
          ? null
          : labelFor(labels.organizations, organizationId, `Organization ${organizationId}`),
      life: readLife(person.life),
      legalStatus: readLegalState(personId, name, person.legal_status),
      needs,
      activity,
    })
  }
  return views
}

/** Legal state of every exported person; custody is never rendered as guilt. */
export function readCustodyState(frame: Frame, document: ReplayDocument): readonly LegalStateView[] {
  return readPeople(frame, document).map((person) => person.legalStatus)
}

export interface AssignmentView {
  readonly personId: number
  readonly personLabel: string
  readonly start: number | null
  readonly end: number | null
  readonly temporary: boolean
  readonly suspended: boolean
  readonly custody: boolean
}

export type OfficeStatus =
  | 'filled'
  | 'covered_by_acting'
  | 'titular_suspended_uncovered'
  | 'vacant'
  | 'unknown'

export interface OfficeView {
  readonly organizationId: number
  readonly organizationLabel: string
  readonly officeId: number
  readonly officeName: string
  readonly titular: readonly AssignmentView[]
  readonly acting: readonly AssignmentView[]
  readonly status: OfficeStatus
  readonly historyCount: number
}

function readAssignments(
  raw: unknown,
  labels: ReplayLabels,
  custodyByPerson: ReadonlyMap<number, LegalStatusKind>,
): AssignmentView[] {
  return asArray(raw).flatMap((entry) => {
    const record = asRecord(entry)
    if (!record) return []
    const personId = asCount(record.person)
    if (personId === null) return []
    const end = record.end === null || record.end === undefined ? null : asCount(record.end)
    return [
      {
        personId,
        personLabel: labelFor(labels.people, personId, `Person ${personId}`),
        start: asCount(record.start),
        end,
        temporary: record.temporary === true,
        suspended: record.suspended === true,
        custody: custodyByPerson.get(personId) === 'detained',
      },
    ]
  })
}

export function readOffices(frame: Frame, document: ReplayDocument): readonly OfficeView[] {
  const world = readWorld(frame)
  if (!world) return []
  const institutions = world.institutions
  if (!institutions) return []
  const organizations = asRecord(institutions.organizations) ?? {}
  const labels = document.labels
  const custodyByPerson = new Map(
    readCustodyState(frame, document).map((entry) => [entry.personId, entry.legalStatus] as const),
  )

  const offices: OfficeView[] = []
  for (const [orgKey, rawOrg] of Object.entries(organizations).sort(byNumericKey)) {
    const organizationId = asCount(Number(orgKey))
    const organization = asRecord(rawOrg)
    if (organizationId === null || !organization) continue
    const organizationLabel = labelFor(
      labels.organizations,
      organizationId,
      asString(organization.name) ?? `Organization ${organizationId}`,
    )

    for (const rawOffice of asArray(organization.offices)) {
      const office = asRecord(rawOffice)
      if (!office) continue
      const officeId = asCount(office.id)
      const officeName = asString(office.name)
      if (officeId === null || officeName === null) continue

      const titular = readAssignments(office.titular, labels, custodyByPerson).filter(
        (entry) => entry.end === null,
      )
      const acting = readAssignments(office.acting, labels, custodyByPerson).filter(
        (entry) => entry.end === null,
      )

      let status: OfficeStatus
      if (titular.length === 0) status = acting.length > 0 ? 'covered_by_acting' : 'vacant'
      else if (titular.some((entry) => entry.suspended)) {
        status = acting.some((entry) => entry.temporary) ? 'covered_by_acting' : 'titular_suspended_uncovered'
      } else status = 'filled'

      offices.push({
        organizationId,
        organizationLabel,
        officeId,
        officeName,
        titular,
        acting,
        status,
        historyCount: asArray(office.history).length,
      })
    }
  }
  return offices
}

// ---------------------------------------------------------------------------
// Contracts and shipments
// ---------------------------------------------------------------------------

export type ContractStatus =
  | 'active'
  | 'suspended'
  | 'failed'
  | 'cancelled'
  | 'inactive'
  | 'unknown'

/** One recorded hold (`goods_reservation` / `payment_reservation`) of a contract. */
export interface ContractHoldView {
  readonly purpose: 'goods' | 'payment'
  /** Reservation id the contract records; null when the contract records no hold. */
  readonly reservationId: number | null
  /**
   * True when the id resolves to a reservation in this snapshot, false when the
   * snapshot exports a reservations map that does not contain it (released or
   * absent), null when no id was recorded or the map itself is not exported.
   */
  readonly standing: boolean | null
  readonly accountId: number | null
  readonly accountLabel: string | null
  readonly resourceId: number | null
  readonly resourceLabel: string | null
  readonly quantity: ScaledValue
  /** Recorded reservation `purpose` string, verbatim. */
  readonly purposeText: string | null
}

export interface ContractShortfall {
  readonly periods: number
  readonly side: 'provider' | 'customer' | 'both'
  readonly cause: 'shortage' | 'deferral' | 'lost_shipment'
}

/** The terms a contract's debts are born with when it ends. */
export interface ContractLateTerms {
  readonly dueAfterTicks: number
  readonly ratePpm: number
  readonly interestPeriodTicks: number
  readonly graceTicks: number
  readonly lateFee: number
  readonly compound: boolean
}

const SHORT_SIDES = ['provider', 'customer', 'both'] as const
const SHORT_CAUSES = ['shortage', 'deferral', 'lost_shipment'] as const

function contractShortfalls(value: unknown): readonly ContractShortfall[] {
  if (!Array.isArray(value)) return []
  return value.flatMap((entry) => {
    if (typeof entry !== 'object' || entry === null) return []
    const row = entry as Record<string, unknown>
    const periods = asCount(row.periods)
    const side = SHORT_SIDES.find((name) => name === row.side)
    const cause = SHORT_CAUSES.find((name) => name === row.cause)
    return periods === null || periods === 0 || side === undefined || cause === undefined ? [] : [{ periods, side, cause }]
  })
}

function contractLateTerms(value: unknown): ContractLateTerms | null {
  if (typeof value !== 'object' || value === null) return null
  const row = value as Record<string, unknown>
  const dueAfterTicks = asCount(row.due_after_ticks)
  const ratePpm = asCount(row.rate_ppm)
  const interestPeriodTicks = asCount(row.interest_period_ticks)
  const graceTicks = asCount(row.grace_ticks)
  const lateFee = asCount(row.late_fee)
  if (dueAfterTicks === null || ratePpm === null || interestPeriodTicks === null || graceTicks === null ||
    lateFee === null || typeof row.compound !== 'boolean') return null
  return { dueAfterTicks, ratePpm, interestPeriodTicks, graceTicks, lateFee, compound: row.compound }
}

export interface ContractView {
  readonly id: number
  readonly customerLabel: string
  readonly providerLabel: string
  readonly status: ContractStatus
  readonly lastPaidPeriod: number | null
  readonly nextPeriod: number | null
  readonly arrearsPeriods: number | null
  /** Who fell short of periods in arrears, where the export records it. */
  readonly shortfalls: readonly ContractShortfall[]
  /** Declared late terms; null when the contract declares none. */
  readonly late: ContractLateTerms | null
  readonly quantityPerPeriod: ScaledValue
  readonly wagePerPeriod: ScaledValue
  readonly periodTicks: number | null
  /** Recorded `failure_cause`, verbatim; null when the export records none. */
  readonly failureCause: string | null
  /** Recorded lifecycle flags; null when the wire did not record that flag. */
  readonly active: boolean | null
  readonly suspended: boolean | null
  readonly failed: boolean | null
  readonly cancelled: boolean | null
  readonly resourceId: number | null
  readonly resourceLabel: string
  /** Holds currently standing, read from the serialized reservations. */
  readonly holds: readonly ContractHoldView[]
  /** True only when the snapshot exports a reservations map. */
  readonly holdsKnown: boolean
  readonly pendingShipmentId: number | null
}

function asFlag(value: unknown): boolean | null {
  return typeof value === 'boolean' ? value : null
}

const CONTRACT_HOLD_PURPOSES: ReadonlyArray<readonly ['goods' | 'payment', string]> = [
  ['goods', 'goods_reservation'],
  ['payment', 'payment_reservation'],
]

/**
 * Read the holds a contract records. The reservation itself is the evidence: a
 * hold with an id but no exported reservation is `standing: false`, never a
 * silent zero, and an absent reservations map keeps every hold `unknown`.
 */
function contractHolds(
  contract: Record<string, unknown>,
  reservations: Record<string, unknown> | null,
  labels: ReplayLabels,
): ContractHoldView[] {
  return CONTRACT_HOLD_PURPOSES.map(([purpose, field]) => {
    const reservationId = asCount(contract[field])
    const reservation =
      reservationId === null ? null : asRecord(reservations?.[String(reservationId)])
    const accountId = reservation ? asCount(reservation.account) : null
    const resourceId = reservation ? asCount(reservation.resource) : null
    return {
      purpose,
      reservationId,
      standing: reservationId === null ? null : reservations === null ? null : reservation !== null,
      accountId,
      accountLabel:
        accountId === null
          ? null
          : labelFor(labels.accounts, accountId, `Account ${accountId}`),
      resourceId,
      resourceLabel:
        resourceId === null
          ? null
          : labelFor(labels.resources, resourceId, `Resource ${resourceId}`),
      quantity: reservation ? readScaledQuantity(reservation.quantity) : UNKNOWN,
      purposeText: reservation ? asString(reservation.purpose) : null,
    }
  })
}

/**
 * Contract rows are read the same way for a replay frame and a live snapshot.
 * A missing lifecycle flag stays `null` (unknown); it is never invented.
 */
function contractViews(world: WorldView | null, labels: ReplayLabels): ContractView[] {
  if (!world?.economy) return []
  const contracts = asRecord(world.economy.contracts) ?? {}
  const reservations = asRecord(world.economy.reservations)

  return Object.entries(contracts)
    .sort(byNumericKey)
    .flatMap(([key, rawContract]) => {
      const id = asCount(Number(key))
      const contract = asRecord(rawContract)
      if (id === null || !contract) return []

      const failed = contract.failed === true
      const cancelled = contract.cancelled === true
      const suspended = contract.suspended === true
      const active = contract.active === true
      const status: ContractStatus = failed
        ? 'failed'
        : cancelled
          ? 'cancelled'
          : suspended
            ? 'suspended'
            : active
              ? 'active'
              : contract.active === false
                ? 'inactive'
                : 'unknown'

      const customerId = asCount(contract.customer)
      const providerId = asCount(contract.provider)
      const resourceId = asCount(contract.resource)
      const lastPaidRaw = contract.last_paid_period
      const lastPaidPeriod = lastPaidRaw === null || lastPaidRaw === undefined ? null : asCount(lastPaidRaw)

      return [
        {
          id,
          customerLabel:
            customerId === null ? 'Unknown account' : labelFor(labels.accounts, customerId, `Account ${customerId}`),
          providerLabel:
            providerId === null ? 'Unknown account' : labelFor(labels.accounts, providerId, `Account ${providerId}`),
          status,
          lastPaidPeriod,
          nextPeriod: asCount(contract.next_period),
          arrearsPeriods: asCount(contract.arrears),
          shortfalls: contractShortfalls(contract.shortfalls),
          late: contractLateTerms(contract.late),
          quantityPerPeriod: readScaledQuantity(contract.quantity_per_period),
          wagePerPeriod: readScaledQuantity(contract.wage_per_period),
          periodTicks: asCount(contract.period_ticks),
          failureCause: asString(contract.failure_cause),
          active: asFlag(contract.active),
          suspended: asFlag(contract.suspended),
          failed: asFlag(contract.failed),
          cancelled: asFlag(contract.cancelled),
          resourceId,
          resourceLabel:
            resourceId === null
              ? 'Unknown resource'
              : labelFor(labels.resources, resourceId, `Resource ${resourceId}`),
          holds: contractHolds(contract, reservations, labels),
          holdsKnown: reservations !== null,
          pendingShipmentId: asCount(contract.pending_shipment),
        },
      ]
    })
}

export function readContractStatus(
  frame: Frame,
  document: ReplayDocument,
): readonly ContractView[] {
  return contractViews(readWorld(frame), document.labels)
}

/** Snapshot reader shared by the economy panel; one implementation per shape. */
export function readContracts(
  worldSnapshot: unknown,
  labels: ReplayLabels = EMPTY_LABELS,
): readonly ContractView[] {
  return contractViews(readWorldSnapshot(worldSnapshot), labels)
}

const SHIPMENT_STATUSES = [
  'in_transit',
  'blocked',
  'delivered',
  'lost',
  'diverted',
  'cancelled',
] as const

export type ShipmentStatus = (typeof SHIPMENT_STATUSES)[number] | 'unknown'

export interface ShipmentView {
  readonly id: number
  readonly fromLabel: string
  readonly toLabel: string
  readonly resourceId: number | null
  readonly resourceLabel: string
  readonly quantity: ScaledValue
  readonly status: ShipmentStatus
  readonly rawStatus: string
  readonly dispatchedAt: number | null
  readonly arrivalAt: number | null
  /** Recorded route account ids; null when the wire records no route. */
  readonly route: readonly number[] | null
  readonly routeLabels: readonly string[]
  readonly routeRisk: number | null
  readonly maximumAcceptedRisk: number | null
  readonly routeCapacity: ScaledValue
  readonly contractId: number | null
  readonly contractPeriod: number | null
  readonly contractPeriodCount: number | null
}

function readRoute(raw: unknown): readonly number[] | null {
  if (!Array.isArray(raw)) return null
  const route: number[] = []
  for (const entry of raw) {
    const accountId = asCount(entry)
    if (accountId === null) return null
    route.push(accountId)
  }
  return route
}

function shipmentViews(world: WorldView | null, labels: ReplayLabels): ShipmentView[] {
  if (!world?.economy) return []
  const shipments = asRecord(world.economy.shipments) ?? {}

  return Object.entries(shipments)
    .sort(byNumericKey)
    .flatMap(([key, rawShipment]) => {
      const id = asCount(Number(key))
      const shipment = asRecord(rawShipment)
      if (id === null || !shipment) return []

      const rawStatus = asString(shipment.status) ?? 'unknown'
      const status: ShipmentStatus = (SHIPMENT_STATUSES as readonly string[]).includes(rawStatus)
        ? (rawStatus as ShipmentStatus)
        : 'unknown'
      const fromId = asCount(shipment.from)
      const toId = asCount(shipment.to)
      const resourceId = asCount(shipment.resource)
      const route = readRoute(shipment.route)

      return [
        {
          id,
          fromLabel: fromId === null ? 'Unknown account' : labelFor(labels.accounts, fromId, `Account ${fromId}`),
          toLabel: toId === null ? 'Unknown account' : labelFor(labels.accounts, toId, `Account ${toId}`),
          resourceId,
          resourceLabel:
            resourceId === null
              ? 'Unknown resource'
              : labelFor(labels.resources, resourceId, `Resource ${resourceId}`),
          quantity: readScaledQuantity(shipment.quantity),
          status,
          rawStatus,
          dispatchedAt: asCount(shipment.dispatched_at),
          arrivalAt: asCount(shipment.arrival_at),
          route,
          routeLabels:
            route === null
              ? []
              : route.map((accountId) => labelFor(labels.accounts, accountId, `Account ${accountId}`)),
          routeRisk: asCount(shipment.route_risk),
          maximumAcceptedRisk: asCount(shipment.maximum_accepted_risk),
          routeCapacity: readScaledQuantity(shipment.route_capacity),
          contractId: asCount(shipment.contract),
          contractPeriod: asCount(shipment.contract_period),
          contractPeriodCount: asCount(shipment.contract_period_count),
        },
      ]
    })
}

export function readShipments(frame: Frame, document: ReplayDocument): readonly ShipmentView[] {
  return shipmentViews(readWorld(frame), document.labels)
}

/** Snapshot reader shared by the economy panel; one implementation per shape. */
export function readShipmentsFrom(
  worldSnapshot: unknown,
  labels: ReplayLabels = EMPTY_LABELS,
): readonly ShipmentView[] {
  return shipmentViews(readWorldSnapshot(worldSnapshot), labels)
}

// ---------------------------------------------------------------------------
// Scheduled work: production receipts, contract lifecycle and rule events
// ---------------------------------------------------------------------------

/** Rule ids whose events belong to the scheduled-work view. */
export const SCHEDULED_WORK_RULES = [
  'world.production.v1',
  'world.contracts.v1',
  'world.justice.v1',
] as const

export const PRODUCTION_OUTCOMES = ['registered', 'completed', 'blocked'] as const
export type ProductionOutcome = (typeof PRODUCTION_OUTCOMES)[number] | 'unknown'

export const SCHEDULED_WORK_EVENT_KINDS = [
  'production_completed',
  'production_blocked',
  'maintenance_completed',
  'maintenance_blocked',
  'contract_period_settled',
  'contract_period_arrears',
  'contract_period_rejected',
  'contract_failed',
] as const
/**
 * Justice events are derived from the host-resolved command slug, so the set is
 * open (`justice_<kind>_applied` / `justice_<kind>_rejected`). Naming the
 * prefix pair keeps an unknown future slug legible without enumerating every
 * host command.
 */
export type JusticeEventKind =
  | `justice_${string}_applied`
  | `justice_${string}_rejected`
export type ScheduledWorkEventKind =
  | (typeof SCHEDULED_WORK_EVENT_KINDS)[number]
  | JusticeEventKind

function parseJusticeKind(
  rawKind: string,
): { readonly kind: string; readonly outcome: 'applied' | 'rejected' } | null {
  if (!rawKind.startsWith('justice_')) return null
  if (rawKind.endsWith('_applied')) {
    const kind = rawKind.slice('justice_'.length, rawKind.length - '_applied'.length)
    return kind.length > 0 ? { kind, outcome: 'applied' } : null
  }
  if (rawKind.endsWith('_rejected')) {
    const kind = rawKind.slice('justice_'.length, rawKind.length - '_rejected'.length)
    return kind.length > 0 ? { kind, outcome: 'rejected' } : null
  }
  return null
}

/**
 * One recorded blocking reason, kept verbatim. `unknown`, `unsupported`,
 * `temporarily_unavailable` and `denied` are separate states: this projection
 * never folds them into a single "blocked" verdict and never turns unknown
 * into zero.
 */
export interface BlockedReasonView {
  /** Serialized reason tag, e.g. `maintenance` or `access`. */
  readonly tag: string
  /** Recorded state string, verbatim; null when the wire wrote a structure. */
  readonly state: string | null
  /** Display line such as `maintenance: unknown`; never raw scaled integers. */
  readonly label: string
  /** Resource a structured reason names (input shortage), else null. */
  readonly resourceId: number | null
  /** Recorded quantity fields as scaled values, in wire order; format at render. */
  readonly quantities: readonly { readonly field: string; readonly value: ScaledValue }[]
  readonly raw: unknown
}

/** Quantity fields the core writes on structured production bottlenecks. */
const BOTTLENECK_QUANTITY_FIELDS = ['needed', 'available', 'remaining'] as const

function verbatimText(value: unknown): string {
  if (typeof value === 'string') return value
  const text = JSON.stringify(value)
  return text === undefined ? String(value) : text
}

function scalarText(value: unknown): string | null {
  if (typeof value === 'string') return value
  if (typeof value === 'boolean') return String(value)
  if (typeof value === 'number' && Number.isSafeInteger(value)) return String(value)
  return null
}

function readBlockedReason(raw: unknown): BlockedReasonView[] {
  const plain = { resourceId: null, quantities: [] }
  if (raw === null || raw === undefined) {
    return [{ tag: 'reason', state: null, label: 'unrecorded reason', ...plain, raw }]
  }
  if (typeof raw !== 'object') {
    const state = scalarText(raw)
    return [
      { tag: 'reason', state, label: state === null ? verbatimText(raw) : state, ...plain, raw },
    ]
  }
  const record = asRecord(raw)
  if (!record) {
    return [{ tag: 'reason', state: null, label: verbatimText(raw), ...plain, raw }]
  }
  const entries = Object.entries(record)
  if (entries.length === 0) {
    return [{ tag: 'reason', state: null, label: verbatimText(record), ...plain, raw }]
  }
  return entries.map(([tag, value]) => {
    const state = scalarText(value)
    const detail = asRecord(value)
    const quantities = detail
      ? BOTTLENECK_QUANTITY_FIELDS.filter((field) => field in detail).map((field) => ({
          field,
          value: readScaledQuantity(detail[field]),
        }))
      : []
    const resource = detail?.resource
    // Structured reasons carry scaled quantities: the label names the reason
    // and the view renders `quantities` through the canonical formatter.
    const label =
      state !== null ? `${tag}: ${state}` : quantities.length > 0 ? tag : `${tag}: ${verbatimText(value)}`
    return {
      tag,
      state,
      label,
      resourceId: typeof resource === 'number' && Number.isSafeInteger(resource) ? resource : null,
      quantities,
      raw: { [tag]: value },
    }
  })
}

export function readBlockedReasons(raw: unknown): readonly BlockedReasonView[] {
  return asArray(raw).flatMap(readBlockedReason)
}

/**
 * Quantity fields the runtime writes on a typed maintenance block reason
 * (`insufficient_stock { resource, needed, available }`). Kept separate from the
 * production bottleneck fields so neither shape is guessed from the other.
 */
const MAINTENANCE_REASON_QUANTITY_FIELDS = ['needed', 'available', 'remaining'] as const

/**
 * Read one typed maintenance reason (`{"kind": "insufficient_stock", ...}`)
 * verbatim. The reason kind stays the tag *and* the state, so it is visibly
 * distinct from `unknown`, `unsupported`, `temporarily_unavailable` and
 * `denied`; its quantities stay scaled values for the canonical formatter.
 */
function readMaintenanceReason(raw: unknown): readonly BlockedReasonView[] {
  if (raw === null || raw === undefined) return []
  const record = asRecord(raw)
  if (!record) return readBlockedReason(raw)
  const kind = asString(record.kind)
  if (kind === null) {
    // Not the typed shape: project the recorded tagged reasons as written.
    return readBlockedReason(raw)
  }
  const quantities = MAINTENANCE_REASON_QUANTITY_FIELDS.filter((field) => field in record).map(
    (field) => ({ field, value: readScaledQuantity(record[field]) }),
  )
  const detail = record.detail
  const label = quantities.length > 0 || detail === undefined ? kind : `${kind}: ${verbatimText(detail)}`
  return [
    {
      tag: kind,
      state: kind,
      label,
      resourceId: asCount(record.resource),
      quantities,
      raw,
    },
  ]
}

function readOutcome(raw: unknown): {
  readonly outcome: ProductionOutcome
  readonly rawOutcome: string
  readonly blocked: readonly BlockedReasonView[]
} {
  if (typeof raw === 'string') {
    const outcome: ProductionOutcome = (PRODUCTION_OUTCOMES as readonly string[]).includes(raw)
      ? (raw as ProductionOutcome)
      : 'unknown'
    return { outcome, rawOutcome: raw, blocked: [] }
  }
  const record = asRecord(raw)
  if (!record) return { outcome: 'unknown', rawOutcome: 'unknown', blocked: [] }
  const keys = Object.keys(record)
  if (keys.length === 1) {
    const key = keys[0]!
    if (key === 'blocked') {
      return {
        outcome: 'blocked',
        rawOutcome: 'blocked',
        blocked: readBlockedReasons(record[key]),
      }
    }
    if (key === 'registered' || key === 'completed') {
      return { outcome: key, rawOutcome: key, blocked: [] }
    }
    return { outcome: 'unknown', rawOutcome: key, blocked: [] }
  }
  return {
    outcome: 'unknown',
    rawOutcome: keys.length === 0 ? 'unknown' : keys.join('|'),
    blocked: [],
  }
}

export interface RecipeInputView {
  readonly resourceId: number | null
  readonly quantity: ScaledValue
}

function readRecipeInputs(snapshot: Record<string, unknown> | null): readonly RecipeInputView[] {
  if (!snapshot) return []
  return asArray(snapshot.inputs).flatMap((entry) => {
    const pair = asArray(entry)
    if (pair.length !== 2) return []
    // Quantities are serialized scaled integers; `readScaledQuantity` keeps a
    // fractional, negative or overflowing value `invalid` instead of coercing.
    return [{ resourceId: asCount(pair[0]), quantity: readScaledQuantity(pair[1]) }]
  })
}

export interface ProductionReceiptView {
  readonly sequence: number | null
  readonly tick: number | null
  readonly inputId: string | null
  readonly command: string | null
  readonly recipeId: number | null
  readonly recipeLabel: string
  readonly outputResourceId: number | null
  readonly outputLabel: string
  readonly inputs: readonly RecipeInputView[]
  readonly outcome: ProductionOutcome
  /** Outcome shape as recorded, e.g. `completed`, `blocked` or an unknown tag. */
  readonly rawOutcome: string
  readonly blocked: readonly BlockedReasonView[]
  readonly raw: unknown
}

export function readProductionReceipts(
  worldSnapshot: unknown,
  labels: ReplayLabels = { accounts: {}, resources: {}, people: {}, organizations: {} },
): readonly ProductionReceiptView[] {
  const world = readWorldSnapshot(worldSnapshot)
  if (!world) return []
  const journal = asRecord(world.record.production_journal)
  if (!journal) return []

  return asArray(journal.receipts).flatMap((entry) => {
    const receipt = asRecord(entry)
    if (!receipt) return []
    const input = asRecord(receipt.input)
    const command = input ? asRecord(input.command) : null
    const recipe = asRecord(receipt.recipe_snapshot)
    const recipeId = recipe ? asCount(recipe.id) : null
    const outputResourceId = recipe ? asCount(recipe.output) : null
    const outcome = readOutcome(receipt.outcome)
    const inputId = input ? asString(input.input_id) : null

    return [
      {
        sequence: asCount(receipt.sequence),
        tick: asCount(receipt.tick),
        inputId,
        command: command ? asString(command.kind) : null,
        recipeId,
        recipeLabel: recipeId === null ? 'Recipe not recorded' : `Recipe ${recipeId}`,
        outputResourceId,
        outputLabel:
          outputResourceId === null
            ? 'Output not recorded'
            : labelFor(labels.resources, outputResourceId, `Resource ${outputResourceId}`),
        inputs: readRecipeInputs(recipe),
        outcome: outcome.outcome,
        rawOutcome: outcome.rawOutcome,
        blocked: outcome.blocked,
        raw: receipt,
      },
    ]
  })
}

export interface ScheduledWorkEventView {
  readonly id: number | null
  readonly tick: number | null
  /** Known kind, or `unknown` for a future kind this viewer does not name. */
  readonly kind: ScheduledWorkEventKind | 'unknown'
  /** Kind exactly as recorded, including unrecognised future kinds. */
  readonly rawKind: string
  readonly knownKind: boolean
  readonly ruleId: string
  readonly message: string | null
  readonly reasonCode: string | null
  readonly contractId: number | null
  readonly shipmentId: number | null
  readonly period: number | null
  readonly scheduleId: string | null
  readonly inputId: string | null
  readonly receiptSequence: number | null
  readonly cause: string | null
  readonly blocked: readonly BlockedReasonView[]
  /** Production schedules this maintenance job covers; empty for other kinds. */
  readonly covers: readonly string[]
  /** Maintenance debit account, when the event records one. */
  readonly accountId: number | null
  /** Maintenance resource, when the event records one. */
  readonly resourceId: number | null
  /** Maintenance quantity as a scaled value; unknown when not recorded. */
  readonly quantity: ScaledValue
  /** `inputs.result.outcome` verbatim, e.g. `completed` / `blocked` / `applied`. */
  readonly resultOutcome: string | null
  /** Recorded justice slug (`record_finding`), or null for non-justice events. */
  readonly justiceKind: string | null
  readonly justiceOutcome: 'applied' | 'rejected' | null
  /** Tick a host-resolved justice input was due (recorded), else null. */
  readonly due: number | null
  /** `inputs.result` verbatim, for the inspector; null when not recorded. */
  readonly rawResult: unknown
  /** Verbatim error text on a rejected justice input, else null. */
  readonly resultError: string | null
  readonly causedBy: readonly number[]
  readonly effectCount: number
  readonly raw: unknown
}

/**
 * Project one recorded event into the scheduled-work view shape, without
 * filtering by rule. An unrecognised future kind is still projected (with
 * `kind: 'unknown'` and the recorded `rawKind`), so a newer runtime never
 * blanks the list or throws. Returns null for entries that are not events
 * (no `rule_id`).
 */
export function readEventView(raw: unknown): ScheduledWorkEventView | null {
  const event = asRecord(raw)
  if (!event) return null
  const ruleId = asString(event.rule_id)
  if (ruleId === null) return null

  const rawKind = asString(event.kind) ?? 'unknown'
  const justice = parseJusticeKind(rawKind)
  const knownKind =
    (SCHEDULED_WORK_EVENT_KINDS as readonly string[]).includes(rawKind) || justice !== null
  const inputs = asRecord(event.inputs)
  const result = inputs ? asRecord(inputs.result) : null
  const resultErrorRaw = result ? result.error : undefined
  const outcome = inputs ? readOutcome(inputs.outcome) : null

  // Maintenance job results stay typed: `insufficient_stock` (and friends) are
  // read verbatim, never folded into the production availability vocabulary.
  const blocked =
    rawKind === 'maintenance_blocked'
      ? readMaintenanceReason(result?.reason)
      : outcome && outcome.outcome === 'blocked'
        ? outcome.blocked
        : inputs && Array.isArray(inputs.blocked)
          ? readBlockedReasons(inputs.blocked)
          : []

  // Production events write `receipt_sequence` at the top level of `inputs`;
  // contract receipts nest it under `inputs.result`.
  const receiptSequence =
    inputs === null
      ? null
      : asCount(inputs.receipt_sequence) ?? (result ? asCount(result.receipt_sequence) : null)

  return {
    id: asCount(event.id),
    tick: asCount(event.tick),
    kind: knownKind ? (rawKind as ScheduledWorkEventKind) : 'unknown',
    rawKind,
    knownKind,
    ruleId,
    message: asString(event.message),
    reasonCode: asString(event.reason_code),
    contractId: inputs ? asCount(inputs.contract) : null,
    shipmentId: inputs ? asCount(inputs.shipment) : null,
    period: inputs ? asCount(inputs.period) : null,
    scheduleId: inputs ? asString(inputs.schedule_id) : null,
    inputId: inputs ? asString(inputs.input_id) : null,
    receiptSequence,
    cause: inputs ? asString(inputs.cause) : null,
    blocked,
    covers: inputs ? asArray(inputs.covers).flatMap((entry) => {
      const cover = asString(entry)
      return cover === null ? [] : [cover]
    }) : [],
    accountId: inputs ? asCount(inputs.account) : null,
    resourceId: inputs ? asCount(inputs.resource) : null,
    quantity: inputs ? readScaledQuantity(inputs.quantity) : UNKNOWN,
    resultOutcome: result ? asString(result.outcome) : null,
    justiceKind: justice ? justice.kind : null,
    justiceOutcome: justice ? justice.outcome : null,
    due: inputs ? asCount(inputs.due) : null,
    rawResult: inputs ? (inputs.result ?? null) : null,
    resultError:
      resultErrorRaw === undefined
        ? null
        : typeof resultErrorRaw === 'string'
          ? resultErrorRaw
          : verbatimText(resultErrorRaw),
    causedBy: asArray(event.caused_by).flatMap((rawCause) => {
      const causeId = asCount(rawCause)
      return causeId === null ? [] : [causeId]
    }),
    effectCount: asArray(event.effects).length,
    raw: event,
  }
}

/** Project only the events recorded under the scheduled-work rules. */
export function readScheduledWorkEvents(events: unknown): readonly ScheduledWorkEventView[] {
  const views: ScheduledWorkEventView[] = []
  for (const entry of asArray(events)) {
    const view = readEventView(entry)
    if (view === null || !(SCHEDULED_WORK_RULES as readonly string[]).includes(view.ruleId)) {
      continue
    }
    views.push(view)
  }
  return views
}

/**
 * Resolution of a recorded `caused_by` parent against the complete event set
 * supplied to the panel. `scheduled` means the parent is itself listed in the
 * scheduled-work view; `external` means it exists in the supplied window under
 * another rule (a host command, for example); `missing` means the supplied
 * events do not contain it, so the panel must not offer a dead button.
 */
export type CausalParentResolution =
  | {
      readonly status: 'scheduled'
      readonly index: number
      readonly event: ScheduledWorkEventView
    }
  | { readonly status: 'external'; readonly event: ScheduledWorkEventView }
  | { readonly status: 'missing' }

export function resolveCausalParent(events: unknown, id: number): CausalParentResolution {
  const scheduled = readScheduledWorkEvents(events)
  const index = scheduled.findIndex((event) => event.id === id)
  if (index >= 0) {
    return { status: 'scheduled', index, event: scheduled[index]! }
  }
  for (const entry of asArray(events)) {
    const view = readEventView(entry)
    if (view !== null && view.id === id) return { status: 'external', event: view }
  }
  return { status: 'missing' }
}

export interface ScheduledWorkView {
  readonly receipts: readonly ProductionReceiptView[]
  readonly contracts: readonly ContractView[]
  readonly events: readonly ScheduledWorkEventView[]
  readonly notes: readonly string[]
}

/**
 * Compose the read-only scheduled-work view from one snapshot. `worldSnapshot`
 * is the serialized World (from a replay frame or a live snapshot) and `events`
 * is the runtime's recorded event list. Nothing is simulated or inferred.
 */
export function readScheduledWork(
  worldSnapshot: unknown,
  labels: ReplayLabels = { accounts: {}, resources: {}, people: {}, organizations: {} },
  events: unknown = [],
): ScheduledWorkView {
  const world = readWorldSnapshot(worldSnapshot)
  const notes: string[] = []
  if (!world) {
    notes.push('World snapshot is unreadable; scheduled work shows unknown rather than zero.')
  } else {
    if (!asRecord(world.record.production_journal)) {
      notes.push('This World records no production journal; receipts are unknown, not zero.')
    }
    if (!world.economy) {
      notes.push('This World records no economy; contracts are unknown, not zero.')
    }
  }

  return {
    receipts: readProductionReceipts(worldSnapshot, labels),
    contracts: contractViews(world, labels),
    events: readScheduledWorkEvents(events),
    notes,
  }
}

// ---------------------------------------------------------------------------
// Evidence
// ---------------------------------------------------------------------------

export interface LedgerRowView {
  readonly id: number
  readonly tick: number | null
  readonly resourceId: number | null
  readonly resourceLabel: string
  readonly quantity: ScaledValue
  readonly cause: string
  readonly operation: string
  readonly movement: string
  readonly fromLabel: string
  readonly toLabel: string
  readonly raw: unknown
}

export type ReceiptResolution =
  | { readonly found: true; readonly summary: string; readonly tick: number | null; readonly raw: unknown }
  | { readonly found: false; readonly summary: string; readonly raw: null }

export interface ReceiptView {
  readonly store: string
  readonly id: string
  readonly found: boolean
  readonly summary: string
  readonly tick: number | null
  readonly raw: unknown
}

export interface EvidenceView {
  readonly ledgerRows: readonly LedgerRowView[]
  readonly missingLedgerIds: readonly number[]
  readonly receipts: readonly ReceiptView[]
}

function receiptByInputId(value: unknown, id: string): Record<string, unknown> | null {
  for (const entry of asArray(value)) {
    const receipt = asRecord(entry)
    if (!receipt) continue
    const input = asRecord(receipt.input)
    const inputId = input ? input.input_id : undefined
    if (inputId !== undefined && String(inputId) === id) return receipt
  }
  return null
}

function resolveReceipt(
  store: string,
  id: string,
  world: WorldView | null,
): ReceiptResolution {
  if (!world) {
    return { found: false, summary: 'World snapshot unreadable; receipt cannot be verified', raw: null }
  }
  const record = world.record
  if (store === 'production') {
    const journal = asRecord(record.production_journal)
    const receipt = journal ? receiptByInputId(journal.receipts, id) : null
    if (receipt) {
      return {
        found: true,
        summary: `Production receipt ${id} · tick ${asCount(receipt.tick) ?? '?'}`,
        tick: asCount(receipt.tick),
        raw: receipt,
      }
    }
    return { found: false, summary: 'Not found in the exported production journal', raw: null }
  }
  if (store === 'contract') {
    const journal = asRecord(record.contract_journal)
    const receipt = journal ? receiptByInputId(journal.receipts, id) : null
    if (receipt) {
      return {
        found: true,
        summary: `Contract receipt ${id} · tick ${asCount(receipt.tick) ?? '?'}`,
        tick: asCount(receipt.tick),
        raw: receipt,
      }
    }
    return { found: false, summary: 'Not found in the exported contract journal', raw: null }
  }
  if (store === 'operation') {
    for (const entry of asArray(record.operation_receipts)) {
      const receipt = asRecord(entry)
      if (!receipt) continue
      const request = asRecord(receipt.request)
      const inputId = request ? request.input_id : undefined
      const sequence = receipt.sequence
      if (String(inputId) === id || String(sequence) === id) {
        return {
          found: true,
          summary: `Operation receipt ${id} · ends at tick ${asCount(receipt.ends_at) ?? '?'}`,
          tick: request ? asCount(request.tick) : null,
          raw: receipt,
        }
      }
    }
    return { found: false, summary: 'Not found in the exported operation journal', raw: null }
  }
  if (store === 'status') {
    const statusStore = asRecord(record.status)
    const observations = statusStore ? asRecord(statusStore.observations) ?? {} : {}
    const observation = asRecord(observations[id])
    if (observation) {
      return {
        found: true,
        summary: `Status observation ${id} · tick ${asCount(observation.observed_at) ?? '?'}`,
        tick: asCount(observation.observed_at),
        raw: observation,
      }
    }
    return { found: false, summary: 'Not found in the exported status records', raw: null }
  }
  return { found: false, summary: `Unsupported receipt store ${store}`, raw: null }
}

export function readEvidence(frame: Frame, document: ReplayDocument): EvidenceView {
  const world = readWorld(frame)
  const labels = document.labels
  const ledgerRaw = world?.economy ? asArray(world.economy.ledger) : []
  const ledgerById = new Map<number, Record<string, unknown>>()
  for (const entry of ledgerRaw) {
    const row = asRecord(entry)
    if (!row) continue
    const id = asCount(row.id)
    if (id !== null) ledgerById.set(id, row)
  }

  const ledgerRows: LedgerRowView[] = []
  const missingLedgerIds: number[] = []
  for (const id of frame.evidence.ledgerIds) {
    const row = ledgerById.get(id)
    if (!row) {
      missingLedgerIds.push(id)
      continue
    }
    const resourceId = asCount(row.resource)
    const from = asCount(row.from)
    const to = asCount(row.to)
    ledgerRows.push({
      id,
      tick: asCount(row.tick),
      resourceId,
      resourceLabel:
        resourceId === null
          ? 'Unknown resource'
          : labelFor(labels.resources, resourceId, `Resource ${resourceId}`),
      quantity: readScaledQuantity(row.quantity),
      cause: asString(row.cause) ?? 'unknown cause',
      operation: asString(row.operation) ?? 'unknown operation',
      movement: asString(row.movement) ?? 'unknown',
      fromLabel: from === null ? '—' : labelFor(labels.accounts, from, `Account ${from}`),
      toLabel: to === null ? '—' : labelFor(labels.accounts, to, `Account ${to}`),
      raw: row,
    })
  }

  const receipts: ReceiptView[] = frame.evidence.receipts.map((reference) => {
    const resolution = resolveReceipt(reference.store, reference.id, world)
    return {
      store: reference.store,
      id: reference.id,
      found: resolution.found,
      summary: resolution.summary,
      tick: resolution.found ? resolution.tick : null,
      raw: resolution.raw,
    }
  })

  return { ledgerRows, missingLedgerIds, receipts }
}

// ---------------------------------------------------------------------------
// Trends
// ---------------------------------------------------------------------------

export interface TrendPoint {
  readonly frameId: string
  readonly tick: number
  readonly value: number | null
}

export interface TrendSeries {
  readonly unit: string
  readonly points: readonly TrendPoint[]
  /** True when at least one frame exposes a known value. */
  readonly known: boolean
}

export interface Trends {
  readonly depotFuel: TrendSeries
  readonly independentCredits: TrendSeries
  readonly wages: TrendSeries
}

export function buildTrends(document: ReplayDocument): Trends {
  const depotPoints: TrendPoint[] = []
  const creditPoints: TrendPoint[] = []
  const wagePoints: TrendPoint[] = []
  let wagesKnown = false

  for (const frame of document.frames) {
    const world = readWorld(frame)
    const accounts = readAccounts(frame, document)
    const depot = findResourceBalance(accounts, DEPOT_ACCOUNT_ID, FUEL_RESOURCE_ID)
    const depotAvailable = depot ? depot.available : null
    depotPoints.push({
      frameId: frame.id,
      tick: frame.tick,
      value: depotAvailable && depotAvailable.kind === 'known' ? depotAvailable.scaled : null,
    })

    const credits = findResourceBalance(accounts, INDEPENDENT_ACCOUNT_ID, CREDITS_RESOURCE_ID)
    const creditsAvailable = credits ? credits.available : null
    creditPoints.push({
      frameId: frame.id,
      tick: frame.tick,
      value: creditsAvailable && creditsAvailable.kind === 'known' ? creditsAvailable.scaled : null,
    })

    const ledger = world?.economy ? asArray(world.economy.ledger) : []
    let frameWageTotal = 0
    let frameWageKnown = true
    let frameHasWageRow = false
    for (const entry of ledger) {
      const row = asRecord(entry)
      if (!row) continue
      const cause = asString(row.cause)
      if (!cause || !(WAGE_CAUSES as readonly string[]).includes(cause)) continue
      frameHasWageRow = true
      const quantity = readScaledQuantity(row.quantity)
      if (quantity.kind === 'known') {
        frameWageTotal += quantity.scaled
      } else {
        frameWageKnown = false
      }
    }
    // Each exported `World` already carries the whole economy ledger, so this is
    // a cumulative total read from the frame itself — never accumulated twice.
    if (frameHasWageRow) {
      if (frameWageKnown) wagesKnown = true
      wagePoints.push({
        frameId: frame.id,
        tick: frame.tick,
        value: frameWageKnown ? frameWageTotal : null,
      })
    } else {
      wagePoints.push({ frameId: frame.id, tick: frame.tick, value: 0 })
    }
  }

  const creditsUnit = labelFor(document.labels.resources, CREDITS_RESOURCE_ID, 'Credits')
  const fuelUnit = labelFor(document.labels.resources, FUEL_RESOURCE_ID, 'Fuel')

  return {
    depotFuel: {
      unit: fuelUnit,
      points: depotPoints,
      known: depotPoints.some((point) => point.value !== null),
    },
    independentCredits: {
      unit: creditsUnit,
      points: creditPoints,
      known: creditPoints.some((point) => point.value !== null),
    },
    wages: { unit: creditsUnit, points: wagePoints, known: wagesKnown },
  }
}

// ---------------------------------------------------------------------------
// Overview
// ---------------------------------------------------------------------------

export interface OverviewView {
  readonly depotFuel: BalanceView
  readonly patrolPotential: NumericValue
  readonly patrolBottlenecks: readonly BottleneckView[]
  readonly independentCredits: ScaledValue
  readonly legalStates: readonly LegalStateView[]
  readonly peopleCount: CountValue
  readonly accountCount: CountValue
  readonly notes: readonly string[]
}

const MISSING_BALANCE: BalanceView = {
  known: false,
  available: UNKNOWN,
  reserved: UNKNOWN,
  inTransit: UNKNOWN,
  inaccessible: UNKNOWN,
  total: UNKNOWN,
}

export function readOverview(document: ReplayDocument, frame: Frame): OverviewView {
  const world = readWorld(frame)
  const labels = document.labels
  const accounts = readAccounts(frame, document)
  const assessment = readAssessment(frame, labels)
  const notes: string[] = []

  const depots = accounts.filter((entry) => entry.id === DEPOT_ACCOUNT_ID)
  const depotFuel = depots.length > 0 ? findResourceBalance(accounts, DEPOT_ACCOUNT_ID, FUEL_RESOURCE_ID) : null
  if (!world) notes.push('World snapshot is unreadable; metrics show unknown rather than zero.')
  else if (depots.length === 0) {
    notes.push(`The export has no account ${DEPOT_ACCOUNT_ID} (declared as the guard depot).`)
  } else if (!depotFuel) {
    notes.push(`The guard depot holds no recorded ${labels.resources[String(FUEL_RESOURCE_ID)] ?? 'fuel'} balance.`)
  }

  const independentWallet = accounts.find((entry) => entry.id === INDEPENDENT_ACCOUNT_ID)
  let independentCredits: ScaledValue = UNKNOWN
  if (independentWallet) {
    const credits = findResourceBalance(accounts, INDEPENDENT_ACCOUNT_ID, CREDITS_RESOURCE_ID)
    independentCredits = credits ? credits.available : UNKNOWN
    if (!credits) notes.push('The independent wallet holds no recorded credits balance.')
  } else if (world) {
    notes.push(`The export has no independent wallet account ${INDEPENDENT_ACCOUNT_ID}.`)
  }

  if (assessment.bottlenecks.length > 0) {
    notes.push('Patrol potential is capped by the bottlenecks recorded in this frame.')
  }
  const unreadable = accounts.flatMap((account) =>
    account.resources.filter((resource) => resource.balance.total.kind === 'invalid'),
  )
  if (unreadable.length > 0) {
    notes.push('At least one recorded balance could not be read as a non-negative scaled quantity.')
  }

  const people = readPeople(frame, document)
  const legalStates = people.map((person) => person.legalStatus)

  return {
    depotFuel: depotFuel ?? MISSING_BALANCE,
    patrolPotential: assessment.potential,
    patrolBottlenecks: assessment.bottlenecks,
    independentCredits,
    legalStates,
    peopleCount: world ? { kind: 'known', value: Object.keys(world.people).length } : UNKNOWN,
    accountCount: world ? { kind: 'known', value: Object.keys(world.accounts).length } : UNKNOWN,
    notes,
  }
}

/** Exposed for tests/UI: the value object for an invalid read. */
export const INVALID_VALUE = INVALID
export const KNOWN_ZERO = knownScaled(0)
