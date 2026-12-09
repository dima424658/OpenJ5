use crate::ui::style::{self, ACCENT};
use crate::ui::theme;
use eframe::egui::{self, RichText, Ui};
use janvar_editor::firmware::{Image, PassportField};

#[derive(Default)]
pub struct Passport {
    input: [String; PassportField::ALL.len()],
}

impl Passport {
    pub fn sync(&mut self, image: &Image) {
        for (input, field) in self.input.iter_mut().zip(PassportField::ALL) {
            *input = image.passport(field).unwrap_or_default().into();
        }
    }

    pub fn show(&mut self, ui: &mut Ui, image: &mut Image) -> Result<(), String> {
        ui.label(theme::title("Паспорт прошивки"));
        ui.label(theme::caption(
            "Идентификатор профиля BIN хранится в отдельном поле.",
        ));
        ui.add_space(style::GAP_SECTION);

        egui::ScrollArea::horizontal()
            .show(ui, |ui| {
                egui::Grid::new("passport fields")
                    .spacing(style::PASSPORT_GRID_SPACING)
                    .show(ui, |ui| {
                        for (input, field) in self.input.iter_mut().zip(PassportField::ALL) {
                            let mut title = RichText::new(title(field));
                            if image.passport(field) != image.saved_passport(field) {
                                title = title.color(ACCENT);
                            }
                            let label = ui.label(title);
                            if let Some(current) = image.passport(field) {
                                if !image.can_edit_map() {
                                    ui.monospace(current);
                                    ui.end_row();
                                    continue;
                                }
                                let response = ui
                                    .add(
                                        egui::TextEdit::singleline(input)
                                            .min_size(style::PASSPORT_INPUT_SIZE)
                                            .font(egui::TextStyle::Monospace),
                                    )
                                    .labelled_by(label.id);
                                let has_edit = input != current;
                                let enter = response.lost_focus()
                                    && ui.input(|state| state.key_pressed(egui::Key::Enter));
                                let apply = ui
                                    .add_enabled(has_edit, egui::Button::new("Применить"))
                                    .clicked();
                                if has_edit && (apply || enter) {
                                    image
                                        .set_passport(field, input)
                                        .map_err(|error| error.to_string())?;
                                    *input = image.passport(field).unwrap_or_default().into();
                                }
                            } else {
                                ui.label(theme::caption("Поле не распознано"));
                            }
                            ui.end_row();
                        }
                        Ok(())
                    })
                    .inner
            })
            .inner
    }
}

pub fn title(field: PassportField) -> &'static str {
    match field {
        PassportField::HardwareNumber => "Номер блока",
        PassportField::EngineType => "Тип двигателя",
        PassportField::ProgrammingDate => "Дата в паспорте",
        PassportField::SoftwareIdentifier => "Идентификатор ПО в паспорте",
        PassportField::SupplierHardwareNumber => "Аппаратный номер ЭБУ от поставщика",
        PassportField::SupplierSoftwareNumber => "Программный номер ЭБУ от поставщика",
    }
}
