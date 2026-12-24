use schemars::JsonSchema;
use serde::Serialize;

use super::stats::{Interval, Sorted, wilson};
use crate::engine::Batch;
use crate::model::{Measure, Quantity, Target};

/// Largest run count worth suggesting.
const MAX_SUGGESTION: f64 = 1_000_000.0;

/// Whether a target is met.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum Verdict {
    /// The whole confidence interval is within the range.
    Pass,
    /// The whole confidence interval is outside the range.
    Fail,
    /// The interval crosses a limit, or the quantity cannot be computed.
    Inconclusive,
}

/// The result of checking one target.
#[derive(Debug, Clone, PartialEq)]
pub struct TargetResult {
    /// Whether the target is met.
    pub verdict: Verdict,
    /// The measured value, or `None` if it cannot be computed.
    pub interval: Option<Interval>,
    /// Runs that would probably settle an inconclusive result.
    pub suggested_runs: Option<usize>,
}

/// Checks a target. `sorted` holds every metric in model order.
pub fn evaluate(target: &Target, batch: &Batch, sorted: &[Sorted]) -> TargetResult {
    let interval = match target.measure {
        Measure::OutcomeShare(outcome) => {
            let hits = batch.outcomes.iter().filter(|o| **o as usize == outcome);
            Some(wilson(hits.count(), batch.runs()))
        }
        Measure::Metric(metric, Quantity::Mean) => Some(sorted[metric].mean()),
        Measure::Metric(metric, Quantity::Percentile(p)) => Some(sorted[metric].percentile(p)),
        Measure::Metric(metric, Quantity::Ratio(a, b)) => sorted[metric].ratio(a, b),
    };
    let low = target.low.unwrap_or(f64::NEG_INFINITY);
    let high = target.high.unwrap_or(f64::INFINITY);
    let verdict = match interval {
        Some(i) if i.low >= low && i.high <= high => Verdict::Pass,
        Some(i) if i.high < low || i.low > high => Verdict::Fail,
        _ => Verdict::Inconclusive,
    };
    let suggested_runs = interval
        .filter(|_| verdict == Verdict::Inconclusive)
        .and_then(|i| suggest(i, low, high, batch.runs()));
    TargetResult {
        verdict,
        interval,
        suggested_runs,
    }
}

/// Interval width shrinks with the square root of the run count, so this solves
/// for the count at which it no longer reaches the nearest limit.
fn suggest(interval: Interval, low: f64, high: f64, runs: usize) -> Option<usize> {
    let e = interval.estimate;
    let (distance, half) = if (e - low).abs() < (high - e).abs() {
        let toward = if e >= low {
            e - interval.low
        } else {
            interval.high - e
        };
        ((e - low).abs(), toward)
    } else {
        let toward = if e <= high {
            interval.high - e
        } else {
            e - interval.low
        };
        ((high - e).abs(), toward)
    };
    let needed = runs as f64 * (half / distance).powi(2) * 1.2;
    // Two significant digits; more would suggest precision that is not there.
    let unit = 10_f64.powf(needed.log10().floor() - 1.0);
    let rounded = (needed / unit).ceil() * unit;
    (rounded.is_finite() && rounded <= MAX_SUGGESTION).then(|| (rounded as usize).max(runs + 1))
}
