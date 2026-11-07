import { describe, expect, it } from 'vitest'

import {
  REPLAY_SHORTCUTS,
  REPLAY_TABS,
  REPLAY_TAB_LABELS,
  frameIndexAtDifferentTick,
  parseReplayHash,
  replayHash,
  replayTabForKey,
  resolveReplayAction,
  resolveReplayShortcut,
} from './replayShell'

describe('replay tab shell', () => {
  it('lists the six recorded-data tabs in the documented order', () => {
    expect(REPLAY_TABS).toEqual([
      'overview', 'accounts', 'inspector', 'scheduled-work', 'evidence', 'map',
    ])
    expect(REPLAY_TAB_LABELS['scheduled-work']).toBe('Scheduled work')
    expect(REPLAY_TAB_LABELS.evidence).toBe('Evidence')
    expect(REPLAY_TAB_LABELS.map).toBe('Map')
    expect(REPLAY_TABS.at(-1)).toBe('map')
  })

  it('maps only the digits 1–6 to replay tabs', () => {
    expect(replayTabForKey('1')).toBe('overview')
    expect(replayTabForKey('5')).toBe('evidence')
    expect(replayTabForKey('6')).toBe('map')
    expect(replayTabForKey('7')).toBeNull()
    expect(replayTabForKey('0')).toBeNull()
  })
})

describe('parseReplayHash', () => {
  it('reads the tab and the 1-based frame position', () => {
    expect(parseReplayHash('#tab=evidence&frame=7', 13)).toEqual({ tab: 'evidence', frame: 7 })
  })

  it('falls back to the overview and the first frame when the hash is empty', () => {
    expect(parseReplayHash('', 13)).toEqual({ tab: 'overview', frame: 1 })
  })

  it('drops an unknown tab instead of rendering a blank shell', () => {
    expect(parseReplayHash('#tab=debug&frame=3', 13)).toEqual({ tab: 'overview', frame: 3 })
  })

  it('clamps the frame into the recorded range and never invents frame zero', () => {
    expect(parseReplayHash('#tab=accounts&frame=0', 13)).toEqual({ tab: 'accounts', frame: 1 })
    expect(parseReplayHash('#tab=accounts&frame=-4', 13)).toEqual({ tab: 'accounts', frame: 1 })
    expect(parseReplayHash('#tab=accounts&frame=999', 13)).toEqual({ tab: 'accounts', frame: 13 })
    expect(parseReplayHash('#tab=accounts&frame=abc', 13)).toEqual({ tab: 'accounts', frame: 1 })
  })

  it('round-trips through replayHash', () => {
    const view = { tab: 'inspector' as const, frame: 9 }
    expect(parseReplayHash(replayHash(view), 13)).toEqual(view)
    expect(replayHash(view)).toBe('#tab=inspector&frame=9')
  })

  it('restores the map tab from a hash', () => {
    expect(parseReplayHash('#tab=map&frame=7', 13)).toEqual({ tab: 'map', frame: 7 })
    expect(replayHash({ tab: 'map', frame: 2 })).toBe('#tab=map&frame=2')
  })
})

describe('resolveReplayShortcut', () => {
  it('switches tabs on an unmodified digit', () => {
    expect(resolveReplayShortcut({ key: '1' })).toBe('overview')
    expect(resolveReplayShortcut({ key: '4' })).toBe('scheduled-work')
  })

  it('ignores digits that belong to the live shell', () => {
    expect(resolveReplayShortcut({ key: '7' })).toBeNull()
  })

  it('offers the map tab on digit 6', () => {
    expect(resolveReplayShortcut({ key: '6' })).toBe('map')
  })

  it('ignores typing in a field and browser-modified keys', () => {
    expect(resolveReplayShortcut({ key: '2', target: { tagName: 'input' } })).toBeNull()
    expect(resolveReplayShortcut({ key: '2', target: { tagName: 'SELECT' } })).toBeNull()
    expect(resolveReplayShortcut({ key: '2', target: { isContentEditable: true } })).toBeNull()
    expect(resolveReplayShortcut({ key: '2', ctrlKey: true })).toBeNull()
    expect(resolveReplayShortcut({ key: '2', metaKey: true })).toBeNull()
    expect(resolveReplayShortcut({ key: '2', altKey: true })).toBeNull()
  })

  it('ignores playback keys the replay viewer does not implement', () => {
    expect(resolveReplayShortcut({ key: ' ' })).toBeNull()
    expect(resolveReplayShortcut({ key: '.' })).toBeNull()
    expect(resolveReplayShortcut({ key: '[' })).toBeNull()
  })
})

/**
 * The playback shortcuts. recorded frames can repeat a tick, so `.` and `,`
 * move one *frame* while `[` and `]` move to the next frame whose tick
 * differs; the selected frame's tick is the replay cursor.
 */
describe('replay frame stepping by tick', () => {
  const frames = [{ tick: 0 }, { tick: 0 }, { tick: 10 }, { tick: 10 }, { tick: 20 }]

  it('moves to the next frame whose tick differs', () => {
    expect(frameIndexAtDifferentTick(frames, 0, 'next')).toBe(2)
    expect(frameIndexAtDifferentTick(frames, 1, 'next')).toBe(2)
    expect(frameIndexAtDifferentTick(frames, 2, 'next')).toBe(4)
  })

  it('moves to the previous frame whose tick differs', () => {
    expect(frameIndexAtDifferentTick(frames, 4, 'previous')).toBe(3)
    expect(frameIndexAtDifferentTick(frames, 3, 'previous')).toBe(1)
    expect(frameIndexAtDifferentTick(frames, 2, 'previous')).toBe(1)
  })

  it('stays on the frame when no other tick is reachable', () => {
    expect(frameIndexAtDifferentTick(frames, 4, 'next')).toBe(4)
    expect(frameIndexAtDifferentTick(frames, 0, 'previous')).toBe(0)
    expect(frameIndexAtDifferentTick([{ tick: 7 }, { tick: 7 }], 0, 'next')).toBe(0)
    expect(frameIndexAtDifferentTick([], 0, 'next')).toBe(0)
    expect(frameIndexAtDifferentTick(frames, 9, 'next')).toBe(9)
  })
})

describe('resolveReplayAction', () => {
  const body = { tagName: 'BODY', isContentEditable: false }

  it('plays and pauses recorded playback on space', () => {
    expect(resolveReplayAction({ key: ' ', target: body })).toEqual({ kind: 'play' })
    // A held space must not toggle a second time.
    expect(resolveReplayAction({ key: ' ', target: body, repeat: true })).toBeNull()
  })

  it('steps one frame forward on period and back on comma', () => {
    expect(resolveReplayAction({ key: '.', target: body })).toEqual({ kind: 'frame-step', delta: 1 })
    expect(resolveReplayAction({ key: ',', target: body })).toEqual({ kind: 'frame-step', delta: -1 })
  })

  it('moves to a frame with a different tick on the brackets', () => {
    expect(resolveReplayAction({ key: '[', target: body })).toEqual({ kind: 'tick-step', direction: 'previous' })
    expect(resolveReplayAction({ key: ']', target: body })).toEqual({ kind: 'tick-step', direction: 'next' })
  })

  it('keeps the digits as tab switches', () => {
    expect(resolveReplayAction({ key: '1', target: body })).toEqual({ kind: 'tab', tab: 'overview' })
    expect(resolveReplayAction({ key: '6', target: body })).toEqual({ kind: 'tab', tab: 'map' })
    expect(resolveReplayAction({ key: '7', target: body })).toBeNull()
  })

  it('ignores typing in a field and browser-modified keys', () => {
    expect(resolveReplayAction({ key: ' ', target: { tagName: 'INPUT' } })).toBeNull()
    expect(resolveReplayAction({ key: '.', target: { isContentEditable: true } })).toBeNull()
    expect(resolveReplayAction({ key: ',', target: { tagName: 'TEXTAREA' } })).toBeNull()
    expect(resolveReplayAction({ key: ']', target: body, ctrlKey: true })).toBeNull()
    expect(resolveReplayAction({ key: '[', target: body, altKey: true })).toBeNull()
    expect(resolveReplayAction({ key: ' ', target: body, metaKey: true })).toBeNull()
  })

  it('leaves keys it has no action for to the browser', () => {
    expect(resolveReplayAction({ key: 'k', target: body })).toBeNull()
    expect(resolveReplayAction({ key: 'Escape', target: body })).toBeNull()
  })
})

describe('REPLAY_SHORTCUTS', () => {
  it('lists every key the replay viewer implements', () => {
    for (const key of ['Space', 'period', 'comma', 'brackets', '1–6', 'frame']) {
      expect(REPLAY_SHORTCUTS).toContain(key)
    }
    expect(REPLAY_SHORTCUTS).not.toContain('1–7')
  })
})
