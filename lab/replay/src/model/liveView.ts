/**
 * Live shell navigation state: the documented tabs (doc 09 §3), the URL hash
 * that carries the active tab plus the shared selection, and the keyboard
 * shortcuts. Pure functions only; the component renders what these return and
 * never decides a domain fact.
 */

import { formatTile, parseTile, type MapTile } from './mapSelection'

export const LIVE_TABS = [
  'overview', 'map', 'people', 'economy', 'institutions', 'events', 'debug',
] as const
export type LiveTab = (typeof LIVE_TABS)[number]

export const LIVE_TAB_LABELS: Readonly<Record<LiveTab, string>> = {
  overview: 'Overview',
  map: 'Map',
  people: 'People',
  economy: 'Economy',
  institutions: 'Institutions',
  events: 'Events',
  debug: 'Debug',
}

/** Shortcut digits map to the tabs in the order they are shown. */
export const TAB_DIGITS: Readonly<Record<string, LiveTab>> = {
  '1': 'overview',
  '2': 'map',
  '3': 'people',
  '4': 'economy',
  '5': 'institutions',
  '6': 'events',
  '7': 'debug',
}

export function isLiveTab(value: unknown): value is LiveTab {
  return typeof value === 'string' && (LIVE_TABS as readonly string[]).includes(value)
}

export interface LiveView {
  readonly tab: LiveTab
  /** Person id selected in the inspector, or null when nothing is selected. */
  readonly person: number | null
  /** Shared tick cursor; null means no tick is selected. */
  readonly tick: number | null
  /** Selected tile, or null/absent when nothing is selected. One selection at a time. */
  readonly tile?: MapTile | null
  /**
   * "Only records at cursor" for the tick-stamped panels. Absent means off, so
   * a hash written before this round keeps its exact meaning.
   */
  readonly onlyAtCursor?: boolean
}

function count(value: string | null): number | null {
  if (value === null || !/^\d+$/.test(value)) return null
  const parsed = Number(value)
  return Number.isSafeInteger(parsed) ? parsed : null
}

/**
 * Read the live view from a location hash. Only the three known parameters are
 * honoured; an unknown tab falls back to the overview rather than rendering a
 * blank shell, and a malformed id is dropped instead of coerced.
 */
export function parseViewHash(hash: string): LiveView {
  const text = hash.startsWith('#') ? hash.slice(1) : hash
  const params = new URLSearchParams(text)
  const tab = params.get('tab')
  const person = count(params.get('person'))
  const tile = parseTile(params.get('tile'))
  const view: LiveView = {
    tab: isLiveTab(tab) ? tab : 'overview',
    person,
    tick: count(params.get('tick')),
    // The map renders one selection kind; a stale hash with both keeps the
    // person, exactly as the shell's own selection state does.
    tile: person === null ? tile : null,
  }
  // Only the literal `1` turns the filter on; any other value is ignored.
  return params.get('onlyAtCursor') === '1' ? { ...view, onlyAtCursor: true } : view
}

/** Serialise the live view; absent selections are simply omitted. */
export function viewHash(view: LiveView): string {
  const params = new URLSearchParams()
  params.set('tab', view.tab)
  if (view.person !== null) params.set('person', String(view.person))
  if (view.tick !== null) params.set('tick', String(view.tick))
  if (view.tile !== null && view.tile !== undefined) params.set('tile', formatTile(view.tile))
  if (view.onlyAtCursor === true) params.set('onlyAtCursor', '1')
  return `#${params.toString()}`
}

export function tabForKey(key: string): LiveTab | null {
  return TAB_DIGITS[key] ?? null
}

export interface ShortcutTarget {
  readonly tagName?: string
  readonly isContentEditable?: boolean
}

export interface ShortcutEvent {
  readonly key: string
  readonly target?: ShortcutTarget | null
  readonly ctrlKey?: boolean
  readonly metaKey?: boolean
  readonly altKey?: boolean
  /** Shift is not a browser-only modifier here: shift+bracket steps the cursor. */
  readonly shiftKey?: boolean
  readonly repeat?: boolean
}

export type Shortcut =
  | { readonly kind: 'tab'; readonly tab: LiveTab }
  | { readonly kind: 'toggle' }
  | { readonly kind: 'step'; readonly ticks: number }
  | { readonly kind: 'cursor'; readonly direction: 'previous' | 'next' }
  /** Step the presentation-only cursor by exactly one tick. */
  | { readonly kind: 'cursor-step'; readonly ticks: number }

const FIELD_TAGS = new Set(['INPUT', 'TEXTAREA', 'SELECT'])

/**
 * True when a key event belongs to a form field or to the browser (a modified
 * key such as `Ctrl+1`), so no shell shortcut may act on it. Both the live and
 * the replay shells guard with this, so they ignore typing the same way.
 */
export function shortcutBlocked(event: ShortcutEvent): boolean {
  if (event.ctrlKey || event.metaKey || event.altKey) return true
  const target = event.target
  if (target) {
    if (target.isContentEditable === true) return true
    const tag = target.tagName?.toUpperCase()
    if (tag !== undefined && FIELD_TAGS.has(tag)) return true
  }
  return false
}

/**
 * Resolve one key event into a shell action. Typing in a field always wins, and
 * a modified key belongs to the browser (`Ctrl+1` is a tab switch there).
 */
export function resolveShortcut(event: ShortcutEvent): Shortcut | null {
  if (shortcutBlocked(event)) return null
  if (event.key === ' ') {
    return event.repeat === true ? null : { kind: 'toggle' }
  }
  if (event.key === '.') return { kind: 'step', ticks: 1 }
  // Shift+bracket steps the presentation-only cursor one tick at a time; the
  // unshifted bracket still jumps between ticks that recorded an event.
  if (event.key === '[') {
    return event.shiftKey === true
      ? { kind: 'cursor-step', ticks: -1 }
      : { kind: 'cursor', direction: 'previous' }
  }
  if (event.key === ']') {
    return event.shiftKey === true
      ? { kind: 'cursor-step', ticks: 1 }
      : { kind: 'cursor', direction: 'next' }
  }
  const tab = tabForKey(event.key)
  return tab === null ? null : { kind: 'tab', tab }
}
