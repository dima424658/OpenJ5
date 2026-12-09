use super::*;

#[test]
fn encodes_a_block_with_address_and_checksum() {
    let data = [0x11; BLOCK_SIZE];
    let frame = request(0xff80, &data).unwrap();
    assert_eq!(frame[..6], [0x87, 0x15, 0, 0xff, 0x80, 0x80]);
    assert_eq!(frame[6..REQUEST_SIZE - 1], data);
    assert_eq!(frame[REQUEST_SIZE - 1], 0x1b);
    assert_eq!(request(1, &data), Err(WriteFrameError::Offset(1)));
}

#[test]
fn requires_both_the_echo_and_the_success_acknowledgement() {
    let sent = request(0, &[0x00; BLOCK_SIZE]).unwrap();
    let mut received = [0; RESPONSE_SIZE];
    received[..REQUEST_SIZE].copy_from_slice(&sent);
    received[REQUEST_SIZE..].copy_from_slice(&ACK);
    assert_eq!(acknowledge(&sent, &received), Ok(()));
    assert_eq!(
        acknowledge(&sent, &received[..REQUEST_SIZE]),
        Err(WriteFrameError::Length(REQUEST_SIZE))
    );
    received[5] ^= 1;
    assert_eq!(acknowledge(&sent, &received), Err(WriteFrameError::Echo));
    received[5] ^= 1;
    received[RESPONSE_SIZE - 1] ^= 1;
    assert_eq!(
        acknowledge(&sent, &received),
        Err(WriteFrameError::Acknowledgement([4, 0x95, 0x55, 0xef]))
    );
}
