//! The secret requests (2026-11-04) on the virtual pad, with padii-client
//! against the firmware's own channel code, in the process: vpad's
//! `Channel` on a RAM store. Load, status (the CRC matches), erase. The
//! bytes are made up: no real key byte is in this file. vpad has no
//! signer, so `in_use` is false and the counts are 0.

use pad_rp_host_tests::mode::Mode;
use padii_client::{Client, ClientError, Ep0, TransportError};
use padii_proto::ep0::Setup;
use padii_proto::msg::Cap;
use padii_proto::secret::{SecretKind, XSM3_LEN};
use padii_proto::session::Seq;
use vpad::channel::Channel;
use vpad::gadget::Shared;

struct Dev(Channel);

impl Ep0 for Dev {
    fn control_in(&mut self, setup: Setup) -> Result<Vec<u8>, TransportError> {
        self.0.control_in(&setup).ok_or(TransportError::Stall)
    }

    fn control_out(&mut self, setup: Setup, data: &[u8]) -> Result<(), TransportError> {
        match self.0.control_out(&setup, data) {
            Some(true) => Ok(()),
            Some(false) | None => Err(TransportError::Stall),
        }
    }

    fn pause(&mut self) {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// Made-up secret bytes: a counter.
fn made_up() -> Vec<u8> {
    (0..XSM3_LEN).map(|i| (i % 251) as u8).collect()
}

#[test]
fn load_status_erase() {
    let ch = Channel::start(Mode::XInput, true, *b"vpadsecr", Shared::default());
    let mut c = Client::new(Dev(ch));
    let info = c.hello(0x5353).expect("Hello");
    assert!(info.has(Cap::Secrets), "vpad lists the secret capability");
    let mut seq = Seq::new(1);
    let k = SecretKind::Xsm3;

    let r = c.secret_status(&info, &mut seq, k).unwrap();
    assert!(!r.stored && r.crc.is_none() && !r.in_use);

    let bytes = made_up();
    c.put_secret(&info, &mut seq, k, &bytes).unwrap();
    let r = c.secret_status(&info, &mut seq, k).unwrap();
    assert!(r.stored);
    assert_eq!(r.crc, Some(padii_client::secret::crc(&bytes)), "the CRC of the bytes");
    assert!(!r.in_use, "no signer on vpad");
    assert_eq!((r.answered, r.refused, r.last_refusal), (0, 0, None));

    // A wrong length is refused, and the stored secret stays.
    let e = c.put_secret(&info, &mut seq, k, &bytes[..XSM3_LEN - 1]).unwrap_err();
    let ClientError::Refused(err) = e else { panic!("{e:?}") };
    assert_eq!(err.code, 209, "a wrong length: {err:?}");
    assert_eq!(c.secret_status(&info, &mut seq, k).unwrap().crc, Some(padii_client::secret::crc(&bytes)));

    c.erase_secret(&info, &mut seq, k).unwrap();
    let r = c.secret_status(&info, &mut seq, k).unwrap();
    assert!(!r.stored && r.crc.is_none());
    // An erase with nothing stored is not an error.
    c.erase_secret(&info, &mut seq, k).unwrap();
}
