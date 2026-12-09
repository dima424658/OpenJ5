use super::*;
use crate::ui::style;

#[test]
fn mapped_table_places_axis_values_in_the_header_row_and_column() {
    use crate::ui::tests::SAMPLE;

    let context = egui::Context::default();
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    let (catalog, _) = crate::ui::firmware::bundled_reference(image.profile()).unwrap();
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
                        >= style::CONTROL_HEIGHT - 2.0 * style::table::CELL_INSET
                    && rect.rect.height()
                        <= style::table::MAX_ROW_HEIGHT - 2.0 * style::table::CELL_INSET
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
            .iter()
            .all(|cell| (cell.width() - cells[0].width()).abs() < 0.1)
    );
    assert!(
        cells
            .windows(2)
            .all(|pair| { (pair[1].left() - pair[0].right() - 2.0).abs() < 0.1 })
    );
}

#[test]
fn mapped_surface_shows_the_value_range() {
    let context = egui::Context::default();
    let mut image = Image::new(crate::ui::tests::SAMPLE.to_vec()).unwrap();
    let (catalog, _) = crate::ui::firmware::bundled_reference(image.profile()).unwrap();
    let entry = catalog
        .entries()
        .iter()
        .find(|entry| entry.address == Some(0x83BA))
        .unwrap();
    let calibration = entry.numeric(&image).unwrap();
    let max = (0..calibration.count())
        .map(|index| calibration.value(&image, index).unwrap())
        .fold(f64::NEG_INFINITY, f64::max);
    let legend = format!(
        "{} {}",
        format_table_value(max),
        value_unit(entry, &calibration)
    );
    let mut editor = MappedEditor::default();
    let mut cursor = Cursor::default();
    let mut surface = Surface::default();
    let mut output = context.run_ui(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            editor
                .show(
                    ui,
                    &mut image,
                    entry,
                    &mut cursor,
                    false,
                    Some(&mut surface),
                )
                .unwrap();
        });
    });
    output.textures_delta.clear();
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape, egui::Shape::Text(text) if text.galley.text() == legend.trim_end()
    )));
}
