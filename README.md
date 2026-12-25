# balance-mcp

[Türkçe](docs/tr/README.md)

Find out whether your game's numbers work before players do.

balance-mcp is a Monte Carlo simulator for game balance. You describe a game's rules and numbers in one JSON file. It plays the game thousands of times in a fraction of a second and tells you whether it meets your design targets, with confidence intervals.

It works for any game you can express as values that change over time: wave survival, gacha rates, turn-based combat, idle economies and more. It does not depend on a game engine.

![The desktop app, with a changed number and its effect on the targets](docs/images/app.png)

Use it in a desktop app, from an AI agent, or on the command line. All three run the same simulator, so they always agree.

> **Status:** early development. See the [specification](docs/SPEC.md).

## Quick start

Download the file for your system from the [latest release](https://github.com/Krospa/balance-mcp/releases/latest) and unpack it. Nothing needs to be installed.

| System | File ends with |
|---|---|
| Windows | `x86_64-pc-windows-msvc.zip` |
| macOS, Apple silicon | `aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `x86_64-apple-darwin.tar.gz` |
| Linux | `x86_64-unknown-linux-musl.tar.gz` |

`balance-mcp-gui` is the desktop app and `balance-mcp` is the command. On Linux the app needs glibc 2.39 or newer, such as Ubuntu 24.04; the command runs anywhere.

The programs are not signed, so Windows and macOS warn about them the first time. On Windows, choose *More info › Run anyway*. On macOS, run `xattr -dr com.apple.quarantine .` in the unpacked folder. `SHA256SUMS` lets you check a download.

Try the command in the unpacked folder:

```bash
./balance-mcp run models/survivor.json
```

```text
5000 runs, seed 42, policy random, model 2d44a9026237d88d

Targets
  PASS         win_rate         0.2426 [0.23092, 0.25468], wanted 0.2 to 0.35
  FAIL         dps_spread       2.7034 [2.6923, 2.7034], wanted at most 2.5
```

The sample fails one target on purpose: lucky builds are too much stronger than typical ones. Weakening the critical hit item alone makes the game too hard. Ask for a fix that keeps every target:

```bash
./balance-mcp suggest models/survivor.json --only /items
```

## Use the desktop app

No AI and no JSON needed. Open `balance-mcp-gui`:

- **Make a model.** *File › New model…* starts from a template. Fill in the numbers, stages, items and targets in a form. *Edit › Model contents…* changes an open model the same way.
- **Try numbers.** Drag a slider and see each target move at once, next to the saved version. The file changes only when you save, and saving over it leaves a backup.
- **Ask why.** Tabs search for a fix, rank the numbers by effect, measure what each item is worth, compare strategies and replay a single run.

The app follows a file that changes on disk, so it can stay open while an agent or an editor works on the model. It is in English and Turkish. Animations can be switched off in the *View* menu.

The form does not change rules, such as how damage is worked out. Those come from the template; write them in the file, or ask an agent to.

## Use it with an AI agent

balance-mcp is an [MCP](https://modelcontextprotocol.io) server. An agent can read your targets, simulate, look into odd runs and test changes without touching the file.

In the Claude desktop app, no setup file is needed:

1. Download the `.mcpb` file for your system from the [latest release](https://github.com/Krospa/balance-mcp/releases/latest): `x86_64-pc-windows-msvc.mcpb` for Windows, `aarch64-apple-darwin.mcpb` or `x86_64-apple-darwin.mcpb` for macOS.
2. Double-click it, or drag it into *Settings › Extensions*, and choose *Install*.
3. Choose the folder with your models. Turn on *Let Claude save changes* only if you want that.

With Claude Code:

```bash
claude mcp add balance-mcp -- /path/to/balance-mcp serve --root /path/to/models
```

With other clients that use a JSON file:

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

Agents can only read by default. Add `--allow-write`, or turn on the switch in the extension, to let them save changes. Even then they can change only numbers you marked as tunable, within your bounds, and every change leaves a backup.

| Tool | Purpose |
|---|---|
| `model_format` | Explains the file format, so that an agent can write a model for your game |
| `validate_model` | Lists every problem in a file |
| `describe_model` | Targets, policies, metrics and tunable numbers |
| `run_sim` | Simulates and checks the targets |
| `test_patch` | Compares before and after in memory |
| `inspect_run` | Replays one run in detail |
| `compare_policies` | Plays with every bot policy or player profile; shows whether one strategy dominates or a kind of player gets stuck |
| `item_impact` | Measures what each item is worth by banning it |
| `sensitivity` | Ranks the numbers by their effect on a target |
| `suggest_patch` | Searches for the smallest change that meets every target |
| `apply_patch` | Saves changes; only with `--allow-write` |

## Samples

| Model | Shows |
|---|---|
| [`survivor.json`](models/survivor.json) | Waves, upgrades with stacking, three bot policies |
| [`gacha.json`](models/gacha.json) | Drop rates with soft and hard pity |
| [`duel.json`](models/duel.json) | Turn-based combat with critical hits |
| [`idle.json`](models/idle.json) | An idle economy with rising prices, up to the first prestige |
| [`roguelite.json`](models/roguelite.json) | A shop between runs, played by five kinds of players |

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

The [format guide](crates/balance-mcp/src/model_format.md) covers the rest. For completion and checks in your editor, add `"$schema": "path/to/schema/model.schema.json"` to the file.

## Commands

```bash
balance-mcp init game.json --template idle   # survivor, gacha, duel, idle or roguelite
balance-mcp validate game.json               # list every problem, with its location
balance-mcp run game.json --runs 20000 --seed 7 --policy greedy_income --json
balance-mcp diff old.json new.json           # before and after, on the same seeds
balance-mcp policies game.json               # play with every bot policy or player profile
balance-mcp items game.json                  # what each item is worth
balance-mcp sensitivity game.json            # which numbers move a target most
balance-mcp suggest game.json                # smallest change that meets every target
balance-mcp serve --root models              # MCP server on standard input and output
balance-mcp schema                           # JSON Schema of model files
```

`run` and `diff` exit with 0 if all targets pass, 1 if one fails, 2 for invalid input and 3 if more runs are needed to tell. `diff` judges the new version. You can use them in CI to catch balance regressions.

## Build from source

You need [Rust](https://rustup.rs) 1.88 or newer, or 1.95 for the desktop app.

```bash
cargo build --release -p balance-mcp        # the command, in target/release
cargo run --release -p balance-mcp-gui      # the desktop app
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for tests and pull requests.

## What it cannot tell you

Bots are not players. Results compare versions of your numbers; they do not predict real win rates. Movement, aim and skill are not simulated, so stand in for them with a parameter, such as "average targets hit".

## Uninstall

Delete the folder you unpacked. The desktop app keeps its settings in `%APPDATA%\balance-mcp` on Windows, `~/Library/Application Support/balance-mcp` on macOS and `~/.local/share/balance-mcp` on Linux. Remove the extension under *Settings › Extensions* in the Claude desktop app.

## Code signing policy

Releases are not signed yet. The [code signing policy](docs/code-signing.md) says how they are built, who approves them and that the programs send no data anywhere by themselves.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. The desktop app includes the [Google Sans](https://github.com/googlefonts/googlesans) font under the [SIL Open Font License](crates/balance-mcp-gui/fonts/OFL.txt). The licences of the libraries in the programs are in [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).
