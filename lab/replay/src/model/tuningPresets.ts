/**
 * Runtime-advertised tuning presets.
 *
 * A preset is a named, versioned edit set the runtime publishes next to the
 * tunable parameters. The browser never invents one: an entry is offered only
 * when the snapshot really carries it, when every change names an advertised
 * parameter, and when every value stays inside that parameter's advertised
 * inclusive range. Choosing a preset only produces a pending draft; the caller
 * still queues the audited revision and the operator confirms it.
 */
import { boundedInteger, isRecord, safeCount, type TuningMetadata } from './live'

export type TuningPresetOrigin = 'built-in' | 'laboratory-draft'

export interface TuningPreset {
  readonly id: string
  /** Recorded preset version; null only for an older fixture without one. */
  readonly version: number | null
  readonly title: string
  readonly description: string
  /** Null only for an older fixture that records no origin. */
  readonly origin: TuningPresetOrigin | null
  /** Ordered parameter name to value; only advertised parameters appear. */
  readonly changes: Readonly<Record<string, number>>
}

const MAX_PRESETS = 64
const ORIGINS: readonly TuningPresetOrigin[] = ['built-in', 'laboratory-draft']

function nonempty(value: unknown): value is string {
  return typeof value === 'string' && value.trim().length > 0
}

function readOrigin(value: unknown): TuningPresetOrigin | null {
  return ORIGINS.find((origin) => origin === value) ?? null
}

/**
 * Presets are only offered when the runtime advertises them. A preset naming an
 * unknown parameter, carrying an out-of-range value or missing its recorded
 * shape is dropped instead of being repaired into something the operator did
 * not ask for. A duplicate id is kept once, in recorded order.
 */
export function readTuningPresets(tuning: TuningMetadata | undefined): TuningPreset[] {
  if (tuning === undefined) return []
  const raw = (tuning as unknown as Record<string, unknown>).presets
  if (!Array.isArray(raw) || raw.length > MAX_PRESETS) return []
  const byName = new Map(tuning.parameters.map((parameter) => [parameter.name, parameter] as const))
  const seen = new Set<string>()
  return raw.flatMap((entry): TuningPreset[] => {
    if (!isRecord(entry)) return []
    const id = entry.id
    if (!nonempty(id) || seen.has(id)) return []
    // Older fixtures recorded `label`/`values`; the runtime shape is
    // `title`/`changes`. Both are read, but never mixed silently.
    const legacy = entry.changes === undefined && isRecord(entry.values)
    const title = nonempty(entry.title) ? entry.title : (legacy && nonempty(entry.label) ? entry.label : null)
    if (title === null) return []
    const origin = readOrigin(entry.origin)
    if (!legacy && origin === null) return []
    const version = entry.version === undefined ? null : entry.version
    if (version !== null && !(safeCount(version) && version >= 1)) return []
    const source = legacy ? entry.values : entry.changes
    if (!isRecord(source)) return []
    const changes: Record<string, number> = {}
    for (const [name, value] of Object.entries(source)) {
      const parameter = byName.get(name)
      if (parameter === undefined) return []
      if (!boundedInteger(value, parameter.min, parameter.max)) return []
      changes[name] = value
    }
    seen.add(id)
    return [{
      id,
      version,
      title,
      description: typeof entry.description === 'string' ? entry.description : '',
      origin,
      changes,
    }]
  })
}

export function presetOriginLabel(origin: TuningPresetOrigin | null): string {
  if (origin === 'built-in') return 'Built-in'
  if (origin === 'laboratory-draft') return 'Laboratory draft'
  return 'Origin not recorded'
}

/**
 * The draft a preset selection produces: every applied value, with the preset's
 * recorded changes laid over it. The pending diff is then exactly the values
 * that differ from the currently applied revision. This is a pure projection;
 * it submits nothing.
 */
export function presetDrafts(
  tuning: TuningMetadata | undefined,
  preset: TuningPreset,
): Record<string, string> {
  if (tuning === undefined) return {}
  const drafts: Record<string, string> = {}
  for (const parameter of tuning.parameters) drafts[parameter.name] = String(parameter.value)
  for (const [name, value] of Object.entries(preset.changes)) {
    if (name in drafts) drafts[name] = String(value)
  }
  return drafts
}

/**
 * True when the current drafts are exactly what this preset would produce. Used
 * only to mark the picked preset; it never triggers a submission.
 */
export function presetMatchesDrafts(
  tuning: TuningMetadata | undefined,
  preset: TuningPreset,
  drafts: Readonly<Record<string, string>>,
): boolean {
  const target = presetDrafts(tuning, preset)
  const names = Object.keys(target)
  return names.length > 0 && names.every((name) => drafts[name] === target[name])
}
