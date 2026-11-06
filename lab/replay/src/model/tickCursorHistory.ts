/**
 * Cursor-tick history for the live shell.
 *
 * The snapshot only returns a bounded event window. When the presentation-only
 * cursor predates it, the tab counts, the person inspector and the Events
 * timeline read that tick's real records through `GET /api/v1/events`. The read
 * is GET-only, cached per instance and tick, and never starts one tick's read
 * for another: a superseded response is discarded.
 *
 * The round-5 "older than the returned event window" notice is kept only while
 * the read is pending or when it failed. Once the tick was read, an empty list
 * is a *known* "recorded none".
 */
import { computed, ref, watch, type ComputedRef, type Ref } from 'vue'

import { fetchTickEvents, initialTickEvents, loadingTickEvents, type EventFetcher, type TickEvents } from './eventTimelineHistory'

export interface CursorHistorySources {
  /** Read-only event page fetcher (always a GET). */
  readonly fetcher: EventFetcher
  readonly cursorTick: Ref<number | null>
  /** The round-5 window notice, or null inside (or after) the window. */
  readonly windowNotice: ComputedRef<string | null>
  /** Oldest tick the snapshot window still carries. */
  readonly windowMinTick: ComputedRef<number | null>
  readonly instanceId: ComputedRef<string | null>
  /** Pages one tick may be read in; the default keeps a tick truthful. */
  readonly maxPages?: number
}

export class CursorHistory {
  readonly state = ref<TickEvents>(initialTickEvents())
  private request = 0
  /** The tick's records, once read. Empty while pending, failed or inside the window. */
  readonly events = computed<readonly unknown[]>(() =>
    (this.state.value.status === 'ready' ? this.state.value.events : []))
  /** The boundary phrase the counts, the chip and the panels share. */
  readonly notice = computed<string | null>(() => {
    const notice = this.sources.windowNotice.value
    if (notice === null) return null
    const history = this.state.value
    const cursor = this.sources.cursorTick.value
    if (history.tick === cursor && history.status === 'ready') {
      if (!history.truncated) return null
      return `Tick ${cursor}: ${history.events.length} records are loaded; at least one more page is not.`
    }
    if (history.tick === cursor && history.status === 'failed') {
      return `${notice}. The history read failed (${history.error}); this tick is unknown, not empty.`
    }
    return notice
  })
  /**
   * The count phrase's window boundary. Once the cursor tick was read the
   * cursor is inside the known range, so the phrase reports real counts.
   */
  readonly countWindowMin = computed<number | null>(() => {
    const history = this.state.value
    const cursor = this.sources.cursorTick.value
    const windowMin = this.sources.windowMinTick.value
    if (cursor !== null && history.tick === cursor && history.status === 'ready') {
      return windowMin === null ? cursor : Math.min(windowMin, cursor)
    }
    return windowMin
  })

  constructor(private readonly sources: CursorHistorySources) {
    watch([sources.windowNotice, sources.cursorTick, sources.instanceId], () => this.refresh(), { immediate: true })
  }

  /** Read the cursor tick when (and only when) it predates the window. */
  private refresh(): void {
    const tick = this.sources.cursorTick.value
    const instance = this.sources.instanceId.value
    if (tick === null || instance === null || this.sources.windowNotice.value === null) {
      this.request += 1
      this.state.value = initialTickEvents()
      return
    }
    if (this.state.value.tick === tick && this.state.value.status !== 'loading') return
    const request = ++this.request
    this.state.value = loadingTickEvents(tick)
    void fetchTickEvents(this.sources.fetcher, tick, this.sources.maxPages).then((state) => {
      if (request !== this.request || this.sources.instanceId.value !== instance) return
      this.state.value = state
    })
  }
}
