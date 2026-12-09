use super::cells::{self, CellRange, Cursor};
use super::curve_plot::{CurveAction, CurvePlot};
use super::labels::{format_table_value, trim_decimal};
use super::point_strip;
use super::surface::Surface;
use super::{inspector, scalar, table};
use crate::ui::theme::{self, ACCENT, SELECTED_CELL};
use eframe::egui::{self, Ui};
use inspector::{CellDetails, ValueAction};
use janvar_editor::firmware::{Image, MapCalibration, MappedError};
use janvar_editor::j5::Entry;
use std::ops::Range;

const INPUT_ID: &str = "mapped calibration value";

pub struct MappedEditor {
    target: Option<(usize, usize)>,
    input: String,
    full_x_range: bool,
    full_y_range: bool,
}

impl Default for MappedEditor {
    fn default() -> Self {
        Self {
            target: None,
            input: String::new(),
            full_x_range: true,
            full_y_range: true,
        }
    }
}

impl MappedEditor {
    pub fn reset(&mut self) {
        self.target = None;
    }

    pub fn start_input(&mut self, context: &egui::Context, entry: usize, cell: usize) {
        self.target = Some((entry, cell));
        self.input.clear();
        context.memory_mut(|memory| memory.request_focus(egui::Id::unique(INPUT_ID)));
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
        let note = if writable {
            None
        } else if image.can_edit_map() {
            Some("Просмотр. Смещение находится вне области разрешённой записи.")
        } else {
            Some("Просмотр. Для этой версии BIN схема контрольных сумм ещё не проверена.")
        };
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
                self.input = value.to_string();
                inspector::focus_value(ui, egui::Id::unique(INPUT_ID), &self.input);
            }
            return Ok(());
        }
        let mut values: Vec<_> = (0..calibration.count())
            .map(|i| calibration.value(image, i).expect("valid node"))
            .collect();
        let columns = calibration.shape()[0];
        let (min, max) = theme::value_range(&values);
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
            ) {
                selection.apply(cursor, false);
            }
            return Ok(());
        }

        if calibration.shape().len() == 1 {
            let coordinates: Option<Vec<_>> = (0..columns)
                .map(|index| entry.axis_value(image, 0, index))
                .collect();
            let physical = coordinates.filter(|axis| {
                axis.iter().all(|value| value.is_finite())
                    && axis.windows(2).all(|pair| pair[0] < pair[1])
            });
            let x_label = if physical.is_some() {
                entry.axis_label(0).unwrap_or("Ось X")
            } else {
                "Номер узла"
            };
            let x_is_physical = physical.is_some();
            let x = physical.unwrap_or_else(|| (1..=columns).map(|i| i as f64).collect());
            if show_graph && values.len() >= 2 {
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(values.len() > 2, |ui| {
                        ui.checkbox(&mut self.full_x_range, "Полная шкала X")
                            .on_hover_text(
                                "Показывает всю кривую. Снимите флажок, чтобы приблизить выбранную точку.",
                            );
                    });
                    ui.checkbox(&mut self.full_y_range, "Полная шкала Y");
                });
                let visible = visible_curve_nodes(columns, cursor.index, self.full_x_range);
                let bounds = if self.full_y_range || min == max {
                    calibration.value_bounds()
                } else {
                    let padding = (max - min) * 0.06;
                    (min - padding, max + padding)
                };
                let plot = CurvePlot {
                    x: &x[visible.clone()],
                    y: &values[visible.clone()],
                    labels: [x_label, unit],
                    bounds,
                };
                let action = ui
                    .push_id((entry.offset, cursor.index), |ui| {
                        plot.show(
                            ui,
                            cursor.index - visible.start,
                            writable.then(|| calibration.value_bounds()),
                        )
                    })
                    .inner;
                match action {
                    Some(CurveAction::Select(index)) => cursor.select(visible.start + index, false),
                    Some(CurveAction::SetValue(value)) => {
                        calibration
                            .set(image, cursor.index, value)
                            .map_err(|error| error.to_string())?;
                        values[cursor.index] =
                            calibration.value(image, cursor.index).expect("valid node");
                        self.input = values[cursor.index].to_string();
                        ui.ctx().request_repaint();
                    }
                    None => {}
                }
            } else if show_graph {
                ui.label(theme::caption(x_label));
            }
            let coordinates = x.iter().map(|&coordinate| {
                let coordinate = format_table_value(coordinate);
                if !x_is_physical {
                    format!("#{coordinate}")
                } else if x_label.starts_with("Температур") {
                    format!("{coordinate} °C")
                } else {
                    coordinate
                }
            });
            let range = if show_graph {
                Some(CellRange::single(cursor.index))
            } else {
                cursor.range
            };
            if let Some(selection) = point_strip::show(
                ui,
                entry.offset,
                coordinates,
                &values,
                cursor.index,
                range,
                !show_graph,
            ) {
                let extend = !show_graph && ui.input(|input| input.modifiers.shift);
                if let Some(index) = selection.apply(cursor, extend)
                    && writable
                {
                    self.target = Some((entry.offset, index));
                    self.input = values[index].to_string();
                    inspector::focus_value(ui, egui::Id::unique(INPUT_ID), &self.input);
                }
            }
            if !show_graph {
                ui.add_space(6.0);
                table::value_legend(ui, [format_table_value(min), format_table_value(max)], unit);
            }
            return Ok(());
        }
        let x_labels: Vec<_> = (0..columns)
            .map(|index| axis_coordinate(entry, image, 0, index))
            .collect();
        let y_labels: Vec<_> = (0..rows)
            .map(|index| axis_coordinate(entry, image, 1, index))
            .collect();
        let values_text: Vec<_> = values.iter().copied().map(format_table_value).collect();
        let row_header_width = table::axis_width(
            ui,
            std::iter::once("Y / X").chain(y_labels.iter().map(String::as_str)),
        )
        .max(49.0);
        let fit_width = (ui.available_width() - row_header_width) / columns as f32;
        let column_width =
            table::axis_width(ui, x_labels.iter().chain(&values_text).map(String::as_str))
                .max(fit_width);
        let axes = cursor.range.map(|range| range.axes(columns));
        let range = cursor.range;
        let selected = cursor.index;
        let reveal_selected = cells::selection_moved(ui, entry.offset, selected);
        let captions = axis_captions();
        table::axis_captions(ui, captions.each_ref().map(|label| label.as_deref()));
        egui::ScrollArea::both()
            .id_salt(entry.offset)
            .max_height((ui.available_height() - 38.0).max(0.0))
            .show(ui, |ui| {
                let mut drag = cells::GridDrag::new(ui);
                egui::Grid::new("mapped values")
                    .spacing([0.0, 0.0])
                    .show(ui, |ui| {
                        table::axis_cell(ui, "Y / X", false, row_header_width);
                        for (column, label) in x_labels.iter().enumerate() {
                            let active = axes.as_ref().is_some_and(|[x, _]| x.contains(&column));
                            table::axis_cell(ui, label, active, column_width);
                        }
                        ui.end_row();
                        for (row, label) in y_labels.iter().enumerate() {
                            let active = axes.as_ref().is_some_and(|[_, y]| y.contains(&row));
                            table::axis_cell(ui, label, active, row_header_width);
                            for (column, x_label) in x_labels.iter().enumerate() {
                                let index = row * columns + column;
                                let value = values[index];
                                let active =
                                    range.is_some_and(|range| range.contains(index, columns));
                                let fill = if active {
                                    SELECTED_CELL
                                } else {
                                    theme::heat(theme::normalize(value, min, max))
                                };
                                let value_text = &values_text[index];
                                let response = table::grid_value_cell(
                                    ui,
                                    value_text,
                                    fill,
                                    column_width,
                                    25.0,
                                )
                                .on_hover_text(value.to_string());
                                drag.track(index, &response);
                                let current = index == selected;
                                let activated = cells::grid_cell(
                                    &response,
                                    current,
                                    active || current,
                                    current && reveal_selected,
                                    || {
                                        format!("X {x_label}, Y {label}, {value_text} {unit}")
                                            .trim_end()
                                            .to_owned()
                                    },
                                );
                                table::paint_grid_focus(
                                    ui.painter(),
                                    &response,
                                    current,
                                    axes.as_ref().is_some_and(|[x, y]| {
                                        x.contains(&column) || y.contains(&row)
                                    }),
                                );
                                if activated {
                                    let extend = ui.input(|input| input.modifiers.shift);
                                    cursor.select(index, extend);
                                    if response.double_clicked() && !extend && writable {
                                        self.target = Some((entry.offset, index));
                                        self.input = value.to_string();
                                        inspector::focus_value(
                                            ui,
                                            egui::Id::unique(INPUT_ID),
                                            &self.input,
                                        );
                                    }
                                }
                            }
                            ui.end_row();
                        }
                    });
                if let Some(selection) = drag.finish(ui, *cursor) {
                    selection.apply(cursor, false);
                }
            });
        ui.add_space(6.0);
        table::value_legend(ui, [format_table_value(min), format_table_value(max)], unit);
        Ok(())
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

fn visible_curve_nodes(count: usize, selected: usize, full_scale: bool) -> Range<usize> {
    if full_scale {
        return 0..count;
    }
    let width = count.div_ceil(2).max(2);
    let start = selected.saturating_sub(width / 2).min(count - width);
    start..start + width
}

pub fn format_value(value: f64) -> String {
    let number = format!("{value:.6}");
    trim_decimal(&number).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoomed_curve_keeps_the_selected_node_visible_at_both_ends() {
        assert_eq!(visible_curve_nodes(39, 25, true), 0..39);
        assert_eq!(visible_curve_nodes(39, 0, false), 0..20);
        assert_eq!(visible_curve_nodes(39, 15, false), 5..25);
        assert_eq!(visible_curve_nodes(39, 38, false), 19..39);
        assert_eq!(visible_curve_nodes(2, 1, false), 0..2);
    }

    #[test]
    fn mapped_cells_have_equal_width_for_different_number_lengths() {
        let context = egui::Context::default();
        context
            .run_ui(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let widths =
                            [0.0, 0.6015625, -0.0001, 65_535.0, -123_456.75].map(|value| {
                                table::grid_value_cell(
                                    ui,
                                    &format_table_value(value),
                                    theme::BG,
                                    64.0,
                                    25.0,
                                )
                                .rect
                                .width()
                            });
                        assert_eq!(widths, [64.0; 5]);
                    });
                });
            })
            .drop_without_applying_deltas();
    }

    #[test]
    fn mapped_table_places_axis_values_in_the_header_row_and_column() {
        use crate::demo;

        let context = egui::Context::default();
        let mut image = Image::new(demo::SAMPLE.to_vec()).unwrap();
        let (catalog, _) = demo::reference(image.profile()).unwrap();
        let entry = catalog
            .entries()
            .iter()
            .find(|entry| entry.address == Some(0x83BA))
            .unwrap();
        let x = format_table_value(entry.axis_value(&image, 0, 0).unwrap());
        let y = format_table_value(entry.axis_value(&image, 1, 0).unwrap());
        let mut editor = MappedEditor::default();
        let mut cursor = Cursor::default();
        let mut output = context.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                editor
                    .show(ui, &mut image, entry, &mut cursor, false, None)
                    .unwrap();
            });
        });
        output.textures_delta.clear();
        let position = |label: &str| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.pos + text.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap()
        };
        let corner = position("Y / X");
        let x = position(&x);
        let y = position(&y);
        assert!(x.x > corner.x);
        assert!((x.y - corner.y).abs() < 1.0);
        assert!((y.x - corner.x).abs() < 1.0);
        assert!(y.y > corner.y);
        let cells: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.rect.center().y == y.y
                        && rect.rect.center().x > corner.x
                        && rect.rect.height() == 23.0
                        && rect.stroke == egui::Stroke::NONE =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .collect();
        assert_eq!(cells.len(), entry.shape[0]);
        assert!(
            cells
                .windows(2)
                .all(|pair| { (pair[1].left() - pair[0].right() - 2.0).abs() < 0.1 })
        );
    }
}
