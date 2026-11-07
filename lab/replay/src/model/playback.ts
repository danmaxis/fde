/**
 * Playback bounds and step presets for the live shell.
 *
 * The runtime accepts 1–100 ticks per step request and 1–20 ticks per second.
 * This module only projects those bounds into usable controls: a stepper that
 * cannot leave the range, and presets that report themselves unavailable rather
 * than clamping to a count the operator never asked for.
 */

export const MIN_STEP = 1
export const MAX_STEP = 100

/** Relative increments offered beside the stepper, applied to the current count. */
export const STEP_PRESETS = [10, 50, 100] as const

export function clampStep(value: number): number {
  if (!Number.isFinite(value)) return MIN_STEP
  return Math.min(MAX_STEP, Math.max(MIN_STEP, Math.trunc(value)))
}

export function parseStepText(text: string): number | null {
  if (!/^\d+$/.test(text)) return null
  const value = Number(text)
  return Number.isSafeInteger(value) && value >= MIN_STEP && value <= MAX_STEP ? value : null
}

export interface StepPreset {
  /** The count the preset would select, saturated at the runtime maximum. */
  readonly value: number
  /** False when the requested delta did not fit and the value was saturated. */
  readonly exact: boolean
}

/** Apply a relative preset to the current count without exceeding the maximum. */
export function stepPreset(current: number, delta: number): StepPreset {
  if (!Number.isSafeInteger(current) || current < MIN_STEP) {
    return { value: clampStep(delta), exact: false }
  }
  const target = current + delta
  return target <= MAX_STEP
    ? { value: target, exact: true }
    : { value: MAX_STEP, exact: false }
}
