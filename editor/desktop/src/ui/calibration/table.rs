use super::cells::{self, Cursor};
use super::labels;
use crate::ui::Selection;
use crate::ui::style::{BG, CARD, LINE, MUTED, PANEL, SELECTED_CELL, TEXT};
use crate::ui::style::{
    BORDER, CAPTION_TEXT, CONTROL_HEIGHT, GAP_COMPACT, GAP_SECTION, PANEL_RADIUS, table as style,
};
use crate::ui::theme;
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use janvar_editor::firmware::{Image, Parameter, TableCell};

pub fn number_cell(ui: &mut Ui, value: f64, fill: Color32, width: f32) -> egui::Response {
    let text = RichText::new(labels::format_table_value(value))
        .monospace()
        .color(BG);
    ui.add_sized(
        [width, CONTROL_HEIGHT],
        egui::Button::new(text).fill(fill).truncate(),
    )
    .on_hover_text(value.to_string())
}

pub fn axis_cell(ui: &mut Ui, label: &str, active: bool, width: f32) {
    let (slot, _) = ui.allocate_exact_size(vec2(width, CONTROL_HEIGHT), Sense::hover());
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
    painter.rect_filled(slot.shrink(style::CELL_INSET), style::CELL_RADIUS, fill);
    painter.text(
        slot.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::monospace(CAPTION_TEXT),
        color,
    );
}

pub(super) fn grid_cell(
    painter: &Painter,
    response: &egui::Response,
    current: bool,
    in_range: bool,
    reveal_selected: bool,
    on_selected_axis: bool,
    label: impl Fn() -> String,
) -> bool {
    let activated = cells::grid_cell(
        response,
        current,
        in_range || current,
        current && reveal_selected,
        label,
    );
    paint_grid_focus(painter, response, current, on_selected_axis);
    activated
}

pub(super) fn range_fill(in_range: bool, heat_color: Color32) -> Color32 {
    if in_range { SELECTED_CELL } else { heat_color }
}

fn paint_grid_focus(painter: &Painter, response: &egui::Response, current: bool, axis: bool) {
    let focused = current || response.has_focus();
    if focused || response.hovered() {
        painter.rect_stroke(
            response.rect.shrink(style::FOCUS_INSET),
            style::CELL_RADIUS,
            Stroke::new(style::FOCUS_BORDER, if focused { TEXT } else { BG }),
            StrokeKind::Inside,
        );
    } else if axis {
        painter.rect_stroke(
            response.rect.shrink(style::CELL_INSET),
            style::CELL_RADIUS,
            Stroke::new(BORDER, LINE),
            StrokeKind::Inside,
        );
    }
}

pub fn axis_width<'a>(ui: &Ui, labels: impl IntoIterator<Item = &'a str>) -> f32 {
    let font = FontId::monospace(CAPTION_TEXT);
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
        .fold(style::MIN_CELL_WIDTH, f32::max)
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
    ui.add_space(GAP_COMPACT);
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
        .max_height(
            (ui.available_height() - style::KNOWN_GRID_RESERVE).max(style::KNOWN_GRID_MIN_HEIGHT),
        )
        .show(ui, |ui| {
            let mut drag = cells::GridDrag::new(ui);
            let axis = style::MIN_AXIS_WIDTH;
            let cell = ((ui.available_width() - axis) / cols as f32).max(style::MIN_CELL_WIDTH);
            let row_height = ((ui.available_height() - style::KNOWN_ROW_RESERVE)
                / (rows + 1) as f32)
                .clamp(CONTROL_HEIGHT, style::MAX_ROW_HEIGHT);
            let (rect, painter) = ui.allocate_painter(
                vec2(axis + cell * cols as f32, row_height * (rows + 1) as f32),
                Sense::hover(),
            );
            let origin = rect.rect.min;
            painter.rect_filled(rect.rect, PANEL_RADIUS, CARD);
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
                    let fill = range_fill(
                        active,
                        theme::heat(theme::normalize(values[index], min, max)),
                    );
                    let rpm = image.rpm(column).expect("RPM column");
                    let load = axis_label(image, parameter, row);
                    let value = labels::format_value(parameter, values[index]);
                    paint_cell(&painter, slot, &value, fill, BG);
                    let current = index == cursor.index;
                    let activated = grid_cell(
                        &painter,
                        &response,
                        current,
                        active,
                        reveal_selected,
                        axes.as_ref()
                            .is_some_and(|[x, y]| x.contains(&column) || y.contains(&row)),
                        || {
                            format!(
                                "{rpm} об/мин, {load} мг/цикл, {value} {}",
                                parameter.spec().unit
                            )
                        },
                    );
                    let info = crate::ui::reading(image, parameter, index);
                    if info.raw != info.saved_raw {
                        painter.circle_filled(
                            slot.right_top() + style::CHANGE_DOT_OFFSET,
                            style::CHANGE_DOT_RADIUS,
                            BG,
                        );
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
    ui.add_space(GAP_SECTION);
    ui.horizontal(|ui| {
        ui.label(theme::caption(min));
        let (response, painter) = ui.allocate_painter(style::LEGEND_SIZE, Sense::hover());
        for index in 0..style::LEGEND_SEGMENTS {
            let left = response.rect.left()
                + response.rect.width() * index as f32 / style::LEGEND_SEGMENTS as f32;
            let piece = Rect::from_min_size(
                Pos2::new(left, response.rect.top()),
                vec2(
                    response.rect.width() / style::LEGEND_SEGMENTS as f32
                        + style::LEGEND_SEGMENT_OVERLAP,
                    style::LEGEND_SIZE.y,
                ),
            );
            painter.rect_filled(
                piece,
                0,
                theme::heat(index as f32 / (style::LEGEND_SEGMENTS - 1) as f32),
            );
        }
        ui.label(theme::caption(format!("{max} {unit}").trim_end()));
    });
}
