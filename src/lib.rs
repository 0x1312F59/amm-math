//! Exact, offline swap math for Uniswap V2 and V3 style AMMs.
//!
//! Every function is a faithful port of the corresponding Solidity code and
//! reproduces on-chain results bit for bit, including rounding. The test suite
//! checks this against Uniswap's own Quoter and Router contracts on Ethereum
//! mainnet.
//!
//! - [`v2`]: constant-product pairs (`getAmountOut` / `getAmountIn`).
//! - [`v3`]: concentrated liquidity, from tick math up to full multi-tick swaps.
//! - [`full_math`]: 512-bit `mul_div`, the building block for both.
//! - [`price`]: floating-point prices for display only.
//!
//! # Quoting a V3 swap without an RPC call
//!
//! ```
//! use alloy_primitives::U256;
//! use amm_math::v3::{Pool, PoolState, SwapAmount, Tick, Q96};
//!
//! let state = PoolState {
//!     sqrt_price_x96: Q96, // price 1.0
//!     tick: 0,
//!     liquidity: 10u128.pow(18),
//!     fee: 3_000, // 0.30%
//!     tick_spacing: 60,
//! };
//! let ticks = vec![
//!     Tick { index: -600, liquidity_net: 10i128.pow(18) },
//!     Tick { index: 600, liquidity_net: -10i128.pow(18) },
//! ];
//! let pool = Pool::new(state, ticks)?;
//!
//! let quote = pool.swap(true, SwapAmount::ExactIn(U256::from(10u64.pow(15))), None)?;
//! assert!(quote.amount_out < U256::from(10u64.pow(15)));
//! # Ok::<(), amm_math::Error>(())
//! ```

mod error;
pub mod full_math;
pub mod price;
pub mod v2;
pub mod v3;

pub use alloy_primitives::U256;
pub use error::{Error, Result};
