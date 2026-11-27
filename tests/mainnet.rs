//! Differential tests against Ethereum mainnet.
//!
//! Every expected value was returned by Uniswap's deployed contracts (`QuoterV2`
//! for V3, Router02 for V2) at the fixture's pinned block. Results must match
//! exactly; regenerate the fixture with `tools/capture_fixture.py`.

mod common;

use amm_math::v2;
use amm_math::v3::SwapAmount;
use common::{fixture, u256, v3_pool};

#[test]
fn v2_matches_router02() {
    let fixture = fixture();
    let mut checked = 0;
    for pair in fixture["v2"].as_array().unwrap() {
        let (r0, r1) = (u256(&pair["reserve0"]), u256(&pair["reserve1"]));
        for q in pair["quotes"].as_array().unwrap() {
            let zero_for_one = q["zero_for_one"].as_bool().unwrap();
            let (reserve_in, reserve_out) = if zero_for_one { (r0, r1) } else { (r1, r0) };
            let amount = u256(&q["amount"]);
            let actual = if q["exact_input"].as_bool().unwrap() {
                v2::get_amount_out(amount, reserve_in, reserve_out, v2::DEFAULT_FEE_BPS)
            } else {
                v2::get_amount_in(amount, reserve_in, reserve_out, v2::DEFAULT_FEE_BPS)
            };
            assert_eq!(actual.unwrap(), u256(&q["quoted"]), "{} {q}", pair["name"]);
            checked += 1;
        }
    }
    assert!(checked > 50, "fixture unexpectedly small");
}

#[test]
fn v3_matches_quoter_v2() {
    let fixture = fixture();
    let mut checked = 0;
    for entry in fixture["v3"].as_array().unwrap() {
        let pool = v3_pool(entry);
        for q in entry["quotes"].as_array().unwrap() {
            let amount = u256(&q["amount"]);
            let exact_in = q["exact_input"].as_bool().unwrap();
            let kind = if exact_in {
                SwapAmount::ExactIn(amount)
            } else {
                SwapAmount::ExactOut(amount)
            };
            let result = pool
                .swap(q["zero_for_one"].as_bool().unwrap(), kind, None)
                .unwrap();

            let quoted = if exact_in {
                result.amount_out
            } else {
                result.amount_in
            };
            assert_eq!(quoted, u256(&q["quoted"]), "{} amount {q}", entry["name"]);
            assert_eq!(
                result.sqrt_price_x96,
                u256(&q["sqrt_price_x96_after"]),
                "{} price {q}",
                entry["name"]
            );
            checked += 1;
        }
    }
    assert!(checked > 100, "fixture unexpectedly small");
}
