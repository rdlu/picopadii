//! The header, the 64-byte packets, the EP0 setup packets, and the
//! session's safe retries (design §8.2).

use pad_proto::ep0::{Ep0Op, Setup};
use pad_proto::error::Code;
use pad_proto::frame::*;
use pad_proto::session::{Admit, Collect, ReplyCache, Session};
use pad_proto::usb::*;
use pad_proto::*;

#[test]
fn the_header_is_little_endian() {
    let h = Header { token: 0x0403_0201, seq: 0x0605, flags: FLAG_REPLY };
    assert_eq!(h.to_bytes(), [1, 2, 3, 4, 5, 6, 1, 0]);
    assert_eq!(Header::from_bytes(&h.to_bytes()), h);
    let mut buf = [0u8; 16];
    let n = join(h, &[0x82, 0x02, 0xA0], &mut buf).unwrap();
    assert_eq!(split(&buf[..n]).unwrap(), (h, &[0x82, 0x02, 0xA0][..]));
    assert_eq!(split(&[0; 7]), Err(FrameError::Short));
    assert_eq!(split(&[0; MAX_FRAME_LEN + 1]), Err(FrameError::TooLarge));
}

fn packets(len: usize) -> Vec<usize> {
    let frame = vec![0xAB; len];
    Packets::new(&frame).map(|p| p.len()).collect()
}

#[test]
fn a_frame_ends_with_a_short_packet() {
    assert_eq!(packets(0), [0]);
    assert_eq!(packets(8), [8]);
    assert_eq!(packets(63), [63]);
    assert_eq!(packets(64), [64, 0]);
    assert_eq!(packets(65), [64, 1]);
    assert_eq!(packets(128), [64, 64, 0]);
    assert_eq!(packets(MAX_FRAME_LEN), [64, 64, 64, 64, 64, 64, 64, 64, 0]);
}

#[test]
fn packets_join_into_frames() {
    let mut r = Reassembler::new();
    for len in [8, 63, 64, 65, 200, 448, MAX_FRAME_LEN] {
        let frame: Vec<u8> = (0..len).map(|i| i as u8).collect();
        let mut got = None;
        for p in Packets::new(&frame) {
            match r.push(p) {
                Assembled::More => {}
                Assembled::Frame(f) => got = Some(f.to_vec()),
                Assembled::Overflow => panic!("overflow at {len}"),
            }
        }
        assert_eq!(got.as_deref(), Some(&frame[..]), "{len}");
    }
}

#[test]
fn a_frame_too_long_is_dropped_and_the_next_one_is_read() {
    let mut r = Reassembler::new();
    let full = [0u8; 64];
    for _ in 0..8 {
        assert_eq!(r.push(&full), Assembled::More);
    }
    assert_eq!(r.push(&full), Assembled::More);
    assert_eq!(r.push(&[1, 2, 3]), Assembled::Overflow);
    // The next frame is read whole.
    assert_eq!(r.push(&[9; 10]), Assembled::Frame(&[9; 10]));
}

#[test]
fn a_reader_that_starts_mid_frame_resyncs() {
    // The host opened the interface in the middle of a 100-byte frame: it
    // gets the 36-byte tail, which does not decode, then the next frame.
    let mut buf = [0u8; 128];
    let n = Reply::Status(StatusReply {
        mode: None,
        profile: 0,
        flags: 0,
        uptime_ms: 0,
        config_gen: 0,
        profiles_gen: 0,
        last_result: 0,
        event_seq: 0,
    })
    .to_frame(Header::reply(0, 0), &mut buf)
    .unwrap();
    let tail = [0x20u8; 36];
    assert!(decode_reply_frame(&tail).is_err());
    assert!(matches!(decode_reply_frame(&buf[..n]), Ok(Incoming::Reply(_, Reply::Status(_)))));
}

#[test]
fn ep0_requests_are_ours_only() {
    let ours = Ep0Op::Hello(Hello { nonce: 7 }).setup(512);
    assert_eq!(ours.to_bytes(), [0xC0, 0x70, 7, 0, 0x01, 0x70, 0x00, 0x02]);
    // The fork's HELLO probe: bRequest 0x47, wIndex 0x50nn.
    let fork = Setup { request_type: 0xC0, request: 0x47, value: 7, index: 0x5001, length: 64 };
    assert_eq!(Ep0Op::parse(&fork), None);
    // Our request code with another wIndex, the MS OS 2.0 request.
    assert_eq!(Ep0Op::parse(&Setup { index: 0x5001, ..ours }), None);
    assert_eq!(Ep0Op::parse(&Setup { request: MS_OS_20_VENDOR_CODE, index: 7, ..ours }), None);
    // Submit is OUT only; a direct read is IN only.
    assert_eq!(Ep0Op::parse(&Setup { request_type: REQUEST_TYPE_OUT, ..ours }), None);
    let submit = Ep0Op::Submit.setup(20);
    assert_eq!(Ep0Op::parse(&Setup { request_type: REQUEST_TYPE_IN, ..submit }), None);
    // ListProfiles takes a slot in wValue.
    let lp = Ep0Op::ListProfiles(ListProfiles { first: 0 }).setup(512);
    assert_eq!(Ep0Op::parse(&Setup { value: 256, ..lp }), None);
    // The values differ where they must.
    assert_ne!(REQUEST, MS_OS_20_VENDOR_CODE);
    assert_ne!(REQUEST, WEBUSB_VENDOR_CODE);
    assert_ne!(REQUEST, 0x47);
    assert!(![0x5D, 0x47].contains(&INTERFACE_SUBCLASS));
    assert_eq!(INTERFACE_CLASS, 0xFF);
}

#[test]
fn a_direct_read_is_the_same_request_as_on_the_vendor_interface() {
    let op = Ep0Op::Events(Events { since: 300 });
    assert_eq!(op.direct(), Some(Request::Events(Events { since: 300 })));
    assert!(op.direct().unwrap().is_direct_read());
    assert_eq!(Ep0Op::Submit.direct(), None);
    assert!(!Request::Begin(Begin { expect_config_gen: 0 }).is_direct_read());
}

#[test]
fn a_request_with_an_unknown_flag_is_refused() {
    let mut buf = [0u8; 32];
    let n = Request::Status(Status {}).to_frame(Header { token: 1, seq: 2, flags: 1 << 9 }, &mut buf).unwrap();
    let (h, e) = decode_request_frame(&buf[..n]).unwrap_err();
    assert_eq!((h.map(|h| h.seq), Some(e)), (Some(2), Some(Code::UnknownFlags)));
    let n = Request::Status(Status {}).to_frame(Header::request(1, 2), &mut buf).unwrap();
    assert!(decode_request_frame(&buf[..n]).is_ok());
}

#[test]
fn a_pending_reply_is_a_header_only() {
    let h = Header::pending(5, 9);
    assert_eq!(decode_reply_frame(&h.to_bytes()).unwrap(), Incoming::Pending(h));
}

// --- the session ----------------------------------------------------------

#[test]
fn the_token_lasts_the_usb_session() {
    let mut s = Session::new();
    assert_eq!(s.check_direct(), Err(Code::NoSession));
    assert_eq!(s.check_submit(&Header::request(1, 1)), Err(Code::NoSession));
    let t = s.hello(|| 0xDEAD_BEEF);
    // A second Hello (waybar) gets the same token.
    assert_eq!(s.hello(|| 1), t);
    assert_eq!(s.check_direct(), Ok(()));
    assert_eq!(s.check_submit(&Header::request(t, 1)), Ok(()));
    assert_eq!(s.check_submit(&Header::request(t ^ 1, 1)), Err(Code::BadToken));
    assert_eq!(s.check_submit(&Header::request(t, 0)), Err(Code::BadSeq));
    s.reset();
    assert_eq!(s.token(), None);
    // 0 is never a token.
    assert_ne!(s.hello(|| 0), 0);
}

#[test]
fn the_same_request_again_gets_the_cached_reply() {
    let mut c = ReplyCache::new();
    let apply = b"apply frame";
    assert_eq!(c.admit(1, apply), Admit::Run);
    // A retry while the work runs: not run again.
    assert_eq!(c.admit(1, apply), Admit::InWork);
    assert_eq!(c.collect(1), Collect::Pending);
    // Another request meanwhile: busy, and the cache keeps seq 1.
    assert_eq!(c.admit(2, b"other"), Admit::Busy);
    c.finish(1, b"reply 1").unwrap();
    assert_eq!(c.collect(1), Collect::Reply(b"reply 1"));
    // The host timed out and sends Apply again: the same reply, no work.
    assert_eq!(c.admit(1, apply), Admit::Replay);
    assert_eq!(c.reply(), Some(&b"reply 1"[..]));
    // The next request replaces it.
    assert_eq!(c.admit(2, b"save"), Admit::Run);
    assert_eq!(c.collect(1), Collect::Unknown);
    assert!(c.finish(1, b"late").is_err());
    c.finish(2, b"reply 2").unwrap();
    assert_eq!(c.collect(2), Collect::Reply(b"reply 2"));
}

#[test]
fn the_same_seq_with_other_bytes_is_a_new_request() {
    // A second program starts again at seq 1: it must not get the first
    // program's reply.
    let mut c = ReplyCache::new();
    assert_eq!(c.admit(1, b"begin from program A"), Admit::Run);
    c.finish(1, b"A's reply").unwrap();
    assert_eq!(c.admit(1, b"status from program B"), Admit::Run);
}

#[test]
fn a_reply_too_long_for_the_cache_is_refused() {
    let mut c = ReplyCache::new();
    c.admit(1, b"x");
    assert!(c.finish(1, &[0; MAX_FRAME_LEN + 1]).is_err());
    assert!(c.finish(1, &[0; MAX_FRAME_LEN]).is_ok());
}

#[test]
fn puts_cover_a_section_in_order() {
    let bytes: Vec<u8> = (0..1000).map(|i| i as u8).collect();
    let puts: Vec<_> = Put::chunks(SectionRef::Profile(2), &bytes).collect();
    assert_eq!(puts.iter().map(|p| (p.offset, p.bytes.len())).collect::<Vec<_>>(), [(0, 448), (448, 448), (896, 104)]);
    let joined: Vec<u8> = puts.iter().flat_map(|p| p.bytes.iter().copied()).collect();
    assert_eq!(joined, bytes);
}
