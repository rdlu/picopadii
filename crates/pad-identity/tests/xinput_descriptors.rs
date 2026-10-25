//! The XInput descriptors, compared with the capture from a GP2040-CE S16.
//!
//! The capture is the starting point, not the goal (design §5). When M0
//! chooses a smaller set of interfaces, these tests check that set and
//! the capture stays as a reference.

const CAPTURE: &[u8] = include_bytes!("fixtures/xinput-s16-gp2040.bin");

#[test]
fn device_descriptor_matches_the_capture() {
    assert_eq!(pad_identity::xinput::DESCRIPTORS.device_descriptor(), CAPTURE[..18]);
}

#[test]
fn config_descriptor_matches_the_capture() {
    let mut buf = [0u8; 256];
    let n = pad_identity::xinput::DESCRIPTORS.write_config(&mut buf).unwrap();
    assert_eq!(buf[..n], CAPTURE[18..], "\nours:    {:02x?}\ncapture: {:02x?}", &buf[..n], &CAPTURE[18..]);
}
