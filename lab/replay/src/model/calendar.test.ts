import { describe, expect, it } from 'vitest'

import {
  CALENDAR_NOT_RECORDED,
  calendarClock,
  clockSuffix,
  clockText,
  readCalendar,
  readClock,
  tickClockText,
  timeText,
  type LabCalendar,
} from './calendar'

const MVP: LabCalendar = {
  schema_version: 1,
  ticks_per_hour: 1,
  hours_per_day: 24,
  epoch_day: 1,
  epoch_hour: 0,
}

const scenario = (calendar: unknown): Record<string, unknown> => ({
  id: 'laboratory',
  title: 'FDE Simulation Lab',
  calendar,
})

describe('readCalendar', () => {
  it('reads the validated MVP calendar out of a scenario projection', () => {
    expect(readCalendar(scenario(MVP))).toEqual(MVP)
  })

  it('treats an absent or unreadable calendar as not recorded, never as 24 hours', () => {
    expect(readCalendar(scenario(undefined))).toBeNull()
    expect(readCalendar({ id: 'replay', title: 'recorded' })).toBeNull()
    expect(readCalendar(null)).toBeNull()
    expect(readCalendar('laboratory')).toBeNull()
  })

  it('refuses a calendar with a zero divisor, an out-of-range epoch or an unsupported schema', () => {
    expect(readCalendar(scenario({ ...MVP, ticks_per_hour: 0 }))).toBeNull()
    expect(readCalendar(scenario({ ...MVP, hours_per_day: 0 }))).toBeNull()
    expect(readCalendar(scenario({ ...MVP, epoch_hour: 24 }))).toBeNull()
    expect(readCalendar(scenario({ ...MVP, epoch_day: 0 }))).toBeNull()
    expect(readCalendar(scenario({ ...MVP, schema_version: 2 } as unknown))).toBeNull()
    expect(readCalendar(scenario({ ...MVP, ticks_per_hour: 1.5 }))).toBeNull()
    expect(readCalendar(scenario({ ...MVP, hours_per_day: -1 }))).toBeNull()
  })

  it('refuses a calendar whose day would overflow the safe integer range', () => {
    expect(readCalendar(scenario({ ...MVP, ticks_per_hour: 2 ** 40, hours_per_day: 2 ** 40 }))).toBeNull()
  })
})

describe('calendarClock', () => {
  it('derives the day boundary from the canonical tick and a one-tick hour', () => {
    expect(calendarClock(MVP, 0)).toEqual({ day: 1, hour: 0, tick_in_hour: 0 })
    expect(calendarClock(MVP, 23)).toEqual({ day: 1, hour: 23, tick_in_hour: 0 })
    expect(calendarClock(MVP, 24)).toEqual({ day: 2, hour: 0, tick_in_hour: 0 })
    expect(calendarClock(MVP, 25)).toEqual({ day: 2, hour: 1, tick_in_hour: 0 })
    expect(calendarClock(MVP, 48)).toEqual({ day: 3, hour: 0, tick_in_hour: 0 })
  })

  it('keeps the tick inside the hour when the calendar is finer than one tick per hour', () => {
    const fine: LabCalendar = { ...MVP, ticks_per_hour: 4 }
    expect(calendarClock(fine, 3)).toEqual({ day: 1, hour: 0, tick_in_hour: 3 })
    expect(calendarClock(fine, 4)).toEqual({ day: 1, hour: 1, tick_in_hour: 0 })
    expect(calendarClock(fine, 5)).toEqual({ day: 1, hour: 1, tick_in_hour: 1 })
    expect(calendarClock(fine, 95)).toEqual({ day: 1, hour: 23, tick_in_hour: 3 })
    expect(calendarClock(fine, 96)).toEqual({ day: 2, hour: 0, tick_in_hour: 0 })
  })

  it('carries an epoch hour past midnight into the next day', () => {
    expect(calendarClock({ ...MVP, epoch_hour: 23 }, 1)).toEqual({ day: 2, hour: 0, tick_in_hour: 0 })
  })

  it('refuses an invalid calendar or a tick it cannot derive exactly', () => {
    expect(calendarClock({ ...MVP, ticks_per_hour: 0 }, 0)).toBeNull()
    expect(calendarClock({ ...MVP, schema_version: 2 } as unknown as LabCalendar, 0)).toBeNull()
    // One tick per day: the day counter itself would leave the safe range.
    expect(calendarClock({ ...MVP, hours_per_day: 1 }, Number.MAX_SAFE_INTEGER)).toBeNull()
  })
})

describe('calendar text', () => {
  it('renders the documented "Day D · HH:00" form', () => {
    expect(clockText(calendarClock(MVP, 0)!)).toBe('Day 1 · 00:00')
    const clock = calendarClock(MVP, 31)!
    expect(clock).toEqual({ day: 2, hour: 7, tick_in_hour: 0 })
    expect(clockText(clock)).toBe('Day 2 · 07:00')
    expect(timeText(clock)).toBe('07:00')
  })

  it('states the sub-hour tick instead of inventing minutes', () => {
    const clock = calendarClock({ ...MVP, ticks_per_hour: 4 }, 5)!
    expect(clockText(clock)).toBe('Day 1 · 01:00 (+1 tick in the hour)')
  })

  it('says "calendar not recorded" rather than guessing hours', () => {
    expect(clockSuffix(scenario(undefined), 12)).toBe(` · ${CALENDAR_NOT_RECORDED}`)
    expect(clockSuffix(scenario(MVP), 12)).toBe(' · Day 1 · 12:00')
    expect(tickClockText(null, 12)).toBe(CALENDAR_NOT_RECORDED)
    expect(tickClockText(MVP, 12)).toBe('Day 1 · 12:00')
  })

  it('reads the clock for any tick through the scenario projection', () => {
    expect(readClock(scenario(MVP), 25)).toEqual({ day: 2, hour: 1, tick_in_hour: 0 })
    expect(readClock(scenario(undefined), 25)).toBeNull()
  })
})
