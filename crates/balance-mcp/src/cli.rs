//! Arguments and commands.

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use balance_mcp_core::{
    Comparison, Limits, Model, Report, Settings, Verdict, compare_policies, file_schema,
    item_impact, sensitivity, suggest_patch,
};
use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::Serialize;

use crate::{server, show};

/// Exit code when every target passes, or there are none.
const PASS: u8 = 0;
/// Exit code when at least one target fails.
const FAIL: u8 = 1;
/// Exit code for bad arguments, files or models. `clap` uses the same one.
pub const INVALID_INPUT: u8 = 2;
/// Exit code when no target fails but some need more runs.
const INCONCLUSIVE: u8 = 3;

/// Monte Carlo simulator for game balance.
#[derive(Debug, Parser)]
#[command(version, about)]
pub struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Create a model file from a template.
    Init {
        /// File to create.
        #[arg(default_value = "model.json")]
        path: PathBuf,
        /// Template to start from.
        #[arg(long, value_enum, default_value_t = Template::Survivor)]
        template: Template,
    },
    /// Check a model file and list every problem.
    Validate {
        /// Path to the model file.
        model: PathBuf,
    },
    /// Simulate a model and check its targets.
    ///
    /// Exit code: 0 targets met, 1 a target failed, 2 invalid input, 3 inconclusive.
    Run(RunArgs),
    /// Compare two versions of a model on the same seeds.
    ///
    /// The exit code follows the new version, as for `run`.
    Diff {
        /// Path to the old version.
        old: PathBuf,
        /// Path to the new version.
        new: PathBuf,
        #[command(flatten)]
        options: Options,
    },
    /// Play a model with every bot policy or player profile.
    Policies(RunArgs),
    /// Measure what each item is worth.
    Items {
        #[command(flatten)]
        run: RunArgs,
        /// Outcome or metric to measure the impact on.
        #[arg(long)]
        measure: Option<String>,
    },
    /// Rank the tunable numbers by their effect on a target.
    Sensitivity {
        #[command(flatten)]
        run: RunArgs,
        /// Target to study; the first that is not met by default.
        #[arg(long)]
        target: Option<String>,
        /// Look only at this path and everything below it. Can be repeated.
        #[arg(long, value_name = "PATH")]
        only: Vec<String>,
    },
    /// Search for the smallest changes that meet every target.
    Suggest {
        #[command(flatten)]
        run: RunArgs,
        /// Change only this path and everything below it. Can be repeated.
        #[arg(long, value_name = "PATH")]
        only: Vec<String>,
        /// Most numbers to change at once.
        #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(1..=3))]
        max_changes: u8,
    },
    /// Serve AI agents over MCP on standard input and output.
    Serve {
        /// Folder that agents may read models from.
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Also let agents write patches to model files in that folder.
        // The Claude extension passes its switch as `=true` or `=false`.
        #[arg(long, num_args = 0..=1, require_equals = true, default_value_t = false,
              default_missing_value = "true", action = clap::ArgAction::Set)]
        allow_write: bool,
    },
    /// Print the JSON Schema of model files.
    Schema,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Template {
    Survivor,
    Gacha,
    Duel,
    Idle,
    Roguelite,
}

impl Template {
    fn text(self) -> &'static str {
        match self {
            Template::Survivor => include_str!("../../../models/survivor.json"),
            Template::Gacha => include_str!("../../../models/gacha.json"),
            Template::Duel => include_str!("../../../models/duel.json"),
            Template::Idle => include_str!("../../../models/idle.json"),
            Template::Roguelite => include_str!("../../../models/roguelite.json"),
        }
    }
}

#[derive(Debug, Args)]
struct RunArgs {
    /// Path to the model file.
    model: PathBuf,
    #[command(flatten)]
    options: Options,
}

#[derive(Debug, Args)]
struct Options {
    /// Number of simulated runs.
    #[arg(long, default_value_t = 5_000)]
    runs: usize,
    /// Seed; the same seed always gives the same report.
    #[arg(long, default_value_t = 42)]
    seed: u64,
    /// Bot policy; the model's first one by default.
    #[arg(long)]
    policy: Option<String>,
    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
    /// Give up after this many seconds.
    #[arg(long, default_value_t = 60, value_name = "SECONDS")]
    time_limit: u64,
}

impl Options {
    fn settings(&self) -> Settings {
        Settings {
            runs: self.runs,
            seed: self.seed,
            policy: self.policy.clone(),
        }
    }

    fn limits(&self) -> Limits {
        Limits {
            max_time: Duration::from_secs(self.time_limit),
            ..Limits::default()
        }
    }

    /// Computes and prints a result. The time taken goes to standard error, so
    /// that the same model and seed always print the same result.
    fn show<T: Serialize>(
        &self,
        compute: impl FnOnce(&Settings, &Limits) -> Result<T>,
        text: impl FnOnce(&T) -> String,
    ) -> Result<T> {
        let started = Instant::now();
        let value = compute(&self.settings(), &self.limits())?;
        let elapsed = started.elapsed();
        if self.json {
            print(&(serde_json::to_string(&value)? + "\n"))?;
        } else {
            print(&text(&value))?;
        }
        eprintln!("Done in {:.2} s", elapsed.as_secs_f64());
        Ok(value)
    }
}

/// Runs the chosen command and returns the exit code.
pub fn execute(cli: &Cli) -> Result<u8> {
    match &cli.command {
        Command::Init { path, template } => init(path, *template)?,
        Command::Validate { model } => print(&show::model(&load(model)?))?,
        Command::Run(RunArgs { model, options }) => {
            let model = load(model)?;
            let report = options.show(
                |settings, limits| Ok(Report::run(&model, settings, limits)?),
                |report| show::report(report, model.time_unit()),
            )?;
            return Ok(exit_code(report.verdict));
        }
        Command::Diff { old, new, options } => {
            let (old, new) = (load(old)?, load(new)?);
            let result = options.show(
                |settings, limits| Ok(Comparison::of_models(&old, &new, settings, limits)?),
                show::comparison,
            )?;
            return Ok(exit_code(result.verdict_after));
        }
        Command::Policies(RunArgs { model, options }) => {
            if options.policy.is_some() {
                bail!("--policy has no effect here; every policy is played");
            }
            let model = load(model)?;
            options.show(
                |s, limits| Ok(compare_policies(&model, s.runs, s.seed, limits)?),
                show::policies,
            )?;
        }
        Command::Items { run, measure } => {
            let model = load(&run.model)?;
            let measure = measure.as_deref();
            run.options.show(
                |settings, limits| Ok(item_impact(&model, measure, settings, limits)?),
                show::items,
            )?;
        }
        Command::Sensitivity { run, target, only } => {
            let text = load_text(&run.model)?;
            let target = target.as_deref();
            run.options.show(
                |settings, limits| Ok(sensitivity(&text, target, only, settings, limits)?),
                show::sensitivity,
            )?;
        }
        Command::Suggest {
            run,
            only,
            max_changes,
        } => {
            let text = load_text(&run.model)?;
            let changes = usize::from(*max_changes);
            run.options.show(
                |settings, limits| Ok(suggest_patch(&text, only, changes, settings, limits)?),
                show::suggestions,
            )?;
        }
        Command::Serve { root, allow_write } => server::serve(root, *allow_write)?,
        Command::Schema => print(&(serde_json::to_string_pretty(&file_schema())? + "\n"))?,
    }
    Ok(PASS)
}

fn exit_code(verdict: Option<Verdict>) -> u8 {
    match verdict {
        None | Some(Verdict::Pass) => PASS,
        Some(Verdict::Fail) => FAIL,
        Some(Verdict::Inconclusive) => INCONCLUSIVE,
    }
}

fn init(path: &Path, template: Template) -> Result<()> {
    let file = std::fs::File::create_new(path);
    let mut file = file.map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => {
            anyhow::anyhow!("{} already exists; choose another name", path.display())
        }
        _ => anyhow::Error::new(error).context(format!("cannot create {}", path.display())),
    })?;
    file.write_all(template.text().as_bytes())?;
    print(&format!(
        "Created {0}. Try: balance-mcp run {0}\n",
        path.display()
    ))
}

fn load_text(path: &Path) -> Result<String> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    match Model::from_json(&text) {
        Ok(_) => Ok(text),
        Err(error) => bail!("{}", show::issues(path, &error)),
    }
}

fn load(path: &Path) -> Result<Model> {
    Ok(Model::from_json(&load_text(path)?)?)
}

/// Like `print!`, but a closed pipe is an error instead of a panic.
fn print(text: &str) -> Result<()> {
    std::io::stdout()
        .write_all(text.as_bytes())
        .context("cannot write output")
}
