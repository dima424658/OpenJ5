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
