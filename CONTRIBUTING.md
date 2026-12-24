# Contributing

Bug reports, sample models and pull requests are welcome. For a larger change, please open an issue first.

Before you open a pull request, run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

- `balance-mcp-core` does no I/O. Files, terminal and MCP belong in `balance-mcp`.
- Do not allocate or lock inside a simulated run.
- Every bug fix comes with a test.
- If a change alters simulation results on purpose, regenerate `crates/balance-mcp-core/tests/survivor_seed42_2000.json` and note it in the changelog.

Unless you state otherwise, contributions are licensed under MIT OR Apache-2.0, without additional terms.
