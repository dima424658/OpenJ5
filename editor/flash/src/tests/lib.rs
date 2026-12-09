use super::*;

const L19: &[u8] = include_bytes!("../../../../bins/J5v05l19.bin");
const I02: &[u8] = include_bytes!("../../../../bins/J5v13i02.bin");

#[test]
fn validates_the_stock_l19_image_and_detects_readback_errors() {
    let image = WriteImage::new(L19.to_vec()).unwrap();
    assert_eq!(image.bytes(), L19);
    image.verify_readback(L19).unwrap();
    assert!(matches!(
        image.verify_readback(&L19[..32]),
        Err(FlashImageError::ReadbackSize(32))
    ));
    let mut different = L19.to_vec();
    different[0x7000] ^= 1;
    assert!(matches!(
        image.verify_readback(&different),
        Err(FlashImageError::ReadbackMismatch { offset: 0x7000, .. })
    ));
    assert!(matches!(
        WriteImage::new(different),
        Err(FlashImageError::Checksum { .. })
    ));
    assert!(matches!(
        WriteImage::new(I02.to_vec()),
        Err(FlashImageError::UnsupportedImage(id)) if id == "J5V13I02"
    ));
}

#[test]
fn only_publishes_complete_dumps_and_preserves_existing_backups() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("flash.bin");
    assert!(matches!(
        save_dump(&path, &L19[..32]),
        Err(FlashImageError::ReadbackSize(32))
    ));
    assert!(!path.exists());
    save_dump(&path, L19).unwrap();
    assert!(matches!(
        save_dump(&path, I02),
        Err(FlashImageError::Save(error)) if error.kind() == io::ErrorKind::AlreadyExists
    ));
    assert_eq!(std::fs::read(path).unwrap(), L19);
}
