/**
 * Tuning projection and shape/range checks. The runtime advertises the
 * parameters, their inclusive bounds and the audited revision; the browser only
 * edits those values. No domain decision (which value is "good", what a change
 * does to the world) is made here.
 */
import { boundedInteger, type TuningMetadata, type TuningParameter } from './live'

export type { TuningMetadata, TuningParameter }

export type TuningValue =
  | { readonly ok: true, readonly value: number }
  | { readonly ok: false, readonly error: string }

/** Parse a nonnegative integer draft and check it against the advertised range. */
export function parseTuningValue(parameter: TuningParameter, text: string): TuningValue {
  if (!/^\d+$/.test(text)) {
    return { ok: false, error: `${parameter.name} must be a nonnegative integer` }
  }
  const value = Number(text)
  if (!boundedInteger(value, parameter.min, parameter.max)) {
    return { ok: false, error: `${parameter.name} must be an integer in ${parameter.min}–${parameter.max}` }
  }
  return { ok: true, value }
}

/** Shape/range check for a numeric change, without parsing text. */
export function validTuningValue(parameter: TuningParameter, value: number): boolean {
  return boundedInteger(value, parameter.min, parameter.max)
}

export type TuningChangeSet =
  | { readonly ok: true, readonly changes: Record<string, number> }
  | { readonly ok: false, readonly error: string }

/**
 * Collect only drafts that differ from the advertised current value. A draft
 * outside its advertised range refuses the whole set, so an invalid input is
 * never partially submitted. Unknown names cannot appear: the draft map is
 * projected from the metadata.
 */
export function collectTuningChanges(
  metadata: TuningMetadata,
  drafts: Readonly<Record<string, string>>,
): TuningChangeSet {
  const changes: Record<string, number> = {}
  for (const parameter of metadata.parameters) {
    const text = drafts[parameter.name]
    if (text === undefined) continue
    const parsed = parseTuningValue(parameter, text)
    if (!parsed.ok) return parsed
    if (parsed.value !== parameter.value) changes[parameter.name] = parsed.value
  }
  return { ok: true, changes }
}

export function summarizeTuning(changes: Readonly<Record<string, number>>): string {
  const entries = Object.entries(changes)
  if (entries.length === 0) return 'tuning (no changes)'
  return `tuning ${entries.map(([name, value]) => `${name}=${value}`).join(', ')}`
}
