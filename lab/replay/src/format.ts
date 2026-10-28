/**
 * Presentation helpers shared by components. Pure formatting only: no derived
 * business facts, no fallback data.
 */
import { formatScaledValue, type ScaledValue } from './model/quantity'
import type { NumericValue } from './model/projections'

/** Bar width percentage for a known value; null keeps the bar absent. */
export function ratio(part: number, whole: number): number | null {
  if (!Number.isFinite(part) || !Number.isFinite(whole) || whole <= 0) return null
  const value = (part / whole) * 100
  if (!Number.isFinite(value)) return null
  return Math.max(0, Math.min(100, value))
}

export function quantityText(value: ScaledValue, scale: number): string {
  return formatScaledValue(value, scale)
}

export function quantityWithUnit(value: ScaledValue, scale: number, unit: string): string {
  if (value.kind !== 'known') return formatScaledValue(value, scale)
  return `${formatScaledValue(value, scale)} ${unit}`
}

export function numericText(value: NumericValue): string {
  return value.kind === 'known' ? String(value.value) : '—'
}

export function labelCase(value: string): string {
  if (value.length === 0) return value
  return value
    .split('_')
    .map((part) => (part.length > 0 ? part[0]!.toUpperCase() + part.slice(1) : part))
    .join(' ')
}
