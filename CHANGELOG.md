# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project adheres to
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-11-27

### Added

- Uniswap V2 `get_amount_out` / `get_amount_in` with configurable fee, and `Pair`.
- Uniswap V3 ports of `FullMath`, `TickMath`, `SqrtPriceMath`, `SwapMath`,
  `LiquidityMath` and `LiquidityAmounts`.
- `v3::Pool`: full multi-tick swap simulation with exact input, exact output and
  price limits.
- Floating-point price helpers for display.
- Differential tests against Uniswap `QuoterV2` and `Router02` on Ethereum mainnet,
  property tests and benchmarks.
