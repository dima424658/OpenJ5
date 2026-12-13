use super::Build;
use std::ops::Range;

const RPM_LOOKUP: &[u8] = &[
    0xf5, 0x57, 0x24, 0x04, 0xc4, 0x23, 0x54, 0x1f, 0xf5, 0x58, 0xe5, 0x57,
];
const LOAD_LOOKUP: &[u8] = &[
    0xf5, 0x5c, 0x24, 0x04, 0xc4, 0x23, 0x54, 0x1f, 0xf5, 0x5d, 0xe5, 0x5c,
];
const THROTTLE_LOOKUP: &[u8] = &[0xe5, 0x52, 0x93, 0x24, 0x08, 0x54, 0xf0, 0xc4];

fn find_code(rom: &[u8], range: Range<usize>, pattern: &[u8]) -> Option<usize> {
    if matches!(rom.get(0xfff0..0xfff2)?, [0x23, 0x03] | [0x55, 0x01]) {
        return None;
    }
    rom.get(range.clone())?
        .windows(pattern.len())
        .position(|window| window == pattern)
        .map(|offset| range.start + offset)
}

fn operand(rom: &[u8], address: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes(
        rom.get(address..address + 2)?.try_into().ok()?,
    )))
}

fn load_addresses(rom: &[u8], minimum: usize, factor: usize) -> (usize, usize) {
    let Some(end) = find_code(rom, 0x0b00..0x1100, LOAD_LOOKUP) else {
        return (minimum, factor);
    };
    let Some(first) = find_code(rom, end - 64..end, &[0x90, 0x60]) else {
        return (minimum, factor);
    };
    let second = find_code(rom, first + 10..end, &[0x90, 0x60]);
    (
        operand(rom, first + 1).unwrap_or(minimum),
        second.and_then(|p| operand(rom, p + 1)).unwrap_or(factor),
    )
}

// ResolveSpecial clears a 256-element result before filling thresholds. In particular
// some 32-point RPM curves in the LS and TRS maps have a trailing zero.
fn thresholds(
    bytes: &[u8],
    count: usize,
    stride: usize,
    multiplier: usize,
    require_change: bool,
) -> Option<Vec<f64>> {
    if bytes.first() != Some(&0) {
        return None;
    }
    let mut values = Vec::with_capacity(count);
    for (index, pair) in bytes.windows(2).enumerate() {
        let boundary = if require_change {
            pair[0] != pair[1]
        } else {
            pair != [0, 0]
        };
        if boundary && (pair[0] == 0 || usize::from(pair[0]) >= stride * values.len()) {
            values.push((index * multiplier) as f64);
            if values.len() == count {
                break;
            }
        }
    }
    values.resize(count, 0.0);
    Some(values)
}

pub(super) fn special(rom: &[u8], build: Build, tag: &str, count: usize) -> Option<Vec<f64>> {
    if !(1..=256).contains(&count) {
        return None;
    }
    let mut fields = tag.strip_prefix('!')?.split('-');
    let kind = fields.next()?;
    let address = usize::from(u16::from_str_radix(fields.next()?, 16).ok()?);
    let stride = match kind {
        "001" | "003" | "007" => 8,
        "002" | "004" | "006" => 16,
        "012" => 2,
        "005" => 0,
        _ => return None,
    };
    let values = match kind {
        "001" | "002" => {
            let multiplier = fields.next()?.parse::<u16>().ok()?;
            let base = find_code(rom, 0x1000..0x5000, RPM_LOOKUP)
                .and_then(|p| operand(rom, p - 5))
                .unwrap_or(address);
            thresholds(
                rom.get(base..base + 257)?,
                count,
                stride,
                usize::from(multiplier),
                build == Build::Ctp0923,
            )?
        }
        "003" | "004" | "012" => {
            let factor = usize::from(u16::from_str_radix(fields.next()?, 16).ok()?);
            let (base, factor) = load_addresses(rom, address, factor);
            let minimum = u16::from_le_bytes(rom.get(base..base + 2)?.try_into().ok()?) / 6;
            let coefficient = *rom.get(factor)?;
            if coefficient == 0 {
                return None;
            }
            let step = (2048.0 * stride as f64 / (6.0 * f64::from(coefficient))).round_ties_even();
            (0..count)
                .map(|i| f64::from(minimum) + i as f64 * step)
                .collect()
        }
        "005" => {
            let coefficient = *rom.get(address)?;
            if coefficient == 0 {
                return None;
            }
            let step = (255.0 * 256.0 / (f64::from(coefficient) * 10.0 * 31.0)).round_ties_even();
            (0..count).map(|i| i as f64 * step).collect()
        }
        "006" | "007" => {
            let base = find_code(rom, 0x0c00..0x2000, THROTTLE_LOOKUP)
                .and_then(|p| operand(rom, p - 2))
                .unwrap_or(address);
            thresholds(rom.get(base..base + 102)?, count, stride, 1, true)?
        }
        _ => return None,
    };
    fields.next().is_none().then_some(values)
}
