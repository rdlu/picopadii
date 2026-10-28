//! padctl's requests and replies against pad-proto's golden fixtures
//! (`crates/pad-proto/tests/fixtures/`), on a scripted EP0 with no
//! hardware.

use pad_proto::ep0::{Ep0Op, Setup};
use pad_proto::frame::{HEADER_LEN, Header, MAX_FRAME_LEN};
use pad_proto::msg::{Cap, Hello, RestartTarget};
use pad_proto::session::Seq;
use pad_proto::{Code, Effect, Reply, StatusReply};
use padctl::client::*;
use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;

fn fixture(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/pad-proto/tests/fixtures").join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// A frame: `header` and the message bytes.
fn frame(header: Header, message: &[u8]) -> Vec<u8> {
    let mut f = header.to_bytes().to_vec();
    f.extend_from_slice(message);
    f
}

/// The Hello reply of the fixture (nonce 0x1234, token 0xA1B2C3D4).
const NONCE: u16 = 0x1234;
const TOKEN: u32 = 0xA1B2_C3D4;

fn hello_frame() -> Vec<u8> {
    frame(Header::reply(0, 0), &fixture("01-hello.rep.cbor"))
}

fn status_frame(last_result: u16) -> Vec<u8> {
    let s = StatusReply {
        mode: Some(pad_proto::InputMode::XInput),
        profile: 0,
        flags: 0,
        uptime_ms: 1,
        config_gen: 1,
        profiles_gen: 1,
        last_result,
        event_seq: 0,
        // A pad built before 2026-10-28: no unsaved sections, no next mode.
        unsaved_profiles: None,
        unsaved_presets: None,
        next_mode: None,
        default_mode: None,
        presets_gen: None,
        channel_gen: None,
    };
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = Reply::Status(s).to_frame(Header::reply(0, 0), &mut b).unwrap();
    b[..n].to_vec()
}

fn stall() -> io::Error {
    io::Error::from_raw_os_error(libc::EPIPE)
}

/// What the scripted pad answers a Collect with; built from the header of
/// the last submitted frame.
enum Step {
    Pending,
    /// Another client's reply with the same seq.
    OtherClient,
    /// The reply `17-restart.rep.cbor` (`Done { Reenumerates }`).
    Done,
    /// An error reply (a fixture) with the request's token and seq.
    Error(&'static str),
    Fail(i32),
}

#[derive(Default)]
struct Pad {
    hello: VecDeque<io::Result<Vec<u8>>>,
    status: VecDeque<Vec<u8>>,
    submit: VecDeque<io::Result<()>>,
    collect: VecDeque<Step>,
    /// Every setup packet, in order, and the submitted frames.
    setups: Vec<Setup>,
    submitted: Vec<Vec<u8>>,
    pauses: usize,
}

impl Ep0 for Pad {
    fn control_in(&mut self, setup: Setup) -> io::Result<Vec<u8>> {
        self.setups.push(setup);
        assert_eq!(setup.length as usize, MAX_FRAME_LEN, "an IN request asks for the frame cap");
        match Ep0Op::parse(&setup).expect("a channel request") {
            Ep0Op::Hello(_) => self.hello.pop_front().expect("a scripted Hello"),
            Ep0Op::Status => Ok(self.status.pop_front().expect("a scripted Status")),
            Ep0Op::Collect { seq } => {
                let last = self.submitted.last().expect("a Collect after a Submit");
                let h = Header::from_bytes(last[..HEADER_LEN].try_into().unwrap());
                assert_eq!(seq, h.seq, "Collect asks for the submitted seq");
                Ok(match self.collect.pop_front().expect("a scripted Collect") {
                    Step::Pending => Header::pending(h.token, seq).to_bytes().to_vec(),
                    Step::OtherClient => frame(Header::reply(h.token ^ 1, seq), &fixture("17-restart.rep.cbor")),
                    Step::Done => frame(Header::reply(h.token, seq), &fixture("17-restart.rep.cbor")),
                    Step::Error(name) => frame(Header::reply(h.token, seq), &fixture(name)),
                    Step::Fail(errno) => return Err(io::Error::from_raw_os_error(errno)),
                })
            }
            op => panic!("unexpected {op:?}"),
        }
    }

    fn control_out(&mut self, setup: Setup, data: &[u8]) -> io::Result<()> {
        self.setups.push(setup);
        assert_eq!(Ep0Op::parse(&setup), Some(Ep0Op::Submit));
        assert_eq!(setup.length as usize, data.len());
        let r = self.submit.pop_front().unwrap_or(Ok(()));
        if r.is_ok() {
            self.submitted.push(data.to_vec());
        }
        r
    }

    fn pause(&mut self) {
        self.pauses += 1;
    }
}

#[test]
fn setup_packets_are_the_golden_ones() {
    // ep0-setup-packets.bin: hello, status, list-profiles, events,
    // input-state, submit (13 bytes), collect (seq 7), list-led-presets.
    let golden = fixture("ep0-setup-packets.bin");
    let at = |i: usize| &golden[i * 8..i * 8 + 8];
    assert_eq!(setup_in(Ep0Op::Hello(Hello { nonce: 0x1234 })).to_bytes(), at(0));
    assert_eq!(setup_in(Ep0Op::Status).to_bytes(), at(1));
    assert_eq!(setup_submit(&[0u8; 13]).to_bytes(), at(5));
    assert_eq!(setup_in(Ep0Op::Collect { seq: 7 }).to_bytes(), at(6));
    // bmRequestType: vendor, device; never an interface recipient (usbfs
    // would then claim the interface).
    for i in 0..8 {
        assert_eq!(at(i)[0] & 0x7F, 0x40, "request {i}: vendor, to the device");
    }
}

#[test]
fn the_restart_frames_are_the_golden_message() {
    let f = restart_frame(TOKEN, 9, RestartTarget::Pad);
    assert_eq!(f, frame(Header::request(TOKEN, 9), &fixture("17-restart.req.cbor")));
    // Into BOOTSEL: the same message with target 2.
    let f = restart_frame(TOKEN, 9, RestartTarget::Bootsel);
    assert_eq!(&f[HEADER_LEN..], [0x82, 0x11, 0xA1, 0x00, 0x02]);
    let (h, req) = pad_proto::decode_request_frame(&f).unwrap();
    assert_eq!(h, Header::request(TOKEN, 9));
    assert_eq!(req, pad_proto::Request::Restart(pad_proto::Restart { into: Some(RestartTarget::Bootsel) }));
}

#[test]
fn hello_reads_the_fixture() {
    let info = parse_hello(&hello_frame(), NONCE).unwrap();
    assert_eq!(info.token, TOKEN);
    assert_eq!(info.build_id, "059fcae+");
    assert_eq!(info.model_id, "haute42-s16");
    assert_eq!((info.major, info.minor), (pad_proto::MAJOR, pad_proto::MINOR));
    assert!(info.has(Cap::RestartBootsel) && info.has(Cap::Restart));
    assert!(!info.has(Cap::RestartConfigIdentity));
    assert_eq!(info.modes.len(), 5);
    assert!(matches!(parse_hello(&hello_frame(), 0x9999), Err(ClientError::Protocol(_))), "a nonce not ours");
}

/// The fixture's Hello with other head values.
fn hello_with(magic: u32, major: u16) -> Vec<u8> {
    let f = hello_frame();
    let Ok(pad_proto::Incoming::Reply(h, Reply::Hello(mut r))) = pad_proto::decode_reply_frame(&f) else { panic!() };
    r.magic = magic;
    r.major = major;
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = Reply::Hello(r).to_frame(h, &mut b).unwrap();
    b[..n].to_vec()
}

#[test]
fn not_ours_is_left_alone() {
    // Another magic (the fork's channel answers with its own).
    assert!(matches!(parse_hello(&hello_with(0x4750_3230, 2), NONCE), Err(ClientError::NotOurs(_))));
    // Our magic, a newer major: only the head is read.
    assert!(matches!(
        parse_hello(&hello_with(pad_proto::HELLO_MAGIC, 3), NONCE),
        Err(ClientError::OtherMajor { major: 3, .. })
    ));
    // Junk and a short reply.
    assert!(matches!(parse_hello(&[1, 2, 3], NONCE), Err(ClientError::NotOurs(_))));
    assert!(matches!(parse_hello(&[0u8; 20], NONCE), Err(ClientError::NotOurs(_))));
    // A device that stalls the request (a real pad, the fork): one
    // request, nothing after it.
    let mut c = Client::new(Pad { hello: [Err(stall())].into(), ..Pad::default() });
    assert!(matches!(c.hello(NONCE), Err(ClientError::NotOurs(_))));
    assert_eq!(c.dev.setups.len(), 1);
}

#[test]
fn hello_waits_while_busy() {
    let mut busy = [0u8; MAX_FRAME_LEN];
    let n = Reply::Error(pad_proto::Error::with_text(Code::Busy)).to_frame(Header::reply(0, 0), &mut busy).unwrap();
    let mut c = Client::new(Pad { hello: [Ok(busy[..n].to_vec()), Ok(hello_frame())].into(), ..Pad::default() });
    assert_eq!(c.hello(NONCE).unwrap().token, TOKEN);
    assert_eq!(c.dev.pauses, 1);
}

#[test]
fn status_gives_the_mode() {
    let s = parse_status(&frame(Header::reply(0, 0), &fixture("02-status.rep.cbor"))).unwrap();
    assert_eq!(mode_name(s.mode), "xinput");
    // A pad built before 2026-10-28: unsaved, but not which sections.
    assert_eq!(padctl::status::unsaved(&s), "yes (this pad does not say which sections)");
    assert!(padctl::status::next(&s).starts_with("not sent"));
}

/// The fields of 2026-10-28, from the golden fixture.
#[test]
fn status_names_the_unsaved_sections_and_the_next_mode() {
    let s = parse_status(&frame(Header::reply(0, 0), &fixture("02-status-sync.rep.cbor"))).unwrap();
    assert_eq!(padctl::status::unsaved(&s), "global, profile slots 1 2, preset slots 0");
    assert_eq!(padctl::status::next(&s), "switch, for one boot (a SetMode)");
    assert_eq!(padctl::status::flag_names(s.flags), "unsaved, restart-pending, unsaved-global, one-boot");
    assert_eq!(padctl::status::flag_names(1 << 20), "bit20");
    let text = padctl::status::show(&s);
    for line in [
        "default:      hid\n",
        "channel_gen:  40 (the pad changed the config since)\n",
        "presets_gen:  3\n",
        "profile:      slot 1 (the screen's P2)\n",
    ] {
        assert!(text.contains(line), "{line:?} not in:\n{text}");
    }
}

fn info() -> PadInfo {
    parse_hello(&hello_frame(), NONCE).unwrap()
}

#[test]
fn bootsel_submits_then_collects() {
    let pad = Pad { collect: [Step::Pending, Step::OtherClient, Step::Pending, Step::Done].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(500);
    let r = c.restart(&info(), RestartTarget::Bootsel, &mut seq).unwrap();
    assert!(matches!(r, Restarted::Done(Some(Effect::Reenumerates))), "{r:?}");
    // Submitted twice: the second after another client's frame (a
    // retry: the same bytes, the same seq).
    assert_eq!(c.dev.submitted.len(), 2);
    assert_eq!(c.dev.submitted[0], c.dev.submitted[1]);
    assert_eq!(c.dev.submitted[0], restart_frame(TOKEN, 500, RestartTarget::Bootsel));
    assert_eq!(seq.peek(), 501);
    assert_eq!(c.dev.pauses, 2);
}

#[test]
fn a_collect_that_fails_after_the_submit_is_unconfirmed() {
    let pad = Pad { collect: [Step::Fail(libc::ENODEV)].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    let r = c.restart(&info(), RestartTarget::Bootsel, &mut Seq::new(1)).unwrap();
    assert!(matches!(r, Restarted::Unconfirmed(_)));
}

#[test]
fn a_refusal_is_an_error() {
    let pad = Pad { collect: [Step::Error("00-error-not-supported.rep.cbor")].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    let r = c.restart(&info(), RestartTarget::Bootsel, &mut Seq::new(1));
    let Err(ClientError::Refused(e)) = r else { panic!("{r:?}") };
    assert_eq!(e.code(), Some(Code::NotSupported));
}

#[test]
fn a_stalled_submit_reads_why_and_retries_while_busy() {
    let pad = Pad {
        submit: [Err(stall()), Err(stall())].into(),
        status: [status_frame(Code::Busy as u16), status_frame(Code::BadToken as u16)].into(),
        ..Pad::default()
    };
    let mut c = Client::new(pad);
    let r = c.restart(&info(), RestartTarget::Pad, &mut Seq::new(1));
    let Err(ClientError::Refused(e)) = r else { panic!("{r:?}") };
    assert_eq!(e.code(), Some(Code::BadToken));
    assert_eq!(c.dev.pauses, 1);
}

#[test]
fn no_capability_no_request() {
    let mut i = info();
    i.caps.retain(|c| *c != Cap::RestartBootsel as u16);
    let mut c = Client::new(Pad::default());
    assert!(matches!(
        c.restart(&i, RestartTarget::Bootsel, &mut Seq::new(1)),
        Err(ClientError::NoCap(Cap::RestartBootsel))
    ));
    assert!(c.dev.setups.is_empty());
}
