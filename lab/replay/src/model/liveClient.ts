import { boundedInteger, BrowserProfile, isRecord, parseLiveSnapshot, safeCount, type LiveSnapshot } from './live'
import {
  LAB_KINDS, isLabKind, summarizeHostPayload, validateHostPayload,
  type CommandKind, type HostCommandRecord, type HostPayload,
} from './hostCommands'
import { summarizeTuning, validTuningValue } from './tuning'
import {
  eventQueryString,
  parseCauses,
  parseEventPage,
  type CausesChain,
  type EventPage,
  type EventQuery,
  type HistoryResult,
} from './eventTimelineHistory'
import { metricsQueryString, parseMetricPage, type MetricPage, type MetricQuery } from './metrics'
import { localMapPage, type LocalMapPage } from './localMap'
import { parseLocalPositions, type LocalPositionsPage } from './localPositions'
import type { TileWorld } from './tileWorld'

export type Action = 'start' | 'pause' | 'step' | 'reset' | 'speed' | 'profiler' | 'profiler/reset'
type Endpoint = Action | 'command' | 'tuning'
/** Newest host commands kept for audit display; the runtime's events remain the record. */
const COMMAND_MEMORY = 50
export interface StreamLike {
  addEventListener(name: string, callback: (event: MessageEvent) => void): void
  close(): void
}
interface ClientOptions {
  readonly fetch: typeof fetch
  readonly stream?: () => StreamLike
  readonly requestId?: () => string
  readonly changed?: () => void
}

/** Control-only nonce, independent of canonical state and unique across documents. */
function requestId(): string {
  try {
    const crypto = globalThis.crypto
    if (typeof crypto?.randomUUID === 'function') {
      const uuid = crypto.randomUUID()
      if (typeof uuid !== 'string' || !/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(uuid)) {
        throw new Error('Invalid randomUUID result')
      }
      return `fde-${uuid}`
    }
    // getRandomValues is also available in insecure HTTP contexts, unlike randomUUID.
    if (typeof crypto?.getRandomValues !== 'function') throw new Error('Secure randomness is unavailable')
    const bytes = new Uint8Array(16)
    crypto.getRandomValues(bytes)
    return `fde-${Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('')}`
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error)
    throw new Error(`Cannot create secure request ID: ${detail}`)
  }
}

function checkedRequestId(value: unknown): string {
  if (typeof value !== 'string' || !/^[A-Za-z0-9_-]{1,128}$/.test(value)) {
    throw new Error('Invalid request ID: expected 1–128 ASCII letters, digits, hyphens or underscores')
  }
  return value
}

export class LiveClient {
  snapshot: LiveSnapshot | null = null
  error: string | null = null
  notice: string | null = null
  pending = false
  /** Commands the server accepted, oldest first. Acceptance only; the audit events decide the outcome. */
  commands: readonly HostCommandRecord[] = []
  loading = false
  connected = false
  streamConnected = false
  readonly browser = new BrowserProfile()
  private disposed = false
  private generation = 0
  /** Invalidates reads that began before a successfully applied control response. */
  private snapshotEpoch = 0
  private abort = new AbortController()
  private fetching: Promise<void> | null = null
  private backgroundFetch = false
  private dirty = false
  private debounce: ReturnType<typeof setTimeout> | undefined
  private poll: ReturnType<typeof setInterval> | undefined
  private source: StreamLike | undefined
  private readonly retired = new Set<string>()
  private versionConflict: { instance: string; version: number; error: string } | null = null

  constructor(private readonly options: ClientOptions) {}

  get canControl(): boolean {
    return !this.disposed && this.snapshot !== null && this.connected && !this.pending &&
      (!this.loading || this.backgroundFetch) && this.error === null
  }

  private changed(): void { if (!this.disposed) this.options.changed?.() }

  start(): void {
    if (this.disposed || this.poll !== undefined) return
    void this.refresh()
    this.poll = setInterval(() => this.invalidate(), 2_000)
    try {
      this.source = this.options.stream?.()
      this.source?.addEventListener('open', () => {
        this.streamConnected = true
        this.invalidate()
        this.changed()
      })
      this.source?.addEventListener('error', () => {
        this.streamConnected = false
        this.connected = false
        this.invalidate()
        this.changed()
      })
      this.source?.addEventListener('state', (event) => {
        try {
          const raw: unknown = JSON.parse(event.data)
          if (!isRecord(raw) || raw.schema_version !== 1 || typeof raw.instance_id !== 'string' ||
            !raw.instance_id.trim() || !safeCount(raw.state_version)) throw new Error('Invalid SSE state notification')
          // Every notification is an invalidation, including gaps/duplicates/restarts, never a delta.
          this.invalidate()
        } catch (error) {
          this.error = error instanceof Error ? error.message : 'Invalid SSE notification'
          this.invalidate()
          this.changed()
        }
      })
    } catch {
      this.streamConnected = false // polling remains available without EventSource
    }
  }

  private invalidate(): void {
    if (this.disposed) return
    this.dirty = true
    if (this.fetching || this.pending || this.debounce !== undefined) return
    this.debounce = setTimeout(() => {
      this.debounce = undefined
      if (this.disposed || this.pending || this.fetching) return
      this.dirty = false
      void this.refresh(false)
    }, 100)
  }

  private accept(raw: unknown): void {
    const parsed = parseLiveSnapshot(raw)
    if (!parsed.ok) throw new Error(parsed.error)
    const next = parsed.snapshot
    if (this.retired.has(next.instance_id)) return
    if (this.snapshot?.instance_id === next.instance_id && next.state_version < this.snapshot.state_version) return
    if (this.snapshot?.instance_id === next.instance_id) {
      if (next.tick < this.snapshot.tick) throw new Error('Tick moved backwards without a new instance')
      if (next.state_version === this.snapshot.state_version &&
        (next.tick !== this.snapshot.tick || next.state_hash !== this.snapshot.state_hash)) {
        throw new Error('Contradictory canonical state for the same version')
      }
    }
    if (this.snapshot && this.snapshot.instance_id !== next.instance_id) this.retired.add(this.snapshot.instance_id)
    this.snapshot = next
    this.browser.setEnabled(next.profiler.enabled)
    this.connected = true
    const conflict = this.versionConflict
    if (conflict && this.error === conflict.error &&
      (next.instance_id !== conflict.instance || next.state_version > conflict.version)) {
      this.error = null
      this.versionConflict = null
    }
  }

  async refresh(clearError = true, background = !clearError): Promise<void> {
    if (this.disposed || this.pending) return
    if (this.fetching) {
      // An explicit resnapshot/reconnect takes precedence over a routine read
      // already in flight and keeps controls gated until that read settles.
      if (!background && clearError) this.error = null
      if (!background && this.backgroundFetch) {
        this.backgroundFetch = false
        this.changed()
      }
      return this.fetching
    }
    if (clearError) {
      this.error = null
      this.versionConflict = null
    }
    this.loading = true
    this.backgroundFetch = background
    const generation = this.generation
    const snapshotEpoch = this.snapshotEpoch
    this.changed()
    this.fetching = (async () => {
      try {
        const fetching = this.browser.begin()
        const response = await this.options.fetch('/api/v1/simulation/state', {
          headers: { accept: 'application/json' }, signal: this.abort.signal, cache: 'no-store',
        })
        if (this.disposed || generation !== this.generation) return
        this.browser.finish('fetch', fetching)
        if (!response.ok) throw new Error(`Snapshot HTTP ${response.status}`)
        const decoding = this.browser.begin()
        const raw: unknown = await response.json()
        if (this.disposed || generation !== this.generation) return
        // Still validate and consider a canonical response from an older GET:
        // accept() rejects older versions and retired instances but can retain
        // a genuinely newer same-instance snapshot.
        this.accept(raw)
        this.browser.finish('decode', decoding)
      } catch (error) {
        if (this.disposed || generation !== this.generation || snapshotEpoch !== this.snapshotEpoch) return
        this.connected = false
        this.error = error instanceof Error ? error.message : String(error)
      } finally {
        if (generation === this.generation) {
          this.loading = false
          this.backgroundFetch = false
          this.fetching = null
          this.changed()
          if (this.dirty) this.invalidate()
        }
      }
    })()
    return this.fetching
  }

  async act(action: Action, fields: Record<string, unknown> = {}): Promise<void> {
    if (!this.canControl || !this.snapshot) throw new Error('Controls unavailable while pending, disconnected or in error')
    const keys = Object.keys(fields)
    const expected = action === 'step' ? 'ticks' : action === 'reset' ? 'seed' :
      action === 'speed' ? 'ticks_per_second' : action === 'profiler' ? 'enabled' : null
    const resetFields = action === 'reset' && keys.includes('seed') && keys.every((key) => key === 'seed' || key === 'population' || key === 'kind')
    if (!resetFields && (expected === null ? keys.length !== 0 : keys.length !== 1 || keys[0] !== expected)) throw new Error('Invalid control fields')
    if (action === 'step' && (this.snapshot.running || !boundedInteger(fields.ticks, 1, 100))) throw new Error('Step requires paused state and 1–100 integer ticks')
    if (action === 'reset' && !boundedInteger(fields.seed, 0, 0xffff_ffff)) throw new Error('Seed must be an integer in 0–4294967295')
    if (action === 'reset' && keys.includes('population') && !boundedInteger(fields.population, 1, Number.MAX_SAFE_INTEGER)) throw new Error('Population must be a positive safe integer')
    if (action === 'reset' && keys.includes('kind') && !isLabKind(fields.kind))
      throw new Error(`Laboratory kind must be one of ${LAB_KINDS.join(', ')}`)
    if (action === 'speed' && !boundedInteger(fields.ticks_per_second, 1, 20)) throw new Error('Speed must be an integer in 1–20 ticks/s')
    if (action === 'profiler' && typeof fields.enabled !== 'boolean') throw new Error('Profiler enabled must be boolean')
    await this.send(action, fields)
  }

  /**
   * Enqueue one audited host command. Success means the server accepted it, not
   * that the runtime applied it: the outcome arrives later as a recorded event
   * (see `resolveHostCommands`). Refusals are shown and never retried.
   */
  async command(payload: HostPayload): Promise<void> {
    if (!this.canControl || !this.snapshot) throw new Error('Controls unavailable while pending, disconnected or in error')
    validateHostPayload(payload)
    await this.send('command', { payload }, { kind: payload.kind, summary: summarizeHostPayload(payload) })
  }

  /**
   * Enqueue one audited tuning revision. The metadata is the runtime's own
   * description; this only checks shape and advertised range before sending.
   * Success is acceptance, not application: `tuning.revision` and the values
   * change only when the runtime applies the command at the next step.
   */
  async tune(changes: Readonly<Record<string, number>>): Promise<void> {
    if (!this.canControl || !this.snapshot) throw new Error('Controls unavailable while pending, disconnected or in error')
    const tuning = this.snapshot.tuning
    if (!tuning) throw new Error('Tuning metadata is unavailable')
    const entries = Object.entries(changes)
    if (entries.length === 0) throw new Error('Choose at least one tuning value')
    for (const [name, value] of entries) {
      const parameter = tuning.parameters.find((entry) => entry.name === name)
      if (!parameter) throw new Error(`Unknown tuning parameter: ${name}`)
      if (!validTuningValue(parameter, value)) {
        throw new Error(`${name} must be an integer in ${parameter.min}–${parameter.max}`)
      }
    }
    const revision = tuning.revision + 1
    if (!safeCount(revision)) throw new Error('Tuning revision is exhausted')
    await this.send('tuning', { revision, changes }, { kind: 'tuning', summary: summarizeTuning(changes) })
  }

  /**
   * Read one page of the runtime's retained causal history. This is a GET and
   * never a control: it does not gate controls, is never retried, and a failure
   * is returned to the caller instead of replacing the snapshot error.
   */
  async events(query: EventQuery = {}): Promise<HistoryResult<EventPage>> {
    return this.history(`/api/v1/events${eventQueryString(query)}`, parseEventPage)
  }

  /**
   * Read one recorded causal neighbourhood. `depth` bounds how many recorded
   * links are followed in each direction; the server owns the bound.
   */
  async causes(id: number, depth?: number): Promise<HistoryResult<CausesChain>> {
    if (!safeCount(id)) return { ok: false, error: 'Event id must be a nonnegative safe integer' }
    let suffix = ''
    if (depth !== undefined) {
      if (!boundedInteger(depth, 1, 32)) return { ok: false, error: 'Depth must be an integer in 1–32' }
      suffix = `?depth=${depth}`
    }
    return this.history(`/api/v1/events/${id}/causes${suffix}`, parseCauses)
  }

  /**
   * Read the server's retained per-tick metric window. This is a GET and never a
   * control: it does not gate controls, is never retried, and a failure is
   * returned to the caller instead of replacing the snapshot error.
   */
  async metrics(query: MetricQuery = {}): Promise<HistoryResult<MetricPage>> {
    let suffix: string
    try {
      suffix = metricsQueryString(query)
    } catch (error) {
      return { ok: false, error: error instanceof Error ? error.message : String(error) }
    }
    return this.history(`/api/v1/metrics${suffix}`, parseMetricPage, 'Metrics')
  }

  /**
   * Read one region's derived local tile grid. This is a GET and never a
   * control: it does not gate controls, is never retried, and a failure is
   * returned to the caller instead of replacing the snapshot error. The grid is
   * validated against the recorded map document, so another region's response
   * cannot paint.
   */
  async localMap(region: number, map: TileWorld): Promise<HistoryResult<LocalMapPage>> {
    if (!boundedInteger(region, 1, map.cells.length)) {
      return { ok: false, error: `Region must be an integer in 1–${map.cells.length}` }
    }
    return this.history(
      `/api/v1/lab/regions/${region}/local`,
      (raw) => localMapPage(raw, map),
      'Local map',
    )
  }

  /**
   * Read one region's derived local anchors and presentation paths at one tick.
   * This is a GET and never a control: it does not gate controls, is never
   * retried, and a failure is returned to the caller instead of replacing the
   * snapshot error. A tick the server no longer retains parses as an explicit
   * `people: null`, never an empty list.
   */
  async localPositions(
    region: number,
    map: TileWorld,
    tick?: number,
  ): Promise<HistoryResult<LocalPositionsPage>> {
    if (!boundedInteger(region, 1, map.cells.length)) {
      return { ok: false, error: `Region must be an integer in 1–${map.cells.length}` }
    }
    if (tick !== undefined && !safeCount(tick)) {
      return { ok: false, error: 'Tick must be a nonnegative safe integer' }
    }
    const suffix = tick === undefined ? '' : `?tick=${tick}`
    return this.history(
      `/api/v1/lab/regions/${region}/positions${suffix}`,
      (raw) => parseLocalPositions(raw, map, region),
      'Local positions',
    )
  }

  private async history<T>(
    url: string,
    parse: (raw: unknown) => HistoryResult<T>,
    what: string = 'History',
  ): Promise<HistoryResult<T>> {
    if (this.disposed) return { ok: false, error: 'Client disposed' }
    try {
      const response = await this.options.fetch(url, {
        headers: { accept: 'application/json' }, signal: this.abort.signal, cache: 'no-store',
      })
      if (!response.ok) {
        let detail = ''
        try {
          const body: unknown = await response.json()
          if (isRecord(body) && isRecord(body.error) && typeof body.error.code === 'string') {
            detail = `: ${body.error.code}`
          }
        } catch { /* the status is still the honest answer */ }
        return { ok: false, error: `${what} HTTP ${response.status}${detail}` }
      }
      return parse(await response.json())
    } catch (error) {
      return { ok: false, error: error instanceof Error ? error.message : String(error) }
    }
  }

  private async send(
    endpoint: Endpoint,
    fields: Record<string, unknown>,
    record?: { readonly kind: CommandKind, readonly summary: string },
  ): Promise<void> {
    const current = this.snapshot
    if (!current) throw new Error('Controls unavailable while pending, disconnected or in error')
    const generation = this.generation
    this.pending = true
    this.notice = null
    this.changed()
    let conflict = false
    try {
      const id = checkedRequestId(this.options.requestId ? this.options.requestId() : requestId())
      const response = await this.options.fetch(`/api/v1/simulation/${endpoint}`, {
        method: 'POST', headers: { 'Content-Type': 'application/json', 'X-FDE-Lab': '1' },
        signal: this.abort.signal,
        body: JSON.stringify({ schema_version: 1,
          request_id: id,
          expected_instance_id: current.instance_id, expected_state_version: current.state_version, ...fields }),
      })
      let raw: unknown = null
      try { raw = await response.json() } catch (cause) { if (response.ok) throw cause }
      if (this.disposed || generation !== this.generation) return
      if (!response.ok) {
        conflict = response.status === 409
        const detail = isRecord(raw) && isRecord(raw.error) && typeof raw.error.message === 'string'
          ? `${String(raw.error.code)}: ${raw.error.message}` : `Control HTTP ${response.status}`
        if (response.status === 409 && isRecord(raw) && isRecord(raw.error) && raw.error.code === 'STATE_VERSION_CONFLICT') {
          this.versionConflict = { instance: current.instance_id, version: current.state_version, error: detail }
          this.notice = 'The control was not applied because the simulation advanced. Review the refreshed state and submit it again if needed.'
        }
        throw new Error(detail)
      }
      if (endpoint === 'reset' && isRecord(raw) && raw.instance_id === current.instance_id) {
        throw new Error('Reset must establish a new instance')
      }
      this.snapshotEpoch++
      this.accept(raw)
      if (endpoint === 'profiler/reset') this.browser.reset()
      if (endpoint === 'reset') this.commands = []
      if (record) {
        this.commands = [...this.commands, { requestId: id, ...record }].slice(-COMMAND_MEMORY)
      }
    } catch (error) {
      if (this.disposed || generation !== this.generation) return
      this.error = error instanceof Error ? error.message : String(error)
    } finally {
      this.pending = false
      this.changed()
    }
    if (conflict) await this.refresh(false, false)
    if (this.dirty) this.invalidate()
  }

  dispose(): void {
    this.disposed = true
    this.generation++
    this.abort.abort()
    this.source?.close()
    clearInterval(this.poll)
    clearTimeout(this.debounce)
    this.browser.setEnabled(false)
  }
}
