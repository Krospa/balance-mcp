//! Core of balance-mcp: model files, the simulation engine and statistics.
//!
//! This crate does no file, terminal or network I/O.
//!
//! ```
//! use balance_mcp_core::{Limits, Model, Report, Settings, simulate};
//!
//! let model = Model::from_json(r#"{
//!     "schema_version": 1,
//!     "clock": { "step": 1, "max_steps": 100, "timeout_outcome": "no_drop" },
//!     "rules": [{ "id": "pull", "chance": 0.05, "do": [{ "op": "end", "outcome": "drop" }] }],
//!     "metrics": { "pulls": { "agg": "last", "expr": "t" } }
//! }"#)?;
//! let batch = simulate(&model, &Settings::default(), &Limits::default())?;
//! let report = Report::new(&model, &batch);
//! assert!((report.metrics["pulls"].mean - 20.0).abs() < 1.5);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub mod analysis;
pub mod engine;
mod expr;
pub mod model;
mod patch;
mod report;

pub use analysis::Verdict;
pub use engine::{Batch, Event, Limits, Samples, Settings, SimError, Trace, inspect, simulate};
pub use expr::MathFault;
pub use model::{Issue, Model, ModelError, Tunable};
pub use patch::{Applied, Change, PatchError, Patched, Rejection, patch};
pub use report::{
    Comparison, Description, Difference, MetricReport, Report, Share, TargetChange, TargetReport,
    TargetSummary, TargetValue,
};
