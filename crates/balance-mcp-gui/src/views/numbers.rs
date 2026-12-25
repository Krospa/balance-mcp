//! The panel with a slider for every tunable number.

use balance_mcp_core::{FixedParam, Tunable};
use eframe::egui::{self, DragValue, RichText, Slider, SliderClamping, Ui};

use crate::app::{Action, App};
use crate::document::Place;
use crate::text::Text;
use crate::theme;

/// Width of a value, and of the saved value at the end of the line.
const VALUE: f32 = 56.0;
const SAVED: f32 = 48.0;

/// A field for a number, written as the language does.
pub fn field<'a>(text: &'static Text, value: &'a mut f64) -> DragValue<'a> {
    let speed = (value.abs() * 0.005).max(0.001);
    DragValue::new(value)
        .speed(speed)
        .custom_formatter(|v, _| text.input(v))
        .custom_parser(|s| text.parse(s))
}

impl App {
    pub fn numbers_panel(&mut self, ui: &mut Ui) {
        let text = self.text();
        egui::Panel::left("numbers")
            .default_size(400.0)
            .min_size(330.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(egui::Margin {
                        left: 24,
                        right: 12,
                        top: 14,
                        bottom: 0,
                    }),
            )
            .show(ui, |ui| {
                ui.heading(text.numbers);
                ui.label(theme::hint(text.numbers_hint));
                let edited = self.document.is_edited();
                ui.horizontal(|ui| {
                    let can_save = edited || self.document.path.is_none();
                    if ui
                        .add_enabled(can_save, egui::Button::new(text.save))
                        .clicked()
                    {
                        self.actions.push(Action::Save);
                    }
                    if ui
                        .add_enabled(edited, egui::Button::new(text.undo_all))
                        .clicked()
                    {
                        self.actions.push(Action::Reset);
                    }
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        if self.document.about.tunables.is_empty() {
                            ui.label(theme::hint(text.no_numbers));
                        }
                        ui.spacing_mut().item_spacing.y = 4.0;
                        let mut last = String::new();
                        for tunable in self.document.about.tunables.clone() {
                            let Some(place) = self.document.place(&tunable.path) else {
                                continue;
                            };
                            let (group, label) =
                                names(text, &place, &self.document.about.time_unit);
                            if group != last {
                                ui.add_space(8.0);
                                ui.label(RichText::new(&group).strong());
                                last = group;
                            }
                            self.number(ui, &tunable, &label);
                        }
                        ui.add_space(12.0);
                    });
            });
    }

    fn number(&mut self, ui: &mut Ui, tunable: &Tunable, label: &str) {
        let text = self.text();
        let path = &tunable.path;
        let Some(mut value) = self.document.value(path) else {
            return;
        };
        let changed = value != tunable.value;
        let saved = tunable.value;
        let response = ui.horizontal(|ui| {
            ui.set_min_height(ui.spacing().interact_size.y);
            let color = if changed { theme::PORTAL } else { theme::BONE };
            let name = theme::column_label(ui, 122.0, RichText::new(label).color(color));
            let inner = ui.add_enabled_ui(!tunable.locked, |ui| {
                let Some([low, high]) = tunable.bounds else {
                    return ui.add(field(text, &mut value)).labelled_by(name.id);
                };
                let input = field(text, &mut value).range(low..=high);
                let number = ui.add_sized([VALUE, ui.spacing().interact_size.y], input);
                let number = number.labelled_by(name.id);
                // The same room with and without a change, or the slider would
                // move away under the pointer.
                let room = ui.available_width() - SAVED - ui.spacing().item_spacing.x;
                ui.spacing_mut().slider_width = room.max(60.0);
                let slider = Slider::new(&mut value, low..=high)
                    .clamping(SliderClamping::Always)
                    .show_value(false);
                ui.add(slider) | number
            });
            let response = inner.inner;
            response.widget_info(|| {
                egui::WidgetInfo::slider(!tunable.locked, value, label.to_string())
            });
            if changed {
                let words = RichText::new(text.input(saved)).strikethrough();
                let undo = egui::Button::new(words.color(theme::ASH)).frame(false);
                if ui.add(undo).on_hover_text(text.undo_one).clicked() {
                    self.actions.push(Action::Set(path.clone(), saved));
                }
            }
            response
        });
        if let Some(own) = self.profile_value(path) {
            let note = format!("{} {}", text.profile_uses, text.number(own));
            ui.label(theme::hint(&note));
        }
        if tunable.locked {
            response.response.on_disabled_hover_text(text.locked);
        }
        if response.inner.changed() {
            self.actions.push(Action::Set(path.clone(), value));
        }
    }
}

/// Group and label of a tunable.
fn names(text: &Text, place: &Place, unit: &str) -> (String, String) {
    match place {
        Place::Param { name } => (text.general.into(), readable(name)),
        Place::Cell {
            table,
            from,
            column,
        } => (
            format!("{}, {} {from} {unit}", readable(table), text.from),
            readable(column),
        ),
        Place::Weight { item } => (readable(item), text.weight.into()),
        Place::Effect { item, stat, mode } => (readable(item), effect(stat, mode)),
        Place::Price { upgrade, tier } => (
            readable(upgrade),
            format!("{}, {} {tier}", text.price, text.tier),
        ),
        Place::TierEffect {
            upgrade,
            stat,
            mode,
            tier,
        } => (
            readable(upgrade),
            format!("{} ({tier})", effect(stat, mode)),
        ),
    }
}

fn effect(stat: &str, mode: &str) -> String {
    let sign = match mode {
        "percent" => "+ × ",
        "multiply" => "× ",
        _ => "+ ",
    };
    format!("{sign}{}", readable(stat))
}

/// `crit_synergy` as "crit synergy".
pub fn readable(id: &str) -> String {
    id.replace('_', " ")
}

impl App {
    /// The value that the chosen policy uses instead of the param at `path`.
    fn profile_value(&self, path: &str) -> Option<f64> {
        let about = &self.document.about;
        let policy = self.policy.as_ref().or(about.policies.first())?;
        let Some(Place::Param { name }) = self.document.place(path) else {
            return None;
        };
        about.overrides.get(policy)?.get(&name).copied()
    }

    /// Names the numbers that an analysis skipped because of the policy.
    pub fn fixed_note(&self, ui: &mut Ui, fixed: &[FixedParam]) {
        if fixed.is_empty() {
            return;
        }
        let text = self.text();
        let name =
            |p: &FixedParam| format!("{} ({})", self.path_name(&p.path), text.number(p.value));
        let names: Vec<String> = fixed.iter().map(name).collect();
        ui.label(theme::hint(&format!(
            "{} {}",
            text.fixed_by_profile,
            names.join(", ")
        )));
    }

    /// Readable name of a tunable, for lists outside its group.
    pub fn path_name(&self, path: &str) -> String {
        match self.document.place(path) {
            None => path.into(),
            Some(Place::Param { name }) => readable(&name),
            Some(place) => {
                let (group, label) = names(self.text(), &place, &self.document.about.time_unit);
                format!("{group} · {label}")
            }
        }
    }
}
