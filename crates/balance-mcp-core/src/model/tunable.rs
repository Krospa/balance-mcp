use schemars::JsonSchema;
use serde::Serialize;

use super::{ModelFile, Number, cost_path, escape, param_path};

/// A number that may be patched, unless it is locked.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Tunable {
    /// JSON Pointer that a patch uses to name it.
    pub path: String,
    /// Current value.
    pub value: f64,
    /// Lowest and highest allowed value. Without bounds, any value is allowed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<[f64; 2]>,
    /// Whether patches are refused.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schemars(default)]
    pub locked: bool,
}

/// Lists the tunable numbers in file order, by section.
///
/// Only places that hold a [`Number`] are visited. An object that merely looks
/// like one, such as a rule action with a `value`, can therefore not be patched.
pub(super) fn collect(file: &ModelFile) -> Vec<Tunable> {
    let mut out = Vec::new();
    let mut add = |path: String, number: &Number| {
        out.extend(number.tuning.as_ref().map(|tuning| Tunable {
            path,
            value: number.value,
            bounds: tuning.bounds,
            locked: tuning.locked,
        }));
    };
    for (name, number) in &file.params {
        add(param_path(name), number);
    }
    for (table, rows) in &file.tables {
        for (i, row) in rows.iter().enumerate() {
            for (column, number) in row {
                let path = format!("/tables/{}/{i}/{}", escape(table), escape(column));
                add(path, number);
            }
        }
    }
    for (name, item) in &file.items {
        let at = format!("/items/{}", escape(name));
        add(format!("{at}/weight"), &item.weight);
        for (i, effect) in item.effects.iter().enumerate() {
            add(format!("{at}/effects/{i}/value"), &effect.value);
        }
    }
    for (name, upgrade) in &file.shop {
        let at = format!("/shop/{}", escape(name));
        for (tier, cost) in upgrade.costs.iter().enumerate() {
            add(cost_path(name, tier), cost);
        }
        for (i, effect) in upgrade.effects.iter().enumerate() {
            for (tier, value) in effect.values.iter().enumerate() {
                add(format!("{at}/effects/{i}/values/{tier}"), value);
            }
        }
    }
    out
}
