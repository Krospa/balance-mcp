# balance-mcp

Find out whether your game's numbers work before players do.

balance-mcp is a Monte Carlo simulator for game balance. You describe a game's rules and numbers in one JSON file. It plays the game thousands of times in a fraction of a second and tells you whether it meets your design targets, with confidence intervals.

It works for any game you can express as values that change over time: wave survival, gacha rates, turn-based combat and more. It does not depend on a game engine.

> **Status:** early development. The simulator, command line and MCP server work. Deeper analysis and a desktop app are next. See the [specification](docs/SPEC.md).

## Quick start

You need [Rust](https://rustup.rs) 1.88 or newer.

```bash
cargo build --release
./target/release/balance-mcp run models/survivor.json
```

On Windows the program is `target\release\balance-mcp.exe`.

```text
5000 runs, seed 42, policy random, model e025bd9edfb783ca

Targets
  PASS         win_rate         0.2562 [0.24429, 0.26848], wanted 0.2 to 0.35
  FAIL         dps_spread       2.9826 [2.8406, 3.0154], wanted any to 2.5
```

The sample fails one target on purpose: lucky builds are too much stronger than typical ones. Try lowering `crit_synergy`.

## Use it with an AI agent

balance-mcp is an [MCP](https://modelcontextprotocol.io) server. An agent can read your targets, simulate, look into odd runs and test changes without touching the file.

With Claude Code:

```bash
claude mcp add balance-mcp -- /path/to/balance-mcp serve --root /path/to/models
```

With clients that use a JSON file, such as Claude Desktop:

```json
{
  "mcpServers": {
    "balance-mcp": {
      "command": "C:\\path\\to\\balance-mcp.exe",
      "args": ["serve", "--root", "C:\\path\\to\\models"]
    }
  }
}
```

Then ask, for example: *"Which targets does survivor.json miss, and what is the smallest change that fixes it?"*

Agents can only read by default. Add `--allow-write` to let them save changes. Even then they can change only numbers you marked as tunable, within your bounds, and every change leaves a backup.

| Tool | Purpose |
|---|---|
| `model_format` | Explains the file format, so that an agent can write a model for your game |
| `validate_model` | Lists every problem in a file |
| `describe_model` | Targets, policies, metrics and tunable numbers |
| `run_sim` | Simulates and checks the targets |
| `test_patch` | Compares before and after in memory |
| `inspect_run` | Replays one run in detail |
| `apply_patch` | Saves changes; only with `--allow-write` |

## Samples

| Model | Shows |
|---|---|
| [`survivor.json`](models/survivor.json) | Waves, upgrades with stacking, three bot policies |
| [`gacha.json`](models/gacha.json) | Drop rates with soft and hard pity |
| [`duel.json`](models/duel.json) | Turn-based combat with critical hits |

## A small model

```json
{
  "schema_version": 1,
  "clock": { "step": 1, "max_steps": 100, "timeout_outcome": "no_drop", "unit": "kill" },
  "params": { "drop_rate": { "value": 0.05, "bounds": [0.01, 0.2] } },
  "rules": [
    { "id": "roll", "chance": "drop_rate", "do": [{ "op": "end", "outcome": "drop" }] }
  ],
  "metrics": { "kills": { "agg": "last", "expr": "t" } },
  "targets": [{ "id": "patience", "metric": "kills", "stat": "p90", "range": [null, 50] }]
}
```

The [format guide](crates/balance-mcp/src/model_format.md) covers the rest.

## Commands

```bash
balance-mcp validate model.json      # list every problem, with its location
balance-mcp run model.json --runs 20000 --seed 7 --policy greedy_dps --json
balance-mcp serve --root models      # MCP server on standard input and output
```

`run` exits with 0 if all targets pass, 1 if one fails, 2 for invalid input and 3 if more runs are needed to tell. You can use it in CI to catch balance regressions.

## What it cannot tell you

Bots are not players. Results compare versions of your numbers; they do not predict real win rates. Movement, aim and skill are not simulated, so stand in for them with a parameter, such as "average targets hit".

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
