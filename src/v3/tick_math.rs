//! Conversions between ticks and sqrt prices, mirroring Uniswap V3's `TickMath`.
//!
//! A tick `i` corresponds to the price `1.0001^i`; pools store its square root
//! as a Q64.96 fixed-point number (`sqrt_price_x96 = sqrt(1.0001^i) * 2^96`).

use alloy_primitives::{I256, U256, uint};

use crate::{Error, Result};

/// The lowest tick a pool can reach (`log_1.0001(2^-128)`).
pub const MIN_TICK: i32 = -887_272;
/// The highest tick a pool can reach (`log_1.0001(2^128)`).
pub const MAX_TICK: i32 = -MIN_TICK;
/// `get_sqrt_ratio_at_tick(MIN_TICK)`.
pub const MIN_SQRT_RATIO: U256 = uint!(4295128739_U256);
/// `get_sqrt_ratio_at_tick(MAX_TICK)`.
pub const MAX_SQRT_RATIO: U256 = uint!(1461446703485210103287273052203988822378723970342_U256);

/// `2^128 / sqrt(1.0001)^(2^k)` for `k = 0..20`, as Q128.128 numbers.
const FACTORS: [U256; 20] = uint!([
    0xfffcb933bd6fad37aa2d162d1a594001_U256,
    0xfff97272373d413259a46990580e213a_U256,
    0xfff2e50f5f656932ef12357cf3c7fdcc_U256,
    0xffe5caca7e10e4e61c3624eaa0941cd0_U256,
    0xffcb9843d60f6159c9db58835c926644_U256,
    0xff973b41fa98c081472e6896dfb254c0_U256,
    0xff2ea16466c96a3843ec78b326b52861_U256,
    0xfe5dee046a99a2a811c461f1969c3053_U256,
    0xfcbe86c7900a88aedcffc83b479aa3a4_U256,
    0xf987a7253ac413176f2b074cf7815e54_U256,
    0xf3392b0822b70005940c7a398e4b70f3_U256,
    0xe7159475a2c29b7443b29c7fa6e889d9_U256,
    0xd097f3bdfd2022b8845ad8f792aa5825_U256,
    0xa9f746462d870fdf8a65dc1f90e061e5_U256,
    0x70d869a156d2a1b890bb3df62baf32f7_U256,
    0x31be135f97d08fd981231505542fcfa6_U256,
    0x9aa508b5b7a84e1c677de54f3e99bc9_U256,
    0x5d6af8dedb81196699c329225ee604_U256,
    0x2216e584f5fa1ea926041bedfe98_U256,
    0x48a170391f7dc42444e8fa2_U256,
]);

const Q128: U256 = uint!(0x100000000000000000000000000000000_U256);
/// `2^64 / log2(sqrt(1.0001))`, converts a Q64.64 log2 into a Q128.128 `log_sqrt(1.0001)`.
const LOG2_TO_LOG_SQRT10001: U256 = uint!(255738958999603826347141_U256);
/// Error bounds of the log approximation, from the Uniswap V3 implementation.
const TICK_LOW_OFFSET: U256 = uint!(3402992956809132418596140100660247210_U256);
const TICK_HIGH_OFFSET: U256 = uint!(291339464771989622907027621153398088495_U256);

/// Returns `sqrt(1.0001^tick) * 2^96`, rounded up exactly as on-chain.
///
/// ```
/// use amm_math::v3::tick_math::{get_sqrt_ratio_at_tick, MAX_SQRT_RATIO, MAX_TICK};
/// use alloy_primitives::U256;
///
/// assert_eq!(get_sqrt_ratio_at_tick(0)?, U256::from(1) << 96_usize);
/// assert_eq!(get_sqrt_ratio_at_tick(MAX_TICK)?, MAX_SQRT_RATIO);
/// # Ok::<(), amm_math::Error>(())
/// ```
pub fn get_sqrt_ratio_at_tick(tick: i32) -> Result<U256> {
    let abs_tick = tick.unsigned_abs();
    if abs_tick > MAX_TICK.unsigned_abs() {
        return Err(Error::TickOutOfBounds);
    }

    // Product of the factors for each set bit gives 1 / sqrt(1.0001)^|tick| in Q128.128.
    let mut ratio = if abs_tick & 1 == 0 { Q128 } else { FACTORS[0] };
    for (bit, factor) in FACTORS.iter().enumerate().skip(1) {
        if abs_tick & (1 << bit) != 0 {
            ratio = (ratio * factor) >> 128_usize;
        }
    }
    if tick > 0 {
        ratio = U256::MAX / ratio;
    }

    // Q128.128 -> Q64.96, rounding up so that get_tick_at_sqrt_ratio round-trips.
    let round_up = ratio & U256::from(u32::MAX) != U256::ZERO;
    Ok((ratio >> 32) + U256::from(u8::from(round_up)))
}

/// Returns the greatest tick whose sqrt ratio is less than or equal to `sqrt_price_x96`.
///
/// Accepts prices in `MIN_SQRT_RATIO..MAX_SQRT_RATIO`.
pub fn get_tick_at_sqrt_ratio(sqrt_price_x96: U256) -> Result<i32> {
    if sqrt_price_x96 < MIN_SQRT_RATIO || sqrt_price_x96 >= MAX_SQRT_RATIO {
        return Err(Error::SqrtPriceOutOfBounds);
    }
    let ratio = sqrt_price_x96 << 32_usize;
    let msb = ratio.bit_len() - 1;

    // Normalise to [2^127, 2^128) and refine the fractional part of log2 bit by bit.
    let mut r = if msb >= 128 {
        ratio >> (msb - 127)
    } else {
        ratio << (127 - msb)
    };
    // Signed arithmetic is done on the raw two's complement bits, as the EVM does.
    let mut log_2 = U256::from(msb).wrapping_sub(U256::from(128)) << 64_usize;
    for shift in (50..=63).rev() {
        r = (r * r) >> 127_usize;
        let f: U256 = r >> 128_usize;
        log_2 |= f << shift;
        r >>= f.to::<usize>();
    }

    let log_sqrt10001 = log_2.wrapping_mul(LOG2_TO_LOG_SQRT10001);
    let tick_low = to_tick(log_sqrt10001.wrapping_sub(TICK_LOW_OFFSET));
    let tick_high = to_tick(log_sqrt10001.wrapping_add(TICK_HIGH_OFFSET));

    if tick_low == tick_high || get_sqrt_ratio_at_tick(tick_high)? > sqrt_price_x96 {
        Ok(tick_low)
    } else {
        Ok(tick_high)
    }
}

/// Integer part of a Q128.128 two's complement number, as a tick.
fn to_tick(raw: U256) -> i32 {
    // Truncates like Solidity's int24 cast; the value is always in tick range.
    I256::from_raw(raw).asr(128).as_i32()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_match_the_contract() {
        assert_eq!(get_sqrt_ratio_at_tick(MIN_TICK).unwrap(), MIN_SQRT_RATIO);
        assert_eq!(get_sqrt_ratio_at_tick(MAX_TICK).unwrap(), MAX_SQRT_RATIO);
        assert_eq!(
            get_sqrt_ratio_at_tick(MIN_TICK - 1),
            Err(Error::TickOutOfBounds)
        );
        assert_eq!(
            get_sqrt_ratio_at_tick(MAX_TICK + 1),
            Err(Error::TickOutOfBounds)
        );

        assert_eq!(get_tick_at_sqrt_ratio(MIN_SQRT_RATIO).unwrap(), MIN_TICK);
        assert_eq!(
            get_tick_at_sqrt_ratio(MAX_SQRT_RATIO - U256::from(1)).unwrap(),
            MAX_TICK - 1
        );
        assert_eq!(
            get_tick_at_sqrt_ratio(MIN_SQRT_RATIO - U256::from(1)),
            Err(Error::SqrtPriceOutOfBounds)
        );
        assert_eq!(
            get_tick_at_sqrt_ratio(MAX_SQRT_RATIO),
            Err(Error::SqrtPriceOutOfBounds)
        );
    }

    #[test]
    fn known_values() {
        // Reference values from the Uniswap V3 core test suite.
        assert_eq!(
            get_sqrt_ratio_at_tick(MIN_TICK + 1).unwrap(),
            uint!(4295343490_U256)
        );
        assert_eq!(
            get_sqrt_ratio_at_tick(MAX_TICK - 1).unwrap(),
            uint!(1461373636630004318706518188784493106690254656249_U256)
        );
        assert_eq!(
            get_sqrt_ratio_at_tick(-1).unwrap(),
            uint!(79224201403219477170569942574_U256)
        );
        assert_eq!(
            get_sqrt_ratio_at_tick(1).unwrap(),
            uint!(79232123823359799118286999568_U256)
        );
    }

    #[test]
    fn round_trips_every_tick_near_the_edges_and_zero() {
        let ranges = [
            MIN_TICK..MIN_TICK + 2_000,
            -2_000..2_000,
            MAX_TICK - 2_000..MAX_TICK,
        ];
        for tick in ranges.into_iter().flatten() {
            let sqrt = get_sqrt_ratio_at_tick(tick).unwrap();
            assert_eq!(get_tick_at_sqrt_ratio(sqrt).unwrap(), tick);
            assert_eq!(
                get_tick_at_sqrt_ratio(sqrt - U256::from(1)).unwrap_or(MIN_TICK - 1),
                tick - 1
            );
        }
    }
}
