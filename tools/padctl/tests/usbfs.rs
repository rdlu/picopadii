//! The usbfs errors as pad-client's transport errors.

use pad_client::TransportError;
use padctl::usbfs::transport_error;
use std::io;

#[test]
fn each_errno_maps_to_its_kind() {
    let map = |errno| transport_error(io::Error::from_raw_os_error(errno));
    assert!(matches!(map(libc::EPIPE), TransportError::Stall));
    assert!(matches!(map(libc::ETIMEDOUT), TransportError::Timeout));
    assert!(matches!(map(libc::ENODEV), TransportError::Disconnected));
    // Anything else keeps the io::Error.
    let TransportError::Other(e) = map(libc::EPROTO) else { panic!("EPROTO is not Other") };
    let e = e.downcast::<io::Error>().expect("the io::Error");
    assert_eq!(e.raw_os_error(), Some(libc::EPROTO));
    assert!(matches!(transport_error(io::Error::other("no errno")), TransportError::Other(_)));
}
