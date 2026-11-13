//! The client's requests and replies against padii-proto's golden fixtures
//! (`crates/padii-proto/tests/fixtures/`), on a scripted EP0 with no
//! hardware.

use padii_client::*;
use padii_proto::envelope::id;
use padii_proto::ep0::{Ep0Op, Setup};
use padii_proto::frame::{HEADER_LEN, Header, MAX_FRAME_LEN};
use padii_proto::msg::{Cap, Hello, RestartTarget};
use padii_proto::session::Seq;
use padii_proto::{Code, Effect, Reply, Request, StatusReply, decode_request_frame};
use std::collections::VecDeque;
use std::path::PathBuf;

fn fixture(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../padii-proto/tests/fixtures").join(name);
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
        mode: Some(padii_proto::InputMode::XInput),
        profile: 0,
        flags: 0,
        uptime_ms: 1,
        config_gen: 1,
        profiles_gen: 1,
        last_result,
        event_seq: 0,
        unsaved_profiles: None,
        unsaved_presets: None,
        next_mode: None,
        default_mode: None,
        presets_gen: None,
        channel_gen: None,
        game_labels_hash: None,
        game_screen_hash: None,
        game_splash_hash: None,
        game_macros_hash: None,
        storage: None,
        variant: None,
        variant_hash: None,
        variants: None,
    };
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = Reply::Status(s).to_frame(Header::reply(0, 0), &mut b).unwrap();
    b[..n].to_vec()
}

/// What the scripted pad answers a Collect with; built from the header of
/// the last submitted frame.
enum Step {
    Pending,
    /// Another client's reply with the same seq (another token).
    OtherClient,
    /// A reply (a fixture) with the request's token and seq.
    Reply(&'static str),
    /// A reply (a fixture) with this token and seq, whatever was sent.
    ReplyAs(u32, u16, &'static str),
    Fail(TransportError),
}

#[derive(Default)]
struct Pad {
    hello: VecDeque<Result<Vec<u8>, TransportError>>,
    status: VecDeque<Result<Vec<u8>, TransportError>>,
    /// The ListProfiles replies, with the slot each one expects.
    profiles: VecDeque<(u8, Vec<u8>)>,
    submit: VecDeque<Result<(), TransportError>>,
    collect: VecDeque<Step>,
    /// Every setup packet, in order, and the submitted frames.
    setups: Vec<Setup>,
    submitted: Vec<Vec<u8>>,
    pauses: usize,
}

impl Ep0 for Pad {
    fn control_in(&mut self, setup: Setup) -> Result<Vec<u8>, TransportError> {
        self.setups.push(setup);
        assert_eq!(setup.length as usize, MAX_FRAME_LEN, "an IN request asks for the frame cap");
        match Ep0Op::parse(&setup).expect("a channel request") {
            Ep0Op::Hello(_) => self.hello.pop_front().expect("a scripted Hello"),
            Ep0Op::Status => self.status.pop_front().expect("a scripted Status"),
            Ep0Op::ListProfiles(l) => {
                let (first, f) = self.profiles.pop_front().expect("a scripted ListProfiles");
                assert_eq!(l.first, first);
                Ok(f)
            }
            // The first pages are the golden replies; a later page comes
            // from padii-proto's table.
            Ep0Op::ListChoices(l) if l.first > 0 => {
                let mut buf = [0u8; MAX_FRAME_LEN];
                let reply = padii_proto::Reply::ListChoices(padii_proto::choices::list(l));
                let n = reply.to_frame(Header::reply(0, 0), &mut buf).unwrap();
                Ok(buf[..n].to_vec())
            }
            Ep0Op::ListChoices(l) => Ok(frame(
                Header::reply(0, 0),
                &fixture(match l.kind {
                    0 => "21-choice-list.rep.cbor",
                    1 => "21-choice-list-colours.rep.cbor",
                    _ => "21-choice-list-unknown-kind.rep.cbor",
                }),
            )),
            Ep0Op::Events(e) => {
                assert_eq!(e.since, 0);
                Ok(frame(Header::reply(0, 0), &fixture("04-events.rep.cbor")))
            }
            Ep0Op::InputState => Ok(frame(Header::reply(0, 0), &fixture("05-input-state.rep.cbor"))),
            Ep0Op::Collect { seq } => {
                let last = self.submitted.last().expect("a Collect after a Submit");
                let h = Header::from_bytes(last[..HEADER_LEN].try_into().unwrap());
                assert_eq!(seq, h.seq, "Collect asks for the submitted seq");
                Ok(match self.collect.pop_front().expect("a scripted Collect") {
                    Step::Pending => Header::pending(h.token, seq).to_bytes().to_vec(),
                    Step::OtherClient => frame(Header::reply(h.token ^ 1, seq), &fixture("17-restart.rep.cbor")),
                    Step::Reply(name) => frame(Header::reply(h.token, seq), &fixture(name)),
                    Step::ReplyAs(token, seq, name) => frame(Header::reply(token, seq), &fixture(name)),
                    Step::Fail(e) => return Err(e),
                })
            }
            op => panic!("unexpected {op:?}"),
        }
    }

    fn control_out(&mut self, setup: Setup, data: &[u8]) -> Result<(), TransportError> {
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
    let (h, req) = padii_proto::decode_request_frame(&f).unwrap();
    assert_eq!(h, Header::request(TOKEN, 9));
    assert_eq!(req, padii_proto::Request::Restart(padii_proto::Restart { into: Some(RestartTarget::Bootsel) }));
}

#[test]
fn hello_reads_the_fixture() {
    let info = parse_hello(&hello_frame(), NONCE).unwrap();
    assert_eq!(info.token, TOKEN);
    assert_eq!(info.build_id, "059fcae+");
    assert_eq!(info.model_id, "haute42-s16");
    assert_eq!((info.major, info.minor), (padii_proto::MAJOR, padii_proto::MINOR));
    assert!(info.has(Cap::RestartBootsel) && info.has(Cap::Restart));
    assert!(!info.has(Cap::RestartConfigIdentity));
    assert_eq!(info.modes.len(), 5);
    let fixture = fixture("01-hello.rep.cbor");
    let padii_proto::Reply::Hello(h) = padii_proto::Reply::decode(&fixture).unwrap() else {
        panic!("not a Hello reply")
    };
    assert_eq!(
        (info.model_hash, info.key_count, info.slot_count, info.name_len, info.staging_len, info.led_preset_count),
        (h.model_hash, h.key_count, h.slot_count, h.name_len, h.staging_len, h.led_preset_count)
    );
    assert_eq!((info.unsaved_sections, info.staged_sections), (Some(16), Some(40)));
    assert_eq!((info.unsaved_sections, info.staged_sections), (h.unsaved_sections, h.staged_sections));
    assert_eq!(info.name.as_deref(), Some("Haute42 S16 2C6A"));
    let r = parse_hello(&hello_frame(), 0x9999);
    assert!(
        matches!(r, Err(ClientError::Protocol(ProtocolError::Nonce { sent: 0x9999, echoed: NONCE }))),
        "a nonce not ours: {r:?}"
    );
}

/// The fixture's Hello with other head values.
fn hello_with(magic: u32, major: u16) -> Vec<u8> {
    let f = hello_frame();
    let Ok(padii_proto::Incoming::Reply(h, Reply::Hello(mut r))) = padii_proto::decode_reply_frame(&f) else {
        panic!()
    };
    r.magic = magic;
    r.major = major;
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = Reply::Hello(r).to_frame(h, &mut b).unwrap();
    b[..n].to_vec()
}

#[test]
fn not_ours_is_left_alone() {
    // Another magic (the fork's channel answers with its own).
    assert!(matches!(
        parse_hello(&hello_with(0x4750_3230, 2), NONCE),
        Err(ClientError::NotOurs(NotOurs::Magic(0x4750_3230)))
    ));
    // Our magic, a newer major: only the head is read.
    assert!(matches!(
        parse_hello(&hello_with(padii_proto::HELLO_MAGIC, 3), NONCE),
        Err(ClientError::OtherMajor { major: 3, .. })
    ));
    // Junk and a short reply.
    assert!(matches!(parse_hello(&[1, 2, 3], NONCE), Err(ClientError::NotOurs(NotOurs::Short(3)))));
    assert!(matches!(parse_hello(&[0u8; 20], NONCE), Err(ClientError::NotOurs(NotOurs::NoDecode))));
    // A device that stalls the request (a real pad, the fork): one
    // request, nothing after it.
    let mut c = Client::new(Pad { hello: [Err(TransportError::Stall)].into(), ..Pad::default() });
    let r = c.hello(NONCE);
    assert!(matches!(r, Err(ClientError::NotOurs(NotOurs::Stall))), "{r:?}");
    assert_eq!(c.dev.setups.len(), 1);
}

#[test]
fn a_hello_that_times_out_is_a_transport_error() {
    // Only a stall means "not this firmware": a timeout says nothing.
    let mut c = Client::new(Pad { hello: [Err(TransportError::Timeout)].into(), ..Pad::default() });
    let r = c.hello(NONCE);
    assert!(matches!(r, Err(ClientError::Transport(TransportError::Timeout))), "{r:?}");
}

#[test]
fn hello_waits_while_busy() {
    let mut busy = [0u8; MAX_FRAME_LEN];
    let n = Reply::Error(padii_proto::Error::with_text(Code::Busy)).to_frame(Header::reply(0, 0), &mut busy).unwrap();
    let mut c = Client::new(Pad { hello: [Ok(busy[..n].to_vec()), Ok(hello_frame())].into(), ..Pad::default() });
    assert_eq!(c.hello(NONCE).unwrap().token, TOKEN);
    assert_eq!(c.dev.pauses, 1);
}

#[test]
fn status_gives_the_mode() {
    let s = parse_status(&frame(Header::reply(0, 0), &fixture("02-status.rep.cbor"))).unwrap();
    assert_eq!(mode_name(s.mode), "xinput");
    // A stalled Status is the transport's stall, not a refusal.
    let mut c = Client::new(Pad { status: [Err(TransportError::Stall)].into(), ..Pad::default() });
    let r = c.status();
    assert!(matches!(r, Err(ClientError::Transport(TransportError::Stall))), "{r:?}");
}

fn info() -> PadInfo {
    parse_hello(&hello_frame(), NONCE).unwrap()
}

#[test]
fn bootsel_submits_then_collects() {
    let pad = Pad {
        collect: [Step::Pending, Step::OtherClient, Step::Pending, Step::Reply("17-restart.rep.cbor")].into(),
        ..Pad::default()
    };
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
    for e in [TransportError::Disconnected, TransportError::Timeout, TransportError::Stall] {
        let kind = e.kind();
        let pad = Pad { collect: [Step::Fail(e)].into(), ..Pad::default() };
        let mut c = Client::new(pad);
        let r = c.restart(&info(), RestartTarget::Bootsel, &mut Seq::new(1)).unwrap();
        let Restarted::Unconfirmed(e) = r else { panic!("{kind}: {r:?}") };
        assert_eq!(e.kind(), kind);
        assert_eq!(c.dev.submitted.len(), 1, "{kind}: the Submit went out once");
    }
}

#[test]
fn a_refusal_is_an_error() {
    let pad = Pad { collect: [Step::Reply("00-error-not-supported.rep.cbor")].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    let r = c.restart(&info(), RestartTarget::Bootsel, &mut Seq::new(1));
    let Err(ClientError::Refused(e)) = r else { panic!("{r:?}") };
    assert_eq!(e.code(), Some(Code::NotSupported));
}

#[test]
fn a_stalled_submit_reads_why_and_retries_while_busy() {
    let pad = Pad {
        submit: [Err(TransportError::Stall), Err(TransportError::Stall)].into(),
        status: [Ok(status_frame(Code::Busy as u16)), Ok(status_frame(Code::BadToken as u16))].into(),
        ..Pad::default()
    };
    let mut c = Client::new(pad);
    let r = c.restart(&info(), RestartTarget::Pad, &mut Seq::new(1));
    let Err(ClientError::Refused(e)) = r else { panic!("{r:?}") };
    assert_eq!(e.code(), Some(Code::BadToken));
    assert_eq!(c.dev.pauses, 1);
}

#[test]
fn another_hosts_result_after_a_stall_is_busy() {
    // Another host's request ended between the stall and the Status read:
    // 0 (its success) and 200 (its refusal) are not this Submit's.
    let pad = Pad {
        submit: [Err(TransportError::Stall), Err(TransportError::Stall), Ok(())].into(),
        status: [Ok(status_frame(0)), Ok(status_frame(Code::Invalid as u16))].into(),
        collect: [Step::Reply("17-restart.rep.cbor")].into(),
        ..Pad::default()
    };
    let mut c = Client::new(pad);
    let r = c.restart(&info(), RestartTarget::Pad, &mut Seq::new(1));
    assert!(matches!(r, Ok(Restarted::Done(_))), "{r:?}");
    assert_eq!(c.dev.pauses, 2);
    assert_eq!(c.dev.submitted.len(), 1);
}

#[test]
fn a_submit_that_fails_otherwise_is_a_transport_error() {
    // Only a stall makes the client read Status.
    let pad = Pad { submit: [Err(TransportError::Disconnected)].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    let r = c.restart(&info(), RestartTarget::Pad, &mut Seq::new(1));
    assert!(matches!(r, Err(ClientError::Transport(TransportError::Disconnected))), "{r:?}");
    assert_eq!(c.dev.setups.len(), 1, "no Status");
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

/// The request of `16-set-mode.req.cbor`, from the fixture.
fn set_mode_fixture() -> (padii_proto::InputMode, bool) {
    let req = frame(Header::request(TOKEN, 1), &fixture("16-set-mode.req.cbor"));
    let Ok((_, Request::SetMode(m))) = decode_request_frame(&req) else { panic!("16-set-mode.req.cbor") };
    (m.mode.expect("the fixture has a mode"), m.one_boot)
}

#[test]
fn a_call_waits_out_pending_then_takes_the_reply() {
    let (mode, one_boot) = set_mode_fixture();
    let pad = Pad {
        collect: [Step::Pending, Step::Pending, Step::Pending, Step::Reply("16-set-mode.rep.cbor")].into(),
        ..Pad::default()
    };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(40);
    let done = c.set_mode(&info(), &mut seq, mode, one_boot).unwrap();
    // 16-set-mode.rep.cbor: `[16, {0: 1}]`, Done with effect 1 (NeedsRestart, §8.3).
    assert_eq!(done.effect, Some(Effect::NeedsRestart));
    assert_eq!(c.dev.submitted, [frame(Header::request(TOKEN, 40), &fixture("16-set-mode.req.cbor"))]);
    assert_eq!(c.dev.pauses, 3);
    assert_eq!(seq.peek(), 41);
}

#[test]
fn a_reply_with_another_seq_is_not_ours() {
    // The right token, another seq: submit again, then collect the reply.
    let (mode, one_boot) = set_mode_fixture();
    let pad = Pad {
        collect: [Step::ReplyAs(TOKEN, 39, "16-set-mode.rep.cbor"), Step::Reply("16-set-mode.rep.cbor")].into(),
        ..Pad::default()
    };
    let mut c = Client::new(pad);
    c.set_mode(&info(), &mut Seq::new(40), mode, one_boot).unwrap();
    assert_eq!(c.dev.submitted.len(), 2);
    assert_eq!(c.dev.submitted[0], c.dev.submitted[1]);
}

#[test]
fn an_unknown_seq_after_a_taken_submit_is_evicted() {
    // `103` with token 0 on a Collect: the pad took the Submit, then lost
    // the eviction mark (more clients than `session::EVICTED`). The
    // result is unknown, as with `306`.
    let mut b = [0u8; MAX_FRAME_LEN];
    let n =
        Reply::Error(padii_proto::Error::with_text(Code::UnknownSeq)).to_frame(Header::reply(0, 40), &mut b).unwrap();
    let r = parse_collected(&b[..n], &Header::request(TOKEN, 40), id::SET_MODE);
    let Err(ClientError::Refused(e)) = r else { panic!("{r:?}") };
    assert_eq!(e.code(), Some(Code::ReplyEvicted));
    // Another error with token 0 stays as it is.
    let n =
        Reply::Error(padii_proto::Error::with_text(Code::NoSession)).to_frame(Header::reply(0, 40), &mut b).unwrap();
    let r = parse_collected(&b[..n], &Header::request(TOKEN, 40), id::SET_MODE);
    let Err(ClientError::Refused(e)) = r else { panic!("{r:?}") };
    assert_eq!(e.code(), Some(Code::NoSession));
    // Another token's error is another client's frame.
    let n =
        Reply::Error(padii_proto::Error::with_text(Code::UnknownSeq)).to_frame(Header::reply(7, 40), &mut b).unwrap();
    assert_eq!(parse_collected(&b[..n], &Header::request(TOKEN, 40), id::SET_MODE).unwrap(), Collected::NotOurs);
}

#[test]
fn the_header_match_of_parse_collected() {
    let req = Header::request(TOKEN, 40);
    let rep = |h: Header| frame(h, &fixture("16-set-mode.rep.cbor"));
    assert!(matches!(parse_collected(&rep(Header::reply(TOKEN, 40)), &req, id::SET_MODE), Ok(Collected::Done(_))));
    assert_eq!(parse_collected(&rep(Header::reply(TOKEN, 41)), &req, id::SET_MODE).unwrap(), Collected::NotOurs);
    assert_eq!(parse_collected(&rep(Header::reply(TOKEN ^ 1, 40)), &req, id::SET_MODE).unwrap(), Collected::NotOurs);
    // A request header, not a reply.
    assert_eq!(parse_collected(&rep(Header::request(TOKEN, 40)), &req, id::SET_MODE).unwrap(), Collected::NotOurs);
    let pending = Header::pending(TOKEN, 40).to_bytes();
    assert_eq!(parse_collected(&pending, &req, id::SET_MODE).unwrap(), Collected::Pending);
    let other_pending = Header::pending(TOKEN ^ 1, 40).to_bytes();
    assert_eq!(parse_collected(&other_pending, &req, id::SET_MODE).unwrap(), Collected::NotOurs);
    // Our header, the reply to another message.
    let r = parse_collected(&rep(Header::reply(TOKEN, 40)), &req, id::SAVE);
    assert!(matches!(r, Err(ClientError::Protocol(ProtocolError::Unexpected { .. }))), "{r:?}");
}

#[test]
fn a_collect_that_stalls_in_a_call_is_a_transport_error() {
    let (mode, one_boot) = set_mode_fixture();
    let pad = Pad { collect: [Step::Pending, Step::Fail(TransportError::Stall)].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    let r = c.set_mode(&info(), &mut Seq::new(1), mode, one_boot);
    let Err(e) = r else { panic!("{r:?}") };
    assert!(matches!(e, ClientError::Transport(TransportError::Stall)), "{e:?}");
    assert_eq!(e.kind(), "transport");
}

#[test]
fn every_error_kind_has_a_stable_name() {
    let names = [
        ClientError::NotOurs(NotOurs::Stall).kind(),
        ClientError::OtherMajor { major: 3, minor: 0 }.kind(),
        ClientError::Refused(Box::new(padii_proto::Error::with_text(Code::Busy))).kind(),
        ClientError::NoCap(Cap::Reads).kind(),
        ClientError::Protocol(ProtocolError::StayedBusy).kind(),
        ClientError::Transport(TransportError::Timeout).kind(),
    ];
    assert_eq!(names, ["not_ours", "other_major", "refused", "no_cap", "protocol", "transport"]);
    let other = TransportError::Other(Box::new(std::io::Error::other("x")));
    let names = [TransportError::Stall.kind(), TransportError::Timeout.kind(), TransportError::Disconnected.kind()];
    assert_eq!(names, ["stall", "timeout", "disconnected"]);
    assert_eq!(other.kind(), "other");
}

/// A GUI runs the client on a worker thread: a `Send` transport makes a
/// `Send` client, and the errors cross threads.
#[test]
fn the_client_and_its_errors_are_send() {
    fn send<T: Send>() {}
    fn send_sync<T: Send + Sync>() {}
    send::<Client<Pad>>();
    send_sync::<ClientError>();
    send_sync::<TransportError>();
    let mut c = Client::new(Pad { hello: [Ok(hello_frame())].into(), ..Pad::default() });
    let token = std::thread::spawn(move || c.hello(NONCE).map(|i| i.token)).join().unwrap();
    assert_eq!(token.unwrap(), TOKEN);
}

#[test]
fn list_profiles_reads_the_fixture() {
    let reply = fixture("03-list-profiles.rep.cbor");
    let Ok(Reply::ListProfiles(want)) = Reply::decode(&reply) else { panic!("not a ProfileList") };
    let pad = Pad { profiles: [(0, frame(Header::reply(0, 0), &reply))].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    assert_eq!(c.list_profiles(&info(), 0).unwrap(), want);
}

#[test]
fn clear_profile_submits_the_golden_request() {
    let req = fixture("12-clear-profile.req.cbor");
    let Ok(Request::ClearProfile(r)) = Request::decode(&req) else { panic!("not a ClearProfile") };
    let pad = Pad { collect: [Step::Pending, Step::Reply("12-clear-profile.rep.cbor")].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(7);
    c.clear_profile(&info(), &mut seq, r.slot).unwrap();
    assert_eq!(c.dev.submitted, [frame(Header::request(TOKEN, 7), &req)]);
}

/// `ListChoices` (2026-10-29): a direct read, the golden replies; no
/// request without the capability.
#[test]
fn list_choices_reads_the_golden_replies() {
    let mut c = Client::new(Pad::default());
    let i = info();
    assert!(i.has(Cap::Choices));
    let l = c.list_choices(&i, 0, 0).unwrap();
    assert_eq!((l.kind, l.total, l.entries.len(), l.next), (0, 11, 8, Some(8)));
    let all = c.all_choices(&i, 1).unwrap();
    assert_eq!(all.len(), 11);
    assert_eq!(all[0].rgb, Some(padii_proto::Rgb(0x40C0B0)));
    assert_eq!(all[0].key, padii_proto::padii_config::WireText::new("teal").unwrap());
    let none = c.list_choices(&i, 9, 0).unwrap();
    assert_eq!((none.total, none.entries.len()), (0, 0));
    let old = PadInfo { caps: vec![], ..i };
    assert!(matches!(c.list_choices(&old, 0, 0), Err(ClientError::NoCap(Cap::Choices))));
}

/// `Events` and `InputState` decode the golden replies.
#[test]
fn events_and_input_state_read_the_fixtures() {
    let mut c = Client::new(Pad::default());
    let b = c.events(&info(), 0).unwrap();
    assert!(!b.events.is_empty());
    let s = c.input_state(&info()).unwrap();
    // padii-proto's decode of the golden frame, not the client's.
    let f = frame(Header::reply(0, 0), &fixture("05-input-state.rep.cbor"));
    let Ok(padii_proto::Incoming::Reply(_, padii_proto::Reply::InputState(want))) = padii_proto::decode_reply_frame(&f)
    else {
        panic!("the fixture is an InputState reply")
    };
    assert_eq!(s, want);
    let ops: Vec<_> = c.dev.setups.iter().map(|s| Ep0Op::parse(s).unwrap()).collect();
    assert_eq!(ops, [Ep0Op::Events(padii_proto::msg::Events { since: 0 }), Ep0Op::InputState]);
}

/// The secrets (2026-11-04): `PutSecret`, `EraseSecret` and
/// `SecretStatus` send the golden requests and read the golden replies;
/// no request without the capability. The fixture's bytes are made up.
#[test]
fn secrets_use_the_golden_messages() {
    use padii_proto::secret::SecretKind;
    let put = fixture("22-put-secret.req.cbor");
    let Ok(Request::PutSecret(p)) = Request::decode(&put) else { panic!("not a PutSecret") };
    let i = PadInfo { caps: [info().caps, vec![Cap::Secrets as u16]].concat(), ..info() };
    let pad = Pad {
        collect: [
            Step::Pending,
            Step::Reply("22-put-secret.rep.cbor"),
            Step::Reply("24-secret-status.rep.cbor"),
            Step::Reply("23-erase-secret.rep.cbor"),
        ]
        .into(),
        ..Pad::default()
    };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(40);
    let d = c.put_secret(&i, &mut seq, SecretKind::Xsm3, p.bytes).unwrap();
    assert_eq!(d.effect, Some(Effect::Live));
    let s = c.secret_status(&i, &mut seq, SecretKind::Xsm3).unwrap();
    assert!(s.stored && s.in_use);
    assert_eq!(s.crc, Some(padii_proto::crc32(p.bytes)));
    c.erase_secret(&i, &mut seq, SecretKind::Xsm3).unwrap();
    assert_eq!(c.dev.submitted[0], frame(Header::request(TOKEN, 40), &put));
    assert_eq!(c.dev.submitted[1], frame(Header::request(TOKEN, 41), &fixture("24-secret-status.req.cbor")));
    assert_eq!(c.dev.submitted[2], frame(Header::request(TOKEN, 42), &fixture("23-erase-secret.req.cbor")));
    let old = info();
    assert!(!old.has(Cap::Secrets));
    assert!(matches!(c.put_secret(&old, &mut seq, SecretKind::Xsm3, p.bytes), Err(ClientError::NoCap(Cap::Secrets))));
    assert!(matches!(c.erase_secret(&old, &mut seq, SecretKind::Xsm3), Err(ClientError::NoCap(Cap::Secrets))));
    assert!(matches!(c.secret_status(&old, &mut seq, SecretKind::Xsm3), Err(ClientError::NoCap(Cap::Secrets))));
}

/// The host port (2026-11-06): `HostPort` sends the golden request and
/// reads the golden reply; no request without the capability.
#[test]
fn host_port_uses_the_golden_messages() {
    let i = PadInfo { caps: [info().caps, vec![Cap::HostPort as u16]].concat(), ..info() };
    let pad = Pad { collect: [Step::Pending, Step::Reply("25-host-port.rep.cbor")].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(50);
    let r = c.host_port(&i, &mut seq).unwrap();
    assert!(r.attached);
    assert_eq!((r.vid, r.pid), (Some(0x045E), Some(0x028E)));
    assert_eq!(r.interfaces.len(), 4);
    assert_eq!(c.dev.submitted[0], frame(Header::request(TOKEN, 50), &fixture("25-host-port.req.cbor")));
    let old = info();
    assert!(!old.has(Cap::HostPort));
    assert!(matches!(c.host_port(&old, &mut seq), Err(ClientError::NoCap(Cap::HostPort))));
}

/// The send (2026-11-07): `HostSend` sends the golden request and reads the
/// golden reply; no request without the capability.
#[test]
fn host_send_uses_the_golden_messages() {
    use padii_proto::host::HostSendResult;
    let i = PadInfo { caps: [info().caps, vec![Cap::HostPort as u16, Cap::HostSend as u16]].concat(), ..info() };
    let pad = Pad { collect: [Step::Pending, Step::Reply("26-host-send.rep.cbor")].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(60);
    let r = c.host_send(&i, &mut seq, &[0x80, 0x02]).unwrap();
    assert_eq!((r.result, r.naks), (Some(HostSendResult::Sent), 3));
    assert_eq!(c.dev.submitted[0], frame(Header::request(TOKEN, 60), &fixture("26-host-send.req.cbor")));
    let old = PadInfo { caps: [info().caps, vec![Cap::HostPort as u16]].concat(), ..info() };
    assert!(matches!(c.host_send(&old, &mut seq, &[0x80, 0x02]), Err(ClientError::NoCap(Cap::HostSend))));
}

/// The control transfer (2026-11-07): `HostControl` sends the golden
/// request and reads the golden reply; no request without the capability.
#[test]
fn host_control_uses_the_golden_messages() {
    use padii_proto::host::{HostControl, HostControlResult};
    let i = PadInfo { caps: [info().caps, vec![Cap::HostPort as u16, Cap::HostControl as u16]].concat(), ..info() };
    let pad = Pad { collect: [Step::Pending, Step::Reply("27-host-control.rep.cbor")].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(70);
    let get = HostControl { request_type: 0x80, request: 0x06, value: 0x0300, index: 0, length: 255, data: &[] };
    let r = c.host_control(&i, &mut seq, &get).unwrap();
    assert_eq!(r.result, Some(HostControlResult::Done));
    assert_eq!(r.data.unwrap().as_slice(), [0x04, 0x03, 0x09, 0x04]);
    assert_eq!(c.dev.submitted[0], frame(Header::request(TOKEN, 70), &fixture("27-host-control.req.cbor")));
    let old = PadInfo { caps: [info().caps, vec![Cap::HostPort as u16]].concat(), ..info() };
    assert!(matches!(c.host_control(&old, &mut seq, &get), Err(ClientError::NoCap(Cap::HostControl))));
}

/// The Switch host (2026-11-07): `HostSwitch` sends the golden request
/// and reads the golden reply; no request without the capability.
#[test]
fn host_switch_uses_the_golden_messages() {
    use padii_proto::host_switch::{HostSwitch, SwitchState};
    let i = PadInfo { caps: [info().caps, vec![Cap::HostPort as u16, Cap::HostSwitch as u16]].concat(), ..info() };
    let pad = Pad { collect: [Step::Pending, Step::Reply("28-host-switch.rep.cbor")].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(80);
    let req = HostSwitch { rumble: Some([0x28, 0x88, 0x60, 0x61, 0x28, 0x88, 0x60, 0x61]), auto: None };
    let r = c.host_switch(&i, &mut seq, &req).unwrap();
    assert_eq!(r.state, Some(SwitchState::Streaming));
    assert_eq!(r.gyro.0.as_slice(), [-2, -19, -19]);
    assert_eq!(c.dev.submitted[0], frame(Header::request(TOKEN, 80), &fixture("28-host-switch-rumble.req.cbor")));
    let old = PadInfo { caps: [info().caps, vec![Cap::HostPort as u16]].concat(), ..info() };
    assert!(matches!(c.host_switch(&old, &mut seq, &req), Err(ClientError::NoCap(Cap::HostSwitch))));
}

/// The relay's delays (2026-11-12): `RelayDelay` sends the golden request
/// and reads the golden reply; no request without the capability.
#[test]
fn relay_delay_uses_the_golden_messages() {
    let i = PadInfo { caps: [info().caps, vec![Cap::HostPort as u16, Cap::RelayDelay as u16]].concat(), ..info() };
    let pad = Pad { collect: [Step::Pending, Step::Reply("34-relay-delay.rep.cbor")].into(), ..Pad::default() };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(90);
    let r = c.relay_delay(&i, &mut seq, true).unwrap();
    assert_eq!((r.to_endpoint.count, r.to_host.max_us, r.since_ms), (1000, 9_100, 12_040));
    assert_eq!(c.dev.submitted[0], frame(Header::request(TOKEN, 90), &fixture("34-relay-delay-reset.req.cbor")));
    let old = PadInfo { caps: [info().caps, vec![Cap::HostPort as u16]].concat(), ..info() };
    assert!(matches!(c.relay_delay(&old, &mut seq, false), Err(ClientError::NoCap(Cap::RelayDelay))));
}

/// The capture log (2026-11-11): `GetCapture` and `ClearCapture` send the
/// golden requests and read the golden replies; no log is an empty log;
/// no request without the capability.
#[test]
fn capture_uses_the_golden_messages() {
    let i = PadInfo { caps: [info().caps, vec![Cap::Capture as u16]].concat(), ..info() };
    let pad = Pad {
        collect: [Step::Reply("29-get-capture-none.rep.cbor"), Step::Pending, Step::Reply("30-clear-capture.rep.cbor")]
            .into(),
        ..Pad::default()
    };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(90);
    assert_eq!(c.read_capture(&i, &mut seq).unwrap(), Vec::<u8>::new());
    assert_eq!(c.dev.submitted[0], frame(Header::request(TOKEN, 90), &fixture("29-get-capture.req.cbor")));
    c.clear_capture(&i, &mut seq).unwrap();
    assert_eq!(c.dev.submitted[1], frame(Header::request(TOKEN, 91), &fixture("30-clear-capture.req.cbor")));
    assert!(matches!(c.read_capture(&info(), &mut seq), Err(ClientError::NoCap(Cap::Capture))));
    assert!(matches!(c.clear_capture(&info(), &mut seq), Err(ClientError::NoCap(Cap::Capture))));
}

/// The arm marker (2026-11-11): `ArmCapture` sends the golden request
/// and reads its `Done`; `capture_armed` reads `armed` from the golden
/// `CaptureData`; a pad without the capability is never armed and is
/// not asked.
#[test]
fn capture_arm_uses_the_golden_messages() {
    let i = PadInfo { caps: [info().caps, vec![Cap::Capture as u16, Cap::CaptureArm as u16]].concat(), ..info() };
    let pad = Pad {
        collect: [
            Step::Reply("31-arm-capture.rep.cbor"),
            Step::Reply("29-get-capture-armed.rep.cbor"),
            Step::Reply("29-get-capture-none.rep.cbor"),
        ]
        .into(),
        ..Pad::default()
    };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(95);
    c.arm_capture(&i, &mut seq).unwrap();
    assert_eq!(c.dev.submitted[0], frame(Header::request(TOKEN, 95), &fixture("31-arm-capture.req.cbor")));
    assert!(c.capture_armed(&i, &mut seq).unwrap());
    assert!(!c.capture_armed(&i, &mut seq).unwrap());
    let old = PadInfo { caps: [info().caps, vec![Cap::Capture as u16]].concat(), ..info() };
    assert!(matches!(c.arm_capture(&old, &mut seq), Err(ClientError::NoCap(Cap::CaptureArm))));
    assert!(!c.capture_armed(&old, &mut seq).unwrap());
    assert_eq!(c.dev.submitted.len(), 3);
}

/// A capture of this boot that records (2026-11-11): `capture_state`
/// reads `recording` (its entries) and `armed` from the golden
/// `CaptureData`; a pad without the capability is not asked.
#[test]
fn capture_state_reads_the_recording() {
    use padii_client::CaptureState;
    let i = PadInfo { caps: [info().caps, vec![Cap::Capture as u16]].concat(), ..info() };
    let pad = Pad {
        collect: [
            Step::Reply("29-get-capture-recording.rep.cbor"),
            Step::Reply("29-get-capture-armed.rep.cbor"),
            Step::Reply("29-get-capture-none.rep.cbor"),
        ]
        .into(),
        ..Pad::default()
    };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(100);
    assert_eq!(c.capture_state(&i, &mut seq).unwrap(), CaptureState { armed: false, recording: Some(78) });
    assert_eq!(c.dev.submitted[0], frame(Header::request(TOKEN, 100), &fixture("29-get-capture.req.cbor")));
    assert_eq!(c.capture_state(&i, &mut seq).unwrap(), CaptureState { armed: true, recording: None });
    assert_eq!(c.capture_state(&i, &mut seq).unwrap(), CaptureState::default());
    assert_eq!(c.capture_state(&info(), &mut seq).unwrap(), CaptureState::default());
    assert_eq!(c.dev.submitted.len(), 3);
}

/// The variants (2026-11-11): `ListVariants` and `SelectVariant` send
/// the golden requests and read the golden replies; a pad without the
/// capability is not asked.
#[test]
fn variants_use_the_golden_messages() {
    let i = PadInfo { caps: [info().caps, vec![Cap::Variants as u16]].concat(), ..info() };
    let pad = Pad {
        collect: [Step::Reply("32-list-variants.rep.cbor"), Step::Reply("33-select-variant.rep.cbor")].into(),
        ..Pad::default()
    };
    let mut c = Client::new(pad);
    let mut seq = Seq::new(110);
    let l = c.list_variants(&i, &mut seq, 0).unwrap();
    assert_eq!(c.dev.submitted[0], frame(Header::request(TOKEN, 110), &fixture("32-list-variants.req.cbor")));
    let ids: Vec<u8> = l.entries.iter().map(|e| e.id).collect();
    assert_eq!(ids, [7, 200]);
    assert_eq!(l.storage.map(|u| u.capacity), Some(122_820));
    c.select_variant(&i, &mut seq, Some(7)).unwrap();
    assert_eq!(c.dev.submitted[1], frame(Header::request(TOKEN, 111), &fixture("33-select-variant.req.cbor")));
    assert!(matches!(c.list_variants(&info(), &mut seq, 0), Err(ClientError::NoCap(Cap::Variants))));
    assert!(matches!(c.select_variant(&info(), &mut seq, None), Err(ClientError::NoCap(Cap::Variants))));
    assert_eq!(c.dev.submitted.len(), 2);
}
