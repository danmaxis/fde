import { computed, effectScope, nextTick, ref } from 'vue'
import { describe, expect, it, vi } from 'vitest'

import { parseEventPage, type EventQuery, type HistoryResult } from './eventTimelineHistory'
import { CursorHistory } from './tickCursorHistory'

/**
 * The cursor-tick read: when the cursor predates the snapshot window, the shell
 * reads that tick once per (instance, tick) and replaces the round-5 boundary
 * notice with real counts. A failed read keeps the notice and says why.
 */
const page = (ids: readonly number[], tick: number, nextAfter: number | null = null) => ({
  schema_version: 1, instance_id: 'epoch-a', state_version: 9, tick: 14,
  events: ids.map((id) => ({ id, tick, kind: 'decision', actor: 1 })),
  next_after: nextAfter, total_matching: ids.length,
})

const ok = (body: unknown): HistoryResult<unknown> => {
  const parsed = parseEventPage(body)
  if (!parsed.ok) throw new Error(parsed.error)
  return { ok: true, value: parsed.value }
}

function harness(notice: string | null = 'Tick 1 is older than the returned event window (oldest 5)') {
  const cursorTick = ref<number | null>(1)
  const windowNotice = computed(() => notice)
  const windowMinTick = computed<number | null>(() => (notice === null ? 5 : 5))
  const instanceId = computed(() => 'epoch-a')
  const scope = effectScope()
  const fetcher = vi.fn<(query: EventQuery) => Promise<HistoryResult<unknown>>>(
    async () => ok(page([10, 11], 1)),
  )
  const history = scope.run(() => new CursorHistory({
    fetcher: fetcher as never, cursorTick, windowNotice, windowMinTick, instanceId,
  }))!
  return { history, fetcher, cursorTick, scope }
}

describe('CursorHistory', () => {
  it('reads the cursor tick and drops the boundary notice once the records are known', async () => {
    const { history, fetcher, scope } = harness()
    await vi.waitFor(() => expect(history.state.value.status).toBe('ready'))
    expect(fetcher).toHaveBeenCalledWith(expect.objectContaining({ fromTick: 1, toTick: 1 }))
    expect(history.events.value.map((event) => (event as { id: number }).id)).toEqual([10, 11])
    expect(history.notice.value).toBeNull()
    expect(history.countWindowMin.value).toBe(1)
    scope.stop()
  })

  it('says a tick really recorded none instead of repeating the window notice', async () => {
    const { history, scope } = harness()
    await vi.waitFor(() => expect(history.state.value.status).toBe('ready'))
    history.state.value = { ...history.state.value, events: [] }
    expect(history.notice.value).toBeNull()
    expect(history.events.value).toEqual([])
    scope.stop()
  })

  it('never reads while the cursor is inside the window', async () => {
    const cursorTick = ref<number | null>(7)
    const windowNotice = computed<string | null>(() => null)
    const windowMinTick = computed<number | null>(() => 5)
    const instanceId = computed(() => 'epoch-a')
    const fetcher = vi.fn()
    const scope = effectScope()
    const history = scope.run(() => new CursorHistory({
      fetcher: fetcher as never, cursorTick, windowNotice, windowMinTick, instanceId,
    }))!
    await nextTick()
    expect(fetcher).not.toHaveBeenCalled()
    expect(history.notice.value).toBeNull()
    expect(history.countWindowMin.value).toBe(5)
    scope.stop()
  })

  it('keeps the notice and names the failure when the read fails', async () => {
    const cursorTick = ref<number | null>(1)
    const windowNotice = computed(() => 'Tick 1 is older than the returned event window (oldest 5)')
    const windowMinTick = computed<number | null>(() => 5)
    const instanceId = computed(() => 'epoch-a')
    const scope = effectScope()
    const history = scope.run(() => new CursorHistory({
      fetcher: (async () => ({ ok: false, error: 'History HTTP 400: INVALID_EVENT_QUERY' })) as never,
      cursorTick, windowNotice, windowMinTick, instanceId,
    }))!
    await vi.waitFor(() => expect(history.state.value.status).toBe('failed'))
    expect(history.notice.value).toContain('older than the returned event window (oldest 5)')
    expect(history.notice.value).toContain('INVALID_EVENT_QUERY')
    expect(history.notice.value).toContain('unknown, not empty')
    expect(history.events.value).toEqual([])
    scope.stop()
  })

  it('reads once per tick and discards a superseded response', async () => {
    const cursorTick = ref<number | null>(1)
    const windowNotice = computed(() => 'older than the returned event window (oldest 5)')
    const windowMinTick = computed<number | null>(() => 5)
    const instanceId = computed(() => 'epoch-a')
    const resolvers: ((value: HistoryResult<unknown>) => void)[] = []
    const fetcher = vi.fn(() => new Promise<HistoryResult<unknown>>((resolve) => { resolvers.push(resolve) }))
    const scope = effectScope()
    const history = scope.run(() => new CursorHistory({
      fetcher: fetcher as never, cursorTick, windowNotice, windowMinTick, instanceId,
    }))!
    await vi.waitFor(() => expect(fetcher).toHaveBeenCalledTimes(1))
    cursorTick.value = 2
    await nextTick()
    expect(fetcher).toHaveBeenCalledTimes(2)
    // The stale tick-1 answer must not replace the tick-2 read.
    resolvers[0]?.(ok(page([10], 1)))
    await nextTick()
    expect(history.state.value.tick).toBe(2)
    expect(history.state.value.status).toBe('loading')
    resolvers[1]?.(ok(page([20], 2)))
    await vi.waitFor(() => expect(history.state.value.status).toBe('ready'))
    expect(history.state.value.tick).toBe(2)
    expect(history.events.value.map((event) => (event as { id: number }).id)).toEqual([20])
    // Re-selecting the same tick does not start a third read.
    cursorTick.value = 2
    await nextTick()
    expect(fetcher).toHaveBeenCalledTimes(2)
    scope.stop()
  })

  it('says when a tick is only partly loaded', async () => {
    const cursorTick = ref<number | null>(1)
    const windowNotice = computed(() => 'older than the returned event window (oldest 5)')
    const windowMinTick = computed<number | null>(() => 5)
    const instanceId = computed(() => 'epoch-a')
    const scope = effectScope()
    const history = scope.run(() => new CursorHistory({
      fetcher: (async () => ok(page([10], 1, 10))) as never,
      cursorTick, windowNotice, windowMinTick, instanceId, maxPages: 1,
    }))!
    await vi.waitFor(() => expect(history.state.value.status).toBe('ready'))
    expect(history.state.value.truncated).toBe(true)
    expect(history.notice.value).toContain('at least one more page is not')
    scope.stop()
  })
})
