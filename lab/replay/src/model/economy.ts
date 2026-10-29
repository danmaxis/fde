/**
 * Read-only "Economy" projections over an already recorded snapshot.
 *
 * Accounts, stock buckets, the ledger, production capacity, contracts, holds,
 * shipments and contract events are projected from the serialized `World` and
 * the runtime's recorded event window. Nothing here decides a domain outcome,
 * advances a period, or derives stock from a recipe or any other feature:
 *
 * - the four canonical balance buckets stay separate, and any bucket the wire
 *   invents later is shown verbatim instead of being dropped;
 * - a recorded zero is a known zero, an absent bucket/resource is unknown or
 *   absent, and neither is rendered as the other;
 * - ledger rows, recipes, holds, shipments and contract events come only from
 *   what the snapshot recorded (no reconstruction from events);
 * - a causal parent is only offered when a recorded event delta actually wrote
 *   the row (`/economy/ledger/<n>` or `/economy/contract_events/<n>`); the
 *   panel then resolves it through the existing `resolveCausalParent` flow;
 * - contract and shipment rows reuse the extended projections in
 *   `./projections` instead of re-reading those wire shapes.
 */

import { readInstitutions } from './institutions'
import { pageCollection } from './pagination'
import {
  UNKNOWN,
  knownScaled,
  readBalance,
  readScaledQuantity,
  type ScaledValue,
} from './quantity'
import {
  readContracts,
  readShipmentsFrom,
  type ContractView,
  type ShipmentView,
} from './projections'
import type { ReplayLabels } from './replay'

export type EconomyTriState = boolean | null
export type BalanceBucketState = 'known' | 'unknown' | 'invalid'
export type LedgerMovementKind = 'source' | 'sink' | 'transfer' | 'bucket' | 'unknown'
export type EconomyAffiliation = 'affiliated' | 'independent' | 'unknown'
export type AccountGroupKind =
  | 'faction'
  | 'independent'
  | 'affiliation_unknown'
  | 'owner_not_recorded'

const EMPTY_LABELS: ReplayLabels = {
  accounts: {},
  resources: {},
  people: {},
  organizations: {},
}

/** The buckets `quantity.readBalance` names; every other recorded key is extra. */
const CANONICAL_BUCKETS = ['available', 'reserved', 'in_transit', 'inaccessible'] as const

const MOVEMENT_KINDS: Readonly<Record<string, LedgerMovementKind>> = {
  source: 'source',
  sink: 'sink',
  transfer: 'transfer',
  bucket_movement: 'bucket',
}

/** Contract-event kinds the runtime writes today; anything else stays legible. */
const CONTRACT_EVENT_KINDS = ['created', 'settled', 'arrears', 'failed', 'cancelled'] as const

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

function asFlag(value: unknown): EconomyTriState {
  return typeof value === 'boolean' ? value : null
}

/** Stable numeric ordering for serde map keys that arrive as strings. */
function byNumericKey(a: [string, unknown], b: [string, unknown]): number {
  const left = Number(a[0])
  const right = Number(b[0])
  if (Number.isFinite(left) && Number.isFinite(right)) return left - right
  return a[0].localeCompare(b[0])
}

/**
 * Resource labels: the export labels win, then the serialized catalogue name,
 * then the stable id. A live snapshot carries no labels, so the catalogue must
 * not be discarded.
 */
function resourceLabelMap(labels: ReplayLabels, catalogue: unknown): Record<string, string> {
  const map: Record<string, string> = { ...labels.resources }
  const catalogueRecord = asRecord(catalogue)
  if (!catalogueRecord) return map
  const rawResources = catalogueRecord.resources
  const entries = Array.isArray(rawResources)
    ? rawResources
    : Object.values(asRecord(rawResources) ?? {})
  for (const entry of entries) {
    const record = asRecord(entry)
    if (!record) continue
    const id = asCount(record.id)
    const name = asString(record.name)
    if (id === null || name === null) continue
    if (map[String(id)] === undefined) map[String(id)] = name
  }
  return map
}

function resourceLabel(map: Readonly<Record<string, string>>, id: number): string {
  return map[String(id)] ?? `Resource ${id}`
}

function accountLabel(labels: ReplayLabels, id: number): string {
  return labels.accounts[String(id)] ?? `Account ${id}`
}

// ---------------------------------------------------------------------------
// Stock buckets
// ---------------------------------------------------------------------------

export interface EconomyBucketView {
  /** Recorded bucket key, e.g. `available`, `in_transit` or a future extra. */
  readonly name: string
  /** True for the four buckets the balance contract names. */
  readonly canonical: boolean
  /** True when the key was actually present on the recorded balance. */
  readonly recorded: boolean
  readonly value: ScaledValue
  readonly state: BalanceBucketState
  /** True only for a recorded zero; an unknown value is never "zero". */
  readonly zero: boolean
}

function readBucket(name: string, canonical: boolean, balance: Record<string, unknown>): EconomyBucketView {
  const recorded = name in balance
  const value = readScaledQuantity(balance[name])
  return {
    name,
    canonical,
    recorded,
    value,
    state: value.kind,
    zero: value.kind === 'known' && value.scaled === 0,
  }
}

/**
 * Every recorded bucket in wire order: the four canonical ones first (absent
 * ones stay `recorded: false` / unknown), then any extra key verbatim.
 */
export function readBalanceBuckets(raw: unknown): readonly EconomyBucketView[] {
  const balance = asRecord(raw)
  if (!balance) return []
  const buckets = CANONICAL_BUCKETS.map((name) => readBucket(name, true, balance))
  for (const [name] of Object.entries(balance)) {
    if ((CANONICAL_BUCKETS as readonly string[]).includes(name)) continue
    buckets.push(readBucket(name, false, balance))
  }
  return buckets
}

export interface EconomyResourceView {
  readonly resourceId: number
  readonly resourceLabel: string
  readonly buckets: readonly EconomyBucketView[]
  /** Sum of the canonical buckets; unknown when any of them is not known. */
  readonly total: ScaledValue
  readonly balanceKnown: boolean
}

function readResourceBalances(
  rawBalances: unknown,
  labels: Readonly<Record<string, string>>,
): EconomyResourceView[] {
  const balances = asRecord(rawBalances)
  if (!balances) return []
  return Object.entries(balances)
    .sort(byNumericKey)
    .flatMap(([key, rawBalance]) => {
      const resourceId = asCount(Number(key))
      if (resourceId === null) return []
      return [
        {
          resourceId,
          resourceLabel: resourceLabel(labels, resourceId),
          buckets: readBalanceBuckets(rawBalance),
          total: readBalance(rawBalance).total,
          balanceKnown: asRecord(rawBalance) !== null,
        },
      ]
    })
}

// ---------------------------------------------------------------------------
// Ledger
// ---------------------------------------------------------------------------

export interface EconomyLedgerRowView {
  readonly id: number
  readonly tick: number | null
  /** Recorded `movement` verbatim (e.g. `bucket_movement`). */
  readonly movement: string
  readonly movementKind: LedgerMovementKind
  readonly operation: string
  readonly operationRecorded: boolean
  readonly cause: string
  readonly causeRecorded: boolean
  readonly resourceId: number | null
  readonly resourceLabel: string
  readonly quantity: ScaledValue
  readonly fromId: number | null
  readonly fromLabel: string
  readonly toId: number | null
  readonly toLabel: string
  /**
   * Recorded events whose effect delta wrote this row. Empty means the supplied
   * event window records no such event; it is not a claim that none happened.
   */
  readonly causalEventIds: readonly number[]
  readonly raw: unknown
}

function readLedgerRows(
  rawLedger: unknown,
  labels: Readonly<Record<string, string>>,
  accountLabels: ReplayLabels,
  causal: ReadonlyMap<number, readonly number[]>,
): EconomyLedgerRowView[] {
  return asArray(rawLedger).flatMap((entry) => {
    const row = asRecord(entry)
    if (!row) return []
    const id = asCount(row.id)
    if (id === null) return []
    const resourceId = asCount(row.resource)
    const fromId = asCount(row.from)
    const toId = asCount(row.to)
    const movement = asString(row.movement) ?? 'movement not recorded'
    const operation = asString(row.operation)
    const cause = asString(row.cause)
    return [
      {
        id,
        tick: asCount(row.tick),
        movement,
        movementKind: MOVEMENT_KINDS[movement] ?? 'unknown',
        operation: operation ?? 'operation not recorded',
        operationRecorded: operation !== null,
        cause: cause ?? 'cause not recorded',
        causeRecorded: cause !== null,
        resourceId,
        resourceLabel:
          resourceId === null ? 'resource not recorded' : resourceLabel(labels, resourceId),
        quantity: readScaledQuantity(row.quantity),
        fromId,
        fromLabel: fromId === null ? 'no source account' : accountLabel(accountLabels, fromId),
        toId,
        toLabel: toId === null ? 'no destination account' : accountLabel(accountLabels, toId),
        causalEventIds: causal.get(id) ?? [],
        raw: row,
      },
    ]
  })
}

/** Most recent first: tick descending, then ledger id descending. */
function byMostRecent(left: EconomyLedgerRowView, right: EconomyLedgerRowView): number {
  const leftTick = left.tick ?? -1
  const rightTick = right.tick ?? -1
  if (leftTick !== rightTick) return rightTick - leftTick
  return right.id - left.id
}

export interface LedgerPage {
  readonly total: number
  readonly page: number
  readonly pages: number
  readonly rows: readonly EconomyLedgerRowView[]
}

/**
 * Presentation pagination over one account's recorded ledger. Every row stays
 * reachable: the page window never truncates the exported population.
 */
export function ledgerPage(
  account: EconomyAccountView,
  requestedPage: number,
  size = 20,
): LedgerPage {
  // An array keeps the projection's most-recent-first order; a numeric-keyed
  // record would be re-ordered ascending by JavaScript property ordering.
  const paged = pageCollection([...account.ledger], requestedPage, size)
  if (!paged) return { total: 0, page: 0, pages: 1, rows: [] }
  return {
    total: paged.total,
    page: paged.page,
    pages: paged.pages,
    rows: paged.entries.flatMap(([, row]) => (row ? [row as EconomyLedgerRowView] : [])),
  }
}

// ---------------------------------------------------------------------------
// Causal links recorded by event deltas
// ---------------------------------------------------------------------------

interface CausalMaps {
  readonly ledger: Map<number, readonly number[]>
  readonly contractEvents: Map<number, readonly number[]>
}

function pushLink(map: Map<number, number[]>, key: number, eventId: number): void {
  const existing = map.get(key)
  if (existing === undefined) map.set(key, [eventId])
  else if (!existing.includes(eventId)) existing.push(eventId)
}

function sameContractEvent(
  candidate: Record<string, unknown>,
  recorded: Record<string, unknown>,
): boolean {
  return (
    asCount(candidate.contract) === asCount(recorded.contract) &&
    asString(candidate.kind) === asString(recorded.kind) &&
    asCount(candidate.period) === asCount(recorded.period) &&
    asCount(candidate.tick) === asCount(recorded.tick)
  )
}

/**
 * Index the ledger rows and contract events that a recorded event delta wrote.
 * The link is literal: an effect path under `/economy/ledger/<n>` carries the
 * written row (identified by its own recorded `id`), and a path under
 * `/economy/contract_events/<n>` carries the written contract-event record. A
 * path that does not resolve to an equal record is ignored rather than guessed.
 */
function buildCausalMaps(events: unknown, contractEvents: readonly Record<string, unknown>[]): CausalMaps {
  const ledger = new Map<number, number[]>()
  const contract = new Map<number, number[]>()

  for (const rawEvent of asArray(events)) {
    const event = asRecord(rawEvent)
    if (!event) continue
    const eventId = asCount(event.id)
    if (eventId === null) continue
    for (const rawEffect of asArray(event.effects)) {
      const effect = asRecord(rawEffect)
      if (!effect) continue
      const path = asString(effect.path)
      if (path === null) continue
      const after = asRecord(effect.after)

      if (/^\/economy\/ledger\/\d+$/.test(path)) {
        const rowId = after ? asCount(after.id) : null
        if (rowId !== null) pushLink(ledger, rowId, eventId)
        continue
      }

      const contractMatch = /^\/economy\/contract_events\/(\d+)$/.exec(path)
      if (contractMatch !== null && after !== null) {
        const recorded = contractEvents[Number(contractMatch[1])]
        if (recorded !== undefined && sameContractEvent(after, recorded)) {
          pushLink(contract, Number(contractMatch[1]), eventId)
          continue
        }
        const index = contractEvents.findIndex((entry) => sameContractEvent(after, entry))
        if (index >= 0) pushLink(contract, index, eventId)
      }
    }
  }

  return { ledger, contractEvents: contract }
}

// ---------------------------------------------------------------------------
// Production capacity and recorded usage
// ---------------------------------------------------------------------------

export interface RecipeInputView {
  readonly resourceId: number | null
  readonly resourceLabel: string
  readonly quantity: ScaledValue
}

export interface RecipeUsageView {
  readonly tick: number | null
  readonly receipts: number
  /** Proposed batches recorded for the tick, whether or not they completed. */
  readonly planned: ScaledValue
  /** Batches the journal recorded as completed in the tick (a known zero when blocked). */
  readonly completed: ScaledValue
  /** Labour recorded on the completed plans in the tick. */
  readonly labor: ScaledValue
}

export interface RecipeCapacityView {
  readonly id: number
  readonly source: string | null
  readonly authority: string | null
  readonly outputResourceId: number | null
  readonly outputLabel: string
  readonly outputCapacity: ScaledValue
  readonly laborCapacity: ScaledValue
  readonly accessRequired: EconomyTriState
  readonly maintained: EconomyTriState
  /** Declared inputs at the output capacity, verbatim; never scaled here. */
  readonly inputs: readonly RecipeInputView[]
  readonly usage: readonly RecipeUsageView[]
  /** True only when a production journal was exported. */
  readonly usageKnown: boolean
  readonly raw: unknown
}

/** Checked addition of scaled values: overflow or unknown stays non-known. */
function addScaled(left: ScaledValue, right: ScaledValue): ScaledValue {
  if (left.kind === 'invalid' || right.kind === 'invalid') return { kind: 'invalid' }
  if (left.kind !== 'known' || right.kind !== 'known') return UNKNOWN
  const sum = left.scaled + right.scaled
  return Number.isSafeInteger(sum) ? knownScaled(sum) : { kind: 'invalid' }
}

function isCompletedOutcome(raw: unknown): boolean {
  if (raw === 'completed') return true
  const record = asRecord(raw)
  return record !== null && 'completed' in record
}

interface UsageAccumulator {
  tick: number | null
  receipts: number
  planned: ScaledValue
  completed: ScaledValue
  labor: ScaledValue
}

function usageKey(tick: number | null): string {
  return tick === null ? 'tick-unknown' : String(tick)
}

/** Group journal receipts into per-tick usage per recipe id. */
function readUsage(
  journal: Record<string, unknown> | null,
): { byRecipe: Map<number, RecipeUsageView[]>; unknownRecipeReceipts: number } {
  const byRecipe = new Map<number, RecipeUsageView[]>()
  if (!journal) return { byRecipe, unknownRecipeReceipts: 0 }
  let unknownRecipeReceipts = 0

  for (const rawReceipt of asArray(journal.receipts)) {
    const receipt = asRecord(rawReceipt)
    if (!receipt) continue
    const input = asRecord(receipt.input)
    const command = input ? asRecord(input.command) : null
    const plan = command ? asRecord(command.plan) : null
    const recipeSnapshot = asRecord(receipt.recipe_snapshot)
    const recipeId =
      (recipeSnapshot ? asCount(recipeSnapshot.id) : null) ??
      (plan ? asCount(plan.recipe) : null)
    if (recipeId === null) {
      unknownRecipeReceipts += 1
      continue
    }
    const tick = asCount(receipt.tick)
    const planned = readScaledQuantity(plan?.quantity)
    const labor = readScaledQuantity(plan?.labor)
    const completed = isCompletedOutcome(receipt.outcome)

    const rows = byRecipe.get(recipeId) ?? []
    const index = rows.findIndex((row) => usageKey(row.tick) === usageKey(tick))
    const current: UsageAccumulator =
      index >= 0
        ? {
            tick: rows[index]!.tick,
            receipts: rows[index]!.receipts,
            planned: rows[index]!.planned,
            completed: rows[index]!.completed,
            labor: rows[index]!.labor,
          }
        : { tick, receipts: 0, planned: knownScaled(0), completed: knownScaled(0), labor: knownScaled(0) }

    const next: RecipeUsageView = {
      tick: current.tick,
      receipts: current.receipts + 1,
      planned: addScaled(current.planned, planned),
      completed: addScaled(current.completed, completed ? planned : knownScaled(0)),
      labor: addScaled(current.labor, completed ? labor : knownScaled(0)),
    }
    if (index >= 0) rows[index] = next
    else rows.push(next)
    byRecipe.set(recipeId, rows)
  }

  for (const rows of byRecipe.values()) {
    rows.sort((left, right) => {
      const leftTick = left.tick ?? Number.MAX_SAFE_INTEGER
      const rightTick = right.tick ?? Number.MAX_SAFE_INTEGER
      if (leftTick !== rightTick) return leftTick - rightTick
      return 0
    })
  }
  return { byRecipe, unknownRecipeReceipts }
}

function readRecipeInputs(
  raw: unknown,
  labels: Readonly<Record<string, string>>,
): RecipeInputView[] {
  return asArray(raw).flatMap((entry) => {
    const pair = asArray(entry)
    if (pair.length !== 2) return []
    const resourceId = asCount(pair[0])
    return [
      {
        resourceId,
        resourceLabel:
          resourceId === null ? 'resource not recorded' : resourceLabel(labels, resourceId),
        quantity: readScaledQuantity(pair[1]),
      },
    ]
  })
}

// ---------------------------------------------------------------------------
// Contract events
// ---------------------------------------------------------------------------

export interface ContractEventView {
  readonly index: number
  readonly contractId: number | null
  /** Recorded kind verbatim, e.g. `created`, `settled`, `failed`. */
  readonly kind: string
  readonly kindKnown: boolean
  readonly period: number | null
  readonly tick: number | null
  readonly cause: string | null
  readonly causalEventIds: readonly number[]
  readonly raw: unknown
}

// ---------------------------------------------------------------------------
// Accounts and groups
// ---------------------------------------------------------------------------

export interface EconomyAccountView {
  readonly id: number
  readonly label: string
  /** `other` covers any owner kind this viewer does not name. */
  readonly ownerKind: 'person' | 'organization' | 'other'
  readonly ownerRawKind: string | null
  readonly ownerId: number | null
  readonly ownerLabel: string
  readonly affiliation: EconomyAffiliation
  readonly organizationId: number | null
  readonly organizationLabel: string | null
  readonly location: number | null
  readonly resources: readonly EconomyResourceView[]
  readonly balancesKnown: boolean
  readonly ledger: readonly EconomyLedgerRowView[]
  readonly ledgerKnown: boolean
  readonly raw: unknown
}

export interface AccountPage {
  readonly total: number
  readonly page: number
  readonly pages: number
  readonly accounts: readonly EconomyAccountView[]
}

/**
 * Presentation pagination over one faction's account list. Every recorded
 * account stays reachable; the page window never truncates the population.
 */
export function accountPage(
  group: EconomyAccountGroup,
  requestedPage: number,
  size = 25,
): AccountPage {
  const paged = pageCollection([...group.accounts], requestedPage, size)
  if (!paged) return { total: 0, page: 0, pages: 1, accounts: [] }
  return {
    total: paged.total,
    page: paged.page,
    pages: paged.pages,
    accounts: paged.entries.flatMap(([, account]) =>
      account ? [account as EconomyAccountView] : [],
    ),
  }
}

export interface EconomyAccountGroup {
  readonly key: string
  readonly kind: AccountGroupKind
  readonly organizationId: number | null
  readonly label: string
  /** True when the organization is a faction recorded by the institutions projection. */
  readonly recordedInInstitutions: boolean
  readonly accounts: readonly EconomyAccountView[]
}

interface GroupDraft {
  key: string
  kind: AccountGroupKind
  organizationId: number | null
  label: string
  recordedInInstitutions: boolean
  accounts: EconomyAccountView[]
}

// ---------------------------------------------------------------------------
// The composed view
// ---------------------------------------------------------------------------

export interface EconomyView {
  readonly groups: readonly EconomyAccountGroup[]
  readonly accountsKnown: boolean
  readonly orphanLedgerRows: readonly number[]
  readonly ledgerKnown: boolean
  readonly recipes: readonly RecipeCapacityView[]
  readonly recipesKnown: boolean
  /** True only when a production journal was exported at all. */
  readonly usageKnown: boolean
  readonly contracts: readonly ContractView[]
  readonly contractsKnown: boolean
  readonly shipments: readonly ShipmentView[]
  readonly shipmentsKnown: boolean
  readonly contractEvents: readonly ContractEventView[]
  readonly contractEventsKnown: boolean
  readonly resourceLabels: Readonly<Record<string, string>>
  readonly notes: readonly string[]
}

/**
 * Compose the read-only economy view from one snapshot. `worldSnapshot` is the
 * serialized World (from a replay frame or a live snapshot), `labels` the
 * export's label block (empty for live snapshots) and `events` the runtime's
 * recorded event window. Nothing is simulated, advanced or inferred.
 */
export function readEconomy(
  worldSnapshot: unknown,
  labels: ReplayLabels = EMPTY_LABELS,
  events: unknown = [],
): EconomyView {
  const world = asRecord(worldSnapshot)
  if (!world) {
    return {
      groups: [],
      accountsKnown: false,
      orphanLedgerRows: [],
      ledgerKnown: false,
      recipes: [],
      recipesKnown: false,
      usageKnown: false,
      contracts: [],
      contractsKnown: false,
      shipments: [],
      shipmentsKnown: false,
      contractEvents: [],
      contractEventsKnown: false,
      resourceLabels: { ...labels.resources },
      notes: [
        'World snapshot is unreadable; accounts, ledger, capacity, contracts and logistics show unknown rather than zero.',
      ],
    }
  }

  const notes: string[] = []
  const economy = asRecord(world.economy)
  if (!economy) {
    notes.push(
      'This World records no economy; accounts, ledger, capacity, contracts and logistics are unknown, not empty.',
    )
  }

  const resourceLabels = resourceLabelMap(labels, economy?.catalogue)
  const effectiveLabels: ReplayLabels = { ...labels, resources: resourceLabels }

  // Institutions give ownership its faction/membership meaning; they are never
  // used to invent an affiliation the snapshot does not record.
  const institutions = readInstitutions(worldSnapshot, effectiveLabels, [])
  const factions = new Map(
    institutions.factions.map((faction) => [faction.organizationId, faction] as const),
  )
  const people = new Map(
    institutions.people.map((person) => [person.id, person] as const),
  )

  // ---- ledger + causal links -------------------------------------------
  const rawContractEvents = economy ? economy.contract_events : undefined
  const contractEventsKnown = Array.isArray(rawContractEvents)
  const contractEventRecords = asArray(rawContractEvents).flatMap((entry) => {
    const record = asRecord(entry)
    return record === null ? [] : [record]
  })
  const causal = buildCausalMaps(events, contractEventRecords)

  const ledgerKnown = economy !== null && Array.isArray(economy.ledger)
  if (!ledgerKnown) {
    notes.push('This World records no economy ledger; ledger entries are unknown, not zero.')
  }
  const allLedgerRows = readLedgerRows(economy?.ledger, resourceLabels, labels, causal.ledger)

  // ---- accounts ---------------------------------------------------------
  const rawAccounts = economy ? asRecord(economy.accounts) : null
  const accountsKnown = rawAccounts !== null
  if (!accountsKnown) {
    notes.push('This World records no account map; accounts are unknown, not empty.')
  }

  const ledgerByAccount = new Map<number, EconomyLedgerRowView[]>()
  for (const row of allLedgerRows) {
    for (const accountId of new Set([row.fromId, row.toId])) {
      if (accountId === null) continue
      const rows = ledgerByAccount.get(accountId) ?? []
      rows.push(row)
      ledgerByAccount.set(accountId, rows)
    }
  }

  const groupDrafts = new Map<string, GroupDraft>()
  function factionGroup(organizationId: number): GroupDraft {
    const key = `faction:${organizationId}`
    const existing = groupDrafts.get(key)
    if (existing) return existing
    const faction = factions.get(organizationId)
    const draft: GroupDraft = {
      key,
      kind: 'faction',
      organizationId,
      label: faction ? faction.name : `Organization ${organizationId}`,
      recordedInInstitutions: faction !== undefined,
      accounts: [],
    }
    groupDrafts.set(key, draft)
    return draft
  }
  function singleGroup(
    key: string,
    kind: AccountGroupKind,
    label: string,
  ): GroupDraft {
    const existing = groupDrafts.get(key)
    if (existing) return existing
    const draft: GroupDraft = {
      key,
      kind,
      organizationId: null,
      label,
      recordedInInstitutions: false,
      accounts: [],
    }
    groupDrafts.set(key, draft)
    return draft
  }

  const accounts: EconomyAccountView[] = Object.entries(rawAccounts ?? {})
    .sort(byNumericKey)
    .flatMap(([key, rawAccount]) => {
      const id = asCount(Number(key))
      const account = asRecord(rawAccount)
      if (id === null || !account) return []

      const owner = asRecord(account.owner)
      const ownerRawKind = owner ? asString(owner.kind) : null
      const ownerKind: EconomyAccountView['ownerKind'] =
        ownerRawKind === 'person' || ownerRawKind === 'organization' ? ownerRawKind : 'other'
      const ownerId = owner ? asCount(owner.id) : null

      const person = ownerKind === 'person' && ownerId !== null ? people.get(ownerId) ?? null : null
      const organizationId =
        ownerKind === 'organization'
          ? ownerId
          : person && person.affiliation === 'affiliated'
            ? person.membershipId
            : null
      const affiliation: EconomyAffiliation =
        ownerKind === 'organization'
          ? 'affiliated'
          : ownerKind === 'person'
            ? (person?.affiliation ?? 'unknown')
            : 'unknown'

      let ownerLabel: string
      if (ownerKind === 'organization') {
        const faction = ownerId === null ? undefined : factions.get(ownerId)
        ownerLabel =
          faction?.name ??
          (ownerId === null
            ? 'Organization not recorded'
            : labels.organizations[String(ownerId)] ?? `Organization ${ownerId}`)
      } else if (ownerKind === 'person') {
        ownerLabel =
          person?.name ??
          (ownerId === null
            ? 'Person not recorded'
            : labels.people[String(ownerId)] ?? `Person ${ownerId}`)
      } else {
        ownerLabel =
          ownerRawKind === null
            ? 'Owner kind not recorded'
            : `Owner kind ${ownerRawKind}`
      }

      const rows = ledgerByAccount.get(id) ?? []
      rows.sort(byMostRecent)

      const view: EconomyAccountView = {
        id,
        label: accountLabel(labels, id),
        ownerKind,
        ownerRawKind,
        ownerId,
        ownerLabel,
        affiliation,
        organizationId,
        organizationLabel:
          organizationId === null
            ? null
            : factions.get(organizationId)?.name ?? `Organization ${organizationId}`,
        location: asCount(account.location),
        resources: readResourceBalances(account.balances, resourceLabels),
        balancesKnown: asRecord(account.balances) !== null,
        ledger: rows,
        ledgerKnown,
        raw: account,
      }

      if (ownerKind === 'other') {
        singleGroup(
          'owner_not_recorded',
          'owner_not_recorded',
          'Owner not recorded as a person or organization',
        ).accounts.push(view)
      } else if (affiliation === 'affiliated' && organizationId !== null) {
        factionGroup(organizationId).accounts.push(view)
      } else if (affiliation === 'independent') {
        singleGroup(
          'independent',
          'independent',
          'Independent accounts · no membership',
        ).accounts.push(view)
      } else {
        singleGroup(
          'affiliation_unknown',
          'affiliation_unknown',
          'Owner affiliation unknown',
        ).accounts.push(view)
      }
      return [view]
    })

  const groups: EconomyAccountGroup[] = [...groupDrafts.values()]
    .filter((draft) => draft.accounts.length > 0)
    .sort((left, right) => {
      const rank = (kind: AccountGroupKind): number =>
        kind === 'faction' ? 0 : kind === 'independent' ? 1 : kind === 'affiliation_unknown' ? 2 : 3
      const byKind = rank(left.kind) - rank(right.kind)
      if (byKind !== 0) return byKind
      return (left.organizationId ?? 0) - (right.organizationId ?? 0)
    })

  const knownAccountIds = new Set(accounts.map((account) => account.id))
  const orphanLedgerRows = allLedgerRows
    .filter(
      (row) =>
        (row.fromId !== null && !knownAccountIds.has(row.fromId)) ||
        (row.toId !== null && !knownAccountIds.has(row.toId)),
    )
    .map((row) => row.id)
  if (orphanLedgerRows.length > 0) {
    notes.push(
      `The ledger names ${orphanLedgerRows.length} row(s) that touch an account this snapshot does not export.`,
    )
  }

  // ---- production capacity ---------------------------------------------
  const rawRecipes = economy ? asRecord(economy.recipes) : null
  const recipesKnown = rawRecipes !== null
  if (!recipesKnown) {
    notes.push('This World records no recipe catalogue; production capacity is unknown, not zero.')
  }
  const journal = asRecord(world.production_journal)
  const usageKnown = journal !== null
  if (!usageKnown) {
    notes.push(
      'This World records no production journal; recorded per-tick production usage is unknown, not zero.',
    )
  }
  const usage = readUsage(journal)

  const recipeIds = new Set<number>()
  const recipes: RecipeCapacityView[] = Object.entries(rawRecipes ?? {})
    .sort(byNumericKey)
    .flatMap(([key, rawRecipe]) => {
      const id = asCount(Number(key))
      const recipe = asRecord(rawRecipe)
      if (id === null || !recipe) return []
      recipeIds.add(id)
      const outputResourceId = asCount(recipe.output)
      return [
        {
          id,
          source: asString(recipe.source),
          authority: asString(recipe.authority),
          outputResourceId,
          outputLabel:
            outputResourceId === null
              ? 'output not recorded'
              : resourceLabel(resourceLabels, outputResourceId),
          outputCapacity: readScaledQuantity(recipe.output_capacity),
          laborCapacity: readScaledQuantity(recipe.labor_capacity),
          accessRequired: asFlag(recipe.access_required),
          maintained: asFlag(recipe.maintained),
          inputs: readRecipeInputs(recipe.inputs, resourceLabels),
          usage: usage.byRecipe.get(id) ?? [],
          usageKnown,
          raw: recipe,
        },
      ]
    })

  let receiptsOutsideCatalogue = 0
  for (const recipeId of usage.byRecipe.keys()) {
    if (!recipeIds.has(recipeId)) {
      receiptsOutsideCatalogue += usage.byRecipe.get(recipeId)!.reduce(
        (total, row) => total + row.receipts,
        0,
      )
    }
  }
  const unlabelledReceipts = usage.unknownRecipeReceipts + receiptsOutsideCatalogue
  if (unlabelledReceipts > 0) {
    notes.push(
      `The production journal records ${unlabelledReceipts} receipt(s) for recipes not in this snapshot's catalogue; they are not merged into a recipe's usage.`,
    )
  }
  if (recipes.length > 0) {
    notes.push(
      'A declared capacity is a limit, not stock: recorded journal usage is shown separately and native production is never added to stock.',
    )
  }

  // ---- contracts, holds, logistics -------------------------------------
  const contractsKnown = economy !== null && asRecord(economy.contracts) !== null
  if (!contractsKnown) {
    notes.push('This World records no contract map; contracts are unknown, not empty.')
  }
  const shipmentsKnown = economy !== null && asRecord(economy.shipments) !== null
  if (!shipmentsKnown) {
    notes.push('This World records no shipments; logistics is unknown, not none recorded.')
  }
  if (!contractEventsKnown) {
    notes.push('This World records no contract events; contract events are unknown, not empty.')
  }

  const contractEvents: ContractEventView[] = contractEventRecords.map((record, index) => {
    const kind = asString(record.kind) ?? 'kind not recorded'
    return {
      index,
      contractId: asCount(record.contract),
      kind,
      kindKnown: (CONTRACT_EVENT_KINDS as readonly string[]).includes(kind),
      period: asCount(record.period),
      tick: asCount(record.tick),
      cause: asString(record.cause),
      causalEventIds: causal.contractEvents.get(index) ?? [],
      raw: record,
    }
  })

  return {
    groups,
    accountsKnown,
    orphanLedgerRows,
    ledgerKnown,
    recipes,
    recipesKnown,
    usageKnown,
    contracts: readContracts(worldSnapshot, effectiveLabels),
    contractsKnown,
    shipments: readShipmentsFrom(worldSnapshot, effectiveLabels),
    shipmentsKnown,
    contractEvents,
    contractEventsKnown,
    resourceLabels,
    notes,
  }
}
