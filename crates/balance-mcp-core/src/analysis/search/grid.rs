use crate::model::Tunable;

/// Round values that a tunable number may take, such as steps of 0.01.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Grid {
    pub path: String,
    current: f64,
    width: f64,
    /// Decimal exponent of the step between points.
    exponent: i32,
    first: i64,
    last: i64,
}

impl Grid {
    /// `None` if the tunable has no bounds, or no room between them.
    pub fn new(tunable: &Tunable) -> Option<Self> {
        let [low, high] = tunable.bounds?;
        let width = high - low;
        if width <= 0.0 || !width.is_finite() {
            return None;
        }
        // 50 to 500 points between the bounds.
        let exponent = (width / 50.0).log10().floor() as i32;
        let mut grid = Self {
            path: tunable.path.clone(),
            current: tunable.value,
            width,
            exponent,
            first: 0,
            last: 0,
        };
        let step = grid.value(1);
        (grid.first, grid.last) = ((low / step).floor() as i64, (high / step).ceil() as i64);
        // Settle rounding with the exact comparison that a patch will face.
        while grid.value(grid.first) < low {
            grid.first += 1;
        }
        while grid.value(grid.last) > high {
            grid.last -= 1;
        }
        (grid.first < grid.last).then_some(grid)
    }

    /// The number at a point, as it would be written by hand.
    pub fn value(&self, point: i64) -> f64 {
        // Parsing gives 1.22, where `122.0 * 0.01` may not.
        let text = format!("{point}e{}", self.exponent);
        text.parse().unwrap_or(self.current)
    }

    /// Share of the bounds' width between the current value and a point.
    pub fn distance(&self, point: i64) -> f64 {
        (self.value(point) - self.current).abs() / self.width
    }

    pub fn is_above(&self, point: i64) -> bool {
        self.value(point) > self.current
    }

    /// The last point on one side.
    pub fn end(&self, up: bool) -> i64 {
        if up { self.last } else { self.first }
    }

    /// Points away from the current value on one side, near ones first, up to
    /// `end`.
    pub fn ladder(&self, up: bool, end: i64) -> Vec<i64> {
        let start = self.nearest_to_current();
        let mut points: Vec<i64> = [16, 8, 4, 2, 1]
            .iter()
            .map(|part| start + (end - start) / part)
            .filter(|p| self.value(*p) != self.current && self.is_above(*p) == up)
            .collect();
        points.dedup();
        points
    }

    /// The next point away from the current value.
    pub fn further(&self, point: i64) -> Option<i64> {
        let next = if self.is_above(point) {
            point + 1
        } else {
            point - 1
        };
        (self.first..=self.last).contains(&next).then_some(next)
    }

    pub fn nearest_to_current(&self) -> i64 {
        ((self.current / self.value(1)).round() as i64).clamp(self.first, self.last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(value: f64, low: f64, high: f64) -> Grid {
        let tunable = Tunable {
            path: "/x".into(),
            value,
            bounds: Some([low, high]),
            locked: false,
        };
        Grid::new(&tunable).unwrap()
    }

    #[test]
    fn values_are_round_and_within_bounds() {
        let crit = grid(1.4, 1.05, 1.6);
        assert_eq!((crit.value(crit.first), crit.value(crit.last)), (1.05, 1.6));
        assert_eq!(crit.value(122), 1.22);
        let odd = grid(0.5, 0.123, 0.777);
        assert!(odd.value(odd.first) >= 0.123 && odd.value(odd.last) <= 0.777);
        assert_eq!(grid(15.0, 10.0, 60.0).value(16), 16.0);
        assert_eq!(grid(2e6, 0.0, 5e6).value(3), 300_000.0);
    }

    #[test]
    fn ladders_go_outward_to_the_bound() {
        let crit = grid(1.4, 1.05, 1.6);
        let values = |up| -> Vec<f64> {
            let ladder = crit.ladder(up, crit.end(up)).into_iter();
            ladder.map(|p| crit.value(p)).collect()
        };
        assert_eq!(values(false), [1.38, 1.36, 1.32, 1.23, 1.05]);
        assert_eq!(values(true), [1.41, 1.42, 1.45, 1.5, 1.6]);
        let full = grid(1.6, 1.05, 1.6);
        assert!(full.ladder(true, full.end(true)).is_empty());
        // A nearer end moves the points closer together.
        assert!(crit.ladder(false, 130).iter().all(|p| *p >= 130));
    }

    #[test]
    fn a_current_value_between_points_is_handled() {
        let g = grid(1.4049, 1.05, 1.6);
        assert!(
            g.ladder(true, g.end(true))
                .iter()
                .all(|p| g.value(*p) > 1.4049)
        );
        assert!(
            g.ladder(false, g.end(false))
                .iter()
                .all(|p| g.value(*p) < 1.4049)
        );
        assert_eq!(g.further(g.first), None);
    }
}
