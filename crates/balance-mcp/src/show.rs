//! Plain-text output for people.

use std::fmt::Write;
use std::path::Path;

use balance_mcp_core::{Model, ModelError, Report, TargetReport, Verdict};

// Writing to a `String` cannot fail, so the results of `writeln!` are dropped.

/// Lists the problems in a model file.
pub fn issues(path: &Path, error: &ModelError) -> String {
    let count = error.issues.len();
    let plural = if count == 1 { "" } else { "s" };
    let mut out = format!("{} has {count} problem{plural}:", path.display());
    for issue in &error.issues {
        let pointer = if issue.pointer.is_empty() {
            "(file)"
        } else {
            &issue.pointer
        };
        let _ = write!(out, "\n  {pointer}: {}", issue.message);
    }
    out
}

/// Describes a valid model.
pub fn model(model: &Model) -> String {
    let list = |names: Vec<&str>| {
        if names.is_empty() {
            "none".into()
        } else {
            names.join(", ")
        }
    };
    let targets = model.targets().iter().map(|t| t.id.as_str());
    format!(
        "Model is valid (hash {}).\n  policies: {}\n  outcomes: {}\n  metrics:  {}\n  targets:  {}\n",
        model.hash(),
        list(model.policies().collect()),
        list(model.outcomes().collect()),
        list(model.metrics().collect()),
        list(targets.collect()),
    )
}

/// Formats a report.
pub fn report(report: &Report, model: &Model) -> String {
    let mut out = format!(
        "{} runs, seed {}, policy {}, model {}\n",
        report.runs, report.seed, report.policy, report.model_hash
    );
    if !report.targets.is_empty() {
        out.push_str("\nTargets\n");
        for t in &report.targets {
            let _ = writeln!(out, "  {}", target(t));
        }
    }
    out.push_str("\nOutcomes\n");
    for (name, share) in &report.outcomes {
        let [low, high] = share.ci95.map(|v| v * 100.0);
        let percent = share.share * 100.0;
        let _ = writeln!(out, "  {name:<16} {percent:>6.2}%  [{low:.2}, {high:.2}]");
    }
    if !report.metrics.is_empty() {
        let _ = writeln!(
            out,
            "\n{:<18} {:>10} {:>10} {:>10} {:>10} {:>10}",
            "Metrics", "mean", "p10", "p50", "p90", "p99"
        );
        for (name, m) in &report.metrics {
            let _ = writeln!(
                out,
                "  {name:<16} {:>10} {:>10} {:>10} {:>10} {:>10}",
                m.mean, m.p10, m.p50, m.p90, m.p99
            );
        }
    }
    let unit = model.time_unit();
    out.push_str("\nStill running\n");
    for (time, share) in report.still_running.iter().skip(1).step_by(2) {
        let bar = "#".repeat((share * 40.0).round() as usize);
        let percent = share * 100.0;
        let time = format!("{time} {unit}");
        let _ = writeln!(out, "  {:<12} {percent:>6.1}%  {bar}", time.trim_end());
    }
    out
}

fn target(t: &TargetReport) -> String {
    let verdict = match t.verdict {
        Verdict::Pass => "PASS",
        Verdict::Fail => "FAIL",
        Verdict::Inconclusive => "INCONCLUSIVE",
    };
    let limit = |v: Option<f64>| v.map_or("any".into(), |v| v.to_string());
    let [low, high] = t.range.map(limit);
    let mut line = format!("{verdict:<12} {:<16} ", t.id);
    match (t.value, t.ci95) {
        (Some(value), Some([a, b])) => {
            let _ = write!(line, "{value} [{a}, {b}], wanted {low} to {high}");
        }
        _ => line.push_str("cannot be computed from these values"),
    }
    if let Some(runs) = t.suggested_runs {
        let _ = write!(line, "; try --runs {runs}");
    }
    line
}
