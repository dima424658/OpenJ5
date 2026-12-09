use super::*;

#[test]
fn selecting_an_offscreen_cell_scrolls_the_grid_into_view() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let values = [-999_999.0, 0.6, 1000.0, -123_456.75];
    let last_label = labels::format_table_value(values[3]);
    let render = |cursor: Cursor| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(160.0, 400.0))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    Grid {
                        entry_offset: 0,
                        x: ["100", "200", "300", "400"].map(str::to_owned).into(),
                        y: vec!["50".into()],
                        captions: [None, None],
                        values: &values,
                        unit: "",
                    }
                    .show(ui, cursor, labels::format_table_value, |_| {
                        CellInfo {
                            changed: false,
                            tooltip: String::new(),
                        }
                    });
                });
            },
        );
        output.textures_delta.clear();
        output
    };
    let cell_visible = |output: &egui::FullOutput| {
        output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text)
                if text.galley.text() == last_label
                    && shape.clip_rect.contains_rect(text.galley.rect.translate(text.pos.to_vec2())))
        })
    };

    let mut cursor = Cursor::default();
    assert!(!cell_visible(&render(cursor)));
    cursor.select(3, false);
    assert!((0..30).any(|_| cell_visible(&render(cursor))));
}
