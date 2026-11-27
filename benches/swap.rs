//! Benchmarks on real mainnet pool state from the test fixture.
//!
//! Run with `cargo bench`.

#[path = "../tests/common/mod.rs"]
mod common;

use std::hint::black_box;

use amm_math::U256;
use amm_math::v2;
use amm_math::v3::SwapAmount;
use amm_math::v3::tick_math::{get_sqrt_ratio_at_tick, get_tick_at_sqrt_ratio};
use criterion::{Criterion, criterion_group, criterion_main};

fn tick_math(c: &mut Criterion) {
    c.bench_function("tick_math/get_sqrt_ratio_at_tick", |b| {
        b.iter(|| get_sqrt_ratio_at_tick(black_box(-195_123)));
    });
    let price = get_sqrt_ratio_at_tick(-195_123).unwrap() + U256::from(12_345);
    c.bench_function("tick_math/get_tick_at_sqrt_ratio", |b| {
        b.iter(|| get_tick_at_sqrt_ratio(black_box(price)));
    });
}

fn v2_quote(c: &mut Criterion) {
    let (r_in, r_out) = (
        U256::from(30_000_000_000_000_u64),
        U256::from(10_u128.pow(22)),
    );
    c.bench_function("v2/get_amount_out", |b| {
        b.iter(|| {
            v2::get_amount_out(
                black_box(U256::from(1_000_000_u64)),
                r_in,
                r_out,
                v2::DEFAULT_FEE_BPS,
            )
        });
    });
}

fn v3_swap(c: &mut Criterion) {
    let fixture = common::fixture();
    let entry = fixture["v3"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "USDC/WETH 0.05%")
        .expect("pool in fixture");
    let pool = common::v3_pool(entry);

    for (label, usdc) in [("1k USDC", 1_000_u64), ("10M USDC", 10_000_000)] {
        let amount = SwapAmount::ExactIn(U256::from(usdc * 1_000_000));
        let ticks = pool.swap(true, amount, None).unwrap().ticks_crossed;
        c.bench_function(&format!("v3/swap {label} ({ticks} ticks crossed)"), |b| {
            b.iter(|| pool.swap(black_box(true), black_box(amount), None));
        });
    }
}

criterion_group!(benches, tick_math, v2_quote, v3_swap);
criterion_main!(benches);
