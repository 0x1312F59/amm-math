//! Loads the mainnet fixture produced by `tools/capture_fixture.py`.

#![allow(dead_code)]

use amm_math::U256;
use amm_math::v3::{Pool, PoolState, Tick};
use serde_json::Value;

pub const FIXTURE: &str = include_str!("../fixtures/mainnet.json");

pub fn fixture() -> Value {
    serde_json::from_str(FIXTURE).expect("fixture is valid JSON")
}

pub fn u256(v: &Value) -> U256 {
    v.as_str()
        .and_then(|s| s.parse().ok())
        .expect("decimal string")
}

fn int<T: TryFrom<i64>>(v: &Value) -> T {
    v.as_i64()
        .and_then(|n| T::try_from(n).ok())
        .expect("integer in range")
}

/// Builds the V3 pool described by one fixture entry.
pub fn v3_pool(entry: &Value) -> Pool {
    let state = PoolState {
        sqrt_price_x96: u256(&entry["sqrt_price_x96"]),
        tick: int(&entry["tick"]),
        liquidity: entry["liquidity"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .expect("u128"),
        fee: int(&entry["fee"]),
        tick_spacing: int(&entry["tick_spacing"]),
    };
    let ticks = entry["ticks"]
        .as_array()
        .expect("ticks array")
        .iter()
        .map(|t| Tick {
            index: int(&t["index"]),
            liquidity_net: t["liquidity_net"]
                .as_str()
                .and_then(|s| s.parse().ok())
                .expect("i128"),
        })
        .collect();
    Pool::new(state, ticks).expect("fixture pool is valid")
}
