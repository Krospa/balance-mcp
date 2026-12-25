//! What the tools take, and two results that the core does not define.

use std::collections::BTreeMap;

use balance_mcp_core::{Applied, Change, Issue, Settings};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where the model is.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ModelArgs {
    /// Path of the model file, relative to the served folder.
    pub model: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RunArgs {
    /// Path of the model file, relative to the served folder.
    pub model: String,
    #[serde(flatten)]
    pub settings: SettingsArgs,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SettingsArgs {
    /// Number of runs, up to 200000. Default 5000.
    #[serde(default)]
    pub runs: Option<u32>,
    /// Seed; the same seed gives the same result. Default 42.
    #[serde(default)]
    pub seed: Option<u64>,
    /// Bot policy. Defaults to the model's first.
    #[serde(default)]
    pub policy: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PatchArgs {
    /// Path of the model file, relative to the served folder.
    pub model: String,
    /// New values for tunable numbers. All are applied, or none.
    pub changes: Vec<Change>,
    #[serde(flatten)]
    pub settings: SettingsArgs,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PoliciesArgs {
    /// Path of the model file, relative to the served folder.
    pub model: String,
    /// Number of runs per policy, up to 200000. Default 5000.
    #[serde(default)]
    pub runs: Option<u32>,
    /// Seed. Default 42.
    #[serde(default)]
    pub seed: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ImpactArgs {
    /// Path of the model file, relative to the served folder.
    pub model: String,
    /// Name of an outcome or metric to measure the impact on. Defaults to the
    /// outcome of the first target that has one, else the first metric.
    #[serde(default)]
    pub measure: Option<String>,
    #[serde(flatten)]
    pub settings: SettingsArgs,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SensitivityArgs {
    /// Path of the model file, relative to the served folder.
    pub model: String,
    /// ID of the target to study. Defaults to the first that is not met.
    #[serde(default)]
    pub target: Option<String>,
    /// Paths to look at, including everything below them, such as `/items`.
    /// Defaults to all.
    #[serde(default)]
    pub only: Vec<String>,
    #[serde(flatten)]
    pub settings: SettingsArgs,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SuggestArgs {
    /// Path of the model file, relative to the served folder.
    pub model: String,
    /// Paths that may be changed, including everything below them, such as
    /// `/items`. Defaults to all.
    #[serde(default)]
    pub only: Vec<String>,
    /// Most numbers to change at once, from 1 to 3. Default 2.
    #[serde(default)]
    pub max_changes: Option<u8>,
    #[serde(flatten)]
    pub settings: SettingsArgs,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct InspectArgs {
    /// Path of the model file, relative to the served folder.
    pub model: String,
    /// Run ID, for example one from `highest_runs` in a report.
    pub run: u64,
    /// Seed of the report that the run ID came from. Default 42.
    #[serde(default)]
    pub seed: Option<u64>,
    /// Policy of the report that the run ID came from.
    #[serde(default)]
    pub policy: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ApplyArgs {
    /// Path of the model file, relative to the served folder.
    pub model: String,
    /// `model_hash` from the test_patch result. Guards against overwriting newer edits.
    pub model_hash: String,
    /// New values for tunable numbers. All are applied, or none.
    pub changes: Vec<Change>,
}

/// Result of checking a model file.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Validation {
    /// Whether the model can be simulated.
    pub valid: bool,
    /// Hash of a valid model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_hash: Option<String>,
    /// Every problem found.
    pub issues: Vec<Issue>,
    /// Probable mistakes in a valid model. They do not stop a simulation.
    pub warnings: Vec<Issue>,
}

/// Result of writing a patch.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Receipt {
    /// Hash of the model after the patch.
    pub model_hash: String,
    /// The changes that were written.
    pub changes: Vec<Applied>,
    /// Changed params that some policies replace with a value of their own, with
    /// the names of those policies. The change has no effect on them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(default)]
    pub fixed_by_profile: BTreeMap<String, Vec<String>>,
    /// Name of the backup of the old version, next to the model.
    pub backup: String,
}

impl SettingsArgs {
    pub fn resolve(self) -> Settings {
        let default = Settings::default();
        Settings {
            runs: self.runs.map_or(default.runs, |runs| runs as usize),
            seed: self.seed.unwrap_or(default.seed),
            policy: self.policy,
        }
    }
}
