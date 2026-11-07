import { describe, expect, it } from 'vitest'

import { pathStrokes } from './localPaths'

/**
 * The quadrant draws every recorded presentation path, not only the selected
 * one. `pathStrokes` is the pure ordering/filtering decision behind that
 * drawing: people of the visible region whose derived path walks at least two
 * tiles, in person-id order, with the selected person moved last so the paint
 * puts it on top.
 */
const people = [
  { id: '9', region: 1, path: [[0, 0], [1, 0], [1, 1]] },
  { id: '101', region: 1, path: [[2, 2], [2, 3]] },
  { id: '7', region: 1, path: [[3, 3]] },
  { id: '8', region: 1 },
  { id: '12', region: 2, path: [[4, 4], [4, 5]] },
  { id: '10', region: 1, path: [] },
] as const

describe('pathStrokes', () => {
  it('orders strokes by numeric person id with the selected stroke last', () => {
    const strokes = pathStrokes(people, 1, 9)
    expect(strokes.map((stroke) => stroke.person)).toEqual([101, 9])
    expect(strokes.map((stroke) => stroke.selected)).toEqual([false, true])
  })

  it('keeps the recorded points of every drawn path unchanged', () => {
    const strokes = pathStrokes(people, 1, 9)
    expect(strokes).toEqual([
      { person: 101, points: [[2, 2], [2, 3]], selected: false },
      { person: 9, points: [[0, 0], [1, 0], [1, 1]], selected: true },
    ])
  })

  it('draws every path in person-id order when nobody is selected', () => {
    const strokes = pathStrokes(people, 1, null)
    expect(strokes.map((stroke) => stroke.person)).toEqual([9, 101])
    expect(strokes.every((stroke) => stroke.selected)).toBe(false)
  })

  it('draws no stroke for another region, a one-tile path, an empty path or no path', () => {
    const strokes = pathStrokes(people, 1, null)
    expect(strokes.map((stroke) => stroke.person)).not.toContain(7)
    expect(strokes.map((stroke) => stroke.person)).not.toContain(8)
    expect(strokes.map((stroke) => stroke.person)).not.toContain(10)
    expect(strokes.map((stroke) => stroke.person)).not.toContain(12)
  })

  it('marks no stroke selected when the selection has no drawn path', () => {
    for (const selected of [null, 7, 8, 10, 12, 999]) {
      const strokes = pathStrokes(people, 1, selected)
      expect(strokes.every((stroke) => stroke.selected), String(selected)).toBe(false)
    }
  })

  it('draws nothing for a region with no recorded path', () => {
    expect(pathStrokes(people, 3, null)).toEqual([])
  })

  it('does not mutate the input people', () => {
    const snapshot = JSON.parse(JSON.stringify(people))
    pathStrokes(people, 1, 9)
    expect(JSON.parse(JSON.stringify(people))).toEqual(snapshot)
  })
})
