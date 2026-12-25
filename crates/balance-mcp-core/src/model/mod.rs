//! The model file format and its validation.

mod compile;
mod number;
mod program;
mod shop;
mod targets;
mod tunable;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::de::{Deserializer, Error as _, Visitor};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub use number::Number;
pub(crate) use program::{Action, Offer, Program};
pub(crate) use shop::{Goal, Pick, Stage, Upgrade};
pub use targets::{Measure, Quantity, Target};
pub use tunable::Tunable;

/// The only model file version this release understands.
pub const SCHEMA_VERSION: u64 = 1;

/// One problem in a model file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema, thiserror::Error)]
#[error("{pointer}: {message}")]
pub struct Issue {
    /// JSON Pointer to the value at fault. Empty for the whole file.
    pub pointer: String,
    /// What is wrong and, where known, how to fix it.
    pub message: String,
}

impl Issue {
    pub(crate) fn new(pointer: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            pointer: pointer.into(),
            message: message.into(),
        }
    }
}

/// A model file that could not be used. Holds every problem found.
#[derive(Debug, Clone, thiserror::Error)]
#[error("model is invalid: {}", .issues.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))]
pub struct ModelError {
    /// The problems, in file order where possible.
    pub issues: Vec<Issue>,
}

impl ModelError {
    fn one(pointer: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            issues: vec![Issue::new(pointer, message)],
        }
    }
}

/// A validated model, ready to simulate.
#[derive(Debug, Clone)]
pub struct Model {
    pub(crate) program: Program,
    /// Per policy, the program with that policy's params, if it replaces any.
    /// Params are constants in compiled code, so runs pay nothing for this.
    variants: Vec<Option<Program>>,
    hash: String,
    name: Option<String>,
    description: Option<String>,
    tunables: Vec<Tunable>,
}

impl Model {
    /// Parses and validates a model file.
    ///
    /// # Errors
    /// Returns every problem found, each with a JSON Pointer.
    pub fn from_json(text: &str) -> Result<Self, ModelError> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let value: serde_json::Value = serde_json::from_str(text)
            .map_err(|e| ModelError::one("", format!("not valid JSON: {e}")))?;
        match value.get("schema_version").map(serde_json::Value::as_u64) {
            Some(Some(SCHEMA_VERSION)) => {}
            None => {
                return Err(ModelError::one(
                    "/schema_version",
                    format!("missing; add \"schema_version\": {SCHEMA_VERSION}"),
                ));
            }
            Some(_) => {
                return Err(ModelError::one(
                    "/schema_version",
                    format!("unsupported version; this release reads version {SCHEMA_VERSION}"),
                ));
            }
        }
        let file: ModelFile =
            serde_path_to_error::deserialize(&mut serde_json::Deserializer::from_str(text))
                .map_err(|e| ModelError::one(pointer_from_path(e.path()), e.inner().to_string()))?;
        let compile =
            |policy| compile::compile(&file, policy).map_err(|issues| ModelError { issues });
        let program = compile(None)?;
        let variants = program.policies.iter().map(|policy| {
            let replaces = !policy.overrides.is_empty();
            replaces.then(|| compile(Some(policy))).transpose()
        });
        Ok(Self {
            variants: variants.collect::<Result<_, _>>()?,
            program,
            hash: content_hash(&value),
            tunables: tunable::collect(&file),
            name: file.name,
            description: file.description,
        })
    }

    /// Identifies the model's content. Whitespace does not affect it; key order
    /// does, because rules and derived values depend on order.
    pub fn hash(&self) -> &str {
        &self.hash
    }

    /// Display name, if the file has one.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Description, if the file has one.
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// Every number that the designer allows to be tuned.
    pub fn tunables(&self) -> &[Tunable] {
        &self.tunables
    }

    /// Policy names in file order. The first is the default.
    pub fn policies(&self) -> impl Iterator<Item = &str> {
        self.program.policies.iter().map(|p| p.name.as_str())
    }

    /// Params that a policy replaces, with the value it uses. Empty for an
    /// unknown policy.
    pub fn overrides(&self, policy: &str) -> IndexMap<String, f64> {
        let policy = self.program.policies.iter().find(|p| p.name == policy);
        policy.map_or_else(IndexMap::new, |p| p.overrides.iter().cloned().collect())
    }

    /// Which of these paths are params that some policies replace, with the
    /// names of those policies.
    pub fn fixed_by_profile<'p>(
        &self,
        paths: impl Iterator<Item = &'p str>,
    ) -> IndexMap<String, Vec<String>> {
        let replacing = |path: &str| -> Vec<String> {
            let replaces = |(name, _): &(String, f64)| param_path(name) == path;
            let policies = self.program.policies.iter();
            policies
                .filter(|p| p.overrides.iter().any(replaces))
                .map(|p| p.name.clone())
                .collect()
        };
        paths
            .map(|path| (path.to_owned(), replacing(path)))
            .filter(|(_, policies)| !policies.is_empty())
            .collect()
    }

    /// The program that a policy, given by its position, plays.
    pub(crate) fn program_for(&self, policy: usize) -> &Program {
        let variant = self.variants.get(policy).and_then(Option::as_ref);
        variant.unwrap_or(&self.program)
    }

    /// Upgrade names in file order.
    pub fn upgrades(&self) -> impl Iterator<Item = &str> {
        self.program.shop.upgrades.iter().map(|u| u.name.as_str())
    }

    /// Whether there is a shop that no rule opens, so that nobody can buy anything.
    pub fn has_closed_shop(&self) -> bool {
        let mut actions = self.program.rules.iter().flat_map(|r| &r.actions);
        !self.program.shop.upgrades.is_empty() && !actions.any(|a| matches!(a, Action::Shop))
    }

    /// Things that are allowed but are probably mistakes.
    pub fn warnings(&self) -> Vec<Issue> {
        let mut warnings = Vec::new();
        if self.has_closed_shop() {
            warnings.push(Issue::new(
                "/shop",
                "no rule opens the shop, so nothing can be bought; \
                 add { \"op\": \"shop\" } to the actions of a rule",
            ));
        }
        warnings
    }

    /// Metric names in file order.
    pub fn metrics(&self) -> impl Iterator<Item = &str> {
        self.program.metrics.iter().map(|m| m.name.as_str())
    }

    /// Item names in file order.
    pub fn items(&self) -> impl Iterator<Item = &str> {
        self.program.items.iter().map(|i| i.name.as_str())
    }

    /// Every outcome a run can end with.
    pub fn outcomes(&self) -> impl Iterator<Item = &str> {
        self.program.outcomes.iter().map(String::as_str)
    }

    /// Design targets in file order.
    pub fn targets(&self) -> &[Target] {
        &self.program.targets
    }

    /// Unit of the time `t`, such as `s` or `turn`. May be empty.
    pub fn time_unit(&self) -> &str {
        &self.program.unit
    }

    /// Length of one step, in time units.
    pub fn step(&self) -> f64 {
        self.program.step
    }

    /// Longest possible run, in steps.
    pub fn max_steps(&self) -> u32 {
        self.program.max_steps
    }
}

/// JSON Schema of model files, for editors that offer completion.
pub fn file_schema() -> serde_json::Value {
    schemars::schema_for!(ModelFile).to_value()
}

fn content_hash(value: &serde_json::Value) -> String {
    let digest = Sha256::digest(value.to_string().as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// JSON Pointer of a param.
pub(crate) fn param_path(name: &str) -> String {
    format!("/params/{}", escape(name))
}

/// JSON Pointer of the price of a tier, counted from 0.
pub(crate) fn cost_path(upgrade: &str, tier: usize) -> String {
    format!("/shop/{}/costs/{tier}", escape(upgrade))
}

pub(crate) fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn pointer_from_path(path: &serde_path_to_error::Path) -> String {
    use serde_path_to_error::Segment;
    path.iter()
        .filter_map(|segment| match segment {
            Segment::Seq { index } => Some(format!("/{index}")),
            Segment::Map { key } => Some(format!("/{}", escape(key))),
            Segment::Enum { .. } | Segment::Unknown => None,
        })
        .collect()
}

/// A game balance model.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "balance-mcp model", inline)]
pub(crate) struct ModelFile {
    /// Lets editors find the schema. Ignored by the simulator.
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    /// Version of the file format.
    #[serde(rename = "schema_version")]
    #[schemars(range(min = 1, max = 1))]
    _schema_version: u64,
    /// Display name.
    name: Option<String>,
    /// What the model represents.
    description: Option<String>,
    /// Length and end of a run.
    clock: ClockFile,
    /// Named constants.
    #[serde(default)]
    params: IndexMap<String, Number>,
    /// Values that change over time. Read a cell as `table.column`.
    #[serde(default)]
    tables: IndexMap<String, Vec<IndexMap<String, Number>>>,
    /// Values that items modify.
    #[serde(default)]
    stats: IndexMap<String, Source>,
    /// Values that rules change, with their starting value.
    #[serde(default)]
    state: IndexMap<String, Source>,
    /// Shorthand expressions, kept up to date.
    #[serde(default)]
    derived: IndexMap<String, Source>,
    /// Things the bot can pick from an offer.
    #[serde(default)]
    items: IndexMap<String, ItemFile>,
    /// Upgrades that are bought tier by tier. Read the owned level as `shop.name`.
    #[serde(default)]
    shop: IndexMap<String, shop::UpgradeFile>,
    /// What happens each step, from top to bottom.
    rules: Vec<RuleFile>,
    /// Kinds of players: how the bot picks and buys. The first is the default.
    #[serde(default)]
    policies: IndexMap<String, PolicyFile>,
    /// One number per run.
    #[serde(default)]
    metrics: IndexMap<String, MetricFile>,
    /// Design goals.
    #[serde(default)]
    targets: Vec<targets::TargetFile>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ClockFile {
    /// Length of a step in time units.
    step: f64,
    /// Longest possible run.
    max_steps: u32,
    /// Outcome if no rule ends the run.
    timeout_outcome: String,
    /// Name of the time unit.
    #[serde(default)]
    unit: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ItemFile {
    /// How often it is offered, relative to other items.
    weight: Number,
    max_stacks: u32,
    effects: Vec<EffectFile>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct EffectFile {
    stat: String,
    mode: Mode,
    value: Number,
}

/// How an item changes a stat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    Flat,
    Percent,
    Multiply,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    id: String,
    /// Run only on every Nth step.
    every: Option<u32>,
    /// Run only if this is not 0.
    when: Option<Source>,
    /// Then run with this probability.
    chance: Option<Source>,
    /// What the rule does, in order.
    #[serde(rename = "do")]
    actions: Vec<ActionFile>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum ActionFile {
    /// Set a state value.
    Set { target: String, value: Source },
    /// Add to a state value.
    Add { target: String, value: Source },
    /// Offer different items, of which the bot takes one.
    Offer { count: u32 },
    /// Open the shop, where the bot buys as its policy says.
    Shop {},
    /// End the run.
    End { outcome: String },
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PolicyFile {
    /// Pick the option that makes this highest. Random if left out.
    maximize: Option<Source>,
    /// Params that differ for this kind of player, such as a skill.
    #[serde(default)]
    params: IndexMap<String, f64>,
    /// What to buy when the shop opens: stages that follow each other.
    buy: Option<Vec<shop::StageFile>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct MetricFile {
    agg: Aggregate,
    expr: Source,
}

/// How a metric turns per-step values into one number per run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Aggregate {
    Last,
    Max,
    Min,
    Sum,
    Mean,
}

/// Expression text. A bare JSON number is accepted as a constant.
#[derive(Debug, Clone)]
pub(crate) struct Source(String);

impl JsonSchema for Source {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Expression".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "An expression such as \"damage * 2\", or a number.",
            "type": ["string", "number"]
        })
    }
}

impl<'de> Deserialize<'de> for Source {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct SourceVisitor;
        impl Visitor<'_> for SourceVisitor {
            type Value = Source;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an expression string or a number")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Source, E> {
                Ok(Source(v.to_owned()))
            }
            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Source, E> {
                if v.is_finite() {
                    Ok(Source(v.to_string()))
                } else {
                    Err(E::custom("number must be finite"))
                }
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Source, E> {
                Ok(Source(v.to_string()))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Source, E> {
                Ok(Source(v.to_string()))
            }
        }
        d.deserialize_any(SourceVisitor).map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests;
