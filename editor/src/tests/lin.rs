use super::*;

const L19: &[u8] = include_bytes!("../../../bins/J5v05l19.bin");
const L19A: &[u8] = include_bytes!("../../../bins/J5v05l19a.bin");
const I02: &[u8] = include_bytes!("../../../bins/J5v13i02.bin");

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
