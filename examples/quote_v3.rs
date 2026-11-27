//! Quotes a USDC -> WETH swap on a real Uniswap V3 pool snapshot, offline.
//!
//! Run with `cargo run --example quote_v3`.

#[path = "../tests/common/mod.rs"]
mod common;

use amm_math::U256;
use amm_math::price::sqrt_price_x96_to_price;
use amm_math::v3::SwapAmount;

fn main() -> Result<(), amm_math::Error> {
    let fixture = common::fixture();
    let entry = fixture["v3"]
        .as_array()
        .and_then(|pools| pools.iter().find(|p| p["name"] == "USDC/WETH 0.05%"))
        .expect("pool in fixture");
    let pool = common::v3_pool(entry);
    let (usdc, weth) = (6, 18);

    let spot = 1.0 / sqrt_price_x96_to_price(pool.state().sqrt_price_x96, usdc, weth);
    println!(
        "USDC/WETH 0.05% at block {}: 1 WETH = {spot:.2} USDC",
        fixture["block"]
    );
    println!("{} initialized ticks loaded\n", pool.ticks().len());
    println!(
        "{:>14}  {:>14}  {:>12}  {:>7}",
        "USDC in", "WETH out", "avg price", "ticks"
    );

    for amount in [100_u64, 10_000, 1_000_000, 50_000_000] {
        // token0 is USDC, so selling USDC is zero_for_one.
        let result = pool.swap(
            true,
            SwapAmount::ExactIn(U256::from(amount) * U256::from(10u64.pow(6))),
            None,
        )?;
        let weth_out = to_f64(result.amount_out) / 1e18;
        #[allow(clippy::cast_precision_loss)]
        let avg = amount as f64 / weth_out;
        println!(
            "{amount:>14}  {weth_out:>14.6}  {avg:>12.2}  {:>7}",
            result.ticks_crossed
        );
    }
    Ok(())
}

fn to_f64(value: U256) -> f64 {
    value.to_string().parse().expect("decimal")
}
