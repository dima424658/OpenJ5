mod calibration;
mod chrome;
mod firmware;
mod menu;
mod navigation;
pub(crate) mod style;
mod theme;

use self::calibration::{cells, flags, labels, mapped, surface::Surface};
use self::firmware::{directories, links, passport, programming};
use self::navigation::{Navigation, Target};
use self::style::{ACCENT, BG, MUTED, PANEL};
use eframe::egui::{self, Key, Modifiers, RichText};
use janvar_editor::firmware::{CalibrationKind, Image, PassportField};
use janvar_editor::j5::{Catalog, Flag};
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Selection {
    Cell { index: usize, edit: bool },
    Range(cells::CellRange),
}

impl Selection {
    fn apply(self, cursor: &mut cells::Cursor, extend: bool) -> Option<usize> {
        match self {
            Self::Cell { index, edit } => {
                cursor.select(index, extend);
                (edit && !extend).then_some(index)
            }
            Self::Range(range) => {
                cursor.select_range(range);
                None
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Data,
    Graph,
    Surface,
    Changes,
    Rom,
    Passport,
}

impl View {
    fn is_calibration(self) -> bool {
        matches!(self, Self::Data | Self::Graph | Self::Surface)
    }
}

enum FileAction {
    OpenBin,
    PickMap,
    EditLinks,
    EditDirectories,
    Load(PathBuf),
    Save,
    SaveAs,
    Close,
}

pub struct Editor {
    #[cfg(target_os = "macos")]
    native_menu: Option<menu::NativeMenu>,
    image: Option<Image>,
    catalog: Catalog,
    reference_0738: Option<Catalog>,
    links_path: Option<PathBuf>,
    links_dialog: Option<links::Dialog>,
    directories: directories::Directories,
    directories_dialog: bool,
    catalog_source: String,
    navigation: Navigation,
    mapped: mapped::MappedEditor,
    passport: passport::Passport,
    surface: Surface,
    selected: usize,
    cursor: cells::Cursor,
    change_count_cache: Option<(u64, usize)>,
    text_edit_was_focused: bool,
    view: View,
    batch_input: String,
    source: Option<PathBuf>,
    destination: Option<PathBuf>,
    pending: Option<FileAction>,
    confirm: Option<FileAction>,
    allow_close: bool,
    notice: Option<String>,
    error: Option<String>,
    programming: programming::Programming,
}

impl Editor {
    pub fn new(
        context: &egui::Context,
        path: Option<PathBuf>,
        storage: Option<&dyn eframe::Storage>,
    ) -> Self {
        theme::install(context);
        let catalog = Catalog::empty();
        let mut editor = Self {
            #[cfg(target_os = "macos")]
            native_menu: None,
            image: None,
            passport: passport::Passport::default(),
            navigation: Navigation::new(&catalog),
            catalog,
            reference_0738: None,
            links_path: storage
                .and_then(|storage| eframe::get_value::<Option<PathBuf>>(storage, "ctp_lin"))
                .flatten(),
            links_dialog: None,
            directories: directories::Directories::load(storage),
            directories_dialog: false,
            mapped: mapped::MappedEditor::default(),
            catalog_source: String::new(),
            surface: Surface::default(),
            selected: 0,
            cursor: cells::Cursor::default(),
            change_count_cache: None,
            text_edit_was_focused: false,
            view: View::Passport,
            batch_input: String::new(),
            source: None,
            destination: None,
            pending: None,
            confirm: None,
            allow_close: false,
            notice: None,
            error: None,
            programming: programming::Programming::default(),
        };
        if let Some(path) = path {
            editor.error = editor.open_bin(path).err();
        }
        editor
    }

    #[cfg(target_os = "macos")]
    pub fn install_menu(&mut self, context: &egui::Context) {
        match menu::NativeMenu::install(context) {
            Ok(menu) => {
                menu.update(self);
                self.native_menu = Some(menu);
            }
            Err(error) => eprintln!("Не удалось создать системное меню: {error}"),
        }
    }

    fn set_catalog(&mut self, catalog: Catalog, name: String) {
        self.change_count_cache = None;
        self.navigation = Navigation::new(&catalog);
        self.catalog = catalog;
        self.catalog_source = name;
        self.select(0);
    }

    fn calibration_kind(&self) -> Option<CalibrationKind> {
        self.catalog
            .entries()
            .get(self.selected)
            .and_then(|entry| entry.calibration_kind())
    }

    fn select(&mut self, index: usize) {
        self.selected = index;
        self.cursor = cells::Cursor::default();
        self.view = View::Data;
        self.batch_input.clear();
        self.mapped.reset();
    }

    fn undo(&mut self) {
        if self.image.as_mut().is_some_and(Image::undo) {
            self.sync_editors();
        }
    }

    fn redo(&mut self) {
        if self.image.as_mut().is_some_and(Image::redo) {
            self.sync_editors();
        }
    }

    fn sync_editors(&mut self) {
        if let Some(image) = &self.image {
            self.passport.sync(image);
        }
        self.mapped.reset();
    }

    fn dirty(&self) -> bool {
        self.image.as_ref().is_some_and(Image::has_changes)
    }

    fn change_count(&self) -> usize {
        self.changed_flags().count()
            + self.changed_cells().len()
            + self.changed_passport().count()
            + usize::from(
                self.image
                    .as_ref()
                    .is_some_and(|image| image.rom_mode() != image.saved_rom_mode()),
            )
    }

    fn cached_change_count(&mut self) -> usize {
        let Some(image) = &self.image else {
            return 0;
        };
        let revision = image.revision();
        if let Some((cached_revision, count)) = self.change_count_cache
            && revision == cached_revision
        {
            return count;
        }
        let count = self.change_count();
        self.change_count_cache = Some((revision, count));
        count
    }

    fn changed_cells(&self) -> Vec<(usize, usize, usize, f64, f64)> {
        let Some(image) = self.image.as_ref().filter(|image| image.has_changes()) else {
            return Vec::new();
        };
        let mut changes = Vec::new();
        let mut seen = BTreeSet::new();
        for (entry_index, entry) in self.catalog.entries().iter().enumerate() {
            if entry.kind == janvar_editor::j5::Kind::Bitfield {
                continue;
            }
            let Ok(calibration) = entry.numeric(image) else {
                continue;
            };
            for cell in 0..calibration.count() {
                let address = calibration.byte_address(cell).expect("valid cell");
                let saved = calibration.saved_value(image, cell).expect("valid cell");
                let current = calibration.value(image, cell).expect("valid cell");
                if saved != current && seen.insert(address) {
                    changes.push((entry_index, cell, address, saved, current));
                }
            }
        }
        changes
    }

    fn changed_flags(&self) -> impl Iterator<Item = (usize, &Flag)> {
        let mut seen = BTreeSet::new();
        self.catalog
            .entries()
            .iter()
            .enumerate()
            .flat_map(|(index, entry)| entry.flags.iter().map(move |flag| (index, flag)))
            .filter(move |(_, flag)| {
                self.image.as_ref().is_some_and(|image| {
                    image.flag(flag.address, flag.bit) != image.saved_flag(flag.address, flag.bit)
                        && seen.insert((flag.address, flag.bit))
                })
            })
    }

    fn changed_passport(&self) -> impl Iterator<Item = PassportField> {
        PassportField::ALL.into_iter().filter(|&field| {
            self.image
                .as_ref()
                .is_some_and(|image| image.passport(field) != image.saved_passport(field))
        })
    }

    fn input_events(&mut self, context: &egui::Context) {
        if context.input(|state| state.viewport().close_requested()) {
            if self.programming.running() {
                context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            } else if self.dirty() && !self.allow_close {
                context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.request(FileAction::Close);
            }
        }
        if self.confirm.is_some()
            || self.error.is_some()
            || self.programming.active()
            || self.links_dialog.is_some()
            || self.directories_dialog
        {
            return;
        }

        #[cfg(target_os = "macos")]
        if self.pending.is_none()
            && let Some(path) = crate::macos::take_document_path()
        {
            self.request(FileAction::Load(path));
        }

        if self.pending.is_none()
            && let Some(path) = context.input(|state| {
                state
                    .raw
                    .dropped_files
                    .iter()
                    .map(|file| file.path())
                    .find(|path| !path.as_os_str().is_empty())
                    .map(|path| path.to_owned())
            })
        {
            self.request(FileAction::Load(path));
        }
        if self.view.is_calibration() && starts_numeric_input(context) {
            self.start_table_input(context);
        }
        let editing = text_edit_focused(context);
        if !editing {
            if self.view == View::Data
                && !self.text_edit_was_focused
                && context.input(|input| input.key_pressed(Key::Escape))
            {
                self.cursor.range = None;
            }
            self.table_clipboard(context);
        }
        let keyboard_in_use = context.egui_wants_keyboard_input();
        let grid_has_focus = self.view.is_calibration() && cells::grid_has_focus(context);
        let movement = context.input_mut(|state| {
            if !menu::shortcut(self, state, editing)
                && (!keyboard_in_use || grid_has_focus)
                && self.view.is_calibration()
            {
                self.move_cell(state)
            } else {
                None
            }
        });
        if grid_has_focus && let Some(moved) = movement {
            context.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
            if moved {
                cells::move_grid_focus(context);
            }
        }
    }

    fn start_table_input(&mut self, context: &egui::Context) {
        if let Some(entry) = self.catalog.entries().get(self.selected)
            && entry.flags.is_empty()
            && let Some(image) = self.image.as_ref()
            && let Ok(calibration) = entry.numeric(image)
            && calibration.writable(image)
        {
            self.mapped
                .start_input(context, entry.offset, self.cursor.index);
        }
    }

    fn move_cell(&mut self, input: &mut egui::InputState) -> Option<bool> {
        let key = [
            Key::ArrowRight,
            Key::ArrowLeft,
            Key::ArrowDown,
            Key::ArrowUp,
        ]
        .into_iter()
        .find(|key| input.key_pressed(*key))?;
        let table = self.numeric_table()?;
        if !input.consume_key(Modifiers::NONE, key) {
            return None;
        }
        let (columns, rows) = cells::dimensions(&table);
        let index = self.cursor.index.min(columns * rows - 1);
        let row = index / columns;
        let column = index % columns;
        let next = match key {
            Key::ArrowRight if column + 1 < columns => index + 1,
            Key::ArrowLeft if column > 0 => index - 1,
            Key::ArrowDown if row + 1 < rows => index + columns,
            Key::ArrowUp if row > 0 => index - columns,
            _ => index,
        };
        if index != next {
            self.cursor
                .select(next, self.view == View::Data && input.modifiers.shift);
        }
        Some(index != next)
    }

    fn workbench(&mut self, ui: &mut egui::Ui) {
        if self.image.is_none() {
            ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                ui.add_space((ui.available_height() - style::CONTROL_HEIGHT).max(0.0) / 2.0);
                if ui.add(theme::primary("Открыть BIN…")).clicked() {
                    self.request(FileAction::OpenBin);
                }
            });
            return;
        }
        chrome::tabs(self, ui);
        let Some(image) = self.image.as_mut() else {
            return;
        };
        match self.view {
            View::Changes => return self.changes(ui),
            View::Rom => return self.rom_control(ui),
            View::Passport => {
                if let Err(error) = self.passport.show(ui, image) {
                    self.error = Some(error);
                }
                if self.catalog.entries().is_empty() {
                    self.map_picker_prompt(ui);
                }
                return;
            }
            View::Data | View::Graph | View::Surface => {}
        }
        let Some(entry) = self.catalog.entries().get(self.selected) else {
            self.map_picker_prompt(ui);
            return;
        };
        ui.add_space(style::GAP_COMPACT);
        ui.label(theme::caption(labels::entry_path(entry).join("  /  ")));
        ui.label(theme::title(labels::entry_title(entry)));
        ui.add_space(style::GAP_SECTION);

        if !entry.flags.is_empty() {
            if let Err(error) = flags::show(ui, image, &entry.flags) {
                self.error = Some(error);
            }
            return;
        }

        let previous_cursor = self.cursor;
        let surface = (self.view == View::Surface).then_some(&mut self.surface);
        if let Err(error) = self.mapped.show(
            ui,
            image,
            entry,
            &mut self.cursor,
            self.view == View::Graph,
            surface,
        ) {
            self.error = Some(error);
        }
        if self.cursor != previous_cursor {
            ui.ctx().request_repaint();
        }
    }

    fn map_picker_prompt(&mut self, ui: &mut egui::Ui) {
        ui.label("Откройте карту J5 для этого BIN.");
        if ui.add(theme::primary("Выбрать карту…")).clicked() {
            self.request(FileAction::PickMap);
        }
    }

    fn changes(&mut self, ui: &mut egui::Ui) {
        ui.label(theme::title("Несохранённые правки"));
        let Some(image) = self.image.as_ref().filter(|image| image.has_changes()) else {
            ui.label(theme::caption("Нет изменений"));
            return;
        };
        if image.rom_mode() != image.saved_rom_mode() {
            ui.horizontal(|ui| {
                if ui.link("Защита калибровок").clicked() {
                    self.view = View::Rom;
                }
                ui.label(format!(
                    "{} → {}",
                    labels::rom_title(image.saved_rom_mode()),
                    labels::rom_title(image.rom_mode())
                ));
            });
        }
        let mut flag_group = None;
        let mut mapped_cell = None;
        let mut open_passport = false;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("changes table")
                .striped(true)
                .spacing(style::DETAILS_GRID_SPACING)
                .show(ui, |ui| {
                    for name in ["Калибровка", "Адрес", "Сохранено", "Текущее"]
                    {
                        ui.label(RichText::new(name).color(MUTED));
                    }
                    ui.end_row();
                    for field in self.changed_passport() {
                        open_passport |= ui.link(passport::title(field)).clicked();
                        let (address, _) = field.slot(image.profile());
                        ui.monospace(format!("0x{address:04X}"));
                        ui.monospace(image.saved_passport(field).unwrap_or_default());
                        ui.colored_label(ACCENT, image.passport(field).unwrap_or_default());
                        ui.end_row();
                    }
                    for (index, flag) in self.changed_flags() {
                        if ui.link(&flag.title).clicked() {
                            flag_group = Some(index);
                        }
                        ui.monospace(format!("0x{:04X}.{}", flag.address, flag.bit));
                        let label = |value| {
                            if value == Some(true) {
                                "Вкл"
                            } else {
                                "Выкл"
                            }
                        };
                        ui.label(label(image.saved_flag(flag.address, flag.bit)));
                        ui.colored_label(ACCENT, label(image.flag(flag.address, flag.bit)));
                        ui.end_row();
                    }
                    for (entry, cell, address, saved, current) in self.changed_cells() {
                        if ui
                            .link(labels::entry_title(&self.catalog.entries()[entry]).as_ref())
                            .clicked()
                        {
                            mapped_cell = Some((entry, cell));
                        }
                        ui.monospace(format!("0x{address:04X}"));
                        ui.monospace(mapped::format_value(saved));
                        ui.colored_label(ACCENT, mapped::format_value(current));
                        ui.end_row();
                    }
                });
        });
        if let Some((entry, cell)) = mapped_cell {
            self.select(entry);
            self.cursor.select(cell, false);
        } else if let Some(index) = flag_group {
            self.select(index);
        } else if open_passport {
            self.view = View::Passport;
        }
    }

    fn draw(&mut self, root: &mut egui::Ui) {
        let context = &root.ctx().clone();
        self.input_events(context);
        menu::show(self, root);
        chrome::footer(self, root);

        if self.image.is_some() {
            egui::Panel::left("calibrations")
                .default_size(style::NAVIGATION_WIDTH)
                .size_range(style::NAVIGATION_WIDTH_RANGE)
                .frame(theme::panel(PANEL, style::PANEL_MARGIN))
                .show(root, |ui| {
                    ui.set_min_width(ui.available_width());
                    let selected = if self.view == View::Passport {
                        Target::Passport
                    } else {
                        Target::Calibration(self.selected)
                    };
                    match self.navigation.show(ui, &self.catalog, selected) {
                        Some(Target::Passport) => self.view = View::Passport,
                        Some(Target::Calibration(index)) => self.select(index),
                        None => {}
                    }
                });
        }

        if self.view.is_calibration()
            && let Some(image) = self.image.as_mut()
            && self
                .catalog
                .entries()
                .get(self.selected)
                .is_some_and(|entry| entry.flags.is_empty())
        {
            egui::Panel::right("inspector")
                .default_size(style::INSPECTOR_WIDTH)
                .size_range(style::INSPECTOR_WIDTH_RANGE)
                .frame(theme::panel(PANEL, style::PANEL_MARGIN))
                .show(root, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let entry = &self.catalog.entries()[self.selected];
                            ui.heading("Свойства");
                            ui.separator();
                            if let Err(error) = self.mapped.show_value(
                                ui,
                                image,
                                entry,
                                self.cursor.index,
                                &mut self.batch_input,
                            ) {
                                self.error = Some(error);
                            }
                        });
                });
        }

        egui::CentralPanel::default()
            .frame(theme::panel(BG, style::PANEL_MARGIN))
            .show(root, |ui| self.workbench(ui));
        self.handle_actions(context);
        if self.directories_dialog {
            self.directories_dialog = self.directories.show(context);
        }
        links::show(self, context);
        programming::show(self, context);
        self.text_edit_was_focused = text_edit_focused(context);
        #[cfg(target_os = "macos")]
        if let Some(menu) = &self.native_menu {
            menu.update(self);
        }
    }
}

impl eframe::App for Editor {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "ctp_lin", &self.links_path);
        self.directories.save(storage);
    }

    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(root);
    }
}

fn parse_value(input: &str) -> Result<f64, String> {
    input
        .trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| "Введите число.".into())
}

fn starts_numeric_input(context: &egui::Context) -> bool {
    let typing_number = context.input(|input| {
        if input.modifiers.command || input.modifiers.ctrl {
            return false;
        }
        input.events.iter().any(|event| {
            matches!(event, egui::Event::Text(text)
                if !text.is_empty() && text.chars().all(|ch|
                    ch.is_ascii_digit() || matches!(ch, '+' | '-' | ',' | '.')))
        })
    });
    typing_number && !text_edit_focused(context)
}

fn text_edit_focused(context: &egui::Context) -> bool {
    context
        .memory(|memory| memory.focused())
        .is_some_and(|id| egui::TextEdit::load_state(context, id).is_some())
}

fn cancel_number_input(ui: &egui::Ui, id: egui::Id) -> bool {
    let was_editing = ui.memory(|memory| memory.has_focus(id) || memory.had_focus_last_frame(id));
    if was_editing && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        ui.memory_mut(|memory| memory.surrender_focus(id));
        return true;
    }
    false
}

#[cfg(test)]
#[path = "tests/editor.rs"]
mod tests;
