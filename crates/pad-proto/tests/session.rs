//! The session, the clients' tokens and the safe retries (design §8.2,
//! `pad_proto::session`): a pad and its hosts, with real frames.

use pad_proto::error::Code;
use pad_proto::frame::{Header, MAX_FRAME_LEN};
use pad_proto::session::{Admit, Collect, ReplyCache, Seq, Session};
use pad_proto::*;

/// A request frame.
fn frame(token: u32, seq: u16, r: Request) -> Vec<u8> {
    let mut buf = [0u8; MAX_FRAME_LEN];
    let n = r.to_frame(Header::request(token, seq), &mut buf).unwrap();
    buf[..n].to_vec()
}

/// A test pad: a session and the active profile. `SetProfile` changes the
/// profile and replies with Done; the work is done at once.
struct Pad {
    session: Session,
    profile: u8,
    runs: usize,
    next_token: u32,
}

impl Pad {
    fn new() -> Self {
        Self { session: Session::new(), profile: 0, runs: 0, next_token: 0xC0FF_EE00 }
    }

    fn hello(&mut self) -> u32 {
        let t = self.next_token;
        self.session.hello(|| t)
    }

    /// Submit (EP0 OUT): checks, admits, runs. The error is the one the
    /// pad would send (or stall with).
    fn submit(&mut self, f: &[u8]) -> Result<Admit, Code> {
        let (h, req) = decode_request_frame(f).map_err(|(_, e)| e)?;
        self.session.check_submit(&h)?;
        let admit = self.session.cache.admit(&h, f);
        if admit == Admit::Run {
            let Request::SetProfile(SetProfile { slot, .. }) = req else { panic!() };
            self.profile = slot;
            self.runs += 1;
            let mut buf = [0u8; MAX_FRAME_LEN];
            let rh = self.session.cache.reply_header().unwrap();
            let n =
                Reply::Done { to: envelope::id::SET_PROFILE, done: Done::default() }.to_frame(rh, &mut buf).unwrap();
            self.session.cache.finish(&buf[..n]).unwrap();
        }
        Ok(admit)
    }

    /// Collect (EP0 IN) by seq: the frame the pad sends.
    fn collect(&self, seq: u16) -> Option<Vec<u8>> {
        match self.session.cache.collect(seq) {
            Collect::Reply(f) => Some(f.to_vec()),
            Collect::Pending { token } => Some(Header::pending(token, seq).to_bytes().to_vec()),
            Collect::Unknown => None,
        }
    }
}

/// A host's collect: the frame only when it answers `request`.
fn host_collect(pad: &Pad, request: Header) -> Option<Vec<u8>> {
    let f = pad.collect(request.seq)?;
    let (h, _) = frame::split(&f).unwrap();
    h.answers(&request).then_some(f)
}

fn set_profile(slot: u8) -> Request<'static> {
    Request::SetProfile(SetProfile { slot, persist: false })
}

#[test]
fn hello_and_status_need_no_session() {
    let s = Session::new();
    assert_eq!(s.check_direct(envelope::id::HELLO), Ok(()));
    assert_eq!(s.check_direct(envelope::id::STATUS), Ok(()));
    for id in
        [envelope::id::LIST_PROFILES, envelope::id::EVENTS, envelope::id::INPUT_STATE, envelope::id::LIST_LED_PRESETS]
    {
        assert_eq!(s.check_direct(id), Err(Code::NoSession), "{id}");
    }
    assert_eq!(s.check_submit(&Header::request(1, 1)), Err(Code::NoSession));
}

#[test]
fn each_hello_is_a_new_client_and_every_token_stays_valid() {
    let mut s = Session::new();
    let tui = s.hello(|| 0xDEAD_BEEF);
    // waybar's Hello: a token of its own, and the TUI's still works.
    let waybar = s.hello(|| unreachable!("the secret is made once"));
    assert_ne!(tui, waybar);
    for t in [tui, waybar] {
        assert_ne!(t, 0);
        assert!(s.is_token(t));
        assert_eq!(s.check_submit(&Header::request(t, 1)), Ok(()));
    }
    assert_eq!(s.check_direct(envelope::id::EVENTS), Ok(()));
    assert_eq!(s.check_submit(&Header::request(tui ^ 1, 1)), Err(Code::BadToken));
    assert_eq!(s.check_submit(&Header::request(0, 1)), Err(Code::BadToken));
    assert_eq!(s.check_submit(&Header::request(tui, 0)), Err(Code::BadSeq));
    // A token not handed out yet is refused.
    let mut later = Session::new();
    let _ = later.hello(|| 0xDEAD_BEEF);
    let _ = later.hello(|| 0);
    let third = later.hello(|| 0);
    assert!(!s.is_token(third));
    // A bus reset ends every token.
    s.reset();
    assert!(!s.is_token(tui) && !s.is_token(waybar));
    assert_eq!(s.check_submit(&Header::request(tui, 1)), Err(Code::NoSession));
    // 0 is never a token, even from a random source that gives 0.
    let mut z = Session::new();
    assert_ne!(z.hello(|| 0), 0);
}

#[test]
fn tokens_are_distinct_and_never_zero() {
    let mut s = Session::new();
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..10_000 {
        let t = s.hello(|| 0x1234_5678);
        assert!(t != 0 && seen.insert(t));
    }
    assert!(seen.iter().all(|t| s.is_token(*t)));
    // About 10 000 / 2^32 of the other numbers pass: a guard, not a key.
    let stray = (1..100_000u32).map(|i| i.wrapping_mul(0x0101_0101)).filter(|t| s.is_token(*t)).count();
    assert!(stray < 3, "{stray}");
}

#[test]
fn the_same_request_again_gets_the_cached_reply() {
    let mut c = ReplyCache::new();
    let h = Header::request(9, 1);
    let apply = frame(9, 1, Request::Apply(Apply { len: 40, crc: 7 }));
    assert_eq!(c.admit(&h, &apply), Admit::Run);
    // A retry while the work runs: not run again.
    assert_eq!(c.admit(&h, &apply), Admit::InWork);
    assert_eq!(c.collect(1), Collect::Pending { token: 9 });
    // Another request meanwhile: busy, and the cache keeps seq 1.
    let save = frame(9, 2, Request::Save(Save { force: None }));
    assert_eq!(c.admit(&Header::request(9, 2), &save), Admit::Busy);
    // The reply must be for the request in work.
    assert_eq!(c.finish(&Header::reply(9, 2).to_bytes()), Err(Code::UnknownSeq));
    assert_eq!(c.reply_header(), Some(Header::reply(9, 1)));
    let reply1 = Header::reply(9, 1).to_bytes();
    c.finish(&reply1).unwrap();
    assert_eq!(c.collect(1), Collect::Reply(&reply1));
    // The host timed out and sends Apply again: the same reply, no work.
    assert_eq!(c.admit(&h, &apply), Admit::Replay);
    assert_eq!(c.reply(), Some(&reply1[..]));
    // The next request replaces it.
    assert_eq!(c.admit(&Header::request(9, 2), &save), Admit::Run);
    assert_eq!(c.collect(1), Collect::Unknown);
    c.finish(&Header::reply(9, 2).to_bytes()).unwrap();
    assert_eq!(c.collect(2), Collect::Reply(&Header::reply(9, 2).to_bytes()));
    assert_eq!(c.finish(&Header::reply(9, 2).to_bytes()), Err(Code::UnknownSeq), "nothing in work");
}

#[test]
fn a_reply_too_long_for_the_cache_is_refused() {
    let mut c = ReplyCache::new();
    let h = Header::request(1, 1);
    c.admit(&h, b"x");
    let mut long = vec![0u8; MAX_FRAME_LEN + 1];
    long[..8].copy_from_slice(&Header::reply(1, 1).to_bytes());
    assert_eq!(c.finish(&long), Err(Code::TooLarge));
    assert!(c.finish(&long[..MAX_FRAME_LEN]).is_ok());
}

/// Run A sends `SetProfile { 2 }` with seq 1 and exits. The profile then
/// changes on the pad. Run B sends Hello and the same request with seq 1:
/// it runs again, it is not a replay of A's.
#[test]
fn a_new_run_with_the_same_bytes_and_seq_runs_again() {
    let mut pad = Pad::new();
    let a = pad.hello();
    let fa = frame(a, 1, set_profile(2));
    assert_eq!(pad.submit(&fa), Ok(Admit::Run));
    assert!(host_collect(&pad, Header::request(a, 1)).is_some());
    // Run A exits; the user switches to profile 0 on the pad.
    pad.profile = 0;

    let b = pad.hello();
    assert_ne!(a, b);
    let fb = frame(b, 1, set_profile(2));
    // The same message, the same seq: only the token differs.
    assert_eq!(fa[8..], fb[8..]);
    assert_eq!(pad.submit(&fb), Ok(Admit::Run));
    assert_eq!((pad.profile, pad.runs), (2, 2));
    // B's reply is B's.
    assert!(host_collect(&pad, Header::request(b, 1)).is_some());
    assert!(host_collect(&pad, Header::request(a, 1)).is_none());

    // Only the same client's same bytes are a retry.
    assert_eq!(pad.submit(&fb), Ok(Admit::Replay));
    assert_eq!(pad.runs, 2);
}

/// The TUI and the CLI at once, with the same seq by chance: neither
/// collects the other's reply.
#[test]
fn two_programs_never_collect_each_others_replies() {
    let mut pad = Pad::new();
    let tui = pad.hello();
    let cli = pad.hello();
    let t_req = Header::request(tui, 40);
    let c_req = Header::request(cli, 40);

    assert_eq!(pad.submit(&frame(tui, 40, set_profile(1))), Ok(Admit::Run));
    // The CLI's request replaces the TUI's in the cache before the TUI
    // collects.
    assert_eq!(pad.submit(&frame(cli, 40, set_profile(5))), Ok(Admit::Run));
    // The pad sends the CLI's reply to a Collect for seq 40: the TUI does
    // not take it; for the TUI it is "no reply for this seq".
    assert!(pad.collect(40).is_some());
    assert_eq!(host_collect(&pad, t_req), None);
    let got = host_collect(&pad, c_req).unwrap();
    assert_eq!(frame::split(&got).unwrap().0, Header::reply(cli, 40));

    // With identical bytes too: the TUI's frame differs by its token.
    assert_eq!(pad.submit(&frame(tui, 41, set_profile(5))), Ok(Admit::Run));
    assert_eq!(pad.submit(&frame(cli, 41, set_profile(5))), Ok(Admit::Run));
    assert_eq!(host_collect(&pad, Header::request(tui, 41)), None);
    assert!(host_collect(&pad, Header::request(cli, 41)).is_some());
}

#[test]
fn seq_starts_at_random_and_skips_zero() {
    let mut s = Seq::new(65534);
    assert_eq!([s.next(), s.next(), s.next()], [65534, 65535, 1]);
    assert_eq!(s.peek(), 2);
    let mut z = Seq::new(0);
    assert_eq!(z.next(), 1);
    let mut s = Seq::new(12);
    assert!((0..200_000).all(|_| s.next() != 0));
}
