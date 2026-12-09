use crate::firmware::{CalibrationKind, Encoding, Image, MapCalibration, MappedError, Storage};
use encoding_rs::WINDOWS_1251;
use std::collections::HashMap;
use std::fmt;

use thiserror::Error;

const FILE_HEADER: usize = 0x16;
const LEGACY_RECORD_HEADER: usize = 0x45;
const CTM1_LENGTHS: [usize; 6] = [0, 0x1A8, 0x2DC, 0x5F, 0x1270, 0x279];
const CTM3_LENGTHS: [usize; 6] = [0, 0x1AE, 0x2E2, 0x65, 0x1286, 0x28F];
const CTM4_LENGTHS: [usize; 6] = [0, 0x18F, 0x2C2, 0x4A, 0x123E, 0x286];
const PASSPORT_ID: [u8; 4] = [0x22, 0xFA, 0x49, 0xC9];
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
pub enum Build {
    Ctp0738,
    Ctp0923,
    OnlineTuner,
}

impl Build {
    fn title(self) -> &'static str {
        match self {
            Self::Ctp0738 => "0738",
            Self::Ctp0923 => "0923",
            Self::OnlineTuner => "J5 On-Line Tuner",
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
    #[error("Ожидалась карта CTP 0738, CTP 0923 или J5 On-Line Tuner.")]
    UnsupportedFormat,
    #[error("Не удалось восстановить маску адресов CTM 03 из служебных записей.")]
    UnsupportedAddressEncoding,
    #[error("Служебные записи CTM 03 задают разные маски адресов.")]
    ConflictingAddressEncoding,
    #[error("Некорректная запись карты по смещению 0x{offset:X}.")]
    InvalidRecord { offset: usize },
    #[error("В карте нет калибровок.")]
    Empty,
    #[error("В качестве эталона ожидается карта 0738.")]
    InvalidReference,
    #[error("Набор и размеры калибровок карты отличаются от эталона.")]
    IncompatibleMap,
}

/// One named bit in a CTM bitfield group.
#[derive(Debug, PartialEq, Eq)]
pub struct Flag {
    pub address: u16,
    pub bit: u8,
    pub title: String,
    pub section: String,
}

#[derive(Debug)]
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
    encoding: Option<Encoding>,
    axes: Vec<Option<[f64; 2]>>,
    axis_labels: Vec<String>,
}

impl Entry {
    pub fn numeric(&self, image: &Image) -> Result<MapCalibration, MappedError> {
        MapCalibration::resolve(image, self.address, &self.shape, self.encoding)
    }

    pub fn axis_label(&self, axis: usize) -> Option<&str> {
        self.axis_labels
            .get(axis)
            .map(String::as_str)
            .filter(|label| !label.is_empty())
    }

    pub fn axis_value(&self, image: &Image, axis: usize, index: usize) -> Option<f64> {
        let count = *self.shape.get(axis)?;
        if index >= count {
            return None;
        }
        let tag = self.tags.get(axis).map_or("", String::as_str);
        if let Some(scale) = tag
            .strip_prefix("!002-613C-")
            .and_then(|value| value.parse::<f64>().ok())
        {
            return image.rpm(index).map(|rpm| f64::from(rpm) * scale / 30.0);
        }
        if tag == "!004-6064-6066" {
            return image.load_axis(index).map(f64::from);
        }
        if tag.is_empty()
            && let Some(Some([start, end])) = self.axes.get(axis)
        {
            return Some(start + (end - start) * index as f64 / (count - 1).max(1) as f64);
        }
        None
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

pub struct Catalog {
    entries: Vec<Entry>,
    build: Build,
}

impl Catalog {
    /// Empty catalog for an image whose map has not been supplied yet.
    pub fn empty() -> Self {
        Self {
            entries: Vec::new(),
            build: Build::Ctp0738,
        }
    }

    /// Parses the record stream without consulting the filename or a firmware image.
    pub fn parse(data: &[u8]) -> Result<Self, MapError> {
        parse(data)
    }

    /// Checks IDs and shapes against a matching 0738 map and fills missing 0923 fields.
    ///
    /// Choose the reference for the firmware profile before calling this method.
    /// Addresses and other fields already present in the map are preserved.
    pub fn with_reference(mut self, reference: &Self) -> Result<Self, MapError> {
        if reference.build != Build::Ctp0738 {
            return Err(MapError::InvalidReference);
        }
        let index: HashMap<_, _> = self.entries.iter().map(|e| ((e.kind, e.id), e)).collect();
        let reference_index: HashMap<_, _> = reference
            .entries
            .iter()
            .map(|e| ((e.kind, e.id), e))
            .collect();
        if index.len() != self.entries.len()
            || reference_index.len() != reference.entries.len()
            || !reference_index.iter().all(|(key, entry)| {
                index.get(key).is_some_and(|other| {
                    entry.shape == other.shape
                        && (self.build == Build::Ctp0923 || other.address == entry.address)
                        && entry
                            .flags
                            .iter()
                            .map(|flag| (flag.address, flag.bit))
                            .eq(other.flags.iter().map(|flag| (flag.address, flag.bit)))
                })
            })
        {
            return Err(MapError::IncompatibleMap);
        }

        if self.build == Build::Ctp0923 {
            for entry in &mut self.entries {
                if let Some(original) = reference_index.get(&(entry.kind, entry.id)) {
                    entry.title.clone_from(&original.title);
                    entry.path.clone_from(&original.path);
                    entry.address = entry.address.or(original.address);
                    entry.encoding = original.encoding;
                    if entry.axes.is_empty() {
                        entry.axes.clone_from(&original.axes);
                    }
                    for (axis, label) in entry.axis_labels.iter_mut().enumerate() {
                        if label.is_empty()
                            && let Some(original) = original.axis_labels.get(axis)
                        {
                            label.clone_from(original);
                        }
                    }
                    if original.units.starts_with(&entry.units) {
                        entry.units.clone_from(&original.units);
                    }
                }
            }
        }
        Ok(self)
    }

    /// Identifies the file format, which does not establish which app last wrote it.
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
    let (build, header, lengths, shift) = match data.get(..FILE_HEADER) {
        Some(file_header) => match &file_header[..6] {
            b"CTM\x01\x00\x00" => (Build::OnlineTuner, LEGACY_RECORD_HEADER, &CTM1_LENGTHS, 4),
            b"CTM\x03\x01\x00" => (Build::Ctp0738, LEGACY_RECORD_HEADER, &CTM3_LENGTHS, 0),
            b"CTM\x04\x00\x00" => (Build::Ctp0923, 0x4C, &CTM4_LENGTHS, 0),
            _ => return Err(MapError::UnsupportedFormat),
        },
        None => return Err(MapError::UnsupportedFormat),
    };
    let records = read_records(data, header, lengths)?;
    if records.is_empty() {
        return Err(MapError::Empty);
    }
    let legacy = build != Build::Ctp0923;
    let address_mask = if build == Build::Ctp0738 {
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
        let name = if legacy {
            field(&record[..0x41]).ok_or_else(error)?
        } else {
            String::new()
        };
        if kind == Kind::Folder {
            tree.push((depth, name));
        } else {
            let id: [u8; 4] = body[..4].try_into().expect("record id");
            let address =
                (legacy || kind == Kind::Bitfield).then(|| address_at(body, 4) ^ address_mask);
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
                axes: Vec::new(),
                axis_labels: Vec::new(),
                encoding: legacy
                    .then(|| numeric_encoding(kind, body, shift))
                    .flatten(),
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
                Kind::Curve if legacy => {
                    entry.shape = vec![count(0x152)];
                    entry.axes = vec![limits(0x156)];
                    entry.axis_labels = vec![axis(0x10)?];
                    entry.units = name_field(0x31, 0x52)?;
                    entry.tags = vec![tag(0x52)?];
                }
                Kind::Curve => {
                    entry.shape = vec![word(body, 0x1E)];
                    entry.axes = vec![limits(0x22)];
                    entry.axis_labels = vec![axis_label(&body[0x4D..0x6D]).ok_or_else(error)?];
                    entry.units = name_field(0x6D, 0x8D)?;
                    entry.tags = vec![tag(0x8D)?];
                }
                Kind::Table if legacy => {
                    entry.shape = vec![count(0x273), count(0x277)];
                    entry.axes = vec![limits(0x279), limits(0x28A)];
                    entry.axis_labels = vec![axis(0x10)?, axis(0x52)?];
                    entry.units = name_field(0x31, 0x52)?;
                    entry.tags = vec![tag(0x73)?, tag(0x173)?];
                }
                Kind::Table => {
                    entry.shape = vec![usize::from(body[0x1E]), usize::from(body[0x20])];
                    entry.axis_labels = [0x60, 0xA0]
                        .into_iter()
                        .map(|start| axis_label(&body[start..start + 0x20]).ok_or_else(error))
                        .collect::<Result<_, _>>()?;
                    entry.units = name_field(0x80, 0xA0)?;
                    entry.tags = vec![tag(0xC0)?, tag(0x1C0)?];
                }
                Kind::Scalar if legacy => entry.units = name_field(0x10, 0x21)?,
                Kind::Scalar => entry.units = name_field(0x38, 0x48)?,
                Kind::Bitfield => {
                    let width = if legacy { 0x41 } else { 0x40 };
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
    Ok(Catalog { entries, build })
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
    (body.starts_with(&PASSPORT_ID)
        && body[PASSPORT_ADDRESS_OFFSET + 4..PASSPORT_ADDRESS_OFFSET + 32]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(following)
            .all(|(stored, token)| *stored == token.to_le_bytes()))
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

fn numeric_encoding(kind: Kind, body: &[u8], shift: usize) -> Option<Encoding> {
    let (representation, mode, divisor, multiplier, zero) = match kind {
        Kind::Scalar => (body[0x31 - shift], body[0x32 - shift], 0x33, 0x4B, 0x53),
        Kind::Curve => (
            u8::from(body[0x17B - shift] == 1),
            body[0x17B - shift],
            0x17C,
            0x194,
            0x19C,
        ),
        Kind::Table => (
            u8::from(body[0x2AE - shift] == 1),
            body[0x2AE - shift],
            0x2B0,
            0x2C8,
            0x2D0,
        ),
        _ => return None,
    };
    let scaled_byte_table = kind == Kind::Table
        && mode == 0
        && body[0x2AF - shift] == 1
        && word(body, 0x275 - shift) == 0xFFFF;
    if kind == Kind::Table && mode == 0 && !scaled_byte_table {
        let mask = u8::try_from(word(body, 0x275 - shift)).ok()?;
        if mask == 0 {
            return None;
        }
        let bits = mask >> mask.trailing_zeros();
        if bits & bits.wrapping_add(1) != 0 {
            return None;
        }
        return Some(Encoding {
            storage: Storage::Bits(mask),
            scale: 1.0,
            zero: 0.0,
            physical: true,
        });
    }
    let storage = match representation {
        0 => Storage::U8,
        1 => Storage::I8,
        2 if kind == Kind::Scalar => Storage::U16Le,
        _ => return None,
    };
    let floating = |i| {
        f64::from_le_bytes(
            body[i - shift..i + 8 - shift]
                .try_into()
                .expect("CTM coefficient"),
        )
    };
    let scale = floating(multiplier) / floating(divisor);
    let zero = floating(zero);
    let physical = (scaled_byte_table
        || matches!((kind, mode), (_, 0xFF) | (Kind::Curve | Kind::Table, 1)))
        && scale.is_finite()
        && scale != 0.0
        && zero.is_finite();
    Some(if physical {
        Encoding {
            storage,
            scale,
            zero,
            physical,
        }
    } else {
        Encoding {
            storage,
            scale: 1.0,
            zero: 0.0,
            physical,
        }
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
    if bytes[length + 1..].iter().any(|&byte| byte != 0) {
        return None;
    }
    let (value, _, _) = WINDOWS_1251.decode(data);
    Some(value.into_owned())
}

#[cfg(test)]
#[path = "tests/ctm.rs"]
mod tests;
