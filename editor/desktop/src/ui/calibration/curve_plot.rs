use super::labels::format_table_value;
use crate::ui::style::{BG, LINE, MINT, MUTED};
use crate::ui::style::{BORDER, CAPTION_TEXT, PANEL_RADIUS, plot as style};
use crate::ui::theme;
use eframe::egui::{
    Align2, CursorIcon, FontId, Id, Painter, PointerButton, Pos2, Rect, Response, Sense, Shape,
    Stroke, Ui, epaint::TextShape, pos2, vec2,
};
use std::f32::consts::FRAC_PI_2;

pub enum CurveAction {
    Select(usize),
    SetValue(f64),
}

pub struct PointDrag {
    pub value: f64,
    pub released: bool,
}

pub fn drag_point(
    ui: &mut Ui,
    id: Id,
    point: Pos2,
    current: f64,
    units_per_pixel: f64,
    limits: (f64, f64),
) -> Option<PointDrag> {
    let handle = ui
        .interact(
            Rect::from_center_size(point, style::POINT_HANDLE_SIZE),
            id,
            Sense::drag(),
        )
        .on_hover_and_drag_cursor(CursorIcon::ResizeVertical);
    if handle.drag_started_by(PointerButton::Primary) {
        let origin = ui.input(|input| input.pointer.press_origin())?;
        ui.data_mut(|data| data.insert_temp(id, origin.y));
    }
    let released = handle.drag_stopped_by(PointerButton::Primary);
    if !released && !handle.dragged_by(PointerButton::Primary) {
        return None;
    }
    let origin_y = ui.data_mut(|data| {
        if released {
            data.remove_temp::<f32>(id)
        } else {
            data.get_temp::<f32>(id)
        }
    })?;
    let pointer = handle.interact_pointer_pos()?;
    Some(PointDrag {
        value: (current + f64::from(origin_y - pointer.y) * units_per_pixel)
            .clamp(limits.0, limits.1),
        released,
    })
}

pub struct CurvePlot<'a> {
    pub x: &'a [f64],
    pub y: &'a [f64],
    pub labels: [&'a str; 2],
    pub bounds: (f64, f64),
}

pub(super) fn allocate_plot(ui: &mut Ui, layout: style::Layout) -> (Response, Painter, Rect) {
    let size = vec2(
        ui.available_width(),
        (ui.available_height() - layout.reserved_height).clamp(layout.height.0, layout.height.1),
    );
    let (response, painter) = ui.allocate_painter(size, Sense::click());
    painter.rect_filled(response.rect, PANEL_RADIUS, BG);
    let rect = Rect::from_min_max(
        response.rect.min + layout.top_left,
        response.rect.max - layout.bottom_right,
    );
    (response, painter, rect)
}

pub(super) fn paint_curve(painter: &Painter, points: &[Pos2], show_points: bool) {
    painter.add(Shape::line(
        points.to_vec(),
        Stroke::new(style::CURVE_LINE_WIDTH, MINT),
    ));
    if show_points {
        for &point in points {
            painter.circle_filled(point, style::CURVE_POINT_RADIUS, MINT);
        }
    }
}

pub(super) fn draw_y_axis(
    painter: &Painter,
    mut plot: Rect,
    bounds: (f64, f64),
    ticks: impl Iterator<Item = f64>,
    unit: &str,
) -> Rect {
    let tick_font = FontId::monospace(CAPTION_TEXT);
    let ticks: Vec<_> = ticks
        .map(|value| {
            let label = painter.layout_no_wrap(format_table_value(value), tick_font.clone(), MUTED);
            (value, label)
        })
        .collect();
    let tick_width = ticks
        .iter()
        .map(|(_, label)| label.size().x)
        .fold(0.0, f32::max);
    let unit = (!unit.trim().is_empty()).then(|| {
        painter.layout_no_wrap(unit.to_owned(), FontId::proportional(CAPTION_TEXT), MUTED)
    });
    let unit_space = unit
        .as_ref()
        .map_or(0.0, |label| label.size().y + style::AXIS_LABEL_GAP);
    let left = plot.left();
    plot.min.x += (style::Y_LABEL_INSET + unit_space + tick_width + style::AXIS_LABEL_GAP)
        .max(style::Y_AXIS_MIN_WIDTH);
    if !plot.is_positive() {
        return plot;
    }

    if let Some(unit) = unit {
        let center = pos2(
            left + style::Y_LABEL_INSET + unit.size().y * 0.5,
            plot.center().y,
        );
        let origin = Align2::CENTER_CENTER.anchor_size(center, unit.size()).min;
        painter.add(
            TextShape::new(origin, unit, MUTED)
                .with_angle_and_anchor(-FRAC_PI_2, Align2::CENTER_CENTER),
        );
    }
    for (value, label) in ticks {
        let y = plot.bottom() - plot.height() * theme::normalize(value, bounds.0, bounds.1);
        painter.hline(plot.x_range(), y, Stroke::new(BORDER, LINE));
        let origin = Align2::RIGHT_CENTER
            .anchor_size(pos2(plot.left() - style::AXIS_LABEL_GAP, y), label.size())
            .min;
        painter.galley(origin, label, MUTED);
    }
    plot
}

impl CurvePlot<'_> {
    pub fn show(
        &self,
        ui: &mut Ui,
        selected: usize,
        edit_bounds: Option<(f64, f64)>,
    ) -> Option<CurveAction> {
        let (response, painter, rect) = allocate_plot(ui, style::MAPPED_LAYOUT);
        let (y0, y1) = self.bounds;
        let rect = draw_y_axis(
            &painter,
            rect,
            self.bounds,
            ticks(
                y0,
                y1,
                (rect.height() / style::Y_TICK_SPACING)
                    .clamp(style::Y_TICK_COUNT.0, style::Y_TICK_COUNT.1) as usize,
            ),
            self.labels[1],
        );
        if !rect.is_positive() {
            return None;
        }
        let font = FontId::monospace(CAPTION_TEXT);
        let (x0, x1) = (self.x[0], self.x[self.x.len() - 1]);
        let px = |value| rect.left() + rect.width() * theme::normalize(value, x0, x1);
        let py = |value| rect.bottom() - rect.height() * theme::normalize(value, y0, y1);

        let stride =
            (self.x.len() - 1).div_ceil((rect.width() / style::X_TICK_SPACING).max(1.0) as usize);
        let last = self.x.len() - 1;
        let last_label = painter.layout_no_wrap(format_table_value(x1), font.clone(), MUTED);
        let last_left = px(x1) - last_label.size().x * 0.5;
        let mut next_label_left = f32::NEG_INFINITY;
        for i in (0..self.x.len())
            .step_by(stride)
            .filter(|&i| i == 0 || i + stride.div_ceil(2) < self.x.len())
            .chain(std::iter::once(last))
        {
            let x = px(self.x[i]);
            painter.vline(x, rect.y_range(), Stroke::new(BORDER, LINE));
            let label = if i == last {
                last_label.clone()
            } else {
                painter.layout_no_wrap(format_table_value(self.x[i]), font.clone(), MUTED)
            };
            let label_rect = Align2::CENTER_TOP
                .anchor_size(pos2(x, rect.bottom() + style::X_TICK_OFFSET), label.size());
            if label_rect.left() >= next_label_left
                && (i == last || label_rect.right() + style::AXIS_LABEL_GAP <= last_left)
            {
                next_label_left = label_rect.right() + style::AXIS_LABEL_GAP;
                painter.galley(label_rect.min, label, MUTED);
            }
        }
        painter.text(
            pos2(rect.center().x, rect.bottom() + style::X_LABEL_OFFSET),
            Align2::CENTER_TOP,
            self.labels[0],
            FontId::proportional(CAPTION_TEXT),
            MUTED,
        );

        let mut points: Vec<_> = self
            .x
            .iter()
            .zip(self.y)
            .map(|(&x, &y)| pos2(px(x), py(y)))
            .collect();
        let drag = edit_bounds.and_then(|limits| {
            drag_point(
                ui,
                response.id.with(("curve point", selected)),
                points[selected],
                self.y[selected],
                (y1 - y0) / f64::from(rect.height()),
                limits,
            )
        });
        let value = drag.as_ref().map_or(self.y[selected], |drag| drag.value);
        points[selected].y = py(value).clamp(rect.top(), rect.bottom());
        let show_points = rect.width() / points.len() as f32 >= style::MAPPED_POINT_SPACING;
        paint_curve(&painter, &points, show_points);
        if let Some(drag) = drag.filter(|drag| drag.released) {
            return Some(CurveAction::SetValue(drag.value));
        }
        response
            .interact_pointer_pos()
            .filter(|pointer| {
                response.clicked() && rect.expand(style::MAPPED_CLICK_MARGIN).contains(*pointer)
            })
            .and_then(|pointer| {
                points
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| {
                        (a.x - pointer.x).abs().total_cmp(&(b.x - pointer.x).abs())
                    })
                    .map(|(i, _)| CurveAction::Select(i))
            })
    }
}

fn ticks(min: f64, max: f64, target: usize) -> impl Iterator<Item = f64> {
    let approximate = (max - min) / target as f64;
    let magnitude = 10.0_f64.powf(approximate.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .into_iter()
        .map(|factor| factor * magnitude)
        .min_by(|a, b| {
            (*a - approximate)
                .abs()
                .total_cmp(&(*b - approximate).abs())
        })
        .unwrap_or(approximate);
    let first = (min / step).ceil();
    (0..=target * 3)
        .map(move |i| (first + i as f64) * step)
        .take_while(move |&value| value <= max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

    #[test]
    fn axis_labels_use_two_decimals_without_horizontal_overlap() {
        let context = egui::Context::default();
        let x: Vec<_> = (0..32).map(|i| f64::from(i) * 255.0 / 31.0).collect();
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(850.0, 480.0))),
                ..Default::default()
            },
            |context| {
                egui::CentralPanel::default().show(context, |ui| {
                    CurvePlot {
                        x: &x,
                        y: &[0.25; 32],
                        labels: ["X", "об/мин"],
                        bounds: (0.0, 0.123),
                    }
                    .show(ui, 0, None);
                });
            },
        );
        output.textures_delta.clear();
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text),
                _ => None,
            })
            .collect();
        let text = |label: &str| labels.iter().find(|text| text.galley.text() == label);
        assert!(text("16.45").is_some() || text("24.68").is_some());
        let unit = text("об/мин").unwrap();
        let tick = text("0.02").unwrap();
        assert_eq!(unit.angle, -FRAC_PI_2);
        assert!(unit.visual_bounding_rect().right() < tick.visual_bounding_rect().left());
        let x_axis_y = text("255").unwrap().pos.y;
        let x_labels: Vec<_> = labels
            .iter()
            .filter(|text| text.pos.y == x_axis_y)
            .collect();
        assert!(x_labels.len() > 2);
        assert!(
            x_labels
                .windows(2)
                .all(|pair| { pair[0].pos.x + pair[0].galley.size().x <= pair[1].pos.x })
        );
        for label in labels {
            if let Some((_, decimals)) = label.galley.text().split_once('.') {
                assert!(decimals.len() <= 2);
            }
        }
    }
}
