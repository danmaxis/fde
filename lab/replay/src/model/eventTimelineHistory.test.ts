import { describe, expect, it, vi } from 'vitest'

import { LiveClient } from './liveClient'
import {
  EVENT_HISTORY_LIMIT,
  eventQueryString,
  fetchTickEvents,
  initialCausalExtra,
  initialOlderHistory,
  initialPersonHistory,
  initialTickEvents,
  loadCausesFor,
  loadOlderEvents,
  loadPersonHistory,
  mergeEvents,
  oldestEventId,
  parseCauses,
  parseEventPage,
  type EventPage,
  type EventQuery,
  type HistoryResult,
} from './eventTimelineHistory'

/**
 * Doc 08 §6 / doc 09 §6–§7 through the live transport: the snapshot carries a
 * bounded presentation window, so older ticks and a person's history are read
 * from `GET /api/v1/events` and the causal chain from
 * `GET /api/v1/events/{id}/causes`. Every read is a GET, and a failed read is a
 * known failure — never an empty history.
 */
const page = {
  schema_version: 1, instance_id: 'epoch-a', state_version: 9, tick: 14,
  events: [
    { id: 104, tick: 6, kind: 'needs_advanced', actor: 3, caused_by: [96], rule_id: 'people.needs.v1' },
    { id: 105, tick: 6, kind: 'decision', actor: 3, caused_by: [104], rule_id: 'people.bound_decision.v1' },
  ],
  next_after: 105, total_matching: 360,
}

const chain = {
  schema_version: 1, instance_id: 'epoch-a', state_version: 9, tick: 14,
  focus: { id: 105, tick: 6, kind: 'decision', caused_by: [104] },
  causes: [96, 104], consequences: [],
  events: [{ id: 96 }, { id: 104 }, { id: 105 }], depth: 12, truncated: false,
}

describe('eventQueryString', () => {
  it('names the server parameters exactly and omits absent filters', () => {
    expect(eventQueryString({})).toBe('?limit=100')
    expect(eventQueryString({ fromTick: 3, toTick: 3, actor: 4, rule: 'people.needs.v1',
      after: 7, before: 9, limit: 25 }))
      .toBe('?from_tick=3&to_tick=3&actor=4&rule=people.needs.v1&after=7&before=9&limit=25')
  })

  it('percent-encodes a rule id instead of inventing a parameter', () => {
    expect(eventQueryString({ rule: 'a b+c' })).toBe('?rule=a%20b%2Bc&limit=100')
  })

  it('refuses locally invalid values before any request', () => {
    const invalid: EventQuery[] = [
      { limit: 0 }, { limit: EVENT_HISTORY_LIMIT + 1 }, { limit: 1.5 },
      { fromTick: -1 }, { toTick: 1.5 }, { actor: -2 }, { rule: '  ' },
      { after: -1 }, { before: Number.MAX_SAFE_INTEGER + 1 },
    ]
    for (const query of invalid) expect(() => eventQueryString(query), JSON.stringify(query)).toThrow()
  })
})

describe('parseEventPage', () => {
  it('accepts the documented page and keeps the runtime records as recorded', () => {
    const parsed = parseEventPage(page)
    expect(parsed.ok).toBe(true)
    if (!parsed.ok) return
    expect(parsed.value.events).toEqual(page.events)
    expect(parsed.value.nextAfter).toBe(105)
    expect(parsed.value.totalMatching).toBe(360)
    expect(parsed.value.instanceId).toBe('epoch-a')
  })

  it('treats an empty page as a known empty list', () => {
    const parsed = parseEventPage({ ...page, events: [], next_after: null, total_matching: 0 })
    expect(parsed.ok && parsed.value.events).toEqual([])
  })

  it('refuses a malformed page instead of reporting an empty history', () => {
    for (const broken of [
      { ...page, schema_version: 2 },
      { ...page, instance_id: '' },
      { ...page, state_version: -1 },
      { ...page, events: 'none' },
      { ...page, next_after: 1.5 },
      { ...page, total_matching: null },
      null,
    ]) {
      expect(parseEventPage(broken).ok, JSON.stringify(broken)).toBe(false)
    }
  })
})

describe('parseCauses', () => {
  it('accepts the recorded neighbourhood', () => {
    const parsed = parseCauses(chain)
    expect(parsed.ok).toBe(true)
    if (!parsed.ok) return
    expect(parsed.value.focusId).toBe(105)
    expect(parsed.value.causes).toEqual([96, 104])
    expect(parsed.value.events).toEqual(chain.events)
    expect(parsed.value.depth).toBe(12)
    expect(parsed.value.truncated).toBe(false)
  })

  it('refuses a chain whose focus is not readable', () => {
    expect(parseCauses({ ...chain, focus: null }).ok).toBe(false)
    expect(parseCauses({ ...chain, causes: [1, 'x'] }).ok).toBe(false)
    expect(parseCauses({ ...chain, truncated: 'no' }).ok).toBe(false)
  })
})

describe('mergeEvents', () => {
  it('deduplicates by recorded id and keeps ascending order', () => {
    const merged = mergeEvents([chain.events[1]], [page.events[1], page.events[0]], [{ no: 'id' }])
    expect(merged.map((event) => (event as { id: number }).id)).toEqual([104, 105])
    expect(oldestEventId(merged)).toBe(104)
    expect(oldestEventId([])).toBeNull()
  })
})

describe('fetchTickEvents', () => {
  const okPage = (body: unknown) => {
    const parsed = parseEventPage(body)
    if (!parsed.ok) throw new Error(parsed.error)
    return { ok: true as const, value: parsed.value }
  }

  it('pages the tick through next_after', async () => {
    const fetcher = vi.fn(async (query: EventQuery) => (query.after === undefined
      ? okPage(page)
      : okPage({ ...page, events: [{ id: 106, tick: 6, kind: 'decision', actor: 3 }],
        next_after: null, total_matching: 3 })))
    const tick = await fetchTickEvents(fetcher, 6)
    expect(tick.status).toBe('ready')
    expect(tick.tick).toBe(6)
    expect(tick.events.map((event) => (event as { id: number }).id)).toEqual([104, 105, 106])
    expect(tick.truncated).toBe(false)
    expect(fetcher.mock.calls[0]?.[0]).toMatchObject({ fromTick: 6, toTick: 6 })
    expect(fetcher.mock.calls[1]?.[0]).toMatchObject({ fromTick: 6, toTick: 6, after: 105 })
  })

  it('stops at the page cap and says the tick is only partly loaded', async () => {
    const fetcher = vi.fn(async () => okPage(page))
    const tick = await fetchTickEvents(fetcher, 6, 2)
    expect(tick.status).toBe('ready')
    expect(tick.truncated).toBe(true)
    expect(fetcher).toHaveBeenCalledTimes(2)
  })

  it('keeps a failed read a failure, not an empty tick', async () => {
    const fetcher = vi.fn(async () => ({ ok: false as const, error: 'History HTTP 500' }))
    const tick = await fetchTickEvents(fetcher, 6)
    expect(tick.status).toBe('failed')
    expect(tick.events).toEqual([])
    expect(tick.error).toContain('500')
    expect(initialTickEvents().status).toBe('idle')
  })
})

describe('LiveClient history reads', () => {
  const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status })

  it('reads events and causes with GET only and never gates controls', async () => {
    const fetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(json(page))
      .mockResolvedValueOnce(json(chain))
    const client = new LiveClient({ fetch: fetcher })
    const events = await client.events({ actor: 3, before: 300, limit: 50 })
    expect(events.ok).toBe(true)
    const [url, init] = fetcher.mock.calls[0] ?? []
    expect(String(url)).toBe('/api/v1/events?actor=3&before=300&limit=50')
    expect(init?.method).toBeUndefined()
    expect(init?.cache).toBe('no-store')

    const causes = await client.causes(105, 6)
    expect(causes.ok).toBe(true)
    expect(String(fetcher.mock.calls[1]?.[0])).toBe('/api/v1/events/105/causes?depth=6')
    // A read-only history read leaves the control gate and error untouched.
    expect(client.error).toBeNull()
    expect(client.pending).toBe(false)
    expect(client.connected).toBe(false)
    client.dispose()
  })

  it('reports a failed history read without claiming an empty history', async () => {
    const fetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(json({ error: { code: 'EVENT_HISTORY_UNAVAILABLE' } }, 501))
      .mockRejectedValueOnce(new Error('network down'))
    const client = new LiveClient({ fetch: fetcher })
    const unavailable = await client.events()
    expect(unavailable.ok).toBe(false)
    if (!unavailable.ok) expect(unavailable.error).toContain('501')
    const broken = await client.causes(1)
    expect(broken.ok).toBe(false)
    if (!broken.ok) expect(broken.error).toContain('network down')
    expect(client.error).toBeNull()
    client.dispose()
  })
})

const okPage = (body: unknown): HistoryResult<EventPage> => {
  const parsed = parseEventPage(body)
  if (!parsed.ok) throw new Error(parsed.error)
  return { ok: true, value: parsed.value }
}

describe('loadOlderEvents', () => {
  const older = (ids: readonly number[], total = 40, nextAfter: number | null = null) => okPage({
    ...page,
    events: ids.map((id) => ({ id, tick: 2, kind: 'decision' })),
    next_after: nextAfter,
    total_matching: total,
  })

  it('starts at the window boundary and then pages before the oldest loaded id', async () => {
    const fetcher = vi.fn(async (_query: EventQuery) => older([100, 101], 40, 101))
    const first = await loadOlderEvents(fetcher, initialOlderHistory(), 104, 2)
    expect(fetcher.mock.calls[0]?.[0]).toEqual({ before: 104, limit: 2 })
    expect(first.status).toBe('idle')
    expect(first.events.map((event) => (event as { id: number }).id)).toEqual([100, 101])
    expect(first.total).toBe(40)
    expect(first.exhausted).toBe(false)

    const second = await loadOlderEvents(fetcher, first, 104, 2)
    expect(fetcher.mock.calls[1]?.[0]).toEqual({ before: 100, limit: 2 })
    expect(second.total).toBe(40)
  })

  it('reports exhaustion when the server returns nothing older', async () => {
    const fetcher = vi.fn(async () => older([], 3))
    const state = await loadOlderEvents(fetcher, initialOlderHistory(), 104)
    expect(state.exhausted).toBe(true)
    expect(state.events).toEqual([])
  })

  it('keeps a failed read visible instead of pretending nothing is older', async () => {
    const fetcher = vi.fn(async () => ({ ok: false as const, error: 'History HTTP 400: INVALID_EVENT_QUERY' }))
    const state = await loadOlderEvents(fetcher, initialOlderHistory(), 104)
    expect(state.status).toBe('failed')
    expect(state.error).toContain('INVALID_EVENT_QUERY')
    expect(state.exhausted).toBe(false)
  })

  it('refuses to guess a boundary the window does not record', async () => {
    const fetcher = vi.fn(async () => older([], 0))
    const state = await loadOlderEvents(fetcher, initialOlderHistory(), null)
    expect(fetcher).not.toHaveBeenCalled()
    expect(state.status).toBe('failed')
    expect(state.error).toContain('no event id')
  })
})

describe('loadPersonHistory', () => {
  const personPage = (ids: readonly number[], total = 30) => okPage({
    ...page,
    events: ids.map((id) => ({ id, tick: 2, kind: 'decision', actor: 3 })),
    next_after: ids[ids.length - 1] ?? null,
    total_matching: total,
  })

  it('reads the newest page first, then pages backwards by actor', async () => {
    const fetcher = vi.fn(async (_query: EventQuery) => personPage([90, 91], 30))
    const first = await loadPersonHistory(fetcher, 3, 106, initialPersonHistory(), 2)
    expect(fetcher.mock.calls[0]?.[0]).toEqual({ actor: 3, before: 106, limit: 2 })
    expect(first.personId).toBe(3)
    expect(first.total).toBe(30)
    expect(first.exhausted).toBe(false)

    const second = await loadPersonHistory(fetcher, 3, 106, first, 2)
    expect(fetcher.mock.calls[1]?.[0]).toEqual({ actor: 3, before: 90, limit: 2 })
    expect(second.events.map((event) => (event as { id: number }).id)).toEqual([90, 91])
  })

  it('starts over when the selected person changes', async () => {
    const fetcher = vi.fn(async (_query: EventQuery) => personPage([7], 1))
    const previous = { ...initialPersonHistory(3), events: [{ id: 90 }], total: 30 }
    const next = await loadPersonHistory(fetcher, 5, 106, previous, 2)
    expect(fetcher.mock.calls[0]?.[0]).toEqual({ actor: 5, before: 106, limit: 2 })
    expect(next.personId).toBe(5)
    expect(next.events.map((event) => (event as { id: number }).id)).toEqual([7])
    expect(next.total).toBe(1)
  })

  it('keeps a failed read a failure, not an empty person history', async () => {
    const fetcher = vi.fn(async () => ({ ok: false as const, error: 'network down' }))
    const state = await loadPersonHistory(fetcher, 3, 106)
    expect(state.status).toBe('failed')
    expect(state.error).toContain('network down')
    expect(state.events).toEqual([])
  })
})

describe('loadCausesFor', () => {
  it('returns the recorded chain outside the window', async () => {
    const parsed = parseCauses(chain)
    if (!parsed.ok) throw new Error(parsed.error)
    const fetcher = vi.fn(async () => ({ ok: true as const, value: parsed.value }))
    const state = await loadCausesFor(fetcher, 105)
    expect(state.status).toBe('idle')
    expect(state.events.map((event) => (event as { id: number }).id)).toEqual([96, 104, 105])
    expect(state.error).toBeNull()
    expect(initialCausalExtra().events).toEqual([])
  })

  it('says the chain could not be read instead of dropping it', async () => {
    const fetcher = vi.fn(async () => ({ ok: false as const, error: 'History HTTP 404: EVENT_NOT_FOUND' }))
    const state = await loadCausesFor(fetcher, 999)
    expect(state.status).toBe('failed')
    expect(state.error).toContain('EVENT_NOT_FOUND')
  })
})
