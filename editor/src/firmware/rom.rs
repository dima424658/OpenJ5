#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RomMode {
    Stock,
    CtpDisabled,
    VendorDisabled,
    Unknown,
    Unsupported,
}

impl RomMode {
    pub(super) fn bytes(self) -> Option<[[u8; 2]; 4]> {
        match self {
            Self::Stock => Some([[0x44, 0x01], [0x44, 0x01], [0x44, 0x80], [0x44, 0x80]]),
            Self::CtpDisabled => Some([[0x00, 0x00], [0x00, 0x00], [0x54, 0x7F], [0x54, 0x7F]]),
            Self::VendorDisabled => Some([[0x44, 0x00]; 4]),
            Self::Unknown | Self::Unsupported => None,
        }
    }
}

const CONFIGURATION: (&[u8; 5], &[u8; 4]) = (b"\x90\x60\x51\xE4\x93", b"\xF5\x20\x90\x60");
const RAM_MASK: (&[u8; 5], &[u8; 4]) = (b"\x90\x60\xDA\xE4\x93", b"\x52\x5B\x90\x60");
const PAGED_MASK: (&[u8; 5], &[u8; 4]) = (b"\x90\x60\xDA\xE4\x93", b"\x55\x5B\xF5\xF0");

#[derive(Clone, Copy)]
pub(super) struct Layout([usize; 4]);

impl Layout {
    pub(super) fn locate(data: &[u8]) -> Option<Self> {
        let code = &data[..0x5F00];
        let sites = |(before, after): (&[u8; 5], &[u8; 4])| {
            code.windows(11)
                .enumerate()
                .filter_map(move |(offset, window)| {
                    (window.starts_with(before) && window.ends_with(after)).then_some(offset + 5)
                })
                .collect::<Vec<_>>()
        };
        let configuration = sites(CONFIGURATION);
        let ram_mask = sites(RAM_MASK);
        let paged_mask = sites(PAGED_MASK);
        match (
            configuration.as_slice(),
            ram_mask.as_slice(),
            paged_mask.as_slice(),
        ) {
            ([first, second], [ram], [paged]) => Some(Self([*first, *second, *ram, *paged])),
            _ => None,
        }
    }

    pub(super) fn offsets(self) -> [usize; 4] {
        self.0
    }

    pub(super) fn mode(self, data: &[u8]) -> RomMode {
        for (offset, (before, after)) in
            self.0
                .into_iter()
                .zip([CONFIGURATION, CONFIGURATION, RAM_MASK, PAGED_MASK])
        {
            if &data[offset - before.len()..offset] != before
                || &data[offset + 2..offset + 2 + after.len()] != after
            {
                return RomMode::Unknown;
            }
        }
        [
            RomMode::Stock,
            RomMode::CtpDisabled,
            RomMode::VendorDisabled,
        ]
        .into_iter()
        .find(|mode| {
            self.0
                .into_iter()
                .zip(mode.bytes().expect("known ROM mode"))
                .all(|(offset, expected)| data[offset..offset + 2] == expected)
        })
        .unwrap_or(RomMode::Unknown)
    }
}

/// CTP 3.21, 0x50100C. Each scan keeps the first and last match independently.
pub(super) fn ctp_edits(data: &[u8]) -> Vec<super::ByteEdit> {
    let mut edits = Vec::new();
    for (low, distance, replacement) in [(0x51, 8, [0, 0]), (0xDA, 16, [0x54, 0x7F])] {
        let mut sites = data
            .windows(distance + 2)
            .take(0x5FBE)
            .enumerate()
            .filter(|(_, window)| window.starts_with(&[0x90, 0x60, low, 0xE4]))
            .filter_map(|(base, window)| {
                window
                    .windows(2)
                    .position(|pair| pair[0] == 0x44 && (low == 0x51 || pair[1] == 0x80))
                    .map(|offset| base + offset)
            });
        if let Some(first) = sites.next() {
            super::append_edits(&mut edits, data, first, &replacement);
            if let Some(last) = sites.next_back().filter(|last| *last != first) {
                super::append_edits(&mut edits, data, last, &replacement);
            }
        }
    }
    edits
}
