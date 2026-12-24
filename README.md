# balance-mcp

Find out whether your game's numbers work before players do.

balance-mcp is a Monte Carlo simulator for game balance. You describe a game's rules and numbers in one JSON file. It plays the game thousands of times in a fraction of a second and tells you whether it meets your design targets, with confidence intervals.

It works for any game you can express as values that change over time: wave survival, gacha rates, turn-based combat and more. It does not depend on a game engine.

> **Status:** early development. The simulator and command line work. The MCP server for AI agents is next, then deeper analysis and a desktop app. See the [specification](docs/SPEC.md).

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

The [specification](docs/SPEC.md#3-model-format) covers the full format.

## Commands

```bash
balance-mcp validate model.json      # list every problem, with its location
balance-mcp run model.json --runs 20000 --seed 7 --policy greedy_dps --json
```

`run` exits with 0 if all targets pass, 1 if one fails, 2 for invalid input and 3 if more runs are needed to tell. You can use it in CI to catch balance regressions.

## What it cannot tell you

Bots are not players. Results compare versions of your numbers; they do not predict real win rates. Movement, aim and skill are not simulated, so stand in for them with a parameter, such as "average targets hit".

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
