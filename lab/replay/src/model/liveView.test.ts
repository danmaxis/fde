import { describe, expect, it } from 'vitest'

import {
  LIVE_TABS,
  LIVE_TAB_LABELS,
  parseViewHash,
  resolveShortcut,
  tabForKey,
  viewHash,
} from './liveView'

/**
 * The live shell's navigation contract: seven tabs from doc 09 §3, the active
 * tab (and nothing else invented) in the URL hash, and the documented keyboard
 * shortcuts. Everything here is pure so the component stays a thin renderer.
 */
describe('live tab identity', () => {
  it('exposes the seven documented tabs in order with human labels', () => {
    expect(LIVE_TABS).toEqual([
      'overview', 'map', 'people', 'economy', 'institutions', 'events', 'debug',
    ])
    expect(LIVE_TAB_LABELS.map).toBe('Map')
    expect(LIVE_TAB_LABELS.debug).toBe('Debug')
    expect(Object.keys(LIVE_TAB_LABELS)).toEqual([...LIVE_TABS])
  })
})

describe('view hash routing', () => {
  it('round-trips the active tab through the URL hash', () => {
    for (const tab of LIVE_TABS) {
      expect(parseViewHash(viewHash({ tab, person: null, tick: null })).tab).toBe(tab)
    }
    expect(viewHash({ tab: 'economy', person: null, tick: null })).toBe('#tab=economy')
  })

  it('defaults to the overview tab for an absent or unknown hash', () => {
    expect(parseViewHash('').tab).toBe('overview')
    expect(parseViewHash('#').tab).toBe('overview')
    expect(parseViewHash('#tab=nonsense').tab).toBe('overview')
    expect(parseViewHash('#tab=../../etc').tab).toBe('overview')
  })

  it('keeps a selected person and the shared tick cursor in the hash', () => {
    const hash = viewHash({ tab: 'people', person: 7, tick: 12 })
    expect(hash).toBe('#tab=people&person=7&tick=12')
    expect(parseViewHash(hash)).toEqual({ tab: 'people', person: 7, tick: 12, tile: null })
  })

  it('round-trips a selected tile through the same hash', () => {
    const region = viewHash({ tab: 'map', person: null, tick: null, tile: { region: 3, x: null, y: null } })
    expect(region).toBe('#tab=map&tile=3')
    expect(parseViewHash(region)).toEqual({ tab: 'map', person: null, tick: null, tile: { region: 3, x: null, y: null } })
    const local = viewHash({ tab: 'map', person: null, tick: null, tile: { region: 3, x: 4, y: 5 } })
    expect(local).toBe('#tab=map&tile=3.4.5')
    expect(parseViewHash(local).tile).toEqual({ region: 3, x: 4, y: 5 })
  })

  it('keeps a single selection: a person wins over a stale tile in the same hash', () => {
    const parsed = parseViewHash('#tab=map&person=2&tile=3.4.5')
    expect(parsed.person).toBe(2)
    expect(parsed.tile).toBeNull()
    expect(parseViewHash('#tab=map&tile=nonsense').tile).toBeNull()
    expect(parseViewHash('#tab=map&tile=0').tile).toBeNull()
  })

  it('drops malformed selection values instead of coercing them', () => {
    expect(parseViewHash('#tab=people&person=abc').person).toBeNull()
    expect(parseViewHash('#tab=people&person=-1').person).toBeNull()
    expect(parseViewHash('#tab=people&person=1.5').person).toBeNull()
    expect(parseViewHash('#tab=events&tick=x').tick).toBeNull()
    expect(parseViewHash('#tab=events&tick=99999999999999999999').tick).toBeNull()
  })

  it('round-trips the only-at-cursor filter through the same hash', () => {
    const hash = viewHash({ tab: 'economy', person: null, tick: 12, onlyAtCursor: true })
    expect(hash).toBe('#tab=economy&tick=12&onlyAtCursor=1')
    expect(parseViewHash(hash).onlyAtCursor).toBe(true)
    expect(parseViewHash(hash).tick).toBe(12)
    // Off (or absent) stays out of the hash, so existing links are unchanged.
    expect(viewHash({ tab: 'economy', person: null, tick: 12 })).toBe('#tab=economy&tick=12')
    expect(parseViewHash('#tab=economy&onlyAtCursor=0').onlyAtCursor).toBeUndefined()
    expect(parseViewHash('#tab=economy&onlyAtCursor=yes').onlyAtCursor).toBeUndefined()
  })

  it('ignores unrelated hash parameters', () => {
    expect(parseViewHash('#tab=map&zoom=3&person=2').tab).toBe('map')
    expect(parseViewHash('#tab=map&zoom=3&person=2').person).toBe(2)
  })
})

describe('keyboard shortcuts', () => {
  const body = { tagName: 'BODY', isContentEditable: false }

  it('maps number keys 1-7 to the tabs in order', () => {
    LIVE_TABS.forEach((tab, index) => {
      expect(tabForKey(String(index + 1))).toBe(tab)
    })
    expect(resolveShortcut({ key: '3', target: body })).toEqual({ kind: 'tab', tab: 'people' })
  })

  it('ignores digits outside 1-7', () => {
    expect(tabForKey('0')).toBeNull()
    expect(tabForKey('8')).toBeNull()
    expect(tabForKey('9')).toBeNull()
    expect(resolveShortcut({ key: '0', target: body })).toBeNull()
  })

  it('moves the tick cursor with the bracket keys, presentation only', () => {
    // The shortcut names a cursor move, never a host or runtime command.
    expect(resolveShortcut({ key: '[', target: body })).toEqual({ kind: 'cursor', direction: 'previous' })
    expect(resolveShortcut({ key: ']', target: body })).toEqual({ kind: 'cursor', direction: 'next' })
    const shortcut = resolveShortcut({ key: ']', target: body })
    expect(Object.keys(shortcut ?? {})).toEqual(['kind', 'direction'])
    expect(shortcut).not.toHaveProperty('action')
    expect(shortcut).not.toHaveProperty('payload')
    expect(shortcut).not.toHaveProperty('command')
  })

  it('ignores bracket keys while focus is in a field', () => {
    for (const tagName of ['INPUT', 'TEXTAREA', 'SELECT']) {
      expect(resolveShortcut({ key: '[', target: { tagName, isContentEditable: false } })).toBeNull()
      expect(resolveShortcut({ key: ']', target: { tagName, isContentEditable: false } })).toBeNull()
    }
  })

  it('toggles playback on space and steps one tick on a period', () => {
    expect(resolveShortcut({ key: ' ', target: body })).toEqual({ kind: 'toggle' })
    expect(resolveShortcut({ key: '.', target: body })).toEqual({ kind: 'step', ticks: 1 })
  })

  it('ignores shortcuts while focus is in a field', () => {
    for (const tagName of ['INPUT', 'TEXTAREA', 'SELECT']) {
      expect(resolveShortcut({ key: ' ', target: { tagName, isContentEditable: false } })).toBeNull()
      expect(resolveShortcut({ key: '2', target: { tagName, isContentEditable: false } })).toBeNull()
      expect(resolveShortcut({ key: '.', target: { tagName, isContentEditable: false } })).toBeNull()
    }
    expect(resolveShortcut({ key: '2', target: { tagName: 'DIV', isContentEditable: true } })).toBeNull()
  })

  it('leaves modified key combinations to the browser', () => {
    for (const modifier of [{ ctrlKey: true }, { metaKey: true }, { altKey: true }]) {
      expect(resolveShortcut({ key: '1', target: body, ...modifier })).toBeNull()
      expect(resolveShortcut({ key: ' ', target: body, ...modifier })).toBeNull()
    }
  })

  it('ignores auto-repeat for the playback toggle', () => {
    expect(resolveShortcut({ key: ' ', target: body, repeat: true })).toBeNull()
    // A held number key may repeat harmlessly; the tab is already active.
    expect(resolveShortcut({ key: '2', target: body, repeat: true })).toEqual({ kind: 'tab', tab: 'map' })
  })

  it('steps the cursor exactly one tick on shift+bracket', () => {
    // Shift+[ / Shift+] step the presentation-only cursor, not the runtime.
    expect(resolveShortcut({ key: '[', target: body, shiftKey: true })).toEqual({ kind: 'cursor-step', ticks: -1 })
    expect(resolveShortcut({ key: ']', target: body, shiftKey: true })).toEqual({ kind: 'cursor-step', ticks: 1 })
    const shortcut = resolveShortcut({ key: ']', target: body, shiftKey: true })
    expect(Object.keys(shortcut ?? {})).toEqual(['kind', 'ticks'])
    expect(shortcut).not.toHaveProperty('action')
    expect(shortcut).not.toHaveProperty('payload')
    expect(shortcut).not.toHaveProperty('command')
  })

  it('keeps the unshifted bracket a jump between recorded ticks', () => {
    expect(resolveShortcut({ key: '[', target: body, shiftKey: false })).toEqual({ kind: 'cursor', direction: 'previous' })
    expect(resolveShortcut({ key: ']', target: body, shiftKey: false })).toEqual({ kind: 'cursor', direction: 'next' })
  })

  it('ignores shift+bracket while typing or with a browser modifier', () => {
    expect(resolveShortcut({ key: '[', target: { tagName: 'INPUT' }, shiftKey: true })).toBeNull()
    expect(resolveShortcut({ key: ']', target: body, shiftKey: true, ctrlKey: true })).toBeNull()
    expect(resolveShortcut({ key: ']', target: body, shiftKey: true, metaKey: true })).toBeNull()
    expect(resolveShortcut({ key: ']', target: body, shiftKey: true, altKey: true })).toBeNull()
  })
})
