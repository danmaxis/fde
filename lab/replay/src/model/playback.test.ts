import { describe, expect, it } from 'vitest'

import { STEP_PRESETS, clampStep, parseStepText, stepPreset } from './playback'

/**
 * Playback bounds and step presets. The runtime accepts 1–100 ticks per step and
 * 1–20 ticks per second; the shell may only offer values inside those bounds, and
 * a preset that would leave them is reported as unavailable instead of silently
 * clamping to something the operator did not ask for.
 */
describe('step presets', () => {
  it('offers +10, +50 and +100 relative to the current count', () => {
    expect(STEP_PRESETS).toEqual([10, 50, 100])
    expect(stepPreset(1, 10)).toEqual({ value: 11, exact: true })
    expect(stepPreset(10, 50)).toEqual({ value: 60, exact: true })
    expect(stepPreset(50, 50)).toEqual({ value: 100, exact: true })
  })

  it('saturates at the runtime maximum and says the delta did not fully fit', () => {
    expect(stepPreset(1, 100)).toEqual({ value: 100, exact: false })
    expect(stepPreset(5, 100)).toEqual({ value: 100, exact: false })
    expect(stepPreset(91, 10)).toEqual({ value: 100, exact: false })
    expect(stepPreset(100, 10)).toEqual({ value: 100, exact: false })
  })

  it('never yields a count outside 1-100 for an unreadable current count', () => {
    expect(stepPreset(Number.NaN, 10)).toEqual({ value: 10, exact: false })
    expect(stepPreset(0, 1)).toEqual({ value: 1, exact: false })
  })
})

describe('step bounds', () => {
  it('clamps the stepper to the runtime range 1-100', () => {
    expect(clampStep(0)).toBe(1)
    expect(clampStep(-4)).toBe(1)
    expect(clampStep(1)).toBe(1)
    expect(clampStep(57)).toBe(57)
    expect(clampStep(100)).toBe(100)
    expect(clampStep(101)).toBe(100)
    expect(clampStep(Number.NaN)).toBe(1)
  })
})

describe('step field parsing', () => {
  it('accepts only plain nonnegative integers inside 1-100', () => {
    expect(parseStepText('12')).toBe(12)
    expect(parseStepText('100')).toBe(100)
    expect(parseStepText('1')).toBe(1)
    expect(parseStepText('0')).toBeNull()
    expect(parseStepText('101')).toBeNull()
    expect(parseStepText('')).toBeNull()
    expect(parseStepText('1.5')).toBeNull()
    expect(parseStepText('-3')).toBeNull()
    expect(parseStepText('1e3')).toBeNull()
  })
})
