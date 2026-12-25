//! Colours and type. The king stands on a band of flowing dark colours, drawn in
//! one pale ink. Below it lies quiet slate, and everything that is measured is
//! made of dots.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, TextStyle,
};

use balance_mcp_core::Verdict;

use crate::king::Ink;
use crate::text::Text;

/// Behind the results.
pub const SLATE: Color32 = Color32::from_rgb(42, 47, 45);
/// Behind the list of numbers, and dialogs.
pub const PANEL: Color32 = Color32::from_rgb(34, 39, 37);
/// Fields and buttons.
pub const RAISED: Color32 = Color32::from_rgb(56, 63, 60);
/// Dots that are off.
pub const OFF: Color32 = Color32::from_rgb(50, 56, 53);
pub const HOVERED: Color32 = Color32::from_rgb(71, 80, 76);
pub const LINE: Color32 = Color32::from_rgb(62, 70, 66);
pub const BONE: Color32 = Color32::from_rgb(236, 238, 232);
pub const ASH: Color32 = Color32::from_rgb(170, 179, 174);
/// The title bar, a shade darker than the band below it.
pub const BAR: Color32 = Color32::from_rgb(13, 39, 35);
/// Behind the king's icon, and the shade that the pale inks are mixed from.
pub const BAND: Color32 = Color32::from_rgb(21, 72, 65);
pub const GROUND: Color32 = Color32::from_rgb(88, 130, 122);
pub const CLOSE: Color32 = Color32::from_rgb(196, 43, 28);
/// The portal, the main actions and what is new.
pub const PORTAL: Color32 = Color32::from_rgb(84, 211, 190);
/// Words on the portal's colour.
pub const INK: Color32 = Color32::from_rgb(12, 30, 27);
/// The wanted range of a target.
pub const WANTED: Color32 = Color32::from_rgb(56, 108, 99);
/// What the saved version had and this one does not.
pub const LOST: Color32 = Color32::from_rgb(104, 114, 109);
pub const CAPE: Color32 = Color32::from_rgb(255, 128, 100);
pub const PASS: Color32 = PORTAL;
pub const UNCLEAR: Color32 = Color32::from_rgb(243, 196, 92);

/// Google Sans, cut down to the letters that the window needs.
fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let regular = include_bytes!("../fonts/GoogleSans-Regular.ttf");
    let medium = include_bytes!("../fonts/GoogleSans-Medium.ttf");
    for (name, data) in [("regular", &regular[..]), (MEDIUM, &medium[..])] {
        let data = egui::FontData::from_static(data);
        fonts.font_data.insert(name.into(), data.into());
    }
    // The built-in fonts stay behind them for symbols.
    let body = fonts.families.entry(FontFamily::Proportional).or_default();
    body.insert(0, "regular".into());
    let mut strong = body.clone();
    strong.insert(0, MEDIUM.into());
    let name = FontFamily::Name(MEDIUM.into());
    fonts.families.insert(name, strong);
    fonts
}

const MEDIUM: &str = "medium";

pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        let medium = || FontFamily::Name(MEDIUM.into());
        style.text_styles = [
            (TextStyle::Heading, 18.0, medium()),
            (TextStyle::Body, 14.0, FontFamily::Proportional),
            (TextStyle::Button, 14.0, medium()),
            (TextStyle::Small, 12.0, FontFamily::Proportional),
            (TextStyle::Monospace, 13.0, FontFamily::Monospace),
        ]
        .map(|(name, size, family)| (name, FontId::new(size, family)))
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 7.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        // As high as a button, so that labels beside one line up with it.
        style.spacing.interact_size.y = 26.0;
        style.spacing.combo_width = 60.0;
        style.spacing.window_margin = Margin::same(16);

        let visuals = &mut style.visuals;
        visuals.panel_fill = PANEL;
        visuals.window_fill = PANEL;
        visuals.window_stroke = Stroke::new(1.0, LINE);
        visuals.window_corner_radius = CornerRadius::same(3);
        visuals.menu_corner_radius = CornerRadius::same(3);
        visuals.extreme_bg_color = Color32::from_rgb(27, 31, 29);
        visuals.faint_bg_color = Color32::from_rgb(47, 53, 50);
        visuals.hyperlink_color = PORTAL;
        visuals.warn_fg_color = UNCLEAR;
        visuals.error_fg_color = CAPE;
        visuals.selection.bg_fill = WANTED;
        visuals.selection.stroke = Stroke::new(1.0, BONE);
        visuals.slider_trailing_fill = true;
        visuals.handle_shape = egui::style::HandleShape::Rect { aspect_ratio: 0.4 };
        let corner = CornerRadius::same(2);
        // The light under the pointer is `soft::Light`, so nothing changes at once.
        let widgets = &mut visuals.widgets;
        for (state, fill, text, border) in [
            (&mut widgets.noninteractive, PANEL, BONE, LINE),
            (&mut widgets.inactive, RAISED, BONE, RAISED),
            (&mut widgets.hovered, RAISED, BONE, RAISED),
            (&mut widgets.active, RAISED, BONE, RAISED),
            (&mut widgets.open, HOVERED, BONE, HOVERED),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.fg_stroke = Stroke::new(1.0, text);
            state.bg_stroke = Stroke::new(1.0, border);
            state.corner_radius = corner;
        }
    });
}

/// Makes fields and buttons on the band a little lighter than it.
pub fn on_band(ui: &mut egui::Ui) {
    shades(ui, 0.12);
}

/// Menus on the title bar show a background only when they are used.
pub fn on_bar(ui: &mut egui::Ui) {
    shades(ui, 0.0);
}

fn shades(ui: &mut egui::Ui, part: f32) {
    let widgets = &mut ui.visuals_mut().widgets;
    for state in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        // See-through, because what is behind them changes.
        let fill = BONE.gamma_multiply(part);
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
    }
}

/// One pale ink on the band; the blade is the brightest and only the portal has a
/// colour.
pub fn ink(ink: Ink) -> Color32 {
    match ink {
        Ink::Blade => Color32::WHITE,
        Ink::Digit => PORTAL.lerp_to_gamma(Color32::WHITE, 0.4),
        Ink::Body => BONE,
        Ink::Cape => BAND.lerp_to_gamma(BONE, 0.7),
        Ink::Rim => PORTAL,
        Ink::Swirl => BAND.lerp_to_gamma(PORTAL, 0.65),
    }
}

pub fn verdict(verdict: Verdict) -> Color32 {
    match verdict {
        Verdict::Pass => PASS,
        Verdict::Fail => CAPE,
        Verdict::Inconclusive => UNCLEAR,
    }
}

pub fn verdict_word(text: &Text, verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Pass => text.pass,
        Verdict::Fail => text.fail,
        Verdict::Inconclusive => text.inconclusive,
    }
}

/// A dialog in front of the window.
pub fn dialog(ctx: &egui::Context, name: &str) -> egui::Modal {
    let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(20);
    egui::Modal::new(egui::Id::unique(name)).frame(frame)
}

/// A label of a fixed width, so that the fields after it form a column.
pub fn column_label(
    ui: &mut egui::Ui,
    width: f32,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    let size = egui::vec2(width, ui.spacing().interact_size.y);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_width(width);
        ui.add(egui::Label::new(text).truncate())
    })
    .inner
}

pub fn hint(text: &str) -> RichText {
    RichText::new(text).color(ASH)
}

/// The main action of a view.
pub fn strong_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).color(INK)).fill(PORTAL)
}

/// The main action on the band.
pub fn band_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).size(16.0).color(INK))
        .fill(PORTAL)
        .min_size(egui::vec2(0.0, 36.0))
}

/// One of several views to choose from.
pub fn tab(ui: &mut egui::Ui, chosen: bool, label: &str) -> egui::Response {
    let color = if chosen { BONE } else { ASH };
    let words = RichText::new(label).size(15.0).color(color);
    let response = ui.add(egui::Button::new(words).frame(false));
    if response.has_focus() {
        let line = response.rect.with_min_y(response.rect.bottom() - 3.0);
        ui.painter().rect_filled(line, 0, PORTAL);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, label));
    response
}
