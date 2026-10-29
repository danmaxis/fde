import { describe, expect, it, vi } from 'vitest'

import {
  injectPayload, justicePayload, parseJusticeInput, resolveHostCommands, statusPayload,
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

  it('refuses a malformed payload before any POST', async () => {
    const { client, fetcher } = await ready()
    for (const payload of [
      { kind: 'transfer' }, { kind: 'inject', account: 1, resource: 3, amount: 1.5, cause: 'x' },
      { kind: 'inject', account: 1, resource: 3, amount: -1, cause: 'x' }, { kind: 'justice', input: [] },
      { kind: 'status', observation: { change: 'imprisoned' } },
    ]) await expect(client.command(payload as never)).rejects.toThrow()
    expect(fetcher).toHaveBeenCalledTimes(1)
    client.dispose()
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
