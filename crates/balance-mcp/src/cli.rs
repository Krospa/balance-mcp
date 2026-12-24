//! Arguments and commands.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use balance_mcp_core::{Limits, Model, Report, Settings, Verdict, simulate};
use clap::{Args, Parser, Subcommand};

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
    /// Check a model file and list every problem.
    Validate {
        /// Path to the model file.
        model: PathBuf,
    },
    /// Simulate a model and check its targets.
    ///
    /// Exit code: 0 targets met, 1 a target failed, 2 invalid input, 3 inconclusive.
    Run(RunArgs),
    /// Serve AI agents over MCP on standard input and output.
    Serve {
        /// Folder that agents may read models from.
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Also let agents write patches to model files in that folder.
        #[arg(long)]
        allow_write: bool,
    },
}

#[derive(Debug, Args)]
struct RunArgs {
    /// Path to the model file.
    model: PathBuf,
    /// Number of simulated runs.
    #[arg(long, default_value_t = 5_000)]
    runs: usize,
    /// Seed; the same seed always gives the same report.
    #[arg(long, default_value_t = 42)]
    seed: u64,
    /// Bot policy; the model's first one by default.
    #[arg(long)]
    policy: Option<String>,
    /// Print the report as JSON.
    #[arg(long)]
    json: bool,
    /// Give up after this many seconds.
    #[arg(long, default_value_t = 60, value_name = "SECONDS")]
    time_limit: u64,
}

/// Runs the chosen command and returns the exit code.
pub fn execute(cli: &Cli) -> Result<u8> {
    match &cli.command {
        Command::Validate { model } => {
            let model = load(model)?;
            print(&show::model(&model))?;
            Ok(PASS)
        }
        Command::Run(args) => run(args),
        Command::Serve { root, allow_write } => {
            server::serve(root, *allow_write)?;
            Ok(PASS)
        }
    }
}

fn run(args: &RunArgs) -> Result<u8> {
    let model = load(&args.model)?;
    let settings = Settings {
        runs: args.runs,
        seed: args.seed,
        policy: args.policy.clone(),
    };
    let limits = Limits {
        max_time: Duration::from_secs(args.time_limit),
        ..Limits::default()
    };
    let started = Instant::now();
    let batch = simulate(&model, &settings, &limits)?;
    let elapsed = started.elapsed();
    let report = Report::new(&model, &batch);
    if args.json {
        print(&(serde_json::to_string(&report)? + "\n"))?;
    } else {
        print(&show::report(&report, &model))?;
    }
    eprintln!("{} runs in {:.2} s", report.runs, elapsed.as_secs_f64());
    Ok(match report.verdict {
        None | Some(Verdict::Pass) => PASS,
        Some(Verdict::Fail) => FAIL,
        Some(Verdict::Inconclusive) => INCONCLUSIVE,
    })
}

fn load(path: &Path) -> Result<Model> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    match Model::from_json(&text) {
        Ok(model) => Ok(model),
        Err(error) => bail!("{}", show::issues(path, &error)),
    }
}

/// Like `print!`, but a closed pipe is an error instead of a panic.
fn print(text: &str) -> Result<()> {
    std::io::stdout()
        .write_all(text.as_bytes())
        .context("cannot write output")
}
