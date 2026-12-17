import { describe, expect, it, vi } from 'vitest'

import {
  LAB_KINDS, contractPayload, injectPayload, isLabKind, isConfigurationCommandKind, justicePayload,
  parseContractInput, parseJusticeInput, parseRouteObservation, resolveHostCommands, routePayload,
  collectorStancePayload, destroyLocationPayload, fleeServitudePayload, leaveServitudePayload, loseCourtRecordsPayload, plantAgentPayload,
  loseRecordsPayload, robPayload,
  startTravelPayload, statusPayload, summarizeHostPayload, validateHostPayload,
} from './hostCommands'
import { LiveClient } from './liveClient'
import { parseWholeUnits } from './quantity'

function snapshot(version = 0, instance = 'epoch-a') {
  return {
    schema_version: 1, instance_id: instance, state_version: version, tick: version,
    state_hash: 'actual-hash', seed: 42, running: false, speed_ticks_per_second: 1,
    scenario: { id: 'lab', title: 'Laboratory' },
    world: { schema_version: 12, tick: version, people: {}, economy: {} }, events: [],
    profiler: {
      schema_version: 1, enabled: false, capacity: 256, process_metrics: false,
      retained: 0, dropped: 0, diagnostics: { evicted: 0, invalid_phase_names: 0,
        phase_limit: 0, stale_spans: 0, elapsed_clamped: 0, process_failures: 0 },
      timings_inclusive: true, phases: {}, samples: [], process: null,
    },
  }
}

const respond = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status })

/** Exact `core::world::movement::RouteObservation` wire shape. */
function route(overrides: Record<string, unknown> = {}): any {
  return {
    input_id: 'route-open', route_id: 'R1', from: 1, to: 2, path: [1, 2], duration: 2,
    costs: [{ resource: 3, amount: 5000 }], fees: [{ payer_resource: 1, amount: 100, recipient: 2 }],
    status: 'open', schema_version: 1, observed_at: 1, expires_at: 10,
    source: 'host', proof: 'observed:R1', ...overrides,
  }
}
/** Exact `core::economy::RouteSummary` wire shape. */
function routeSummary(overrides: Record<string, unknown> = {}): any {
  return { locations: [1, 2], duration: 2, capacity: 5000, risk: 0, maximum_accepted_risk: 0, ...overrides }
}
/** Exact `core::world::logistics::RouteEvidence` wire shape. */
function routeEvidence(overrides: Record<string, unknown> = {}): any {
  return { route: routeSummary(), claims: [], availability: 'open', expires_at: 10, ...overrides }
}
/** Exact `core::world::contracts::ContractInput` create_remote wire shape. */
function createRemote(overrides: Record<string, unknown> = {}): any {
  return {
    input_id: 'remote-create', observed_at: 0, source: 'host', proof: 'authorized:remote',
    command: {
      kind: 'create_remote', customer_by: { kind: 'organization', id: 2 }, provider_by: { kind: 'organization', id: 1 },
      customer: 2, provider: 1, escrow: 3, resource: 5, payment_resource: 1,
      quantity_per_period: 1000, wage_per_period: 500, period_ticks: 4, evidence: routeEvidence(),
    },
    ...overrides,
  }
}
/** Exact `ContractInput` dispatch_period wire shape. */
function dispatchPeriod(overrides: Record<string, unknown> = {}): any {
  return {
    input_id: 'remote-dispatch', observed_at: 0, source: 'host', proof: 'authorized:dispatch',
    command: { kind: 'dispatch_period', contract: 1, evidence: routeEvidence() }, ...overrides,
  }
}
const envelope = (id: string, version = 0, instance = 'epoch-a') =>
  `"schema_version":1,"request_id":"${id}","expected_instance_id":"${instance}","expected_state_version":${version}`

function withEvents(version: number, events: unknown[]) {
  return { ...snapshot(version), events }
}
const accepted = (id: number, commandId: string) => ({
  id, kind: 'command_accepted', tick: 0, caused_by: [], effects: [], reason_code: 'accepted',
  message: 'Queued, not yet applied', inputs: { command_id: commandId },
})
const applied = (id: number, cause: number) => ({
  id, kind: 'command_applied', tick: 1, caused_by: [cause], effects: [], reason_code: 'applied',
  message: 'Applied typed input', inputs: {},
})
const rejected = (id: number, cause: number) => ({
  id, kind: 'command_rejected', tick: 1, caused_by: [cause], effects: [], reason_code: 'domain_rejected',
  message: 'Rejected without domain mutation: unknown account', inputs: {},
})

async function ready(...next: Response[]) {
  const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(respond(snapshot()))
  for (const response of next) fetcher.mockResolvedValueOnce(response)
  const client = new LiveClient({ fetch: fetcher, requestId: () => 'r1' })
  await client.refresh()
  return { client, fetcher }
}
const postBody = (fetcher: ReturnType<typeof vi.fn<typeof fetch>>, index = 1) =>
  String(fetcher.mock.calls[index]?.[1]?.body)

describe('host command wire format', () => {
  it('sends the protocol-doc bodies with exactly the documented key names', async () => {
    const { client, fetcher } = await ready(respond(snapshot(1)), respond(snapshot(2)), respond(snapshot(3)))
    await client.command(injectPayload({ account: 1, resource: 3, amount: 5000, cause: 'host fuel resupply' }))
    expect(fetcher.mock.calls[1]?.[0]).toBe('/api/v1/simulation/command')
    expect(postBody(fetcher)).toBe(`{${envelope('r1')},"payload":{"kind":"inject","account":1,"resource":3,"amount":5000,"cause":"host fuel resupply"}}`)
    await client.command(statusPayload({ inputId: 'release', subject: 1, observedAt: 12, change: 'released' }))
    expect(postBody(fetcher, 2)).toBe(`{${envelope('r1', 1)},"payload":{"kind":"status","observation":{"input_id":"release","subject":1,"observed_at":12,"change":"released","source":"host","proof":"confirmed:release"}}}`)
    const input = { input_id: 'custody-exec', observed_at: 10, source: 'host', proof: 'confirmed:custody-exec', due: 12,
      command: { kind: 'execute_order', order_id: 1, target: 1, action: 'custody', executor: 3, confirmation: 'confirmed' } }
    await client.command(justicePayload(input))
    expect(postBody(fetcher, 3)).toBe(`{${envelope('r1', 2)},"payload":{"kind":"justice","input":${JSON.stringify(input)}}}`)
    client.dispose()
  })

  it('adds kind to reset only when chosen and refuses unknown kinds before any POST', async () => {
    const { client, fetcher } = await ready(respond(snapshot(0, 'e2')), respond(snapshot(0, 'e3')))
    await expect(client.act('reset', { seed: 1, kind: 'bogus' })).rejects.toThrow('kind')
    await expect(client.act('step', { ticks: 1, kind: 'fde15' })).rejects.toThrow()
    expect(fetcher).toHaveBeenCalledTimes(1)
    await client.act('reset', { seed: 7, population: 8, kind: 'fde15' })
    expect(postBody(fetcher)).toBe(`{${envelope('r1')},"seed":7,"population":8,"kind":"fde15"}`)
    await client.act('reset', { seed: 7 })
    expect(postBody(fetcher, 2)).not.toContain('kind')
    client.dispose()
  })

  it('advertises the exact daily_life spelling and forwards it unchanged', async () => {
    expect(LAB_KINDS).toContain('daily_life')
    expect(isLabKind('daily_life')).toBe(true)
    expect(isLabKind('daily-life')).toBe(false)
    expect(isLabKind('Daily_Life')).toBe(false)

    const { client, fetcher } = await ready(respond(snapshot(0, 'e4')), respond(snapshot(0, 'e5')))
    await client.act('reset', { seed: 11, population: 30, kind: 'daily_life' })
    expect(postBody(fetcher)).toBe(`{${envelope('r1')},"seed":11,"population":30,"kind":"daily_life"}`)
    client.dispose()
  })

  it('refuses a malformed payload before any POST', async () => {
    const { client, fetcher } = await ready()
    for (const payload of [
      { kind: 'transfer' }, { kind: 'inject', account: 1, resource: 3, amount: 1.5, cause: 'x' },
      { kind: 'inject', account: 1, resource: 3, amount: -1, cause: 'x' }, { kind: 'justice', input: [] },
      { kind: 'status', observation: { change: 'imprisoned' } },
      { kind: 'route', observation: route({ from: 1.5 }) },
      { kind: 'start_travel', actor: -1, route_id: 'R1' },
      { kind: 'start_travel', actor: 1, route_id: '   ' },
      { kind: 'contract', input: createRemote({ command: { kind: 'create_local' } }) },
      { kind: 'contract', input: dispatchPeriod({ command: { kind: 'arrive', shipment: 1 } }) },
      { kind: 'contract', input: createRemote({ command: { ...createRemote().command, evidence: { route: { locations: [1] } } } }) },
    ]) await expect(client.command(payload as never)).rejects.toThrow()
    expect(fetcher).toHaveBeenCalledTimes(1)
    client.dispose()
  })

  it('sends only the route, travel, and two supported remote-contract command shapes', async () => {
    const { client, fetcher } = await ready(respond(snapshot(1)), respond(snapshot(2)), respond(snapshot(3)), respond(snapshot(4)))
    const observation = route()
    const create = createRemote()
    const dispatch = dispatchPeriod()
    await client.command(routePayload(observation))
    await client.command(startTravelPayload({ actor: 1, routeId: 'R1' }))
    await client.command(contractPayload(create))
    await client.command(contractPayload(dispatch))
    expect(fetcher.mock.calls.slice(1).map((call) => JSON.parse(String(call[1]?.body)).payload.kind))
      .toEqual(['route', 'start_travel', 'contract', 'contract'])
    expect(JSON.parse(postBody(fetcher, 1)).payload).toEqual({ kind: 'route', observation })
    expect(JSON.parse(postBody(fetcher, 2)).payload).toEqual({ kind: 'start_travel', actor: 1, route_id: 'R1' })
    expect(JSON.parse(postBody(fetcher, 3)).payload.input.command.kind).toBe('create_remote')
    expect(JSON.parse(postBody(fetcher, 3)).payload.input.command.evidence).toEqual(create.command.evidence)
    expect(JSON.parse(postBody(fetcher, 4)).payload.input.command.kind).toBe('dispatch_period')
    client.dispose()
  })

  it('parses route and remote contract editors using the core serde shapes', () => {
    expect(parseRouteObservation(JSON.stringify(route())).ok).toBe(true)
    for (const malformed of [
      route({ from: 2, path: [2, 2] }),
      route({ from: 1, to: 1, path: [1, 1] }),
      route({ from: 1, path: [2, 1] }),
      route({ path: [1, 1, 2] }),
      route({ status: 'closed' }),
      route({ schema_version: 2 }),
      route({ expires_at: 0, observed_at: 1 }),
      route({ duration: 0 }),
      route({ costs: [{ resource: 3, amount: 0 }] }),
      route({ costs: [{ resource: 3, amount: 1.5 }] }),
      route({ fees: [{ payer_resource: 1, amount: 1.5, recipient: 2 }] }),
      route({ from: 1.5 }),
    ]) expect(parseRouteObservation(JSON.stringify(malformed)).ok).toBe(false)
    expect(parseRouteObservation('{"route_id":"R","from":1.5}').ok).toBe(false)

    expect(parseContractInput(JSON.stringify(createRemote())).ok).toBe(true)
    expect(parseContractInput(JSON.stringify(dispatchPeriod())).ok).toBe(true)
    expect(parseContractInput(JSON.stringify(createRemote({
      command: { ...createRemote().command, quantity_per_period: 1.5 },
    }))).ok).toBe(false)
    expect(parseContractInput(JSON.stringify(createRemote({
      command: { ...createRemote().command, quantity_per_period: 0 },
    }))).ok).toBe(false)
    expect(parseContractInput(JSON.stringify(createRemote({
      command: { ...createRemote().command, customer_by: { kind: 'organization' } },
    }))).ok).toBe(false)
    expect(parseContractInput(JSON.stringify(createRemote({
      command: { ...createRemote().command, evidence: { ...routeEvidence(), route: { ...routeSummary(), capacity: 999 } } },
    }))).ok).toBe(false)
    expect(parseContractInput(JSON.stringify(createRemote({
      command: { ...createRemote().command, evidence: { ...routeEvidence(), route: { ...routeSummary(), locations: [1] } } },
    }))).ok).toBe(false)
    expect(parseContractInput(JSON.stringify(dispatchPeriod({
      command: { kind: 'dispatch_period', contract: 1 },
    }))).ok).toBe(false)
    for (const kind of ['settle_local_period', 'arrive', 'cancel', 'create_local', 'dispatch'])
      expect(parseContractInput(JSON.stringify({ input_id: 'c', observed_at: 1, source: 'host', proof: 'p', command: { kind } })).ok).toBe(false)
  })
})

describe('host command refusal', () => {
  it.each([
    [400, 'INVALID_CONTROL', 'unsupported payload kind'],
    [409, 'REQUEST_ID_CONFLICT', 'request id reused'],
    [413, 'BODY_TOO_LARGE', 'body exceeds 64 KiB'],
    [422, 'RUNTIME_INVALID_SCENARIO', 'runtime refused'],
  ])('%i shows the server code and message and mutates nothing', async (status, code, message) => {
    const { client, fetcher } = await ready(respond({ error: { code, message } }, status), respond(snapshot()))
    const before = client.snapshot
    await client.command(injectPayload({ account: 1, resource: 3, amount: 1, cause: 'c' }))
    expect(client.error).toBe(`${code}: ${message}`)
    expect(client.snapshot).toEqual(before) // a 409 resnapshots to equal content
    if (status !== 409) expect(client.snapshot).toBe(before)
    expect(client.commands).toEqual([])
    expect(client.pending).toBe(false)
    const posts = fetcher.mock.calls.filter(([, init]) => init?.method === 'POST')
    expect(posts).toHaveLength(1) // never retried automatically
    if (status === 409) expect(fetcher.mock.calls[2]?.[0]).toBe('/api/v1/simulation/state') // resnapshot
    else expect(fetcher).toHaveBeenCalledTimes(2)
    client.dispose()
  })

  it('reports a non-JSON refusal by status without throwing', async () => {
    const { client } = await ready(new Response('too big', { status: 413 }))
    await client.command(injectPayload({ account: 1, resource: 3, amount: 1, cause: 'c' }))
    expect(client.error).toBe('Control HTTP 413')
    expect(client.commands).toEqual([])
    client.dispose()
  })
})

describe('acceptance is not execution', () => {
  it('records an accepted command as accepted, then applied or rejected from the audit events', async () => {
    const queued = withEvents(1, [accepted(7, 'r1')])
    const { client } = await ready(respond(queued))
    await client.command(injectPayload({ account: 1, resource: 3, amount: 5000, cause: 'host fuel resupply' }))
    expect(client.commands).toHaveLength(1)
    const [pending] = resolveHostCommands(client.commands, queued.events as never)
    expect(pending?.state).toBe('accepted')
    expect(pending?.detail).toBe('Queued, not yet applied')
    expect(pending?.summary).toContain('resupply')

    const done = [accepted(7, 'r1'), applied(8, 7)]
    expect(resolveHostCommands(client.commands, done as never)[0]?.state).toBe('applied')
    const refused = resolveHostCommands(client.commands, [accepted(7, 'r1'), rejected(8, 7)] as never)[0]
    expect(refused?.state).toBe('rejected')
    expect(refused?.reason).toBe('domain_rejected')
    expect(refused?.detail).toContain('unknown account')
    // An applied event citing a different acceptance does not resolve this command.
    expect(resolveHostCommands(client.commands, [accepted(7, 'r1'), applied(9, 99)] as never)[0]?.state).toBe('accepted')
    client.dispose()
  })

  it('does not resolve a command whose acceptance is outside the returned event window', () => {
    const [view] = resolveHostCommands([{ requestId: 'gone', kind: 'inject', summary: 's' }], [applied(8, 7)] as never)
    expect(view?.state).toBe('accepted')
  })
})

describe('input helpers', () => {
  it('summarizes route, travel and contract requests without predicting outcomes', () => {
    expect(summarizeHostPayload(routePayload(route()))).toBe('route observation R1 1→2 (open)')
    expect(summarizeHostPayload(startTravelPayload({ actor: 3, routeId: 'R1' }))).toBe('start travel person 3 on route R1')
    expect(summarizeHostPayload(contractPayload(createRemote()))).toBe('contract create_remote (remote-create) customer 2 ← provider 1')
    expect(summarizeHostPayload(contractPayload(dispatchPeriod()))).toBe('contract dispatch_period (remote-dispatch) contract 1')
  })

  it('validates justice JSON for shape only', () => {
    expect(parseJusticeInput('{"input_id":"a","command":{"kind":"enqueue_case"}}')).toMatchObject({ ok: true })
    for (const text of ['', 'not json', '[]', '{}', '{"command":{}}', '{"command":{"kind":3}}', 'null'])
      expect(parseJusticeInput(text).ok).toBe(false)
  })

  it('scales whole-unit text to an exact integer without floating point', () => {
    expect(parseWholeUnits('5', 1000)).toBe(5000)
    expect(parseWholeUnits('0.001', 1000)).toBe(1)
    expect(parseWholeUnits('12.5', 1000)).toBe(12500)
    for (const text of ['', '-1', '1.0005', 'abc', '1e3', ' 2', '9007199254741'])
      expect(parseWholeUnits(text, 1000)).toBeNull()
  })
})

describe('audited configuration revisions', () => {
  const revisions = [
    { kind: 'set_travel_policy', revision: 1, policy: { version: 1, urgency_threshold: 30 } },
    { kind: 'set_planner', revision: 2, config: { version: 1, period_ticks: 4 } },
    { kind: 'set_prices', revision: 3, config: { version: 1, period_ticks: 4 } },
    { kind: 'set_regime', revision: 4, config: { version: 1, period_ticks: 4, employers: [] } },
  ] as const

  it('advertises the planner and regional laboratory kinds', () => {
    expect(LAB_KINDS).toContain('daily_life_planner')
    expect(LAB_KINDS).toContain('daily_life_regional')
    expect(isLabKind('daily_life_planner')).toBe(true)
    expect(isLabKind('daily_life_regional')).toBe(true)
    expect(isLabKind('daily_life-regional')).toBe(false)
  })

  it('advertises the two regime laboratory kinds', () => {
    expect(isLabKind('daily_life_regional_flexible')).toBe(true)
    expect(isLabKind('daily_life_regional_resolute')).toBe(true)
    expect(isLabKind('daily_life_circulation_flexible')).toBe(true)
    expect(isLabKind('daily_life_circulation_resolute')).toBe(true)
    expect(isLabKind('daily_life_lending_bank')).toBe(true)
    expect(isLabKind('daily_life_lending_shark')).toBe(true)
    expect(isLabKind('daily_life_lending_servitude')).toBe(true)
    expect(isLabKind('daily_life_two_voices')).toBe(true)
    expect(isLabKind('daily_life_one_at_the_table')).toBe(true)
    expect(isLabKind('daily_life_for_gain')).toBe(true)
    expect(isLabKind('daily_life_factions')).toBe(true)
  })

  it('recognizes only the four configuration commands for the configuration view', () => {
    for (const payload of revisions) expect(isConfigurationCommandKind(payload.kind)).toBe(true)
    for (const kind of ['inject', 'status', 'justice', 'route', 'start_travel', 'contract', 'tuning'])
      expect(isConfigurationCommandKind(kind)).toBe(false)
  })

  it('accepts the four typed payloads and summarizes the requested revision', () => {
    for (const payload of revisions) expect(() => validateHostPayload(payload)).not.toThrow()
    expect(summarizeHostPayload(revisions[0])).toBe('travel policy revision 1')
    expect(summarizeHostPayload(revisions[1])).toBe('planner revision 2')
    expect(summarizeHostPayload(revisions[2])).toBe('prices revision 3')
    expect(summarizeHostPayload(revisions[3])).toBe('regime revision 4')
  })

  it.each([
    { kind: 'set_planner', revision: 0, config: {} },
    { kind: 'set_planner', revision: 1.5, config: {} },
    { kind: 'set_planner', revision: 1 },
    { kind: 'set_planner', revision: 1, config: [] },
    { kind: 'set_planner', revision: 1, config: { period_ticks: 1.5 } },
    { kind: 'set_travel_policy', revision: 1, config: {} },
    { kind: 'set_travel_policy', revision: 1, policy: [] },
    { kind: 'set_travel_policy', revision: 1, policy: {}, config: {} },
    { kind: 'set_prices', revision: 1, config: {}, policy: {} },
    { kind: 'set_regime', revision: 1, policy: {} },
    { kind: 'set_regime', revision: 0, config: {} },
    { kind: 'set_prices', revision: 1, config: { multipliers: { market: -1 } } },
  ])('refuses a malformed revision before any POST: %j', async (payload) => {
    const { client, fetcher } = await ready()
    await expect(client.command(payload as never)).rejects.toThrow()
    expect(fetcher).toHaveBeenCalledTimes(1)
    expect(client.commands).toEqual([])
    client.dispose()
  })

  it('sends a configuration revision through the existing command route', async () => {
    const { client, fetcher } = await ready(respond(snapshot(1)))
    await client.command({ kind: 'set_planner', revision: 2, config: { version: 1, period_ticks: 8 } })
    expect(fetcher.mock.calls[1]?.[0]).toBe('/api/v1/simulation/command')
    expect(postBody(fetcher)).toBe(`{${envelope('r1')},"payload":{"kind":"set_planner","revision":2,"config":{"version":1,"period_ticks":8}}}`)
    expect(client.commands[0]).toMatchObject({ kind: 'set_planner', summary: 'planner revision 2' })
    client.dispose()
  })
})

describe('outside-hand commands of the lending worlds', () => {
  const rob = robPayload({ robber: 8, from: 2, to: 14, resource: 1, amount: 250_000 })

  it('builds the wire form the server admits', () => {
    expect(rob).toEqual({ kind: 'rob', robber: 8, from: 2, to: 14, resource: 1, amount: 250_000 })
    expect(collectorStancePayload({ profile: 'shark', collector: 3, stance: 'refuse' }))
      .toEqual({ kind: 'collector_stance', profile: 'shark', collector: 3, stance: 'refuse' })
    expect(collectorStancePayload({ profile: 'shark', collector: 3, stance: 'carry_out' }).stance).toBe('carry_out')
    expect(collectorStancePayload({ profile: 'shark', collector: 3, stance: 'delay', until: 40 }).stance)
      .toEqual({ delay: { until: 40 } })
  })

  it('accepts well-formed requests and refuses malformed ones before sending', () => {
    expect(() => validateHostPayload(rob)).not.toThrow()
    expect(() => validateHostPayload(collectorStancePayload({ profile: 'shark', collector: 3, stance: 'delay', until: 40 }))).not.toThrow()
    for (const payload of [
      { ...rob, amount: 0 }, { ...rob, amount: 1.5 }, { ...rob, robber: -1 }, { ...rob, to: 2 },
      { kind: 'collector_stance', profile: ' ', collector: 3, stance: 'refuse' },
      { kind: 'collector_stance', profile: 'shark', collector: 3, stance: 'ignore' },
      { kind: 'collector_stance', profile: 'shark', collector: 3, stance: { delay: { until: 0 } } },
      { kind: 'collector_stance', profile: 'shark', collector: 3, stance: { delay: { until: 9 }, refuse: {} } },
    ]) expect(() => validateHostPayload(payload)).toThrow()
  })

  it('summarizes the request without predicting the outcome', () => {
    expect(summarizeHostPayload(rob))
      .toBe('robbery by person 8: up to 250000 scaled of resource 1 from account 2 into account 14')
    expect(summarizeHostPayload(collectorStancePayload({ profile: 'shark', collector: 3, stance: 'carry_out' })))
      .toBe('collector 3 of profile shark: carry out')
    expect(summarizeHostPayload(collectorStancePayload({ profile: 'shark', collector: 3, stance: 'delay', until: 40 })))
      .toBe('collector 3 of profile shark: delay until tick 40')
  })

  it('builds, checks and summarizes a lender losing its credit records', () => {
    const lose = loseRecordsPayload({ lender: 'market-loans' })
    expect(lose).toEqual({ kind: 'lose_records', lender: 'market-loans' })
    expect(() => validateHostPayload(lose)).not.toThrow()
    expect(() => validateHostPayload({ kind: 'lose_records', lender: ' ' })).toThrow()
    expect(() => validateHostPayload({ kind: 'lose_records', lender: 4 })).toThrow()
    expect(summarizeHostPayload(lose)).toBe('lender market-loans loses its credit records')
  })

  it('builds, checks and summarizes planting an agent', () => {
    const plant = plantAgentPayload({ person: 2, organization: 5, secret: true, loyalty: 70 })
    expect(plant).toEqual({ kind: 'plant_agent', person: 2, organization: 5, secret: true, loyalty: 70 })
    expect(() => validateHostPayload(plant)).not.toThrow()
    expect(() => validateHostPayload({ ...plant, loyalty: 101 })).toThrow()
    expect(() => validateHostPayload({ ...plant, loyalty: -1 })).toThrow()
    expect(() => validateHostPayload({ ...plant, person: 'x' })).toThrow()
    expect(() => validateHostPayload({ ...plant, organization: -1 })).toThrow()
    expect(() => validateHostPayload({ ...plant, secret: 'yes' })).toThrow()
    expect(summarizeHostPayload(plant)).toBe('person 2 secretly joins organization 5 besides their own, loyalty 70')
    expect(summarizeHostPayload({ ...plant, secret: false })).toBe('person 2 openly joins organization 5 besides their own, loyalty 70')
  })

  it('builds, checks and summarizes a court losing its records and a place destroyed', () => {
    const court = loseCourtRecordsPayload({ court: 3 })
    expect(court).toEqual({ kind: 'lose_court_records', court: 3 })
    expect(() => validateHostPayload(court)).not.toThrow()
    expect(() => validateHostPayload({ kind: 'lose_court_records', court: -1 })).toThrow()
    expect(() => validateHostPayload({ kind: 'lose_court_records', court: 'x' })).toThrow()
    expect(summarizeHostPayload(court)).toBe('court 3 loses its records')
    const place = destroyLocationPayload({ location: 2 })
    expect(place).toEqual({ kind: 'destroy_location', location: 2 })
    expect(() => validateHostPayload(place)).not.toThrow()
    expect(() => validateHostPayload({ kind: 'destroy_location', location: 1.5 })).toThrow()
    expect(summarizeHostPayload(place)).toBe('location 2 is destroyed')
  })

  it('builds, checks and summarizes a person leaving voluntary servitude', () => {
    const leave = leaveServitudePayload({ person: 6, obligation: 3 })
    expect(leave).toEqual({ kind: 'leave_servitude', person: 6, obligation: 3 })
    expect(() => validateHostPayload(leave)).not.toThrow()
    expect(() => validateHostPayload({ kind: 'leave_servitude', person: -1, obligation: 3 })).toThrow()
    expect(() => validateHostPayload({ kind: 'leave_servitude', person: 6, obligation: 0 })).toThrow()
    expect(summarizeHostPayload(leave)).toBe('person 6 leaves the servitude for debt 3')
  })

  it('builds, checks and summarizes a person fleeing a court-ordered servitude', () => {
    const flee = fleeServitudePayload({ person: 6, obligation: 3 })
    expect(flee).toEqual({ kind: 'flee_servitude', person: 6, obligation: 3 })
    expect(() => validateHostPayload(flee)).not.toThrow()
    expect(() => validateHostPayload({ kind: 'flee_servitude', person: 6, obligation: 0 })).toThrow()
    expect(summarizeHostPayload(flee)).toBe('person 6 flees the servitude ordered for debt 3')
  })
})
