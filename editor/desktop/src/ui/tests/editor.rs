use super::*;

fn frame(editor: &mut Editor, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
    frame_with_modifiers(editor, ctx, events, Modifiers::NONE)
}

fn frame_with_modifiers(
    editor: &mut Editor,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    modifiers: Modifiers,
) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1440.0, 900.0),
        )),
        events: std::iter::once(egui::Event::ModifiersChanged(modifiers))
            .chain(events)
            .collect(),
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(input, |ui| editor.draw(ui));
    output.textures_delta.clear();
    assert!(!output.shapes.is_empty());
    output
}

fn key(key: Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn drag_grid(editor: &mut Editor, ctx: &egui::Context, start: egui::Pos2, end: egui::Pos2) {
    frame(
        editor,
        ctx,
        vec![
            egui::Event::PointerMoved(start),
            pointer_button(start, true),
        ],
    );
    frame(editor, ctx, vec![egui::Event::PointerMoved(end)]);
    frame(editor, ctx, vec![pointer_button(end, false)]);
}

#[test]
fn workbench_follows_the_calibration_panel_divider() {
    use egui::containers::panel::PanelState;

    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, None, None);
    editor.select_parameter(Parameter::Ignition, 17);
    frame(&mut editor, &ctx, Vec::new());

    let panel = |id| {
        PanelState::load(&ctx, egui::ViewportId::ROOT.root_ui_id().with(id))
            .unwrap()
            .outer_rect
    };
    let initial_left = panel("calibrations");
    let initial_right = panel("inspector");
    let divider = egui::pos2(initial_left.right(), initial_left.center().y);
    let target = egui::pos2(185.0, divider.y);
    frame(
        &mut editor,
        &ctx,
        vec![
            egui::Event::PointerMoved(divider),
            pointer_button(divider, true),
        ],
    );
    let output = frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(target)]);
    assert_eq!(panel("inspector"), initial_right);

    let title = labels::entry_title(&editor.catalog.entries()[editor.selected]);
    assert!(output.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Text(text)
            if text.galley.text() == title && shape.clip_rect.left() == target.x)
    }));
    frame(&mut editor, &ctx, vec![pointer_button(target, false)]);
    assert_eq!(panel("calibrations").right(), target.x);
}

#[test]
fn table_clipboard_copies_a_rectangle_and_pastes_from_its_top_left() {
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, None, None);
    editor.select_parameter(Parameter::Ignition, 17);
    let parameter = Parameter::Ignition;
    let indices = [0, 1, 2, 3, 16, 17, 18, 19];
    editor
        .image
        .set_cells(
            parameter,
            indices
                .into_iter()
                .zip([1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]),
        )
        .unwrap();
    let values = |editor: &Editor| indices.map(|i| current(&editor.image, parameter, i));
    let before = values(&editor);
    let before_paste = editor.image.bytes().to_vec();

    frame(&mut editor, &ctx, vec![egui::Event::Paste("5 6".into())]);
    assert_eq!(values(&editor), [5.0, 6.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    editor.undo();
    assert_eq!(values(&editor), before);
    let output = frame(&mut editor, &ctx, vec![key(Key::Escape)]);
    assert!(editor.cursor.range.is_none());

    let text_positions = |label: &str| {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let cell_at = |value: &str, row: usize| {
        let row_label = editor.image.load_axis(row).unwrap().to_string();
        let row_y = text_positions(&row_label)[0].y;
        text_positions(value)
            .into_iter()
            .find(|pos| (pos.y - row_y).abs() < 1.0)
            .unwrap()
    };
    let start = cell_at("2.0", 0);
    let end = cell_at("7.0", 1);
    for (point, modifiers) in [(start, Modifiers::NONE), (end, Modifiers::SHIFT)] {
        let button = |pressed| egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        };
        frame_with_modifiers(
            &mut editor,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(true)],
            modifiers,
        );
        frame_with_modifiers(&mut editor, &ctx, vec![button(false)], modifiers);
    }
    let output = frame(&mut editor, &ctx, vec![egui::Event::Copy]);
    assert!(output.platform_output.commands.iter().any(|command| {
        matches!(command, egui::OutputCommand::CopyText(text) if text == "2\t3\n6\t7")
    }));

    frame(&mut editor, &ctx, vec![key(Key::Escape)]);
    frame(
        &mut editor,
        &ctx,
        vec![egui::Event::PointerMoved(end), pointer_button(end, true)],
    );
    frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(start)]);
    assert_eq!(editor.cursor.range.unwrap().axes(16), [1..=2, 0..=1]);
    frame(&mut editor, &ctx, vec![pointer_button(start, false)]);
    let output = frame(&mut editor, &ctx, vec![egui::Event::Copy]);
    assert!(output.platform_output.commands.iter().any(|command| {
        matches!(command, egui::OutputCommand::CopyText(text) if text == "2\t3\n6\t7")
    }));

    frame(&mut editor, &ctx, vec![egui::Event::Paste("5 6".into())]);
    assert_eq!(values(&editor), [1.0, 5.0, 6.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    editor.undo();
    assert_eq!(values(&editor), before);

    editor.cursor.select(15, false);
    frame(
        &mut editor,
        &ctx,
        vec![egui::Event::Paste("5 6\n7 8".into())],
    );
    assert!(editor.error.is_none());
    assert_eq!(current(&editor.image, parameter, 15), 5.0);
    assert_eq!(current(&editor.image, parameter, 31), 7.0);
    assert_eq!(editor.cursor.range.unwrap().axes(16), [15..=15, 0..=1]);
    assert_eq!(values(&editor), before);
    editor.undo();
    assert_eq!(editor.image.bytes(), before_paste);

    let last = parameter.count() - 1;
    editor.cursor.select(last, false);
    frame(
        &mut editor,
        &ctx,
        vec![egui::Event::Paste("5 6\n7 8".into())],
    );
    assert!(editor.error.is_none());
    assert_eq!(current(&editor.image, parameter, last), 5.0);
    assert_eq!(editor.cursor.range.unwrap().axes(16), [15..=15, 15..=15]);
    editor.undo();
    assert_eq!(editor.image.bytes(), before_paste);
    editor.undo();
    assert!(!editor.dirty());
}

#[test]
fn pasting_a_block_into_a_mapped_table_is_atomic() {
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, None, None);
    let entry = editor
        .catalog
        .entries()
        .iter()
        .position(|entry| entry.address == Some(0x83BA))
        .unwrap();
    editor.select(entry);
    let calibration = editor.catalog.entries()[entry]
        .numeric(&editor.image)
        .unwrap();
    let columns = calibration.shape()[0];
    let values = |image: &Image| {
        [0, 1, columns, columns + 1].map(|index| calibration.value(image, index).unwrap())
    };
    let before = values(&editor.image);
    let output = frame(
        &mut editor,
        &ctx,
        vec![egui::Event::Paste("0.25\t0,75\n0.5\t0.125".into())],
    );
    assert_eq!(values(&editor.image), [0.25, 0.75, 0.5, 0.125]);
    let cell = |label: &str| {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text)
                    if text.galley.text() == label && (255.0..1150.0).contains(&text.pos.x) =>
                {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap()
    };
    drag_grid(
        &mut editor,
        &ctx,
        cell(&labels::format_table_value(0.25)),
        cell(&labels::format_table_value(0.125)),
    );
    assert_eq!(editor.cursor.range.unwrap().axes(columns), [0..=1, 0..=1]);
    assert_eq!(editor.cursor.index, columns + 1);
    editor.undo();
    assert_eq!(values(&editor.image), before);
    assert!(!editor.image.can_undo());
    frame(
        &mut editor,
        &ctx,
        vec![egui::Event::Paste("0.25 NaN".into())],
    );
    assert!(editor.error.is_some());
    assert_eq!(values(&editor.image), before);
    assert!(!editor.image.can_undo());
}

#[test]
fn footer_shows_file_details_and_opens_checksums_on_click() {
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, None, None);
    let text_position = |output: &egui::FullOutput, label: &str| {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
    };

    let output = frame(&mut editor, &ctx, Vec::new());
    let status = text_position(&output, "Суммы сходятся").unwrap();
    for label in [
        "Встроенный пример · J5v05l19.bin",
        "Открыть BIN…",
        "Карта · J5V05L19_738.j5",
        "CTP 3.21.0738",
    ] {
        let position = text_position(&output, label).unwrap();
        assert!(position.y > 850.0);
    }
    assert!(text_position(&output, "Контрольные суммы").is_none());

    frame(
        &mut editor,
        &ctx,
        vec![
            egui::Event::PointerMoved(status),
            pointer_button(status, true),
        ],
    );
    frame(&mut editor, &ctx, vec![pointer_button(status, false)]);
    let output = frame(&mut editor, &ctx, Vec::new());
    let title = text_position(&output, "Контрольные суммы").unwrap();
    assert!(title.y < status.y);
    assert!(text_position(&output, "Flash").is_some());
    assert!(text_position(&output, "В BIN").is_some());
    assert!(text_position(&output, "Расчёт").is_some());
}

#[test]
fn dragging_along_a_curve_table_selects_a_contiguous_range() {
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, None, None);
    editor.select_parameter(Parameter::Idle, 0);
    let output = frame(&mut editor, &ctx, Vec::new());
    let cell_below = |label: &str| {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => Some(
                    text.pos + text.galley.size() * 0.5 + egui::vec2(0.0, style::CONTROL_HEIGHT),
                ),
                _ => None,
            })
            .unwrap()
    };
    let coordinate = |index| {
        format!(
            "{} °C",
            janvar_editor::firmware::idle_temperature(index).unwrap()
        )
    };
    drag_grid(
        &mut editor,
        &ctx,
        cell_below(&coordinate(1)),
        cell_below(&coordinate(4)),
    );
    assert_eq!(
        editor.cursor.range.unwrap().axes(Parameter::Idle.count()),
        [1..=4, 0..=0]
    );
}

#[test]
fn typing_on_a_selected_table_cell_can_be_cancelled_or_applied() {
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, None, None);
    editor.select_parameter(Parameter::Ignition, 17);
    frame(&mut editor, &ctx, Vec::new());
    assert_eq!(editor.cached_change_count(), 0);

    frame(&mut editor, &ctx, vec![egui::Event::Text("-25,3".into())]);
    assert_eq!(editor.input, "-25,3");
    assert!(!editor.dirty());
    frame(&mut editor, &ctx, vec![key(Key::Escape)]);
    assert_eq!(editor.input, "21.0");
    assert!(!editor.dirty());

    frame(&mut editor, &ctx, vec![egui::Event::Text("-25,3".into())]);
    frame(&mut editor, &ctx, vec![key(Key::Enter)]);
    assert_eq!(editor.input, "-25.5");
    assert_eq!(editor.cached_change_count(), 1);
    editor.undo();
    assert_eq!(editor.cached_change_count(), 0);
    editor.redo();
    assert_eq!(editor.cached_change_count(), 1);
}

#[test]
fn focused_ignition_cell_moves_selection_and_focus_with_arrow_keys() {
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, None, None);
    editor.select_parameter(Parameter::Ignition, 17);
    let output = frame(&mut editor, &ctx, Vec::new());
    let position = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if text.galley.text() == "21.0" && (260.0..450.0).contains(&text.pos.x) =>
            {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .expect("first ignition cell");
    frame(
        &mut editor,
        &ctx,
        vec![
            egui::Event::PointerMoved(position),
            pointer_button(position, true),
        ],
    );
    frame(&mut editor, &ctx, vec![pointer_button(position, false)]);
    assert_eq!(editor.cursor.index, 0);
    assert!(cells::grid_has_focus(&ctx));
    let old_focus = ctx.memory(|memory| memory.focused());
    frame(&mut editor, &ctx, vec![key(Key::ArrowRight)]);
    assert_eq!(editor.cursor.index, 1);
    assert!(cells::grid_has_focus(&ctx));
    assert_ne!(ctx.memory(|memory| memory.focused()), old_focus);
}

#[test]
fn read_only_bin_reports_checksum_mismatch_and_offers_map_picker() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("readonly.bin");
    let mut bytes = demo::SAMPLE.to_vec();
    bytes[0x600a..0x600e].copy_from_slice(b"J5.1");
    bytes[0x6020..0x6028].copy_from_slice(b"J5REVIEW");
    bytes[0x80] ^= 1;
    std::fs::write(&path, bytes).unwrap();
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, Some(path), None);
    assert!(!editor.image.can_edit_map());
    assert!(editor.image.checksums().iter().any(|sum| !sum.valid()));
    let output = frame(&mut editor, &ctx, Vec::new());
    for label in ["Суммы не сходятся · только просмотр", "Выбрать карту…"]
    {
        assert!(
            output.shapes.iter().any(|shape| matches!(
                &shape.shape, egui::Shape::Text(text) if text.galley.text() == label
            )),
            "Missing {label}"
        );
    }
}

#[test]
fn mapped_curve_supports_keyboard_entry_and_one_undo_per_drag() {
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, None, None);
    let index = editor
        .catalog
        .entries()
        .iter()
        .position(|entry| entry.id == [0x75, 0x92, 0x95, 0x6F])
        .unwrap();
    editor.select(index);
    let output = frame(&mut editor, &ctx, Vec::new());
    assert!(editor.parameter().is_none());
    assert_eq!(editor.cursor.index, 0);
    frame(&mut editor, &ctx, vec![key(Key::ArrowRight)]);
    assert_eq!(editor.cursor.index, 1);
    frame(&mut editor, &ctx, vec![key(Key::ArrowLeft)]);
    assert_eq!(editor.cursor.index, 0);
    assert!(!output.shapes.iter().any(|shape| matches!(
        &shape.shape, egui::Shape::Text(text) if text.galley.text().starts_with("X  ")
    )));
    let apply_labels: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Применить" => {
                Some(text.pos.x)
            }
            _ => None,
        })
        .collect();
    assert_eq!(apply_labels.len(), 1);
    assert!(apply_labels[0] > 1100.0);
    assert!(!output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Circle(circle) if circle.radius == 4.8
    )));
    let graph_tab = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "График 2D" => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap();
    frame(
        &mut editor,
        &ctx,
        vec![
            egui::Event::PointerMoved(graph_tab),
            pointer_button(graph_tab, true),
        ],
    );
    let output = frame(&mut editor, &ctx, vec![pointer_button(graph_tab, false)]);
    assert!(editor.view == View::Graph);
    assert!(!output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Circle(circle) if circle.fill == style::SELECTED_CELL
    )));
    let point = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Circle(circle)
                if circle.fill == style::MINT
                    && circle.radius == style::plot::CURVE_POINT_RADIUS =>
            {
                Some(circle.center)
            }
            _ => None,
        })
        .expect("first curve point");
    let target = point - egui::vec2(0.0, 40.0);
    frame(
        &mut editor,
        &ctx,
        vec![
            egui::Event::PointerMoved(point),
            pointer_button(point, true),
        ],
    );
    frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(target)]);
    assert!(!editor.dirty());
    frame(&mut editor, &ctx, vec![pointer_button(target, false)]);
    assert_eq!(editor.change_count(), 1);
    editor.undo();
    assert!(!editor.image.can_undo());
    assert!(!editor.dirty());

    frame(&mut editor, &ctx, vec![egui::Event::Text("100".into())]);
    frame(&mut editor, &ctx, vec![key(Key::Escape)]);
    assert!(!editor.dirty());
    frame(&mut editor, &ctx, vec![egui::Event::Text("100".into())]);
    frame(&mut editor, &ctx, vec![key(Key::Enter)]);
    let calibration = editor.catalog.entries()[index]
        .numeric(&editor.image)
        .unwrap();
    assert_eq!(
        calibration.value(&editor.image, 0),
        Some(35.0 * calibration.step())
    );
}

#[test]
fn editing_a_surface_node_through_inspector_updates_the_grid() {
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, None, None);
    editor.select_parameter(Parameter::Ignition, 17);
    frame(&mut editor, &ctx, Vec::new());

    editor.view = View::Surface;
    editor.input.clear();
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(inspector::INPUT_ID)));
    frame(&mut editor, &ctx, vec![egui::Event::Text("-25,3".into())]);
    assert_eq!(editor.input, "-25,3");
    frame(
        &mut editor,
        &ctx,
        vec![egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert_eq!(editor.image.bytes()[0x6AD9], 0xCD);
    assert_eq!(editor.change_count(), 1);

    editor.view = View::Data;
    frame(&mut editor, &ctx, Vec::new());
    assert_eq!(editor.input, "-25.5");
    assert_eq!(editor.cursor.index, 17);
    editor.undo();
    assert_eq!(editor.input, "21.0");
}

#[test]
fn mapped_table_inspector_uses_shared_controls_and_nudges_one_cell() {
    let context = egui::Context::default();
    let mut editor = Editor::new(&context, None, None);
    let index = editor
        .catalog
        .entries()
        .iter()
        .position(|entry| entry.address == Some(0x8E2A))
        .unwrap();
    editor.select(index);
    let calibration = editor.catalog.entries()[index]
        .numeric(&editor.image)
        .unwrap();
    let initial_value = calibration.value(&editor.image, 0).unwrap();
    let next_cell = calibration.value(&editor.image, 1);
    let output = frame(&mut editor, &context, Vec::new());
    let position = |label: &str| {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
    };
    for label in ["Выбранная ячейка", "Применить", "Все точки"] {
        assert!(position(label).is_some(), "Missing {label}");
    }
    for label in ["Адрес", "Байт", "Байты"] {
        assert!(position(label).is_none(), "Unexpected {label}");
    }
    let plus = position("+").unwrap();
    frame(
        &mut editor,
        &context,
        vec![egui::Event::PointerMoved(plus), pointer_button(plus, true)],
    );
    frame(&mut editor, &context, vec![pointer_button(plus, false)]);
    assert_eq!(
        calibration.value(&editor.image, 0),
        Some(initial_value + calibration.step())
    );
    assert_eq!(calibration.value(&editor.image, 1), next_cell);
    editor.undo();
    assert_eq!(calibration.value(&editor.image, 0), Some(initial_value));
}

#[test]
fn passport_and_checkbox_groups_render_and_appear_in_changes() {
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, None, None);
    assert!(editor.view == View::Passport);
    editor.select_parameter(Parameter::Ignition, 17);
    let output = frame(&mut editor, &ctx, Vec::new());
    for label in ["Смещение в J5", "Начало в BIN", "Единицы в J5"] {
        assert!(!output.shapes.iter().any(|shape| matches!(
            &shape.shape, egui::Shape::Text(text) if text.galley.text() == label
        )));
    }
    editor.view = View::Passport;
    let output = frame(&mut editor, &ctx, Vec::new());
    assert!(!output.shapes.iter().any(|shape| matches!(
        &shape.shape, egui::Shape::Text(text) if text.galley.text().contains("· ASCII ·")
    )));
    let hardware_number = editor
        .image
        .passport(PassportField::HardwareNumber)
        .unwrap();
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape, egui::Shape::Text(text)
            if text.galley.text() == hardware_number
                && shape.clip_rect.contains_rect(text.visual_bounding_rect())
    )));
    editor
        .image
        .set_passport(PassportField::EngineType, "SAMARA")
        .unwrap();

    let configuration = editor
        .catalog
        .entries()
        .iter()
        .position(|entry| entry.id == [0x23, 0x8E, 0x74, 0x26])
        .unwrap();
    editor.select(configuration);
    frame(&mut editor, &ctx, Vec::new());
    editor.image.set_flag(0x6051, 1, false).unwrap();
    assert_eq!(editor.change_count(), 2);

    editor.view = View::Changes;
    frame(&mut editor, &ctx, Vec::new());
    editor.undo();
    assert_eq!(editor.change_count(), 1);
    editor.undo();
    assert!(!editor.dirty());
}
