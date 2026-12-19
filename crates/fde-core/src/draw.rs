//! Pure, stateless, indexed draws.
//!
//! A draw is a function from an integer key to a 64-bit value. It depends on
//! nothing else: no generator state, no thread, no platform feature and no
//! call order.

/// The version of the draw construction. Changing it changes every result.
pub const DRAW_VERSION: u32 = 1;

/// Domains keep draws of different purposes apart.
pub mod domain {
    /// The order of actors in a tick.
    pub const ORDER: u32 = 1;
    /// Priority among claimants of one resource.
    pub const ARBITRATION: u32 = 2;
    /// Who gets a leftover unit of a share.
    pub const REMAINDER: u32 = 3;
}

/// Every input of one draw, in its fixed absorption order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawKey {
    /// The world or run seed.
    pub seed: u64,
    /// The tick the draw belongs to.
    pub tick: u64,
    /// The purpose of the draw, from [`domain`].
    pub domain: u32,
    /// The entity the draw is about.
    pub entity: u64,
    /// The alternative or option being decided.
    pub alternative: u64,
    /// The round of a multi-round decision.
    pub round: u32,
    /// The index of the draw within one decision.
    pub draw: u32,
    /// The retry attempt of a rejected draw.
    pub attempt: u32,
}

/// A reason a draw could not produce a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawError {
    /// The requested bound was zero.
    ZeroBound,
    /// Rejection sampling gave up before finding an accepted value.
    Exhausted,
    /// The same entity appeared more than once in one ordering request.
    Duplicate,
}

/// Added to the state before each field is absorbed.
const GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

/// The 64-bit mixing function used by the draw.
fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Return the deterministic 64-bit draw for `key`.
pub fn draw(key: DrawKey) -> u64 {
    let mut state = mix64(GAMMA ^ u64::from(DRAW_VERSION));
    let fields = [
        key.seed,
        key.tick,
        u64::from(key.domain),
        key.entity,
        key.alternative,
        u64::from(key.round),
        u64::from(key.draw),
        u64::from(key.attempt),
    ];
    for field in fields {
        state = mix64(state.wrapping_add(GAMMA) ^ field);
    }
    state
}

/// Return a value in `0..bound` without modulo bias.
///
/// Rejection sampling tries `attempt` = `key.attempt`, `key.attempt + 1`, ...
/// (checked), rejecting values at or above the largest multiple of `bound`
/// that fits in `u64`. It returns [`DrawError::Exhausted`] after 64 rejections
/// or when the next attempt would overflow.
pub fn draw_below(key: DrawKey, bound: u64) -> Result<u64, DrawError> {
    if bound == 0 {
        return Err(DrawError::ZeroBound);
    }
    let threshold = u64::MAX - (u64::MAX % bound);
    let mut attempt = key.attempt;
    for _ in 0..64 {
        let mut candidate_key = key;
        candidate_key.attempt = attempt;
        let value = draw(candidate_key);
        if value < threshold {
            return Ok(value % bound);
        }
        match attempt.checked_add(1) {
            Some(next) => attempt = next,
            None => return Err(DrawError::Exhausted),
        }
    }
    Err(DrawError::Exhausted)
}

/// Return `entities` in their drawn order for `(seed, tick, domain, round)`.
///
/// Entities are sorted by the draw of the key with that entity, alternative 0,
/// draw 0 and attempt 0, and then by the entity itself. The result does not
/// depend on the order of the input. Duplicates in the input are refused.
pub fn drawn_order(
    seed: u64,
    tick: u64,
    domain: u32,
    round: u32,
    entities: &[u64],
) -> Result<Vec<u64>, DrawError> {
    let mut seen = entities.to_vec();
    seen.sort_unstable();
    if seen.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(DrawError::Duplicate);
    }
    let mut ordered = entities.to_vec();
    ordered.sort_unstable_by_key(|&entity| {
        let key = DrawKey {
            seed,
            tick,
            domain,
            entity,
            alternative: 0,
            round,
            draw: 0,
            attempt: 0,
        };
        (draw(key), entity)
    });
    Ok(ordered)
}
