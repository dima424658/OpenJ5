use crate::ui::style;
#[cfg(target_os = "macos")]
mod native;

#[cfg(target_os = "macos")]
pub(super) use native::NativeMenu;

use super::{Editor, FileAction, View, programming, theme};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use janvar_editor::firmware::CalibrationKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    OpenBin,
    EditLinks,
    EditDirectories,
    Save,
    SaveAs,
    Quit,
    Undo,
    Redo,
    Table2D,
    Graph2D,
    ToggleView,
    Changes,
    Rom,
    Ecu(programming::Action),
}

const FILE: &[Command] = &[
    Command::OpenBin,
    Command::Save,
    Command::SaveAs,
    Command::EditDirectories,
    Command::EditLinks,
];
const EDIT: &[Command] = &[Command::Undo, Command::Redo];
const VIEW: &[Command] = &[
    Command::Table2D,
    Command::Graph2D,
    Command::ToggleView,
    Command::Changes,
    Command::Rom,
];
const ECU: &[Command] = &[
    Command::Ecu(programming::Action::ReadFlash),
    Command::Ecu(programming::Action::WriteFlash),
    Command::Ecu(programming::Action::ClearFlash),
    Command::Ecu(programming::Action::ReadEeprom),
    Command::Ecu(programming::Action::WriteEeprom),
    Command::Ecu(programming::Action::ClearEeprom),
    Command::Ecu(programming::Action::PrepareFlash),
];
const GROUPS: &[(&str, &[Command])] = &[
    ("Файл", FILE),
    ("Правка", EDIT),
    ("Вид", VIEW),
    ("ЭБУ", ECU),
];

impl Command {
    fn label(self) -> &'static str {
        match self {
            Self::OpenBin => "Открыть BIN…",
            Self::EditLinks => "Редактировать базу калибровок…",
            Self::EditDirectories => "Каталоги…",
            Self::Save => "Сохранить",
            Self::SaveAs => "Сохранить как…",
            Self::Quit => "Выйти",
            Self::Undo => "Отменить правку",
            Self::Redo => "Повторить правку",
            Self::Table2D => "Таблица",
            Self::Graph2D => "График 2D",
            Self::ToggleView => "Переключить вид",
            Self::Changes => "Изменения",
            Self::Rom => "Защита калибровок",
            Self::Ecu(action) => action.label(),
        }
    }

    fn shortcut(self) -> Option<KeyboardShortcut> {
        let (modifiers, key) = match self {
            Self::OpenBin => (Modifiers::COMMAND, Key::O),
            Self::Save => (Modifiers::COMMAND, Key::S),
            Self::SaveAs => (Modifiers::COMMAND | Modifiers::SHIFT, Key::S),
            Self::Quit => (Modifiers::COMMAND, Key::Q),
            Self::Undo => (Modifiers::COMMAND, Key::Z),
            Self::Redo => (Modifiers::COMMAND | Modifiers::SHIFT, Key::Z),
            Self::ToggleView => (Modifiers::NONE, Key::D),
            _ => return None,
        };
        Some(KeyboardShortcut::new(modifiers, key))
    }

    fn enabled(self, editor: &Editor) -> bool {
        if editor.confirm.is_some()
            || editor.error.is_some()
            || editor.programming.active()
            || editor.links_dialog.is_some()
            || editor.directories_dialog
        {
            return false;
        }
        match self {
            Self::Save => {
                editor
                    .image
                    .as_ref()
                    .is_some_and(janvar_editor::firmware::Image::can_edit_map)
                    && editor.current_path().is_some()
            }
            Self::SaveAs => editor
                .image
                .as_ref()
                .is_some_and(janvar_editor::firmware::Image::can_edit_map),
            Self::Undo => editor
                .image
                .as_ref()
                .is_some_and(janvar_editor::firmware::Image::can_undo),
            Self::Redo => editor
                .image
                .as_ref()
                .is_some_and(janvar_editor::firmware::Image::can_redo),
            Self::Changes | Self::Rom => editor.image.is_some(),
            Self::ToggleView => alternate_view(editor).is_some(),
            Self::Table2D | Self::Graph2D => {
                editor.calibration_kind() == Some(CalibrationKind::Table2D)
            }
            _ => true,
        }
    }

    fn run(self, editor: &mut Editor) {
        if !self.enabled(editor) {
            return;
        }
        match self {
            Self::OpenBin => editor.request(FileAction::OpenBin),
            Self::EditLinks => editor.request(FileAction::EditLinks),
            Self::EditDirectories => editor.request(FileAction::EditDirectories),
            Self::Save => editor.request(FileAction::Save),
            Self::SaveAs => editor.request(FileAction::SaveAs),
            Self::Quit => editor.request(FileAction::Close),
            Self::Undo => editor.undo(),
            Self::Redo => editor.redo(),
            Self::Table2D => editor.view = View::Data,
            Self::Graph2D => editor.view = View::Graph,
            Self::ToggleView => {
                if let Some(view) = alternate_view(editor) {
                    editor.view = view;
                }
            }
            Self::Changes => editor.view = View::Changes,
            Self::Rom => editor.view = View::Rom,
            Self::Ecu(action) => editor.programming.open(action),
        }
    }
}

fn alternate_view(editor: &Editor) -> Option<View> {
    match (editor.calibration_kind(), editor.view) {
        (Some(CalibrationKind::Table2D), View::Data) => Some(View::Graph),
        (Some(CalibrationKind::Table3D), View::Data) => Some(View::Surface),
        (Some(CalibrationKind::Table2D), View::Graph)
        | (Some(CalibrationKind::Table3D), View::Surface) => Some(View::Data),
        _ => None,
    }
}

pub(super) fn has_native_menu(editor: &Editor) -> bool {
    #[cfg(target_os = "macos")]
    {
        editor.native_menu.is_some()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = editor;
        false
    }
}

pub(super) fn shortcut(editor: &mut Editor, state: &mut egui::InputState, editing: bool) -> bool {
    if !editing && Command::ToggleView.enabled(editor) && consume_view_key(state) {
        Command::ToggleView.run(editor);
        return true;
    }
    // macOS handles file and app shortcuts through the native menu when installed.
    let commands: &[Command] = match (has_native_menu(editor), editing) {
        (true, true) => &[],
        (true, false) => &[Command::Redo, Command::Undo],
        (false, true) => &[
            Command::SaveAs,
            Command::OpenBin,
            Command::Save,
            Command::Quit,
        ],
        (false, false) => &[
            Command::SaveAs,
            Command::OpenBin,
            Command::Save,
            Command::Quit,
            Command::Redo,
            Command::Undo,
        ],
    };
    for &command in commands {
        if let Some(shortcut) = command.shortcut()
            && state.consume_shortcut(&shortcut)
        {
            command.run(editor);
            return true;
        }
    }
    false
}

fn consume_view_key(state: &mut egui::InputState) -> bool {
    let mut pressed = false;
    state.events.retain(|event| {
        if let egui::Event::Key {
            key: Key::D,
            modifiers: Modifiers::NONE,
            pressed: true,
            repeat,
            ..
        } = event
        {
            pressed |= !repeat;
            false
        } else {
            true
        }
    });
    pressed
}

pub(super) fn show(editor: &mut Editor, root: &mut egui::Ui) {
    #[cfg(target_os = "macos")]
    if let Some(native) = &editor.native_menu {
        let commands = native.commands();
        for command in commands {
            command.run(editor);
        }
        return;
    }

    egui::Panel::top("application menu")
        .frame(theme::panel(style::PANEL, style::MENU_MARGIN))
        .show(root, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                for &(label, commands) in GROUPS {
                    ui.menu_button(label, |ui| {
                        for &command in commands {
                            if command == Command::EditLinks {
                                ui.separator();
                                item(ui, editor, Command::Quit);
                                ui.separator();
                            }
                            item(ui, editor, command);
                        }
                    });
                }
            });
        });
}

fn item(ui: &mut egui::Ui, editor: &mut Editor, command: Command) {
    let mut button = egui::Button::new(command.label());
    if let Some(shortcut) = command.shortcut() {
        button = button.shortcut_text(ui.ctx().format_shortcut(&shortcut));
    }
    if ui.add_enabled(command.enabled(editor), button).clicked() {
        command.run(editor);
        ui.close();
    }
}

#[cfg(test)]
#[path = "tests/menu.rs"]
mod tests;
