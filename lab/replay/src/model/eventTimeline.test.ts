import { describe, expect, it } from 'vitest'

import {
  CAUSAL_MAX_DEPTH,
  readEventFilters,
  readEventTimeline,
  walkCausalChain,
  type EventFilters,
} from './eventTimeline'

/**
 * Doc 09 §7: every critical event can be filtered by tick, organization, person,
 * type and `rule_id`, and clicking one shows the recorded `caused_by` chain
 * backwards plus the recorded consequences forwards. Every node in the graph
 * comes from a recorded event; nothing is inferred from correlation.
 */
const events = [
  { id: 1, tick: 3, kind: 'production_blocked', rule_id: 'schedule.production.v1',
    actor: null, inputs: { schedule: 'gen-fuel' }, caused_by: [], effects: [] },
  { id: 2, tick: 3, kind: 'journey_started', rule_id: 'movement.travel.v1',
    actor: 4, inputs: { route: 'r1' }, caused_by: [1], effects: [] },
  { id: 3, tick: 4, kind: 'journey_arrived', rule_id: 'movement.travel.v1',
    actor: 4, inputs: { route: 'r1' }, caused_by: [2], effects: [] },
  { id: 4, tick: 4, kind: 'command_accepted', rule_id: 'host.command.v1',
    actor: null, inputs: { command_id: 'fde-x' }, caused_by: [], effects: [] },
  { id: 5, tick: 5, kind: 'production_completed', rule_id: 'schedule.production.v1',
    actor: null, inputs: { schedule: 'gen-fuel', organization: 1 }, caused_by: [4], effects: [] },
]

describe('readEventFilters', () => {
  it('collects the recorded kinds, rules, people and organizations', () => {
    const filters = readEventFilters(events)
    expect(filters.kinds).toEqual([
      'command_accepted', 'journey_arrived', 'journey_started', 'production_blocked', 'production_completed',
    ])
    expect(filters.ruleIds).toEqual([
      'host.command.v1', 'movement.travel.v1', 'schedule.production.v1',
    ])
    expect(filters.people).toEqual([4])
    expect(filters.organizations).toEqual([1])
  })

  it('reads nothing from an unreadable event list', () => {
    const filters = readEventFilters(null)
    expect(filters.kinds).toEqual([])
    expect(filters.ruleIds).toEqual([])
    expect(filters.people).toEqual([])
    expect(filters.organizations).toEqual([])
    expect(filters.tickMin).toBeNull()
    expect(filters.tickMax).toBeNull()
  })
})

describe('readEventTimeline filtering', () => {
  const empty: EventFilters = {
    kinds: [], ruleIds: [], people: [], organizations: [], tickMin: null, tickMax: null,
  }
  const view = (selection: EventFilters = empty) => readEventTimeline(events, selection)

  it('returns every event in tick order by default', () => {
    const timeline = view()
    expect(timeline.rows.map((row) => row.id)).toEqual([1, 2, 3, 4, 5])
    expect(timeline.total).toBe(5)
    expect(timeline.matching).toBe(5)
  })

  it('filters by kind', () => {
    const timeline = view({ ...empty, kinds: ['production_blocked'] })
    expect(timeline.rows.map((row) => row.id)).toEqual([1])
  })

  it('filters by rule id', () => {
    const timeline = view({ ...empty, ruleIds: ['movement.travel.v1'] })
    expect(timeline.rows.map((row) => row.id)).toEqual([2, 3])
  })

  it('filters by person, using only the recorded actor', () => {
    expect(view({ ...empty, people: [4] }).rows.map((row) => row.id)).toEqual([2, 3])
    expect(view({ ...empty, people: [99] }).rows).toHaveLength(0)
  })

  it('filters by organization from the recorded inputs', () => {
    expect(view({ ...empty, organizations: [1] }).rows.map((row) => row.id)).toEqual([5])
  })

  it('filters by an inclusive tick range', () => {
    expect(view({ ...empty, tickMin: 3, tickMax: 3 }).rows.map((row) => row.id)).toEqual([1, 2])
    expect(view({ ...empty, tickMin: 4, tickMax: null }).rows.map((row) => row.id)).toEqual([3, 4, 5])
    expect(view({ ...empty, tickMax: 3 }).rows.map((row) => row.id)).toEqual([1, 2])
  })

  it('combines filters conjunctively', () => {
    const timeline = view({ ...empty, ruleIds: ['movement.travel.v1'], tickMin: 4, tickMax: null })
    expect(timeline.rows.map((row) => row.id)).toEqual([3])
  })

  it('reports matching against the returned window, never claiming complete history', () => {
    const timeline = view({ ...empty, kinds: ['journey_started'] })
    expect(timeline.matching).toBe(1)
    expect(timeline.total).toBe(5)
    expect(timeline.complete).toBe(false)
  })

  it('marks an empty filter result as recorded none, not as an unknown world', () => {
    const timeline = view({ ...empty, kinds: ['nonsense'] })
    expect(timeline.rows).toHaveLength(0)
    expect(timeline.known).toBe(true)
  })

  it('marks an unreadable event list as unknown', () => {
    const timeline = readEventTimeline(null, empty)
    expect(timeline.known).toBe(false)
    expect(timeline.notes.length).toBeGreaterThan(0)
  })
})

describe('walkCausalChain', () => {
  it('walks recorded causes backwards and recorded consequences forwards', () => {
    const chain = walkCausalChain(events, 3)
    expect(chain.focus?.id).toBe(3)
    expect(chain.causes.map((node) => node.event.id)).toEqual([2])
    expect(chain.causes[0]!.causes.map((node) => node.event.id)).toEqual([1])
    expect(chain.consequences).toHaveLength(0)
  })

  it('finds consequences recorded by other events citing the focus', () => {
    const chain = walkCausalChain(events, 4)
    expect(chain.consequences.map((node) => node.event.id)).toEqual([5])
  })

  it('reports a cause that lies outside the returned window instead of dropping it', () => {
    const windowed = [events[2]!]
    const chain = walkCausalChain(windowed, 3)
    expect(chain.missingCauses).toEqual([2])
  })

  it('reports an absent focus event honestly', () => {
    const chain = walkCausalChain(events, 999)
    expect(chain.focus).toBeNull()
    expect(chain.notes.some((note) => note.includes('not in the returned window'))).toBe(true)
  })

  it('never loops forever on a cyclic caused_by graph', () => {
    const cyclic = [
      { id: 10, tick: 1, kind: 'a', rule_id: 'r', actor: null, inputs: {}, caused_by: [12], effects: [] },
      { id: 11, tick: 2, kind: 'b', rule_id: 'r', actor: null, inputs: {}, caused_by: [10], effects: [] },
      { id: 12, tick: 3, kind: 'c', rule_id: 'r', actor: null, inputs: {}, caused_by: [11], effects: [] },
    ]
    const chain = walkCausalChain(cyclic, 10)
    expect(chain.focus?.id).toBe(10)
    expect(chain.cycles.length).toBeGreaterThan(0)
  })

  it('stops at the documented depth bound', () => {
    const deep = Array.from({ length: CAUSAL_MAX_DEPTH + 5 }, (_, index) => ({
      id: index + 1, tick: index, kind: 'chain', rule_id: 'r', actor: null, inputs: {},
      caused_by: index === 0 ? [] : [index], effects: [],
    }))
    const chain = walkCausalChain(deep, deep.length)
    expect(chain.truncated).toBe(true)
    expect(chain.depth).toBeLessThanOrEqual(CAUSAL_MAX_DEPTH)
  })

  it('names the entities an event involves for selection', () => {
    // Event 5 records organization 1; event 4 in its cause chain records no actor.
    expect(walkCausalChain(events, 5).entities).toEqual({ people: [], organizations: [1] })
    // Event 2 records actor 4 and cites event 1.
    expect(walkCausalChain(events, 2).entities).toEqual({ people: [4], organizations: [] })
    // The consequence walk from event 2 reaches event 3, whose actor is also 4.
    expect(walkCausalChain(events, 1).entities).toEqual({ people: [4], organizations: [] })
  })

  it('collects the focus entities themselves, not only its causes', () => {
    const withActor = [{ id: 7, tick: 1, kind: 'k', rule_id: 'r', actor: 9, inputs: {}, caused_by: [], effects: [] }]
    expect(walkCausalChain(withActor, 7).entities).toEqual({ people: [9], organizations: [] })
  })
})
