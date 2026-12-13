use crate::ui::style;
use crate::ui::{Editor, theme};
use eframe::egui;
use janvar_editor::lin::{LinkFile, j5_signature, parse_signature, signature_for_map};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

const MAP_EXTENSIONS: &[&str] = &[
    "j5", "j7", "j4", "vs5", "b54", "b7", "b79", "m54", "m7", "m76", "gm1",
];

pub(in crate::ui) fn is_map(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            MAP_EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(ext))
        })
}

pub(in crate::ui) fn pick_map(directory: PathBuf) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_directory(directory)
        .add_filter("Карты CTP", MAP_EXTENSIONS)
        .pick_file()
}

fn map_name(directory: &Path, path: &Path) -> String {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let relative = |root: &Path, path: &Path| {
        let suffix = path.strip_prefix(root).ok()?;
        (!suffix.as_os_str().is_empty()
            && suffix
                .components()
                .all(|part| matches!(part, Component::Normal(_))))
        .then(|| suffix.to_owned())
    };
    let name = std::path::absolute(directory)
        .ok()
        .and_then(|root| relative(&root, &path))
        .or_else(|| relative(&directory.canonicalize().ok()?, &path.canonicalize().ok()?))
        .unwrap_or(path);
    name.to_string_lossy().into_owned()
}

struct Database {
    path: PathBuf,
    links: LinkFile,
    original: Option<Vec<u8>>,
}

impl Database {
    fn open(path: PathBuf) -> Result<Self, String> {
        let original = read_optional(&path)?;
        let links = LinkFile::parse(original.as_deref().unwrap_or_default())
            .map_err(|error| error.to_string())?;
        Ok(Self {
            path,
            links,
            original,
        })
    }

    fn save(&mut self, links: LinkFile) -> Result<(), String> {
        let result = (|| -> Result<Vec<u8>, Box<dyn std::error::Error>> {
            let bytes = links.to_bytes()?;
            let path = if self.path.is_symlink() {
                self.path.canonicalize()?
            } else {
                self.path.clone()
            };
            let mut file = tempfile::NamedTempFile::new_in(super::files::parent_dir(&path))?;
            file.write_all(&bytes)?;
            if self.original.is_some() {
                file.as_file()
                    .set_permissions(std::fs::metadata(&path)?.permissions())?;
            }
            file.as_file().sync_all()?;
            if read_optional(&path)? != self.original {
                return Err("LIN изменился на диске. Откройте его заново.".into());
            }
            if self.original.is_some() {
                file.persist(&path)?;
            } else {
                file.persist_noclobber(&path)?;
            }
            Ok(bytes)
        })();
        let bytes = result.map_err(|error| format!("{} · {error}", self.path.display()))?;
        self.links = links;
        self.original = Some(bytes);
        Ok(())
    }

    fn set(&mut self, signature: u32, map: &str) -> Result<(), String> {
        let mut links = self.links.clone();
        links
            .set(signature, map)
            .map_err(|error| error.to_string())?;
        self.save(links)
    }

    fn remove(&mut self, signature: u32) -> Result<(), String> {
        let mut links = self.links.clone();
        links.remove(signature);
        self.save(links)
    }
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{} · {error}", path.display())),
    }
}

pub(in crate::ui) struct Dialog {
    database: Database,
    mode: Mode,
    filter: String,
    map: String,
    signature: String,
    error: Option<String>,
}

enum Mode {
    Pick { signature: u32 },
    Edit,
}

impl Dialog {
    pub(in crate::ui) fn pick(path: PathBuf, signature: u32, mut error: Option<String>) -> Self {
        let database = Database::open(path.clone()).unwrap_or_else(|open_error| {
            error.get_or_insert(open_error);
            Database {
                path,
                links: LinkFile::default(),
                original: None,
            }
        });
        Self {
            database,
            mode: Mode::Pick { signature },
            filter: String::new(),
            map: String::new(),
            signature: format!("{signature:08X}"),
            error,
        }
    }

    pub(in crate::ui) fn edit(path: PathBuf, signature: Option<u32>) -> Result<Self, String> {
        Ok(Self {
            database: Database::open(path)?,
            mode: Mode::Edit,
            filter: String::new(),
            map: String::new(),
            signature: signature
                .map(|value| format!("{value:08X}"))
                .unwrap_or_default(),
            error: None,
        })
    }

    fn change_database(&mut self, editor: &mut Editor, ui: &mut egui::Ui) -> bool {
        ui.horizontal_wrapped(|ui| {
            ui.label(self.database.path.display().to_string());
            if ui.button("Выбрать LIN…").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_directory(super::files::parent_dir(&self.database.path))
                    .add_filter("CTP LIN", &["lin"])
                    .pick_file()
            {
                match Database::open(path.clone()) {
                    Ok(database) => {
                        self.database = database;
                        self.map.clear();
                        self.error = None;
                        if matches!(self.mode, Mode::Pick { .. }) {
                            match editor.apply_links(&path, &self.database.links) {
                                Ok(true) => {
                                    editor.links_path = Some(path);
                                    return true;
                                }
                                Ok(false) => {}
                                Err(error) => self.error = Some(error),
                            }
                        }
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            false
        })
        .inner
    }

    fn maps(&mut self, ui: &mut egui::Ui, edit: bool) {
        ui.add(
            egui::TextEdit::singleline(&mut self.filter).hint_text("Поиск по карте или сигнатуре"),
        );
        let filter = self.filter.to_lowercase();
        let mut rows: Vec<_> = self
            .database
            .links
            .entries()
            .filter(|(signature, map)| {
                map.to_lowercase().contains(&filter) || format!("{signature:08x}").contains(&filter)
            })
            .collect();
        if !edit {
            rows.sort_unstable_by_key(|(_, map)| map.to_lowercase());
            rows.dedup_by(|a, b| a.1.eq_ignore_ascii_case(b.1));
        }
        egui::ScrollArea::vertical()
            .max_height(style::LINKS_LIST_HEIGHT)
            .show(ui, |ui| {
                for (signature, map) in rows {
                    let key = format!("{signature:08X}");
                    let label = if edit {
                        format!("{key} · {map}")
                    } else {
                        map.to_owned()
                    };
                    let selected = self.map == map && (!edit || self.signature == key);
                    if ui.selectable_label(selected, label).clicked() {
                        self.map = map.to_owned();
                        if edit {
                            self.signature = key;
                        }
                        self.error = None;
                    }
                }
            });
    }

    fn open_selected(&mut self, editor: &mut Editor) -> Result<(), String> {
        let Mode::Pick { signature } = self.mode else {
            unreachable!()
        };
        let path =
            super::files::resolve_map(&editor.directories.maps, &self.database.path, &self.map)?;
        let name = map_name(&editor.directories.maps, &path);
        let mut links = self.database.links.clone();
        links
            .set(signature, &name)
            .map_err(|error| error.to_string())?;
        let (path, catalog) = editor
            .read_linked_map(&self.database.path, &links)?
            .ok_or("Привязка LIN не соответствует сигнатуре текущего BIN.")?;
        self.database.save(links)?;
        editor.links_path = Some(self.database.path.clone());
        editor.show_linked_map(&path, catalog);
        Ok(())
    }

    fn signature_from_bin(&mut self, directory: PathBuf) -> Result<(), String> {
        let Some(path) = super::files::pick_bin(directory) else {
            return Ok(());
        };
        let bytes =
            std::fs::read(&path).map_err(|error| format!("{} · {error}", path.display()))?;
        let signature = if self.map.trim().is_empty() {
            j5_signature(&bytes)
        } else {
            signature_for_map(&bytes, self.map.trim())
        };
        self.signature = format!(
            "{:08X}",
            signature.ok_or("Для этого BIN и формата карты сигнатура недоступна.")?
        );
        Ok(())
    }

    fn edit_binding(&mut self, remove: bool, directory: &Path) -> Result<(), String> {
        let signature = parse_signature(self.signature.trim())
            .ok_or("Введите восемь шестнадцатеричных цифр.")?;
        if remove {
            self.database.remove(signature)
        } else {
            let path = Path::new(self.map.trim());
            if path.is_absolute() {
                self.map = map_name(directory, path);
            }
            self.database.set(signature, &self.map)
        }
    }
}

pub(in crate::ui) fn show(editor: &mut Editor, ctx: &egui::Context) {
    let Some(mut dialog) = editor.links_dialog.take() else {
        return;
    };
    let edit = matches!(dialog.mode, Mode::Edit);
    let response = egui::Modal::new(egui::Id::unique("ctp-links")).show(ctx, |ui| {
        ui.set_width(style::LINKS_DIALOG_WIDTH);
        ui.heading(if edit {
            "База калибровок"
        } else {
            "Выбор карты для BIN"
        });
        if dialog.change_database(editor, ui) {
            return true;
        }
        if !edit {
            ui.label(format!("{} · {}", editor.file_name(), dialog.signature));
        }
        dialog.maps(ui, edit);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("MapFile");
            ui.text_edit_singleline(&mut dialog.map);
            if ui.button("Выбрать карту…").clicked()
                && let Some(path) = pick_map(editor.directories.map_picker_dir())
            {
                dialog.map = map_name(&editor.directories.maps, &path);
                editor.directories.opened_map(&path);
                dialog.error = None;
            }
        });
        if edit {
            ui.horizontal(|ui| {
                ui.label("Сигнатура");
                ui.text_edit_singleline(&mut dialog.signature);
                if ui.button("Определить по BIN…").clicked() {
                    dialog.error = dialog
                        .signature_from_bin(editor.directories.firmware_picker_dir())
                        .err();
                }
            });
        }
        if let Some(error) = &dialog.error {
            ui.colored_label(style::DANGER, error);
        }
        ui.horizontal(|ui| {
            if ui.button("Закрыть").clicked() {
                return true;
            }
            if edit {
                let save = ui.button("Сохранить привязку").clicked();
                let remove = ui.button("Удалить привязку").clicked();
                if save || remove {
                    dialog.error = dialog.edit_binding(remove, &editor.directories.maps).err();
                    if dialog.error.is_none() {
                        editor.links_path = Some(dialog.database.path.clone());
                        editor.notice = Some("База калибровок обновлена".into());
                    }
                }
            } else if ui
                .add_enabled(
                    !dialog.map.trim().is_empty(),
                    theme::primary("Сохранить привязку и открыть"),
                )
                .clicked()
            {
                match dialog.open_selected(editor) {
                    Ok(()) => return true,
                    Err(error) => dialog.error = Some(error),
                }
            }
            false
        })
        .inner
    });
    if !response.inner && !response.should_close() {
        editor.links_dialog = Some(dialog);
    }
}

#[cfg(test)]
#[path = "tests/links.rs"]
mod tests;
