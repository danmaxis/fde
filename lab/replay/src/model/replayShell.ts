/**
 * Replay-shell navigation state: the six tabs that show recorded data only,
 * the URL hash that carries the active tab plus the 1-based frame position, and
 * the `1`–`6` shortcuts. Pure functions only; the components render what these
 * return and never decide a domain fact.
 *
 * The live shell keeps its own seven-tab contract in `liveView.ts`; the replay
 * viewer mirrors the layout but never offers a tab the export cannot fill.
 */

import { resolveShortcut, shortcutBlocked, type ShortcutEvent } from './liveView'

export const REPLAY_TABS = [
  'overview', 'accounts', 'inspector', 'scheduled-work', 'evidence', 'map',
] as const
export type ReplayTab = (typeof REPLAY_TABS)[number]

export const REPLAY_TAB_LABELS: Readonly<Record<ReplayTab, string>> = {
  overview: 'Overview',
  accounts: 'Accounts',
  inspector: 'Inspector',
  'scheduled-work': 'Scheduled work',
  evidence: 'Evidence',
  map: 'Map',
}

/** Shortcut digits map to the tabs in the order they are shown. */
export const REPLAY_TAB_DIGITS: Readonly<Record<string, ReplayTab>> = {
  '1': 'overview',
  '2': 'accounts',
  '3': 'inspector',
  '4': 'scheduled-work',
  '5': 'evidence',
  '6': 'map',
}

export function isReplayTab(value: unknown): value is ReplayTab {
  return typeof value === 'string' && (REPLAY_TABS as readonly string[]).includes(value)
}

export interface ReplayView {
  readonly tab: ReplayTab
  /** 1-based position in the exported frame order; frame 0 is not a thing. */
  readonly frame: number
}

function count(value: string | null): number | null {
  if (value === null || !/^\d+$/.test(value)) return null
  const parsed = Number(value)
  return Number.isSafeInteger(parsed) ? parsed : null
}

/**
 * Read the replay view from a location hash. An unknown tab falls back to the
 * overview rather than rendering a blank shell, and the frame is clamped into
 * the recorded range instead of being coerced to a frame the export lacks.
 */
export function parseReplayHash(hash: string, total: number): ReplayView {
  const text = hash.startsWith('#') ? hash.slice(1) : hash
  const params = new URLSearchParams(text)
  const tab = params.get('tab')
  const limit = Number.isSafeInteger(total) && total > 0 ? total : 1
  const requested = count(params.get('frame')) ?? 1
  return {
    tab: isReplayTab(tab) ? tab : 'overview',
    frame: Math.min(limit, Math.max(1, requested)),
  }
}

/** Serialise the replay view. The frame is always written, never implied. */
export function replayHash(view: ReplayView): string {
  const params = new URLSearchParams()
  params.set('tab', view.tab)
  params.set('frame', String(view.frame))
  return `#${params.toString()}`
}

export function replayTabForKey(key: string): ReplayTab | null {
  return REPLAY_TAB_DIGITS[key] ?? null
}

/**
 * Resolve one key event into a replay tab. The field-focus and modifier guards
 * are inherited from the live shell so both viewers ignore typing and browser
 * shortcuts the same way. This resolver names tabs only; the playback keys are
 * resolved by `resolveReplayAction` below.
 */
export function resolveReplayShortcut(event: ShortcutEvent): ReplayTab | null {
  const shortcut = resolveShortcut(event)
  if (shortcut === null || shortcut.kind !== 'tab') return null
  return replayTabForKey(event.key)
}

/**
 * The keys the replay viewer implements. Recorded frames can repeat a tick, so
 * `.` and `,` move one *frame*, while `[` and `]` move to the next frame whose
 * tick differs; the selected frame's tick is the replay cursor. Nothing here
 * fetches or mutates: the viewer is read-only playback of recorded frames.
 */
export const REPLAY_SHORTCUTS =
  'Press 1–6 to switch tabs. Space plays or pauses recorded playback, period steps one frame forward, comma steps one frame back, and brackets move to the next or previous frame at a different tick. The selected frame tick is the cursor.'

export type ReplayAction =
  | { readonly kind: 'tab'; readonly tab: ReplayTab }
  | { readonly kind: 'play' }
  | { readonly kind: 'frame-step'; readonly delta: number }
  | { readonly kind: 'tick-step'; readonly direction: 'previous' | 'next' }

/**
 * Resolve one key event into a replay action. Typing in a field and a
 * browser-modified key are ignored exactly as the live shell ignores them, so
 * the replay viewer never steals a keystroke from the form it is not using.
 */
export function resolveReplayAction(event: ShortcutEvent): ReplayAction | null {
  if (shortcutBlocked(event)) return null
  if (event.key === ' ') return event.repeat === true ? null : { kind: 'play' }
  if (event.key === '.') return { kind: 'frame-step', delta: 1 }
  if (event.key === ',') return { kind: 'frame-step', delta: -1 }
  if (event.key === '[') return { kind: 'tick-step', direction: 'previous' }
  if (event.key === ']') return { kind: 'tick-step', direction: 'next' }
  const tab = replayTabForKey(event.key)
  return tab === null ? null : { kind: 'tab', tab }
}

/**
 * The next or previous frame whose recorded tick differs from the current
 * frame's tick, or the current index when no other tick is reachable. Frames
 * are never reordered and no tick is invented.
 */
export function frameIndexAtDifferentTick(
  frames: readonly { readonly tick: number }[],
  index: number,
  direction: 'previous' | 'next',
): number {
  const current = frames[index]
  if (current === undefined) return index
  if (direction === 'next') {
    for (let next = index + 1; next < frames.length; next += 1) {
      if (frames[next]?.tick !== current.tick) return next
    }
    return index
  }
  for (let previous = index - 1; previous >= 0; previous -= 1) {
    if (frames[previous]?.tick !== current.tick) return previous
  }
  return index
}
