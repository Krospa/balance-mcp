//! A form for making and changing models without writing JSON.
//!
//! It edits numbers, stages, items and targets. Rules are left as the template
//! has them.

mod form;

use anyhow::Result;
use balance_mcp_core::{Description, Model};
use eframe::egui::{self, RichText, Ui};
use serde_json::{Map, Value};

use crate::document::SAMPLES;
use crate::soft;
use crate::text::Text;
use crate::theme;
use crate::views::sample_name;

/// How the form was closed.
#[derive(Debug, PartialEq)]
pub enum Finish {
    Cancel,
    /// A new model that has no file yet.
    New {
        title: String,
        text: String,
    },
    /// The new content of the open model.
    Edited(String),
}

#[derive(Debug)]
pub struct Builder {
    /// `None` while the template is being chosen.
    draft: Option<Draft>,
    is_new: bool,
}

/// A model being edited, which may be invalid at times.
#[derive(Debug)]
struct Draft {
    json: Value,
    /// Problems with the current state, one per line.
    problems: Vec<String>,
    /// Names that targets can refer to, from the last valid state.
    about: Option<Description>,
}

impl Draft {
    fn new(text: &str) -> Result<Self> {
        let json = serde_json::from_str(text)?;
        let mut draft = Self {
            json,
            problems: Vec::new(),
            about: None,
        };
        draft.check();
        Ok(draft)
    }

    fn text(&self) -> String {
        // `Value` always serialises.
        serde_json::to_string_pretty(&self.json).unwrap_or_default() + "\n"
    }

    fn check(&mut self) {
        match Model::from_json(&self.text()) {
            Ok(model) => {
                self.about = Some(Description::new(&model));
                self.problems.clear();
            }
            Err(error) => {
                let line = |i: &balance_mcp_core::Issue| format!("{}  {}", i.pointer, i.message);
                self.problems = error.issues.iter().map(line).collect();
            }
        }
    }

    /// An object of the model, created if it is missing.
    fn section(&mut self, name: &str) -> Option<&mut Map<String, Value>> {
        let root = self.json.as_object_mut()?;
        let section = root
            .entry(name)
            .or_insert_with(|| Value::Object(Map::new()));
        section.as_object_mut()
    }

    fn string(&self, name: &str) -> String {
        self.json[name].as_str().unwrap_or_default().to_string()
    }
}

impl Builder {
    pub fn choose_template() -> Self {
        Self {
            draft: None,
            is_new: true,
        }
    }

    pub fn edit(text: &str) -> Result<Self> {
        Ok(Self {
            draft: Some(Draft::new(text)?),
            is_new: false,
        })
    }

    pub fn show(&mut self, ctx: &egui::Context, text: &'static Text) -> Option<Finish> {
        let mut finish = None;
        // Closing by a click beside it would lose the work, so only buttons do.
        theme::dialog(ctx, "builder").show(ctx, |ui| {
            let screen = ctx.content_rect().size();
            ui.multiply_opacity(soft::fade(ctx, "form", self.draft.is_some()));
            match &mut self.draft {
                None => {
                    ui.set_width(460.0);
                    ui.heading(text.new_title);
                    ui.label(theme::hint(text.template));
                    if let Some(Ok(draft)) = templates(ui, text) {
                        self.draft = Some(draft);
                    }
                    ui.add_space(6.0);
                    if ui.button(text.cancel).clicked() {
                        finish = Some(Finish::Cancel);
                    }
                }
                Some(draft) => {
                    ui.set_width((screen.x - 120.0).min(860.0));
                    ui.heading(if self.is_new {
                        text.new_title
                    } else {
                        text.edit_title
                    });
                    let before = draft.json.clone();
                    egui::ScrollArea::vertical()
                        .max_height((screen.y - 260.0).max(200.0))
                        .auto_shrink([false, true])
                        .show(ui, |ui| draft.form(ui, text));
                    if draft.json != before {
                        draft.check();
                    }
                    finish = footer(ui, text, draft, self.is_new);
                }
            }
        });
        finish
    }
}

fn templates(ui: &mut Ui, text: &Text) -> Option<Result<Draft>> {
    let mut chosen = None;
    for (name, model) in SAMPLES {
        let about = match name {
            "survivor" => text.survivor_about,
            "gacha" => text.gacha_about,
            "duel" => text.duel_about,
            "roguelite" => text.roguelite_about,
            _ => text.idle_about,
        };
        let label = RichText::new(sample_name(text, name)).size(16.0);
        ui.add_space(4.0);
        if ui
            .add_sized([ui.available_width(), 32.0], egui::Button::new(label))
            .clicked()
        {
            chosen = Some(from_template(model));
        }
        ui.label(theme::hint(about));
    }
    chosen
}

fn from_template(model: &str) -> Result<Draft> {
    let mut draft = Draft::new(model)?;
    // It describes the sample, not the game that is being made.
    if let Some(root) = draft.json.as_object_mut() {
        root.insert("description".into(), "".into());
    }
    Ok(draft)
}

fn footer(ui: &mut Ui, text: &Text, draft: &Draft, is_new: bool) -> Option<Finish> {
    let mut finish = None;
    ui.separator();
    if !draft.problems.is_empty() {
        ui.label(RichText::new(text.problems).color(theme::CAPE));
        egui::ScrollArea::vertical()
            .id_salt("problems")
            .max_height(70.0)
            .show(ui, |ui| {
                for problem in &draft.problems {
                    ui.label(problem);
                }
            });
    }
    ui.horizontal(|ui| {
        let label = if is_new { text.try_unsaved } else { text.apply };
        let ready = draft.problems.is_empty();
        if ui.add_enabled(ready, theme::strong_button(label)).clicked() {
            let content = draft.text();
            finish = Some(if is_new {
                Finish::New {
                    title: file_name(&draft.string("name")),
                    text: content,
                }
            } else {
                Finish::Edited(content)
            });
        }
        if ui.button(text.cancel).clicked() {
            finish = Some(Finish::Cancel);
        }
    });
    finish
}

/// A file name that works on every system.
fn file_name(name: &str) -> String {
    let safe = |c: char| if c.is_alphanumeric() { c } else { '-' };
    let name: String = name.to_lowercase().chars().map(safe).collect();
    let name = name.trim_matches('-');
    format!("{}.json", if name.is_empty() { "model" } else { name })
}

#[cfg(test)]
mod tests;
