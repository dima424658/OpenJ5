use super::cells::{CellRange, Cursor};
use super::curve_plot::{CurveAction, CurvePlot};
use super::labels::format_table_value;
use super::{point_strip, table};
use crate::ui::Selection;
use crate::ui::style::plot::Y_PADDING_RATIO;
use crate::ui::theme;
use eframe::egui::Ui;
use std::ops::Range;

pub struct Scale {
    pub full_x: bool,
    pub full_y: bool,
}

impl Default for Scale {
    fn default() -> Self {
        Self {
            full_x: true,
            full_y: true,
        }
    }
}

pub struct Curve<'a> {
    pub entry_offset: usize,
    pub x: &'a [f64],
    pub values: &'a mut [f64],
    pub coordinates: Vec<String>,
    pub labels: [&'a str; 2],
    pub limits: (f64, f64),
    pub writable: bool,
}

impl Curve<'_> {
    pub fn show(
        self,
        ui: &mut Ui,
        mut cursor: Cursor,
        scale: Option<&mut Scale>,
        mut set_value: impl FnMut(usize, f64) -> Result<f64, String>,
    ) -> Result<Option<Selection>, String> {
        let (min, max) = theme::value_range(self.values);
        let mut selection = None;
        let show_graph = scale.is_some();
        if let Some(scale) = scale {
            if self.values.len() >= 2 {
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(self.values.len() > 2, |ui| {
                        ui.checkbox(&mut scale.full_x, "Полная шкала X")
                            .on_hover_text(
                                "Показывает всю кривую. Снимите флажок, чтобы приблизить выбранную точку.",
                            );
                    });
                    ui.checkbox(&mut scale.full_y, "Полная шкала Y");
                });
                let visible = visible_nodes(self.values.len(), cursor.index, scale.full_x);
                let bounds = if scale.full_y || min == max {
                    self.limits
                } else {
                    let padding = (max - min) * Y_PADDING_RATIO;
                    (min - padding, max + padding)
                };
                let plot = CurvePlot {
                    x: &self.x[visible.clone()],
                    y: &self.values[visible.clone()],
                    labels: self.labels,
                    bounds,
                };
                let action = ui
                    .push_id((self.entry_offset, cursor.index), |ui| {
                        plot.show(
                            ui,
                            cursor.index - visible.start,
                            self.writable.then_some(self.limits),
                        )
                    })
                    .inner;
                match action {
                    Some(CurveAction::Select { index, edit }) => {
                        cursor.index = visible.start + index;
                        selection = Some(Selection::Cell {
                            index: cursor.index,
                            edit,
                        });
                    }
                    Some(CurveAction::SetValue(value)) => {
                        self.values[cursor.index] = set_value(cursor.index, value)?;
                        selection = Some(Selection::Cell {
                            index: cursor.index,
                            edit: false,
                        });
                        ui.ctx().request_repaint();
                    }
                    None => {}
                }
            } else {
                ui.label(theme::caption(self.labels[0]));
            }
            cursor.range = Some(CellRange::single(cursor.index));
        }

        let points_selection = point_strip::show(
            ui,
            self.entry_offset,
            self.coordinates,
            self.values,
            cursor,
            !show_graph,
        );
        if !show_graph {
            table::value_legend(
                ui,
                [format_table_value(min), format_table_value(max)],
                self.labels[1],
            );
        }
        Ok(points_selection.or(selection))
    }
}

fn visible_nodes(count: usize, selected: usize, full_scale: bool) -> Range<usize> {
    if full_scale {
        return 0..count;
    }
    let width = count.div_ceil(2).max(2);
    let start = selected.saturating_sub(width / 2).min(count - width);
    start..start + width
}

#[cfg(test)]
#[path = "tests/curve.rs"]
mod tests;
