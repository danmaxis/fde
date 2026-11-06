/**
 * Person inspector projection.
 *
 * Doc 09 §6 requires fact, perception and intention to be clearly separated.
 * This module keeps them in three labelled groups and never promotes one into
 * another: a recorded belief is perception, a committed intent is intention, and
 * everything else the snapshot records about the person is fact. A need absent
 * from the snapshot is unknown — never zero — and a need observed at an older
 * tick is marked stale instead of being presented as current.
 */
import { readLegalStatus } from './institutions'
import { isRecord, safeCount } from './live'
import { stateChipFor, type ChipState } from './stateChip'

export const INSPECTED_NEEDS = [
  'satiety', 'energy', 'safety', 'sociability', 'comfort', 'wellbeing',
] as const
export type InspectedNeed = (typeof INSPECTED_NEEDS)[number]

/** Needs are recorded on a 0–100 scale by the core. */
export const NEED_MAX = 100

export interface NeedBar {
  readonly key: string
  readonly label: string
  /** Recorded value, or null when this snapshot does not carry it. */
  readonly value: number | null
  readonly max: number
  readonly state: ChipState
  readonly observedAt: number | null
  readonly stale: boolean
  /** Recorded mapping name, e.g. `synthetic`. */
  readonly mapping: string | null
}

export interface InspectorRow {
  readonly label: string
  readonly value: string
  readonly state: ChipState
}

export interface InspectorGroup {
  readonly key: 'fact' | 'perception' | 'intention'
  readonly label: string
  readonly hint: string
  readonly rows: readonly InspectorRow[]
}

export type PersonInspectorView =
  | { readonly kind: 'none', readonly personId: null }
  | { readonly kind: 'missing', readonly personId: number }
  | {
    readonly kind: 'person'
    readonly personId: number
    readonly name: string
    readonly needs: readonly NeedBar[]
    readonly groups: readonly InspectorGroup[]
    readonly membership: number | null
    readonly organizationName: string | null
    readonly location: number | null
    readonly factsKnown: boolean
    /** The snapshot's own tick; need values belong to this tick, not the cursor. */
    readonly snapshotTick: number | null
  }

const GROUP_LABELS: Readonly<Record<InspectorGroup['key'], string>> = {
  fact: 'Fact',
  perception: 'Perception',
  intention: 'Intention',
}

const GROUP_HINTS: Readonly<Record<InspectorGroup['key'], string>> = {
  fact: 'What the snapshot records about this person now.',
  perception: 'What this person is recorded as believing. Not a statement about the world.',
  intention: 'What this person is recorded as intending to do. Not a record of what happened.',
}

function text(value: unknown): string | null {
  return typeof value === 'string' && value.trim().length > 0 ? value : null
}

function count(value: unknown): number | null {
  return typeof value === 'number' && Number.isSafeInteger(value) ? value : null
}

function labelCase(value: string): string {
  return value.split('_').map((part) => (part.length > 0 ? part[0]!.toUpperCase() + part.slice(1) : part))
    .join(' ')
}

/** Serialise any recorded structure without guessing its shape. */
function scalar(value: unknown): string {
  if (value === null || value === undefined) return 'unknown'
  if (typeof value === 'string') return value
  if (typeof value === 'number' || typeof value === 'boolean') return String(value)
  return JSON.stringify(value)
}

function readNeeds(person: Record<string, unknown>, worldTick: number | null): NeedBar[] {
  const needs = isRecord(person.needs) ? person.needs : {}
  const mappings = isRecord(person.mappings) ? person.mappings : {}
  const observed = isRecord(person.aggregate_need_observed_at) ? person.aggregate_need_observed_at : {}
  return INSPECTED_NEEDS.map((key) => {
    const raw = needs[key]
    const value = typeof raw === 'number' && Number.isSafeInteger(raw) && raw >= 0 && raw <= NEED_MAX ? raw : null
    const observedAt = count(observed[key])
    const stale = value !== null && observedAt !== null && worldTick !== null && observedAt < worldTick
    return {
      key,
      label: labelCase(key),
      value,
      max: NEED_MAX,
      state: stateChipFor(value === null ? null : { kind: 'known', scaled: value }, { stale }),
      observedAt,
      stale,
      mapping: text(mappings[key]),
    }
  })
}

function readActivityRow(person: Record<string, unknown>): InspectorRow {
  const suspended = isRecord(person.suspended_activity) ? person.suspended_activity : null
  if (suspended) {
    return { label: 'Activity', value: `suspended · ${scalar(suspended.kind)}`, state: 'known' }
  }
  const activity = isRecord(person.activity) ? person.activity : null
  if (activity === null) return { label: 'Activity', value: 'not recorded', state: 'unknown' }
  const kind = text(activity.kind) ?? 'kind not recorded'
  const remaining = count(activity.remaining)
  return {
    label: 'Activity',
    value: remaining === null ? kind : `${kind} · ${remaining} tick(s) remaining`,
    state: 'known',
  }
}

/**
 * The regional position is the same recorded fact the map focuses from
 * (`movement.positions[id].known_at`), never a local tile invented here.
 */
function readRegionalPosition(world: Record<string, unknown>, personId: number): number | null {
  const movement = isRecord(world.movement) ? world.movement : null
  const positions = movement !== null && isRecord(movement.positions) ? movement.positions : null
  if (positions === null) return null
  const position = positions[String(personId)]
  return isRecord(position) && safeCount(position.known_at) && position.known_at >= 1
    ? position.known_at
    : null
}

function readFactRows(person: Record<string, unknown>, world: Record<string, unknown>, personId: number): InspectorRow[] {
  const relations = isRecord(person.relations) ? person.relations : {}
  const rows: InspectorRow[] = [
    readActivityRow(person),
  ]
  const life = text(person.life)
  rows.push(life === null
    ? { label: 'Life', value: 'not recorded', state: 'unknown' }
    : { label: 'Life', value: labelCase(life), state: 'known' })
  const health = text(person.health)
  rows.push(health === null
    ? { label: 'Health', value: 'not recorded', state: 'unknown' }
    : { label: 'Health', value: labelCase(health), state: 'known' })
  // Same reader as the institutions view, so a structured status (detained,
  // convicted, acquitted) is shown as recorded rather than as missing.
  const legal = person.legal_status === undefined || person.legal_status === null
    ? null
    : readLegalStatus(person.legal_status)
  rows.push(legal === null
    ? { label: 'Legal status', value: 'not recorded', state: 'unknown' }
    : { label: 'Legal status', value: legal.label, state: legal.kind === 'unknown' ? 'unknown' : 'known' })
  const employment = isRecord(relations.employment) ? relations.employment : null
  rows.push(employment === null
    ? { label: 'Employment', value: 'none recorded', state: 'zero' }
    : { label: 'Employment', value: `organization ${scalar(employment.organization)}`, state: 'known' })
  const residence = count(relations.residence)
  rows.push(residence === null
    ? { label: 'Residence', value: 'not recorded', state: 'unknown' }
    : { label: 'Residence', value: `location ${residence}`, state: 'known' })
  const location = count(isRecord(person.activity) ? person.activity.location : undefined)
  rows.push(location === null
    ? { label: 'Position', value: 'not recorded at a logical location', state: 'unknown' }
    : { label: 'Position', value: `logical location ${location}`, state: 'known' })
  const region = readRegionalPosition(world, personId)
  rows.push(region === null
    ? { label: 'Regional position', value: 'not recorded', state: 'unknown' }
    : { label: 'Regional position', value: `region ${region}`, state: 'known' })
  return rows
}

function readPerceptionRows(person: Record<string, unknown>): InspectorRow[] {
  const beliefs = isRecord(person.beliefs) ? person.beliefs : null
  const social = isRecord(person.social_by_audience) ? person.social_by_audience : null
  const rows: InspectorRow[] = []
  for (const [key, value] of Object.entries(beliefs ?? {})) {
    rows.push({ label: `Belief ${key}`, value: scalar(value), state: 'known' })
  }
  for (const [key, value] of Object.entries(social ?? {})) {
    rows.push({ label: `Social ${key}`, value: scalar(value), state: 'known' })
  }
  const reputation = isRecord(person.reputation_by_audience) ? person.reputation_by_audience : null
  for (const [key, value] of Object.entries(reputation ?? {})) {
    rows.push({ label: `Reputation ${key}`, value: scalar(value), state: 'known' })
  }
  if (rows.length === 0) {
    rows.push({ label: 'Beliefs', value: 'none recorded in this snapshot', state: 'zero' })
  }
  return rows
}

function readIntentionRows(person: Record<string, unknown>): InspectorRow[] {
  const intents = Array.isArray(person.committed_intents) ? person.committed_intents : null
  const commitments = Array.isArray(person.commitments) ? person.commitments : null
  const rows: InspectorRow[] = []
  for (const [index, intent] of (intents ?? []).entries()) {
    rows.push({ label: `Committed intent ${index + 1}`, value: scalar(intent), state: 'known' })
  }
  for (const [index, commitment] of (commitments ?? []).entries()) {
    rows.push({ label: `Commitment ${index + 1}`, value: scalar(commitment), state: 'known' })
  }
  if (rows.length === 0) {
    rows.push({ label: 'Committed intentions', value: 'none recorded in this snapshot', state: 'zero' })
  }
  return rows
}

function organizationName(world: Record<string, unknown>, membership: number | null): string | null {
  if (membership === null) return null
  const institutions = isRecord(world.institutions) ? world.institutions : null
  const organizations = institutions !== null && isRecord(institutions.organizations) ? institutions.organizations : null
  const organization = organizations !== null && isRecord(organizations[String(membership)])
    ? organizations[String(membership)] as Record<string, unknown>
    : null
  return organization !== null ? text(organization.name) : null
}

export function readPersonInspector(
  world: unknown,
  personId: number | null,
  events: readonly unknown[] = [],
): PersonInspectorView {
  void events
  if (personId === null) return { kind: 'none', personId: null }
  const worldRecord = isRecord(world) ? world : {}
  const people = isRecord(worldRecord.people) ? worldRecord.people : {}
  const person: Record<string, unknown> | null = isRecord(people[String(personId)])
    ? people[String(personId)] as Record<string, unknown>
    : null
  if (person === null) return { kind: 'missing', personId }

  const worldTick = count(worldRecord.tick)
  const relations = isRecord(person.relations) ? person.relations : {}
  const membership = count(relations.membership)
  const location = count(isRecord(person.activity) ? person.activity.location : undefined)
  const groups: InspectorGroup[] = [
    { key: 'fact', label: GROUP_LABELS.fact, hint: GROUP_HINTS.fact, rows: readFactRows(person, worldRecord, personId) },
    { key: 'perception', label: GROUP_LABELS.perception, hint: GROUP_HINTS.perception, rows: readPerceptionRows(person) },
    { key: 'intention', label: GROUP_LABELS.intention, hint: GROUP_HINTS.intention, rows: readIntentionRows(person) },
  ]

  return {
    kind: 'person',
    personId,
    name: text(person.name) ?? `Person ${personId}`,
    needs: readNeeds(person, worldTick),
    groups,
    membership,
    organizationName: organizationName(worldRecord, membership),
    location,
    factsKnown: isRecord(person.needs),
    snapshotTick: worldTick,
  }
}
