mod calibration;
mod mapped;
mod passport;
mod rom;

pub use calibration::{Batch, CalibrationKind};
pub(crate) use mapped::{Encoding, Storage};
pub use mapped::{MapCalibration, MappedError};
pub use passport::PassportField;
pub use rom::RomMode;

use std::fs;
use std::io::Write;
use std::path::Path;

use thiserror::Error;

pub const IMAGE_SIZE: usize = 0x10000;
const FLASH_SUM: usize = 0xFFFE;
const FLASH_COMPLEMENT: usize = 0xFFFA;

#[derive(Debug, Error)]
pub enum FirmwareError {
    #[error("Ожидался BIN размером 65 536 байт. Получено {actual} байт.")]
    InvalidSize { actual: usize },
    #[error("Ожидался образ Январь 5.1 с идентификатором ПО.")]
    UnsupportedImage,
    #[error("Ячейка {index} находится за пределами калибровки из {count} значений.")]
    InvalidIndex { index: usize, count: usize },
    #[error("Эта калибровка доступна для чтения.")]
    ReadOnly,
    #[error("Введите конечное число.")]
    NonFinite,
    #[error("В BIN не распознана поддерживаемая схема защиты калибровок.")]
    UnknownRomControl,
    #[error("Поле паспорта принимает до {width} печатных символов ASCII.")]
    InvalidPassportText { width: usize },
    #[error("Неизвестное смещение или номер флага.")]
    InvalidFlag,
    #[error("Не удалось прочитать BIN. {0}")]
    Read(#[from] std::io::Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveMode {
    /// Fail if another file is already present at the destination.
    Create,
    /// Atomically replace an existing file, or create a new one.
    Replace,
}

impl SaveMode {
    /// Writes bytes through a temporary file in the destination directory.
    pub fn write_bytes(self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        let directory = path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
        temporary.write_all(bytes)?;
        temporary.as_file().sync_all()?;
        match self {
            Self::Create => temporary.persist_noclobber(path)?,
            Self::Replace => temporary.persist(path)?,
        };
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChecksumKind {
    Flash,
    FlashComplement,
    Calibration6000,
    Calibration8000,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checksum {
    pub kind: ChecksumKind,
    pub stored: u16,
    pub calculated: u16,
}

impl ChecksumKind {
    pub fn updated_on_save(self) -> bool {
        matches!(self, Self::Flash | Self::FlashComplement)
    }
}

impl Checksum {
    pub fn valid(self) -> bool {
        self.stored == self.calculated
    }
}

struct ByteEdit {
    address: usize,
    before: u8,
    after: u8,
}

pub struct Image {
    rom_layout: Option<rom::Layout>,
    passport_layout: passport::PassportLayout,
    data: Vec<u8>,
    saved: Vec<u8>,
    checksums: Vec<Checksum>,
    undo: Vec<Vec<ByteEdit>>,
    redo: Vec<Vec<ByteEdit>>,
    revision: u64,
}

impl Image {
    pub fn new(data: Vec<u8>) -> Result<Self, FirmwareError> {
        if data.len() != IMAGE_SIZE {
            return Err(FirmwareError::InvalidSize { actual: data.len() });
        }
        let id = &data[0x6020..0x6028];
        if &data[0x600A..0x600E] != b"J5.1"
            || !id.starts_with(b"J5")
            || !id
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        {
            return Err(FirmwareError::UnsupportedImage);
        }
        Ok(Self {
            rom_layout: rom::Layout::locate(&data),
            passport_layout: passport::PassportLayout::detect(&data),
            checksums: checksums(&data),
            saved: data.clone(),
            data,
            undo: Vec::new(),
            redo: Vec::new(),
            revision: 0,
        })
    }

    pub fn software_id(&self) -> &str {
        std::str::from_utf8(&self.data[0x6020..0x6028]).expect("validated firmware identifier")
    }

    /// Bytes of the working image. Use [Self::to_bin] to export an image with updated checksums.
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn saved_bytes(&self) -> &[u8] {
        &self.saved
    }

    /// Changes when the working image or its saved baseline is updated.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Reads the decoded value, returning `None` for a node outside the calibration.
    pub fn flag(&self, address: u16, bit: u8) -> Option<bool> {
        flag_mask(address, bit).map(|mask| self.data[usize::from(address)] & mask != 0)
    }

    pub fn saved_flag(&self, address: u16, bit: u8) -> Option<bool> {
        flag_mask(address, bit).map(|mask| self.saved[usize::from(address)] & mask != 0)
    }

    pub fn set_flag(&mut self, address: u16, bit: u8, checked: bool) -> Result<(), FirmwareError> {
        let mask = flag_mask(address, bit).ok_or(FirmwareError::InvalidFlag)?;
        let address = usize::from(address);
        let before = self.data[address];
        let after = if checked {
            before | mask
        } else {
            before & !mask
        };
        let mut edits = Vec::new();
        append_edits(&mut edits, &self.data, address, &[after]);
        self.commit_byte_edits(edits);
        Ok(())
    }

    pub fn rpm(&self, index: usize) -> Option<u16> {
        (index < 16).then(|| word(&self.data, 0x623C + index * 2))
    }

    pub fn load_axis(&self, index: usize) -> Option<u32> {
        if index >= 16 {
            return None;
        }
        let factor = f64::from(self.data[0x6066]);
        if factor == 0.0 {
            return None;
        }
        let step = (256.0 / (6.0 * factor / 8.0) * 16.0).round() as u32;
        Some(u32::from(word(&self.data, 0x6064)) / 6 + step * index as u32)
    }

    pub fn rom_mode(&self) -> RomMode {
        self.rom_mode_in(&self.data)
    }

    pub fn saved_rom_mode(&self) -> RomMode {
        self.rom_mode_in(&self.saved)
    }

    fn rom_mode_in(&self, bytes: &[u8]) -> RomMode {
        if let Some(layout) = self.rom_layout {
            layout.mode(bytes)
        } else if self.checksums.len() > 2 {
            RomMode::Unknown
        } else {
            RomMode::Unsupported
        }
    }

    pub fn set_rom_control(&mut self, enabled: bool) -> Result<(), FirmwareError> {
        let before = self.rom_mode();
        let after = match (before, enabled) {
            (RomMode::Unknown | RomMode::Unsupported, _) => {
                return Err(FirmwareError::UnknownRomControl);
            }
            (RomMode::Stock, false) => RomMode::CtpDisabled,
            (_, true) => RomMode::Stock,
            (_, false) => before,
        };
        let mut edits = Vec::new();
        if before != after {
            let layout = self.rom_layout.expect("recognized ROM layout");
            for (address, bytes) in layout
                .offsets()
                .into_iter()
                .zip(after.bytes().expect("known ROM mode"))
            {
                append_edits(&mut edits, &self.data, address, &bytes);
            }
            self.commit_byte_edits(edits);
        }
        Ok(())
    }

    fn commit_byte_edits(&mut self, edits: Vec<ByteEdit>) {
        if !edits.is_empty() {
            self.apply(&edits, true);
            self.undo.push(edits);
            self.redo.clear();
        }
    }

    fn apply(&mut self, edits: &[ByteEdit], forward: bool) {
        for edit in edits {
            self.data[edit.address] = if forward { edit.after } else { edit.before };
        }
        refresh_checksums(&mut self.checksums, &self.data);
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn undo(&mut self) -> bool {
        if let Some(edit) = self.undo.pop() {
            self.apply(&edit, false);
            self.redo.push(edit);
            return true;
        }
        false
    }

    pub fn redo(&mut self) -> bool {
        if let Some(edit) = self.redo.pop() {
            self.apply(&edit, true);
            self.undo.push(edit);
            return true;
        }
        false
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn has_changes(&self) -> bool {
        self.data != self.saved
    }

    pub fn checksums(&self) -> &[Checksum] {
        &self.checksums
    }

    /// Writes an updated BIN atomically and updates the saved baseline on success.
    pub fn save(&mut self, path: &Path, mode: SaveMode) -> std::io::Result<()> {
        let output = self.to_bin();
        mode.write_bytes(path, &output)?;
        self.saved.clone_from(&output);
        self.data = output;
        refresh_checksums(&mut self.checksums, &self.data);
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    /// Exports the current image with recalculated Flash checksums.
    pub fn to_bin(&self) -> Vec<u8> {
        let mut output = self.data.clone();
        update_flash_checksum(
            output
                .as_mut_slice()
                .try_into()
                .expect("validated Flash size"),
        );
        output
    }
}

fn flag_mask(address: u16, bit: u8) -> Option<u8> {
    let start = usize::from(address);
    (calibration_range(start, start + 1) && bit < 8).then(|| 1 << bit)
}

fn calibration_range(start: usize, end: usize) -> bool {
    start >= 0x5F00 && end <= 0xA000 && !(start < 0x6050 && end > 0x600A)
}

fn append_edits(edits: &mut Vec<ByteEdit>, bytes: &[u8], start: usize, payload: &[u8]) {
    edits.extend(payload.iter().enumerate().filter_map(|(index, &after)| {
        let address = start + index;
        let before = bytes[address];
        (before != after).then_some(ByteEdit {
            address,
            before,
            after,
        })
    }));
}

fn quantize_raw(value: f64, scale: f64, zero: f64, (min, max): (f64, f64)) -> f64 {
    (value / scale + zero).round().clamp(min, max)
}

pub fn open(path: &Path) -> Result<Image, FirmwareError> {
    Image::new(fs::read(path)?)
}

fn word(bytes: &[u8], address: usize) -> u16 {
    u16::from_le_bytes([bytes[address], bytes[address + 1]])
}

fn put_word(bytes: &mut [u8], address: usize, value: u16) {
    bytes[address..address + 2].copy_from_slice(&value.to_le_bytes());
}

fn sum(bytes: &[u8]) -> u16 {
    bytes
        .iter()
        .fold(0u16, |acc, &byte| acc.wrapping_add(u16::from(byte)))
}

fn flash_sum(bytes: &[u8]) -> u16 {
    sum(&bytes[..FLASH_COMPLEMENT])
        .wrapping_add(sum(&bytes[0xFFFC..FLASH_SUM]))
        .wrapping_add(0x01FE)
}

/// Updates the complementary Flash checksum words without changing calibrations.
pub fn update_flash_checksum(bytes: &mut [u8; IMAGE_SIZE]) {
    let total = flash_sum(bytes);
    put_word(bytes, FLASH_COMPLEMENT, !total);
    put_word(bytes, FLASH_SUM, total);
}

fn checksums(bytes: &[u8]) -> Vec<Checksum> {
    let code = &bytes[..0x5F00];
    let mut kinds = vec![ChecksumKind::Flash, ChecksumKind::FlashComplement];
    for (kind, signature) in [
        (
            ChecksumKind::Calibration6000,
            b"\x90\x5A\x23\xE4\x93\xFA\x90\x5A\x24\xE4\x93\xFB".as_slice(),
        ),
        (
            ChecksumKind::Calibration8000,
            b"\x90\xB6\xFD\xE4\x93\xFA\x90\xB6\xFE\xE4\x93\xFB".as_slice(),
        ),
    ] {
        if code
            .windows(signature.len())
            .any(|window| window == signature)
        {
            kinds.push(kind);
        }
    }
    let flash = flash_sum(bytes);
    kinds
        .into_iter()
        .map(|kind| checksum(kind, bytes, flash))
        .collect()
}

fn refresh_checksums(checksums: &mut [Checksum], bytes: &[u8]) {
    let flash = flash_sum(bytes);
    for value in checksums {
        *value = checksum(value.kind, bytes, flash);
    }
}

fn checksum(kind: ChecksumKind, bytes: &[u8], flash: u16) -> Checksum {
    let (address, calculated) = match kind {
        ChecksumKind::Flash => (FLASH_SUM, flash),
        ChecksumKind::FlashComplement => (FLASH_COMPLEMENT, !flash),
        ChecksumKind::Calibration6000 => (0x5A23, sum(&bytes[0x6000..0x8000])),
        ChecksumKind::Calibration8000 => (0xB6FD, sum(&bytes[0x8000..0xA000])),
    };
    Checksum {
        kind,
        stored: word(bytes, address),
        calculated,
    }
}

#[cfg(test)]
#[path = "tests/firmware.rs"]
mod tests;
