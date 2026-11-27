#!/usr/bin/env python3
"""Capture an on-chain fixture for amm-math's differential tests.

Reads pool state (Uniswap V2 reserves, Uniswap V3 slot0/liquidity/ticks) and the
results of the official on-chain quoting contracts at one pinned block, then writes
everything to a JSON file. The Rust test suite replays each quote offline and
requires a bit-exact match.

Standard library only. Needs an Ethereum mainnet RPC that serves state for the
pinned block (any node within its pruning window, or an archive node) and accepts
JSON-RPC batches.

    python3 tools/capture_fixture.py --rpc http://127.0.0.1:8545 \
        --out tests/fixtures/mainnet.json
"""

from __future__ import annotations

import argparse
import json
import sys
import urllib.request

QUOTER_V2 = "0x61fFE014bA17989E743c5F6cB21bF9697530B21e"
ROUTER_V2 = "0x7a250d5630B4cF539739dF2C5dAcb4c659F2488D"

# Pools chosen to cover every standard fee tier / tick spacing.
V3_POOLS = {
    "USDC/USDT 0.01%": "0x3416cF6C708Da44DB2624D63ea0AAef7113527C6",
    "USDC/WETH 0.05%": "0x88e6A0c2dDD26FEEb64F039a2c41296FcB3f5640",
    "WBTC/WETH 0.30%": "0xCBCdF9626bC03E24f779434178A73a0B4bad62eD",
    "WETH/USDT 0.30%": "0x4e68Ccd3E89f51C3074ca5072bbAC773960dFa36",
    "USDC/WETH 1.00%": "0x7BeA39867e4169DBe237d55C8242a8f2fcDcc387",
}
V2_PAIRS = {
    "USDC/WETH": "0xB4e16d0168e52d35CaCD2c6185b44281Ec28C9Dc",
    "WETH/USDT": "0x0d4a11d5EEaaC28EC3F61d100daF4d40471f1852",
}

# Bitmap words fetched on each side of the current tick. A word spans
# 256 * tickSpacing ticks; quotes that would leave this window are skipped.
WORDS_EACH_SIDE = 4

# Trade sizes as fractions of one whole token, from dust to whale.
SIZES = [10**-6, 10**-3, 1, 10, 100, 1_000, 10_000, 100_000, 1_000_000, 10_000_000]

SEL = {
    "slot0()": "3850c7bd",
    "liquidity()": "1a686502",
    "fee()": "ddca3f43",
    "tickSpacing()": "d0c93a7c",
    "token0()": "0dfe1681",
    "token1()": "d21220a7",
    "decimals()": "313ce567",
    "tickBitmap(int16)": "5339c296",
    "ticks(int24)": "f30dba93",
    "getReserves()": "0902f1ac",
    "getAmountOut(uint256,uint256,uint256)": "054d50d4",
    "getAmountIn(uint256,uint256,uint256)": "85f8c259",
    "quoteExactInputSingle((address,address,uint256,uint24,uint160))": "c6a5026a",
    "quoteExactOutputSingle((address,address,uint256,uint24,uint160))": "bd21704a",
}

MIN_TICK, MAX_TICK = -887272, 887272


class Rpc:
    def __init__(self, url: str, chunk: int = 500):
        self.url, self.chunk = url, chunk

    def _post(self, payload):
        req = urllib.request.Request(
            self.url,
            data=json.dumps(payload).encode(),
            headers={"content-type": "application/json", "user-agent": "amm-math-fixture"},
        )
        with urllib.request.urlopen(req, timeout=120) as resp:
            return json.loads(resp.read())

    def call(self, method, params):
        out = self._post({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
        if "error" in out:
            raise RuntimeError(f"{method}: {out['error']}")
        return out["result"]

    def eth_calls(self, calls, block):
        """Batch eth_call; returns hex results, or None where the call reverted."""
        results = []
        for start in range(0, len(calls), self.chunk):
            part = calls[start : start + self.chunk]
            batch = [
                {"jsonrpc": "2.0", "id": i, "method": "eth_call",
                 "params": [{"to": to, "data": "0x" + data}, block]}
                for i, (to, data) in enumerate(part)
            ]
            by_id = {r["id"]: r for r in self._post(batch)}
            results += [by_id[i].get("result") for i in range(len(part))]
        return results


def enc_uint(v: int) -> str:
    return format(v % (1 << 256), "064x")


def enc_addr(a: str) -> str:
    return a[2:].lower().rjust(64, "0")


def words(hexdata: str) -> list[int]:
    raw = hexdata[2:]
    return [int(raw[i : i + 64], 16) for i in range(0, len(raw), 64)]


def signed(v: int, bits: int) -> int:
    v &= (1 << bits) - 1
    return v - (1 << bits) if v >> (bits - 1) else v


def tick_of(sqrt_price: int) -> int:
    """Approximate tick of a sqrt price; only used for the window check."""
    import math

    price = (sqrt_price / 2**96) ** 2
    return math.floor(math.log(price, 1.0001)) if price > 0 else MIN_TICK


def capture_v3(rpc: Rpc, name: str, pool: str, block: str) -> dict:
    keys = ["slot0()", "liquidity()", "fee()", "tickSpacing()", "token0()", "token1()"]
    res = rpc.eth_calls([(pool, SEL[k]) for k in keys], block)
    slot0 = words(res[0])
    sqrt_price, tick = slot0[0], signed(slot0[1], 24)
    liquidity, fee, spacing = words(res[1])[0], words(res[2])[0], signed(words(res[3])[0], 24)
    token0, token1 = "0x" + res[4][-40:], "0x" + res[5][-40:]
    dec0, dec1 = (words(r)[0] for r in rpc.eth_calls(
        [(token0, SEL["decimals()"]), (token1, SEL["decimals()"])], block))

    compressed = tick // spacing
    word_lo, word_hi = (compressed >> 8) - WORDS_EACH_SIDE, (compressed >> 8) + WORDS_EACH_SIDE
    word_ids = list(range(word_lo, word_hi + 1))
    bitmaps = rpc.eth_calls(
        [(pool, SEL["tickBitmap(int16)"] + enc_uint(w)) for w in word_ids], block)
    initialized = [
        ((w << 8) + bit) * spacing
        for w, bm in zip(word_ids, bitmaps)
        for bit in range(256)
        if (words(bm)[0] >> bit) & 1
    ]
    tick_data = rpc.eth_calls(
        [(pool, SEL["ticks(int24)"] + enc_uint(t)) for t in initialized], block)
    ticks = [
        {"index": t, "liquidity_net": str(signed(words(d)[1], 128))}
        for t, d in zip(initialized, tick_data)
    ]
    window = (max(MIN_TICK, (word_lo << 8) * spacing), min(MAX_TICK, ((word_hi << 8) + 255) * spacing))

    quotes = []
    for zero_for_one in (True, False):
        token_in, token_out = (token0, token1) if zero_for_one else (token1, token0)
        for exact_in in (True, False):
            decimals = (dec0 if zero_for_one else dec1) if exact_in else (dec1 if zero_for_one else dec0)
            amounts = sorted({int(s * 10**decimals) for s in SIZES} - {0})
            sel = SEL["quoteExactInputSingle((address,address,uint256,uint24,uint160))" if exact_in
                      else "quoteExactOutputSingle((address,address,uint256,uint24,uint160))"]
            calls = [(QUOTER_V2, sel + enc_addr(token_in) + enc_addr(token_out)
                      + enc_uint(a) + enc_uint(fee) + enc_uint(0)) for a in amounts]
            for amount, out in zip(amounts, rpc.eth_calls(calls, block)):
                if out is None:
                    continue  # reverted, e.g. exact output larger than the pool can fill
                amount_quoted, sqrt_after = words(out)[0], words(out)[1]
                if not window[0] < tick_of(sqrt_after) < window[1]:
                    continue
                quotes.append({
                    "zero_for_one": zero_for_one,
                    "exact_input": exact_in,
                    "amount": str(amount),
                    "quoted": str(amount_quoted),
                    "sqrt_price_x96_after": str(sqrt_after),
                })

    print(f"  v3 {name}: {len(ticks)} ticks, {len(quotes)} quotes", file=sys.stderr)
    return {
        "name": name, "address": pool,
        "sqrt_price_x96": str(sqrt_price), "tick": tick, "liquidity": str(liquidity),
        "fee": fee, "tick_spacing": spacing,
        "tick_window": list(window), "ticks": ticks, "quotes": quotes,
    }


def capture_v2(rpc: Rpc, name: str, pair: str, block: str) -> dict:
    r0, r1 = words(rpc.eth_calls([(pair, SEL["getReserves()"])], block)[0])[:2]
    quotes, calls = [], []
    for zero_for_one in (True, False):
        r_in, r_out = (r0, r1) if zero_for_one else (r1, r0)
        for exp in range(0, 31, 3):
            amount = 10**exp
            for exact_in in (True, False):
                if not exact_in and amount >= r_out:
                    continue
                sel = SEL["getAmountOut(uint256,uint256,uint256)" if exact_in
                          else "getAmountIn(uint256,uint256,uint256)"]
                calls.append((ROUTER_V2, sel + enc_uint(amount) + enc_uint(r_in) + enc_uint(r_out)))
                quotes.append({"zero_for_one": zero_for_one, "exact_input": exact_in, "amount": str(amount)})
    for q, out in zip(quotes, rpc.eth_calls(calls, block)):
        q["quoted"] = str(words(out)[0])
    print(f"  v2 {name}: {len(quotes)} quotes", file=sys.stderr)
    return {"name": name, "address": pair, "reserve0": str(r0), "reserve1": str(r1),
            "fee_bps": 30, "quotes": quotes}


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--rpc", required=True, help="Ethereum mainnet JSON-RPC URL")
    ap.add_argument("--out", default="tests/fixtures/mainnet.json")
    ap.add_argument("--block", type=int, help="block to pin (default: latest - 2)")
    args = ap.parse_args()

    rpc = Rpc(args.rpc)
    number = args.block if args.block is not None else int(rpc.call("eth_blockNumber", []), 16) - 2
    block = hex(number)
    print(f"capturing at block {number}", file=sys.stderr)

    fixture = {
        "chain_id": int(rpc.call("eth_chainId", []), 16),
        "block": number,
        "v2": [capture_v2(rpc, n, a, block) for n, a in V2_PAIRS.items()],
        "v3": [capture_v3(rpc, n, a, block) for n, a in V3_POOLS.items()],
    }
    with open(args.out, "w") as f:
        json.dump(fixture, f, indent=1)
        f.write("\n")
    print(f"wrote {args.out}", file=sys.stderr)


if __name__ == "__main__":
    main()
