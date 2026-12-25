# Changelog

## Unreleased

- The Windows programs show their name and version under *Properties › Details*
- The Windows programs start without the Visual C++ Redistributable
- Code signing policy, and how to uninstall

## 0.5.0 - 2026-12-25

The first public release. Downloads contain the desktop app and the command, for Windows, macOS and Linux.

- One-click extension (`.mcpb`) for the Claude desktop app on Windows and macOS
- The Windows programs have an icon
- Desktop app with live sliders, charts, all analysis tools, a run inspector and an ASCII king who goes and does the testing
- A model dropped on the window opens, and other colours splash over the band. A notch at its top, like a hanging drop, shows the place and opens the file dialog on a click
- Game-themed quips in the desktop app while a test runs and about its result
- A form for making and editing models without writing JSON
- `shop`: upgrades that are bought tier by tier, with a rule action that opens it. The owned level is readable as `shop.name`
- Validation warns about a shop that no rule opens
- `suggest_patch` keeps the prices of an upgrade from falling from tier to tier
- Player profiles: a policy can replace params, such as a skill, and follow a buying strategy of ordered stages (`cheapest`, `focus`, `mix`)
- Reports show the params a profile replaces and when each upgrade was maxed. `compare_policies` also prints targets in the terminal
- `sensitivity` and `suggest_patch` skip params that the chosen profile replaces and list them as fixed by profile
- Sample model: roguelite, with five kinds of players
- English and Turkish in the desktop app, and a Turkish introduction

## 0.1.0

Never published.

- Model format version 1, with validation that reports every problem and its location
- Deterministic, parallel simulation engine
- Targets with confidence intervals and PASS, FAIL or INCONCLUSIVE verdicts
- `compare_policies`, `item_impact`, `sensitivity` and `suggest_patch`, as commands and MCP tools
- Targets on `item_impact`, which every item must meet
- `init`, `validate`, `run`, `diff`, `policies`, `items`, `sensitivity`, `suggest`, `serve` and `schema` commands
- MCP server with tools to describe, simulate, inspect, test and patch models
- Sample models: survivor, gacha, duel, idle
- JSON Schema for editors
