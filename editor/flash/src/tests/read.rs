use super::*;

#[test]
fn encodes_first_and_last_captured_requests() {
    assert_eq!(request(0).unwrap(), [7, 0x14, 0, 0, 0, 0x80, 0x9b]);
    assert_eq!(
        request(0xff80).unwrap(),
        [7, 0x14, 0, 0xff, 0x80, 0x80, 0x1a]
    );
    assert_eq!(request(1), Err(ReadFrameError::Offset(1)));
    assert_eq!(request(0x10000), Err(ReadFrameError::Offset(0x10000)));
}

#[test]
fn rejects_incomplete_misdirected_and_corrupt_responses() {
    let mut frame = [0; RESPONSE_SIZE];
    frame[..2].copy_from_slice(&[0x83, 0x94]);
    frame[2] = 0x02;
    frame[RESPONSE_SIZE - 1] = 0x19;
    assert_eq!(payload(&frame).unwrap()[0], 0x02);
    assert_eq!(payload(&frame[..2]), Err(ReadFrameError::Length(2)));

    frame[2] = 0x01;
    assert_eq!(
        payload(&frame),
        Err(ReadFrameError::Checksum {
            actual: 0x19,
            expected: 0x18
        })
    );

    frame[1] = 0x95;
    assert_eq!(payload(&frame), Err(ReadFrameError::Header(0x83, 0x95)));
}
