use super::*;
use janvar_editor::firmware::Parameter;

fn send_key(
    editor: &mut Editor,
    context: &egui::Context,
    key: Key,
    modifiers: Modifiers,
    pressed: bool,
) {
    let input = egui::RawInput {
        events: vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            },
        ],
        ..Default::default()
    };
    context
        .run_pass(input, |ctx| editor.input_events(ctx))
        .drop_without_applying_deltas();
}

#[test]
fn ecu_menu_opens_the_workflow_before_starting_an_operation() {
    let context = egui::Context::default();
    let mut editor = Editor::new(&context, None, None);
    assert_eq!(ECU.len(), 7);
    let command = Command::Ecu(programming::Action::PrepareFlash);
    assert!(command.enabled(&editor));
    command.run(&mut editor);
    assert!(editor.programming.active());
    assert!(!editor.programming.running());
    assert!(!Command::Ecu(programming::Action::ClearFlash).enabled(&editor));
    context
        .run_ui(egui::RawInput::default(), |ui| editor.draw(ui))
        .drop_without_applying_deltas();
}

#[test]
fn d_switches_table_views_and_ignores_repeat_and_text_focus() {
    let context = egui::Context::default();
    let mut editor = Editor::new(&context, None, None);
    editor.select_parameter(Parameter::Ignition, 17);
    send_key(&mut editor, &context, Key::D, Modifiers::NONE, true);
    assert!(editor.view == View::Surface);
    assert_eq!(editor.cursor.index, 17);
    send_key(&mut editor, &context, Key::D, Modifiers::NONE, true);
    assert!(editor.view == View::Surface);
    send_key(&mut editor, &context, Key::D, Modifiers::NONE, false);
    send_key(&mut editor, &context, Key::D, Modifiers::NONE, true);
    assert!(editor.view == View::Data);

    editor.select_parameter(Parameter::Idle, 24);
    send_key(&mut editor, &context, Key::D, Modifiers::NONE, false);
    send_key(&mut editor, &context, Key::D, Modifiers::SHIFT, true);
    assert!(editor.view == View::Data);
    send_key(&mut editor, &context, Key::D, Modifiers::SHIFT, false);
    send_key(&mut editor, &context, Key::D, Modifiers::NONE, true);
    assert!(editor.view == View::Graph);
    assert_eq!(editor.cursor.index, 24);

    send_key(&mut editor, &context, Key::D, Modifiers::NONE, false);
    context
        .run_ui(egui::RawInput::default(), |ui| editor.draw(ui))
        .drop_without_applying_deltas();
    context.memory_mut(|memory| {
        memory.request_focus(egui::Id::unique(crate::ui::inspector::INPUT_ID));
    });
    send_key(&mut editor, &context, Key::D, Modifiers::NONE, true);
    assert!(editor.view == View::Graph);
}

#[test]
fn undo_redo_and_save_as_shortcuts_dispatch_their_commands() {
    let context = egui::Context::default();
    let mut editor = Editor::new(&context, None, None);
    editor.image.set(Parameter::FanOn, 0, 42.0).unwrap();
    context.memory_mut(|memory| memory.request_focus(egui::Id::unique("table cell")));

    send_key(&mut editor, &context, Key::Z, Modifiers::COMMAND, true);
    assert!(!editor.dirty());
    send_key(&mut editor, &context, Key::Z, Modifiers::COMMAND, false);
    send_key(
        &mut editor,
        &context,
        Key::Z,
        Modifiers::COMMAND | Modifiers::SHIFT,
        true,
    );
    assert!(editor.dirty());

    send_key(
        &mut editor,
        &context,
        Key::S,
        Modifiers::COMMAND | Modifiers::SHIFT,
        true,
    );
    assert!(matches!(editor.pending, Some(FileAction::SaveAs)));
}

#[test]
fn save_shortcut_writes_to_the_open_bin() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("current.bin");
    std::fs::write(&path, crate::demo::SAMPLE).unwrap();
    let context = egui::Context::default();
    let mut editor = Editor::new(&context, None, None);
    assert!(!Command::Save.enabled(&editor));
    assert!(Command::SaveAs.enabled(&editor));

    editor.open_bin(path.clone()).unwrap();
    editor.image.set(Parameter::FanOn, 0, 42.0).unwrap();
    send_key(&mut editor, &context, Key::S, Modifiers::COMMAND, true);
    assert!(matches!(editor.pending, Some(FileAction::Save)));
    context
        .run_pass(egui::RawInput::default(), |ctx| editor.handle_actions(ctx))
        .drop_without_applying_deltas();
    assert!(editor.error.is_none());
    assert!(!editor.dirty());
    assert_eq!(std::fs::read(&path).unwrap(), editor.image.to_bin());
}

#[test]
fn view_menu_switches_curve_views_without_moving_the_selected_node() {
    let context = egui::Context::default();
    let mut editor = Editor::new(&context, None, None);
    assert!(!Command::Graph2D.enabled(&editor));

    editor.select_parameter(Parameter::Idle, 24);
    assert!(editor.view == View::Data);
    Command::Graph2D.run(&mut editor);
    assert!(editor.view == View::Graph);
    assert_eq!(editor.cursor.index, 24);
    Command::Table2D.run(&mut editor);
    assert!(editor.view == View::Data);
    assert_eq!(editor.cursor.index, 24);
}

#[test]
fn save_overwrites_the_open_bin_and_updates_the_saved_baseline() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("current.bin");
    std::fs::write(&path, crate::demo::SAMPLE).unwrap();
    let context = egui::Context::default();
    let mut editor = Editor::new(&context, Some(path.clone()), None);
    editor.image.set(Parameter::FanOn, 0, 42.0).unwrap();

    send_key(&mut editor, &context, Key::S, Modifiers::COMMAND, true);
    context
        .run_ui(egui::RawInput::default(), |ui| editor.draw(ui))
        .drop_without_applying_deltas();

    let saved = janvar_editor::firmware::open(&path).unwrap();
    assert_eq!(saved.value(Parameter::FanOn, 0), Some(42.0));
    assert!(saved.checksums().iter().all(|sum| sum.valid()));
    assert!(!editor.dirty());
    assert!(editor.error.is_none());
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
fn quitting_from_menu_uses_the_unsaved_changes_confirmation() {
    let context = egui::Context::default();
    let mut editor = Editor::new(&context, None, None);
    editor.image.set(Parameter::FanOn, 0, 42.0).unwrap();
    Command::Quit.run(&mut editor);
    context
        .run_ui(egui::RawInput::default(), |ui| editor.draw(ui))
        .drop_without_applying_deltas();
    assert!(matches!(editor.confirm, Some(FileAction::Close)));
    assert!(!editor.allow_close);
    assert!(editor.dirty());
}
