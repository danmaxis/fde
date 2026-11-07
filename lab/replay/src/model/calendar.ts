/**
 * Laboratory calendar: a presentation-only derivation of day and hour from the
 * canonical integer tick.
 *
 * The calendar is validated, versioned configuration delivered with the live
 * snapshot (`scenario.calendar`). It is not canonical state: this module never
 * writes, never advances a tick and never guesses a day length. A snapshot or
 * replay document without a calendar is "calendar not recorded", not 24 hours.
 */

/** Same version and bounds the server validates in `crates/fde-server/src/calendar.rs`. */
export const CALENDAR_SCHEMA_VERSION = 1
export const CALENDAR_NOT_RECORDED = 'calendar not recorded'

export interface LabCalendar {
  readonly schema_version: 1
  readonly ticks_per_hour: number
  readonly hours_per_day: number
  readonly epoch_day: number
  readonly epoch_hour: number
}

export interface ClockPosition {
  readonly day: number
  readonly hour: number
  readonly tick_in_hour: number
}

function safeCount(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
}

/**
 * Validates the server's calendar projection. Zero divisors, an out-of-range
 * epoch and arithmetic that would leave the safe integer range are refused, so
 * an invalid calendar never produces a day/hour the client cannot vouch for.
 */
export function readCalendar(scenario: unknown): LabCalendar | null {
  if (typeof scenario !== 'object' || scenario === null) return null
  const raw = (scenario as Record<string, unknown>).calendar
  if (typeof raw !== 'object' || raw === null) return null
  const value = raw as Record<string, unknown>
  if (value.schema_version !== CALENDAR_SCHEMA_VERSION) return null
  if (!safeCount(value.ticks_per_hour) || value.ticks_per_hour < 1) return null
  if (!safeCount(value.hours_per_day) || value.hours_per_day < 1) return null
  if (!safeCount(value.epoch_day) || value.epoch_day < 1) return null
  if (!safeCount(value.epoch_hour) || value.epoch_hour >= value.hours_per_day) return null
  if (!Number.isSafeInteger(value.ticks_per_hour * value.hours_per_day)) return null
  return {
    schema_version: CALENDAR_SCHEMA_VERSION,
    ticks_per_hour: value.ticks_per_hour,
    hours_per_day: value.hours_per_day,
    epoch_day: value.epoch_day,
    epoch_hour: value.epoch_hour,
  }
}

/**
 * Derives the clock for any tick, or null when the calendar is invalid or the
 * result would not be an exactly representable safe integer.
 */
export function calendarClock(calendar: LabCalendar, tick: unknown): ClockPosition | null {
  if (readCalendar({ calendar }) === null) return null
  if (!safeCount(tick)) return null
  const ticksPerDay = calendar.ticks_per_hour * calendar.hours_per_day
  const dayIndex = Math.floor(tick / ticksPerDay)
  const withinDay = tick % ticksPerDay
  const hourOffset = Math.floor(withinDay / calendar.ticks_per_hour)
  const tickInHour = withinDay % calendar.ticks_per_hour
  const shifted = calendar.epoch_hour + hourOffset
  const day = calendar.epoch_day + dayIndex + Math.floor(shifted / calendar.hours_per_day)
  const hour = shifted % calendar.hours_per_day
  if (!Number.isSafeInteger(day) || !Number.isSafeInteger(hour)) return null
  return { day, hour, tick_in_hour: tickInHour }
}

/** Convenience for a scenario projection plus any presentation tick. */
export function readClock(scenario: unknown, tick: unknown): ClockPosition | null {
  const calendar = readCalendar(scenario)
  return calendar === null ? null : calendarClock(calendar, tick)
}

function twoDigits(value: number): string {
  return String(value).padStart(2, '0')
}

/**
 * "HH:00". The minute field is always :00 because the calendar models whole
 * hours only; a finer calendar reports the sub-hour tick explicitly instead of
 * pretending it is a minute.
 */
export function timeText(clock: ClockPosition): string {
  return `${twoDigits(clock.hour)}:00`
}

/** "Day D · HH:00", plus the sub-hour tick when the calendar is finer. */
export function clockText(clock: ClockPosition): string {
  const time = timeText(clock)
  const subHour =
    clock.tick_in_hour === 0
      ? ''
      : ` (+${clock.tick_in_hour} tick${clock.tick_in_hour === 1 ? '' : 's'} in the hour)`
  return `Day ${clock.day} · ${time}${subHour}`
}

/** One tick's clock for a given calendar, or the explicit unknown notice. */
export function tickClockText(calendar: LabCalendar | null, tick: unknown): string {
  const clock = calendar === null ? null : calendarClock(calendar, tick)
  return clock === null ? CALENDAR_NOT_RECORDED : clockText(clock)
}

/** Appended to an existing tick label: the clock or the not-recorded notice. */
export function clockSuffix(scenario: unknown, tick: unknown): string {
  const clock = readClock(scenario, tick)
  return clock === null ? ` · ${CALENDAR_NOT_RECORDED}` : ` · ${clockText(clock)}`
}
