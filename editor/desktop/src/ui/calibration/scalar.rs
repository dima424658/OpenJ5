use super::labels;
use super::table;
use crate::ui::style::{self, ACCENT, SELECTED_CELL};
use crate::ui::theme;
use eframe::egui::{self, Ui};
use janvar_editor::firmware::{Image, Parameter};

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

pub fn fan_details(ui: &mut Ui, image: &Image, parameter: Parameter) -> Option<Parameter> {
    let spec = parameter.spec();
    ui.add_space(style::GAP_SECTION);
    ui.label(theme::caption(format!(
        "Температура охлаждающей жидкости · диапазон {} … {} {} · шаг {}",
        spec.min, spec.max, spec.unit, spec.step
    )));
    let other = if parameter == Parameter::FanOn {
        Parameter::FanOff
    } else {
        Parameter::FanOn
    };
    let label = format!(
        "{}    {} °C",
        labels::parameter_title(other),
        labels::format_value(other, crate::ui::current(image, other, 0))
    );
    if crate::ui::current(image, Parameter::FanOn, 0)
        <= crate::ui::current(image, Parameter::FanOff, 0)
    {
        ui.colored_label(
            ACCENT,
            "Порог включения ниже порога выключения или равен ему.",
        );
    }
    ui.button(label).clicked().then_some(other)
}
