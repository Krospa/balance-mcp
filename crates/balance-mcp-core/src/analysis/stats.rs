use crate::engine::Batch;

/// Normal quantile for a two-sided 95% interval.
const Z: f64 = 1.959_963_984_540_054;

/// An estimate and its 95% confidence interval.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval {
    /// Best estimate.
    pub estimate: f64,
    /// Lower end.
    pub low: f64,
    /// Upper end.
    pub high: f64,
}

/// Share of successes with its Wilson score interval.
pub fn wilson(successes: usize, runs: usize) -> Interval {
    let n = runs as f64;
    let p = successes as f64 / n;
    let scale = 1.0 + Z * Z / n;
    let center = (p + Z * Z / (2.0 * n)) / scale;
    let half = Z / scale * (p * (1.0 - p) / n + Z * Z / (4.0 * n * n)).sqrt();
    Interval {
        estimate: p,
        // At the extremes the formula gives 0 and 1 only up to rounding.
        low: if successes == 0 { 0.0 } else { center - half },
        high: if successes == runs {
            1.0
        } else {
            center + half
        },
    }
}

/// Mean of `after - before` over paired runs.
pub fn paired_difference(
    before: impl IntoIterator<Item = f64>,
    after: impl IntoIterator<Item = f64>,
) -> Interval {
    let pairs = before.into_iter().zip(after);
    let differences: Vec<f64> = pairs.map(|(before, after)| after - before).collect();
    let (mean, half) = mean_and_half_width(&differences);
    Interval {
        estimate: mean,
        low: mean - half,
        high: mean + half,
    }
}

/// Mean and half the width of its 95% interval, by normal approximation.
fn mean_and_half_width(values: &[f64]) -> (f64, f64) {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let squares: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
    let deviation = (squares / (n - 1.0).max(1.0)).sqrt();
    (mean, Z * deviation / n.sqrt())
}

/// Values of one metric in ascending order, with their run IDs.
#[derive(Debug, Clone, PartialEq)]
pub struct Sorted {
    values: Vec<(f64, u64)>,
    mean: f64,
    mean_half_width: f64,
}

impl Sorted {
    /// Collects a metric from a batch. Ties are ordered by run ID.
    pub fn new(batch: &Batch, metric: usize) -> Self {
        // Summed in run order, before sorting, so that rounding is reproducible.
        let unsorted: Vec<f64> = batch.metric(metric).collect();
        let (mean, mean_half_width) = mean_and_half_width(&unsorted);
        let mut values: Vec<(f64, u64)> = unsorted.into_iter().zip(0..).collect();
        values.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        Self {
            values,
            mean,
            mean_half_width,
        }
    }

    /// The mean, with a normal-approximation interval.
    pub fn mean(&self) -> Interval {
        Interval {
            estimate: self.mean,
            low: self.mean - self.mean_half_width,
            high: self.mean + self.mean_half_width,
        }
    }

    /// Nearest-rank percentile, with an interval from order statistics that
    /// makes no assumption about the distribution.
    pub fn percentile(&self, percent: u8) -> Interval {
        let n = self.values.len() as f64;
        let q = f64::from(percent) / 100.0;
        let spread = Z * (n * q * (1.0 - q)).sqrt();
        let at = |rank: f64| self.values[(rank.max(1.0) as usize).min(self.values.len()) - 1].0;
        Interval {
            estimate: at((n * q).ceil()),
            low: at((n * q - spread).floor()),
            high: at((n * q + spread).ceil() + 1.0),
        }
    }

    /// One percentile divided by another. The interval combines the extremes of
    /// both, so it is wider than 95% strictly needs. `None` unless both
    /// percentiles are clearly positive.
    pub fn ratio(&self, top: u8, bottom: u8) -> Option<Interval> {
        let (a, b) = (self.percentile(top), self.percentile(bottom));
        (a.low > 0.0 && b.low > 0.0).then_some(Interval {
            estimate: a.estimate / b.estimate,
            low: a.low / b.high,
            high: a.high / b.low,
        })
    }

    /// Run IDs with the lowest and the highest values.
    pub fn extremes(&self, count: usize) -> (Vec<u64>, Vec<u64>) {
        let ids = |v: &(f64, u64)| v.1;
        let lowest = self.values.iter().take(count).map(ids).collect();
        // Take everything tied with the last place, so that ties go to low IDs.
        let last = self.values[self.values.len().saturating_sub(count.max(1))].0;
        let first = self.values.partition_point(|v| v.0 < last);
        let mut highest = self.values[first..].to_vec();
        highest.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        (lowest, highest.iter().take(count).map(ids).collect())
    }
}

/// Share of runs that no `end` rule has stopped yet, at up to `points` evenly
/// spaced steps. Stops at the step where the last run ended, if all did.
pub fn still_running(batch: &Batch, max_steps: u32, points: u32) -> Vec<(u32, f64)> {
    let mut ends: Vec<u32> = batch.ended_at.iter().flatten().copied().collect();
    ends.sort_unstable();
    let last = match ends.last() {
        Some(last) if ends.len() == batch.runs() => *last,
        _ => max_steps,
    };
    let points = points.min(last);
    (1..=points)
        .map(|i| {
            let step = (u64::from(last) * u64::from(i) / u64::from(points)) as u32;
            let ended = ends.partition_point(|end| *end <= step);
            (step, 1.0 - ended as f64 / batch.runs() as f64)
        })
        .collect()
}
