# Contributing

Bug reports, sample models and pull requests are welcome. For a larger change, please open an issue first.

Before you open a pull request, run:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The desktop app needs Rust 1.95; the other crates have to work with 1.88.

- `balance-mcp-core` does no I/O. Reading and writing models belongs in `balance-mcp-files`, terminal and MCP in `balance-mcp`, and the window in `balance-mcp-gui`.
- The window's words are in `crates/balance-mcp-gui/src/text.rs`, in every language. A missing translation does not compile.
- `packaging/mcpb` holds the extension for the Claude desktop app. A new tool also goes into its `manifest.json`; a test compares the two. `check.mjs` there tries a finished extension; the release workflow runs it, also for pull requests that change the packaging.
- Do not allocate or lock inside a simulated run.
- Every bug fix comes with a test.
- If the model format changes, update `model_format.md` and run `cargo run -- schema > schema/model.schema.json`.
- If a change alters simulation results on purpose, regenerate `crates/balance-mcp-core/tests/survivor_seed42_2000.json` and note it in the changelog.

## Releasing

1. Set the version in `Cargo.toml`, also on the `balance-mcp-*` lines of `crates/*/Cargo.toml`, and the heading in `CHANGELOG.md`.
2. If dependencies changed, install [cargo-about](https://github.com/EmbarkStudios/cargo-about) and run `cargo about generate --workspace about.hbs -o THIRD-PARTY-LICENSES.md`.
3. Commit and push, then push a tag with the same version: `git tag v0.5.0 && git push origin v0.5.0`.
4. The release workflow builds the programs and prepares a draft release on GitHub. Check it, then publish it.

Unless you state otherwise, contributions are licensed under MIT OR Apache-2.0, without additional terms.
