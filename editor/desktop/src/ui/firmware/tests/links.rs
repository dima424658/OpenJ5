use super::*;

#[test]
fn failed_automatic_map_can_be_replaced_and_remembered() {
    #[derive(Default)]
    struct MemoryStorage(std::collections::BTreeMap<String, String>);

    impl eframe::Storage for MemoryStorage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }

        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }

        fn flush(&mut self) {}
    }

    let directory = tempfile::tempdir().unwrap();
    let opened = directory.path().join("opened");
    std::fs::create_dir(&opened).unwrap();
    let bin = opened.join("renamed.bin");
    let maps = directory.path().join("cte");
    let nested = maps.join("sub");
    std::fs::create_dir_all(&nested).unwrap();
    let lin = directory.path().join("Ctp.lin");
    let external_map = directory.path().join("external.j5");
    std::fs::write(&external_map, b"").unwrap();
    assert_eq!(Path::new(&map_name(&maps, &external_map)), external_map);
    std::fs::write(&bin, crate::ui::tests::SAMPLE).unwrap();
    std::fs::write(
        &lin,
        "[A8BFB945]\nMapFile=missing.j5\n[83F44F0E]\nMapFile=sub/listed.j7\n",
    )
    .unwrap();
    std::fs::write(
        nested.join("listed.j7"),
        include_bytes!("../../../../../../bins/J5v05l19_0923.j5"),
    )
    .unwrap();

    let ctx = egui::Context::default();
    let mut storage = MemoryStorage::default();
    eframe::set_value(&mut storage, "firmware_directory", &directory.path());
    let mut editor = Editor::new(&ctx, None, Some(&storage));
    assert_eq!(editor.directories.firmware_picker_dir(), directory.path());
    editor.links_path = Some(lin.clone());
    editor.directories.maps = maps.clone();
    editor.open_bin(bin.clone()).unwrap();
    let mut dialog = editor.links_dialog.take().unwrap();
    assert!(dialog.error.as_deref().unwrap().contains("missing.j5"));
    dialog.map = nested.join("listed.j7").to_string_lossy().into_owned();
    dialog.mode = Mode::Pick {
        signature: 0xa8bf_b945,
        remember: true,
    };
    dialog.open_selected(&mut editor).unwrap();

    let saved = LinkFile::parse(&std::fs::read(&lin).unwrap()).unwrap();
    let binding = Path::new(saved.map_for(crate::ui::tests::SAMPLE).unwrap());
    assert_eq!(binding, Path::new("sub").join("listed.j7"));
    eframe::App::save(&mut editor, &mut storage);
    let mut editor = Editor::new(&ctx, None, Some(&storage));
    assert_eq!(editor.directories.maps, maps);
    assert_eq!(editor.directories.firmware_picker_dir(), opened);
    assert_eq!(editor.directories.map_picker_dir(), nested);
    editor.open_bin(bin).unwrap();
    assert!(editor.links_dialog.is_none());
    assert_eq!(editor.catalog_source, "listed.j7");
    std::fs::remove_dir_all(opened).unwrap();
    assert_eq!(editor.directories.firmware_picker_dir(), directory.path());
}

#[test]
fn external_database_edits_are_not_overwritten() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("Ctp.lin");
    let mut database = Database::open(path.clone()).unwrap();
    database.set(0xa8bf_b945, "L19.j5").unwrap();
    std::fs::write(&path, "; external change\n").unwrap();
    assert!(database.remove(0xa8bf_b945).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"; external change\n");
}
