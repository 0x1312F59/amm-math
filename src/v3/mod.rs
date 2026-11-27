//! Concentrated-liquidity pools: Uniswap V3 and forks that share its core math
//! (`SushiSwap` V3, `PancakeSwap` V3 and others).
//!
//! The submodules are one-to-one ports of the Solidity libraries, so behaviour
//! can be checked line by line against the original contracts. [`Pool`] ties
//! them together into a complete swap simulation.

pub mod liquidity_math;
pub mod pool;
pub mod sqrt_price_math;
pub mod swap_math;
pub mod tick_math;

use alloy_primitives::{U256, uint};

pub use pool::{Pool, PoolState, SwapAmount, SwapResult, Tick};

/// `2^96`, the scaling factor of Q64.96 sqrt prices.
pub const Q96: U256 = uint!(0x1000000000000000000000000_U256);

/// Fees are expressed in hundredths of a basis point: `1_000_000` = 100%.
pub const FEE_DENOMINATOR: u32 = 1_000_000;
