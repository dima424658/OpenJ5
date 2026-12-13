use super::{CalibrationKind, FirmwareError, Image, append_edits, sum};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PassportField {
    HardwareNumber,
    EngineType,
    ProgrammingDate,
    SoftwareIdentifier,
    SupplierHardwareNumber,
    SupplierSoftwareNumber,
}

impl PassportField {
    pub const KIND: CalibrationKind = CalibrationKind::TextList;

    pub const ALL: [Self; 6] = [
        Self::HardwareNumber,
        Self::EngineType,
        Self::SoftwareIdentifier,
        Self::ProgrammingDate,
        Self::SupplierHardwareNumber,
        Self::SupplierSoftwareNumber,
    ];

    fn identifier(self) -> u8 {
        match self {
            Self::HardwareNumber => 0x91,
            Self::EngineType => 0x97,
            Self::ProgrammingDate => 0x99,
            Self::SoftwareIdentifier => 0x9A,
            Self::SupplierHardwareNumber => 0x92,
            Self::SupplierSoftwareNumber => 0x94,
        }
    }

    fn width(self) -> usize {
        match self {
            Self::HardwareNumber => 16,
            Self::EngineType => 15,
            Self::SoftwareIdentifier => 8,
            _ => 10,
        }
    }

    fn reply_header(self) -> [u8; 5] {
        [
            0x80 | (self.width() as u8 + 2),
            0xF1,
            0x10,
            0x5A,
            self.identifier(),
        ]
    }

    fn reply_text(self, bytes: &[u8], start: usize) -> Option<&str> {
        let header = self.reply_header();
        let reply = bytes.get(start..start + header.len() + self.width() + 1)?;
        let (&checksum, payload) = reply.split_last()?;
        if !payload.starts_with(&header) || sum(payload) as u8 != checksum {
            return None;
        }
        ascii_text(&payload[header.len()..])
    }
}

// These are the bounds used by ResolveAddress for the identification responses.
const PASSPORT_START: usize = 0x7FFF;
const PASSPORT_END: usize = 0xFFF0;
const REPLY_HEADER_SIZE: usize = 5;
const RAW_ORDER: [PassportField; 6] = [
    PassportField::HardwareNumber,
    PassportField::SupplierHardwareNumber,
    PassportField::SupplierSoftwareNumber,
    PassportField::EngineType,
    PassportField::ProgrammingDate,
    PassportField::SoftwareIdentifier,
];

pub(super) struct PassportLayout {
    replies: [Option<u16>; PassportField::ALL.len()],
    raw_base: Option<u16>,
}

impl PassportLayout {
    pub(super) fn detect(bytes: &[u8]) -> Self {
        let mut layout = Self {
            replies: [None; PassportField::ALL.len()],
            raw_base: None,
        };
        let region = &bytes[PASSPORT_START..PASSPORT_END];
        for field in PassportField::ALL {
            layout.replies[field as usize] = region
                .windows(REPLY_HEADER_SIZE + field.width() + 1)
                .position(|reply| field.reply_text(reply, 0).is_some())
                .and_then(|offset| u16::try_from(PASSPORT_START + offset).ok());
        }
        layout.raw_base = layout
            .find_raw_base(bytes)
            .and_then(|base| u16::try_from(base).ok());
        layout
    }

    fn reply_start(&self, field: PassportField) -> Option<usize> {
        self.replies[field as usize].map(usize::from)
    }

    fn find_raw_base(&self, bytes: &[u8]) -> Option<usize> {
        use PassportField::{SupplierHardwareNumber, SupplierSoftwareNumber};
        let anchors = [SupplierHardwareNumber, SupplierSoftwareNumber].map(|field| {
            let start = self.reply_start(field)? + REPLY_HEADER_SIZE;
            Some((field, &bytes[start..start + field.width()]))
        });
        let [Some(hardware), Some(software)] = anchors else {
            return None;
        };
        let raw_width = RAW_ORDER.iter().map(|field| field.width() + 1).sum();
        let mut matches = bytes[PASSPORT_START..PASSPORT_END]
            .windows(raw_width)
            .enumerate()
            .filter(|&(_, window)| {
                [hardware, software].iter().all(|&(field, expected)| {
                    let offset = raw_offset(field);
                    &window[offset..offset + field.width()] == expected
                }) && RAW_ORDER
                    .iter()
                    .all(|&field| raw_text(window, 0, field).is_some())
            })
            .map(|(offset, _)| PASSPORT_START + offset);
        let base = matches.next()?;
        matches.next().is_none().then_some(base)
    }
}

impl Image {
    /// Returns the address and width of the field's KWP payload in the BIN.
    pub fn passport_slot(&self, field: PassportField) -> Option<(usize, usize)> {
        let start = self.passport_layout.reply_start(field)?;
        Some((start + REPLY_HEADER_SIZE, field.width()))
    }

    pub fn passport(&self, field: PassportField) -> Option<&str> {
        field.reply_text(&self.data, self.passport_layout.reply_start(field)?)
    }

    pub fn saved_passport(&self, field: PassportField) -> Option<&str> {
        field.reply_text(&self.saved, self.passport_layout.reply_start(field)?)
    }

    pub fn set_passport(&mut self, field: PassportField, value: &str) -> Result<(), FirmwareError> {
        if self.passport(field).is_none() {
            return Err(FirmwareError::ReadOnly);
        }
        let (payload, width) = self.passport_slot(field).ok_or(FirmwareError::ReadOnly)?;
        if value.len() > width || !printable(value.as_bytes()) {
            return Err(FirmwareError::InvalidPassportText { width });
        }
        let mut text = [b' '; 16];
        text[..value.len()].copy_from_slice(value.as_bytes());
        let text = &text[..width];
        let mut edits = Vec::new();
        let checksum =
            sum(&self.data[payload - REPLY_HEADER_SIZE..payload]).wrapping_add(sum(text));
        append_edits(&mut edits, &self.data, payload, text);
        append_edits(&mut edits, &self.data, payload + width, &[checksum as u8]);
        if let Some(base) = self.passport_layout.raw_base.map(usize::from)
            && raw_text(&self.data, base, field).is_some()
        {
            append_edits(&mut edits, &self.data, base + raw_offset(field), text);
        }
        self.commit_byte_edits(edits);
        Ok(())
    }
}

/// CTP 3.21 (0x4EBCA4) synchronizes raw KWP payloads before the Flash sum.
/// Unlike the text editor, this path accepts arbitrary bytes and repairs reply sums.
pub(super) fn synchronize(bytes: &mut [u8]) {
    use PassportField::*;
    let find = |pattern: &[u8]| {
        bytes[PASSPORT_START..PASSPORT_END]
            .windows(pattern.len())
            .position(|w| w == pattern)
            .map(|i| PASSPORT_START + i)
    };
    let raw = find(&[0, b'2', b'1'])
        .or_else(|| find(&[0x22, b'2', b'1']))
        .map(|marker| marker + 1);
    let replies = PassportField::ALL.map(|field| (field, find(&field.reply_header())));
    for (field, start) in replies {
        let Some(start) = start else { continue };
        let payload = start + REPLY_HEADER_SIZE;
        let end = payload + field.width();
        if end >= bytes.len() {
            continue;
        }
        match field {
            HardwareNumber => bytes.copy_within(payload..payload + 4, 0x6040),
            SoftwareIdentifier => bytes.copy_within(payload..end, 0x6020),
            ProgrammingDate => bytes.copy_within(payload..end, 0x6030),
            _ => {}
        }
        if let Some(base) = raw {
            let target = base + raw_offset(field);
            if target + field.width() <= bytes.len() {
                bytes.copy_within(payload..end, target);
                if field == HardwareNumber {
                    bytes[target..target + 2].copy_from_slice(b"21");
                }
            }
        }
        bytes[end] = sum(&bytes[start..end]) as u8;
    }
}

fn raw_offset(field: PassportField) -> usize {
    RAW_ORDER
        .iter()
        .take_while(|&&item| item != field)
        .map(|item| item.width() + 1)
        .sum()
}

fn raw_text(bytes: &[u8], base: usize, field: PassportField) -> Option<&str> {
    let start = base + raw_offset(field);
    let slice = bytes.get(start..start + field.width() + 1)?;
    let (&terminator, text) = slice.split_last()?;
    (terminator == 0).then(|| ascii_text(text)).flatten()
}

fn ascii_text(field: &[u8]) -> Option<&str> {
    if printable(field) {
        std::str::from_utf8(field).ok().map(str::trim_end)
    } else {
        None
    }
}

fn printable(bytes: &[u8]) -> bool {
    bytes.iter().all(|byte| (b' '..=b'~').contains(byte))
}
