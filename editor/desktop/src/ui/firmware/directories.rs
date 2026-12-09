use super::files::parent_dir;
use crate::ui::style;
use crate::ui::theme;
use eframe::{Storage, egui};
use std::path::{Path, PathBuf};

pub(in crate::ui) struct Directories {
    firmware: PathBuf,
    pub(in crate::ui) maps: PathBuf,
    last_firmware: Option<PathBuf>,
    last_map: Option<PathBuf>,
}

impl Directories {
    pub(in crate::ui) fn load(storage: Option<&dyn Storage>) -> Self {
        let read = |key| storage.and_then(|storage| eframe::get_value::<PathBuf>(storage, key));
        Self {
            firmware: read("firmware_directory").unwrap_or_else(|| "./bin".into()),
            maps: read("calibration_directory").unwrap_or_else(|| "./cte".into()),
            last_firmware: storage
                .and_then(|storage| eframe::get_value(storage, "last_firmware_directory"))
                .flatten(),
            last_map: storage
                .and_then(|storage| eframe::get_value(storage, "last_calibration_directory"))
                .flatten(),
        }
    }

    pub(in crate::ui) fn save(&self, storage: &mut dyn Storage) {
        eframe::set_value(storage, "firmware_directory", &self.firmware);
        eframe::set_value(storage, "calibration_directory", &self.maps);
        eframe::set_value(storage, "last_firmware_directory", &self.last_firmware);
        eframe::set_value(storage, "last_calibration_directory", &self.last_map);
    }

    pub(in crate::ui) fn firmware_picker_dir(&self) -> PathBuf {
        picker_directory(self.last_firmware.as_deref(), &self.firmware)
    }

    pub(in crate::ui) fn map_picker_dir(&self) -> PathBuf {
        picker_directory(self.last_map.as_deref(), &self.maps)
    }

    pub(in crate::ui) fn opened_firmware(&mut self, path: &Path) {
        self.last_firmware = std::path::absolute(parent_dir(path)).ok();
    }

    pub(in crate::ui) fn opened_map(&mut self, path: &Path) {
        self.last_map = std::path::absolute(parent_dir(path)).ok();
    }

    pub(in crate::ui) fn show(&mut self, context: &egui::Context) -> bool {
        let dialog = egui::Modal::new(egui::Id::unique("editor-directories")).show(context, |ui| {
            ui.set_width(style::DIALOG_WIDTH);
            ui.heading("Каталоги");
            for (label, directory, last) in [
                ("Прошивки", &mut self.firmware, &mut self.last_firmware),
                ("Калибровки", &mut self.maps, &mut self.last_map),
            ] {
                ui.horizontal_wrapped(|ui| {
                    if ui.button(format!("{label}…")).clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .set_directory(picker_directory(None, directory))
                            .pick_folder()
                        && *directory != path
                    {
                        *directory = path;
                        *last = None;
                    }
                    ui.label(directory.display().to_string());
                });
            }
            ui.add(theme::primary("Готово")).clicked()
        });
        !dialog.inner && !dialog.should_close()
    }
}

fn picker_directory(last: Option<&Path>, configured: &Path) -> PathBuf {
    let path = last
        .filter(|path| path.is_dir())
        .or_else(|| configured.is_dir().then_some(configured))
        .unwrap_or_else(|| Path::new("."));
    std::path::absolute(path).unwrap_or_else(|_| path.to_owned())
}
