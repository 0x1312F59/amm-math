//! Token amounts and price movements within a single liquidity range,
//! mirroring Uniswap V3's `SqrtPriceMath`.
//!
//! Rounding always favours the pool: amounts owed to the pool round up,
//! amounts paid out round down.

use alloy_primitives::{U256, uint};

use super::Q96;
use crate::full_math::{div_rounding_up, mul_div, mul_div_rounding_up};
use crate::{Error, Result};

const U160_MAX: U256 = uint!(0xffffffffffffffffffffffffffffffffffffffff_U256);

/// Amount of `token0` between two prices for the given liquidity:
/// `liquidity * (sqrt_b - sqrt_a) / (sqrt_a * sqrt_b)`.
pub fn get_amount0_delta(
    sqrt_a: U256,
    sqrt_b: U256,
    liquidity: u128,
    round_up: bool,
) -> Result<U256> {
    let (sqrt_a, sqrt_b) = ordered(sqrt_a, sqrt_b);
    if sqrt_a.is_zero() {
        return Err(Error::SqrtPriceOutOfBounds);
    }
    let numerator1 = U256::from(liquidity) << 96_usize;
    let numerator2 = sqrt_b - sqrt_a;
    if round_up {
        Ok(div_rounding_up(
            mul_div_rounding_up(numerator1, numerator2, sqrt_b)?,
            sqrt_a,
        ))
    } else {
        Ok(mul_div(numerator1, numerator2, sqrt_b)? / sqrt_a)
    }
}

/// Amount of `token1` between two prices for the given liquidity:
/// `liquidity * (sqrt_b - sqrt_a)`.
pub fn get_amount1_delta(
    sqrt_a: U256,
    sqrt_b: U256,
    liquidity: u128,
    round_up: bool,
) -> Result<U256> {
    let (sqrt_a, sqrt_b) = ordered(sqrt_a, sqrt_b);
    let liquidity = U256::from(liquidity);
    if round_up {
        mul_div_rounding_up(liquidity, sqrt_b - sqrt_a, Q96)
    } else {
        mul_div(liquidity, sqrt_b - sqrt_a, Q96)
    }
}

/// Price after adding `amount_in` of the input token.
///
/// Rounds so the pool never gives away more than the input pays for.
pub fn get_next_sqrt_price_from_input(
    sqrt_price: U256,
    liquidity: u128,
    amount_in: U256,
    zero_for_one: bool,
) -> Result<U256> {
    check_inputs(sqrt_price, liquidity)?;
    if zero_for_one {
        next_from_amount0_rounding_up(sqrt_price, liquidity, amount_in, true)
    } else {
        next_from_amount1_rounding_down(sqrt_price, liquidity, amount_in, true)
    }
}

/// Price after removing `amount_out` of the output token.
///
/// Rounds so the pool always receives at least what the output costs.
pub fn get_next_sqrt_price_from_output(
    sqrt_price: U256,
    liquidity: u128,
    amount_out: U256,
    zero_for_one: bool,
) -> Result<U256> {
    check_inputs(sqrt_price, liquidity)?;
    if zero_for_one {
        next_from_amount1_rounding_down(sqrt_price, liquidity, amount_out, false)
    } else {
        next_from_amount0_rounding_up(sqrt_price, liquidity, amount_out, false)
    }
}

fn check_inputs(sqrt_price: U256, liquidity: u128) -> Result<()> {
    if sqrt_price.is_zero() {
        return Err(Error::SqrtPriceOutOfBounds);
    }
    if liquidity == 0 {
        return Err(Error::InsufficientLiquidity);
    }
    Ok(())
}

/// `liquidity * sqrt_p / (liquidity +- amount * sqrt_p)`, rounded up.
fn next_from_amount0_rounding_up(
    sqrt_p: U256,
    liquidity: u128,
    amount: U256,
    add: bool,
) -> Result<U256> {
    if amount.is_zero() {
        return Ok(sqrt_p);
    }
    let numerator1 = U256::from(liquidity) << 96_usize;

    if add {
        // Exact formula when it fits, otherwise the equivalent `numerator1 / (numerator1 / sqrt_p + amount)`.
        if let Some(denominator) = amount
            .checked_mul(sqrt_p)
            .and_then(|p| numerator1.checked_add(p))
        {
            return mul_div_rounding_up(numerator1, sqrt_p, denominator);
        }
        let denominator = (numerator1 / sqrt_p)
            .checked_add(amount)
            .ok_or(Error::Overflow)?;
        return Ok(div_rounding_up(numerator1, denominator));
    }

    let product = amount
        .checked_mul(sqrt_p)
        .ok_or(Error::InsufficientLiquidity)?;
    if numerator1 <= product {
        return Err(Error::InsufficientLiquidity);
    }
    to_u160(mul_div_rounding_up(
        numerator1,
        sqrt_p,
        numerator1 - product,
    )?)
}

/// `sqrt_p +- amount / liquidity`, rounded down.
fn next_from_amount1_rounding_down(
    sqrt_p: U256,
    liquidity: u128,
    amount: U256,
    add: bool,
) -> Result<U256> {
    let liquidity = U256::from(liquidity);

    if add {
        let quotient = if amount <= U160_MAX {
            (amount << 96_usize) / liquidity
        } else {
            mul_div(amount, Q96, liquidity)?
        };
        return to_u160(sqrt_p.checked_add(quotient).ok_or(Error::Overflow)?);
    }

    let quotient = if amount <= U160_MAX {
        div_rounding_up(amount << 96_usize, liquidity)
    } else {
        mul_div_rounding_up(amount, Q96, liquidity)?
    };
    if sqrt_p <= quotient {
        return Err(Error::InsufficientLiquidity);
    }
    Ok(sqrt_p - quotient)
}

fn to_u160(value: U256) -> Result<U256> {
    if value > U160_MAX {
        Err(Error::Overflow)
    } else {
        Ok(value)
    }
}

fn ordered(a: U256, b: U256) -> (U256, U256) {
    if a > b { (b, a) } else { (a, b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE_ETHER: u128 = 1_000_000_000_000_000_000;

    #[test]
    fn amount_deltas_round_in_favour_of_the_pool() {
        // Reference values from the Uniswap V3 core test suite (price 1 -> 1.21).
        let a = Q96;
        let b = uint!(87150978765690771352898345369_U256);
        let up = get_amount0_delta(a, b, ONE_ETHER, true).unwrap();
        let down = get_amount0_delta(a, b, ONE_ETHER, false).unwrap();
        assert_eq!(up, uint!(90909090909090910_U256));
        assert_eq!(down, up - U256::from(1));

        let up = get_amount1_delta(a, b, ONE_ETHER, true).unwrap();
        let down = get_amount1_delta(a, b, ONE_ETHER, false).unwrap();
        assert_eq!(up, uint!(100000000000000000_U256));
        assert_eq!(down, up - U256::from(1));
    }

    #[test]
    fn next_price_from_input_matches_reference() {
        let price = Q96;
        let amount = U256::from(ONE_ETHER / 10);
        assert_eq!(
            get_next_sqrt_price_from_input(price, ONE_ETHER, amount, false).unwrap(),
            uint!(87150978765690771352898345369_U256)
        );
        assert_eq!(
            get_next_sqrt_price_from_input(price, ONE_ETHER, amount, true).unwrap(),
            uint!(72025602285694852357767227579_U256)
        );
    }

    #[test]
    fn output_cannot_exceed_reserves() {
        // sqrt price 256 with liquidity 1024: virtual reserves are 4 token0 and 262144 token1.
        let price = Q96 * U256::from(256);
        let liquidity = 1024;
        assert_eq!(
            get_next_sqrt_price_from_output(price, liquidity, U256::from(4), false),
            Err(Error::InsufficientLiquidity)
        );
        assert_eq!(
            get_next_sqrt_price_from_output(price, liquidity, U256::from(262_144), true),
            Err(Error::InsufficientLiquidity)
        );
        assert!(
            get_next_sqrt_price_from_output(price, liquidity, U256::from(262_143), true).is_ok()
        );
    }

    #[test]
    fn rejects_zero_liquidity_and_price() {
        assert_eq!(
            get_next_sqrt_price_from_input(Q96, 0, U256::from(1), true),
            Err(Error::InsufficientLiquidity)
        );
        assert_eq!(
            get_next_sqrt_price_from_input(U256::ZERO, 1, U256::from(1), true),
            Err(Error::SqrtPriceOutOfBounds)
        );
    }
}
