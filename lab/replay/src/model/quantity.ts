/**
 * Quantity handling for exported FDE values.
 *
 * `Quantity` is a nonnegative fixed-point integer in Rust; the export declares
 * `quantity_scale` (canonically 1000, i.e. one unit is 1000 scaled units).
 * Three states are kept separate everywhere: a known value (including a real
 * zero), an unknown/absent value, and an invalid value (fractional, negative or
 * beyond `Number.MAX_SAFE_INTEGER`).
 */

export type ScaledValue =
  | { readonly kind: 'known'; readonly scaled: number }
  | { readonly kind: 'unknown' }
  | { readonly kind: 'invalid' }

export const UNKNOWN = { kind: 'unknown' } as const
export const INVALID = { kind: 'invalid' } as const

/**
 * Canonical scaled units per whole unit. The scripted-replay export carries
 * `quantity_scale` explicitly; a live snapshot does not, and the runtime's
 * canonical quantity scale is 1/1000, so live views use this constant rather
 * than guessing per value.
 */
export const CANONICAL_QUANTITY_SCALE = 1_000

export function knownScaled(scaled: number): ScaledValue {
  return { kind: 'known', scaled }
}

/** Read a serialized `Quantity` (plain scaled integer) without coercion. */
export function readScaledQuantity(value: unknown): ScaledValue {
  if (value === null || value === undefined) return UNKNOWN
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < 0) return INVALID
  return knownScaled(value)
}

export interface BalanceView {
  /** True only when the balance object itself was present and readable. */
  readonly known: boolean
  readonly available: ScaledValue
  readonly reserved: ScaledValue
  readonly inTransit: ScaledValue
  readonly inaccessible: ScaledValue
  /** Sum of all four buckets; unknown when any bucket is not a known value. */
  readonly total: ScaledValue
}

const MISSING_BALANCE: BalanceView = {
  known: false,
  available: UNKNOWN,
  reserved: UNKNOWN,
  inTransit: UNKNOWN,
  inaccessible: UNKNOWN,
  total: UNKNOWN,
}

/**
 * Read one `Balance` struct. The four buckets stay separate: reserved stock is
 * never folded into available stock, and a missing account/resource is unknown
 * rather than a fabricated zero.
 */
export function readBalance(value: unknown): BalanceView {
  if (value === null || value === undefined || typeof value !== 'object' || Array.isArray(value)) {
    return MISSING_BALANCE
  }
  const record = value as Record<string, unknown>
  const available = readScaledQuantity(record.available)
  const reserved = readScaledQuantity(record.reserved)
  const inTransit = readScaledQuantity(record.in_transit)
  const inaccessible = readScaledQuantity(record.inaccessible)
  const buckets = [available, reserved, inTransit, inaccessible]
  let total: ScaledValue = UNKNOWN
  if (buckets.every((bucket) => bucket.kind === 'known')) {
    let sum = 0
    for (const bucket of buckets) {
      if (bucket.kind !== 'known') break
      sum += bucket.scaled
    }
    total = Number.isSafeInteger(sum) ? knownScaled(sum) : INVALID
  }
  return { known: true, available, reserved, inTransit, inaccessible, total }
}

function groupInteger(value: string): string {
  return value.replace(/\B(?=(\d{3})+(?!\d))/g, ',')
}

/**
 * Format a scaled integer as a decimal string with at least three decimals.
 * `scale` comes from the export, so a non-1000 scale is not silently assumed.
 */
export function formatQuantity(scaled: number | null | undefined, scale: number): string {
  if (scaled === null || scaled === undefined || !Number.isFinite(scaled)) return '—'
  if (!Number.isInteger(scaled) || !Number.isSafeInteger(Math.abs(scaled))) return '—'
  if (!Number.isSafeInteger(scale) || scale <= 0) return '—'

  const negative = scaled < 0
  const absolute = Math.abs(scaled)
  const integerPart = Math.floor(absolute / scale)
  const remainder = absolute - integerPart * scale
  const scaleDigits = String(scale).length - 1

  let fraction = String(remainder).padStart(Math.max(scaleDigits, 1), '0')
  if (fraction.length < 3) fraction = fraction.padEnd(3, '0')

  const sign = negative && (integerPart > 0 || remainder > 0) ? '-' : ''
  return `${sign}${groupInteger(String(integerPart))}.${fraction}`
}

/** Format a `ScaledValue` for display, keeping unknown distinct from zero. */
export function formatScaledValue(value: ScaledValue, scale: number): string {
  if (value.kind === 'known') return formatQuantity(value.scaled, scale)
  if (value.kind === 'invalid') return 'invalid'
  return '—'
}

/** Machine-readable state for accessible labels (never colour-only). */
export function scaledValueState(value: ScaledValue): 'known' | 'unknown' | 'invalid' {
  return value.kind
}

/**
 * Parse whole-unit decimal text ("12.5") into an exact scaled integer using
 * digit arithmetic only, never floating point. Anything that is not a plain
 * nonnegative decimal with at most `log10(scale)` fraction digits, a scale that
 * is not a power of ten, or a value that
 * would exceed `Number.MAX_SAFE_INTEGER`, is `null`; nothing is rounded.
 */
export function parseWholeUnits(text: string, scale: number): number | null {
  if (!Number.isSafeInteger(scale) || scale <= 0) return null
  // Decimal digits map onto scaled units only for a power-of-ten scale.
  if (!/^10*$/.test(String(scale))) return null
  const match = /^(\d+)(?:\.(\d+))?$/.exec(text)
  if (!match) return null
  const places = String(scale).length - 1
  const fraction = match[2] ?? ''
  if (fraction.length > places) return null
  const scaled = BigInt(match[1] as string) * BigInt(scale) + BigInt(fraction.padEnd(places, '0') || '0')
  return scaled <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(scaled) : null
}
