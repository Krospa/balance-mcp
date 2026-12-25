//! The open model: its text on disk and the changes that are being tried.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result};
use balance_mcp_core::{Change, Description, Model, patch};
use balance_mcp_files::Folder;
use serde_json::Value;

/// Models that come with the program.
pub const SAMPLES: [(&str, &str); 5] = [
    ("survivor", include_str!("../../../models/survivor.json")),
    ("gacha", include_str!("../../../models/gacha.json")),
    ("duel", include_str!("../../../models/duel.json")),
    ("idle", include_str!("../../../models/idle.json")),
    ("roguelite", include_str!("../../../models/roguelite.json")),
];

#[derive(Debug)]
pub struct Document {
    /// `None` for a sample, which must be saved under a name first.
    pub path: Option<PathBuf>,
    pub title: String,
    pub about: Description,
    /// Whether there are upgrades that nobody can buy.
    pub shop_is_closed: bool,
    text: String,
    json: Value,
    modified: Option<SystemTime>,
    edits: BTreeMap<String, f64>,
}

/// Where a tunable number belongs, for grouping and labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Param {
        name: String,
    },
    Cell {
        table: String,
        from: String,
        column: String,
    },
    Weight {
        item: String,
    },
    Effect {
        item: String,
        stat: String,
        mode: String,
    },
    Price {
        upgrade: String,
        tier: usize,
    },
    TierEffect {
        upgrade: String,
        stat: String,
        mode: String,
        tier: usize,
    },
}

impl Document {
    pub fn open(path: &Path) -> Result<Self> {
        let (folder, name) = split(path)?;
        let text = folder.read(&name)?;
        let mut document = Self::parse(name, text)?;
        document.path = Some(path.to_path_buf());
        document.modified = modified(path);
        Ok(document)
    }

    pub fn sample(name: &str) -> Result<Self> {
        let sample = SAMPLES.iter().find(|s| s.0 == name);
        let (name, text) = sample.with_context(|| format!("no sample called {name}"))?;
        Self::parse(format!("{name}.json"), (*text).to_string())
    }

    /// A model that has no file yet.
    pub fn parse(title: String, text: String) -> Result<Self> {
        let model = Model::from_json(&text)?;
        Ok(Self {
            path: None,
            title,
            about: Description::new(&model),
            shop_is_closed: model.has_closed_shop(),
            json: serde_json::from_str(&text)?,
            text,
            modified: None,
            edits: BTreeMap::new(),
        })
    }

    /// The model as it is on disk.
    pub fn original(&self) -> &str {
        &self.text
    }

    /// The model with the changes that are being tried.
    pub fn edited(&self) -> Result<String> {
        if self.edits.is_empty() {
            return Ok(self.text.clone());
        }
        Ok(patch(&self.text, &self.changes())?.text)
    }

    pub fn changes(&self) -> Vec<Change> {
        let change = |(path, value): (&String, &f64)| Change {
            path: path.clone(),
            value: *value,
        };
        self.edits.iter().map(change).collect()
    }

    pub fn is_edited(&self) -> bool {
        !self.edits.is_empty()
    }

    /// Value of a tunable, with changes.
    pub fn value(&self, path: &str) -> Option<f64> {
        self.edits.get(path).copied().or_else(|| self.saved(path))
    }

    /// Value of a tunable on disk.
    pub fn saved(&self, path: &str) -> Option<f64> {
        let tunable = self.about.tunables.iter().find(|t| t.path == path)?;
        Some(tunable.value)
    }

    pub fn set(&mut self, path: &str, value: f64) {
        if self.saved(path) == Some(value) {
            self.edits.remove(path);
        } else {
            self.edits.insert(path.into(), value);
        }
    }

    pub fn reset(&mut self) {
        self.edits.clear();
    }

    /// Replaces all changes by a suggested patch.
    pub fn adopt(&mut self, changes: impl IntoIterator<Item = (String, f64)>) {
        self.edits.clear();
        for (path, value) in changes {
            self.set(&path, value);
        }
    }

    /// Writes the changes into the file and returns the name of the backup.
    pub fn save(&mut self) -> Result<String> {
        let path = self.path.clone().context("this model has no file yet")?;
        let (folder, name) = split(&path)?;
        let written = folder.write(&name, &self.about.model_hash, &self.changes())?;
        *self = Self::open(&path)?;
        Ok(written.backup)
    }

    /// Replaces the whole model and returns the name of the backup, if it has a
    /// file.
    pub fn rewrite(&mut self, text: String) -> Result<Option<String>> {
        let Some(path) = self.path.clone() else {
            *self = Self::parse(self.title.clone(), text)?;
            return Ok(None);
        };
        let (folder, name) = split(&path)?;
        let backup = folder.rewrite(&name, &self.about.model_hash, &text)?;
        *self = Self::open(&path)?;
        Ok(Some(backup))
    }

    /// Writes the model with its changes to a file that the user chose.
    pub fn save_as(&mut self, path: &Path) -> Result<()> {
        let text = self.edited()?;
        std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))?;
        *self = Self::open(path)?;
        Ok(())
    }

    /// Whether another program has written the file since it was read.
    pub fn is_outdated(&self) -> bool {
        let now = self.path.as_deref().and_then(modified);
        now.is_some() && now != self.modified
    }

    /// Reads the file again, keeping changes that still fit. If it cannot be
    /// read, for example while an editor is saving, the old version stays.
    pub fn reload(&mut self) -> Result<()> {
        let path = self.path.clone().context("this model has no file yet")?;
        // Remember the time first, so that a broken file is reported only once.
        self.modified = modified(&path);
        let mut new = Self::open(&path)?;
        for (path, value) in &self.edits {
            let fits = |t: &&balance_mcp_core::Tunable| {
                let inside = t.bounds.is_none_or(|[a, b]| (a..=b).contains(value));
                t.path == *path && !t.locked && inside
            };
            if new.about.tunables.iter().any(|t| fits(&t)) {
                new.set(path, *value);
            }
        }
        *self = new;
        Ok(())
    }

    pub fn place(&self, path: &str) -> Option<Place> {
        let parts: Vec<String> = path
            .split('/')
            .skip(1)
            .map(|p| p.replace("~1", "/").replace("~0", "~"))
            .collect();
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        let text = |pointer: &str| {
            let value = self.json.pointer(pointer)?;
            Some(
                value
                    .as_str()
                    .map_or_else(|| value.to_string(), String::from),
            )
        };
        let parent = path.rsplit_once('/')?.0;
        Some(match parts[..] {
            ["params", name] => Place::Param { name: name.into() },
            ["tables", table, _, column] => Place::Cell {
                table: table.into(),
                from: text(&format!("{parent}/from"))?,
                column: column.into(),
            },
            ["items", item, "weight"] => Place::Weight { item: item.into() },
            ["items", item, "effects", _, "value"] => Place::Effect {
                item: item.into(),
                stat: text(&format!("{parent}/stat"))?,
                mode: text(&format!("{parent}/mode"))?,
            },
            ["shop", upgrade, "costs", tier] => Place::Price {
                upgrade: upgrade.into(),
                tier: tier.parse::<usize>().ok()? + 1,
            },
            ["shop", upgrade, "effects", effect, "values", tier] => {
                let effect = format!("/shop/{}/effects/{effect}", path.split('/').nth(2)?);
                Place::TierEffect {
                    upgrade: upgrade.into(),
                    stat: text(&format!("{effect}/stat"))?,
                    mode: text(&format!("{effect}/mode"))?,
                    tier: tier.parse::<usize>().ok()? + 1,
                }
            }
            _ => return None,
        })
    }
}

fn split(path: &Path) -> Result<(Folder, String)> {
    let name = path.file_name().context("not a file")?;
    let parent = match path.parent() {
        Some(parent) if parent != Path::new("") => parent,
        _ => Path::new("."),
    };
    Ok((Folder::new(parent)?, name.to_string_lossy().into_owned()))
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

#[cfg(test)]
mod tests;
