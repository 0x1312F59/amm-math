# Contributing

Thanks for your interest in improving `amm-math`.

## Ground rules

- **Exactness comes first.** Every change to the math must keep `cargo test`
  passing, including the mainnet differential tests. If a change alters any output,
  it is a bug unless the on-chain contract behaves the same way.
- **Stay close to the Solidity source.** Functions mirror the original libraries so
  they can be reviewed side by side. Prefer a faithful port over a clever rewrite;
  where Rust code must differ (for example, using checked arithmetic where Solidity
  relies on wrapping), leave a short comment explaining why.
- **Keep dependencies minimal.** The library depends only on `alloy-primitives`.
  Dev-dependencies are fine for tests and benchmarks.

## Before opening a pull request

```console
$ cargo fmt --all
$ cargo clippy --all-targets -- -D warnings
$ cargo test
```

If you touch a hot path, include `cargo bench` numbers before and after.

## Adding a new AMM

New pool types go in their own module (for example `src/v4/`). Each must come with
a differential test against the deployed contract, captured the same way as the
existing fixture (see [docs/verification.md](docs/verification.md)).

## Reporting bugs

A useful report includes the pool address, the block number, the input, and the
expected value from the on-chain quoter.
