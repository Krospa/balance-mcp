//! Looks for the smallest patch that meets every target.

mod grid;
mod prices;

use schemars::JsonSchema;
use serde::Serialize;

use self::grid::Grid;
use self::prices::Rising;
use super::targets::miss;
use super::{AnalysisError, FixedParam, Sample, Verdict, candidates};
use crate::engine::{Budget, Limits, Settings, SimError};
use crate::model::Model;
use crate::patch::{Change, Patched, patch};
use crate::report::{Comparison, round};

/// Suggestions worth returning.
const MAX_SUGGESTIONS: usize = 3;
/// Partial patches that are extended by one more change.
const BEAM: usize = 3;
/// Numbers that are tried as a second or later change.
const PARTNERS: usize = 10;
/// Runs that are enough to see where to look.
const QUICK_RUNS: usize = 2_000;
/// Decisions use this many times the requested runs.
const PRECISION: usize = 4;
/// Share of the time after which exploring and refining stop.
const EXPLORE_UNTIL: f64 = 0.6;
const REFINE_UNTIL: f64 = 0.85;

/// Patches that meet every target.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Suggestions {
    /// Hash of the model as it is. Needed to apply a suggestion.
    pub model_hash: String,
    /// Verdict on the model as it is.
    pub verdict: Option<Verdict>,
    /// Up to three patches, smallest first. Each was confirmed on a seed that
    /// the search did not use.
    pub suggestions: Vec<Suggestion>,
    /// If nothing meets every target, the patch that comes nearest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closest: Option<Suggestion>,
    /// Params that were skipped because the policy replaces them. Patching the
    /// param cannot change this policy's results.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(default)]
    pub fixed_by_profile: Vec<FixedParam>,
    /// `false` if time ran out before everything was tried.
    pub search_complete: bool,
}

/// A patch and its effect.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Suggestion {
    /// Sum of the changes, each as a share of the width of its bounds.
    pub size: f64,
    /// The changes and what they do.
    pub effect: Comparison,
}

/// Searches for the smallest patch that meets every target.
///
/// Only unlocked tunables with bounds are changed. `only` limits the search to
/// these paths and everything below them. Fewer changes are preferred over
/// smaller ones, and at most `max_changes` are made. If the prices of an upgrade
/// never fall from one tier to the next, no suggestion makes them fall.
///
/// # Errors
/// Fails if the model is invalid, has no targets or nothing to tune, or if the
/// unchanged model cannot be simulated. Running out of time is not an error
/// once that is done; see [`Suggestions::search_complete`].
pub fn suggest_patch(
    text: &str,
    only: &[String],
    max_changes: usize,
    settings: &Settings,
    limits: &Limits,
) -> Result<Suggestions, AnalysisError> {
    let model = Model::from_json(text).map_err(crate::PatchError::from)?;
    if model.targets().is_empty() {
        return Err(AnalysisError::Request("the model has no targets".into()));
    }
    let found = candidates(&model, only, settings.policy.as_deref())?;
    let grids: Vec<Grid> = found.free.into_iter().filter_map(Grid::new).collect();
    if grids.is_empty() {
        let message = "none of the matching numbers has bounds, so there is no range to search";
        return Err(AnalysisError::Request(message.into()));
    }
    let budget = Budget::new(limits);
    let precise = Settings {
        runs: (settings.runs * PRECISION).min(budget.max_runs()),
        ..settings.clone()
    };
    let start = Sample::take(&model, &precise, &budget)?;
    let mut out = Suggestions {
        model_hash: model.hash().into(),
        verdict: start.verdict(&model),
        suggestions: Vec::new(),
        closest: None,
        fixed_by_profile: found.fixed,
        search_complete: true,
    };
    if out.verdict == Some(Verdict::Pass) {
        return Ok(out);
    }
    let search = Search {
        text,
        rising: Rising::all(&model, &grids),
        grids,
        quick: Settings {
            runs: settings.runs.min(QUICK_RUNS),
            ..settings.clone()
        },
        precise,
        budget,
    };
    let start_miss = total_miss(&model, &start);
    let explored = search.explore(start_miss, max_changes.max(1))?;
    out.search_complete = explored.complete;
    for bracket in &explored.found {
        if search.budget.used() > REFINE_UNTIL {
            out.search_complete = false;
            break;
        }
        match search.refine(bracket) {
            Ok(suggestion) => out.suggestions.extend(suggestion),
            Err(AnalysisError::Sim(SimError::TimeLimit { .. })) => out.search_complete = false,
            Err(error) => return Err(error),
        }
        if out.suggestions.len() == MAX_SUGGESTIONS {
            break;
        }
    }
    let order = |s: &Suggestion| (s.effect.changes.len(), s.size);
    out.suggestions.sort_by(|a, b| {
        let (a, b) = (order(a), order(b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    });
    if out.suggestions.is_empty()
        && let Some(moves) = &explored.nearest
    {
        out.closest = search.compare(moves, &search.quick).ok();
    }
    Ok(out)
}

/// One number moved to a point on its grid.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Move {
    grid: usize,
    point: i64,
}

/// A patch that seems to work, and the last point before it that did not.
struct Bracket {
    moves: Vec<Move>,
    /// `None` stands for the number's current value.
    failed: Option<i64>,
}

struct Explored {
    found: Vec<Bracket>,
    nearest: Option<Vec<Move>>,
    complete: bool,
}

struct Search<'t> {
    text: &'t str,
    grids: Vec<Grid>,
    /// Upgrades whose prices have to stay in order.
    rising: Vec<Rising>,
    /// Settings for finding out where to look.
    quick: Settings,
    /// Settings for deciding whether a patch works.
    precise: Settings,
    budget: Budget<'t>,
}

impl Search<'_> {
    /// Tries single changes, then builds on the best ones while none suffice.
    fn explore(&self, start_miss: f64, max_changes: usize) -> Result<Explored, AnalysisError> {
        let mut bases: Vec<Vec<Move>> = vec![Vec::new()];
        let mut partners: Vec<usize> = (0..self.grids.len()).collect();
        let mut nearest = (start_miss, None);
        let mut complete = true;
        for _ in 0..max_changes {
            let mut found = Vec::new();
            let mut tried: Vec<(f64, Vec<Move>)> = Vec::new();
            for (base, grid) in bases
                .iter()
                .flat_map(|base| partners.iter().map(move |grid| (base, *grid)))
            {
                if base.iter().any(|m| m.grid == grid) {
                    continue;
                }
                if self.budget.used() > EXPLORE_UNTIL {
                    complete = false;
                    break;
                }
                for up in [false, true] {
                    let mut failed = None;
                    for point in self.ladder(base, grid, up) {
                        let mut moves = base.clone();
                        moves.push(Move { grid, point });
                        let missed = match self.missed(&moves) {
                            Err(AnalysisError::Sim(SimError::TimeLimit { .. })) => {
                                complete = false;
                                break;
                            }
                            other => other?,
                        };
                        if missed == 0.0 {
                            found.push(Bracket { moves, failed });
                            break;
                        }
                        tried.push((missed, moves));
                        failed = Some(point);
                    }
                }
            }
            tried.sort_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((missed, moves)) = tried.first()
                && *missed < nearest.0
            {
                nearest = (*missed, Some(moves.clone()));
            }
            if !found.is_empty() || !complete {
                found.sort_by(|a, b| self.size(&a.moves).total_cmp(&self.size(&b.moves)));
                return Ok(Explored {
                    found,
                    nearest: nearest.1,
                    complete,
                });
            }
            // Continue from the best attempts, one per combination of numbers.
            let last = |moves: &Vec<Move>| moves.last().map(|m| m.grid);
            let mut next: Vec<Vec<Move>> = Vec::new();
            let mut ranked = Vec::new();
            for (missed, moves) in tried {
                ranked.extend(last(&moves).filter(|g| !ranked.contains(g)));
                let numbers = |m: &[Move]| {
                    let mut grids: Vec<usize> = m.iter().map(|m| m.grid).collect();
                    grids.sort_unstable();
                    grids
                };
                let new = next.iter().all(|n| numbers(n) != numbers(&moves));
                if new && next.len() < BEAM && missed < start_miss {
                    next.push(moves);
                }
            }
            ranked.truncate(PARTNERS);
            (bases, partners) = (next, ranked);
        }
        Ok(Explored {
            found: Vec::new(),
            nearest: nearest.1,
            complete,
        })
    }

    /// Shrinks a patch as far as it still works, then checks it on a new seed.
    fn refine(&self, bracket: &Bracket) -> Result<Option<Suggestion>, AnalysisError> {
        let mut moves = bracket.moves.clone();
        let last = moves.len() - 1;
        if !self.works(&moves)? {
            // The quick estimate was too optimistic; go further out.
            let Move { grid, point } = moves[last];
            let up = self.grids[grid].is_above(point);
            let further = self.ladder(&moves[..last], grid, up);
            let mut works = false;
            for next in further
                .into_iter()
                .filter(|p| (*p > point) == up && *p != point)
            {
                moves[last].point = next;
                works = self.works(&moves)?;
                if works {
                    break;
                }
            }
            if !works {
                return Ok(None);
            }
        }
        self.shrink(&mut moves, last, bracket.failed)?;
        for i in 0..last {
            self.shrink(&mut moves, i, None)?;
        }

        // The search picked this patch because it did well on one seed. A new
        // seed shows whether that was luck.
        let fresh = Settings {
            seed: self.precise.seed ^ 0x5eed_5eed,
            ..self.precise.clone()
        };
        for _ in 0..5 {
            let suggestion = self.compare(&moves, &fresh)?;
            if suggestion.effect.verdict_after == Some(Verdict::Pass) {
                return Ok(Some(suggestion));
            }
            let Move { grid, point } = moves[last];
            match self.grids[grid].further(point) {
                Some(point) => moves[last].point = point,
                None => break,
            }
            if !self.is_allowed(&moves) {
                break;
            }
        }
        Ok(None)
    }

    /// Moves one number back toward its current value while the patch works.
    fn shrink(
        &self,
        moves: &mut [Move],
        index: usize,
        failed: Option<i64>,
    ) -> Result<(), AnalysisError> {
        let grid = &self.grids[moves[index].grid];
        let mut good = moves[index].point;
        let mut bad = failed.unwrap_or_else(|| grid.nearest_to_current());
        while (good - bad).abs() > 1 {
            let middle = good + (bad - good) / 2;
            moves[index].point = middle;
            if self.works(moves)? {
                good = middle;
            } else {
                bad = middle;
            }
        }
        moves[index].point = good;
        Ok(())
    }

    /// Points to try for one more number, up to the last one that is allowed.
    fn ladder(&self, base: &[Move], grid: usize, up: bool) -> Vec<i64> {
        let mut moves = base.to_vec();
        moves.push(Move { grid, point: 0 });
        let mut allowed = |point| {
            if let Some(last) = moves.last_mut() {
                last.point = point;
            }
            self.is_allowed(&moves)
        };
        let numbers = &self.grids[grid];
        let mut end = numbers.end(up);
        if !allowed(end) {
            // Prices leave their order once and for all on the way to the bound.
            let (mut good, mut bad) = (numbers.nearest_to_current(), end);
            while (good - bad).abs() > 1 {
                let middle = good + (bad - good) / 2;
                if allowed(middle) {
                    good = middle;
                } else {
                    bad = middle;
                }
            }
            end = good;
        }
        numbers.ladder(up, end)
    }

    /// Whether a designer could want these numbers, whatever they do.
    fn is_allowed(&self, moves: &[Move]) -> bool {
        self.rising.iter().all(|r| r.holds(moves, &self.grids))
    }

    fn works(&self, moves: &[Move]) -> Result<bool, AnalysisError> {
        if !self.is_allowed(moves) {
            return Ok(false);
        }
        let model = self.patched(moves)?.after;
        match Sample::take(&model, &self.precise, &self.budget) {
            Ok(sample) => Ok(sample.verdict(&model) == Some(Verdict::Pass)),
            Err(SimError::Fault { .. }) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    /// Total miss of a patch by a quick estimate. Infinite if the patch is not
    /// allowed or the patched model cannot be simulated.
    fn missed(&self, moves: &[Move]) -> Result<f64, AnalysisError> {
        if !self.is_allowed(moves) {
            return Ok(f64::INFINITY);
        }
        let model = self.patched(moves)?.after;
        match Sample::take(&model, &self.quick, &self.budget) {
            Ok(sample) => Ok(total_miss(&model, &sample)),
            Err(SimError::Fault { .. }) => Ok(f64::INFINITY),
            Err(error) => Err(error.into()),
        }
    }

    fn compare(&self, moves: &[Move], settings: &Settings) -> Result<Suggestion, AnalysisError> {
        let patched = self.patched(moves)?;
        let models = (&patched.before, &patched.after);
        Ok(Suggestion {
            size: round(self.size(moves)),
            effect: Comparison::within(models, &patched.changes, settings, &self.budget)?,
        })
    }

    fn patched(&self, moves: &[Move]) -> Result<Patched, AnalysisError> {
        let change = |m: &Move| Change {
            path: self.grids[m.grid].path.clone(),
            value: self.grids[m.grid].value(m.point),
        };
        let changes: Vec<Change> = moves.iter().map(change).collect();
        Ok(patch(self.text, &changes)?)
    }

    fn size(&self, moves: &[Move]) -> f64 {
        let sizes = moves.iter().map(|m| self.grids[m.grid].distance(m.point));
        sizes.sum()
    }
}

fn total_miss(model: &Model, sample: &Sample) -> f64 {
    let targets = model.targets().iter();
    targets.map(|t| miss(t, &sample.check(t))).sum()
}
