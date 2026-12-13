use super::labels;
use super::style::{ACCENT, MINT, PANEL};
use super::theme;
use super::{Editor, FileAction, View};
use crate::ui::style;
use eframe::egui::{self, RichText, Ui};
use janvar_editor::firmware::{CalibrationKind, Image};

pub fn footer(editor: &mut Editor, root: &mut egui::Ui) {
    egui::Panel::bottom("status bar")
        .frame(theme::panel(PANEL, style::STATUS_MARGIN))
        .show(root, |ui| {
            ui.horizontal_wrapped(|ui| {
                let Some(image) = &editor.image else {
                    if let Some(notice) = &editor.notice {
                        ui.label(theme::caption(notice));
                    }
                    return;
                };
                let (status, color) = if image.checksums().iter().all(|sum| sum.valid()) {
                    ("Суммы сходятся", MINT)
                } else if image
                    .checksums()
                    .iter()
                    .any(|sum| !sum.valid() && !sum.kind.updated_on_save())
                {
                    ("Дополнительная сумма калибровок не сходится", ACCENT)
                } else {
                    ("Суммы будут обновлены при сохранении", ACCENT)
                };
                theme::status_dot(ui, color);
                let status = ui
                    .link(RichText::new(status).size(style::CAPTION_TEXT).color(color))
                    .on_hover_text("Показать контрольные суммы");
                egui::Popup::from_toggle_button_response(&status)
                    .align(egui::RectAlign::TOP_START)
                    .show(|ui| checksums(ui, image));

                ui.separator();
                ui.add(
                    egui::Label::new(theme::caption(format!("BIN · {}", editor.file_name())))
                        .sense(egui::Sense::click()),
                )
                .context_menu(|ui| {
                    if ui.button("Редактировать базу калибровок…").clicked()
                    {
                        editor.request(FileAction::EditLinks);
                        ui.close();
                    }
                });
                ui.separator();
                if editor.catalog.entries().is_empty() {
                    ui.label(theme::caption(&editor.catalog_source));
                } else {
                    ui.label(theme::caption(format!("Карта · {}", editor.catalog_source)));
                    ui.separator();
                    use janvar_editor::ctm::Format;
                    let format = match editor.catalog.format() {
                        Some(Format::Ctm01) => "CTM 01",
                        Some(Format::Ctm03) => "CTM 03",
                        None => unreachable!("nonempty catalog"),
                    };
                    ui.label(theme::caption(format));
                }
                if let Some(message) = &editor.notice {
                    ui.separator();
                    ui.label(theme::caption(message));
                }
            });
        });
}

fn checksums(ui: &mut Ui, image: &Image) {
    ui.heading("Контрольные суммы");
    egui::Grid::new("checksum values")
        .striped(true)
        .spacing(style::DETAILS_GRID_SPACING)
        .show(ui, |ui| {
            ui.label(theme::caption("Проверка"));
            ui.label(theme::caption("В BIN"));
            ui.label(theme::caption("Расчёт"));
            ui.end_row();

            for sum in image.checksums() {
                let color = if sum.valid() { MINT } else { ACCENT };
                ui.label(labels::checksum_title(sum.kind));
                ui.colored_label(
                    color,
                    RichText::new(format!("{:04X}", sum.stored)).monospace(),
                );
                ui.colored_label(
                    color,
                    RichText::new(format!("{:04X}", sum.calculated)).monospace(),
                );
                ui.end_row();
            }
        });
}

pub fn tabs(editor: &mut Editor, ui: &mut Ui) {
    let kind = editor.calibration_kind();
    ui.horizontal_wrapped(|ui| {
        let label = match kind {
            Some(CalibrationKind::Table3D | CalibrationKind::Table2D | CalibrationKind::Number) => {
                "Таблица"
            }
            Some(CalibrationKind::CheckboxList) => "Флажки",
            _ => "Калибровка",
        };
        if editor.view != View::Passport {
            ui.selectable_value(&mut editor.view, View::Data, label);
            if kind == Some(CalibrationKind::Table2D) {
                ui.selectable_value(&mut editor.view, View::Graph, "График 2D");
            }
            if kind == Some(CalibrationKind::Table3D) {
                ui.selectable_value(&mut editor.view, View::Surface, "Поверхность 3D");
            }
        }
        let changes = editor.cached_change_count();
        ui.selectable_value(
            &mut editor.view,
            View::Changes,
            format!("Изменения · {changes}"),
        );
    });
    ui.separator();
}
