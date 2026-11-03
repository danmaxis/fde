/**
 * Presentation state for the sticky live top bar, the tab strip and the Runtime
 * menu. Everything here is projected from the snapshot and client flags; no
 * domain fact is derived and nothing is invented when the snapshot omits it.
 */

export interface LiveTopBarView {
  readonly scenarioTitle: string
  readonly running: boolean
  readonly tick: number
  readonly stateVersion: number
  readonly speed: number
  /** True when the client may issue controls right now. */
  readonly canControl: boolean
  readonly pending: boolean
  readonly connected: boolean
  readonly streamConnected: boolean
  /** A retained snapshot after a connection/protocol error. */
  readonly stale: boolean
  /** Only when the snapshot really carries a calendar; otherwise null. */
  readonly day: number | null
  readonly hour: number | null
  /** Current step count the stepper will submit. */
  readonly step: number
}

/** How the shell advertises its keyboard shortcuts. */
export type ShortcutHint = 'below' | 'none'

export function connectionText(view: Pick<LiveTopBarView, 'connected' | 'streamConnected' | 'stale'>): string {
  if (!view.connected) return 'Disconnected / awaiting a valid snapshot'
  const transport = view.streamConnected ? 'SSE + snapshot polling' : 'Connected by snapshot'
  return view.stale ? `${transport} · retained snapshot — stale` : transport
}

export function playLabel(running: boolean): string {
  return running ? 'Pause' : 'Play'
}

/**
 * Read an optional calendar out of an already validated snapshot. The current
 * lab Worlds record ticks only, so this returns nulls and the bar omits the
 * fields instead of inventing a day/hour.
 */
export function readCalendar(snapshot: unknown): { day: number | null, hour: number | null } {
  if (typeof snapshot !== 'object' || snapshot === null) return { day: null, hour: null }
  const record = snapshot as Record<string, unknown>
  return { day: count(record.day), hour: count(record.hour) }
}

function count(value: unknown): number | null {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 ? value : null
}

/** Two-digit clock text for the hour, used only when the snapshot exposes it. */
export function hourText(hour: number): string {
  return String(hour).padStart(2, '0')
}
