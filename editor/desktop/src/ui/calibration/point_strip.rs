use super::cells::{self, CellRange};
use super::labels::format_table_value;
use super::table;
use crate::ui::Selection;
use crate::ui::style::{self, BG, CARD};
use crate::ui::theme;
use eframe::egui::{self, Rect, Sense, Ui, vec2};

/// Show the X coordinate above the Y value for every point of a curve.
pub fn show(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    coordinates: impl IntoIterator<Item = String>,
    values: &[f64],
    selected: usize,
    range: Option<CellRange>,
    select_range: bool,
) -> Option<Selection> {
    let reveal_selected = cells::selection_moved(ui, &id, selected);
    let (min, max) = theme::value_range(values);
    let points: Vec<_> = coordinates
        .into_iter()
        .zip(values)
        .map(|(x, &y)| {
            (
                x,
                format_table_value(y),
                theme::heat(theme::normalize(y, min, max)),
            )
        })
        .collect();
    let width = table::axis_width(
        ui,
        points.iter().flat_map(|(x, y, _)| [x.as_str(), y.as_str()]),
    )
    .max(ui.available_width() / points.len().max(1) as f32);
    egui::ScrollArea::horizontal()
        .id_salt(id)
        .show(ui, |ui| {
            let mut drag = cells::GridDrag::new(ui);
            let sense = if select_range {
                Sense::click_and_drag()
            } else {
                Sense::click()
            };
            let row_height = style::CONTROL_HEIGHT;
            let cell_size = vec2(width, row_height);
            let (grid, painter) = ui.allocate_painter(
                vec2(width * points.len() as f32, row_height * 2.0),
                Sense::hover(),
            );
            painter.rect_filled(grid.rect, style::PANEL_RADIUS, CARD);
            let mut selection = None;
            for (index, (coordinate, value, color)) in points.into_iter().enumerate() {
                let active = range.is_some_and(|range| range.contains(index, values.len()));
                let top = grid.rect.min + vec2(width * index as f32, 0.0);
                let header = Rect::from_min_size(top, cell_size);
                let slot = header.translate(vec2(0.0, row_height));
                table::paint_axis(&painter, header, &coordinate, active);
                let fill = table::range_fill(active, color);
                table::paint_cell(&painter, slot, &value, fill, BG);
                let response = ui.interact(slot, grid.id.with(index), sense);
                drag.track(index, &response);
                let current = index == selected;
                let activated = table::grid_cell(
                    &painter,
                    &response,
                    current,
                    active,
                    reveal_selected,
                    false,
                    || format!("X {coordinate}, значение {value}"),
                );
                if activated || response.double_clicked() {
                    selection = Some(Selection::Cell {
                        index,
                        edit: response.double_clicked(),
                    });
                }
            }
            drag.finish(
                ui,
                cells::Cursor {
                    index: selected,
                    range,
                },
            )
            .or(selection)
        })
        .inner
}

#[cfg(test)]
#[path = "tests/point_strip.rs"]
mod tests;
