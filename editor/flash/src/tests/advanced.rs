use super::*;

const L19: &[u8] = include_bytes!("../../../../bins/J5v05l19.bin");

#[test]
fn preparation_matches_combi_loader_patch_sites() {
    let image = FlashOptions {
        remove_calibration_checks: true,
        remove_error_mask: true,
        ..FlashOptions::default()
    }
    .prepare(L19.to_vec())
    .unwrap();

    let changes: Vec<_> = L19
        .iter()
        .zip(image.bytes())
        .enumerate()
        .filter_map(|(offset, (before, after))| {
            (offset < 0xfffa && before != after).then_some((offset, *after))
        })
        .collect();
    assert_eq!(
        changes,
        [
            (0x4d16, 0),
            (0x4d17, 0),
            (0x532a, 0),
            (0x532b, 0),
            (0x53ab, 0),
            (0x53ac, 0)
        ]
    );
}

#[test]
fn fixed_checksum_matches_the_whole_image_even_across_wrap() {
    let initial = stored_checksum(L19);
    for target in [0, 0xffff, initial, initial.wrapping_sub(1)] {
        let image = FlashOptions {
            checksum: Some(target),
            ..FlashOptions::default()
        }
        .prepare(L19.to_vec())
        .unwrap();
        let measured = image
            .bytes()
            .iter()
            .fold(0u16, |sum, &byte| sum.wrapping_add(u16::from(byte)));
        assert_eq!(measured, target);
        assert_eq!(stored_checksum(image.bytes()), target);
        assert_eq!(&image.bytes()[0xfffa..0xfffc], &(!target).to_le_bytes());
    }
}

#[test]
fn original_mode_does_not_apply_the_other_options() {
    let image = FlashOptions {
        original: true,
        remove_calibration_checks: true,
        remove_error_mask: true,
        checksum: Some(0x1234),
        starter_relay: Some("unused".into()),
    }
    .prepare(L19.to_vec())
    .unwrap();
    assert_eq!(image.bytes(), L19);
}
