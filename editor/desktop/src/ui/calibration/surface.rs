use super::table;
use crate::ui::Selection;
use crate::ui::style::{BG, LINE, SELECTED_CELL};
use crate::ui::style::{BORDER, CAPTION_TEXT, PANEL_RADIUS, surface as style};
use crate::ui::theme;
use eframe::egui::epaint::{Mesh, Vertex, WHITE_UV};
use eframe::egui::{Align2, FontId, Pos2, Sense, Shape, Stroke, Ui, vec2};
use janvar_editor::firmware::{Image, Parameter};

pub struct Surface {
    azimuth: f32,
    elevation: f32,
}

impl Default for Surface {
    fn default() -> Self {
        Self {
            azimuth: style::INITIAL_AZIMUTH,
            elevation: style::INITIAL_ELEVATION,
        }
    }
}

struct Projector {
    center: Pos2,
    scale: f32,
    azimuth: (f32, f32),
    elevation: (f32, f32),
}

impl Projector {
    fn point(&self, x: f32, y: f32, z: f32) -> (Pos2, f32) {
        let (sin_a, cos_a) = self.azimuth;
        let (sin_e, cos_e) = self.elevation;
        let right = x * cos_a - y * sin_a;
        let depth = x * sin_a + y * cos_a;
        let up = depth * sin_e - z * cos_e;
        (
            self.center + vec2(right, up) * self.scale,
            depth * cos_e + z * sin_e,
        )
    }
}

impl Surface {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        image: &Image,
        parameter: Parameter,
        selected: usize,
    ) -> Option<Selection> {
        let [columns, rows] = *parameter.spec().shape else {
            return None;
        };
        let values: Vec<_> = (0..parameter.count())
            .map(|index| crate::ui::current(image, parameter, index))
            .collect();
        let selection = self.show_values(
            ui,
            [columns, rows],
            &values,
            selected,
            [
                "об/мин",
                if parameter == Parameter::Ignition {
                    "мг/цикл"
                } else {
                    "строка"
                },
                parameter.spec().unit,
            ],
        );
        let (min, max) = theme::value_range(&values);
        table::legend(ui, parameter, min, max);
        selection
    }

    pub fn show_values(
        &mut self,
        ui: &mut Ui,
        shape: [usize; 2],
        values: &[f64],
        selected: usize,
        axes: [&str; 3],
    ) -> Option<Selection> {
        let [columns, rows] = shape;
        ui.horizontal(|ui| {
            ui.label(theme::caption("Поворот перетаскиванием · щелчок по узлу"));
            if ui.button("Сбросить вид").clicked() {
                *self = Self::default();
            }
        });
        let (min, max) = theme::value_range(values);
        let dimensions = vec2(
            ui.available_width(),
            (ui.available_height() - style::HEIGHT_RESERVE).clamp(style::HEIGHT.0, style::HEIGHT.1),
        );
        let (response, painter) = ui.allocate_painter(dimensions, Sense::click_and_drag());
        if response.dragged() {
            let motion = response.drag_delta();
            self.azimuth += motion.x * style::AZIMUTH_PER_PIXEL;
            self.elevation = (self.elevation - motion.y * style::ELEVATION_PER_PIXEL)
                .clamp(style::ELEVATION_RANGE.0, style::ELEVATION_RANGE.1);
        }
        painter.rect_filled(response.rect, PANEL_RADIUS, BG);
        let project = Projector {
            center: response.rect.center() + vec2(0.0, dimensions.y * style::CENTER_OFFSET_RATIO),
            scale: (dimensions.x * style::WIDTH_SCALE).min(dimensions.y * style::HEIGHT_SCALE),
            azimuth: self.azimuth.sin_cos(),
            elevation: self.elevation.sin_cos(),
        };
        for n in 0..=style::GRID_INTERVALS {
            let tick = n as f32 / style::GRID_INTERVALS as f32 - style::BASE_HALF_WIDTH;
            for (a, b) in [
                (
                    project.point(tick, -style::BASE_HALF_WIDTH, 0.0),
                    project.point(tick, style::BASE_HALF_WIDTH, 0.0),
                ),
                (
                    project.point(-style::BASE_HALF_WIDTH, tick, 0.0),
                    project.point(style::BASE_HALF_WIDTH, tick, 0.0),
                ),
            ] {
                painter.line_segment([a.0, b.0], Stroke::new(BORDER, LINE));
            }
        }
        let origin = project
            .point(-style::BASE_HALF_WIDTH, -style::BASE_HALF_WIDTH, 0.0)
            .0;
        let axis_lines = [
            (
                "X",
                project
                    .point(style::BASE_HALF_WIDTH, -style::BASE_HALF_WIDTH, 0.0)
                    .0,
                project.point(0.0, style::FLOOR_LABEL_OFFSET, 0.0).0,
                style::X_COLOR,
            ),
            (
                "Y",
                project
                    .point(-style::BASE_HALF_WIDTH, style::BASE_HALF_WIDTH, 0.0)
                    .0,
                project.point(style::FLOOR_LABEL_OFFSET, 0.0, 0.0).0,
                style::Y_COLOR,
            ),
            (
                "Z",
                project
                    .point(
                        -style::BASE_HALF_WIDTH,
                        -style::BASE_HALF_WIDTH,
                        style::Z_AXIS_HEIGHT,
                    )
                    .0,
                project
                    .point(
                        -style::BASE_HALF_WIDTH,
                        -style::BASE_HALF_WIDTH,
                        style::Z_LABEL_HEIGHT,
                    )
                    .0,
                SELECTED_CELL,
            ),
        ];
        let nodes: Vec<_> = values
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let t = theme::normalize(*value, min, max);
                let pos = node_position(&project, shape, index, t);
                let (pos, depth) = pos;
                (pos, depth, theme::heat(t))
            })
            .collect();
        let mut quads = Vec::with_capacity((columns - 1) * (rows - 1));
        for row in 0..rows - 1 {
            for column in 0..columns - 1 {
                let i = row * columns + column;
                let corners = [i, i + 1, i + columns + 1, i + columns];
                let depth: f32 = corners.iter().map(|&n| nodes[n].1).sum();
                quads.push((depth, corners));
            }
        }
        quads.sort_by(|left, right| left.0.total_cmp(&right.0));

        let mut mesh = Mesh::default();
        for (_, corners) in &quads {
            let base = mesh.vertices.len() as u32;
            for &corner in corners {
                let (pos, _, color) = nodes[corner];
                mesh.vertices.push(Vertex {
                    pos,
                    uv: WHITE_UV,
                    color,
                });
            }
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
        painter.add(Shape::mesh(mesh));
        for (_, corners) in quads {
            let outline = corners.map(|corner| nodes[corner].0);
            painter.add(Shape::closed_line(
                outline.to_vec(),
                Stroke::new(style::MESH_BORDER, style::MESH_LINE),
            ));
        }
        for &(_, end, _, _) in &axis_lines {
            painter.line_segment([origin, end], Stroke::new(style::AXIS_OUTLINE, BG));
        }
        for &(_, end, _, color) in &axis_lines {
            painter.line_segment([origin, end], Stroke::new(style::OVERLAY_LINE_WIDTH, color));
        }
        let click = response.clicked() || response.double_clicked();
        let picked = response
            .interact_pointer_pos()
            .filter(|_| click)
            .and_then(|pointer| hit_node(nodes.iter().map(|node| node.0), pointer));
        let axis_font = FontId::proportional(CAPTION_TEXT);
        for ((axis, _, pos, color), name) in axis_lines.into_iter().zip(axes) {
            let label = if name.is_empty() {
                axis.to_owned()
            } else {
                format!("{axis} · {name}")
            };
            let galley = painter.layout_no_wrap(label, axis_font.clone(), color);
            let rect = Align2::CENTER_CENTER.anchor_size(pos, galley.size());
            painter.rect_filled(
                rect.expand2(style::AXIS_LABEL_PADDING),
                style::AXIS_LABEL_RADIUS,
                BG,
            );
            painter.galley(rect.min, galley, color);
        }
        if let Some(&(point, _, _)) = nodes.get(picked.unwrap_or(selected)) {
            painter.circle(
                point,
                style::SELECTED_POINT_RADIUS,
                SELECTED_CELL,
                Stroke::new(style::OVERLAY_LINE_WIDTH, BG),
            );
        }
        picked.map(|index| Selection::Cell {
            index,
            edit: response.double_clicked(),
        })
    }
}

fn node_position(
    projector: &Projector,
    [columns, rows]: [usize; 2],
    index: usize,
    height: f32,
) -> (Pos2, f32) {
    projector.point(
        (index % columns) as f32 / (columns - 1).max(1) as f32 - style::BASE_HALF_WIDTH,
        (index / columns) as f32 / (rows - 1).max(1) as f32 - style::BASE_HALF_WIDTH,
        style::NODE_BASE_HEIGHT + style::NODE_HEIGHT_SCALE * height,
    )
}

fn hit_node(positions: impl Iterator<Item = Pos2>, pointer: Pos2) -> Option<usize> {
    let (index, distance) = positions
        .enumerate()
        .map(|(index, point)| (index, point.distance_sq(pointer)))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    (distance <= style::HIT_RADIUS.powi(2)).then_some(index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::SAMPLE;
    use janvar_editor::firmware::TableCell;

    #[test]
    fn projected_point_selects_the_same_node_for_editing_and_reopening() {
        let parameter = Parameter::Ignition;
        let mut image = Image::new(SAMPLE.to_vec()).unwrap();
        let projector = Projector {
            center: Pos2::ZERO,
            scale: 300.0,
            azimuth: (-0.55_f32).sin_cos(),
            elevation: 0.64_f32.sin_cos(),
        };
        let values: Vec<_> = (0..parameter.count())
            .map(|index| image.value(parameter, index).unwrap())
            .collect();
        let (min, max) = theme::value_range(&values);
        let points: Vec<_> = values
            .iter()
            .enumerate()
            .map(|(index, &value)| {
                node_position(
                    &projector,
                    [16, 16],
                    index,
                    theme::normalize(value, min, max),
                )
                .0
            })
            .collect();
        let chosen = TableCell::new(1, 1, parameter).unwrap().index();
        let selected = hit_node(points.iter().copied(), points[chosen]).unwrap();
        assert_eq!(selected, chosen);
        assert_eq!(
            hit_node(points.into_iter(), Pos2::new(10000.0, 10000.0)),
            None
        );
        image.set(parameter, selected, -25.5).unwrap();

        let decoded = Image::new(image.to_bin()).unwrap();
        assert_eq!(decoded.value(parameter, chosen), Some(-25.5));
        assert_eq!(decoded.bytes()[0x6AD9], 0xCD);
    }
}
