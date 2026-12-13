//! Image validation and Flash frames for the Janvar 5.1 loader.

pub mod advanced;
pub mod programmer;
pub mod read;
pub mod session;
pub mod write;

use std::io;
use std::path::Path;

use janvar_editor::firmware::{ChecksumKind, FirmwareError, IMAGE_SIZE, Image, SaveMode};
use thiserror::Error;

pub const BLOCK_SIZE: usize = 128;
pub const EEPROM_SIZE: usize = 512;

#[derive(Debug, Error)]
pub enum FlashImageError {
    #[error(transparent)]
    Firmware(#[from] FirmwareError),
    #[error("firmware {0} is not supported for programming 2112-1411020-41")]
    UnsupportedImage(String),
    #[error("{kind:?} checksum is {stored:#06x}, expected {calculated:#06x}")]
    Checksum {
        kind: ChecksumKind,
        stored: u16,
        calculated: u16,
    },
    #[error("expected {IMAGE_SIZE} Flash bytes, received {0}")]
    ReadbackSize(usize),
    #[error("Flash differs at offset {offset:#06x}: expected {expected:#04x}, read {actual:#04x}")]
    ReadbackMismatch {
        offset: usize,
        expected: u8,
        actual: u8,
    },
    #[error("could not save the Flash dump: {0}")]
    Save(#[source] io::Error),
}

/// A supported BIN whose stored checksums match its contents.
pub struct WriteImage(Image);

impl WriteImage {
    pub fn new(bytes: Vec<u8>) -> Result<Self, FlashImageError> {
        let image = Image::new(bytes)?;
        let supported = match image.software_id() {
            "J5V05J16" => image.bytes().starts_with(b"\x02\x13\x58\x02\x07\x45"),
            "J5V05N35" => image.bytes().starts_with(b"\x02\x13\x52\x02\x07\x45"),
            "J5V05L19" => {
                image.bytes().starts_with(b"\x02\x20\x4D\x02\x07\x8C")
                    && &image.bytes()[0x3F95..0x3F98] == b"\x90\x6A\xC8"
                    && image
                        .checksums()
                        .iter()
                        .any(|c| c.kind == ChecksumKind::Calibration6000 && c.address == 0x5A23)
                    && image
                        .checksums()
                        .iter()
                        .any(|c| c.kind == ChecksumKind::Calibration8000 && c.address == 0xB6FD)
                    && &image.bytes()[0x5317..0x531C] == b"\x90\x5A\x23\xE4\x93"
                    && &image.bytes()[0x5398..0x539D] == b"\x90\xB6\xFD\xE4\x93"
            }
            _ => false,
        };
        if !supported || &image.bytes()[0x600A..0x600E] != b"J5.1" {
            return Err(FlashImageError::UnsupportedImage(
                image.software_id().to_owned(),
            ));
        }
        if let Some(checksum) = image.checksums().iter().find(|checksum| !checksum.valid()) {
            return Err(FlashImageError::Checksum {
                kind: checksum.kind,
                stored: checksum.stored,
                calculated: checksum.calculated,
            });
        }
        Ok(Self(image))
    }

    pub fn bytes(&self) -> &[u8] {
        self.0.bytes()
    }

    pub fn verify_readback(&self, readback: &[u8]) -> Result<(), FlashImageError> {
        check_dump_size(readback)?;
        for (offset, (&expected, &actual)) in self.bytes().iter().zip(readback).enumerate() {
            if expected != actual {
                return Err(FlashImageError::ReadbackMismatch {
                    offset,
                    expected,
                    actual,
                });
            }
        }
        Ok(())
    }
}

/// Saves a full dump byte for byte, with no replacement of an existing backup.
pub fn save_dump(path: &Path, bytes: &[u8]) -> Result<(), FlashImageError> {
    check_dump_size(bytes)?;
    SaveMode::Create
        .write_bytes(path, bytes)
        .map_err(FlashImageError::Save)
}

pub fn save_eeprom(path: &Path, bytes: &[u8; EEPROM_SIZE]) -> io::Result<()> {
    SaveMode::Create.write_bytes(path, bytes)
}

fn check_dump_size(bytes: &[u8]) -> Result<(), FlashImageError> {
    if bytes.len() != IMAGE_SIZE {
        return Err(FlashImageError::ReadbackSize(bytes.len()));
    }
    Ok(())
}

fn block_address(offset: usize) -> Option<[u8; 2]> {
    if offset >= IMAGE_SIZE || !offset.is_multiple_of(BLOCK_SIZE) {
        return None;
    }
    Some((offset as u16).to_be_bytes())
}

fn frame_sum(bytes: &[u8]) -> u8 {
    bytes.iter().copied().fold(0, u8::wrapping_add)
}

#[cfg(test)]
#[path = "tests/lib.rs"]
mod tests;
