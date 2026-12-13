/**
 * Draft editing for the runtime-described Stage 2 configuration.
 *
 * The runtime's metadata owns every pointer, type, bound and choice; this
 * module reads and writes the configuration by pointer, validates a draft
 * against the advertised scalar, lists the changes and assembles the next
 * audited revision. It never decides that a configuration is valid: the
 * runtime applies or rejects the queued revision at its next step.
 */
import type { ConfigurationRevisionPayload } from './hostCommands'
import {
  isRecord,
  type ConfigurationParameter,
  type ConfigurationSection,
  type ConfigurationValue,
  type LiveConfiguration,
} from './live'
import { CANONICAL_QUANTITY_SCALE, formatQuantity, parseWholeUnits } from './quantity'

export type ConfigurationScalar = ConfigurationValue

export type ParameterParse =
  | { readonly ok: true, readonly value: ConfigurationScalar }
  | { readonly ok: false, readonly error: string }

export interface DraftParameter {
  readonly parameter: ConfigurationParameter
  readonly text: string
  /** Parsed draft, or null when the text is invalid. */
  readonly value: ConfigurationScalar | null
  readonly error: string | null
  readonly changed: boolean
  readonly before: ConfigurationScalar
  readonly after: ConfigurationScalar | null
}

export interface ConfigurationDraft {
  readonly valid: boolean
  readonly parameters: readonly DraftParameter[]
  readonly changed: readonly DraftParameter[]
}

export type RevisionPayload =
  | { readonly ok: true, readonly payload: ConfigurationRevisionPayload }
  | { readonly ok: false, readonly error: string }

export interface PriceMultiplier {
  readonly market: string
  readonly multiplier: number
}

const ARRAY_INDEX = /^(0|[1-9]\d*)$/

function decodeToken(token: string): string {
  return token.replace(/~1/g, '/').replace(/~0/g, '~')
}

function tokens(pointer: string): string[] {
  if (!pointer.startsWith('/')) throw new Error(`Invalid JSON pointer: ${pointer}`)
  return pointer.slice(1).split('/').map(decodeToken)
}

function arrayIndex(token: string, pointer: string): number {
  if (!ARRAY_INDEX.test(token)) throw new Error(`Invalid array index in JSON pointer: ${pointer}`)
  return Number(token)
}

/** Read a value by JSON pointer; a missing member is undefined, never invented. */
export function readJsonPointer(root: unknown, pointer: string): unknown {
  if (pointer === '') return root
  let tokensValue: string[]
  try { tokensValue = tokens(pointer) } catch { return undefined }
  let current: unknown = root
  for (const token of tokensValue) {
    if (Array.isArray(current)) {
      if (!ARRAY_INDEX.test(token)) return undefined
      current = current[Number(token)]
    } else if (isRecord(current)) {
      if (!Object.prototype.hasOwnProperty.call(current, token)) return undefined
      current = current[token]
    } else {
      return undefined
    }
    if (current === undefined) return undefined
  }
  return current
}

function cloneJson(value: unknown): unknown {
  if (Array.isArray(value)) return value.map((entry) => cloneJson(entry))
  if (isRecord(value)) {
    return Object.fromEntries(
      Object.entries(value).map(([key, entry]) => [key, cloneJson(entry)]),
    )
  }
  return value
}

/**
 * Set one value by JSON pointer on a deep copy. The live configuration is never
 * mutated, and a pointer whose containers do not exist is refused rather than
 * created: the browser edits only the scalars the runtime advertised.
 */
export function setJsonPointer(
  root: unknown,
  pointer: string,
  value: ConfigurationScalar,
): unknown {
  const tokensValue = tokens(pointer)
  if (tokensValue.length === 0) throw new Error('Cannot replace the configuration root by pointer')
  const copy = cloneJson(root)
  let current: unknown = copy
  for (const token of tokensValue.slice(0, -1)) {
    if (Array.isArray(current)) {
      const index = arrayIndex(token, pointer)
      const next: unknown = current[index]
      if (next === undefined || next === null || typeof next !== 'object') {
        throw new Error(`Unknown configuration pointer: ${pointer}`)
      }
      current = next
    } else if (isRecord(current)) {
      if (!Object.prototype.hasOwnProperty.call(current, token)) {
        throw new Error(`Unknown configuration pointer: ${pointer}`)
      }
      current = current[token]
    } else {
      throw new Error(`Unknown configuration pointer: ${pointer}`)
    }
  }
  const last = tokensValue[tokensValue.length - 1] as string
  if (Array.isArray(current)) {
    const index = arrayIndex(last, pointer)
    if (index >= current.length) throw new Error(`Unknown configuration pointer: ${pointer}`)
    current[index] = value
  } else if (isRecord(current)) {
    if (!Object.prototype.hasOwnProperty.call(current, last)) {
      throw new Error(`Unknown configuration pointer: ${pointer}`)
    }
    current[last] = value
  } else {
    throw new Error(`Unknown configuration pointer: ${pointer}`)
  }
  return copy
}

function bounds(parameter: ConfigurationParameter): string {
  const showLow = parameter.min !== undefined &&
    (parameter.type !== 'quantity' || parameter.min > 0)
  const low = showLow
    ? (parameter.type === 'quantity'
      ? formatQuantity(parameter.min as number, CANONICAL_QUANTITY_SCALE)
      : String(parameter.min))
    : null
  const high = parameter.max !== undefined
    ? (parameter.type === 'quantity'
      ? formatQuantity(parameter.max, CANONICAL_QUANTITY_SCALE)
      : String(parameter.max))
    : null
  if (low !== null && high !== null) return `${low}–${high}`
  if (low !== null) return `≥ ${low}`
  if (high !== null) return `≤ ${high}`
  return ''
}

/** Inclusive bounds as the metadata states them, in the parameter's units. */
export function parameterBoundsText(parameter: ConfigurationParameter): string {
  if (parameter.type === 'boolean' || parameter.type === 'choice') return ''
  return bounds(parameter)
}

/** Display a parsed value in the parameter's own units. */
export function formatParameterValue(
  parameter: ConfigurationParameter,
  value: ConfigurationScalar,
): string {
  if (parameter.type === 'quantity' && typeof value === 'number') {
    // The same text opens the draft input, so it must parse back: no digit grouping.
    return formatQuantity(value, CANONICAL_QUANTITY_SCALE).replace(/,/g, '')
  }
  if (parameter.type === 'boolean') return value === true ? 'true' : 'false'
  return String(value)
}

/**
 * Rebase trigger for a draft: the runtime's revision and live scalar values of
 * every section. Unrelated snapshot polls leave the string unchanged, so the
 * operator's edits survive; a revision or applied value resets the draft.
 */
export function configurationSignature(sections: readonly ConfigurationSection[]): string {
  return sections.map((section) =>
    `${section.id}|${section.revision}|${section.declared}|` +
    section.parameters.map((parameter) =>
      `${parameter.pointer}=${formatParameterValue(parameter, parameter.value)}`).join(','),
  ).join('||')
}

/** The opening draft text: every advertised live value, nothing invented. */
export function initialDraftTexts(section: ConfigurationSection): Record<string, string> {
  return Object.fromEntries(section.parameters.map((parameter) => [
    parameter.pointer,
    formatParameterValue(parameter, parameter.value),
  ]))
}

/** Whether the runtime advertises a negative minimum for this integer. */
function signed(parameter: ConfigurationParameter): boolean {
  return parameter.type === 'integer' && parameter.min !== undefined && parameter.min < 0
}

function boundError(parameter: ConfigurationParameter, value: number): string | null {
  if (parameter.min !== undefined && value < parameter.min) {
    if (parameter.type === 'quantity') {
      return `must be at least ${formatQuantity(parameter.min, CANONICAL_QUANTITY_SCALE)}`
    }
    return `must be an integer in ${parameter.min}–${parameter.max ?? parameter.min}`
  }
  if (parameter.max !== undefined && value > parameter.max) {
    if (parameter.type === 'quantity') {
      return `must be at most ${formatQuantity(parameter.max, CANONICAL_QUANTITY_SCALE)}`
    }
    return `must be an integer in ${parameter.min ?? parameter.max}–${parameter.max}`
  }
  return null
}

/** Check an already-parsed scalar against its advertised type and bounds. */
export function validateParameterValue(
  parameter: ConfigurationParameter,
  value: unknown,
): string | null {
  if (parameter.type === 'boolean') {
    return typeof value === 'boolean' ? null : 'must be true or false'
  }
  if (parameter.type === 'choice') {
    const choices = parameter.choices ?? []
    return typeof value === 'string' && choices.includes(value)
      ? null
      : `must be one of ${choices.join(', ')}`
  }
  if (typeof value !== 'number' || !Number.isSafeInteger(value)) {
    return parameter.type === 'quantity'
      ? 'must be a nonnegative scaled integer'
      : 'must be an integer'
  }
  if (parameter.type === 'quantity' && value < 0) return 'must be a nonnegative scaled integer'
  // A revisable integer is an unsigned count (ticks, orders, percent) unless
  // the runtime advertises a negative minimum for it, as for a trait bound.
  if (parameter.type === 'integer' && value < 0 && !signed(parameter)) return 'must be a nonnegative integer'
  return boundError(parameter, value)
}

/** Parse one input's text; quantities are whole units with at most three decimals. */
export function parseParameterText(
  parameter: ConfigurationParameter,
  text: string,
): ParameterParse {
  const fail = (message: string): ParameterParse => ({ ok: false, error: `${parameter.pointer}: ${message}` })
  if (parameter.type === 'boolean') {
    if (text === 'true') return { ok: true, value: true }
    if (text === 'false') return { ok: true, value: false }
    return fail('must be true or false')
  }
  if (parameter.type === 'choice') {
    const choices = parameter.choices ?? []
    return choices.includes(text) ? { ok: true, value: text } : fail(`must be one of ${choices.join(', ')}`)
  }
  if (parameter.type === 'quantity') {
    const scaled = parseWholeUnits(text, CANONICAL_QUANTITY_SCALE)
    if (scaled === null) return fail('must be a decimal with at most three places')
    const complaint = validateParameterValue(parameter, scaled)
    return complaint === null ? { ok: true, value: scaled } : fail(complaint)
  }
  if (signed(parameter) ? !/^-?\d+$/.test(text) : !/^\d+$/.test(text))
    return fail(signed(parameter) ? 'must be an integer' : 'must be a nonnegative integer')
  const value = Number(text)
  const complaint = validateParameterValue(parameter, value)
  return complaint === null ? { ok: true, value } : fail(complaint)
}

/**
 * Read every advertised parameter from its draft text, marking invalid input
 * and the parameters whose parsed value differs from the live one.
 */
export function readConfigurationDraft(
  section: ConfigurationSection,
  texts: Readonly<Record<string, string>>,
): ConfigurationDraft {
  const parameters = section.parameters.map((parameter): DraftParameter => {
    const text = texts[parameter.pointer] ?? formatParameterValue(parameter, parameter.value)
    const parsed = parseParameterText(parameter, text)
    const after = parsed.ok ? parsed.value : null
    return {
      parameter,
      text,
      value: after,
      error: parsed.ok ? null : parsed.error,
      changed: parsed.ok && parsed.value !== parameter.value,
      before: parameter.value,
      after,
    }
  })
  return {
    valid: parameters.every((parameter) => parameter.error === null),
    parameters,
    changed: parameters.filter((parameter) => parameter.changed),
  }
}

/** The live configuration of one metadata section, using its id and body member. */
export function sectionConfiguration(
  configuration: LiveConfiguration,
  section: ConfigurationSection,
): unknown {
  const group = (configuration as unknown as Record<string, unknown>)[section.id]
  return isRecord(group) ? group[section.body] : undefined
}

/** Every declared market, at 100 % when the snapshot carries no entry for it. */
export function readPriceMultipliers(
  configuration: LiveConfiguration,
  section: ConfigurationSection,
): readonly PriceMultiplier[] {
  const group = (configuration as unknown as Record<string, unknown>)[section.id]
  const multipliers = isRecord(group) && isRecord(group.multipliers) ? group.multipliers : undefined
  if (multipliers === undefined) return []
  const config = sectionConfiguration(configuration, section)
  if (!isRecord(config) || !Array.isArray(config.markets)) return []
  const rows: PriceMultiplier[] = []
  for (const market of config.markets) {
    if (!isRecord(market) || typeof market.id !== 'string' || !market.id) continue
    const multiplier = multipliers[market.id]
    rows.push({
      market: market.id,
      multiplier: typeof multiplier === 'number' && Number.isSafeInteger(multiplier) ? multiplier : 100,
    })
  }
  return rows
}

function typedPayload(
  section: ConfigurationSection,
  revision: number,
  config: Record<string, unknown>,
): ConfigurationRevisionPayload | null {
  if (section.command === 'set_travel_policy' && section.body === 'policy') {
    return { kind: 'set_travel_policy', revision, policy: config }
  }
  if ((section.command === 'set_planner' || section.command === 'set_prices' || section.command === 'set_regime') &&
    section.body === 'config') {
    return { kind: section.command, revision, config }
  }
  return null
}

/**
 * Build the next revision from the metadata section, the live configuration and
 * the draft. Every identity the runtime did not advertise is copied unchanged.
 */
export function revisionPayload(
  section: ConfigurationSection,
  current: unknown,
  draft: ConfigurationDraft,
): RevisionPayload {
  if (!draft.valid) return { ok: false, error: 'The draft has invalid values' }
  if (!isRecord(current)) return { ok: false, error: `Configuration ${section.id} is unavailable` }
  const revision = section.revision + 1
  if (!Number.isSafeInteger(revision)) return { ok: false, error: `Revision for ${section.id} is exhausted` }
  let config: unknown = current
  try {
    for (const parameter of draft.parameters) {
      if (parameter.value === null) continue
      config = setJsonPointer(config, parameter.parameter.pointer, parameter.value)
    }
  } catch (error) {
    return { ok: false, error: error instanceof Error ? error.message : String(error) }
  }
  if (!isRecord(config)) return { ok: false, error: `Configuration ${section.id} is unavailable` }
  const payload = typedPayload(section, revision, config)
  if (payload === null) {
    return { ok: false, error: `Unsupported configuration revision: ${section.command}/${section.body}` }
  }
  return { ok: true, payload }
}
