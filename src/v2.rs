//! Constant-product (`x * y = k`) pools: Uniswap V2 and its many forks.
//!
//! The fee is expressed in basis points so forks with non-standard fees
//! (`PancakeSwap`'s 25 bps, for example) work without special cases. With the
//! default 30 bps the results are identical to `UniswapV2Library`.

use alloy_primitives::U256;

use crate::{Error, Result};

/// Fee charged by Uniswap V2, in basis points (0.30%).
pub const DEFAULT_FEE_BPS: u32 = 30;

const BPS: u32 = 10_000;

/// Output amount for an exact input, as computed by `UniswapV2Library.getAmountOut`.
///
/// ```
/// use alloy_primitives::U256;
/// use amm_math::v2;
///
/// let out = v2::get_amount_out(
///     U256::from(1_000),
///     U256::from(1_000_000),
///     U256::from(2_000_000),
///     v2::DEFAULT_FEE_BPS,
/// )?;
/// assert_eq!(out, U256::from(1_992));
/// # Ok::<(), amm_math::Error>(())
/// ```
pub fn get_amount_out(
    amount_in: U256,
    reserve_in: U256,
    reserve_out: U256,
    fee_bps: u32,
) -> Result<U256> {
    if amount_in.is_zero() {
        return Err(Error::ZeroAmount);
    }
    if reserve_in.is_zero() || reserve_out.is_zero() {
        return Err(Error::InsufficientLiquidity);
    }
    let amount_in_with_fee = amount_in
        .checked_mul(U256::from(fee_multiplier(fee_bps)?))
        .ok_or(Error::Overflow)?;
    let numerator = amount_in_with_fee
        .checked_mul(reserve_out)
        .ok_or(Error::Overflow)?;
    let denominator = reserve_in
        .checked_mul(U256::from(BPS))
        .and_then(|r| r.checked_add(amount_in_with_fee))
        .ok_or(Error::Overflow)?;
    Ok(numerator / denominator)
}

/// Input amount required for an exact output, as computed by `UniswapV2Library.getAmountIn`.
pub fn get_amount_in(
    amount_out: U256,
    reserve_in: U256,
    reserve_out: U256,
    fee_bps: u32,
) -> Result<U256> {
    if amount_out.is_zero() {
        return Err(Error::ZeroAmount);
    }
    if reserve_in.is_zero() || amount_out >= reserve_out {
        return Err(Error::InsufficientLiquidity);
    }
    let numerator = reserve_in
        .checked_mul(amount_out)
        .and_then(|n| n.checked_mul(U256::from(BPS)))
        .ok_or(Error::Overflow)?;
    let denominator = (reserve_out - amount_out)
        .checked_mul(U256::from(fee_multiplier(fee_bps)?))
        .ok_or(Error::Overflow)?;
    (numerator / denominator)
        .checked_add(U256::from(1))
        .ok_or(Error::Overflow)
}

fn fee_multiplier(fee_bps: u32) -> Result<u32> {
    BPS.checked_sub(fee_bps)
        .filter(|&m| m > 0)
        .ok_or(Error::InvalidFee)
}

/// A snapshot of a V2 pair's reserves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    /// Reserve of `token0`.
    pub reserve0: U256,
    /// Reserve of `token1`.
    pub reserve1: U256,
    /// Swap fee in basis points.
    pub fee_bps: u32,
}

impl Pair {
    /// A pair with the standard Uniswap V2 fee.
    #[must_use]
    pub const fn new(reserve0: U256, reserve1: U256) -> Self {
        Self {
            reserve0,
            reserve1,
            fee_bps: DEFAULT_FEE_BPS,
        }
    }

    /// Output for an exact input; `zero_for_one` sells `token0` for `token1`.
    pub fn amount_out(&self, zero_for_one: bool, amount_in: U256) -> Result<U256> {
        let (reserve_in, reserve_out) = self.oriented(zero_for_one);
        get_amount_out(amount_in, reserve_in, reserve_out, self.fee_bps)
    }

    /// Input required for an exact output; `zero_for_one` sells `token0` for `token1`.
    pub fn amount_in(&self, zero_for_one: bool, amount_out: U256) -> Result<U256> {
        let (reserve_in, reserve_out) = self.oriented(zero_for_one);
        get_amount_in(amount_out, reserve_in, reserve_out, self.fee_bps)
    }

    const fn oriented(&self, zero_for_one: bool) -> (U256, U256) {
        if zero_for_one {
            (self.reserve0, self.reserve1)
        } else {
            (self.reserve1, self.reserve0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_degenerate_inputs() {
        let one = U256::from(1);
        assert_eq!(
            get_amount_out(U256::ZERO, one, one, 30),
            Err(Error::ZeroAmount)
        );
        assert_eq!(
            get_amount_out(one, U256::ZERO, one, 30),
            Err(Error::InsufficientLiquidity)
        );
        assert_eq!(
            get_amount_out(one, one, one, 10_000),
            Err(Error::InvalidFee)
        );
        assert_eq!(
            get_amount_in(U256::from(5), one, U256::from(5), 30),
            Err(Error::InsufficientLiquidity)
        );
    }

    #[test]
    fn amount_in_covers_amount_out() {
        let pair = Pair::new(U256::from(5_000_000_u64), U256::from(9_000_000_u64));
        for out in [1_u64, 17, 1_000, 250_000] {
            let input = pair.amount_in(true, U256::from(out)).unwrap();
            assert!(pair.amount_out(true, input).unwrap() >= U256::from(out));
        }
    }
}
