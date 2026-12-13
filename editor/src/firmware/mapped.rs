use super::{Batch, ByteEdit, FirmwareError, Image, append_edits};
use std::borrow::Cow;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Storage {
    U8,
    I8,
    U16Le,
    I16Le,
    U16Be,
    I16Be,
    SplitU16,
}

impl Storage {
    fn width(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            _ => 2,
        }
    }

    fn bounds(self) -> (f64, f64) {
        match self {
            Self::U8 => (0.0, 255.0),
            Self::I8 => (-128.0, 127.0),
            Self::I16Le | Self::I16Be => (-32768.0, 32767.0),
            _ => (0.0, 65535.0),
        }
    }

    fn bits(self, bytes: &[u8]) -> u16 {
        match self {
            Self::U8 | Self::I8 => u16::from(bytes[0]),
            Self::U16Be | Self::I16Be => u16::from_be_bytes([bytes[0], bytes[1]]),
            _ => u16::from_le_bytes([bytes[0], bytes[1]]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Encoding {
    pub storage: Storage,
    pub mask: u16,
    pub scale: f64,
    pub offset: f64,
    pub reciprocal: f64,
    pub zero: f64,
    pub column_major: bool,
}

impl Encoding {
    fn bit_mask(self) -> Option<u16> {
        let full = if self.storage.width() == 1 {
            0xFF
        } else {
            0xFFFF
        };
        let mask = self.mask & full;
        (self.mask != 0 && mask != full).then_some(mask)
    }

    fn raw_bounds(self) -> (f64, f64) {
        if let Some(mask) = self.bit_mask() {
            (
                0.0,
                f64::from(mask.checked_shr(mask.trailing_zeros()).unwrap_or(0)),
            )
        } else {
            self.storage.bounds()
        }
    }

    fn read(self, bytes: &[u8]) -> f64 {
        let bits = self.storage.bits(bytes);
        if let Some(mask) = self.bit_mask() {
            return f64::from(
                (bits & mask)
                    .checked_shr(mask.trailing_zeros())
                    .unwrap_or(0),
            );
        }
        match self.storage {
            Storage::I8 => f64::from(bits as i8),
            Storage::I16Le | Storage::I16Be => f64::from(bits as i16),
            _ => f64::from(bits),
        }
    }

    fn write(self, raw: f64, original: &[u8]) -> [u8; 2] {
        let mut bits = raw as i32 as u16;
        if let Some(mask) = self.bit_mask() {
            bits = self.storage.bits(original) & !mask
                | bits.checked_shl(mask.trailing_zeros()).unwrap_or(0) & mask;
        }
        match self.storage {
            Storage::U16Be | Storage::I16Be => bits.to_be_bytes(),
            _ => bits.to_le_bytes(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MappedError {
    #[error(
        "Адрес не найден. Калибровка может отсутствовать в этом ПО или иметь нестандартное расположение."
    )]
    AddressNotFound,
    #[error("Адрес найден, но формат значения ещё не разобран.")]
    UnsupportedEncoding,
}

/// Bounds-checked numeric record resolved against the open BIN.
#[derive(Clone, Debug)]
pub struct MapCalibration {
    start: usize,
    high_plane: Option<usize>,
    shape: Vec<usize>,
    software: [u8; 8],
    address_token: Option<u32>,
    count: usize,
    encoding: Encoding,
    writable: bool,
}

impl MapCalibration {
    pub(crate) fn resolve(
        image: &Image,
        address: Option<u32>,
        shape: &[usize],
        encoding: Option<Encoding>,
    ) -> Result<Self, MappedError> {
        let address = address.ok_or(MappedError::AddressNotFound)?;
        let packed = resolve_address(address, image.bytes()).ok_or(MappedError::AddressNotFound)?;
        let encoding = encoding.ok_or(MappedError::UnsupportedEncoding)?;
        let (start, high_plane) = if encoding.storage == Storage::SplitU16 {
            ((packed & 0xFFFF) as usize, Some((packed >> 16) as usize))
        } else {
            (packed as usize, None)
        };
        let count = shape
            .iter()
            .try_fold(1usize, |n, &length| n.checked_mul(length))
            .filter(|&n| n > 0)
            .ok_or(MappedError::AddressNotFound)?;
        let stride = if high_plane.is_some() {
            1
        } else {
            encoding.storage.width()
        };
        let size = count
            .checked_mul(stride)
            .ok_or(MappedError::AddressNotFound)?;
        let mut writable = true;
        for base in std::iter::once(start).chain(high_plane) {
            let end = base
                .checked_add(size)
                .filter(|&end| end <= image.bytes().len())
                .ok_or(MappedError::AddressNotFound)?;
            writable &= match address {
                0xFFFFFC0C..=0xFFFFFC0E => {
                    base >= 0x4000
                        && end <= 0xFFF0
                        && !(base < 0x6050 && end > 0x600A)
                        && !(base < 0x5A25 && end > 0x5A23)
                        && !(base < 0xB6FF && end > 0xB6FD)
                }
                0xFFFFFF96 => base >= 0x4000 && end <= 0xA000,
                _ => super::calibration_range(base, end),
            };
        }
        if high_plane.is_some_and(|high| high.abs_diff(start) < size) {
            return Err(MappedError::AddressNotFound);
        }
        Ok(Self {
            start,
            high_plane,
            shape: shape.to_vec(),
            software: *image
                .software_id()
                .as_bytes()
                .first_chunk()
                .expect("validated software ID"),
            address_token: (address != packed).then_some(address),
            count,
            encoding,
            writable,
        })
    }

    pub fn shape(&self) -> &[usize] {
        &self.shape
    }

    pub fn count(&self) -> usize {
        self.count
    }
    pub fn uses_physical_units(&self) -> bool {
        true
    }
    pub fn writable(&self, image: &Image) -> bool {
        self.writable
            && self.compatible(image)
            && self.address_token.is_none_or(|token| {
                let packed = self.start as u32 | ((self.high_plane.unwrap_or(0) as u32) << 16);
                resolve_address(token, image.bytes()) == Some(packed)
            })
    }

    /// The physical range representable by one stored value.
    pub fn value_bounds(&self) -> (f64, f64) {
        let (min, max) = self.encoding.raw_bounds();
        let a = self.decode(min);
        let b = self.decode(max);
        let (mut lower, mut upper) = (a.min(b), a.max(b));
        if self.encoding.reciprocal != 0.0 {
            for raw in [-1.0, 1.0] {
                if (min..=max).contains(&raw) {
                    let value = self.decode(raw);
                    lower = lower.min(value);
                    upper = upper.max(value);
                }
            }
        }
        (lower, upper)
    }

    fn decode(&self, raw: f64) -> f64 {
        let value = if self.encoding.reciprocal == 0.0 {
            raw
        } else {
            self.encoding.reciprocal / if raw == 0.0 { 1.0 } else { raw }
        };
        (value - self.encoding.zero) * self.encoding.scale - self.encoding.offset
    }

    pub fn step(&self) -> f64 {
        if self.encoding.reciprocal == 0.0 {
            self.encoding.scale.abs()
        } else {
            (self.decode(254.0) - self.decode(255.0)).abs()
        }
    }

    fn address(&self, index: usize) -> Option<usize> {
        if index >= self.count {
            return None;
        }
        let linear = if let [columns, rows] = *self.shape()
            && self.encoding.column_major
        {
            (index % columns) * rows + index / columns
        } else {
            index
        };
        let stride = if self.high_plane.is_some() {
            1
        } else {
            self.encoding.storage.width()
        };
        Some(self.start + linear * stride)
    }

    pub fn value(&self, image: &Image, index: usize) -> Option<f64> {
        self.compatible(image)
            .then(|| self.read(image.bytes(), index))
            .flatten()
    }

    pub fn saved_value(&self, image: &Image, index: usize) -> Option<f64> {
        self.compatible(image)
            .then(|| self.read(image.saved_bytes(), index))
            .flatten()
    }

    fn compatible(&self, image: &Image) -> bool {
        image.software_id().as_bytes() == self.software
    }

    pub fn byte_address(&self, index: usize) -> Option<usize> {
        self.address(index)
    }

    /// Returns bytes in storage order, gathering the two planes of a split word.
    pub fn cell_bytes<'a>(&self, image: &'a Image, index: usize) -> Option<Cow<'a, [u8]>> {
        if !self.compatible(image) {
            return None;
        }
        let address = self.address(index)?;
        if self.high_plane.is_some() {
            Some(Cow::Owned(
                self.stored_bytes(image.bytes(), address).to_vec(),
            ))
        } else {
            image
                .bytes()
                .get(address..address + self.encoding.storage.width())
                .map(Cow::Borrowed)
        }
    }

    fn stored_bytes(&self, bytes: &[u8], address: usize) -> [u8; 2] {
        let second = match self.high_plane {
            Some(high) => bytes[high + (address - self.start)],
            None if self.encoding.storage.width() == 2 => bytes[address + 1],
            None => 0,
        };
        [bytes[address], second]
    }

    fn read(&self, bytes: &[u8], index: usize) -> Option<f64> {
        let address = self.address(index)?;
        let raw = self.encoding.read(&self.stored_bytes(bytes, address));
        Some(self.decode(raw))
    }

    pub fn set(&self, image: &mut Image, index: usize, value: f64) -> Result<(), FirmwareError> {
        self.set_cells(image, [(index, value)])
    }

    pub fn apply_batch(
        &self,
        image: &mut Image,
        operation: Batch,
        input: f64,
    ) -> Result<(), FirmwareError> {
        if !self.writable(image) {
            return Err(FirmwareError::ReadOnly);
        }
        if !input.is_finite() {
            return Err(FirmwareError::NonFinite);
        }
        let (min, max) = self.value_bounds();
        let cells = (0..self.count()).map(|index| {
            let current = self.value(image, index).expect("valid mapped cell");
            (index, operation.target(current, input).clamp(min, max))
        });
        let edits = self.cell_edits(image, cells)?;
        image.commit_byte_edits(edits);
        Ok(())
    }

    /// Updates cells as one undoable edit. The last value for each index wins.
    pub fn set_cells(
        &self,
        image: &mut Image,
        cells: impl IntoIterator<Item = (usize, f64)>,
    ) -> Result<(), FirmwareError> {
        if !self.writable(image) {
            return Err(FirmwareError::ReadOnly);
        }
        let edits = self.cell_edits(image, cells.into_iter().collect::<BTreeMap<_, _>>())?;
        image.commit_byte_edits(edits);
        Ok(())
    }

    fn cell_edits(
        &self,
        image: &Image,
        cells: impl IntoIterator<Item = (usize, f64)>,
    ) -> Result<Vec<ByteEdit>, FirmwareError> {
        let mut edits = Vec::new();
        let (min, max) = self.value_bounds();
        let bounds = self.encoding.raw_bounds();
        for (index, value) in cells {
            let address = self.address(index).ok_or(FirmwareError::InvalidIndex {
                index,
                count: self.count,
            })?;
            if !value.is_finite() {
                return Err(FirmwareError::NonFinite);
            }
            let value = value.clamp(min, max);
            let mut raw = (value + self.encoding.offset) / self.encoding.scale + self.encoding.zero;
            if self.encoding.reciprocal != 0.0 {
                raw = if raw == 0.0 {
                    1.0
                } else {
                    self.encoding.reciprocal / raw
                };
            }
            let original = self.stored_bytes(&image.data, address);
            // Zero and one decode identically for reciprocal calibrations.
            if self.decode(self.encoding.read(&original)) == value {
                continue;
            }
            let packed = self
                .encoding
                .write(raw.round().clamp(bounds.0, bounds.1), &original);
            if let Some(high) = self.high_plane {
                append_edits(&mut edits, &image.data, address, &packed[..1]);
                append_edits(
                    &mut edits,
                    &image.data,
                    high + (address - self.start),
                    &packed[1..],
                );
            } else {
                append_edits(
                    &mut edits,
                    &image.data,
                    address,
                    &packed[..self.encoding.storage.width()],
                );
            }
        }
        Ok(edits)
    }
}

fn resolve_address(address: u32, bytes: &[u8]) -> Option<u32> {
    match address {
        0xFFFFFF96 => (0x200..=0x6000).find_map(|offset| {
            let sample = bytes.get(offset - 2..offset + 9)?;
            matches!(
                &sample[2..],
                [0x93, 0xC3, 0xC2, 0xAF, 0x25, _, 0xC5, 0xF0, 0x05]
            )
            .then(|| {
                let low = u32::from(u16::from_be_bytes([sample[0], sample[1]]));
                low | ((low + 0x100) << 16)
            })
        }),
        token @ 0xFFFFFC0C..=0xFFFFFC0E => {
            let region = 0x4000..0xFFF0;
            let position = bytes
                .get(region.clone())?
                .windows(6)
                .position(|w| w == b"SMSSwS")?;
            Some((region.start + position + 6) as u32 + 39 * (0xFFFFFC0E - token))
        }
        direct @ 0..=0x7FFF_FFFF => Some(direct),
        _ => None,
    }
}
