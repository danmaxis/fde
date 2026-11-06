/**
 * Read-only event history transport model (doc 08 §6, doc 09 §6–§7).
 *
 * The snapshot's `events` member is a bounded presentation window. History the
 * window dropped is read from `GET /api/v1/events`, and a causal chain that
 * leaves the window from `GET /api/v1/events/{id}/causes`. Everything here
 * validates the wire shape strictly: a malformed page is a known failure, never
 * an empty history, and an unreadable record is never given an invented id.
 */
import { isRecord, safeCount } from './live'

/** The server's maximum page size; also the size of the snapshot's window. */
export const EVENT_HISTORY_LIMIT = 256
/** Server-side page default, used when the caller gives no limit. */
export const EVENT_PAGE_DEFAULT = 100
/** Pages one tick may be read in before the UI says the tick is partial. */
export const HISTORY_PAGE_CAP = 8
/** Server-side causal depth bound (it also defaults to 12). */
export const HISTORY_MAX_DEPTH = 32

export interface EventQuery {
  readonly fromTick?: number | null
  readonly toTick?: number | null
  readonly actor?: number | null
  readonly rule?: string | null
  readonly after?: number | null
  readonly before?: number | null
  readonly limit?: number | null
}

export interface EventPage {
  readonly instanceId: string
  readonly stateVersion: number
  readonly tick: number
  readonly events: readonly unknown[]
  readonly nextAfter: number | null
  readonly totalMatching: number
}

export interface CausesChain {
  readonly focusId: number
  readonly events: readonly unknown[]
  readonly causes: readonly number[]
  readonly consequences: readonly number[]
  readonly depth: number
  readonly truncated: boolean
}

/** A read either produced a validated value or a visible reason. */
export type HistoryResult<T> =
  | { readonly ok: true, readonly value: T }
  | { readonly ok: false, readonly error: string }

export type EventFetcher = (query: EventQuery) => Promise<HistoryResult<EventPage>>
export type CausesFetcher = (id: number, depth?: number) => Promise<HistoryResult<CausesChain>>

function bound(name: string, value: number | null | undefined, min: number, max: number): string {
  if (value === null || value === undefined) return ''
  if (!safeCount(value) || value < min || value > max) {
    throw new Error(`${name} must be an integer in ${min}–${max}`)
  }
  return String(value)
}

/**
 * The exact `GET /api/v1/events` query string. Absent filters are omitted, so
 * the server never sees an invented zero; invalid local values throw before a
 * request is made.
 */
export function eventQueryString(query: EventQuery): string {
  const parts: string[] = []
  const tick = (name: string, value: number | null | undefined): void => {
    const text = bound(name, value, 0, Number.MAX_SAFE_INTEGER)
    if (text !== '') parts.push(`${name}=${text}`)
  }
  tick('from_tick', query.fromTick)
  tick('to_tick', query.toTick)
  tick('actor', query.actor)
  if (query.rule !== null && query.rule !== undefined) {
    if (typeof query.rule !== 'string' || query.rule.trim().length === 0) {
      throw new Error('rule must be a non-empty rule id')
    }
    parts.push(`rule=${encodeURIComponent(query.rule)}`)
  }
  tick('after', query.after)
  tick('before', query.before)
  const limit = query.limit === null || query.limit === undefined
    ? EVENT_PAGE_DEFAULT
    : query.limit
  const text = bound('limit', limit, 1, EVENT_HISTORY_LIMIT)
  parts.push(`limit=${text}`)
  return `?${parts.join('&')}`
}

function fail<T>(error: string): HistoryResult<T> {
  return { ok: false, error }
}

function readIds(value: unknown): number[] | null {
  if (!Array.isArray(value)) return null
  const ids: number[] = []
  for (const entry of value) {
    if (!safeCount(entry)) return null
    ids.push(entry)
  }
  return ids
}

function envelope(raw: unknown): { instanceId: string, stateVersion: number, tick: number } | null {
  if (!isRecord(raw) || raw.schema_version !== 1) return null
  if (typeof raw.instance_id !== 'string' || raw.instance_id.trim().length === 0) return null
  if (!safeCount(raw.state_version) || !safeCount(raw.tick)) return null
  return { instanceId: raw.instance_id, stateVersion: raw.state_version, tick: raw.tick }
}

export function parseEventPage(raw: unknown): HistoryResult<EventPage> {
  const head = envelope(raw)
  if (head === null) return fail('The history response is not a readable schema-1 event page')
  if (!isRecord(raw) || !Array.isArray(raw.events)) return fail('The history response carries no event list')
  if (raw.next_after !== null && !safeCount(raw.next_after)) {
    return fail('The history response has an unreadable next_after cursor')
  }
  if (!safeCount(raw.total_matching)) return fail('The history response has an unreadable total')
  return {
    ok: true,
    value: {
      ...head,
      events: raw.events,
      nextAfter: raw.next_after ?? null,
      totalMatching: raw.total_matching,
    },
  }
}

export function parseCauses(raw: unknown): HistoryResult<CausesChain> {
  const head = envelope(raw)
  if (head === null) return fail('The causal response is not a readable schema-1 answer')
  if (!isRecord(raw)) return fail('The causal response carries no event')
  const focus = isRecord(raw.focus) && safeCount(raw.focus.id) ? raw.focus.id : null
  if (focus === null) return fail('The causal response records no readable focus event')
  const causes = readIds(raw.causes)
  const consequences = readIds(raw.consequences)
  if (causes === null || consequences === null) return fail('The causal response has unreadable cause ids')
  if (!Array.isArray(raw.events)) return fail('The causal response carries no event list')
  if (!safeCount(raw.depth)) return fail('The causal response has an unreadable depth')
  if (typeof raw.truncated !== 'boolean') return fail('The causal response has no truncation flag')
  return {
    ok: true,
    value: {
      focusId: focus,
      events: raw.events,
      causes,
      consequences,
      depth: raw.depth,
      truncated: raw.truncated,
    },
  }
}

/** The recorded id of one raw event, or null when it records none. */
export function eventId(value: unknown): number | null {
  return isRecord(value) && safeCount(value.id) ? value.id : null
}

/**
 * Merge recorded events from several pages, deduplicated by recorded id and in
 * ascending event-id order. An entry that records no id cannot be ordered, so
 * it is left out here; the timeline still reports it as unreadable.
 */
export function mergeEvents(...lists: readonly (readonly unknown[])[]): unknown[] {
  const byId = new Map<number, unknown>()
  for (const list of lists) {
    for (const event of list) {
      const id = eventId(event)
      if (id !== null) byId.set(id, event)
    }
  }
  return [...byId.entries()].sort((left, right) => left[0] - right[0]).map(([, event]) => event)
}

export function oldestEventId(events: readonly unknown[]): number | null {
  let oldest: number | null = null
  for (const event of events) {
    const id = eventId(event)
    if (id !== null && (oldest === null || id < oldest)) oldest = id
  }
  return oldest
}

export function newestEventId(events: readonly unknown[]): number | null {
  let newest: number | null = null
  for (const event of events) {
    const id = eventId(event)
    if (id !== null && (newest === null || id > newest)) newest = id
  }
  return newest
}

/** One tick's older records, and whether the read succeeded. */
export interface TickEvents {
  readonly tick: number | null
  readonly status: 'idle' | 'loading' | 'ready' | 'failed'
  readonly events: readonly unknown[]
  /** True when the page cap was reached: the tick is only partly loaded. */
  readonly truncated: boolean
  readonly totalMatching: number | null
  readonly error: string | null
}

export function initialTickEvents(): TickEvents {
  return { tick: null, status: 'idle', events: [], truncated: false, totalMatching: null, error: null }
}

export function loadingTickEvents(tick: number): TickEvents {
  return { ...initialTickEvents(), tick, status: 'loading' }
}

/**
 * Read every retained record of one tick, following `next_after` up to
 * `maxPages`. A failed read is a failure, never an empty tick.
 */
export async function fetchTickEvents(
  fetcher: EventFetcher,
  tick: number,
  maxPages: number = HISTORY_PAGE_CAP,
): Promise<TickEvents> {
  let after: number | null = null
  let events: unknown[] = []
  let totalMatching: number | null = null
  for (let pages = 1; ; pages += 1) {
    const result = await fetcher({
      fromTick: tick, toTick: tick, limit: EVENT_HISTORY_LIMIT, ...(after === null ? {} : { after }),
    })
    if (!result.ok) {
      return { tick, status: 'failed', events: [], truncated: false, totalMatching: null, error: result.error }
    }
    events = mergeEvents(events, result.value.events)
    totalMatching = result.value.totalMatching
    if (result.value.nextAfter === null) {
      return { tick, status: 'ready', events, truncated: false, totalMatching, error: null }
    }
    if (pages >= maxPages) {
      return { tick, status: 'ready', events, truncated: true, totalMatching, error: null }
    }
    after = result.value.nextAfter
  }
}

/**
 * Older pages loaded on demand for the Events tab. `total` is the number of
 * retained events older than the window at the first read; it is not re-derived
 * as pages accumulate, so the label never grows or shrinks by itself.
 */
export interface OlderHistoryState {
  readonly status: 'idle' | 'loading' | 'failed'
  readonly events: readonly unknown[]
  readonly total: number | null
  readonly exhausted: boolean
  readonly error: string | null
}

export function initialOlderHistory(): OlderHistoryState {
  return { status: 'idle', events: [], total: null, exhausted: false, error: null }
}

/**
 * Read the page of retained events immediately older than what is loaded. With
 * no older page yet, `boundary` is the oldest id the snapshot window carries;
 * afterwards the oldest loaded id bounds the next page, so consecutive reads
 * leave no gap. `exhausted` means the server returned nothing older.
 */
export async function loadOlderEvents(
  fetcher: EventFetcher,
  state: OlderHistoryState,
  boundary: number | null,
  limit: number = EVENT_PAGE_DEFAULT,
): Promise<OlderHistoryState> {
  const before = oldestEventId(state.events) ?? boundary
  if (before === null) {
    return { ...initialOlderHistory(), status: 'failed', events: state.events, total: state.total,
      exhausted: state.exhausted, error: 'The window records no event id to page before' }
  }
  const result = await fetcher({ before, limit })
  if (!result.ok) {
    return { ...state, status: 'failed', error: result.error }
  }
  return {
    status: 'idle',
    events: mergeEvents(state.events, result.value.events),
    total: state.total ?? result.value.totalMatching,
    exhausted: result.value.events.length < limit,
    error: null,
  }
}

/** One person's recorded events, as listed by the inspector (doc 09 §6). */
export interface PersonHistoryState {
  readonly personId: number | null
  readonly status: 'idle' | 'loading' | 'failed'
  readonly events: readonly unknown[]
  /** All of that person's retained events, known from the first read. */
  readonly total: number | null
  readonly exhausted: boolean
  readonly error: string | null
}

export function initialPersonHistory(personId: number | null = null): PersonHistoryState {
  return { personId, status: 'idle', events: [], total: null, exhausted: false, error: null }
}

/**
 * Read the newest page of one person's recorded events, then page backwards.
 * `start` is the exclusive upper id bound for the first read (newest retained
 * id + 1); an unknown start leaves the list unknown instead of guessing.
 */
export async function loadPersonHistory(
  fetcher: EventFetcher,
  personId: number,
  start: number | null,
  state: PersonHistoryState = initialPersonHistory(personId),
  limit: number = 20,
): Promise<PersonHistoryState> {
  const current = state.personId === personId ? state : initialPersonHistory(personId)
  const before = oldestEventId(current.events) ?? start
  if (before === null) {
    return { ...initialPersonHistory(personId), status: 'failed',
      error: 'The snapshot records no event id to page before' }
  }
  const result = await fetcher({ actor: personId, before, limit })
  if (!result.ok) {
    return { ...current, status: 'failed', error: result.error }
  }
  return {
    personId,
    status: 'idle',
    events: mergeEvents(current.events, result.value.events),
    total: current.total ?? result.value.totalMatching,
    exhausted: result.value.events.length < limit,
    error: null,
  }
}

/** The recorded chain a window walk could not reach (doc 09 §7). */
export interface CausalExtraState {
  readonly status: 'idle' | 'loading' | 'failed'
  readonly events: readonly unknown[]
  readonly truncated: boolean
  readonly error: string | null
}

export function initialCausalExtra(): CausalExtraState {
  return { status: 'idle', events: [], truncated: false, error: null }
}

export async function loadCausesFor(
  fetcher: CausesFetcher,
  id: number,
): Promise<CausalExtraState> {
  const result = await fetcher(id)
  if (!result.ok) {
    return { status: 'failed', events: [], truncated: false, error: result.error }
  }
  return { status: 'idle', events: result.value.events, truncated: result.value.truncated, error: null }
}
