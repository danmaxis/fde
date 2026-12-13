/** Live HTTP trust boundary. No coercion, domain simulation or replay adaptation. */
export type JsonRecord = Readonly<Record<string, unknown>>
export type Metric = 'Unsupported' | { readonly Available: number } |
  { readonly Unavailable: 'Io' | 'Parse' | 'Overflow' | 'InputTooLarge' }

export interface PhaseStats {
  readonly calls: number
  readonly work_items: number
  readonly total_elapsed_ns: number
  readonly mean_ns: number
  readonly p50_ns: number
  readonly p95_ns: number
  readonly max_ns: number
  readonly totals_saturated: boolean
}

export interface ProfileSnapshot {
  readonly schema_version: 1
  readonly enabled: boolean
  readonly capacity: number
  readonly process_metrics: boolean
  readonly retained: number
  readonly dropped: number
  readonly diagnostics: JsonRecord
  readonly timings_inclusive: boolean
  readonly phases: Readonly<Record<string, PhaseStats>>
  readonly samples: readonly {
    readonly phase: string
    readonly tick: number
    readonly elapsed_ns: number
    readonly work_items: number
  }[]
  readonly process: { readonly cpu_ticks: Metric, readonly rss_bytes: Metric } | null
}

export interface LiveSnapshot {
  readonly schema_version: 1
  readonly instance_id: string
  readonly state_version: number
  readonly tick: number
  readonly state_hash: string
  readonly seed: number
  readonly running: boolean
  readonly speed_ticks_per_second: number
  readonly scenario: {
    readonly id: string
    readonly title: string
    readonly map?: unknown
    /** Additive, versioned Stage 2 configuration; absent means an older server. */
    readonly configuration?: LiveConfiguration
    /** What the regime keeps beside the world; absent means an older server. Read defensively where shown. */
    readonly regime_state?: unknown
  }
  readonly world: JsonRecord
  readonly events: readonly JsonRecord[]
  readonly profiler: ProfileSnapshot
  readonly transport_profiler?: ProfileSnapshot
  /** Additive, versioned tuning description; absent means unavailable, not zero. */
  readonly tuning?: TuningMetadata
}

/** One runtime-advertised tunable scalar. `min`/`max` are inclusive. */
export interface TuningParameter {
  readonly name: string
  readonly group: string
  readonly type: 'integer'
  readonly unit: string
  readonly min: number
  readonly max: number
  readonly value: number
  readonly default: number
}

export interface TuningMetadata {
  readonly schema_version: 1
  readonly revision: number
  readonly parameters: readonly TuningParameter[]
}

/** One revisable scalar as the runtime describes it; bounds are inclusive. */
export type ConfigurationValue = number | string | boolean
export type ConfigurationParameterType = 'integer' | 'quantity' | 'boolean' | 'choice'

export interface ConfigurationParameter {
  /** JSON pointer into the section's configuration, as the snapshot shows it. */
  readonly pointer: string
  readonly group: string
  readonly type: ConfigurationParameterType
  readonly unit: string
  readonly min?: number
  readonly max?: number
  readonly choices?: readonly string[]
  readonly value: ConfigurationValue
  readonly default?: ConfigurationValue
}

/** One configuration, the host command that revises it, and its live values. */
export interface ConfigurationSection {
  readonly id: string
  readonly command: string
  readonly body: string
  readonly revision: number
  readonly declared: boolean
  readonly parameters: readonly ConfigurationParameter[]
  readonly rules: readonly string[]
}

export interface ConfigurationMetadata {
  readonly schema_version: 1
  readonly sections: readonly ConfigurationSection[]
}

/** Read-only revision counters and live values; `null` means not declared. */
export interface LiveConfiguration {
  readonly pipeline_version: number
  readonly travel: { readonly revision: number, readonly policy: JsonRecord | null }
  readonly planner: { readonly revision: number, readonly config: JsonRecord | null }
  readonly prices: {
    readonly revision: number
    readonly config: JsonRecord | null
    readonly multipliers: Readonly<Record<string, number>>
  }
  /** Absent from servers that predate the regime table. */
  readonly regime?: { readonly revision: number, readonly config: JsonRecord | null }
  readonly metadata: ConfigurationMetadata
}

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

export function safeCount(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
}

export function boundedInteger(value: unknown, min: number, max: number): value is number {
  return safeCount(value) && value >= min && value <= max
}

function nonempty(value: unknown): value is string {
  return typeof value === 'string' && value.trim().length > 0
}

function isMetric(value: unknown): value is Metric {
  if (value === 'Unsupported') return true
  if (!isRecord(value) || Object.keys(value).length !== 1) return false
  return safeCount(value.Available) || ['Io', 'Parse', 'Overflow', 'InputTooLarge'].includes(String(value.Unavailable))
}

function isProfile(value: unknown): value is ProfileSnapshot {
  if (!isRecord(value) || value.schema_version !== 1 || typeof value.enabled !== 'boolean' ||
    typeof value.process_metrics !== 'boolean' || value.timings_inclusive !== true ||
    !boundedInteger(value.capacity, 1, 10_000) || !safeCount(value.retained) ||
    value.retained > value.capacity || !safeCount(value.dropped) || !isRecord(value.diagnostics) ||
    !isRecord(value.phases) || !Array.isArray(value.samples) || value.samples.length !== value.retained) return false
  for (const key of ['evicted', 'invalid_phase_names', 'phase_limit', 'stale_spans', 'elapsed_clamped', 'process_failures']) {
    if (!safeCount(value.diagnostics[key])) return false
  }
  if (Object.keys(value.phases).length > 64) return false
  for (const [name, stats] of Object.entries(value.phases)) {
    if (!nonempty(name) || !isRecord(stats) || typeof stats.totals_saturated !== 'boolean') return false
    for (const key of ['calls', 'work_items', 'total_elapsed_ns', 'mean_ns', 'p50_ns', 'p95_ns', 'max_ns']) {
      if (!safeCount(stats[key])) return false
    }
  }
  if (!value.samples.every((sample: unknown) => isRecord(sample) && nonempty(sample.phase) &&
    safeCount(sample.tick) && safeCount(sample.elapsed_ns) && safeCount(sample.work_items))) return false
  return value.process === null || (isRecord(value.process) &&
    isMetric(value.process.cpu_ticks) && isMetric(value.process.rss_bytes))
}

/** Reject unsafe numeric JSON anywhere, including opaque World/event fields. */
function safeJson(value: unknown, seen: WeakSet<object>, depth = 0): boolean {
  if (depth > 100) return false
  if (typeof value === 'number') return Number.isSafeInteger(value)
  if (value === null || typeof value === 'string' || typeof value === 'boolean') return true
  if (typeof value !== 'object' || seen.has(value)) return false
  seen.add(value)
  const valid = Array.isArray(value)
    ? value.every((item: unknown) => safeJson(item, seen, depth + 1))
    : Object.entries(value).every(([key, item]) =>
      (!/^\d+$/.test(key) || Number.isSafeInteger(Number(key))) && safeJson(item, seen, depth + 1))
  seen.delete(value)
  return valid
}

function isTuningParameter(value: unknown): value is TuningParameter {
  if (!isRecord(value) || !nonempty(value.name) || !nonempty(value.group) || !nonempty(value.unit) ||
    value.type !== 'integer' || !safeCount(value.min) || !safeCount(value.max) || value.min > value.max) return false
  return boundedInteger(value.value, value.min, value.max) && boundedInteger(value.default, value.min, value.max)
}

/** Shape and advertised range only; the runtime stays authoritative. */
function isTuningMetadata(value: unknown): value is TuningMetadata {
  if (!isRecord(value) || value.schema_version !== 1 || !safeCount(value.revision) ||
    !Array.isArray(value.parameters) || value.parameters.length > 1024) return false
  if (!value.parameters.every(isTuningParameter)) return false
  const names = new Set<string>()
  for (const parameter of value.parameters) {
    if (names.has(parameter.name)) return false
    names.add(parameter.name)
  }
  return true
}

const CONFIGURATION_TYPES: readonly ConfigurationParameterType[] =
  ['integer', 'quantity', 'boolean', 'choice']

const isConfigurationType = (value: unknown): value is ConfigurationParameterType =>
  typeof value === 'string' && (CONFIGURATION_TYPES as readonly string[]).includes(value)

function isChoiceList(value: unknown): value is string[] {
  return Array.isArray(value) && value.length > 0 && value.length <= 1024 &&
    value.every((choice: unknown) => typeof choice === 'string' && choice.length > 0) &&
    new Set(value).size === value.length
}

/** A scalar of the advertised type; quantities are nonnegative scaled integers. */
function isConfigurationScalar(
  value: unknown,
  type: ConfigurationParameterType,
  choices: readonly string[] | undefined,
): value is ConfigurationValue {
  if (type === 'integer') return typeof value === 'number' && Number.isSafeInteger(value)
  if (type === 'quantity') return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
  if (type === 'boolean') return typeof value === 'boolean'
  return typeof value === 'string' && choices !== undefined && choices.includes(value)
}

function inBounds(value: number, min: number | undefined, max: number | undefined): boolean {
  return (min === undefined || value >= min) && (max === undefined || value <= max)
}

/** Shape and advertised range only; the runtime stays authoritative. */
function isConfigurationParameter(value: unknown): value is ConfigurationParameter {
  if (!isRecord(value) || !nonempty(value.pointer) || !value.pointer.startsWith('/') ||
    !nonempty(value.group) || !isConfigurationType(value.type) || typeof value.unit !== 'string') return false
  const min = value.min
  const max = value.max
  // Only an integer may have a negative bound: a signed scalar such as a bound on a trait.
  const bound = (limit: unknown): limit is number | undefined => limit === undefined ||
    (value.type === 'integer' ? typeof limit === 'number' && Number.isSafeInteger(limit) : safeCount(limit))
  if (!bound(min) || !bound(max)) return false
  if (min !== undefined && max !== undefined && min > max) return false
  let choices: readonly string[] | undefined
  if (value.type === 'choice') {
    if (!isChoiceList(value.choices)) return false
    choices = value.choices
  } else if (value.choices !== undefined) {
    return false
  }
  if (!isConfigurationScalar(value.value, value.type, choices)) return false
  if (value.type === 'integer' || value.type === 'quantity') {
    if (!inBounds(value.value as number, min, max)) return false
  }
  if (value.default !== undefined) {
    if (!isConfigurationScalar(value.default, value.type, choices)) return false
    if ((value.type === 'integer' || value.type === 'quantity') &&
      !inBounds(value.default as number, min, max)) return false
  }
  return true
}

function isConfigurationSection(value: unknown): value is ConfigurationSection {
  if (!isRecord(value) || !nonempty(value.id) || !nonempty(value.command) || !nonempty(value.body) ||
    !safeCount(value.revision) || typeof value.declared !== 'boolean' ||
    !Array.isArray(value.parameters) || value.parameters.length > 4096 ||
    !Array.isArray(value.rules) || !value.rules.every((rule: unknown) => typeof rule === 'string')) {
    return false
  }
  if (!value.parameters.every(isConfigurationParameter)) return false
  // An undeclared section is not an empty one: it carries no parameters.
  if (!value.declared && value.parameters.length !== 0) return false
  const pointers = new Set<string>()
  for (const parameter of value.parameters) {
    if (pointers.has(parameter.pointer)) return false
    pointers.add(parameter.pointer)
  }
  return true
}

function isConfigurationMetadata(value: unknown): value is ConfigurationMetadata {
  if (!isRecord(value) || value.schema_version !== 1 || !Array.isArray(value.sections) ||
    value.sections.length > 32 || !value.sections.every(isConfigurationSection)) return false
  const ids = new Set<string>()
  for (const section of value.sections) {
    if (ids.has(section.id)) return false
    ids.add(section.id)
  }
  return true
}

function isRevisionedConfiguration(value: unknown, member: string): boolean {
  return isRecord(value) && safeCount(value.revision) && member in value &&
    (value[member] === null || isRecord(value[member]))
}

function isMultiplierMap(value: unknown): value is Readonly<Record<string, number>> {
  return isRecord(value) &&
    Object.entries(value).every(([market, multiplier]) => nonempty(market) && safeCount(multiplier))
}

/** The typed Stage 2 configuration; the server remains authoritative for it. */
function isLiveConfiguration(value: unknown): value is LiveConfiguration {
  if (!isRecord(value) || !safeCount(value.pipeline_version) || value.pipeline_version < 1) return false
  if (!isRevisionedConfiguration(value.travel, 'policy')) return false
  if (!isRevisionedConfiguration(value.planner, 'config')) return false
  if (!isRevisionedConfiguration(value.prices, 'config')) return false
  if (!isRecord(value.prices) || !isMultiplierMap(value.prices.multipliers)) return false
  if (value.regime !== undefined && !isRevisionedConfiguration(value.regime, 'config')) return false
  return isConfigurationMetadata(value.metadata)
}

export function parseLiveSnapshot(raw: unknown):
  { readonly ok: true, readonly snapshot: LiveSnapshot } |
  { readonly ok: false, readonly error: string } {
  try {
    if (!isRecord(raw) || !safeJson(raw, new WeakSet())) throw new Error('Expected safe integer JSON snapshot')
    if (raw.schema_version !== 1) throw new Error('Unsupported live schema_version (expected 1)')
    if (!nonempty(raw.instance_id) || !nonempty(raw.state_hash) ||
      !safeCount(raw.state_version) || !safeCount(raw.tick) || !boundedInteger(raw.seed, 0, 0xffff_ffff) ||
      typeof raw.running !== 'boolean' || !boundedInteger(raw.speed_ticks_per_second, 1, 20)) {
      throw new Error('Invalid live identity, counters, seed or control state')
    }
    if (!isRecord(raw.scenario) || !nonempty(raw.scenario.id) || !nonempty(raw.scenario.title)) {
      throw new Error('Invalid scenario identity')
    }
    if (!isRecord(raw.world) || raw.world.schema_version !== 12 || raw.world.tick !== raw.tick) {
      throw new Error('Unsupported World schema_version (expected 12) or mismatched World tick')
    }
    if (!Array.isArray(raw.events) || !raw.events.every(isRecord)) throw new Error('Invalid recorded events')
    if (!isProfile(raw.profiler)) throw new Error('Invalid or unsupported profiler snapshot')
    if ('transport_profiler' in raw && !isProfile(raw.transport_profiler)) {
      throw new Error('Invalid or unsupported transport profiler snapshot')
    }
    if ('tuning' in raw && !isTuningMetadata(raw.tuning)) {
      throw new Error('Invalid or unsupported tuning metadata')
    }
    if ('configuration' in raw.scenario && !isLiveConfiguration(raw.scenario.configuration)) {
      throw new Error('Invalid or unsupported scenario configuration')
    }
    // World internals remain server-validated; this inspector does not claim to revalidate domain invariants.
    return { ok: true, snapshot: raw as unknown as LiveSnapshot }
  } catch (error) {
    return { ok: false, error: error instanceof Error ? error.message : 'Invalid snapshot' }
  }
}

export function metricText(metric: Metric | null | undefined, unit: 'OS ticks' | 'bytes'): string {
  if (metric == null) return 'Not sampled'
  if (metric === 'Unsupported') return metric
  if ('Available' in metric) return `${metric.Available} ${unit}`
  return `Unavailable (${metric.Unavailable})`
}

export interface BrowserSample {
  readonly phase: 'fetch' | 'decode' | 'render'
  readonly milliseconds: number
}
interface BrowserToken { readonly started: number, readonly epoch: number }

/** Separate local window; no clock calls or sample allocations on disabled paths. */
export class BrowserProfile {
  enabled = false
  samples: BrowserSample[] = []
  dropped = 0
  private epoch = 0
  constructor(private readonly clock: () => number = () => performance.now()) {}
  setEnabled(enabled: boolean): void {
    if (this.enabled !== enabled) this.epoch++
    this.enabled = enabled
  }
  begin(): BrowserToken | undefined {
    if (!this.enabled) return undefined
    return { started: this.clock(), epoch: this.epoch }
  }
  finish(phase: BrowserSample['phase'], token: BrowserToken | undefined): void {
    if (!this.enabled || token === undefined || token.epoch !== this.epoch) return
    const milliseconds = this.clock() - token.started
    if (!Number.isFinite(milliseconds) || milliseconds < 0) return
    if (this.samples.length === 256) {
      this.samples.shift()
      this.dropped++
    }
    this.samples.push({ phase, milliseconds })
  }
  reset(): void {
    this.epoch++
    this.samples = []
    this.dropped = 0
  }
}
