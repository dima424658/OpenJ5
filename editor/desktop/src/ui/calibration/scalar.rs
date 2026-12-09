use super::table;
use crate::ui::style::{self, SELECTED_CELL};
use crate::ui::theme;
use eframe::egui::{self, Ui};

pub fn show(ui: &mut Ui, value: f64, unit: &str, selected: bool) -> egui::Response {
    let fill = if selected {
        SELECTED_CELL
    } else {
        theme::heat(0.5)
    };
    let response = table::number_cell(ui, value, fill, style::table::SCALAR_WIDTH);
    if !unit.is_empty() {
        ui.label(theme::caption(unit));
    }
    response
}
