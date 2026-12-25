//! The window's own title bar: menus, the open file and the window buttons in
//! one line. macOS keeps its native bar, where people expect the menus below it.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Rect, ResizeDirection, Sense, Stroke, Ui,
    ViewportCommand, pos2, vec2,
};

use crate::app::{Action, App};
use crate::document::SAMPLES;
use crate::text::Language;
use crate::theme;
use crate::views::sample_name;

/// Whether the system draws the title bar.
pub const NATIVE: bool = cfg!(target_os = "macos");

const HEIGHT: f32 = 34.0;
const BUTTON: f32 = 46.0;
/// How close to the edge a press resizes the window.
const EDGE: f32 = 5.0;

impl App {
    pub fn title_bar(&mut self, ui: &mut Ui) {
        let frame = egui::Frame::new().fill(theme::BAR);
        let panel = egui::Panel::top("title").show_separator_line(false);
        panel.frame(frame).show(ui, |ui| {
            let size = vec2(ui.available_width(), HEIGHT);
            // Taken first, so that menus and buttons lie on top of it.
            let (bar, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            if !NATIVE {
                let start = ui.input(|i| i.pointer.press_origin());
                let window = ui.ctx().content_rect();
                let resizing = !maximized && start.is_some_and(|at| edge(window, at).is_some());
                if response.double_clicked() {
                    let toggle = ViewportCommand::Maximized(!maximized);
                    ui.ctx().send_viewport_cmd(toggle);
                } else if response.drag_started() && !resizing {
                    ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }
            let menus = bar.with_min_x(bar.left() + 12.0);
            let menus = ui.scope_builder(egui::UiBuilder::new().max_rect(menus), |ui| {
                ui.horizontal_centered(|ui| self.menus(ui)).response.rect
            });
            let buttons = if NATIVE {
                bar.right()
            } else {
                window_buttons(ui, bar, maximized)
            };
            self.file_name(ui, bar, menus.inner.right(), buttons);
        });
    }

    /// In the middle, or between the menus and the buttons if that is too narrow.
    fn file_name(&self, ui: &Ui, bar: Rect, left: f32, right: f32) {
        let mut name = self.document.about.name.clone();
        let mut name = name.take().unwrap_or(self.document.title.clone());
        if self.document.path.is_none() || self.document.is_edited() {
            name = format!("{name} ({})", self.text().unsaved);
        }
        let words = ui
            .painter()
            .layout_no_wrap(name, FontId::proportional(13.0), theme::ASH);
        let half = words.size().x / 2.0 + 16.0;
        if right - left < 2.0 * half {
            return;
        }
        let middle = bar.center().x.clamp(left + half, right - half);
        let at = Align2::CENTER_CENTER.anchor_size(pos2(middle, bar.center().y), words.size());
        ui.painter().galley(at.min, words, theme::ASH);
    }

    fn menus(&mut self, ui: &mut Ui) {
        let text = self.text();
        theme::on_bar(ui);
        ui.spacing_mut().item_spacing.x = 2.0;
        let can_save = self.document.path.is_none() || self.document.is_edited();
        let edited = self.document.is_edited();
        let mut entry = |ui: &mut Ui, label: &str, keys: &str, enabled: bool, action| {
            let button = egui::Button::new(label).shortcut_text(keys);
            if ui.add_enabled(enabled, button).clicked() {
                self.actions.push(action);
                ui.close();
            }
        };
        ui.menu_button(text.file, |ui| {
            entry(ui, text.new_model, "", true, Action::New);
            entry(ui, text.open, "Ctrl+O", true, Action::PickFile);
            ui.menu_button(text.samples, |ui| {
                for (name, _) in SAMPLES {
                    entry(ui, sample_name(text, name), "", true, Action::Sample(name));
                }
            });
            ui.separator();
            entry(ui, text.save, "Ctrl+S", can_save, Action::Save);
            entry(ui, text.save_as, "", true, Action::SaveAs);
        });
        ui.menu_button(text.edit, |ui| {
            entry(ui, text.edit_model, "", true, Action::Edit);
            entry(ui, text.undo_all, "", edited, Action::Reset);
        });
        ui.menu_button(text.view, |ui| {
            ui.checkbox(&mut self.prefs.animate, text.animation);
            ui.separator();
            for language in Language::ALL {
                let chosen = &mut self.prefs.language;
                if ui.radio_value(chosen, language, language.name()).clicked() {
                    ui.close();
                }
            }
        });
    }
}

/// Minimise, maximise and close, drawn as Windows does. Returns their left edge.
fn window_buttons(ui: &mut Ui, bar: Rect, maximized: bool) -> f32 {
    let commands = [
        ViewportCommand::Close,
        ViewportCommand::Maximized(!maximized),
        ViewportCommand::Minimized(true),
    ];
    let mut right = bar.right();
    for (i, command) in commands.into_iter().enumerate() {
        let rect = bar.with_max_x(right).with_min_x(right - BUTTON);
        right = rect.left();
        let response = ui.interact(rect, ui.scope_id().with(("window", i)), Sense::click());
        response.widget_info(|| {
            let name = ["Close", "Maximize", "Minimize"][i];
            egui::WidgetInfo::labeled(egui::Role::Button, true, name)
        });
        let painter = ui.painter();
        let over = response.hovered() || response.has_focus();
        let part = ui.ctx().animate_bool(response.id, over);
        if i == 0 {
            painter.rect_filled(rect, 0, theme::CLOSE.gamma_multiply(part));
        }
        let color = theme::ASH.lerp_to_gamma(Color32::WHITE, part);
        let line = Stroke::new(1.0, color);
        let icon = Rect::from_center_size(rect.center().round(), vec2(10.0, 10.0));
        match i {
            0 => {
                painter.line_segment([icon.left_top(), icon.right_bottom()], line);
                painter.line_segment([icon.right_top(), icon.left_bottom()], line);
            }
            1 if maximized => {
                let front = icon
                    .with_max_x(icon.right() - 2.0)
                    .with_min_y(icon.top() + 2.0);
                painter.rect_stroke(front, 0, line, egui::StrokeKind::Middle);
                let (top, right) = (icon.top(), icon.right());
                painter.hline(icon.left() + 2.0..=right, top, line);
                painter.vline(right, top..=icon.bottom() - 2.0, line);
            }
            1 => {
                painter.rect_stroke(icon, 0, line, egui::StrokeKind::Middle);
            }
            _ => {
                painter.hline(icon.x_range(), icon.center().y, line);
            }
        }
        if response.clicked() {
            ui.ctx().send_viewport_cmd(command);
        }
    }
    right
}

/// Without the system's frame, the window has to offer its own edges.
pub fn resize_edges(ctx: &egui::Context) {
    let fixed = ctx.input(|i| {
        let view = i.viewport();
        view.maximized.unwrap_or(false) || view.fullscreen.unwrap_or(false)
    });
    if NATIVE || fixed {
        return;
    }
    let window = ctx.content_rect();
    let line = Stroke::new(1.0, theme::LINE);
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("edges"));
    ctx.layer_painter(layer)
        .rect_stroke(window, 0, line, egui::StrokeKind::Inside);
    let (at, pressed, down) = ctx.input(|i| {
        let pointer = &i.pointer;
        let pressed = pointer.primary_pressed();
        // In a quick drag the pointer has moved on before the press arrives here.
        let at = if pressed {
            pointer.press_origin()
        } else {
            pointer.hover_pos()
        };
        (at, pressed, pointer.any_down())
    });
    let Some(direction) = at.and_then(|at| edge(window, at)) else {
        return;
    };
    if pressed {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
    // Dragging a slider past the edge is not about the window.
    if pressed || !down {
        ctx.set_cursor_icon(match direction {
            ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
            ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
            ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
            ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
        });
    }
}

fn edge(window: Rect, at: egui::Pos2) -> Option<ResizeDirection> {
    let left = at.x < window.left() + EDGE;
    let right = at.x > window.right() - EDGE;
    let top = at.y < window.top() + EDGE;
    let bottom = at.y > window.bottom() - EDGE;
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (_, true, true, _) => ResizeDirection::NorthEast,
        (true, _, _, true) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        (true, ..) => ResizeDirection::West,
        (_, true, ..) => ResizeDirection::East,
        (_, _, true, _) => ResizeDirection::North,
        (_, _, _, true) => ResizeDirection::South,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_and_corners_resize_in_their_direction() {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0));
        let at = |x, y| edge(window, pos2(x, y));
        assert_eq!(at(450.0, 300.0), None);
        assert_eq!(at(1.0, 300.0), Some(ResizeDirection::West));
        assert_eq!(at(899.0, 599.0), Some(ResizeDirection::SouthEast));
        assert_eq!(at(450.0, 1.0), Some(ResizeDirection::North));
    }
}
