use crate::ui::style;
mod demo;
#[cfg(target_os = "macos")]
mod macos;
mod ui;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let path = std::env::args_os().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(style::WINDOW_SIZE)
            .with_min_inner_size(style::WINDOW_MIN_SIZE)
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "OpenJ5",
        options,
        Box::new(move |context| {
            #[cfg(target_os = "macos")]
            macos::install_text_input_guard(context);
            let editor = ui::Editor::new(&context.egui_ctx, path, context.storage);
            #[cfg(target_os = "macos")]
            let editor = {
                let mut editor = editor;
                editor.install_menu(&context.egui_ctx);
                editor
            };
            Ok(Box::new(editor))
        }),
    )
}
