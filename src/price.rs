//! Human-readable prices for display and analytics.
//!
//! These helpers use floating point and are not suitable for computing swap
//! amounts; use the integer functions in [`crate::v2`] and [`crate::v3`] for that.

use alloy_primitives::U256;

use crate::Result;
use crate::v3::tick_math::get_sqrt_ratio_at_tick;

/// Price of `token0` in units of `token1`, adjusted for token decimals.
///
/// ```
/// use amm_math::price::sqrt_price_x96_to_price;
/// use amm_math::v3::Q96;
///
/// // A raw price of 1 between a 6-decimal and an 18-decimal token.
/// let price = sqrt_price_x96_to_price(Q96, 18, 6);
/// assert!((price - 1e12).abs() < 1e-3);
/// ```
#[must_use]
pub fn sqrt_price_x96_to_price(sqrt_price_x96: U256, decimals0: u8, decimals1: u8) -> f64 {
    let sqrt = to_f64(sqrt_price_x96) / 2f64.powi(96);
    sqrt * sqrt * 10f64.powi(i32::from(decimals0) - i32::from(decimals1))
}

/// Price of `token0` in units of `token1` at a tick, adjusted for token decimals.
pub fn tick_to_price(tick: i32, decimals0: u8, decimals1: u8) -> Result<f64> {
    Ok(sqrt_price_x96_to_price(
        get_sqrt_ratio_at_tick(tick)?,
        decimals0,
        decimals1,
    ))
}

/// Converts a `U256` to the nearest representable `f64` (truncating below 53 significant bits).
#[allow(clippy::cast_precision_loss)]
fn to_f64(value: U256) -> f64 {
    let bits = value.bit_len();
    if bits <= 64 {
        return value.to::<u64>() as f64;
    }
    let shift = bits - 64;
    (value >> shift).to::<u64>() as f64 * 2f64.powi(i32::try_from(shift).expect("shift < 256"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_prices_follow_the_1_0001_rule() {
        for tick in [-50_000, -1, 0, 1, 50_000] {
            let expected = (f64::from(tick) * 1.0001f64.ln()).exp();
            let actual = tick_to_price(tick, 18, 18).unwrap();
            assert!((actual / expected - 1.0).abs() < 1e-9, "tick {tick}");
        }
    }

    #[test]
    fn converts_large_values() {
        let value = U256::from(3) << 200;
        assert!((to_f64(value) / (3.0 * 2f64.powi(200)) - 1.0).abs() < 1e-15);
    }
}
