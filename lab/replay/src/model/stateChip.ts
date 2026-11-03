/**
 * State vocabulary shared by every live widget.
 *
 * AGENTS.md requires unknown, unsupported, temporarily unavailable, stale and
 * known zero to stay distinct. This module is the single mapping from recorded
 * values to that vocabulary, so no panel can quietly render a missing value as
 * a zero. Colour is never the only signal: each state carries a glyph and words.
 */
import type { ScaledValue } from './quantity'

export const CHIP_STATES = ['known', 'zero', 'unknown', 'unsupported', 'unavailable', 'stale'] as const
export type ChipState = (typeof CHIP_STATES)[number]

/** Non-colour signals, one per state; the glyph differs for every state. */
export const CHIP_GLYPHS: Readonly<Record<ChipState, string>> = {
  known: '●',
  zero: '○',
  unknown: '?',
  unsupported: '⊘',
  unavailable: '◌',
  stale: '⏱',
}

export const CHIP_LABELS: Readonly<Record<ChipState, string>> = {
  known: 'Known value',
  zero: 'Known zero',
  unknown: 'Unknown — not recorded',
  unsupported: 'Unsupported by this version',
  unavailable: 'Temporarily unavailable',
  stale: 'Stale observation',
}

export interface ChipHint {
  /** The value is recorded but was observed at an earlier tick. */
  readonly stale?: boolean
  /** A marker the runtime itself supplied for this field. */
  readonly marker?: 'unsupported' | 'unavailable'
}

/**
 * Map a recorded value to a chip state. A stale value is stale even when the
 * number itself is known; an unknown value stays unknown, because staleness
 * cannot make an absent observation present.
 */
export function stateChipFor(
  value: ScaledValue | boolean | null | undefined,
  hint: ChipHint = {},
): ChipState {
  if (hint.marker !== undefined) return hint.marker
  let base: ChipState
  if (value === null || value === undefined) base = 'unknown'
  else if (typeof value === 'boolean') base = value ? 'known' : 'zero'
  else if (value.kind === 'unknown') base = 'unknown'
  else if (value.kind === 'invalid') base = 'unsupported'
  else base = value.scaled === 0 ? 'zero' : 'known'
  if (base === 'known' && hint.stale === true) return 'stale'
  return base
}
