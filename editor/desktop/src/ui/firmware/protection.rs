use crate::ui::Editor;
use crate::ui::calibration::labels;
use crate::ui::style::{self, ACCENT, MINT};
use crate::ui::theme;
use eframe::egui::{RichText, Ui};
use janvar_editor::firmware::RomMode;

impl Editor {
    pub(in crate::ui) fn rom_control(&mut self, ui: &mut Ui) {
        let Some(image) = self.image.as_mut() else {
            return;
        };
        let mut toggle = None;
        ui.add_space(style::GAP_COMPACT);
        ui.label(theme::title("Защита калибровок"));
        ui.label(theme::caption("Диагностика P0601 · изменения в BIN"));
        ui.add_space(style::GAP_SECTION);
        let mode = image.rom_mode();
        theme::card(ui, |ui| {
            if matches!(mode, RomMode::Unknown | RomMode::Unsupported)
                && image.can_disable_rom_control()
            {
                ui.label("Обнаружены отдельные инструкции защиты. После отключения доступна отмена правки.");
                if ui.button("Отключить как в CTP").clicked() {
                    toggle = Some(false);
                }
                return;
            }
            let color = if mode == RomMode::Stock { MINT } else { ACCENT };
            ui.label(
                RichText::new(labels::rom_title(mode))
                    .size(style::TITLE_TEXT)
                    .strong()
                    .color(color),
            );
            match mode {
                RomMode::Stock => {
                    ui.label("Комплектация · принудительно включается младший бит.\nКонтрольная сумма · ошибка ПЗУ включается в диагностическую маску.");
                    if ui.button("Отключить как в CTP").clicked() {
                        toggle = Some(false);
                    }
                }
                RomMode::CtpDisabled | RomMode::VendorDisabled => {
                    let description = if mode == RomMode::CtpDisabled {
                        "Комплектация · принудительная установка бита убрана.\nКонтрольная сумма · ошибка ПЗУ исключается из диагностической маски."
                    } else {
                        "Комплектация · принудительная установка бита убрана.\nКонтрольная сумма · принудительная установка бита в диагностической маске убрана."
                    };
                    ui.label(description);
                    if ui
                        .add(theme::primary("Вернуть штатные инструкции"))
                        .clicked()
                    {
                        toggle = Some(true);
                    }
                }
                RomMode::Unknown => {
                    ui.label("Редактор может менять только распознанные варианты защиты.");
                }
                RomMode::Unsupported => {
                    ui.label(format!("Текущий профиль · {}", image.software_id()));
                }
            }
        });
        ui.add_space(style::GAP_SECTION);
        ui.label(theme::caption(
            "Защита от считывания · состояние по BIN не определено",
        ));
        if let Some(enabled) = toggle {
            match image.set_rom_control(enabled) {
                Ok(()) => self.notice = None,
                Err(error) => self.error = Some(error.to_string()),
            }
        }
    }
}
