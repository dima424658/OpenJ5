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

pub(super) struct Grid<'a> {
    pub entry_offset: usize,
    pub x: Vec<String>,
    pub y: Vec<String>,
    pub captions: [Option<&'a str>; 2],
    pub values: &'a [f64],
    pub unit: &'a str,
}

pub(super) struct CellInfo {
    pub changed: bool,
    pub tooltip: String,
}

impl Grid<'_> {
    pub fn show(
        self,
        ui: &mut Ui,
        cursor: Cursor,
        format_value: impl Fn(f64) -> String,
        cell_info: impl Fn(usize) -> CellInfo,
    ) -> Option<Selection> {
        let columns = self.x.len();
        let rows = self.y.len();
        let (min, max) = theme::value_range(self.values);
        let values_text: Vec<_> = self.values.iter().copied().map(&format_value).collect();
        let axes = cursor.range.map(|range| range.axes(columns));
        let reveal_selected = cells::selection_moved(ui, self.entry_offset, cursor.index);
        axis_captions(ui, self.captions);

        let selection = egui::ScrollArea::both()
            .id_salt(self.entry_offset)
            .auto_shrink([true, true])
            .max_height((ui.available_height() - style::GRID_RESERVE).max(style::GRID_MIN_HEIGHT))
            .show(ui, |ui| {
                let mut drag = cells::GridDrag::new(ui);
                let mut selection = None;
                let row_header_width = axis_width(
                    ui,
                    std::iter::once("Y / X").chain(self.y.iter().map(String::as_str)),
                )
                .max(style::MIN_AXIS_WIDTH);
                let cell_width =
                    axis_width(ui, self.x.iter().chain(&values_text).map(String::as_str))
                        .max((ui.available_width() - row_header_width) / columns as f32);
                let row_height = ((ui.available_height() - style::ROW_RESERVE) / (rows + 1) as f32)
                    .clamp(CONTROL_HEIGHT, style::MAX_ROW_HEIGHT);
                let (grid, painter) = ui.allocate_painter(
                    vec2(
                        row_header_width + cell_width * columns as f32,
                        row_height * (rows + 1) as f32,
                    ),
                    Sense::hover(),
                );
                let origin = grid.rect.min;
                let header_size = vec2(row_header_width, row_height);
                let cell_size = vec2(cell_width, row_height);
                let column_left = |column| origin.x + row_header_width + column as f32 * cell_width;
                painter.rect_filled(grid.rect, PANEL_RADIUS, CARD);
                paint_axis(
                    &painter,
                    Rect::from_min_size(origin, header_size),
                    "Y / X",
                    false,
                );

                let column_active =
                    |column| axes.as_ref().is_some_and(|[x, _]| x.contains(&column));
                for (column, label) in self.x.iter().enumerate() {
                    let slot = Rect::from_min_size(pos2(column_left(column), origin.y), cell_size);
                    paint_axis(&painter, slot, label, column_active(column));
                }
                for (row, y_label) in self.y.iter().enumerate() {
                    let top = origin.y + (row + 1) as f32 * row_height;
                    let row_active = axes.as_ref().is_some_and(|[_, y]| y.contains(&row));
                    let slot = Rect::from_min_size(pos2(origin.x, top), header_size);
                    paint_axis(&painter, slot, y_label, row_active);
                    for (column, x_label) in self.x.iter().enumerate() {
                        let index = row * columns + column;
                        let slot = Rect::from_min_size(pos2(column_left(column), top), cell_size);
                        let response =
                            ui.interact(slot, grid.id.with(index), Sense::click_and_drag());
                        drag.track(index, &response);
                        let active = row_active && column_active(column);
                        let fill = range_fill(
                            active,
                            theme::heat(theme::normalize(self.values[index], min, max)),
                        );
                        let value = &values_text[index];
                        paint_cell(&painter, slot, value, fill, BG);
                        let activated = grid_cell(
                            &painter,
                            &response,
                            index == cursor.index,
                            active,
                            reveal_selected,
                            row_active || column_active(column),
                            || {
                                format!("{x_label}, {y_label}, {value} {}", self.unit)
                                    .trim_end()
                                    .to_owned()
                            },
                        );
                        let info = cell_info(index);
                        if info.changed {
                            painter.circle_filled(
                                slot.right_top() + style::CHANGE_DOT_OFFSET,
                                style::CHANGE_DOT_RADIUS,
                                BG,
                            );
                        }
                        let edit = response.double_clicked();
                        if activated || edit {
                            selection = Some(Selection::Cell { index, edit });
                        }
                        response.on_hover_text(info.tooltip);
                    }
                }
                drag.finish(ui, cursor).or(selection)
            })
            .inner;

        value_legend(ui, [format_value(min), format_value(max)], self.unit);
        selection
    }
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

#[cfg(test)]
#[path = "tests/table.rs"]
mod tests;
