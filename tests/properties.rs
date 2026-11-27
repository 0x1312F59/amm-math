//! Property tests for invariants that must hold for any input.

use amm_math::U256;
use amm_math::v2;
use amm_math::v3::tick_math::{
    MAX_SQRT_RATIO, MAX_TICK, MIN_SQRT_RATIO, MIN_TICK, get_sqrt_ratio_at_tick,
    get_tick_at_sqrt_ratio,
};
use proptest::prelude::*;

/// Definition of `get_tick_at_sqrt_ratio` as a binary search, used as an oracle
/// for the optimised log2-based implementation.
fn tick_at_sqrt_ratio_reference(sqrt_price: U256) -> i32 {
    let (mut lo, mut hi) = (MIN_TICK, MAX_TICK);
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        if get_sqrt_ratio_at_tick(mid).unwrap() <= sqrt_price {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

fn sqrt_price() -> impl Strategy<Value = U256> {
    // Uniform over the bit length first, so every price magnitude is exercised.
    (33u32..=160, any::<[u64; 3]>()).prop_map(|(bits, limbs)| {
        let raw = U256::from_limbs([limbs[0], limbs[1], limbs[2], 0]);
        let value: U256 = (raw | (U256::from(1) << 191_usize)) >> (192 - bits as usize);
        value.clamp(MIN_SQRT_RATIO, MAX_SQRT_RATIO - U256::from(1))
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    #[test]
    fn tick_at_sqrt_ratio_matches_definition(price in sqrt_price()) {
        prop_assert_eq!(get_tick_at_sqrt_ratio(price).unwrap(), tick_at_sqrt_ratio_reference(price));
    }

    #[test]
    fn sqrt_ratio_is_strictly_increasing(tick in MIN_TICK..MAX_TICK) {
        prop_assert!(get_sqrt_ratio_at_tick(tick).unwrap() < get_sqrt_ratio_at_tick(tick + 1).unwrap());
    }

    #[test]
    fn v2_round_trip_never_favours_the_trader(
        reserve_in in 1_000u128..u128::MAX / 4,
        reserve_out in 1_000u128..u128::MAX / 4,
        amount_in in 1u128..1u128 << 100,
    ) {
        let (r_in, r_out) = (U256::from(reserve_in), U256::from(reserve_out));
        let out = v2::get_amount_out(U256::from(amount_in), r_in, r_out, v2::DEFAULT_FEE_BPS).unwrap();
        prop_assume!(!out.is_zero());
        let needed = v2::get_amount_in(out, r_in, r_out, v2::DEFAULT_FEE_BPS).unwrap();
        prop_assert!(needed <= U256::from(amount_in));
        // The constant product never decreases.
        prop_assert!((r_in + U256::from(amount_in)) * (r_out - out) >= r_in * r_out);
    }
}
