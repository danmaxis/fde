/**
 * Event timeline and causal-chain projection (doc 09 §7).
 *
 * The timeline filters the runtime's returned event window by tick range, kind,
 * organization, person and `rule_id`. Filters are conjunctive and presentation
 * only: they never claim the window is complete history, and an empty result is
 * "recorded none in this window", not "nothing happened".
 *
 * The causal chain walks recorded `caused_by` links backwards and recorded
 * citations forwards. A cause that is absent from the window is reported as
 * missing; a cycle is reported as a cycle; the walk is depth-bounded. Nothing
 * here infers a cause from correlation.
 */

export const CAUSAL_MAX_DEPTH = 12

export interface RawEvent {
  readonly id: number
  readonly tick: number | null
  readonly kind: string
  readonly ruleId: string | null
  readonly actor: number | null
  readonly organization: number | null
  readonly causedBy: readonly number[]
  readonly raw: Record<string, unknown>
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? value as Record<string, unknown> : null
}

function asCount(value: unknown): number | null {
  return typeof value === 'number' && Number.isSafeInteger(value) ? value : null
}

function asString(value: unknown): string | null {
  return typeof value === 'string' && value.trim().length > 0 ? value : null
}

function readOrganization(record: Record<string, unknown>): number | null {
  const inputs = asRecord(record.inputs)
  if (inputs !== null) {
    const direct = asCount(inputs.organization)
    if (direct !== null) return direct
    const command = asRecord(inputs.command)
    if (command !== null) {
      const issuer = asCount(command.issuer)
      if (issuer !== null) return issuer
    }
  }
  return null
}

export function readRawEvents(events: unknown): RawEvent[] {
  if (!Array.isArray(events)) return []
  return events.flatMap((entry) => {
    const record = asRecord(entry)
    if (record === null) return []
    const id = asCount(record.id)
    if (id === null) return []
    const causedBy = Array.isArray(record.caused_by)
      ? record.caused_by.flatMap((value) => {
        const parsed = asCount(value)
        return parsed === null ? [] : [parsed]
      })
      : []
    return [{
      id,
      tick: asCount(record.tick),
      kind: asString(record.kind) ?? 'kind not recorded',
      ruleId: asString(record.rule_id),
      actor: asCount(record.actor),
      organization: readOrganization(record),
      causedBy,
      raw: record,
    }]
  })
}

export interface EventFilters {
  readonly kinds: readonly string[]
  readonly ruleIds: readonly string[]
  readonly people: readonly number[]
  readonly organizations: readonly number[]
  readonly tickMin: number | null
  readonly tickMax: number | null
}

export const EMPTY_FILTERS: EventFilters = {
  kinds: [], ruleIds: [], people: [], organizations: [], tickMin: null, tickMax: null,
}

/** The options a filter UI may offer: only values the window actually records. */
export function readEventFilters(events: unknown): EventFilters & { readonly known: boolean } {
  const raw = readRawEvents(events)
  const ticks = raw.flatMap((event) => (event.tick === null ? [] : [event.tick]))
  return {
    kinds: [...new Set(raw.map((event) => event.kind))].sort(),
    ruleIds: [...new Set(raw.flatMap((event) => (event.ruleId === null ? [] : [event.ruleId])))].sort(),
    people: [...new Set(raw.flatMap((event) => (event.actor === null ? [] : [event.actor])))].sort((a, b) => a - b),
    organizations: [...new Set(raw.flatMap((event) => (event.organization === null ? [] : [event.organization])))].sort((a, b) => a - b),
    tickMin: ticks.length === 0 ? null : Math.min(...ticks),
    tickMax: ticks.length === 0 ? null : Math.max(...ticks),
    known: Array.isArray(events),
  }
}

export interface TimelineRow {
  readonly id: number
  readonly tick: number | null
  readonly kind: string
  readonly ruleId: string | null
  readonly actor: number | null
  readonly organization: number | null
  readonly causedBy: readonly number[]
  readonly summary: string
  readonly cursorTick: number | null
}

export interface EventTimeline {
  readonly rows: readonly TimelineRow[]
  readonly total: number
  readonly matching: number
  readonly known: boolean
  readonly complete: false
  readonly notes: readonly string[]
}

function matches(event: RawEvent, filters: EventFilters): boolean {
  if (filters.kinds.length > 0 && !filters.kinds.includes(event.kind)) return false
  if (filters.ruleIds.length > 0 && (event.ruleId === null || !filters.ruleIds.includes(event.ruleId))) return false
  if (filters.people.length > 0 && (event.actor === null || !filters.people.includes(event.actor))) return false
  if (filters.organizations.length > 0 &&
    (event.organization === null || !filters.organizations.includes(event.organization))) return false
  if (filters.tickMin !== null && (event.tick === null || event.tick < filters.tickMin)) return false
  if (filters.tickMax !== null && (event.tick === null || event.tick > filters.tickMax)) return false
  return true
}

function summarize(raw: Record<string, unknown>): string {
  const message = asString(raw.message)
  if (message !== null) return message
  const reason = asString(raw.reason_code)
  return reason ?? 'no recorded message'
}

/** Project the filtered timeline, ordered by tick then recorded id. */
export function readEventTimeline(events: unknown, filters: EventFilters = EMPTY_FILTERS): EventTimeline {
  const known = Array.isArray(events)
  const raw = readRawEvents(events)
  const rows = raw
    .filter((event) => matches(event, filters))
    .sort((left, right) => (left.tick ?? -1) - (right.tick ?? -1) || left.id - right.id)
    .map((event): TimelineRow => ({
      id: event.id,
      tick: event.tick,
      kind: event.kind,
      ruleId: event.ruleId,
      actor: event.actor,
      organization: event.organization,
      causedBy: event.causedBy,
      summary: summarize(event.raw),
      cursorTick: event.tick,
    }))
  return {
    rows,
    total: raw.length,
    matching: rows.length,
    known,
    complete: false,
    notes: known
      ? ['This is the recorded event window, not complete history. An empty result means nothing matching was returned.']
      : ['The snapshot returned no readable event list; the timeline is unknown rather than empty.'],
  }
}

export interface CausalNode {
  readonly event: RawEvent
  readonly depth: number
  readonly causes: readonly CausalNode[]
  /** True when this node repeats an id already on the walked path. */
  readonly cyclic: boolean
}

export interface CausalChain {
  readonly focus: RawEvent | null
  readonly causes: readonly CausalNode[]
  readonly consequences: readonly CausalNode[]
  /** Recorded ids cited by the focus that the window does not contain. */
  readonly missingCauses: readonly number[]
  readonly cycles: readonly number[]
  readonly truncated: boolean
  readonly depth: number
  readonly entities: { readonly people: readonly number[]; readonly organizations: readonly number[] }
  readonly notes: readonly string[]
}

function buildCauses(
  index: ReadonlyMap<number, RawEvent>,
  id: number,
  depth: number,
  path: ReadonlySet<number>,
  state: { truncated: boolean, cycles: number[], maxDepth: number, missing: number[] },
): CausalNode[] {
  const event = index.get(id)
  if (event === undefined) return []
  if (path.has(id)) {
    state.cycles.push(id)
    return [{ event, depth, causes: [], cyclic: true }]
  }
  if (depth >= CAUSAL_MAX_DEPTH) {
    state.truncated = true
    return []
  }
  state.maxDepth = Math.max(state.maxDepth, depth)
  const nextPath = new Set(path)
  nextPath.add(id)
  const causes = event.causedBy.flatMap((causeId) => {
    if (!index.has(causeId)) {
      state.missing.push(causeId)
      return []
    }
    return buildCauses(index, causeId, depth + 1, nextPath, state)
  })
  return [{ event, depth, causes, cyclic: false }]
}

function buildConsequences(
  index: ReadonlyMap<number, RawEvent>,
  id: number,
  depth: number,
  path: ReadonlySet<number>,
  state: { truncated: boolean, cycles: number[], maxDepth: number },
): CausalNode[] {
  if (depth >= CAUSAL_MAX_DEPTH) {
    state.truncated = true
    return []
  }
  if (path.has(id)) {
    state.cycles.push(id)
    return []
  }
  state.maxDepth = Math.max(state.maxDepth, depth)
  const nextPath = new Set(path)
  nextPath.add(id)
  const children = [...index.values()].filter((event) => event.causedBy.includes(id))
  return children.map((child) => ({
    event: child,
    depth,
    causes: buildConsequences(index, child.id, depth + 1, nextPath, state),
    cyclic: false,
  }))
}

function collectEntities(node: CausalNode, people: Set<number>, organizations: Set<number>): void {
  if (node.event.actor !== null) people.add(node.event.actor)
  if (node.event.organization !== null) organizations.add(node.event.organization)
  for (const cause of node.causes) collectEntities(cause, people, organizations)
}

export function walkCausalChain(events: unknown, focusId: number): CausalChain {
  const raw = readRawEvents(events)
  const index = new Map(raw.map((event) => [event.id, event] as const))
  const focus = index.get(focusId) ?? null
  if (focus === null) {
    return {
      focus: null, causes: [], consequences: [], missingCauses: [], cycles: [],
      truncated: false, depth: 0, entities: { people: [], organizations: [] },
      notes: [`Event ${focusId} is not in the returned window, so its recorded causes and consequences cannot be shown.`],
    }
  }

  const upState = { truncated: false, cycles: [] as number[], maxDepth: 0, missing: [] as number[] }
  const causes = focus.causedBy.flatMap((causeId) => {
    if (!index.has(causeId)) {
      upState.missing.push(causeId)
      return []
    }
    return buildCauses(index, causeId, 1, new Set(), upState)
  })
  const downState = { truncated: false, cycles: [] as number[], maxDepth: 0 }
  const consequences = buildConsequences(index, focusId, 1, new Set(), downState)

  const people = new Set<number>()
  const organizations = new Set<number>()
  if (focus.actor !== null) people.add(focus.actor)
  if (focus.organization !== null) organizations.add(focus.organization)
  for (const node of causes) collectEntities(node, people, organizations)
  for (const node of consequences) collectEntities(node, people, organizations)

  const notes: string[] = []
  if (upState.truncated || downState.truncated) {
    notes.push(`The chain was cut at the depth bound of ${CAUSAL_MAX_DEPTH}; deeper recorded links are not shown.`)
  }
  if (upState.cycles.length > 0 || downState.cycles.length > 0) {
    notes.push('The recorded cause links contain a cycle; it is marked instead of being followed again.')
  }
  if (upState.missing.length > 0) {
    notes.push('Some recorded causes lie outside the returned window; they are listed, not dropped.')
  }

  return {
    focus,
    causes,
    consequences,
    missingCauses: [...new Set(upState.missing)].sort((a, b) => a - b),
    cycles: [...new Set([...upState.cycles, ...downState.cycles])].sort((a, b) => a - b),
    truncated: upState.truncated || downState.truncated,
    depth: Math.max(upState.maxDepth, downState.maxDepth),
    entities: { people: [...people].sort((a, b) => a - b), organizations: [...organizations].sort((a, b) => a - b) },
    notes,
  }
}
