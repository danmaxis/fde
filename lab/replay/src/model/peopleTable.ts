/**
 * The People tab as a sortable table.
 *
 * Rows merge two existing read-only projections — the recorded activity view
 * (needs, current activity) and the institutions view (life, legal status,
 * membership) — so no fact is re-read or re-derived here. This module adds only
 * presentation: columns, a stable sort that keeps unknown values last, and the
 * decision about whether a status is worth a chip at all.
 */
import { readActivity, type PersonActivityView } from './activity'
import { readInstitutions } from './institutions'
import { INSPECTED_NEEDS, NEED_MAX, type NeedBar } from './personInspector'
import { stateChipFor, type ChipState } from './stateChip'

export interface PeopleColumn {
  readonly key: string
  readonly label: string
  readonly numeric: boolean
  readonly hint?: string
}

export const PEOPLE_COLUMNS: readonly PeopleColumn[] = [
  { key: 'person', label: 'Person', numeric: false },
  { key: 'satiety', label: 'Satiety', numeric: true, hint: '0–100' },
  { key: 'energy', label: 'Energy', numeric: true, hint: '0–100' },
  { key: 'safety', label: 'Safety', numeric: true, hint: '0–100' },
  { key: 'sociability', label: 'Sociability', numeric: true, hint: '0–100' },
  { key: 'comfort', label: 'Comfort', numeric: true, hint: '0–100' },
  { key: 'wellbeing', label: 'Wellbeing', numeric: true, hint: '0–100' },
  { key: 'status', label: 'Status', numeric: false },
]

export interface PeopleSort {
  readonly key: string
  readonly direction: 'asc' | 'desc'
}

export const DEFAULT_PERSON_SORT: PeopleSort = { key: 'person', direction: 'asc' }

export interface PersonRow {
  readonly id: number
  readonly name: string
  readonly needs: readonly NeedBar[]
  /** Recorded activity text for the row, e.g. `Working · 2 tick(s) remaining`. */
  readonly activity: string
  /** True when this person has a current activity rather than idling. */
  readonly busy: boolean
  readonly status: {
    /** True when every recorded status field is at its quiet default. */
    readonly default: boolean
    /** Human labels for the fields that are not default; empty when default. */
    readonly nonDefault: readonly string[]
  }
  readonly membership: number | null
  readonly membershipLabel: string | null
  readonly location: number | null
}

export interface PeopleTable {
  readonly rows: readonly PersonRow[]
  readonly total: number
  readonly known: boolean
  readonly notes: readonly string[]
  readonly sort: PeopleSort
}

function labelCase(value: string): string {
  return value.split('_').map((part) => (part.length > 0 ? part[0]!.toUpperCase() + part.slice(1) : part))
    .join(' ')
}

export interface StatusFlags {
  readonly legal: string
  readonly life: string
  readonly busy: boolean
  readonly suspended: boolean
}

/**
 * Only a deviation is worth a chip. "Free, alive, no current activity" is the
 * default state, so repeating it on every row carries no information.
 */
export function statusDiffersFromDefault(flags: StatusFlags): boolean {
  if (flags.legal === 'detained' || flags.legal === 'convicted' || flags.legal === 'acquitted') return true
  if (flags.life === 'dead') return true
  if (flags.suspended) return true
  if (flags.busy) return true
  return false
}

function statusLabels(flags: StatusFlags): string[] {
  const labels: string[] = []
  if (flags.legal === 'detained') labels.push('Detained')
  if (flags.legal === 'convicted') labels.push('Convicted')
  if (flags.legal === 'acquitted') labels.push('Acquitted')
  if (flags.life === 'dead') labels.push('Dead')
  if (flags.suspended) labels.push('Suspended')
  return labels
}

function needBars(person: PersonActivityView): NeedBar[] {
  const byKey = new Map(person.needs.map((need) => [need.key, need] as const))
  return INSPECTED_NEEDS.map((key) => {
    const need = byKey.get(key)
    const value = need?.value ?? null
    return {
      key,
      label: labelCase(key),
      value,
      max: NEED_MAX,
      state: stateChipFor(value === null ? null : { kind: 'known', scaled: value }),
      observedAt: null,
      stale: false,
      mapping: need?.mapping ?? null,
    }
  })
}

function activityText(person: PersonActivityView): string {
  if (person.suspended) {
    return `Suspended · ${labelCase(person.suspended.kind ?? 'activity not recorded')}`
  }
  if (person.journey) return `In transit · ${person.journey.status ?? 'status not recorded'}`
  if (person.activityKind !== null) {
    const kind = labelCase(person.activityKind)
    return person.remaining === null ? kind : `${kind} · ${person.remaining} tick(s) remaining`
  }
  if (person.status === 'idle') return 'Idle — no current activity recorded'
  return person.statusLabel
}

function sortRows(rows: readonly PersonRow[], sort: PeopleSort): PersonRow[] {
  const column = PEOPLE_COLUMNS.find((entry) => entry.key === sort.key)
  if (column === undefined) return [...rows]
  const direction = sort.direction === 'desc' ? -1 : 1
  return [...rows].sort((left, right) => {
    if (column.key === 'person') return (left.id - right.id) * direction
    if (column.key === 'status') {
      const leftDefault = left.status.default ? 1 : 0
      const rightDefault = right.status.default ? 1 : 0
      if (leftDefault !== rightDefault) return (leftDefault - rightDefault) * direction
      return left.id - right.id
    }
    const leftValue = left.needs.find((need) => need.key === column.key)?.value ?? null
    const rightValue = right.needs.find((need) => need.key === column.key)?.value ?? null
    // An unknown value sorts last in both directions: it is not a small number.
    if (leftValue === null && rightValue === null) return left.id - right.id
    if (leftValue === null) return 1
    if (rightValue === null) return -1
    if (leftValue !== rightValue) return (leftValue - rightValue) * direction
    return left.id - right.id
  })
}

/** Next sort state for a clicked column, or null to return to the default. */
export function nextPersonSort(current: PeopleSort | null, key: string): PeopleSort | null {
  if (current === null || current.key !== key) return { key, direction: 'desc' }
  if (current.direction === 'desc') return null
  return { key, direction: 'desc' }
}

export function readPeopleTable(
  worldSnapshot: unknown,
  sort: PeopleSort = DEFAULT_PERSON_SORT,
): PeopleTable {
  const activity = readActivity(worldSnapshot, [])
  const institutions = readInstitutions(worldSnapshot, { accounts: {}, resources: {}, people: {}, organizations: {} }, [])
  const statusById = new Map(institutions.people.map((person) => [person.id, person] as const))

  const rows = activity.people.map((person): PersonRow => {
    const status = statusById.get(person.id)
    const flags: StatusFlags = {
      legal: status?.legal.kind ?? 'unknown',
      life: status?.life ?? 'unknown',
      busy: person.busy,
      suspended: person.suspended !== null,
    }
    const notable = statusDiffersFromDefault(flags)
    return {
      id: person.id,
      name: person.name,
      needs: needBars(person),
      activity: activityText(person),
      busy: person.busy,
      status: { default: !notable, nonDefault: notable ? statusLabels(flags) : [] },
      membership: status?.membershipId ?? null,
      membershipLabel: status?.membershipLabel ?? null,
      location: person.locationId,
    }
  })

  return {
    rows: sortRows(rows, sort),
    total: rows.length,
    known: activity.populationKnown,
    notes: activity.notes,
    sort,
  }
}

export type { ChipState }
