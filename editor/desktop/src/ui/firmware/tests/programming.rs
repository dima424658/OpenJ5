use super::*;

#[test]
fn read_detects_an_existing_destination_before_opening_a_port() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("flash.bin");
    fs::write(&output, b"saved backup").unwrap();
    let image = Image::new(crate::demo::SAMPLE.to_vec()).unwrap();
    let mut setup = Setup::new(Action::ReadFlash);
    setup.output = Some(output);
    assert!(matches!(setup.job(&image), Err(error) if error.contains("уже существует")));
}

#[test]
fn prepare_saves_the_current_bin_without_touching_a_port() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("prepared.bin");
    let image = Image::new(crate::demo::SAMPLE.to_vec()).unwrap();
    let mut setup = Setup::new(Action::PrepareFlash);
    setup.output = Some(output.clone());
    setup.checksum = "0x4d22".into();
    let job = setup.job(&image).unwrap();
    let completed = job
        .run("", Duration::ZERO, |_| panic!("serial event"))
        .unwrap();

    assert_eq!(completed.open_bin, Some(output.clone()));
    let bytes = fs::read(&output).unwrap();
    assert_eq!(&bytes[bytes.len() - 2..], &0x4d22_u16.to_le_bytes());
    assert!(
        Image::new(bytes)
            .unwrap()
            .checksums()
            .iter()
            .all(|sum| sum.valid())
    );
}
