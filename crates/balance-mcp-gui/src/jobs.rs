//! Simulations on a background thread, so that the window never freezes.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use anyhow::Result;
use balance_mcp_core::{
    ItemImpacts, Limits, Model, PolicyTable, Report, Sensitivity, Settings, Suggestions, Trace,
    compare_policies, inspect, item_impact, sensitivity, suggest_patch,
};

/// Work on a model, given as JSON text.
#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    /// Simulate, and also the unchanged model if it is given.
    Simulate {
        baseline: Option<String>,
    },
    Items {
        measure: Option<String>,
    },
    Policies,
    Sensitivity {
        target: Option<String>,
    },
    Suggest,
    Inspect {
        run: u64,
    },
}

/// A report with the metric values behind it.
#[derive(Debug)]
pub struct Measured {
    pub report: Report,
    /// One list per metric, a value per run.
    pub values: Vec<Vec<f64>>,
}

#[derive(Debug)]
pub enum Outcome {
    Simulated {
        now: Box<Measured>,
        baseline: Option<Box<Measured>>,
    },
    Items(ItemImpacts),
    Policies(PolicyTable),
    Sensitivity(Sensitivity),
    Suggest(Box<Suggestions>),
    Inspect(Box<Trace>),
}

#[derive(Debug)]
pub struct Done {
    pub outcome: Result<Outcome, String>,
    /// Number of the request, as returned by [`Jobs::start`].
    pub ticket: u64,
    pub took: Duration,
}

#[derive(Debug)]
pub struct Jobs {
    sender: Sender<Done>,
    receiver: Receiver<Done>,
    last: u64,
}

impl Jobs {
    pub fn new() -> Self {
        let (sender, receiver) = channel();
        Self {
            sender,
            receiver,
            last: 0,
        }
    }

    /// Starts a task and returns its number. `wake` is called when it is done.
    pub fn start(
        &mut self,
        task: Task,
        text: String,
        settings: Settings,
        wake: impl FnOnce() + Send + 'static,
    ) -> u64 {
        self.last += 1;
        let ticket = self.last;
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            let started = Instant::now();
            let outcome = work(&task, &text, &settings).map_err(|e| format!("{e:#}"));
            let took = started.elapsed();
            // The window may have been closed meanwhile.
            let _ = sender.send(Done {
                outcome,
                ticket,
                took,
            });
            wake();
        });
        ticket
    }

    pub fn finished(&self) -> impl Iterator<Item = Done> {
        self.receiver.try_iter()
    }
}

fn work(task: &Task, text: &str, settings: &Settings) -> Result<Outcome> {
    let limits = Limits {
        max_time: Duration::from_secs(120),
        ..Limits::default()
    };
    let model = Model::from_json(text)?;
    Ok(match task {
        Task::Simulate { baseline } => {
            let baseline = match baseline {
                Some(text) => Some(measure(&Model::from_json(text)?, settings, &limits)?),
                None => None,
            };
            let now = measure(&model, settings, &limits)?;
            Outcome::Simulated { now, baseline }
        }
        Task::Items { measure } => {
            Outcome::Items(item_impact(&model, measure.as_deref(), settings, &limits)?)
        }
        Task::Policies => Outcome::Policies(compare_policies(
            &model,
            settings.runs,
            settings.seed,
            &limits,
        )?),
        Task::Sensitivity { target } => {
            let target = target.as_deref();
            Outcome::Sensitivity(sensitivity(text, target, &[], settings, &limits)?)
        }
        Task::Suggest => {
            Outcome::Suggest(Box::new(suggest_patch(text, &[], 2, settings, &limits)?))
        }
        Task::Inspect { run } => {
            let policy = settings.policy.as_deref();
            Outcome::Inspect(Box::new(inspect(&model, settings.seed, *run, policy)?))
        }
    })
}

fn measure(model: &Model, settings: &Settings, limits: &Limits) -> Result<Box<Measured>> {
    let (report, batch) = Report::run_with_batch(model, settings, limits)?;
    let count = report.metrics.len();
    let values = (0..count).map(|i| batch.metric(i).collect()).collect();
    Ok(Box::new(Measured { report, values }))
}
