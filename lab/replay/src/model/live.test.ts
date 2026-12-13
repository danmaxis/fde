import { afterEach, describe, expect, it, vi } from 'vitest'

import { BrowserProfile, metricText, parseLiveSnapshot } from './live'
import { clone, liveConfigurationFixture, undeclaredLiveConfigurationFixture } from './testFixture'
import { LiveClient, type StreamLike } from './liveClient'

export function snapshot(version = 0, instance = 'epoch-a') {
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

const response = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status })

it('submits population only through reset and rejects invalid sizes before POST', async () => {
  const fetcher = vi.fn<typeof fetch>()
    .mockResolvedValueOnce(response(snapshot()))
    .mockResolvedValueOnce(response(snapshot(0, 'new-population')))
  const client = new LiveClient({ fetch: fetcher, requestId: () => 'resize-1' })
  await client.refresh()
  for (const population of [0, -1, 1.5, Number.MAX_SAFE_INTEGER + 1]) {
    await expect(client.act('reset', { seed: 42, population })).rejects.toThrow()
  }
  expect(fetcher).toHaveBeenCalledTimes(1)
  await client.act('reset', { seed: 42, population: 101 })
  expect(JSON.parse(String(fetcher.mock.calls[1]?.[1]?.body))).toMatchObject({ seed: 42, population: 101 })
  expect(client.snapshot?.instance_id).toBe('new-population')
  client.dispose()
})
const deferred = <T>() => {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((done) => { resolve = done })
  return { promise, resolve }
}

describe('live trust boundary', () => {
  it('accepts only the live snapshot contract without replay fabrication', () => {
    const parsed = parseLiveSnapshot(snapshot())
    expect(parsed.ok).toBe(true)
    if (parsed.ok) expect(parsed.snapshot.world.tick).toBe(0)
  })

  it.each([
    null, [], {}, { ...snapshot(), schema_version: 2 },
    { ...snapshot(), state_version: Number.MAX_SAFE_INTEGER + 1 },
    { ...snapshot(), tick: -1 }, { ...snapshot(), instance_id: ' ' },
    { ...snapshot(), state_hash: '' }, { ...snapshot(), running: 'false' },
    { ...snapshot(), speed_ticks_per_second: 21 }, { ...snapshot(), seed: 2 ** 32 },
    { ...snapshot(), world: { schema_version: 12, tick: 9 } },
    { ...snapshot(), world: { schema_version: 13, tick: 0 } },
    { ...snapshot(), world: { schema_version: 12, tick: 0, balance: 2 ** 53 } },
    { ...snapshot(), profiler: {} }, { ...snapshot(), events: ['invented'] },
  ])('rejects malformed, unsafe or unsupported data: %j', (raw) => {
    expect(parseLiveSnapshot(raw).ok).toBe(false)
  })

  it('is total for cyclic input and rejects malformed metric enums', () => {
    const raw = snapshot()
    Object.assign(raw.world, { cycle: raw })
    expect(parseLiveSnapshot(raw).ok).toBe(false)
    const invalid = snapshot()
    Object.assign(invalid.profiler, { process: { cpu_ticks: { Available: -1 }, rss_bytes: 'Unsupported' } })
    expect(parseLiveSnapshot(invalid).ok).toBe(false)
  })

  it('keeps unknown metrics distinct from known zero and keeps units separate', () => {
    expect(metricText({ Available: 0 }, 'OS ticks')).toBe('0 OS ticks')
    expect(metricText('Unsupported', 'bytes')).toBe('Unsupported')
    expect(metricText({ Unavailable: 'Io' }, 'bytes')).toBe('Unavailable (Io)')
    expect(metricText(null, 'OS ticks')).toBe('Not sampled')
    expect(metricText({ Available: 1024 }, 'bytes')).toBe('1024 bytes')
  })
})

// Explicit fde-profiler wire fixture: server snapshot/JSON encoding, work in bytes.
function transportProfile() {
  return {
    schema_version: 1, enabled: true, capacity: 256, process_metrics: false,
    retained: 1, dropped: 2,
    diagnostics: { evicted: 2, invalid_phase_names: 0, phase_limit: 0,
      stale_spans: 0, elapsed_clamped: 0, process_failures: 0 },
    timings_inclusive: true,
    phases: { snapshot_encode: {
      calls: 1, work_items: 4096, total_elapsed_ns: 2_500_000,
      mean_ns: 2_500_000, p50_ns: 2_500_000, p95_ns: 2_500_000,
      max_ns: 2_500_000, totals_saturated: false,
    } },
    samples: [{ phase: 'snapshot_encode', tick: 0, elapsed_ns: 2_500_000, work_items: 4096 }],
    process: null,
  }
}

describe('optional server transport profile', () => {
  it('accepts older snapshots without synthesizing a zero transport window', () => {
    const parsed = parseLiveSnapshot(snapshot())
    expect(parsed.ok).toBe(true)
    if (!parsed.ok) throw new Error(parsed.error)
    expect(parsed.snapshot.transport_profiler).toBeUndefined()
    expect(Object.hasOwn(parsed.snapshot, 'transport_profiler')).toBe(false)
  })

  it.each([true, false])('preserves the explicit server wire profile and its own enabled state: %j', (enabled) => {
    const transport = { ...transportProfile(), enabled }
    const raw = { ...snapshot(), transport_profiler: transport }
    const parsed = parseLiveSnapshot(raw)
    expect(parsed.ok).toBe(true)
    if (!parsed.ok) throw new Error(parsed.error)
    expect(parsed.snapshot.transport_profiler).toEqual(transport)
    expect(parsed.snapshot.transport_profiler?.phases.snapshot_encode?.work_items).toBe(4096)
    expect(parsed.snapshot.transport_profiler?.samples[0]?.elapsed_ns).toBe(2_500_000)
    expect(parsed.snapshot.profiler.enabled).toBe(false)
  })

  it.each([
    null, {}, [], { ...transportProfile(), schema_version: 2 },
    { ...transportProfile(), capacity: 0 }, { ...transportProfile(), capacity: 10_001 },
    { ...transportProfile(), retained: 257 }, { ...transportProfile(), retained: 0 },
    { ...transportProfile(), enabled: 'true' }, { ...transportProfile(), timings_inclusive: false },
    { ...transportProfile(), samples: [{ phase: 'snapshot_encode', tick: 0, elapsed_ns: -1, work_items: 4096 }] },
    { ...transportProfile(), dropped: Number.MAX_SAFE_INTEGER + 1 },
    { ...transportProfile(), samples: [{ phase: 'snapshot_encode', tick: 0, elapsed_ns: 2_500_000, work_items: 2 ** 53 }] },
    { ...transportProfile(), phases: { snapshot_encode: { calls: 1 } } },
  ])('rejects an invalid present transport profile instead of treating it as absent: %j', (transport) => {
    const parsed = parseLiveSnapshot({ ...snapshot(), transport_profiler: transport })
    expect(parsed.ok).toBe(false)
    if (parsed.ok) throw new Error('Invalid transport profile was accepted')
    expect(parsed.error.length).toBeGreaterThan(0)
  })
})

describe('bounded browser-only diagnostics', () => {
  it('does not read clocks or allocate samples when disabled, bounds and resets its window', () => {
    const clock = vi.fn(() => 12)
    const profile = new BrowserProfile(clock)
    profile.finish('fetch', profile.begin())
    expect(clock).not.toHaveBeenCalled()
    expect(profile.samples).toHaveLength(0)
    profile.setEnabled(true)
    for (let i = 0; i < 300; i++) profile.finish('decode', profile.begin())
    expect(profile.samples).toHaveLength(256)
    expect(profile.dropped).toBe(44)
    const token = profile.begin()
    profile.reset()
    profile.finish('render', token)
    expect(profile.samples).toHaveLength(0)
    profile.setEnabled(false)
    clock.mockClear()
    profile.finish('render', profile.begin())
    expect(clock).not.toHaveBeenCalled()
  })
})

describe('secure noncanonical request IDs', () => {
  afterEach(() => vi.unstubAllGlobals())

  it('uses independent entropy across fresh document/module contexts without randomUUID', async () => {
    const ids: string[] = []
    const entropyCalls: number[] = []
    for (const byte of [0x11, 0x22]) {
      const entropy = vi.fn((bytes: Uint8Array) => {
        expect(bytes).toBeInstanceOf(Uint8Array)
        expect(bytes).toHaveLength(16)
        return bytes.fill(byte)
      })
      vi.stubGlobal('crypto', { getRandomValues: entropy })
      vi.resetModules()
      const { LiveClient: DocumentClient } = await import('./liveClient')
      const fetcher = vi.fn<typeof fetch>().mockImplementation(async () => response(snapshot()))
      const client = new DocumentClient({ fetch: fetcher })
      await client.refresh()
      await client.act('step', { ticks: 1 })
      ids.push(JSON.parse(String(fetcher.mock.calls[1]?.[1]?.body)).request_id)
      entropyCalls.push(entropy.mock.calls.length)
      client.dispose()
    }
    expect(new Set(ids).size).toBe(2)
    expect(ids).toEqual([`fde-${'11'.repeat(16)}`, `fde-${'22'.repeat(16)}`])
    expect(entropyCalls).toEqual([1, 1])
  })

  it('keeps two separate action IDs bounded even with a 128-character server instance ID', async () => {
    let byte = 0x32
    vi.stubGlobal('crypto', { getRandomValues: (bytes: Uint8Array) => bytes.fill(byte++) })
    const instance = 'x'.repeat(128)
    const fetcher = vi.fn<typeof fetch>().mockImplementation(async () => response(snapshot(0, instance)))
    const client = new LiveClient({ fetch: fetcher })
    await client.refresh()
    await client.act('step', { ticks: 1 })
    await client.act('step', { ticks: 1 })
    const bodies = fetcher.mock.calls.slice(1).map(([, init]) => JSON.parse(String(init?.body)))
    for (const body of bodies) {
      expect(body.request_id).toHaveLength(36)
      expect(body.request_id).toMatch(/^fde-[0-9a-f]{32}$/)
      expect(body.expected_instance_id).toBe(instance)
    }
    expect(bodies[0].request_id).not.toBe(bodies[1].request_id)
    client.dispose()
  })

  it('uses the secure randomUUID path with a bounded instance-independent ID', async () => {
    const uuid = '12345678-1234-4234-9234-123456789abc'
    const randomUUID = vi.fn(() => uuid)
    const getRandomValues = vi.fn()
    vi.stubGlobal('crypto', { randomUUID, getRandomValues })
    const fetcher = vi.fn<typeof fetch>().mockImplementation(async () => response(snapshot()))
    const client = new LiveClient({ fetch: fetcher })
    await client.refresh()
    await client.act('step', { ticks: 1 })
    expect(JSON.parse(String(fetcher.mock.calls[1]?.[1]?.body)).request_id).toBe(`fde-${uuid}`)
    expect(randomUUID).toHaveBeenCalledOnce()
    expect(getRandomValues).not.toHaveBeenCalled()
    client.dispose()
  })

  it.each([
    undefined,
    {},
    { getRandomValues: () => { throw new Error('Entropy access denied') } },
    { randomUUID: () => { throw new Error('UUID access denied') },
      getRandomValues: () => { throw new Error('Must not retry another generator after an API failure') } },
  ])('fails closed visibly without POST when secure entropy is absent or throws: %j', async (crypto) => {
    vi.stubGlobal('crypto', crypto)
    const fetcher = vi.fn<typeof fetch>().mockImplementation(async () => response(snapshot()))
    const client = new LiveClient({ fetch: fetcher })
    await client.refresh()
    await client.act('step', { ticks: 1 })
    expect(fetcher.mock.calls.filter(([, init]) => init?.method === 'POST')).toHaveLength(0)
    expect(client.error).toContain('secure request ID')
    expect(client.pending).toBe(false)
    expect(client.connected).toBe(true)
    expect(client.snapshot?.state_version).toBe(0)
    expect(client.canControl).toBe(false)
    await expect(client.act('step', { ticks: 1 })).rejects.toThrow('Controls unavailable')
    await client.refresh(false)
    expect(client.error).toContain('secure request ID')
    expect(fetcher.mock.calls.filter(([, init]) => init?.method === 'POST')).toHaveLength(0)
    client.dispose()
  })

  it.each(['', ' ', 'x'.repeat(129), 'bad\nrequest', 'non-ascii-ç'])('validates injected request IDs before sending: %j', async (id) => {
    const fetcher = vi.fn<typeof fetch>().mockImplementation(async () => response(snapshot()))
    const client = new LiveClient({ fetch: fetcher, requestId: () => id })
    await client.refresh()
    await client.act('step', { ticks: 1 })
    expect(client.error).toContain('request ID')
    expect(client.pending).toBe(false)
    expect(client.connected).toBe(true)
    expect(client.canControl).toBe(false)
    expect(fetcher).toHaveBeenCalledOnce()
    client.dispose()
  })
})

describe('live client controls and synchronization', () => {
  it('keeps controls and draft actions available during a routine background resnapshot', async () => {
    const read = deferred<Response>()
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response(snapshot()))
      .mockReturnValueOnce(read.promise).mockResolvedValueOnce(response(snapshot(1)))
    const client = new LiveClient({ fetch: fetcher, requestId: () => 'during-poll' })
    await client.refresh()
    const background = client.refresh(false)
    expect(client.canControl).toBe(true)
    await client.act('pause')
    expect(fetcher.mock.calls.filter(([, init]) => init?.method === 'POST')).toHaveLength(1)
    read.resolve(response(snapshot()))
    await background
    expect(client.snapshot?.state_version).toBe(1)
    expect(client.canControl).toBe(true)
    client.dispose()
  })

  it('dispatches one mutation during a slow background GET and ignores its stale result', async () => {
    const read = deferred<Response>()
    const mutation = deferred<Response>()
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response(snapshot()))
      .mockReturnValueOnce(read.promise).mockReturnValueOnce(mutation.promise)
    const client = new LiveClient({ fetch: fetcher, requestId: () => 'one-during-get' })
    await client.refresh()
    const background = client.refresh(false)
    const action = client.act('pause')
    expect(fetcher.mock.calls.filter(([, init]) => init?.method === 'POST')).toHaveLength(1)
    mutation.resolve(response(snapshot(1)))
    await action
    read.resolve(response(snapshot()))
    await background
    expect(client.snapshot?.state_version).toBe(1)
    expect(client.error).toBeNull()
    expect(client.canControl).toBe(true)
    client.dispose()
  })

  it('keeps foreground refreshes gated and still permits edits after safe background reads', async () => {
    const foreground = deferred<Response>()
    const fetcher = vi.fn<typeof fetch>().mockReturnValueOnce(foreground.promise)
    const client = new LiveClient({ fetch: fetcher })
    const loading = client.refresh()
    expect(client.canControl).toBe(false)
    foreground.resolve(response(snapshot()))
    await loading
    const background = deferred<Response>()
    fetcher.mockReturnValueOnce(background.promise)
    const polling = client.refresh(false)
    expect(client.canControl).toBe(true)
    client.dispose()
    background.resolve(response(snapshot()))
    await polling
    expect(client.snapshot?.instance_id).toBe('epoch-a')
  })

  it('does not let a read started before reset revive the retired instance or its error', async () => {
    const read = deferred<Response>()
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response(snapshot()))
      .mockReturnValueOnce(read.promise).mockResolvedValueOnce(response(snapshot(0, 'epoch-b')))
    const client = new LiveClient({ fetch: fetcher, requestId: () => 'rotate-instance' })
    await client.refresh()
    const background = client.refresh(false)
    await client.act('reset', { seed: 9 })
    expect(client.snapshot?.instance_id).toBe('epoch-b')
    read.resolve(response(snapshot(1)))
    await background
    expect(client.snapshot?.instance_id).toBe('epoch-b')
    expect(client.error).toBeNull()
    expect(client.connected).toBe(true)
    expect(client.canControl).toBe(true)
    client.dispose()
  })

  it('retains a strictly newer canonical snapshot from a GET that began before a mutation', async () => {
    const read = deferred<Response>()
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response(snapshot()))
      .mockReturnValueOnce(read.promise).mockResolvedValueOnce(response(snapshot(1)))
    const client = new LiveClient({ fetch: fetcher, requestId: () => 'newer-canonical' })
    await client.refresh()
    const background = client.refresh(false)
    await client.act('pause')
    read.resolve(response(snapshot(2)))
    await background
    expect(client.snapshot?.state_version).toBe(2)
    expect(client.canControl).toBe(true)
    client.dispose()
  })

  it('promotes an in-flight background read to a gated explicit resnapshot', async () => {
    const read = deferred<Response>()
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response(snapshot())).mockReturnValueOnce(read.promise)
    const client = new LiveClient({ fetch: fetcher })
    await client.refresh()
    const background = client.refresh(false)
    expect(client.canControl).toBe(true)
    client.error = 'recoverable snapshot error'
    const explicit = client.refresh()
    expect(client.error).toBeNull()
    expect(client.canControl).toBe(false)
    read.resolve(response(snapshot()))
    await Promise.all([background, explicit])
    expect(client.canControl).toBe(true)
    client.dispose()
  })

  it('sends exact versioned paths/headers/bodies, disables pending controls and validates bounds', async () => {
    const pending = deferred<Response>()
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response(snapshot())).mockReturnValueOnce(pending.promise)
    const client = new LiveClient({ fetch: fetcher, requestId: () => 'unique-1' })
    await client.refresh()
    expect(client.canControl).toBe(true)
    const action = client.act('step', { ticks: 5 })
    expect(client.canControl).toBe(false)
    await expect(client.act('pause')).rejects.toThrow()
    const [path, init] = fetcher.mock.calls[1]!
    expect(path).toBe('/api/v1/simulation/step')
    expect(init?.headers).toEqual({ 'Content-Type': 'application/json', 'X-FDE-Lab': '1' })
    expect(JSON.parse(String(init?.body))).toEqual({ schema_version: 1, request_id: 'unique-1',
      expected_instance_id: 'epoch-a', expected_state_version: 0, ticks: 5 })
    pending.resolve(response(snapshot(5)))
    await action
    for (const ticks of [0, 101, 1.1, NaN]) await expect(client.act('step', { ticks })).rejects.toThrow()
    await expect(client.act('speed', { ticks_per_second: 21 })).rejects.toThrow()
    await expect(client.act('reset', { seed: -1 })).rejects.toThrow()
    expect(fetcher).toHaveBeenCalledTimes(2)
    client.dispose()
  })

  it.each(['pause', 'profiler'] as const)('recovers a running %s version conflict after a newer snapshot without retrying', async (action) => {
    const fetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(response({ ...snapshot(4), running: true }))
      .mockResolvedValueOnce(response({ error: { code: 'STATE_VERSION_CONFLICT', message: 'State changed; fetch a fresh snapshot' } }, 409))
      .mockResolvedValueOnce(response({ ...snapshot(5), running: true }))
    const client = new LiveClient({ fetch: fetcher })
    await client.refresh()
    await client.act(action, action === 'profiler' ? { enabled: true } : {})
    expect(client.snapshot?.state_version).toBe(5)
    expect(client.error).toBeNull()
    expect(client.canControl).toBe(true)
    expect(client.notice).toContain('not applied')
    expect(fetcher.mock.calls.filter(([, init]) => init?.method === 'POST')).toHaveLength(1)
    client.dispose()
  })

  it('keeps a version conflict gated until a genuinely newer valid snapshot arrives', async () => {
    const fetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(response(snapshot(4)))
      .mockResolvedValueOnce(response({ error: { code: 'STATE_VERSION_CONFLICT', message: 'State changed' } }, 409))
      .mockResolvedValueOnce(response(snapshot(4)))
      .mockResolvedValueOnce(response({ invalid: true }))
      .mockResolvedValueOnce(response(snapshot(5)))
    const client = new LiveClient({ fetch: fetcher })
    await client.refresh()
    await client.act('profiler', { enabled: true })
    expect(client.canControl).toBe(false)
    expect(client.error).toContain('STATE_VERSION_CONFLICT')
    await client.refresh(false)
    expect(client.canControl).toBe(false)
    expect(client.error).not.toBeNull()
    // A protocol error must not be erased by a later automatic read.
    await client.refresh(false)
    expect(client.canControl).toBe(false)
    client.dispose()
  })

  it('requires paused step, validates every action shape and never retries mutations', async () => {
    const raw = { ...snapshot(), running: true }
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response(raw))
      .mockResolvedValueOnce(response({ error: { code: 'version_conflict', message: 'Version changed' } }, 409))
      .mockResolvedValueOnce(response(snapshot(2)))
    const client = new LiveClient({ fetch: fetcher })
    await client.refresh()
    await expect(client.act('step', { ticks: 1 })).rejects.toThrow()
    await expect(client.act('profiler', { enabled: 'yes' })).rejects.toThrow()
    await expect(client.act('pause', { extra: 1 })).rejects.toThrow()
    await client.act('pause')
    expect(client.snapshot?.state_version).toBe(2)
    expect(client.error).toContain('Version changed')
    expect(client.canControl).toBe(false)
    expect(fetcher.mock.calls.filter(([, init]) => init?.method === 'POST')).toHaveLength(1)
    client.dispose()
  })

  it('ignores older versions and retired instances while allowing an instance reset', async () => {
    const fetcher = vi.fn<typeof fetch>()
    for (const raw of [snapshot(8), snapshot(2), snapshot(0, 'epoch-b'), snapshot(99)]) {
      fetcher.mockResolvedValueOnce(response(raw))
    }
    const client = new LiveClient({ fetch: fetcher })
    await client.refresh()
    await client.refresh()
    expect(client.snapshot?.state_version).toBe(8)
    await client.refresh()
    expect(client.snapshot?.instance_id).toBe('epoch-b')
    await client.refresh()
    expect(client.snapshot?.instance_id).toBe('epoch-b')
    client.dispose()
  })

  it('rejects backwards ticks or contradictory hashes within an instance, including invalid reset responses', async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response(snapshot(8)))
      .mockResolvedValueOnce(response({ ...snapshot(9), tick: 1, world: { schema_version: 12, tick: 1 } }))
      .mockResolvedValueOnce(response({ ...snapshot(8), state_hash: 'contradictory' }))
      .mockResolvedValueOnce(response(snapshot(8)))
      .mockResolvedValueOnce(response(snapshot(8)))
    const client = new LiveClient({ fetch: fetcher })
    await client.refresh()
    await client.refresh()
    expect(client.snapshot?.tick).toBe(8)
    expect(client.error).toContain('instance')
    await client.refresh()
    expect(client.snapshot?.state_hash).toBe('actual-hash')
    expect(client.error).toContain('version')
    await client.refresh()
    await client.act('reset', { seed: 2 })
    expect(client.error).toContain('instance')
    client.dispose()
  })

  it('preserves an action error through automatic SSE resnapshots until explicit recovery', async () => {
    vi.useFakeTimers()
    const listeners = new Map<string, (event: MessageEvent) => void>()
    const stream: StreamLike = { addEventListener: (name, fn) => { listeners.set(name, fn) }, close: vi.fn() }
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(response(snapshot()))
      .mockResolvedValueOnce(response({ error: { code: 'conflict', message: 'Must resync' } }, 409))
      .mockImplementation(async () => response(snapshot(1)))
    const client = new LiveClient({ fetch: fetcher, stream: () => stream })
    client.start()
    await client.refresh()
    await client.act('pause')
    listeners.get('open')?.({} as MessageEvent)
    await vi.advanceTimersByTimeAsync(200)
    expect(client.error).toContain('Must resync')
    expect(client.canControl).toBe(false)
    await client.refresh()
    expect(client.error).toBeNull()
    expect(client.canControl).toBe(true)
    client.dispose()
    vi.useRealTimers()
  })

  it('routes all controls with distinct request IDs and keeps reset and profiler semantics separate', async () => {
    const fetcher = vi.fn<typeof fetch>().mockImplementation(async () => response(snapshot()))
    const client = new LiveClient({ fetch: fetcher })
    await client.refresh()
    for (const [action, fields] of [
      ['start', {}], ['pause', {}], ['step', { ticks: 100 }], ['speed', { ticks_per_second: 20 }],
      ['profiler', { enabled: true }], ['profiler/reset', {}],
    ] as const) await client.act(action, fields)
    fetcher.mockResolvedValueOnce(response(snapshot(0, 'epoch-new')))
    await client.act('reset', { seed: 0xffff_ffff })
    const calls = fetcher.mock.calls.slice(1)
    expect(calls.map(([path]) => path)).toEqual(['start', 'pause', 'step', 'speed', 'profiler', 'profiler/reset', 'reset']
      .map((action) => `/api/v1/simulation/${action}`))
    expect(new Set(calls.map(([, init]) => JSON.parse(String(init?.body)).request_id)).size).toBe(7)
    expect(client.snapshot?.instance_id).toBe('epoch-new')
    client.dispose()
  })

  it('coalesces SSE gaps, reconnects and polling without overlapping snapshots; closes and aborts on dispose', async () => {
    vi.useFakeTimers()
    const listeners = new Map<string, (event: MessageEvent) => void>()
    const stream: StreamLike = { addEventListener: (name, fn) => { listeners.set(name, fn) }, close: vi.fn() }
    const pending = deferred<Response>()
    const fetcher = vi.fn<typeof fetch>().mockReturnValueOnce(pending.promise).mockImplementation(async () => response(snapshot(10)))
    const client = new LiveClient({ fetch: fetcher, stream: () => stream })
    client.start()
    for (let i = 1; i <= 20; i++) listeners.get('state')?.({ data: JSON.stringify({ schema_version: 1,
      instance_id: 'epoch-a', state_version: i }), lastEventId: String(i * 2) } as MessageEvent)
    await vi.advanceTimersByTimeAsync(200)
    expect(fetcher).toHaveBeenCalledTimes(1)
    pending.resolve(response(snapshot()))
    await vi.advanceTimersByTimeAsync(200)
    expect(fetcher).toHaveBeenCalledTimes(2)
    listeners.get('error')?.({} as MessageEvent)
    expect(client.canControl).toBe(false)
    listeners.get('open')?.({} as MessageEvent)
    await vi.advanceTimersByTimeAsync(200)
    expect(fetcher).toHaveBeenCalledTimes(3)
    expect(client.canControl).toBe(true)
    const signal = fetcher.mock.calls[2]?.[1]?.signal
    client.dispose()
    expect(stream.close).toHaveBeenCalledOnce()
    expect(signal?.aborted).toBe(true)
    await vi.advanceTimersByTimeAsync(10_000)
    expect(fetcher).toHaveBeenCalledTimes(3)
    vi.useRealTimers()
  })

  it('does not publish a response arriving after disposal and exposes bad JSON', async () => {
    const pending = deferred<Response>()
    const client = new LiveClient({ fetch: vi.fn<typeof fetch>().mockReturnValue(pending.promise) })
    const loading = client.refresh()
    client.dispose()
    pending.resolve(response(snapshot()))
    await loading
    expect(client.snapshot).toBeNull()
    const bad = new LiveClient({ fetch: vi.fn<typeof fetch>().mockResolvedValue(new Response('{bad')) })
    await bad.refresh()
    expect(bad.error).not.toBeNull()
    expect(bad.canControl).toBe(false)
    bad.dispose()
  })
})

describe('typed Stage 2 scenario configuration', () => {
  const withConfiguration = (configuration: unknown) => ({
    ...snapshot(),
    scenario: { id: 'lab', title: 'Laboratory', configuration },
  })

  it('still loads a snapshot that predates the additive configuration member', () => {
    const parsed = parseLiveSnapshot(snapshot())
    expect(parsed.ok).toBe(true)
    if (!parsed.ok) throw new Error(parsed.error)
    expect(parsed.snapshot.scenario.configuration).toBeUndefined()
    expect(Object.hasOwn(parsed.snapshot.scenario, 'configuration')).toBe(false)
  })

  it('reads the optional regime table and refuses a malformed one', () => {
    const table = { version: 1, period_ticks: 4, employers: [] }
    const parsed = parseLiveSnapshot(withConfiguration({
      ...liveConfigurationFixture(), regime: { revision: 1, config: table },
    }))
    expect(parsed.ok).toBe(true)
    if (!parsed.ok) throw new Error(parsed.error)
    expect(parsed.snapshot.scenario.configuration?.regime).toEqual({ revision: 1, config: table })
    // A server that predates the regime member still loads.
    const older = parseLiveSnapshot(withConfiguration(liveConfigurationFixture()))
    expect(older.ok).toBe(true)
    for (const regime of [{ revision: -1, config: null }, { revision: 0 }, { revision: 0, config: [] }, 3])
      expect(parseLiveSnapshot(withConfiguration({ ...liveConfigurationFixture(), regime })).ok).toBe(false)
  })

  it('parses the live configurations and the metadata that describes them', () => {
    const raw = liveConfigurationFixture()
    const parsed = parseLiveSnapshot(withConfiguration(raw))
    expect(parsed.ok).toBe(true)
    if (!parsed.ok) throw new Error(parsed.error)
    const configuration = parsed.snapshot.scenario.configuration
    expect(configuration?.pipeline_version).toBe(2)
    expect(configuration?.travel.revision).toBe(0)
    expect(configuration?.planner.config?.period_ticks).toBe(4)
    expect(configuration?.prices.multipliers).toEqual({ market: 300 })
    const prices = configuration?.metadata.sections.find((section) => section.id === 'prices')
    expect(prices?.command).toBe('set_prices')
    expect(prices?.body).toBe('config')
    expect(prices?.declared).toBe(true)
    expect(prices?.parameters[0]).toMatchObject({ pointer: '/period_ticks', type: 'integer', min: 1, max: 64, value: 4, default: 4 })
    expect(prices?.rules.length).toBeGreaterThan(0)
  })

  it('accepts a signed integer parameter, and a negative bound on nothing else', () => {
    const signed = { pointer: '/recovery/0/flight/at_most', group: 'recovery servitude', type: 'integer', unit: 'trait points', min: -100, max: 100, value: -20, default: -20 }
    const withParameter = (parameter: unknown) => {
      const raw: any = clone(liveConfigurationFixture())
      raw.metadata.sections.find((candidate: any) => candidate.id === 'travel').parameters.push(parameter)
      return parseLiveSnapshot(withConfiguration(raw))
    }
    const parsed = withParameter(signed)
    expect(parsed.ok).toBe(true)
    if (!parsed.ok) throw new Error(parsed.error)
    const travel = parsed.snapshot.scenario.configuration?.metadata.sections.find((section) => section.id === 'travel')
    expect(travel?.parameters.at(-1)).toMatchObject({ min: -100, max: 100, value: -20 })
    expect(withParameter({ ...signed, value: -101 }).ok).toBe(false)
    expect(withParameter({ ...signed, min: -100.5 }).ok).toBe(false)
    expect(withParameter({ ...signed, type: 'quantity', unit: 'scaled 1/1000', value: 5, default: 5 }).ok).toBe(false)
  })

  it('accepts an undeclared section as declared false with no parameters', () => {
    const parsed = parseLiveSnapshot(withConfiguration(undeclaredLiveConfigurationFixture()))
    expect(parsed.ok).toBe(true)
    if (!parsed.ok) throw new Error(parsed.error)
    for (const section of parsed.snapshot.scenario.configuration?.metadata.sections ?? []) {
      expect(section.declared).toBe(false)
      expect(section.parameters).toEqual([])
    }
  })

  const mutate = (change: (raw: any) => void) => {
    const raw: any = clone(liveConfigurationFixture())
    change(raw)
    return raw
  }
  const section = (raw: any, id: string) =>
    raw.metadata.sections.find((candidate: any) => candidate.id === id)

  const invalidCases: Array<[string, unknown]> = [
    ['null member', null],
    ['empty object', {}],
    ['fractional pipeline version', { ...liveConfigurationFixture(), pipeline_version: 1.5 }],
    ['travel without policy', { ...liveConfigurationFixture(), travel: { revision: 0 } }],
    ['planner config is an array', { ...liveConfigurationFixture(), planner: { revision: 0, config: [] } }],
    ['negative multiplier', { ...liveConfigurationFixture(), prices: { revision: 0, config: null, multipliers: { market: -1 } } }],
    ['metadata schema 2', mutate((raw) => { raw.metadata.schema_version = 2 })],
    ['duplicate section id', mutate((raw) => { raw.metadata.sections[1].id = 'travel' })],
    ['fractional revision', mutate((raw) => { section(raw, 'travel').revision = 1.5 })],
    ['relative pointer', mutate((raw) => { section(raw, 'travel').parameters[0].pointer = 'urgency_threshold' })],
    ['unknown type', mutate((raw) => { section(raw, 'travel').parameters[0].type = 'float' })],
    ['min above max', mutate((raw) => { section(raw, 'travel').parameters[0].min = 99 })],
    ['default outside bounds', mutate((raw) => { section(raw, 'travel').parameters[1].default = 101 })],
    ['fractional integer value', mutate((raw) => { section(raw, 'travel').parameters[2].value = 4.5 })],
    ['boolean sent as text', mutate((raw) => { section(raw, 'travel').parameters[4].value = 'true' })],
    ['duplicate pointer', mutate((raw) => { section(raw, 'travel').parameters.push({ ...section(raw, 'travel').parameters[0] }) })],
    ['empty choices', mutate((raw) => { section(raw, 'planner').parameters[7].choices = [] })],
    ['value outside choices', mutate((raw) => { section(raw, 'planner').parameters[7].value = 'gold' })],
    ['undeclared with parameters', mutate((raw) => { section(raw, 'planner').declared = false })],
    ['quantity below min', mutate((raw) => { section(raw, 'prices').parameters[1].min = 5_000 })],
    ['rules not text', mutate((raw) => { section(raw, 'prices').rules = [1] })],
  ]
  it.each(invalidCases)('rejects a malformed present configuration instead of treating it as absent: %s', (_label, configuration) => {
    const parsed = parseLiveSnapshot(withConfiguration(configuration))
    expect(parsed.ok).toBe(false)
    if (parsed.ok) throw new Error('Invalid configuration was accepted')
    expect(parsed.error.length).toBeGreaterThan(0)
  })
})
