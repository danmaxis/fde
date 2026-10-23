# ADR-0002: Checked integers and explicit scales

Status: accepted for implemented contracts; later domain parameters must follow this contract.

## Decision

Shared quantities use a nonnegative checked `i64` representation with scale 1,000. Resource definitions declare precision from zero to three decimal places. Conversions require explicit dimension-compatible unit definitions, checked ratios and declared rounding. Values outside the representable range are errors, not saturation or wraparound.

Tuning controls publish integer values, ranges, steps and a scale. A UI may display a decimal slider, but serializes the exact scaled integer. Core invariants cannot be tuned away. Time is integer ticks, not wall-clock duration or frames. The reference world's proposed one-hour tick is scenario policy, not a physical assumption about games.

## Evidence and tradeoffs

Coordinator regression tests reject negative JSON quantities, arithmetic overflow, fractional precision mismatches and invalid dimensions. An extreme slider-range regression required widening intermediate subtraction to `i128`; the persisted values remain `i64`.

Three decimal places deliberately limits precision rather than introducing floating-point replay differences or an unbounded decimal dependency. A resource needing higher precision must introduce an explicit versioned representation change, not silently truncate values. Serialized quantity constructors validate even when using ordinary Serde deserialization.

## Bounded execution

The foundational batch API rejects more than 10,000 ticks before allocation; callers must split larger experiments into bounded batches. This prevents a valid numeric tick count from producing a capacity panic. Long-lived runtime event-retention policies are a separate implementation requirement, not a claim that bounded batches alone limit total history.
