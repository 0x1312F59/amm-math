//! Conversions between liquidity and token amounts, mirroring Uniswap V3's
//! `LiquidityMath` and the periphery's `LiquidityAmounts`.

use alloy_primitives::U256;

use super::Q96;
use crate::full_math::mul_div;
use crate::{Error, Result};

/// Applies a signed liquidity delta, failing on underflow or overflow.
pub fn add_delta(liquidity: u128, delta: i128) -> Result<u128> {
    if delta < 0 {
        liquidity.checked_sub(delta.unsigned_abs())
    } else {
        liquidity.checked_add(delta.unsigned_abs())
    }
    .ok_or(Error::LiquidityOverflow)
}

/// Maximum liquidity a position in `[sqrt_a, sqrt_b]` can receive for the given
/// amounts at the current price, as computed by `LiquidityAmounts.getLiquidityForAmounts`.
pub fn get_liquidity_for_amounts(
    sqrt_price: U256,
    sqrt_a: U256,
    sqrt_b: U256,
    amount0: U256,
    amount1: U256,
) -> Result<u128> {
    let (sqrt_a, sqrt_b) = ordered(sqrt_a, sqrt_b)?;
    if sqrt_price <= sqrt_a {
        liquidity_for_amount0(sqrt_a, sqrt_b, amount0)
    } else if sqrt_price < sqrt_b {
        let from0 = liquidity_for_amount0(sqrt_price, sqrt_b, amount0)?;
        let from1 = liquidity_for_amount1(sqrt_a, sqrt_price, amount1)?;
        Ok(from0.min(from1))
    } else {
        liquidity_for_amount1(sqrt_a, sqrt_b, amount1)
    }
}

/// Token amounts held by `liquidity` in `[sqrt_a, sqrt_b]` at the current price,
/// rounded down, as computed by `LiquidityAmounts.getAmountsForLiquidity`.
pub fn get_amounts_for_liquidity(
    sqrt_price: U256,
    sqrt_a: U256,
    sqrt_b: U256,
    liquidity: u128,
) -> Result<(U256, U256)> {
    let (sqrt_a, sqrt_b) = ordered(sqrt_a, sqrt_b)?;
    if sqrt_price <= sqrt_a {
        Ok((
            amount0_for_liquidity(sqrt_a, sqrt_b, liquidity)?,
            U256::ZERO,
        ))
    } else if sqrt_price < sqrt_b {
        Ok((
            amount0_for_liquidity(sqrt_price, sqrt_b, liquidity)?,
            amount1_for_liquidity(sqrt_a, sqrt_price, liquidity)?,
        ))
    } else {
        Ok((
            U256::ZERO,
            amount1_for_liquidity(sqrt_a, sqrt_b, liquidity)?,
        ))
    }
}

fn liquidity_for_amount0(sqrt_a: U256, sqrt_b: U256, amount0: U256) -> Result<u128> {
    let intermediate = mul_div(sqrt_a, sqrt_b, Q96)?;
    to_u128(mul_div(amount0, intermediate, sqrt_b - sqrt_a)?)
}

fn liquidity_for_amount1(sqrt_a: U256, sqrt_b: U256, amount1: U256) -> Result<u128> {
    to_u128(mul_div(amount1, Q96, sqrt_b - sqrt_a)?)
}

fn amount0_for_liquidity(sqrt_a: U256, sqrt_b: U256, liquidity: u128) -> Result<U256> {
    Ok(mul_div(U256::from(liquidity) << 96_usize, sqrt_b - sqrt_a, sqrt_b)? / sqrt_a)
}

fn amount1_for_liquidity(sqrt_a: U256, sqrt_b: U256, liquidity: u128) -> Result<U256> {
    mul_div(U256::from(liquidity), sqrt_b - sqrt_a, Q96)
}

/// Orders the range bounds; an empty or zero-priced range has no meaningful liquidity.
fn ordered(a: U256, b: U256) -> Result<(U256, U256)> {
    let (lo, hi) = if a > b { (b, a) } else { (a, b) };
    if lo.is_zero() || lo == hi {
        Err(Error::SqrtPriceOutOfBounds)
    } else {
        Ok((lo, hi))
    }
}

fn to_u128(value: U256) -> Result<u128> {
    u128::try_from(value).map_err(|_| Error::Overflow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::tick_math::get_sqrt_ratio_at_tick;

    #[test]
    fn add_delta_checks_bounds() {
        assert_eq!(add_delta(1, -1), Ok(0));
        assert_eq!(add_delta(1, i128::MAX), Ok(1 + i128::MAX.unsigned_abs()));
        assert_eq!(add_delta(0, -1), Err(Error::LiquidityOverflow));
        assert_eq!(add_delta(u128::MAX, 1), Err(Error::LiquidityOverflow));
    }

    #[test]
    fn amounts_round_trip_through_liquidity() {
        let (a, b) = (
            get_sqrt_ratio_at_tick(-1_000).unwrap(),
            get_sqrt_ratio_at_tick(1_000).unwrap(),
        );
        let price = get_sqrt_ratio_at_tick(200).unwrap();
        let (amount0, amount1) = (
            U256::from(10_u128.pow(18)),
            U256::from(3_000 * 10_u128.pow(6)),
        );

        let liquidity = get_liquidity_for_amounts(price, a, b, amount0, amount1).unwrap();
        let (back0, back1) = get_amounts_for_liquidity(price, a, b, liquidity).unwrap();
        assert!(back0 <= amount0 && back1 <= amount1);
        // The binding side is reproduced to within rounding.
        assert!(amount0 - back0 <= U256::from(1) || amount1 - back1 <= U256::from(1));
    }

    #[test]
    fn out_of_range_positions_hold_one_token() {
        let (a, b) = (
            get_sqrt_ratio_at_tick(100).unwrap(),
            get_sqrt_ratio_at_tick(200).unwrap(),
        );
        let below = get_sqrt_ratio_at_tick(0).unwrap();
        let above = get_sqrt_ratio_at_tick(300).unwrap();
        assert_eq!(
            get_amounts_for_liquidity(below, a, b, 10_000_000)
                .unwrap()
                .1,
            U256::ZERO
        );
        assert_eq!(
            get_amounts_for_liquidity(above, a, b, 10_000_000)
                .unwrap()
                .0,
            U256::ZERO
        );
    }
}
