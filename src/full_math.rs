//! Multiply-then-divide without losing precision, mirroring Uniswap's `FullMath`.

use alloy_primitives::{U256, U512};

use crate::{Error, Result};

/// Computes `floor(a * b / denominator)` with a full 512-bit intermediate product.
///
/// Fails if `denominator` is zero or the result does not fit in 256 bits.
///
/// ```
/// use alloy_primitives::U256;
/// use amm_math::full_math::mul_div;
///
/// let max = U256::MAX;
/// assert_eq!(mul_div(max, max, max).unwrap(), max);
/// ```
pub fn mul_div(a: U256, b: U256, denominator: U256) -> Result<U256> {
    if denominator.is_zero() {
        return Err(Error::DivisionByZero);
    }
    if let Some(product) = a.checked_mul(b) {
        return Ok(product / denominator);
    }
    let product: U512 = a.widening_mul(b);
    narrow(product / U512::from(denominator))
}

/// Computes `ceil(a * b / denominator)` with a full 512-bit intermediate product.
///
/// Fails if `denominator` is zero or the result does not fit in 256 bits.
pub fn mul_div_rounding_up(a: U256, b: U256, denominator: U256) -> Result<U256> {
    if denominator.is_zero() {
        return Err(Error::DivisionByZero);
    }
    let (quotient, remainder) = if let Some(product) = a.checked_mul(b) {
        product.div_rem(denominator)
    } else {
        let product: U512 = a.widening_mul(b);
        let (q, r) = product.div_rem(U512::from(denominator));
        (narrow(q)?, narrow(r)?)
    };
    if remainder.is_zero() {
        Ok(quotient)
    } else {
        quotient.checked_add(U256::from(1)).ok_or(Error::Overflow)
    }
}

/// Computes `ceil(a / b)`. The caller guarantees `b != 0`.
pub(crate) fn div_rounding_up(a: U256, b: U256) -> U256 {
    let (quotient, remainder) = a.div_rem(b);
    if remainder.is_zero() {
        quotient
    } else {
        quotient + U256::from(1)
    }
}

fn narrow(value: U512) -> Result<U256> {
    let (low, high) = value.as_limbs().split_at(4);
    if high.iter().any(|&limb| limb != 0) {
        return Err(Error::Overflow);
    }
    Ok(U256::from_limbs_slice(low))
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q128: U256 = U256::from_limbs([0, 0, 1, 0]);

    #[test]
    fn rejects_zero_denominator() {
        assert_eq!(mul_div(Q128, Q128, U256::ZERO), Err(Error::DivisionByZero));
        assert_eq!(
            mul_div_rounding_up(Q128, Q128, U256::ZERO),
            Err(Error::DivisionByZero)
        );
    }

    #[test]
    fn rejects_overflowing_result() {
        assert_eq!(mul_div(Q128, Q128, U256::from(1)), Err(Error::Overflow));
        assert_eq!(
            mul_div_rounding_up(U256::MAX, U256::MAX, U256::MAX - U256::from(1)),
            Err(Error::Overflow)
        );
    }

    #[test]
    fn handles_512_bit_intermediates() {
        // (2^255 * 3) / 2^128 needs 257 bits before the division.
        let a = U256::from(1) << 255;
        assert_eq!(
            mul_div(a, U256::from(3), Q128).unwrap(),
            U256::from(3) << 127
        );
        assert_eq!(mul_div(U256::MAX, U256::MAX, U256::MAX).unwrap(), U256::MAX);
    }

    #[test]
    fn rounds_up_only_when_inexact() {
        assert_eq!(
            mul_div_rounding_up(U256::from(6), U256::from(2), U256::from(4)).unwrap(),
            U256::from(3)
        );
        assert_eq!(
            mul_div_rounding_up(U256::from(7), U256::from(2), U256::from(4)).unwrap(),
            U256::from(4)
        );
        let a = U256::from(1) << 255;
        assert_eq!(
            mul_div_rounding_up(a, U256::from(3), Q128 + U256::from(1)).unwrap(),
            mul_div(a, U256::from(3), Q128 + U256::from(1)).unwrap() + U256::from(1)
        );
    }
}
