//! ChipTuningPRO link files for selecting a calibration map by BIN signature.

use encoding_rs::WINDOWS_1251;
use std::collections::BTreeMap;

#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("MapFile должен содержать путь к карте в одной строке.")]
    InvalidMap,
    #[error("LIN содержит байты вне Windows-1251.")]
    InvalidEncoding,
    #[error("Путь к карте нельзя записать в Windows-1251.")]
    Unrepresentable,
}

#[derive(Clone, Debug, Default)]
pub struct LinkFile {
    text: String,
    windows_1251: bool,
    maps: BTreeMap<u32, String>,
}

impl LinkFile {
    pub fn parse(bytes: &[u8]) -> Result<Self, LinkError> {
        let (text, windows_1251) = match std::str::from_utf8(bytes) {
            Ok(text) => (text.to_owned(), false),
            Err(_) => {
                let (text, failed) = WINDOWS_1251.decode_without_bom_handling(bytes);
                if failed {
                    return Err(LinkError::InvalidEncoding);
                }
                (text.into_owned(), true)
            }
        };
        let mut maps = BTreeMap::new();
        for (name, body) in sections(&text) {
            if let Some(signature) = section_signature(name)
                && let Some(map) = body.lines().find_map(map_value)
            {
                maps.entry(signature).or_insert_with(|| map.to_owned());
            }
        }
        Ok(Self {
            text,
            windows_1251,
            maps,
        })
    }

    pub fn entries(&self) -> impl Iterator<Item = (u32, &str)> {
        self.maps
            .iter()
            .map(|(&signature, map)| (signature, map.as_str()))
    }

    pub fn map_for(&self, image: &[u8]) -> Option<&str> {
        self.maps.get(&j5_signature(image)?).map(String::as_str)
    }

    pub fn set(&mut self, signature: u32, map: &str) -> Result<(), LinkError> {
        let map = map.trim();
        if map.is_empty() || map.contains(['\n', '\r', '\0', '"']) {
            return Err(LinkError::InvalidMap);
        }
        if self.windows_1251 && WINDOWS_1251.encode(map).2 {
            return Err(LinkError::Unrepresentable);
        }
        let newline = self.newline();
        let mut text = String::new();
        let mut found = false;
        for (name, body) in sections(&self.text) {
            if section_signature(name) != Some(signature) {
                text.push_str(body);
                continue;
            }
            let mut lines = body.split_inclusive('\n');
            text.push_str(lines.next().unwrap_or_default());
            if !found {
                finish_line(&mut text, newline);
                text.push_str(&format!("MapFile={map}{newline}"));
                found = true;
            }
            text.extend(lines.filter(|line| !is_map_key(line)));
        }
        if !found {
            finish_line(&mut text, newline);
            text.push_str(&format!("[{signature:08X}]{newline}MapFile={map}{newline}"));
        }
        if !self.maps.contains_key(&signature) {
            text = add_group_reference(&text, signature, map, newline);
        }
        self.text = text;
        self.maps.insert(signature, map.to_owned());
        Ok(())
    }

    pub fn remove(&mut self, signature: u32) {
        let newline = self.newline();
        let mut text = String::new();
        for (name, body) in sections(&self.text) {
            if let Some(key) = section_signature(name) {
                if key != signature {
                    text.push_str(body);
                } else if body.starts_with('\u{feff}') {
                    text.push('\u{feff}');
                }
                continue;
            }
            let indexed = |line: &str| {
                let (key, value) = line.trim().split_once('=')?;
                key.trim().parse::<usize>().ok()?;
                section_signature(value.trim())
            };
            let count = body
                .lines()
                .filter_map(indexed)
                .filter(|&key| key != signature)
                .count();
            if !body.lines().filter_map(indexed).any(|key| key == signature) {
                text.push_str(body);
                continue;
            }
            let mut index = 0;
            for line in body.split_inclusive('\n') {
                if let Some(key) = indexed(line) {
                    if key != signature {
                        index += 1;
                        text.push_str(&format!("{index}={key:08X}{newline}"));
                    }
                } else if line
                    .split_once('=')
                    .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("N"))
                {
                    text.push_str(&format!("N={count}{newline}"));
                } else {
                    text.push_str(line);
                }
            }
        }
        self.text = text;
        self.maps.remove(&signature);
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, LinkError> {
        if self.windows_1251 {
            let (bytes, _, failed) = WINDOWS_1251.encode(&self.text);
            if failed {
                return Err(LinkError::Unrepresentable);
            }
            Ok(bytes.into_owned())
        } else {
            Ok(self.text.as_bytes().to_vec())
        }
    }

    fn newline(&self) -> &'static str {
        if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }
}

fn sections(text: &str) -> impl Iterator<Item = (&str, &str)> {
    let offsets = std::iter::once(0).chain(
        text.match_indices('\n')
            .map(|(index, _)| index + 1)
            .filter(|&offset| section_name(&text[offset..]).is_some()),
    );
    let mut starts = offsets.peekable();
    std::iter::from_fn(move || {
        let start = starts.next()?;
        let body = &text[start..starts.peek().copied().unwrap_or(text.len())];
        Some((section_name(body).unwrap_or_default(), body))
    })
}

fn section_name(text: &str) -> Option<&str> {
    let line = text
        .lines()
        .next()?
        .trim()
        .trim_start_matches('\u{feff}')
        .trim_start();
    line.strip_prefix('[')?
        .split_once(']')
        .map(|(name, _)| name.trim())
}

fn section_signature(name: &str) -> Option<u32> {
    if name == "0" {
        Some(0)
    } else {
        parse_signature(name)
    }
}

pub fn parse_signature(value: &str) -> Option<u32> {
    if value.len() != 8 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(value, 16).ok()
}

fn is_map_key(line: &str) -> bool {
    line.split_once('=')
        .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("MapFile"))
}

fn map_value(line: &str) -> Option<&str> {
    if !is_map_key(line) {
        return None;
    }
    let (_, value) = line.split_once('=')?;
    let value = value.trim();
    let value = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value);
    (!value.is_empty()).then_some(value)
}

fn add_group_reference(text: &str, signature: u32, map: &str, newline: &str) -> String {
    let group = match map
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("j5") => "Январь-5.1.x",
        Some("j7") => "Январь-7.2",
        Some("j4") => "Январь-4",
        Some("vs5") => "VS-5.1",
        Some("b54") => "Bosch M1.5.4",
        Some("b7") => "Bosch MP7.0H",
        Some("b79") => "Bosch M7.9.7",
        Some("gm1") => "GM-ISFI-2S",
        Some("m54") => "Микас 1.5.4",
        Some("m7") => "Микас 7.x",
        Some("m76") => "Микас 7.6",
        _ => return text.to_owned(),
    };
    let mut updated = String::new();
    let mut added = false;
    for (name, body) in sections(text) {
        if added || name.to_lowercase() != group.to_lowercase() {
            updated.push_str(body);
            continue;
        }
        added = true;
        let entries = body
            .lines()
            .filter_map(|line| {
                let (key, value) = line.split_once('=')?;
                Some((
                    key.trim().parse::<usize>().ok()?,
                    section_signature(value.trim())?,
                ))
            })
            .collect::<Vec<_>>();
        if entries.iter().any(|&(_, key)| key == signature) {
            updated.push_str(body);
            continue;
        }
        let Some(count) = entries
            .iter()
            .map(|&(index, _)| index)
            .max()
            .unwrap_or_default()
            .checked_add(1)
        else {
            updated.push_str(body);
            continue;
        };
        let mut lines = body.split_inclusive('\n');
        updated.push_str(lines.next().unwrap_or_default());
        finish_line(&mut updated, newline);
        updated.push_str(&format!("N={count}{newline}"));
        updated.extend(lines.filter(|line| {
            !line
                .split_once('=')
                .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("N"))
        }));
        finish_line(&mut updated, newline);
        updated.push_str(&format!("{count}={signature:08X}{newline}"));
    }
    if !added {
        finish_line(&mut updated, newline);
        updated.push_str(&format!(
            "[{group}]{newline}N=1{newline}1={signature:08X}{newline}"
        ));
    }
    updated
}

fn finish_line(text: &mut String, newline: &str) {
    if !text.is_empty() && !text.ends_with('\n') && text != "\u{feff}" {
        text.push_str(newline);
    }
}

/// CTP's Январь-5.1/7.2 signature is the reflected CRC-32 register before final XOR.
pub fn j5_signature(image: &[u8]) -> Option<u32> {
    signature(image, 0, 0xe0)
}

/// Determines the signature using the map family when its range is known.
pub fn signature_for_map(image: &[u8], map: &str) -> Option<u32> {
    let extension = map.rsplit_once('.')?.1.to_ascii_lowercase();
    let (offset, length) = match extension.as_str() {
        "j5" | "j7" | "vs5" | "m54" | "m76" => (0, 0xe0),
        "j4" => (0, 0xa0),
        "b54" => (0, 0xb0),
        "b7" => (0, 0x30),
        "gm1" => (0x3fff, 0x4000),
        "b79" => (0x27fff, 0x48000),
        "m7" => (0, 0x100),
        _ => return None,
    };
    signature(image, offset, length)
}

fn signature(image: &[u8], offset: usize, length: usize) -> Option<u32> {
    let mut crc = u32::MAX;
    for &byte in image.get(offset..offset + length)? {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    Some(crc)
}

#[cfg(test)]
mod tests {
    use super::*;

    const L19: &[u8] = include_bytes!("../../bins/J5v05l19.bin");
    const L19A: &[u8] = include_bytes!("../../bins/J5v05l19a.bin");
    const I02: &[u8] = include_bytes!("../../bins/J5v13i02.bin");

    #[test]
    fn signatures_match_ctp_for_known_images() {
        assert_eq!(j5_signature(L19), Some(0xa8bf_b945));
        assert_eq!(j5_signature(L19A), j5_signature(L19));
        assert_eq!(j5_signature(I02), Some(0x83f4_4f0e));
        assert_eq!(j5_signature(&L19[..0xdf]), None);
    }

    #[test]
    fn updates_a_windows_1251_database_and_its_group_index() {
        let text = "; Комментарий\r\n[Январь-5.1.x]\r\nN=1\r\n1=A8BFB945\r\n[A8BFB945]\r\nMapFile=Старая.j5\r\nDescription=Описание\r\n";
        let (bytes, _, _) = WINDOWS_1251.encode(text);
        let mut links = LinkFile::parse(&bytes).unwrap();
        links.set(0xa8bf_b945, "Карты\\Новая.j5").unwrap();
        links.set(0x83f4_4f0e, "I02.j5").unwrap();
        let data = links.to_bytes().unwrap();
        assert!(std::str::from_utf8(&data).is_err());
        let decoded = WINDOWS_1251.decode_without_bom_handling(&data).0;
        assert!(decoded.contains("N=2\r\n") && decoded.contains("2=83F44F0E\r\n"));
        assert!(decoded.contains("Description=Описание\r\n") && decoded.contains("; Комментарий"));
        assert_eq!(
            LinkFile::parse(&data).unwrap().map_for(L19),
            Some("Карты\\Новая.j5")
        );
        assert!(links.set(0xa8bf_b945, "🚗.j5").is_err());

        links.remove(0xa8bf_b945);
        let data = links.to_bytes().unwrap();
        let decoded = WINDOWS_1251.decode_without_bom_handling(&data).0;
        assert!(decoded.contains("N=1\r\n1=83F44F0E\r\n"));
        assert!(!decoded.contains("A8BFB945"));
        assert_eq!(LinkFile::parse(&data).unwrap().map_for(I02), Some("I02.j5"));
    }

    #[test]
    fn handles_utf8_and_windows_1251_paths() {
        let text = "; Комментарий\r\n[Январь-5.1]\r\nN=1\r\n1=A8BFB945\r\n[a8bfb945]\r\n mapfile = \"Карты\\L19.j5\"\r\n[Другая секция]\r\nMapFile=other.j5\r\n";
        let (cp1251, _, failed) = WINDOWS_1251.encode(text);
        assert!(!failed);
        for bytes in [
            text.as_bytes(),
            cp1251.as_ref(),
            format!("\u{feff}{text}").as_bytes(),
        ] {
            let links = LinkFile::parse(bytes).unwrap();
            assert_eq!(links.map_for(L19), Some("Карты\\L19.j5"));
            assert_eq!(links.map_for(I02), None);
        }
    }
}
