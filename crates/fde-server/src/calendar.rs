//! Validated, versioned laboratory calendar.
//!
//! Day and hour are derived from the canonical integer tick, following doc 07
//! §1's MVP proposal that one tick is one simulated hour. The calendar is
//! presentation metadata: it is never stored in canonical state, never part of
//! the state hash, the event log or a replay document, and no route accepts it
//! as input. A snapshot that omits it means "not recorded", never 24 hours.

use serde::Serialize;

/// Version of the calendar description, independent of the snapshot schema.
pub const CALENDAR_SCHEMA_VERSION: u32 = 1;
/// Largest integer every live-protocol client can represent exactly.
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// Bounded, validated calendar configuration. All rates are whole ticks.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct LabCalendar {
    pub schema_version: u32,
    pub ticks_per_hour: u64,
    pub hours_per_day: u64,
    /// First day number at tick zero. Days are one-based like a date.
    pub epoch_day: u64,
    /// Hour of the day at tick zero, in `0..hours_per_day`.
    pub epoch_hour: u64,
}

/// Day/hour of one canonical tick. `tick_in_hour` is the integer tick index
/// inside the hour; it is not a minute and is never converted into one.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct ClockPosition {
    pub day: u64,
    pub hour: u64,
    pub tick_in_hour: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CalendarError {
    UnsupportedSchema,
    ZeroDivisor,
    EpochDayOutOfRange,
    EpochHourOutOfRange,
    Overflow,
}

impl std::fmt::Display for CalendarError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::UnsupportedSchema => "unsupported calendar schema version",
            Self::ZeroDivisor => "calendar rates must be positive",
            Self::EpochDayOutOfRange => "calendar epoch day must be at least 1",
            Self::EpochHourOutOfRange => "calendar epoch hour must be inside the day",
            Self::Overflow => "calendar arithmetic overflowed",
        };
        f.write_str(text)
    }
}

impl std::error::Error for CalendarError {}

impl Default for LabCalendar {
    fn default() -> Self {
        Self::mvp()
    }
}

impl LabCalendar {
    /// Doc 07 §1's MVP proposal: one tick is one hour, 24 hours per day,
    /// starting at day 1, hour 0.
    pub const fn mvp() -> Self {
        Self {
            schema_version: CALENDAR_SCHEMA_VERSION,
            ticks_per_hour: 1,
            hours_per_day: 24,
            epoch_day: 1,
            epoch_hour: 0,
        }
    }

    /// Checked validation. Zero divisors, an out-of-range epoch and a tick
    /// count that overflows are refused before any tick is converted.
    pub fn validate(&self) -> Result<(), CalendarError> {
        if self.schema_version != CALENDAR_SCHEMA_VERSION {
            return Err(CalendarError::UnsupportedSchema);
        }
        if self.ticks_per_hour == 0 || self.hours_per_day == 0 {
            return Err(CalendarError::ZeroDivisor);
        }
        if self.epoch_day == 0 {
            return Err(CalendarError::EpochDayOutOfRange);
        }
        if self.epoch_hour >= self.hours_per_day {
            return Err(CalendarError::EpochHourOutOfRange);
        }
        self.ticks_per_day()?;
        Ok(())
    }

    fn ticks_per_day(&self) -> Result<u64, CalendarError> {
        self.ticks_per_hour
            .checked_mul(self.hours_per_day)
            .ok_or(CalendarError::Overflow)
    }

    /// Exact day/hour for one canonical tick, or a typed refusal when the
    /// configuration is invalid or the result cannot be represented.
    pub fn clock(&self, tick: u64) -> Result<ClockPosition, CalendarError> {
        self.validate()?;
        let ticks_per_day = self.ticks_per_day()?;
        let day_index = tick / ticks_per_day;
        let within_day = tick % ticks_per_day;
        let hour_offset = within_day / self.ticks_per_hour;
        let tick_in_hour = within_day % self.ticks_per_hour;

        let day = self
            .epoch_day
            .checked_add(day_index)
            .ok_or(CalendarError::Overflow)?;
        let shifted = self
            .epoch_hour
            .checked_add(hour_offset)
            .ok_or(CalendarError::Overflow)?;
        // `shifted` is below twice the day length, so this at most one day.
        let day = day
            .checked_add(shifted / self.hours_per_day)
            .ok_or(CalendarError::Overflow)?;
        let hour = shifted % self.hours_per_day;
        if day > MAX_SAFE_INTEGER {
            return Err(CalendarError::Overflow);
        }
        Ok(ClockPosition {
            day,
            hour,
            tick_in_hour,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FINE: LabCalendar = LabCalendar {
        schema_version: CALENDAR_SCHEMA_VERSION,
        ticks_per_hour: 4,
        hours_per_day: 24,
        epoch_day: 1,
        epoch_hour: 0,
    };

    #[test]
    fn mvp_boundaries() {
        let calendar = LabCalendar::mvp();
        assert_eq!(
            calendar.clock(0),
            Ok(ClockPosition {
                day: 1,
                hour: 0,
                tick_in_hour: 0
            })
        );
        assert_eq!(
            calendar.clock(23),
            Ok(ClockPosition {
                day: 1,
                hour: 23,
                tick_in_hour: 0
            })
        );
        assert_eq!(
            calendar.clock(24),
            Ok(ClockPosition {
                day: 2,
                hour: 0,
                tick_in_hour: 0
            })
        );
        assert_eq!(
            calendar.clock(48),
            Ok(ClockPosition {
                day: 3,
                hour: 0,
                tick_in_hour: 0
            })
        );
    }

    #[test]
    fn sub_hour_ticks_are_kept_as_ticks_not_minutes() {
        assert_eq!(
            FINE.clock(3),
            Ok(ClockPosition {
                day: 1,
                hour: 0,
                tick_in_hour: 3
            })
        );
        assert_eq!(
            FINE.clock(5),
            Ok(ClockPosition {
                day: 1,
                hour: 1,
                tick_in_hour: 1
            })
        );
        assert_eq!(
            FINE.clock(96),
            Ok(ClockPosition {
                day: 2,
                hour: 0,
                tick_in_hour: 0
            })
        );
    }

    #[test]
    fn an_epoch_hour_carries_past_midnight() {
        let calendar = LabCalendar {
            epoch_hour: 23,
            ..LabCalendar::mvp()
        };
        assert_eq!(
            calendar.clock(1),
            Ok(ClockPosition {
                day: 2,
                hour: 0,
                tick_in_hour: 0
            })
        );
    }

    #[test]
    fn zero_divisors_and_unsupported_versions_are_refused() {
        assert_eq!(
            LabCalendar {
                ticks_per_hour: 0,
                ..LabCalendar::mvp()
            }
            .validate(),
            Err(CalendarError::ZeroDivisor)
        );
        assert_eq!(
            LabCalendar {
                hours_per_day: 0,
                ..LabCalendar::mvp()
            }
            .validate(),
            Err(CalendarError::ZeroDivisor)
        );
        assert_eq!(
            LabCalendar {
                schema_version: 2,
                ..LabCalendar::mvp()
            }
            .validate(),
            Err(CalendarError::UnsupportedSchema)
        );
    }

    #[test]
    fn an_out_of_range_epoch_is_refused() {
        assert_eq!(
            LabCalendar {
                epoch_day: 0,
                ..LabCalendar::mvp()
            }
            .validate(),
            Err(CalendarError::EpochDayOutOfRange)
        );
        assert_eq!(
            LabCalendar {
                epoch_hour: 24,
                ..LabCalendar::mvp()
            }
            .validate(),
            Err(CalendarError::EpochHourOutOfRange)
        );
    }

    #[test]
    fn overflowing_rates_and_ticks_are_refused() {
        assert_eq!(
            LabCalendar {
                ticks_per_hour: u64::MAX,
                hours_per_day: 2,
                ..LabCalendar::mvp()
            }
            .validate(),
            Err(CalendarError::Overflow)
        );
        assert_eq!(
            LabCalendar {
                hours_per_day: 1,
                ..LabCalendar::mvp()
            }
            .clock(u64::MAX),
            Err(CalendarError::Overflow)
        );
    }
}
