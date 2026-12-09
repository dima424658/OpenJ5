use super::links;
use crate::demo;
use crate::ui::style::{self, DANGER};
use crate::ui::theme;
use crate::ui::{Editor, FileAction};
use eframe::egui;
use janvar_editor::firmware::{self, SaveMode};
use janvar_editor::j5::{Build, Catalog};
use janvar_editor::lin::{LinkFile, j5_signature};
use std::path::{Component, Path, PathBuf};

impl Editor {
    pub(in crate::ui) fn current_path(&self) -> Option<&Path> {
        self.destination.as_deref().or(self.source.as_deref())
    }

    pub(in crate::ui) fn file_name(&self) -> String {
        self.current_path().and_then(Path::file_name).map_or_else(
            || "J5v05l19.bin".into(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    pub(in crate::ui) fn request(&mut self, action: FileAction) {
        self.pending = Some(action);
    }

    pub(in crate::ui) fn open_bin(&mut self, path: PathBuf) -> Result<(), String> {
        let image = firmware::open(&path).map_err(|error| error.to_string())?;
        self.directories.opened_firmware(&path);
        self.image = image;
        self.change_count_cache = None;
        self.passport.sync(&self.image);
        self.source = Some(path.clone());
        self.destination = None;
        self.reference_0738 = None;
        let links = self.links_path.clone();
        let adjacent_lin = resolve_case_insensitive(parent_dir(&path), Path::new("Ctp.lin"));
        let mut link_error = None;
        let mut database = None;
        for link_path in links.iter().chain(adjacent_lin.iter()) {
            match read_links(link_path) {
                Ok(links) => {
                    database.get_or_insert_with(|| link_path.clone());
                    match self.apply_links(link_path, &links) {
                        Ok(true) => return Ok(()),
                        Ok(false) => {}
                        Err(error) => {
                            link_error.get_or_insert(error);
                        }
                    }
                }
                Err(error) => {
                    link_error.get_or_insert(error);
                }
            }
        }

        let automatic = if let Some((catalog, name)) = demo::reference(self.image.profile()) {
            self.set_catalog(catalog, name.into());
            true
        } else {
            self.set_catalog(Catalog::empty(), "Карта не загружена".into());
            let software = self.image.software_id();
            if let Some(map) = adjacent_reference(&self.directories.maps, software)
                .or_else(|| adjacent_reference(parent_dir(&path), software))
            {
                match self.open_map(&map) {
                    Ok(()) => true,
                    Err(error) => {
                        link_error.get_or_insert(error);
                        false
                    }
                }
            } else {
                false
            }
        };
        self.notice = Some(format!("Открыт {}", self.file_name()));
        if (database.is_some() || !automatic || link_error.is_some())
            && let Some(signature) = j5_signature(self.image.bytes())
        {
            let path = database
                .or(links)
                .or(adjacent_lin)
                .unwrap_or_else(|| parent_dir(&path).join("Ctp.lin"));
            self.links_dialog = Some(links::Dialog::pick(path, signature, link_error));
        }
        Ok(())
    }

    fn open_links(&mut self, path: PathBuf) -> Result<(), String> {
        let links = read_links(&path)?;
        self.links_path = Some(path.clone());
        if !self.apply_links(&path, &links)? {
            self.notice = Some(format!(
                "{} · сигнатура текущего BIN отсутствует",
                path.display()
            ));
        }
        Ok(())
    }

    fn apply_links(&mut self, link_path: &Path, links: &LinkFile) -> Result<bool, String> {
        let Some(name) = links.map_for(self.image.bytes()) else {
            return Ok(false);
        };
        let path = resolve_map(&self.directories.maps, link_path, name)?;
        self.load_map(&path, true)?;
        Ok(true)
    }

    fn open_map(&mut self, path: &Path) -> Result<(), String> {
        self.load_map(path, false)
    }

    pub(in crate::ui) fn load_map(&mut self, path: &Path, linked: bool) -> Result<(), String> {
        let bytes = std::fs::read(path)
            .map_err(|error| format!("Не удалось прочитать карту {}. {error}", path.display()))?;
        let parse = || Catalog::parse(&bytes).map_err(|error| error.to_string());
        let mut catalog = parse()?;
        let bundled = demo::reference(self.image.profile()).map(|(catalog, _)| catalog);
        if bundled.is_none() && !linked && !matches_software(path, self.image.software_id()) {
            return Err(format!(
                "Имя карты должно соответствовать идентификатору ПО {}.",
                self.image.software_id()
            ));
        }

        let mut incomplete = false;
        match catalog.build() {
            Build::Ctp0738 => {
                if let Some(reference) = &bundled
                    && !linked
                {
                    catalog = catalog
                        .with_reference(reference)
                        .map_err(|error| error.to_string())?;
                }
                if bundled.is_none() || linked {
                    self.reference_0738 = Some(parse()?);
                }
            }
            Build::Ctp0923 => {
                let adjacent = if linked && self.reference_0738.is_none() && bundled.is_none() {
                    let software = self.image.software_id();
                    self.source
                        .as_deref()
                        .and_then(|bin| adjacent_reference(parent_dir(bin), software))
                        .or_else(|| adjacent_reference(parent_dir(path), software))
                        .and_then(|map| std::fs::read(map).ok())
                        .and_then(|bytes| Catalog::parse(&bytes).ok())
                } else {
                    None
                };
                let reference = if linked {
                    self.reference_0738
                        .as_ref()
                        .or(bundled.as_ref())
                        .or(adjacent.as_ref())
                } else {
                    bundled.as_ref().or(self.reference_0738.as_ref())
                };
                if let Some(reference) = reference {
                    catalog = match catalog.with_reference(reference) {
                        Ok(catalog) => catalog,
                        Err(_) if linked => {
                            incomplete = true;
                            parse()?
                        }
                        Err(error) => return Err(error.to_string()),
                    };
                } else if linked {
                    incomplete = true;
                } else {
                    return Err("Сначала откройте карту 0738 для этого BIN.".into());
                }
            }
        }
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        self.notice = Some(if incomplete {
            format!("Загружена карта {name} · часть калибровок требует карты 0738")
        } else {
            format!("Загружена карта {name}")
        });
        self.set_catalog(catalog, name);
        self.directories.opened_map(path);
        Ok(())
    }

    fn save_current(&mut self) -> Result<(), String> {
        let path = self
            .current_path()
            .ok_or("Для встроенного примера используйте «Сохранить как…».")?;
        self.write_bin(path.to_owned(), SaveMode::Replace)
    }

    fn save_as(&mut self) -> Result<(), String> {
        let name = self.file_name();
        let base = Path::new(&name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        let mut dialog = rfd::FileDialog::new()
            .add_filter("BIN", &["bin"])
            .set_file_name(format!("{base}-edited.bin"));
        if let Some(parent) = self
            .current_path()
            .and_then(Path::parent)
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            dialog = dialog.set_directory(parent);
        }
        let Some(path) = dialog.save_file() else {
            return Ok(());
        };
        let path = with_extension(path);
        let target = path.canonicalize().ok();
        if target.is_some()
            && self
                .source
                .as_ref()
                .and_then(|source| source.canonicalize().ok())
                == target
        {
            return Err("Выберите другой путь для команды «Сохранить как…».".into());
        }
        let replace = self.destination.as_ref().is_some_and(|destination| {
            destination == &path || (target.is_some() && destination.canonicalize().ok() == target)
        });
        let mode = if replace {
            SaveMode::Replace
        } else {
            SaveMode::Create
        };
        self.write_bin(path, mode)
    }

    fn write_bin(&mut self, path: PathBuf, mode: SaveMode) -> Result<(), String> {
        let error_message = |error| format!("Не удалось сохранить {}. {error}", path.display());
        let resolved;
        let target = if mode == SaveMode::Replace && path.is_symlink() {
            resolved = path.canonicalize().map_err(error_message)?;
            &resolved
        } else {
            &path
        };
        self.image.save(target, mode).map_err(error_message)?;
        self.destination = Some(path);
        self.notice = Some(format!("Сохранён {}", self.file_name()));
        Ok(())
    }

    fn perform(&mut self, action: FileAction, context: &egui::Context) -> Result<(), String> {
        match action {
            FileAction::OpenBin => {
                if let Some(path) = pick_bin(self.directories.firmware_picker_dir()) {
                    self.request(FileAction::Load(path));
                    context.request_repaint();
                }
            }
            FileAction::PickMap => {
                if let Some(path) = links::pick_map(self.directories.map_picker_dir()) {
                    self.open_map(&path)?;
                }
            }
            FileAction::EditDirectories => self.directories_dialog = true,
            FileAction::EditLinks => {
                let directory = self
                    .source
                    .as_deref()
                    .map(parent_dir)
                    .unwrap_or_else(|| Path::new("."));
                let path = self
                    .links_path
                    .clone()
                    .or_else(|| resolve_case_insensitive(directory, Path::new("Ctp.lin")))
                    .unwrap_or_else(|| directory.join("Ctp.lin"));
                self.links_dialog =
                    Some(links::Dialog::edit(path, j5_signature(self.image.bytes()))?);
            }
            FileAction::Load(path) if is_lin(&path) => self.open_links(path)?,
            FileAction::Load(path) if links::is_map(&path) => self.open_map(&path)?,
            FileAction::Load(path) => self.open_bin(path)?,
            FileAction::Save => self.save_current()?,
            FileAction::SaveAs => self.save_as()?,
            FileAction::Close => {
                self.allow_close = true;
                context.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        Ok(())
    }

    pub(in crate::ui) fn handle_actions(&mut self, context: &egui::Context) {
        if let Some(action) = self.pending.take() {
            let replaces = match &action {
                FileAction::Close => true,
                FileAction::Load(path) => !links::is_map(path) && !is_lin(path),
                _ => false,
            };
            if replaces && self.dirty() {
                self.confirm = Some(action);
            } else {
                self.error = self.perform(action, context).err();
            }
        }
        if self.confirm.is_some() {
            let answer =
                egui::Modal::new(egui::Id::unique("discard unsaved changes")).show(context, |ui| {
                    ui.set_max_width(style::DIALOG_WIDTH);
                    ui.heading("Несохранённые изменения");
                    ui.label("При продолжении правки текущего BIN будут потеряны.");
                    ui.horizontal(|ui| {
                        if ui.button("Отмена").clicked() {
                            Some(false)
                        } else if ui
                            .add(theme::primary("Продолжить без сохранения"))
                            .clicked()
                        {
                            Some(true)
                        } else {
                            None
                        }
                    })
                    .inner
                });
            if let Some(accepted) = answer.inner {
                let action = self.confirm.take().expect("pending confirmation");
                if accepted {
                    self.error = self.perform(action, context).err();
                }
            } else if answer.should_close() {
                self.confirm = None;
            }
        }
        if let Some(error) = &self.error {
            let dialog = egui::Modal::new(egui::Id::unique("editor error")).show(context, |ui| {
                ui.set_max_width(style::DIALOG_WIDTH);
                ui.colored_label(DANGER, error);
                ui.button("Закрыть").clicked()
            });
            if dialog.inner || dialog.should_close() {
                self.error = None;
            }
        }
    }
}

fn with_extension(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none() {
        path.set_extension("bin");
    }
    path
}

fn matches_software(path: &Path, software: &str) -> bool {
    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return false;
    };
    let prefix = stem.split(['_', ' ']).next().unwrap_or_default();
    prefix.eq_ignore_ascii_case(software)
}

fn is_lin(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lin"))
}

fn read_links(path: &Path) -> Result<LinkFile, String> {
    let bytes = std::fs::read(path)
        .map_err(|error| format!("Не удалось прочитать LIN {}. {error}", path.display()))?;
    LinkFile::parse(&bytes).map_err(|error| format!("{} · {error}", path.display()))
}

pub(in crate::ui) fn parent_dir(path: &Path) -> &Path {
    path.parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn adjacent_reference(directory: &Path, software: &str) -> Option<PathBuf> {
    std::fs::read_dir(directory)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| links::is_map(path) && matches_software(path, software))
        .filter(|path| std::fs::read(path).is_ok_and(|bytes| bytes.starts_with(b"CTM\x03\x01\x00")))
        .min_by_key(|path| {
            let exact = path
                .file_stem()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case(software));
            (!exact, path.clone())
        })
}

pub(in crate::ui) fn pick_bin(directory: PathBuf) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_directory(directory)
        .add_filter("BIN", &["bin", "bak"])
        .pick_file()
}

pub(in crate::ui) fn resolve_map(
    directory: &Path,
    link_path: &Path,
    name: &str,
) -> Result<PathBuf, String> {
    let path = name.replace('\\', "/");
    let path = Path::new(&path);
    resolve_case_insensitive(directory, path)
        .or_else(|| {
            (!path.is_absolute() && directory != parent_dir(link_path))
                .then(|| resolve_case_insensitive(parent_dir(link_path), path))
                .flatten()
        })
        .ok_or_else(|| format!("Карта {} не найдена.", directory.join(path).display()))
}

fn resolve_case_insensitive(directory: &Path, name: &Path) -> Option<PathBuf> {
    let mut path = if name.is_absolute() {
        PathBuf::new()
    } else {
        directory.to_owned()
    };
    for part in name.components() {
        let exact = path.join(part.as_os_str());
        if let Component::Normal(name) = part
            && !exact.exists()
        {
            let name = name.to_str()?.to_lowercase();
            let matches: Vec<_> = std::fs::read_dir(&path)
                .ok()?
                .filter_map(Result::ok)
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_str()
                        .is_some_and(|entry| entry.to_lowercase() == name)
                })
                .collect();
            let [entry] = matches.as_slice() else {
                return None;
            };
            path = entry.path();
        } else {
            path = exact;
        }
    }
    path.is_file().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use janvar_editor::firmware::Parameter;

    const MAP_0923: &[u8] = include_bytes!("../../../../../bins/J5v05l19_0923.j5");

    #[test]
    fn relative_map_uses_configured_directory_then_the_lin_directory() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        let configured = root.join("configured");
        let bundled = root.join("bundled");
        std::fs::create_dir(&configured).unwrap();
        std::fs::create_dir(&bundled).unwrap();
        let lin = bundled.join("Ctp.lin");
        let existing = bundled.join("sample.j5");
        std::fs::write(&existing, MAP_0923).unwrap();

        assert_eq!(
            resolve_map(&configured, &lin, "sample.j5").unwrap(),
            existing
        );
        let preferred = configured.join("sample.j5");
        std::fs::write(&preferred, MAP_0923).unwrap();
        assert_eq!(
            resolve_map(&configured, &lin, "sample.j5").unwrap(),
            preferred
        );
    }

    #[test]
    fn opening_bin_resolves_the_adjacent_lin_by_signature() {
        let directory = tempfile::tempdir().unwrap();
        let bin = directory.path().join("renamed.bin");
        std::fs::write(&bin, crate::demo::SAMPLE).unwrap();
        let calibration_directory = directory.path().join("cte");
        let maps = calibration_directory.join("Карты");
        std::fs::create_dir_all(&maps).unwrap();
        std::fs::write(maps.join("custom.j5"), MAP_0923).unwrap();
        std::fs::write(
            directory.path().join("CTP.LIN"),
            "[A8BFB945]\nMapFile=Карты\\CUSTOM.J5\n",
        )
        .unwrap();

        let ctx = egui::Context::default();
        let mut editor = Editor::new(&ctx, None, None);
        editor.directories.maps = calibration_directory;
        editor.open_bin(bin).unwrap();
        assert!(editor.error.is_none());
        assert!(editor.catalog_source.eq_ignore_ascii_case("custom.j5"));
        assert_eq!(editor.catalog.build(), Build::Ctp0923);
        assert!(editor.catalog.find(Parameter::Ignition).is_some());
    }

    #[test]
    fn selected_lin_is_reused_and_preserves_pending_bin_edits() {
        let directory = tempfile::tempdir().unwrap();
        let bin = directory.path().join("tuned.bin");
        let links = directory.path().join("links.lin");
        std::fs::write(&bin, crate::demo::SAMPLE).unwrap();
        std::fs::write(directory.path().join("custom.j5"), MAP_0923).unwrap();
        std::fs::write(&links, "[A8BFB945]\nMapFile=custom.j5\n").unwrap();

        let ctx = egui::Context::default();
        let mut editor = Editor::new(&ctx, None, None);
        editor.directories.maps = directory.path().to_owned();
        editor.image.set(Parameter::FanOn, 0, 42.0).unwrap();
        editor.request(FileAction::Load(links));
        ctx.run_pass(egui::RawInput::default(), |ctx| editor.handle_actions(ctx))
            .drop_without_applying_deltas();
        assert!(editor.confirm.is_none());
        assert!(editor.dirty());
        assert_eq!(editor.catalog_source, "custom.j5");

        editor.open_bin(bin).unwrap();
        assert_eq!(editor.catalog_source, "custom.j5");
    }
}
