use super::*;
use crate::ui::tests::{FAN_ON, IGNITION, calibration, sample_editor};
use janvar_editor::ctm::Build;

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
fn switching_lin_updates_the_rpm_resolver() {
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
        include_bytes!("../../../../../../bins/J5V05L19_0738.j5"),
    )
    .unwrap();

    let mut editor = Editor::new(&egui::Context::default(), Some(bin), None);
    let reference = maps.join("reference.lin");
    std::fs::write(&reference, "[A8BFB945]\nMapFile=J5REVIEW_0738.j5\n").unwrap();
    editor.open_links(reference).unwrap();
    let lin = maps.join("current.lin");
    std::fs::write(&lin, "[A8BFB945]\nMapFile=J5REVIEW_0923.j5\n").unwrap();
    editor.open_links(lin).unwrap();
    assert_eq!(editor.catalog.build(), Build::Ctp0923);
    let image = editor.image.as_ref().unwrap();
    assert_eq!(
        calibration(image, &editor.catalog, FAN_ON).value(image, 0),
        Some(101.0)
    );
}

#[test]
fn unlinked_map_is_ignored_even_when_its_name_matches_the_software() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("J5V05L19.bin");
    let map = bin.with_extension("j5");
    std::fs::write(&bin, crate::ui::tests::SAMPLE).unwrap();
    std::fs::write(&map, crate::ui::tests::SAMPLE_MAP).unwrap();
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, Some(bin), None);
    assert!(editor.catalog.entries().is_empty());
    assert!(editor.perform(FileAction::Load(map), &ctx).is_err());
    assert!(editor.catalog.entries().is_empty());
}

#[test]
#[ignore = "requires the original J5LS V46 BIN and J5 map"]
fn opens_j5ls_v46_with_its_lin_binding() {
    let package = PathBuf::from(
        std::env::var_os("JANVAR_V46_FIXTURE_DIR").expect("path to the J5LS V46 package"),
    );
    let ctx = egui::Context::default();
    let temp = tempfile::tempdir().unwrap();
    let lin = temp.path().join("test.lin");
    std::fs::write(&lin, "[A1E9960D]\nMapFile=j5ls_v46.j5\n").unwrap();
    let mut editor = Editor::new(&ctx, None, None);
    editor.directories.maps = package.clone();
    editor.open_links(lin).unwrap();
    editor.open_bin(package.join("J5LS_V46.BIN")).unwrap();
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

#[test]
#[ignore = "requires the original ctps directory with its maps and 0738 link database"]
fn reads_ls_and_trs_catalogs_selected_by_lin() {
    use janvar_editor::ctm::Kind;

    let root = PathBuf::from(std::env::var_os("JANVAR_CTP_DIR").expect("path to ctps"));
    let maps = root.join("maps");
    let scratch = tempfile::tempdir().unwrap();
    let cases = [
        ("j5ls_l43.bir", "F6FC750C", "j5ls_l43.j5", 278, 8524),
        ("j5ls_l43.bir", "F6FC750C", "j5ls_l43i.j5", 280, 8526),
        ("j5ls_v43.bin", "A9281EF8", "j5ls_v43.j5", 295, 10265),
        ("j5ls_v43.bin", "A9281EF8", "j5ls_v43i.j5", 295, 10265),
        ("J5LS_V46.BIN", "A1E9960D", "j5ls_v46.j5", 315, 12018),
        ("J5TRS237.bin", "F428A51F", "J5TRS237.j5", 358, 12812),
        ("J5trs_243.bin", "EC5AFF45", "J5trs_243.j5", 386, 13345),
        ("J5trs_243.bin", "EC5AFF45", "J5trs_243i.J5", 389, 12331),
    ];
    for (bin, signature, name, entries, cells) in cases {
        let lin = if name == "j5ls_l43.j5" {
            root.join("ctp321-0738-full/ctp.lin")
        } else {
            let lin = scratch.path().join("test.lin");
            std::fs::write(&lin, format!("[{signature}]\nMapFile={name}\n")).unwrap();
            lin
        };
        let mut editor = Editor::new(&egui::Context::default(), None, None);
        editor.directories.maps = maps.clone();
        editor.open_links(lin).unwrap();
        editor.open_bin(maps.join(bin)).unwrap();
        assert_eq!(editor.catalog_source, name);
        assert_eq!(editor.catalog.entries().len(), entries);
        let image = editor.image.as_ref().unwrap();
        let mut renamed = image.bytes().to_vec();
        renamed[0x6020..0x6028].copy_from_slice(b"NONAME\xff\0");
        let renamed = janvar_editor::firmware::Image::new(renamed).unwrap();
        assert_eq!(renamed.to_bin(), image.to_bin()); // Same KWP passport.
        let mut total = 0;
        for entry in editor.catalog.entries() {
            assert!(entry.title.is_some(), "{name} at {}", entry.offset);
            if entry.kind == Kind::Bitfield {
                continue;
            }
            for (axis, &count) in entry.shape.iter().enumerate() {
                let coordinates = entry.axis_values(image, axis).unwrap();
                assert_eq!(entry.axis_values(&renamed, axis).unwrap(), coordinates);
                assert_eq!(coordinates.len(), count);
                assert!(coordinates.iter().all(|v| v.is_finite()));
            }
            let calibration = entry.numeric(image).unwrap();
            let other = entry.numeric(&renamed).unwrap();
            assert!(other.writable(&renamed));
            for index in 0..calibration.count() {
                assert_eq!(
                    other.value(&renamed, index),
                    calibration.value(image, index)
                );
                assert!(calibration.value(image, index).unwrap().is_finite());
            }
            total += calibration.count();
        }
        assert_eq!(total, cells, "{name}");
        let image = editor.image.as_mut().unwrap();
        let original = image.bytes().to_vec();
        for entry in editor.catalog.entries() {
            if entry.kind == Kind::Bitfield {
                for flag in &entry.flags {
                    let before = image.flag(flag.address, flag.bit).unwrap();
                    image.set_flag(flag.address, flag.bit, !before).unwrap();
                    assert_eq!(image.flag(flag.address, flag.bit), Some(!before));
                    assert!(image.undo());
                }
                continue;
            }
            let cal = entry.numeric(image).unwrap();
            assert!(cal.writable(image), "{name} {:?}", entry.title);
            let (low, high) = cal.value_bounds();
            let targets: Vec<_> = (0..cal.count())
                .map(|i| {
                    let current = cal.value(image, i).unwrap();
                    (i, if current == low { high } else { low })
                })
                .collect();
            cal.set_cells(image, targets.iter().copied()).unwrap();
            let reopened = janvar_editor::firmware::Image::new(image.to_bin()).unwrap();
            for (i, target) in targets {
                assert_eq!(
                    cal.value(&reopened, i),
                    Some(target),
                    "{name} {:?} [{i}]",
                    entry.title
                );
            }
            assert!(image.undo());
            assert_eq!(image.bytes(), original);
        }
    }
}

#[test]
#[ignore = "requires both CTP installations and standard BIN files"]
fn stock_bins_edit_and_save_identically_with_both_lin_databases() {
    let old = PathBuf::from(std::env::var_os("JANVAR_CTP_DIR").unwrap()).join("ctp321-0738-full");
    let new = PathBuf::from(std::env::var_os("JANVAR_CTP_0923_DIR").unwrap());
    for name in ["J5v05l19.bin", "J5v13i02.bin"] {
        let bin = new.join("Bin-standart/Январь5").join(name);
        let temp = tempfile::tempdir().unwrap();
        let altered = temp.path().join("identity.bin");
        let mut bytes = std::fs::read(&bin).unwrap();
        bytes[0x600a..0x600e].copy_from_slice(b"ABCD");
        bytes[0x6020..0x6028].copy_from_slice(b"XY !\xff\0#?");
        std::fs::write(&altered, bytes).unwrap();
        for bin in [bin, altered] {
            let mut results = Vec::new();
            for (root, build) in [(&old, Build::Ctp0738), (&new, Build::Ctp0923)] {
                let mut editor = Editor::new(&egui::Context::default(), None, None);
                editor.directories.maps = root.clone();
                editor.open_links(root.join("Ctp.lin")).unwrap();
                editor.open_bin(bin.clone()).unwrap();
                assert_eq!(editor.catalog.build(), build);
                let image = editor.image.as_mut().unwrap();
                let fan = calibration(image, &editor.catalog, FAN_ON);
                fan.set(image, 0, 98.0).unwrap();
                let saved = image.to_bin();
                let reopened = janvar_editor::firmware::Image::new(saved.clone()).unwrap();
                assert_eq!(fan.value(&reopened, 0), Some(98.0));
                results.push(saved);
            }
            assert_eq!(results[0], results[1]);
        }
    }
}
