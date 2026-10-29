import { describe, expect, it } from 'vitest'

import { formatQuantity, parseWholeUnits, readBalance, readScaledQuantity } from './quantity'

describe('formatQuantity', () => {
  it('formats scaled integers with exactly three decimals', () => {
    expect(formatQuantity(0, 1_000)).toBe('0.000')
    expect(formatQuantity(1, 1_000)).toBe('0.001')
    expect(formatQuantity(999, 1_000)).toBe('0.999')
    expect(formatQuantity(1_000, 1_000)).toBe('1.000')
    expect(formatQuantity(12_500, 1_000)).toBe('12.500')
    expect(formatQuantity(1_234_567, 1_000)).toBe('1,234.567')
    expect(formatQuantity(-2_500, 1_000)).toBe('-2.500')
  })

  it('honours the export scale instead of assuming 1000', () => {
    expect(formatQuantity(123, 100)).toBe('1.230')
    expect(formatQuantity(12_345, 100)).toBe('123.450')
    expect(formatQuantity(5, 10_000)).toBe('0.0005')
  })

  it('renders an explicit unknown marker rather than zero', () => {
    expect(formatQuantity(null, 1_000)).toBe('—')
    expect(formatQuantity(undefined, 1_000)).toBe('—')
    expect(formatQuantity(Number.NaN, 1_000)).toBe('—')
    expect(formatQuantity(Number.POSITIVE_INFINITY, 1_000)).toBe('—')
    expect(formatQuantity(0, 1_000)).toBe('0.000')
  })

  it('does not round a fraction up to a whole unit', () => {
    expect(formatQuantity(999, 1_000)).not.toBe('1.000')
  })
})

describe('readScaledQuantity', () => {
  it('reads a plain serde integer as a scaled quantity', () => {
    expect(readScaledQuantity(3_500)).toEqual({ kind: 'known', scaled: 3_500 })
  })

  it('distinguishes an explicit zero from unknown', () => {
    expect(readScaledQuantity(0)).toEqual({ kind: 'known', scaled: 0 })
    expect(readScaledQuantity(null)).toEqual({ kind: 'unknown' })
    expect(readScaledQuantity(undefined)).toEqual({ kind: 'unknown' })
  })

  it('treats negative, fractional and unsafe values as invalid, not as zero', () => {
    for (const value of [-1, 1.5, Number.NaN, 2 ** 60, '1000', {}, []]) {
      expect(readScaledQuantity(value).kind).toBe('invalid')
    }
  })
})

describe('readBalance', () => {
  const bucket = { available: 4_500, reserved: 1_000, in_transit: 500, inaccessible: 0 }

  it('keeps the four buckets distinct and reports the total', () => {
    const balance = readBalance(bucket)
    expect(balance.known).toBe(true)
    expect(balance.available).toEqual({ kind: 'known', scaled: 4_500 })
    expect(balance.reserved).toEqual({ kind: 'known', scaled: 1_000 })
    expect(balance.inTransit).toEqual({ kind: 'known', scaled: 500 })
    expect(balance.inaccessible).toEqual({ kind: 'known', scaled: 0 })
    expect(balance.total).toEqual({ kind: 'known', scaled: 6_000 })
  })

  it('never counts reserved stock as available', () => {
    const balance = readBalance(bucket)
    expect(balance.available).not.toEqual(balance.total)
  })

  it('reports a missing balance as unknown with no invented zeros', () => {
    const balance = readBalance(null)
    expect(balance.known).toBe(false)
    expect(balance.available).toEqual({ kind: 'unknown' })
    expect(balance.total).toEqual({ kind: 'unknown' })
  })

  it('keeps a genuinely zero balance as known zero', () => {
    const balance = readBalance({ available: 0, reserved: 0, in_transit: 0, inaccessible: 0 })
    expect(balance.known).toBe(true)
    expect(balance.available).toEqual({ kind: 'known', scaled: 0 })
    expect(balance.total).toEqual({ kind: 'known', scaled: 0 })
  })

  it('does not invent a total when one bucket is unreadable', () => {
    const balance = readBalance({ available: 1_000, reserved: 'many', in_transit: 0, inaccessible: 0 })
    expect(balance.total).toEqual({ kind: 'unknown' })
    expect(balance.available).toEqual({ kind: 'known', scaled: 1_000 })
  })
})

describe('parseWholeUnits', () => {
  it('parses whole-unit decimals exactly at the canonical scale', () => {
    expect(parseWholeUnits('12.5', 1000)).toBe(12500)
    expect(parseWholeUnits('0', 1000)).toBe(0)
    expect(parseWholeUnits('1.2345', 1000)).toBeNull()
  })

  it('refuses a scale that is not a power of ten instead of mis-scaling', () => {
    expect(parseWholeUnits('1.5', 250)).toBeNull()
    expect(parseWholeUnits('2', 250)).toBeNull()
  })
})
