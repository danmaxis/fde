/**
 * Replay-shell navigation state: the five tabs that show recorded data only,
 * the URL hash that carries the active tab plus the 1-based frame position, and
 * the `1`–`5` shortcuts. Pure functions only; the components render what these
 * return and never decide a domain fact.
 *
 * The live shell keeps its own seven-tab contract in `liveView.ts`; the replay
 * viewer mirrors the layout but never offers a tab the export cannot fill.
 */

import { resolveShortcut, type ShortcutEvent } from './liveView'

export const REPLAY_TABS = [
  'overview', 'accounts', 'inspector', 'scheduled-work', 'evidence',
] as const
export type ReplayTab = (typeof REPLAY_TABS)[number]

export const REPLAY_TAB_LABELS: Readonly<Record<ReplayTab, string>> = {
  overview: 'Overview',
  accounts: 'Accounts',
  inspector: 'Inspector',
  'scheduled-work': 'Scheduled work',
  evidence: 'Evidence',
}

/** Shortcut digits map to the tabs in the order they are shown. */
export const REPLAY_TAB_DIGITS: Readonly<Record<string, ReplayTab>> = {
  '1': 'overview',
  '2': 'accounts',
  '3': 'inspector',
  '4': 'scheduled-work',
  '5': 'evidence',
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
 * shortcuts the same way; playback keys stay with the on-screen controls.
 */
export function resolveReplayShortcut(event: ShortcutEvent): ReplayTab | null {
  const shortcut = resolveShortcut(event)
  if (shortcut === null || shortcut.kind !== 'tab') return null
  return replayTabForKey(event.key)
}
