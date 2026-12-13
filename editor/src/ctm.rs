use crate::firmware::{CalibrationKind, Encoding, Image, MapCalibration, MappedError, Storage};
use encoding_rs::WINDOWS_1251;
use std::fmt;

use thiserror::Error;

mod axis;

const FILE_HEADER: usize = 0x16;
const RECORD_HEADER: usize = 0x45;
const CTM1_LENGTHS: [usize; 6] = [0, 0x1A8, 0x2DC, 0x5F, 0x1270, 0x279];
const CTM3_LENGTHS: [usize; 6] = [0, 0x1AE, 0x2E2, 0x65, 0x1286, 0x28F];
const PASSPORT_ADDRESS_OFFSET: usize = 0x45;
const PASSPORT_ADDRESS: i32 = -100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Folder,
    Curve,
    Table,
    Scalar,
    Bitfield,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Ctm01,
    Ctm03,
}

/// CTP resolver behavior, independent of the map's record format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    Ctp0738,
    Ctp0923,
}

impl Build {
    /// Identify a known distribution marker independently of the fallback resolver.
    fn from_header(data: &[u8]) -> Option<Self> {
        match data.get(..10)? {
            b"CTM\x03\x01\x00\x1a\x85\xa3\x35" => Some(Self::Ctp0738),
            b"CTM\x03\x01\x00\x0f\x51\x98\x04" => Some(Self::Ctp0923),
            _ => None,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Ctp0738 => "0738",
            Self::Ctp0923 => "0923",
        }
    }
}

impl fmt::Display for Build {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.title())
    }
}

#[derive(Debug, Error)]
pub enum MapError {
    #[error("Поддерживаются только карты CTM 03 и CTM 01.")]
    UnsupportedFormat,
    #[error("Не удалось восстановить маску адресов CTM 03 из служебных записей.")]
    UnsupportedAddressEncoding,
    #[error("Служебные записи CTM 03 задают разные маски адресов.")]
    ConflictingAddressEncoding,
    #[error("Некорректная запись карты по смещению 0x{offset:X}.")]
    InvalidRecord { offset: usize },
    #[error("В карте нет калибровок.")]
    Empty,
}

/// One named bit in a CTM bitfield group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flag {
    pub address: u16,
    pub bit: u8,
    pub title: String,
    pub section: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: Vec<String>,
    pub title: Option<String>,
    pub kind: Kind,
    pub id: [u8; 4],
    pub address: Option<u32>,
    pub shape: Vec<usize>,
    pub units: String,
    pub tags: Vec<String>,
    pub flags: Vec<Flag>,
    pub offset: usize,
    layout: Option<ValueLayout>,
    conversion: Option<ValueConversion>,
    build: Build,
    axes: Vec<Option<[f64; 2]>>,
    axis_labels: Vec<String>,
}

impl Entry {
    pub fn numeric(&self, image: &Image) -> Result<MapCalibration, MappedError> {
        let encoding = self
            .layout
            .zip(self.conversion)
            .map(|(layout, conversion)| Encoding {
                storage: layout.storage,
                mask: layout.mask,
                column_major: layout.column_major,
                scale: conversion.scale,
                offset: conversion.offset,
                reciprocal: conversion.reciprocal,
                zero: conversion.zero,
            });
        MapCalibration::resolve(image, self.address, &self.shape, encoding)
    }

    pub fn axis_label(&self, axis: usize) -> Option<&str> {
        self.axis_labels
            .get(axis)
            .map(String::as_str)
            .filter(|label| !label.is_empty())
    }

    pub fn axis_value(&self, image: &Image, axis: usize, index: usize) -> Option<f64> {
        if index >= *self.shape.get(axis)? {
            return None;
        }
        self.axis_values(image, axis)?.get(index).copied()
    }

    pub fn axis_values(&self, image: &Image, axis: usize) -> Option<Vec<f64>> {
        let count = *self.shape.get(axis)?;
        let tag = self.tags.get(axis)?;
        if !tag.is_empty() {
            return axis::special(image.bytes(), self.build, tag, count);
        }
        let [start, end] = self.axes.get(axis).copied().flatten()?;
        let intervals = count.saturating_sub(1).max(1) as f64;
        Some(
            (0..count)
                .map(|i| start + (end - start) * i as f64 / intervals)
                .collect(),
        )
    }

    pub fn calibration_kind(&self) -> Option<CalibrationKind> {
        match self.kind {
            Kind::Folder => None,
            Kind::Curve => Some(CalibrationKind::Table2D),
            Kind::Table => Some(CalibrationKind::Table3D),
            Kind::Scalar => Some(CalibrationKind::Number),
            Kind::Bitfield => Some(CalibrationKind::CheckboxList),
        }
    }

    pub fn identifier(&self) -> String {
        self.id.iter().map(|byte| format!("{byte:02X}")).collect()
    }
}

#[derive(Clone)]
pub struct Catalog {
    entries: Vec<Entry>,
    format: Option<Format>,
    build: Build,
}

impl Catalog {
    /// Empty catalog for an image whose map has not been supplied yet.
    pub fn empty() -> Self {
        Self {
            entries: Vec::new(),
            format: None,
            build: Build::Ctp0738,
        }
    }

    /// Parses the record stream without consulting the filename or a firmware image.
    pub fn parse(data: &[u8]) -> Result<Self, MapError> {
        parse(data)
    }

    pub fn format(&self) -> Option<Format> {
        self.format
    }

    /// Resolver selected from the distribution marker, independently of CTM layout.
    pub fn build(&self) -> Build {
        self.build
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Returns the index of the first entry with this calibration ID.
    pub fn find(&self, id: [u8; 4]) -> Option<usize> {
        self.entries.iter().position(|entry| entry.id == id)
    }
}

fn parse(data: &[u8]) -> Result<Catalog, MapError> {
    let header = data.get(..FILE_HEADER).ok_or(MapError::UnsupportedFormat)?;
    let (format, lengths, shift) = match &header[..6] {
        b"CTM\x01\x00\x00" => (Format::Ctm01, &CTM1_LENGTHS, 4),
        b"CTM\x03\x01\x00" => (Format::Ctm03, &CTM3_LENGTHS, 0),
        _ => return Err(MapError::UnsupportedFormat),
    };
    // CTM 01 and unrecognized markers retain the legacy RPM calculation.
    let build = Build::from_header(header).unwrap_or(Build::Ctp0738);
    let records = read_records(data, RECORD_HEADER, lengths)?;
    if records.is_empty() {
        return Err(MapError::Empty);
    }
    let address_mask = if format == Format::Ctm03 {
        ctm3_address_mask(&records)?
    } else {
        0
    };
    let mut entries = Vec::new();
    let mut tree: Vec<(usize, String)> = Vec::new();
    for Record {
        offset,
        depth,
        kind_index,
        header: record,
        body,
    } in records
    {
        let error = || MapError::InvalidRecord { offset };
        tree.retain(|(level, _)| *level < depth);
        if kind_index == 5 || (kind_index == 4 && map_note_mask(body) == Some(address_mask)) {
            continue;
        }
        let kind = [
            Kind::Folder,
            Kind::Curve,
            Kind::Table,
            Kind::Scalar,
            Kind::Bitfield,
        ][kind_index];
        let name = field(&record[..0x41]).ok_or_else(error)?;
        if kind == Kind::Folder {
            tree.push((depth, name));
        } else {
            let id: [u8; 4] = body[..4].try_into().expect("record id");
            let address = Some(address_at(body, 4) ^ address_mask);
            let mut entry = Entry {
                path: tree
                    .iter()
                    .map(|(_, name)| name.clone())
                    .filter(|name| !name.is_empty())
                    .collect(),
                title: (!name.is_empty()).then_some(name),
                kind,
                id,
                address,
                shape: vec![],
                units: String::new(),
                tags: vec![],
                flags: vec![],
                offset,
                build,
                axes: Vec::new(),
                axis_labels: Vec::new(),
                layout: value_layout(kind, body, shift),
                conversion: value_conversion(kind, body, shift),
            };
            let name_field =
                |first, last| field(&body[first - shift..last - shift]).ok_or_else(error);
            let tag = |position| name_field(position, position + 0x100);
            let count = |position| word(body, position - shift);
            let limits = |position| axis_limits(body, position - shift);
            let axis = |position| {
                axis_label(&body[position - shift..position + 0x21 - shift]).ok_or_else(error)
            };
            match kind {
                Kind::Curve => {
                    entry.shape = vec![count(0x152)];
                    entry.axes = vec![limits(0x156)];
                    entry.axis_labels = vec![axis(0x10)?];
                    entry.units = name_field(0x31, 0x52)?;
                    entry.tags = vec![tag(0x52)?];
                }
                Kind::Table => {
                    entry.shape = vec![count(0x273), usize::from(body[0x277 - shift])];
                    entry.axes = vec![limits(0x278), limits(0x29A)];
                    entry.axis_labels = vec![axis(0x10)?, axis(0x52)?];
                    entry.units = name_field(0x31, 0x52)?;
                    entry.tags = vec![tag(0x73)?, tag(0x173)?];
                }
                Kind::Scalar => entry.units = name_field(0x10, 0x21)?,
                Kind::Bitfield => {
                    let width = 0x41;
                    entry.flags =
                        bitfield(body, 0x2C - shift, width, entry.address).ok_or_else(error)?;
                }
                Kind::Folder => unreachable!(),
            }
            entries.push(entry);
        }
    }
    if entries.is_empty() {
        return Err(MapError::Empty);
    }
    Ok(Catalog {
        entries,
        format: Some(format),
        build,
    })
}

struct Record<'a> {
    offset: usize,
    depth: usize,
    kind_index: usize,
    header: &'a [u8],
    body: &'a [u8],
}

fn read_records<'a>(
    data: &'a [u8],
    header_size: usize,
    lengths: &[usize],
) -> Result<Vec<Record<'a>>, MapError> {
    let mut offset = FILE_HEADER;
    let mut depth = 1;
    let mut records = Vec::new();
    while offset < data.len() {
        let error = || MapError::InvalidRecord { offset };
        let start = offset + header_size;
        let header = data.get(offset..start).ok_or_else(error)?;
        let level = usize::from(header[header_size - 4]);
        if level != 0 {
            depth = level;
        }
        let kind_index = usize::from(header[header_size - 3]);
        let length = word(header, header_size - 2);
        if depth > 9 || lengths.get(kind_index) != Some(&length) {
            return Err(error());
        }
        let end = start + length;
        let body = data.get(start..end).ok_or_else(error)?;
        records.push(Record {
            offset,
            depth,
            kind_index,
            header,
            body,
        });
        offset = end;
    }
    Ok(records)
}

fn ctm3_address_mask(records: &[Record<'_>]) -> Result<u32, MapError> {
    let mut mask = None;
    for record in records {
        let candidate = match record.kind_index {
            4 => map_note_mask(record.body),
            5 => passport_mask(record.body),
            _ => None,
        };
        if let Some(candidate) = candidate {
            if mask.is_some_and(|previous| previous != candidate) {
                return Err(MapError::ConflictingAddressEncoding);
            }
            mask = Some(candidate);
        }
    }
    mask.ok_or(MapError::UnsupportedAddressEncoding)
}

fn passport_mask(body: &[u8]) -> Option<u32> {
    // CTP transforms only the first of the eight address fields in this record.
    // The following fields identify the standard sequence of passport tokens.
    let following = [-101_i32, -102, -103, -104, -105, -1, -1];
    body[PASSPORT_ADDRESS_OFFSET + 4..PASSPORT_ADDRESS_OFFSET + 32]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(following)
        .all(|(stored, token)| *stored == token.to_le_bytes())
        .then(|| address_at(body, PASSPORT_ADDRESS_OFFSET) ^ PASSPORT_ADDRESS as u32)
}

fn map_note_mask(body: &[u8]) -> Option<u32> {
    (body[..4] == [0; 4] && body[8..0x24] == [0; 0x1C]).then(|| address_at(body, 4))
}

fn address_at(body: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(body[offset..offset + 4].try_into().expect("CTM address"))
}

fn axis_label(bytes: &[u8]) -> Option<String> {
    if usize::from(bytes[0]) >= bytes.len() {
        // The reported length can exceed the inline slot. Adjacent fields have their own data.
        return Some(WINDOWS_1251.decode(&bytes[1..]).0.into_owned());
    }
    field(bytes)
}

fn axis_limits(body: &[u8], offset: usize) -> Option<[f64; 2]> {
    let read = |start| f64::from_le_bytes(body[start..start + 8].try_into().expect("CTM axis"));
    let (start, end) = (read(offset), read(offset + 8));
    (start.is_finite() && end.is_finite() && start < end).then_some([start, end])
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ValueLayout {
    storage: Storage,
    mask: u16,
    column_major: bool,
}

fn value_layout(kind: Kind, body: &[u8], shift: usize) -> Option<ValueLayout> {
    let (representation, mask, column_major) = match kind {
        Kind::Scalar => (0x31 - shift, 0, false),
        Kind::Curve => (0x178 - shift, word(body, 0x154 - shift), false),
        Kind::Table => (
            0x2AB - shift,
            word(body, 0x275 - shift),
            body[0x2AF - shift] != 0,
        ),
        _ => return None,
    };
    let storage = match body[representation] {
        0 => Storage::U8,
        1 => Storage::I8,
        2 => Storage::U16Le,
        3 => Storage::I16Le,
        4 => Storage::U16Be,
        5 => Storage::I16Be,
        6 => Storage::SplitU16,
        _ => return None,
    };
    Some(ValueLayout {
        storage,
        mask: mask as u16,
        column_major,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ValueConversion {
    scale: f64,
    offset: f64,
    reciprocal: f64,
    zero: f64,
}

fn value_conversion(kind: Kind, body: &[u8], shift: usize) -> Option<ValueConversion> {
    let coefficients = match kind {
        Kind::Scalar => 0x33,
        Kind::Curve => 0x17C,
        Kind::Table => 0x2B0,
        _ => return None,
    };
    let coefficient = |index: usize| {
        let start = coefficients - shift + 8 * index;
        f64::from_le_bytes(body[start..start + 8].try_into().expect("CTM coefficient"))
    };
    let scale = coefficient(3) / coefficient(0);
    let offset = coefficient(1);
    let reciprocal = coefficient(2);
    let zero = coefficient(4);
    (scale != 0.0
        && [scale, offset, reciprocal, zero]
            .iter()
            .all(|n| n.is_finite()))
    .then_some(ValueConversion {
        scale,
        offset,
        reciprocal,
        zero,
    })
}

fn bitfield(
    body: &[u8],
    labels: usize,
    width: usize,
    first_address: Option<u32>,
) -> Option<Vec<Flag>> {
    const BANKS: usize = 8;
    let label = |slot| {
        let start = labels + slot * width;
        field(&body[start..start + width])
    };
    let mut flags = Vec::new();
    for bank in 0..BANKS {
        let offset = 4 + bank * 4;
        let address = if bank == 0 {
            first_address?
        } else {
            u32::from_le_bytes(body[offset..offset + 4].try_into().ok()?)
        };
        if address == u32::MAX {
            continue;
        }
        let address = u16::try_from(address).ok()?;
        let section = label(bank)?;
        for bit in 0..8 {
            let title = label(BANKS + bank * 8 + bit)?;
            if !matches!(title.as_str(), "" | "Резерв" | "Не используется") {
                flags.push(Flag {
                    address,
                    bit: bit as u8,
                    title,
                    section: section.clone(),
                });
            }
        }
    }
    Some(flags)
}

fn word(bytes: &[u8], offset: usize) -> usize {
    usize::from(u16::from_le_bytes([bytes[offset], bytes[offset + 1]]))
}

fn field(bytes: &[u8]) -> Option<String> {
    let length = usize::from(bytes[0]);
    let data = bytes.get(1..=length)?;
    let (value, _, _) = WINDOWS_1251.decode(data);
    Some(value.into_owned())
}

#[cfg(test)]
#[path = "tests/ctm.rs"]
mod tests;
