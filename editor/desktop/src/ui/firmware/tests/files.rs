use super::*;
use crate::ui::tests::{FAN_ON, IGNITION, calibration, sample_editor};

const MAP_0923: &[u8] = include_bytes!("../../../../../../bins/J5v05l19_0923.j5");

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
    std::fs::write(&bin, crate::ui::tests::SAMPLE).unwrap();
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
    assert!(editor.catalog.find(IGNITION).is_some());
}

#[test]
fn selected_lin_is_reused_and_preserves_pending_bin_edits() {
    let directory = tempfile::tempdir().unwrap();
    let bin = directory.path().join("tuned.bin");
    let links = directory.path().join("links.lin");
    std::fs::write(&bin, crate::ui::tests::SAMPLE).unwrap();
    std::fs::write(directory.path().join("custom.j5"), MAP_0923).unwrap();
    std::fs::write(&links, "[A8BFB945]\nMapFile=custom.j5\n").unwrap();

    let ctx = egui::Context::default();
    let mut editor = sample_editor(&ctx);
    editor.directories.maps = directory.path().to_owned();
    calibration(editor.image.as_ref().unwrap(), &editor.catalog, FAN_ON)
        .set(editor.image.as_mut().unwrap(), 0, 42.0)
        .unwrap();
    editor.request(FileAction::Load(links));
    ctx.run_pass(egui::RawInput::default(), |ctx| editor.handle_actions(ctx))
        .drop_without_applying_deltas();
    assert!(editor.confirm.is_none());
    assert!(editor.dirty());
    assert_eq!(editor.catalog_source, "custom.j5");

    editor.open_bin(bin).unwrap();
    assert_eq!(editor.catalog_source, "custom.j5");
}
