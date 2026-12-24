//! Plain-text output for people.

use std::fmt::Write;
use std::path::Path;

use balance_mcp_core::{
    Comparison, ItemImpacts, Model, ModelError, PolicyTable, Report, Sensitivity, Suggestions,
    TargetReport, TargetValue, Verdict,
};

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
pub fn report(report: &Report, unit: &str) -> String {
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
    let verdict = verdict(Some(t.verdict));
    let mut line = format!("{verdict:<12} {:<16} ", t.id);
    match (t.value, t.ci95) {
        (Some(value), Some([a, b])) => {
            let wanted = range(t.range);
            let _ = write!(line, "{value} [{a}, {b}], wanted {wanted}");
        }
        _ => line.push_str("cannot be computed from these values"),
    }
    if let Some(item) = &t.item {
        let _ = write!(line, " (decided by {item})");
    }
    if let Some(runs) = t.suggested_runs {
        let _ = write!(line, "; try --runs {runs}");
    }
    line
}

fn verdict(verdict: Option<Verdict>) -> &'static str {
    match verdict {
        None => "NO TARGETS",
        Some(Verdict::Pass) => "PASS",
        Some(Verdict::Fail) => "FAIL",
        Some(Verdict::Inconclusive) => "INCONCLUSIVE",
    }
}

fn range([low, high]: [Option<f64>; 2]) -> String {
    match (low, high) {
        (Some(low), Some(high)) => format!("{low} to {high}"),
        (Some(low), None) => format!("at least {low}"),
        (None, Some(high)) => format!("at most {high}"),
        (None, None) => "anything".into(),
    }
}

fn number(value: Option<f64>) -> String {
    value.map_or("-".into(), |v| v.to_string())
}

/// Formats a before/after comparison.
pub fn comparison(c: &Comparison) -> String {
    let mut out = format!(
        "{} runs each, seed {}, policy {}\n",
        c.runs, c.seed, c.policy
    );
    out.push_str(&effect(c));
    out
}

fn effect(c: &Comparison) -> String {
    let mut out = String::new();
    for change in &c.changes {
        let _ = writeln!(
            out,
            "  {}: {} -> {}",
            change.path, change.before, change.after
        );
    }
    let _ = writeln!(
        out,
        "\n  {:<18} {:>12} {:>12} {:>12}  95% interval",
        "", "before", "after", "change"
    );
    let rows = c.outcomes.iter().chain(&c.metrics);
    for (name, d) in rows {
        let [low, high] = d.ci95;
        let _ = writeln!(
            out,
            "  {name:<18} {:>12} {:>12} {:>12}  [{low}, {high}]",
            d.before, d.after, d.change
        );
    }
    out.push('\n');
    for t in &c.targets {
        let show = |v: &TargetValue| format!("{} ({})", number(v.value), verdict(Some(v.verdict)));
        let _ = writeln!(
            out,
            "  {:<18} {} -> {}, wanted {}",
            t.id,
            show(&t.before),
            show(&t.after),
            range(t.range)
        );
    }
    out
}

/// Formats a comparison of bot policies.
pub fn policies(table: &PolicyTable) -> String {
    let mut out = format!("{} runs each, seed {}\n\n", table.runs, table.seed);
    let mut rows: Vec<(String, Vec<String>)> = Vec::new();
    let mut add = |label: String, cell: String| match rows.iter_mut().find(|r| r.0 == label) {
        Some(row) => row.1.push(cell),
        None => rows.push((label, vec![cell])),
    };
    for result in table.policies.values() {
        add("verdict".into(), verdict(result.verdict).into());
        for (name, share) in &result.outcomes {
            add(format!("{name} (share)"), share.to_string());
        }
        for (name, mean) in &result.metrics {
            add(format!("{name} (mean)"), mean.to_string());
        }
    }
    let _ = write!(out, "{:<22}", "");
    for policy in table.policies.keys() {
        let _ = write!(out, " {policy:>18}");
    }
    for (label, cells) in rows {
        let _ = write!(out, "\n{label:<22}");
        for cell in cells {
            let _ = write!(out, " {cell:>18}");
        }
    }
    out + "\n"
}

/// Formats item impacts.
pub fn items(impacts: &ItemImpacts) -> String {
    let mut out = format!(
        "Impact of each item on {} ({}), {} runs each, policy {}\n\n  {:<20} {:>8} {:>12}  95% interval\n",
        impacts.measure, impacts.value, impacts.runs, impacts.policy, "item", "taken", "impact"
    );
    for i in &impacts.items {
        let taken = format!("{:.1}%", i.taken * 100.0);
        let [low, high] = i.ci95;
        let _ = writeln!(
            out,
            "  {:<20} {taken:>8} {:>12}  [{low}, {high}]",
            i.item, i.impact
        );
    }
    out + "\nBelow 0, taking the item lowers the measure compared with what it displaces.\n"
}

/// Formats a sensitivity analysis.
pub fn sensitivity(s: &Sensitivity) -> String {
    let mut out = format!(
        "Effect on {} ({}, wanted {}), {} runs each, policy {}\n\n  {:<40} {:>18} {:>10}  95% interval\n",
        s.target,
        number(s.value),
        range(s.range),
        s.runs,
        s.policy,
        "number",
        "tried",
        "change"
    );
    for i in &s.influences {
        let tried = format!("{} to {}", i.tried[0], i.tried[1]);
        let interval = i
            .ci95
            .map_or("unknown".into(), |[a, b]| format!("[{a}, {b}]"));
        let _ = writeln!(
            out,
            "  {:<40} {tried:>18} {:>10}  {interval}",
            i.path,
            number(i.change)
        );
    }
    if s.omitted > 0 {
        let _ = writeln!(out, "  ... and {} with less effect", s.omitted);
    }
    out
}

/// Formats suggested patches.
pub fn suggestions(s: &Suggestions) -> String {
    let mut out = String::new();
    if s.verdict == Some(Verdict::Pass) {
        return "Every target is already met.\n".into();
    }
    for (i, suggestion) in s.suggestions.iter().enumerate() {
        let _ = writeln!(out, "Suggestion {}", i + 1);
        out.push_str(&effect(&suggestion.effect));
        out.push('\n');
    }
    if s.suggestions.is_empty() {
        out.push_str("No patch found that meets every target.\n");
        if let Some(closest) = &s.closest {
            out.push_str("The closest:\n");
            out.push_str(&effect(&closest.effect));
        }
    }
    if !s.search_complete {
        out.push_str(
            "Time ran out before everything was tried; raise --time-limit or use --only.\n",
        );
    }
    out
}
