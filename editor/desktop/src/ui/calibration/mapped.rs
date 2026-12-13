use super::cells::Cursor;
use super::curve::{Curve, Scale};
use super::labels::{format_table_value, trim_decimal};
use super::surface::Surface;
use super::{inspector, scalar, table};
use crate::ui::style::ACCENT;
use eframe::egui::{self, Ui};
use inspector::{CellDetails, ValueAction};
use janvar_editor::ctm::Entry;
use janvar_editor::firmware::{Image, MapCalibration, MappedError};

pub(in crate::ui) const INPUT_ID: &str = "mapped calibration value";

#[derive(Default)]
pub struct MappedEditor {
    target: Option<(usize, usize)>,
    input: String,
    curve_scale: Scale,
}

impl MappedEditor {
    #[cfg(test)]
    pub(in crate::ui) fn test_input(&self) -> &str {
        &self.input
    }

    pub fn reset(&mut self) {
        self.target = None;
    }

    pub fn start_input(&mut self, context: &egui::Context, entry: usize, cell: usize) {
        self.target = Some((entry, cell));
        self.input.clear();
        context.memory_mut(|memory| memory.request_focus(egui::Id::unique(INPUT_ID)));
    }

    fn focus_cell(&mut self, ui: &Ui, target: (usize, usize), value: f64) {
        self.target = Some(target);
        self.input = value.to_string();
        inspector::focus_value(ui, egui::Id::unique(INPUT_ID), &self.input);
    }

    pub fn show_value(
        &mut self,
        ui: &mut Ui,
        image: &mut Image,
        entry: &Entry,
        selected: usize,
        batch_input: &mut String,
    ) -> Result<(), String> {
        let Ok(calibration) = entry.numeric(image) else {
            return Ok(());
        };
        let selected = selected.min(calibration.count() - 1);
        let writable = calibration.writable(image);
        let unit = value_unit(entry, &calibration);
        let current = calibration.value(image, selected).expect("valid node");
        let target = (entry.offset, selected);
        if self.target != Some(target) {
            self.input = current.to_string();
            self.target = Some(target);
        }
        let saved = calibration
            .saved_value(image, selected)
            .expect("valid saved node");
        let note =
            (!writable).then_some("Просмотр. Смещение находится вне области разрешённой записи.");
        let action = inspector::show(
            ui,
            CellDetails {
                id: egui::Id::unique(INPUT_ID),
                dimensions: calibration.shape().len(),
                unit,
                location: match *calibration.shape() {
                    [columns] => Some(format!(
                        "X {}",
                        axis_coordinate(entry, image, 0, selected % columns)
                    )),
                    [columns, _] => Some(format!(
                        "X {} · Y {}",
                        axis_coordinate(entry, image, 0, selected % columns),
                        axis_coordinate(entry, image, 1, selected / columns),
                    )),
                    _ => None,
                },
                value: current.to_string(),
                saved: (saved != current).then(|| saved.to_string()),
                step: calibration.step(),
                writable,
                note,
            },
            &mut self.input,
            batch_input,
        );
        let Some(action) = action else {
            return Ok(());
        };
        match action {
            ValueAction::Apply => {
                calibration.set(image, selected, crate::ui::parse_value(&self.input)?)
            }
            ValueAction::Nudge(delta) => calibration.set(image, selected, current + delta),
            ValueAction::Restore => calibration.set(image, selected, saved),
            ValueAction::Batch(operation) => {
                calibration.apply_batch(image, operation, crate::ui::parse_value(batch_input)?)
            }
        }
        .map_err(|error| error.to_string())?;
        self.input = calibration
            .value(image, selected)
            .expect("valid node")
            .to_string();
        Ok(())
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        image: &mut Image,
        entry: &Entry,
        cursor: &mut Cursor,
        show_graph: bool,
        surface: Option<&mut Surface>,
    ) -> Result<(), String> {
        let calibration = match entry.numeric(image) {
            Ok(calibration) => calibration,
            Err(MappedError::AddressNotFound) => {
                ui.colored_label(ACCENT, "Адрес не найден");
                ui.label("Выбранная калибровка не может быть отображена. Возможно, она отсутствует в этом ПО или формат прошивки нестандартный.");
                return Ok(());
            }
            Err(error) => {
                ui.colored_label(ACCENT, error.to_string());
                return Ok(());
            }
        };
        cursor.index = (cursor.index).min(calibration.count() - 1);
        let writable = calibration.writable(image);
        let unit = value_unit(entry, &calibration);
        if calibration.shape().is_empty() {
            let value = calibration.value(image, 0).expect("scalar value");
            let cell = scalar::show(ui, value, unit, cursor.range.is_some());
            if cell.clicked() {
                cursor.select(0, false);
            }
            if cell.double_clicked() && writable {
                self.focus_cell(ui, (entry.offset, 0), value);
            }
            return Ok(());
        }
        let mut values: Vec<_> = (0..calibration.count())
            .map(|i| calibration.value(image, i).expect("valid node"))
            .collect();
        let columns = calibration.shape()[0];
        let rows = calibration.shape().get(1).copied().unwrap_or(1);
        let axis_captions = || {
            [0, 1].map(|axis| {
                entry
                    .axis_label(axis)
                    .map(|label| label.split_whitespace().collect::<Vec<_>>().join(" "))
            })
        };
        if let Some(surface) = surface
            && let [_, _] = *calibration.shape()
        {
            let [x, y] = axis_captions();
            if let Some(selection) = surface.show_values(
                ui,
                [columns, rows],
                &values,
                cursor.index,
                [x.as_deref().unwrap_or(""), y.as_deref().unwrap_or(""), unit],
            ) && let Some(index) = selection.apply(cursor, false)
                && writable
            {
                self.focus_cell(ui, (entry.offset, index), values[index]);
            }
            return Ok(());
        }

        let selection = if calibration.shape().len() == 1 {
            let physical = entry.axis_values(image, 0);
            if physical.is_none()
                && let Some(tag) = entry.tags.first().filter(|tag| tag.starts_with('!'))
            {
                ui.label(format!("Координаты оси X по тегу {tag} недоступны."));
            }
            let axis_label = entry.axis_label(0).unwrap_or("Ось X");
            let coordinates = (0..columns)
                .map(|index| match physical.as_ref() {
                    Some(axis) if axis_label.starts_with("Температур") => {
                        format!("{} °C", format_table_value(axis[index]))
                    }
                    Some(axis) => format_table_value(axis[index]),
                    None => format!("#{}", index + 1),
                })
                .collect();
            // The DLL can leave a zero in the last slot of a quantized RPM axis.
            // Keep every physical coordinate in the point strip even when the plot uses node indices.
            let (x, x_label) = match physical {
                Some(axis) if axis.windows(2).all(|pair| pair[0] < pair[1]) => (axis, axis_label),
                _ => ((1..=columns).map(|i| i as f64).collect(), "Номер узла"),
            };
            let curve = Curve {
                entry_offset: entry.offset,
                x: &x,
                values: &mut values,
                coordinates,
                labels: [x_label, unit],
                limits: calibration.value_bounds(),
                writable,
            };
            curve.show(
                ui,
                *cursor,
                show_graph.then_some(&mut self.curve_scale),
                |index, value| {
                    calibration
                        .set(image, index, value)
                        .map_err(|error| error.to_string())?;
                    let value = calibration.value(image, index).expect("valid node");
                    self.input = value.to_string();
                    Ok(value)
                },
            )?
        } else {
            let captions = axis_captions();
            table::Grid {
                entry_offset: entry.offset,
                x: axis_coordinates(entry, image, 0, columns),
                y: axis_coordinates(entry, image, 1, rows),
                captions: captions.each_ref().map(|label| label.as_deref()),
                values: &values,
                unit,
            }
            .show(ui, *cursor, format_table_value, |index| table::CellInfo {
                changed: calibration.saved_value(image, index) != Some(values[index]),
                tooltip: values[index].to_string(),
            })
        };
        if let Some(selection) = selection {
            let extend = !show_graph && ui.input(|input| input.modifiers.shift);
            if let Some(index) = selection.apply(cursor, extend)
                && writable
            {
                self.focus_cell(ui, (entry.offset, index), values[index]);
            }
        }
        Ok(())
    }
}

fn axis_coordinates(entry: &Entry, image: &Image, axis: usize, count: usize) -> Vec<String> {
    match entry.axis_values(image, axis) {
        Some(values) => values.into_iter().map(format_table_value).collect(),
        None => (1..=count).map(|index| format!("#{index}")).collect(),
    }
}

fn axis_coordinate(entry: &Entry, image: &Image, axis: usize, index: usize) -> String {
    entry
        .axis_value(image, axis, index)
        .filter(|value| value.is_finite())
        .map_or_else(|| format!("#{}", index + 1), format_table_value)
}

fn value_unit<'a>(entry: &'a Entry, calibration: &MapCalibration) -> &'a str {
    if calibration.uses_physical_units() {
        &entry.units
    } else {
        ""
    }
}

pub fn format_value(value: f64) -> String {
    let number = format!("{value:.6}");
    trim_decimal(&number).to_owned()
}

#[cfg(test)]
#[path = "tests/mapped.rs"]
mod tests;
