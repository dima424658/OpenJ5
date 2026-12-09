use super::batch;
use super::labels;
use super::table;
use super::theme::{self, MUTED};
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{self, Id, RichText, Ui};
use janvar_editor::firmware::{Batch, Image, Parameter, TableCell, idle_temperature};
use janvar_editor::j5::Entry;

pub const INPUT_ID: &str = "calibration value";

pub fn focus_value(ui: &Ui, id: Id, value: &str) {
    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    let all = CCursorRange::two(CCursor::new(0), CCursor::new(value.chars().count()));
    state.cursor.set_char_range(Some(all));
    state.store(ui.ctx(), id);
    ui.memory_mut(|memory| memory.request_focus(id));
}

pub enum ValueAction {
    Apply,
    Nudge(f64),
    Restore,
    Batch(Batch),
}

pub struct CellDetails<'a> {
    pub id: Id,
    pub dimensions: usize,
    pub unit: &'a str,
    pub location: Option<String>,
    pub value: String,
    pub saved: Option<String>,
    pub address: usize,
    pub bytes: &'a [u8],
    pub step: f64,
    pub writable: bool,
    pub note: Option<&'a str>,
}

pub fn show_known(
    ui: &mut Ui,
    image: &Image,
    entry: &Entry,
    index: usize,
    input: &mut String,
    batch_input: &mut String,
) -> Option<ValueAction> {
    let parameter = entry.parameter()?;
    let spec = parameter.spec();
    let info = super::reading(image, parameter, index);
    show(
        ui,
        CellDetails {
            id: Id::unique(INPUT_ID),
            dimensions: spec.shape.len(),
            unit: spec.unit,
            location: location(image, parameter, index),
            value: labels::format_value(parameter, info.value),
            saved: (info.saved_raw != info.raw)
                .then(|| labels::format_value(parameter, info.saved_value)),
            address: info.address,
            bytes: std::slice::from_ref(&info.raw),
            step: spec.step,
            writable: parameter.writable(),
            note: Some(labels::parameter_description(parameter)),
        },
        input,
        batch_input,
    )
}

pub fn show(
    ui: &mut Ui,
    cell: CellDetails<'_>,
    input: &mut String,
    batch_input: &mut String,
) -> Option<ValueAction> {
    let mut action = None;
    let value_label = ui.label(theme::caption(match cell.dimensions {
        0 => "Значение",
        1 => "Выбранный узел",
        _ => "Выбранная ячейка",
    }));
    if let Some(location) = cell.location {
        ui.label(RichText::new(location).strong());
    }
    ui.horizontal_wrapped(|ui| {
        if cell.writable {
            if super::cancel_number_input(ui, cell.id) {
                *input = cell.value.clone();
            }
            let edit = ui
                .add(
                    egui::TextEdit::singleline(input)
                        .id(cell.id)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(100.0),
                )
                .labelled_by(value_label.id);
            if edit.lost_focus() && ui.input(|state| state.key_pressed(egui::Key::Enter)) {
                action = Some(ValueAction::Apply);
            }
        } else {
            ui.label(RichText::new(cell.value).monospace().strong());
        }
        if !cell.unit.is_empty() {
            ui.label(theme::caption(cell.unit));
        }
    });
    if cell.writable {
        ui.horizontal_wrapped(|ui| {
            if ui.add(theme::primary("Применить")).clicked() {
                action = Some(ValueAction::Apply);
            }
            for (symbol, label, step) in [
                ("−", "Уменьшить значение", -cell.step),
                ("+", "Увеличить значение", cell.step),
            ] {
                let button = ui.small_button(symbol).on_hover_text(label);
                button.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, button.enabled(), label)
                });
                if button.clicked() {
                    action = Some(ValueAction::Nudge(step));
                }
            }
        });
        if cell.dimensions > 0
            && let Some(operation) = batch::show(ui, batch_input, cell.unit)
        {
            action = Some(ValueAction::Batch(operation));
        }
    }
    ui.add_space(4.0);
    property(ui, "Адрес", format!("0x{:04X}", cell.address));
    match cell.bytes {
        [byte] => property(ui, "Байт", format!("0x{byte:02X}")),
        bytes => property(
            ui,
            "Байты",
            bytes
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<Vec<_>>()
                .join(" "),
        ),
    }
    if let Some(saved) = cell.saved {
        property(ui, "Сохранено", format!("{saved} {}", cell.unit).trim_end());
        if cell.writable && ui.small_button("Вернуть сохранённое").clicked() {
            action = Some(ValueAction::Restore);
        }
    }
    if let Some(note) = cell.note.filter(|note| !note.is_empty()) {
        ui.separator();
        ui.label(RichText::new(note).size(13.0).color(MUTED));
    }
    action
}

fn property(ui: &mut Ui, name: &str, value: impl Into<String>) {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 18.0;
        ui.horizontal(|ui| {
            ui.label(theme::caption(name));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(value).monospace().size(12.0)).truncate());
            });
        });
    });
}

pub fn location(image: &Image, parameter: Parameter, index: usize) -> Option<String> {
    match parameter {
        Parameter::Idle => idle_temperature(index).map(|temperature| format!("{temperature} °C")),
        Parameter::Ignition | Parameter::AirCharge => {
            let cell = TableCell::from_index(index, parameter)?;
            let label = table::axis_label(image, parameter, cell.row());
            let axis = if parameter == Parameter::Ignition {
                format!("{label} мг/цикл")
            } else {
                format!("строка {label}")
            };
            Some(format!("{} об/мин · {axis}", image.rpm(cell.column())?))
        }
        _ => None,
    }
}
