use super::style::{self, ACCENT, BG, CARD, LINE, MUTED, PANEL, TEXT};
use eframe::egui::{self, Color32, Frame, Margin, RichText, Stroke, TextStyle, Ui};

pub fn install(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = style::ITEM_SPACING;
    style.spacing.button_padding = style::BUTTON_PADDING;
    style.spacing.interact_size.y = style::CONTROL_HEIGHT;
    style.text_styles.get_mut(&TextStyle::Body).unwrap().size = style::BODY_TEXT;
    let mut visual = egui::Visuals::dark();
    visual.override_text_color = Some(TEXT);
    visual.panel_fill = PANEL;
    visual.window_fill = PANEL;
    visual.window_stroke = Stroke::new(style::BORDER, LINE);
    visual.extreme_bg_color = BG;
    visual.faint_bg_color = CARD;
    visual.selection.bg_fill = style::SELECTION_FILL;
    visual.selection.stroke = Stroke::new(style::BORDER, ACCENT);
    visual.widgets.noninteractive.bg_stroke.color = LINE;
    visual.widgets.noninteractive.fg_stroke.color = MUTED;
    visual.widgets.inactive.weak_bg_fill = CARD;
    visual.widgets.inactive.bg_fill = CARD;
    visual.widgets.inactive.bg_stroke = Stroke::new(style::BORDER, LINE);
    visual.widgets.hovered.weak_bg_fill = style::HOVER_FILL;
    visual.widgets.hovered.bg_fill = visual.widgets.hovered.weak_bg_fill;
    visual.widgets.hovered.bg_stroke = Stroke::new(style::BORDER, MUTED);
    visual.widgets.active.weak_bg_fill = visual.selection.bg_fill;
    visual.widgets.active.bg_fill = visual.selection.bg_fill;
    style.visuals = visual;
    ctx.set_global_style(style);
}

pub fn panel(color: Color32, margins: Margin) -> Frame {
    Frame::new().fill(color).inner_margin(margins)
}

pub fn card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(style::BORDER, LINE))
        .corner_radius(style::PANEL_RADIUS)
        .inner_margin(style::PANEL_MARGIN)
        .show(ui, content);
}

pub fn title(text: impl Into<String>) -> RichText {
    RichText::new(text).size(style::TITLE_TEXT).strong()
}

pub fn caption(text: impl Into<String>) -> RichText {
    RichText::new(text).size(style::CAPTION_TEXT).color(MUTED)
}

pub fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).strong().color(BG))
        .fill(ACCENT)
        .stroke(Stroke::NONE)
}

pub fn value_range(values: &[f64]) -> (f64, f64) {
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    for &value in values {
        min = min.min(value);
        max = max.max(value);
    }
    (min, max)
}

pub fn normalize(value: f64, min: f64, max: f64) -> f32 {
    if min < max {
        ((value - min) / (max - min)) as f32
    } else {
        0.5
    }
}

pub fn heat(t: f32) -> Color32 {
    let colors = style::HEAT_COLORS;
    let position = t.clamp(0.0, 1.0) * (colors.len() - 1) as f32;
    let index = (position.floor() as usize).min(colors.len() - 2);
    let mix = position - index as f32;
    let a = colors[index].to_array();
    let b = colors[index + 1].to_array();
    let blend =
        |channel| egui::lerp(f32::from(a[channel])..=f32::from(b[channel]), mix).round() as u8;
    Color32::from_rgb(blend(0), blend(1), blend(2))
}

pub fn status_dot(ui: &mut Ui, color: Color32) {
    let (response, painter) = ui.allocate_painter(style::STATUS_DOT_SIZE, egui::Sense::hover());
    painter.circle_filled(response.rect.center(), style::STATUS_DOT_RADIUS, color);
}
