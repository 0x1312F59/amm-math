//! Full multi-tick swap simulation, mirroring `UniswapV3Pool.swap`.

use alloy_primitives::U256;

use super::FEE_DENOMINATOR;
use super::liquidity_math::add_delta;
use super::swap_math::compute_swap_step;
use super::tick_math::{
    MAX_SQRT_RATIO, MAX_TICK, MIN_SQRT_RATIO, MIN_TICK, get_sqrt_ratio_at_tick,
    get_tick_at_sqrt_ratio,
};
use crate::{Error, Result};

/// The pool fields read from `slot0()`, `liquidity()`, `fee()` and `tickSpacing()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolState {
    /// Current sqrt price as Q64.96.
    pub sqrt_price_x96: U256,
    /// Current tick, taken from `slot0` rather than derived from the price:
    /// after a swap that ends exactly on a tick boundary the two can differ by one.
    pub tick: i32,
    /// Liquidity active in the current range.
    pub liquidity: u128,
    /// Swap fee in hundredths of a basis point (`500` = 0.05%).
    pub fee: u32,
    /// Spacing between usable ticks.
    pub tick_spacing: i32,
}

/// An initialized tick and the liquidity change applied when crossing it left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tick {
    /// Tick index, a multiple of the pool's tick spacing.
    pub index: i32,
    /// `liquidityNet` from the pool's `ticks()` mapping.
    pub liquidity_net: i128,
}

/// How much of a swap is fixed by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwapAmount {
    /// Spend exactly this much of the input token.
    ExactIn(U256),
    /// Receive exactly this much of the output token.
    ExactOut(U256),
}

/// Outcome of [`Pool::swap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwapResult {
    /// Input paid to the pool, fee included.
    pub amount_in: U256,
    /// Output received from the pool.
    pub amount_out: U256,
    /// Total fee paid, protocol share included.
    pub fee_amount: U256,
    /// Price after the swap.
    pub sqrt_price_x96: U256,
    /// Tick after the swap.
    pub tick: i32,
    /// Active liquidity after the swap.
    pub liquidity: u128,
    /// Number of initialized ticks crossed.
    pub ticks_crossed: u32,
}

/// An in-memory concentrated-liquidity pool that can be quoted without an RPC call.
///
/// The tick list must contain every initialized tick the swap can reach;
/// ticks that are absent are treated as uninitialized, exactly like empty
/// bitmap words on-chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pool {
    state: PoolState,
    ticks: Vec<Tick>,
}

impl Pool {
    /// Builds a pool, validating the fee and the tick list.
    ///
    /// Ticks must be sorted ascending, unique, within bounds and multiples of
    /// `tick_spacing`.
    pub fn new(state: PoolState, ticks: Vec<Tick>) -> Result<Self> {
        if state.fee >= FEE_DENOMINATOR {
            return Err(Error::InvalidFee);
        }
        if state.tick_spacing <= 0 || !(MIN_TICK..=MAX_TICK).contains(&state.tick) {
            return Err(Error::TickOutOfBounds);
        }
        if !(MIN_SQRT_RATIO..MAX_SQRT_RATIO).contains(&state.sqrt_price_x96) {
            return Err(Error::SqrtPriceOutOfBounds);
        }
        let aligned = ticks
            .iter()
            .all(|t| t.index % state.tick_spacing == 0 && (MIN_TICK..=MAX_TICK).contains(&t.index));
        if !aligned || !ticks.windows(2).all(|w| w[0].index < w[1].index) {
            return Err(Error::InvalidTicks);
        }
        Ok(Self { state, ticks })
    }

    /// The pool state this instance was built from.
    #[must_use]
    pub const fn state(&self) -> &PoolState {
        &self.state
    }

    /// The initialized ticks, sorted ascending.
    #[must_use]
    pub fn ticks(&self) -> &[Tick] {
        &self.ticks
    }

    /// Simulates a swap and returns the amounts and the resulting pool state.
    ///
    /// `zero_for_one` sells `token0` for `token1`. Without a `sqrt_price_limit`
    /// the swap may move the price to the edge of the valid range, as the
    /// Uniswap Quoter does. If liquidity runs out before an exact amount is
    /// filled, the result reflects the partial fill, as on-chain.
    pub fn swap(
        &self,
        zero_for_one: bool,
        amount: SwapAmount,
        sqrt_price_limit: Option<U256>,
    ) -> Result<SwapResult> {
        let (specified, exact_in) = match amount {
            SwapAmount::ExactIn(a) => (a, true),
            SwapAmount::ExactOut(a) => (a, false),
        };
        if specified.is_zero() {
            return Err(Error::ZeroAmount);
        }

        let one = U256::from(1);
        let limit = sqrt_price_limit.unwrap_or(if zero_for_one {
            MIN_SQRT_RATIO + one
        } else {
            MAX_SQRT_RATIO - one
        });
        let limit_valid = if zero_for_one {
            limit < self.state.sqrt_price_x96 && limit > MIN_SQRT_RATIO
        } else {
            limit > self.state.sqrt_price_x96 && limit < MAX_SQRT_RATIO
        };
        if !limit_valid {
            return Err(Error::InvalidPriceLimit);
        }

        let mut sqrt_price = self.state.sqrt_price_x96;
        let mut tick = self.state.tick;
        let mut liquidity = self.state.liquidity;
        let mut remaining = specified;
        let mut calculated = U256::ZERO;
        let mut fee_total = U256::ZERO;
        let mut ticks_crossed = 0;

        while !remaining.is_zero() && sqrt_price != limit {
            let sqrt_price_start = sqrt_price;
            let (tick_next, initialized) =
                self.next_initialized_tick_within_one_word(tick, zero_for_one);
            let tick_next = tick_next.clamp(MIN_TICK, MAX_TICK);
            let sqrt_price_next = get_sqrt_ratio_at_tick(tick_next)?;

            let target = if (zero_for_one && sqrt_price_next < limit)
                || (!zero_for_one && sqrt_price_next > limit)
            {
                limit
            } else {
                sqrt_price_next
            };
            let step = compute_swap_step(
                sqrt_price,
                target,
                liquidity,
                remaining,
                exact_in,
                self.state.fee,
            )?;
            sqrt_price = step.sqrt_price_next_x96;

            let paid = step.amount_in + step.fee_amount;
            if exact_in {
                remaining -= paid;
                calculated += step.amount_out;
            } else {
                remaining -= step.amount_out;
                calculated += paid;
            }
            fee_total += step.fee_amount;

            if sqrt_price == sqrt_price_next {
                if initialized {
                    let net = self.liquidity_net(tick_next);
                    liquidity = add_delta(liquidity, if zero_for_one { -net } else { net })?;
                    ticks_crossed += 1;
                }
                tick = if zero_for_one {
                    tick_next - 1
                } else {
                    tick_next
                };
            } else if sqrt_price != sqrt_price_start {
                tick = get_tick_at_sqrt_ratio(sqrt_price)?;
            }
        }

        let filled = specified - remaining;
        let (amount_in, amount_out) = if exact_in {
            (filled, calculated)
        } else {
            (calculated, filled)
        };
        Ok(SwapResult {
            amount_in,
            amount_out,
            fee_amount: fee_total,
            sqrt_price_x96: sqrt_price,
            tick,
            liquidity,
            ticks_crossed,
        })
    }

    /// Equivalent of `TickBitmap.nextInitializedTickWithinOneWord` over the sorted tick list.
    ///
    /// The search is bounded to one 256-bit bitmap word, just like on-chain. This
    /// is not an optimisation: it decides where swap steps are split, and every
    /// split rounds, so matching it is required for bit-exact results.
    fn next_initialized_tick_within_one_word(&self, tick: i32, lte: bool) -> (i32, bool) {
        let spacing = self.state.tick_spacing;
        let compressed = tick.div_euclid(spacing);

        if lte {
            let word_start = (compressed >> 8) << 8;
            let (lo, hi) = (word_start * spacing, compressed * spacing);
            let below = self.ticks.partition_point(|t| t.index <= hi);
            match below.checked_sub(1).map(|i| self.ticks[i].index) {
                Some(index) if index >= lo => (index, true),
                _ => (lo, false),
            }
        } else {
            let next = compressed + 1;
            let word_end = ((next >> 8) << 8) + 255;
            let (lo, hi) = (next * spacing, word_end * spacing);
            let above = self.ticks.partition_point(|t| t.index < lo);
            match self.ticks.get(above).map(|t| t.index) {
                Some(index) if index <= hi => (index, true),
                _ => (hi, false),
            }
        }
    }

    fn liquidity_net(&self, index: i32) -> i128 {
        self.ticks
            .binary_search_by_key(&index, |t| t.index)
            .map_or(0, |i| self.ticks[i].liquidity_net)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::Q96;

    fn pool(ticks: Vec<Tick>) -> Pool {
        let state = PoolState {
            sqrt_price_x96: Q96,
            tick: 0,
            liquidity: 10u128.pow(18),
            fee: 3_000,
            tick_spacing: 60,
        };
        Pool::new(state, ticks).unwrap()
    }

    fn symmetric_position() -> Vec<Tick> {
        vec![
            Tick {
                index: -600,
                liquidity_net: 10i128.pow(18),
            },
            Tick {
                index: 600,
                liquidity_net: -(10i128.pow(18)),
            },
        ]
    }

    #[test]
    fn rejects_invalid_ticks() {
        let state = *pool(vec![]).state();
        let unsorted = vec![
            Tick {
                index: 60,
                liquidity_net: 1,
            },
            Tick {
                index: -60,
                liquidity_net: -1,
            },
        ];
        let misaligned = vec![Tick {
            index: 61,
            liquidity_net: 1,
        }];
        assert_eq!(Pool::new(state, unsorted), Err(Error::InvalidTicks));
        assert_eq!(Pool::new(state, misaligned), Err(Error::InvalidTicks));
    }

    #[test]
    fn rejects_limit_on_the_wrong_side() {
        let p = pool(symmetric_position());
        let up = Some(Q96 + U256::from(1));
        assert_eq!(
            p.swap(true, SwapAmount::ExactIn(U256::from(1)), up),
            Err(Error::InvalidPriceLimit)
        );
    }

    #[test]
    fn stops_at_the_price_limit() {
        let p = pool(symmetric_position());
        let limit = get_sqrt_ratio_at_tick(-120).unwrap();
        let r = p
            .swap(
                true,
                SwapAmount::ExactIn(U256::from(10u128.pow(30))),
                Some(limit),
            )
            .unwrap();
        assert_eq!(r.sqrt_price_x96, limit);
        assert!(r.amount_in < U256::from(10u128.pow(30)));
    }

    #[test]
    fn crossing_out_of_the_position_drops_liquidity() {
        let p = pool(symmetric_position());
        // Selling a lot of token0 pushes the price through tick -600, where liquidity leaves.
        let r = p
            .swap(true, SwapAmount::ExactIn(U256::from(10u128.pow(20))), None)
            .unwrap();
        assert_eq!(r.ticks_crossed, 1);
        assert_eq!(r.liquidity, 0);
        assert_eq!(r.sqrt_price_x96, MIN_SQRT_RATIO + U256::from(1));
    }

    #[test]
    fn exact_out_inverts_exact_in() {
        let p = pool(symmetric_position());
        let forward = p
            .swap(false, SwapAmount::ExactIn(U256::from(10u128.pow(16))), None)
            .unwrap();
        let back = p
            .swap(false, SwapAmount::ExactOut(forward.amount_out), None)
            .unwrap();
        assert_eq!(back.amount_out, forward.amount_out);
        assert!(back.amount_in <= forward.amount_in);
    }
}
