use super::cells::{CellRange, Cursor};
use super::curve_plot::{allocate_plot, drag_point, draw_y_axis, paint_curve};
use super::table;
use crate::ui::Selection;
use crate::ui::style::{BORDER, CAPTION_TEXT, plot as style};
use crate::ui::style::{LINE, MUTED};
use crate::ui::theme;
use eframe::egui::{self, Align2, FontId, Pos2, Stroke, Ui, pos2};
use janvar_editor::firmware::{Image, Parameter, idle_temperature};

pub fn show(
    ui: &mut Ui,
    image: &mut Image,
    cursor: Cursor,
    show_graph: bool,
) -> Result<Option<Selection>, String> {
    let mut values: Vec<_> = (0..Parameter::Idle.count())
        .map(|index| crate::ui::current(image, Parameter::Idle, index))
        .collect();
    let mut selection = if show_graph {
        show_plot(ui, image, cursor.index, &mut values)?
    } else {
        None
    };
    let coordinates = (0..values.len())
        .map(|index| format!("{} °C", idle_temperature(index).expect("idle node")));
    let active = match selection {
        Some(Selection::Cell { index, .. }) => index,
        _ => cursor.index,
    };
    let range = if show_graph {
        Some(CellRange::single(active))
    } else {
        cursor.range
    };
    if let Some(points_selection) = super::point_strip::show(
        ui,
        "idle curve points",
        coordinates,
        &values,
        active,
        range,
        !show_graph,
    ) {
        selection = Some(points_selection);
    }
    if !show_graph {
        let (min, max) = theme::value_range(&values);
        table::legend(ui, Parameter::Idle, min, max);
    }
    Ok(selection)
}

fn show_plot(
    ui: &mut Ui,
    image: &mut Image,
    selected: usize,
    values: &mut [f64],
) -> Result<Option<Selection>, String> {
    let parameter = Parameter::Idle;
    let count = values.len();
    let (min, max) = theme::value_range(values);
    let padding = ((max - min) * style::IDLE_Y_PADDING_RATIO).max(style::IDLE_Y_MIN_PADDING);
    let (response, painter, plot) = allocate_plot(ui, style::IDLE_LAYOUT);
    let bounds = (min - padding, max + padding);
    let plot = draw_y_axis(
        &painter,
        plot,
        bounds,
        (0..=style::IDLE_Y_INTERVALS).map(|i| {
            egui::lerp(
                bounds.0..=bounds.1,
                f64::from(i) / f64::from(style::IDLE_Y_INTERVALS),
            )
        }),
        parameter.spec().unit,
    );
    if !plot.is_positive() {
        return Ok(None);
    }
    let to_screen = |index: usize, value: f64| {
        pos2(
            egui::lerp(plot.x_range(), index as f32 / (count - 1) as f32),
            egui::lerp(
                plot.bottom()..=plot.top(),
                theme::normalize(value, min - padding, max + padding),
            ),
        )
    };
    let small = FontId::monospace(CAPTION_TEXT);
    for i in style::IDLE_X_TICKS {
        let x = to_screen(i, min).x;
        painter.vline(x, plot.y_range(), Stroke::new(BORDER, LINE));
        painter.text(
            pos2(x, plot.bottom() + style::IDLE_X_TICK_OFFSET),
            Align2::CENTER_CENTER,
            idle_temperature(i).expect("idle node"),
            small.clone(),
            MUTED,
        );
    }
    painter.text(
        response.rect.right_bottom() - style::IDLE_X_UNIT_INSET,
        Align2::RIGHT_BOTTOM,
        "°C",
        small,
        MUTED,
    );
    let mut points: Vec<Pos2> = values
        .iter()
        .enumerate()
        .map(|(index, &value)| to_screen(index, value))
        .collect();
    let spec = parameter.spec();
    let mut displayed = values[selected];
    let mut moved = false;
    if parameter.writable()
        && let Some(drag) = drag_point(
            ui,
            response.id.with(("curve point", selected)),
            points[selected],
            displayed,
            (max - min + 2.0 * padding) / f64::from(plot.height()),
            (spec.min, spec.max),
        )
    {
        displayed = drag.value;
        if drag.released {
            image
                .set(parameter, selected, displayed)
                .map_err(|error| error.to_string())?;
            displayed = crate::ui::current(image, parameter, selected);
            values[selected] = displayed;
            moved = true;
            ui.ctx().request_repaint();
        }
        points[selected].y = to_screen(selected, displayed)
            .y
            .clamp(plot.top(), plot.bottom());
    }
    paint_curve(&painter, &points, true);

    let selection = response
        .interact_pointer_pos()
        .filter(|_| response.clicked() || response.double_clicked())
        .filter(|position| plot.expand(style::IDLE_CLICK_MARGIN).contains(*position))
        .map(|position| Selection::Cell {
            index: (((position.x - plot.left()) / plot.width()) * (values.len() - 1) as f32)
                .round()
                .clamp(0.0, (values.len() - 1) as f32) as usize,
            edit: response.double_clicked(),
        });

    Ok(selection.or(moved.then_some(Selection::Cell {
        index: selected,
        edit: false,
    })))
}
