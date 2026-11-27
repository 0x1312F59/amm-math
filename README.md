# amm-math

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![MSRV](https://img.shields.io/badge/rust-1.85%2B-orange.svg)](Cargo.toml)

Exact, offline swap math for Uniswap V2 and V3 style AMMs in Rust.

Every result matches the on-chain contracts **bit for bit**, rounding included. This is
checked by the test suite against values returned by Uniswap's deployed `QuoterV2` and
`Router02` on Ethereum mainnet.

```rust
use amm_math::U256;
use amm_math::v3::{Pool, PoolState, SwapAmount, Tick};

let pool = Pool::new(state, ticks)?; // state and ticks read once from the chain
let quote = pool.swap(true, SwapAmount::ExactIn(U256::from(1_000_000_000u64)), None)?;

println!("out: {}, new price: {}", quote.amount_out, quote.sqrt_price_x96);
```

## Background

Anything that trades against AMMs (routers, arbitrage and liquidation bots, market
makers, backtesters, analytics) needs to know what a swap will return before sending
it. The usual answer is to call the Quoter contract over RPC. That works, but each
quote costs a network round trip and a full EVM execution: milliseconds against a
local node, far more against a hosted provider, which will also rate-limit you. Searching for the best route or the optimal
trade size takes hundreds of quotes, so this quickly becomes the bottleneck.

The alternative is to read pool state once, keep it in memory and compute quotes
locally. That only helps if the local result is **exactly** what the chain would
produce. An answer off by a single wei is enough to revert a transaction with a tight
`amountOutMinimum`, or to turn a profitable trade into a losing one. Getting it exact
is less obvious than it looks: V3 splits a swap into steps at every 256-tick bitmap
word boundary, even where no liquidity changes, and every split rounds. Skip that
detail and large swaps drift by a few base units (the test suite shows exactly that
when the boundary logic is removed).

`amm-math` was built to make local quoting trustworthy:

- **Exact.** One-to-one ports of the Solidity libraries, verified against mainnet.
- **Fast.** A single-range V3 quote takes ~370 ns, so thousands of quotes fit in the
  time of one RPC call.
- **Small.** One dependency (`alloy-primitives`), no I/O, no async, no global state.
  Bring pool state from any source: RPC, an indexer, or a database.
- **Readable.** Each module maps to one Solidity library, so it can be audited side
  by side with the original.

## Features

| Module | Ports | Provides |
|---|---|---|
| `v2` | `UniswapV2Library` | `get_amount_out`, `get_amount_in`, `Pair`, configurable fee for forks |
| `v3::tick_math` | `TickMath` | tick ⇄ sqrt price conversions |
| `v3::sqrt_price_math` | `SqrtPriceMath` | token deltas, next price from input/output |
| `v3::swap_math` | `SwapMath` | a single swap step within one range |
| `v3::liquidity_math` | `LiquidityMath`, `LiquidityAmounts` | liquidity ⇄ token amounts for LP positions |
| `v3::Pool` | `UniswapV3Pool.swap` | full multi-tick swap simulation, exact in / exact out, price limits |
| `full_math` | `FullMath` | 512-bit `mul_div`, `mul_div_rounding_up` |
| `price` | | human-readable prices (display only) |

## Getting started

Requires Rust 1.85 or newer.

```toml
[dependencies]
amm-math = { git = "https://github.com/0x1312F59/amm-math" }
```

Try it on a real pool snapshot without any setup:

```console
$ git clone https://github.com/0x1312F59/amm-math && cd amm-math
$ cargo run --example quote_v3
USDC/WETH 0.05% at block 26506392: 1 WETH = 1720.13 USDC
1411 initialized ticks loaded

       USDC in        WETH out     avg price    ticks
           100        0.058106       1721.00        0
         10000        5.810253       1721.10        0
       1000000      577.634818       1731.20       11
      50000000    24890.973875       2008.76      367
```

### Building a V3 pool from chain data

`Pool` needs the values returned by the pool contract, plus every initialized tick the
swap may reach:

| Field | Source |
|---|---|
| `sqrt_price_x96`, `tick` | `slot0()` |
| `liquidity` | `liquidity()` |
| `fee`, `tick_spacing` | `fee()`, `tickSpacing()` |
| `ticks` | `tickBitmap(word)` to find initialized ticks, then `ticks(index).liquidityNet` |

Read all of them at the same block. Ticks that are missing are treated as
uninitialized, so load enough bitmap words around the current tick to cover the
largest swap you will quote. [`tools/capture_fixture.py`](tools/capture_fixture.py)
is a complete, dependency-free reference for fetching this data.

### Quoting a V2 pair

```rust
use amm_math::U256;
use amm_math::v2::Pair;

let pair = Pair::new(reserve0, reserve1); // from getReserves()
let out = pair.amount_out(true, U256::from(1_000_000u64))?;
let needed = pair.amount_in(true, out)?;
```

Forks with a different fee set `fee_bps`, e.g. `Pair { fee_bps: 25, ..pair }`.

## Verification

Correctness is checked three ways, all run by `cargo test`:

1. **Mainnet differential tests.** [`tests/fixtures/mainnet.json`](tests/fixtures/mainnet.json)
   holds the state of 5 Uniswap V3 pools (every fee tier: 0.01%, 0.05%, 0.30%, 1.00%)
   and 2 V2 pairs, together with 225 quotes returned by `QuoterV2` and `Router02`
   at the same block, ranging from dust to swaps that cross hundreds of ticks. Every
   amount and resulting price must match exactly.
2. **Reference tests.** Known values from the Uniswap V3 core test suite.
3. **Property tests.** `proptest` checks invariants over random inputs, e.g. the
   optimised `get_tick_at_sqrt_ratio` against a binary-search definition, and that V2
   round trips never favour the trader.

See [docs/verification.md](docs/verification.md) for how the fixture is built and how
to regenerate it against your own node.

## Performance

Measured with `cargo bench` on an Intel i9-14900K, using the real USDC/WETH 0.05%
pool from the fixture:

| Operation | Time |
|---|---|
| `get_sqrt_ratio_at_tick` | 22 ns |
| `get_tick_at_sqrt_ratio` | 179 ns |
| V2 `get_amount_out` | 52 ns |
| V3 swap within one range | 370 ns |
| V3 swap of 10M USDC, 101 ticks crossed | 23 µs |

## Scope

Verified: Uniswap V2 and Uniswap V3 on Ethereum mainnet. Forks that reuse these
libraries unchanged (most V2 forks, many V3 forks) produce identical results but are
not separately verified here.

Not covered yet:

- **Uniswap V4.** Same core math, but different swap sign conventions, dynamic fees
  and hooks.
- Other curve families (Curve StableSwap, Solidly stable pools, Algebra).
- `no_std` builds.

## Development

```console
$ cargo test                 # unit, doc, mainnet differential and property tests
$ cargo clippy --all-targets # pedantic lints are enabled in Cargo.toml
$ cargo bench                # criterion benchmarks
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.
