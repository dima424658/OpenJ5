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
mod tests {
    use super::super::curve_plot::CurvePlot;
    use super::*;
    use crate::ui::style::SELECTED_CELL;

    #[test]
    fn curve_labels_round_and_colored_cells_fit_on_one_line() {
        let context = egui::Context::default();
        theme::install(&context);
        let values = [-123_456.753, 321.416313, 999.997];
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(700.0, 550.0))),
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                CurvePlot {
                    x: &[-40.0, -35.0, -30.0],
                    y: &values,
                    labels: ["°C", "мг/цикл"],
                    bounds: (values[0], values[2]),
                }
                .show(ui, 1, None);
                show(
                    ui,
                    "curve points",
                    ["-40 °C", "-35 °C", "-30 °C"].map(str::to_owned),
                    &values,
                    1,
                    Some(CellRange::single(1)),
                    true,
                );
            });
        });
        output.textures_delta.clear();

        let colors = [theme::heat(0.0), SELECTED_CELL, theme::heat(1.0)];
        let cells: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) if colors.contains(&rect.fill) => Some(rect),
                _ => None,
            })
            .collect();
        assert_eq!(cells.len(), 3);
        for (cell, color) in cells.iter().zip(colors) {
            assert_eq!(cell.fill, color);
            assert_eq!(cell.rect.size(), cells[0].rect.size());
        }
        for pair in cells.windows(2) {
            assert!((pair[1].rect.left() - pair[0].rect.right() - 2.0).abs() < 0.1);
        }
        for (cell, label) in cells.iter().zip(["-40 °C", "-35 °C", "-30 °C"]) {
            let header = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => Some(text),
                    _ => None,
                })
                .unwrap();
            let center = header.pos.x + header.galley.size().x * 0.5;
            assert!((center - cell.rect.center().x).abs() < 1.0);
            assert!(header.pos.y < cell.rect.top());
        }

        let text: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(&text.galley),
                _ => None,
            })
            .collect();
        assert_eq!(
            text.iter()
                .filter(|galley| galley.text() == "321.42")
                .count(),
            1
        );
        for label in ["-123456.75", "321.42", "1000"] {
            let galley = text
                .iter()
                .rev()
                .find(|galley| galley.text() == label)
                .unwrap();
            assert_eq!(galley.rows.len(), 1);
            assert!(galley.size().x < cells[0].rect.width());
        }
    }
}
