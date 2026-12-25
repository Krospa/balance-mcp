# balance-mcp: Architecture Specification v2 (draft)

Status: approved 2026-12-24. Milestones 1 to 4 are implemented. Player profiles and the shop were added 2026-12-25.

## 1. What it is

balance-mcp is an open-source, engine-independent Monte Carlo simulator for game balance. A designer describes a game's rules and numbers in one JSON file. balance-mcp plays it thousands of times and reports whether it meets the design targets. AI agents can do the same through MCP: run, diagnose, try a change in memory, and write it back within limits the designer set.

**Goals**
- Fit many genres without changing Rust code.
- Give the same answer for the same model, seed and version.
- Make the MCP loop safe: agents see only what they need and cannot exceed bounds.

**Non-goals for 1.0**
- Spatial simulation: movement, aiming, collision, pathfinding.
- Predicting human skill. A player profile can hold a skill, such as how often a parry succeeds, but that number comes from the designer, who estimates or measures it. Results compare *versions of the numbers* and *kinds of players as described*; they do not predict real players' win rates.
- A visual rule editor.

Games that depend on space or skill can still be modelled by abstracting them into a parameter, such as "average targets hit". The designer must estimate or measure that value.

## 2. What changed from the original spec

| Original | v2 | Why |
|---|---|---|
| Hardcoded weapons, upgrades, enemies, waves | Declarative model: params, state, stats, rules, items, tables | "Any game" is impossible with a fixed wave-survival schema |
| Combat rules unspecified | Rules live in the model file | Behaviour is visible, reviewable and patchable |
| `DpsGreedy`, `SurvivalGreedy` in code | A policy maximises any expression, or is a player profile with its own params and buying strategy | Works for gold, tempo or any other goal, and shows which players get stuck |
| Run seed = `base_seed + run_id` | Seed hashed from `(seed, run_id, stream)` | With addition, 50,000 runs at seeds 42 and 43 share 49,999 runs, so a "second seed" confirms nothing |
| Item impact = runs with item minus runs without | Paired ablation: same seeds, item banned | The original measure is biased (section 6) |
| PASS / FAIL | PASS / FAIL / INCONCLUSIVE with confidence intervals | Small samples near a limit otherwise flip at random |
| Hand-written JSON-RPC | Official `rmcp` SDK | The 2026-07-28 MCP revision removed the `initialize` handshake; `rmcp` 3.17 knows both that revision and the older ones |
| One binary, GUI by default | CLI + MCP binary; separate GUI binary | Agents and CI need no graphics dependencies |
| MCP third | MCP second, on a thin core | It is the first priority |

## 3. Model format

One JSON file. IDs are object keys, so every value has a stable JSON Pointer (RFC 6901), e.g. `/items/crit_synergy/effects/0/value`.

A plain number is fixed. To make it tunable, write it as an object:

```json
{ "value": 1.4, "bounds": [1.05, 1.6] }
```

`"locked": true` keeps the bounds visible but blocks patches. **Agents can change only values declared as tunable.**

### 3.1 Sections

| Section | Purpose |
|---|---|
| `schema_version` | Integer; unknown versions are rejected |
| `clock` | `step`, `max_steps`, `timeout_outcome`, `unit`. A step can be a second, turn, pull or day |
| `params` | Named numbers |
| `tables` | Step tables keyed by time: waves, level curves, price tiers |
| `stats` | Base expressions that items modify |
| `state` | Values that change during a run |
| `derived` | Expressions recomputed after every rule |
| `items` | Upgrades, cards, gear: `weight`, `max_stacks`, `effects` |
| `shop` | Upgrades bought tier by tier: `currency`, `costs`, `effects` with one total value per tier |
| `rules` | Ordered list: `every`, `when`, `chance`, then `do` |
| `policies` | Kinds of players: how the bot chooses from an offer, which params differ, and what it buys (section 3.6) |
| `metrics` | What to measure: an expression with `last`, `max`, `min`, `sum` or `mean` |
| `targets` | Design goals: an `outcome` share, or a `metric` with `stat` `mean`, `p50` or `p99/p50`, or `item_impact` on either |

### 3.2 Example (shortened wave-survival model)

```json
{
  "schema_version": 1,
  "clock": { "step": 1, "max_steps": 900, "timeout_outcome": "win", "unit": "s" },
  "params": {
    "base_dps":    { "value": 25, "bounds": [10, 60] },
    "targets_hit": { "value": 4, "bounds": [1, 12] },
    "crowd_cap":   { "value": 12, "bounds": [4, 40] },
    "contact":     { "value": 0.021, "bounds": [0.001, 0.2] },
    "base_hp":     { "value": 100, "bounds": [50, 200], "locked": true }
  },
  "tables": {
    "wave": [
      { "from": 0,   "hp": 15, "dps": 4,   "rate": 1.2 },
      { "from": 180, "hp": 60, "dps": 9.5, "rate": 2.4 },
      { "from": 420, "hp": 90, "dps": 18,  "rate": 3.5 }
    ]
  },
  "stats":   { "damage": "base_dps", "area": "targets_hit", "max_hp": "base_hp", "regen": "1", "armor": "0" },
  "state":   { "hp": "max_hp", "enemies": "0" },
  "derived": { "dps": "damage * area" },
  "items": {
    "crit_synergy": { "weight": 3, "max_stacks": 2,
      "effects": [{ "stat": "damage", "mode": "multiply", "value": { "value": 1.4, "bounds": [1.05, 1.6] } }] },
    "regeneration": { "weight": 8, "max_stacks": 5,
      "effects": [{ "stat": "regen", "mode": "flat", "value": { "value": 0.6, "bounds": [0.2, 3] } }] }
  },
  "rules": [
    { "id": "spawn", "do": [{ "op": "add", "target": "enemies", "value": "wave.rate" }] },
    { "id": "kill",  "do": [{ "op": "set", "target": "enemies", "value": "max(0, enemies - min(dps, damage * enemies) / wave.hp)" }] },
    { "id": "hurt",  "do": [{ "op": "add", "target": "hp", "value": "regen - min(enemies, crowd_cap) * wave.dps * contact * (1 - armor)" }] },
    { "id": "cap",   "when": "hp > max_hp", "do": [{ "op": "set", "target": "hp", "value": "max_hp" }] },
    { "id": "death", "when": "hp <= 0", "do": [{ "op": "end", "outcome": "loss" }] },
    { "id": "level_up", "every": 45, "do": [{ "op": "offer", "count": 3 }] }
  ],
  "policies": {
    "random": {},
    "greedy_dps": { "maximize": "damage * area" },
    "greedy_survival": { "maximize": "max_hp * (1 + regen) / (1 - armor)" }
  },
  "metrics": {
    "survival": { "agg": "last", "expr": "t" },
    "peak_dps": { "agg": "max", "expr": "dps" }
  },
  "targets": [
    { "id": "win_rate", "outcome": "win", "range": [0.20, 0.35] },
    { "id": "dps_spread", "metric": "peak_dps", "stat": "p99/p50", "range": [null, 2.5] }
  ]
}
```

### 3.3 Semantics

0. Names must exist before they are used. The order is `params`, `stats`, `state`, then `t`, tables and shop levels, then `derived`; an entry sees only what is above it.
1. Steps run from 1 to `max_steps`; `t = step_index * step`. Table rows cover `[from, next from)`, looked up at the start of the step.
2. `every` counts steps, not time units. Rules run top to bottom. Later rules see earlier changes. `end` stops the run at once; derived values and metrics are still updated. An offer updates stats and derived values immediately.
3. A stat is `(base + sum(flat)) * (1 + sum(percent)) * product(multiply)`. Stacks count once each.
4. `offer` draws distinct items by weight from those below `max_stacks`; the policy picks one. Greedy policies score each option as if taken; ties go to the first drawn.
5. Ending without an `end` rule gives `timeout_outcome`.
6. Division by zero, NaN or infinity ends the run as an error with rule ID, step and seed. It is never silently clamped.

### 3.4 Expressions

Numbers, names, `+ - * / %`, comparisons, `and or not`, `if(c, a, b)`, `min max clamp floor ceil abs sqrt pow exp ln`. No loops, assignment, I/O or user functions, so model files are safe to share.

Expressions compile once to bytecode over numbered slots, with no allocation during a run. We write this small compiler ourselves: the obvious crate, `evalexpr`, is AGPL-3.0 and would conflict with a permissive licence.

### 3.5 Checked against three genres

A throwaway Python interpreter for this format, with no genre-specific code, ran:

| Model | Result |
|---|---|
| Gacha with soft and hard pity | Mean 61.99 pulls over 20,000 runs; exact answer 62.30 |
| Turn-based duel with crits | Plausible 45/55 split over 10,000 runs |
| Wave survival (full version of 3.2, six items) | 25.7% wins over 1,500 runs with the random bot; inside the 20-35% target |

This shows that the format can express these games. It says nothing about Rust performance. Milestone 3 added an idle economy, also without new code. Deckbuilders and multi-actor battles are not yet tested and may need entity lists (section 10).

The original example data could not reach its target under the simplest single-target reading: wave 3 spawns 770 HP of enemies per second against at most 51 DPS. Hence `targets_hit` and defensive items here.

### 3.6 Shop and player profiles

With plain rules, an upgrade shop needs long nested `if`s for prices and a buy rule per upgrade and purchase, because tables are looked up only by time and nothing could say "buy the cheapest". `shop`, the rule action `shop` and `buy` replace them.

1. An upgrade has a price per tier and, per effect, the total value at each tier. Its level is the read-only name `shop.<upgrade>`. Tier values join the stat formula of 3.3 as one flat, percent or multiply term.
2. A visit repeats one decision: buy a tier, or leave. It ends when the player wants nothing it can pay for, so after at most as many purchases as there are tiers. A purchase needs `money >= price`.
3. A buying strategy is a list of stages: `cheapest`, `focus` or `mix`. A stage ends when its goals are reached or nothing it wants is left; the next one starts within the same visit. `save` says whether the player waits for its target. A saving `mix` keeps what it drew, because drawing again on every visit would favour cheap upgrades.
4. Policies without a strategy: `{}` draws evenly among affordable tiers. `maximize` buys the tier that raises its goal most and stops when none does.
5. A profile's `params` replace the model's within their bounds. Locks stop patches, not the designer's own profiles. The model is compiled once more for each such profile, so params stay constants and a run pays nothing.
6. A patch changes the model's param, never a profile's value. Reports name the profiles that a change misses. `sensitivity` and `suggest_patch` skip params that the chosen profile replaces and list them as fixed by profile.
7. A shop that no rule opens is allowed, because a model may be half finished, but `validate`, `validate_model` and the desktop app warn about it. `suggest_patch` never makes the prices of an upgrade fall from tier to tier unless they already do.

Nothing here knows what an upgrade or a skill means. "Armor" and "parry" are only names in a model.

## 4. Repository layout

```text
balance-mcp/
├── crates/
│   ├── balance-mcp-core/     # library: no I/O, async, UI or MCP
│   │   └── src/ model/ expr/ engine/ analysis/ patch/ report/
│   ├── balance-mcp-files/    # library: reads and changes model files safely
│   ├── balance-mcp/          # binary: CLI + MCP
│   └── balance-mcp-gui/      # binary: desktop app
│       └── src/ builder/ king/ views/ app document jobs liquid quips soft text theme
├── models/                  # survivor, gacha, duel, idle, roguelite (each with targets)
├── schema/model.schema.json # generated; gives editors autocomplete
├── packaging/mcpb/          # one-click extension for the Claude desktop app
├── packaging/windows/       # icon, name and version of the Windows programs
├── docs/                    # English first; Turkish introduction in docs/tr/
└── README.md CONTRIBUTING.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE
```

CLI, MCP and GUI are thin shells over the same `core` functions, so they cannot disagree.

**Dependencies** (stable versions on 2026-12-24)
- Core: `serde`, `serde_json` (`preserve_order`), `schemars` 1.2, `rayon` 1.12, `rand` 0.10, `rand_xoshiro` 0.8, `libm`, `thiserror`
- Binary: `clap` 4.6, `rmcp` 3.17, `tokio`, `anyhow`
- GUI: `eframe` 0.38 with OpenGL, `egui_plot` 0.39, `rfd`, `sys-locale`. Files are checked once a second, which needs no `notify`.

Minimum Rust: 1.88 for core and CLI/MCP (`rmcp`), 1.95 for the GUI (`eframe`).

## 5. Engine

- **Random streams.** Each run has separate streams for offers, policy choices, purchases and each `chance` rule. Changing one rule does not reshuffle the others, so before/after comparisons stay paired and need fewer runs.
- **Determinism.** Same model, seed, run count and balance-mcp version gives an identical report, whatever the thread count. Results are collected by run index before aggregation. Maths functions come from `libm`, not the platform, to keep operating systems consistent; CI compares a stored report on Linux, Windows and macOS.
- **Hot loop.** No allocation, locks or string lookups per step. State is a flat `f64` slice, reused per thread.
- **Speed.** Measured in milestone 1 on a 4-core cloud machine: 5,000 runs of the survivor model in about 0.1 s and 50,000 in about 0.8 s.
- **Limits.** Every call has caps on runs, steps and wall time. Expressions are limited to 512 tokens. Hitting one returns an error, not a partial result that looks complete.

## 6. Analysis

- **Outcomes** with 95% Wilson intervals; **metrics** with mean, P10, P50, P90, P99; **share of runs still going** in at most 20 points.
- **Targets.** `PASS` if the whole interval is inside the range, `FAIL` if it is fully outside, otherwise `INCONCLUSIVE` with a suggested run count.
- **Item impact by paired ablation.** Replay the same seeds with the item banned and average the difference. This includes opportunity cost: what the bot takes instead.
- **Sensitivity.** Nudge each tunable value by 5% of its bounds' width to both sides and rank by effect on a target.
- **Policy comparison.** Play the model with every policy, on the same luck. Shows outcomes, metrics, targets, replaced params, and per upgrade the mean time at which it was maxed with the share of runs that never got there. The mean covers only runs that did, so the two belong together. Targets are judged for one policy, so they can pass while one strategy wins almost always and another never.
- **Patch search.** Try each number at five distances to both sides, refine the ones that work to the nearest working value, and combine up to three numbers if none works alone. Results are confirmed on a seed that the search did not use.
- **Outliers.** Run IDs at both extremes of a metric, ready for `inspect_run`.

Why not the original item measure? Runs that last longer collect more items, so every item looks strong. Prototype, survivor model, 1,500 runs, effect on survival in seconds:

| Item | With minus without | Paired ablation (95% CI) |
|---|---:|---:|
| attack_speed | +194 | -138 ± 15 |
| crit_synergy | +198 | -51 ± 11 |
| blast_radius | +187 | -97 ± 14 |
| vitality | +211 | -88 ± 15 |
| regeneration | +348 | +236 ± 13 |
| plating | +227 | +37 ± 13 |

These numbers are from the sample as it was in milestone 1. The original measure calls all six strong. Ablation shows that four are worse than what they displace, and that regeneration dominates. Policy comparison later confirmed it: the survival bot won 98% of runs and the damage bot none, because damage hardly thinned a crowd that was always at its cap. Milestone 3 retuned the sample so that both win 97 to 99% and random picks 24%.

## 7. MCP server

`balance-mcp serve --root <dir> [--allow-write]`, over stdio. Logs go to stderr only. The `.mcpb` extension starts the same command, with the folder and the switch for writing chosen in the Claude desktop app.

| Tool | Purpose |
|---|---|
| `model_format` | Format guide with an example, for agents that write models |
| `describe_model` | Tunable values with pointers, bounds and locks; metrics, policies, targets |
| `validate_model` | Errors with a pointer and a suggested fix, and warnings |
| `run_sim` | Compact report: outcomes, targets, violations, outliers |
| `test_patch` | Before/after on paired seeds, in memory only |
| `inspect_run` | Timeline of one run: choices, table changes, sampled state |
| `compare_policies` | Every policy or player profile side by side |
| `item_impact` | Ablation table |
| `sensitivity` | Which values move a target most |
| `suggest_patch` | Bounded search for the smallest change that meets the targets |
| `apply_patch` | Writes a patch; available only with `--allow-write` |

**Patch**

```json
[{ "path": "/items/crit_synergy/effects/0/value", "value": 1.1 }]
```

The path names the tunable; the server updates its inner `value`. A patch is all-or-nothing, and a rejection lists every violation.

**Safety**
- Read-only by default. Paths that resolve outside `--root`, including through links, are refused.
- `apply_patch` requires the `model_hash` from an earlier result, so it cannot overwrite someone's newer edit.
- Only `.json` files up to 4 MB are read. A missing file and one outside `--root` give the same message.
- Writes go to a temporary file and then rename. The old version is kept as `<name>.<hash>.bak`; backups are never overwritten. Only the changed numbers differ in the file, so diffs stay small.
- One call may use up to 200,000 runs and 20 seconds; the four analysis tools may use 45 seconds.
- Agents cannot change bounds, locks, rules or targets. Those are the designer's.

**Agent ergonomics**
- Structured output with a schema. The text content holds the same JSON, for clients that ignore structured output. A report on the survivor model is about 1 KB.
- Works with clients of the 2026-07-28 protocol and older ones that start with `initialize`.
- Every report carries `model_hash`, seed, run count and version, so anyone can reproduce it.
- `suggest_patch` confirms its result on fresh seeds, so it does not reward luck.

## 8. CLI

```bash
balance-mcp init --template survivor          # start from a sample model
balance-mcp validate model.json
balance-mcp run model.json --runs 5000 --seed 42 --json
balance-mcp diff old.json new.json            # paired comparison
balance-mcp policies model.json               # every bot policy or player profile
balance-mcp items model.json                  # item impact
balance-mcp sensitivity model.json
balance-mcp suggest model.json                # smallest patch that meets all targets
balance-mcp schema                            # JSON Schema for editors
balance-mcp serve --root . [--allow-write]
```

Exit codes for `run` and `diff`: 0 all targets pass, 1 a target failed, 2 invalid input, 3 inconclusive. A balance regression can therefore fail a game's CI.

## 9. Milestones

Each ends with `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` clean, plus a short report.

1. **Core and thin CLI.** Model, validation, expressions, engine, basic statistics, targets, `validate` and `run`. Survivor, gacha and duel models.
   *Done when:* gacha matches the exact mean within its confidence interval, reports are identical on 1 and N threads, and speed is measured.
2. **MCP server.** Seven tools, patching, safety rules.
   *Done when:* a real MCP client completes describe → run → test → apply on the survivor model, and tests cover locked, out-of-bounds, stale-hash and outside-root rejections.
3. **Analysis and public release.** Item impact and targets on it, sensitivity, `suggest_patch`, `diff`, `init`, idle model, docs, prebuilt binaries.
4. **Desktop GUI.** Live sliders, charts, item table, run inspector, file watching, English and Turkish.
   - *New model form*, for people who use neither AI nor JSON: numbers, stages, items and targets. Rules stay as the template has them.
   - *Look:* a band of dark colours that flow into each other carries the verdict, the controls and the king in one pale ink. The window draws its own title bar with the menus in it, except on macOS. The verdict tints the colours, and they run faster during a test. A test keeps them dark enough for the words. A `.json` dropped on the window opens, and the next of five palettes spreads over the band from where it fell; the app remembers it. The title bar sags into the band like a drop to show where; it grows when a file comes near, and a click on it opens the file dialog (`notch.rs`). Charts are made of small square dots, and everything below the band stays plain. Light under the pointer, pages, menus and dialogs come and go softly (`soft.rs`), and nine squares that fill in a random order stand for work in progress.
   - *King:* hand-made ASCII drawings, played from `king/frames.txt`. Leaves through a portal when a test starts and returns when it is done. Results never wait for the animation, and it can be switched off.
   - *Quips:* a small line under the verdict tells what the king is up to (sharpening the sword, slaying monsters, collecting gold, levelling up, the boss), then comments on the result. The jokes live in `quips.rs`, in both languages. They never replace or delay the verdict, and never appear in the CLI, in MCP answers or in reports.

**Code rules:** no `unsafe` or `unwrap` in library code; public items documented; files over about 350 lines are a prompt to split, not a hard limit; every bug fix gets a test.

## 10. Later, only if needed

- Entity lists for multi-actor battles and deckbuilders
- External model adapter: drive a game's own headless build instead of a JSON model
- CSV import for spreadsheet-based data
- Browser version of the GUI
- Visual rule editor

## 11. Decisions

1. **Licence.** MIT OR Apache-2.0, the usual Rust choice, which lets studios adopt it freely.
2. **Name.** `balance-mcp`, chosen 2026-12-24. It was unused on crates.io that day. No trademark check has been done.
