# Model format

A model is one JSON file. The game advances in steps; a step can be a second, turn, pull or day. Each step, the rules run from top to bottom.

```json
{
  "schema_version": 1,
  "name": "Dungeon run",
  "clock": { "step": 1, "max_steps": 60, "timeout_outcome": "escaped", "unit": "turn" },
  "params": {
    "attack": { "value": 10, "bounds": [5, 20] },
    "dodge": { "value": 0.2, "bounds": [0, 0.5] },
    "start_hp": { "value": 225, "locked": true }
  },
  "tables": {
    "floor": [
      { "from": 0, "enemy_hp": 30, "enemy_attack": 4 },
      { "from": 20, "enemy_hp": 55, "enemy_attack": 7 }
    ]
  },
  "stats": { "power": "attack", "armor": 0 },
  "state": { "hp": "start_hp", "enemy": 30, "gold": 0 },
  "derived": { "danger": "max(0, floor.enemy_attack - armor)" },
  "items": {
    "sword": { "weight": 3, "max_stacks": 3, "effects": [{ "stat": "power", "mode": "percent", "value": { "value": 0.3, "bounds": [0.1, 0.6] } }] },
    "shield": { "weight": 2, "max_stacks": 3, "effects": [{ "stat": "armor", "mode": "flat", "value": 1 }] }
  },
  "rules": [
    { "id": "hit", "do": [{ "op": "add", "target": "enemy", "value": "-power" }] },
    { "id": "enemy_hits", "chance": "1 - dodge", "do": [{ "op": "add", "target": "hp", "value": "-danger" }] },
    { "id": "enemy_falls", "when": "enemy <= 0", "do": [
      { "op": "add", "target": "gold", "value": 5 },
      { "op": "set", "target": "enemy", "value": "floor.enemy_hp" }
    ] },
    { "id": "shop", "every": 10, "do": [{ "op": "offer", "count": 2 }] },
    { "id": "death", "when": "hp <= 0", "do": [{ "op": "end", "outcome": "died" }] }
  ],
  "policies": { "random": {}, "greedy": { "maximize": "power + 5 * armor" } },
  "metrics": { "gold": { "agg": "last", "expr": "gold" }, "turns": { "agg": "last", "expr": "t" } },
  "targets": [
    { "id": "escape_rate", "outcome": "escaped", "range": [0.4, 0.6] },
    { "id": "typical_gold", "metric": "gold", "stat": "p50", "range": [50, null] }
  ]
}
```

Only `schema_version`, `clock` and `rules` are required.

## Numbers

A plain number is fixed. `{ "value": 10, "bounds": [5, 20] }` may be tuned within its bounds. Add `"locked": true` to show a number but refuse patches. This works in `params`, table cells (not `from`), item `weight`, effect `value`, and shop `costs` and `values`.

## Sections

- `clock`: `step` is the length of a step, `max_steps` the longest run, `timeout_outcome` the outcome if no rule ends it.
- `params`: named constants.
- `tables`: values that change over time. A row applies from its `from` time until the next row. The first must start at 0. Read a cell as `table.column`.
- `stats`: values that items modify: `(base + flat) * (1 + percent) * multiply`, over all owned stacks.
- `state`: values that rules change, with their starting value.
- `derived`: shorthand expressions, kept up to date.
- `items`: things the bot can pick. `weight` sets how often one is offered.
- `shop`: upgrades bought tier by tier. See below.
- `rules`: see below.
- `policies`: kinds of players. `{}` picks at random; `maximize` picks the option that gives the highest value right away. A policy can also be a player profile, see below. The first policy is the default.
- `metrics`: one number per run. `agg` is `last`, `max`, `min`, `sum` or `mean` over steps.
- `targets`: goals. One of `outcome` (a share from 0 to 1), `metric` with `stat` (`mean`, a percentile such as `p50`, or a ratio such as `p99/p50`), or `item_impact` with an outcome or metric: how much each item changes it. All items must be in range, so `[-0.1, 0.1]` keeps items close in strength. `range` is `[low, high]`; `null` means no limit.

IDs use letters, digits and `_`. Params, stats, state and derived values share one namespace. An expression sees only what comes before it, in this order: params, stats, state, then `t`, tables and shop levels, then derived. Rules, policies and metrics see everything.

## Rules

- `every`: run only on every Nth step.
- `when`: run only if this is not 0.
- `chance`: then run with this probability.
- `do`: actions in order.
  - `set` or `add`: change the state value `target` by `value`.
  - `offer`: offer `count` different items; the bot takes one.
  - `shop`: open the shop; the bot buys until it wants nothing it can pay for.
  - `end`: end the run with `outcome`.

## Shop

```json
"state": { "coins": 0 },
"stats": { "armor": 0 },
"shop": {
  "plating": {
    "currency": "coins",
    "costs": [100, { "value": 250, "bounds": [150, 400] }, 600],
    "effects": [{ "stat": "armor", "mode": "flat", "values": [1, 3, 6] }]
  }
},
"rules": [{ "id": "spend", "do": [{ "op": "shop" }] }]
```

- `currency` is the state value that pays. `costs` has one price per tier.
- `values` has one number per tier: the total effect at that tier, not what it adds to the tier before. Here the third tier gives 6 armor, not 10. `mode` works as for items.
- Read the owned level as `shop.plating`, from 0 to the number of tiers. It is available from `derived` on.
- The shop opens only when a rule runs `{ "op": "shop" }`. A model whose rules never do is valid, but validation warns about it.
- If the costs of an upgrade never fall from tier to tier, `suggest_patch` keeps it that way. Equal costs are fine.
- A tier is bought only if the money covers it, so a purchase never makes money negative. The last tier is the last.
- Without `effects`, an upgrade only has a level, which expressions can use.

## Player profiles

```json
"policies": {
  "tank": {
    "params": { "dodge": 0.1 },
    "buy": [
      { "pick": "focus", "goals": [{ "upgrade": "plating", "level": "max" }] },
      { "pick": "mix", "weights": { "blade": 3 }, "others": 1, "until": [{ "upgrade": "blade", "level": 4 }], "save": false },
      { "pick": "cheapest", "limits": { "charm": 2 } }
    ]
  }
}
```

- `params` replaces params for this player, such as a skill. Values are plain numbers within the param's bounds; a locked param may be replaced too. You enter skill; it is not predicted.
- A patch to a param that a profile replaces does not affect that profile. Results list such params in `fixed_by_profile`, and `sensitivity` and `suggest_patch` skip them.
- `maximize` still decides what to take from an `offer`; without it, the pick is random.
- `buy` lists stages. The player goes through them in order, several in one visit if the money lasts, and buys nothing after the last one.
  - `cheapest`: the lowest price; equal prices go to the upgrade listed first. Currencies are compared as plain numbers.
  - `focus`: the `goals` in order. `level` is a number or `"max"`. The stage ends when all are reached.
  - `mix`: a random choice by `weights`. All upgrades that are not named share the weight `others` equally.
- `until`, for `cheapest` and `mix`, ends the stage when all its goals are reached. Without it, the stage lasts until nothing it wants is left.
- `limits` is the highest level to buy of an upgrade during the stage.
- `save` is `true` by default: the player waits until the target is affordable, and a `mix` remembers what it drew. With `false`, `focus` and `cheapest` buy the cheapest affordable tier meanwhile, and `mix` draws only from what is affordable.

Policies without `buy` can shop too:

- `{}` buys at random, only among the tiers it can pay for, until it can pay for none.
- `maximize` buys the affordable tier that raises its goal most. If none raises it, it buys nothing and keeps the money.

## Expressions

Numbers, names, `t` (time, starting at one step), `+ - * / %`, `< <= > >= == !=`, `and or not`, `if(c, a, b)`, `min max clamp floor ceil abs sqrt pow exp ln`. Division by zero is an error that names the rule; guard it with `if`.

## Tips

- Stand in for movement, aim and skill with a parameter, such as "average targets hit".
- For crits, use two rules: one always hits, one with `chance` adds the extra damage.
- For a cap, add a rule: `when` `hp > max_hp`, `set` `hp` to `max_hp`.
- For players who differ in skill or in how they spend, write one profile each and use `compare_policies`.
- Give the model a greedy policy per strategy. If one does far better than the others, players will find it too.
- Give tunable numbers honest bounds. They are the limits an agent has to respect.
