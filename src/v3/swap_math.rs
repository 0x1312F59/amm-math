//! A single swap step inside one liquidity range, mirroring Uniswap V3's `SwapMath`.

use alloy_primitives::U256;

use super::FEE_DENOMINATOR;
use super::sqrt_price_math::{
    get_amount0_delta, get_amount1_delta, get_next_sqrt_price_from_input,
    get_next_sqrt_price_from_output,
};
use crate::Result;
use crate::full_math::{mul_div, mul_div_rounding_up};

/// Outcome of one [`compute_swap_step`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwapStep {
    /// Price after the step; equals the target when the range was exhausted.
    pub sqrt_price_next_x96: U256,
    /// Input consumed by the step, excluding the fee.
    pub amount_in: U256,
    /// Output produced by the step.
    pub amount_out: U256,
    /// Fee taken from the input.
    pub fee_amount: U256,
}

/// Swaps as far as possible from `sqrt_price_current` towards `sqrt_price_target`.
///
/// `amount_remaining` is the input still to be spent when `exact_in` is true,
/// or the output still to be received otherwise. `fee_pips` is in hundredths
/// of a basis point (`3000` = 0.30%) and must be below `1_000_000`.
/// The direction is implied by the two prices.
pub fn compute_swap_step(
    sqrt_price_current: U256,
    sqrt_price_target: U256,
    liquidity: u128,
    amount_remaining: U256,
    exact_in: bool,
    fee_pips: u32,
) -> Result<SwapStep> {
    let zero_for_one = sqrt_price_current >= sqrt_price_target;
    let fee = U256::from(fee_pips);
    let fee_complement = U256::from(FEE_DENOMINATOR - fee_pips);

    // Amount needed to reach the target, reused when the whole range is consumed.
    let (sqrt_price_next, amount_to_target) = if exact_in {
        let remaining_less_fee = mul_div(
            amount_remaining,
            fee_complement,
            U256::from(FEE_DENOMINATOR),
        )?;
        let to_target = if zero_for_one {
            get_amount0_delta(sqrt_price_target, sqrt_price_current, liquidity, true)?
        } else {
            get_amount1_delta(sqrt_price_current, sqrt_price_target, liquidity, true)?
        };
        let next = if remaining_less_fee >= to_target {
            sqrt_price_target
        } else {
            get_next_sqrt_price_from_input(
                sqrt_price_current,
                liquidity,
                remaining_less_fee,
                zero_for_one,
            )?
        };
        (next, to_target)
    } else {
        let to_target = if zero_for_one {
            get_amount1_delta(sqrt_price_target, sqrt_price_current, liquidity, false)?
        } else {
            get_amount0_delta(sqrt_price_current, sqrt_price_target, liquidity, false)?
        };
        let next = if amount_remaining >= to_target {
            sqrt_price_target
        } else {
            get_next_sqrt_price_from_output(
                sqrt_price_current,
                liquidity,
                amount_remaining,
                zero_for_one,
            )?
        };
        (next, to_target)
    };

    // Recompute both sides for partial steps; reuse the target amount when the range was exhausted.
    let reached_target = sqrt_price_next == sqrt_price_target;
    let (amount_in, mut amount_out) = if zero_for_one {
        (
            if reached_target && exact_in {
                amount_to_target
            } else {
                get_amount0_delta(sqrt_price_next, sqrt_price_current, liquidity, true)?
            },
            if reached_target && !exact_in {
                amount_to_target
            } else {
                get_amount1_delta(sqrt_price_next, sqrt_price_current, liquidity, false)?
            },
        )
    } else {
        (
            if reached_target && exact_in {
                amount_to_target
            } else {
                get_amount1_delta(sqrt_price_current, sqrt_price_next, liquidity, true)?
            },
            if reached_target && !exact_in {
                amount_to_target
            } else {
                get_amount0_delta(sqrt_price_current, sqrt_price_next, liquidity, false)?
            },
        )
    };

    if !exact_in && amount_out > amount_remaining {
        amount_out = amount_remaining;
    }

    // On a partial exact-input step the pool keeps everything that was not swapped as fee.
    let fee_amount = if exact_in && !reached_target {
        amount_remaining - amount_in
    } else {
        mul_div_rounding_up(amount_in, fee, fee_complement)?
    };

    Ok(SwapStep {
        sqrt_price_next_x96: sqrt_price_next,
        amount_in,
        amount_out,
        fee_amount,
    })
}

#[cfg(test)]
mod tests {
    use alloy_primitives::uint;

    use super::*;
    use crate::v3::Q96;

    const ONE_ETHER: u128 = 1_000_000_000_000_000_000;

    #[test]
    fn exact_in_capped_at_target_price() {
        // Reference case from the Uniswap V3 core test suite: price 1 -> target 1.01, 0.06% fee.
        let target = uint!(79623317895830914510639640423_U256);
        let step = compute_swap_step(Q96, target, 2 * ONE_ETHER, U256::from(ONE_ETHER), true, 600)
            .unwrap();
        assert_eq!(step.amount_in, uint!(9975124224178055_U256));
        assert_eq!(step.fee_amount, uint!(5988667735148_U256));
        assert_eq!(step.amount_out, uint!(9925619580021728_U256));
        assert_eq!(step.sqrt_price_next_x96, target);
    }

    #[test]
    fn exact_in_spends_everything_before_target() {
        let target = uint!(250541448375047931186413801569_U256);
        let amount = U256::from(ONE_ETHER);
        let step = compute_swap_step(Q96, target, 2 * ONE_ETHER, amount, true, 600).unwrap();
        assert!(step.sqrt_price_next_x96 < target);
        assert_eq!(step.amount_in + step.fee_amount, amount);
    }

    #[test]
    fn exact_out_never_exceeds_request() {
        let target = uint!(250541448375047931186413801569_U256);
        let wanted = U256::from(ONE_ETHER);
        let step = compute_swap_step(Q96, target, 2 * ONE_ETHER, wanted, false, 600).unwrap();
        assert!(step.sqrt_price_next_x96 < target);
        assert_eq!(step.amount_out, wanted);
    }
}
