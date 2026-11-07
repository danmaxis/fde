import { describe, expect, it } from 'vitest'

import { dumpBytes, dumpSizeText } from './rawDump'

/**
 * A collapsed Debug dump states its own size, so the operator knows what is
 * behind the disclosure before opening it. The number is the UTF-8 byte length
 * of the exact JSON text that is rendered and copied, never an estimate.
 */
describe('dump size', () => {
  it('counts UTF-8 bytes, not JavaScript code units', () => {
    expect(dumpBytes('[]')).toBe(2)
    expect(dumpBytes('é')).toBe(2)
    expect(dumpBytes('{"name":"Ana"}')).toBe(14)
  })

  it('says records and bytes together, with a correct plural', () => {
    expect(dumpSizeText(1, 2, 'record')).toBe('1 record · 2 bytes')
    expect(dumpSizeText(256, 148_372, 'record')).toBe('256 records · 148372 bytes')
    expect(dumpSizeText(0, 2, 'record')).toBe('0 records · 2 bytes')
    expect(dumpSizeText(1, 90, 'sample')).toBe('1 sample · 90 bytes')
  })
})
