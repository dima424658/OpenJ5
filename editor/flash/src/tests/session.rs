use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use super::*;

#[derive(Default)]
struct Trace {
    sent: Vec<u8>,
    input: VecDeque<Option<u8>>,
}

struct TestLink<'a>(&'a mut Trace);

impl Link for TestLink<'_> {
    fn set_read_timeout(&mut self, _: Duration) -> io::Result<()> {
        Ok(())
    }
}

impl Read for TestLink<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let byte = self
            .0
            .input
            .pop_front()
            .flatten()
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "no test response"))?;
        buf[0] = byte;
        Ok(1)
    }
}

impl Write for TestLink<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.sent.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn embedded_bootstrap_matches_the_verified_stream() {
    let bootstrap = Bootstrap::embedded().unwrap();
    assert_eq!(bootstrap.frames().count(), 179);
}

#[test]
fn retries_only_until_the_initial_bootstrap_acknowledgement() {
    let mut trace = Trace {
        input: [Some(0), None, Some(0), Some(0x55), None].into(),
        ..Trace::default()
    };
    let bootstrap = Bootstrap::embedded().unwrap();
    let error = Session::start_waiting(
        TestLink(&mut trace),
        &bootstrap,
        Duration::from_secs(2),
        |_| {},
    )
    .err()
    .unwrap();
    assert_eq!(trace.sent, [0, 0, 0]);
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(error.to_string().starts_with("bootstrap frame 1"));
}

#[test]
fn reports_erase_complete_only_after_the_erase_acknowledgement() {
    for confirmed in [false, true] {
        let mut trace = Trace::default();
        let mut reply = vec![4, 0x11, 0, 0x15, 5, 0x91, 0, 0x80, 0x16, 4, 0x12, 0, 0x16];
        if confirmed {
            reply.extend_from_slice(&[4, 0x92, 0x55, 0xeb]);
        }
        trace.input.extend(reply.into_iter().map(Some));
        let progress = Rc::new(RefCell::new(Vec::new()));
        let captured = Rc::clone(&progress);
        let mut session = Session {
            link: TestLink(&mut trace),
            controller_flags: 0,
            flash_probe: None,
            progress: Some(Box::new(move |event| captured.borrow_mut().push(event))),
        };
        assert_eq!(session.clear_flash().is_ok(), confirmed);
        let progress = progress.borrow();
        assert_eq!(progress.len(), if confirmed { 2 } else { 1 });
        assert_eq!(progress.last().unwrap().stage, Stage::EraseFlash);
        assert_eq!(progress.last().unwrap().completed, usize::from(confirmed));
        assert_eq!(trace.sent, [4, 0x11, 0, 0x15, 4, 0x12, 0, 0x16]);
    }
}

#[test]
fn probes_flag_zero_only_when_erasing_flash() {
    let mut trace = Trace::default();
    trace.input.extend(
        [
            4, 0x13, 0, 0x17, 5, 0x93, 0x55, 0, 0xed, 4, 0x11, 0, 0x15, 5, 0x91, 0, 0x02, 0x98, 4,
            0x12, 0, 0x16, 4, 0x92, 0x55, 0xeb,
        ]
        .into_iter()
        .map(Some),
    );
    let mut session = Session {
        link: TestLink(&mut trace),
        controller_flags: 0,
        flash_probe: None,
        progress: None,
    };
    session.identify_controller().unwrap();
    assert_eq!(session.controller_flags(), 0);
    assert_eq!(session.flash_probe(), None);
    session.clear_flash().unwrap();
    assert_eq!(session.flash_probe(), Some([0, 2]));
    assert_eq!(
        trace.sent,
        [4, 0x13, 0, 0x17, 4, 0x11, 0, 0x15, 4, 0x12, 0, 0x16]
    );
}

#[test]
fn retries_a_complete_corrupt_read_reply() {
    let mut trace = Trace::default();
    let request = [4, 0x13, 0, 0x17];
    trace.input.extend(
        [
            request.as_slice(),
            &[5, 0x93, 0x55, 4, 0],
            &request,
            &[5, 0x93, 0x55, 4, 0xf1],
        ]
        .into_iter()
        .flat_map(|bytes| bytes.iter().copied().map(Some)),
    );
    let mut session = Session {
        link: TestLink(&mut trace),
        controller_flags: 0,
        flash_probe: None,
        progress: None,
    };
    session.identify_controller().unwrap();
    assert_eq!(session.controller_flags(), 4);
    assert_eq!(trace.sent, request.repeat(2));
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn native_tty_transfers_raw_bytes_and_times_out_when_idle() {
    use serialport::SerialPort;

    let (mut peer, mut port) = NativePort::pair().unwrap();
    peer.set_timeout(Duration::from_secs(1)).unwrap();
    port.set_read_timeout(Duration::from_secs(1)).unwrap();
    port.discard_input().unwrap();

    let frame = [4, 0x13, 0, 0x17];
    port.write_all(&frame).unwrap();
    let mut received = [0; 4];
    peer.read_exact(&mut received).unwrap();
    assert_eq!(received, frame);

    let response = [5, 0x93, 0x55, 4, 0xf1];
    peer.write_all(&response).unwrap();
    let mut received = [0; 5];
    port.read_exact(&mut received).unwrap();
    assert_eq!(received, response);

    port.set_read_timeout(Duration::from_millis(10)).unwrap();
    assert_eq!(
        port.read(&mut received).unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
}

#[test]
fn rejects_a_protected_image_before_sending_an_erase() {
    use janvar_editor::firmware::Image;

    let mut bytes = include_bytes!("../../../../bins/J5v05l19.bin").to_vec();
    bytes[0xc000..0xc004].copy_from_slice(&[0x23, 0x03, 0x33, 0x13]);
    let image = WriteImage::new(Image::new(bytes).unwrap().to_flash_bytes()).unwrap();
    let mut trace = Trace::default();
    let mut session = Session {
        link: TestLink(&mut trace),
        controller_flags: 4,
        flash_probe: None,
        progress: None,
    };
    let error = session.write_flash(&image).unwrap_err();
    assert!(error.to_string().contains("protected Flash image"));
    assert!(trace.sent.is_empty());
}
