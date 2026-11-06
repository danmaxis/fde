import { describe, expect, it } from 'vitest'

import {
  REPLAY_TABS,
  REPLAY_TAB_LABELS,
  parseReplayHash,
  replayHash,
  replayTabForKey,
  resolveReplayShortcut,
} from './replayShell'

describe('replay tab shell', () => {
  it('lists the five recorded-data tabs in the documented order', () => {
    expect(REPLAY_TABS).toEqual(['overview', 'accounts', 'inspector', 'scheduled-work', 'evidence'])
    expect(REPLAY_TAB_LABELS['scheduled-work']).toBe('Scheduled work')
    expect(REPLAY_TAB_LABELS.evidence).toBe('Evidence')
  })

  it('maps only the digits 1–5 to replay tabs', () => {
    expect(replayTabForKey('1')).toBe('overview')
    expect(replayTabForKey('5')).toBe('evidence')
    expect(replayTabForKey('6')).toBeNull()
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
})

describe('resolveReplayShortcut', () => {
  it('switches tabs on an unmodified digit', () => {
    expect(resolveReplayShortcut({ key: '1' })).toBe('overview')
    expect(resolveReplayShortcut({ key: '4' })).toBe('scheduled-work')
  })

  it('ignores digits that belong to the live shell', () => {
    expect(resolveReplayShortcut({ key: '6' })).toBeNull()
    expect(resolveReplayShortcut({ key: '7' })).toBeNull()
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
