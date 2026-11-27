//! Quotes a Uniswap V2 pair with exact input and exact output.
//!
//! Run with `cargo run --example quote_v2`.

use amm_math::U256;
use amm_math::v2::Pair;

fn main() -> Result<(), amm_math::Error> {
    // Roughly 15M USDC (6 decimals) against 5,000 WETH (18 decimals).
    let pair = Pair::new(
        U256::from(15_000_000u64 * 10u64.pow(6)),
        U256::from(5_000u128 * 10u128.pow(18)),
    );

    let usdc_in = U256::from(10_000u64 * 10u64.pow(6));
    let weth_out = pair.amount_out(true, usdc_in)?;
    let usdc_needed = pair.amount_in(true, weth_out)?;

    println!("exact in : 10,000 USDC buys {weth_out} wei WETH");
    println!("exact out: that much WETH costs {usdc_needed} USDC units");
    println!(
        "difference from rounding: {} USDC unit(s)",
        usdc_in - usdc_needed
    );
    Ok(())
}
