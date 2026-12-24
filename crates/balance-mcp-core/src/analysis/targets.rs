use schemars::JsonSchema;
use serde::Serialize;

use super::stats::Interval;
use crate::model::Target;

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
    /// For a target on all items, the item that decides the result (index into
    /// the model's items).
    pub item: Option<usize>,
    /// Runs that would probably settle an inconclusive result.
    pub suggested_runs: Option<usize>,
}

impl Verdict {
    /// `Fail` if any verdict is, else `Inconclusive` if any is, else `Pass`.
    /// `None` if there are no verdicts.
    pub(crate) fn overall(verdicts: impl IntoIterator<Item = Verdict>) -> Option<Verdict> {
        verdicts.into_iter().max_by_key(|v| v.severity())
    }

    fn severity(self) -> u8 {
        match self {
            Verdict::Pass => 0,
            Verdict::Inconclusive => 1,
            Verdict::Fail => 2,
        }
    }
}

/// Compares a measured value with a target's range.
pub(crate) fn judge(target: &Target, interval: Option<Interval>, runs: usize) -> TargetResult {
    let low = target.low.unwrap_or(f64::NEG_INFINITY);
    let high = target.high.unwrap_or(f64::INFINITY);
    let verdict = match interval {
        Some(i) if i.low >= low && i.high <= high => Verdict::Pass,
        Some(i) if i.high < low || i.low > high => Verdict::Fail,
        _ => Verdict::Inconclusive,
    };
    let suggested_runs = interval
        .filter(|_| verdict == Verdict::Inconclusive)
        .and_then(|i| suggest(i, low, high, runs));
    TargetResult {
        verdict,
        interval,
        item: None,
        suggested_runs,
    }
}

/// Picks the result that decides a target which applies to several items.
pub(crate) fn worst(
    target: &Target,
    results: impl Iterator<Item = TargetResult>,
) -> Option<TargetResult> {
    results.max_by(|a, b| {
        let excess = |r: &TargetResult| r.interval.map_or(0.0, |i| overshoot(target, i.estimate));
        let severity = |r: &TargetResult| r.verdict.severity();
        severity(a)
            .cmp(&severity(b))
            .then(excess(a).total_cmp(&excess(b)))
    })
}

/// How far a value is past the nearest limit. Negative inside the range.
fn overshoot(target: &Target, value: f64) -> f64 {
    let below = target.low.map_or(f64::NEG_INFINITY, |low| low - value);
    let above = target.high.map_or(f64::NEG_INFINITY, |high| value - high);
    below.max(above)
}

/// How badly a target is missed, on a scale that is comparable between targets:
/// 0 within the range, and 1 when off by the width or size of the range.
pub(crate) fn miss(target: &Target, result: &TargetResult) -> f64 {
    let Some(interval) = result.interval else {
        return 1.0;
    };
    let scale = match (target.low, target.high) {
        (Some(low), Some(high)) if high > low => high - low,
        (Some(limit), _) | (_, Some(limit)) if limit != 0.0 => limit.abs(),
        _ => 1.0,
    };
    overshoot(target, interval.estimate).max(0.0) / scale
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
