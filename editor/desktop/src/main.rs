use crate::ui::style;
#[cfg(target_os = "macos")]
mod macos;
mod ui;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let path = std::env::args_os()
        .skip(1)
        .find(|arg| !cfg!(target_os = "macos") || !arg.as_encoded_bytes().starts_with(b"-psn_"))
        .map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(style::WINDOW_SIZE)
            .with_min_inner_size(style::WINDOW_MIN_SIZE)
            .with_drag_and_drop(true),
        ..Default::default()
    };
    let create_editor: eframe::AppCreator<'static> = Box::new(move |context| {
        #[cfg(target_os = "macos")]
        {
            macos::install_text_input_guard(context);
            macos::set_document_context(&context.egui_ctx);
        }
        let editor = ui::Editor::new(&context.egui_ctx, path, context.storage);
        #[cfg(target_os = "macos")]
        let editor = {
            let mut editor = editor;
            editor.install_menu(&context.egui_ctx);
            editor
        };
        Ok(Box::new(editor))
    });
    #[cfg(target_os = "macos")]
    return macos::run(options, create_editor);
    #[cfg(not(target_os = "macos"))]
    eframe::run_native("OpenJ5", options, create_editor)
}
