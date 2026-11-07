import { describe, expect, it } from 'vitest'
import { pageCollection } from './pagination'

describe('presentation pagination without population truncation', () => {
  it('makes all 3000 people reachable while rendering at most one page', () => {
    const people = Object.fromEntries(Array.from({ length: 3000 }, (_, id) => [String(id + 1), { id: id + 1 }]))
    const pages = Array.from({ length: 60 }, (_, index) => pageCollection(people, index)!)
    expect(pages.every((page) => page.entries.length === 50 && page.total === 3000)).toBe(true)
    expect(new Set(pages.flatMap((page) => page.entries.map(([id]) => id))).size).toBe(3000)
    expect(Object.keys(people)).toHaveLength(3000)
  })

  it('pages arrays and clamps after a reset without inventing data', () => {
    expect(pageCollection([1, 2, 3], 9, 2)).toMatchObject({ page: 1, pages: 2, total: 3, entries: [['2', 3]] })
    expect(pageCollection({}, 9)).toMatchObject({ page: 0, total: 0, entries: [] })
    expect(pageCollection(undefined, 0)).toBeUndefined()
    expect(pageCollection(42, 0)).toBeUndefined()
    expect(() => pageCollection({}, 0, 0)).toThrow()
    expect(() => pageCollection({}, -1)).toThrow()
  })
})
