import { describe, expect, it } from 'vitest'

import { resolveReplaySource } from './replaySource'

describe('resolveReplaySource', () => {
  it('loads the default replay when no replay parameter is present', () => {
    expect(resolveReplaySource('')).toEqual({ ok: true, file: 'replay.json' })
    expect(resolveReplaySource('?mode=live')).toEqual({ ok: true, file: 'replay.json' })
    expect(resolveReplaySource('?#tab=map&frame=2')).toEqual({ ok: true, file: 'replay.json' })
  })

  it('loads the laboratory replay for ?replay=lab', () => {
    expect(resolveReplaySource('?replay=lab')).toEqual({ ok: true, file: 'replay-lab.json' })
    expect(resolveReplaySource('?replay=lab&mode=replay')).toEqual({
      ok: true,
      file: 'replay-lab.json',
    })
  })

  it('loads the recorded servitude run for ?replay=servitude', () => {
    expect(resolveReplaySource('?replay=servitude')).toEqual({ ok: true, file: 'replay-servitude.json' })
    const other = resolveReplaySource('?replay=staging')
    expect(other.ok).toBe(false)
    if (other.ok) return
    expect(other.error).toContain('?replay=servitude')
  })

  it('loads the recorded band for ?replay=two-voices', () => {
    expect(resolveReplaySource('?replay=two-voices')).toEqual({ ok: true, file: 'replay-two-voices.json' })
    const other = resolveReplaySource('?replay=staging')
    expect(!other.ok && other.error).toContain('?replay=two-voices')
  })

  it('loads the recorded crew for ?replay=for-gain', () => {
    expect(resolveReplaySource('?replay=for-gain')).toEqual({ ok: true, file: 'replay-for-gain.json' })
  })

  it('loads the recorded factions for ?replay=factions', () => {
    expect(resolveReplaySource('?replay=factions')).toEqual({ ok: true, file: 'replay-factions.json' })
  })

  it('loads the recorded family for ?replay=one-at-the-table', () => {
    expect(resolveReplaySource('?replay=one-at-the-table')).toEqual({ ok: true, file: 'replay-one-at-the-table.json' })
  })

  it('refuses any other replay value and names the parameter', () => {
    const other = resolveReplaySource('?replay=staging')
    expect(other.ok).toBe(false)
    if (other.ok) return
    expect(other.error).toContain('replay')
    expect(other.error).toContain('staging')

    const empty = resolveReplaySource('?replay=')
    expect(empty.ok).toBe(false)
    if (empty.ok) return
    expect(empty.error).toContain('replay')

    // The value is exact: a case variant is not a different document.
    expect(resolveReplaySource('?replay=LAB').ok).toBe(false)
  })

  it('refuses conflicting repeated replay values instead of guessing', () => {
    const repeated = resolveReplaySource('?replay=lab&replay=other')
    expect(repeated.ok).toBe(false)
    if (repeated.ok) return
    expect(repeated.error).toContain('replay')
    expect(repeated.error).toContain('other')
  })
})
