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

#[test]
fn opening_bin_resolves_the_package_lin_from_above_the_bin_folder() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let bin_dir = root.join("BIN");
    std::fs::create_dir(&bin_dir).unwrap();
    let bin = bin_dir.join("renamed.bin");
    std::fs::write(&bin, crate::ui::tests::SAMPLE).unwrap();
    std::fs::write(root.join("custom.j5"), MAP_0923).unwrap();
    std::fs::write(root.join("ctp.lin"), "[A8BFB945]\nMapFile=custom.j5\n").unwrap();

    let editor = Editor::new(&egui::Context::default(), Some(bin), None);
    assert!(editor.error.is_none());
    assert_eq!(editor.catalog_source, "custom.j5");
    assert_eq!(editor.catalog.build(), Build::Ctp0923);
}

#[test]
fn opening_a_0923_map_uses_the_adjacent_0738_reference() {
    let directory = tempfile::tempdir().unwrap();
    let bin = directory.path().join("custom.bin");
    let maps = directory.path().join("maps");
    std::fs::create_dir(&maps).unwrap();
    let mut bytes = crate::ui::tests::SAMPLE.to_vec();
    bytes[0x6020..0x6028].copy_from_slice(b"J5REVIEW");
    std::fs::write(&bin, bytes).unwrap();
    let map = maps.join("J5REVIEW_0923.j5");
    std::fs::write(&map, MAP_0923).unwrap();
    std::fs::write(
        maps.join("J5REVIEW_0738.j5"),
        include_bytes!("../../../../../../bins/J5V05L19_738.j5"),
    )
    .unwrap();

    let mut editor = Editor::new(&egui::Context::default(), Some(bin), None);
    editor.open_map(&map).unwrap();
    assert_eq!(editor.catalog.build(), Build::Ctp0923);
    let image = editor.image.as_ref().unwrap();
    assert_eq!(
        calibration(image, &editor.catalog, FAN_ON).value(image, 0),
        Some(101.0)
    );
}

#[test]
fn opening_a_0923_map_without_a_0738_reference_shows_available_entries() {
    let directory = tempfile::tempdir().unwrap();
    let bin = directory.path().join("J5V05L19.bin");
    let map = directory.path().join("J5V05L19_0923.j5");
    std::fs::write(&bin, crate::ui::tests::SAMPLE).unwrap();
    std::fs::write(&map, MAP_0923).unwrap();

    let mut editor = Editor::new(&egui::Context::default(), Some(bin), None);
    editor.open_map(&map).unwrap();
    assert_eq!(editor.catalog.build(), Build::Ctp0923);
    assert!(
        editor
            .catalog
            .entries()
            .iter()
            .any(|entry| !entry.flags.is_empty())
    );
    assert!(
        editor
            .notice
            .as_deref()
            .unwrap()
            .contains("требует карты 0738")
    );
}

#[test]
fn map_filenames_allow_underscores_inside_the_software_id() {
    for name in ["J5trs_251.j5", "J5TRS251_19.j5", "J5TRS251 0738.j5"] {
        assert!(matches_software(Path::new(name), "J5TRS251", false));
    }
    for name in ["J5trs_2510.j5", "J5trs_252.j5", "prefix_J5trs_251.j5"] {
        assert!(!matches_software(Path::new(name), "J5TRS251", false));
    }
    assert!(matches_software(
        Path::new("j5ls_v46.j5"),
        "J5LS_V46",
        false
    ));
    assert!(matches_software(
        Path::new("J5trs_251i.j5"),
        "J5TRS251",
        true
    ));
    assert!(!matches_software(
        Path::new("J5trs_251i.j5"),
        "J5TRS251",
        false
    ));
}

#[test]
#[ignore = "requires the original J5LS V46 BIN and J5 map"]
fn opens_j5ls_v46_with_its_adjacent_map() {
    let package = PathBuf::from(
        std::env::var_os("JANVAR_V46_FIXTURE_DIR").expect("path to the J5LS V46 package"),
    );
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, Some(package.join("J5LS_V46.BIN")), None);
    assert!(editor.error.is_none(), "{:?}", editor.error);
    assert_eq!(editor.catalog_source, "j5ls_v46.j5");
    let image = editor.image.as_ref().unwrap();
    assert_eq!(image.software_id(), "J5LS_V46");
    assert!(image.checksums().iter().all(|sum| sum.valid()));

    let entries = editor.catalog.entries();
    assert_eq!(entries.len(), 315);
    for entry in entries.iter().filter(|entry| entry.flags.is_empty()) {
        assert!(entry.numeric(image).is_ok(), "{:?}", entry.title);
    }
    let value_at = |address| {
        entries
            .iter()
            .find(|entry| entry.address == Some(address) && entry.flags.is_empty())
            .unwrap()
            .numeric(image)
            .unwrap()
            .value(image, 0)
    };
    assert_eq!(value_at(0x60C8), Some(95.0));
    assert_eq!(value_at(0x60C7), Some(93.0));
    assert_eq!(value_at(0x8E2A), Some(1.5));
    let entry = entries
        .iter()
        .find(|entry| entry.address == Some(0x60C8))
        .unwrap();
    let threshold = entry.numeric(image).unwrap();
    let image = editor.image.as_mut().unwrap();
    threshold.set(image, 0, 96.0).unwrap();
    let reopened = janvar_editor::firmware::Image::new(image.to_bin()).unwrap();
    assert_eq!(threshold.value(&reopened, 0), Some(96.0));
    assert!(
        reopened
            .checksums()
            .iter()
            .filter(|sum| sum.kind.updated_on_save())
            .all(|sum| sum.valid())
    );
}
