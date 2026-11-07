/**
 * Presentation strokes for the quadrant map (gap round after data wave 3).
 *
 * Every person whose derived anchor records a walk of at least two tiles is
 * drawn, not just the selected person. This module only orders and filters what
 * the read-only positions page already recorded: a stroke is a drawing of the
 * same derived path, never a separate projection, a decision input or a request.
 *
 * Ordering is by numeric person id so the paint is stable across reads; the
 * selected person's stroke is moved last because the canvas draws later shapes
 * on top, which keeps the selected path visible above the crowd.
 */

/** The minimal placed-person fact this helper reads (`placedPeople` provides it). */
export interface PathPerson {
  readonly id: string | number
  readonly region: number
  /** Derived presentation path; absent for the stable spawn placement. */
  readonly path?: readonly (readonly [number, number])[] | null
}

export interface PathStroke {
  readonly person: number
  readonly points: readonly (readonly [number, number])[]
  readonly selected: boolean
}

function personNumber(id: string | number): number | null {
  const person = typeof id === 'number' ? id : Number(id)
  return Number.isSafeInteger(person) && person >= 1 ? person : null
}

/**
 * One stroke per person in `region` whose path has at least two tiles, ordered
 * by person id, with the selected person's stroke last. A person with no path,
 * a one-tile path or another region gives no stroke; a selection without a
 * drawn path leaves every stroke unselected.
 */
export function pathStrokes(
  people: readonly PathPerson[],
  region: number,
  selected: number | null,
): readonly PathStroke[] {
  const strokes: PathStroke[] = []
  for (const person of people) {
    const id = personNumber(person.id)
    if (id === null || person.region !== region) continue
    const points = person.path
    if (points === undefined || points === null || points.length < 2) continue
    strokes.push({ person: id, points, selected: id === selected })
  }
  strokes.sort((first, second) => first.person - second.person)
  const selectedIndex = strokes.findIndex((stroke) => stroke.selected)
  if (selectedIndex >= 0 && selectedIndex !== strokes.length - 1) {
    const [stroke] = strokes.splice(selectedIndex, 1)
    strokes.push(stroke!)
  }
  return strokes
}
