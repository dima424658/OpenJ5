use super::cells::{self, Cursor};
use super::labels;
use crate::ui::Selection;
use crate::ui::theme::{self, BG, CARD, LINE, MUTED, PANEL, SELECTED_CELL, TEXT};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use janvar_editor::firmware::{Image, Parameter, TableCell};

pub fn number_cell(ui: &mut Ui, value: f64, fill: Color32, width: f32) -> egui::Response {
    let text = RichText::new(labels::format_table_value(value))
        .monospace()
        .color(BG);
    ui.add_sized([width, 25.0], egui::Button::new(text).fill(fill).truncate())
        .on_hover_text(value.to_string())
}

pub fn axis_cell(ui: &mut Ui, label: &str, active: bool, width: f32) {
    let (slot, _) = ui.allocate_exact_size(vec2(width, 25.0), Sense::hover());
    paint_axis(ui.painter(), slot, label, active);
}

pub fn grid_value_cell(
    ui: &mut Ui,
    label: &str,
    fill: Color32,
    width: f32,
    height: f32,
) -> egui::Response {
    let (slot, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    paint_cell(ui.painter(), slot, label, fill, BG);
    response
}

pub(super) fn paint_axis(painter: &Painter, slot: Rect, label: &str, active: bool) {
    paint_cell(
        painter,
        slot,
        label,
        if active { LINE } else { PANEL },
        if active { SELECTED_CELL } else { MUTED },
    );
}

pub(super) fn paint_cell(
    painter: &Painter,
    slot: Rect,
    label: &str,
    fill: Color32,
    color: Color32,
) {
    painter.rect_filled(slot.shrink(1.0), 2, fill);
    painter.text(
        slot.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::monospace(12.0),
        color,
    );
}

pub fn paint_grid_focus(painter: &Painter, response: &egui::Response, current: bool, axis: bool) {
    let focused = current || response.has_focus();
    if focused || response.hovered() {
        painter.rect_stroke(
            response.rect.shrink(0.5),
            2,
            Stroke::new(2.0_f32, if focused { TEXT } else { BG }),
            StrokeKind::Inside,
        );
    } else if axis {
        painter.rect_stroke(
            response.rect.shrink(1.0),
            2,
            Stroke::new(1.0_f32, LINE),
            StrokeKind::Inside,
        );
    }
}

pub fn axis_width<'a>(ui: &Ui, labels: impl IntoIterator<Item = &'a str>) -> f32 {
    let font = FontId::monospace(12.0);
    let padding = 2.0 * ui.spacing().button_padding.x;
    labels
        .into_iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap(label.to_owned(), font.clone(), MUTED)
                .size()
                .x
                + padding
        })
        .fold(41.0, f32::max)
        .ceil()
}

pub fn axis_captions(ui: &mut Ui, [x, y]: [Option<&str>; 2]) {
    if x.is_none() && y.is_none() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if let Some(x) = x {
            ui.label(theme::caption(x));
        }
        if x.is_some() && y.is_some() {
            ui.separator();
        }
        if let Some(y) = y {
            ui.label(theme::caption(y));
        }
    });
    ui.add_space(4.0);
}

pub fn axis_label(image: &Image, parameter: Parameter, row: usize) -> String {
    if parameter == Parameter::Ignition {
        image
            .load_axis(row)
            .map_or_else(|| format!("#{}", row + 1), |load| load.to_string())
    } else {
        (row + 1).to_string()
    }
}

pub fn show(ui: &mut Ui, image: &Image, parameter: Parameter, cursor: Cursor) -> Option<Selection> {
    let values: Vec<_> = (0..parameter.count())
        .map(|index| crate::ui::current(image, parameter, index))
        .collect();
    let (min, max) = theme::value_range(&values);
    let [cols, rows] = parameter.spec().shape else {
        return None;
    };
    let (cols, rows) = (*cols, *rows);
    let axes = cursor.range.map(|range| range.axes(cols));
    axis_captions(
        ui,
        [
            Some("об/мин из BIN"),
            Some(if parameter == Parameter::Ignition {
                "мг/цикл"
            } else {
                "индекс"
            }),
        ],
    );

    let mut selection = None;
    let reveal_selected = cells::selection_moved(ui, parameter.spec().address, cursor.index);
    egui::ScrollArea::both()
        .id_salt(parameter.spec().address)
        .auto_shrink([true, true])
        .max_height((ui.available_height() - 55.0).max(120.0))
        .show(ui, |ui| {
            let mut drag = cells::GridDrag::new(ui);
            let axis = 49.0;
            let cell = ((ui.available_width() - axis) / cols as f32).max(41.0);
            let row_height = ((ui.available_height() - 28.0) / (rows + 1) as f32).clamp(24.0, 31.0);
            let (rect, painter) = ui.allocate_painter(
                vec2(axis + cell * cols as f32, row_height * (rows + 1) as f32),
                Sense::hover(),
            );
            let origin = rect.rect.min;
            painter.rect_filled(rect.rect, 5, CARD);
            paint_axis(
                &painter,
                Rect::from_min_size(origin, vec2(axis, row_height)),
                "Y / X",
                false,
            );
            for column in 0..cols {
                let left = origin.x + axis + column as f32 * cell;
                paint_axis(
                    &painter,
                    Rect::from_min_size(pos2(left, origin.y), vec2(cell, row_height)),
                    &image.rpm(column).expect("RPM column").to_string(),
                    axes.as_ref().is_some_and(|[x, _]| x.contains(&column)),
                );
            }
            for row in 0..rows {
                let top = origin.y + (row + 1) as f32 * row_height;
                paint_axis(
                    &painter,
                    Rect::from_min_size(pos2(origin.x, top), vec2(axis, row_height)),
                    &axis_label(image, parameter, row),
                    axes.as_ref().is_some_and(|[_, y]| y.contains(&row)),
                );
                for column in 0..cols {
                    let index = TableCell::new(column, row, parameter)
                        .expect("visible cell")
                        .index();
                    let left = origin.x + axis + column as f32 * cell;
                    let slot = Rect::from_min_size(pos2(left, top), vec2(cell, row_height));
                    let response =
                        ui.interact(slot, ui.scope_id().with(index), Sense::click_and_drag());
                    drag.track(index, &response);
                    let active = cursor
                        .range
                        .is_some_and(|range| range.contains(index, cols));
                    let fill = if active {
                        SELECTED_CELL
                    } else {
                        theme::heat(theme::normalize(values[index], min, max))
                    };
                    let rpm = image.rpm(column).expect("RPM column");
                    let load = axis_label(image, parameter, row);
                    let value = labels::format_value(parameter, values[index]);
                    paint_cell(&painter, slot, &value, fill, BG);
                    let current = index == cursor.index;
                    let activated = cells::grid_cell(
                        &response,
                        current,
                        active || current,
                        current && reveal_selected,
                        || {
                            format!(
                                "{rpm} об/мин, {load} мг/цикл, {value} {}",
                                parameter.spec().unit
                            )
                        },
                    );
                    paint_grid_focus(
                        &painter,
                        &response,
                        current,
                        axes.as_ref()
                            .is_some_and(|[x, y]| x.contains(&column) || y.contains(&row)),
                    );
                    let info = crate::ui::reading(image, parameter, index);
                    if info.raw != info.saved_raw {
                        painter.circle_filled(slot.right_top() + vec2(-5.0, 5.0), 2.2, BG);
                    }
                    let double_click = response.double_clicked();
                    if activated || double_click {
                        selection = Some(Selection::Cell {
                            index,
                            edit: double_click,
                        });
                    }
                    response.on_hover_text(format!("0x{:04X} · {:02X}", info.address, info.raw));
                }
            }
            selection = drag.finish(ui, cursor).or(selection);
        });

    ui.add_space(6.0);
    legend(ui, parameter, min, max);
    selection
}

pub fn legend(ui: &mut Ui, parameter: Parameter, min: f64, max: f64) {
    value_legend(
        ui,
        [
            labels::format_value(parameter, min),
            labels::format_value(parameter, max),
        ],
        parameter.spec().unit,
    );
}

pub fn value_legend(ui: &mut Ui, [min, max]: [String; 2], unit: &str) {
    ui.horizontal(|ui| {
        ui.label(theme::caption(min));
        let (response, painter) = ui.allocate_painter(vec2(124.0, 10.0), Sense::hover());
        for index in 0..32 {
            let left = response.rect.left() + response.rect.width() * index as f32 / 32.0;
            let piece = Rect::from_min_size(
                Pos2::new(left, response.rect.top()),
                vec2(response.rect.width() / 32.0 + 0.1, 10.0),
            );
            painter.rect_filled(piece, 0, theme::heat(index as f32 / 31.0));
        }
        ui.label(theme::caption(format!("{max} {unit}").trim_end()));
    });
}
