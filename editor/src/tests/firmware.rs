use super::*;
use crate::test_fixtures::{AIR_CHARGE, FAN_OFF, FAN_ON, IDLE, IGNITION, calibration, reference};

const SAMPLE: &[u8; IMAGE_SIZE] = include_bytes!("../../../bins/J5v05l19.bin");
const I02: &[u8] = include_bytes!("../../../bins/J5v13i02.bin");
const VENDOR: &[u8] = include_bytes!("../../../bins/J5v05l19a.bin");

fn readback(image: &mut Image) -> Vec<u8> {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("output.bin");
    image.save(&path, SaveMode::Create).unwrap();
    assert!(
        open(&path)
            .unwrap()
            .checksums()
            .iter()
            .filter(|sum| sum.kind.updated_on_save())
            .all(|sum| sum.valid())
    );
    std::fs::read(path).unwrap()
}

fn changed(before: &[u8], after: &[u8]) -> Vec<usize> {
    before
        .iter()
        .zip(after)
        .enumerate()
        .filter_map(|(index, (a, b))| (a != b).then_some(index))
        .collect()
}

fn calibration_changes(before: &[u8], after: &[u8]) -> Vec<usize> {
    let mut baseline = before.to_vec();
    passport::synchronize(&mut baseline);
    changed(&baseline, after)
        .into_iter()
        .filter(|offset| !matches!(offset, 0xFFFA..=0xFFFB | 0xFFFE..=0xFFFF))
        .collect()
}

#[test]
fn scalar_temperatures_match_ctp_edits() {
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    assert_eq!(calibration(&image, FAN_ON).value(&image, 0).unwrap(), 101.0);
    assert_eq!(calibration(&image, FAN_OFF).value(&image, 0).unwrap(), 98.0);
    calibration(&image, FAN_ON)
        .set(&mut image, 0, 42.0)
        .unwrap();
    calibration(&image, FAN_OFF)
        .set(&mut image, 0, 150.0)
        .unwrap();
    let bin = readback(&mut image);
    assert_eq!(calibration_changes(SAMPLE, &bin), [0x60C7, 0x60C8]);
    assert_eq!(bin[0x60C7], 0xBE);
    assert_eq!(bin[0x60C8], 0x52);
    let decoded = Image::new(bin).unwrap();
    assert_eq!(
        calibration(&decoded, FAN_ON).value(&decoded, 0).unwrap(),
        42.0
    );
    assert_eq!(
        calibration(&decoded, FAN_OFF).value(&decoded, 0).unwrap(),
        150.0
    );
}

#[test]
fn two_dimensional_curve_round_trips_only_selected_node() {
    for stock in [SAMPLE.as_slice(), I02] {
        let mut image = Image::new(stock.to_vec()).unwrap();
        assert_eq!(calibration(&image, IDLE).value(&image, 0).unwrap(), 1600.0);
        assert_eq!(
            calibration(&image, IDLE).value(&image, 24).unwrap(),
            if stock == I02 { 860.0 } else { 820.0 }
        );
        calibration(&image, IDLE)
            .set(&mut image, 24, 910.0)
            .unwrap();
        assert!(image.undo());
        assert!(!image.has_changes());
        assert!(image.redo());
        let bin = readback(&mut image);
        assert_eq!(calibration_changes(stock, &bin), [0x6F56 + 24]);
        assert_eq!(bin[0x6F56 + 24], 91);
        assert_eq!(
            {
                let reopened = Image::new(bin).unwrap();
                calibration(&reopened, IDLE).value(&reopened, 24).unwrap()
            },
            910.0
        );
    }
}

#[test]
fn three_dimensional_table_round_trips_signed_ctp_sample() {
    let parameter = IGNITION;
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    let index = 17;
    assert_eq!(
        calibration(&image, parameter).value(&image, index).unwrap(),
        21.0
    );
    calibration(&image, parameter)
        .set(&mut image, index, -25.5)
        .unwrap();
    let bin = readback(&mut image);
    assert_eq!(calibration_changes(SAMPLE, &bin), [0x6AD9]);
    assert_eq!(bin[0x6AD9], 0xCD);
    assert_eq!(
        {
            let reopened = Image::new(bin).unwrap();
            calibration(&reopened, parameter)
                .value(&reopened, index)
                .unwrap()
        },
        -25.5
    );
}

#[test]
fn mapped_table_addresses_follow_row_major_order() {
    let image = Image::new(SAMPLE.to_vec()).unwrap();
    let map = calibration(&image, IGNITION);
    assert_eq!(map.shape(), [16, 16]);
    for (index, address) in [(0, 0x6AC8), (1, 0x6AC9), (16, 0x6AD8), (255, 0x6BC7)] {
        assert_eq!(map.byte_address(index), Some(address));
    }
    assert_eq!(map.byte_address(256), None);
}

#[test]
fn mapped_encodings_round_trip_every_possible_byte() {
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    for id in [IGNITION, IDLE, FAN_ON, FAN_OFF, AIR_CHARGE] {
        let map = calibration(&image, id);
        let address = map.byte_address(0).unwrap();
        for raw in 0..=255 {
            image.data[address] = raw;
            let value = map.value(&image, 0).unwrap();
            map.set(&mut image, 0, value).unwrap();
            assert_eq!(image.bytes()[address], raw);
        }
    }
    assert!(!image.can_undo());
}

#[test]
fn invalid_numeric_edits_leave_image_untouched() {
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    for (param, index, input) in [
        (FAN_ON, 0, f64::NAN),
        (FAN_ON, 0, f64::INFINITY),
        (IDLE, 39, 950.0),
        (IGNITION, 256, 0.0),
    ] {
        assert!(
            calibration(&image, param)
                .set(&mut image, index, input)
                .is_err()
        );
    }
    assert!(!image.can_undo());
    assert_eq!(image.bytes(), SAMPLE);
}

#[test]
fn edits_and_saves_a_calibration_with_a_new_software_identifier() {
    let mut bytes = SAMPLE.to_vec();
    bytes[0x6020..0x6028].copy_from_slice(b"J5REVIEW");
    let mut image = Image::new(bytes.clone()).unwrap();
    let map = reference("J5V05L19");
    let entry = &map.entries()[map.find(FAN_ON).unwrap()];
    let fan = entry.numeric(&image).unwrap();
    assert_eq!(fan.value(&image, 0), Some(101.0));
    fan.set(&mut image, 0, 42.0).unwrap();
    assert!(image.undo());
    assert_eq!(image.bytes(), bytes);
    assert!(image.redo());
    let saved = Image::new(readback(&mut image)).unwrap();
    assert_eq!(saved.software_id(), "J5V05L19");
    assert_eq!(fan.value(&saved, 0), Some(42.0));
}

#[test]
fn detects_known_calibration_protection_variants() {
    for (bin, mode) in [
        (SAMPLE.as_slice(), RomMode::Stock),
        (VENDOR, RomMode::VendorDisabled),
        (I02, RomMode::Unsupported),
    ] {
        assert_eq!(Image::new(bin.to_vec()).unwrap().rom_mode(), mode);
    }
}

#[test]
fn disable_and_restore_stock_are_inverse() {
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    image.set_rom_control(false).unwrap();
    assert_eq!(image.rom_mode(), RomMode::CtpDisabled);
    assert_eq!(&image.bytes()[0x6000..0xA000], &SAMPLE[0x6000..0xA000]);
    assert!(image.undo());
    assert_eq!(image.bytes(), SAMPLE);
    assert!(image.redo());
    assert_eq!(image.rom_mode(), RomMode::CtpDisabled);
    let saved = readback(&mut image);
    assert_eq!(Image::new(saved).unwrap().rom_mode(), RomMode::CtpDisabled);
    image.set_rom_control(true).unwrap();
    assert_eq!(image.rom_mode(), RomMode::Stock);
    assert_eq!(
        readback(&mut image),
        Image::new(SAMPLE.to_vec()).unwrap().to_bin()
    );
}

#[test]
fn restoration_preserves_user_calibrations_and_vendor_metadata() {
    let mut disabled = Image::new(SAMPLE.to_vec()).unwrap();
    disabled.set_rom_control(false).unwrap();
    for mut image in [disabled, Image::new(VENDOR.to_vec()).unwrap()] {
        calibration(&image, FAN_ON)
            .set(&mut image, 0, 114.0)
            .unwrap();
        let calibrated = image.to_bin();
        image.set_rom_control(true).unwrap();
        let restored = readback(&mut image);
        assert_eq!(restored[..0x5A23], SAMPLE[..0x5A23]);
        for range in [0x6000..0x8000, 0xF294..0xF295, 0xFFFC..0xFFFE] {
            assert_eq!(restored[range.clone()], calibrated[range]);
        }
        assert_eq!(image.rom_mode(), RomMode::Stock);
    }
}

#[test]
fn ctp_can_disable_partial_patterns_without_guessing_restoration() {
    let mut partial = SAMPLE.to_vec();
    partial[0x2530] = 0;
    partial[0x2531] = 0;
    let mut changed_context = SAMPLE.to_vec();
    changed_context[0x4D18] ^= 1;
    for (bin, mode) in [
        (partial, RomMode::Unknown),
        (changed_context, RomMode::Unknown),
        (I02.to_vec(), RomMode::Unsupported),
    ] {
        let mut image = Image::new(bin.clone()).unwrap();
        assert_eq!(image.rom_mode(), mode);
        assert!(image.set_rom_control(true).is_err());
        if mode == RomMode::Unknown {
            image.set_rom_control(false).unwrap();
            assert_eq!(&image.bytes()[0x4d16..0x4d18], &[0x54, 0x7f]);
            assert!(image.undo());
        } else {
            assert!(image.set_rom_control(false).is_err());
        }
        assert!(!image.can_undo());
        assert_eq!(image.data, bin);
    }
}

#[test]
fn saves_ctp_flash_checksums_and_reports_regional_checksums() {
    for (stock, expected) in [(SAMPLE.as_slice(), 0x7602), (I02, 0xB4CE)] {
        let mut image = Image::new(stock.to_vec()).unwrap();
        assert_eq!(image.checksums()[0].stored, expected);
        assert_eq!(image.checksums()[0].calculated, expected);
        calibration(&image, FAN_ON)
            .set(&mut image, 0, -40.0)
            .unwrap();
        let bin = readback(&mut image);
        let checksum =
            |bytes: &[u8]| bytes.iter().map(|&value| u32::from(value)).sum::<u32>() as u16;
        assert_eq!(word(&bin, 0xFFFE), checksum(&bin));
        assert_eq!(word(&bin, 0xFFFA), !checksum(&bin));
        assert_eq!(&bin[0xFFFC..0xFFFE], &stock[0xFFFC..0xFFFE]);
        assert_eq!(word(&bin, 0x5A23), word(stock, 0x5A23));
        assert_eq!(word(&bin, 0xB6FD), word(stock, 0xB6FD));
        if stock == SAMPLE {
            assert_eq!(
                image.checksums()[2].calculated,
                checksum(&bin[0x6000..0x8000])
            );
            assert_eq!(
                image.checksums()[3].calculated,
                checksum(&bin[0x8000..0xA000])
            );
            assert!(!image.checksums()[2].valid());
        } else {
            assert_eq!(image.checksums().len(), 2);
        }
    }
}

#[test]
fn saving_preserves_regional_checksum_words_and_reports_stale_values() {
    let mut edited = SAMPLE.to_vec();
    edited[0x60C8] -= 1;
    let total = flash_sum(&edited);
    put_word(&mut edited, FLASH_COMPLEMENT, !total);
    put_word(&mut edited, FLASH_SUM, total);
    let mut image = Image::new(edited.clone()).unwrap();
    assert!(image.checksums()[0].valid());
    assert!(!image.checksums()[2].valid());
    let saved = readback(&mut image);
    assert!(calibration_changes(&edited, &saved).is_empty());
    assert_eq!(word(&saved, 0x5A23), word(&edited, 0x5A23));
    assert_eq!(image.checksums()[2].calculated, 0xD3AD);
}

#[test]
fn saving_failed_copy_preserves_destination_and_edit_history() {
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("original.bin");
    std::fs::write(&path, SAMPLE).unwrap();
    calibration(&image, FAN_ON)
        .set(&mut image, 0, 42.0)
        .unwrap();
    assert!(image.save(&path, SaveMode::Create).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), SAMPLE);
    assert_eq!(changed(image.saved_bytes(), image.bytes()), [0x60C8]);
    assert!(image.can_undo());
    image.save(&path, SaveMode::Replace).unwrap();
    assert!(!image.has_changes());
    assert!(image.undo());
    assert_eq!(changed(image.saved_bytes(), image.bytes()), [0x60C8]);
}

#[test]
fn validates_bin_format_independently_of_regional_checksum_routines() {
    assert!(Image::new(vec![0; IMAGE_SIZE - 1]).is_err());
    assert!(Image::new(vec![0; IMAGE_SIZE]).is_ok());
    let mut incompatible = SAMPLE.to_vec();
    incompatible[0x5317] = 0;
    assert_eq!(Image::new(incompatible).unwrap().checksums().len(), 3);
}

#[test]
fn curve_batch_quantizes_and_undoes_as_one_edit() {
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    let curve = IDLE;
    calibration(&image, curve)
        .apply_batch(&mut image, Batch::Percent, 5.0)
        .unwrap();
    assert_eq!(calibration(&image, curve).value(&image, 0).unwrap(), 1680.0);
    assert_eq!(calibration(&image, curve).value(&image, 24).unwrap(), 860.0);
    assert_eq!(changed(image.saved_bytes(), image.bytes()).len(), 39);
    assert!(image.undo());
    assert!(!image.can_undo());
    assert_eq!(image.bytes(), SAMPLE);
    assert!(image.redo());
    assert_eq!(readback(&mut image)[0x6F56], 168);
}

#[test]
fn surface_batch_quantizes_and_clamps_all_nodes_atomically() {
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    let table = IGNITION;
    assert!(
        calibration(&image, table)
            .apply_batch(&mut image, Batch::Set, f64::NAN)
            .is_err()
    );
    assert!(!image.can_undo());
    calibration(&image, table)
        .apply_batch(&mut image, Batch::Set, -25.3)
        .unwrap();
    assert_eq!(image.to_bin()[0x6AC8..0x6BC8], [0xCD; 256]);
    calibration(&image, table)
        .apply_batch(&mut image, Batch::Percent, f64::MAX)
        .unwrap();
    assert_eq!(image.to_bin()[0x6AC8..0x6BC8], [0x80; 256]);
    assert!(image.undo());
    assert_eq!(image.to_bin()[0x6AC8..0x6BC8], [0xCD; 256]);
    assert!(image.undo());
    assert_eq!(image.bytes(), SAMPLE);
}

#[test]
fn out_of_bounds_reads_and_table_coordinates_are_rejected() {
    let image = Image::new(SAMPLE.to_vec()).unwrap();
    assert_eq!(calibration(&image, FAN_ON).value(&image, 1), None);
    assert_eq!(calibration(&image, IDLE).value(&image, 39), None);
    assert_eq!(
        calibration(&image, IGNITION).value(&image, usize::MAX),
        None
    );
    let catalog = reference(image.software_id());
    let idle = &catalog.entries()[catalog.find(IDLE).unwrap()];
    for (index, expected) in [
        (0, Some(-40.0)),
        (24, Some(80.0)),
        (38, Some(150.0)),
        (39, None),
    ] {
        assert_eq!(idle.axis_value(&image, 0, index), expected);
    }
}

#[test]
fn passport_text_round_trips_in_the_kwp_reply_and_text_copy() {
    for (stock, date, software, raw) in [
        (SAMPLE.as_slice(), "08-05-2003", "J5V05L19", 0xC7A4),
        (I02, "27-03-2000", "J5V13I02", 0xC427),
    ] {
        let mut image = Image::new(stock.to_vec()).unwrap();
        assert_eq!(image.passport(PassportField::ProgrammingDate), Some(date));
        assert_eq!(
            image.passport(PassportField::SoftwareIdentifier),
            Some(software)
        );
        image
            .set_passport(PassportField::EngineType, "SAMARA")
            .unwrap();
        assert_eq!(image.passport(PassportField::EngineType), Some("SAMARA"));
        assert!(image.undo());
        assert!(!image.has_changes());
        assert!(image.redo());
        let (address, width) = image.passport_slot(PassportField::EngineType).unwrap();
        let output = readback(&mut image);
        assert_eq!(&output[raw..raw + width + 1], b"SAMARA         \0");
        assert_eq!(&output[address..address + width], b"SAMARA         ");
        assert_eq!(
            output[address + width],
            sum(&output[address - 5..address + width]) as u8
        );
        assert!(calibration_changes(stock, &output).into_iter().all(|byte| {
            (raw..raw + width).contains(&byte) || (address..=address + width).contains(&byte)
        }));
        assert_eq!(&output[0x6020..0x6028], software.as_bytes());
        let reopened = Image::new(output).unwrap();
        assert_eq!(reopened.passport(PassportField::EngineType), Some("SAMARA"));
    }
}

#[test]
fn supplier_passport_updates_both_copies_and_the_kwp_checksum() {
    use PassportField::{SupplierHardwareNumber, SupplierSoftwareNumber};

    for (stock, software, hardware_reply, raw_base) in [
        (SAMPLE.as_slice(), "1411010-41", 0xC8D8, 0xC77D),
        (I02, "1411010-71", 0xC53B, 0xC400),
    ] {
        let mut image = Image::new(stock.to_vec()).unwrap();
        assert_eq!(image.passport(SupplierHardwareNumber), Some("NOTSUPPORT"));
        assert_eq!(image.passport(SupplierSoftwareNumber), Some(software));
        let duplicate = raw_base + 0x4B;

        image
            .set_passport(SupplierHardwareNumber, "HW-123")
            .unwrap();
        image
            .set_passport(SupplierSoftwareNumber, "SW-123")
            .unwrap();
        assert!(image.undo());
        assert_eq!(image.passport(SupplierSoftwareNumber), Some(software));
        assert!(image.redo());
        let output = readback(&mut image);

        for (field, raw, start, value) in [
            (
                SupplierHardwareNumber,
                raw_base + 0x11,
                hardware_reply,
                b"HW-123    ",
            ),
            (
                SupplierSoftwareNumber,
                raw_base + 0x1C,
                hardware_reply + 17,
                b"SW-123    ",
            ),
        ] {
            let (address, width) = image.passport_slot(field).unwrap();
            assert_eq!(address, start + 5);
            let checksum = start + 5 + width;
            assert_eq!(&output[raw..raw + width], value);
            assert_eq!(output[raw + width], 0);
            assert_eq!(&output[start + 5..checksum], value);
            assert_eq!(output[checksum], sum(&output[start..checksum]) as u8);
            assert_eq!(output[checksum + 1], 0);
        }
        assert_eq!(&output[duplicate..duplicate + 10], software.as_bytes());
        let reopened = Image::new(output).unwrap();
        assert_eq!(reopened.passport(SupplierHardwareNumber), Some("HW-123"));
        assert_eq!(reopened.passport(SupplierSoftwareNumber), Some("SW-123"));
    }
}

#[test]
fn passport_rejects_invalid_text_and_malformed_slots() {
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    for value in ["123456789", "кириллица", "ab\n"] {
        assert!(
            image
                .set_passport(PassportField::SoftwareIdentifier, value)
                .is_err()
        );
    }
    assert!(!image.has_changes());
    let (address, width) = image.passport_slot(PassportField::EngineType).unwrap();
    let mut malformed = SAMPLE.to_vec();
    malformed[address + width] ^= 1;
    let mut image = Image::new(malformed).unwrap();
    assert_eq!(image.passport(PassportField::EngineType), None);
    assert!(
        image
            .set_passport(PassportField::EngineType, "SAMARA")
            .is_err()
    );
}

#[test]
fn passport_resolves_relocated_replies_without_a_known_profile() {
    let mut bytes = SAMPLE.to_vec();
    let replies = 0xC8C1..0xC931;
    bytes.copy_within(replies.clone(), 0xA000);
    bytes[replies].fill(0);
    bytes[0x6020..0x6028].copy_from_slice(b"J5CUSTOM");
    let mut image = Image::new(bytes).unwrap();
    assert_eq!(image.software_id(), "J5CUSTOM");
    assert_eq!(image.checksums().len(), 4);
    assert_eq!(image.rom_mode(), RomMode::Stock);
    assert_eq!(
        image.passport_slot(PassportField::HardwareNumber),
        Some((0xA005, 16))
    );
    assert_eq!(
        image.passport(PassportField::HardwareNumber),
        Some("2112 -1411020-41")
    );
    assert_eq!(
        image.passport(PassportField::ProgrammingDate),
        Some("08-05-2003")
    );
    assert_eq!(
        image.passport(PassportField::SoftwareIdentifier),
        Some("J5V05L19")
    );
    image
        .set_passport(PassportField::HardwareNumber, "2112")
        .unwrap();
    let edited = Image::new(readback(&mut image)).unwrap();
    assert_eq!(edited.passport(PassportField::HardwareNumber), Some("2112"));
}

#[test]
fn checkbox_changes_one_bit_preserves_other_bits_and_survives_save() {
    for (stock, before) in [(SAMPLE.as_slice(), 0x2B), (I02, 0x08)] {
        let mut image = Image::new(stock.to_vec()).unwrap();
        let previous_value = image.flag(0x6051, 1).unwrap();
        image.set_flag(0x6051, 1, !previous_value).unwrap();
        assert_eq!(image.flag(0x6051, 1), Some(!previous_value));
        assert_eq!(image.saved_flag(0x6051, 1), Some(previous_value));
        assert!(image.undo());
        assert!(!image.has_changes());
        assert!(image.redo());
        let bin = readback(&mut image);
        assert_eq!(calibration_changes(stock, &bin), [0x6051]);
        assert_eq!(bin[0x6051], before ^ 0x02);
        let reopened = Image::new(bin).unwrap();
        assert_eq!(reopened.flag(0x6051, 1), Some(!previous_value));
    }
    let mut i02 = Image::new(I02.to_vec()).unwrap();
    assert!(i02.set_flag(0x6051, 8, true).is_err());
    assert!(!i02.has_changes());
}

#[test]
fn single_edits_round_and_clamp_to_the_representable_values() {
    let mut image = Image::new(SAMPLE.to_vec()).unwrap();
    for (parameter, index, input, expected) in [
        (IGNITION, 0, 21.26, 21.5),
        (IGNITION, 0, -25.25, -25.0),
        (IGNITION, 0, f64::MAX, 63.5),
        (IGNITION, 0, -f64::MAX, -64.0),
        (FAN_OFF, 0, 216.0, 215.0),
        (FAN_OFF, 0, -500.0, -40.0),
        (IDLE, 1, 956.0, 960.0),
    ] {
        calibration(&image, parameter)
            .set(&mut image, index, input)
            .unwrap();
        assert_eq!(
            calibration(&image, parameter).value(&image, index),
            Some(expected)
        );
    }
}

#[test]
fn identity_bytes_do_not_gate_open_or_edits_and_kwp_wins_on_save() {
    let mut bytes = SAMPLE.to_vec();
    bytes[0x600a..0x600e].copy_from_slice(b"ABCD");
    bytes[0x6020..0x6028].copy_from_slice(b"XY !\xff\0#?");
    let mut image = Image::new(bytes.clone()).unwrap();
    assert_eq!(image.software_id(), "—");
    let map = reference("J5V05L19");
    let mut entry = map.entries()[map.find(FAN_ON).unwrap()].clone();
    for (address, raw) in [(0x600a, b'Z'), (0x6020, b'Q')] {
        entry.address = Some(address);
        let cal = entry.numeric(&image).unwrap();
        cal.set(&mut image, 0, f64::from(raw) - 40.).unwrap();
        assert_eq!(image.bytes()[address as usize], raw);
        assert!(cal.writable(&image));
    }
    let saved = readback(&mut image);
    // Complete L19 output observed in both CTP builds with protections retained.
    let mut expected = SAMPLE.to_vec();
    expected[0x600a..0x600e].copy_from_slice(b"ZBCD");
    expected[0x6030..0x603a].copy_from_slice(b"08-05-2003");
    expected[0xfffa..0xfffc].copy_from_slice(&(!0x7643u16).to_le_bytes());
    expected[0xfffe..].copy_from_slice(&0x7643u16.to_le_bytes());
    assert_eq!(changed(&expected, &saved), vec![]);

    bytes[0xc921] = 0; // No 0x9A reply: retain the header, even non-text bytes.
    let mut image = Image::new(bytes.clone()).unwrap();
    image.set_flag(0x6020, 7, true).unwrap();
    let saved = readback(&mut image);
    assert_eq!(&saved[0x6020..0x6028], b"\xd8Y !\xff\0#?");
    bytes[0xc921] = 0x8a;
    let id = b"XY\xff #\0. ";
    bytes[0xc926..0xc92e].copy_from_slice(id);
    let saved = Image::new(bytes).unwrap().to_bin();
    assert_eq!(&saved[0x6020..0x6028], id);
    assert_eq!(&saved[0xc7bf..0xc7c7], id);
    assert_eq!(saved[0xc92e], sum(&saved[0xc921..0xc92e]) as u8);
}

#[test]
fn regional_checksum_reference_follows_the_code_operands() {
    let mut bytes = SAMPLE.to_vec();
    bytes.copy_within(0x5a23..0x5a25, 0xf000);
    bytes[0x5318..0x531a].copy_from_slice(&0xf000u16.to_be_bytes());
    bytes[0x531e..0x5320].copy_from_slice(&0xf001u16.to_be_bytes());
    let image = Image::new(bytes).unwrap();
    let check = image
        .checksums()
        .iter()
        .find(|c| c.kind == ChecksumKind::Calibration6000)
        .unwrap();
    assert_eq!(check.address, 0xf000);
    assert!(check.valid());
}

#[test]
fn ctp_disables_first_and_last_independent_sites_within_search_limits() {
    let mut bytes = vec![0; IMAGE_SIZE];
    for start in [0x100, 0x200, 0x300, 0x5fbe] {
        bytes[start..start + 4].copy_from_slice(&[0x90, 0x60, 0x51, 0xe4]);
        bytes[start + 8..start + 10].copy_from_slice(&[0x44, 2]);
    }
    bytes[0x400..0x404].copy_from_slice(&[0x90, 0x60, 0xda, 0xe4]);
    bytes[0x410..0x412].copy_from_slice(&[0x44, 0x80]);
    let mut image = Image::new(bytes.clone()).unwrap();
    image.set_rom_control(false).unwrap();
    assert_eq!(
        changed(&bytes, image.bytes()),
        [0x108, 0x109, 0x308, 0x309, 0x410, 0x411]
    );
    assert!(image.undo());
    assert_eq!(image.bytes(), bytes);
}
