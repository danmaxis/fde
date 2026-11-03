/**
 * Tuning grid, pending-revision diff and validated presets.
 *
 * The runtime advertises every tunable parameter with an inclusive range, its
 * current value and its default. This module arranges the `needs.activity_decay.*`
 * parameters as an activity × need matrix, keeps every cell bound to its own
 * advertised range, and never invents a value, a range or a preset: a preset is
 * offered only when the metadata really carries one and every value in it is
 * inside the advertised range.
 */
import type { TuningMetadata, TuningParameter } from './live'
import { parseTuningValue } from './tuning'
import { boundedInteger } from './live'

export const NEED_KEYS = ['satiety', 'energy', 'safety', 'sociability', 'comfort', 'wellbeing'] as const
export type NeedKey = (typeof NEED_KEYS)[number]

const ACTIVITY_PREFIX = 'needs.activity_decay.'
const BASE_PREFIX = 'needs.base_decay.'

export interface GridCell {
  readonly name: string
  readonly need: string
  readonly activity: string
  readonly min: number
  readonly max: number
  readonly unit: string
  readonly value: number
  readonly default: number
  /** True when the applied value differs from the runtime's recorded default. */
  readonly changed: boolean
}

export interface GridRow {
  readonly activity: string
  readonly cells: readonly GridCell[]
}

export interface ActivityNeedGrid {
  readonly known: boolean
  readonly revision: number | null
  readonly needs: readonly string[]
  readonly rows: readonly GridRow[]
  readonly activities: readonly { readonly activity: string; readonly changed: number }[]
  readonly baseDecay: readonly GridCell[]
  /** Advertised parameters this grid does not place, kept visible rather than dropped. */
  readonly unmappedParameters: readonly TuningParameter[]
}

function cell(parameter: TuningParameter, activity: string, need: string): GridCell {
  return {
    name: parameter.name,
    need,
    activity,
    min: parameter.min,
    max: parameter.max,
    unit: parameter.unit,
    value: parameter.value,
    default: parameter.default,
    changed: parameter.value !== parameter.default,
  }
}

/** Split `needs.activity_decay.<activity>.<need>` without guessing missing parts. */
function activityCell(parameter: TuningParameter): { activity: string, need: string } | null {
  if (!parameter.name.startsWith(ACTIVITY_PREFIX)) return null
  const rest = parameter.name.slice(ACTIVITY_PREFIX.length)
  const parts = rest.split('.')
  if (parts.length !== 2 || parts[0]!.length === 0 || parts[1]!.length === 0) return null
  return { activity: parts[0]!, need: parts[1]! }
}

function baseCell(parameter: TuningParameter): string | null {
  if (!parameter.name.startsWith(BASE_PREFIX)) return null
  const need = parameter.name.slice(BASE_PREFIX.length)
  return need.length === 0 || need.includes('.') ? null : need
}

export function readActivityNeedGrid(tuning: TuningMetadata | undefined): ActivityNeedGrid {
  if (tuning === undefined) {
    return { known: false, revision: null, needs: [], rows: [], activities: [], baseDecay: [], unmappedParameters: [] }
  }
  const rows = new Map<string, GridCell[]>()
  const base: GridCell[] = []
  const unmapped: TuningParameter[] = []
  // Recorded column order first, then any need the meatadata adds beyond the six.
  const needs = new Set<string>(NEED_KEYS)
  const activities = new Set<string>()

  for (const parameter of tuning.parameters) {
    const activity = activityCell(parameter)
    if (activity !== null) {
      activities.add(activity.activity)
      needs.add(activity.need)
      const list = rows.get(activity.activity) ?? []
      list.push(cell(parameter, activity.activity, activity.need))
      rows.set(activity.activity, list)
      continue
    }
    const need = baseCell(parameter)
    if (need !== null) {
      needs.add(need)
      base.push(cell(parameter, 'base_decay', need))
      continue
    }
    unmapped.push(parameter)
  }

  const needList = [...needs]
  const gridRows: GridRow[] = [...rows.entries()]
    .sort(([left], [right]) => left.localeCompare(right))
    .map(([activity, cells]) => ({
      activity,
      cells: [...cells].sort((left, right) => needList.indexOf(left.need) - needList.indexOf(right.need)),
    }))

  return {
    known: true,
    revision: tuning.revision,
    needs: needList,
    rows: gridRows,
    activities: gridRows.map((row) => ({
      activity: row.activity,
      changed: row.cells.filter((entry) => entry.changed).length,
    })),
    baseDecay: [...base].sort((left, right) => needList.indexOf(left.need) - needList.indexOf(right.need)),
    unmappedParameters: unmapped,
  }
}

export function tuningGridChanged(grid: ActivityNeedGrid): number {
  const fromRows = grid.rows.reduce((sum, row) => sum + row.cells.filter((entry) => entry.changed).length, 0)
  return fromRows + grid.baseDecay.filter((entry) => entry.changed).length
}

export interface DiffEntry {
  readonly name: string
  readonly from: number
  readonly to: number
}

export type TuningDiff =
  | { readonly ok: true; readonly entries: readonly DiffEntry[]; readonly revision: number; readonly changed: boolean }
  | { readonly ok: false; readonly error: string }

/**
 * The diff shown before queueing. Only drafts that differ from the applied value
 * are listed; any draft outside its advertised range refuses the whole revision so
 * a partially valid set is never submitted.
 */
export function readTuningDiff(
  tuning: TuningMetadata | undefined,
  drafts: Readonly<Record<string, string>>,
): TuningDiff {
  if (tuning === undefined) return { ok: false, error: 'Tuning metadata is unavailable' }
  const entries: DiffEntry[] = []
  for (const parameter of tuning.parameters) {
    const draft = drafts[parameter.name]
    if (draft === undefined) continue
    const parsed = parseTuningValue(parameter, draft)
    if (!parsed.ok) return { ok: false, error: parsed.error }
    if (parsed.value !== parameter.value) {
      entries.push({ name: parameter.name, from: parameter.value, to: parsed.value })
    }
  }
  return { ok: true, entries, revision: tuning.revision + 1, changed: entries.length > 0 }
}

export interface TuningPreset {
  readonly id: string
  readonly label: string
  readonly values: Readonly<Record<string, number>>
}

/**
 * Presets are only offered when the runtime advertises them. A preset naming an
 * unknown parameter, or a value outside its advertised range, is dropped instead
 * of being repaired into something the operator did not ask for.
 */
export function readTuningPresets(tuning: TuningMetadata | undefined): TuningPreset[] {
  if (tuning === undefined) return []
  const raw = (tuning as unknown as Record<string, unknown>).presets
  if (!Array.isArray(raw)) return []
  const byName = new Map(tuning.parameters.map((parameter) => [parameter.name, parameter] as const))
  return raw.flatMap((entry) => {
    if (typeof entry !== 'object' || entry === null) return []
    const record = entry as Record<string, unknown>
    if (typeof record.id !== 'string' || typeof record.label !== 'string') return []
    const values = record.values
    if (typeof values !== 'object' || values === null || Array.isArray(values)) return []
    const resolved: Record<string, number> = {}
    for (const [name, value] of Object.entries(values as Record<string, unknown>)) {
      const parameter = byName.get(name)
      if (parameter === undefined) return []
      if (!boundedInteger(value, parameter.min, parameter.max)) return []
      resolved[name] = value
    }
    return [{ id: record.id, label: record.label, values: resolved }]
  })
}
