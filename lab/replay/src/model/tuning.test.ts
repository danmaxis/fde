import { describe, expect, it, vi } from 'vitest'

import { resolveHostCommands } from './hostCommands'
import { parseLiveSnapshot } from './live'
import { LiveClient } from './liveClient'
import { collectTuningChanges, parseTuningValue, summarizeTuning } from './tuning'

const satiety = { name: 'needs.base_decay.satiety', group: 'needs.base_decay', type: 'integer' as const,
  unit: 'need points per tick', min: 0, max: 100, value: 1, default: 1 }
const working = { name: 'needs.activity_decay.working.satiety', group: 'needs.activity_decay',
  type: 'integer' as const, unit: 'need points per tick', min: 0, max: 100, value: 0, default: 0 }
const metadata = { schema_version: 1 as const, revision: 0, parameters: [satiety, working] }

function snapshot(version = 0, instance = 'epoch-a', tuning: unknown = metadata, events: unknown[] = []) {
  return {
    schema_version: 1, instance_id: instance, state_version: version, tick: version,
    state_hash: 'actual-hash', seed: 42, running: false, speed_ticks_per_second: 1,
    scenario: { id: 'lab', title: 'Laboratory' },
    world: { schema_version: 12, tick: version, people: {}, economy: {} }, events,
    tuning,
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
const accepted = (id: number, commandId: string) => ({
  id, kind: 'command_accepted', tick: 0, caused_by: [], effects: [], reason_code: 'accepted',
  message: 'Queued, not yet applied', inputs: { command_id: commandId },
})
const applied = (id: number, cause: number) => ({
  id, kind: 'command_applied', tick: 1, caused_by: [cause], effects: [], reason_code: 'applied',
  message: 'Applied typed input', inputs: {},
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

describe('tuning metadata projection', () => {
  it('accepts the additive member and rejects malformed metadata', () => {
    expect(parseLiveSnapshot(snapshot()).ok).toBe(true)
    const invalid = [
      { ...metadata, schema_version: 2 },
      { ...metadata, revision: -1 },
      { ...metadata, parameters: [...metadata.parameters, metadata.parameters[0]] },
      { ...metadata, parameters: [{ ...metadata.parameters[0], value: 101 }] },
      { ...metadata, parameters: [{ ...metadata.parameters[0], default: 101 }] },
      { ...metadata, parameters: [{ ...metadata.parameters[0], unit: '' }] },
      { ...metadata, parameters: [{ ...metadata.parameters[0], type: 'number' }] },
      { ...metadata, parameters: [{ ...metadata.parameters[0], min: 10, max: 5 }] },
      null, [], 'tuning',
    ]
    for (const tuning of invalid) expect(parseLiveSnapshot(snapshot(0, 'epoch-a', tuning)).ok).toBe(false)
  })

  it('only reports values that differ from the advertised current value', () => {
    expect(collectTuningChanges(metadata, {
      'needs.base_decay.satiety': '1', 'needs.activity_decay.working.satiety': '0',
    })).toEqual({ ok: true, changes: {} })
    expect(collectTuningChanges(metadata, {
      'needs.base_decay.satiety': '4', 'needs.activity_decay.working.satiety': '2',
    })).toEqual({ ok: true, changes: {
      'needs.base_decay.satiety': 4, 'needs.activity_decay.working.satiety': 2,
    } })
    expect(summarizeTuning({ 'needs.base_decay.satiety': 4 })).toBe('tuning needs.base_decay.satiety=4')
  })

  it('checks shape and the advertised inclusive range only', () => {
    expect(parseTuningValue(satiety, '0')).toEqual({ ok: true, value: 0 })
    expect(parseTuningValue(satiety, '100')).toEqual({ ok: true, value: 100 })
    for (const text of ['101', '-1', '1.5', '', ' 2', '1e2', 'abc']) {
      expect(parseTuningValue(satiety, text).ok).toBe(false)
    }
    const refused = collectTuningChanges(metadata, {
      'needs.base_decay.satiety': '101', 'needs.activity_decay.working.satiety': '0',
    })
    expect(refused.ok).toBe(false)
    if (!refused.ok) expect(refused.error).toContain('0–100')
  })
})

describe('tuning wire format', () => {
  it('sends the documented body and records acceptance, never application', async () => {
    const queued = snapshot(1, 'epoch-a', metadata, [accepted(7, 'r1')])
    const { client, fetcher } = await ready(respond(queued))
    await client.tune({ 'needs.base_decay.satiety': 2 })
    expect(fetcher.mock.calls[1]?.[0]).toBe('/api/v1/simulation/tuning')
    expect(postBody(fetcher)).toBe(
      `{${envelope('r1')},"revision":1,"changes":{"needs.base_decay.satiety":2}}`)
    expect(client.commands).toHaveLength(1)
    expect(client.commands[0]).toMatchObject({ requestId: 'r1', kind: 'tuning' })
    expect(client.commands[0]?.summary).toContain('needs.base_decay.satiety=2')
    expect(resolveHostCommands(client.commands, queued.events as never)[0]?.state).toBe('accepted')
    const done = [accepted(7, 'r1'), applied(8, 7)]
    expect(resolveHostCommands(client.commands, done as never)[0]?.state).toBe('applied')
    client.dispose()
  })

  it('refuses out-of-range, unknown and empty changes before any POST', async () => {
    const { client, fetcher } = await ready()
    await expect(client.tune({ 'needs.base_decay.satiety': 101 })).rejects.toThrow('0–100')
    await expect(client.tune({ 'needs.base_decay.nope': 1 })).rejects.toThrow('Unknown tuning parameter')
    await expect(client.tune({})).rejects.toThrow('at least one')
    expect(fetcher).toHaveBeenCalledTimes(1)
    expect(client.commands).toEqual([])
    client.dispose()
  })

  it('renders the server refusal and records no accepted command', async () => {
    const { client, fetcher } = await ready(respond(
      { error: { code: 'TUNING_OUT_OF_RANGE', message: 'Tuning value is outside its advertised range' } }, 422))
    await client.tune({ 'needs.base_decay.satiety': 2 })
    expect(client.error).toBe('TUNING_OUT_OF_RANGE: Tuning value is outside its advertised range')
    expect(client.commands).toEqual([])
    expect(fetcher.mock.calls.filter(([, init]) => init?.method === 'POST')).toHaveLength(1)
    client.dispose()
  })
})
