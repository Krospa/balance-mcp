//! The model file format and its validation.

mod compile;
mod number;
mod program;
mod targets;
mod tunable;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::de::{Deserializer, Error as _, Visitor};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub use number::Number;
pub(crate) use program::{Action, Offer, Program};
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
        let program = compile::compile(&file).map_err(|issues| ModelError { issues })?;
        Ok(Self {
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
        self.program.policies.iter().map(|(name, _)| name.as_str())
    }

    /// Metric names in file order.
    pub fn metrics(&self) -> impl Iterator<Item = &str> {
        self.program.metrics.iter().map(|m| m.name.as_str())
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

fn content_hash(value: &serde_json::Value) -> String {
    let digest = Sha256::digest(value.to_string().as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModelFile {
    #[serde(rename = "schema_version")]
    _schema_version: u64,
    name: Option<String>,
    description: Option<String>,
    clock: ClockFile,
    #[serde(default)]
    params: IndexMap<String, Number>,
    #[serde(default)]
    tables: IndexMap<String, Vec<IndexMap<String, Number>>>,
    #[serde(default)]
    stats: IndexMap<String, Source>,
    #[serde(default)]
    state: IndexMap<String, Source>,
    #[serde(default)]
    derived: IndexMap<String, Source>,
    #[serde(default)]
    items: IndexMap<String, ItemFile>,
    rules: Vec<RuleFile>,
    #[serde(default)]
    policies: IndexMap<String, PolicyFile>,
    #[serde(default)]
    metrics: IndexMap<String, MetricFile>,
    #[serde(default)]
    targets: Vec<targets::TargetFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClockFile {
    step: f64,
    max_steps: u32,
    timeout_outcome: String,
    #[serde(default)]
    unit: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemFile {
    weight: Number,
    max_stacks: u32,
    effects: Vec<EffectFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectFile {
    stat: String,
    mode: Mode,
    value: Number,
}

/// How an item changes a stat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    Flat,
    Percent,
    Multiply,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    id: String,
    every: Option<u32>,
    when: Option<Source>,
    chance: Option<Source>,
    #[serde(rename = "do")]
    actions: Vec<ActionFile>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum ActionFile {
    Set { target: String, value: Source },
    Add { target: String, value: Source },
    Offer { count: u32 },
    End { outcome: String },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicyFile {
    maximize: Option<Source>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MetricFile {
    agg: Aggregate,
    expr: Source,
}

/// How a metric turns per-step values into one number per run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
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
