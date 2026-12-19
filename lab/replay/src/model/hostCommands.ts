/**
 * Typed host-command payloads and their audit resolution. The browser only
 * requests: `POST /simulation/command` is acceptance, and whether the runtime
 * applied or refused a command is decided later and read back from the
 * recorded `command_applied` / `command_rejected` events that cite the
 * acceptance. Nothing here simulates or predicts a domain outcome.
 */
import { boundedInteger, isRecord } from './live'

export const LAB_KINDS = [
  'standard', 'fuel_shortage', 'fde15', 'daily_life', 'daily_life_planner', 'daily_life_regional',
  'daily_life_regional_flexible', 'daily_life_regional_resolute',
  'daily_life_circulation_flexible', 'daily_life_circulation_resolute',
  'daily_life_lending_bank', 'daily_life_lending_shark', 'daily_life_lending_servitude',
  'daily_life_two_voices', 'daily_life_one_at_the_table',
  'daily_life_for_gain', 'daily_life_factions',
] as const
export type LabKind = typeof LAB_KINDS[number]
export const isLabKind = (value: unknown): value is LabKind =>
  typeof value === 'string' && (LAB_KINDS as readonly string[]).includes(value)

export const STATUS_CHANGES = ['detained', 'released', 'dead'] as const
export type StatusChange = typeof STATUS_CHANGES[number]

export interface InjectPayload {
  readonly kind: 'inject'
  readonly account: number
  readonly resource: number
  readonly amount: number
  readonly cause: string
}
export interface StatusPayload {
  readonly kind: 'status'
  readonly observation: {
    readonly input_id: string
    readonly subject: number
    readonly observed_at: number
    readonly change: StatusChange
    readonly source: 'host'
    readonly proof: string
  }
}
export interface JusticePayload {
  readonly kind: 'justice'
  readonly input: Record<string, unknown>
}

/** `core::world::movement::RouteAvailability` on the wire. */
export const ROUTE_STATUSES = [
  'open', 'blocked', 'unknown', 'unsupported', 'temporarily_unavailable', 'stale',
] as const
export type RouteStatus = typeof ROUTE_STATUSES[number]

/** `core::world::movement::TravelCost`; amounts are canonical scaled integers. */
export interface TravelCostInput { readonly resource: number; readonly amount: number }
/** `core::world::movement::TravelFee`; amounts are canonical scaled integers. */
export interface TravelFeeInput { readonly payer_resource: number; readonly amount: number; readonly recipient: number }
/** `core::world::movement::RouteObservation`, already resolved by the host observer. */
export interface RouteObservationInput {
  readonly input_id: string
  readonly route_id: string
  readonly from: number
  readonly to: number
  readonly path: readonly number[]
  readonly duration: number
  readonly costs: readonly TravelCostInput[]
  readonly fees: readonly TravelFeeInput[]
  readonly status: RouteStatus
  readonly schema_version: 1
  readonly observed_at: number
  readonly expires_at: number
  readonly source: string
  readonly proof: string
}

/** `core::economy::AccountOwner` on the wire. */
export interface AccountOwnerInput { readonly kind: 'person' | 'organization'; readonly id: number }
/** `core::economy::RouteSummary`; quantities are canonical scaled integers. */
export interface RouteSummaryInput {
  readonly locations: readonly number[]
  readonly duration: number
  readonly capacity: number
  readonly risk: number
  readonly maximum_accepted_risk: number
}
/** `core::world::logistics::RouteEvidence`, already resolved by the host. */
export interface RouteEvidenceInput {
  readonly route: RouteSummaryInput
  readonly claims: readonly Record<string, unknown>[]
  readonly availability: RouteStatus
  readonly expires_at: number
}
export interface CreateRemoteCommandInput {
  readonly kind: 'create_remote'
  readonly customer_by: AccountOwnerInput
  readonly provider_by: AccountOwnerInput
  readonly customer: number
  readonly provider: number
  readonly escrow: number
  readonly resource: number
  readonly payment_resource: number
  readonly quantity_per_period: number
  readonly wage_per_period: number
  readonly period_ticks: number
  readonly evidence: RouteEvidenceInput
}
export interface DispatchPeriodCommandInput {
  readonly kind: 'dispatch_period'
  readonly contract: number
  readonly evidence: RouteEvidenceInput
}
/** `core::world::contracts::ContractInput` limited to the HTTP-admitted subset. */
export interface ContractInputRecord {
  readonly input_id: string
  readonly observed_at: number
  readonly source: string
  readonly proof: string
  readonly command: CreateRemoteCommandInput | DispatchPeriodCommandInput
}

export interface RoutePayload { readonly kind: 'route'; readonly observation: RouteObservationInput }
export interface StartTravelPayload { readonly kind: 'start_travel'; readonly actor: number; readonly route_id: string }
export interface ContractPayload { readonly kind: 'contract'; readonly input: ContractInputRecord }

/** The audited configuration revisions; the runtime applies or rejects them later. */
export const CONFIGURATION_COMMAND_KINDS = ['set_travel_policy', 'set_planner', 'set_prices', 'set_regime'] as const
export type ConfigurationCommandKind = typeof CONFIGURATION_COMMAND_KINDS[number]
export const isConfigurationCommandKind = (value: unknown): value is ConfigurationCommandKind =>
  typeof value === 'string' && (CONFIGURATION_COMMAND_KINDS as readonly string[]).includes(value)
export interface SetTravelPolicyPayload {
  readonly kind: 'set_travel_policy'
  readonly revision: number
  readonly policy: Readonly<Record<string, unknown>>
}
export interface SetPlannerPayload {
  readonly kind: 'set_planner'
  readonly revision: number
  readonly config: Readonly<Record<string, unknown>>
}
export interface SetPricesPayload {
  readonly kind: 'set_prices'
  readonly revision: number
  readonly config: Readonly<Record<string, unknown>>
}
export interface SetRegimePayload {
  readonly kind: 'set_regime'
  readonly revision: number
  readonly config: Readonly<Record<string, unknown>>
}
export type ConfigurationRevisionPayload =
  | SetTravelPolicyPayload | SetPlannerPayload | SetPricesPayload | SetRegimePayload

/** A named person takes up to `amount` (scaled) from an account that is not theirs into one that is. */
export interface RobPayload {
  readonly kind: 'rob'
  readonly robber: number
  readonly from: number
  readonly to: number
  readonly resource: number
  readonly amount: number
}
export const COLLECTOR_STANCES = ['carry_out', 'delay', 'refuse'] as const
export type CollectorStanceName = typeof COLLECTOR_STANCES[number]
export type CollectorStanceInput = 'carry_out' | 'refuse' | { readonly delay: { readonly until: number } }
/** The person holding a private recovery profile's collector role carries out, delays or refuses its steps. */
export interface CollectorStancePayload {
  readonly kind: 'collector_stance'
  readonly profile: string
  readonly collector: number
  readonly stance: CollectorStanceInput
}

/** A lender of the regime table loses its credit records; it then knows only what its keepers remember. */
export interface LoseRecordsPayload {
  readonly kind: 'lose_records'
  readonly lender: string
}

/** A court of the regime table loses its records; a sentence that waited may be gone with them. */
export interface LoseCourtRecordsPayload {
  readonly kind: 'lose_court_records'
  readonly court: number
}

/** Somebody belongs to another organization besides their own from now on, in secret or openly. */
export interface PlantAgentPayload {
  readonly kind: 'plant_agent'
  readonly person: number
  readonly organization: number
  readonly secret: boolean
  readonly loyalty: number
}

/** A place is destroyed: who is there dies, and courts and lenders seated there lose their records. */
export interface DestroyLocationPayload {
  readonly kind: 'destroy_location'
  readonly location: number
}

/** A person leaves the servitude they entered on their own for a debt; the debt grows again. */
export interface LeaveServitudePayload {
  readonly kind: 'leave_servitude'
  readonly person: number
  readonly obligation: number
}

/** A person flees the servitude a court ordered them into; out of reach until brought back. */
export interface FleeServitudePayload {
  readonly kind: 'flee_servitude'
  readonly person: number
  readonly obligation: number
}

export type HostPayload =
  | InjectPayload | StatusPayload | JusticePayload | RoutePayload | StartTravelPayload | ContractPayload
  | RobPayload | CollectorStancePayload | LoseRecordsPayload | LoseCourtRecordsPayload | PlantAgentPayload | DestroyLocationPayload
  | LeaveServitudePayload | FleeServitudePayload
  | ConfigurationRevisionPayload

export function robPayload(fields: { robber: number; from: number; to: number; resource: number; amount: number }): RobPayload {
  return { kind: 'rob', robber: fields.robber, from: fields.from, to: fields.to, resource: fields.resource, amount: fields.amount }
}
export function fleeServitudePayload(fields: { person: number; obligation: number }): FleeServitudePayload {
  return { kind: 'flee_servitude', person: fields.person, obligation: fields.obligation }
}
export function leaveServitudePayload(fields: { person: number; obligation: number }): LeaveServitudePayload {
  return { kind: 'leave_servitude', person: fields.person, obligation: fields.obligation }
}
export function loseRecordsPayload(fields: { lender: string }): LoseRecordsPayload {
  return { kind: 'lose_records', lender: fields.lender }
}
export function loseCourtRecordsPayload(fields: { court: number }): LoseCourtRecordsPayload {
  return { kind: 'lose_court_records', court: fields.court }
}
export function plantAgentPayload(fields: { person: number; organization: number; secret: boolean; loyalty: number }): PlantAgentPayload {
  return { kind: 'plant_agent', person: fields.person, organization: fields.organization, secret: fields.secret, loyalty: fields.loyalty }
}
export function destroyLocationPayload(fields: { location: number }): DestroyLocationPayload {
  return { kind: 'destroy_location', location: fields.location }
}
export function collectorStancePayload(fields: { profile: string; collector: number; stance: CollectorStanceName; until?: number }): CollectorStancePayload {
  const stance: CollectorStanceInput = fields.stance === 'delay' ? { delay: { until: fields.until ?? 0 } } : fields.stance
  return { kind: 'collector_stance', profile: fields.profile, collector: fields.collector, stance }
}

export function injectPayload(fields: { account: number; resource: number; amount: number; cause: string }): InjectPayload {
  return { kind: 'inject', account: fields.account, resource: fields.resource, amount: fields.amount, cause: fields.cause }
}

export function statusPayload(fields: { inputId: string; subject: number; observedAt: number; change: StatusChange }): StatusPayload {
  return { kind: 'status', observation: {
    input_id: fields.inputId, subject: fields.subject, observed_at: fields.observedAt,
    change: fields.change, source: 'host', proof: `confirmed:${fields.inputId}`,
  } }
}

export function justicePayload(input: Record<string, unknown>): JusticePayload {
  return { kind: 'justice', input }
}

export function routePayload(observation: RouteObservationInput): RoutePayload { return { kind: 'route', observation } }
export function startTravelPayload(fields: { actor: number; routeId: string }): StartTravelPayload {
  return { kind: 'start_travel', actor: fields.actor, route_id: fields.routeId }
}
export function contractPayload(input: ContractInputRecord): ContractPayload { return { kind: 'contract', input } }

const isSafeInteger = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value)
const isCount = (value: unknown): value is number => isSafeInteger(value) && value >= 0
const isPositive = (value: unknown): value is number => isSafeInteger(value) && value > 0
const nonemptyText = (value: unknown): value is string => typeof value === 'string' && value.trim().length > 0

const safeIntegers = (value: unknown): boolean => {
  if (typeof value === 'number') return Number.isSafeInteger(value)
  if (Array.isArray(value)) return value.every(safeIntegers)
  if (isRecord(value)) return Object.values(value).every(safeIntegers)
  return true
}

/** Configuration numbers are canonical nonnegative counts and scaled integers. */
const nonnegativeIntegers = (value: unknown): boolean => {
  if (typeof value === 'number') return Number.isSafeInteger(value) && value >= 0
  if (Array.isArray(value)) return value.every(nonnegativeIntegers)
  if (isRecord(value)) return Object.values(value).every(nonnegativeIntegers)
  return true
}

const isRouteStatus = (value: unknown): value is RouteStatus =>
  typeof value === 'string' && (ROUTE_STATUSES as readonly string[]).includes(value)

function ownerError(value: unknown): string | null {
  if (!isRecord(value)) return 'account owner must be an object'
  if (value.kind !== 'person' && value.kind !== 'organization') return 'account owner kind must be person or organization'
  if (!isCount(value.id)) return 'account owner id must be a nonnegative safe integer'
  return null
}

const SCALED_INTEGERS = 'numeric fields must be safe integers (canonical quantities stay scaled integers; no floats)'
const ROUTE_SHAPE = 'Route observation is missing required fields or has an invalid shape'

function routeShapeError(value: unknown): string | null {
  if (!isRecord(value)) return 'Route observation must be a JSON object'
  if (!nonemptyText(value.input_id)) return `${ROUTE_SHAPE}: input_id`
  if (!nonemptyText(value.route_id)) return `${ROUTE_SHAPE}: route_id`
  if (!isCount(value.from) || !isCount(value.to)) return `${ROUTE_SHAPE}: from/to location IDs`
  if (value.from === value.to) return 'Route observation needs distinct from/to locations'
  if (!Array.isArray(value.path) || value.path.length < 2 || !value.path.every(isCount))
    return `${ROUTE_SHAPE}: path needs at least two nonnegative location IDs`
  if (value.path[0] !== value.from || value.path[value.path.length - 1] !== value.to)
    return 'Route observation path must start at from and end at to'
  if (new Set(value.path).size !== value.path.length) return 'Route observation path must not repeat a location'
  if (!isPositive(value.duration)) return `${ROUTE_SHAPE}: duration must be a positive integer`
  if (!Array.isArray(value.costs)) return `${ROUTE_SHAPE}: costs array`
  for (const cost of value.costs) {
    if (!isRecord(cost) || !isCount(cost.resource) || !isPositive(cost.amount))
      return 'Route costs need nonnegative resource IDs and positive scaled integer amounts'
  }
  if (!Array.isArray(value.fees)) return `${ROUTE_SHAPE}: fees array`
  for (const fee of value.fees) {
    if (!isRecord(fee) || !isCount(fee.payer_resource) || !isPositive(fee.amount) || !isCount(fee.recipient))
      return 'Route fees need nonnegative resource/recipient IDs and positive scaled integer amounts'
  }
  if (!isRouteStatus(value.status)) return `Route status must be one of ${ROUTE_STATUSES.join(', ')}`
  if (value.schema_version !== 1) return 'Route observation schema_version must be 1'
  if (!isCount(value.observed_at)) return `${ROUTE_SHAPE}: observed_at`
  if (!isCount(value.expires_at) || value.expires_at < value.observed_at)
    return 'Route observation expires_at must be a safe integer at or after observed_at'
  if (!nonemptyText(value.source)) return `${ROUTE_SHAPE}: source`
  if (!nonemptyText(value.proof)) return `${ROUTE_SHAPE}: proof`
  return null
}

function routeSummaryError(value: unknown): string | null {
  if (!isRecord(value)) return 'route evidence needs a route summary object'
  if (!Array.isArray(value.locations) || value.locations.length < 2 || !value.locations.every(isCount))
    return 'route locations need at least two nonnegative location IDs'
  if (!isPositive(value.duration)) return 'route duration must be a positive integer'
  if (!isCount(value.capacity)) return 'route capacity must be a nonnegative scaled integer'
  if (!isCount(value.risk) || value.risk > 1000) return 'route risk must be an integer in 0–1000'
  if (!isCount(value.maximum_accepted_risk) || value.maximum_accepted_risk > 1000)
    return 'route maximum_accepted_risk must be an integer in 0–1000'
  if (value.risk > value.maximum_accepted_risk) return 'route risk cannot exceed maximum_accepted_risk'
  return null
}

function routeEvidenceError(value: unknown): string | null {
  if (!isRecord(value)) return 'evidence must be a route evidence object'
  const route = routeSummaryError(value.route)
  if (route !== null) return route
  if (!Array.isArray(value.claims)) return 'route evidence claims must be an array'
  if (!isRouteStatus(value.availability)) return `route evidence availability must be one of ${ROUTE_STATUSES.join(', ')}`
  if (!isCount(value.expires_at)) return 'route evidence expires_at must be a nonnegative safe integer'
  return null
}

/** Parse the host-resolved canonical route observation without inventing route data. */
export function parseRouteObservation(text: string): RouteParse {
  let raw: unknown
  try { raw = JSON.parse(text) } catch { return { ok: false, error: 'Route observation is not valid JSON' } }
  if (!isRecord(raw)) return { ok: false, error: 'Route observation must be a JSON object' }
  if (!safeIntegers(raw)) return { ok: false, error: `Route observation ${SCALED_INTEGERS}` }
  const error = routeShapeError(raw)
  if (error !== null) return { ok: false, error }
  return { ok: true, input: raw as unknown as RouteObservationInput }
}

/** Only the two server-admitted remote contract inputs are accepted locally. */
export function parseContractInput(text: string): ContractParse {
  let raw: unknown
  try { raw = JSON.parse(text) } catch { return { ok: false, error: 'Contract input is not valid JSON' } }
  if (!isRecord(raw)) return { ok: false, error: 'Contract input must be a JSON object' }
  if (!safeIntegers(raw)) return { ok: false, error: `Contract input ${SCALED_INTEGERS}` }
  if (!nonemptyText(raw.input_id)) return { ok: false, error: 'Contract input needs a nonempty input_id' }
  if (!isCount(raw.observed_at)) return { ok: false, error: 'Contract input observed_at must be a nonnegative safe integer' }
  if (!nonemptyText(raw.source)) return { ok: false, error: 'Contract input needs a nonempty source' }
  if (!nonemptyText(raw.proof)) return { ok: false, error: 'Contract input needs a nonempty proof' }
  if (!isRecord(raw.command)) return { ok: false, error: 'Contract input needs a command object with a kind' }
  const command = raw.command
  const kind = command.kind
  if (kind !== 'create_remote' && kind !== 'dispatch_period')
    return { ok: false, error: `Unsupported contract command: ${String(kind)}; only create_remote and dispatch_period can be requested here` }
  if (kind === 'create_remote') {
    const customer = ownerError(command.customer_by)
    if (customer !== null) return { ok: false, error: `customer_by: ${customer}` }
    const provider = ownerError(command.provider_by)
    if (provider !== null) return { ok: false, error: `provider_by: ${provider}` }
    for (const field of ['customer', 'provider', 'escrow', 'resource', 'payment_resource'] as const) {
      if (!isCount(command[field])) return { ok: false, error: `create_remote ${field} must be a nonnegative safe integer` }
    }
    for (const field of ['quantity_per_period', 'wage_per_period'] as const) {
      if (!isPositive(command[field])) return { ok: false, error: `create_remote ${field} must be a positive scaled integer` }
    }
    if (!isPositive(command.period_ticks)) return { ok: false, error: 'create_remote period_ticks must be a positive integer' }
    const evidence = routeEvidenceError(command.evidence)
    if (evidence !== null) return { ok: false, error: `create_remote ${evidence}` }
    const quantity = command.quantity_per_period as number
    const capacity = (command.evidence as RouteEvidenceInput).route.capacity
    if (capacity < quantity) return { ok: false, error: 'create_remote route capacity is below quantity_per_period' }
  } else {
    if (!isCount(command.contract)) return { ok: false, error: 'dispatch_period contract must be a nonnegative safe integer' }
    const evidence = routeEvidenceError(command.evidence)
    if (evidence !== null) return { ok: false, error: `dispatch_period ${evidence}` }
  }
  return { ok: true, input: raw as unknown as ContractInputRecord }
}

const CONFIGURATION_MEMBERS: Record<ConfigurationCommandKind, string> = {
  set_travel_policy: 'policy',
  set_planner: 'config',
  set_prices: 'config',
  set_regime: 'config',
}

/**
 * Shape only: a positive next revision and exactly the one configuration member
 * that command carries. Bounds and relations stay the runtime's decision.
 */
export function configurationRevisionError(
  kind: ConfigurationCommandKind,
  payload: unknown,
): string | null {
  if (!isRecord(payload)) return 'Configuration revision payload must be an object'
  if (!boundedInteger(payload.revision, 1, Number.MAX_SAFE_INTEGER)) {
    return 'Configuration revision must be a positive integer'
  }
  const member = CONFIGURATION_MEMBERS[kind]
  if (!isRecord(payload[member])) return `Configuration revision requires a ${member} object`
  const members = Object.keys(payload).filter((key) => key !== 'kind' && key !== 'revision')
  if (members.length !== 1 || members[0] !== member) {
    return `Configuration revision ${kind} accepts only ${member} beside kind and revision`
  }
  if (!nonnegativeIntegers(payload[member])) {
    return `Configuration revision ${SCALED_INTEGERS}; quantities and counts cannot be negative`
  }
  return null
}

/** Shape-only check before sending; the server and runtime stay authoritative. */
export function validateHostPayload(payload: unknown): asserts payload is HostPayload {
  if (!isRecord(payload)) throw new Error('Host command payload must be an object')
  if (payload.kind === 'inject') {
    if (!boundedInteger(payload.account, 0, Number.MAX_SAFE_INTEGER) || !boundedInteger(payload.resource, 0, Number.MAX_SAFE_INTEGER))
      throw new Error('Resupply account and resource must be nonnegative integers')
    if (!boundedInteger(payload.amount, 1, Number.MAX_SAFE_INTEGER)) throw new Error('Resupply amount must be a positive scaled integer')
    if (typeof payload.cause !== 'string' || !payload.cause.trim()) throw new Error('Resupply requires a cause')
  } else if (payload.kind === 'status') {
    const o = payload.observation
    if (!isRecord(o) || typeof o.input_id !== 'string' || !o.input_id ||
      !boundedInteger(o.subject, 0, Number.MAX_SAFE_INTEGER) || !boundedInteger(o.observed_at, 0, Number.MAX_SAFE_INTEGER) ||
      !(STATUS_CHANGES as readonly unknown[]).includes(o.change)) throw new Error('Invalid status observation')
  } else if (payload.kind === 'justice') {
    if (!isRecord(payload.input)) throw new Error('Justice input must be a JSON object')
  } else if (payload.kind === 'route') {
    if (!isRecord(payload.observation)) throw new Error('Route observation must be a JSON object')
    const parsed = parseRouteObservation(JSON.stringify(payload.observation))
    if (!parsed.ok) throw new Error(parsed.error)
  } else if (payload.kind === 'start_travel') {
    if (!boundedInteger(payload.actor, 0, Number.MAX_SAFE_INTEGER) || typeof payload.route_id !== 'string' || !payload.route_id.trim())
      throw new Error('Travel requires a nonnegative actor ID and route ID')
  } else if (payload.kind === 'rob') {
    const ids = [payload.robber, payload.from, payload.to, payload.resource]
    if (!ids.every((id) => boundedInteger(id, 0, Number.MAX_SAFE_INTEGER)))
      throw new Error('Robbery needs nonnegative integer robber, account and resource IDs')
    if (payload.from === payload.to) throw new Error('Robbery needs two different accounts')
    if (!boundedInteger(payload.amount, 1, Number.MAX_SAFE_INTEGER)) throw new Error('Robbery amount must be a positive scaled integer')
  } else if (payload.kind === 'collector_stance') {
    if (typeof payload.profile !== 'string' || !payload.profile.trim() || !boundedInteger(payload.collector, 0, Number.MAX_SAFE_INTEGER))
      throw new Error('Collector stance needs a recovery profile ID and a nonnegative collector ID')
    const stance = payload.stance
    const delay = isRecord(stance) && isRecord(stance.delay) && Object.keys(stance).length === 1 &&
      Object.keys(stance.delay).length === 1 && boundedInteger(stance.delay.until, 1, Number.MAX_SAFE_INTEGER)
    if (stance !== 'carry_out' && stance !== 'refuse' && !delay)
      throw new Error('Collector stance must be carry_out, refuse or a delay until a tick')
  } else if (payload.kind === 'leave_servitude' || payload.kind === 'flee_servitude') {
    if (!boundedInteger(payload.person, 0, Number.MAX_SAFE_INTEGER) || !boundedInteger(payload.obligation, 1, Number.MAX_SAFE_INTEGER))
      throw new Error('Leaving servitude needs a nonnegative person ID and a debt ID')
  } else if (payload.kind === 'lose_records') {
    if (typeof payload.lender !== 'string' || !payload.lender.trim()) throw new Error('Losing records needs a lender ID')
  } else if (payload.kind === 'lose_court_records') {
    if (!boundedInteger(payload.court, 0, Number.MAX_SAFE_INTEGER)) throw new Error('A court losing its records needs a nonnegative organization ID')
  } else if (payload.kind === 'plant_agent') {
    if (!boundedInteger(payload.person, 0, Number.MAX_SAFE_INTEGER) || !boundedInteger(payload.organization, 0, Number.MAX_SAFE_INTEGER))
      throw new Error('Planting an agent needs a nonnegative person ID and organization ID')
    if (!boundedInteger(payload.loyalty, 0, 100)) throw new Error('Loyalty must be a whole number from 0 to 100')
    if (typeof payload.secret !== 'boolean') throw new Error('Planting an agent needs to say whether it is secret')
  } else if (payload.kind === 'destroy_location') {
    if (!boundedInteger(payload.location, 0, Number.MAX_SAFE_INTEGER)) throw new Error('Destroying a place needs a nonnegative location ID')
  } else if (payload.kind === 'contract') {
    if (!isRecord(payload.input)) throw new Error('Contract input must be a JSON object')
    const parsed = parseContractInput(JSON.stringify(payload.input))
    if (!parsed.ok) throw new Error(parsed.error)
  } else if (isConfigurationCommandKind(payload.kind)) {
    const problem = configurationRevisionError(payload.kind, payload)
    if (problem !== null) throw new Error(problem)
  } else {
    throw new Error('Host command kind must be inject, status, justice, route, start_travel, rob, collector_stance, lose_records, lose_court_records, plant_agent, destroy_location, leave_servitude, flee_servitude, a supported contract or a configuration revision')
  }
}

export type JusticeParse = { readonly ok: true; readonly input: Record<string, unknown> } | { readonly ok: false; readonly error: string }
export type RouteParse = { readonly ok: true; readonly input: RouteObservationInput } | { readonly ok: false; readonly error: string }
export type ContractParse = { readonly ok: true; readonly input: ContractInputRecord } | { readonly ok: false; readonly error: string }

/** The justice box holds the runtime's justice input; only its outer shape is checked here. */
export function parseJusticeInput(text: string): JusticeParse {
  let raw: unknown
  try { raw = JSON.parse(text) } catch { return { ok: false, error: 'Justice input is not valid JSON' } }
  if (!isRecord(raw)) return { ok: false, error: 'Justice input must be a JSON object' }
  if (!isRecord(raw.command) || typeof raw.command.kind !== 'string' || !raw.command.kind)
    return { ok: false, error: 'Justice input needs a command object with a kind' }
  return { ok: true, input: raw }
}

/** What the client remembers about a command the server accepted. */
export type CommandKind = HostPayload['kind'] | 'tuning'
export interface HostCommandRecord {
  readonly requestId: string
  readonly kind: CommandKind
  readonly summary: string
}

export function summarizeHostPayload(payload: HostPayload): string {
  if (payload.kind === 'inject') return `resupply account ${payload.account} resource ${payload.resource} +${payload.amount} scaled (${payload.cause})`
  if (payload.kind === 'status') return `${payload.observation.change} person ${payload.observation.subject} at tick ${payload.observation.observed_at}`
  if (payload.kind === 'route') return `route observation ${payload.observation.route_id} ${payload.observation.from}→${payload.observation.to} (${payload.observation.status})`
  if (payload.kind === 'start_travel') return `start travel person ${payload.actor} on route ${payload.route_id}`
  if (payload.kind === 'rob')
    return `robbery by person ${payload.robber}: up to ${payload.amount} scaled of resource ${payload.resource} from account ${payload.from} into account ${payload.to}`
  if (payload.kind === 'collector_stance') {
    const stance = typeof payload.stance === 'string' ? payload.stance.replace('_', ' ') : `delay until tick ${payload.stance.delay.until}`
    return `collector ${payload.collector} of profile ${payload.profile}: ${stance}`
  }
  if (payload.kind === 'flee_servitude') return `person ${payload.person} flees the servitude ordered for debt ${payload.obligation}`
  if (payload.kind === 'leave_servitude') return `person ${payload.person} leaves the servitude for debt ${payload.obligation}`
  if (payload.kind === 'lose_records') return `lender ${payload.lender} loses its credit records`
  if (payload.kind === 'lose_court_records') return `court ${payload.court} loses its records`
  if (payload.kind === 'plant_agent')
    return `person ${payload.person} ${payload.secret ? 'secretly' : 'openly'} joins organization ${payload.organization} besides their own, loyalty ${payload.loyalty}`
  if (payload.kind === 'destroy_location') return `location ${payload.location} is destroyed`
  if (payload.kind === 'contract') {
    const command = payload.input.command
    if (command.kind === 'create_remote')
      return `contract create_remote (${payload.input.input_id}) customer ${command.customer} ← provider ${command.provider}`
    return `contract dispatch_period (${payload.input.input_id}) contract ${command.contract}`
  }
  if (payload.kind === 'set_travel_policy') return `travel policy revision ${payload.revision}`
  if (payload.kind === 'set_planner') return `planner revision ${payload.revision}`
  if (payload.kind === 'set_prices') return `prices revision ${payload.revision}`
  if (payload.kind === 'set_regime') return `regime revision ${payload.revision}`
  const command = isRecord(payload.input.command) ? String(payload.input.command.kind) : 'input'
  return `justice ${command} (${String(payload.input.input_id ?? 'unnamed')})`
}

export type HostCommandState = 'accepted' | 'applied' | 'rejected'
export interface HostCommandView {
  readonly requestId: string
  readonly kind: CommandKind
  readonly summary: string
  readonly state: HostCommandState
  /** Server wording of the latest audit event for this command. */
  readonly detail: string
  readonly reason: string | null
  readonly tick: number | null
}

export const HOST_COMMAND_STATE_LABEL: Record<HostCommandState, string> = {
  accepted: 'Accepted — awaiting runtime audit',
  applied: 'Applied by runtime',
  rejected: 'Rejected by runtime',
}

/** Accepted is never rendered as applied; the tick is shown only when audited. */
export function hostCommandStateLabel(command: HostCommandView): string {
  const label = HOST_COMMAND_STATE_LABEL[command.state]
  return command.tick === null ? label : `${label} at tick ${command.tick}`
}

const text = (value: unknown) => typeof value === 'string' ? value : null

/**
 * Join each remembered command to its audit trail. Acceptance is the
 * `command_accepted` event whose `inputs.command_id` is the request ID; the
 * outcome is the `command_applied` / `command_rejected` event citing it. A
 * command with no such outcome yet (or whose acceptance has left the returned
 * event window) stays `accepted`, which is never shown as applied.
 */
export function resolveHostCommands(
  records: readonly HostCommandRecord[],
  events: readonly Record<string, unknown>[],
): HostCommandView[] {
  return records.map((record) => {
    const acceptance = events.find((event) => event.kind === 'command_accepted' &&
      isRecord(event.inputs) && event.inputs.command_id === record.requestId)
    const base = { requestId: record.requestId, kind: record.kind, summary: record.summary }
    if (!acceptance) return { ...base, state: 'accepted', detail: 'Accepted; audit event not in the returned window', reason: null, tick: null }
    const outcome = events.find((event) => (event.kind === 'command_applied' || event.kind === 'command_rejected') &&
      Array.isArray(event.caused_by) && event.caused_by.includes(acceptance.id))
    if (!outcome) {
      return { ...base, state: 'accepted', detail: text(acceptance.message) ?? 'Queued, not yet applied',
        reason: text(acceptance.reason_code), tick: null }
    }
    return { ...base, state: outcome.kind === 'command_applied' ? 'applied' : 'rejected',
      detail: text(outcome.message) ?? '', reason: text(outcome.reason_code),
      tick: typeof outcome.tick === 'number' ? outcome.tick : null }
  })
}
