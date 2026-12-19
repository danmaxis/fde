/**
 * Replay document contract (`/replay.json`, `schema_version: 1`).
 *
 * This module is the entire trust boundary for the viewer: everything that
 * reaches a component has already passed through `parseReplayDocument`. The
 * parse is total (never throws on hostile data) and rejects a document rather
 * than repairing it — the viewer must not invent frames, ticks, quantities or
 * evidence that the exporter did not write.
 *
 * Only the fields this viewer actually reads are described here. The embedded
 * `world` is kept as opaque JSON (`unknown`) so a newer Rust `World` schema can
 * be exported without breaking the load; projections read the fields they need
 * and report what they cannot find as unknown. The optional top-level `map`
 * carries the same laboratory map shape as the live `scenario.map` and is
 * parsed by the shared `tileWorld` parser; an absent (or explicit null) map is
 * a replay with no recorded geometry, not an invalid one.
 */

import { parseTileWorld, type TileWorld } from './tileWorld'

export const SUPPORTED_SCHEMA_VERSION = 1
export const SCRIPTED_MODE = 'scripted_replay' as const

export const RECEIPT_STORES = ['production', 'contract', 'operation', 'status'] as const
export type ReceiptStore = (typeof RECEIPT_STORES)[number]

export interface ReplaySource {
  readonly scenario: string
  readonly mode: typeof SCRIPTED_MODE
  readonly note: string
}

export interface ReplayLabels {
  readonly accounts: Readonly<Record<string, string>>
  readonly resources: Readonly<Record<string, string>>
  readonly people: Readonly<Record<string, string>>
  readonly organizations: Readonly<Record<string, string>>
}

export interface EvidenceReceipt {
  readonly store: ReceiptStore
  readonly id: string
}

export interface FrameEvidence {
  /** Ledger row ids that are new in this frame (never the whole ledger). */
  readonly ledgerIds: readonly number[]
  readonly receipts: readonly EvidenceReceipt[]
}

export interface FrameAssessment {
  /** Patrol/operation potential as assessed by the exporter. */
  readonly potential: number
  /** Serialized `Bottleneck` values, kept raw for honest description. */
  readonly binding: readonly unknown[]
}

export interface Frame {
  readonly id: string
  readonly title: string
  readonly description: string
  readonly tick: number
  /** Serialized `World` (or whatever the exporter wrote); may be unreadable. */
  readonly world: unknown
  /**
   * What the regime kept beside the world at this frame (each custody under
   * way, who used up their escapes, what was lost), as the exporter wrote it.
   * Undefined in a file that saved none: unknown, not empty.
   */
  readonly regimeState?: unknown
  /**
   * The runtime events recorded since the previous frame, as the exporter
   * wrote them. Undefined in a file that saved none: unknown, not empty.
   */
  readonly events?: readonly unknown[]
  readonly assessment: FrameAssessment
  readonly evidence: FrameEvidence
}

export interface ReplayDocument {
  readonly schemaVersion: number
  readonly title: string
  readonly description: string
  readonly quantityScale: number
  readonly source: ReplaySource
  readonly labels: ReplayLabels
  /** The recorded laboratory map; undefined when this replay records none. */
  readonly map?: TileWorld
  readonly frames: readonly Frame[]
}

export type ParseResult =
  | { readonly ok: true; readonly document: ReplayDocument }
  | { readonly ok: false; readonly errors: readonly string[] }

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function isSafeCount(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
}

function isNonEmptyString(value: unknown): value is string {
  return typeof value === 'string' && value.trim().length > 0
}

function readLabelMap(
  value: unknown,
  field: string,
  errors: string[],
): Record<string, string> {
  const result: Record<string, string> = {}
  if (value === undefined || value === null) return result
  if (!isRecord(value)) {
    errors.push(`labels.${field} must be an object map of ids to names`)
    return result
  }
  for (const [key, label] of Object.entries(value)) {
    if (!isNonEmptyString(label)) {
      errors.push(`labels.${field}["${key}"] must be a non-empty string`)
      continue
    }
    result[key] = label
  }
  return result
}

function readEvidence(value: unknown, where: string, errors: string[]): FrameEvidence | null {
  if (!isRecord(value)) {
    errors.push(`${where}.evidence is missing; each frame must record its new rows`)
    return null
  }

  const ledgerIds: number[] = []
  if (!Array.isArray(value.ledger_ids)) {
    errors.push(`${where}.evidence.ledger_ids must be an array of ledger row ids`)
  } else {
    value.ledger_ids.forEach((raw, index) => {
      if (!isSafeCount(raw)) {
        errors.push(`${where}.evidence.ledger_ids[${index}] must be a non-negative integer`)
        return
      }
      ledgerIds.push(raw)
    })
  }

  const receipts: EvidenceReceipt[] = []
  if (!Array.isArray(value.receipts)) {
    errors.push(`${where}.evidence.receipts must be an array of journal references`)
  } else {
    value.receipts.forEach((raw, index) => {
      if (!isRecord(raw)) {
        errors.push(`${where}.evidence.receipts[${index}] must be an object`)
        return
      }
      const store = raw.store
      if (typeof store !== 'string' || !RECEIPT_STORES.includes(store as ReceiptStore)) {
        errors.push(
          `${where}.evidence.receipts[${index}].store must be one of ${RECEIPT_STORES.join('|')}`,
        )
        return
      }
      const id = raw.id
      if (typeof id !== 'string' && typeof id !== 'number') {
        errors.push(`${where}.evidence.receipts[${index}].id must be a string or number`)
        return
      }
      const text = String(id)
      if (text.trim().length === 0) {
        errors.push(`${where}.evidence.receipts[${index}].id must not be empty`)
        return
      }
      receipts.push({ store: store as ReceiptStore, id: text })
    })
  }

  return { ledgerIds, receipts }
}

function readAssessment(value: unknown, where: string, errors: string[]): FrameAssessment | null {
  if (!isRecord(value)) {
    errors.push(`${where}.assessment is missing`)
    return null
  }
  let potential = 0
  if (!isSafeCount(value.potential)) {
    errors.push(`${where}.assessment.potential must be a non-negative safe integer`)
  } else {
    potential = value.potential
  }
  let binding: unknown[] = []
  if (!Array.isArray(value.binding)) {
    errors.push(`${where}.assessment.binding must be an array of bottlenecks`)
  } else {
    binding = [...value.binding]
  }
  return { potential, binding }
}

function readFrame(
  value: unknown,
  index: number,
  previousTick: number | null,
  ids: Set<string>,
  errors: string[],
): Frame | null {
  const where = `frames[${index}]`
  if (!isRecord(value)) {
    errors.push(`${where} must be an object`)
    return null
  }

  const id = value.id
  if (!isNonEmptyString(id)) {
    errors.push(`${where}.id must be a non-empty string; frame identity cannot be positional`)
    return null
  }
  if (ids.has(id)) {
    errors.push(`${where}.id "${id}" is a duplicate frame id; ids must be unique`)
    return null
  }
  ids.add(id)

  const tick = value.tick
  if (!isSafeCount(tick)) {
    errors.push(`${where}.tick must be a non-negative safe integer`)
    return null
  }
  if (previousTick !== null && tick < previousTick) {
    errors.push(`${where}.tick ${tick} is lower than the previous tick ${previousTick}; the replay must be ordered`)
    return null
  }

  if (!('world' in value) || value.world === undefined) {
    errors.push(`${where}.world snapshot is missing`)
    return null
  }

  const evidence = readEvidence(value.evidence, where, errors)
  const assessment = readAssessment(value.assessment, where, errors)

  const title = value.title
  const description = value.description
  if (title !== undefined && typeof title !== 'string') {
    errors.push(`${where}.title must be a string when present`)
  }
  if (description !== undefined && typeof description !== 'string') {
    errors.push(`${where}.description must be a string when present`)
  }

  const regimeState = value.regime_state
  if (regimeState !== undefined && regimeState !== null
    && (typeof regimeState !== 'object' || Array.isArray(regimeState))) {
    errors.push(`${where}.regime_state must be an object when present`)
    return null
  }

  const events = value.events
  if (events !== undefined && events !== null && !Array.isArray(events)) {
    errors.push(`${where}.events must be a list when present`)
    return null
  }

  if (!evidence || !assessment) return null

  return {
    id,
    title: typeof title === 'string' ? title : '',
    description: typeof description === 'string' ? description : '',
    tick,
    world: value.world,
    ...(regimeState === undefined || regimeState === null ? {} : { regimeState }),
    ...(Array.isArray(events) ? { events: events as readonly unknown[] } : {}),
    assessment,
    evidence,
  }
}

/** Parse and validate an untrusted replay payload. Never throws. */
export function parseReplayDocument(raw: unknown): ParseResult {
  const errors: string[] = []

  if (!isRecord(raw)) {
    return { ok: false, errors: ['replay document must be a JSON object'] }
  }

  if (raw.schema_version !== SUPPORTED_SCHEMA_VERSION) {
    errors.push(
      `schema_version must be ${SUPPORTED_SCHEMA_VERSION}; this viewer does not guess at other contract versions`,
    )
  }

  const quantityScale = raw.quantity_scale
  if (!isSafeCount(quantityScale) || quantityScale <= 0) {
    errors.push('quantity_scale must be a positive safe integer (scaled units per canonical unit)')
  }

  const source = raw.source
  if (!isRecord(source)) {
    errors.push('source must be an object describing the scenario and export mode')
  } else {
    if (source.mode !== SCRIPTED_MODE) {
      errors.push(`source.mode must be "${SCRIPTED_MODE}"; this viewer is a scripted replay only`)
    }
    if (!isNonEmptyString(source.scenario)) {
      errors.push('source.scenario must name the exported scenario')
    }
  }

  const labelsRaw = isRecord(raw.labels) ? raw.labels : {}
  if (raw.labels !== undefined && raw.labels !== null && !isRecord(raw.labels)) {
    errors.push('labels must be an object when present')
  }
  const labels: ReplayLabels = {
    accounts: readLabelMap(labelsRaw.accounts, 'accounts', errors),
    resources: readLabelMap(labelsRaw.resources, 'resources', errors),
    people: readLabelMap(labelsRaw.people, 'people', errors),
    organizations: readLabelMap(labelsRaw.organizations, 'organizations', errors),
  }

  // An absent or explicitly null map is a replay that records no geometry. A
  // present map must parse completely: a partial map would be invented terrain.
  let map: TileWorld | undefined
  if (raw.map !== undefined && raw.map !== null) {
    try {
      map = parseTileWorld(raw.map)
    } catch (cause) {
      const detail = cause instanceof Error ? cause.message : String(cause)
      errors.push(`map is malformed: ${detail}`)
    }
  }

  let frames: Frame[] = []
  if (!Array.isArray(raw.frames)) {
    errors.push('frames must be an array of recorded frames')
  } else if (raw.frames.length === 0) {
    errors.push('frames must contain at least one recorded frame')
  } else {
    const ids = new Set<string>()
    let previousTick: number | null = null
    const parsedFrames: Frame[] = []
    raw.frames.forEach((value, index) => {
      const frame = readFrame(value, index, previousTick, ids, errors)
      if (frame) {
        parsedFrames.push(frame)
        previousTick = frame.tick
      }
    })
    frames = parsedFrames
  }

  if (errors.length > 0) return { ok: false, errors }

  const title = typeof raw.title === 'string' ? raw.title : ''
  const description = typeof raw.description === 'string' ? raw.description : '\u0000'
  const note = isRecord(source) && typeof source.note === 'string' ? source.note : ''

  return {
    ok: true,
    document: {
      schemaVersion: SUPPORTED_SCHEMA_VERSION,
      title: title.length > 0 ? title : 'Untitled replay',
      description: description === '\u0000' ? '' : description,
      quantityScale: quantityScale as number,
      source: {
        scenario: (source as Record<string, unknown>).scenario as string,
        mode: SCRIPTED_MODE,
        note,
      },
      labels,
      map,
      frames,
    },
  }
}
