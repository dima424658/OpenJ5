use super::*;

#[test]
fn zoomed_curve_keeps_the_selected_node_visible_at_both_ends() {
    assert_eq!(visible_curve_nodes(39, 25, true), 0..39);
    assert_eq!(visible_curve_nodes(39, 0, false), 0..20);
    assert_eq!(visible_curve_nodes(39, 15, false), 5..25);
    assert_eq!(visible_curve_nodes(39, 38, false), 19..39);
    assert_eq!(visible_curve_nodes(2, 1, false), 0..2);
}

#[test]
fn mapped_cells_have_equal_width_for_different_number_lengths() {
    let context = egui::Context::default();
    context
        .run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let widths = [0.0, 0.6015625, -0.0001, 65_535.0, -123_456.75].map(|value| {
                        table::grid_value_cell(
                            ui,
                            &format_table_value(value),
                            crate::ui::style::BG,
                            64.0,
                            25.0,
                        )
                        .rect
                        .width()
                    });
                    assert_eq!(widths, [64.0; 5]);
                });
            });
        })
        .drop_without_applying_deltas();
}

#[test]
fn mapped_table_places_axis_values_in_the_header_row_and_column() {
    use crate::demo;

    let context = egui::Context::default();
    let mut image = Image::new(demo::SAMPLE.to_vec()).unwrap();
    let (catalog, _) = demo::reference(image.profile()).unwrap();
    let entry = catalog
        .entries()
        .iter()
        .find(|entry| entry.address == Some(0x83BA))
        .unwrap();
    let x = format_table_value(entry.axis_value(&image, 0, 0).unwrap());
    let y = format_table_value(entry.axis_value(&image, 1, 0).unwrap());
    let mut editor = MappedEditor::default();
    let mut cursor = Cursor::default();
    let mut output = context.run_ui(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            editor
                .show(ui, &mut image, entry, &mut cursor, false, None)
                .unwrap();
        });
    });
    output.textures_delta.clear();
    let position = |label: &str| {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap()
    };
    let corner = position("Y / X");
    let x = position(&x);
    let y = position(&y);
    assert!(x.x > corner.x);
    assert!((x.y - corner.y).abs() < 1.0);
    assert!((y.x - corner.x).abs() < 1.0);
    assert!(y.y > corner.y);
    let cells: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect)
                if rect.rect.center().y == y.y
                    && rect.rect.center().x > corner.x
                    && rect.rect.height()
                        == style::CONTROL_HEIGHT - 2.0 * style::table::CELL_INSET
                    && rect.stroke == egui::Stroke::NONE =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .collect();
    assert_eq!(cells.len(), entry.shape[0]);
    assert!(
        cells
            .windows(2)
            .all(|pair| { (pair[1].left() - pair[0].right() - 2.0).abs() < 0.1 })
    );
}
