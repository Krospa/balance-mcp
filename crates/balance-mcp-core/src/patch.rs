//! Changes tunable numbers in the text of a model file.

use std::borrow::Cow;
use std::collections::HashSet;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::model::{Model, ModelError, Tunable};

/// A new value for one tunable number.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Change {
    /// JSON Pointer of the tunable, such as `/params/base_dps`.
    pub path: String,
    /// The new value.
    pub value: f64,
}

/// A change that was made.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Applied {
    /// JSON Pointer of the tunable.
    pub path: String,
    /// Value before the change.
    pub before: f64,
    /// Value after the change.
    pub after: f64,
}

/// A change that is not allowed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema, thiserror::Error)]
#[error("{path}: {reason}")]
pub struct Rejection {
    /// The path as given.
    pub path: String,
    /// Why it was refused.
    pub reason: String,
}

/// Why a patch was not applied. Nothing is changed in any of these cases.
#[derive(Debug, Clone, thiserror::Error)]
pub enum PatchError {
    /// The original file is not a valid model.
    #[error(transparent)]
    Model(#[from] ModelError),
    /// Some changes are not allowed. Lists all of them.
    #[error("patch refused: {}", .0.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))]
    Rejected(Vec<Rejection>),
}

/// The outcome of a successful patch.
#[derive(Debug, Clone)]
pub struct Patched {
    /// The file's text with only the changed numbers replaced.
    pub text: String,
    /// The model before the patch.
    pub before: Model,
    /// The model after the patch.
    pub after: Model,
    /// The changes, in the order given.
    pub changes: Vec<Applied>,
}

/// Applies every change, or none.
///
/// # Errors
/// Fails if the text is not a valid model or if any change is not allowed.
pub fn patch(text: &str, changes: &[Change]) -> Result<Patched, PatchError> {
    let before = Model::from_json(text)?;
    if changes.is_empty() {
        return Err(PatchError::Rejected(vec![Rejection {
            path: String::new(),
            reason: "the patch has no changes".into(),
        }]));
    }
    let mut seen = HashSet::new();
    let mut applied = Vec::new();
    let mut rejected = Vec::new();
    let mut edits = Vec::new();
    for change in changes {
        let checked = if seen.insert(change.path.as_str()) {
            check(change, before.tunables())
        } else {
            Err("is changed twice in the same patch".into())
        };
        let located = checked.and_then(|tunable| {
            let range = locate(text, &change.path)
                .ok_or_else(|| "could not be found in the file".to_owned())?;
            Ok((tunable, range))
        });
        match located {
            Ok((tunable, range)) => {
                edits.push((range, number_text(change.value)));
                applied.push(Applied {
                    path: change.path.clone(),
                    before: tunable.value,
                    after: change.value,
                });
            }
            Err(reason) => rejected.push(Rejection {
                path: change.path.clone(),
                reason,
            }),
        }
    }
    if !rejected.is_empty() {
        return Err(PatchError::Rejected(rejected));
    }
    // Back to front, so that earlier positions stay correct.
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut patched = text.to_owned();
    for (range, value) in edits {
        patched.replace_range(range, &value);
    }
    let after = Model::from_json(&patched)?;
    Ok(Patched {
        text: patched,
        before,
        after,
        changes: applied,
    })
}

fn check<'t>(change: &Change, tunables: &'t [Tunable]) -> Result<&'t Tunable, String> {
    let Some(tunable) = tunables.iter().find(|t| t.path == change.path) else {
        let close = tunables
            .iter()
            .map(|t| (strsim::damerau_levenshtein(&t.path, &change.path), &t.path))
            .min()
            .filter(|(distance, path)| *distance <= 1 + path.len() / 4);
        let hint = close.map_or(String::new(), |(_, p)| format!("; did you mean '{p}'?"));
        return Err(format!("is not a tunable number{hint}"));
    };
    if tunable.locked {
        return Err("is locked by the designer".into());
    }
    if !change.value.is_finite() {
        return Err("must be a finite number".into());
    }
    match tunable.bounds {
        Some([low, high]) if change.value < low || change.value > high => Err(format!(
            "{} is outside the bounds [{low}, {high}]",
            change.value
        )),
        _ => Ok(tunable),
    }
}

/// Whole numbers are written without a decimal point, as people write them.
fn number_text(value: f64) -> String {
    const EXACT: f64 = (1_u64 << 53) as f64;
    if value.fract() == 0.0 && value.abs() < EXACT {
        (value as i64).to_string()
    } else {
        serde_json::Value::from(value).to_string()
    }
}

/// Byte range of the `value` of the tunable at `path`.
fn locate(text: &str, path: &str) -> Option<std::ops::Range<usize>> {
    let mut current = text.strip_prefix('\u{feff}').unwrap_or(text);
    let keys = path.strip_prefix('/')?.split('/').chain(["value"]);
    for key in keys {
        let key = key.replace("~1", "/").replace("~0", "~");
        current = child(current, &key)?;
    }
    // `current` is a slice of `text`, so the difference is its position.
    let start = (current.as_ptr() as usize).checked_sub(text.as_ptr() as usize)?;
    Some(start..start + current.len())
}

fn child<'t>(text: &'t str, key: &str) -> Option<&'t str> {
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Object<'t>(#[serde(borrow)] IndexMap<Cow<'t, str>, &'t RawValue>);

    if text.trim_start().starts_with('[') {
        let list: Vec<&RawValue> = serde_json::from_str(text).ok()?;
        list.get(key.parse::<usize>().ok()?).map(|v| v.get())
    } else {
        let object: Object<'t> = serde_json::from_str(text).ok()?;
        object.0.get(key).map(|v| v.get())
    }
}

#[cfg(test)]
mod tests;
