//! The MCP server.

mod args;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use self::args::{
    ApplyArgs, ImpactArgs, InspectArgs, ModelArgs, PatchArgs, PoliciesArgs, Receipt, RunArgs,
    SensitivityArgs, SuggestArgs, Validation,
};
use anyhow::{Context, Result};
use balance_mcp_core::{
    Comparison, Description, ItemImpacts, Limits, Model, PolicyTable, Report, Sensitivity,
    Settings, Suggestions, Trace, compare_policies, inspect, item_impact, patch, sensitivity,
    suggest_patch,
};
use balance_mcp_files::Folder;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{Json, ServerHandler, ServiceExt, tool, tool_handler, tool_router};

const FORMAT_GUIDE: &str = include_str!("model_format.md");

const INSTRUCTIONS: &str = "\
Simulates game balance models: JSON files that describe a game's rules and numbers. \
Usual loop: describe_model to see targets and tunable numbers, run_sim to see which targets fail, \
inspect_run to understand an odd run, item_impact and sensitivity to find causes, \
test_patch to try changes in memory or suggest_patch to search for the smallest fix, \
then apply_patch once the user agrees (only offered if the server may write). \
Prefer the smallest change that meets the targets, and confirm it with a different seed. \
Use compare_policies to see whether one strategy dominates or a kind of player gets stuck; targets alone do not show it. \
Policies can be player profiles with their own buying strategy and params. A patch to a param that a profile replaces does not affect that profile; results list this in fixed_by_profile. \
To write a new model, read model_format first, then check the file with validate_model. \
Bots are not players: results compare versions of the numbers, not real win rates.";

/// Caps on what one tool call may use.
const LIMITS: Limits = Limits {
    max_runs: 200_000,
    max_time: Duration::from_secs(20),
};

/// Caps for tools that simulate many variants of a model.
const ANALYSIS_LIMITS: Limits = Limits {
    max_runs: 200_000,
    max_time: Duration::from_secs(45),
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

type Answer<T> = Result<Json<T>, String>;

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
        description = "Checks a model file and lists every problem with its location, and warnings about probable mistakes in a valid model.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn validate_model(&self, Parameters(args): Parameters<ModelArgs>) -> Answer<Validation> {
        self.work(move |folder| {
            Ok(match Model::from_json(&folder.read(&args.model)?) {
                Ok(model) => Validation {
                    valid: true,
                    model_hash: Some(model.hash().into()),
                    issues: Vec::new(),
                    warnings: model.warnings(),
                },
                Err(error) => Validation {
                    valid: false,
                    model_hash: None,
                    issues: error.issues,
                    warnings: Vec::new(),
                },
            })
        })
        .await
    }

    #[tool(
        description = "Lists a model's targets, policies, outcomes, metrics, upgrades, and the numbers a patch may change with their bounds. For player profiles it also shows which params they replace.",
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
            Ok(Report::run(&model, &args.settings.resolve(), &LIMITS)?)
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
        description = "Replays one run in detail: item choices, purchases, table changes and values over time.",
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

    #[tool(
        description = "Plays the model with every bot policy or player profile, on the same luck. Shows outcomes, metrics, targets, the params each profile replaces, and when each shop upgrade was maxed. A large gap means that one strategy dominates.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn compare_policies(
        &self,
        Parameters(args): Parameters<PoliciesArgs>,
    ) -> Answer<PolicyTable> {
        self.work(move |folder| {
            let model = Model::from_json(&folder.read(&args.model)?)?;
            let default = Settings::default();
            let runs = args.runs.map_or(default.runs, |runs| runs as usize);
            let seed = args.seed.unwrap_or(default.seed);
            Ok(compare_policies(&model, runs, seed, &ANALYSIS_LIMITS)?)
        })
        .await
    }

    #[tool(
        description = "Measures what each item is worth by replaying the same runs with it banned. Below 0, taking the item lowers the measure compared with what it displaces.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn item_impact(&self, Parameters(args): Parameters<ImpactArgs>) -> Answer<ItemImpacts> {
        self.work(move |folder| {
            let model = Model::from_json(&folder.read(&args.model)?)?;
            let settings = args.settings.resolve();
            let measure = args.measure.as_deref();
            Ok(item_impact(&model, measure, &settings, &ANALYSIS_LIMITS)?)
        })
        .await
    }

    #[tool(
        description = "Nudges every tunable number and ranks them by their effect on one target. Params that the chosen profile replaces are listed in fixed_by_profile instead.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn sensitivity(
        &self,
        Parameters(args): Parameters<SensitivityArgs>,
    ) -> Answer<Sensitivity> {
        self.work(move |folder| {
            let text = folder.read(&args.model)?;
            let settings = args.settings.resolve();
            let target = args.target.as_deref();
            Ok(sensitivity(
                &text,
                target,
                &args.only,
                &settings,
                &ANALYSIS_LIMITS,
            )?)
        })
        .await
    }

    #[tool(
        description = "Searches for the smallest changes that meet every target and confirms them on a new seed. Params that the chosen profile replaces are listed in fixed_by_profile and not tried. Can take up to 45 seconds. The file is not changed.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn suggest_patch(
        &self,
        Parameters(args): Parameters<SuggestArgs>,
    ) -> Answer<Suggestions> {
        self.work(move |folder| {
            let text = folder.read(&args.model)?;
            let settings = args.settings.resolve();
            let max_changes = usize::from(args.max_changes.unwrap_or(2));
            if !(1..=3).contains(&max_changes) {
                anyhow::bail!("max_changes must be from 1 to 3");
            }
            Ok(suggest_patch(
                &text,
                &args.only,
                max_changes,
                &settings,
                &ANALYSIS_LIMITS,
            )?)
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
            let after = &written.patched.after;
            let paths = args.changes.iter().map(|c| c.path.as_str());
            Ok(Receipt {
                fixed_by_profile: after.fixed_by_profile(paths).into_iter().collect(),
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
