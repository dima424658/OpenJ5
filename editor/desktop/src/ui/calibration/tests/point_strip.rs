use super::super::cells::CellRange;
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
                0,
                ["-40 °C", "-35 °C", "-30 °C"].map(str::to_owned),
                &values,
                Cursor {
                    index: 1,
                    range: Some(CellRange::single(1)),
                },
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
