//! The MCP server.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use balance_mcp_core::{
    Applied, Change, Comparison, Description, Issue, Limits, Model, Report, Settings, Trace,
    inspect, patch, simulate,
};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{Json, ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::files::Folder;

const FORMAT_GUIDE: &str = include_str!("model_format.md");

const INSTRUCTIONS: &str = "\
Simulates game balance models: JSON files that describe a game's rules and numbers. \
Usual loop: describe_model to see targets and tunable numbers, run_sim to see which targets fail, \
inspect_run to understand an odd run, test_patch to try changes in memory, \
then apply_patch once the user agrees (only offered if the server may write). \
Prefer the smallest change that meets the targets, and confirm it with a different seed. \
To write a new model, read model_format first, then check the file with validate_model. \
Bots are not players: results compare versions of the numbers, not real win rates.";

/// Caps on what one tool call may use.
const LIMITS: Limits = Limits {
    max_runs: 200_000,
    max_time: Duration::from_secs(20),
};

/// Serves until the client disconnects.
pub fn serve(root: &Path, allow_write: bool) -> Result<()> {
    let server = Server::new(Folder::new(root)?, allow_write);
    let mode = if allow_write {
        "read and write"
    } else {
        "read only"
    };
    eprintln!("balance-mcp: serving {} ({mode})", root.display());
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let service = server
                .serve(rmcp::transport::stdio())
                .await
                .context("MCP client did not connect")?;
            service.waiting().await?;
            Ok(())
        })
}

#[derive(Clone)]
struct Server {
    folder: Arc<Folder>,
    tools: ToolRouter<Self>,
}

/// Where the model is.
#[derive(Debug, Deserialize, JsonSchema)]
struct ModelArgs {
    /// Path of the model file, relative to the served folder.
    model: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct RunArgs {
    /// Path of the model file, relative to the served folder.
    model: String,
    #[serde(flatten)]
    settings: SettingsArgs,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct SettingsArgs {
    /// Number of runs, up to 200000. Default 5000.
    #[serde(default)]
    runs: Option<u32>,
    /// Seed; the same seed gives the same result. Default 42.
    #[serde(default)]
    seed: Option<u64>,
    /// Bot policy. Defaults to the model's first.
    #[serde(default)]
    policy: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct PatchArgs {
    /// Path of the model file, relative to the served folder.
    model: String,
    /// New values for tunable numbers. All are applied, or none.
    changes: Vec<Change>,
    #[serde(flatten)]
    settings: SettingsArgs,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct InspectArgs {
    /// Path of the model file, relative to the served folder.
    model: String,
    /// Run ID, for example one from `highest_runs` in a report.
    run: u64,
    /// Seed of the report that the run ID came from. Default 42.
    #[serde(default)]
    seed: Option<u64>,
    /// Policy of the report that the run ID came from.
    #[serde(default)]
    policy: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct ApplyArgs {
    /// Path of the model file, relative to the served folder.
    model: String,
    /// `model_hash` from the test_patch result. Guards against overwriting newer edits.
    model_hash: String,
    /// New values for tunable numbers. All are applied, or none.
    changes: Vec<Change>,
}

/// Result of checking a model file.
#[derive(Debug, Serialize, JsonSchema)]
struct Validation {
    /// Whether the model can be simulated.
    valid: bool,
    /// Hash of a valid model.
    #[serde(skip_serializing_if = "Option::is_none")]
    model_hash: Option<String>,
    /// Every problem found.
    issues: Vec<Issue>,
}

/// Result of writing a patch.
#[derive(Debug, Serialize, JsonSchema)]
struct Receipt {
    /// Hash of the model after the patch.
    model_hash: String,
    /// The changes that were written.
    changes: Vec<Applied>,
    /// Name of the backup of the old version, next to the model.
    backup: String,
}

type Answer<T> = Result<Json<T>, String>;

impl SettingsArgs {
    fn resolve(self) -> Settings {
        let default = Settings::default();
        Settings {
            runs: self.runs.map_or(default.runs, |runs| runs as usize),
            seed: self.seed.unwrap_or(default.seed),
            policy: self.policy,
        }
    }
}

impl Server {
    fn new(folder: Folder, allow_write: bool) -> Self {
        let mut tools = Self::read_tools();
        if allow_write {
            tools += Self::write_tools();
        }
        Self {
            folder: Arc::new(folder),
            tools,
        }
    }

    /// Runs blocking work away from the thread that serves messages.
    async fn work<T: Send + 'static>(
        &self,
        task: impl FnOnce(&Folder) -> Result<T> + Send + 'static,
    ) -> Answer<T> {
        let folder = Arc::clone(&self.folder);
        match tokio::task::spawn_blocking(move || task(&folder)).await {
            Ok(Ok(value)) => Ok(Json(value)),
            Ok(Err(error)) => Err(format!("{error:#}")),
            Err(_) => Err("internal error; please report it".into()),
        }
    }
}

#[tool_router(router = read_tools)]
impl Server {
    #[tool(
        description = "Explains the model file format, with examples. Read it before writing or restructuring a model.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn model_format(&self) -> String {
        FORMAT_GUIDE.into()
    }

    #[tool(
        description = "Checks a model file and lists every problem with its location.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn validate_model(&self, Parameters(args): Parameters<ModelArgs>) -> Answer<Validation> {
        self.work(move |folder| {
            Ok(match Model::from_json(&folder.read(&args.model)?) {
                Ok(model) => Validation {
                    valid: true,
                    model_hash: Some(model.hash().into()),
                    issues: Vec::new(),
                },
                Err(error) => Validation {
                    valid: false,
                    model_hash: None,
                    issues: error.issues,
                },
            })
        })
        .await
    }

    #[tool(
        description = "Lists a model's targets, policies, outcomes, metrics, and the numbers a patch may change with their bounds.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn describe_model(&self, Parameters(args): Parameters<ModelArgs>) -> Answer<Description> {
        self.work(move |folder| {
            let model = Model::from_json(&folder.read(&args.model)?)?;
            Ok(Description::new(&model))
        })
        .await
    }

    #[tool(
        description = "Simulates a model many times and checks its targets. Returns shares and percentiles with 95% confidence intervals.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn run_sim(&self, Parameters(args): Parameters<RunArgs>) -> Answer<Report> {
        self.work(move |folder| {
            let model = Model::from_json(&folder.read(&args.model)?)?;
            let batch = simulate(&model, &args.settings.resolve(), &LIMITS)?;
            Ok(Report::new(&model, &batch))
        })
        .await
    }

    #[tool(
        description = "Tries changes in memory and compares before and after on the same seeds. The file is not changed.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn test_patch(&self, Parameters(args): Parameters<PatchArgs>) -> Answer<Comparison> {
        self.work(move |folder| {
            let patched = patch(&folder.read(&args.model)?, &args.changes)?;
            Ok(Comparison::new(
                &patched,
                &args.settings.resolve(),
                &LIMITS,
            )?)
        })
        .await
    }

    #[tool(
        description = "Replays one run in detail: item choices, table changes and values over time.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn inspect_run(&self, Parameters(args): Parameters<InspectArgs>) -> Answer<Trace> {
        self.work(move |folder| {
            let model = Model::from_json(&folder.read(&args.model)?)?;
            let seed = args.seed.unwrap_or(Settings::default().seed);
            Ok(inspect(&model, seed, args.run, args.policy.as_deref())?)
        })
        .await
    }
}

#[tool_router(router = write_tools)]
impl Server {
    #[tool(
        description = "Writes changes to the model file after backing it up. Test them with test_patch first and pass its model_hash.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn apply_patch(&self, Parameters(args): Parameters<ApplyArgs>) -> Answer<Receipt> {
        self.work(move |folder| {
            let written = folder.write(&args.model, &args.model_hash, &args.changes)?;
            Ok(Receipt {
                model_hash: written.patched.after.hash().into(),
                changes: written.patched.changes,
                backup: written.backup,
            })
        })
        .await
    }
}

#[tool_handler(router = self.tools)]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(INSTRUCTIONS)
    }
}
