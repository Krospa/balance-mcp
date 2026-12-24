use schemars::JsonSchema;
use serde::Deserialize;

/// A design goal: a measured quantity that should stay within a range.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// Unique name.
    pub id: String,
    /// What is measured.
    pub measure: Measure,
    /// Lowest acceptable value, if any.
    pub low: Option<f64>,
    /// Highest acceptable value, if any.
    pub high: Option<f64>,
}

/// What a target measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    /// Share of runs that end with this outcome (index into the model's outcomes).
    OutcomeShare(usize),
    /// A statistic of a metric (index into the model's metrics).
    Metric(usize, Quantity),
    /// Effect of each item on the mean of a metric (index into the model's
    /// metrics). Every item must be within the range.
    ItemImpact(usize),
}

/// A statistic over all runs. Percentiles are in the range 1 to 99.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantity {
    /// Arithmetic mean.
    Mean,
    /// A percentile, such as `p50`.
    Percentile(u8),
    /// One percentile divided by another, such as `p99/p50`.
    Ratio(u8, u8),
}

impl Quantity {
    /// Parses `mean`, `p50` or `p99/p50`.
    pub fn parse(text: &str) -> Option<Self> {
        fn percentile(text: &str) -> Option<u8> {
            let n: u8 = text.trim().strip_prefix('p')?.parse().ok()?;
            (1..=99).contains(&n).then_some(n)
        }
        match text.split_once('/') {
            Some((a, b)) => Some(Self::Ratio(percentile(a)?, percentile(b)?)),
            None if text == "mean" => Some(Self::Mean),
            None => percentile(text).map(Self::Percentile),
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct TargetFile {
    pub id: String,
    /// Measure the share of runs with this outcome.
    pub outcome: Option<String>,
    /// Measure this metric; needs `stat`.
    pub metric: Option<String>,
    /// Measure how much each item changes the mean of this metric. Every item
    /// must be within the range.
    pub item_impact: Option<String>,
    /// `mean`, a percentile such as `p50`, or a ratio such as `p99/p50`.
    pub stat: Option<String>,
    /// Lowest and highest acceptable value; `null` for no limit.
    pub range: [Option<f64>; 2],
}
