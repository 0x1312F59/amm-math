# Verification

`amm-math` claims bit-exact agreement with the on-chain contracts. This document
explains how that claim is tested and how to re-check it yourself.

## The fixture

[`tests/fixtures/mainnet.json`](../tests/fixtures/mainnet.json) is a snapshot of
Ethereum mainnet taken at a single block (recorded in the file). For each pool it
contains:

- the pool state: `slot0`, `liquidity`, `fee`, `tickSpacing`;
- every initialized tick in a window of 4 bitmap words on each side of the current
  tick, with its `liquidityNet`;
- quotes from Uniswap's deployed contracts, made at the same block:
  - V3: `QuoterV2.quoteExactInputSingle` and `quoteExactOutputSingle` in both
    directions, for trade sizes from 10⁻⁶ to 10⁷ whole tokens;
  - V2: `Router02.getAmountOut` and `getAmountIn` against the pair's reserves.

Quotes that revert (an exact output larger than the pool can supply) and quotes
whose final price would leave the captured tick window are skipped, so every quote
in the file can be reproduced from the data next to it.

| Pool | Fee | Tick spacing |
|---|---|---|
| USDC/USDT | 0.01% | 1 |
| USDC/WETH | 0.05% | 10 |
| WBTC/WETH | 0.30% | 60 |
| WETH/USDT | 0.30% | 60 |
| USDC/WETH | 1.00% | 200 |

## What the tests check

[`tests/mainnet.rs`](../tests/mainnet.rs) rebuilds each pool from the fixture,
replays every quote with `Pool::swap` or the `v2` functions, and requires:

- the quoted amount (`amountOut` for exact input, `amountIn` for exact output) to be
  identical;
- for V3, the price after the swap (`sqrtPriceX96After`) to be identical.

Because this runs offline from a committed file, it works on any machine
without an RPC endpoint.

## Regenerating the fixture

[`tools/capture_fixture.py`](../tools/capture_fixture.py) uses only the Python
standard library. It needs a mainnet RPC that serves state for the block it pins
(the latest block minus two by default) and accepts JSON-RPC batch requests. A local
node works best; public endpoints often limit batch size.

```console
$ python3 tools/capture_fixture.py --rpc http://127.0.0.1:8545
$ cargo test --test mainnet
```

Pass `--block N` to pin a specific block (requires an archive node for old blocks).
A new snapshot gives new prices, tick layouts and trade paths, which makes it a
cheap way to test against fresh market conditions.

## Sensitivity

A differential test is only useful if it fails on wrong code. Two deliberate bugs
were used to confirm this:

| Mutation | Result |
|---|---|
| Search for the next tick across the whole range instead of within one bitmap word | fails: a 10,000 WETH → USDT swap is off by 2 base units |
| Round the step fee down instead of up | fails |
