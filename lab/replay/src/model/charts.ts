/**
 * Pure chart geometry for the live widgets.
 *
 * Bars always start at zero (a cropped axis overstates a small value), a
 * sparkline is plotted against ticks and never against wall time, and a gap in
 * the recorded series breaks the line instead of being drawn through a
 * fabricated zero.
 */

export interface BarGeometry {
  /** Percentage of the track filled, or null when it cannot be computed. */
  readonly ratio: number | null
  /** The track always begins at zero; recorded for the chart contract. */
  readonly zero: true
  /** True when the value exceeded the maximum and was clamped for display. */
  readonly clamped: boolean
  readonly state: 'known' | 'unknown' | 'unsupported'
}

/** Map a value against its maximum onto a 0-100 track that starts at zero. */
export function barGeometry(value: number | null | undefined, max: number | null | undefined): BarGeometry {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return { ratio: null, zero: true, clamped: false, state: 'unknown' }
  }
  if (max === null || max === undefined || !Number.isFinite(max) || max <= 0) {
    return { ratio: null, zero: true, clamped: false, state: 'unsupported' }
  }
  const raw = (value / max) * 100
  const clamped = raw > 100
  return {
    ratio: Math.max(0, Math.min(100, Number(raw.toFixed(2)))),
    zero: true,
    clamped,
    state: 'known',
  }
}

export interface SparkPoint {
  readonly tick: number
  readonly value: number | null
}

export interface SparkSegment {
  readonly points: readonly { readonly x: number, readonly y: number }[]
  readonly path: string
}

export interface SparkGeometry {
  readonly segments: readonly SparkSegment[]
  readonly knownCount: number
  readonly min: number
  readonly max: number
  /** True when every recorded value is the same number. */
  readonly flat: boolean
  readonly width: number
  readonly height: number
}

const WIDTH = 260
const HEIGHT = 56
const PAD = 6

/**
 * Project a recorded series onto SVG coordinates. X is the tick index (the
 * recorded order), never wall time; a null value ends the current segment so
 * the line visibly stops.
 */
export function sparklinePoints(points: readonly SparkPoint[]): SparkGeometry {
  const values = points.flatMap((point) => (point.value === null ? [] : [point.value]))
  if (values.length === 0) {
    return { segments: [], knownCount: 0, min: 0, max: 0, flat: false, width: WIDTH, height: HEIGHT }
  }
  const max = Math.max(...values)
  const min = Math.min(...values, 0)
  const span = max - min === 0 ? 1 : max - min
  const stepX = points.length > 1 ? (WIDTH - PAD * 2) / (points.length - 1) : 0

  const segments: SparkSegment[] = []
  let current: { x: number, y: number }[] = []
  points.forEach((point, index) => {
    if (point.value === null) {
      if (current.length > 1) segments.push(toSegment(current))
      current = []
      return
    }
    const x = PAD + stepX * index
    const y = HEIGHT - PAD - ((point.value - min) / span) * (HEIGHT - PAD * 2)
    current.push({ x: Number(x.toFixed(2)), y: Number(y.toFixed(2)) })
  })
  if (current.length > 1) segments.push(toSegment(current))
  else if (current.length === 1) segments.push(toSegment(current))

  return { segments, knownCount: values.length, min, max, flat: max === min, width: WIDTH, height: HEIGHT }
}

function toSegment(points: { x: number, y: number }[]): SparkSegment {
  return {
    points,
    path: points.map((point, index) => `${index === 0 ? 'M' : 'L'}${point.x} ${point.y}`).join(' '),
  }
}
